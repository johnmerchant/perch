use crate::session::Session;
use crate::view::{Look, Picture, Seen, Views, When};
use crate::{client_object, frigate, tray};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

const LOOK_EVERY: Duration = Duration::from_secs(180);
const FRESH_FOR: Duration = Duration::from_secs(90);
const SAVE_USUAL_VIEWS_EVERY: Duration = Duration::from_secs(3600);
const HEIGHT_ENOUGH_TO_JUDGE: u32 = 108;
pub const LARGEST_PICTURE_BYTES: u64 = 16 << 20;
pub const STAND_IN_FOR_OFFLINE_HEADER: &str = "x-frigate-offline";

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub wanted: bool,
    pub cameras: Vec<(String, Look)>,
    pub fetch: bool,
    pub accepted: Vec<String>,
}

type Offers = BTreeMap<String, Option<(Instant, Vec<u8>)>>;
static OFFERS: Mutex<Offers> = Mutex::new(BTreeMap::new());

pub fn wanted(path: &str) -> Option<String> {
    let (camera, file) = path.strip_prefix("/api/")?.split_once('/')?;
    if !file.starts_with("latest.") {
        return None;
    }
    let camera = crate::proxy::percent_decode(camera);
    match crate::sync::lock(&OFFERS).get(&camera)? {
        Some((offered_at, _)) if offered_at.elapsed() < FRESH_FOR / 2 => None,
        _ => Some(camera),
    }
}

pub fn offer(camera: &str, bytes: &[u8]) {
    if let Some(slot) = crate::sync::lock(&OFFERS).get_mut(camera) {
        *slot = Some((Instant::now(), bytes.to_vec()));
    }
}

pub struct Album {
    views: Views,
    saved: Option<Instant>,
    file: PathBuf,
    looked: Option<Instant>,
    opened_at: SystemTime,
    tray_pictures_used: HashMap<String, SystemTime>,
}

fn name_up_to_0_4_4(key: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    format!("{:016x}.json", hasher.finish())
}

impl Album {
    pub fn open(key: &str) -> Album {
        Self::open_in(&client_object::cache_dir().join("watch"), key)
    }

    fn open_in(folder: &Path, key: &str) -> Album {
        let digest = openssl::sha::sha256(key.as_bytes());
        let file = folder.join(format!("{}.json", hex::encode(&digest[..8])));
        let named_by_an_older_perch = folder.join(name_up_to_0_4_4(key));
        if !file.exists() && named_by_an_older_perch.exists() {
            if let Err(e) = std::fs::rename(&named_by_an_older_perch, &file) {
                log::warn!("the cameras' usual views were not carried over: {e}");
            }
        }
        Self::kept_in(file)
    }

    fn kept_in(file: PathBuf) -> Album {
        Album {
            views: Views::parse(&std::fs::read_to_string(&file).unwrap_or_default()),
            saved: None,
            file,
            looked: None,
            opened_at: SystemTime::now(),
            tray_pictures_used: HashMap::new(),
        }
    }

    pub fn accept(&mut self, cameras: &[String]) {
        if cameras.is_empty() {
            return;
        }
        for camera in cameras {
            self.views.accept(camera);
        }
        self.save_or_try_again_after_the_next_look();
    }

    fn save_or_try_again_after_the_next_look(&mut self) {
        self.saved = match self.save() {
            Ok(()) => Some(Instant::now()),
            Err(e) => {
                log::warn!("the cameras' usual views were not saved: {e}");
                None
            }
        };
    }

    pub fn look(&mut self, plan: &Plan, session: &Session) -> Vec<(String, Seen)> {
        if self.looked.is_some_and(|t| t.elapsed() < LOOK_EVERY) {
            return Vec::new();
        }
        self.looked = Some(Instant::now());
        let mut out = Vec::new();
        for (camera, what) in &plan.cameras {
            let picture = self
                .fetched_already(camera)
                .or_else(|| plan.fetch.then(|| fetch(session, camera)).flatten());
            if let Some(p) = picture {
                out.push((
                    camera.clone(),
                    self.views.look(camera, p, now_in_local_time(), *what),
                ));
            }
        }
        keep_pictures_the_grid_fetches(plan);
        let learned_usual_views = plan.cameras.iter().any(|(_, w)| *w != Look::default());
        if learned_usual_views
            && self
                .saved
                .is_none_or(|t| t.elapsed() >= SAVE_USUAL_VIEWS_EVERY)
        {
            self.save_or_try_again_after_the_next_look();
        }
        out
    }

    fn fetched_already(&mut self, camera: &str) -> Option<Picture> {
        let grid = crate::sync::lock(&OFFERS)
            .get_mut(camera)
            .and_then(Option::take);
        if let Some((_, bytes)) = grid.filter(|(at, _)| at.elapsed() < FRESH_FOR) {
            if let Some(p) = Picture::read(&bytes, "grid") {
                return Some(p);
            }
        }
        let path = tray::snapshot_path(camera);
        let made = std::fs::metadata(&path).ok()?.modified().ok()?;
        let fresh = made > self.opened_at && made.elapsed().is_ok_and(|age| age < FRESH_FOR);
        if !fresh || self.tray_pictures_used.get(camera) == Some(&made) {
            return None;
        }
        self.tray_pictures_used.insert(camera.to_owned(), made);
        Picture::read(&std::fs::read(&path).ok()?, "tray")
    }

    fn save(&self) -> std::io::Result<()> {
        crate::files::replace_private(&self.file, &self.views.to_json())
    }
}

impl Drop for Album {
    fn drop(&mut self) {
        crate::sync::lock(&OFFERS).clear();
        let has_views_worth_keeping = self.saved.is_some();
        if has_views_worth_keeping {
            let _ = self.save();
        }
    }
}

pub fn accept_what_was_asked(plan: &Mutex<Plan>, album: Option<&mut Album>) {
    if let Some(album) = album {
        let accepted = std::mem::take(&mut crate::sync::lock(plan).accepted);
        album.accept(&accepted);
    }
}

fn keep_pictures_the_grid_fetches(plan: &Plan) {
    *crate::sync::lock(&OFFERS) = plan
        .cameras
        .iter()
        .map(|(c, _)| (c.clone(), None))
        .collect();
}

fn fetch(session: &Session, camera: &str) -> Option<Picture> {
    let path = format!(
        "/api/{}/latest.jpg?height={HEIGHT_ENOUGH_TO_JUDGE}",
        frigate::encode(camera)
    );
    let wait = Some(Duration::from_secs(10));
    let mut r = session.send_waiting("GET", &path, None, &[], wait).ok()?;
    if !r.status().is_success() || r.headers().contains_key(STAND_IN_FOR_OFFLINE_HEADER) {
        return None;
    }
    let bytes = r
        .body_mut()
        .with_config()
        .limit(LARGEST_PICTURE_BYTES)
        .read_to_vec()
        .ok()?;
    Picture::read(&bytes, "own")
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn now_in_local_time() -> When {
    let time = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    let midnight = client_object::local_midnight(time);
    When {
        time,
        day: (midnight / 86_400.0).round() as i64,
        hour: ((time - midnight) / 3600.0).clamp(0.0, 23.0) as usize,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_pictures_wanted_and_one_is_enough_for_a_while() {
        assert_eq!(wanted("/api/front/latest.webp?h=360&t=1"), None);
        crate::sync::lock(&OFFERS).insert("front".into(), None);
        assert_eq!(
            wanted("/api/front/latest.webp?h=360").as_deref(),
            Some("front")
        );
        assert_eq!(wanted("/api/back/latest.webp"), None);
        assert_eq!(wanted("/api/front/start/1/end/2/clip.mp4"), None);
        assert_eq!(wanted("/api/events"), None);
        offer("front", b"picture");
        assert_eq!(wanted("/api/front/latest.webp"), None);
        crate::sync::lock(&OFFERS).clear();
    }

    #[test]
    fn views_learnt_by_an_older_perch_are_carried_over_once() {
        let folder = tempfile::tempdir().unwrap();
        let old = folder.path().join(name_up_to_0_4_4("server"));
        std::fs::write(&old, "{}").unwrap();
        let album = Album::open_in(folder.path(), "server");
        assert!(!old.exists() && album.file.exists());
        assert_ne!(album.file, old);

        std::fs::write(&old, "older").unwrap();
        let again = Album::open_in(folder.path(), "server");
        assert_eq!(std::fs::read_to_string(&again.file).unwrap(), "{}");
    }

    #[test]
    fn a_new_view_is_kept_even_if_perch_ends_at_once() {
        let folder = std::env::temp_dir().join(format!("perch-views-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let file = folder.join("watch").join("views.json");
        let mut album = Album::kept_in(file.clone());
        let picture = |shade: u8| Picture {
            grey: vec![shade; crate::view::W * crate::view::H],
            colour: 50.0,
            source: "own 108".into(),
            hash: u64::from(shade),
        };
        let judged = Look {
            covered: false,
            moved: true,
        };
        for (shade, time) in [(90, 1000.0), (200, 1180.0)] {
            let when = When {
                time,
                day: 1,
                hour: 12,
            };
            album.views.look("front", picture(shade), when, judged);
        }
        let new_view = "c8".repeat(crate::view::W * crate::view::H);
        let plan = Mutex::new(Plan {
            accepted: vec!["front".into()],
            ..Plan::default()
        });

        accept_what_was_asked(&plan, None);
        assert_eq!(crate::sync::lock(&plan).accepted, ["front"]);
        assert!(!file.exists());

        accept_what_was_asked(&plan, Some(&mut album));
        assert_eq!(crate::sync::lock(&plan).accepted, Vec::<String>::new());
        let on_disk_with_the_album_still_open: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let views = &on_disk_with_the_album_still_open["front"]["colour"];
        assert_eq!(views.as_array().map(Vec::len), Some(1));
        assert_eq!(views[0]["grey"], new_view);
        let _ = std::fs::remove_dir_all(&folder);
    }
}

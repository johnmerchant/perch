//! The cameras' pictures for the health watch: every few minutes one small
//! picture of each camera, taken from those Perch fetched anyway (for the
//! tray, or the Live grid) when there is a fresh one, and otherwise asked
//! of Frigate if the user wants the checks that need them. `view` judges
//! them. Runs on the health thread; holds nothing while no check wants it.

use crate::session::Session;
use crate::view::{Look, Picture, Seen, Views, When};
use crate::{client_object, frigate, tray};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

/// Between looks at the cameras.
const EVERY: Duration = Duration::from_secs(180);
/// A picture fetched for something else is fresh for this long.
const FRESH: Duration = Duration::from_secs(90);
/// How often what is usual is written down.
const SAVE_EVERY: Duration = Duration::from_secs(3600);
/// Tall enough to judge (see `view`): 5 KB or so of JPEG.
const HEIGHT: u32 = 108;
/// More than any latest picture takes.
pub const LARGEST: u64 = 16 << 20;
/// Frigate sends this with a stand-in for a camera it gets no frames from.
pub const OFFLINE_HEADER: &str = "x-frigate-offline";

/// What the health thread is to look at.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// Some check wants pictures; without, what was learned is put away.
    pub wanted: bool,
    /// The cameras to look at, and what for.
    pub cameras: Vec<(String, Look)>,
    /// Frigate may be asked for pictures.
    pub fetch: bool,
    /// Cameras whose new view the user has accepted, not dealt with yet.
    pub accepted: Vec<String>,
}

/// Pictures from the Live grid, by camera, for those wanted.
type Offers = BTreeMap<String, Option<(Instant, Vec<u8>)>>;
static OFFERS: Mutex<Offers> = Mutex::new(BTreeMap::new());

/// The camera whose latest picture `path` asks for, if one is wanted.
pub fn wanted(path: &str) -> Option<String> {
    let (camera, file) = path.strip_prefix("/api/")?.split_once('/')?;
    if !file.starts_with("latest.") {
        return None;
    }
    let camera = crate::proxy::percent_decode(camera);
    match crate::sync::lock(&OFFERS).get(&camera)? {
        Some((at, _)) if at.elapsed() < FRESH / 2 => None,
        _ => Some(camera),
    }
}

pub fn offer(camera: &str, bytes: &[u8]) {
    if let Some(slot) = crate::sync::lock(&OFFERS).get_mut(camera) {
        *slot = Some((Instant::now(), bytes.to_vec()));
    }
}

/// One server's cameras, as they usually look.
pub struct Album {
    views: Views,
    /// None until there is something worth keeping.
    saved: Option<Instant>,
    file: PathBuf,
    looked: Option<Instant>,
    begun: SystemTime,
    /// The tray pictures already looked at.
    used: HashMap<String, SystemTime>,
}

impl Album {
    /// What was usual when Perch last watched the server `key`.
    pub fn open(key: &str) -> Album {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        key.hash(&mut hasher);
        let file = client_object::cache_dir()
            .join("watch")
            .join(format!("{:016x}.json", hasher.finish()));
        Album {
            views: Views::parse(&std::fs::read_to_string(&file).unwrap_or_default()),
            saved: None,
            file,
            looked: None,
            begun: SystemTime::now(),
            used: HashMap::new(),
        }
    }

    pub fn accept(&mut self, camera: &str) {
        self.views.accept(camera);
        self.saved = None;
    }

    /// Look at the cameras, if it is time to.
    pub fn look(&mut self, plan: &Plan, session: &Session) -> Vec<(String, Seen)> {
        if self.looked.is_some_and(|t| t.elapsed() < EVERY) {
            return Vec::new();
        }
        self.looked = Some(Instant::now());
        let mut out = Vec::new();
        for (camera, what) in &plan.cameras {
            let picture = self
                .fetched_already(camera)
                .or_else(|| plan.fetch.then(|| fetch(session, camera)).flatten());
            if let Some(p) = picture {
                out.push((camera.clone(), self.views.look(camera, p, now(), *what)));
            }
        }
        // Ask the grid's pictures to be kept from now on.
        *crate::sync::lock(&OFFERS) = plan
            .cameras
            .iter()
            .map(|(c, _)| (c.clone(), None))
            .collect();
        let usual = plan.cameras.iter().any(|(_, w)| *w != Look::default());
        if usual && self.saved.is_none_or(|t| t.elapsed() >= SAVE_EVERY) {
            self.saved = Some(Instant::now());
            if let Err(e) = self.save() {
                log::warn!("the cameras' usual views were not saved: {e}");
            }
        }
        out
    }

    fn fetched_already(&mut self, camera: &str) -> Option<Picture> {
        let grid = crate::sync::lock(&OFFERS)
            .get_mut(camera)
            .and_then(Option::take);
        if let Some((_, bytes)) = grid.filter(|(at, _)| at.elapsed() < FRESH) {
            if let Some(p) = Picture::read(&bytes, "grid") {
                return Some(p);
            }
        }
        let path = tray::snapshot_path(camera);
        let made = std::fs::metadata(&path).ok()?.modified().ok()?;
        let fresh = made > self.begun && made.elapsed().is_ok_and(|age| age < FRESH);
        if !fresh || self.used.get(camera) == Some(&made) {
            return None;
        }
        self.used.insert(camera.to_owned(), made);
        Picture::read(&std::fs::read(&path).ok()?, "tray")
    }

    fn save(&self) -> std::io::Result<()> {
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let part = self.file.with_extension("part");
        std::fs::write(&part, self.views.to_json())?;
        std::fs::rename(part, &self.file)
    }
}

impl Drop for Album {
    fn drop(&mut self) {
        crate::sync::lock(&OFFERS).clear();
        if self.saved.is_some() {
            let _ = self.save();
        }
    }
}

fn fetch(session: &Session, camera: &str) -> Option<Picture> {
    let path = format!(
        "/api/{}/latest.jpg?height={HEIGHT}",
        frigate::encode(camera)
    );
    let wait = Some(Duration::from_secs(10));
    let mut r = session.send_waiting("GET", &path, None, &[], wait).ok()?;
    if !r.status().is_success() || r.headers().contains_key(OFFLINE_HEADER) {
        return None;
    }
    let bytes = r
        .body_mut()
        .with_config()
        .limit(LARGEST)
        .read_to_vec()
        .ok()?;
    Picture::read(&bytes, "own")
}

/// Now, with the day and the hour here.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn now() -> When {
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
    fn keeps_only_the_pictures_wanted() {
        assert_eq!(wanted("/api/front/latest.webp?h=360&t=1"), None);
        crate::sync::lock(&OFFERS).insert("front".into(), None);
        assert_eq!(
            wanted("/api/front/latest.webp?h=360").as_deref(),
            Some("front")
        );
        assert_eq!(wanted("/api/back/latest.webp"), None);
        assert_eq!(wanted("/api/front/start/1/end/2/clip.mp4"), None);
        assert_eq!(wanted("/api/events"), None);
        // One is enough for a while.
        offer("front", b"picture");
        assert_eq!(wanted("/api/front/latest.webp"), None);
        crate::sync::lock(&OFFERS).clear();
    }
}

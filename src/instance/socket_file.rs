use rustix::fs::{flock, FlockOperation};
use std::fs::{DirBuilder, File, Permissions};
use std::io::{Error, ErrorKind};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

const FOR_ITS_OWNER_ALONE: u32 = 0o700;
const ANYONE_ELSE: u32 = 0o077;

#[cfg(target_os = "freebsd")]
pub fn bind() -> std::io::Result<Option<UnixListener>> {
    let Some((listener, lock)) = bind_in(&folder(), &name(), super::uid())? else {
        return Ok(None);
    };
    std::mem::forget(lock);
    Ok(Some(listener))
}

#[cfg(target_os = "freebsd")]
pub fn connect() -> std::io::Result<UnixStream> {
    let folder = folder();
    only_ours(&folder, super::uid())?;
    UnixStream::connect(socket(&folder, &name()))
}

#[cfg(target_os = "freebsd")]
fn folder() -> PathBuf {
    folder_for(std::env::var_os("XDG_RUNTIME_DIR"), super::uid())
}

#[cfg(target_os = "freebsd")]
fn name() -> String {
    name_for(&std::env::var("PERCH_INSTANCE").unwrap_or_default())
}

fn folder_for(runtime: Option<std::ffi::OsString>, uid: u32) -> PathBuf {
    let shared_by_everyone_and_the_same_for_every_start = Path::new("/tmp");
    runtime
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .map_or_else(
            || shared_by_everyone_and_the_same_for_every_start.join(format!("perch-{uid}")),
            |dir| dir.join("perch"),
        )
}

fn name_for(test_copy: &str) -> String {
    format!("perch{}", test_copy.replace('/', "_"))
}

fn socket(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{name}.sock"))
}

fn only_ours(folder: &Path, uid: u32) -> std::io::Result<()> {
    let found = std::fs::symlink_metadata(folder)?;
    if !found.is_dir() || found.uid() != uid {
        return Err(Error::new(
            ErrorKind::PermissionDenied,
            format!("{} is not this user's folder", folder.display()),
        ));
    }
    if found.mode() & ANYONE_ELSE != 0 {
        std::fs::set_permissions(folder, Permissions::from_mode(FOR_ITS_OWNER_ALONE))?;
    }
    Ok(())
}

fn bind_in(folder: &Path, name: &str, uid: u32) -> std::io::Result<Option<(UnixListener, File)>> {
    match DirBuilder::new().mode(FOR_ITS_OWNER_ALONE).create(folder) {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    only_ours(folder, uid)?;
    let lock = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(folder.join(format!("{name}.lock")))?;
    match flock(&lock, FlockOperation::NonBlockingLockExclusive) {
        Err(rustix::io::Errno::WOULDBLOCK) => return Ok(None),
        locked => locked?,
    }
    let socket = socket(folder, name);
    match UnixStream::connect(&socket) {
        Ok(_someone_listens_though_the_lock_was_free) => return Ok(None),
        Err(e) if e.kind() == ErrorKind::ConnectionRefused => std::fs::remove_file(&socket)?,
        Err(_) => {}
    }
    Ok(Some((UnixListener::bind(&socket)?, lock)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instance::uid;

    fn scratch() -> (tempfile::TempDir, PathBuf) {
        let scratch = tempfile::tempdir().unwrap();
        let folder = scratch.path().join("perch");
        (scratch, folder)
    }

    fn claim(folder: &Path) -> Option<(UnixListener, File)> {
        bind_in(folder, "perch", uid()).unwrap()
    }

    fn mode(folder: &Path) -> u32 {
        std::fs::metadata(folder).unwrap().mode() & 0o777
    }

    #[test]
    fn a_running_copy_keeps_its_socket() {
        let (_scratch, folder) = scratch();
        let (listener, _lock) = claim(&folder).unwrap();
        assert!(claim(&folder).is_none());
        let _caller = UnixStream::connect(socket(&folder, "perch")).unwrap();
        listener.accept().unwrap();
        assert_eq!(mode(&folder), 0o700);
    }

    #[test]
    fn a_socket_left_by_a_crash_is_no_obstacle() {
        let (_scratch, folder) = scratch();
        drop(claim(&folder).unwrap());
        assert!(socket(&folder, "perch").exists());
        let (listener, _lock) = claim(&folder).unwrap();
        let _caller = UnixStream::connect(socket(&folder, "perch")).unwrap();
        listener.accept().unwrap();
    }

    #[test]
    fn a_socket_someone_answers_is_left_alone_even_without_its_lock() {
        let (_scratch, folder) = scratch();
        let (listener, lock) = claim(&folder).unwrap();
        drop(lock);
        std::fs::remove_file(folder.join("perch.lock")).unwrap();
        assert!(claim(&folder).is_none());
        listener.accept().unwrap();
        assert!(socket(&folder, "perch").exists());
    }

    #[test]
    fn only_one_of_many_starts_at_once_wins() {
        let (_scratch, folder) = scratch();
        for _ in 0..20 {
            let together = std::sync::Barrier::new(8);
            let claimed: Vec<_> = std::thread::scope(|scope| {
                let starts: Vec<_> = (0..8)
                    .map(|_| {
                        scope.spawn(|| {
                            together.wait();
                            claim(&folder)
                        })
                    })
                    .collect();
                starts.into_iter().map(|s| s.join().unwrap()).collect()
            });
            assert_eq!(claimed.iter().flatten().count(), 1);
        }
    }

    #[test]
    fn a_folder_open_to_others_is_closed_and_a_link_or_anothers_refused() {
        let (scratch, folder) = scratch();
        std::fs::create_dir(&folder).unwrap();
        std::fs::set_permissions(&folder, Permissions::from_mode(0o777)).unwrap();
        only_ours(&folder, uid()).unwrap();
        assert_eq!(mode(&folder), 0o700);
        assert!(bind_in(&folder, "perch", uid() + 1).is_err());
        let link = scratch.path().join("link");
        std::os::unix::fs::symlink(&folder, &link).unwrap();
        assert!(bind_in(&link, "perch", uid()).is_err());
    }

    #[test]
    fn the_socket_has_a_place_with_or_without_a_runtime_folder() {
        assert_eq!(
            folder_for(Some("/var/run/xdg/me".into()), 1001),
            Path::new("/var/run/xdg/me/perch")
        );
        for unusable in [None, Some("".into()), Some("relative".into())] {
            assert_eq!(folder_for(unusable, 1001), Path::new("/tmp/perch-1001"));
        }
        assert_eq!(name_for(""), "perch");
        assert_eq!(name_for("-../x"), "perch-.._x");
    }
}

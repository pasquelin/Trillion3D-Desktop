//! A lock file held open, written once for every crate that holds one: how it is opened so that
//! its name can be trusted, and whether its path still names it. A lock taken on a file that
//! another holder removed, or made again, since its opening is the lock of no place.

use std::fs::{File, OpenOptions};
use std::path::Path;

/// Fixed (standard): the bits of a sharing mode on Windows that let other handles read and write
/// (`FILE_SHARE_READ | FILE_SHARE_WRITE`), never remove (`FILE_SHARE_DELETE` left out): a lock
/// file opened so cannot be removed while it is open.
#[cfg(windows)]
pub const LOCK_FILE_SHARING: u32 = 0x1 | 0x2;

/// Sets how a lock file is opened, so that [`still_names`] can answer: on Windows, without letting
/// it be removed while it is open ([`LOCK_FILE_SHARING`]), as the system gives no number of a file
/// to compare.
#[cfg(windows)]
pub fn share_lock_file(options: &mut OpenOptions) {
    use std::os::windows::fs::OpenOptionsExt;
    options.share_mode(LOCK_FILE_SHARING);
}

/// Sets how a lock file is opened, so that [`still_names`] can answer: as every file is, outside
/// Windows.
#[cfg(not(windows))]
pub fn share_lock_file(_options: &mut OpenOptions) {}

/// Whether `path` still names the file `held`, opened by [`share_lock_file`]: neither removed nor
/// made again since, by its device and its number, which the system gives no other file while
/// `held` is open; never by its dates, as two files made within one tick of the clock bear the
/// same. A path that names nothing answers `false`; an error of the system that reads either is
/// given back.
#[cfg(unix)]
pub fn still_names(held: &File, path: &Path) -> std::io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let mine = held.metadata()?;
    match std::fs::metadata(path) {
        Ok(named) => Ok(named.dev() == mine.dev() && named.ino() == mine.ino()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether `path` still names the file `held`, opened by [`share_lock_file`]: always outside Unix.
/// On Windows a lock file so opened cannot be removed while it is open; other systems hold no lock
/// on a file.
#[cfg(not(unix))]
pub fn still_names(_held: &File, _path: &Path) -> std::io::Result<bool> {
    Ok(true)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// Fixed (test): the date of writing every lock file of the test bears, seconds after the
    /// start of the clock of Unix: one date for both, never the clock of the machine.
    const SAME_DATE_SECONDS: u64 = 1_000_000_000;

    /// A file opened is named by its path until removed; made again, the path names the new one,
    /// though it bears the same dates. The fault: a lock taken on a file removed meanwhile, or made
    /// again by another holder within one tick of the clock, was believed the lock of its place.
    #[test]
    fn a_path_names_the_file_held_until_it_is_removed_or_made_again() {
        let folder = crate::test_support::TestFolder::new("lock-file");
        let path = folder.path().join("lock");
        let date = std::time::UNIX_EPOCH + std::time::Duration::from_secs(SAME_DATE_SECONDS);
        // The date of the making follows, on macOS, a date of writing set before it.
        let open = || {
            let mut options = File::options();
            options.create(true).write(true).truncate(false);
            share_lock_file(&mut options);
            options
                .open(&path)
                .and_then(|file| file.set_modified(date).map(|()| file))
        };
        let Ok(held) = open() else {
            panic!("the lock file is made");
        };
        assert!(matches!(still_names(&held, &path), Ok(true)));
        assert!(std::fs::remove_file(&path).is_ok());
        assert!(matches!(still_names(&held, &path), Ok(false)), "removed");
        let Ok(again) = open() else {
            panic!("the lock file is made again");
        };
        assert!(
            matches!(still_names(&held, &path), Ok(false)),
            "made again by another holder"
        );
        assert!(matches!(still_names(&again, &path), Ok(true)));
    }
}

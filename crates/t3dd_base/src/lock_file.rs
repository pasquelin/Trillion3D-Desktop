//! A lock file held open, written once for every crate that holds one: how it is opened so that
//! its name can be trusted, whether its path still names it, and in which order it is let go and
//! removed. A lock taken on a file that another holder removed, or made again, since its opening is
//! the lock of no place. And whether a lock refused says that the disk keeps none, for every crate
//! that locks a file.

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
#[cfg_attr(
    all(
        t3dd_web_analysis,
        not(all(target_arch = "wasm32", target_os = "unknown"))
    ),
    expect(
        clippy::disallowed_methods,
        reason = "the lock files of the host side: never compiled for the browser"
    )
)]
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

/// Lets go of the lock file `held`, opened by [`share_lock_file`], whose file `remove` removes.
/// Outside Windows it is removed first, while still held: who opens its path next meets a new
/// file, never a lock about to go. On Windows it is closed first, as no handle lets it be removed
/// while it is open; the removal is then refused while another holder has it open, and it is
/// theirs.
pub fn let_go_lock_file(held: File, remove: &mut dyn FnMut()) {
    if cfg!(windows) {
        drop(held);
        remove();
    } else {
        remove();
        drop(held);
    }
}

/// Fixed (standard): `ENOLCK`, "no locks available", on Linux and Android: a file system that keeps
/// no lock, such as a network share whose lock service does not answer.
#[cfg(any(target_os = "linux", target_os = "android"))]
const NO_LOCKS_AVAILABLE: i32 = 37;

/// Fixed (standard): `ENOLCK`, "no locks available", on Apple's systems and the BSDs.
#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
const NO_LOCKS_AVAILABLE: i32 = 77;

/// Fixed (standard): `ENOLCK`, "no locks available", on illumos and Solaris.
#[cfg(any(target_os = "illumos", target_os = "solaris"))]
const NO_LOCKS_AVAILABLE: i32 = 46;

/// The system's errors of a lock that the file system does not keep, beside those the standard
/// library names unsupported.
#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly",
    target_os = "illumos",
    target_os = "solaris"
))]
pub const NO_LOCK_ERRORS: &[i32] = &[NO_LOCKS_AVAILABLE];

/// Fixed (standard): the error of a call that a file system does not carry out
/// (`ERROR_INVALID_FUNCTION`) on Windows: a lock that a network share refuses.
#[cfg(windows)]
const INVALID_FUNCTION: i32 = 1;

/// Fixed (standard): the error of a request that a file system does not support
/// (`ERROR_NOT_SUPPORTED`) on Windows.
#[cfg(windows)]
const NOT_SUPPORTED: i32 = 50;

/// The system's errors of a lock that the file system does not keep, beside those the standard
/// library names unsupported.
#[cfg(windows)]
pub const NO_LOCK_ERRORS: &[i32] = &[INVALID_FUNCTION, NOT_SUPPORTED];

/// The system's errors of a lock that the file system does not keep, beside those the standard
/// library names unsupported: none known on this system.
#[cfg(not(any(
    windows,
    target_os = "linux",
    target_os = "android",
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly",
    target_os = "illumos",
    target_os = "solaris"
)))]
pub const NO_LOCK_ERRORS: &[i32] = &[];

/// Whether `error`, the failure of a lock on a file, says that the file system keeps no lock (some
/// network shares, a system without locks): the standard library names it unsupported, or the
/// system says so by one of [`NO_LOCK_ERRORS`]. The one answer of every crate that locks a file.
pub fn keeps_no_lock(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::Unsupported || is_no_lock_code(error)
}

/// Whether `error` is one of [`NO_LOCK_ERRORS`].
fn is_no_lock_code(error: &std::io::Error) -> bool {
    error
        .raw_os_error()
        .is_some_and(|code| NO_LOCK_ERRORS.contains(&code))
}

/// Whether `error`, one [`keeps_no_lock`] names, may pass on a disk that keeps locks: `ENOLCK`, which
/// the systems of the Unix family answer both for a share without its service of locks and for a
/// passing want (the table of the locks full, a server that starts again). The other errors say for
/// good that the disk keeps none.
pub fn lock_want_may_pass(error: &std::io::Error) -> bool {
    cfg!(unix) && is_no_lock_code(error)
}

/// How a lock file is let go, on the systems that keep locks.
#[cfg(all(test, any(unix, windows)))]
mod letting_go_tests {
    use super::*;

    /// A lock file let go is removed, and never one that another holder has open without its path
    /// saying so: on Unix the path of that one names it no more; on Windows its removal is refused,
    /// and it stays under its name until its own holder lets it go. The fault (request 77): on
    /// Windows a lock opened as any file was removed under its holder, whose path was said to name
    /// it still.
    #[test]
    fn a_lock_file_let_go_never_leaves_another_holder_believing_its_name() {
        let folder = crate::test_support::TestFolder::new("lock-file-let-go");
        let path = folder.path().join("lock");
        let open = || {
            let mut options = File::options();
            options.create(true).write(true).truncate(false);
            share_lock_file(&mut options);
            options.open(&path)
        };
        let (Ok(first), Ok(second)) = (open(), open()) else {
            panic!("the lock file is opened twice");
        };
        let mut removed = false;
        let_go_lock_file(first, &mut || removed = std::fs::remove_file(&path).is_ok());
        assert_eq!(removed, !cfg!(windows), "removed under its other holder");
        assert_eq!(path.exists(), !removed);
        assert!(matches!(still_names(&second, &path), Ok(named) if named != removed));
        let_go_lock_file(second, &mut || {
            // On Unix the first removal took it.
            let _ = std::fs::remove_file(&path);
        });
        assert!(!path.exists(), "let go by its last holder");
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A lock the standard library names unsupported, or the system's "no locks available", says
    /// that the disk keeps no lock; any other failure does not. The fault: a disk without locks
    /// was taken for a failure of the disk.
    #[test]
    fn a_disk_without_locks_is_told_from_a_failure() {
        assert!(keeps_no_lock(&std::io::Error::from(
            std::io::ErrorKind::Unsupported
        )));
        for &code in NO_LOCK_ERRORS {
            assert!(keeps_no_lock(&std::io::Error::from_raw_os_error(code)));
        }
        assert!(!keeps_no_lock(&std::io::Error::from(
            std::io::ErrorKind::PermissionDenied
        )));
    }

    /// "No locks available" may pass; a lock unsupported, or another failure, does not. The fault
    /// (request 80): a passing want was taken for a disk that keeps no lock.
    #[test]
    fn a_passing_want_of_locks_is_told_from_a_disk_without_locks() {
        for &code in NO_LOCK_ERRORS {
            assert!(lock_want_may_pass(&std::io::Error::from_raw_os_error(code)));
        }
        for kind in [
            std::io::ErrorKind::Unsupported,
            std::io::ErrorKind::PermissionDenied,
        ] {
            assert!(!lock_want_may_pass(&std::io::Error::from(kind)), "{kind}");
        }
        for &code in SHARE_REFUSALS {
            assert!(!lock_want_may_pass(&std::io::Error::from_raw_os_error(
                code
            )));
        }
    }

    /// Fixed (standard): `ENOTSUP` and `EOPNOTSUPP`, "operation not supported", the answer of a
    /// network share to a lock, on Linux and Android: one number (as the `libc` crate names it).
    #[cfg(all(
        any(target_os = "linux", target_os = "android"),
        not(any(
            target_arch = "mips",
            target_arch = "mips32r6",
            target_arch = "mips64",
            target_arch = "mips64r6",
            target_arch = "sparc",
            target_arch = "sparc64"
        ))
    ))]
    const SHARE_REFUSALS: &[i32] = &[95];

    /// Fixed (standard): `ENOTSUP` and `EOPNOTSUPP` on Linux for the MIPS processors.
    #[cfg(all(
        target_os = "linux",
        any(
            target_arch = "mips",
            target_arch = "mips32r6",
            target_arch = "mips64",
            target_arch = "mips64r6"
        )
    ))]
    const SHARE_REFUSALS: &[i32] = &[122];

    /// Fixed (standard): `ENOTSUP` and `EOPNOTSUPP` on Linux for the SPARC processors.
    #[cfg(all(
        target_os = "linux",
        any(target_arch = "sparc", target_arch = "sparc64")
    ))]
    const SHARE_REFUSALS: &[i32] = &[45];

    /// Fixed (standard): `ENOTSUP` (45), then `EOPNOTSUPP` (102), on Apple's systems.
    #[cfg(target_vendor = "apple")]
    const SHARE_REFUSALS: &[i32] = &[45, 102];

    /// Fixed (standard): `ENOTSUP` and `EOPNOTSUPP`, one number, on FreeBSD and DragonFly.
    #[cfg(any(target_os = "freebsd", target_os = "dragonfly"))]
    const SHARE_REFUSALS: &[i32] = &[45];

    /// Fixed (standard): `EOPNOTSUPP` (45), then `ENOTSUP` (86), on NetBSD.
    #[cfg(target_os = "netbsd")]
    const SHARE_REFUSALS: &[i32] = &[45, 86];

    /// Fixed (standard): `EOPNOTSUPP` (45), then `ENOTSUP` (91), on OpenBSD.
    #[cfg(target_os = "openbsd")]
    const SHARE_REFUSALS: &[i32] = &[45, 91];

    /// Fixed (standard): `ENOTSUP` (48), then `EOPNOTSUPP` (122), on illumos and Solaris.
    #[cfg(any(target_os = "illumos", target_os = "solaris"))]
    const SHARE_REFUSALS: &[i32] = &[48, 122];

    /// The other systems of the Unix family: no number of theirs is guarded here, as the engine
    /// names none of them a target.
    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_vendor = "apple",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "illumos",
        target_os = "solaris"
    )))]
    const SHARE_REFUSALS: &[i32] = &[];

    /// On every system of the Unix family, the "operation not supported" of a network share to a
    /// lock (SMB, AFP, NFS without its lock service) says that the disk keeps no lock: the standard
    /// library names `ENOTSUP` and `EOPNOTSUPP` unsupported. Kept should a toolchain name them
    /// otherwise: a share without locks would be taken for a failure of the disk, the preferences
    /// never written there.
    #[test]
    fn a_share_without_locks_is_told_on_every_unix() {
        for &code in SHARE_REFUSALS {
            let refused = std::io::Error::from_raw_os_error(code);
            assert_eq!(refused.kind(), std::io::ErrorKind::Unsupported, "{code}");
            assert!(keeps_no_lock(&refused), "{code}");
        }
    }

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

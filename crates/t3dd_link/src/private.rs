//! The private folder of the user (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.1): where the socket, the
//! announcement and the token live. It is checked at each start: the user's alone, in 0700,
//! never followed through a link; a fallback taken when the folder set is missing or its path
//! too long for a socket. The protection rests on the rights of the folder, the only portable
//! ones; the socket and the file of the token are made in 0600 too. Nothing is left behind:
//! the files of an endpoint go when it goes.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use t3dd_base::sync::MutexThroughPoison as _;

use crate::error::LinkError;

/// Fixed (format): the start of the names of the files of a host, followed by its process
/// number: short, so that the socket fits the address of the system (§9.4).
const HOST_FILE_PREFIX: &str = "h";
/// Fixed (format): the end of the name of the socket.
const SOCKET_SUFFIX: &str = ".sock";
/// Fixed (format): the end of the name of the announcement: a file of JSON.
const ANNOUNCEMENT_SUFFIX: &str = t3dd_base::JSON_EXTENSION;
/// Fixed (format): the end of the name of the file of a token: the host's, and the one of the
/// server of the tool.
pub const TOKEN_SUFFIX: &str = ".token";

for_systems! {
    shared_temporary {
        /// Fixed (format): the start of the name of the fallback folder, followed by the number
        /// of the user (§3.9.1).
        const FALLBACK_PREFIX: &str = "t3dd-";

        /// Fixed (standard): the folder of temporary files every user shares on the systems of
        /// Unix of a desktop or a server (macOS, Linux, the BSD), under which the fallback
        /// folder is made (§3.9.1). Android and the mobile systems of Apple give an application
        /// none it can write.
        const UNIX_TEMPORARY_ROOT: &str = "/tmp";

        /// The root of the fallback folder: the shared folder of temporary files.
        pub(crate) fn fallback_root() -> &'static Path {
            Path::new(UNIX_TEMPORARY_ROOT)
        }

        /// The fallback folder: `t3dd-<uid>` under `root`, on the systems of Unix of a desktop
        /// or a server.
        fn fallback_dir(root: &Path) -> Option<PathBuf> {
            let uid = crate::system::our_user();
            Some(root.join(format!("{FALLBACK_PREFIX}{uid}")))
        }
    }
    no_shared_temporary {
        /// The root of the fallback folder: none where the system gives no shared folder of
        /// temporary files an application can write.
        pub(crate) fn fallback_root() -> &'static Path {
            Path::new("")
        }

        /// The fallback folder: none on Windows, Android and the mobile systems of Apple, which
        /// give no shared folder of temporary files an application writes (§3.9.1: the module
        /// refuses to start, `link.no_private_dir`, until the private folder is set).
        fn fallback_dir(_root: &Path) -> Option<PathBuf> {
            None
        }
    }
}

/// Fixed (standard): the rights of the private folder, the user's alone (§9.4).
#[cfg(unix)]
const PRIVATE_DIR_MODE: u32 = 0o700;
/// Fixed (standard): the rights of the socket and of the files of the host (§9.4).
#[cfg(unix)]
pub(crate) const PRIVATE_FILE_MODE: u32 = 0o600;
/// Fixed (standard): the bits of the rights of the user, of its group and of the others; the
/// special bits aside, such as the one a folder takes from a parent shared by a group.
#[cfg(unix)]
const RIGHTS_MASK: u32 = 0o777;

/// The name of the file of the host of process `pid` that ends in `suffix`.
fn host_file_name(pid: u32, suffix: &str) -> String {
    format!("{HOST_FILE_PREFIX}{pid}{suffix}")
}

/// The name of the announcement of the host of process `pid` in its private folder: the file a
/// host writes and the tools read.
pub fn announcement_file_name(pid: u32) -> String {
    host_file_name(pid, ANNOUNCEMENT_SUFFIX)
}

/// The name of the file of the token of the host of process `pid` in its private folder.
pub fn token_file_name(pid: u32) -> String {
    host_file_name(pid, TOKEN_SUFFIX)
}

/// The paths of the files of one host in its private folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HostFiles {
    /// The private folder.
    pub(crate) dir: PathBuf,
    /// The socket of the Unix domain.
    pub(crate) socket: PathBuf,
    /// The announcement.
    pub(crate) announcement: PathBuf,
    /// The token.
    pub(crate) token: PathBuf,
}

impl HostFiles {
    /// The files of the process `pid` in `dir`.
    fn in_dir(dir: PathBuf, pid: u32) -> Self {
        Self {
            socket: dir.join(host_file_name(pid, SOCKET_SUFFIX)),
            announcement: dir.join(announcement_file_name(pid)),
            token: dir.join(token_file_name(pid)),
            dir,
        }
    }
}

/// The private folder to take, and the files of `pid` in it: the folder set when it is
/// given, can be made and its socket fits, the fallback under `fallback_root` otherwise.
/// `socket_fits` says whether the path of a socket fits the address of the system; it is not
/// asked when no socket of the Unix domain is made.
pub(crate) fn prepare(
    set: Option<&Path>,
    fallback_root: &Path,
    pid: u32,
    socket_fits: &dyn Fn(&Path) -> bool,
) -> Result<HostFiles, LinkError> {
    let mut longest = None;
    let why = match set {
        None => String::from("no private folder is set"),
        Some(set) => {
            let files = HostFiles::in_dir(set.to_path_buf(), pid);
            if !socket_fits(&files.socket) {
                longest = Some(files.socket);
                String::from("its path is too long for a socket")
            } else {
                match make_private(set) {
                    Ok(()) => return Ok(files),
                    // A folder that cannot be made, its parent missing for one: the fallback,
                    // the cause said.
                    Err(LinkError::Io { what, error }) => format!("{what}: {error}"),
                    Err(refused) => return Err(refused),
                }
            }
        }
    };
    let fallback = fallback_dir(fallback_root).ok_or(LinkError::NoPrivateDir)?;
    let files = HostFiles::in_dir(fallback, pid);
    if !socket_fits(&files.socket) {
        return Err(LinkError::SocketPathTooLong {
            path: longest.unwrap_or(files.socket),
        });
    }
    make_private(&files.dir)?;
    t3dd_journal::journal!(
        warn,
        crate::CHANNEL,
        "the private folder set is not taken ({}): the fallback {} is",
        why.as_str(),
        files.dir.to_string_lossy().as_ref()
    );
    Ok(files)
}

/// Makes `dir` in 0700 when it is missing, then checks that it is a folder of the user alone,
/// in 0700, not a link.
///
/// # Errors
///
/// The folder cannot be made or read, or it is not the user's alone.
#[cfg(unix)]
pub fn make_private(dir: &Path) -> Result<(), LinkError> {
    use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _};

    match fs::DirBuilder::new().mode(PRIVATE_DIR_MODE).create(dir) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(LinkError::io("making the private folder")(error)),
    }
    let refused = |why| LinkError::UnsafeDir {
        path: dir.to_path_buf(),
        why,
    };
    let meta = fs::symlink_metadata(dir).map_err(LinkError::io("reading the private folder"))?;
    if !meta.file_type().is_dir() {
        return Err(refused("it is not a folder"));
    }
    if meta.uid() != crate::system::our_user() {
        return Err(refused("another user owns it"));
    }
    if meta.mode() & RIGHTS_MASK != PRIVATE_DIR_MODE {
        return Err(refused("its rights are not 0700"));
    }
    Ok(())
}

/// Makes `dir` when it is missing: its protection is that of the profile of the user, which
/// nothing here reads (§3.9.1).
///
/// # Errors
///
/// The folder cannot be made.
#[cfg(not(unix))]
pub fn make_private(dir: &Path) -> Result<(), LinkError> {
    fs::create_dir_all(dir).map_err(LinkError::io("making the private folder"))
}

/// Writes `bytes` in a new file at `path`, readable by the user alone; a file left there by a
/// process gone with the same number is replaced.
///
/// # Errors
///
/// The file cannot be made, written or made to last; a file cut short is removed.
pub fn write_private_file(path: &Path, bytes: &[u8]) -> Result<(), LinkError> {
    remove_if_there(path).map_err(LinkError::io("removing an old file of the host"))?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(PRIVATE_FILE_MODE);
    }
    let file = options
        .open(path)
        .map_err(LinkError::io("making a file of the host"))?;
    fill_or_remove(path, file, bytes, fs::File::sync_all)
}

/// Writes `bytes` through `file`, made at `path`, then makes it last (`sync`); a file cut short,
/// the folder full for one, is closed and removed, never left to be read as a host's.
fn fill_or_remove<F: Write>(
    path: &Path,
    mut file: F,
    bytes: &[u8],
    sync: impl FnOnce(&F) -> io::Result<()>,
) -> Result<(), LinkError> {
    let written = file.write_all(bytes).and_then(|()| sync(&file));
    if written.is_err() {
        drop(file);
        let _removed = remove_if_there(path);
    }
    written.map_err(LinkError::io("writing a file of the host"))
}

/// Removes `path`; nothing when it is not there.
pub(crate) fn remove_if_there(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Which of the endpoints of this process holds each of its files, by the number of its
/// [`MadeFiles`]: their names say the process alone, and one endpoint may still end once the next
/// one serves.
static HOLDERS: Mutex<BTreeMap<PathBuf, u64>> = Mutex::new(BTreeMap::new());

/// The number the next [`MadeFiles`] takes.
static NEXT_HOLDER: AtomicU64 = AtomicU64::new(0);

/// The files of an endpoint, removed when it goes, whatever ends it; those another took meanwhile
/// stay.
#[derive(Debug)]
pub(crate) struct MadeFiles {
    paths: Vec<PathBuf>,
    holder: u64,
}

impl MadeFiles {
    /// No file yet.
    pub(crate) fn new() -> Self {
        Self {
            paths: Vec::new(),
            holder: NEXT_HOLDER.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// `path` is about to be made: it goes with the endpoint, and no more with one before.
    pub(crate) fn takes(&mut self, path: &Path) {
        HOLDERS.locked().insert(path.to_owned(), self.holder);
        self.paths.push(path.to_owned());
    }
}

impl Drop for MadeFiles {
    fn drop(&mut self) {
        // Held to the end: none is taken between the look and the removal.
        let mut holders = HOLDERS.locked();
        for path in self.paths.drain(..).rev() {
            if holders.get(&path) != Some(&self.holder) {
                continue;
            }
            holders.remove(&path);
            if let Err(error) = remove_if_there(&path) {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "a file of the host could not be removed: {}: {}",
                    path.to_string_lossy().as_ref(),
                    error.to_string().as_str()
                );
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;
    use t3dd_base::test_support::Outcome;

    use super::*;

    /// Every socket fits.
    fn fits(_path: &Path) -> bool {
        true
    }

    #[test]
    fn socket_dir_checked() -> Outcome {
        let scratch = crate::tests::new_folder("dir");
        // Missing: made in 0700, with the files of the host in it.
        let set = scratch.path().join(t3dd_user_folders::ENGINE_USER_FOLDER);
        let files = prepare(Some(&set), scratch.path(), 7, &fits)?;
        assert_eq!(files.dir, set);
        assert_eq!(
            fs::metadata(&set)?.permissions().mode() & RIGHTS_MASK,
            PRIVATE_DIR_MODE
        );
        assert!(files.socket.starts_with(&set) && files.token.starts_with(&set));
        // Too open: refused, never narrowed in silence.
        fs::set_permissions(&set, fs::Permissions::from_mode(0o755))?;
        let refused = prepare(Some(&set), scratch.path(), 7, &fits);
        assert!(
            matches!(refused, Err(LinkError::UnsafeDir { .. })),
            "{refused:?}"
        );
        // A file, or a link to a good folder: refused.
        let file = scratch.path().join("file");
        fs::write(&file, b"")?;
        assert!(matches!(
            prepare(Some(&file), scratch.path(), 7, &fits),
            Err(LinkError::UnsafeDir { .. })
        ));
        let good = scratch.path().join("good");
        make_private(&good)?;
        let link = scratch.path().join("link");
        std::os::unix::fs::symlink(&good, &link)?;
        assert!(matches!(
            prepare(Some(&link), scratch.path(), 7, &fits),
            Err(LinkError::UnsafeDir { .. })
        ));
        // A file of the host is the user's alone, and goes with what made it.
        let mut made = MadeFiles::new();
        let token = good.join(token_file_name(7));
        made.takes(&token);
        write_private_file(&token, b"a token of the test")?;
        assert_eq!(
            fs::metadata(&token)?.permissions().mode() & RIGHTS_MASK,
            PRIVATE_FILE_MODE
        );
        drop(made);
        assert!(!token.exists());
        Ok(())
    }

    /// An endpoint that ends once the next one of the process serves leaves its files. Fault
    /// caught: the files removed by their name alone, the next endpoint no longer found.
    #[test]
    fn an_endpoint_that_ends_late_leaves_the_files_of_the_next() -> Outcome {
        let scratch = crate::tests::new_folder("late");
        let token = scratch.path().join(token_file_name(7));
        let (mut before, mut next) = (MadeFiles::new(), MadeFiles::new());
        for made in [&mut before, &mut next] {
            made.takes(&token);
            write_private_file(&token, b"a token of the test")?;
        }
        drop(before);
        assert!(token.exists(), "the next one's");
        drop(next);
        assert!(!token.exists());
        Ok(())
    }

    for_systems! {
        shared_temporary {
            #[test]
            fn socket_path_too_long_falls_back() -> Outcome {
                let scratch = crate::tests::new_folder("long");
                let long = scratch
                    .path()
                    .join("a-folder-whose-name-is-far-too-long-for-the-address-of-a-socket");
                let room = scratch.path().as_os_str().len() + FALLBACK_PREFIX.len() + 32;
                let short = |path: &Path| path.as_os_str().len() <= room;
                let files = prepare(Some(&long), scratch.path(), 7, &short)?;
                let uid = nix::unistd::geteuid().as_raw();
                assert_eq!(
                    files.dir,
                    scratch.path().join(format!("{FALLBACK_PREFIX}{uid}"))
                );
                assert!(!long.exists());
                // The fallback too long as well: refused, naming the path set.
                let never = |_: &Path| false;
                match prepare(Some(&long), scratch.path(), 7, &never) {
                    Err(LinkError::SocketPathTooLong { path }) => assert!(path.starts_with(&long)),
                    other => return Err(format!("{other:?}").into()),
                }
                // No folder set: the fallback.
                assert_eq!(prepare(None, scratch.path(), 7, &fits)?.dir, files.dir);
                Ok(())
            }
        }
        no_shared_temporary {
            #[test]
            fn no_fallback_where_no_shared_temporary_folder_is() -> Outcome {
                let scratch = crate::tests::new_folder("mobile");
                // No folder set, or one that cannot be made: refused, said by its code.
                assert!(matches!(
                    prepare(None, fallback_root(), 7, &fits),
                    Err(LinkError::NoPrivateDir)
                ));
                let unmade = scratch
                    .path()
                    .join("missing")
                    .join(t3dd_user_folders::ENGINE_USER_FOLDER);
                assert!(matches!(
                    prepare(Some(&unmade), fallback_root(), 7, &fits),
                    Err(LinkError::NoPrivateDir)
                ));
                Ok(())
            }
        }
    }

    #[test]
    fn a_private_folder_keeps_its_special_bits() -> Outcome {
        let scratch = crate::tests::new_folder("setgid");
        let dir = scratch.path().join(t3dd_user_folders::ENGINE_USER_FOLDER);
        make_private(&dir)?;
        // The bit a folder takes from a parent of a group: still the user's alone.
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o2700))?;
        make_private(&dir)?;
        // A right of the group: refused.
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o2750))?;
        assert!(matches!(
            make_private(&dir),
            Err(LinkError::UnsafeDir { .. })
        ));
        Ok(())
    }

    /// A file that takes `left` bytes, then fails as a full folder does.
    struct FullAfter {
        file: fs::File,
        left: usize,
    }

    impl Write for FullAfter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.left == 0 {
                return Err(io::Error::other("the folder is full"));
            }
            let taken = bytes.len().min(self.left);
            self.left -= taken;
            self.file.write(&bytes[..taken])
        }

        fn flush(&mut self) -> io::Result<()> {
            self.file.flush()
        }
    }

    #[test]
    fn a_file_cut_short_is_removed() -> Outcome {
        let scratch = crate::tests::new_folder("cut");
        let path = scratch.path().join("h.token");
        let file = FullAfter {
            file: fs::File::create(&path)?,
            left: 4,
        };
        let written = fill_or_remove(&path, file, b"a text longer than four bytes", |full| {
            full.file.sync_all()
        });
        assert!(matches!(written, Err(LinkError::Io { .. })), "{written:?}");
        assert!(!path.exists());
        // Written whole, the file stays.
        write_private_file(&path, b"whole")?;
        assert_eq!(fs::read(&path)?, b"whole");
        Ok(())
    }
}

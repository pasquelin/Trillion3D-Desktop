//! How a command of this crate writes a file of the project. The rule of the commands is
//! that a write keeps the previous copy, and the command registry is the one that holds
//! that copy (`PersistCtx::replace_files`, docs/design/commandes.md §3.4.1): the `t3dd` tool
//! gives this crate a writer that goes through it. A file that must be new replaces nothing, and
//! has no copy to keep: the writer creates it, never over another ([`ProjectWriter::create_file`]).
//! This crate never writes a project file any other way.

use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use t3dd_base::EngineError;

use crate::error::io_failed;

/// What ends the name of the file a new one is written in before it takes its name.
const FRESH_SUFFIX: &str = ".t3dd-new";

/// Writes the files of a project, each replaced whole; the writer keeps the copy it
/// replaces. A command that writes several files writes them in the order it gives them.
pub trait ProjectWriter {
    /// Replaces the file at `path` by `bytes`, creating its directory if needed.
    fn replace_file(&mut self, path: &Path, bytes: &[u8]) -> Result<(), EngineError>;

    /// Creates the file at `path`, in a directory that exists, with `bytes`, whole from the moment
    /// it has its name. `false`, and nothing written, when anything has that name already, were it
    /// given during the call.
    fn create_file(&mut self, path: &Path, bytes: &[u8]) -> Result<bool, EngineError> {
        create_new(path, bytes, &|from, to| std::fs::hard_link(from, to))
            .map_err(|error| io_failed("create", path, &error))
    }
}

/// Creates the file at `path` with `bytes`: written aside, on the disk, then given its name by
/// `link`, which the system refuses when the name is taken. A disk without hard links takes the
/// name by an empty file, which the system refuses the same way, and the file written aside then
/// replaces it. Whether the file was created.
fn create_new(
    path: &Path,
    bytes: &[u8],
    link: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
) -> std::io::Result<bool> {
    let (mut file, fresh) = open_fresh(path)?;
    let created = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| {
            // Closed first: Windows renames no file open on every disk.
            drop(file);
            match link(&fresh, path) {
                Ok(()) => Ok(true),
                // A network share may answer an error for a link it made.
                Err(_) if has_two_names(&fresh) => Ok(true),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(false),
                Err(_) => take_name_then_replace(&fresh, path),
            }
        });
    // Gone already when it was renamed; left behind, it is the worst that happens.
    let _ = std::fs::remove_file(&fresh);
    created
}

/// Opens a file that did not exist, beside `path`, with its path.
fn open_fresh(path: &Path) -> std::io::Result<(File, PathBuf)> {
    /// The rank of the next file written aside by this process.
    static NEXT: AtomicU32 = AtomicU32::new(0);
    loop {
        let mut name = std::ffi::OsString::from(".");
        name.push(path.file_name().unwrap_or_default());
        // Relaxed: a number of its own, ordering nothing.
        let rank = NEXT.fetch_add(1, Ordering::Relaxed);
        name.push(format!(".{}-{rank}{FRESH_SUFFIX}", std::process::id()));
        let fresh = path.with_file_name(name);
        match File::create_new(&fresh) {
            Ok(file) => return Ok((file, fresh)),
            // Left by a process of the same number that stopped short: the next rank.
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
}

/// Whether the file at `fresh`, which had one name, has another.
#[cfg(unix)]
fn has_two_names(fresh: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(fresh).is_ok_and(|found| found.nlink() > 1)
}

/// Whether the file at `fresh`, which had one name, has another: not read on this system, whose
/// answer to a link is trusted.
#[cfg(not(unix))]
fn has_two_names(_fresh: &Path) -> bool {
    false
}

/// Takes the name `path` by an empty file, refused when the name is taken, then replaces that file
/// by the one at `fresh`. Cut between the two, it leaves the empty file, never a part of the bytes.
fn take_name_then_replace(fresh: &Path, path: &Path) -> std::io::Result<bool> {
    match File::create_new(path) {
        Ok(taken) => drop(taken),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => return Ok(false),
        Err(error) => return Err(error),
    }
    let still_empty =
        || std::fs::symlink_metadata(path).is_ok_and(|found| found.is_file() && found.len() == 0);
    // Written or replaced meanwhile by a program that did not look: it is that program's.
    if !still_empty() {
        return Ok(false);
    }
    match std::fs::rename(fresh, path) {
        Ok(()) => Ok(true),
        Err(error) => {
            if still_empty() {
                let _ = std::fs::remove_file(path);
            }
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::{Outcome, TestFolder};

    use super::*;

    /// How a file takes its name in a test.
    type Link = fn(&Path, &Path) -> std::io::Result<()>;

    /// The two ways a file takes its name: by a hard link, and on a disk that has none.
    const LINKS: [(&str, Link); 2] = [
        ("linked", |from, to| std::fs::hard_link(from, to)),
        ("without-links", |_, _| {
            Err(std::io::Error::from(ErrorKind::Unsupported))
        }),
    ];

    /// The names in `folder`, sorted.
    fn names(folder: &TestFolder) -> std::io::Result<Vec<String>> {
        let mut names = std::fs::read_dir(folder.path())?
            .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
            .collect::<std::io::Result<Vec<_>>>()?;
        names.sort();
        Ok(names)
    }

    #[test]
    fn a_new_file_is_whole_and_leaves_nothing_aside() -> Outcome {
        for (label, link) in LINKS {
            let folder = TestFolder::new(&format!("t3dd-project-new-{label}"));
            let at = folder.path().join("Cargo.toml");
            assert!(create_new(&at, b"whole", &link)?, "{label}");
            assert_eq!(std::fs::read(&at)?, b"whole", "{label}");
            assert_eq!(names(&folder)?, ["Cargo.toml"], "{label}");
        }
        Ok(())
    }

    /// A file that takes the name once the new one is written aside is kept (fault planted: a
    /// rename in place of the link, and of the empty file).
    #[test]
    fn a_file_that_appears_before_the_name_is_taken_is_kept() -> Outcome {
        for (label, link) in LINKS {
            let folder = TestFolder::new(&format!("t3dd-project-appears-{label}"));
            let at = folder.path().join("Cargo.toml");
            let appears = |from: &Path, to: &Path| {
                std::fs::write(to, "another")?;
                link(from, to)
            };
            assert!(!create_new(&at, b"whole", &appears)?, "{label}");
            assert_eq!(std::fs::read(&at)?, b"another", "{label}");
            assert_eq!(names(&folder)?, ["Cargo.toml"], "{label}");
        }
        Ok(())
    }

    /// A link broken has the name: nothing is written through it, nor over it.
    #[cfg(unix)]
    #[test]
    fn a_broken_link_is_kept() -> Outcome {
        for (label, link) in LINKS {
            let folder = TestFolder::new(&format!("t3dd-project-broken-{label}"));
            let at = folder.path().join("Cargo.toml");
            std::os::unix::fs::symlink("nowhere", &at)?;
            assert!(!create_new(&at, b"whole", &link)?, "{label}");
            assert_eq!(names(&folder)?, ["Cargo.toml"], "{label}");
            assert_eq!(std::fs::read_link(&at)?, Path::new("nowhere"), "{label}");
        }
        Ok(())
    }

    /// A share that made the link and answers that the name is taken: the file is created.
    #[cfg(unix)]
    #[test]
    fn a_link_made_and_said_refused_is_made() -> Outcome {
        let folder = TestFolder::new("t3dd-project-said-refused");
        let at = folder.path().join("Cargo.toml");
        let lies = |from: &Path, to: &Path| {
            std::fs::hard_link(from, to)?;
            Err(std::io::Error::from(ErrorKind::AlreadyExists))
        };
        assert!(create_new(&at, b"whole", &lies)?);
        assert_eq!(std::fs::read(&at)?, b"whole");
        assert_eq!(names(&folder)?, ["Cargo.toml"]);
        Ok(())
    }
}

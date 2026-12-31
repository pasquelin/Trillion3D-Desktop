//! How a command of this crate writes a file of the project. The rule of the commands is
//! that a write keeps the previous copy, and the command registry is the one that holds
//! that copy (`PersistCtx::replace_files`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md §3.4.1): the `t3dd` tool
//! gives this crate a writer that goes through it. A file that must be new replaces nothing, and
//! has no copy to keep: the writer creates it, never over another ([`ProjectWriter::create_file`]).
//! This crate never writes a project file any other way.

use std::fs::{File, OpenOptions};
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

    /// Creates the file at `path`, in a directory that exists, with `bytes`: whole from the moment
    /// it has its name, where the disk can name a file already written without replacing another.
    /// `false`, and nothing written, when anything has that name already, were it given during the
    /// call.
    fn create_file(&mut self, path: &Path, bytes: &[u8]) -> Result<bool, EngineError> {
        create_new(path, bytes, &NAMING).map_err(|error| io_failed("create", path, &error))
    }
}

/// A way to give its name to the file written aside, the first path, refused when the name, the
/// second, is taken.
type Naming<'a> = &'a dyn Fn(&Path, &Path) -> std::io::Result<()>;

/// Fixed (structure): the ways of the system, in the order tried: a hard link, then, on a disk
/// without links, a rename that replaces nothing.
const NAMING: [Naming<'static>; 2] = [&|from, to| std::fs::hard_link(from, to), &rename_new];

/// Renames `from` to `to`, refused when the name is taken.
#[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android"))]
fn rename_new(from: &Path, to: &Path) -> std::io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    Ok(renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE)?)
}

/// This system has no rename that replaces nothing, or none that safe code reaches.
#[cfg(not(any(target_vendor = "apple", target_os = "linux", target_os = "android")))]
fn rename_new(_from: &Path, _to: &Path) -> std::io::Result<()> {
    Err(ErrorKind::Unsupported.into())
}

/// Creates the file at `path` with `bytes`: written aside, on the disk, then given its name by the
/// first of `ways` the disk knows. On a disk that knows none, the file is created under its name and
/// written there. Whether the file was created.
fn create_new(path: &Path, bytes: &[u8], ways: &[Naming<'_>]) -> std::io::Result<bool> {
    let (mut file, fresh) = open_fresh(path)?;
    let created = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| {
            // Closed first: Windows renames no file open on every disk.
            drop(file);
            for give_name in ways {
                match give_name(&fresh, path) {
                    Ok(()) => return Ok(true),
                    // A network share may answer an error for a link it made.
                    Err(_) if has_two_names(&fresh) => return Ok(true),
                    Err(error) if error.kind() == ErrorKind::AlreadyExists => return Ok(false),
                    Err(_) => {}
                }
            }
            create_in_place(path, bytes)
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

/// Creates the file at `path`, refused when the name is taken, and writes `bytes` in that very file:
/// nothing is ever put in the place of another file. Cut meanwhile, it leaves a part of the bytes.
fn create_in_place(path: &Path, bytes: &[u8]) -> std::io::Result<bool> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        /// Fixed (standard): no other program opens the file before it is closed.
        const SHARED_WITH_NONE: u32 = 0;
        options.share_mode(SHARED_WITH_NONE);
    }
    match options.open(path) {
        Ok(file) => fill(file, path, bytes),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error),
    }
}

/// Writes `bytes` in `file`, just created at `path`; `false`, and nothing written, when another
/// program wrote in it already. A write that fails takes the file back, as long as it holds nothing
/// but the part written.
fn fill(mut file: File, path: &Path, bytes: &[u8]) -> std::io::Result<bool> {
    if file.metadata()?.len() != 0 {
        return Ok(false);
    }
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if written.is_err() && std::fs::read(path).is_ok_and(|held| bytes.starts_with(&held)) {
        let _ = std::fs::remove_file(path);
    }
    written.map(|()| true)
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::{Outcome, TestFolder};

    use super::*;

    /// A disk that knows no such way.
    const UNKNOWN: Naming<'static> = &|_, _| Err(ErrorKind::Unsupported.into());

    /// The ways a file takes its name: a hard link, a rename on a disk without links, and neither.
    const DISKS: [(&str, [Naming<'static>; 2]); 3] = [
        ("linked", NAMING),
        ("renamed", [UNKNOWN, NAMING[1]]),
        ("in-place", [UNKNOWN, UNKNOWN]),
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
        for (label, ways) in DISKS {
            let folder = TestFolder::new(&format!("t3dd-project-new-{label}"));
            let at = folder.path().join("Cargo.toml");
            assert!(create_new(&at, b"whole", &ways)?, "{label}");
            assert_eq!(std::fs::read(&at)?, b"whole", "{label}");
            assert_eq!(names(&folder)?, ["Cargo.toml"], "{label}");
        }
        Ok(())
    }

    /// A file that takes the name once the new one is written aside is kept (fault planted: a
    /// rename that replaces, and a file opened whether it is there or not).
    #[test]
    fn a_file_that_appears_before_the_name_is_taken_is_kept() -> Outcome {
        for (label, ways) in DISKS {
            let folder = TestFolder::new(&format!("t3dd-project-appears-{label}"));
            let at = folder.path().join("Cargo.toml");
            let appears = |from: &Path, to: &Path| {
                std::fs::write(to, "another")?;
                ways[0](from, to)
            };
            assert!(!create_new(&at, b"whole", &[&appears, ways[1]])?, "{label}");
            assert_eq!(std::fs::read(&at)?, b"another", "{label}");
            assert_eq!(names(&folder)?, ["Cargo.toml"], "{label}");
        }
        Ok(())
    }

    /// A link broken has the name: nothing is written through it, nor over it.
    #[cfg(unix)]
    #[test]
    fn a_broken_link_is_kept() -> Outcome {
        for (label, ways) in DISKS {
            let folder = TestFolder::new(&format!("t3dd-project-broken-{label}"));
            let at = folder.path().join("Cargo.toml");
            std::os::unix::fs::symlink("nowhere", &at)?;
            assert!(!create_new(&at, b"whole", &ways)?, "{label}");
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
        assert!(create_new(&at, b"whole", &[&lies])?);
        assert_eq!(std::fs::read(&at)?, b"whole");
        assert_eq!(names(&folder)?, ["Cargo.toml"]);
        Ok(())
    }

    /// The system renames without replacing, where the crate says it does (fault planted: the way
    /// answered unknown, every file then written in place).
    #[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android"))]
    #[test]
    fn a_rename_takes_a_free_name_alone() -> Outcome {
        let folder = TestFolder::new("t3dd-project-rename");
        let [from, to] = ["from", "to"].map(|name| folder.path().join(name));
        std::fs::write(&from, "first")?;
        rename_new(&from, &to)?;
        std::fs::write(&from, "second")?;
        let refused = rename_new(&from, &to).map_err(|error| error.kind());
        assert_eq!(refused, Err(ErrorKind::AlreadyExists));
        assert_eq!(std::fs::read(&to)?, b"first");
        Ok(())
    }

    /// A program that writes in the file just created, before the creation does, keeps its text.
    #[test]
    fn a_text_written_in_the_new_file_is_kept() -> Outcome {
        let folder = TestFolder::new("t3dd-project-written-first");
        let at = folder.path().join("Cargo.toml");
        let file = File::create_new(&at)?;
        std::fs::write(&at, "another")?;
        assert!(!fill(file, &at, b"whole")?);
        assert_eq!(std::fs::read(&at)?, b"another");
        Ok(())
    }

    /// A write that fails leaves no file, and never removes the text of another program: a handle
    /// that only reads refuses the write.
    #[test]
    fn a_write_in_place_that_fails_takes_its_file_back() -> Outcome {
        let folder = TestFolder::new("t3dd-project-fails-in-place");
        let at = folder.path().join("Cargo.toml");
        std::fs::write(&at, "")?;
        assert!(fill(File::open(&at)?, &at, b"whole").is_err());
        assert!(!at.exists());
        std::fs::write(&at, "")?;
        let read_only = File::open(&at)?;
        std::fs::remove_file(&at)?;
        std::fs::write(&at, "another")?;
        assert!(fill(read_only, &at, b"whole").is_err());
        assert_eq!(std::fs::read(&at)?, b"another");
        Ok(())
    }
}

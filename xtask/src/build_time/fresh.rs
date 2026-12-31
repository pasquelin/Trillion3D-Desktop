//! The measure `fresh-tree`: the first build of a working tree just made, at a path of its
//! own, as a new working tree of git is, after an untimed preparation its seed chooses. It
//! tells whether a cache shared between working trees makes their first build faster:
//!
//! - `none`: nothing; the reference, an empty build directory;
//! - `clone:<directory>`: the build directory of a tree already built, copied into the new
//!   tree before its build. The standard library copies a file by cloning it where the file
//!   system clones (APFS on the systems of Apple), and by copying it elsewhere;
//! - `wrapper`: a compiler wrapper with a cache (`build.rustc-wrapper`, given among the
//!   arguments of Cargo or by its variables), whose cache the priming build filled.
//!
//! Each trial copies the workspace to a new path, prepares it, times its build, then deletes
//! it (unless the directory of the measure is kept). What a trial compiled is read, outside
//! the clock, from its log: the packages Cargo says it compiles. With the seed `none`, a
//! trial must compile every package the priming build compiled.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::builder::{Builder, Built, Unit};
use super::layout::remove_if_present;
use super::result::{Compiled, Trial, Trials};
use super::{Progress, TRIAL_STEP, announce, announce_trial, trial_name, unexpected};
use crate::error::{Error, Result};
use crate::provenance::without_home;
use crate::words::action;

/// The name of the seed that prepares nothing.
const SEED_NONE: &str = "none";
/// What starts the seed that clones a build directory; the directory follows.
const SEED_CLONE_PREFIX: &str = "clone:";
/// The name of the seed of a compiler wrapper with a cache.
const SEED_WRAPPER: &str = "wrapper";

/// What prepares each tree of the measure `fresh-tree`, untimed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seed {
    /// Nothing: an empty build directory.
    None,
    /// The build directory of a tree already built, copied into the new tree.
    Clone(PathBuf),
    /// A compiler wrapper with a cache, filled by the priming build.
    Wrapper,
}

impl Seed {
    /// The names of the seeds, for the help: `none`, `clone:<dir>`, `wrapper`.
    pub fn names() -> String {
        format!("{SEED_NONE}|{SEED_CLONE_PREFIX}<dir>|{SEED_WRAPPER}")
    }

    /// The seed written `text`; `None` when it names none.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            SEED_NONE => Some(Self::None),
            SEED_WRAPPER => Some(Self::Wrapper),
            _ => text
                .strip_prefix(SEED_CLONE_PREFIX)
                .filter(|directory| !directory.is_empty())
                .map(|directory| Self::Clone(PathBuf::from(directory))),
        }
    }

    /// The seed as a command line and a result write it, the home directory `home` written as
    /// a label.
    pub fn written(&self, home: Option<&Path>) -> String {
        match self {
            Self::None => SEED_NONE.to_owned(),
            Self::Wrapper => SEED_WRAPPER.to_owned(),
            Self::Clone(directory) => format!(
                "{SEED_CLONE_PREFIX}{}",
                without_home(&directory.to_string_lossy(), home)
            ),
        }
    }

    /// Refuses, before anything is built, a seed that cannot prepare a tree: a directory to
    /// clone that is not one, or that holds a directory of the measure or lies in one
    /// (`measure_directories`, resolved: what a run deletes when it starts, and where its
    /// trees go, which a copy would copy into itself); a wrapper that Cargo is not given
    /// (`wrapped` says whether it runs the compiler through one, [`super::conditions`]).
    pub(super) fn check(&self, wrapped: bool, measure_directories: &[PathBuf]) -> Result<()> {
        match self {
            Self::None => Ok(()),
            Self::Clone(directory) => {
                let written = || format!("{SEED_CLONE_PREFIX}{}", directory.display());
                let source = fs::canonicalize(directory)
                    .ok()
                    .filter(|source| source.is_dir());
                let Some(source) = source else {
                    return Err(Error::Usage(format!(
                        "the seed `{}` names no directory: name the build directory of a tree \
                         already built",
                        written()
                    )));
                };
                match measure_directories
                    .iter()
                    .find(|measure| source.starts_with(measure) || measure.starts_with(&source))
                {
                    Some(measure) => Err(Error::Usage(format!(
                        "the seed `{}` holds the directory of the measure, or lies in it ({}): \
                         the measure deletes that directory when it starts, and makes its \
                         trees there; name a build directory elsewhere",
                        written(),
                        measure.display()
                    ))),
                    None => Ok(()),
                }
            }
            Self::Wrapper => {
                if wrapped {
                    Ok(())
                } else {
                    Err(Error::Usage(format!(
                        "the seed `{SEED_WRAPPER}` needs a compiler wrapper: give it to Cargo ({})",
                        super::conditions::WRAPPER_PLACES
                    )))
                }
            }
        }
    }
}

/// Runs the trials of the measure `fresh-tree`, after the priming build that listed `units`.
pub(super) fn trials(
    builder: &Builder<'_>,
    units: &[Unit],
    progress: &mut Progress<'_>,
) -> Result<Trials> {
    let layout = builder.layout;
    let options = builder.options;
    let packages: BTreeSet<&str> = units.iter().map(|unit| unit.package.as_str()).collect();
    let count = options.trials;
    Trials::run(count, |index| {
        let tree = layout.fresh_tree(index);
        let directory = layout.trial_directory(&tree);
        // A trial at a path of its own: what an interrupted run left there goes first. Its
        // tree is the copy of the workspace the measure made once, copied again: the working
        // tree is not listed anew at each trial.
        remove_if_present(&directory)?;
        copy_directory(
            &layout.path(&layout.snapshot),
            &layout.path(&tree.workspace),
        )?;
        if let Seed::Clone(source) = &options.seed {
            let copied = copy_directory(source, &layout.path(&tree.target))?;
            announce(
                progress,
                format_args!(
                    "{TRIAL_STEP} {index}: cloned {copied} files of the build directory (not timed)"
                ),
            )?;
        }
        let Built {
            duration,
            compiled,
            waited,
        } = builder.timed_build(index, &tree)?;
        if options.seed == Seed::None {
            let missing: Vec<&str> = packages
                .iter()
                .filter(|package| !compiled.contains(**package))
                .copied()
                .collect();
            if !missing.is_empty() {
                return Err(unexpected(
                    &trial_name(index),
                    format!(
                        "the first build of a tree with no seed compiles every package, and it \
                         did not compile {}",
                        missing.join(", ")
                    ),
                ));
            }
        }
        if !options.keep_build_directory {
            remove_if_present(&directory)?;
        }
        announce_trial(progress, index, count, duration, waited.as_deref())?;
        Ok(Trial {
            duration,
            compiled: Compiled::Packages(compiled.into_iter().collect()),
            waited_for_cargo: waited.is_some(),
        })
    })
}

/// Copies the directory `source` and everything under it to `destination`, which must not
/// exist yet, file by file: the standard library clones each file where the file system does.
/// Gives the number of files copied.
fn copy_directory(source: &Path, destination: &Path) -> Result<usize> {
    fs::create_dir_all(destination).map_err(Error::io(action::CREATE_DIRECTORY, destination))?;
    let mut copied = 0;
    let mut pending = vec![(source.to_path_buf(), destination.to_path_buf())];
    while let Some((from, to)) = pending.pop() {
        for entry in fs::read_dir(&from).map_err(Error::io(action::READ_DIRECTORY, &from))? {
            let entry = entry.map_err(Error::io(action::READ_DIRECTORY, &from))?;
            let path = entry.path();
            let target = to.join(entry.file_name());
            let kind = entry
                .file_type()
                .map_err(Error::io(action::INSPECT, &path))?;
            if kind.is_dir() {
                fs::create_dir(&target).map_err(Error::io(action::CREATE_DIRECTORY, &target))?;
                pending.push((path, target));
            } else if kind.is_file() {
                fs::copy(&path, &target).map_err(Error::io(action::COPY, &path))?;
                copied += 1;
            } else {
                copy_link(&path, &target)?;
            }
        }
    }
    Ok(copied)
}

/// Copies the link `path` as a link.
#[cfg(unix)]
fn copy_link(path: &Path, target: &Path) -> Result<()> {
    let points_to = fs::read_link(path).map_err(Error::io(action::READ_LINK, path))?;
    std::os::unix::fs::symlink(points_to, target).map_err(Error::io(action::LINK, target))
}

/// Copies the link `path` as a link: Windows makes a link to a folder and a link to a file
/// apart, told by what the link leads to (a link that leads nowhere is copied as a link to a
/// file). Making a link may need a right of the user there (the developer mode).
#[cfg(windows)]
fn copy_link(path: &Path, target: &Path) -> Result<()> {
    let points_to = fs::read_link(path).map_err(Error::io(action::READ_LINK, path))?;
    let to_a_folder = fs::metadata(path).is_ok_and(|metadata| metadata.is_dir());
    let made = if to_a_folder {
        std::os::windows::fs::symlink_dir(points_to, target)
    } else {
        std::os::windows::fs::symlink_file(points_to, target)
    };
    made.map_err(Error::io(action::LINK, target))
}

/// A link of a build directory cannot be copied as a link here.
#[cfg(not(any(unix, windows)))]
fn copy_link(path: &Path, _target: &Path) -> Result<()> {
    Err(Error::io(action::COPY, path)(std::io::Error::from(
        std::io::ErrorKind::Unsupported,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_time::layout::TARGET_DIRECTORY;
    use crate::test_support::TemporaryDirectory;
    use crate::workspace::DEFAULT_BUILD_FOLDER;

    #[test]
    fn reads_and_writes_each_seed() {
        assert_eq!(Seed::parse("none"), Some(Seed::None));
        assert_eq!(Seed::parse("wrapper"), Some(Seed::Wrapper));
        assert_eq!(
            Seed::parse("clone:/b/target"),
            Some(Seed::Clone(PathBuf::from("/b/target")))
        );
        for refused in ["", "clone:", "clone", "Wrapper", "copy:/b"] {
            assert_eq!(Seed::parse(refused), None, "{refused}");
        }
        let ann = format!("{}/ann", crate::test_support::users_folder());
        let home = Path::new(&ann);
        assert_eq!(
            Seed::Clone(PathBuf::from(format!("{ann}/t"))).written(Some(home)),
            "clone:<home>/t"
        );
        assert_eq!(Seed::None.written(Some(home)), "none");
    }

    #[test]
    fn refuses_a_seed_that_cannot_prepare_a_tree() -> Result<()> {
        let directory = TemporaryDirectory::create("seed-check");
        directory.write("elsewhere/built/x", "");
        let measure = format!("{DEFAULT_BUILD_FOLDER}/build/fresh-tree");
        let trial_build = format!("{measure}/fresh/1/{TARGET_DIRECTORY}");
        directory.write(&format!("{trial_build}/x"), "");
        let resolved =
            fs::canonicalize(directory.path()).map_err(Error::io(action::RESOLVE, "x"))?;
        let measures = [
            resolved.join(&measure),
            resolved.join(format!("{measure}.deleting")),
        ];
        let check = |seed: Seed| seed.check(false, &measures);
        assert!(check(Seed::None).is_ok());
        assert!(check(Seed::Clone(directory.path().join("elsewhere/built"))).is_ok());
        assert!(matches!(
            check(Seed::Clone(directory.path().join("absent"))),
            Err(Error::Usage(_))
        ));
        assert!(matches!(
            check(Seed::Clone(directory.path().join("elsewhere/built/x"))),
            Err(Error::Usage(_))
        ));
        // A directory that holds the measure's, or lies in it, by any name of it.
        for holding in [
            directory.path().join(DEFAULT_BUILD_FOLDER),
            directory
                .path()
                .join(format!("{DEFAULT_BUILD_FOLDER}/build/../build/fresh-tree")),
            directory.path().join(&trial_build),
        ] {
            assert!(
                matches!(check(Seed::Clone(holding.clone())), Err(Error::Usage(message)) if message.contains("directory of the measure")),
                "{}",
                holding.display()
            );
        }
        assert!(matches!(check(Seed::Wrapper), Err(Error::Usage(_))));
        assert!(Seed::Wrapper.check(true, &measures).is_ok());
        Ok(())
    }

    #[test]
    fn copies_a_build_directory_file_by_file() -> Result<()> {
        let directory = TemporaryDirectory::create("seed-clone");
        directory.write("built/debug/deps/libbase.rlib", "base");
        directory.write("built/debug/.fingerprint/base/hash", "1");
        directory.write("built/CACHEDIR.TAG", "tag");
        let copied = copy_directory(
            &directory.path().join("built"),
            &directory.path().join("tree/target"),
        )?;
        assert_eq!(copied, 3);
        assert_eq!(
            directory.read("tree/target/debug/deps/libbase.rlib")?,
            "base"
        );
        assert_eq!(directory.read("tree/target/CACHEDIR.TAG")?, "tag");
        Ok(())
    }
}

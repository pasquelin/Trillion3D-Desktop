//! Where a measure works: its directories, and the copy of the workspace it builds.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{DEFAULT_BUILD_SUBDIRECTORY, Options};
use crate::error::{Error, Result};
use crate::process;
use crate::provenance;
use crate::workspace::Workspace;

/// File that marks a directory as created by a measure. Only a directory that holds it,
/// or an empty one, is ever taken over.
const MARKER_FILE: &str = ".xtask-build-time";

/// What the marker file says to whoever opens it.
const MARKER_TEXT: &str = "Created by `cargo xtask build-time`. This directory is deleted \
                           when the measure starts again.\n";

/// File that tells git to ignore the directory of a measure, wherever it is placed: git
/// neither walks it when the workspace is copied nor counts it as a change of the tree.
const IGNORE_FILE: &str = ".gitignore";

/// What the ignore file says: everything in the directory, itself included.
const IGNORE_TEXT: &str = "*\n";

/// Directory, in the directory of a measure, of the copy of the workspace.
const SNAPSHOT_DIRECTORY: &str = "workspace";

/// Directory, in the directory of a measure, where the measured builds put their files.
const TARGET_DIRECTORY: &str = "target";

/// Directory, in the directory of a measure, of what each build printed.
const LOG_DIRECTORY: &str = "logs";

/// Root manifest of a workspace.
const ROOT_MANIFEST: &str = "Cargo.toml";

/// An existing path, written relative to the workspace root when it lies under it and as
/// given otherwise: the form used on command lines and in results, which do not carry the
/// place of the checkout on the machine when they can avoid it.
///
/// The two are compared resolved, so that a symbolic link or a `..` on the way does not
/// hide that one holds the other. The resolved forms serve the comparison only.
fn relative_to_root(root: &Path, path: &Path) -> Result<PathBuf> {
    let resolved_root = fs::canonicalize(root).map_err(Error::io("resolve", root))?;
    let resolved = fs::canonicalize(path).map_err(Error::io("resolve", path))?;
    Ok(match resolved.strip_prefix(&resolved_root) {
        Ok(relative) => relative.to_path_buf(),
        Err(_) => path.to_path_buf(),
    })
}

/// The text of a path, which results and command lines carry as text.
pub(super) fn text_of(path: &Path) -> Result<&str> {
    path.to_str().ok_or_else(|| Error::NotUtf8 {
        origin: format!("the path `{}`", path.display()),
    })
}

/// Where the result goes, in the form [`relative_to_root`] gives.
///
/// The directory of the file is created now: a measure that cannot write its result
/// fails before it starts, not after its last trial.
pub(super) fn locate_output(root: &Path, start: &Path, output: &Path) -> Result<PathBuf> {
    let output = start.join(output);
    let (Some(parent), Some(name)) = (output.parent(), output.file_name()) else {
        return Err(Error::Usage(format!(
            "--output `{}` does not name a file",
            output.display()
        )));
    };
    fs::create_dir_all(parent).map_err(Error::io("create directory", parent))?;
    Ok(relative_to_root(root, parent)?.join(name))
}

/// Where a measure works. Every path is in the form [`relative_to_root`] gives: joined to
/// the workspace root, it is the place on disk.
#[derive(Debug)]
pub(super) struct Layout {
    /// The directory given by `--build-dir`, shared by the three measures.
    pub(super) build: PathBuf,
    /// The directory of this measure: everything below is the measure's own.
    pub(super) measure: PathBuf,
    /// The copy of the workspace.
    pub(super) snapshot: PathBuf,
    /// The root manifest of the copy.
    pub(super) manifest: PathBuf,
    /// Where the measured builds put their files.
    pub(super) target: PathBuf,
    /// What each build printed.
    pub(super) logs: PathBuf,
}

impl Layout {
    /// Decides where the measure works, and creates the directory shared by the measures.
    pub(super) fn locate(workspace: &Workspace, start: &Path, options: &Options) -> Result<Self> {
        let build = match &options.build_directory {
            Some(directory) => start.join(directory),
            None => workspace.target_directory.join(DEFAULT_BUILD_SUBDIRECTORY),
        };
        fs::create_dir_all(&build).map_err(Error::io("create directory", &build))?;
        let build = relative_to_root(&workspace.root, &build)?;
        if build.as_os_str().is_empty() {
            return Err(Error::Usage(
                "--build-dir cannot be the workspace root: name a directory of its own".to_owned(),
            ));
        }
        text_of(&build)?;
        let measure = build.join(options.measure.name());
        let snapshot = measure.join(SNAPSHOT_DIRECTORY);
        Ok(Self {
            manifest: snapshot.join(ROOT_MANIFEST),
            target: measure.join(TARGET_DIRECTORY),
            logs: measure.join(LOG_DIRECTORY),
            snapshot,
            measure,
            build,
        })
    }

    /// Makes the directory of the measure exist and hold nothing but its marker and the
    /// file that has git ignore it.
    ///
    /// What a previous run left there is deleted. A directory that is not empty and does
    /// not hold the marker was not created by a measure: it is left alone, and the
    /// measure stops.
    pub(super) fn claim(&self, root: &Path) -> Result<()> {
        let directory = root.join(&self.measure);
        let marker = directory.join(MARKER_FILE);
        match fs::read_dir(&directory) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(Error::io("read directory", &directory)(error)),
            Ok(mut entries) => {
                if marker.is_file() {
                    fs::remove_dir_all(&directory).map_err(Error::io("delete", &directory))?;
                } else if entries.next().is_some() {
                    return Err(Error::ForeignDirectory { path: directory });
                }
            }
        }
        let logs = root.join(&self.logs);
        fs::create_dir_all(&logs).map_err(Error::io("create directory", &logs))?;
        let ignore = directory.join(IGNORE_FILE);
        fs::write(&ignore, IGNORE_TEXT).map_err(Error::io("write", &ignore))?;
        fs::write(&marker, MARKER_TEXT).map_err(Error::io("write", &marker))
    }

    /// Copies the workspace into the directory of the measure: every file git tracks or
    /// would track, as it is in the working tree. Returns the number of files copied.
    ///
    /// Ignored files are left out: what the workspace needs to build is what a fresh
    /// checkout holds. The copy is what the measure builds and modifies; the working tree
    /// is only read.
    pub(super) fn snapshot(&self, root: &Path) -> Result<usize> {
        let listing = process::capture(provenance::git(root).args([
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
        ]))?;
        let destination_root = root.join(&self.snapshot);
        let mut created = BTreeSet::new();
        let mut copied = 0;
        for relative in listing
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(Path::new)
        {
            // A build directory placed in the tree copies nothing of itself. Git ignores
            // what a measure created; this also leaves out what it did not create.
            if relative.starts_with(&self.build) {
                continue;
            }
            let source = root.join(relative);
            match fs::symlink_metadata(&source) {
                // Tracked, and deleted from the working tree: the copy does without it too.
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(Error::io("inspect", &source)(error)),
                Ok(metadata) if metadata.is_file() => {}
                Ok(_) => {
                    return Err(Error::UnsupportedEntry {
                        path: relative.to_path_buf(),
                    });
                }
            }
            let destination = destination_root.join(relative);
            if let Some(parent) = destination.parent()
                && !created.contains(parent)
            {
                fs::create_dir_all(parent).map_err(Error::io("create directory", parent))?;
                created.insert(parent.to_path_buf());
            }
            fs::copy(&source, &destination).map_err(Error::io("copy", &source))?;
            copied += 1;
        }
        Ok(copied)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_time::Measure;
    use crate::build_time::fixture::{commit, fixture, options};
    use crate::test_support::TemporaryDirectory;

    /// A workspace that exists only as its description: enough to place a layout.
    fn described(directory: &TemporaryDirectory) -> Workspace {
        Workspace {
            root: directory.path().to_path_buf(),
            target_directory: directory.path().join("target"),
            members: Vec::new(),
        }
    }

    #[test]
    fn places_a_measure_under_the_target_directory_by_default() -> Result<()> {
        let directory = TemporaryDirectory::create("layout-default")?;
        let layout = Layout::locate(
            &described(&directory),
            directory.path(),
            &options(Measure::Cold),
        )?;
        assert_eq!(
            layout.build,
            Path::new("target").join(DEFAULT_BUILD_SUBDIRECTORY)
        );
        assert_eq!(layout.measure, layout.build.join("cold"));
        assert_eq!(
            layout.manifest,
            layout.measure.join("workspace").join("Cargo.toml")
        );
        assert_eq!(layout.target, layout.measure.join("target"));
        assert!(directory.path().join(&layout.build).is_dir());
        Ok(())
    }

    #[test]
    fn writes_a_build_directory_relative_to_the_root_only_when_it_is_under_it() -> Result<()> {
        let directory = TemporaryDirectory::create("layout-relative")?;
        directory.write("root/sub/.keep", "")?;
        let workspace = Workspace {
            root: directory.path().join("root"),
            target_directory: directory.path().join("root/target"),
            members: Vec::new(),
        };
        let start = directory.path().join("root/sub");
        let locate = |build: &str| {
            let mut options = options(Measure::NoChange);
            options.build_directory = Some(PathBuf::from(build));
            Layout::locate(&workspace, &start, &options)
        };

        // Relative to where the tool was started, and through a `..`.
        assert_eq!(locate("measures")?.build, Path::new("sub").join("measures"));
        assert_eq!(locate("../measures")?.build, Path::new("measures"));
        // Outside the root: as given.
        let outside = directory.path().join("outside");
        let outside = outside.to_string_lossy();
        assert_eq!(locate(&outside)?.build, Path::new(outside.as_ref()));
        // The root itself cannot be the build directory.
        assert!(matches!(locate(".."), Err(Error::Usage(_))));
        Ok(())
    }

    #[test]
    fn takes_over_only_what_a_measure_created() -> Result<()> {
        let directory = TemporaryDirectory::create("layout-claim")?;
        let root = directory.path();
        let layout = Layout::locate(&described(&directory), root, &options(Measure::Cold))?;
        let measure = root.join(&layout.measure);

        // A directory that does not exist is created, with its marker.
        layout.claim(root)?;
        assert!(measure.join(MARKER_FILE).is_file());
        let ignore = measure.join(IGNORE_FILE);
        let ignore = fs::read_to_string(&ignore).map_err(Error::io("read", &ignore))?;
        assert_eq!(ignore, IGNORE_TEXT);
        assert!(root.join(&layout.logs).is_dir());

        // What a previous run left is deleted.
        fs::write(measure.join("left-over"), "").map_err(Error::io("write", &measure))?;
        layout.claim(root)?;
        assert!(!measure.join("left-over").exists());
        assert!(measure.join(MARKER_FILE).is_file());

        // An empty directory is taken over.
        fs::remove_dir_all(&measure).map_err(Error::io("delete", &measure))?;
        fs::create_dir(&measure).map_err(Error::io("create directory", &measure))?;
        layout.claim(root)?;
        assert!(measure.join(MARKER_FILE).is_file());

        // A directory that holds something and no marker is left alone.
        fs::remove_file(measure.join(MARKER_FILE)).map_err(Error::io("delete", &measure))?;
        assert!(matches!(
            layout.claim(root),
            Err(Error::ForeignDirectory { .. })
        ));
        assert!(root.join(&layout.logs).is_dir());
        Ok(())
    }

    #[test]
    fn locates_the_output_and_creates_its_directory() -> Result<()> {
        let directory = TemporaryDirectory::create("layout-output")?;
        let root = directory.path();
        let output = locate_output(root, root, Path::new("results/P0/cold.json"))?;
        assert_eq!(output, Path::new("results").join("P0").join("cold.json"));
        assert!(root.join("results/P0").is_dir());
        assert!(matches!(
            locate_output(root, root, Path::new("results/..")),
            Err(Error::Usage(_))
        ));
        Ok(())
    }

    #[test]
    fn copies_what_git_tracks_or_would_track() -> Result<()> {
        let directory = fixture("snapshot")?;
        let root = directory.path();
        directory.write("notes/removed.txt", "tracked, then deleted")?;
        commit(&directory)?;
        let removed = root.join("notes/removed.txt");
        fs::remove_file(&removed).map_err(Error::io("delete", &removed))?;
        directory.write("notes/untracked.txt", "kept")?;
        directory.write("target/ignored.txt", "left out")?;
        directory.write("measures/cold/old.txt", "a previous measure, in the tree")?;

        let mut options = options(Measure::Cold);
        options.build_directory = Some(PathBuf::from("measures"));
        let layout = Layout::locate(&Workspace::load(root)?, root, &options)?;
        let copied = layout.snapshot(root)?;

        let copy = root.join(&layout.snapshot);
        // .gitignore, the root manifest, three crate manifests, three sources and the note.
        assert_eq!(copied, 9);
        assert_eq!(
            directory.read("measures/cold/workspace/notes/untracked.txt")?,
            "kept"
        );
        assert!(copy.join("crates/leaf/src/lib.rs").is_file());
        assert!(!copy.join("target").exists(), "an ignored file was copied");
        assert!(
            !copy.join("measures").exists(),
            "the build directory copied itself"
        );
        assert!(
            !copy.join("notes/removed.txt").exists(),
            "a deleted file was copied"
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn refuses_what_is_not_a_regular_file() -> Result<()> {
        let directory = fixture("snapshot-link")?;
        let root = directory.path();
        let link = root.join("link.rs");
        std::os::unix::fs::symlink("crates/leaf/src/lib.rs", &link)
            .map_err(Error::io("link", &link))?;
        commit(&directory)?;

        let layout = Layout::locate(&Workspace::load(root)?, root, &options(Measure::Cold))?;
        match layout.snapshot(root) {
            Err(Error::UnsupportedEntry { path }) => assert_eq!(path, Path::new("link.rs")),
            other => panic!("expected an unsupported entry, got {other:?}"),
        }
        Ok(())
    }
}

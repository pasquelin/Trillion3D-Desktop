//! Where a measure works: its directories, the copy of the workspace it builds, the lock
//! that keeps two runs apart, and the file its result goes to.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::process as system_process;

use super::{DEFAULT_BUILD_SUBDIRECTORY, Options};
use crate::cli::{BUILD_DIR_OPTION, OUTPUT_OPTION};
use crate::error::{Error, Result};
use crate::process;
use crate::workspace::Workspace;

/// File that marks a directory as created by a measure. Only a directory that holds it,
/// or an empty one, is ever taken over. It is written first and deleted last.
const MARKER_FILE: &str = ".xtask-build-time";

/// What the marker file says to whoever opens it.
const MARKER_TEXT: &str = "Created by `cargo xtask build-time`. This directory is deleted \
                           when the measure starts again.\n";

/// File that tells git to ignore the build directory, wherever it is placed: git neither
/// walks it when the workspace is copied nor counts it as a change of the tree.
const IGNORE_FILE: &str = ".gitignore";

/// What the ignore file says: everything in the directory, itself included.
const IGNORE_TEXT: &str = "*\n";

/// File of the build directory that a run holds locked for as long as it runs.
const LOCK_FILE: &str = ".xtask-build-time.lock";

/// What is added to the name of the directory of a measure that is being deleted: the
/// directory is first renamed, so that an interrupted deletion leaves a directory under
/// this name, marker included, which the next run removes.
const DELETION_SUFFIX: &str = ".deleting";

/// What starts the name of the file a result is written to before it takes its place.
const PARTIAL_RESULT_PREFIX: &str = ".partial-";

/// Directory, in the directory of a measure, of the copy of the workspace.
const SNAPSHOT_DIRECTORY: &str = "workspace";

/// Directory, in the directory of a measure, where the measured builds put their files.
const TARGET_DIRECTORY: &str = "target";

/// Directory, in the directory of a measure, of what each build printed.
const LOG_DIRECTORY: &str = "logs";

/// Root manifest of a workspace.
const ROOT_MANIFEST: &str = "Cargo.toml";

/// The git command that lists, NUL-separated, every file git tracks or would track: what
/// a copy of the workspace holds, and what a build directory must not hold.
const LIST_WORKSPACE_FILES: [&str; 5] = [
    "ls-files",
    "--cached",
    "--others",
    "--exclude-standard",
    "-z",
];

/// The text of a path, which results and command lines carry as text.
pub(super) fn text_of(path: &Path) -> Result<&str> {
    path.to_str().ok_or_else(|| Error::NotUtf8 {
        origin: format!("the path `{}`", path.display()),
    })
}

/// `path` resolved: the longest part of it that exists, with symbolic links and `..`
/// resolved, followed by the rest, which must be plain names.
fn resolve(path: &Path) -> Result<PathBuf> {
    for existing in path.ancestors() {
        let Ok(resolved) = fs::canonicalize(existing) else {
            continue;
        };
        let rest = path.strip_prefix(existing).unwrap_or(Path::new(""));
        if !rest
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
        {
            return Err(Error::Usage(format!(
                "`{}` goes through `..` below a directory that does not exist",
                path.display()
            )));
        }
        return Ok(resolved.join(rest));
    }
    Err(Error::Usage(format!(
        "`{}` is not under a directory that exists",
        path.display()
    )))
}

/// `path` as results and command lines write it: relative to the workspace root when it
/// lies under it, as given otherwise, so that they do not carry the place of the checkout
/// on the machine when they can avoid it. Both are compared resolved, so that a symbolic
/// link or a `..` on the way does not hide that one holds the other.
fn shown(resolved_root: &Path, path: &Path, resolved: &Path) -> PathBuf {
    match resolved.strip_prefix(resolved_root) {
        Ok(relative) => relative.to_path_buf(),
        Err(_) => path.to_path_buf(),
    }
}

/// Removes a directory created by a measure, its marker last: whatever stops the removal
/// leaves a directory that still says who created it, or an empty one.
fn remove_marker_last(directory: &Path) -> Result<()> {
    let entries = fs::read_dir(directory).map_err(Error::io("read directory", directory))?;
    for entry in entries {
        let entry = entry.map_err(Error::io("read directory", directory))?;
        if entry.file_name() == MARKER_FILE {
            continue;
        }
        let path = entry.path();
        let is_directory = entry
            .file_type()
            .map_err(Error::io("inspect", &path))?
            .is_dir();
        if is_directory {
            fs::remove_dir_all(&path).map_err(Error::io("delete", &path))?;
        } else {
            fs::remove_file(&path).map_err(Error::io("delete", &path))?;
        }
    }
    let marker = directory.join(MARKER_FILE);
    match fs::remove_file(&marker) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            return Err(Error::io("delete", &marker)(error));
        }
        _ => {}
    }
    fs::remove_dir(directory).map_err(Error::io("delete", directory))
}

/// Deletes a directory and what it holds, when it exists.
pub(super) fn remove_if_present(directory: &Path) -> Result<()> {
    match fs::remove_dir_all(directory) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(Error::io("delete", directory)(error))
        }
        _ => Ok(()),
    }
}

/// What stands where a measure wants a directory of its own.
enum Occupant {
    /// Nothing.
    Absent,
    /// An empty directory.
    Empty,
    /// A directory a measure created: it holds the marker.
    Measure,
    /// A directory that holds files and no marker.
    Foreign,
}

impl Occupant {
    fn of(directory: &Path) -> Result<Self> {
        match fs::read_dir(directory) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::Absent),
            Err(error) => Err(Error::io("read directory", directory)(error)),
            Ok(mut entries) => Ok(if directory.join(MARKER_FILE).is_file() {
                Self::Measure
            } else if entries.next().is_none() {
                Self::Empty
            } else {
                Self::Foreign
            }),
        }
    }
}

/// Where the result of a measure goes.
#[derive(Debug)]
pub(super) struct Output {
    /// The file, as the tool reaches it.
    file: PathBuf,
    /// The file, as messages write it.
    pub(super) shown: PathBuf,
}

impl Output {
    /// Makes the directory of the file exist.
    pub(super) fn prepare(&self) -> Result<()> {
        match self.file.parent() {
            Some(parent) => {
                fs::create_dir_all(parent).map_err(Error::io("create directory", parent))
            }
            None => Ok(()),
        }
    }

    /// Writes `text` to the file at once: it is written beside it, then takes its place,
    /// so that the file holds either what it held or the whole of `text`.
    pub(super) fn write(&self, text: &str) -> Result<()> {
        let mut name = OsString::from(PARTIAL_RESULT_PREFIX);
        name.push(system_process::id().to_string());
        name.push("-");
        name.push(self.file.file_name().unwrap_or_default());
        let partial = self.file.with_file_name(name);
        let written = fs::write(&partial, text)
            .map_err(Error::io("write", &partial))
            .and_then(|()| {
                fs::rename(&partial, &self.file).map_err(Error::io("replace", &self.file))
            });
        if written.is_err() {
            // What was written aside is of no use; a file that cannot be removed is left
            // to the error, which says what went wrong.
            let _ = fs::remove_file(&partial);
        }
        written
    }
}

/// Where a measure works.
///
/// Paths are kept in the form results and command lines write them: relative to the
/// workspace root when they lie under it. The layout gives the places on disk itself.
#[derive(Debug)]
pub(super) struct Layout {
    /// The workspace root, as Cargo names it: every build runs from there.
    root: PathBuf,
    /// The workspace root, resolved.
    resolved_root: PathBuf,
    /// The build directory, resolved.
    resolved_build: PathBuf,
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
    /// Decides where the measure works, and makes the build directory exist, ignored by
    /// git.
    ///
    /// A build directory under which git tracks or lists files is refused: what a measure
    /// creates there is deleted when it ends, and a copy of the workspace would leave out
    /// what lies there.
    pub(super) fn locate(workspace: &Workspace, start: &Path, options: &Options) -> Result<Self> {
        let root = workspace.root.clone();
        let resolved_root = fs::canonicalize(&root).map_err(Error::io("resolve", &root))?;
        let given = match &options.build_directory {
            Some(directory) => start.join(directory),
            None => workspace.target_directory.join(DEFAULT_BUILD_SUBDIRECTORY),
        };
        fs::create_dir_all(&given).map_err(Error::io("create directory", &given))?;
        let resolved_build = fs::canonicalize(&given).map_err(Error::io("resolve", &given))?;
        let build = shown(&resolved_root, &given, &resolved_build);
        if build.as_os_str().is_empty() {
            return Err(Error::Usage(format!(
                "{BUILD_DIR_OPTION} cannot be the workspace root: name a directory of its own"
            )));
        }
        text_of(&build)?;
        if build.is_relative() {
            let listing = process::capture(
                process::git(&root)
                    .args(LIST_WORKSPACE_FILES)
                    .arg("--")
                    .arg(&build),
            )?;
            if let Some(file) = listing.split('\0').find(|file| !file.is_empty()) {
                return Err(Error::BuildDirectoryHoldsSources {
                    directory: build,
                    file: file.to_owned(),
                });
            }
        }
        let ignore = resolved_build.join(IGNORE_FILE);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&ignore)
        {
            Ok(mut file) => file
                .write_all(IGNORE_TEXT.as_bytes())
                .map_err(Error::io("write", &ignore))?,
            // An ignore file already there is kept: it is the user's, or a previous run's.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(Error::io("create", &ignore)(error)),
        }

        let measure = build.join(options.measure.name());
        let snapshot = measure.join(SNAPSHOT_DIRECTORY);
        Ok(Self {
            manifest: snapshot.join(ROOT_MANIFEST),
            target: measure.join(TARGET_DIRECTORY),
            logs: measure.join(LOG_DIRECTORY),
            snapshot,
            measure,
            build,
            root,
            resolved_root,
            resolved_build,
        })
    }

    /// The workspace root, as Cargo names it.
    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    /// The place on disk of a path of the layout.
    pub(super) fn path(&self, relative: &Path) -> PathBuf {
        self.root.join(relative)
    }

    /// Where the result goes, checked before anything is built: a result that cannot be
    /// written there would be lost after the last trial.
    ///
    /// Refused: a path that names no file, an existing directory, and a file inside the
    /// build directory, which a measure deletes. Nothing is created.
    pub(super) fn locate_output(&self, start: &Path, output: &Path) -> Result<Output> {
        let file = start.join(output);
        let refuse = |reason: &str| {
            Err(Error::Usage(format!(
                "{OUTPUT_OPTION} `{}` {reason}",
                output.display()
            )))
        };
        if output.as_os_str().is_empty() || file.file_name().is_none() {
            return refuse("does not name a file");
        }
        let resolved = resolve(&file)?;
        if resolved.is_dir() {
            return refuse("is a directory: name a file");
        }
        if resolved.starts_with(&self.resolved_build) {
            return refuse(
                "lies in the build directory, which a measure deletes: write the result \
                 elsewhere",
            );
        }
        Ok(Output {
            shown: shown(&self.resolved_root, &file, &resolved),
            file,
        })
    }

    /// Locks the build directory for as long as the returned file is open: a second run
    /// on the same build directory is refused, instead of deleting what the first one is
    /// building. The system releases the lock when the process ends, however it ends.
    pub(super) fn lock(&self) -> Result<File> {
        let path = self.resolved_build.join(LOCK_FILE);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(Error::io("open", &path))?;
        match file.try_lock() {
            Ok(()) => Ok(file),
            Err(TryLockError::WouldBlock) => Err(Error::BuildDirectoryInUse { lock: path }),
            Err(TryLockError::Error(error)) => Err(Error::io("lock", &path)(error)),
        }
    }

    /// The name under which the directory of the measure is deleted.
    fn deletion_path(&self) -> PathBuf {
        let mut path = self.path(&self.measure).into_os_string();
        path.push(DELETION_SUFFIX);
        path.into()
    }

    /// Makes the directory of the measure exist and hold nothing but its marker and the
    /// directory of the logs.
    ///
    /// What a previous run left there is deleted, and so is what an interrupted deletion
    /// left. A directory that is not empty and does not hold the marker was not created by
    /// a measure: it is left alone, and the measure stops. The marker is written before
    /// anything else.
    pub(super) fn claim(&self) -> Result<()> {
        let deleting = self.deletion_path();
        match Occupant::of(&deleting)? {
            Occupant::Absent => {}
            Occupant::Empty | Occupant::Measure => remove_marker_last(&deleting)?,
            Occupant::Foreign => return Err(Error::ForeignDirectory { path: deleting }),
        }
        let directory = self.path(&self.measure);
        match Occupant::of(&directory)? {
            Occupant::Absent | Occupant::Empty => {}
            Occupant::Measure => self.release()?,
            Occupant::Foreign => return Err(Error::ForeignDirectory { path: directory }),
        }
        fs::create_dir_all(&directory).map_err(Error::io("create directory", &directory))?;
        let marker = directory.join(MARKER_FILE);
        fs::write(&marker, MARKER_TEXT).map_err(Error::io("write", &marker))?;
        let logs = self.path(&self.logs);
        fs::create_dir_all(&logs).map_err(Error::io("create directory", &logs))
    }

    /// Deletes the directory of the measure: the counterpart of [`Layout::claim`].
    ///
    /// The directory is first renamed, at once and with its marker: from then on, a run
    /// may claim the directory of the measure afresh, and what an interruption leaves
    /// under the other name is cleared by the next claim.
    pub(super) fn release(&self) -> Result<()> {
        let directory = self.path(&self.measure);
        let deleting = self.deletion_path();
        fs::rename(&directory, &deleting).map_err(Error::io("rename", &directory))?;
        remove_marker_last(&deleting)
    }

    /// Deletes what a measure that failed built and copied, and keeps its marker and its
    /// logs, which say why it failed.
    pub(super) fn discard_builds(&self) -> Result<()> {
        remove_if_present(&self.path(&self.snapshot))?;
        remove_if_present(&self.path(&self.target))
    }

    /// Copies the workspace into the directory of the measure: every file git tracks or
    /// would track, as it is in the working tree. Returns the number of files copied.
    ///
    /// Ignored files are left out: what the workspace needs to build is what a fresh
    /// checkout holds. The build directory is among them, ignored by the file its creation
    /// wrote. The copy is what the measure builds and modifies; the working tree is only
    /// read.
    pub(super) fn snapshot(&self) -> Result<usize> {
        let listing = process::capture(process::git(&self.root).args(LIST_WORKSPACE_FILES))?;
        let destination_root = self.path(&self.snapshot);
        let mut created = BTreeSet::new();
        let mut copied = 0;
        for relative in listing
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(Path::new)
        {
            let source = self.root.join(relative);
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
    use crate::build_time::fixture::{fixture, options};
    use crate::test_support::{self, TemporaryDirectory};

    /// A workspace that exists only as its description: enough to place a layout. Its
    /// directory is a repository, as every workspace a measure runs on.
    fn described(directory: &TemporaryDirectory) -> Result<Workspace> {
        directory.write("README", "")?;
        test_support::commit(directory)?;
        Ok(Workspace::new(
            directory.path().to_path_buf(),
            directory.path().join("target"),
            Vec::new(),
            Vec::new(),
        ))
    }

    #[test]
    fn places_a_measure_under_the_target_directory_by_default() -> Result<()> {
        let directory = TemporaryDirectory::create("layout-default")?;
        let layout = Layout::locate(
            &described(&directory)?,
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
        assert!(layout.path(&layout.build).is_dir());
        // Git ignores the build directory, and with it everything a measure puts there.
        assert_eq!(
            directory.read("target/xtask/build-time/.gitignore")?,
            IGNORE_TEXT
        );
        assert!(crate::provenance::tree_changes(directory.path())?.is_empty());
        Ok(())
    }

    #[test]
    fn writes_a_build_directory_relative_to_the_root_only_when_it_is_under_it() -> Result<()> {
        let directory = TemporaryDirectory::create("layout-relative")?;
        let root = TemporaryDirectory::create("layout-relative-root")?;
        let workspace = described(&root)?;
        let start = root.path().join("sub");
        fs::create_dir_all(&start).map_err(Error::io("create directory", &start))?;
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
    fn refuses_a_build_directory_that_holds_sources() -> Result<()> {
        let directory = fixture("layout-sources")?;
        let root = directory.path();
        let workspace = Workspace::load(root)?;
        let mut options = options(Measure::Cold);
        options.build_directory = Some(PathBuf::from("crates"));
        match Layout::locate(&workspace, root, &options) {
            Err(Error::BuildDirectoryHoldsSources { directory, file }) => {
                assert_eq!(directory, Path::new("crates"));
                assert!(file.starts_with("crates/"), "{file}");
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
        // Nothing was written among the sources.
        assert!(!root.join("crates").join(IGNORE_FILE).exists());

        // A file git would list, not yet tracked, is refused too.
        directory.write("notes/draft.txt", "")?;
        options.build_directory = Some(PathBuf::from("notes"));
        assert!(matches!(
            Layout::locate(&workspace, root, &options),
            Err(Error::BuildDirectoryHoldsSources { .. })
        ));
        Ok(())
    }

    #[test]
    fn takes_over_only_what_a_measure_created() -> Result<()> {
        let directory = TemporaryDirectory::create("layout-claim")?;
        let root = directory.path();
        let layout = Layout::locate(&described(&directory)?, root, &options(Measure::Cold))?;
        let measure = layout.path(&layout.measure);

        // A directory that does not exist is created, with its marker.
        layout.claim()?;
        assert!(measure.join(MARKER_FILE).is_file());
        assert!(layout.path(&layout.logs).is_dir());

        // What a previous run left is deleted.
        fs::write(measure.join("left-over"), "").map_err(Error::io("write", &measure))?;
        layout.claim()?;
        assert!(!measure.join("left-over").exists());
        assert!(measure.join(MARKER_FILE).is_file());

        // An empty directory is taken over.
        layout.release()?;
        assert!(!measure.exists());
        fs::create_dir(&measure).map_err(Error::io("create directory", &measure))?;
        layout.claim()?;
        assert!(measure.join(MARKER_FILE).is_file());

        // A directory that holds something and no marker is left alone.
        fs::remove_file(measure.join(MARKER_FILE)).map_err(Error::io("delete", &measure))?;
        assert!(matches!(
            layout.claim(),
            Err(Error::ForeignDirectory { .. })
        ));
        assert!(layout.path(&layout.logs).is_dir());
        Ok(())
    }

    #[test]
    fn clears_what_an_interrupted_deletion_left() -> Result<()> {
        let directory = TemporaryDirectory::create("layout-interrupted")?;
        let root = directory.path();
        let layout = Layout::locate(&described(&directory)?, root, &options(Measure::Cold))?;
        let measure = layout.path(&layout.measure);
        let deleting = layout.deletion_path();

        // A deletion stopped after the rename: the directory, marker included, under the
        // other name.
        layout.claim()?;
        fs::write(measure.join("big"), "").map_err(Error::io("write", &measure))?;
        fs::rename(&measure, &deleting).map_err(Error::io("rename", &measure))?;
        layout.claim()?;
        assert!(!deleting.exists());
        assert!(measure.join(MARKER_FILE).is_file());

        // A deletion stopped once the marker went: only an empty directory is left.
        fs::rename(&measure, &deleting).map_err(Error::io("rename", &measure))?;
        remove_if_present(&deleting.join(LOG_DIRECTORY))?;
        fs::remove_file(deleting.join(MARKER_FILE)).map_err(Error::io("delete", &deleting))?;
        layout.claim()?;
        assert!(!deleting.exists());

        // The marker goes last: removing everything else first leaves it in place.
        fs::write(measure.join("a"), "").map_err(Error::io("write", &measure))?;
        remove_marker_last(&measure)?;
        assert!(!measure.exists());

        // Under the other name, a directory a measure did not create is left alone.
        directory.write("target/xtask/build-time/cold.deleting/mine", "")?;
        assert!(matches!(
            layout.claim(),
            Err(Error::ForeignDirectory { .. })
        ));
        Ok(())
    }

    #[test]
    fn keeps_two_runs_apart() -> Result<()> {
        let directory = TemporaryDirectory::create("layout-lock")?;
        let layout = Layout::locate(
            &described(&directory)?,
            directory.path(),
            &options(Measure::Cold),
        )?;
        let held = layout.lock()?;
        match layout.lock() {
            Err(Error::BuildDirectoryInUse { lock }) => {
                assert!(lock.ends_with(LOCK_FILE), "{}", lock.display());
            }
            other => panic!("expected the lock to be held, got {other:?}"),
        }
        // Released explicitly: a process another test is starting at this moment may
        // share the open file for an instant, and closing it alone would not release it.
        held.unlock().map_err(Error::io("unlock", LOCK_FILE))?;
        layout.lock().map(drop)
    }

    #[test]
    fn checks_the_output_before_anything_is_built() -> Result<()> {
        let directory = TemporaryDirectory::create("layout-output")?;
        let root = directory.path();
        let layout = Layout::locate(&described(&directory)?, root, &options(Measure::Cold))?;

        let output = layout.locate_output(root, Path::new("results/P0/cold.json"))?;
        assert_eq!(
            output.shown,
            Path::new("results").join("P0").join("cold.json")
        );
        // Nothing is created until the measure is about to run.
        assert!(!root.join("results").exists());
        output.prepare()?;
        assert!(root.join("results/P0").is_dir());
        output.write("{}\n")?;
        output.write("{\"a\": 1}\n")?;
        assert_eq!(directory.read("results/P0/cold.json")?, "{\"a\": 1}\n");
        let left: Vec<_> = fs::read_dir(root.join("results/P0"))
            .map_err(Error::io("read directory", root))?
            .collect();
        assert_eq!(left.len(), 1, "a partial file was left");

        for refused in [
            "results/..",
            "",
            "results",
            "target/xtask/build-time/cold/result.json",
            "target/xtask/build-time/result.json",
        ] {
            assert!(
                matches!(
                    layout.locate_output(root, Path::new(refused)),
                    Err(Error::Usage(_))
                ),
                "`{refused}` should be refused"
            );
        }
        Ok(())
    }

    #[test]
    fn copies_what_git_tracks_or_would_track() -> Result<()> {
        let directory = fixture("snapshot")?;
        let root = directory.path();
        directory.write("notes/removed.txt", "tracked, then deleted")?;
        test_support::commit(&directory)?;
        let removed = root.join("notes/removed.txt");
        fs::remove_file(&removed).map_err(Error::io("delete", &removed))?;
        directory.write("notes/untracked.txt", "kept")?;
        directory.write("target/ignored.txt", "left out")?;

        let mut options = options(Measure::Cold);
        options.build_directory = Some(PathBuf::from("measures"));
        let layout = Layout::locate(&Workspace::load(root)?, root, &options)?;
        layout.claim()?;
        directory.write("measures/cold/old.txt", "a previous measure, in the tree")?;
        let copied = layout.snapshot()?;

        let copy = layout.path(&layout.snapshot);
        // .gitignore, the root manifest, four crate manifests, four sources and the note.
        assert_eq!(copied, 11);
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
        test_support::commit(&directory)?;

        let layout = Layout::locate(&Workspace::load(root)?, root, &options(Measure::Cold))?;
        match layout.snapshot() {
            Err(Error::UnsupportedEntry { path }) => assert_eq!(path, Path::new("link.rs")),
            other => panic!("expected an unsupported entry, got {other:?}"),
        }
        Ok(())
    }
}

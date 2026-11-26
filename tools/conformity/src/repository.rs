//! The files of the repository the check reads: those git follows and those it would follow
//! (`git ls-files`, the ignored files left out), each read once, when a section first needs
//! it.
//!
//! A symbolic link git follows is a file of its own: the check refuses it and never reads
//! through it. A link git does not follow (the one the command of `prep-maths` makes) is
//! neither read nor refused. A file git follows that is gone from the disk is not read.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use crate::CheckError;

/// The mode git gives a symbolic link.
const LINK_MODE: &str = "120000";

/// The mode git gives a commit of another repository (a submodule): no file of this one.
const SUBMODULE_MODE: &str = "160000";

/// One file of the repository.
pub struct File {
    /// Its path, relative to the root, `/` between its parts.
    pub path: String,
    /// Its content as text, what is not UTF-8 replaced, read the first time it is asked for;
    /// `None` when it cannot be read.
    content: OnceLock<Option<String>>,
}

impl File {
    /// The name of the file, its last part.
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    /// The extension of its name, after its last `.`, if it has one (a name that starts with
    /// its only `.` has the rest as its extension: `.cpp` is a C++ file).
    pub fn extension(&self) -> Option<&str> {
        let name = self.name();
        name.rfind('.').and_then(|at| name.get(at + 1..))
    }

    /// Whether the file lies under the folder `folder` (written without its last `/`).
    pub fn under(&self, folder: &str) -> bool {
        self.path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
    }
}

/// The files of a repository.
pub struct Repository {
    /// Its root.
    pub root: PathBuf,
    /// Its files, sorted by path.
    pub files: Vec<File>,
    /// The symbolic links git follows, sorted by path.
    pub tracked_links: Vec<String>,
}

impl Repository {
    /// The files of the repository at `root`: what `git ls-files` lists there.
    pub fn open(root: &Path) -> Result<Self, CheckError> {
        let followed = git(root, &["ls-files", "-z", "--stage"])?;
        let others = git(root, &["ls-files", "-z", "--others", "--exclude-standard"])?;
        let mut paths = Vec::new();
        let mut tracked_links = Vec::new();
        for record in followed.split('\0').filter(|record| !record.is_empty()) {
            // `<mode> <object> <stage>\t<path>`.
            let Some((stage, path)) = record.split_once('\t') else {
                continue;
            };
            let mode = stage.split(' ').next().unwrap_or_default();
            if mode == LINK_MODE {
                tracked_links.push(path.to_owned());
            } else if mode != SUBMODULE_MODE {
                paths.push(path.to_owned());
            }
        }
        for path in others.split('\0').filter(|path| !path.is_empty()) {
            // A link git does not follow is not read.
            let is_link = fs::symlink_metadata(root.join(path))
                .is_ok_and(|metadata| metadata.file_type().is_symlink());
            if !is_link {
                paths.push(path.to_owned());
            }
        }
        paths.sort();
        paths.dedup();
        tracked_links.sort();
        tracked_links.dedup();
        // A file gone from the disk, or a folder of another repository, is not a file to read.
        let files = paths
            .into_iter()
            .filter(|path| root.join(path).is_file())
            .map(|path| File {
                path,
                content: OnceLock::new(),
            })
            .collect();
        Ok(Self {
            root: root.to_path_buf(),
            files,
            tracked_links,
        })
    }

    /// The content of `file` as text, read and decoded once, with what is not UTF-8 replaced;
    /// `None` when it cannot be read.
    pub fn text<'r>(&'r self, file: &'r File) -> Option<&'r str> {
        file.content
            .get_or_init(|| {
                fs::read(self.root.join(&file.path)).ok().map(|bytes| {
                    String::from_utf8(bytes).unwrap_or_else(|error| {
                        String::from_utf8_lossy(error.as_bytes()).into_owned()
                    })
                })
            })
            .as_deref()
    }

    /// The file at `path`, relative to the root, if the repository lists it.
    pub fn file(&self, path: &str) -> Option<&File> {
        self.files
            .binary_search_by(|file| file.path.as_str().cmp(path))
            .ok()
            .and_then(|at| self.files.get(at))
    }
}

/// The root of the repository that holds `start`: what `git rev-parse --show-toplevel` says.
pub fn root_of(start: &Path) -> Result<PathBuf, CheckError> {
    let top = git(start, &["rev-parse", "--show-toplevel"])?;
    Ok(PathBuf::from(top.trim_end_matches(['\n', '\r'])))
}

/// What `git <arguments>` writes, run in `folder`.
fn git(folder: &Path, arguments: &[&str]) -> Result<String, CheckError> {
    let output = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(arguments)
        .output()
        .map_err(|error| CheckError::new(format!("cannot run git: {error}")))?;
    if !output.status.success() {
        return Err(CheckError::new(format!(
            "git {} failed in {}: {}",
            arguments.join(" "),
            folder.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    String::from_utf8(output.stdout)
        .map_err(|_| CheckError::new(format!("git {} wrote no UTF-8 text", arguments.join(" "))))
}

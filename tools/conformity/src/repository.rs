//! The files of the repository the check reads: those git follows and those it would follow
//! (`git ls-files`, the ignored files left out). The list keeps their paths only: the pass of the
//! check reads each file once, gives it to every section that reads it, then lets it go
//! (`docs/design/workspace.md`, amendment 15, point 9).
//!
//! A symbolic link git follows is a file of its own: the check refuses it and never reads
//! through it, nor through a link that has taken the place of a file git follows, which a
//! `git add` would follow. A link git does not follow (the one the command of `prep-maths`
//! makes) is neither read nor refused. A file git follows that is gone from the disk is not
//! read.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::CheckError;

/// The mode git gives a symbolic link.
const LINK_MODE: &str = "120000";

/// The mode git gives a commit of another repository (a submodule): no file of this one.
const SUBMODULE_MODE: &str = "160000";

/// One file of the repository.
pub struct File {
    /// Its path, relative to the root, `/` between its parts.
    pub path: String,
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

/// One file read: its bytes decoded as text, what is not UTF-8 replaced, and the fingerprint
/// of its bytes when it was asked for.
pub struct Content {
    /// The text.
    pub text: String,
    /// The fingerprint of the bytes ([`crate::fingerprint`]).
    pub fingerprint: Option<u64>,
}

/// What git says of a path it lists.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Listed {
    /// A file git follows.
    Followed,
    /// A symbolic link git follows.
    FollowedLink,
    /// A file git would follow, not ignored.
    Unfollowed,
}

/// The files of a repository.
pub struct Repository {
    /// Its root.
    pub root: PathBuf,
    /// Its files, sorted by path.
    pub files: Vec<File>,
    /// The symbolic links git follows, or that have taken the place of a file it follows,
    /// sorted by path.
    pub tracked_links: Vec<String>,
    /// How many times a file was read from the disk: each file at most once, which a test
    /// checks.
    #[cfg(test)]
    readings: AtomicUsize,
}

impl Repository {
    /// The files of the repository at `root`: what `git ls-files` lists there.
    pub fn open(root: &Path) -> Result<Self, CheckError> {
        let followed = git(root, &["ls-files", "-z", "--stage"])?;
        let others = git(root, &["ls-files", "-z", "--others", "--exclude-standard"])?;
        let mut listed: Vec<(String, Listed)> = Vec::new();
        for record in followed.split('\0').filter(|record| !record.is_empty()) {
            // `<mode> <object> <stage>\t<path>`.
            let Some((stage, path)) = record.split_once('\t') else {
                continue;
            };
            let mode = stage.split(' ').next().unwrap_or_default();
            if mode == LINK_MODE {
                listed.push((path.to_owned(), Listed::FollowedLink));
            } else if mode != SUBMODULE_MODE {
                listed.push((path.to_owned(), Listed::Followed));
            }
        }
        for path in others.split('\0').filter(|path| !path.is_empty()) {
            listed.push((path.to_owned(), Listed::Unfollowed));
        }
        let mut files = Vec::new();
        let mut tracked_links = Vec::new();
        for (path, listed) in listed {
            if listed == Listed::FollowedLink {
                tracked_links.push(path);
                continue;
            }
            // What lies on the disk, its links not followed: a file is read; a link in the
            // place of a file git follows is refused as a link, one git does not follow is
            // left; a file gone, or a folder of another repository, is no file to read.
            match fs::symlink_metadata(root.join(&path)).map(|metadata| metadata.file_type()) {
                Ok(kind) if kind.is_file() => files.push(File { path }),
                Ok(kind) if kind.is_symlink() && listed == Listed::Followed => {
                    tracked_links.push(path);
                }
                _ => {}
            }
        }
        files.sort_by(|first, second| first.path.cmp(&second.path));
        files.dedup_by(|first, second| first.path == second.path);
        tracked_links.sort();
        tracked_links.dedup();
        Ok(Self {
            root: root.to_path_buf(),
            files,
            tracked_links,
            #[cfg(test)]
            readings: AtomicUsize::new(0),
        })
    }

    /// Reads `file` from the disk: its text, and the fingerprint of its bytes when
    /// `fingerprinted`; `None` when it cannot be read.
    pub fn read(&self, file: &File, fingerprinted: bool) -> Option<Content> {
        #[cfg(test)]
        self.readings.fetch_add(1, Ordering::Relaxed);
        let bytes = fs::read(self.root.join(&file.path)).ok()?;
        let fingerprint = fingerprinted.then(|| crate::fingerprint(&bytes));
        let text = String::from_utf8(bytes)
            .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned());
        Some(Content { text, fingerprint })
    }

    /// How many times a file was read from the disk.
    #[cfg(test)]
    pub fn readings(&self) -> usize {
        self.readings.load(Ordering::Relaxed)
    }

    /// The place of the file at `path`, relative to the root, if the repository lists it.
    pub fn place(&self, path: &str) -> Option<usize> {
        self.files
            .binary_search_by(|file| file.path.as_str().cmp(path))
            .ok()
    }
}

/// The paths git follows under `folder` of the repository at `root`, relative to the root: what
/// `git ls-files` lists there, a file not added left out.
pub fn followed_under(root: &Path, folder: &str) -> Result<Vec<String>, CheckError> {
    let listed = git(root, &["ls-files", "-z", "--", folder])?;
    Ok(listed
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect())
}

/// The root of the repository that holds `start`: what `git rev-parse --show-toplevel` says.
pub fn root_of(start: &Path) -> Result<PathBuf, CheckError> {
    let top = git(start, &["rev-parse", "--show-toplevel"])?;
    Ok(PathBuf::from(top.trim_end_matches(['\n', '\r'])))
}

/// The program the check runs for git.
const GIT_PROGRAM: &str = "git";

/// The git command that names, one per line, the variables local to a repository: those
/// through which a caller, such as a git hook or the command of a rebase, points git at
/// another repository or at another index, and which git itself clears when it moves to
/// another one. It needs no repository.
const LOCAL_VARIABLES_QUERY: &[&str] = &["rev-parse", "--local-env-vars"];

/// The variables local to a repository, as the git of the machine names them: asked once per
/// run, then kept.
fn local_git_variables() -> Result<&'static [String], CheckError> {
    static VARIABLES: OnceLock<Result<Vec<String>, String>> = OnceLock::new();
    VARIABLES
        .get_or_init(ask_local_git_variables)
        .as_deref()
        .map_err(|message| CheckError::new(message.clone()))
}

/// What [`LOCAL_VARIABLES_QUERY`] answers; an error when git cannot run, fails, or names no
/// variable: git would then run with what the caller's environment says.
fn ask_local_git_variables() -> Result<Vec<String>, String> {
    let query = LOCAL_VARIABLES_QUERY.join(" ");
    let output = Command::new(GIT_PROGRAM)
        .args(LOCAL_VARIABLES_QUERY)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("cannot run git {query}: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {query} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let variables: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    if variables.is_empty() {
        return Err(format!(
            "git {query} named no variable: git cannot be kept from another repository"
        ));
    }
    Ok(variables)
}

/// A git command that acts on the repository of `folder` and on no other: none of the
/// variables local to a repository, which would point it elsewhere, and no optional lock (it
/// never takes `index.lock` nor rewrites the index, so another session's `git add` there is
/// not disturbed). The one way this package, its binary and its tests run git, apart from the
/// query that names those variables, which needs no repository.
pub fn git_command(folder: &Path) -> Result<Command, CheckError> {
    let mut command = Command::new(GIT_PROGRAM);
    for variable in local_git_variables()? {
        command.env_remove(variable);
    }
    command.arg("--no-optional-locks").arg("-C").arg(folder);
    Ok(command)
}

/// What `git <arguments>` writes, run in `folder`.
fn git(folder: &Path, arguments: &[&str]) -> Result<String, CheckError> {
    let output = git_command(folder)?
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

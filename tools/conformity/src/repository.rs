//! The files of the repository the check reads: those git follows and those it would follow
//! (`git ls-files`, the files its `.gitignore` names left out, whatever the person ignores besides). The list keeps their paths only: the pass of the
//! check reads each file once, gives it to every section that reads it, then lets it go
//! (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, `014-ce-que-le-code-de-lt4-conformite-en-rust-precise.md`, point 9).
//!
//! A symbolic link git follows is a file of its own: the check refuses it and never reads
//! through it, nor through a link that has taken the place of a file git follows, which a
//! `git add` would follow. A link git does not follow (the one the command of `prep-maths`
//! makes) is neither read nor refused. A file git follows that is gone from the disk is not
//! read.

use bench_runner::git_command;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::CheckError;

/// The mode git gives a symbolic link.
const LINK_MODE: &str = "120000";

/// The mode git gives a commit of another repository (a submodule): no file of this one.
const SUBMODULE_MODE: &str = "160000";

/// What leaves a file out of the files git would follow: the `.gitignore` of the repository
/// alone. `--exclude-standard` would add the exclusions of the person who runs the check
/// (`core.excludesFile`, `.git/info/exclude`), and a file they hide there, which another clone
/// would list, would never be checked.
const REPOSITORY_EXCLUSIONS: &str = "--exclude-per-directory=.gitignore";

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

    /// The extension of its name (`crate::layout::extension_of`).
    pub fn extension(&self) -> Option<&str> {
        crate::layout::extension_of(self.name())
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
        let others = git(root, &["ls-files", "-z", "--others", REPOSITORY_EXCLUSIONS])?;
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

    /// Whether the repository lists a file at `path`, relative to the root, or a file in a folder
    /// at `path`; its root is the empty path.
    pub fn holds(&self, path: &str) -> bool {
        if path.is_empty() || self.place(path).is_some() {
            return true;
        }
        let folder = format!("{path}/");
        let first = self
            .files
            .partition_point(|file| file.path.as_str() < folder.as_str());
        self.files
            .get(first)
            .is_some_and(|file| file.path.starts_with(&folder))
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

/// What `git <arguments>` writes, run in `folder`.
fn git(folder: &Path, arguments: &[&str]) -> Result<String, CheckError> {
    let output = git_command(folder)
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

//! The index of the documents of a project: identity to path, built from the headers of the
//! scene files, and the resolution of a link by its identity then by its hint.

use core::fmt;
use std::borrow::Cow;

use t3dd_base::{ErrorCode, HasErrorCode, StableId};
use t3dd_collections::{FastMap, FastSet};
use unicode_normalization::UnicodeNormalization;

use crate::document::DocumentKey;
use crate::format::SceneError;
use crate::format::syntax::value::to_u32;
use crate::format::syntax::{DocumentClass, SourceTree, SyntaxReader, cut_header};

/// The codes of the index.
pub mod codes {
    t3dd_base::error_codes! {
        /// Two files of the same identity (a file copied by hand): both paths given.
        pub DOCUMENT_ID_DUPLICATE = "scene.document_id_duplicate";
        /// Two paths that differ only by case, or by the form of their accents: one file on a
        /// system that ignores it.
        pub DOCUMENT_PATH_CASE_CLASH = "scene.document_path_case_clash";
        /// No file of the project carries the identity looked for, and its hint does not.
        pub DOCUMENT_NOT_FOUND = "scene.document_not_found";
    }
}

/// The end of the name of a scene file in one piece.
pub(crate) const SINGLE_FILE_END: &str = ".scene.toml";

/// The end of the name of the folder of a scene in shards.
const SHARDED_FOLDER_END: &str = ".scene";

/// The name of the header file of a scene in shards, in its folder.
const SHARDED_HEADER: &str = "scene.toml";

/// The files of the project, as the host gives them: the storage interface in a game or an
/// editor, a folder in a tool, memory in a test. Called from a service task, never in a frame.
pub trait DocumentFiles {
    /// Gives `found` the path of every file under the folder `root` of the project, at any
    /// depth, paths separated by `/`. A folder that cannot be read gives nothing.
    fn list(&mut self, root: &str, found: &mut dyn FnMut(&str));
    /// Reads into `out` (emptied first) the start of the file `path`: at least its header, up
    /// to its first line `[[object]]` outside a text of several lines, or the whole file.
    /// Whether it could be read.
    fn read_head(&mut self, path: &str, out: &mut String) -> bool;
}

/// What finds the file of a document by its identity: the index of the documents, until the
/// asset registry answers in its place.
pub trait DocumentResolver {
    /// The path of the document `key`, when it is known.
    fn path_of(&self, key: DocumentKey) -> Option<&str>;
}

/// Whether `path` names the file that holds the header of a scene: `<name>.scene.toml`, or
/// `<name>.scene/scene.toml` for a scene in shards, `<name>` never empty.
pub fn is_document_path(path: &str) -> bool {
    // The name before `end`, after the last folder: not empty.
    let named =
        |stem: Option<&str>| stem.is_some_and(|stem| !stem.is_empty() && !stem.ends_with('/'));
    if named(path.strip_suffix(SINGLE_FILE_END)) {
        return true;
    }
    named(
        path.strip_suffix(SHARDED_HEADER)
            .and_then(|folder| folder.strip_suffix('/'))
            .and_then(|folder| folder.strip_suffix(SHARDED_FOLDER_END)),
    )
}

/// Writes into `out` the form of `path` that two paths a system may take for one share: its
/// accents composed (NFC), each character to its capitals then to small letters, so that `ß`
/// and `SS` meet, then composed again, since a change of case can take a letter apart.
fn fold_path(path: &str, out: &mut String) {
    out.clear();
    if path.is_ascii() {
        out.push_str(path);
        out.make_ascii_lowercase();
        return;
    }
    out.extend(
        path.nfc()
            .flat_map(char::to_uppercase)
            .flat_map(char::to_lowercase)
            .nfc(),
    );
}

/// The one form a path is compared under, its accents composed (NFC): itself when it is it.
pub(crate) fn composed(path: &str) -> Cow<'_, str> {
    if path.is_ascii() {
        Cow::Borrowed(path)
    } else {
        Cow::Owned(path.nfc().collect())
    }
}

/// Whether two paths are written with the same characters, their accents composed or not: some
/// systems write `é` in one character, others in two.
fn same_path(a: &str, b: &str) -> bool {
    a == b || (!(a.is_ascii() && b.is_ascii()) && a.nfc().eq(b.nfc()))
}

/// The identity a scene file writes in its header, read from `text` (its start is enough);
/// `None` for a file of another class, or without an identity.
pub fn header_key(text: &str) -> Result<Option<DocumentKey>, SceneError> {
    let mut reader = HeaderReader::default();
    reader.key(text)
}

/// What a building of the index met.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IndexReport {
    /// The scene files read.
    pub files: u32,
    /// The scene files that could not be read, or whose header is not a scene's.
    pub unreadable: Vec<String>,
}

/// A file of the folders that gave no identity.
struct UnreadableFile {
    path: String,
    /// Whether it may give one later: it could not be read, or its header could not — another
    /// tool may be writing it. One read whole, of another class or of a later version, gives
    /// none.
    may_change: bool,
}

/// The reading of the headers, its buffers kept.
struct HeaderReader {
    syntax: SyntaxReader,
    tree: SourceTree,
}

impl Default for HeaderReader {
    fn default() -> Self {
        Self {
            syntax: SyntaxReader::new(),
            tree: SourceTree::new(),
        }
    }
}

impl HeaderReader {
    fn key(&mut self, text: &str) -> Result<Option<DocumentKey>, SceneError> {
        // The header alone: the objects after it are not even cut.
        let header = text.get(..cut_header(text.as_bytes())).unwrap_or(text);
        self.tree.clear();
        self.syntax.read(header, &mut self.tree)?;
        if self
            .tree
            .format()
            .is_none_or(|format| format.class != DocumentClass::Scene)
        {
            return Ok(None);
        }
        Ok(self
            .tree
            .head_text("id")
            .and_then(|id| StableId::parse(id).ok())
            .map(DocumentKey))
    }
}

/// No file of the project carries the identity looked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DocumentNotFound(pub DocumentKey);

impl HasErrorCode for DocumentNotFound {
    fn code(&self) -> ErrorCode {
        codes::DOCUMENT_NOT_FOUND
    }
}

impl fmt::Display for DocumentNotFound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        t3dd_base::write_code_head(f, self.code())?;
        write!(
            f,
            "no scene file of the project carries the identity {}",
            self.0.0
        )
    }
}

impl std::error::Error for DocumentNotFound {}

/// The index of the documents of a project.
#[derive(Default)]
pub struct DocumentIndex {
    /// The paths, end to end.
    paths: String,
    /// Each file: its identity and its path.
    entries: Vec<(DocumentKey, (u32, u32))>,
    /// Identity to the first file that carries it.
    by_key: FastMap<StableId, u32>,
    /// A path folded (`fold_path`) to the first file of that path.
    folded: FastMap<String, u32>,
    /// Two files of one identity.
    duplicates: Vec<(u32, u32)>,
    /// Two paths that differ only by case or by the form of their accents.
    clashes: Vec<(u32, u32)>,
    /// The files of the folders that gave no identity when they were read last.
    unreadable: Vec<UnreadableFile>,
    /// Whether they were read in this pass: one link, or all those of one `resolve_each`.
    unreadable_asked: bool,
    reader: HeaderReader,
    head: String,
    /// The paths listed by a build, end to end, and each as a range of them.
    listed_text: String,
    listed: Vec<(u32, u32)>,
    /// The folders of the last build: read again when a file moved since.
    roots: Vec<String>,
    /// A path folded, being looked for.
    fold: String,
    /// The identities looked for by a hint whose file was read and does not carry them: not read
    /// again until the next build. A file that could not be read is asked again.
    missed: FastSet<(StableId, String)>,
}

impl DocumentIndex {
    /// An empty index.
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets every file and the folders of the last build, keeping the capacity.
    pub fn clear(&mut self) {
        self.roots.clear();
        self.paths.clear();
        self.entries.clear();
        self.by_key.clear();
        self.folded.clear();
        self.duplicates.clear();
        self.clashes.clear();
        self.unreadable.clear();
        self.missed.clear();
    }

    /// Builds the index again from the scene files under `roots`, read through `files`.
    pub fn build(&mut self, roots: &[&str], files: &mut dyn DocumentFiles) -> IndexReport {
        self.clear();
        self.roots.extend(roots.iter().map(|&root| root.to_owned()));
        let mut report = IndexReport::default();
        let mut text = core::mem::take(&mut self.listed_text);
        let mut listed = core::mem::take(&mut self.listed);
        text.clear();
        listed.clear();
        for root in roots {
            files.list(root, &mut |path| {
                if is_document_path(path) {
                    let start = to_u32(text.len());
                    text.push_str(path);
                    listed.push((start, to_u32(text.len())));
                }
            });
        }
        let of =
            |&(start, end): &(u32, u32)| text.get(start as usize..end as usize).unwrap_or_default();
        listed.sort_unstable_by(|a, b| of(a).cmp(of(b)));
        listed.dedup_by(|a, b| of(a) == of(b));
        for range in &listed {
            let path = of(range);
            report.files += 1;
            match self.read_key(files, path) {
                Some(Ok(Some(key))) => self.add(path, key),
                said => {
                    report.unreadable.push(path.to_owned());
                    self.unreadable.push(UnreadableFile {
                        path: path.to_owned(),
                        may_change: !matches!(
                            said,
                            Some(Ok(None) | Err(SceneError::FormatTooNew { .. }))
                        ),
                    });
                }
            }
        }
        self.listed_text = text;
        self.listed = listed;
        report
    }

    /// Records that the file `path` carries the identity `key`. A file recorded already, of
    /// the same identity, is not recorded twice.
    pub fn add(&mut self, path: &str, key: DocumentKey) {
        let folded = self.first_folded(path);
        if self
            .indexed_at(folded, path)
            .is_some_and(|at| self.key_at(at) == Some(key))
        {
            return;
        }
        let start = t3dd_base::saturated_u32(self.paths.len());
        self.paths.push_str(path);
        let end = t3dd_base::saturated_u32(self.paths.len());
        let at = t3dd_base::saturated_u32(self.entries.len());
        self.entries.push((key, (start, end)));
        match self.by_key.get(&key.0).copied() {
            Some(first) => self.duplicates.push((first, at)),
            None => {
                self.by_key.insert(key.0, at);
            }
        }
        match folded {
            Some(first) if self.path(first) != Some(path) => self.clashes.push((first, at)),
            Some(_) => {}
            None => {
                // Copied only for a path not met before: `first_folded` left it in `fold`.
                self.folded.insert(self.fold.clone(), at);
            }
        }
    }

    /// The count of files indexed.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no file is indexed.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Each file indexed: its identity and its path, in the order of their paths after a
    /// build, then in the order they were added.
    pub fn entries(&self) -> impl Iterator<Item = (DocumentKey, &str)> + '_ {
        self.entries
            .iter()
            .map(|&(key, (start, end))| (key, self.slice(start, end)))
    }

    /// The identities carried by two files: the identity, the first path, the other path.
    pub fn duplicates(&self) -> impl Iterator<Item = (DocumentKey, &str, &str)> + '_ {
        self.duplicates.iter().filter_map(|&(first, other)| {
            let key = self.entries.get(first as usize)?.0;
            Some((key, self.path(first)?, self.path(other)?))
        })
    }

    /// The paths that differ only by case or by the form of their accents: the first, the
    /// other.
    pub fn case_clashes(&self) -> impl Iterator<Item = (&str, &str)> + '_ {
        self.clashes
            .iter()
            .filter_map(|&(first, other)| Some((self.path(first)?, self.path(other)?)))
    }

    /// The scene files of the folders that gave no identity when they were read last — at the
    /// build, or since, when a resolution read the folders again —, in the order of their paths:
    /// a document they hold is not found until they read.
    pub fn unreadable(&self) -> impl Iterator<Item = &str> + '_ {
        self.unreadable.iter().map(|file| file.path.as_str())
    }

    /// The path of the document `key`: by the index — between files of the same identity (a
    /// file copied by hand), the one `hint` names when it is one of them, else the first — or
    /// else by `hint`, whose header must carry `key` (the file is then indexed).
    ///
    /// The index gives a hint, never a proof: the header of the file found is read, and must
    /// carry `key`. When it does not (a file moved, removed or replaced since the build), the
    /// folders of the build are read again, once, and the document looked for again. Two forms
    /// of one accented name are one name. A file of the folders that could not be read is asked
    /// again before the document is said not found; `unreadable` names those that still cannot.
    pub fn resolve(
        &mut self,
        key: DocumentKey,
        hint: Option<&str>,
        files: &mut dyn DocumentFiles,
    ) -> Result<&str, DocumentNotFound> {
        self.unreadable_asked = false;
        self.resolve_in_pass(key, hint, files)
    }

    /// Resolves `links`, each its identity and its hint, in one pass, and gives `found` the
    /// answer of each, in their order: as `resolve` does, but the files that could not be read
    /// are asked again once for all the links, not once for each one not found.
    pub fn resolve_each(
        &mut self,
        links: &[(DocumentKey, Option<&str>)],
        files: &mut dyn DocumentFiles,
        found: &mut dyn FnMut(Result<&str, DocumentNotFound>),
    ) {
        self.unreadable_asked = false;
        for &(key, hint) in links {
            found(self.resolve_in_pass(key, hint, files));
        }
    }

    /// The work of `resolve`, in the pass begun.
    fn resolve_in_pass(
        &mut self,
        key: DocumentKey,
        hint: Option<&str>,
        files: &mut dyn DocumentFiles,
    ) -> Result<&str, DocumentNotFound> {
        let not_found = DocumentNotFound(key);
        let mut at = self.find(key, hint, files).ok_or(not_found)?;
        if !self.carries(at, key, files) {
            self.refresh(files);
            at = self.find(key, hint, files).ok_or(not_found)?;
        }
        self.path(at).ok_or(not_found)
    }

    /// The entry of the document `key`, as the index holds it, or by `hint`.
    fn find(
        &mut self,
        key: DocumentKey,
        hint: Option<&str>,
        files: &mut dyn DocumentFiles,
    ) -> Option<u32> {
        if !self.by_key.contains_key(&key.0)
            && let Some(hint) = hint
            && is_document_path(hint)
            && !self.missed.contains(&(key.0, hint.to_owned()))
        {
            let read = self.read_key(files, hint);
            if matches!(read, Some(Ok(_))) {
                self.read_at_last(hint, files);
            }
            match read {
                Some(Ok(Some(found))) if found == key => {
                    // Recorded under another identity: the file was replaced since the build. A
                    // path of the same characters written otherwise is that file only when it
                    // reads the same: some systems hold both.
                    let held = self
                        .indexed_as(hint)
                        .filter(|&at| self.path(at) == Some(hint) || self.carries(at, key, files));
                    match held {
                        Some(at) if self.key_at(at) == Some(key) => {}
                        Some(at) => self.retarget(at, key),
                        None => self.add(hint, key),
                    }
                }
                // Not read again until the next build.
                Some(Ok(_)) => {
                    self.missed.insert((key.0, hint.to_owned()));
                }
                // Not read: another tool may be writing it.
                Some(Err(_)) | None => {}
            }
        }
        if !self.by_key.contains_key(&key.0) {
            self.ask_unreadable_again(files);
        }
        let first = *self.by_key.get(&key.0)?;
        let Some(hint) = hint else {
            return Some(first);
        };
        let twins = self
            .duplicates
            .iter()
            .filter(|&&(of, _)| of == first)
            .map(|&(_, other)| other);
        Some(
            self.named(core::iter::once(first).chain(twins), hint)
                .unwrap_or(first),
        )
    }

    /// The file `hint` reads: no longer said unreadable, when it was, but indexed.
    fn read_at_last(&mut self, hint: &str, files: &mut dyn DocumentFiles) {
        let mut same = core::mem::take(&mut self.unreadable);
        same.retain_mut(|file| !same_path(&file.path, hint) || !self.reads_now(file, files));
        self.unreadable = same;
    }

    /// Whether `file`, read again, gives its identity: it is then indexed.
    fn reads_now(&mut self, file: &mut UnreadableFile, files: &mut dyn DocumentFiles) -> bool {
        match self.read_key(files, &file.path) {
            Some(Ok(Some(key))) => {
                self.add(&file.path, key);
                return true;
            }
            // Read whole, of another class or of a later version: asked no more.
            Some(Ok(None) | Err(SceneError::FormatTooNew { .. })) => file.may_change = false,
            Some(Err(_)) | None => {}
        }
        false
    }

    /// Reads again, once a pass, the files of the folders that could not be read: those that can
    /// be now are indexed, the others stay said.
    fn ask_unreadable_again(&mut self, files: &mut dyn DocumentFiles) {
        if core::mem::replace(&mut self.unreadable_asked, true) {
            return;
        }
        let mut unreadable = core::mem::take(&mut self.unreadable);
        unreadable.retain_mut(|file| !file.may_change || !self.reads_now(file, files));
        self.unreadable = unreadable;
    }

    /// Whether the header of the file of the entry `at` carries `key` now.
    fn carries(&mut self, at: u32, key: DocumentKey, files: &mut dyn DocumentFiles) -> bool {
        let mut head = core::mem::take(&mut self.head);
        let read = self
            .path(at)
            .is_some_and(|path| files.read_head(path, &mut head));
        self.head = head;
        read && matches!(self.reader.key(&self.head), Ok(Some(found)) if found == key)
    }

    /// Reads the folders of the last build again; a file recorded outside them stays when its
    /// header can still be read.
    fn refresh(&mut self, files: &mut dyn DocumentFiles) {
        let paths = core::mem::take(&mut self.paths);
        let entries = core::mem::take(&mut self.entries);
        let roots = core::mem::take(&mut self.roots);
        let roots: Vec<&str> = roots.iter().map(String::as_str).collect();
        self.build(&roots, files);
        // Every file of the folders was read just now.
        self.unreadable_asked = true;
        let listed = to_u32(self.entries.len());
        for (_, (start, end)) in entries {
            let path = paths.get(start as usize..end as usize).unwrap_or_default();
            let folded = self.first_folded(path);
            if self.indexed_at(folded, path).is_some() {
                continue;
            }
            let Some(key) = self.key_of_file(files, path) else {
                continue;
            };
            // A path that folds as one the folders gave, of the same identity, is that file,
            // under a name a hint wrote otherwise: recorded again, it would be a duplicate of
            // itself. Of another identity, it is another file: recorded, the clash is said.
            let is_listed = self
                .with_clashes(folded)
                .any(|at| at < listed && self.key_at(at) == Some(key));
            if !is_listed {
                self.add(path, key);
            }
        }
    }

    /// The first entry whose path folds as `path` does; the folded path is left in `fold`.
    fn first_folded(&mut self, path: &str) -> Option<u32> {
        fold_path(path, &mut self.fold);
        self.folded.get(self.fold.as_str()).copied()
    }

    /// The entry `first` of a folded path, then those that clash with it.
    fn with_clashes(&self, first: Option<u32>) -> impl Iterator<Item = u32> + '_ {
        let others = self
            .clashes
            .iter()
            .filter(move |&&(of, _)| Some(of) == first)
            .map(|&(_, other)| other);
        first.into_iter().chain(others)
    }

    /// The entry of the file `path`, written exactly so, when it is recorded; `first` is the
    /// one `first_folded` gives for it.
    fn indexed_at(&self, first: Option<u32>, path: &str) -> Option<u32> {
        self.with_clashes(first)
            .find(|&at| self.path(at) == Some(path))
    }

    /// The entry of the file `path`, whatever the form of its accents, when it is recorded.
    fn indexed_as(&mut self, path: &str) -> Option<u32> {
        let first = self.first_folded(path);
        self.named(self.with_clashes(first), path)
    }

    /// The entry among `entries` whose path is `path`: the one written exactly so, else the
    /// first of the same characters.
    fn named(&self, entries: impl Iterator<Item = u32>, path: &str) -> Option<u32> {
        let mut same = None;
        for at in entries {
            let Some(held) = self.path(at) else {
                continue;
            };
            if held == path {
                return Some(at);
            }
            if same.is_none() && same_path(held, path) {
                same = Some(at);
            }
        }
        same
    }

    /// The identity of the entry `at`.
    fn key_at(&self, at: u32) -> Option<DocumentKey> {
        self.entries.get(at as usize).map(|&(key, _)| key)
    }

    /// Gives the entry `at` the identity `key`, which no entry has: its file now carries it.
    /// The identity it had goes to the file that shared it, if one did.
    fn retarget(&mut self, at: u32, key: DocumentKey) {
        let Some(old) = self.key_at(at) else {
            return;
        };
        if let Some(entry) = self.entries.get_mut(at as usize) {
            entry.0 = key;
        }
        if self.by_key.get(&old.0) == Some(&at) {
            self.by_key.remove(&old.0);
            let heir = self
                .duplicates
                .iter()
                .find(|&&(first, _)| first == at)
                .map(|&(_, other)| other);
            if let Some(heir) = heir {
                self.by_key.insert(old.0, heir);
                for pair in &mut self.duplicates {
                    if pair.0 == at {
                        pair.0 = heir;
                    }
                }
            }
        }
        self.duplicates
            .retain(|&(first, other)| first != at && other != at && first != other);
        self.by_key.insert(key.0, at);
    }

    /// The identity the header of the file `path` carries, when it reads.
    fn key_of_file(&mut self, files: &mut dyn DocumentFiles, path: &str) -> Option<DocumentKey> {
        self.read_key(files, path)?.ok().flatten()
    }

    /// What the header of the file `path` says of its identity; `None` when the file cannot be
    /// read.
    fn read_key(
        &mut self,
        files: &mut dyn DocumentFiles,
        path: &str,
    ) -> Option<Result<Option<DocumentKey>, SceneError>> {
        files
            .read_head(path, &mut self.head)
            .then(|| self.reader.key(&self.head))
    }

    fn path(&self, at: u32) -> Option<&str> {
        let &(_, (start, end)) = self.entries.get(at as usize)?;
        Some(self.slice(start, end))
    }

    fn slice(&self, start: u32, end: u32) -> &str {
        self.paths
            .get(start as usize..end as usize)
            .unwrap_or_default()
    }
}

impl DocumentResolver for DocumentIndex {
    fn path_of(&self, key: DocumentKey) -> Option<&str> {
        let at = *self.by_key.get(&key.0)?;
        self.path(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_files_are_told_by_their_path() {
        assert!(is_document_path("scenes/level.scene.toml"));
        assert!(is_document_path("scenes/city.scene/scene.toml"));
        assert!(!is_document_path("scenes/city.scene/objects/0a.toml"));
        assert!(!is_document_path(t3dd_settings::PROJECT_FILE));
        assert!(!is_document_path("scene.toml"));
        assert!(!is_document_path(".scene.toml"));
        assert!(!is_document_path("scenes/.scene.toml"));
        assert!(!is_document_path("scenes/.scene/scene.toml"));
        assert!(is_document_path("x.scene.toml"));
    }

    /// Files in memory, each with its text; the count of headers read.
    struct Files {
        files: Vec<(&'static str, String)>,
        reads: u32,
    }

    impl DocumentFiles for Files {
        fn list(&mut self, _root: &str, found: &mut dyn FnMut(&str)) {
            for (path, _) in &self.files {
                found(path);
            }
        }

        fn read_head(&mut self, path: &str, out: &mut String) -> bool {
            self.reads += 1;
            out.clear();
            match self.files.iter().find(|(name, _)| *name == path) {
                Some((_, text)) => {
                    out.push_str(text);
                    true
                }
                None => false,
            }
        }
    }

    fn scene(rank: u64) -> String {
        format!("format = \"t3dd.scene.v1\"\nid = \"1f2c4a1b7e3d5f60-{rank:016x}\"\n")
    }

    fn key(rank: u64) -> DocumentKey {
        DocumentKey(StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, rank))
    }

    #[test]
    fn a_file_added_twice_is_no_duplicate_of_itself() {
        let mut index = DocumentIndex::new();
        index.add("a.scene.toml", key(1));
        index.add("a.scene.toml", key(1));
        assert_eq!(index.len(), 1);
        assert_eq!(index.duplicates().count(), 0);
        assert_eq!(index.case_clashes().count(), 0);
    }

    #[test]
    fn paths_that_differ_by_a_sharp_s_clash() {
        let mut index = DocumentIndex::new();
        index.add("Straße.scene.toml", key(1));
        index.add("STRASSE.scene.toml", key(2));
        assert_eq!(index.case_clashes().count(), 1);
    }

    #[test]
    fn a_hint_that_does_not_carry_the_identity_is_read_once() {
        let mut files = Files {
            files: vec![("a.scene.toml", scene(1))],
            reads: 0,
        };
        let mut index = DocumentIndex::new();
        index.build(&[""], &mut files);
        let reads = files.reads;
        for _ in 0..3 {
            assert_eq!(
                index.resolve(key(2), Some("a.scene.toml"), &mut files),
                Err(DocumentNotFound(key(2)))
            );
        }
        assert_eq!(files.reads, reads + 1, "read once");
    }

    /// Files read by their path; the folders give only the first `listed` of them.
    struct Listed {
        files: Files,
        listed: usize,
    }

    impl DocumentFiles for Listed {
        fn list(&mut self, _root: &str, found: &mut dyn FnMut(&str)) {
            for (path, _) in self.files.files.iter().take(self.listed) {
                found(path);
            }
        }

        fn read_head(&mut self, path: &str, out: &mut String) -> bool {
            self.files.read_head(path, out)
        }
    }

    /// The start of a header another tool is still writing.
    const HALF_WRITTEN: &str = "format = \"t3dd.sc";

    #[test]
    fn a_hint_whose_file_cannot_be_read_yet_is_asked_again() {
        let mut files = Files {
            files: Vec::new(),
            reads: 0,
        };
        let mut index = DocumentIndex::new();
        index.build(&[""], &mut files);
        let hint = "a.scene.toml";
        assert!(index.resolve(key(1), Some(hint), &mut files).is_err());
        files.files = vec![(hint, HALF_WRITTEN.to_owned())];
        assert!(index.resolve(key(1), Some(hint), &mut files).is_err());
        files.files = vec![(hint, scene(1))];
        assert_eq!(index.resolve(key(1), Some(hint), &mut files), Ok(hint));
    }

    #[test]
    fn a_file_of_the_folders_unreadable_for_a_moment_is_said_then_found() {
        let (one, two) = ("a.scene.toml", "b.scene.toml");
        let mut files = Files {
            files: vec![(one, scene(1)), (two, scene(2))],
            reads: 0,
        };
        let mut index = DocumentIndex::new();
        index.build(&[""], &mut files);
        assert_eq!(index.unreadable().count(), 0);
        // The second moved away: the folders are read again, while the first is being written.
        files.files = vec![(one, HALF_WRITTEN.to_owned())];
        assert!(index.resolve(key(2), None, &mut files).is_err());
        assert_eq!(index.unreadable().collect::<Vec<_>>(), [one], "said");
        assert!(index.resolve(key(1), None, &mut files).is_err());
        assert_eq!(index.unreadable().count(), 1, "still said");
        // Written whole: found, with no hint and no build.
        files.files = vec![(one, scene(1))];
        assert_eq!(index.resolve(key(1), None, &mut files), Ok(one));
        assert_eq!(index.unreadable().count(), 0);
    }

    #[test]
    fn the_unreadable_files_are_asked_once_for_all_the_dead_links() {
        let mut files = Files {
            files: vec![
                ("a.scene.toml", HALF_WRITTEN.to_owned()),
                ("b.scene.toml", HALF_WRITTEN.to_owned()),
            ],
            reads: 0,
        };
        let mut index = DocumentIndex::new();
        index.build(&[""], &mut files);
        let links: Vec<_> = (1..=100).map(|rank| (key(rank), None)).collect();
        files.reads = 0;
        let mut missing = 0;
        index.resolve_each(&links, &mut files, &mut |found| {
            missing += usize::from(found.is_err());
        });
        assert_eq!((missing, files.reads), (links.len(), 2), "each file once");
        // Another pass asks them again: one was written whole since.
        files.files = vec![("a.scene.toml", scene(7))];
        let mut paths = Vec::new();
        index.resolve_each(&links, &mut files, &mut |found| {
            paths.extend(found.ok().map(str::to_owned));
        });
        assert_eq!(paths, ["a.scene.toml"]);
    }

    #[test]
    fn the_links_of_one_pass_are_resolved_as_each_alone() {
        const PATHS: [&str; 5] = [
            "a.scene.toml",
            "b.scene.toml",
            "c.scene.toml",
            "d.scene.toml",
            "e.scene.toml",
        ];
        for case in 0..500 {
            let mut draws = t3dd_base::test_support::Draws::new(0x11 + case * 2);
            let mut drawn = || {
                let texts = PATHS.iter().filter_map(|&path| match draws.below(4) {
                    0 => Some((path, HALF_WRITTEN.to_owned())),
                    1 => None,
                    _ => Some((path, scene(draws.within(1, 4)))),
                });
                texts.collect::<Vec<_>>()
            };
            // The files of the build, then those of the links: some moved, some written whole.
            let (built, now) = (drawn(), drawn());
            let links: Vec<_> = (0..8)
                .map(|_| {
                    let hint = PATHS.get(draws.below(PATHS.len() + 2)).copied();
                    (key(draws.within(1, 6)), hint)
                })
                .collect();
            let index_of = || {
                let mut files = Files {
                    files: built.clone(),
                    reads: 0,
                };
                let mut index = DocumentIndex::new();
                index.build(&[""], &mut files);
                files.files.clone_from(&now);
                (index, files)
            };
            let owned = |found: Result<&str, DocumentNotFound>| found.map(str::to_owned);
            let (mut index, mut files) = index_of();
            let alone: Vec<_> = links
                .iter()
                .map(|&(key, hint)| owned(index.resolve(key, hint, &mut files)))
                .collect();
            let (mut index, mut files) = index_of();
            let mut together = Vec::new();
            index.resolve_each(&links, &mut files, &mut |found| together.push(owned(found)));
            assert_eq!(together, alone, "case {case}: {built:?} {now:?} {links:?}");
        }
    }

    #[test]
    fn a_file_read_at_last_by_its_hint_is_no_longer_said_unreadable() {
        let one = "a.scene.toml";
        let mut files = Files {
            files: vec![(one, HALF_WRITTEN.to_owned())],
            reads: 0,
        };
        let mut index = DocumentIndex::new();
        index.build(&[""], &mut files);
        assert_eq!(index.unreadable().count(), 1);
        files.files = vec![(one, scene(1))];
        assert_eq!(index.resolve(key(1), Some(one), &mut files), Ok(one));
        assert_eq!(index.unreadable().count(), 0);
        assert_eq!((index.len(), index.duplicates().count()), (1, 0));
    }

    #[test]
    fn a_file_of_a_later_version_is_not_asked_again() {
        let mut files = Files {
            files: vec![("a.scene.toml", "format = \"t3dd.scene.v999\"\n".to_owned())],
            reads: 0,
        };
        let mut index = DocumentIndex::new();
        index.build(&[""], &mut files);
        files.reads = 0;
        assert!(index.resolve(key(1), None, &mut files).is_err());
        assert_eq!((files.reads, index.unreadable().count()), (0, 1));
    }

    #[test]
    fn two_files_whose_accents_alone_differ_stay_two() {
        let (one, two) = ("\u{e9}.scene.toml", "e\u{301}.scene.toml");
        // Out of the folders of the build: known by their hints alone.
        let mut files = Listed {
            files: Files {
                files: vec![(one, scene(1)), (two, scene(2))],
                reads: 0,
            },
            listed: 0,
        };
        let mut index = DocumentIndex::new();
        index.build(&[""], &mut files);
        for _ in 0..2 {
            assert_eq!(index.resolve(key(1), Some(one), &mut files), Ok(one));
            assert_eq!(index.resolve(key(2), Some(two), &mut files), Ok(two));
        }
        assert_eq!(index.case_clashes().count(), 1, "said");
    }

    #[test]
    fn a_file_out_of_the_folders_that_clashes_is_still_said() {
        let (listed, outside) = ("a.scene.toml", "A.scene.toml");
        let mut files = Listed {
            files: Files {
                files: vec![(listed, scene(1)), (outside, scene(2))],
                reads: 0,
            },
            listed: 1,
        };
        let mut index = DocumentIndex::new();
        index.build(&[""], &mut files);
        assert_eq!(
            index.resolve(key(2), Some(outside), &mut files),
            Ok(outside)
        );
        index.refresh(&mut files);
        assert_eq!(index.len(), 2);
        assert_eq!(index.case_clashes().count(), 1);
        assert_eq!(index.resolve(key(2), None, &mut files), Ok(outside));
    }

    #[test]
    fn a_file_replaced_since_the_build_is_recorded_once() {
        let mut files = Files {
            files: vec![("a.scene.toml", scene(1))],
            reads: 0,
        };
        let mut index = DocumentIndex::new();
        index.build(&[""], &mut files);
        files.files = vec![("a.scene.toml", scene(2))];
        assert_eq!(
            index.resolve(key(2), Some("a.scene.toml"), &mut files),
            Ok("a.scene.toml")
        );
        assert_eq!(index.len(), 1, "one entry for one file");
        assert_eq!(
            index.path_of(key(1)),
            None,
            "the identity it no longer carries"
        );
    }

    /// `é` in one character, then in two, as some systems write the names of their files.
    const COMPOSED: &str = "caf\u{e9}.scene.toml";
    const DECOMPOSED: &str = "cafe\u{301}.scene.toml";

    #[test]
    fn a_name_is_found_whatever_the_form_of_its_accents() {
        // Two files of one identity: the hint, in the other form, still chooses its own.
        let mut files = Files {
            files: vec![("a.scene.toml", scene(1)), (DECOMPOSED, scene(1))],
            reads: 0,
        };
        let mut index = DocumentIndex::new();
        index.build(&[""], &mut files);
        assert_eq!(
            index.resolve(key(1), Some(COMPOSED), &mut files),
            Ok(DECOMPOSED)
        );
        // Two files whose names differ only by that form are said, as by their case.
        index.add(COMPOSED, key(2));
        index.add("CAFE\u{301}.scene.toml", key(3));
        assert_eq!(index.case_clashes().count(), 2);
    }

    #[test]
    fn a_file_replaced_is_recorded_once_by_a_hint_of_the_other_form() {
        // A system that takes both forms for one file, as macOS does.
        let mut files = Files {
            files: vec![(DECOMPOSED, scene(1))],
            reads: 0,
        };
        let mut index = DocumentIndex::new();
        index.build(&[""], &mut files);
        files.files = vec![(DECOMPOSED, scene(2)), (COMPOSED, scene(2))];
        assert_eq!(
            index.resolve(key(2), Some(COMPOSED), &mut files),
            Ok(DECOMPOSED)
        );
        assert_eq!((index.len(), index.duplicates().count()), (1, 0));
    }

    #[test]
    fn a_file_known_by_another_case_of_its_name_is_one_file_once_read_again() {
        // A system that ignores the case: the one file answers to both names.
        let lower = "a.scene.toml";
        let upper = "A.scene.toml";
        let mut index = DocumentIndex::new();
        let mut files = OneCase(scene(1));
        index.build(&[""], &mut files);
        files.0 = scene(2);
        assert!(index.resolve(key(2), Some(upper), &mut files).is_ok());
        // The old identity looked for reads the folders again: the file is there once.
        assert!(index.resolve(key(1), None, &mut files).is_err());
        assert_eq!(index.path_of(key(2)), Some(lower));
        assert_eq!((index.len(), index.duplicates().count()), (1, 0));
        assert_eq!(index.case_clashes().count(), 0);
    }

    /// The one file `a.scene.toml`, its text given, on a system that ignores the case.
    struct OneCase(String);

    impl DocumentFiles for OneCase {
        fn list(&mut self, _root: &str, found: &mut dyn FnMut(&str)) {
            found("a.scene.toml");
        }

        fn read_head(&mut self, path: &str, out: &mut String) -> bool {
            out.clear();
            out.push_str(&self.0);
            path.eq_ignore_ascii_case("a.scene.toml")
        }
    }

    #[test]
    fn a_file_moved_since_the_build_is_found_at_its_new_place() {
        let mut files = Files {
            files: vec![("a.scene.toml", scene(1)), ("b.scene.toml", scene(2))],
            reads: 0,
        };
        let mut index = DocumentIndex::new();
        index.build(&[""], &mut files);
        // Moved, and another file now at its old place.
        files.files = vec![
            ("a.scene.toml", scene(3)),
            ("b.scene.toml", scene(2)),
            ("far/a.scene.toml", scene(1)),
        ];
        assert_eq!(
            index.resolve(key(1), None, &mut files),
            Ok("far/a.scene.toml")
        );
        // Nothing moved: the header of the file found, no other.
        let reads = files.reads;
        assert_eq!(index.resolve(key(2), None, &mut files), Ok("b.scene.toml"));
        assert_eq!(files.reads, reads + 1);
        // Removed: not found, and the folders are not read again for it.
        files.files.pop();
        assert!(index.resolve(key(1), None, &mut files).is_err());
        let reads = files.reads;
        assert!(index.resolve(key(1), None, &mut files).is_err());
        assert_eq!(files.reads, reads);
    }

    #[test]
    fn the_key_is_read_from_the_header_alone() -> Result<(), SceneError> {
        let text = "format = \"t3dd.scene.v1\"\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\n[[object]]\nid = \"not even read\"\n";
        assert_eq!(
            header_key(text)?,
            Some(DocumentKey(StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 1)))
        );
        let save = "format = \"t3dd.save.v1\"\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n";
        assert_eq!(header_key(save)?, None, "a save is not a scene");
        Ok(())
    }
}

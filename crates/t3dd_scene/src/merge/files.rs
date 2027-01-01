//! The merge of whole documents, by `scene.merge`: the files of each version read, its shards
//! included, its blocks brought to the version of the code when asked, the three merged as one
//! document, and the result laid out in files again, as its header says. What git merges file by
//! file, and lists when the layout changed, is settled here.

use std::sync::Arc;

use t3dd_base::{ErrorCode, HasErrorCode, MessageTemplate};
use t3dd_collections::ContentHash;
use t3dd_command::persist::{FileWrite, StoragePath};
use t3dd_command::{CommandError, Registry, published};
use t3dd_ecs::FrozenTypes;

use crate::diff::tree::MAX_SIDES;
use crate::document::{Document, DocumentLimits, DocumentRead, DocumentWriter};
use crate::format::syntax::{SceneText, SourceTree, TreeWriter, read_source_tree};
use crate::format::{ReadReport, RecordReader, SceneError};
use crate::merge::error::MergeError;
use crate::merge::sides::Side;
use crate::merge::text::read_whole;
use crate::merge::three_way::{MergeOptions, MergeReport, MergeScope, merge_trees};
use crate::migrate::MigrationRegistry;
use crate::save::{
    OnDisk, SaveError, SaveFile, SaveStorage, check_path_length, into_text, on_disk,
    read_scene_file, read_shards, shard_count_in, shard_count_of_head, shard_paths,
};

/// What `scene.merge {migrate: true}` brings the blocks of a document to the version of the code
/// with: published with the registry of the commands by the module that owns the types
/// (`RegistryBuilder::publish`).
#[derive(Clone, Debug)]
pub struct MergeHost {
    /// The component types of the build.
    pub types: Arc<FrozenTypes>,
    /// The steps between their versions.
    pub migrations: Arc<MigrationRegistry>,
    /// The bounds a document is read within.
    pub limits: DocumentLimits,
}

impl MergeHost {
    /// Reads `text` as the engine does.
    pub(crate) fn read(&self, text: &SceneText) -> Result<Document, SceneError> {
        let context = DocumentRead {
            types: &self.types,
            migrations: &self.migrations,
            limits: self.limits,
        };
        let mut document = Document::new();
        document.read_scene_text(
            text,
            &context,
            &mut RecordReader::new(),
            &mut ReadReport::new(),
        )?;
        Ok(document)
    }

    /// The one the registry of the commands publishes; refused when the host publishes none.
    pub(crate) fn of(registry: &Registry) -> Result<&Self, CommandError> {
        published::<Self>(registry).ok_or_else(|| {
            CommandError::new(
                t3dd_command::codes::UNAVAILABLE,
                t3dd_base::message!("this host gives the scene no component types: the blocks of a document cannot be read"),
            )
        })
    }
}

/// The documents to merge, and where the result goes.
#[derive(Clone, Debug)]
pub struct MergeDocuments {
    /// The header file, or the one file, of each version: base, ours, theirs.
    pub versions: [StoragePath; MAX_SIDES],
    /// Where the result is written; `None`, nothing is.
    pub out: Option<StoragePath>,
    /// The most conflicts before the merge is given up (`scene.merge.max_conflicts`).
    pub max_conflicts: u32,
}

/// What a merge of documents made.
#[derive(Debug, Default)]
pub struct MergedDocument {
    /// The conflicts, and the changes brought into ours.
    pub report: MergeReport,
    /// The files written, or that a dry run would write.
    pub written: Vec<StoragePath>,
    /// The shard files of the document `out` held that the result no longer has: for the caller
    /// to remove, the result being written.
    pub stale: Vec<StoragePath>,
}

/// Merges the documents `documents.versions` and writes the result at `documents.out`. With
/// `host`, every block of the three is first brought to the version of the code, so that blocks
/// at two versions merge field by field.
///
/// # Errors
///
/// A file that cannot be read, what a merge refuses (`MergeError`), a file of `out` another
/// program changed meanwhile (`command.conflict`): nothing is written.
pub fn merge_documents(
    storage: &mut dyn SaveStorage,
    documents: &MergeDocuments,
    host: Option<&MergeHost>,
) -> Result<MergedDocument, CommandError> {
    // First what `out` holds: it may be one of the versions, and what another program writes
    // there from now on is never lost.
    let held = match &documents.out {
        Some(out) => held_files(storage, out).map_err(|error| refused_save(&error))?,
        None => Vec::new(),
    };
    let [base, ours, theirs] = &documents.versions;
    let base = read_version(storage, (Side::Base, base), host)?;
    let ours = read_version(storage, (Side::Ours, ours), host)?;
    let theirs = read_version(storage, (Side::Theirs, theirs), host)?;
    let options = MergeOptions {
        scope: MergeScope::Document,
        max_conflicts: documents.max_conflicts,
    };
    let mut done = MergedDocument::default();
    let mut tree = SourceTree::new();
    merge_trees(
        [&base, &ours, &theirs],
        &options,
        &mut tree,
        &mut done.report,
    )
    .map_err(|error| refused(error.code(), &error))?;
    if let Some(out) = &documents.out {
        write_document(storage, (&tree, out), &held, &mut done)?;
    }
    Ok(done)
}

/// A file of the document `out` held before the merge, and the hash of its bytes.
type HeldFile = (StoragePath, ContentHash);

/// The files the document at `out` holds now, its header first; none when it does not exist.
fn held_files(
    storage: &mut dyn SaveStorage,
    out: &StoragePath,
) -> Result<Vec<HeldFile>, SaveError> {
    let mut files = storage.files()?;
    let header = match files.read(out) {
        Ok(bytes) => bytes,
        Err(error) if error.not_found => return Ok(Vec::new()),
        Err(error) => return Err(error.into_command().into()),
    };
    let mut held = vec![(out.clone(), ContentHash::of(&header))];
    let mut paths = Vec::new();
    if let Some(count) = shard_count_in(&header) {
        shard_paths(out, count, &mut paths)?;
    }
    for path in paths {
        match files.read(&path) {
            Ok(bytes) => held.push((path, ContentHash::of(&bytes))),
            Err(error) if error.not_found => {}
            Err(error) => return Err(error.into_command().into()),
        }
    }
    Ok(held)
}

/// Reads one version whole, its blocks brought to the version of the code with `host`.
fn read_version(
    storage: &mut dyn SaveStorage,
    (side, path): (Side, &StoragePath),
    host: Option<&MergeHost>,
) -> Result<SourceTree, CommandError> {
    let text = version_text(storage, path).map_err(|error| refused_save(&error))?;
    let mut tree = SourceTree::new();
    let read = match host {
        Some(host) => raise(&text, host, &mut tree),
        None => read_whole(&text, &mut tree),
    };
    read.map_err(|error| {
        let error = MergeError::unreadable(side, error);
        refused(error.code(), &error)
    })?;
    Ok(tree)
}

fn version_text(storage: &mut dyn SaveStorage, path: &StoragePath) -> Result<SceneText, SaveError> {
    let mut files = storage.files()?;
    let header = read_scene_file(&mut files, path)?.bytes;
    let Some(count) = shard_count_in(&header) else {
        return Ok(SceneText::from(into_text(header, path)?));
    };
    let mut text = SceneText::default();
    read_shards(
        &mut files,
        path,
        count,
        (&header, None),
        &mut text,
        &mut Vec::new(),
    )?;
    Ok(text)
}

/// Reads `text` as the engine does, its blocks brought to the version of the code, and writes
/// what the document then holds into `tree`.
fn raise(text: &SceneText, host: &MergeHost, tree: &mut SourceTree) -> Result<(), SceneError> {
    let document = host.read(text)?;
    let mut writer = DocumentWriter::new();
    writer.migrate_all(true);
    tree_written(&document, &mut writer, tree)
}

/// What `writer` writes of `document`, read by syntax into `tree`: a block the build has no type
/// for is then a component like another, its fields apart. A block no reader takes stays whole.
pub(crate) fn tree_written(
    document: &Document,
    writer: &mut DocumentWriter,
    tree: &mut SourceTree,
) -> Result<(), SceneError> {
    let mut text = String::new();
    writer.write_text(document, &mut text)?;
    if read_source_tree(&text, tree).is_err() {
        writer.write_tree(document, tree)?;
    }
    Ok(())
}

/// Writes `tree` at `out`, in the files its header says; each file `held` names must still hold
/// what it held.
fn write_document(
    storage: &mut dyn SaveStorage,
    (tree, out): (&SourceTree, &StoragePath),
    held: &[HeldFile],
    done: &mut MergedDocument,
) -> Result<(), CommandError> {
    let files = texts_of(tree, out).map_err(|error| refused_save(&error))?;
    let known = |path: &StoragePath| {
        held.iter()
            .find(|(held, _)| held == path)
            .map(|(_, hash)| *hash)
    };
    let mut writes = Vec::new();
    for (path, text) in &files {
        let file = SaveFile {
            path,
            known: known(path),
            bytes: text.as_bytes(),
        };
        let mut reads = storage.files()?;
        match on_disk(&mut reads, &file).map_err(|error| refused_save(&error))? {
            OnDisk::Written => {}
            OnDisk::Changed => return Err(refused_save(&SaveError::FileChanged(path.clone()))),
            // The document at `out` was not there when the merge began: another program made it.
            OnDisk::Other if file.known.is_none() && path == out => {
                return Err(refused_save(&SaveError::FileChanged(path.clone())));
            }
            OnDisk::Absent | OnDisk::Other => writes.push(FileWrite {
                path,
                bytes: text.as_bytes(),
            }),
        }
    }
    if !writes.is_empty() {
        storage.replace_files(&writes)?;
    }
    done.written = writes.iter().map(|file| file.path.clone()).collect();
    done.stale = held
        .iter()
        .map(|(path, _)| path)
        .filter(|path| files.iter().all(|(written, _)| written != *path))
        .cloned()
        .collect();
    Ok(())
}

/// The text of each file of the document `tree` at `out`: its header, then each shard that holds
/// an object; or its one file.
fn texts_of(tree: &SourceTree, out: &StoragePath) -> Result<Vec<(StoragePath, String)>, SaveError> {
    let mut writer = TreeWriter::new();
    let mut text = String::new();
    let Some(count) = shard_count_of_head(tree) else {
        writer.write(tree, &mut text);
        check_path_length(out)?;
        return Ok(vec![(out.clone(), text)]);
    };
    writer.write_head(tree, &mut text);
    writer.write_end(tree, &mut text);
    let mut paths = Vec::new();
    shard_paths(out, count, &mut paths)?;
    let mut shards = vec![String::new(); paths.len()];
    writer.write_shards(tree, &mut shards)?;
    let mut files = vec![(out.clone(), text)];
    files.extend(
        paths
            .into_iter()
            .zip(shards)
            .filter(|(_, text)| !text.is_empty()),
    );
    for (path, _) in &files {
        check_path_length(path)?;
    }
    Ok(files)
}

/// The one template of the refusals whose text is made here, off the frame.
static REFUSED: MessageTemplate = MessageTemplate::checked("{what}", &["what"], None, None);

/// The error a command answers for `error`, of code `code`: its text, without the code, which
/// the answer names apart.
pub(crate) fn refused(code: ErrorCode, error: &dyn core::fmt::Display) -> CommandError {
    let text = error.to_string();
    let mut head = String::new();
    // Writing into a text never fails.
    let _ = t3dd_base::write_code_head(&mut head, code);
    let said = text.strip_prefix(&head).unwrap_or(&text).to_owned();
    CommandError::built(code, &REFUSED, said, Vec::new())
}

fn refused_save(error: &SaveError) -> CommandError {
    match error {
        SaveError::Storage(error) => error.clone(),
        error => refused(error.code(), error),
    }
}

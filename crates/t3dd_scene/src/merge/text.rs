//! The merge of three texts: a document, or one of its shard files, as git gives them.

use crate::diff::tree::MAX_SIDES;
use crate::format::SceneError;
#[cfg(feature = "engine")]
use crate::format::syntax::SceneText;
#[cfg(feature = "engine")]
use crate::format::syntax::copy::{copy_object, copy_table};
#[cfg(feature = "engine")]
use crate::format::syntax::value::to_u32;
use crate::format::syntax::{SourceTree, SyntaxReader};
use crate::merge::error::MergeError;
use crate::merge::sides::Side;
use crate::merge::three_way::{MergeOptions, MergeReport, merge3};

/// Merges the texts `[base, ours, theirs]` of one file of a document: the file of the document
/// itself, or a file of its shards, which names no format. An empty text is a file that did not
/// exist on that side.
///
/// # Errors
///
/// A text that cannot be read, three texts that are not of one format, or more conflicts than
/// `options.max_conflicts`.
pub fn merge_texts(
    [base, ours, theirs]: [&str; MAX_SIDES],
    options: &MergeOptions,
    report: &mut MergeReport,
) -> Result<String, MergeError> {
    let mut reader = SyntaxReader::new();
    let mut read = |side: Side, text: &str| {
        let mut tree = SourceTree::new();
        read_version(&mut reader, text, &mut tree)
            .map(|()| tree)
            .map_err(|error| MergeError::unreadable(side, error))
    };
    let base = read(Side::Base, base)?;
    let ours = read(Side::Ours, ours)?;
    let theirs = read(Side::Theirs, theirs)?;
    let mut out = String::new();
    merge3(&base, &ours, &theirs, options, (&mut out, report))?;
    Ok(out)
}

/// Reads one version of a file of a document into `tree`.
fn read_version(
    reader: &mut SyntaxReader,
    text: &str,
    tree: &mut SourceTree,
) -> Result<(), SceneError> {
    if text.trim().is_empty() {
        tree.clear();
        return Ok(());
    }
    match reader.read(text, tree) {
        // A shard file holds objects alone: a key of the header in it is refused, and the text
        // is then what its missing format says.
        Err(unknown @ SceneError::FormatUnknown(_)) => {
            reader.read_shard(text, tree).map_err(|_| unknown)
        }
        read => read,
    }
}

/// Reads a whole document, its shard files included, into `out`, by syntax only: the objects of
/// each file, then the tables and the comments that end each of them, as one document.
#[cfg(feature = "engine")]
pub(crate) fn read_whole(text: &SceneText, out: &mut SourceTree) -> Result<(), SceneError> {
    let mut reader = SyntaxReader::new();
    let Some(&first) = text.shards.first() else {
        return reader.read(&text.text, out);
    };
    let mut files = Vec::with_capacity(text.shards.len() + 1);
    let mut header = SourceTree::new();
    reader.read(text.text.get(..first).unwrap_or_default(), &mut header)?;
    files.push(header);
    for shard in 0..text.shards.len() {
        let mut tree = SourceTree::new();
        let range = text.shard_range(shard);
        reader.read_shard(text.text.get(range).unwrap_or_default(), &mut tree)?;
        files.push(tree);
    }
    join(&files, out);
    Ok(())
}

/// Puts the files of one document, the header first, together in `out`.
#[cfg(feature = "engine")]
fn join(files: &[SourceTree], out: &mut SourceTree) {
    out.clear();
    if let Some(header) = files.first() {
        out.set_schema(header.schema());
        if let Some(format) = header.format() {
            out.set_format(format);
        }
        for table in header.head_tables() {
            copy_table(header, table, out);
        }
    }
    out.end_head();
    for file in files {
        for object in file.objects() {
            copy_object(file, object, object.id(), &[], out);
        }
    }
    out.begin_trailer();
    for file in files {
        for table in file.trailer_tables() {
            copy_table(file, table, out);
        }
    }
    let first = to_u32(out.comments.len());
    for file in files {
        for comment in file.tail_comments() {
            out.store_comment(comment);
        }
    }
    out.tail = (first, to_u32(out.comments.len()));
}

//! `scene.conflict.list` and `scene.conflict.set`, on a document edited in the track of the
//! call: the conflicts read from its header, and one of them settled by one edit of the
//! document, which one step of undo brings back.

use core::cell::RefCell;

use t3dd_command::{CommandError, DocumentId, EditCtx, ObserveCtx, OpenDocuments, Plan};

use crate::document::DocumentWriter;
use crate::edit::{Edit, EditError, EditedDocument, edit_in_track};
use crate::format::syntax::{SceneText, SourceTree, write_source_tree};
use crate::merge::codes::{CONFLICT_NOT_APPLICABLE, CONFLICT_NOT_FOUND};
use crate::merge::conflict::{MergeConflict, conflicts_of};
use crate::merge::files::{MergeHost, refused, tree_written};
use crate::merge::forms::{
    ConflictListArgs, ConflictListResult, ConflictPick, ConflictSetArgs, ConflictSetResult,
};
use crate::merge::settle::{Settled, settle_conflict};

/// Calls `read` with the document of handle `text` edited in the world of the call.
fn with_edited<R>(
    documents: &OpenDocuments,
    text: &str,
    read: impl FnOnce(&EditedDocument) -> R,
) -> Result<R, CommandError> {
    DocumentId::parse(text)
        .ok()
        .and_then(|document| documents.get(document))
        .and_then(|access| access.as_any().downcast_ref::<EditedDocument>())
        .map(read)
        .ok_or_else(|| EditError::WrongTrack.to_command())
}

/// The conflicts a document keeps, one page of them.
pub(crate) fn list_conflicts(
    args: &ConflictListArgs,
    ctx: &ObserveCtx<'_>,
) -> Result<ConflictListResult, CommandError> {
    let conflicts = ctx.with_module_state::<OpenDocuments, _>(|documents| {
        with_edited(documents, &args.document, |edited| {
            conflicts_of(edited.document().head())
        })
    })??;
    let limit = ctx.registry().page_limit(args.limit);
    Ok(ConflictListResult {
        conflicts: conflicts
            .iter()
            .skip(usize::try_from(args.offset).unwrap_or(usize::MAX))
            .take(usize::try_from(limit).unwrap_or(usize::MAX))
            .map(Into::into)
            .collect(),
        total: t3dd_base::saturated_u32(conflicts.len()),
    })
}

/// A conflict settled, not yet in the document.
struct Settling {
    /// The text of the document once settled.
    text: String,
    /// What is put where the conflict lies.
    value: Option<String>,
    /// The conflicts left.
    left: u32,
}

/// Settles the conflict `args` names in a copy of the text of `edited`.
fn settle(edited: &EditedDocument, args: &ConflictSetArgs) -> Result<Settling, CommandError> {
    let document = edited.document();
    let conflicts = conflicts_of(document.head());
    let conflict = conflicts
        .iter()
        .find(|conflict| conflict.identifier() == args.conflict)
        .ok_or_else(|| {
            CommandError::new(
                CONFLICT_NOT_FOUND,
                t3dd_base::message!("the document keeps no conflict of that identifier"; hint_command = "scene.conflict.list"),
            )
        })?;
    let mut value = value_of(conflict, args)?;
    let mut tree = SourceTree::new();
    tree_written(document, &mut DocumentWriter::new(), &mut tree)
        .map_err(|error| refused(t3dd_base::HasErrorCode::code(&error), &error))?;
    let mut settled = SourceTree::new();
    match settle_conflict(&tree, conflict, value.as_deref(), &mut settled) {
        Settled::Done => {}
        Settled::Gone => value = None,
        // The document written holds the conflicts its header holds.
        Settled::NotFound => {
            return Err(not_applicable(
                "the conflict is not in the text of the document",
            ));
        }
        Settled::NotApplicable(why) => return Err(not_applicable(why)),
    }
    let mut text = String::new();
    write_source_tree(&settled, &mut text);
    Ok(Settling {
        text,
        value,
        left: t3dd_base::saturated_u32(conflicts_of(&settled).len()),
    })
}

fn not_applicable(why: &str) -> CommandError {
    refused(CONFLICT_NOT_APPLICABLE, &why)
}

/// What is put where `conflict` lies: what the version picked held, or the value given.
fn value_of(
    conflict: &MergeConflict,
    args: &ConflictSetArgs,
) -> Result<Option<String>, CommandError> {
    match (args.pick, &args.value) {
        (Some(pick), None) => Ok(match pick {
            ConflictPick::Base => conflict.base.clone(),
            ConflictPick::Ours => conflict.ours.clone(),
            ConflictPick::Theirs => conflict.theirs.clone(),
        }),
        (None, Some(value)) => Ok(Some(value.clone())),
        _ => Err(CommandError::new(
            t3dd_command::codes::INVALID_ARGUMENTS,
            t3dd_base::message!("give `pick` or `value`, one of them"),
        )),
    }
}

/// Settles a conflict: one edit of the document, made by the command `label`.
pub(crate) fn set_conflict(
    args: &ConflictSetArgs,
    ctx: &mut EditCtx<'_>,
    label: &'static str,
) -> Result<ConflictSetResult, CommandError> {
    let host = MergeHost::of(ctx.site().registry())?;
    let settling = ctx.with_module_state::<OpenDocuments, _>(|documents| {
        with_edited(documents, &args.document, |edited| settle(edited, args))
    })???;
    let Settling { text, value, left } = settling;
    let file = host.read(&SceneText::from(text)).map_err(|error| {
        // What was given, put in the document, does not read: the document is left as it is.
        refused(CONFLICT_NOT_APPLICABLE, &error)
    })?;
    let file = RefCell::new(file);
    let document =
        DocumentId::parse(&args.document).map_err(|_| EditError::WrongTrack.to_command())?;
    edit_in_track(ctx, document, &Edit::RevertTo { file: &file }, label)?;
    Ok(ConflictSetResult { value, left })
}

/// What settling a conflict would do.
pub(crate) fn plan_conflict(
    args: &ConflictSetArgs,
    ctx: &ObserveCtx<'_>,
) -> Result<Plan, CommandError> {
    let settling = ctx.with_module_state::<OpenDocuments, _>(|documents| {
        with_edited(documents, &args.document, |edited| settle(edited, args))
    })???;
    Ok(Plan {
        summary: format!("settles the conflict {}", args.conflict),
        changes: vec![match &settling.value {
            Some(value) => format!("puts {value}"),
            None => String::from("takes away what is there"),
        }],
        ..Plan::default()
    })
}

//! The history of undo: linear undo, the selective path blocked, steps of tiles all or none,
//! a batch over two documents.

use super::*;
use crate::codes;
use crate::history::{StepSink, TileDiff, TileTarget, UndoRequest, write_tiles_all_or_none};
use crate::ids::{
    Author, AuthorId, AuthorKind, BatchId, InvocationId, StepGroup, StepNumber, StepScope,
};

fn scope(seq: u32, group: StepGroup) -> StepScope {
    StepScope {
        invocation: InvocationId {
            source: crate::ids::SourceId::live(1),
            seq,
        },
        group,
        label: "demo.set_value",
        author: Author {
            kind: AuthorKind::Person,
            id: AuthorId(0),
        },
    }
}

fn document(index: u32) -> DocumentId {
    DocumentId::from_raw(t3dd_base::RawHandle::new(index, core::num::NonZeroU32::MIN))
}

fn open(documents: &mut OpenDocuments, id: DocumentId) {
    documents.open(
        id,
        Box::new(TestDocument {
            value: 0,
            revision: 0,
        }),
    );
}

fn value(documents: &mut OpenDocuments, id: DocumentId) -> Option<i64> {
    documents
        .get_mut(id)
        .and_then(|access| access.as_any_mut().downcast_mut::<TestDocument>())
        .map(|test| test.value)
}

/// Sets the value of a document of test; gives back the one before.
fn set(documents: &mut OpenDocuments, id: DocumentId, to: i64) -> i64 {
    documents
        .get_mut(id)
        .and_then(|access| access.as_any_mut().downcast_mut::<TestDocument>())
        .map_or(0, |test| core::mem::replace(&mut test.value, to))
}

fn bounds() -> HistoryBounds {
    HistoryBounds {
        max_steps: 100,
        max_bytes: 1 << 20,
    }
}

#[test]
fn selective_undo_blocked_until_patent_reading() -> Outcome {
    let mut store = HistoryStore::new(bounds());
    let mut documents = OpenDocuments::default();
    let id = document(0);
    open(&mut documents, id);
    for (seq, to) in [(1, 10), (2, 20), (3, 30)] {
        let before = set(&mut documents, id, to);
        store.record(
            &scope(seq, StepGroup::Call),
            id,
            Box::new(SetValue { before, after: to }),
        )?;
    }
    let refused = store.undo(
        id,
        UndoRequest::Selective(StepNumber(1)),
        &mut documents,
        TickIndex(0),
    );
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(codes::SELECTIVE_UNDO_BLOCKED)
    );
    let refused = store.undo(id, UndoRequest::ByAuthor, &mut documents, TickIndex(0));
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(codes::SELECTIVE_UNDO_BLOCKED)
    );
    assert_eq!(value(&mut documents, id), Some(30));
    store.undo(id, UndoRequest::Last, &mut documents, TickIndex(0))?;
    assert_eq!(value(&mut documents, id), Some(20));
    store.undo(
        id,
        UndoRequest::Cascade(StepNumber(1)),
        &mut documents,
        TickIndex(0),
    )?;
    assert_eq!(value(&mut documents, id), Some(0));
    store.redo(id, &mut documents, TickIndex(0))?;
    assert_eq!(value(&mut documents, id), Some(10));
    Ok(())
}

#[test]
fn two_calls_same_objects_two_steps() -> Outcome {
    let mut store = HistoryStore::new(bounds());
    let mut documents = OpenDocuments::default();
    let id = document(0);
    open(&mut documents, id);
    store.record(
        &scope(1, StepGroup::Call),
        id,
        Box::new(SetValue {
            before: 0,
            after: 1,
        }),
    )?;
    store.record(
        &scope(2, StepGroup::Call),
        id,
        Box::new(SetValue {
            before: 1,
            after: 2,
        }),
    )?;
    assert_eq!(store.steps(id).map(|(steps, _)| steps.len()), Some(2));
    Ok(())
}

#[test]
fn batch_two_documents_undo_together() -> Outcome {
    let mut store = HistoryStore::new(bounds());
    let mut documents = OpenDocuments::default();
    let (first, second) = (document(0), document(1));
    open(&mut documents, first);
    open(&mut documents, second);
    let group = StepGroup::Batch(BatchId(7));
    set(&mut documents, first, 5);
    set(&mut documents, second, 6);
    store.record(
        &scope(1, group),
        first,
        Box::new(SetValue {
            before: 0,
            after: 5,
        }),
    )?;
    store.record(
        &scope(1, group),
        second,
        Box::new(SetValue {
            before: 0,
            after: 6,
        }),
    )?;
    let outcome = store.undo(
        first,
        UndoRequest::Group(group),
        &mut documents,
        TickIndex(0),
    )?;
    assert_eq!(outcome.steps.len(), 2);
    assert_eq!(
        (value(&mut documents, first), value(&mut documents, second)),
        (Some(0), Some(0))
    );
    Ok(())
}

#[test]
fn history_clear_restores() -> Outcome {
    let mut store = HistoryStore::new(bounds());
    let mut documents = OpenDocuments::default();
    let id = document(0);
    open(&mut documents, id);
    store.record(
        &scope(1, StepGroup::Call),
        id,
        Box::new(SetValue {
            before: 0,
            after: 1,
        }),
    )?;
    store.clear(id)?;
    assert_eq!(store.steps(id).map(|(steps, _)| steps.len()), Some(0));
    store.record(
        &scope(2, StepGroup::Call),
        id,
        Box::new(SetValue {
            before: 1,
            after: 2,
        }),
    )?;
    store.restore(id)?;
    assert_eq!(
        store
            .steps(id)
            .map(|(steps, applied)| (steps.len(), applied)),
        Some((2, 2))
    );
    assert_eq!(
        store.restore(id).err().map(|error| error.code()),
        Some(codes::NOTHING_TO_RESTORE)
    );
    Ok(())
}

/// A document of tiles whose tile `fail` refuses its write once.
struct Tiles {
    tiles: Vec<u8>,
    fail: Option<u32>,
}

impl TileTarget for Tiles {
    fn write_tile(&mut self, tile: u32, bytes: &[u8]) -> Result<(), CommandError> {
        if self.fail == Some(tile) {
            self.fail = None;
            return Err(crate::gate::internal());
        }
        let at = usize::try_from(tile).map_err(|_| crate::gate::internal())?;
        self.tiles[at] = bytes[0];
        Ok(())
    }
}

#[test]
fn tile_diff_entry_all_or_none() {
    let diffs: Vec<TileDiff> = (0..64)
        .map(|tile| TileDiff {
            tile,
            before: vec![0].into_boxed_slice(),
            after: vec![1].into_boxed_slice(),
        })
        .collect();
    let mut target = Tiles {
        tiles: vec![1; 64],
        fail: Some(39),
    };
    let refused = write_tiles_all_or_none(&mut target, &diffs, true);
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(codes::STEP_FAILED)
    );
    assert!(
        target.tiles.iter().all(|tile| *tile == 1),
        "the 39 first tiles came back"
    );
    assert!(write_tiles_all_or_none(&mut target, &diffs, true).is_ok());
    assert!(target.tiles.iter().all(|tile| *tile == 0));
}

#[test]
fn bounds_trim_the_oldest_steps() -> Outcome {
    let mut store = HistoryStore::new(HistoryBounds {
        max_steps: 2,
        max_bytes: 1 << 20,
    });
    let id = document(0);
    let mut trimmed = false;
    for seq in 0..4 {
        trimmed |= store
            .record(
                &scope(seq, StepGroup::Call),
                id,
                Box::new(SetValue {
                    before: 0,
                    after: 1,
                }),
            )?
            .removed_steps
            > 0;
    }
    assert!(trimmed);
    assert_eq!(store.steps(id).map(|(steps, _)| steps.len()), Some(2));
    Ok(())
}

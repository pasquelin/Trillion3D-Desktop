//! The history of undo: linear undo, the selective path blocked, steps of tiles all or none,
//! a batch over two documents.

use super::*;
use crate::codes;
use crate::gate::CallRequest;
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

#[test]
fn a_step_past_the_bound_moves_no_step() -> Outcome {
    let bounds = HistoryBounds {
        max_steps: 8,
        max_bytes: 1 << 20,
    };
    let kept = usize::try_from(bounds.max_steps)? - 1;
    let mut store = HistoryStore::new(bounds);
    let id = document(0);
    let entry = || -> Box<dyn UndoEntry> {
        Box::new(SetValue {
            before: 0,
            after: 1,
        })
    };
    // Past the bound twice over: the store has the room it keeps.
    for seq in 0..2 * bounds.max_steps {
        store.record(&scope(seq, StepGroup::Call), id, entry())?;
    }
    for seq in 2 * bounds.max_steps..6 * bounds.max_steps {
        let next = entry();
        let before = store.step_places(id);
        let mut recorded = None;
        let counted = allocation_counter::measure(|| {
            recorded = Some(store.record(&scope(seq, StepGroup::Call), id, next));
        })
        .count_total;
        assert_eq!(recorded.ok_or("recorded")??.removed_steps, 1);
        assert_eq!(counted, 0, "a step past the bound allocates nothing");
        // The oldest left by the front; every step that stays is where it was.
        let after = store.step_places(id);
        assert_eq!(after.len(), kept + 1);
        assert_eq!(after[..kept], before[1..]);
    }
    Ok(())
}

#[test]
fn undo_and_redo_after_the_oldest_steps_left() -> Outcome {
    let mut store = HistoryStore::new(HistoryBounds {
        max_steps: 4,
        max_bytes: 1 << 20,
    });
    let mut documents = OpenDocuments::default();
    let id = document(0);
    open(&mut documents, id);
    // Ten steps under a bound of four: the steps 7 to 10 stay, the first six left by the
    // front.
    for (seq, to) in (1..=10).enumerate() {
        let before = set(&mut documents, id, to);
        store.record(
            &scope(u32::try_from(seq)?, StepGroup::Call),
            id,
            Box::new(SetValue { before, after: to }),
        )?;
    }
    store.undo(id, UndoRequest::Last, &mut documents, TickIndex(0))?;
    assert_eq!(value(&mut documents, id), Some(9));
    store.undo(
        id,
        UndoRequest::Cascade(StepNumber(8)),
        &mut documents,
        TickIndex(0),
    )?;
    assert_eq!(value(&mut documents, id), Some(7));
    store.redo(id, &mut documents, TickIndex(0))?;
    assert_eq!(value(&mut documents, id), Some(8));
    // A new edit drops what could be redone, and takes the next number.
    let before = set(&mut documents, id, 20);
    store.record(
        &scope(11, StepGroup::Call),
        id,
        Box::new(SetValue { before, after: 20 }),
    )?;
    store.undo(id, UndoRequest::Last, &mut documents, TickIndex(0))?;
    assert_eq!(value(&mut documents, id), Some(8));
    store.redo(id, &mut documents, TickIndex(0))?;
    assert_eq!(value(&mut documents, id), Some(20));
    // A step that left cannot be named.
    let gone = store.undo(
        id,
        UndoRequest::Cascade(StepNumber(6)),
        &mut documents,
        TickIndex(0),
    );
    assert_eq!(
        gone.err().map(|error| error.code()),
        Some(codes::UNKNOWN_STEP)
    );
    store.undo(
        id,
        UndoRequest::Cascade(StepNumber(7)),
        &mut documents,
        TickIndex(0),
    )?;
    assert_eq!(value(&mut documents, id), Some(6));
    let listed = store.steps(id).map(|(steps, applied)| {
        let numbers: Vec<u64> = steps.iter().map(|step| step.number.0).collect();
        (numbers, applied)
    });
    assert_eq!(listed, Some((vec![7, 8, 11], 0)));
    Ok(())
}

#[test]
fn a_page_of_the_list_moves_no_step() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    track.history = HistoryStore::new(HistoryBounds {
        max_steps: 4,
        max_bytes: 1 << 20,
    });
    let id = document(0);
    // Room for eight, never more than five at once (the new one before the trim): the
    // ring never grows. Ten steps under a bound of four: the oldest left by the front,
    // the first kept at place 6, the ring wrapped.
    track.history.reserve_steps(id, 8);
    for seq in 0..10 {
        track.history.record(
            &scope(seq, StepGroup::Call),
            id,
            Box::new(SetValue {
                before: 0,
                after: 1,
            }),
        )?;
    }
    let before = track.history.step_places(id);
    assert!(
        before.windows(2).any(|pair| pair[1] < pair[0]),
        "the ring wraps: {before:?}"
    );
    let mut source = interface();
    let page = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("history.list", r#"{"document":"0v1","limit":2,"cursor":7}"#),
    )?;
    let page = page
        .result_as::<crate::commands::HistoryPage>()
        .ok_or("a page")?;
    let numbers: Vec<u64> = page.steps.iter().map(|step| step.step).collect();
    assert_eq!((numbers, page.next_cursor), (vec![8, 9], 9));
    // A page that ends just on the last step is the last page.
    assert_eq!(list_page(&registry, &mut track, 8, 2)?, (vec![9, 10], 0));
    // The readings laid nothing out: every step is where it was.
    assert_eq!(track.history.step_places(id), before);
    let one = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("history.get", r#"{"document":"0v1","step":10}"#),
    )?;
    let one = one
        .result_as::<crate::commands::HistoryPage>()
        .ok_or("a step")?;
    assert_eq!(
        one.steps.iter().map(|step| step.step).collect::<Vec<_>>(),
        [10]
    );
    assert_eq!(track.history.step_places(id), before);
    Ok(())
}

/// The numbers of the steps of a page of `history.list`, and its next cursor.
fn list_page(
    registry: &Registry,
    track: &mut Track,
    cursor: u64,
    limit: u32,
) -> Result<(Vec<u64>, u64), Box<dyn std::error::Error>> {
    let mut source = interface();
    let args = format!(r#"{{"document":"0v1","limit":{limit},"cursor":{cursor}}}"#);
    let page = call_on_track(
        registry,
        track,
        &mut source,
        CallRequest::json("history.list", &args),
    )?;
    let page = page
        .result_as::<crate::commands::HistoryPage>()
        .ok_or("a page")?;
    let numbers = page.steps.iter().map(|step| step.step).collect();
    Ok((numbers, page.next_cursor))
}

#[test]
fn the_cursor_of_the_list_skips_no_step_when_the_oldest_leaves() -> Outcome {
    // The bound of four steps holds past each call, when the boundary gives the history
    // its bounds from the settings.
    let mut values = settings();
    values.history_max_steps = 4;
    let registry = registry_past_bounds(&values, host(true), |_| Ok(()))?;
    let mut track = Track::open(&registry, MAIN)?;
    track.history = HistoryStore::new(HistoryBounds {
        max_steps: 4,
        max_bytes: 1 << 20,
    });
    let id = document(0);
    let record = |track: &mut Track, seq: u32| {
        track.history.record(
            &scope(seq, StepGroup::Call),
            id,
            Box::new(SetValue {
                before: 0,
                after: 1,
            }),
        )
    };
    for seq in 0..10 {
        record(&mut track, seq)?;
    }
    let (first, cursor) = list_page(&registry, &mut track, 0, 2)?;
    assert_eq!(first, [7, 8]);
    // A new step makes the oldest leave between two pages.
    record(&mut track, 10)?;
    let (second, _) = list_page(&registry, &mut track, cursor, 2)?;
    assert_eq!(second, [9, 10]);
    // A cursor on a step that left starts at the first one still there.
    let (from_gone, _) = list_page(&registry, &mut track, 6, 2)?;
    assert_eq!(from_gone, [8, 9]);
    Ok(())
}

#[test]
fn a_restored_step_and_a_step_done_after_the_clear_are_both_found() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    let id = document(0);
    let record = |track: &mut Track, seq: u32| {
        track.history.record(
            &scope(seq, StepGroup::Call),
            id,
            Box::new(SetValue {
                before: 0,
                after: 1,
            }),
        )
    };
    record(&mut track, 1)?;
    record(&mut track, 2)?;
    track.history.clear(id)?;
    record(&mut track, 3)?;
    // The reserve goes back under the step done since: the numbers stay in their order.
    track.history.restore(id)?;
    let mut source = interface();
    for wanted in [1, 3] {
        let args = format!(r#"{{"document":"0v1","step":{wanted}}}"#);
        let one = call_on_track(
            &registry,
            &mut track,
            &mut source,
            CallRequest::json("history.get", &args),
        )?;
        let one = one
            .result_as::<crate::commands::HistoryPage>()
            .ok_or("a step")?;
        assert_eq!(
            one.steps.iter().map(|step| step.step).collect::<Vec<_>>(),
            [wanted]
        );
    }
    Ok(())
}

#[test]
fn group_undo_refused_under_a_newer_step() -> Outcome {
    let mut store = HistoryStore::new(bounds());
    let mut documents = OpenDocuments::default();
    let id = document(0);
    open(&mut documents, id);
    let group = StepGroup::Batch(BatchId(3));
    set(&mut documents, id, 5);
    store.record(
        &scope(1, group),
        id,
        Box::new(SetValue {
            before: 0,
            after: 5,
        }),
    )?;
    set(&mut documents, id, 6);
    store.record(
        &scope(2, StepGroup::Call),
        id,
        Box::new(SetValue {
            before: 5,
            after: 6,
        }),
    )?;
    // A newer step covers the group: undoing the group alone would be selective.
    let refused = store.undo(id, UndoRequest::Group(group), &mut documents, TickIndex(0));
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(codes::SELECTIVE_UNDO_BLOCKED)
    );
    assert_eq!(value(&mut documents, id), Some(6));
    Ok(())
}

#[test]
fn absorbed_drag_marks_modified_and_clear_does_not() -> Outcome {
    let mut store = HistoryStore::new(bounds());
    let mut documents = OpenDocuments::default();
    let id = document(0);
    open(&mut documents, id);
    let drag = StepGroup::Gesture(crate::ids::GestureId(4));
    store.record(
        &scope(1, drag),
        id,
        Box::new(SetValue {
            before: 0,
            after: 1,
        }),
    )?;
    store.mark_saved(id);
    assert!(store.is_clean(id));
    // The drag goes on into the saved step: the document is no longer what was saved.
    store.record(
        &scope(2, drag),
        id,
        Box::new(SetValue {
            before: 1,
            after: 2,
        }),
    )?;
    assert_eq!(store.steps(id).map(|(steps, _)| steps.len()), Some(1));
    assert!(!store.is_clean(id));
    // Saved again, then cleared: the document did not change, it stays clean.
    store.mark_saved(id);
    store.clear(id)?;
    assert!(store.is_clean(id));
    Ok(())
}

#[test]
fn step_revision_is_the_document_revision() -> Outcome {
    let mut store = HistoryStore::new(bounds());
    let id = document(0);
    store.record_at(
        &scope(1, StepGroup::Call),
        id,
        crate::ids::Revision(42),
        Box::new(SetValue {
            before: 0,
            after: 1,
        }),
    )?;
    let revision = store
        .steps(id)
        .and_then(|(steps, _)| steps.first().map(|step| step.revision));
    assert_eq!(revision, Some(crate::ids::Revision(42)));
    Ok(())
}

#[test]
fn total_bound_trims_the_histories_of_a_track_to_their_share() -> Outcome {
    let step = SetValue {
        before: 0,
        after: 1,
    };
    let step_bytes = u64::try_from(step.bytes())?;
    // Room for one step of each of the two documents.
    let bound = 2 * step_bytes;
    let mut values = settings();
    values.history_max_total_bytes = bound;
    let registry = registry_past_bounds(&values, host(true), |_| Ok(()))?;
    let trimmed = registry.topic("history.trimmed").ok_or("a topic")?;
    registry
        .subscribe(crate::ids::SourceId::live(1), &[trimmed])
        .ok_or("subscribed")?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut track = Track::open(&registry, MAIN)?;
    let (first, second) = (document(0), document(1));
    for (seq, id) in [(1, first), (2, second), (3, first), (4, second)] {
        track.history.record(
            &scope(seq, StepGroup::Call),
            id,
            Box::new(SetValue {
                before: 0,
                after: 1,
            }),
        )?;
    }
    assert_eq!(track.history.total_bytes(), 4 * step_bytes);
    let documents = registry.hold_history_share(MAIN, TickIndex(0), &mut track.history);
    assert_eq!(documents, 2);
    assert!(track.history.total_bytes() <= bound);
    registry.sort_events(&mut sorter);
    assert_eq!(registry.read_events(&[trimmed], 0, 16).events.len(), 2);
    // Under the bound: nothing more goes.
    assert_eq!(
        registry.hold_history_share(MAIN, TickIndex(1), &mut track.history),
        0
    );
    Ok(())
}

/// A step of test that names the field it touches.
struct Keyed {
    key: crate::history::ChangeKey,
    keys: [crate::history::ChangeKey; 1],
    before: i64,
    after: i64,
}

impl Keyed {
    fn on(field: u32, before: i64, after: i64) -> Box<Self> {
        let key = crate::history::ChangeKey {
            object: t3dd_base::StableId::from_parts(1, 2),
            component: 0,
            field,
        };
        Box::new(Self {
            key,
            keys: [key],
            before,
            after,
        })
    }
}

impl crate::history::UndoEntry for Keyed {
    fn label(&self) -> &'static str {
        "demo.edit"
    }
    fn bytes(&self) -> usize {
        16
    }
    fn keys(&self) -> &[crate::history::ChangeKey] {
        &self.keys
    }
    fn revert(
        &self,
        target: &mut dyn crate::history::DocumentAccess,
        _ctx: &mut crate::history::UndoCtx,
    ) -> Result<crate::history::UndoProgress, CommandError> {
        test_document(target)?.value = self.before;
        Ok(crate::history::UndoProgress::Done)
    }
    fn reapply(
        &self,
        target: &mut dyn crate::history::DocumentAccess,
        _ctx: &mut crate::history::UndoCtx,
    ) -> Result<crate::history::UndoProgress, CommandError> {
        test_document(target)?.value = self.after;
        Ok(crate::history::UndoProgress::Done)
    }
    fn absorb(&mut self, next: &dyn crate::history::UndoEntry) -> bool {
        match next.as_any().downcast_ref::<Keyed>() {
            Some(next) if next.key == self.key => {
                self.after = next.after;
                true
            }
            _ => false,
        }
    }
    fn as_any(&self) -> &dyn core::any::Any {
        self
    }
}

#[test]
fn undo_under_a_gesture_that_went_on_past_it_is_refused() -> Outcome {
    let drag = StepGroup::Gesture(crate::ids::GestureId(9));
    for (agent_field, refused) in [(1, true), (2, false)] {
        let mut store = HistoryStore::new(bounds());
        let mut documents = OpenDocuments::default();
        let id = document(0);
        open(&mut documents, id);
        // A person drags the field 1; an agent edits a field; the drag goes on.
        set(&mut documents, id, 1);
        store.record(&scope(1, drag), id, Keyed::on(1, 0, 1))?;
        store.record(
            &scope(2, StepGroup::Call),
            id,
            Keyed::on(agent_field, 1, 50),
        )?;
        set(&mut documents, id, 2);
        store.record(&scope(3, drag), id, Keyed::on(1, 1, 2))?;
        assert_eq!(store.steps(id).map(|(steps, _)| steps.len()), Some(2));
        let undone = store.undo(id, UndoRequest::Last, &mut documents, TickIndex(0));
        if refused {
            // The same field: the value of before the agent's step would erase the drag.
            assert_eq!(
                undone.err().map(|error| error.code()),
                Some(codes::SELECTIVE_UNDO_BLOCKED)
            );
            assert_eq!(value(&mut documents, id), Some(2));
        } else {
            assert!(undone.is_ok());
        }
    }
    Ok(())
}

#[test]
fn saved_after_the_absorbed_step_is_lost() -> Outcome {
    let drag = StepGroup::Gesture(crate::ids::GestureId(9));
    let mut store = HistoryStore::new(bounds());
    let id = document(0);
    store.record(&scope(1, drag), id, Keyed::on(1, 0, 1))?;
    store.record(&scope(2, StepGroup::Call), id, Keyed::on(2, 0, 5))?;
    // Saved at the agent's step, after the drag's.
    store.mark_saved(id);
    assert!(store.is_clean(id));
    store.record(&scope(3, drag), id, Keyed::on(1, 1, 2))?;
    assert!(!store.is_clean(id), "the drag changed what was saved");
    Ok(())
}

#[test]
fn cascade_checks_every_step_before_undoing_the_first() -> Outcome {
    let drag = StepGroup::Gesture(crate::ids::GestureId(9));
    let mut store = HistoryStore::new(bounds());
    let mut documents = OpenDocuments::default();
    let id = document(0);
    open(&mut documents, id);
    // [G, A, B, C]: a drag on the field 1; an agent's two steps on the field 1, then one on
    // the field 2; the drag goes on past them all, covering A and B.
    store.record(&scope(1, drag), id, Keyed::on(1, 0, 1))?;
    store.record(&scope(2, StepGroup::Call), id, Keyed::on(1, 1, 2))?;
    store.record(&scope(3, StepGroup::Call), id, Keyed::on(1, 2, 3))?;
    store.record(&scope(4, StepGroup::Call), id, Keyed::on(2, 3, 4))?;
    store.record(&scope(5, drag), id, Keyed::on(1, 4, 5))?;
    let numbers: Vec<StepNumber> = store
        .steps(id)
        .map(|(steps, _)| steps.iter().map(|step| step.number).collect())
        .unwrap_or_default();
    assert_eq!(numbers.len(), 4);
    set(&mut documents, id, 5);
    // Down to A: B is covered while G stays; refused before C, not covered, is undone.
    let refused = store.undo(
        id,
        UndoRequest::Cascade(numbers[1]),
        &mut documents,
        TickIndex(0),
    );
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(codes::SELECTIVE_UNDO_BLOCKED)
    );
    assert_eq!(store.steps(id).map(|(_, applied)| applied), Some(4));
    assert_eq!(value(&mut documents, id), Some(5));
    // Down to G: the cover goes in the same call, nothing is refused.
    store.undo(
        id,
        UndoRequest::Cascade(numbers[0]),
        &mut documents,
        TickIndex(0),
    )?;
    assert_eq!(store.steps(id).map(|(_, applied)| applied), Some(0));
    assert_eq!(value(&mut documents, id), Some(0));
    Ok(())
}

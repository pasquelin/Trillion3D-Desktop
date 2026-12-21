//! The history of undo: linear undo, the selective path blocked, steps of tiles all or none,
//! a batch over two documents.

use super::*;
use crate::codes;
use crate::gate::CallRequest;
use crate::history::{
    StepSink, TileDiff, TileTarget, UndoCall, UndoRequest, write_tiles_all_or_none,
};
use crate::ids::{
    Author, AuthorId, AuthorKind, BatchId, InvocationId, StepGroup, StepNumber, StepScope,
};
use t3dd_base::test_support::{Outcome, allocations_of};

/// A call of an undo or a redo applied alone, at step 0.
const ALONE: UndoCall<'static> = UndoCall::at(TickIndex(0));

pub(super) fn scope(seq: u32, group: StepGroup) -> StepScope {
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
    DocumentId::from_raw(t3dd_base::test_support::handle_at(index))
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
        max_slices: crate::settings::defaults::HISTORY_MAX_SLICES,
        max_bytes: 1 << 20,
    }
}

/// A store of the bounds of these tests and one document open, of value 0: the store, the
/// documents and that document.
fn one_document_open() -> (HistoryStore, OpenDocuments, DocumentId) {
    let store = HistoryStore::new(bounds());
    let mut documents = OpenDocuments::default();
    let id = document(0);
    open(&mut documents, id);
    (store, documents, id)
}

/// One document open, its first step recorded: a call that set its value from 0 to 1.
fn first_step_recorded() -> Outcome<(HistoryStore, OpenDocuments, DocumentId)> {
    let (mut store, documents, id) = one_document_open();
    store.record(
        &scope(1, StepGroup::Call),
        id,
        Box::new(SetValue {
            before: 0,
            after: 1,
        }),
    )?;
    Ok((store, documents, id))
}

#[test]
fn selective_undo_blocked_until_patent_reading() -> Outcome {
    let (mut store, mut documents, id) = one_document_open();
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
        ALONE,
    );
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(codes::SELECTIVE_UNDO_BLOCKED)
    );
    let refused = store.undo(id, UndoRequest::ByAuthor, &mut documents, ALONE);
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(codes::SELECTIVE_UNDO_BLOCKED)
    );
    assert_eq!(value(&mut documents, id), Some(30));
    store.undo(id, UndoRequest::Last, &mut documents, ALONE)?;
    assert_eq!(value(&mut documents, id), Some(20));
    store.undo(
        id,
        UndoRequest::Cascade(StepNumber(1)),
        &mut documents,
        ALONE,
    )?;
    assert_eq!(value(&mut documents, id), Some(0));
    store.redo(id, &mut documents, ALONE)?;
    assert_eq!(value(&mut documents, id), Some(10));
    Ok(())
}

#[test]
fn two_calls_same_objects_two_steps() -> Outcome {
    let (mut store, _documents, id) = first_step_recorded()?;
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
    let outcome = store.undo(first, UndoRequest::Group(group), &mut documents, ALONE)?;
    assert_eq!(outcome.steps.len(), 2);
    assert_eq!(
        (value(&mut documents, first), value(&mut documents, second)),
        (Some(0), Some(0))
    );
    Ok(())
}

#[test]
fn history_clear_restores() -> Outcome {
    let (mut store, _documents, id) = first_step_recorded()?;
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
        max_slices: crate::settings::defaults::HISTORY_MAX_SLICES,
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
        max_slices: crate::settings::defaults::HISTORY_MAX_SLICES,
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
        let counted = allocations_of!(|| {
            recorded = Some(store.record(&scope(seq, StepGroup::Call), id, next));
        });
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
        max_slices: crate::settings::defaults::HISTORY_MAX_SLICES,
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
    store.undo(id, UndoRequest::Last, &mut documents, ALONE)?;
    assert_eq!(value(&mut documents, id), Some(9));
    store.undo(
        id,
        UndoRequest::Cascade(StepNumber(8)),
        &mut documents,
        ALONE,
    )?;
    assert_eq!(value(&mut documents, id), Some(7));
    store.redo(id, &mut documents, ALONE)?;
    assert_eq!(value(&mut documents, id), Some(8));
    // A new edit drops what could be redone, and takes the next number.
    let before = set(&mut documents, id, 20);
    store.record(
        &scope(11, StepGroup::Call),
        id,
        Box::new(SetValue { before, after: 20 }),
    )?;
    store.undo(id, UndoRequest::Last, &mut documents, ALONE)?;
    assert_eq!(value(&mut documents, id), Some(8));
    store.redo(id, &mut documents, ALONE)?;
    assert_eq!(value(&mut documents, id), Some(20));
    // A step that left cannot be named.
    let gone = store.undo(
        id,
        UndoRequest::Cascade(StepNumber(6)),
        &mut documents,
        ALONE,
    );
    assert_eq!(
        gone.err().map(|error| error.code()),
        Some(codes::UNKNOWN_STEP)
    );
    store.undo(
        id,
        UndoRequest::Cascade(StepNumber(7)),
        &mut documents,
        ALONE,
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
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    track.history = HistoryStore::new(HistoryBounds {
        max_steps: 4,
        max_slices: crate::settings::defaults::HISTORY_MAX_SLICES,
        max_bytes: 1 << 20,
    });
    let id = document(0);
    // Room for eight, never more than five at once (the new one before the trim): the
    // ring never grows. Ten steps under a bound of four: the oldest left by the front,
    // the first kept at place 6, the ring wrapped.
    assert_eq!(
        track.history.reserve_steps(id, 8),
        8,
        "the room of the ring"
    );
    for seq in 0..10 {
        record_on(&mut track, seq)?;
    }
    let before = track.history.step_places(id);
    assert!(
        before.windows(2).any(|pair| pair[1] < pair[0]),
        "the ring wraps: {before:?}"
    );
    assert_eq!(list_page(&registry, &mut track, 7, 2)?, (vec![8, 9], 9));
    // A page that ends just on the last step is the last page.
    assert_eq!(list_page(&registry, &mut track, 8, 2)?, (vec![9, 10], 0));
    // The readings laid nothing out: every step is where it was.
    assert_eq!(track.history.step_places(id), before);
    assert_eq!(get_step(&registry, &mut track, 10)?, [10]);
    assert_eq!(track.history.step_places(id), before);
    Ok(())
}

/// Records on `track` a step of the document `0v1`, made by the call `seq`.
fn record_on(track: &mut Track, seq: u32) -> Outcome {
    track.history.record(
        &scope(seq, StepGroup::Call),
        document(0),
        Box::new(SetValue {
            before: 0,
            after: 1,
        }),
    )?;
    Ok(())
}

/// The numbers of the steps `history.get` gives for `step` of the document `0v1`.
fn get_step(registry: &Registry, track: &mut Track, step: u64) -> Outcome<Vec<u64>> {
    let mut source = interface();
    let args = format!(r#"{{"document":"0v1","step":{step}}}"#);
    let one = call_on_track(
        registry,
        track,
        &mut source,
        CallRequest::json("history.get", &args),
    )?;
    let one = one
        .result_as::<crate::commands::HistoryPage>()
        .ok_or("a step")?;
    Ok(one.steps.iter().map(|step| step.step).collect())
}

/// The numbers of the steps of a page of `history.list`, and its next cursor.
fn list_page(
    registry: &Registry,
    track: &mut Track,
    cursor: u64,
    limit: u32,
) -> Outcome<(Vec<u64>, u64)> {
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
    // The bound of four steps is set twice: by the settings, which each boundary gives the
    // history as it opens (that of each `history.list` call), and by `HistoryStore::new`,
    // since `record_on` records outside any call, before any boundary has passed.
    let mut values = settings();
    values.history_max_steps = 4;
    let registry = registry_past_bounds(&values, host(true), |_| Ok(()))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    track.history = HistoryStore::new(HistoryBounds {
        max_steps: 4,
        max_slices: crate::settings::defaults::HISTORY_MAX_SLICES,
        max_bytes: 1 << 20,
    });
    for seq in 0..10 {
        record_on(&mut track, seq)?;
    }
    let (first, cursor) = list_page(&registry, &mut track, 0, 2)?;
    assert_eq!(first, [7, 8]);
    // A new step makes the oldest leave between two pages.
    record_on(&mut track, 10)?;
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
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let id = document(0);
    record_on(&mut track, 1)?;
    record_on(&mut track, 2)?;
    track.history.clear(id)?;
    record_on(&mut track, 3)?;
    // The reserve goes back under the step done since: the numbers stay in their order.
    track.history.restore(id)?;
    for wanted in [1, 3] {
        assert_eq!(get_step(&registry, &mut track, wanted)?, [wanted]);
    }
    Ok(())
}

#[test]
fn group_undo_refused_under_a_newer_step() -> Outcome {
    let (mut store, mut documents, id) = one_document_open();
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
    let refused = store.undo(id, UndoRequest::Group(group), &mut documents, ALONE);
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(codes::SELECTIVE_UNDO_BLOCKED)
    );
    assert_eq!(value(&mut documents, id), Some(6));
    Ok(())
}

#[test]
fn absorbed_drag_marks_modified_and_clear_does_not() -> Outcome {
    let (mut store, _documents, id) = one_document_open();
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
    let mut track = Track::open(&registry, TrackId::MAIN)?;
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
    let documents = registry.hold_history_share(TrackId::MAIN, TickIndex(0), &mut track.history);
    assert_eq!(documents, 2);
    assert!(track.history.total_bytes() <= bound);
    registry.sort_events(&mut sorter);
    assert_eq!(registry.read_events(&[trimmed], 0, 16).events.len(), 2);
    // Under the bound: nothing more goes.
    assert_eq!(
        registry.hold_history_share(TrackId::MAIN, TickIndex(1), &mut track.history),
        0
    );
    Ok(())
}

/// A track closed while node S5 publishes the bytes of its histories: the total of the process
/// counts none of them after.
#[test]
fn a_track_closed_under_node_s5_leaves_no_bytes_in_the_total() -> Outcome {
    let registry = std::rc::Rc::new(registry()?);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    track.history.record(
        &scope(1, StepGroup::Call),
        document(0),
        Box::new(SetValue {
            before: 0,
            after: 1,
        }),
    )?;
    let closing = std::rc::Rc::clone(&registry);
    crate::boundary::BEFORE_HISTORY_BYTES.with(|pause| {
        *pause.borrow_mut() = Some(Box::new(move || {
            closing.close_track(TrackId::MAIN);
        }));
    });
    registry.hold_history_share(TrackId::MAIN, TickIndex(0), &mut track.history);
    crate::boundary::BEFORE_HISTORY_BYTES.with(|pause| *pause.borrow_mut() = None);
    let inbound = registry
        .tracks
        .get(usize::from(TrackId::MAIN.to_raw()))
        .ok_or("the track")?;
    assert_eq!(
        inbound
            .history_bytes
            .load(core::sync::atomic::Ordering::Acquire),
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
    fn takes_several_boundaries(&self) -> bool {
        false
    }
    fn revert(
        &self,
        target: &mut dyn crate::history::DocumentAccess,
        _ctx: &mut crate::history::UndoCtx<'_>,
    ) -> Result<crate::history::UndoProgress, CommandError> {
        test_document(target)?.value = self.before;
        Ok(crate::history::UndoProgress::Done)
    }
    fn reapply(
        &self,
        target: &mut dyn crate::history::DocumentAccess,
        _ctx: &mut crate::history::UndoCtx<'_>,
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
        let (mut store, mut documents, id) = one_document_open();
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
        let undone = store.undo(id, UndoRequest::Last, &mut documents, ALONE);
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
    let (mut store, mut documents, id) = one_document_open();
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
    let refused = store.undo(id, UndoRequest::Cascade(numbers[1]), &mut documents, ALONE);
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(codes::SELECTIVE_UNDO_BLOCKED)
    );
    assert_eq!(store.steps(id).map(|(_, applied)| applied), Some(4));
    assert_eq!(value(&mut documents, id), Some(5));
    // Down to G: the cover goes in the same call, nothing is refused.
    store.undo(id, UndoRequest::Cascade(numbers[0]), &mut documents, ALONE)?;
    assert_eq!(store.steps(id).map(|(_, applied)| applied), Some(0));
    assert_eq!(value(&mut documents, id), Some(0));
    Ok(())
}

/// Records the step `seq` that sets the document of test to `to`.
fn record_set(
    store: &mut HistoryStore,
    documents: &mut OpenDocuments,
    id: DocumentId,
    (seq, to): (u32, i64),
) -> Outcome {
    let before = set(documents, id, to);
    store.record(
        &scope(seq, StepGroup::Call),
        id,
        Box::new(SetValue { before, after: to }),
    )?;
    Ok(())
}

#[test]
fn a_document_back_at_its_saved_step_is_clean_after_a_clear_and_a_restore() -> Outcome {
    let (mut store, mut documents, id) = one_document_open();
    record_set(&mut store, &mut documents, id, (1, 10))?;
    store.mark_saved(id);
    record_set(&mut store, &mut documents, id, (2, 20))?;
    store.clear(id)?;
    assert!(!store.is_clean(id));
    store.restore(id)?;
    assert!(!store.is_clean(id));
    store.undo(id, UndoRequest::Last, &mut documents, ALONE)?;
    assert_eq!(value(&mut documents, id), Some(10));
    assert!(store.is_clean(id), "back at the step it was saved at");
    Ok(())
}

#[test]
fn a_document_whose_first_steps_left_is_never_taken_for_the_one_never_edited() -> Outcome {
    let mut store = HistoryStore::new(HistoryBounds {
        max_steps: 2,
        max_slices: crate::settings::defaults::HISTORY_MAX_SLICES,
        max_bytes: 1 << 20,
    });
    let mut documents = OpenDocuments::default();
    let id = document(0);
    open(&mut documents, id);
    for (seq, to) in [(1, 10), (2, 20), (3, 30)] {
        record_set(&mut store, &mut documents, id, (seq, to))?;
    }
    for _ in 0..2 {
        store.undo(id, UndoRequest::Last, &mut documents, ALONE)?;
    }
    // Every step left is undone; the one that left is not: never saved, the document differs.
    assert_eq!(value(&mut documents, id), Some(10));
    assert!(!store.is_clean(id));
    Ok(())
}

#[test]
fn a_clear_that_finds_nothing_keeps_the_steps_set_aside() -> Outcome {
    let (mut store, _documents, id) = first_step_recorded()?;
    store.clear(id)?;
    assert_eq!(store.clear(id)?.steps, []);
    assert_eq!(store.restore(id)?.steps.len(), 1);
    Ok(())
}

#[test]
fn a_restore_keeps_the_history_under_its_bound_and_says_what_left() -> Outcome {
    let mut store = HistoryStore::new(HistoryBounds {
        max_steps: 4,
        max_slices: crate::settings::defaults::HISTORY_MAX_SLICES,
        max_bytes: 1 << 20,
    });
    let mut documents = OpenDocuments::default();
    let id = document(0);
    open(&mut documents, id);
    for seq in 1..=3 {
        record_set(&mut store, &mut documents, id, (seq, i64::from(seq)))?;
    }
    store.clear(id)?;
    for seq in 4..=6 {
        record_set(&mut store, &mut documents, id, (seq, i64::from(seq)))?;
    }
    let restored = store.restore(id)?;
    assert_eq!(restored.trimmed.map(|left| left.removed_steps), Some(2));
    assert_eq!(
        store
            .steps(id)
            .map(|(steps, applied)| (steps.len(), applied)),
        Some((4, 4))
    );
    // The steps left follow one another: undone, each gives the value before it.
    for expected in [5, 4, 3, 2] {
        store.undo(id, UndoRequest::Last, &mut documents, ALONE)?;
        assert_eq!(value(&mut documents, id), Some(expected));
    }
    Ok(())
}

/// What `history.restore` takes away to stay under the bound is announced, as an edit does.
#[test]
fn a_restore_past_the_bound_announces_what_left() -> Outcome {
    let mut values = settings();
    values.history_max_steps = 2;
    let registry = registry_past_bounds(&values, host(true), |_| Ok(()))?;
    let trimmed = registry.topic("history.trimmed").ok_or("a topic")?;
    registry
        .subscribe(crate::ids::SourceId::live(1), &[trimmed])
        .ok_or("subscribed")?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let id = document(1);
    let documents = track.world.resource::<OpenDocuments>().ok_or("documents")?;
    open(documents, id);
    for seq in 1..=2 {
        record_set(&mut track.history, documents, id, (seq, 1))?;
    }
    track.history.clear(id)?;
    record_set(&mut track.history, documents, id, (3, 2))?;
    let args = format!(r#"{{"document":"{id}"}}"#);
    let queued = registry.call(
        &mut interface(),
        CallRequest::json("history.restore", &args),
    );
    assert!(matches!(queued, crate::gate::CallTicket::Queued(_)));
    track.step(&registry);
    let out = drain(&registry);
    assert_eq!(out[0].status, crate::envelope::Status::Done);
    registry.sort_events(&mut sorter);
    assert_eq!(registry.read_events(&[trimmed], 0, 16).events.len(), 1);
    Ok(())
}

#[test]
fn steps_set_aside_go_before_one_that_followed_them() -> Outcome {
    let mut store = HistoryStore::new(HistoryBounds {
        max_steps: 2,
        max_slices: crate::settings::defaults::HISTORY_MAX_SLICES,
        max_bytes: 1 << 20,
    });
    let mut documents = OpenDocuments::default();
    let id = document(0);
    open(&mut documents, id);
    record_set(&mut store, &mut documents, id, (1, 10))?;
    store.clear(id)?;
    for seq in 2..=4 {
        record_set(&mut store, &mut documents, id, (seq, i64::from(seq)))?;
    }
    // The step 2 left: step 1 put back under step 3 would undo to a value that never came
    // before it.
    assert_eq!(
        store.restore(id).err().map(|error| error.code()),
        Some(codes::NOTHING_TO_RESTORE)
    );
    Ok(())
}

#[test]
fn the_steps_after_a_clear_or_a_restore_find_their_room() -> Outcome {
    let (mut store, mut documents, id) = one_document_open();
    let count = 50;
    for restores in [false, true] {
        for seq in 0..count {
            record_set(&mut store, &mut documents, id, (seq, i64::from(seq)))?;
        }
        store.clear(id)?;
        if restores {
            store.restore(id)?;
            store.clear(id)?;
        }
        for seq in 0..count {
            let entry = Box::new(SetValue {
                before: 0,
                after: 1,
            });
            let mut recorded = None;
            let counted = allocations_of!(|| {
                recorded = Some(store.record(&scope(seq, StepGroup::Call), id, entry));
            });
            recorded.ok_or("recorded")??;
            assert_eq!(counted, 0, "restores {restores}, step {seq}");
        }
        store.clear(id)?;
    }
    Ok(())
}

/// An entry that announces no byte and says it is done at its run `ends_at`, or never (`None`).
/// Past `most` runs it panics: a test without the bound fails instead of running for ever.
struct Sliced {
    runs: std::sync::atomic::AtomicU32,
    ends_at: Option<u32>,
    most: u32,
}

impl Sliced {
    fn new(ends_at: Option<u32>, most: u32) -> Box<Self> {
        Box::new(Self {
            runs: 0.into(),
            ends_at,
            most,
        })
    }

    fn run(&self) -> Result<UndoProgress, CommandError> {
        let runs = 1 + self.runs.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        assert!(runs <= self.most, "an entry without an end runs for ever");
        Ok(if self.ends_at == Some(runs) {
            UndoProgress::Done
        } else {
            UndoProgress::Continue
        })
    }
}

impl UndoEntry for Sliced {
    fn label(&self) -> &'static str {
        "demo.set_value"
    }
    fn bytes(&self) -> usize {
        0
    }
    fn keys(&self) -> &[ChangeKey] {
        &[]
    }
    fn takes_several_boundaries(&self) -> bool {
        true
    }
    fn revert(
        &self,
        _target: &mut dyn DocumentAccess,
        _ctx: &mut UndoCtx<'_>,
    ) -> Result<UndoProgress, CommandError> {
        self.run()
    }
    fn reapply(
        &self,
        _target: &mut dyn DocumentAccess,
        _ctx: &mut UndoCtx<'_>,
    ) -> Result<UndoProgress, CommandError> {
        self.run()
    }
    fn absorb(&mut self, _next: &dyn UndoEntry) -> bool {
        false
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `one_document_open`, its history under the lowest `history.max_slices`.
fn few_slices() -> (HistoryStore, OpenDocuments, DocumentId, u32) {
    let (mut store, documents, id) = one_document_open();
    let most = crate::settings::bounds::HISTORY_MAX_SLICES_LEAST;
    store.set_bounds(HistoryBounds {
        max_slices: most,
        ..store.bounds()
    });
    (store, documents, id, most)
}

#[test]
fn an_entry_that_never_ends_fails_its_step() -> Outcome {
    // The rollback of a batch, every slice at once.
    let (mut store, mut documents, id, most) = few_slices();
    let batch = scope(1, StepGroup::Batch(BatchId(1)));
    store.record(&batch, id, Sliced::new(None, most))?;
    let failed = store.rollback_scope(&batch, &mut documents);
    assert_eq!(
        failed.err().map(|error| error.code()),
        Some(codes::STEP_FAILED)
    );
    // An undo, one slice per boundary: it ends too, and no longer holds its document.
    let (mut store, mut documents, id, most) = few_slices();
    store.record(&scope(1, StepGroup::Call), id, Sliced::new(None, most))?;
    let mut boundaries = 1;
    let failed = loop {
        match store.undo(id, UndoRequest::Last, &mut documents, ALONE) {
            Ok(outcome) => assert!(outcome.unfinished),
            Err(error) => break error,
        }
        boundaries += 1;
    };
    assert_eq!((failed.code(), boundaries), (codes::STEP_FAILED, most));
    assert!(!store.is_sliced(id));
    Ok(())
}

/// A step that never ends says what its failure leaves, as it ran: an undo alone leaves its
/// document halfway and starts over when called again; the edit of a batch all or nothing has
/// every step put back; a step of a batch that is not keeps the steps before; a rollback that
/// never ends stops there, its document halfway, the other steps of the batch maybe applied. The
/// undo of a batch that is not all or nothing is `a_batch_fails_an_undo_said_short_that_never_ends`.
/// Faults caught: one text for every place, one that says a state the failure does not leave, the
/// place of an undo lost on the way (an edit is given its place here: a debug build stops a batch
/// whose edit asks to run again).
#[test]
fn a_step_that_never_ends_says_what_it_leaves() -> Outcome {
    use crate::history::{StepPlace, never_ends};
    let text = crate::envelope::message_text;
    let mut said = Vec::new();
    // An undo alone, one slice per boundary.
    let (mut store, mut documents, id, most) = few_slices();
    store.record(&scope(1, StepGroup::Call), id, Sliced::new(None, most))?;
    let failed = loop {
        if let Err(error) = store.undo(id, UndoRequest::Last, &mut documents, ALONE) {
            break error;
        }
    };
    said.push((
        StepPlace::Alone,
        text(&failed.error),
        "the document stays halfway",
    ));
    // The rollback of a batch, every slice at once.
    let (mut store, mut documents, id, most) = few_slices();
    let batch = scope(1, StepGroup::Batch(BatchId(1)));
    store.record(&batch, id, Sliced::new(None, most))?;
    let failed = store
        .rollback_scope(&batch, &mut documents)
        .err()
        .ok_or("the rollback fails")?;
    let failed = text(&failed);
    let (told, left) = failed
        .split_once("; steps of the batch still applied:")
        .ok_or("the documents left")?;
    assert_eq!(
        left,
        format!(" document {id} down to step 1, its step 1 half undone")
    );
    said.push((
        StepPlace::Rollback,
        told.to_owned(),
        "its other steps may stay applied",
    ));
    // An edit that asks to run again for ever, as a step of a batch, all or nothing or not.
    for (place, phrase) in [
        (StepPlace::AtomicBatch, "every step it applied is put back"),
        (StepPlace::Batch, "the steps before it stay applied"),
    ] {
        let (outcome, _) = crate::batch::run_while_asked(
            || (Ok(crate::decl::Applied::Done), true),
            || most,
            place,
        );
        let failed = outcome.err().ok_or("the edit fails")?;
        said.push((place, text(&failed), phrase));
    }
    for (place, told, phrase) in &said {
        assert_eq!(*told, text(&never_ends(most, *place)), "{place:?}");
        assert!(told.contains(phrase), "{place:?}: {told}");
    }
    for (rank, (place, told, _)) in said.iter().enumerate() {
        for (other, others, _) in &said[rank + 1..] {
            assert_ne!(told, others, "{place:?} and {other:?}");
        }
    }
    Ok(())
}

/// A rollback that never ends after it undid a step keeps the advice of a rollback: the batch
/// does not go on, so the steps left are undone with `history.undo`. Fault caught: the advice of
/// a call alone, which says the same call goes on and to redo a step onto a document halfway.
#[test]
fn a_rollback_stopped_after_a_step_says_to_undo_the_rest() -> Outcome {
    let (mut store, mut documents, id, most) = few_slices();
    let batch = scope(1, StepGroup::Batch(BatchId(1)));
    store.record(&batch, id, Sliced::new(None, most))?;
    store.record(&batch, id, Sliced::new(Some(1), most))?;
    let failed = store
        .rollback_scope(&batch, &mut documents)
        .err()
        .ok_or("the rollback fails")?;
    assert_eq!(failed.code(), codes::STEP_FAILED);
    let text = crate::envelope::message_text(&failed);
    assert!(text.contains("already undone"), "{text}");
    let mut hint = String::new();
    failed
        .0
        .message
        .write_hint(&crate::envelope::EngineNames, &mut hint)?;
    assert!(hint.contains("with history.undo"), "{hint}");
    assert!(!hint.contains("the same call goes on"), "{hint}");
    Ok(())
}

/// The bytes an entry announces say nothing of its slices: one that announces none ends at its
/// last slice allowed, undone then redone.
#[test]
fn an_entry_of_no_byte_ends_at_its_last_slice() -> Outcome {
    let (mut store, mut documents, id, most) = few_slices();
    store.record(
        &scope(1, StepGroup::Call),
        id,
        Sliced::new(Some(most), most),
    )?;
    for _ in 1..most {
        assert!(
            store
                .undo(id, UndoRequest::Last, &mut documents, ALONE)?
                .unfinished
        );
    }
    let done = store.undo(id, UndoRequest::Last, &mut documents, ALONE)?;
    assert_eq!((done.unfinished, done.steps.len()), (false, 1));
    Ok(())
}

/// An undo or a redo stopped by the bound leaves its document halfway: it no longer counts as
/// saved, its step keeps its place, and the same call under a higher bound starts over and ends.
#[test]
fn a_step_stopped_halfway_is_not_saved_and_starts_over() -> Outcome {
    let (mut store, mut documents, id, most) = few_slices();
    let runs = 2 * most;
    store.record(
        &scope(1, StepGroup::Call),
        id,
        Sliced::new(Some(runs), runs),
    )?;
    store.mark_saved(id);
    let mut undo = |store: &mut HistoryStore| loop {
        match store.undo(id, UndoRequest::Last, &mut documents, ALONE) {
            Ok(outcome) if outcome.unfinished => {}
            ended => break ended,
        }
    };
    let failed = undo(&mut store).err().ok_or("stopped by the bound")?;
    assert_eq!(failed.code(), codes::STEP_FAILED);
    let said = crate::envelope::message_text(&failed.error);
    assert!(said.contains("halfway"), "{said}");
    assert!(!store.is_clean(id), "halfway, not what was saved");
    assert_eq!(store.steps(id).map(|(_, applied)| applied), Some(1));
    // One slice more allowed than it takes from its first: gone on from the last, it would fail.
    store.set_bounds(HistoryBounds {
        max_slices: most + 1,
        ..store.bounds()
    });
    assert_eq!(undo(&mut store)?.steps.len(), 1);
    // A redo, from the saved state: the undo ends at its first run, the redo never does.
    let (mut store, mut documents, id, most) = few_slices();
    store.record(
        &scope(1, StepGroup::Call),
        id,
        Sliced::new(Some(1), 1 + most),
    )?;
    store.undo(id, UndoRequest::Last, &mut documents, ALONE)?;
    store.mark_saved(id);
    assert!(store.is_clean(id));
    while store
        .redo(id, &mut documents, ALONE)
        .is_ok_and(|outcome| outcome.unfinished)
    {}
    assert!(!store.is_sliced(id) && !store.is_clean(id));
    Ok(())
}

/// An edit of a value from 0 to 10 whose undo and redo pass by 5: the undo takes `undo` slices;
/// `None`, it fails at its second one, the document left at 5, until it is `mended`.
pub(crate) struct ByHalves {
    pub(crate) undo: Option<u32>,
    pub(crate) mended: std::sync::Arc<core::sync::atomic::AtomicBool>,
}

impl ByHalves {
    fn set(target: &mut dyn DocumentAccess, to: i64) -> Result<(), CommandError> {
        let document = crate::tests::test_document(target)?;
        document.value = to;
        document.revision += 1;
        Ok(())
    }
}

impl UndoEntry for ByHalves {
    fn label(&self) -> &'static str {
        "demo.set_value"
    }
    fn bytes(&self) -> usize {
        8
    }
    fn keys(&self) -> &[ChangeKey] {
        &[]
    }
    fn takes_several_boundaries(&self) -> bool {
        true
    }
    fn revert(
        &self,
        target: &mut dyn DocumentAccess,
        ctx: &mut UndoCtx<'_>,
    ) -> Result<UndoProgress, CommandError> {
        match self.undo {
            None if ctx.slice > 0 && !self.mended.load(core::sync::atomic::Ordering::Relaxed) => {
                Err(CommandError::new(
                    codes::STEP_FAILED,
                    t3dd_base::message!("the rest of the step could not be put back"),
                ))
            }
            slices if ctx.slice + 1 >= slices.unwrap_or(2) => {
                Self::set(target, 0)?;
                Ok(UndoProgress::Done)
            }
            _ => {
                Self::set(target, 5)?;
                Ok(UndoProgress::Continue)
            }
        }
    }
    fn reapply(
        &self,
        target: &mut dyn DocumentAccess,
        _ctx: &mut UndoCtx<'_>,
    ) -> Result<UndoProgress, CommandError> {
        Self::set(target, 10)?;
        Ok(UndoProgress::Done)
    }
    fn absorb(&mut self, _next: &dyn UndoEntry) -> bool {
        false
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A document saved halfway through an undo that failed is saved as long as it stays so; once the
/// undo ended and was redone, it holds the whole step, which is not what was saved.
#[test]
fn a_document_saved_halfway_is_not_saved_once_whole() -> Outcome {
    let (mut store, mut documents, id, most) = few_slices();
    set(&mut documents, id, 10);
    let undo = Some(most + 1);
    store.record(
        &scope(1, StepGroup::Call),
        id,
        Box::new(ByHalves {
            undo,
            mended: Default::default(),
        }),
    )?;
    let undo = |store: &mut HistoryStore, documents: &mut OpenDocuments| loop {
        match store.undo(id, UndoRequest::Last, documents, ALONE) {
            Ok(outcome) if outcome.unfinished => assert!(!store.is_clean(id), "cut"),
            ended => break ended,
        }
    };
    store.mark_saved(id);
    let failed = undo(&mut store, &mut documents).err().ok_or("the bound")?;
    assert_eq!(failed.halfway, [(id, StepNumber(1))]);
    assert_eq!(value(&mut documents, id), Some(5));
    store.mark_saved(id);
    assert!(store.is_clean(id), "saved as it is, at 5");
    store.set_bounds(HistoryBounds {
        max_slices: most + 1,
        ..store.bounds()
    });
    assert_eq!(undo(&mut store, &mut documents)?.steps.len(), 1);
    assert!(!store.is_clean(id), "at 0, saved at 5");
    store.redo(id, &mut documents, ALONE)?;
    assert_eq!(value(&mut documents, id), Some(10));
    assert!(!store.is_clean(id), "at 10, saved at 5");
    Ok(())
}

/// A group whose second document cannot be undone at all, closed meanwhile: the failure names the
/// first, undone by the same run.
#[test]
fn a_group_undo_that_fails_at_once_names_the_documents_before() -> Outcome {
    let (mut store, mut documents, first) = one_document_open();
    let second = document(1);
    open(&mut documents, second);
    let group = StepGroup::Batch(BatchId(1));
    for id in [first, second] {
        let edit = crate::tests::SetValue {
            before: 0,
            after: 5,
        };
        store.record(&scope(1, group), id, Box::new(edit))?;
    }
    assert!(documents.close(second).is_some());
    let failed = store
        .undo(first, UndoRequest::Group(group), &mut documents, ALONE)
        .err()
        .ok_or("the closed document")?;
    assert_eq!(failed.code(), codes::NOT_FOUND);
    assert_eq!(failed.steps, [(first, StepNumber(1))]);
    assert_eq!(failed.halfway, []);
    Ok(())
}

/// A document saved halfway, then a step redone and undone over the part it held: at the step of
/// the save again, its value is not the one saved.
#[test]
fn a_step_redone_over_a_document_saved_halfway_unsaves_it() -> Outcome {
    let (mut store, mut documents, id) = one_document_open();
    let half = ByHalves {
        undo: None,
        mended: Default::default(),
    };
    store.record(&scope(1, StepGroup::Call), id, Box::new(half))?;
    let newer = crate::tests::SetValue {
        before: 10,
        after: 7,
    };
    store.record(&scope(2, StepGroup::Call), id, Box::new(newer))?;
    store.undo(id, UndoRequest::Last, &mut documents, ALONE)?;
    while store
        .undo(id, UndoRequest::Last, &mut documents, ALONE)
        .is_ok_and(|outcome| outcome.unfinished)
    {}
    assert_eq!(value(&mut documents, id), Some(5));
    store.mark_saved(id);
    store.redo(id, &mut documents, ALONE)?;
    store.undo(id, UndoRequest::Last, &mut documents, ALONE)?;
    assert_eq!(value(&mut documents, id), Some(10));
    assert!(!store.is_clean(id), "at 10, saved at 5");
    Ok(())
}

/// What [`group_cut`] gives: the store, its documents, the two of the group, the group.
type GroupCut = (HistoryStore, OpenDocuments, [DocumentId; 2], StepGroup);

/// A group of one step on each of two documents, the second undone in two slices, its undo cut
/// there by a first call.
fn group_cut() -> Result<GroupCut, Box<dyn std::error::Error>> {
    let (mut store, mut documents, first) = one_document_open();
    let second = document(1);
    open(&mut documents, second);
    let group = StepGroup::Batch(BatchId(1));
    let quick = crate::tests::SetValue {
        before: 0,
        after: 5,
    };
    store.record(&scope(1, group), first, Box::new(quick))?;
    let slow = ByHalves {
        undo: Some(2),
        mended: Default::default(),
    };
    store.record(&scope(1, group), second, Box::new(slow))?;
    let cut = store.undo(first, UndoRequest::Group(group), &mut documents, ALONE)?;
    assert!(cut.unfinished && store.is_sliced(second));
    Ok((store, documents, [first, second], group))
}

/// The group ended by a later boundary than that of the document named: the revision is still
/// that of the document named.
#[test]
fn a_group_undo_resumed_gives_the_revision_of_the_document_named() -> Outcome {
    let (mut store, mut documents, [first, second], group) = group_cut()?;
    let done = store.undo(first, UndoRequest::Group(group), &mut documents, ALONE)?;
    assert_eq!(
        done.steps,
        [(first, StepNumber(1)), (second, StepNumber(1))]
    );
    let revision = documents.get_mut(first).map(|access| access.revision());
    assert_ne!(revision, Some(Revision(0)));
    assert_eq!(Some(done.revision), revision);
    Ok(())
}

/// The first document changed, by an edit that did not name it, while the second is cut: the group
/// cannot go on. Its failure names the second, left halfway, and holds it no more; the first,
/// redone since, is not said undone.
#[test]
fn a_group_undo_refused_on_its_way_frees_the_document_cut() -> Outcome {
    let (mut store, mut documents, [first, second], group) = group_cut()?;
    let by = scope(9, StepGroup::Call).invocation;
    store.claim_cut(by);
    store.redo(first, &mut documents, ALONE)?;
    let newer = crate::tests::SetValue {
        before: 5,
        after: 6,
    };
    store.record(&scope(2, StepGroup::Call), first, Box::new(newer))?;
    let failed = store
        .undo(first, UndoRequest::Group(group), &mut documents, ALONE)
        .err()
        .ok_or("covered by the newer step")?;
    let failed = store.give_up(by, failed);
    assert_eq!(failed.code(), codes::SELECTIVE_UNDO_BLOCKED);
    assert_eq!(failed.steps, []);
    assert_eq!(failed.halfway, [(second, StepNumber(1))]);
    assert!(!store.is_sliced(second), "free for its next edit");
    Ok(())
}

/// A step left halfway then dropped by a new edit takes no place any more; its part stays in the
/// document, which is still not at what was saved before.
#[test]
fn a_step_halfway_then_dropped_gives_its_place_back() -> Outcome {
    let (mut store, mut documents, id, most) = few_slices();
    store.mark_saved(id);
    for seq in 1..4 {
        let never = Sliced::new(Some(1), 1 + most);
        store.record(&scope(seq, StepGroup::Call), id, never)?;
        store.undo(id, UndoRequest::Last, &mut documents, ALONE)?;
        while store
            .redo(id, &mut documents, ALONE)
            .is_ok_and(|outcome| outcome.unfinished)
        {}
        assert_eq!(
            store.halves(id),
            1,
            "only the step that can still be redone"
        );
        assert!(!store.is_clean(id));
    }
    let edit = crate::tests::SetValue {
        before: 0,
        after: 5,
    };
    store.record(&scope(9, StepGroup::Call), id, Box::new(edit))?;
    assert_eq!(store.halves(id), 0);
    store.undo(id, UndoRequest::Last, &mut documents, ALONE)?;
    assert!(!store.is_clean(id), "the part of the dropped steps stays");
    store.mark_saved(id);
    assert!(store.is_clean(id));
    Ok(())
}

/// A document saved whole is saved again once a step that failed halfway was undone then redone.
#[test]
fn a_document_saved_whole_is_saved_again_once_whole() -> Outcome {
    let (mut store, mut documents, id, most) = few_slices();
    let undo = Some(most + 1);
    store.record(
        &scope(1, StepGroup::Call),
        id,
        Box::new(ByHalves {
            undo,
            mended: Default::default(),
        }),
    )?;
    store.mark_saved(id);
    for max_slices in [most, most + 1] {
        store.set_bounds(HistoryBounds {
            max_slices,
            ..store.bounds()
        });
        while store
            .undo(id, UndoRequest::Last, &mut documents, ALONE)
            .is_ok_and(|outcome| outcome.unfinished)
        {}
        assert!(!store.is_clean(id));
    }
    store.redo(id, &mut documents, ALONE)?;
    assert!(store.is_clean(id), "at 10 again, what was saved");
    Ok(())
}

/// A restore during an undo cut between two boundaries would put steps under the one that goes
/// on: refused, the reserve and the undo as they were.
#[test]
fn a_restore_waits_for_the_end_of_an_undo() -> Outcome {
    let (mut store, mut documents, id, _) = few_slices();
    store.record(&scope(1, StepGroup::Call), id, Sliced::new(Some(1), 1))?;
    store.clear(id)?;
    store.record(&scope(2, StepGroup::Call), id, Sliced::new(Some(2), 2))?;
    let cut = store.undo(id, UndoRequest::Last, &mut documents, ALONE)?;
    assert!(cut.unfinished);
    assert_eq!(
        store.restore(id).err().map(|error| error.code()),
        Some(codes::INVALID_STATE)
    );
    let done = store.undo(id, UndoRequest::Last, &mut documents, ALONE)?;
    assert_eq!((done.unfinished, done.steps.len()), (false, 1));
    assert_eq!(store.restore(id)?.steps.len(), 1);
    Ok(())
}

/// Tiles of which `broken` refuse every write once `left` writes went through.
struct Breaking {
    tiles: Vec<u8>,
    broken: [u32; 2],
    left: u32,
}

impl TileTarget for Breaking {
    fn write_tile(&mut self, tile: u32, bytes: &[u8]) -> Result<(), CommandError> {
        if self.left == 0 && self.broken.contains(&tile) {
            return Err(crate::gate::internal());
        }
        self.left = self.left.saturating_sub(1);
        self.tiles[usize::try_from(tile).map_err(|_| crate::gate::internal())?] = bytes[0];
        Ok(())
    }
}

#[test]
fn a_tile_that_cannot_return_stops_none_of_the_others() {
    let diffs: Vec<TileDiff> = (0..4)
        .map(|tile| TileDiff {
            tile,
            before: vec![0].into_boxed_slice(),
            after: vec![1].into_boxed_slice(),
        })
        .collect();
    let mut target = Breaking {
        tiles: vec![1; 4],
        broken: [3, 1],
        left: 3,
    };
    let failed = write_tiles_all_or_none(&mut target, &diffs, true).err();
    assert_eq!(
        failed.as_ref().map(|error| error.code()),
        Some(codes::STEP_FAILED)
    );
    assert_eq!(target.tiles, [1, 0, 1, 1]);
    assert!(
        failed.is_some_and(|error| error.to_string().contains("nor could 1 of")),
        "the answer says what did not return"
    );
}

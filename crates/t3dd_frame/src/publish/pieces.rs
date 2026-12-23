//! The lanes a step that says again what a late view missed goes on in
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
//! §3.9). Such a step publishes what several steps said: more than any step of a calm play, in as
//! many cases. A case full goes on in a lane of a list the launch of its lot filled with the spares
//! of the reserve, instead of growing: the step hands over more lanes, each at the room, and the
//! room of the track never follows a delay. The parts of the walk share the list without a lock.

use core::sync::atomic::{AtomicU32, Ordering};

use atomic_refcell::{AtomicRefCell, AtomicRefMut};
use t3dd_alloc::FrameBuffer;
use t3dd_tasks::OutputError;

use super::lanes::LaneReserve;
use super::record::TransformRecord;

/// Fixed (format): no lane of a list.
const NONE: u32 = u32::MAX;

/// Fixed (format): the rank to take of a list that ran short, or that is closed: past every rank,
/// and far enough from the end of the count that the parts which add to it never wrap it.
const SHORT: u32 = 1 << 31;

/// One lane of a list, and the rank of the one its case filled after it.
struct Piece {
    lane: FrameBuffer<TransformRecord>,
    after: u32,
}

/// The lanes ready for the cases of one family, each taken by one part.
#[derive(Default)]
pub(crate) struct PieceList {
    pieces: Vec<AtomicRefCell<Piece>>,
    /// The rank of the next lane to take; past the list, none is left, and at `SHORT` or past it a
    /// case asked for one more.
    next: AtomicU32,
}

impl PieceList {
    /// Room for `lanes` lanes, made when the marks of the reserve rose, so that no delay makes it.
    pub(crate) fn hold(&mut self, lanes: usize) {
        self.pieces
            .reserve_exact(lanes.saturating_sub(self.pieces.len()));
    }

    /// Fills the list with `wanted` lanes at the room of `reserve`: its spares first, then lanes
    /// made. Off the steps, at the launch of a lot.
    pub(crate) fn fill(&mut self, wanted: usize, reserve: &mut LaneReserve<TransformRecord>) {
        for piece in &mut self.pieces {
            reserve.raise_to_room(&mut piece.get_mut().lane);
        }
        let missing = wanted.saturating_sub(self.pieces.len());
        self.pieces.reserve(missing);
        reserve.place_past(missing);
        while self.pieces.len() < wanted {
            let Some(lane) = reserve.spare_or_made() else {
                return;
            };
            self.pieces
                .push(AtomicRefCell::new(Piece { lane, after: NONE }));
        }
    }

    /// Makes each lane below `room` again at it, the spares left whole: in the step that raised the
    /// room, for the step of its lot that says again, still to come.
    pub(crate) fn raise(&mut self, room: usize) {
        for piece in &mut self.pieces {
            let lane = &mut piece.get_mut().lane;
            if lane.capacity() < room {
                *lane = FrameBuffer::new(lane.account(), room);
            }
        }
    }

    /// Opens the list to a round, every lane to take; or closes it (`open` false), so that the
    /// cases grow.
    #[inline]
    pub(crate) fn start(&self, open: bool) {
        let next = if open { 0 } else { SHORT };
        self.next.store(next, Ordering::Relaxed);
    }

    /// Whether the round found in the list every lane it needed: what it wrote is that of several
    /// steps, and says nothing of what one step needs. False without a lane, as in an ordinary round.
    #[inline]
    pub(crate) fn covers_round(&self) -> bool {
        !self.is_empty() && self.next.load(Ordering::Relaxed) < SHORT
    }

    /// The lane of rank `at`, borrowed alone.
    fn piece(&self, at: u32) -> Option<Result<AtomicRefMut<'_, Piece>, OutputError>> {
        let piece = self.pieces.get(at as usize)?;
        Some(piece.try_borrow_mut().map_err(|_| OutputError::Busy))
    }

    /// A lane no other part has: its rank and its borrow. The list is noted short without any.
    fn take(&self) -> Option<(u32, AtomicRefMut<'_, Piece>)> {
        // Read first: past the list, the count never goes on.
        if (self.next.load(Ordering::Relaxed) as usize) < self.pieces.len() {
            let at = self.next.fetch_add(1, Ordering::Relaxed);
            if let Some(Ok(piece)) = self.piece(at) {
                return Some((at, piece));
            }
        }
        self.next.fetch_max(SHORT, Ordering::Relaxed);
        None
    }

    /// Gives the lanes back to the spares of `reserve` while it has a place for them; the others
    /// stay for the next delay. Moves only, nothing allocated nor freed.
    pub(crate) fn give_back(&mut self, reserve: &mut LaneReserve<TransformRecord>) {
        for at in (0..self.pieces.len()).rev() {
            let Some(piece) = self.pieces.get_mut(at) else {
                continue;
            };
            let lane = &piece.get_mut().lane;
            if lane.capacity() == 0 {
                // Its lane is in the slot.
                let _empty = self.pieces.swap_remove(at);
            } else if reserve.takes_back(lane) {
                reserve.give_back(self.pieces.swap_remove(at).into_inner().lane);
            }
        }
    }

    /// The lanes it holds, for the trim of the lot of service to give up.
    pub(crate) fn drain(&mut self) -> impl Iterator<Item = FrameBuffer<TransformRecord>> + '_ {
        self.pieces.drain(..).map(|piece| piece.into_inner().lane)
    }

    /// The lanes it holds.
    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.pieces.len()
    }

    /// Whether it holds no lane.
    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }
}

/// The lists of both families.
#[derive(Default)]
pub(crate) struct Pieces {
    pub(crate) transforms: PieceList,
    pub(crate) sets: PieceList,
}

impl Pieces {
    /// Opens or closes both lists (`PieceList::start`).
    #[inline]
    pub(crate) fn start(&self, open: bool) {
        self.transforms.start(open);
        self.sets.start(open);
    }

    /// Gives the lanes of each back to its reserve (`PieceList::give_back`).
    pub(crate) fn give_back(
        &mut self,
        transforms: &mut LaneReserve<TransformRecord>,
        sets: &mut LaneReserve<TransformRecord>,
    ) {
        self.transforms.give_back(transforms);
        self.sets.give_back(sets);
    }

    /// Whether neither holds a lane.
    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.transforms.is_empty() && self.sets.is_empty()
    }
}

/// The records of one family a part writes: the lane it writes in, and those it filled before,
/// kept in the list they came from.
pub(crate) struct CaseLanes {
    /// The lane written: the last records of the case.
    pub(crate) open: FrameBuffer<TransformRecord>,
    /// The first and the last lane filled.
    first: u32,
    last: u32,
}

impl CaseLanes {
    /// Records written in `open`.
    pub(crate) fn new(open: FrameBuffer<TransformRecord>) -> Self {
        Self {
            open,
            first: NONE,
            last: NONE,
        }
    }

    /// Empties the case, the room of its lane kept.
    #[inline]
    pub(crate) fn restart(&mut self) {
        self.open.recycle();
        self.first = NONE;
        self.last = NONE;
    }

    /// Writes `record`; in a lane of `pieces` once its own is full, or a larger one without any
    /// left.
    #[inline]
    pub(crate) fn push(&mut self, record: TransformRecord, pieces: &PieceList) {
        if let Err(record) = self.open.push_within_capacity(record) {
            self.go_on(pieces);
            self.open.push(record);
        }
    }

    /// Goes on in a lane of `pieces`, the one written kept among those filled: the path of `push`
    /// for a full lane, and that of a case the slot keeps no lane for. The case stays as it is
    /// without any left.
    #[cold]
    #[inline(never)]
    pub(crate) fn go_on(&mut self, pieces: &PieceList) {
        let Some((at, mut piece)) = pieces.take() else {
            return;
        };
        piece.lane.recycle();
        piece.after = NONE;
        core::mem::swap(&mut piece.lane, &mut self.open);
        if piece.lane.is_empty() {
            // A case that had no room yet: nothing filled.
            return;
        }
        if self.first == NONE {
            self.first = at;
        } else if let Some(Ok(mut last)) = pieces.piece(self.last) {
            // Of this case alone: never borrowed elsewhere.
            last.after = at;
        }
        self.last = at;
    }

    /// Gives `f` each lane the case filled before the one it writes, in the order it wrote them.
    ///
    /// # Errors
    ///
    /// `task.output_busy`: a lane still borrowed, a fault of construction.
    #[inline]
    pub(crate) fn each_filled(
        &self,
        pieces: &PieceList,
        mut f: impl FnMut(&mut FrameBuffer<TransformRecord>),
    ) -> Result<(), OutputError> {
        let mut at = self.first;
        while let Some(piece) = pieces.piece(at) {
            let mut piece = piece?;
            f(&mut piece.lane);
            at = piece.after;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (test): the room of the lanes.
    const ROOM: usize = 4;

    /// Two cases that share a list, each written in turn past its room: every record is in a lane of
    /// its case, in the order it was written, nothing allocated; the lanes left go back to the
    /// reserve. A closed list gives none: the case grows.
    #[test]
    fn cases_that_share_a_list_keep_the_order_of_their_records() {
        let Ok(account) = t3dd_alloc::declare_account("test.frame.pieces") else {
            panic!("an account");
        };
        let mut reserve = LaneReserve::default();
        reserve.note_step(1, ROOM, account);
        let _made = reserve.fill(6);
        let mut list = PieceList::default();
        list.fill(5, &mut reserve);
        assert_eq!((list.len(), reserve.spares()), (5, 1), "the spares first");
        let mut cases = [0, 1].map(|_| CaseLanes::new(FrameBuffer::new(account, ROOM)));
        let record = |rank: usize| TransformRecord::notice(t3dd_base::saturated_u32(rank), 0);
        list.start(true);
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for rank in 0..3 * ROOM {
                for (case, records) in cases.iter_mut().enumerate() {
                    records.push(record(2 * rank + case), &list);
                }
            }
        });
        assert_eq!(counted, 0, "no case grew");
        assert!(list.covers_round(), "no lane was missing");
        for (case, records) in cases.iter_mut().enumerate() {
            let mut written = Vec::new();
            let read = records.each_filled(&list, |lane| {
                written.extend(lane.iter().map(|record| record.instance));
            });
            assert!(read.is_ok());
            written.extend(records.open.iter().map(|record| record.instance));
            let wanted: Vec<u32> = (0..3 * ROOM)
                .map(|rank| record(2 * rank + case).instance)
                .collect();
            assert_eq!(written, wanted);
            records.restart();
        }
        list.give_back(&mut reserve);
        assert_eq!((list.len(), reserve.spares()), (0, 6));
        list.fill(1, &mut reserve);
        list.start(false);
        let [case, _] = &mut cases;
        for rank in 0..=ROOM {
            case.push(record(rank), &list);
        }
        assert_eq!(case.open.len(), ROOM + 1, "one lane, larger");
        assert!(!list.covers_round());
    }
}

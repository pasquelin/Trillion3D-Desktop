//! The lanes of a frame slot (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.6, §3.9): what the steps of a
//! lot publish, the lanes of the records in the order of the world's blocks. Where each step's
//! segment ends in them is the slot's own index of its steps (`FrameSlot::steps`), the one
//! index of the slot.
//!
//! Two families of lanes. The **transforms**: every entity a step changed, what the graphics
//! card reads. The **display sets**: only the entities of the two sets the output treats
//! apart, those the processor interpolates (`CpuInterpolated`) and those it presents late
//! (`LatePresented`), and those that enter or leave one: what the processor reads, so that
//! its cost follows these sets, never the world.
//!
//! A lane is never copied: the closing node of the step exchanges the case where the
//! publication wrote against a lane of the slot (a vector and its account), and the case gets
//! the lane's former buffer, with its capacity, for its next round. A slot grows a lane only past
//! its highest mark, counted, taking a spare of the reserve of the publication first
//! (`LaneReserve`,
//! `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md` `010-reglages.md` A71);
//! its lanes never shrink but at the trim of the lot of service, on a worker: the lanes of the
//! placements and of the display sets brought to the room of the reserve (`PublishReserves::trim`),
//! those of the channels, and those of a family no step marked, by the share kept
//! (`FrameSlot::release_capacity_keeping`).

use core::ops::Range;

use t3dd_alloc::{FrameBuffer, MemoryAccount};
use t3dd_ecs::RoomToFree;

use super::channel::SlotChannels;
use super::join_room::{PublicationRoom, RoomPool, fit_from, give_room_back, hold_in};
use super::node::PublishCursor;
use super::record::TransformRecord;
use super::settings_copy::SlotSettings;
use t3dd_tasks::TaskContext;

use crate::clock::{RealAnchor, SimClock};
use crate::ring::SlotStep;

/// The lanes of `range` among `lanes`, none past the first `used`: the segment of a step, read in
/// a slot or in the package a consumer took it into.
#[inline]
pub(crate) fn segment_of<T>(
    lanes: &[FrameBuffer<T>],
    used: usize,
    range: Range<u32>,
) -> &[FrameBuffer<T>] {
    let end = (range.end as usize).min(used);
    let start = (range.start as usize).min(end);
    lanes.get(start..end).unwrap_or(&[])
}

/// One family of lanes of values `T`
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A57.8 (a)): the lanes in use, and those kept with their capacity past them. The
/// one writing of a family: the transforms of a slot (`Lanes`), and the two families of each
/// channel, its head and its blocks.
pub(crate) struct LaneFamily<T> {
    lanes: Vec<FrameBuffer<T>>,
    used: usize,
    grown: u64,
    /// The round of the marks of the reserve it last took its part of (`LaneFamily::adopt`).
    round: u64,
    /// The shape its last settled step asked (`settle`), or the trim of the lot of service set
    /// (`set_shape`).
    shape: Option<FamilyShape>,
    /// The most values a case exchanged against one of its lanes held, or was reserved for,
    /// since the slot started again: the need of its lot, noted by node 10, kept when a consumer
    /// takes the family (`needed`).
    lot_need: usize,
    /// The most lanes a step of its lot wrote, for a family whose steps note it
    /// (`LaneReserve::end_step`).
    lot_width: usize,
    /// The need the room of its lanes stands for, once a trim measured it or the lanes were made
    /// with the slot: room made past it, to the marks of the reserve, is never read as a need.
    /// None while the room is the steps' own.
    own_need: Option<usize>,
    /// The account of the reserve its last settled step gave (`born_as`).
    account: Option<MemoryAccount>,
    /// The lanes a consumer took that its package gave none for: owed to the reserve at the next
    /// settling, so that the spares stay whole (`take_family`).
    missing: usize,
    /// The bytes its lanes hold past the room, for those past twice it: lanes of a peak a trim did
    /// not reach, told to the reserve at the next settling (`settle_lanes`).
    over: u64,
    /// The lane opened last to be written by hand (`lane_of_step`): never one a writer's case was
    /// exchanged against.
    by_hand: Option<usize>,
}

impl<T> Default for LaneFamily<T> {
    fn default() -> Self {
        Self {
            lanes: Vec::new(),
            used: 0,
            grown: 0,
            round: 0,
            shape: None,
            lot_need: 0,
            lot_width: 0,
            own_need: None,
            account: None,
            missing: 0,
            over: 0,
            by_hand: None,
        }
    }
}

impl<T> LaneFamily<T> {
    /// Exchanges `case` against the next lane of the family: the values of `case` become a lane
    /// of the step under way, and `case` gets the former buffer of that lane, to be emptied before
    /// its next writing. Past the highest mark of the family, a lane is made under the account of
    /// `case`, counted (`grown`): one allocation, off the steady state. Three words moved, no value
    /// copied.
    #[inline]
    pub(crate) fn exchange(&mut self, case: &mut FrameBuffer<T>) {
        if self.used >= self.lanes.len() {
            self.grow(case, 0);
        }
        if let Some(lane) = self.lanes.get_mut(self.used) {
            core::mem::swap(lane, case);
            self.used += 1;
        }
    }

    /// The cold path of `exchange` and `exchange_reserved`: one more lane than ever before, made
    /// with the capacity of `case` or `room`, the larger, which the case gets in the exchange: one
    /// allocation, and neither the lane nor the case is short of the room, so that the walk that
    /// fills the case next never grows it again. The room past the need goes back at the trim of
    /// the lot of service, node S5 (`PublishReserves::trim`). A family whose lanes
    /// a consumer took for a shorter vector (`take_family`) while the slot goes on gets empty
    /// lanes for the steps closed before, which it no longer holds.
    #[cold]
    #[inline(never)]
    fn grow(&mut self, case: &FrameBuffer<T>, room: usize) {
        self.hold_closed_steps(case.account());
        self.lanes
            .push(FrameBuffer::new(case.account(), case.capacity().max(room)));
        self.grown += 1;
    }

    /// Empty lanes, made under `account`, for the steps closed before that a vector taken by a
    /// consumer for a shorter one no longer holds: no room taken, each counted (`grown`).
    #[inline]
    fn hold_closed_steps(&mut self, account: MemoryAccount) {
        while self.lanes.len() < self.used {
            self.lanes.push(FrameBuffer::new(account, 0));
            self.grown += 1;
        }
    }

    /// `exchange` for a family whose lanes a reserve keeps ready (`LaneReserve`,
    /// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md`
    /// `010-reglages.md` A71): past the highest mark of the family, the case is exchanged against a spare of
    /// `reserve`, made ahead at the room of the publication, and a lane is made only when no spare
    /// is left (`grow`); a lane kept below the room (one a consumer gave while the slot went on)
    /// takes a spare in its place first, so that the case never gets back a buffer smaller than the
    /// room. Three words moved and one comparison, no value copied, nothing allocated while a spare
    /// is left. `need`: the values the case held, or was reserved for, the need of the lot the trim
    /// reads.
    #[inline]
    pub(crate) fn exchange_reserved(
        &mut self,
        case: &mut FrameBuffer<T>,
        need: usize,
        reserve: &mut LaneReserve<T>,
    ) {
        self.lot_need = self.lot_need.max(need);
        self.own_need = None;
        if self.used >= self.lanes.len() {
            match reserve.take_spare() {
                Some(spare) => {
                    self.hold_closed_steps(case.account());
                    self.lanes.push(spare);
                }
                None => self.grow(case, reserve.room()),
            }
        }
        if let Some(lane) = self.lanes.get_mut(self.used) {
            if lane.capacity() < reserve.room() {
                reserve.raise(lane);
            }
            core::mem::swap(lane, case);
            self.used += 1;
        }
    }

    /// Takes `lane`, full, a lane of the step under way past those the marks foresee
    /// (`PieceList`), and leaves an empty buffer without room in its place. The lanes the family
    /// keeps for the steps to come stay, after it. Within the room of the vector, made at the launch
    /// of the lot (`ready_pieces`): nothing allocated.
    pub(crate) fn take_piece(&mut self, lane: &mut FrameBuffer<T>) {
        let account = lane.account();
        self.lot_need = self.lot_need.max(lane.len());
        self.own_need = None;
        self.hold_closed_steps(account);
        let last = self.lanes.len();
        self.lanes
            .push(core::mem::replace(lane, FrameBuffer::new(account, 0)));
        self.lanes.swap(self.used, last);
        self.used += 1;
    }

    /// Room in its vector for `pieces` lanes more than it holds (`take_piece`): its own as long as
    /// the reserve covers the delay (`FamilyShape::lanes`), else one of `room`, given back once the
    /// slot starts again, so that the next delay as long finds it. Off the steps.
    fn ready_pieces(&mut self, pieces: usize, room: &mut RoomPool<FrameBuffer<T>>, round: u64) {
        let total = self.lanes.len().saturating_add(pieces);
        if self.lanes.capacity() < total {
            hold_in(room, total.next_power_of_two(), 1, round);
            fit_from(&mut self.lanes, total, room);
        }
    }

    /// At the trim of the lot of service, off the steps, the lanes of a free slot brought to the
    /// marks of `reserve` (`LaneReserve::lower_marks`): the lanes past its width given back to its
    /// spares when they hold the room and a place is left, given up otherwise; each lane it keeps
    /// made again at the room when below it or past it. Every buffer given up waits in the reserve
    /// (`take_gone`). What was given up and made, in bytes. Nothing for a reserve no step marked
    /// yet, which has no marks to bring the lanes to.
    pub(crate) fn bring_to(&mut self, reserve: &mut LaneReserve<T>) -> TrimBytes {
        let mut bytes = TrimBytes::default();
        if reserve.account.is_none() {
            return bytes;
        }
        // The end of the trim makes every spare that misses (`LaneReserve::settle_spares`).
        self.missing = 0;
        self.over = 0;
        let past = reserve.width.min(self.lanes.len());
        for lane in self.lanes.drain(past..) {
            bytes.freed = bytes.freed.saturating_add(reserve.take_back_or_free(lane));
        }
        for lane in &mut self.lanes {
            bytes.add(reserve.bring(lane));
        }
        if reserve.room > 0 {
            // A slot that keeps fewer lanes than a step writes takes them at its next step.
            reserve.slack += reserve.width.saturating_sub(self.lanes.len());
            self.ready_vector(reserve.vector_lanes());
        }
        bytes
    }

    /// Makes the family ready to the marks of `reserve`, for a slot of `steps` steps, when none
    /// of its lanes is in use (`settle_lanes`), and notes the shape the family a consumer gives in
    /// exchange must have: at each step, before its cases are exchanged.
    #[inline]
    pub(crate) fn settle(&mut self, reserve: &mut LaneReserve<T>, steps: usize) {
        reserve.slot_steps = steps;
        let shape = reserve.shape(steps);
        self.settle_lanes(reserve, shape.lanes);
        self.shape = Some(shape);
        self.account = reserve.account;
    }

    /// Gives back to the spares of `reserve` the lanes past its width, at the room, while a place
    /// is left: on a free slot, at the launch of a lot, so that the lanes of a backlog already read
    /// serve the next one, whatever slot it falls in. Moves only, nothing allocated nor freed: the
    /// lanes below the room wait for the next step of the slot (`settle_lanes`) or the next trim.
    /// One comparison of lengths for a slot without a lane past the width.
    #[inline]
    pub(crate) fn give_idle_lanes(&mut self, reserve: &mut LaneReserve<T>) {
        if self.lanes.len() > reserve.width && reserve.has_place() {
            self.give_idle_lanes_now(reserve);
        }
    }

    /// The path of `give_idle_lanes` after a backlog only.
    #[cold]
    #[inline(never)]
    fn give_idle_lanes_now(&mut self, reserve: &mut LaneReserve<T>) {
        let mut at = self.lanes.len();
        while at > reserve.width && reserve.has_place() {
            at -= 1;
            if self
                .lanes
                .get(at)
                .is_some_and(|lane| reserve.takes_back(lane))
            {
                reserve.give_back(self.lanes.swap_remove(at));
            }
        }
    }

    /// At a step of a slot whose family holds no lane in use (a slot started again, or whose
    /// steps wrote none of this family): the lanes past the width of `reserve` (the most lanes
    /// one step wrote), each of them, go back to its spares, emptied, while they hold the room
    /// and the spares have a place; one below the room, of a room the need since raised, is
    /// freed; one at the room the spares have no place for stays in the slot, which the next
    /// trim of the lot of service reaches (nothing a trim brings is freed nor shrunk in a step);
    /// each lane kept below the room takes a spare in its place, a lane being made only when no
    /// spare is left, after the room rose with the need; the vector is made ready to hold `lanes` lanes, the
    /// most a slot holds, so that no exchange grows it. A step where the family is ready pays one
    /// comparison per lane kept, and two of lengths.
    #[inline]
    fn settle_lanes(&mut self, reserve: &mut LaneReserve<T>, lanes: usize) {
        if self.used != 0 {
            return;
        }
        if self.missing != 0 {
            reserve.owed += core::mem::take(&mut self.missing);
        }
        if self.round != reserve.round {
            self.adopt(reserve, lanes);
        }
        if self.over != 0 {
            reserve.left = reserve.left.saturating_add(core::mem::take(&mut self.over));
            reserve.left_rose = true;
        }
        let room = reserve.room();
        let mut at = reserve.width;
        while let Some(lane) = self.lanes.get(at) {
            if reserve.takes_back(lane) {
                let lane = self.lanes.swap_remove(at);
                reserve.give_back(lane);
            } else if lane.capacity() < room {
                // A lane of an older room, below the room the need raised it to: freed, never
                // left to go round and be raised in a step later (the trim brings every lane of
                // the slots it trims to the room, so that none it leaves is below it).
                drop(self.lanes.swap_remove(at));
            } else {
                at += 1;
            }
        }
        for lane in self.lanes.iter_mut().take(reserve.width) {
            if lane.capacity() < room {
                reserve.raise(lane);
            }
        }
        // At no room, the step that writes raises the marks first.
        if room > 0 && self.lanes.capacity() < lanes {
            self.ready_vector(lanes);
        }
    }

    /// The first step of the slot since the marks of `reserve` moved, however late it comes: the
    /// slot takes the part the reserve kept for it when they moved (`LaneReserve::cover`), a
    /// vector of `lanes` lanes, and a spare for each lane it keeps that is missing or below the
    /// room. Exchanges only, nothing allocated. The lanes a trim brought the marks well below
    /// are counted (`over`): the slot was out at that trim.
    #[cold]
    #[inline(never)]
    fn adopt(&mut self, reserve: &mut LaneReserve<T>, lanes: usize) {
        self.round = reserve.round;
        self.over = bytes_over(&self.lanes, reserve.room);
        if self.lanes.capacity() < lanes
            && let Some(mut vector) = reserve.vectors.pop()
        {
            vector.append(&mut self.lanes);
            self.lanes = vector;
        }
        for at in 0..reserve.width {
            let place = self.lanes.get_mut(at);
            if place
                .as_ref()
                .is_some_and(|lane| lane.capacity() >= reserve.room)
            {
                continue;
            }
            let Some(spare) = reserve.take_covered() else {
                return;
            };
            match place {
                Some(lane) => *lane = spare,
                None => self.lanes.push(spare),
            }
        }
    }

    /// The cold path of `settle`: the vector of the lanes made ready to hold `lanes` lanes.
    #[cold]
    #[inline(never)]
    fn ready_vector(&mut self, lanes: usize) {
        self.lanes
            .reserve_exact(lanes.saturating_sub(self.lanes.len()));
    }

    /// The lane written by hand of the step whose lanes start at `start`, opened the first time in
    /// the step: the next lane kept, emptied, or past the highest mark a lane made under `account`,
    /// counted (`grown`). A lane of its own, at the rank it was opened at: what the writers of the
    /// same step handed over is never written into, nor put out of its order. What a module that
    /// writes a channel by hand fills (`SlotChannels::lane_mut`).
    pub(crate) fn lane_of_step(
        &mut self,
        start: usize,
        account: MemoryAccount,
    ) -> Option<&mut FrameBuffer<T>> {
        let open = self.by_hand.filter(|at| (start..self.used).contains(at));
        let at = match open {
            Some(at) => at,
            None => {
                let at = self.used;
                if let Some(lane) = self.lanes.get_mut(at) {
                    lane.recycle();
                    self.used += 1;
                } else {
                    // Past the highest mark: the lane made is empty already.
                    self.exchange(&mut FrameBuffer::new(account, 0));
                }
                self.by_hand = Some(at);
                at
            }
        };
        self.lanes.get_mut(at)
    }

    /// Exchanges the vector of the lanes against `lanes`, the lanes of a slot before, emptied,
    /// with their capacity
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A55.3 (a)): three words moved, whatever the count of the lanes, no value
    /// copied. `used` and `grown` stay: `used` still says where the segments of the steps closed
    /// end, until the slot is free again. The lanes taken that `lanes` gave none for are noted
    /// (`missing`).
    #[inline]
    pub(crate) fn take_family(&mut self, lanes: &mut Vec<FrameBuffer<T>>) {
        core::mem::swap(&mut self.lanes, lanes);
        self.note_missing(lanes.len());
    }

    /// Notes the lanes a consumer took, `taken`, past those it gave: one below the room past those
    /// the family keeps is worth none, the next settling frees it. A walk of the lanes of a step.
    #[inline]
    fn note_missing(&mut self, taken: usize) {
        if let Some(shape) = self.shape {
            let given = self.lanes.iter().enumerate();
            let given =
                given.filter(|(at, lane)| *at < shape.kept || lane.capacity() >= shape.room);
            self.missing += taken.saturating_sub(given.count());
            self.over = bytes_over(&self.lanes, shape.room);
        }
    }

    /// Takes the place in a slot of `before`, the family a consumer took whole: the marks it
    /// follows, the need of its lot and the lanes it misses stay with the slot.
    pub(crate) fn stand_for(&mut self, before: &Self) {
        self.round = before.round;
        self.shape = before.shape;
        self.account = before.account;
        self.lot_need = before.lot_need;
        self.lot_width = before.lot_width;
        self.own_need = before.own_need;
        self.missing = before.missing;
        self.note_missing(before.lanes.len());
    }

    /// Adds the lanes in use of `newer` after its own, in their order: each exchanged against a lane
    /// it keeps past those in use, while it has one, moved past them otherwise, into a vector of
    /// `room` when its own is short (`fit_from`); it grows only when `room` has none. No value
    /// copied. `newer` is left to start again, short of the lanes moved.
    pub(crate) fn append(&mut self, newer: &mut Self, room: &mut RoomPool<FrameBuffer<T>>) {
        for family in [&mut *self, &mut *newer] {
            // A consumer may have taken the lanes for a shorter vector: the place of each stays.
            let account = family
                .account
                .or_else(|| Some(family.lanes.first()?.account()));
            if let Some(account) = account {
                family.hold_closed_steps(account);
            }
        }
        let added = newer.used.min(newer.lanes.len());
        let idle = self.lanes.get_mut(self.used..).unwrap_or_default();
        let at = idle.len().min(added);
        idle.iter_mut()
            .zip(&mut newer.lanes)
            .take(at)
            .for_each(|(idle, lane)| core::mem::swap(idle, lane));
        self.used += at;
        if at < added {
            let total = self.lanes.len().saturating_add(added - at);
            fit_from(&mut self.lanes, total, room);
            self.lanes.extend(newer.lanes.drain(at..added));
            self.used = self.lanes.len();
        }
        self.lot_need = self.lot_need.max(newer.lot_need);
        self.lot_width = self.lot_width.max(newer.lot_width);
        self.own_need = None;
        self.by_hand = None;
    }

    /// Takes the lanes of `range` out of those in use: kept past them, for the next steps. The
    /// lanes after them come down in their order. Words moved, no value.
    pub(crate) fn forget(&mut self, range: Range<u32>) {
        let used = self.used.min(self.lanes.len());
        let end = (range.end as usize).min(used);
        let start = (range.start as usize).min(end);
        if let Some(lanes) = self.lanes.get_mut(start..used) {
            lanes.rotate_left(end - start);
        }
        self.used -= end - start;
        self.by_hand = None;
    }

    /// Makes in `reserve` the lanes a consumer took and gave none for, noted (`note_missing`), for a
    /// slot about to start again: a step that says again leaves more of them than a package gives
    /// back. At the launch of its lot, the slot given the lanes it keeps first, so that its first
    /// step takes no spare and finds none owed. Its shape stays as told when the marks moved since:
    /// the step that publishes tells it (`settle`), so that a track that publishes nothing more
    /// asks no lane of a consumer. One test without any missing.
    #[inline]
    pub(crate) fn make_missing(&mut self, reserve: &mut LaneReserve<T>) {
        if self.missing != 0 && self.used == 0 {
            let lanes = reserve.vector_lanes();
            self.settle_lanes(reserve, lanes);
            while self.lanes.len() < reserve.width
                && let Some(lane) = reserve.spare_or_made()
            {
                self.lanes.push(lane);
            }
            reserve.make_owed();
        }
    }

    /// Lanes for `steps` more steps of the width of `reserve`, at its room, past those in use: a
    /// spare while one is left, one made otherwise. Off the steps, before a lot writes in a slot
    /// whose lanes a late view keeps, or kept: so that no step makes one. Nothing before a step
    /// marked the reserve.
    pub(crate) fn make_ready(&mut self, reserve: &mut LaneReserve<T>, steps: usize) {
        let Some(account) = reserve.account else {
            return;
        };
        if self.used == 0 {
            // A slot taken free: its part and its vector, kept for it, as at its first step.
            self.settle(reserve, reserve.slot_steps);
        }
        self.hold_closed_steps(account);
        let wanted = self
            .used
            .saturating_add(steps.saturating_mul(reserve.width));
        self.lanes.reserve(wanted.saturating_sub(self.lanes.len()));
        while self.lanes.len() < wanted
            && let Some(lane) = reserve.spare_or_made()
        {
            self.lanes.push(lane);
        }
    }

    /// Whether its vector holds room past the lanes of the shape it keeps: one a join or a
    /// consumer left it, to give back (`give_room_back`). One comparison.
    #[inline]
    pub(crate) fn room_past_shape(&self) -> bool {
        self.shape
            .is_some_and(|shape| self.lanes.capacity() > shape.lanes)
    }

    /// Gives back to `room` the room of its vector past the lanes of the shape it keeps
    /// (`give_room_back`): a slot started again, at the launch of a lot, or with `make` a free slot
    /// at the trim of the lot of service. Whether its own lanes, more than the shape, hold room
    /// back: a try once they went to the reserve may serve.
    pub(crate) fn give_room_back(
        &mut self,
        room: &mut RoomPool<FrameBuffer<T>>,
        make: bool,
    ) -> bool {
        self.shape
            .is_some_and(|shape| give_room_back(&mut self.lanes, shape.lanes, room, make))
    }

    /// The vector of lanes it needs to hold `steps` more steps of the width of `reserve`, past
    /// those it holds, and `pieces` lanes more (`take_piece`), when its own is short of it: rounded
    /// up to a power of two, as a growing vector doubles. None when it has the room.
    pub(crate) fn room_wanted(
        &self,
        reserve: &LaneReserve<T>,
        steps: usize,
        pieces: usize,
    ) -> Option<usize> {
        let total = self
            .lanes
            .len()
            .saturating_add(steps.saturating_mul(reserve.width))
            .saturating_add(pieces);
        (self.lanes.capacity() < total).then(|| total.next_power_of_two())
    }

    /// The lanes it holds, in use or not.
    #[inline]
    pub(crate) fn held(&self) -> &[FrameBuffer<T>] {
        &self.lanes
    }

    /// The lanes its vector has room for.
    #[inline]
    pub(crate) fn room_of_lanes(&self) -> usize {
        self.lanes.capacity()
    }

    /// The vector of the lanes it holds: that of a package of a consumer, which its stock of lanes
    /// brings to the shape the slots ask. Never on the image but to move lanes within its room.
    #[inline]
    pub(crate) fn held_mut(&mut self) -> &mut Vec<FrameBuffer<T>> {
        &mut self.lanes
    }

    /// Whether a step settled it with a reserve: the trim of the lot of service then brings its
    /// lanes by that reserve.
    #[inline]
    pub(crate) fn reserved(&self) -> bool {
        self.account.is_some()
    }

    /// The shape a slot added to the ring is made with, that of this one, and its account; none
    /// before a step that published settled this one.
    #[inline]
    pub(crate) fn born_as(&self) -> Option<(FamilyShape, MemoryAccount)> {
        self.shape.zip(self.account)
    }

    /// Makes the lanes of a slot just made, as `born` says (`born_as`): no need of its own.
    fn make_as(&mut self, born: Option<(FamilyShape, MemoryAccount)>) {
        if let Some((shape, account)) = born {
            // Nothing held yet: none comes down.
            shape.give_to(&mut self.lanes, account, &mut Vec::new());
            self.own_need = Some(0);
        }
    }

    /// The shape the family a consumer gives the slot in exchange must have, so that no step
    /// takes a spare for it nor grows it; none before a step settled the slot.
    #[inline]
    pub(crate) fn shape(&self) -> Option<FamilyShape> {
        self.shape
    }

    /// Sets the shape of a slot the trim of the lot of service brought down (`settle`).
    pub(crate) fn set_shape(&mut self, shape: FamilyShape) {
        self.shape = Some(shape);
    }

    /// The most lanes a step of its lot wrote, as its steps noted it.
    #[inline]
    pub(crate) fn lot_width(&self) -> usize {
        self.lot_width
    }

    /// What the trim keeps of what the last lot of the slot needed of the family, its steps
    /// having written at most `width` lanes in one step (`LaneReserve::lower_marks`): the part
    /// `share` keeps of the most values node 10 noted in a case it exchanged (`lot_need`), which
    /// a consumer taking the family leaves; a lot whose steps wrote no lane of the family needed
    /// none. Read before the trim starts the slot again, for a lot that closed a step only.
    pub(crate) fn needed(&mut self, width: usize, share: TrimShare) -> KeptLanes {
        let need = share.kept(self.lot_need, 0);
        self.own_need = Some(need);
        KeptLanes { width, need }
    }

    /// What the lanes of the family kept after a trim that applied `share` to their room (a lot
    /// not measured): the largest room a lane kept, never past that share of the need it stands
    /// for (`own_need`), the width left as it is; none for a family that held no lane of its own
    /// before the trim (`had_lanes`).
    pub(crate) fn kept_room(&mut self, had_lanes: bool, share: TrimShare) -> Option<KeptLanes> {
        if !had_lanes {
            return None;
        }
        let room = self.lanes.iter().map(FrameBuffer::capacity).max();
        let room = room.unwrap_or(0);
        let need = self
            .own_need
            .map_or(room, |own| room.min(share.kept(own, own)));
        self.own_need = Some(need);
        Some(KeptLanes {
            width: usize::MAX,
            need,
        })
    }

    /// Whether the family holds a lane for a need of its own.
    pub(crate) fn has_lanes(&self) -> bool {
        !self.lanes.is_empty() && self.own_need != Some(0)
    }

    /// The lanes made past the highest mark since the family was made.
    #[inline]
    pub(crate) fn grown(&self) -> u64 {
        self.grown
    }

    /// The lanes in use, every step together: where the segment of the step under way ends.
    #[inline]
    pub(crate) fn used(&self) -> u32 {
        t3dd_base::saturated_u32(self.used)
    }

    /// The lanes in use, every step together.
    #[inline]
    pub(crate) fn in_use(&self) -> &[FrameBuffer<T>] {
        self.lanes.get(..self.used).unwrap_or(&self.lanes)
    }

    /// The lanes of `range`, a segment of the index: none past those in use.
    #[inline]
    pub(crate) fn segment(&self, range: Range<u32>) -> &[FrameBuffer<T>] {
        segment_of(&self.lanes, self.used, range)
    }

    /// The most records its steps wrote: those its lanes in use hold, and the most one of them held
    /// for each lane a consumer took since, which left an empty one or none.
    pub(crate) fn records(&self) -> usize {
        let most = self.lot_need;
        let held = self.in_use();
        let of_lane = |lane: &FrameBuffer<T>| if lane.is_empty() { most } else { lane.len() };
        let gone = self.used.saturating_sub(held.len());
        held.iter().map(of_lane).sum::<usize>() + gone.saturating_mul(most)
    }

    /// The bytes the room of its lanes holds.
    pub(crate) fn bytes(&self) -> usize {
        self.lanes
            .iter()
            .map(|lane| lane.capacity().saturating_mul(size_of::<T>()))
            .sum()
    }

    /// Starts again empty, the lanes kept with their capacity.
    #[inline]
    pub(crate) fn restart(&mut self) {
        self.used = 0;
        self.lot_need = 0;
        self.lot_width = 0;
        self.by_hand = None;
    }

    /// Empties every lane and gives back its capacity above what `share` keeps, its buffer left
    /// whole in `gone` and one of what it keeps made in its place; returns the bytes given back. On
    /// a free slot, whose values no stage reads any more, at the trim of the lot of service (node
    /// S5): the lanes stay, for the next lot. The buffers of a family
    /// go round between the steps and the cases that write them (`exchange`): each lane the
    /// last lot used keeps the share of the largest need among them, so that a lot of the same
    /// shape grows none; a lane that lot did not use held an older lot only, and keeps nothing.
    /// After a trim, every lane keeps the share of the largest room kept.
    pub(crate) fn release_capacity_keeping(
        &mut self,
        share: TrimShare,
        gone: &mut GoneLanes,
    ) -> usize
    where
        T: Send + 'static,
    {
        let used = self.used.min(self.lanes.len());
        // Only what the share reads: the need of the last lot, or the room kept; and what a lane
        // out of that lot keeps.
        let (kept, kept_past) = match share {
            TrimShare::OfNeed { .. } => {
                let need = self.lanes.iter().take(used).map(FrameBuffer::len).max();
                (share.kept(need.unwrap_or(0), 0), 0)
            }
            TrimShare::OfRoom { .. } => {
                let room = self.lanes.iter().map(FrameBuffer::capacity).max();
                let kept = share.kept(0, room.unwrap_or(0));
                (kept, kept)
            }
        };
        self.restart();
        let mut given = 0_usize;
        let mut former = Vec::new();
        for (at, lane) in self.lanes.iter_mut().enumerate() {
            let keep = if at < used { kept } else { kept_past };
            lane.recycle();
            let freed = bring_down(lane, keep, &mut former);
            given = given.saturating_add(usize::try_from(freed).unwrap_or(usize::MAX));
        }
        gone.add(&mut former);
        given
    }
}

/// Fixed (structure): how far past the room of the publication a lane of a consumer's family may
/// hold before its reshape gives its room back (`FamilyShape::give_to`): the slack of a growing
/// vector, which doubles, and of the room itself, the need rounded up to a power of two
/// (`LaneReserve::note_step`), which a need just past a power of two doubles too. The trim of the
/// lot of service gives every buffer back down to the room itself, without it.
pub(crate) const ROOM_SLACK: usize = 2;

/// Fixed (structure): the families of lanes of the placements a slot holds, the transforms and the
/// display sets, in this order.
pub(crate) const FAMILIES: usize = 2;

/// The lanes the publication of the steps of a track keeps ready for one family
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md` `010-reglages.md` A71):
/// spare buffers, empty, made ahead at the room of the publication, which a slot that holds
/// more steps than it ever did (a backlog, steps added to a slot published and not yet taken) takes
/// instead of making a lane in the step; and the marks every lane a slot keeps is raised to
/// (`LaneFamily::settle`, `LaneFamily::exchange_reserved`). The buffers go round between the cases,
/// the lanes of the slots, the families of the consumers and these spares: once the world has its
/// size, none is made, none grows. In a step, the marks only rise, with what a step wrote; the trim
/// of the lot of service, off the steps, brings them down to what the last lots of the slots it
/// trims needed, and the spares with them (`lower_marks`, `settle_spares`). Carried by the input of
/// the lots of the track (`TrackLot`), which the steps and the lot of service reach in turn.
pub(crate) struct LaneReserve<T> {
    spares: Vec<FrameBuffer<T>>,
    /// The most values one lane of this family held since the reserve was made or last trimmed.
    need: usize,
    /// The room every lane and spare is raised to: the need rounded up to a power of two when
    /// it rose past it, as a growing vector doubles, so that a need that wavers under it never
    /// grows a lane; brought down by a trim to the power of two above the need of the slots it
    /// trimmed.
    room: usize,
    /// The most lanes of this family one step wrote: what a family keeps as its own.
    width: usize,
    /// The spares that never come back (one in place of a lane below the room): made again at
    /// the next `fill`.
    owed: usize,
    /// The steps of spares asked at the last `fill`: what the trim makes them again for.
    steps: usize,
    /// The backlogs the ring may hold at once, each as deep as a slot holds steps: the spares hold
    /// `steps` steps for each. It only rises in a step, with a stage added; the trim brings it
    /// down to `sets_asked`, that of the ring it last followed.
    sets: usize,
    sets_asked: usize,
    /// The lanes the step under way exchanged, and the most values one was reserved for
    /// (`note_case`).
    step_width: usize,
    step_need: usize,
    /// The room, the width and the spares wanted the spares were last made for.
    made_for: (usize, usize, usize),
    /// The account its buffers are made under: that of the cases, taken at the first step that
    /// publishes.
    account: Option<MemoryAccount>,
    /// The slots of the ring (`follow_ring`), and those the last `cover` made a part for.
    slots: usize,
    covered: usize,
    /// The steps a slot holds at most, as its last settling said.
    slot_steps: usize,
    /// The spares held past the steps of spares asked: the part of the slots that did not take it
    /// yet since the marks moved, the width for each.
    slack: usize,
    /// The vectors of lanes of those slots.
    vectors: Vec<Vec<FrameBuffer<T>>>,
    /// Counts the moves of the marks: a slot of another round has its part to take.
    round: u64,
    /// The room, the width and the lanes of a slot the parts of the slots were made for.
    covered_for: (usize, usize, usize),
    /// Spares the ring made ahead that did not fit (`follow_backlogs`), freed when the spares are
    /// next made.
    refused: Vec<FrameBuffer<T>>,
    /// The buffers a trim of the lot of service gave up, with the room they had: freed apart
    /// (`take_gone`), since giving a large room back to the system takes a time its size decides.
    gone: Vec<FrameBuffer<T>>,
    /// The share the last trim kept, in thousandths, while no step published since.
    trimmed_at: Option<u32>,
    /// The most lanes one step wrote, and the most values a lane held, since the window under way
    /// opened (`open_window`): never past the marks.
    seen: KeptLanes,
    /// The bytes of a peak the slots settled since the last trim still hold
    /// (`LaneFamily::settle_lanes`); and whether they rose since last asked (`take_left_rose`).
    left: u64,
    left_rose: bool,
    /// The lanes made past the spares for the delays longer than they cover, since the last trim
    /// (`place_past`): each has its place among the spares.
    past: usize,
}

impl<T> Default for LaneReserve<T> {
    fn default() -> Self {
        Self {
            spares: Vec::new(),
            need: 0,
            room: 0,
            width: 0,
            owed: 0,
            steps: 0,
            sets: 1,
            sets_asked: 1,
            step_width: 0,
            step_need: 0,
            made_for: (0, 0, 0),
            account: None,
            slots: 0,
            covered: 0,
            slot_steps: 0,
            slack: 0,
            vectors: Vec::new(),
            round: 0,
            covered_for: (0, 0, 0),
            refused: Vec::new(),
            gone: Vec::new(),
            trimmed_at: None,
            seen: KeptLanes { width: 0, need: 0 },
            left: 0,
            left_rose: false,
            past: 0,
        }
    }
}

impl<T> LaneReserve<T> {
    /// A spare, for a lane of a family past its highest mark; none when every spare is in use.
    /// The lanes go round between the families: a lane a family keeps as its own was given back
    /// by another, which held one more; a lane a consumer took away for good (it left) is made
    /// again, once, by the first slot that finds the spares short (`LaneFamily::grow`), and goes
    /// round from then on.
    #[inline]
    fn take_spare(&mut self) -> Option<FrameBuffer<T>> {
        self.spares.pop()
    }

    /// A spare, or a lane made at the room when none is left; none before a step marked the reserve.
    pub(crate) fn spare_or_made(&mut self) -> Option<FrameBuffer<T>> {
        let account = self.account?;
        let spare = self.take_spare();
        Some(spare.unwrap_or_else(|| FrameBuffer::new(account, self.room)))
    }

    /// A place among the spares for each lane past them that `lanes` taken now will make
    /// (`spare_or_made`): those of a delay past the reserve come back to it from whatever slot
    /// holds them, so that the next delay as long finds them all. The trim gives them up: their
    /// bytes are counted as left of a peak. Off the steps, at the launch of a lot.
    pub(crate) fn place_past(&mut self, lanes: usize) {
        let made = lanes.saturating_sub(self.spares.len());
        if made > 0 && self.account.is_some() {
            self.past = self.past.saturating_add(made);
            let places = self.spares_wanted().saturating_add(self.past);
            if self.spares.capacity() < places {
                // Doubled, as a growing vector: not made again at each lot of the delay.
                let places = places.next_power_of_two();
                self.spares
                    .reserve_exact(places.saturating_sub(self.spares.len()));
            }
            let bytes = bytes_of::<T>(made.saturating_mul(self.room));
            self.left = self.left.saturating_add(bytes);
            self.left_rose = true;
        }
    }

    /// Puts a lane at the room in place of `lane`, empty, when it holds less: a spare taken is not
    /// owed, the lane goes back to the spares. Off the steps.
    pub(crate) fn raise_to_room(&mut self, lane: &mut FrameBuffer<T>) {
        if lane.capacity() < self.room
            && let Some(raised) = self.spare_or_made()
        {
            *lane = raised;
        }
    }

    /// What its steps need as it knows them: the most lanes one wrote, the most values one held.
    #[inline]
    pub(crate) fn marks(&self) -> KeptLanes {
        KeptLanes {
            width: self.width,
            need: self.need,
        }
    }

    /// A spare of the part of a slot (`LaneFamily::adopt`); none when every part is taken.
    #[inline]
    fn take_covered(&mut self) -> Option<FrameBuffer<T>> {
        self.slack = self.slack.checked_sub(1)?;
        self.spares.pop()
    }

    /// The lanes the vector of a slot has room for.
    #[inline]
    fn vector_lanes(&self) -> usize {
        self.shape(self.slot_steps).lanes
    }

    /// The slots of the ring it last followed.
    #[inline]
    pub(crate) fn slots(&self) -> usize {
        self.slots
    }

    /// Follows the ring of the track, at the launch of each lot of steps and of each lot of
    /// service that trims: its slots, and the
    /// shape `born` every slot added since the last one it followed was made with. Slots made short of the marks (the
    /// ring grew while a lot raised them) get their part at the next step, on its worker, the
    /// step after that rise. Counts only: nothing allocated nor given back.
    #[inline]
    pub(crate) fn follow_ring(&mut self, slots: usize, born: Option<FamilyShape>) {
        if self.slots == slots {
            return;
        }
        self.slots = slots;
        let wanted = self.shape(self.slot_steps);
        if self.account.is_none() || born.is_some_and(|born| wanted.covering(Some(born)) == born) {
            self.covered = slots;
        }
    }

    /// Follows the backlogs the ring may hold at once (`FrameRing::deep_backlogs`), at the launch
    /// of each lot. When they rise, `ahead`, the spares of the backlogs added the ring made off
    /// the image, join its spares, in the vector of `ahead`, which has room for all; the next step
    /// makes those the marks moved past since. Those that do not fit (the marks rose in the lot out
    /// meanwhile, or the stage left before this launch) are freed by that step, never kept by the
    /// ring. Moves only, nothing allocated nor freed.
    #[inline]
    pub(crate) fn follow_backlogs(&mut self, sets: usize, ahead: &mut Vec<FrameBuffer<T>>) {
        // One at least: the backlog of the slot under way.
        let sets = sets.max(1);
        self.sets_asked = sets;
        if sets > self.sets || !ahead.is_empty() {
            self.add_backlogs(sets, ahead);
        }
    }

    /// The backlogs its spares cover.
    #[inline]
    pub(crate) fn backlogs(&self) -> usize {
        self.sets
    }

    /// The cold path of `follow_backlogs`: a stage was added.
    #[cold]
    #[inline(never)]
    fn add_backlogs(&mut self, sets: usize, ahead: &mut Vec<FrameBuffer<T>>) {
        let rose = sets > self.sets;
        let added = sets.saturating_sub(self.sets);
        let added = added.saturating_mul(self.steps.saturating_mul(self.width));
        let made = self.made_for == (self.room, self.width, self.backlog_spares())
            && ahead.len() == added
            && ahead.iter().all(|lane| lane.capacity() >= self.room);
        if rose && !ahead.is_empty() && ahead.capacity() - ahead.len() >= self.spares.len() {
            ahead.append(&mut self.spares);
            core::mem::swap(ahead, &mut self.spares);
        } else if self.refused.is_empty() {
            core::mem::swap(ahead, &mut self.refused);
        }
        self.sets = self.sets.max(sets);
        if made {
            self.made_for.2 = self.backlog_spares();
        }
    }

    /// The spares of the backlogs the ring may hold at once.
    #[inline]
    fn backlog_spares(&self) -> usize {
        self.steps
            .saturating_mul(self.width)
            .saturating_mul(self.sets)
    }

    /// The lanes a step that says again goes on in at most, for a delay the reserve covers.
    #[inline]
    pub(crate) fn most_pieces(&self) -> usize {
        self.backlog_spares().max(self.vector_lanes())
    }

    /// The parts of the slots, made when the marks rose, in the step that raised them: for each
    /// slot of the ring, wherever it is then, the lanes of one step at the room and its vector.
    /// A slot takes its part at its first step after (`LaneFamily::adopt`), which then allocates
    /// nothing, however long it stayed free. The part of the slots added since the last rise
    /// only, when the marks did not move.
    #[cold]
    #[inline(never)]
    fn cover(&mut self, rose: bool) {
        let lanes = self.vector_lanes();
        if rose {
            self.round = self.round.wrapping_add(1);
            self.vectors.retain(|vector| vector.capacity() >= lanes);
        }
        let (room, width, _) = self.covered_for;
        if (room, width) != (self.room, self.width) {
            self.slack = self.slots.saturating_mul(self.width);
        } else {
            // The lanes of the slots stay as they are when their vectors alone grow (the steps of
            // spares asked moved).
            let added = self.slots.saturating_sub(self.covered);
            self.slack += added.saturating_mul(self.width);
            self.owed += added.saturating_mul(self.width);
        }
        let held = if rose {
            self.slots
        } else {
            self.vectors.len() + self.slots.saturating_sub(self.covered)
        };
        self.vectors.resize_with(held, || Vec::with_capacity(lanes));
        self.covered = self.slots;
        self.covered_for = (self.room, self.width, lanes);
    }

    /// Whether `lane` would be taken back among the spares: it holds the room and a place is
    /// left. A lane refused stays where it is, never freed in a step.
    #[inline]
    pub(crate) fn takes_back(&self, lane: &FrameBuffer<T>) -> bool {
        lane.capacity() >= self.room && self.has_place()
    }

    /// Whether a place is left among the spares.
    #[inline]
    fn has_place(&self) -> bool {
        self.spares.len() < self.spares.capacity()
    }

    /// Takes `lane`, emptied, back among the spares (`takes_back` said yes).
    #[inline]
    pub(crate) fn give_back(&mut self, mut lane: FrameBuffer<T>) {
        lane.recycle();
        self.spares.push(lane);
    }

    /// Makes the spares owed, and those the marks moved past, off the steps: the next `fill` finds
    /// them made.
    fn make_owed(&mut self) {
        let moved = self.made_for != (self.room, self.width, self.backlog_spares());
        let _made = self.make_spares(self.spares_wanted(), moved);
    }

    /// Puts in place of `lane`, below the room, a spare, owed, or a buffer made at the room when
    /// none is left: the lane, emptied, is freed. Only after the room rose with the need, never
    /// after a trim, which brings every lane of the slots it trims to the room.
    #[cold]
    #[inline(never)]
    fn raise(&mut self, lane: &mut FrameBuffer<T>) {
        let owed = usize::from(!self.spares.is_empty());
        if let Some(raised) = self.spare_or_made() {
            self.owed += owed;
            *lane = raised;
        }
    }

    /// Notes what a step wrote of this family, its buffers under `account`: `width` lanes, the
    /// longest of which held `need` values. The room rises to the power of two above the need
    /// only when the need passes it. A step within what the window under way saw costs its
    /// comparison with it, and nothing else: the marks are never below what it saw.
    #[inline]
    pub(crate) fn note_step(&mut self, width: usize, need: usize, account: MemoryAccount) {
        if width > self.seen.width || need > self.seen.need {
            self.note_most(width, need);
        }
        if self.account.is_none() {
            self.account = Some(account);
        }
        self.trimmed_at = None;
    }

    /// The path of `note_step` for a step past every other of its window.
    #[cold]
    #[inline(never)]
    fn note_most(&mut self, width: usize, need: usize) {
        self.seen.width = self.seen.width.max(width);
        self.seen.need = self.seen.need.max(need);
        self.width = self.width.max(width);
        self.need = self.need.max(need);
        if self.need > self.room {
            self.room = room_above(self.need);
        }
    }

    /// Opens a window: what its steps need is noted anew. What the slots still hold of a peak
    /// stays noted until the next trim: the step that found it is what opens the window.
    pub(crate) fn open_window(&mut self) {
        self.seen = KeptLanes { width: 0, need: 0 };
    }

    /// What the window under way says of the memory of the family (`WindowBytes`).
    pub(crate) fn window_bytes(&self) -> WindowBytes {
        WindowBytes {
            held: self.bytes_for(self.width, self.room),
            seen: self.bytes_for(self.seen.width, room_above(self.seen.need).min(self.room)),
            left: self.left,
        }
    }

    /// The bytes the track keeps for steps of `width` lanes at `room`: the lanes of each slot, the
    /// spares of the backlogs, and the cases of one step.
    fn bytes_for(&self, width: usize, room: usize) -> u64 {
        let spares = self.steps.saturating_mul(self.sets);
        let steps = self.slots.saturating_add(spares).saturating_add(1);
        bytes_of::<T>(width.saturating_mul(room).saturating_mul(steps))
    }

    /// Whether a slot settled since the last call held lanes of a peak a trim did not reach.
    #[inline]
    pub(crate) fn take_left_rose(&mut self) -> bool {
        core::mem::take(&mut self.left_rose)
    }

    /// What a trim after a peak keeps: the share `keep_permille` of the most a step of the window
    /// needed, whatever the last lots of the slots it is lent needed, since one may be the peak.
    pub(crate) fn kept_after_peak(&self, keep_permille: u32) -> KeptLanes {
        KeptLanes {
            width: self.seen.width,
            need: TrimShare::OfNeed { keep_permille }.kept(self.seen.need, 0),
        }
    }

    /// Notes a case the step under way exchanges, reserved for `need` values: for a family whose
    /// cases several writers hand over, until `end_step`.
    #[inline]
    pub(crate) fn note_case(&mut self, need: usize) {
        self.step_width += 1;
        self.step_need = self.step_need.max(need);
    }

    /// The end of a step whose cases were noted one by one (`note_case`), exchanged against the
    /// lanes of `family`: the marks raised (`note_step`), and the spares made for `steps` steps
    /// (`fill`). Whether a mark moved.
    #[inline]
    pub(crate) fn end_step(
        &mut self,
        family: &mut LaneFamily<T>,
        steps: usize,
        account: MemoryAccount,
    ) -> bool {
        let width = core::mem::take(&mut self.step_width);
        let need = core::mem::take(&mut self.step_need);
        family.lot_width = family.lot_width.max(width);
        self.note_step(width, need, account);
        self.fill(steps)
    }

    /// What a trim at `keep_permille` thousandths keeps of the marks when no slot it was lent
    /// measured a need: that share of the need the steps marked, so that the reserve gives back
    /// what the setting says, at 0 everything. None at the whole share, or at a share as high as
    /// that of a trim before with no step since.
    fn unmeasured(&self, keep_permille: u32) -> Option<KeptLanes> {
        let share = match self.trimmed_at {
            None if keep_permille < t3dd_base::PERMILLE_U32 => TrimShare::OfNeed { keep_permille },
            Some(kept_permille) if keep_permille < kept_permille => TrimShare::OfRoom {
                keep_permille,
                kept_permille,
            },
            _ => return None,
        };
        self.account.map(|_| KeptLanes {
            width: self.width,
            need: share.kept(self.need, self.need),
        })
    }

    /// The start of the trim of `lent` free slots at `keep_permille` thousandths: the marks
    /// lowered to `kept`, what those slots measured, or to what `unmeasured` keeps; then the parts
    /// of the slots that are not lent stay, at the width kept, those of the slots lent are counted
    /// again as each is brought to the marks (`LaneFamily::bring_to`), at no room none stays. The
    /// part of the slots added that no step made yet is counted here, off the steps. At last
    /// the vector of the spares is made to hold the spares asked.
    pub(crate) fn begin_trim(&mut self, kept: Option<KeptLanes>, lent: usize, keep_permille: u32) {
        if let Some(kept) = kept.or_else(|| self.unmeasured(keep_permille)) {
            self.lower_marks(kept);
        }
        let out = if self.room == 0 {
            0
        } else {
            self.slots.saturating_sub(lent)
        };
        self.sets = self.sets_asked;
        self.left = 0;
        self.past = 0;
        self.round = self.round.wrapping_add(1);
        let added = self.slots.saturating_sub(self.covered);
        self.covered = self.slots;
        self.slack = self
            .slack
            .saturating_add(added.saturating_mul(self.width))
            .min(out.saturating_mul(self.width));
        let lanes = self.vector_lanes();
        let vectors = self.vectors.len().saturating_add(added).min(out);
        self.vectors
            .resize_with(vectors, || Vec::with_capacity(lanes));
        self.trimmed_at = Some(
            self.trimmed_at
                .map_or(keep_permille, |kept| kept.min(keep_permille)),
        );
        let wanted = self.spares_wanted();
        self.spares
            .reserve_exact(wanted.saturating_sub(self.spares.len()));
    }

    /// The trim of the lot of service, off the steps
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md`
    /// `010-reglages.md` A71): the slots it trimmed keep `kept` (`KeptLanes`: the part
    /// `frame.pipeline.trim_keep_permille` keeps of what their last lots needed, or of their room
    /// when no lot is measured), and the marks only come down — the width to the most lanes one of
    /// their steps wrote, the need to that part, the room to the power of two above it, the margin
    /// a growing vector keeps, so that a step that writes a few more values than the last lot
    /// raises nothing; at 0, nothing is kept. The lanes of the slots are then brought to the marks
    /// (`bring_to`), and the spares last (`settle_spares`).
    fn lower_marks(&mut self, kept: KeptLanes) {
        self.width = self.width.min(kept.width);
        self.need = self.need.min(kept.need);
        self.room = self.room.min(room_above(kept.need));
        // Never past the marks: a step past them raises them, whatever the window saw before.
        self.seen.width = self.seen.width.min(self.width);
        self.seen.need = self.seen.need.min(self.need);
        self.owed = 0;
    }

    /// The spares asked: the steps of spares asked at the last `fill`, of the width of the
    /// family, for each backlog the ring may hold at once, and the parts the slots have still to
    /// take.
    #[inline]
    fn spares_wanted(&self) -> usize {
        self.backlog_spares().saturating_add(self.slack)
    }

    /// Takes `lane`, emptied, back among the spares when it holds the room and a place is left,
    /// brought down to the room when past it; gives it up otherwise (`take_gone`). Off the steps.
    /// The bytes given up.
    pub(crate) fn take_back_or_free(&mut self, mut lane: FrameBuffer<T>) -> u64 {
        if !self.takes_back(&lane) {
            let freed = bytes_of::<T>(lane.capacity());
            self.gone.push(lane);
            return freed;
        }
        let freed = self.lower(&mut lane);
        self.spares.push(lane);
        freed
    }

    /// Whether a step marked the reserve: it knows its room, and brings the lanes at the trim.
    #[inline]
    pub(crate) fn marked(&self) -> bool {
        self.account.is_some()
    }

    /// Brings `lane`, emptied, down to the room when past it, never up to it: a case of the
    /// publication the last plan did not write. Off the steps. The bytes given up (`take_gone`).
    pub(crate) fn lower(&mut self, lane: &mut FrameBuffer<T>) -> u64 {
        lane.recycle();
        bring_down(lane, self.room, &mut self.gone)
    }

    /// Brings `lane`, emptied, to the room: made again at it when below it or past it, its former
    /// buffer given up, never freed here (`take_gone`). Off the steps. What was given up and made.
    pub(crate) fn bring(&mut self, lane: &mut FrameBuffer<T>) -> TrimBytes {
        lane.recycle();
        let mut bytes = TrimBytes::default();
        if lane.capacity() < self.room {
            if let Some(account) = self.account {
                bytes.freed = bytes_of::<T>(lane.capacity());
                replace_apart(lane, FrameBuffer::new(account, self.room), &mut self.gone);
                bytes.made = bytes_of::<T>(lane.capacity());
            }
        } else {
            bytes.freed = self.lower(lane);
        }
        bytes
    }

    /// The end of the trim, off the steps: the spares past the spares asked given up, with those
    /// the ring made ahead that did not fit, each one kept brought to the room (`bring`), the
    /// missing ones made at it. Nothing is freed here (`take_gone`). What was given up and made.
    pub(crate) fn settle_spares(&mut self) -> TrimBytes {
        let mut bytes = TrimBytes::default();
        let wanted = self.spares_wanted();
        let past = wanted.min(self.spares.len());
        for spare in self.spares.drain(past..).chain(self.refused.drain(..)) {
            bytes.freed = bytes.freed.saturating_add(bytes_of::<T>(spare.capacity()));
            self.gone.push(spare);
        }
        let mut spares = core::mem::take(&mut self.spares);
        for spare in &mut spares {
            bytes.add(self.bring(spare));
        }
        self.spares = spares;
        bytes.add(self.make_spares(wanted, true));
        self.covered_for = (self.room, self.width, self.vector_lanes());
        bytes
    }

    /// Moves the buffers its trims gave up into `gone`.
    pub(crate) fn take_gone(&mut self, gone: &mut GoneLanes)
    where
        T: Send + 'static,
    {
        gone.add(&mut self.gone);
    }

    /// The shape of the family every slot of `steps` steps keeps.
    #[inline]
    pub(crate) fn shape(&self, steps: usize) -> FamilyShape {
        FamilyShape {
            // What a late view adds to a slot: the steps joined to it, and the lanes a step that
            // says again goes on in, each up to a backlog as deep as the reserve covers.
            lanes: steps
                .saturating_add(self.steps)
                .saturating_add(self.steps)
                .saturating_mul(self.width),
            kept: self.width,
            room: self.room,
            spare: self.steps.saturating_mul(self.width),
        }
    }

    /// The room every lane and spare is raised to.
    #[inline]
    pub(crate) fn room(&self) -> usize {
        self.room
    }

    /// The spares, `steps` steps of the width of the family for each backlog the ring may hold at
    /// once, made ahead at the room: made when a mark rose, or `steps` or those backlogs changed
    /// since they were last made, and those owed made again; one comparison and one test
    /// otherwise. Whether the spares were made for a room or a width that moved.
    #[inline]
    pub(crate) fn fill(&mut self, steps: usize) -> bool {
        self.steps = steps;
        let rose = self.covered_for != (self.room, self.width, self.vector_lanes());
        if rose || self.slots > self.covered {
            self.cover(rose);
        }
        let moved = self.made_for != (self.room, self.width, self.backlog_spares()) || rose;
        if moved || self.owed > 0 || !self.refused.is_empty() {
            let _made = self.make_spares(self.spares_wanted(), moved);
        }
        moved
    }

    /// The cold path of `fill`, and the end of `settle_spares`: when a mark moved, the spares below the
    /// room raised, those past `wanted` freed and the missing ones made; then those owed made,
    /// and their vector made to hold them.
    #[cold]
    #[inline(never)]
    fn make_spares(&mut self, wanted: usize, moved: bool) -> TrimBytes {
        let mut bytes = TrimBytes::default();
        for lane in self.refused.drain(..) {
            bytes.freed = bytes.freed.saturating_add(bytes_of::<T>(lane.capacity()));
        }
        let Some(account) = self.account else {
            return bytes;
        };
        let room = self.room;
        let missing = if moved {
            for spare in self.spares.drain(wanted.min(self.spares.len())..) {
                bytes.freed = bytes.freed.saturating_add(bytes_of::<T>(spare.capacity()));
            }
            for spare in &mut self.spares {
                if spare.capacity() < room {
                    bytes.freed = bytes.freed.saturating_add(bytes_of::<T>(spare.capacity()));
                    *spare = FrameBuffer::new(account, room);
                    bytes.made = bytes.made.saturating_add(bytes_of::<T>(spare.capacity()));
                }
            }
            wanted.saturating_sub(self.spares.len())
        } else {
            0
        };
        // Never past the spares asked: those owed whose lanes came back all the same are not made.
        let owed = core::mem::take(&mut self.owed).min(wanted.saturating_sub(self.spares.len()));
        let made = missing.max(owed);
        let held = self.spares.len().saturating_add(made).max(wanted);
        self.spares
            .reserve_exact(held.saturating_sub(self.spares.len()));
        for _ in 0..made {
            let spare = FrameBuffer::new(account, room);
            bytes.made = bytes.made.saturating_add(bytes_of::<T>(spare.capacity()));
            self.spares.push(spare);
        }
        self.made_for = (room, self.width, self.backlog_spares());
        bytes
    }

    /// The spares held, for the tests.
    #[cfg(test)]
    pub(crate) fn spares(&self) -> usize {
        self.spares.len()
    }
}

/// What the last lots of the slots a trim gave back needed of one family: the most lanes one of
/// their steps wrote, and the most values a case they exchanged held (`LaneReserve::lower_marks`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeptLanes {
    /// The most lanes one step of the last lot of a slot wrote.
    pub(crate) width: usize,
    /// The most values a case exchanged at that lot held.
    pub(crate) need: usize,
}

impl KeptLanes {
    /// What `one` and `other` needed together: the most lanes, the most values; either alone
    /// when the other needed none.
    #[inline]
    pub(crate) fn join(one: Option<Self>, other: Option<Self>) -> Option<Self> {
        match (one, other) {
            (Some(one), Some(other)) => Some(Self {
                width: one.width.max(other.width),
                need: one.need.max(other.need),
            }),
            (one, other) => one.or(other),
        }
    }
}

/// What a window of steps says of the memory a publication keeps, in bytes: what the conductor
/// judges a trim after a peak on (`PeakWatch`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WindowBytes {
    /// What its marks keep.
    pub(crate) held: u64,
    /// What marks at the most a step of the window needed would keep.
    pub(crate) seen: u64,
    /// What the slots a trim did not reach still hold of a peak.
    pub(crate) left: u64,
}

impl WindowBytes {
    /// Adds `other`.
    pub(crate) fn add(&mut self, other: Self) {
        self.held = self.held.saturating_add(other.held);
        self.seen = self.seen.saturating_add(other.seen);
        self.left = self.left.saturating_add(other.left);
    }
}

/// What a trim of the lot of service freed and made, in bytes: said apart in the journal, so
/// that a buffer made again never hides one given back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TrimBytes {
    /// The bytes given back to the system.
    pub(crate) freed: u64,
    /// The bytes made.
    pub(crate) made: u64,
}

impl TrimBytes {
    /// Adds `other`.
    #[inline]
    pub(crate) fn add(&mut self, other: Self) {
        self.freed = self.freed.saturating_add(other.freed);
        self.made = self.made.saturating_add(other.made);
    }
}

/// The bytes `values` values of `T` hold.
fn bytes_of<T>(values: usize) -> u64 {
    u64::try_from(values.saturating_mul(size_of::<T>())).unwrap_or(u64::MAX)
}

/// The bytes `lanes` hold past `room`, for those past twice it: none for lanes of the room.
fn bytes_over<T>(lanes: &[FrameBuffer<T>], room: usize) -> u64 {
    let over = lanes
        .iter()
        .map(FrameBuffer::capacity)
        .filter(|capacity| capacity / ROOM_SLACK > room)
        .map(|capacity| capacity - room);
    bytes_of::<T>(over.sum())
}

/// Puts in place of `lane`, empty, a buffer of `room` when it holds more, the former one left in
/// `gone`, off the steps: at the trim of the lot of service, the room is the power of two above the
/// part `frame.pipeline.trim_keep_permille` keeps, or that part itself for a lane no reserve brings,
/// so that every lane keeps that part and gives the rest back. The bytes given back.
fn bring_down<T>(lane: &mut FrameBuffer<T>, room: usize, gone: &mut Vec<FrameBuffer<T>>) -> u64 {
    if lane.capacity() <= room {
        return 0;
    }
    let lowered = FrameBuffer::new(lane.account(), room);
    let freed = lane.capacity().saturating_sub(lowered.capacity());
    replace_apart(lane, lowered, gone);
    bytes_of::<T>(freed)
}

/// Puts `made` in place of `lane`, the former one left in `gone` when it held a room.
fn replace_apart<T>(
    lane: &mut FrameBuffer<T>,
    made: FrameBuffer<T>,
    gone: &mut Vec<FrameBuffer<T>>,
) {
    let former = core::mem::replace(lane, made);
    if former.capacity() > 0 {
        gone.push(former);
    }
}

/// The task of the background that frees buffers given up (`GoneLanes::into_task`).
pub(crate) type FreeTask = Box<dyn FnOnce(&TaskContext<'_>) + Send>;

/// Buffers given up off the steps and off the images, by a trim of the lot of service, by a
/// consumer whose packages come down or by one that leaves, their type erased: freed where they
/// fall. The conductor hands them to a worker of the background, so that neither the lot the steps
/// wait for nor its own thread frees them; it frees them itself only when the background refuses
/// the task, and the journal says it.
#[derive(Default)]
pub(crate) struct GoneLanes {
    lists: RoomToFree,
}

impl GoneLanes {
    /// Takes every buffer of `lanes`.
    pub(crate) fn add<T: Send + 'static>(&mut self, lanes: &mut Vec<FrameBuffer<T>>) {
        if !lanes.is_empty() {
            self.lists.add(Box::new(core::mem::take(lanes)));
        }
    }

    /// Takes `whole`, what holds buffers, as it is.
    pub(crate) fn add_whole(&mut self, whole: impl Send + 'static) {
        self.lists.add(Box::new(whole));
    }

    /// Where the world leaves the blocks a trim gives up (`World::trim_after_store_nodes`):
    /// freed with the buffers, by the same task.
    pub(crate) fn world(&mut self) -> &mut RoomToFree {
        &mut self.lists
    }

    /// The task of the background that frees them, made here, so that the conductor, which posts it,
    /// allocates nothing; none for no buffer.
    pub(crate) fn into_task(self) -> Option<FreeTask> {
        if self.lists.is_empty() {
            return None;
        }
        Some(Box::new(move |_context| drop(self)))
    }

    /// Whether it holds none.
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.lists.is_empty()
    }
}

/// The room of a need of `need` values: the power of two above it, as a growing vector doubles;
/// none for none.
fn room_above(need: usize) -> usize {
    if need == 0 {
        0
    } else {
        need.checked_next_power_of_two().unwrap_or(need)
    }
}

/// The shape of a family of lanes every slot keeps
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md` `010-reglages.md` A71):
/// what the family a consumer gives a slot in exchange holds, made off the image by its
/// reserve, under its own account, so that no step takes a spare for it nor grows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FamilyShape {
    /// The lanes its vector has room for: one per step a slot holds, per lane a step writes, and
    /// those a delay the reserve covers adds, so that no such delay makes a vector.
    pub(crate) lanes: usize,
    /// The lanes it keeps as its own: the most one step wrote.
    pub(crate) kept: usize,
    /// The room of each lane it keeps.
    pub(crate) room: usize,
    /// The spares one backlog as deep as the reserve covers takes past the lanes kept: what a
    /// consumer keeps ready to give in exchange for such a slot (`LaneStock`).
    pub(crate) spare: usize,
}

impl FamilyShape {
    /// The shape that holds both `self` and `other`: each count the larger.
    #[inline]
    pub(crate) fn covering(self, other: Option<Self>) -> Self {
        match other {
            Some(other) => Self {
                lanes: self.lanes.max(other.lanes),
                kept: self.kept.max(other.kept),
                room: self.room.max(other.room),
                spare: self.spare.max(other.spare),
            },
            None => self,
        }
    }

    /// Whether it is below `other`: a smaller room, fewer lanes kept or fewer spares.
    #[inline]
    pub(crate) fn falls_below(self, other: Self) -> bool {
        self.room < other.room || self.kept < other.kept || self.spare < other.spare
    }

    /// Whether `family`, whose vector has room for `capacity` lanes, has this shape or a larger
    /// one.
    #[inline]
    pub(crate) fn held_by<T>(&self, family: &[FrameBuffer<T>], capacity: usize) -> bool {
        capacity >= self.lanes
            && family.len() >= self.kept
            && family
                .iter()
                .take(self.kept)
                .all(|lane| lane.capacity() >= self.room)
    }

    /// Gives `family` this shape, its lanes made under `account`: room for every lane a slot
    /// holds, and every lane at the room, those below it made again, those past twice it given
    /// back down to it, their former buffers left in `gone`, none dropped (a lane past those it
    /// keeps goes round with the family, at the room, never missed by the reserve of the slots it
    /// goes to). Off the image.
    pub(crate) fn give_to<T>(
        &self,
        family: &mut Vec<FrameBuffer<T>>,
        account: MemoryAccount,
        gone: &mut Vec<FrameBuffer<T>>,
    ) {
        family.reserve_exact(self.lanes.saturating_sub(family.len()));
        for lane in family.iter_mut() {
            if lane.capacity() < self.room {
                replace_apart(lane, FrameBuffer::new(account, self.room), gone);
            } else if lane.capacity() / ROOM_SLACK > self.room {
                let _freed = bring_down(lane, self.room, gone);
            }
        }
        while family.len() < self.kept {
            family.push(FrameBuffer::new(account, self.room));
        }
    }
}

/// One family of lanes of a slot: the lanes in use, and those kept with their capacity past
/// them.
#[derive(Default)]
pub struct Lanes {
    family: LaneFamily<TransformRecord>,
}

impl core::fmt::Debug for Lanes {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Lanes")
            .field("lanes", &self.family.lanes.len())
            .field("used", &self.family.used)
            .field("grown", &self.family.grown)
            .finish()
    }
}

impl Lanes {
    /// Exchanges `case` against the next lane of the slot: the records of `case` become a
    /// lane of the step under way, and `case` gets the former buffer of that lane, to be
    /// emptied before its next writing. Past the highest mark of the slot, a lane is made
    /// under the account of `case`, counted (`grown`). For the tests, which fill a slot by hand:
    /// the closing node of a step exchanges against the reserve of the publication
    /// (`exchange_reserved`).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    #[inline]
    pub fn exchange(&mut self, case: &mut FrameBuffer<TransformRecord>) {
        self.family.exchange(case);
    }

    /// `exchange`, past the highest mark a spare of `reserve` taken first
    /// (`LaneFamily::exchange_reserved`).
    #[inline]
    pub(crate) fn exchange_reserved(
        &mut self,
        case: &mut FrameBuffer<TransformRecord>,
        reserve: &mut LaneReserve<TransformRecord>,
    ) {
        self.family.exchange_reserved(case, case.len(), reserve);
    }

    /// The family of its lanes: what the publication, the trim and the consumers reach of it.
    #[inline]
    pub(crate) fn family(&self) -> &LaneFamily<TransformRecord> {
        &self.family
    }

    /// The same, to write.
    #[inline]
    pub(crate) fn family_mut(&mut self) -> &mut LaneFamily<TransformRecord> {
        &mut self.family
    }

    /// Makes the lanes of a slot just made, as `born` says (`LaneFamily::born_as`).
    pub(crate) fn make_as(&mut self, born: Option<(FamilyShape, MemoryAccount)>) {
        self.family.make_as(born);
    }

    /// Makes the lanes ready to the marks of `reserve`, for a slot of `steps` steps
    /// (`LaneFamily::settle`).
    #[cfg(test)]
    pub(crate) fn settle(&mut self, reserve: &mut LaneReserve<TransformRecord>, steps: usize) {
        self.family.settle(reserve, steps);
    }

    /// The shape and the account a slot added is made with (`LaneFamily::born_as`).
    #[cfg(test)]
    pub(crate) fn born_as(&self) -> Option<(FamilyShape, MemoryAccount)> {
        self.family.born_as()
    }

    /// Brings the lanes to the marks of `reserve` (`LaneFamily::bring_to`).
    #[cfg(test)]
    pub(crate) fn bring_to(&mut self, reserve: &mut LaneReserve<TransformRecord>) -> TrimBytes {
        self.family.bring_to(reserve)
    }

    /// Exchanges the vector of the lanes against `lanes` (`LaneFamily::take_family`).
    #[cfg(test)]
    pub(crate) fn take_family(&mut self, lanes: &mut Vec<FrameBuffer<TransformRecord>>) {
        self.family.take_family(lanes);
    }

    /// The lanes made past the highest mark since the slot was made.
    pub fn grown(&self) -> u64 {
        self.family.grown()
    }

    /// The lanes in use, every step of the slot together: where the segment of the step under
    /// way ends.
    pub fn used(&self) -> u32 {
        self.family.used()
    }

    /// The lanes of `range`, a segment of the slot's index: none past those in use.
    pub fn segment(&self, range: Range<u32>) -> &[FrameBuffer<TransformRecord>] {
        self.family.segment(range)
    }

    /// Starts again empty, the lanes kept with their capacity.
    #[inline]
    fn restart(&mut self) {
        self.family.restart();
    }

    /// Empties every lane and gives back its capacity above what `share` keeps
    /// (`LaneFamily::release_capacity_keeping`); returns the bytes given back.
    fn release_capacity_keeping(&mut self, share: TrimShare, gone: &mut GoneLanes) -> usize {
        self.family.release_capacity_keeping(share, gone)
    }
}

/// What the steps of a slot published: the two families of lanes, the rows they published
/// sheared, the lanes of the typed channels of the modules, the sets of settings the
/// preparation of the render reads that advanced, and the real anchor of the lot under way.
/// Where each step ends in them is the slot's index (`FrameSlot::steps`).
#[derive(Debug)]
pub struct SlotPublication {
    transforms: Lanes,
    sets: Lanes,
    sheared: u64,
    /// Whether the step under way is a complete publication.
    complete: bool,
    /// The cursor the placements of the step under way were published after.
    step_after: Option<PublishCursor>,
    /// The oldest cursor its steps that published published after (« never » for a complete
    /// publication), and the version its last step that published published at: written by
    /// the closing node of a step that publishes only
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A21.4 (b), A38.3). Each round goes on from the one before or
    /// from further back, so the slot holds every change after `after` up to `through`.
    after: Option<PublishCursor>,
    through: Option<PublishCursor>,
    real: Option<RealAnchor>,
    channels: SlotChannels,
    settings: SlotSettings,
    /// The resume node 1 noted last, with what the slot said before it (`take_back_resume`).
    noted: Option<NotedResume>,
    /// The consumer key that took the family of the transforms, 0 for none: the mark of the
    /// family
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A55.5), set back to 0 when the slot is free again. The marks of the channels
    /// are in their lanes.
    transforms_taken_by: u32,
    /// The consumer key the slot was lent to, its reserve short, 0 for none: a mark apart from
    /// the taking, which the trim never reads, the lanes staying the slot's
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A56.17).
    transforms_lent_to: u32,
    /// Whether a join or a consumer left one of its vectors with room past its own: given back
    /// once the slot is free (`give_room_back`).
    roomy: bool,
}

/// A resume node 1 noted in a slot (`SlotPublication::note_resumed`): the resume, the `after`
/// and `through` the slot held before it, and the steps it held then. Taken back when the lot
/// that carried it fails before it closes a step
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A38.15).
#[derive(Clone, Copy, Debug)]
struct NotedResume {
    resume: PublishCursor,
    after: Option<PublishCursor>,
    through: Option<PublishCursor>,
    steps: usize,
}

/// What closing a step in the lanes gives its entry of the slot's index.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct StepClose {
    /// Where its segments end.
    pub(crate) ends: SegmentEnds,
    /// Whether it is a complete publication.
    pub(crate) complete: bool,
    /// Whether it changed anything an image shows.
    pub(crate) changed: bool,
    /// The cursor its placements were published after, none when it published none.
    pub(crate) after: Option<PublishCursor>,
}

/// The end of a step's segments in the two families of lanes, as the slot's index keeps it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct SegmentEnds {
    /// The lanes of the transforms in use when the step closed.
    pub transforms: u32,
    /// The lanes of the display sets in use when the step closed.
    pub sets: u32,
}

impl SegmentEnds {
    /// Where they end once their lanes come after those that end at `base`.
    pub(crate) fn past(self, base: Self) -> Self {
        Self {
            transforms: self.transforms.saturating_add(base.transforms),
            sets: self.sets.saturating_add(base.sets),
        }
    }

    /// Where they end once the lanes from `start` to `stop`, before them, left.
    pub(crate) fn less(self, start: Self, stop: Self) -> Self {
        Self {
            transforms: self.transforms - (stop.transforms - start.transforms),
            sets: self.sets - (stop.sets - start.sets),
        }
    }
}

/// A step the slot holds, as its consumers read it.
#[derive(Clone, Copy)]
pub struct PublishedStep<'s> {
    /// The step and its instants.
    pub clock: SimClock,
    /// Its rank in all the steps the track ever played (`SlotStep::place`): later than that of any
    /// step published before it, even once the track went back.
    pub place: u64,
    /// The real anchor of the lot that played it, when the conductor gave one: what the
    /// delay of the step is measured from.
    pub real: Option<RealAnchor>,
    /// Its rank among the steps of the slot, from zero: what its values in a channel are
    /// read by (`SlotChannels::of_step`).
    pub rank: usize,
    /// The lanes of every entity it changed, in the order of the blocks.
    pub transforms: &'s [FrameBuffer<TransformRecord>],
    /// The lanes of the entities of the display sets it changed, and of those that entered or
    /// left one.
    pub sets: &'s [FrameBuffer<TransformRecord>],
    /// Whether it is a complete publication, which opens a run of publications: its consumer
    /// replaces its whole state of the track by it before taking its records.
    pub complete: bool,
    /// Whether placements of steps before it were left out, its stage being late
    /// (`SlotStep::after_gap`): its records say all they said; no entity slides into it.
    pub after_gap: bool,
}

/// The steps of a slot, in their order, as their consumers read them (`FrameSlot::steps`):
/// each read from the slot's index of steps, with its segments of the lanes the slot
/// published. Walks the index once, without allocating.
#[derive(Clone, Debug)]
pub struct PublishedSteps<'s> {
    index: core::slice::Iter<'s, SlotStep>,
    publication: &'s SlotPublication,
    rank: usize,
    /// Where the segments of the step before end: where those of the next one start.
    before: SegmentEnds,
}

impl<'s> PublishedSteps<'s> {
    /// The steps of `index`, whose segments are in the lanes of `publication`.
    #[inline]
    pub(crate) fn new(index: &'s [SlotStep], publication: &'s SlotPublication) -> Self {
        Self {
            index: index.iter(),
            publication,
            rank: 0,
            before: SegmentEnds::default(),
        }
    }
}

impl<'s> Iterator for PublishedSteps<'s> {
    type Item = PublishedStep<'s>;

    #[inline]
    fn next(&mut self) -> Option<PublishedStep<'s>> {
        let step = self.index.next()?;
        let before = core::mem::replace(&mut self.before, step.ends);
        let rank = self.rank;
        self.rank += 1;
        Some(PublishedStep {
            clock: step.clock,
            place: step.place,
            real: step.real,
            rank,
            transforms: self
                .publication
                .transforms()
                .segment(before.transforms..step.ends.transforms),
            sets: self.publication.sets().segment(before.sets..step.ends.sets),
            complete: step.complete,
            after_gap: step.after_gap,
        })
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.index.size_hint()
    }
}

impl ExactSizeIterator for PublishedSteps<'_> {}

impl SlotPublication {
    /// The publication of a slot of `steps` steps, the index of each channel reserved for them
    /// when its lane is made.
    pub fn new(steps: usize) -> Self {
        Self {
            transforms: Lanes::default(),
            sets: Lanes::default(),
            sheared: 0,
            complete: false,
            step_after: None,
            after: None,
            through: None,
            noted: None,
            real: None,
            channels: SlotChannels::new(steps),
            settings: SlotSettings::default(),
            transforms_taken_by: 0,
            transforms_lent_to: 0,
            roomy: false,
        }
    }

    /// The marks of the family of the transforms.
    #[inline]
    fn transforms_marks(&self) -> Marks {
        Marks {
            taken_by: self.transforms_taken_by,
            lent_to: self.transforms_lent_to,
        }
    }

    /// Takes `marks` as those of the family of the transforms.
    #[inline]
    fn mark_transforms(&mut self, marks: Marks) {
        self.transforms_taken_by = marks.taken_by;
        self.transforms_lent_to = marks.lent_to;
    }

    /// Exchanges the vector of the lanes of the transforms against `lanes`, emptied, and notes
    /// `key` took them (`Lanes::take_family`); a slot whose steps wrote no lane of them keeps
    /// its vector, only marked.
    #[inline]
    pub(crate) fn take_transforms(
        &mut self,
        lanes: &mut Vec<FrameBuffer<TransformRecord>>,
        key: u32,
    ) {
        self.transforms_taken_by = key;
        if self.transforms.family.used != 0 {
            self.transforms.family.take_family(lanes);
            // A package may bring the vector of a join: the slot gives it back once free.
            self.roomy |= self.transforms.family.room_past_shape();
        }
    }

    /// Marks what `taking` takes of the slot as lent to its key, nothing exchanged: a slot lent
    /// to a consumer whose reserve was short
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A56.17),
    /// which a consumer of the same key further on must not take again. A mark apart from the
    /// taking: the trim reads the taking alone, the lanes of a slot lent staying its own, their
    /// need measured. Each step of the channels is marked had by the key here; those of the
    /// placements, in the index of the slot (`FrameSlot::mark_lent`).
    #[inline]
    pub(crate) fn mark_lent(&mut self, taking: &super::consumer::Taking) {
        if taking.placements {
            self.transforms_lent_to = taking.key;
        }
        for rank in taking.channels.as_slice() {
            self.channels.mark_lent(rank.raw(), taking.key);
        }
    }

    /// The lanes of the transforms.
    pub fn transforms(&self) -> &Lanes {
        &self.transforms
    }

    /// The lanes of the transforms, to exchange the cases of the step under way.
    pub fn transforms_mut(&mut self) -> &mut Lanes {
        &mut self.transforms
    }

    /// The lanes of the display sets.
    pub fn sets(&self) -> &Lanes {
        &self.sets
    }

    /// The lanes of the display sets, to exchange the cases of the step under way.
    pub fn sets_mut(&mut self) -> &mut Lanes {
        &mut self.sets
    }

    /// The rows the steps of the slot published sheared, by their nearest decomposition: each
    /// row once per step that published it.
    pub fn sheared_rows(&self) -> u64 {
        self.sheared
    }

    /// Counts `rows` more rows published sheared: by the closing node of a step.
    #[inline]
    pub(crate) fn count_sheared(&mut self, rows: u64) {
        self.sheared = self.sheared.saturating_add(rows);
    }

    /// Marks the step under way a complete publication: by the closing node of a step, which
    /// writes it with the entry of the step.
    #[inline]
    pub(crate) fn mark_complete(&mut self) {
        self.complete = true;
    }

    /// Notes the cursor the placements of the step under way are published after: by the closing
    /// node of a step that hands some over.
    #[inline]
    pub(crate) fn note_placements(&mut self, after: PublishCursor) {
        self.step_after = Some(after);
    }

    /// Notes a step that publishes, after `after`, the cursor of its round, up to `through`: by
    /// the closing node of a step, once its records are in the lanes. The slot keeps the oldest
    /// `after` (`PublishCursor::merge`) and the last `through`.
    #[inline]
    pub(crate) fn note_published(&mut self, after: PublishCursor, through: PublishCursor) {
        self.after = Some(PublishCursor::merge(self.after, after));
        self.through = Some(through);
    }

    /// Notes a resume node 1 gave the publication at the first step of a lot, the slot holding
    /// `steps` steps
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.2 (b)): merged into `after`, by `PublishCursor::merge`, even when no step
    /// publishes after it; a slot with an `after` and no `through` says that nothing it watches
    /// changed since `after`, up to its last step. What the slot said before is kept, for
    /// `take_back_resume`. On the path of a resume only.
    #[inline]
    pub(crate) fn note_resumed(&mut self, resume: PublishCursor, steps: usize) {
        self.noted = Some(NotedResume {
            resume,
            after: self.after,
            through: self.through,
            steps,
        });
        self.after = Some(PublishCursor::merge(self.after, resume));
    }

    /// The lot that carried the resume noted last failed, the slot holding `steps` steps: when
    /// it closed none since, the resume says nothing true of the slot, which says again what it
    /// said before; the resume is given back, for the next lot to carry
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.15). None when no resume was noted, or a step closed since. On the path
    /// of a fault only.
    #[cold]
    #[inline(never)]
    pub(crate) fn take_back_resume(&mut self, steps: usize) -> Option<PublishCursor> {
        let noted = self.noted.take()?;
        if noted.steps != steps {
            return None;
        }
        self.after = noted.after;
        self.through = noted.through;
        Some(noted.resume)
    }

    /// The oldest cursor the steps of the slot published after, or a resume noted: the slot
    /// holds every change after it; none when none published nor resumed.
    #[inline]
    pub(crate) fn after(&self) -> Option<PublishCursor> {
        self.after
    }

    /// The version the last step of the slot that published published at; none when none
    /// published.
    #[inline]
    pub(crate) fn through(&self) -> Option<PublishCursor> {
        self.through
    }

    /// The real anchor of the lot under way, when the conductor gave one at its launch: each
    /// step closed keeps it in the slot's index. None when its steps do not follow the real time.
    pub fn real_anchor(&self) -> Option<RealAnchor> {
        self.real
    }

    /// Sets the real anchor of the lot under way, none when its steps do not follow the real time
    /// (`TrackClock::real_pace`): at the launch of each lot of steps. A lot
    /// that adds its steps to a slot already published gives its own; the steps closed before
    /// keep theirs.
    #[inline]
    pub fn set_real_anchor(&mut self, real: Option<RealAnchor>) {
        self.real = real;
    }

    /// The lanes of the typed channels.
    pub fn channels(&self) -> &SlotChannels {
        &self.channels
    }

    /// The same, for a module to write what its step publishes.
    pub fn channels_mut(&mut self) -> &mut SlotChannels {
        &mut self.channels
    }

    /// The sets of settings the preparation of the render reads, those that advanced marked.
    pub fn settings(&self) -> &SlotSettings {
        &self.settings
    }

    /// The same, for the extraction to write (`SettingsExtraction::extract`).
    pub fn settings_mut(&mut self) -> &mut SlotSettings {
        &mut self.settings
    }

    /// Closes the step under way in the lanes: where its segments end, the end of its values
    /// in each channel, whether it is a complete publication, and whether it changed anything
    /// an image shows: a complete publication, even without a record (`004-point-de-service-et-publication.md` A38.8), a
    /// segment of its own in either family of lanes (`before`, where the step before ended), a
    /// value in a channel, or a set of settings of the render copied at its extraction
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
    /// A22.10 (b)). By the slot's index alone (`FrameSlot::close_tick`).
    #[inline]
    pub(crate) fn close_step(&mut self, before: SegmentEnds) -> StepClose {
        let wrote_channels = self.channels.close_step();
        let ends = SegmentEnds {
            transforms: self.transforms.used(),
            sets: self.sets.used(),
        };
        // A complete publication changes what an image shows even without a record: its
        // consumers replace their whole state of the track by it, an empty world included.
        let complete = core::mem::take(&mut self.complete);
        let copied = self.settings.take_copied_in_step();
        let changed = complete || ends != before || wrote_channels || copied;
        StepClose {
            ends,
            complete,
            changed,
            after: self.step_after.take(),
        }
    }

    /// Room in the vectors of the placements for the lanes a step that says again goes on in, by
    /// family (`LaneFamily::ready_pieces`). At the launch of a lot, off the steps.
    pub(crate) fn ready_pieces(
        &mut self,
        [transforms, sets]: [usize; FAMILIES],
        room: &mut PublicationRoom,
    ) {
        let round = room.round;
        let own = &mut self.transforms.family;
        own.ready_pieces(transforms, &mut room.transforms, round);
        let own = &mut self.sets.family;
        own.ready_pieces(sets, &mut room.sets, round);
        self.roomy |=
            self.transforms.family.room_past_shape() || self.sets.family.room_past_shape();
    }

    /// Adds what `newer`, whose steps come next, published after its own, `held` steps: lanes
    /// exchanged, no value copied (`LaneFamily::append`). The settings of the render `newer` lacks
    /// stay. The marks of each family and channel are joined first (`Marks::joined`): any two
    /// slots join, whatever consumers took them
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.14 (c)). Off the steps.
    pub(crate) fn join(&mut self, newer: &mut Self, room: &mut PublicationRoom) {
        self.mark_transforms(Marks::joined(
            self.transforms_marks(),
            newer.transforms_marks(),
        ));
        self.channels.join_marks(&newer.channels);
        self.transforms
            .family
            .append(&mut newer.transforms.family, &mut room.transforms);
        self.sets
            .family
            .append(&mut newer.sets.family, &mut room.sets);
        self.channels
            .join(&mut newer.channels, &mut room.ends, &mut room.channels);
        self.roomy = true;
        self.sheared = self.sheared.saturating_add(newer.sheared);
        if let Some(after) = newer.after {
            self.after = Some(PublishCursor::merge(self.after, after));
        }
        self.through = newer.through.or(self.through);
        self.real = newer.real.or(self.real);
        self.noted = None;
        // A copy that cannot be written is lost, said by the refusal of the same field at the
        // extraction.
        let _lost = newer.settings.carry_from(&self.settings);
        core::mem::swap(&mut self.settings, &mut newer.settings);
    }

    /// Gives back to `room` what its vectors hold past their own room (`LaneFamily::give_room_back`,
    /// `SlotChannels::give_room_back`): a slot started again, at the launch of a lot, or with
    /// `make` a free slot at the trim of the lot of service. Still roomy while a vector of lanes
    /// holds more lanes than its shape, until its next step gives them back to the reserve: whether
    /// one does (`LaneFamily::give_room_back`).
    pub(crate) fn give_room_back(&mut self, room: &mut PublicationRoom, make: bool) -> bool {
        let transforms = self
            .transforms
            .family
            .give_room_back(&mut room.transforms, make);
        let sets = self.sets.family.give_room_back(&mut room.sets, make);
        let channels = self
            .channels
            .give_room_back(&mut room.ends, &mut room.channels, make);
        self.roomy = self.transforms.family.room_past_shape() || self.sets.family.room_past_shape();
        transforms || sets || channels
    }

    /// Whether a join or a consumer left one of its vectors with room past its own, to give back
    /// once the slot is free. Two tests.
    #[inline]
    pub(crate) fn roomy(&self) -> bool {
        self.roomy || self.channels.roomy()
    }

    /// Takes the lanes from `start` to `stop` out of both families (`LaneFamily::forget`).
    pub(crate) fn forget_placements(&mut self, start: SegmentEnds, stop: SegmentEnds) {
        self.transforms
            .family
            .forget(start.transforms..stop.transforms);
        self.sets.family.forget(start.sets..stop.sets);
    }

    /// Takes the step of rank `step`, which wrote no value, out of the index of every channel,
    /// its marks with it (`SlotChannels::forget_step`). Off the steps.
    pub(crate) fn forget_step(&mut self, step: usize) {
        self.channels.forget_step(step);
    }

    /// Starts again empty, when a lot of steps takes a free slot: the lanes kept with their
    /// capacity, no anchor.
    #[inline]
    pub(crate) fn restart(&mut self) {
        self.transforms.restart();
        self.sets.restart();
        self.sheared = 0;
        self.complete = false;
        self.step_after = None;
        self.after = None;
        self.through = None;
        self.noted = None;
        self.real = None;
        self.mark_transforms(Marks::default());
        self.channels.restart();
        self.settings.restart();
    }

    /// Empties the publication and gives back the capacity of each lane, and of each lane of a
    /// channel, above what `share` keeps of it, the buffers given up left in `gone`; returns the
    /// bytes given back. On a free slot, at the trim of the lot of service (node S5): its lanes stay.
    pub(crate) fn release_capacity_keeping(
        &mut self,
        share: TrimShare,
        gone: &mut GoneLanes,
    ) -> usize {
        self.release_unreserved_keeping(share, Reserved::default(), gone)
    }

    /// `release_capacity_keeping`, but for the families of lanes the reserve of the publication
    /// of the track brings itself (`reserved`, `PublishReserves::trim`), which are left as they
    /// are: never shrunk here first, to be freed and made again at the room after.
    pub(crate) fn release_unreserved_keeping(
        &mut self,
        share: TrimShare,
        reserved: Reserved,
        gone: &mut GoneLanes,
    ) -> usize {
        let transforms = if self.transforms_taken_by == 0 {
            share
        } else {
            share.of_room()
        };
        let mut given = self
            .channels
            .release_capacity_keeping(share, reserved.channels, gone);
        if !reserved.transforms {
            given += self.transforms.release_capacity_keeping(transforms, gone);
        }
        if !reserved.sets {
            given += self.sets.release_capacity_keeping(share, gone);
        }
        self.restart();
        given
    }
}

/// The marks of one family of lanes, or one channel, of a slot as a whole: the key that took it,
/// whose lanes left, and the key it was lent to, 0 for none
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A55.5). What each key had, step by step, is marked apart, with each step
/// (`SlotStep::placements_had_by`, `ChannelStep::had_by`;
/// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` A38.14
/// (c), request 61).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Marks {
    pub(super) taken_by: u32,
    pub(super) lent_to: u32,
}

impl Marks {
    /// Whether a key took it, or had it lent.
    #[inline]
    pub(super) fn marked(self) -> bool {
        self.taken_by != 0 || self.lent_to != 0
    }

    /// The marks of a join of `older` and `newer`, which comes next: those of the newer when a key
    /// had it, else those of the older. What the trim reads of them (`taken_by`): whether lanes of
    /// the family left the slot.
    #[inline]
    pub(super) fn joined(older: Self, newer: Self) -> Self {
        if newer.marked() { newer } else { older }
    }
}

/// Which families of lanes of a slot the reserve of the publication of its track brings at the
/// trim (`PublishReserves::trim`): those a step marked, whose reserve knows its room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Reserved {
    /// The lanes of the placements.
    pub(crate) transforms: bool,
    /// The lanes of the display sets.
    pub(crate) sets: bool,
    /// The lanes of the channels of the modules whose steps marked their reserve.
    pub(crate) channels: bool,
}

/// What a trim keeps of each lane of a free slot (`FrameSlot::release_capacity_keeping`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TrimShare {
    /// The first trim since the last lot of the slot: `keep_permille` thousandths of its need,
    /// what it held at that lot (for a family of lanes, the largest a lane of that lot held).
    OfNeed {
        /// The share kept, in thousandths.
        keep_permille: u32,
    },
    /// A trim after another since the last lot of the slot, of a lower share: the lane is
    /// empty and its room is at most `kept_permille` thousandths of its need; it keeps
    /// `keep_permille` thousandths of that need, `keep_permille / kept_permille` of its room.
    OfRoom {
        /// The share kept, in thousandths.
        keep_permille: u32,
        /// The share the trim before kept, in thousandths: above `keep_permille`, so never 0.
        kept_permille: u32,
    },
}

impl TrimShare {
    /// The same share, for lanes whose need the slot no longer holds: a consumer took their
    /// records
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A55.14) and left lanes of another slot, emptied, with their capacity. Their
    /// room stands for their need: they keep that share of it.
    #[inline]
    pub(crate) fn of_room(self) -> Self {
        match self {
            Self::OfNeed { keep_permille } => Self::OfRoom {
                keep_permille,
                kept_permille: t3dd_base::PERMILLE_U32,
            },
            room => room,
        }
    }

    /// The values a lane keeps for a need of `held` values and a room of `room`. Rounded up, so
    /// that a share kept above zero never keeps less than it asks.
    pub(crate) fn kept(self, held: usize, room: usize) -> usize {
        match self {
            Self::OfNeed { keep_permille } => scaled(held, keep_permille, t3dd_base::PERMILLE),
            Self::OfRoom {
                keep_permille,
                kept_permille,
            } => scaled(room, keep_permille, u64::from(kept_permille)),
        }
    }
}

/// `count × numerator / denominator`, rounded up; the whole count for a denominator of 0.
fn scaled(count: usize, numerator: u32, denominator: u64) -> usize {
    if denominator == 0 {
        return count;
    }
    // In 128 bits: a count of values times a share in thousandths never overflows.
    let product = u128::try_from(count)
        .unwrap_or(u128::MAX)
        .saturating_mul(u128::from(numerator));
    usize::try_from(product.div_ceil(u128::from(denominator))).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::tests::trim::lanes_account;

    /// A trim that keeps the whole need of each lane.
    const OF_WHOLE_NEED: TrimShare = TrimShare::OfNeed {
        keep_permille: 1_000,
    };

    /// A trim frees nothing itself, not even what is below the room: a lane of a slot that was out
    /// while the room rose, made again at it, and the spares the ring made ahead that did not fit.
    /// All wait in what `take_gone` gives.
    #[test]
    fn a_trim_sets_the_lanes_below_the_room_aside() {
        let Ok(account) = t3dd_alloc::declare_account("test.frame.trim_below_the_room") else {
            panic!("an account");
        };
        let reserved = || account.stats().reserved_bytes;
        let mut reserve = LaneReserve::<TransformRecord>::default();
        reserve.follow_ring(1, None);
        reserve.note_step(1, 64, account);
        let _made = reserve.fill(1);
        let mut family = LaneFamily::<TransformRecord>::default();
        family.lanes.push(FrameBuffer::new(account, 16));
        let mut ahead = vec![FrameBuffer::new(account, 64)];
        reserve.follow_backlogs(1, &mut ahead);
        assert!(ahead.is_empty(), "none left to the ring");
        let before = reserved();
        reserve.begin_trim(None, 1, 1_000);
        let mut bytes = family.bring_to(&mut reserve);
        bytes.add(reserve.settle_spares());
        assert!(bytes.made > 0);
        assert_eq!(reserved(), before + bytes.made, "freed in the trim");
        reserve.take_gone(&mut GoneLanes::default());
        assert_eq!(reserved(), before + bytes.made - bytes.freed, "freed apart");
    }

    #[test]
    fn a_channel_swollen_by_a_peak_gives_its_capacity_back() {
        let bones = crate::test_support::test_channel("test.frame.channel_release");
        let mut publication = SlotPublication::new(2);
        let Some(lane) = publication.channels_mut().lane_mut(bones) else {
            panic!("the lane of the channel");
        };
        for value in 0..4_096_u32 {
            lane.push(value);
        }
        let peak = lane.capacity();
        assert!(peak >= 4_096);
        // A last lot of 16 values after the peak: the lane keeps its need, never the peak.
        lane.recycle();
        for value in 0..16_u32 {
            lane.push(value);
        }
        assert!(publication.release_capacity_keeping(OF_WHOLE_NEED, &mut GoneLanes::default()) > 0);
        let Some(lane) = publication.channels_mut().lane_mut(bones) else {
            panic!("the lane stays");
        };
        assert!(lane.is_empty());
        assert!(lane.capacity() < peak, "the room of the peak goes back");
        assert!(lane.capacity() >= 16, "the need of the last lot stays");
        // Its need is now nothing: a trim at 0 thousandths gives everything back.
        assert!(
            publication.release_capacity_keeping(
                TrimShare::OfNeed { keep_permille: 0 },
                &mut GoneLanes::default()
            ) > 0
        );
        let Some(lane) = publication.channels_mut().lane_mut(bones) else {
            panic!("the lane stays");
        };
        assert_eq!(lane.capacity(), 0);
        assert_eq!(
            publication.release_capacity_keeping(OF_WHOLE_NEED, &mut GoneLanes::default()),
            0
        );
    }

    /// A lot of `lanes`: one step per count of `records`, each written in `case` then exchanged
    /// against the next lane, as the closing node of a step does.
    fn lot_of(lanes: &mut Lanes, case: &mut FrameBuffer<TransformRecord>, records: &[usize]) {
        lanes.restart();
        for &count in records {
            case.recycle();
            for _ in 0..count {
                case.push(TransformRecord::default());
            }
            lanes.exchange(case);
        }
    }

    /// A slot lent to a consumer keeps its lanes, their need measured: the mark of the loan is
    /// never read by the trim, which gives back the room past that need
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A56.17).
    /// A slot taken would keep a share of the room of the lanes it got instead.
    #[test]
    fn a_slot_lent_gives_its_memory_back() {
        let mut publication = SlotPublication::new(2);
        let mut case = FrameBuffer::new(lanes_account(), 256);
        lot_of(&mut publication.transforms, &mut case, &[8]);
        publication.mark_lent(&super::super::consumer::Taking {
            key: 1,
            placements: true,
            channels: super::super::ChannelRanks::new(),
        });
        publication.release_capacity_keeping(
            TrimShare::OfNeed { keep_permille: 500 },
            &mut GoneLanes::default(),
        );
        let room = publication
            .transforms
            .family
            .lanes
            .first()
            .map_or(0, FrameBuffer::capacity);
        assert!(room <= 8, "the room past the need given back: {room}");
    }

    /// A lane out of the last lot of the slot held only an older lot, a peak: a trim gives its
    /// whole room back, never the length of that older lot.
    #[test]
    fn a_lane_out_of_the_last_lot_keeps_nothing() {
        let mut lanes = Lanes::default();
        let mut case = FrameBuffer::new(lanes_account(), 0);
        lot_of(&mut lanes, &mut case, &[100; 9]);
        for _ in 0..3 {
            lot_of(&mut lanes, &mut case, &[100; 2]);
        }
        let past: usize = lanes.family.lanes[2..]
            .iter()
            .map(FrameBuffer::capacity)
            .sum();
        assert!(past >= 7 * 100);
        let given = lanes.release_capacity_keeping(OF_WHOLE_NEED, &mut GoneLanes::default());
        assert!(given >= past * size_of::<TransformRecord>(), "{given}");
        assert!(
            lanes.family.lanes[2..]
                .iter()
                .all(|lane| lane.capacity() == 0)
        );
        assert!(
            lanes.family.lanes[..2]
                .iter()
                .all(|lane| lane.capacity() >= 100)
        );
    }

    /// The buffers of a family go round between the steps and the parts of the publication:
    /// after a trim that keeps the whole need, a lot of the same shape allocates nothing, even
    /// when its lanes are of very different sizes.
    #[test]
    fn a_lot_of_the_same_shape_allocates_nothing_after_a_trim() {
        let shape = [16, 4_096];
        let mut lanes = Lanes::default();
        let mut case = FrameBuffer::new(lanes_account(), 0);
        for _ in 0..3 {
            lot_of(&mut lanes, &mut case, &shape);
        }
        lanes.release_capacity_keeping(OF_WHOLE_NEED, &mut GoneLanes::default());
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for _ in 0..3 {
                lot_of(&mut lanes, &mut case, &shape);
            }
        });
        assert_eq!(counted, 0);
    }

    /// The lanes of a backlog already read go back to the spares from the free slot that holds
    /// them, those of one step kept, the very buffers, nothing allocated; without a place left,
    /// they stay.
    #[test]
    fn a_free_slot_gives_the_lanes_of_its_backlog_back() {
        let mut reserve: LaneReserve<TransformRecord> = LaneReserve::default();
        reserve.note_step(1, 64, lanes_account());
        let _ = reserve.fill(3);
        assert_eq!(reserve.spares(), 3);
        let mut family = LaneFamily::default();
        for _ in 0..4 {
            family.lanes.push(FrameBuffer::new(lanes_account(), 64));
        }
        // Every spare is there already: no place, nothing moves.
        let places = reserve.spares.capacity() - reserve.spares.len();
        family.give_idle_lanes(&mut reserve);
        assert_eq!(family.lanes.len(), 4 - places);
        reserve.spares.clear();
        let held = family.lanes.len();
        let counted = t3dd_base::test_support::allocations_of!(|| {
            family.give_idle_lanes(&mut reserve);
        });
        assert_eq!(counted, 0);
        assert_eq!(family.lanes.len(), 1, "the lane of a step kept");
        assert_eq!(reserve.spares(), held - 1);
    }

    /// A lot of `lanes` in a slot of `steps` steps, as the closing node of a step plays it with
    /// the reserve of the publication: at each step the family settled, one case of `records`
    /// records exchanged, past the highest mark against a spare, then the marks noted and the
    /// spares filled for every step a slot holds past one.
    fn reserved_lot(
        lanes: &mut Lanes,
        case: &mut FrameBuffer<TransformRecord>,
        reserve: &mut LaneReserve<TransformRecord>,
        steps: usize,
        records: &[usize],
    ) {
        lanes.restart();
        for &count in records {
            lanes.settle(reserve, steps);
            case.recycle();
            for _ in 0..count {
                case.push(TransformRecord::default());
            }
            let need = case.len();
            lanes.exchange_reserved(case, reserve);
            note_and_fill(reserve, case, need, steps);
        }
    }

    /// What the closing node does after the exchange: the step noted, the spares filled, and,
    /// when a mark moved, the case raised to the room.
    fn note_and_fill(
        reserve: &mut LaneReserve<TransformRecord>,
        case: &mut FrameBuffer<TransformRecord>,
        need: usize,
        steps: usize,
    ) {
        reserve.note_step(1, need, case.account());
        if reserve.fill(steps - 1) && case.capacity() < reserve.room() {
            *case = FrameBuffer::new(case.account(), reserve.room());
        }
    }

    /// A lot of `records` steps in `slot`, started again, as node 10 plays it with `reserve`.
    fn slot_lot(
        slot: &mut crate::ring::FrameSlot,
        case: &mut FrameBuffer<TransformRecord>,
        reserve: &mut LaneReserve<TransformRecord>,
        records: &[usize],
    ) {
        slot.restart(t3dd_base::TickIndex(0));
        let steps = slot.capacity();
        for &count in records {
            let lanes = slot.publication_mut().transforms_mut();
            lanes.settle(reserve, steps);
            case.recycle();
            for _ in 0..count {
                case.push(TransformRecord::default());
            }
            let need = case.len();
            lanes.exchange_reserved(case, reserve);
            note_and_fill(reserve, case, need, steps);
            assert!(slot.close_tick(crate::clock::SimClock::default()).is_ok());
        }
    }

    /// Once the world has its size, a slot that holds more steps than it ever did takes spares
    /// made ahead, never a lane made in the step; started again, it gives them back, and no
    /// case ever gets a buffer smaller than what it wrote
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md`
    /// `010-reglages.md` A71).
    #[test]
    fn a_backlog_deeper_than_ever_allocates_nothing() {
        /// Fixed (test): the steps a slot of the test holds.
        const STEPS: usize = 6;
        let mut slots = [Lanes::default(), Lanes::default(), Lanes::default()];
        let mut case = FrameBuffer::new(lanes_account(), 0);
        let mut reserve = LaneReserve::default();
        // The world grows to its size, one step a lot.
        for count in [1, 40, 200, 480, 496, 496] {
            for slot in &mut slots {
                reserved_lot(slot, &mut case, &mut reserve, STEPS, &[count]);
            }
        }
        assert_eq!(reserve.spares(), STEPS - 1);
        let grown = |slots: &[Lanes]| slots.iter().map(Lanes::grown).sum::<u64>();
        let before = grown(&slots);
        let counted = t3dd_base::test_support::allocations_of!(|| {
            // The deepest backlog a slot holds, then lots of one step again, in every slot.
            reserved_lot(&mut slots[0], &mut case, &mut reserve, STEPS, &[496; STEPS]);
            for _ in 0..3 {
                for slot in &mut slots {
                    reserved_lot(slot, &mut case, &mut reserve, STEPS, &[480]);
                }
            }
        });
        assert_eq!(counted, 0);
        assert_eq!(reserve.spares(), STEPS - 1, "the spares came back");
        assert_eq!(grown(&slots), before, "no lane made past the highest mark");
    }

    /// The trim of the lot of service brings the reserve down off the steps, to what the last
    /// lots of the slots it trimmed needed: the width to the lanes of one step, never those of
    /// the whole lot; the room to the power of two above the most values a lane held, so that
    /// counts that vary from step to step under it raise nothing; and the steps after it make,
    /// free and resize no buffer
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md`
    /// `010-reglages.md` A71).
    #[test]
    fn a_trim_brings_the_reserve_down_off_the_steps() {
        /// Fixed (test): the steps a slot of the test holds.
        const STEPS: usize = 4;
        let Ok(account) = t3dd_alloc::declare_account("test.frame.trim_down") else {
            panic!("an account");
        };
        let mut slots: Vec<crate::ring::FrameSlot> = (0..3)
            .map(|_| crate::ring::FrameSlot::new(t3dd_base::TrackId::MAIN, STEPS))
            .collect();
        let mut case = FrameBuffer::new(account, 0);
        let mut reserve = LaneReserve::default();
        for slot in &mut slots {
            slot_lot(slot, &mut case, &mut reserve, &[4_096; 2]);
        }
        assert_eq!(reserve.room(), 4_096);
        // The peak is over: lots of several steps of counts that vary, then the trim of the
        // free slots, as node S5 plays it.
        for slot in &mut slots {
            slot_lot(slot, &mut case, &mut reserve, &[90, 100, 95]);
        }
        let bytes = trim_as_node_s5(&mut slots, &mut reserve, &mut case, 1_000);
        assert!(
            bytes.freed > bytes.made,
            "the room of the peak given back: {bytes:?}"
        );
        assert_eq!(reserve.width, 1, "the lanes of one step, not of the lot");
        assert_eq!(reserve.room(), 128, "the power of two above the need");
        assert_eq!(reserve.spares(), STEPS - 1);
        let held = |account: MemoryAccount| {
            let stats = account.stats();
            (stats.blocks, stats.reserved_bytes)
        };
        let before = held(account);
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for slot in &mut slots {
                slot_lot(slot, &mut case, &mut reserve, &[97, 100, 93]);
                slot_lot(slot, &mut case, &mut reserve, &[99]);
            }
        });
        assert_eq!(counted, 0, "nothing made after the trim");
        assert_eq!(
            held(account),
            before,
            "nothing freed nor resized after the trim"
        );
    }

    /// What node S5 does to the placements of `slots` and to `reserve`, the trim keeping
    /// `keep_permille` thousandths: the needs of their last lots read, the marks brought down,
    /// the lanes, the spares and the case `case` brought to them. What was freed and made.
    fn trim_as_node_s5(
        slots: &mut [crate::ring::FrameSlot],
        reserve: &mut LaneReserve<TransformRecord>,
        case: &mut FrameBuffer<TransformRecord>,
        keep_permille: u32,
    ) -> TrimBytes {
        let mut kept = None;
        for slot in slots.iter_mut() {
            let (_, transforms, _) = slot.trim_measured(
                keep_permille,
                crate::publish::Reserved {
                    transforms: true,
                    sets: false,
                    channels: false,
                },
                &mut GoneLanes::default(),
            );
            kept = KeptLanes::join(kept, transforms);
        }
        let mut bytes = TrimBytes::default();
        reserve.begin_trim(kept, slots.len(), keep_permille);
        for slot in slots.iter_mut() {
            bytes.add(slot.publication_mut().transforms_mut().bring_to(reserve));
        }
        bytes.add(reserve.settle_spares());
        bytes.add(reserve.bring(case));
        bytes
    }

    /// The trim reads the need of the last lot that node 10 noted: a family a consumer took
    /// keeps it, a lot whose steps wrote no lane needed none and brings the marks down to
    /// nothing, and a lot that closed no step measures nothing.
    #[test]
    fn a_trim_measures_what_node_10_noted() {
        /// Fixed (test): the steps a slot of the test holds.
        const STEPS: usize = 4;
        let mut slot = crate::ring::FrameSlot::new(t3dd_base::TrackId::MAIN, STEPS);
        let mut case = FrameBuffer::new(lanes_account(), 0);
        let mut reserve = LaneReserve::default();
        slot_lot(&mut slot, &mut case, &mut reserve, &[100; 2]);
        // A consumer takes the family: the slot holds its empty lanes, the need stays noted.
        let mut given: Vec<FrameBuffer<TransformRecord>> = (0..2)
            .map(|_| FrameBuffer::new(lanes_account(), 0))
            .collect();
        slot.publication_mut()
            .transforms_mut()
            .take_family(&mut given);
        let (_, transforms, _) = slot.trim_measured(
            1_000,
            crate::publish::Reserved {
                transforms: true,
                sets: false,
                channels: false,
            },
            &mut GoneLanes::default(),
        );
        assert_eq!(
            transforms,
            Some(KeptLanes {
                width: 1,
                need: 100
            }),
            "the need of a family a consumer took"
        );
        // A lot whose steps closed without a lane of the family: it needed none.
        slot.restart(t3dd_base::TickIndex(0));
        assert!(slot.close_tick(crate::clock::SimClock::default()).is_ok());
        let (_, transforms, _) = slot.trim_measured(
            500,
            crate::publish::Reserved {
                transforms: true,
                sets: false,
                channels: false,
            },
            &mut GoneLanes::default(),
        );
        assert_eq!(transforms, Some(KeptLanes { width: 0, need: 0 }));
        reserve.lower_marks(KeptLanes { width: 0, need: 0 });
        assert_eq!(
            (reserve.width, reserve.room()),
            (0, 0),
            "the marks down to nothing"
        );
        // A lot whose step never closed: its room stands for its need, the share applied to it,
        // the width left as it is.
        slot.restart(t3dd_base::TickIndex(0));
        let lanes = slot.publication_mut().transforms_mut();
        lanes.settle(&mut reserve, STEPS);
        case.recycle();
        case.push(TransformRecord::default());
        lanes.exchange_reserved(&mut case, &mut reserve);
        let (_, transforms, _) = slot.trim_measured(
            250,
            crate::publish::Reserved {
                transforms: true,
                sets: false,
                channels: false,
            },
            &mut GoneLanes::default(),
        );
        assert!(
            transforms.is_some_and(|kept| kept.width == usize::MAX),
            "a lot that closed no step keeps the share of its room: {transforms:?}"
        );
    }

    /// The reserved lanes of a slot whose last lot needed `need` values in one lane, as node 10
    /// leaves them, in `slots`, and the reserve that marked them.
    fn reserved_slot(
        need: usize,
        case: &mut FrameBuffer<TransformRecord>,
    ) -> (crate::ring::FrameSlot, LaneReserve<TransformRecord>) {
        let mut slot = crate::ring::FrameSlot::new(t3dd_base::TrackId::MAIN, TRIM_STEPS);
        let mut reserve = LaneReserve::default();
        slot_lot(&mut slot, case, &mut reserve, &[need]);
        (slot, reserve)
    }

    /// The largest room a lane of the placements of `slot` holds.
    fn largest_lane(slot: &mut crate::ring::FrameSlot) -> usize {
        slot.publication_mut()
            .transforms_mut()
            .family
            .lanes
            .iter()
            .map(FrameBuffer::capacity)
            .max()
            .unwrap_or(0)
    }

    /// Fixed (test): the steps a slot of the tests of the trim holds.
    const TRIM_STEPS: usize = 4;

    /// `frame.pipeline.trim_keep_permille` between the whole and nothing keeps its promise on
    /// the lanes the reserve brings: each keeps the power of two above that part of its need and
    /// gives the rest back, without the slack of twice the room.
    #[test]
    fn a_trim_at_half_gives_half_the_need_back() {
        let mut case = FrameBuffer::new(lanes_account(), 0);
        let (slot, mut reserve) = reserved_slot(1_000, &mut case);
        assert_eq!(reserve.room(), 1_024);
        let mut slots = [slot];
        let bytes = trim_as_node_s5(&mut slots, &mut reserve, &mut case, 500);
        assert_eq!(reserve.room(), 512, "the power of two above half the need");
        assert_eq!(largest_lane(&mut slots[0]), 512, "the lane gave half back");
        assert!(bytes.freed > bytes.made, "{bytes:?}");
        assert!(case.capacity() <= 512);
    }

    /// A second trim at a lower share, its steps cleared by the first, gives back down to that
    /// share of what the first kept; at 0, everything, the reserve with it.
    #[test]
    fn a_second_trim_at_nothing_gives_everything_back() {
        let mut case = FrameBuffer::new(lanes_account(), 0);
        let (slot, mut reserve) = reserved_slot(1_000, &mut case);
        let mut slots = [slot];
        let _first = trim_as_node_s5(&mut slots, &mut reserve, &mut case, 1_000);
        assert!(largest_lane(&mut slots[0]) >= 1_000);
        let _second = trim_as_node_s5(&mut slots, &mut reserve, &mut case, 0);
        assert_eq!(largest_lane(&mut slots[0]), 0, "every lane given back");
        assert_eq!(reserve.room(), 0, "the reserve with it");
    }

    /// A slot whose last lot closed no step, on a family a step marked: its room stands for its
    /// need; at 0, everything goes back, the reserve with it.
    #[test]
    fn a_slot_without_a_step_gives_its_room_back() {
        let mut case = FrameBuffer::new(lanes_account(), 0);
        let (mut slot, mut reserve) = reserved_slot(1_000, &mut case);
        slot.restart(t3dd_base::TickIndex(0));
        let mut slots = [slot];
        let _trim = trim_as_node_s5(&mut slots, &mut reserve, &mut case, 0);
        assert_eq!(largest_lane(&mut slots[0]), 0, "every lane given back");
        assert_eq!(reserve.room(), 0, "the reserve with it");
    }

    /// `frame.pipeline.trim_keep_permille` at 0 keeps its promise: every lane of the slots
    /// trimmed, every spare and the case give their room back, none made again.
    #[test]
    fn a_trim_keeping_nothing_gives_every_lane_back() {
        /// Fixed (test): the steps a slot of the test holds.
        const STEPS: usize = 4;
        let mut slots: Vec<crate::ring::FrameSlot> = (0..2)
            .map(|_| crate::ring::FrameSlot::new(t3dd_base::TrackId::MAIN, STEPS))
            .collect();
        let mut case = FrameBuffer::new(lanes_account(), 0);
        let mut reserve = LaneReserve::default();
        for slot in &mut slots {
            slot_lot(slot, &mut case, &mut reserve, &[300, 280]);
        }
        let bytes = trim_as_node_s5(&mut slots, &mut reserve, &mut case, 0);
        assert_eq!(bytes.made, 0, "nothing made again: {bytes:?}");
        assert!(bytes.freed > 0);
        assert_eq!(reserve.room(), 0);
        assert_eq!(case.capacity(), 0);
        for slot in &mut slots {
            let lanes = &slot.publication_mut().transforms_mut().family.lanes;
            assert!(
                lanes.iter().all(|lane| lane.capacity() == 0),
                "every lane given back"
            );
        }
    }

    /// `count` slots no step ever wrote, and a reserve that follows their ring.
    fn fresh_ring(count: usize) -> (Vec<crate::ring::FrameSlot>, LaneReserve<TransformRecord>) {
        let slots = (0..count)
            .map(|_| crate::ring::FrameSlot::new(t3dd_base::TrackId::MAIN, TRIM_STEPS))
            .collect();
        let mut reserve = LaneReserve::default();
        reserve.follow_ring(count, None);
        (slots, reserve)
    }

    /// Once the marks rose in one slot, every other slot of the ring is written without an
    /// allocation, however late: one no step ever wrote, and one that was out with its older,
    /// smaller lanes while the marks rose; then the deepest backlog finds its spares whole.
    #[test]
    fn a_slot_away_while_the_marks_rose_allocates_nothing() {
        let mut case = FrameBuffer::new(lanes_account(), 0);
        let (mut slots, mut reserve) = fresh_ring(3);
        slot_lot(&mut slots[1], &mut case, &mut reserve, &[60; TRIM_STEPS]);
        for _ in 0..2 {
            slot_lot(&mut slots[0], &mut case, &mut reserve, &[1_000]);
        }
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for late in [1, 2, 0] {
                slot_lot(&mut slots[late], &mut case, &mut reserve, &[1_000]);
            }
            slot_lot(&mut slots[2], &mut case, &mut reserve, &[1_000; TRIM_STEPS]);
        });
        assert_eq!(counted, 0, "a slot that was away allocated in its step");
    }

    /// A slot added to the ring is made with the lanes of the others, off the steps: its first
    /// step allocates nothing. Added while a lot raised the marks, it is short of them, and the
    /// reserve makes its part at the very next step: the slot allocates nothing however late.
    #[test]
    fn a_slot_added_allocates_nothing_in_its_step() {
        let mut case = FrameBuffer::new(lanes_account(), 0);
        let (mut slots, mut reserve) = fresh_ring(2);
        for _ in 0..2 {
            slot_lot(&mut slots[0], &mut case, &mut reserve, &[1_000]);
        }
        let add = |slots: &mut Vec<crate::ring::FrameSlot>| {
            let born = slots[0].publication().transforms().born_as();
            let mut slot = crate::ring::FrameSlot::new(t3dd_base::TrackId::MAIN, TRIM_STEPS);
            slot.publication_mut().transforms_mut().make_as(born);
            slots.push(slot);
            born.map(|(shape, _)| shape)
        };
        let born = add(&mut slots);
        let counted = t3dd_base::test_support::allocations_of!(|| {
            reserve.follow_ring(3, born);
            slot_lot(&mut slots[2], &mut case, &mut reserve, &[1_000]);
        });
        assert_eq!(counted, 0, "the slot added allocated in its step");
        slot_lot(&mut slots[1], &mut case, &mut reserve, &[1_000]);
        // Two added as the lots before the rise left the others: more than the part left by the
        // slot that raises the marks.
        add(&mut slots);
        let born = add(&mut slots);
        slot_lot(&mut slots[0], &mut case, &mut reserve, &[4_000]);
        reserve.follow_ring(5, born);
        slot_lot(&mut slots[0], &mut case, &mut reserve, &[4_000]);
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for late in [4, 3, 2, 1] {
                slot_lot(&mut slots[late], &mut case, &mut reserve, &[4_000]);
            }
        });
        assert_eq!(counted, 0, "a slot allocated after a rise the ring grew in");
    }

    /// Room made past the need of a slot, at the marks of a peak it did not play, is never read
    /// as its need: after a peak in the other slot, the reserve comes down to what both played.
    #[test]
    fn room_made_ahead_is_never_a_need() {
        let mut case = FrameBuffer::new(lanes_account(), 0);
        let (mut slots, mut reserve) = fresh_ring(2);
        for slot in &mut slots {
            slot_lot(slot, &mut case, &mut reserve, &[200]);
        }
        let _trim = trim_as_node_s5(&mut slots, &mut reserve, &mut case, 500);
        slot_lot(&mut slots[0], &mut case, &mut reserve, &[4_000]);
        slot_lot(&mut slots[0], &mut case, &mut reserve, &[200]);
        let _trim = trim_as_node_s5(&mut slots, &mut reserve, &mut case, 250);
        assert_eq!(reserve.room(), 64, "a quarter of 200, rounded up");
        // Trimmed at the peak, then past it: the slot that did not play it stands at its need.
        slot_lot(&mut slots[0], &mut case, &mut reserve, &[4_000]);
        let _trim = trim_as_node_s5(&mut slots, &mut reserve, &mut case, 200);
        assert!(largest_lane(&mut slots[1]) >= 800);
        slot_lot(&mut slots[0], &mut case, &mut reserve, &[200]);
        let _trim = trim_as_node_s5(&mut slots, &mut reserve, &mut case, 100);
        assert_eq!(reserve.room(), 32, "a tenth of 200, rounded up");
    }

    /// A trim lent only slots that measure no need keeps the share asked of the marks all the
    /// same: the lanes and the reserve agree after it, so that a step within that share allocates
    /// nothing; at 0, every byte goes back, until a step asks again.
    #[test]
    fn a_trim_that_measures_nothing_keeps_the_share_asked() {
        let Ok(account) = t3dd_alloc::declare_account("test.frame.trim_unmeasured") else {
            panic!("an account");
        };
        let mut case = FrameBuffer::new(account, 0);
        let (mut slots, mut reserve) = fresh_ring(2);
        slot_lot(&mut slots[0], &mut case, &mut reserve, &[1_000]);
        let born = slots[0].publication().transforms().born_as();
        slots[1].publication_mut().transforms_mut().make_as(born);
        let (played, late) = slots.split_at_mut(1);
        let _trim = trim_as_node_s5(late, &mut reserve, &mut case, 500);
        assert_eq!(reserve.room(), 512, "the share asked of the need marked");
        let counted = t3dd_base::test_support::allocations_of!(|| {
            slot_lot(&mut late[0], &mut case, &mut reserve, &[500]);
            slot_lot(&mut played[0], &mut case, &mut reserve, &[500]);
        });
        assert_eq!(counted, 0, "a step allocated because of a trim");
        // Again after a step, though the slot lent was trimmed as low before: at 0, all.
        for _ in 0..2 {
            let _trim = trim_as_node_s5(&mut slots[..1], &mut reserve, &mut case, 0);
            let _trim = trim_as_node_s5(&mut slots[1..], &mut reserve, &mut case, 0);
            assert_eq!(reserve.room(), 0);
            reserve.gone.clear();
            assert_eq!(account.stats().reserved_bytes, 0, "everything given back");
            slot_lot(&mut slots[1], &mut case, &mut reserve, &[1_000]);
        }
    }

    /// At the whole share, a trim that measures nothing leaves the marks and the lanes made ahead:
    /// the first step after, as large as before, allocates nothing.
    #[test]
    fn a_whole_trim_that_measures_nothing_leaves_the_lanes_made_ahead() {
        let mut case = FrameBuffer::new(lanes_account(), 0);
        let (mut slots, mut reserve) = fresh_ring(2);
        slot_lot(&mut slots[0], &mut case, &mut reserve, &[1_000]);
        let _trim = trim_as_node_s5(&mut slots[1..], &mut reserve, &mut case, 1_000);
        assert_eq!(reserve.room(), 1_024, "the marks stay");
        let counted = t3dd_base::test_support::allocations_of!(|| {
            slot_lot(&mut slots[1], &mut case, &mut reserve, &[1_000]);
        });
        assert_eq!(counted, 0, "a step made a lane because of a trim");
    }

    /// The part of a slot out while a trim narrows the family comes down to the width kept: no
    /// spare stays for the lanes no step writes any more.
    #[test]
    fn the_part_of_a_slot_out_at_a_trim_has_the_width_kept() {
        /// Fixed (test): the lanes the step of the peak writes.
        const WIDE: usize = 8;
        let mut case = FrameBuffer::new(lanes_account(), 0);
        let (mut slots, mut reserve) = fresh_ring(2);
        slot_lot(&mut slots[0], &mut case, &mut reserve, &[100]);
        reserve.note_step(WIDE, 100, lanes_account());
        let _moved = reserve.fill(TRIM_STEPS - 1);
        slot_lot(&mut slots[0], &mut case, &mut reserve, &[100]);
        let _trim = trim_as_node_s5(&mut slots[..1], &mut reserve, &mut case, 1_000);
        assert_eq!(reserve.width, 1, "the width of the last lot");
        assert_eq!(
            reserve.spares(),
            TRIM_STEPS,
            "the steps of spares and one lane for the slot out"
        );
    }

    /// `settle` walks every lane past the width: one below the room behind one at the room the
    /// spares have no place for is freed all the same, never left to be raised in a step.
    #[test]
    fn settle_walks_every_lane_past_the_width() {
        let mut lanes = Lanes::default();
        let mut reserve = LaneReserve::default();
        reserve.note_step(1, 64, lanes_account());
        // A family of one lane of its own, then a small lane, then one at the room.
        let mut family: Vec<FrameBuffer<TransformRecord>> = [64, 1, 64]
            .into_iter()
            .map(|room| FrameBuffer::new(lanes_account(), room))
            .collect();
        lanes.take_family(&mut family);
        lanes.settle(&mut reserve, 4);
        assert!(
            lanes
                .family
                .lanes
                .iter()
                .all(|lane| lane.capacity() >= reserve.room()),
            "{:?}",
            lanes
                .family
                .lanes
                .iter()
                .map(FrameBuffer::capacity)
                .collect::<Vec<_>>()
        );
    }

    /// A spare a consumer took away for good (it left with the family that held it) is made
    /// again once, by the first slot that finds the spares short; from then on it goes round,
    /// and the next backlog as deep allocates nothing.
    #[test]
    fn a_spare_taken_away_is_made_again_once() {
        /// Fixed (test): the steps a slot of the test holds.
        const STEPS: usize = 4;
        let mut lanes = Lanes::default();
        let mut case = FrameBuffer::new(lanes_account(), 0);
        let mut reserve = LaneReserve::default();
        reserved_lot(&mut lanes, &mut case, &mut reserve, STEPS, &[64; 2]);
        reserved_lot(&mut lanes, &mut case, &mut reserve, STEPS, &[64; STEPS]);
        // The family that holds the backlog goes, with the spares it took.
        let mut gone = Vec::new();
        lanes.take_family(&mut gone);
        drop(gone);
        let grown = lanes.grown();
        reserved_lot(&mut lanes, &mut case, &mut reserve, STEPS, &[64; STEPS]);
        assert!(lanes.grown() > grown, "the lanes taken away are made again");
        reserved_lot(&mut lanes, &mut case, &mut reserve, STEPS, &[64]);
        let counted = t3dd_base::test_support::allocations_of!(|| {
            reserved_lot(&mut lanes, &mut case, &mut reserve, STEPS, &[64; STEPS]);
        });
        assert_eq!(counted, 0, "they go round from then on");
    }

    /// A lane a consumer left below the room, met while the slot goes on, takes a spare before
    /// the exchange: the case never gets back a buffer smaller than the room.
    #[test]
    fn a_lane_below_the_room_is_raised_before_the_exchange() {
        /// Fixed (test): the steps a slot of the test holds.
        const STEPS: usize = 4;
        let mut lanes = Lanes::default();
        let mut case = FrameBuffer::new(lanes_account(), 0);
        let mut reserve = LaneReserve::default();
        reserved_lot(&mut lanes, &mut case, &mut reserve, STEPS, &[300; 2]);
        // A step of the slot under way, then a family of small lanes given by a consumer.
        reserved_lot(&mut lanes, &mut case, &mut reserve, STEPS, &[300]);
        let mut small: Vec<_> = (0..3)
            .map(|_| FrameBuffer::new(lanes_account(), 1))
            .collect();
        lanes.take_family(&mut small);
        case.recycle();
        case.push(TransformRecord::default());
        lanes.exchange_reserved(&mut case, &mut reserve);
        assert!(case.capacity() >= reserve.room(), "{}", case.capacity());
    }

    /// A family given a shape keeps every lane, at the room: none dropped (a lane past those it
    /// keeps goes round with the family, never missed by a reserve), those below raised, those
    /// past twice the room given back down to it; and room for every lane a slot holds.
    #[test]
    fn a_family_given_a_shape_has_every_lane_at_the_room() {
        let shape = FamilyShape {
            lanes: 8,
            kept: 2,
            room: 64,
            spare: 0,
        };
        let mut family: Vec<FrameBuffer<TransformRecord>> = [1_024, 8, 512]
            .into_iter()
            .map(|room| FrameBuffer::new(lanes_account(), room))
            .collect();
        shape.give_to(&mut family, lanes_account(), &mut Vec::new());
        assert_eq!(
            family.len(),
            3,
            "no lane dropped: each goes round at the room"
        );
        assert!(family.capacity() >= 8);
        assert!(
            family
                .iter()
                .all(|lane| (64..=64 * ROOM_SLACK).contains(&lane.capacity())),
            "{:?}",
            family.iter().map(FrameBuffer::capacity).collect::<Vec<_>>()
        );
        assert!(shape.held_by(&family, family.capacity()));
    }

    /// Without a spare, the lane made past the highest mark takes the room of the case or of
    /// the reserve, the larger, at once.
    #[test]
    fn a_lane_made_without_a_spare_has_the_room() {
        let mut lanes = Lanes::default();
        let mut reserve = LaneReserve::default();
        reserve.note_step(1, 300, lanes_account());
        let mut case = FrameBuffer::new(lanes_account(), 1);
        case.push(TransformRecord::default());
        lanes.exchange_reserved(&mut case, &mut reserve);
        assert!(case.capacity() >= reserve.room());
    }

    #[test]
    fn a_share_kept_never_falls_under_what_it_asks() {
        let of_need = |keep_permille| TrimShare::OfNeed { keep_permille };
        assert_eq!(of_need(1_000).kept(16, 4_096), 16);
        assert_eq!(of_need(0).kept(16, 4_096), 0);
        assert_eq!(of_need(500).kept(3, 4_096), 2);
        assert_eq!(of_need(1).kept(1, 4_096), 1);
        assert_eq!(of_need(1_000).kept(usize::MAX, 0), usize::MAX);
        // After a trim at 800 thousandths, one at 400 keeps half the room kept.
        let of_room = TrimShare::OfRoom {
            keep_permille: 400,
            kept_permille: 800,
        };
        assert_eq!(of_room.kept(0, 64), 32);
        assert_eq!(of_room.kept(0, 3), 2);
    }
}

//! The typed channels of publication (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.9): what a module
//! publishes beside the transforms (the lights of the render, the bones of the module of the
//! skeletons), one lane per channel in each slot, filled by the steps of the slot, read by the
//! output step by step, with the same index by step as the records. A channel is declared
//! once, by the registry of the channels (`ChannelRegistry`, amendment 55 point 13): a typed
//! handle, a rank among the channels; neither a name looked up nor a conversion on the way.

use core::any::Any;
use core::marker::PhantomData;

use t3dd_alloc::{FrameBuffer, MemoryAccount};

use super::channel_reserve::ChannelReserves;
use super::join_room::{ChannelRoom, ChannelRoomOf, RoomPool, fit_from, give_room_back};
use super::lanes::{GoneLanes, KeptLanes, LaneFamily, Marks, TrimShare};

/// A channel of publication carrying values of `T`: its rank among the channels declared.
pub struct PublishChannel<T: Copy + Send + 'static> {
    rank: u16,
    account: MemoryAccount,
    _values: PhantomData<fn() -> T>,
}

impl<T: Copy + Send + 'static> Clone for PublishChannel<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: Copy + Send + 'static> Copy for PublishChannel<T> {}

impl<T: Copy + Send + 'static> core::fmt::Debug for PublishChannel<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PublishChannel")
            .field("rank", &self.rank)
            .finish_non_exhaustive()
    }
}

impl<T: Copy + Send + 'static> PublishChannel<T> {
    /// The channel of `rank`, its lanes counted under `account`: made by the registry alone
    /// (`ChannelRegistry::declare`).
    #[inline]
    pub(crate) const fn of_rank(rank: u16, account: MemoryAccount) -> Self {
        Self {
            rank,
            account,
            _values: PhantomData,
        }
    }

    /// Its rank among the channels declared: what a consumer says it wants
    /// (`ConsumerWants::channels`).
    #[inline]
    pub const fn rank(self) -> ChannelRank {
        ChannelRank(self.rank)
    }

    /// The account its lanes are counted under.
    #[inline]
    pub(crate) const fn account(self) -> MemoryAccount {
        self.account
    }
}

/// The rank of a channel among the channels declared (`PublishChannel::rank`): what a consumer
/// names the channels it wants by.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct ChannelRank(u16);

impl ChannelRank {
    /// The rank `raw`.
    #[inline]
    pub(crate) const fn of(raw: u16) -> Self {
        Self(raw)
    }

    /// The rank as a number.
    #[inline]
    pub const fn raw(self) -> u16 {
        self.0
    }
}

/// The lanes a channel published in a step, or in a slot (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 57 point 8 (b)):
/// its head lanes first — the head of the step and the removals of each writer, in the order of
/// their ranks —, then the lanes of its blocks, in the order of the blocks. Neither holds a value
/// copied: each lane is the buffer a writer filled.
pub struct StepLanes<'f, T> {
    /// The head lanes: the head of the step and the removals of each writer.
    pub head: &'f [FrameBuffer<T>],
    /// The lanes of the blocks, in the order of the blocks.
    pub blocks: &'f [FrameBuffer<T>],
}

impl<'f, T> StepLanes<'f, T> {
    /// Every lane, the head lanes first, then the lanes of the blocks, in their order.
    #[inline]
    pub fn lanes(self) -> impl Iterator<Item = &'f FrameBuffer<T>> + 'f {
        self.head.iter().chain(self.blocks)
    }

    /// Every value, the head lanes first, then the lanes of the blocks, in their order: read where
    /// the writers wrote them.
    #[inline]
    pub fn values(self) -> impl Iterator<Item = &'f T> + 'f {
        self.lanes().flat_map(|lane| lane.iter())
    }
}

impl<T> Clone for StepLanes<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for StepLanes<'_, T> {}

impl<T> Default for StepLanes<'_, T> {
    fn default() -> Self {
        Self {
            head: &[],
            blocks: &[],
        }
    }
}

impl<T> core::fmt::Debug for StepLanes<'_, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("StepLanes")
            .field("head", &self.head.len())
            .field("blocks", &self.blocks.len())
            .finish()
    }
}

/// The two families of lanes of one channel in a slot (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 57 point 7): the
/// head lanes, where the head case of each writer goes, and the lanes of the blocks, where its
/// block cases go; a buffer reserved for the removals of a step never goes to a block.
pub(crate) struct ChannelFamilies<T> {
    /// The head lanes.
    pub(crate) head: LaneFamily<T>,
    /// The lanes of the blocks.
    pub(crate) blocks: LaneFamily<T>,
    /// The account a lane opened by hand is counted under (`SlotChannels::lane_mut`).
    account: MemoryAccount,
    /// What the trim under way keeps of the need of each family (`ChannelLane::measure`), until
    /// the reserve of the channel reads it.
    measured: (Option<KeptLanes>, Option<KeptLanes>),
}

impl<T> ChannelFamilies<T> {
    /// Empty families, a lane opened by hand counted under `account`.
    fn empty(account: MemoryAccount) -> Self {
        Self {
            head: LaneFamily::default(),
            blocks: LaneFamily::default(),
            account,
            measured: (None, None),
        }
    }

    /// What the trim under way keeps of the need of each family, read once.
    pub(crate) fn take_measured(&mut self) -> (Option<KeptLanes>, Option<KeptLanes>) {
        core::mem::take(&mut self.measured)
    }
}

/// Steps in a row of a slot that a key had while the slot held no lane of the channels it takes,
/// from and to by their rank: the mark of a key that takes channels alone, which has no lane to be
/// noted with (`SlotChannels::mark_alone`; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A55.5 (a), issue #83).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct HadAlone {
    key: u32,
    from: usize,
    to: usize,
}

/// Where the lanes of a step end in the two families of a channel, in lanes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct LaneEnds {
    head: u32,
    blocks: u32,
}

/// One step of a channel in a slot, in the index of its lanes: where its lanes end, and the
/// consumer key that had the step of the channel, taken or lent, 0 for none. A mark per step, so
/// that a joined slot says exactly which of its steps a key had (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A38.14 (c), issue #61).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ChannelStep {
    ends: LaneEnds,
    had_by: u32,
}

impl ChannelStep {
    /// A step whose lanes end at `ends`, no key had yet.
    #[inline]
    const fn ending(ends: LaneEnds) -> Self {
        Self { ends, had_by: 0 }
    }
}

/// The two families of one channel in a slot, their type erased; its channel finds its type again
/// by seeing it as `Any`.
trait ChannelLane: Any + Send {
    /// Where the lanes in use end, in each family.
    fn ends(&self) -> LaneEnds;
    /// Whether a lane in use from `before` to `ends` holds a value: a step that opened a lane and
    /// wrote nothing in it changed nothing.
    fn holds_values_between(&self, before: LaneEnds, ends: LaneEnds) -> bool;
    /// Adds the lanes in use of `newer`, families of the same type, after its own
    /// (`LaneFamily::append`), into the vectors of `room`, a `ChannelRoom` of the same type,
    /// when theirs are short.
    fn append(&mut self, newer: &mut dyn ChannelLane, room: Option<&mut dyn Any>);
    /// Whether a family holds room past its shape (`LaneFamily::room_past_shape`).
    fn room_past_shape(&self) -> bool;
    /// Gives back to `room`, a `ChannelRoom` of the same type, the room of each family past its
    /// shape (`LaneFamily::give_room_back`); with `make`, at the trim only, `room` made when none.
    /// Whether its own lanes hold room back.
    fn give_room_back(&mut self, room: &mut Option<Box<dyn ChannelRoomOf>>, make: bool) -> bool;
    /// Empty families of the same type and account.
    fn empty_like(&self) -> Box<dyn ChannelLane>;
    /// Starts both families again, their lanes kept with their capacity.
    fn recycle(&mut self);
    /// Empties every lane and gives back its capacity above what `share` keeps of it, but for the
    /// families a reserve brings when `reserved`; returns the bytes given back, the buffers given up
    /// left in `gone`. Off the frame.
    fn release_capacity_keeping(
        &mut self,
        share: TrimShare,
        reserved: bool,
        gone: &mut GoneLanes,
    ) -> usize;
    /// Reads what `share` keeps of the need of the last lot of each family a reserve brings, for
    /// the trim of that reserve. Off the frame.
    fn measure(&mut self, share: TrimShare);
    /// `release_capacity_keeping` of every family, for a slot whose lot is not measured: what the
    /// room of the families a reserve brings kept is read for the trim of that reserve.
    fn release_measured_by_room(&mut self, share: TrimShare, gone: &mut GoneLanes) -> usize;
    /// Takes the place in a slot of `before`, the lanes a consumer took (`LaneFamily::stand_for`).
    fn stand_for(&mut self, before: &dyn ChannelLane);
    /// The bytes its room holds.
    fn bytes(&self) -> usize;
}

impl<T: Send + 'static> ChannelLane for ChannelFamilies<T> {
    fn ends(&self) -> LaneEnds {
        LaneEnds {
            head: self.head.used(),
            blocks: self.blocks.used(),
        }
    }

    fn holds_values_between(&self, before: LaneEnds, ends: LaneEnds) -> bool {
        let held = |lanes: &[FrameBuffer<T>]| lanes.iter().any(|lane| !lane.is_empty());
        held(self.head.segment(before.head..ends.head))
            || held(self.blocks.segment(before.blocks..ends.blocks))
    }

    fn append(&mut self, newer: &mut dyn ChannelLane, room: Option<&mut dyn Any>) {
        let newer: &mut dyn Any = newer;
        let Some(newer) = newer.downcast_mut::<Self>() else {
            return;
        };
        let mut none = ChannelRoom::default();
        let room = room
            .and_then(|room| room.downcast_mut::<ChannelRoom<T>>())
            .unwrap_or(&mut none);
        self.head.append(&mut newer.head, &mut room.head);
        self.blocks.append(&mut newer.blocks, &mut room.blocks);
    }

    fn room_past_shape(&self) -> bool {
        self.head.room_past_shape() || self.blocks.room_past_shape()
    }

    fn give_room_back(&mut self, room: &mut Option<Box<dyn ChannelRoomOf>>, make: bool) -> bool {
        if make && room.is_none() && self.room_past_shape() {
            *room = Some(Box::new(ChannelRoom::<T>::default()));
        }
        let room = room
            .as_mut()
            .and_then(|room| room.as_any_mut().downcast_mut::<ChannelRoom<T>>());
        room.is_some_and(|room| {
            let head = self.head.give_room_back(&mut room.head, make);
            self.blocks.give_room_back(&mut room.blocks, make) || head
        })
    }

    fn empty_like(&self) -> Box<dyn ChannelLane> {
        Box::new(Self::empty(self.account))
    }

    fn recycle(&mut self) {
        self.head.restart();
        self.blocks.restart();
    }

    fn release_capacity_keeping(
        &mut self,
        share: TrimShare,
        reserved: bool,
        gone: &mut GoneLanes,
    ) -> usize {
        let mut given = 0;
        for family in [&mut self.head, &mut self.blocks] {
            if !(reserved && family.reserved()) {
                given += family.release_capacity_keeping(share, gone);
            }
        }
        given
    }

    fn measure(&mut self, share: TrimShare) {
        let needed = |family: &mut LaneFamily<T>| {
            family
                .reserved()
                .then(|| family.needed(family.lot_width(), share))
        };
        self.measured = (needed(&mut self.head), needed(&mut self.blocks));
    }

    fn release_measured_by_room(&mut self, share: TrimShare, gone: &mut GoneLanes) -> usize {
        let mut given = 0;
        let mut kept = |family: &mut LaneFamily<T>| {
            let had = family.has_lanes();
            given += family.release_capacity_keeping(share, gone);
            family.kept_room(had, share).filter(|_| family.reserved())
        };
        self.measured = (kept(&mut self.head), kept(&mut self.blocks));
        given
    }

    fn stand_for(&mut self, before: &dyn ChannelLane) {
        let before: &dyn Any = before;
        if let Some(before) = before.downcast_ref::<Self>() {
            self.head.stand_for(&before.head);
            self.blocks.stand_for(&before.blocks);
        }
    }

    fn bytes(&self) -> usize {
        self.head.bytes().saturating_add(self.blocks.bytes())
    }
}

/// The lanes of one channel in a slot and the index of its steps in them (`ChannelStep`: the end of
/// each step's lanes and the key that had it), closed with the slot's index of its steps; and, in a
/// slot, the consumer key that took it, 0 for none (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 55 point 5). Exchanged
/// whole against an empty one of the same type by a consumer that takes it
/// (`SlotChannels::take_lane`).
pub(crate) struct KeptLane {
    values: Box<dyn ChannelLane>,
    index: Vec<ChannelStep>,
    taken_by: u32,
    /// The consumer key the slot was lent to, its reserve short, 0 for none: a mark of its own,
    /// which the trim never reads, the lane staying the slot's own (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 56).
    lent_to: u32,
}

impl KeptLane {
    /// The empty families of a channel of values `T`, a lane opened by hand counted under
    /// `account`, the index reserved for `steps` steps. Off the image.
    pub(crate) fn empty<T: Copy + Send + 'static>(account: MemoryAccount, steps: usize) -> Self {
        Self {
            values: Box::new(ChannelFamilies::<T>::empty(account)),
            index: Vec::with_capacity(steps),
            taken_by: 0,
            lent_to: 0,
        }
    }

    /// Its marks.
    #[inline]
    fn marks(&self) -> Marks {
        Marks {
            taken_by: self.taken_by,
            lent_to: self.lent_to,
        }
    }

    /// Takes `marks` as its own.
    #[inline]
    fn mark(&mut self, marks: Marks) {
        self.taken_by = marks.taken_by;
        self.lent_to = marks.lent_to;
    }

    /// Whether the key `key` had the step of rank `step`, taken or lent.
    #[inline]
    fn had_at(&self, step: usize, key: u32) -> bool {
        key != 0 && self.index.get(step).is_some_and(|at| at.had_by == key)
    }

    /// Marks every step it holds had by `key`.
    #[inline]
    fn mark_steps(&mut self, key: u32) {
        for step in &mut self.index {
            step.had_by = key;
        }
    }

    /// Whether its index has room for `steps` steps.
    #[inline]
    pub(crate) fn holds_steps(&self, steps: usize) -> bool {
        self.index.capacity() >= steps
    }

    /// Room for `steps` steps in its index. Off the image.
    pub(crate) fn reserve_steps(&mut self, steps: usize) {
        self.index.reserve(steps.saturating_sub(self.index.len()));
    }

    /// Its families, when they hold values of `T`.
    #[inline]
    pub(crate) fn families<T: Copy + Send + 'static>(&self) -> Option<&ChannelFamilies<T>> {
        let values: &dyn Any = &*self.values;
        values.downcast_ref::<ChannelFamilies<T>>()
    }

    /// The same, to write.
    #[inline]
    pub(crate) fn families_mut<T: Copy + Send + 'static>(
        &mut self,
    ) -> Option<&mut ChannelFamilies<T>> {
        let values: &mut dyn Any = &mut *self.values;
        values.downcast_mut::<ChannelFamilies<T>>()
    }

    /// Every lane in use, every step together.
    fn all<T: Copy + Send + 'static>(&self) -> StepLanes<'_, T> {
        self.families::<T>()
            .map_or_else(StepLanes::default, |families| StepLanes {
                head: families.head.in_use(),
                blocks: families.blocks.in_use(),
            })
    }

    /// The lanes of `T` of the step of rank `step` among the steps of its slot; none past them,
    /// or for another type.
    pub(crate) fn of_step<T: Copy + Send + 'static>(&self, step: usize) -> StepLanes<'_, T> {
        let Some(families) = self.families::<T>() else {
            return StepLanes::default();
        };
        let (start, end) = self.ends_of(step);
        StepLanes {
            head: families.head.segment(start.head..end.head),
            blocks: families.blocks.segment(start.blocks..end.blocks),
        }
    }

    /// Where the lanes of the step of rank `step` start, and where they end.
    fn ends_of(&self, step: usize) -> (LaneEnds, LaneEnds) {
        let end_at = |at: usize| self.index.get(at).map(|step| step.ends).unwrap_or_default();
        (
            step.checked_sub(1).map(end_at).unwrap_or_default(),
            end_at(step),
        )
    }

    /// Whether it holds no value and no consumer took it nor had it lent: a part the reserve put
    /// in place before a join (`SlotChannels::place_part`), or lanes no step wrote. At a join, such
    /// lanes of the newer slot count as none (`SlotChannels::join_marks`).
    #[inline]
    fn holds_nothing(&self) -> bool {
        !self.marks().marked() && self.values.ends() == LaneEnds::default()
    }

    /// Starts its families again, their lanes kept with their capacity, and forgets who took it.
    #[inline]
    pub(crate) fn recycle(&mut self) {
        self.values.recycle();
        self.index.clear();
        self.mark(Marks::default());
    }

    /// The bytes its lanes and its index hold.
    pub(crate) fn bytes(&self) -> usize {
        self.values.bytes().saturating_add(
            self.index
                .capacity()
                .saturating_mul(size_of::<ChannelStep>()),
        )
    }
}

/// The lanes of the channels of a slot, by the rank of their channel; the families of a channel
/// are made the first time it writes into the slot, then kept with their lanes. The lanes of each
/// step are read apart (`of_step`), even when a slot holds several steps.
pub struct SlotChannels {
    lanes: Vec<Option<KeptLane>>,
    /// The steps the lots of its track write in the slot at most: what the index of each channel
    /// is reserved for.
    steps: usize,
    /// The steps the slot holds at most now (`reserve_steps`).
    room: usize,
    /// The steps closed in the slot.
    closed: usize,
    /// The steps the keys that take channels alone had while the slot held no lane of them: a run
    /// per step and per key at most.
    alone: Vec<HadAlone>,
    /// The most such keys an image that took the slot fed (`ready_marks`): what the room of
    /// `alone` is counted by.
    alone_keys: usize,
    /// Whether a consumer left the lanes of a channel with room past those of the slot, to give
    /// back once the slot is free (`give_room_back`).
    roomy: bool,
}

impl core::fmt::Debug for SlotChannels {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SlotChannels")
            .field("lanes", &self.lanes.len())
            .field("closed", &self.closed)
            .finish()
    }
}

impl SlotChannels {
    /// The channels of a slot of `steps` steps; no lane yet.
    pub fn new(steps: usize) -> Self {
        Self {
            lanes: Vec::new(),
            steps,
            room: steps,
            closed: 0,
            alone: Vec::new(),
            alone_keys: 0,
            roomy: false,
        }
    }

    /// The families of `channel` in this slot, made the first time, their index reserved for the
    /// steps the slot holds now (`room`): one allocation per slot and channel, off the steady
    /// state.
    fn kept_mut<T: Copy + Send + 'static>(
        &mut self,
        channel: PublishChannel<T>,
    ) -> Option<&mut KeptLane> {
        let (room, closed) = (self.room, self.closed);
        let kept = self.place_mut(channel.rank)?.get_or_insert_with(|| {
            // Families made after some steps closed: they wrote nothing in them.
            let mut lane = KeptLane::empty::<T>(channel.account, room);
            lane.index.resize(closed, ChannelStep::default());
            lane
        });
        Some(kept)
    }

    /// The lane of the blocks of `channel` written by hand in the step under way: opened the first
    /// time in a step, the next lane of the family emptied, or made past its highest mark; `None`
    /// for a channel of another type. A lane of its own: a step may write the same channel by hand
    /// and by its writers (`ChannelOut`), whose blocks keep their order and their lanes.
    pub fn lane_mut<T: Copy + Send + 'static>(
        &mut self,
        channel: PublishChannel<T>,
    ) -> Option<&mut FrameBuffer<T>> {
        let kept = self.kept_mut(channel)?;
        let start = kept
            .index
            .last()
            .map_or(0, |step| step.ends.blocks as usize);
        let families = kept.families_mut::<T>()?;
        let account = families.account;
        families.blocks.lane_of_step(start, account)
    }

    /// The two families of `channel` in this slot, for node 10 to exchange the cases of its
    /// writers against their next lanes (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 57 point 7), settled with
    /// `reserves`: those kept ready for the slot the first time the channel writes into it, its
    /// list of channels long enough already (`ChannelsReserve::ready_table`); `None` for a channel
    /// of another type. Their index holds the steps the slot holds now (`room`): in a slot that
    /// holds more steps than its lots write, for a late view, the part was made ready to it before
    /// the lot left (`ChannelsReserve::make_ready`).
    #[inline]
    pub(crate) fn lanes_mut<T: Copy + Send + 'static>(
        &mut self,
        channel: PublishChannel<T>,
        reserves: &mut ChannelReserves<T>,
    ) -> Option<&mut ChannelFamilies<T>> {
        let (steps, room, closed) = (self.steps, self.room, self.closed);
        let kept = self.place_mut(channel.rank)?.get_or_insert_with(|| {
            // Families taken after some steps closed: they wrote nothing in them.
            let mut lane = reserves.take_part(steps);
            lane.reserve_steps(room);
            lane.index.resize(closed, ChannelStep::default());
            lane
        });
        let families = kept.families_mut::<T>()?;
        families.head.settle(&mut reserves.head, steps);
        families.blocks.settle(&mut reserves.blocks, steps);
        Some(families)
    }

    /// The place of the channel of `rank` in the list, which grows to it when it is short.
    #[inline]
    fn place_mut(&mut self, rank: u16) -> Option<&mut Option<KeptLane>> {
        let rank = usize::from(rank);
        if self.lanes.len() <= rank {
            self.lanes.resize_with(rank + 1, || None);
        }
        self.lanes.get_mut(rank)
    }

    /// The lanes of the channel of `rank`, when they were made, to write.
    #[inline]
    pub(crate) fn kept_at_mut(&mut self, rank: usize) -> Option<&mut KeptLane> {
        self.lanes.get_mut(rank)?.as_mut()
    }

    /// The channels its list has room for.
    #[inline]
    pub(crate) fn ranks_room(&self) -> usize {
        self.lanes.capacity()
    }

    /// Moves its list into `table`, empty, which has room for more channels.
    pub(crate) fn take_table(&mut self, mut table: Vec<Option<KeptLane>>) {
        table.append(&mut self.lanes);
        self.lanes = table;
    }

    /// Everything `channel` published in this slot, every step together; empty when it wrote
    /// nothing.
    pub fn lane<T: Copy + Send + 'static>(&self, channel: PublishChannel<T>) -> StepLanes<'_, T> {
        self.kept(channel.rank)
            .map_or_else(StepLanes::default, KeptLane::all::<T>)
    }

    /// What `channel` published at the step of rank `step` among the steps of the slot
    /// (`PublishedStep::rank`); empty past them, or when it wrote nothing then.
    pub fn of_step<T: Copy + Send + 'static>(
        &self,
        channel: PublishChannel<T>,
        step: usize,
    ) -> StepLanes<'_, T> {
        self.kept(channel.rank)
            .map_or_else(StepLanes::default, |kept| kept.of_step::<T>(step))
    }

    /// The lanes of the channel of `rank`, when they were made.
    #[inline]
    pub(crate) fn kept(&self, rank: u16) -> Option<&KeptLane> {
        self.lanes.get(usize::from(rank))?.as_ref()
    }

    /// Whether the key `key` had the step of rank `step` of the channel of `rank`, taken or lent:
    /// its mark in the index of the channel. False for a channel the slot holds no lane of.
    #[inline]
    pub(crate) fn had_at(&self, rank: u16, step: usize, key: u32) -> bool {
        self.kept(rank).is_some_and(|kept| kept.had_at(step, key))
    }

    /// Room to mark `steps` steps of the slot had by each of `keys` keys that take channels alone
    /// (`mark_alone`), or of as many as were ever asked when there were more. Off the image: before
    /// it leaves with the slot, and at the launch of a lot whose steps may be joined to it. One
    /// product and one comparison once the room is there.
    #[inline]
    pub(crate) fn ready_marks(&mut self, keys: usize, steps: usize) {
        self.alone_keys = self.alone_keys.max(keys);
        let room = self.alone_keys.saturating_mul(steps);
        // At least a run per key more: those of other stages, or of keys gone, may be there.
        self.alone
            .reserve(room.saturating_sub(self.alone.len()).max(keys));
    }

    /// Marks every step closed had by `key`, which takes channels alone, the slot holding no lane
    /// of them: nothing else in the slot says it. One run, within the room `ready_marks` made.
    #[inline]
    pub(crate) fn mark_alone(&mut self, key: u32) {
        self.alone.retain(|run| run.key != key);
        self.alone.push(HadAlone {
            key,
            from: 0,
            to: self.closed,
        });
    }

    /// Whether the key `key` had the step of rank `step` while the slot held no lane of the
    /// channels it takes (`mark_alone`).
    #[inline]
    pub(crate) fn had_alone(&self, step: usize, key: u32) -> bool {
        self.alone
            .iter()
            .any(|run| run.key == key && (run.from..run.to).contains(&step))
    }

    /// Adds the marks `mark_alone` left in `newer`, whose steps come after the `held` of this one,
    /// each with its steps: a run that goes on from one of the same key makes one with it. The
    /// larger room stays here, where the joins to come need it: `newer` starts again.
    fn join_alone(&mut self, newer: &mut Self, held: usize) {
        self.alone_keys = self.alone_keys.max(newer.alone_keys);
        if self.alone.is_empty() && self.alone.capacity() < newer.alone.capacity() {
            core::mem::swap(&mut self.alone, &mut newer.alone);
            for run in &mut self.alone {
                run.from += held;
                run.to += held;
            }
            return;
        }
        for run in newer.alone.drain(..) {
            let (from, to) = (run.from + held, run.to + held);
            let before = self
                .alone
                .iter_mut()
                .find(|before| before.key == run.key && before.to == from);
            match before {
                Some(before) => before.to = to,
                None => self.alone.push(HadAlone { from, to, ..run }),
            }
        }
    }

    /// Notes the lanes of the channel of `rank` were lent to `key`, nothing exchanged: a slot
    /// lent to a consumer whose reserve was short. A mark apart from the taking, which the trim
    /// never reads: the lanes stay the slot's, their need measured. A channel the slot holds no
    /// lane of is left.
    #[inline]
    pub(crate) fn mark_lent(&mut self, rank: u16, key: u32) {
        if let Some(kept) = self
            .lanes
            .get_mut(usize::from(rank))
            .and_then(Option::as_mut)
        {
            kept.lent_to = key;
            kept.mark_steps(key);
        }
    }

    /// Exchanges the lanes of the channel of `rank`, its two families and the ends of its steps,
    /// against `empty`, the families of the same type emptied, which the slot keeps for its next
    /// lot of steps, its index saying the steps closed already wrote nothing in them: the lanes
    /// taken come back in `empty`, and the slot notes `key` took them. Whether the slot held lanes
    /// of it: a channel it holds none of is not taken, `empty` left as it was. Three words moved
    /// per vector, no value copied; no allocation while `empty` has room for the index of the slot.
    #[inline]
    pub(crate) fn take_lane(&mut self, rank: u16, empty: &mut KeptLane, key: u32) -> bool {
        let closed = self.closed;
        let Some(kept) = self
            .lanes
            .get_mut(usize::from(rank))
            .and_then(Option::as_mut)
        else {
            return false;
        };
        core::mem::swap(kept, empty);
        kept.values.stand_for(&*empty.values);
        // A package may bring the vectors of a join: the slot gives them back once free.
        self.roomy |= kept.index.capacity() > self.steps || kept.values.room_past_shape();
        // The steps already closed wrote nothing in the lanes the slot keeps; the key had them.
        kept.index.clear();
        kept.index.resize(
            closed,
            ChannelStep {
                ends: LaneEnds::default(),
                had_by: key,
            },
        );
        kept.taken_by = key;
        empty.mark(Marks::default());
        true
    }

    /// Closes the step under way: the end of its lanes in the two families of each channel, and
    /// whether the step wrote a value in any of them (a lane past the ends of the step before that
    /// holds one; the lanes are walked only for a channel whose ends moved, and only until a
    /// value is found). Within the steps the slot holds, which its index never passes: no
    /// allocation.
    #[inline]
    pub(crate) fn close_step(&mut self) -> bool {
        if self.closed >= self.room {
            return false;
        }
        self.closed += 1;
        let mut wrote = false;
        for kept in self.lanes.iter_mut().flatten() {
            let ends = kept.values.ends();
            let before = kept.index.last().map(|step| step.ends).unwrap_or_default();
            wrote = wrote || (ends != before && kept.values.holds_values_between(before, ends));
            kept.index.push(ChannelStep::ending(ends));
        }
        wrote
    }

    /// Puts `part`, the empty families of the channel of `rank` the reserve kept for a slot, in
    /// place, its index saying the steps closed wrote nothing in them and holding the room of the
    /// slot: off the steps, before a late view joins to it steps that wrote the channel
    /// (`ChannelsReserve::hold_join_room`), so that the join makes no families. A channel it holds
    /// already is left.
    pub(crate) fn place_part(&mut self, rank: u16, part: impl FnOnce(usize) -> KeptLane) {
        let (steps, room, closed) = (self.steps, self.room, self.closed);
        if let Some(place) = self.place_mut(rank)
            && place.is_none()
        {
            let mut lane = part(steps);
            lane.reserve_steps(room);
            lane.index.resize(closed, ChannelStep::default());
            *place = Some(lane);
        }
    }

    /// Whether a consumer left the lanes of a channel with room past those of the slot.
    #[inline]
    pub(crate) fn roomy(&self) -> bool {
        self.roomy
    }

    /// The steps closed in it.
    #[inline]
    pub(crate) fn closed(&self) -> usize {
        self.closed
    }

    /// The steps it holds at most now: those its lots write, or more while it holds the steps of
    /// a late view (`reserve_steps`).
    #[inline]
    pub(crate) fn room(&self) -> usize {
        self.room
    }

    /// Room for `steps` steps in the index of each channel: off the steps.
    pub(crate) fn reserve_steps(&mut self, steps: usize) {
        self.room = self.room.max(steps);
        for kept in self.lanes.iter_mut().flatten() {
            kept.reserve_steps(steps);
        }
    }

    /// Whether the step of rank `step` wrote a value in any channel.
    pub(crate) fn wrote_at(&self, step: usize) -> bool {
        self.lanes.iter().flatten().any(|kept| {
            let (start, end) = kept.ends_of(step);
            start != end && kept.values.holds_values_between(start, end)
        })
    }

    /// Takes the step of rank `step`, which wrote no value (`wrote_at`), out of the index of every
    /// channel, its marks with it.
    pub(crate) fn forget_step(&mut self, step: usize) {
        for kept in self.lanes.iter_mut().flatten() {
            if step < kept.index.len() {
                kept.index.remove(step);
            }
        }
        self.alone.retain_mut(|run| {
            run.from -= usize::from(run.from > step);
            run.to -= usize::from(run.to > step);
            run.from < run.to
        });
        self.closed = self.closed.saturating_sub(1);
    }

    /// Joins the marks of each channel it holds lanes of, as a whole, to those of `newer`, of the
    /// slot that comes next (`Marks::joined`): before the lanes are (`join`). A channel `newer`
    /// holds no lane of, or only lanes that hold nothing (`KeptLane::holds_nothing`), keeps its
    /// own; one it alone holds goes with its lanes. The marks of each step go with the index of
    /// the steps (`join`). Off the steps.
    pub(crate) fn join_marks(&mut self, newer: &Self) {
        for (rank, kept) in self.lanes.iter_mut().enumerate() {
            let Some(kept) = kept.as_mut() else {
                continue;
            };
            if let Some(other) = newer
                .lanes
                .get(rank)
                .and_then(Option::as_ref)
                .filter(|other| !other.holds_nothing())
            {
                kept.mark(Marks::joined(kept.marks(), other.marks()));
            }
        }
    }

    /// Adds the steps of `newer` after its own, channel by channel: lanes exchanged, no value
    /// copied, each step's kept apart (`of_step`). Off the steps. An index or a vector of lanes
    /// too short takes one of the room of the track (`ends`, `rooms`, by rank), so that nothing
    /// grows while the launch of the lots made that room.
    pub(crate) fn join(
        &mut self,
        newer: &mut Self,
        ends: &mut RoomPool<ChannelStep>,
        rooms: &mut [Option<Box<dyn ChannelRoomOf>>],
    ) {
        let (held, added) = (self.closed, newer.closed);
        let total = held + added;
        if self.lanes.len() < newer.lanes.len() {
            self.lanes.resize_with(newer.lanes.len(), || None);
        }
        for (rank, kept) in self.lanes.iter_mut().enumerate() {
            let other = newer.lanes.get_mut(rank).and_then(Option::as_mut);
            match (kept.as_mut(), other) {
                (None, None) => {}
                (Some(kept), None) => {
                    // The steps after wrote nothing in them: no key had them of this channel.
                    let end = kept.index.last().map(|step| step.ends).unwrap_or_default();
                    fit_from(&mut kept.index, total, ends);
                    kept.index.resize(total, ChannelStep::ending(end));
                }
                (Some(kept), Some(other)) => {
                    let base = kept.index.last().map(|step| step.ends).unwrap_or_default();
                    let room = rooms.get_mut(rank).and_then(Option::as_mut);
                    kept.values
                        .append(&mut *other.values, room.map(|room| room.as_any_mut()));
                    fit_from(&mut kept.index, total, ends);
                    kept.index
                        .extend(other.index.iter().map(|step| ChannelStep {
                            ends: LaneEnds {
                                head: base.head.saturating_add(step.ends.head),
                                blocks: base.blocks.saturating_add(step.ends.blocks),
                            },
                            had_by: step.had_by,
                        }));
                }
                (None, Some(other)) => {
                    // The steps before wrote nothing in them: no key had them of this channel.
                    let empty = KeptLane {
                        values: other.values.empty_like(),
                        index: Vec::with_capacity(newer.steps),
                        taken_by: 0,
                        lent_to: 0,
                    };
                    let mut taken = core::mem::replace(other, empty);
                    fit_from(&mut taken.index, total, ends);
                    taken
                        .index
                        .splice(0..0, core::iter::repeat_n(ChannelStep::default(), held));
                    *kept = Some(taken);
                }
            }
        }
        self.join_alone(newer, held);
        self.closed = held + added;
        self.room = self.room.max(self.closed);
    }

    /// Gives back to the room of the track (`ends`, `rooms`, by rank) the room of each index past
    /// the steps of the slot and of each vector of lanes past its shape: a slot started again, at
    /// the launch of a lot, or with `make` a free slot at the trim of the lot of service, which
    /// makes a vector of its own for what finds none to trade with (`give_room_back`). Still roomy
    /// while a vector keeps room it could not give back. Whether the own lanes of one hold room
    /// back (`LaneFamily::give_room_back`).
    pub(crate) fn give_room_back(
        &mut self,
        ends: &mut RoomPool<ChannelStep>,
        rooms: &mut Vec<Option<Box<dyn ChannelRoomOf>>>,
        make: bool,
    ) -> bool {
        if make && rooms.len() < self.lanes.len() {
            rooms.resize_with(self.lanes.len(), || None);
        }
        let (mut roomy, mut own) = (false, false);
        for (rank, kept) in self.lanes.iter_mut().enumerate() {
            if let Some(kept) = kept {
                own |= give_room_back(&mut kept.index, self.steps, ends, make);
                if let Some(room) = rooms.get_mut(rank) {
                    own |= kept.values.give_room_back(room, make);
                }
                roomy |= kept.index.capacity() > self.steps || kept.values.room_past_shape();
            }
        }
        self.roomy = roomy;
        own
    }

    /// Starts every channel again, its lanes kept with their capacity, and forgets who took them.
    #[inline]
    pub(crate) fn restart(&mut self) {
        self.closed = 0;
        self.alone.clear();
        self.room = self.steps;
        for kept in self.lanes.iter_mut().flatten() {
            kept.recycle();
        }
    }

    /// Empties every lane and gives back its capacity above what `share` keeps of it, but for
    /// those the reserve of their channel brings when `reserved`, whose need is read for its trim
    /// (`ChannelReserve::trim`); returns the bytes given back, the buffers given up left in
    /// `gone`. On a free slot, at the trim of the lot of service (node S5): the lanes stay, with the
    /// room of their index, for the next lot.
    pub(crate) fn release_capacity_keeping(
        &mut self,
        share: TrimShare,
        reserved: bool,
        gone: &mut GoneLanes,
    ) -> usize {
        self.closed = 0;
        self.alone.clear();
        let mut given = 0;
        for kept in self.lanes.iter_mut().flatten() {
            kept.index.clear();
            if reserved {
                kept.values.measure(share);
            }
            // Lanes a consumer took are empty ones of another slot: their room is their need.
            let share = if kept.taken_by == 0 {
                share
            } else {
                share.of_room()
            };
            kept.mark(Marks::default());
            given += match (reserved, share) {
                // A lot not measured: the room of the lanes stands for their need.
                (false, TrimShare::OfRoom { .. }) => {
                    kept.values.release_measured_by_room(share, gone)
                }
                _ => kept.values.release_capacity_keeping(share, reserved, gone),
            };
        }
        given
    }
}

#[cfg(test)]
mod tests {
    use t3dd_alloc::declare_account;
    use t3dd_base::test_support::name_key;

    use super::super::registry::ChannelRegistry;
    use super::*;

    /// Every value of `lanes`, in their order: what the tests compare.
    fn values_of<T: Copy>(lanes: StepLanes<'_, T>) -> Vec<T> {
        lanes.values().copied().collect()
    }

    #[test]
    fn a_channel_reads_what_it_wrote_and_nothing_of_another() {
        let Ok(account) = declare_account("test.frame.channels") else {
            panic!("an account");
        };
        let registry = ChannelRegistry::new(2);
        let (Ok(lights), Ok(bones)) = (
            registry.declare::<[f32; 4]>(
                name_key("lights"),
                t3dd_base::ModuleName("frame_test"),
                account,
            ),
            registry.declare::<u32>(
                name_key("bones"),
                t3dd_base::ModuleName("frame_test"),
                account,
            ),
        ) else {
            panic!("two channels");
        };
        let mut slot = SlotChannels::new(3);
        if let Some(lane) = slot.lane_mut(bones) {
            lane.push(3);
            lane.push(5);
        }
        assert_eq!(values_of(slot.lane(bones)), [3, 5]);
        assert!(values_of(slot.lane(lights)).is_empty());
        slot.restart();
        assert!(values_of(slot.lane(bones)).is_empty());
        assert_eq!(registry.len(), 2);
    }

    /// A step that writes a channel by its writers and by hand: what is written by hand goes in a
    /// lane of its own, never in the lane of a writer, each kept at the place it was opened at;
    /// the same in the steps after, and in a slot taken again.
    #[test]
    fn a_lane_by_hand_is_never_a_lane_of_a_writer() {
        let bones = crate::test_support::test_channel("test.frame.channel_by_hand");
        let mut slot = SlotChannels::new(2);
        let mut reserves = ChannelReserves::new(bones.account, (1, 1));
        let mut by_writer = |slot: &mut SlotChannels, value: u32| {
            let mut case = FrameBuffer::new(bones.account, 1);
            case.push(value);
            if let Some(lanes) = slot.lanes_mut(bones, &mut reserves) {
                lanes.blocks.exchange(&mut case);
            }
        };
        let by_hand = |slot: &mut SlotChannels, value: u32| {
            if let Some(lane) = slot.lane_mut(bones) {
                lane.push(value);
            }
        };
        for _ in 0..2 {
            by_writer(&mut slot, 1);
            by_hand(&mut slot, 2);
            by_writer(&mut slot, 3);
            by_hand(&mut slot, 4);
            slot.close_step();
            by_writer(&mut slot, 5);
            by_writer(&mut slot, 6);
            by_hand(&mut slot, 7);
            slot.close_step();
            assert_eq!(values_of(slot.of_step(bones, 0)), [1, 2, 4, 3]);
            assert_eq!(values_of(slot.of_step(bones, 1)), [5, 6, 7]);
            slot.restart();
        }
    }

    /// A slot that holds more steps than its lots write, for a late view: a channel it holds no
    /// lane of yet, written for the first time past those steps, by its writers or by hand, gets
    /// an index of the room of the slot, so that no step after it grows the index.
    #[test]
    fn a_channel_first_written_past_the_steps_of_a_slot_has_its_room() {
        let bones = crate::test_support::test_channel("test.frame.channel_room");
        let (steps, room) = (2, 6);
        let mut reserves = ChannelReserves::new(bones.account, (1, 1));
        for by_hand in [false, true] {
            let mut slot = SlotChannels::new(steps);
            slot.reserve_steps(room);
            for _ in 0..=steps {
                slot.close_step();
            }
            if by_hand {
                assert!(slot.lane_mut(bones).is_some());
            } else {
                assert!(slot.lanes_mut(bones, &mut reserves).is_some());
            }
            assert!(
                slot.kept(bones.rank().raw())
                    .is_some_and(|kept| kept.holds_steps(room)),
                "the index of a channel first written past the steps holds the room, by hand: \
                 {by_hand}"
            );
        }
    }

    /// Lanes taken leave the slot empty families of the same type, their index saying the steps
    /// closed wrote nothing, and their mark; the lanes taken keep the values and their ends.
    #[test]
    fn a_lane_taken_leaves_an_empty_lane_and_its_mark() {
        let bones = crate::test_support::test_channel("test.frame.channel_take");
        let mut slot = SlotChannels::new(4);
        if let Some(lane) = slot.lane_mut(bones) {
            lane.push(7);
        }
        slot.close_step();
        if let Some(lane) = slot.lane_mut(bones) {
            lane.push(8);
            lane.push(9);
        }
        slot.close_step();
        let mut empty = KeptLane::empty::<u32>(bones.account(), 4);
        assert!(slot.take_lane(bones.rank().raw(), &mut empty, 3));
        assert_eq!(values_of(empty.of_step::<u32>(0)), [7]);
        assert_eq!(values_of(empty.of_step::<u32>(1)), [8, 9]);
        let rank = bones.rank().raw();
        assert!(
            (0..2).all(|step| slot.had_at(rank, step, 3)),
            "each step taken marked"
        );
        assert!(values_of(slot.of_step(bones, 1)).is_empty());
        if let Some(lane) = slot.lane_mut(bones) {
            lane.push(10);
        }
        slot.close_step();
        assert_eq!(values_of(slot.of_step(bones, 2)), [10]);
        assert!(
            !slot.had_at(rank, 2, 3),
            "a step closed after the taking is not had"
        );
        slot.restart();
        assert!(
            !slot.had_at(rank, 0, 3),
            "a slot started again is had by none"
        );
    }

    /// A part the reserve put in place before a join holds no value and no consumer took it: the
    /// join keeps the takers of the slot after it, and the mark of each step.
    #[test]
    fn a_part_put_in_place_takes_the_marks_of_the_newer() {
        let bones = crate::test_support::test_channel("test.frame.channel_part");
        let rank = bones.rank().raw();
        let mut older = SlotChannels::new(4);
        older.close_step();
        older.place_part(rank, |steps| KeptLane::empty::<u32>(bones.account(), steps));
        let mut newer = SlotChannels::new(4);
        if let Some(lane) = newer.lane_mut(bones) {
            lane.push(7);
        }
        newer.close_step();
        let mut empty = KeptLane::empty::<u32>(bones.account(), 4);
        assert!(newer.take_lane(rank, &mut empty, 3));
        older.join_marks(&newer);
        older.join(&mut newer, &mut RoomPool::default(), &mut []);
        assert_eq!(
            older.kept(rank).map(KeptLane::marks),
            Some(Marks {
                taken_by: 3,
                lent_to: 0
            }),
            "the join keeps the takers of the newer"
        );
        assert!(!older.had_at(rank, 0, 3), "the step of the part is not had");
        assert!(older.had_at(rank, 1, 3), "the step taken is");
    }

    /// A part the reserve put in place on a slot its key took already holds nothing and no mark:
    /// joined to an older slot that key took, the key keeps the steps of the older, and the part
    /// leaves the takers of the older as they were. Its steps are had by the key as its other
    /// families say (`FrameSlot::had_at`), so that the key never takes them again (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
    /// amendment 55 point 5 (a)).
    #[test]
    fn a_part_put_in_place_in_the_newer_keeps_what_the_key_had() {
        let bones = crate::test_support::test_channel("test.frame.channel_part_newer");
        let rank = bones.rank().raw();
        let mut older = SlotChannels::new(4);
        if let Some(lane) = older.lane_mut(bones) {
            lane.push(7);
        }
        older.close_step();
        let mut empty = KeptLane::empty::<u32>(bones.account(), 4);
        assert!(older.take_lane(rank, &mut empty, 3));
        let mut newer = SlotChannels::new(4);
        newer.close_step();
        newer.place_part(rank, |steps| KeptLane::empty::<u32>(bones.account(), steps));
        older.join_marks(&newer);
        older.join(&mut newer, &mut RoomPool::default(), &mut []);
        assert_eq!(
            older.kept(rank).map(KeptLane::marks),
            Some(Marks {
                taken_by: 3,
                lent_to: 0
            }),
            "the empty mark of the part is not joined"
        );
        assert!(
            older.had_at(rank, 0, 3),
            "the key keeps the step of the older"
        );
        assert!(
            !older.had_at(rank, 1, 3),
            "the part says nothing of its step"
        );
    }

    /// The head lanes and the lanes of the blocks of a channel are two families: a step reads its
    /// head lanes apart from its blocks, each in the order they were handed over.
    #[test]
    fn a_step_reads_its_head_lanes_apart_from_its_blocks() {
        let Ok(account) = declare_account("test.frame.channel_families") else {
            panic!("an account");
        };
        let registry = ChannelRegistry::new(1);
        let Ok(deltas) = registry.declare::<u32>(
            name_key("deltas"),
            t3dd_base::ModuleName("frame_test"),
            account,
        ) else {
            panic!("a channel");
        };
        let mut slot = SlotChannels::new(2);
        let case = |values: &[u32]| {
            let mut case = FrameBuffer::new(account, values.len());
            for &value in values {
                case.push(value);
            }
            case
        };
        let mut reserves = ChannelReserves::new(account, (1, 1));
        let Some(lanes) = slot.lanes_mut(deltas, &mut reserves) else {
            panic!("the families of the channel");
        };
        lanes.head.exchange(&mut case(&[100, 101]));
        lanes.blocks.exchange(&mut case(&[1, 2]));
        lanes.blocks.exchange(&mut case(&[3]));
        slot.close_step();
        let step = slot.of_step(deltas, 0);
        assert_eq!(step.head.len(), 1);
        assert_eq!(step.blocks.len(), 2);
        assert_eq!(values_of(step), [100, 101, 1, 2, 3]);
        assert!(
            values_of(slot.of_step(deltas, 1)).is_empty(),
            "past the steps closed"
        );
    }

    /// A lane opened by hand and left empty changes nothing: the step closed says it wrote nothing,
    /// so that no stage draws again for it; a value in it does.
    #[test]
    fn a_lane_opened_without_a_value_writes_nothing() {
        let bones = crate::test_support::test_channel("test.frame.channel_empty_lane");
        let mut slot = SlotChannels::new(3);
        assert!(slot.lane_mut(bones).is_some(), "the lane opened");
        assert!(!slot.close_step(), "an empty lane writes nothing");
        if let Some(lane) = slot.lane_mut(bones) {
            lane.push(4);
        }
        assert!(slot.close_step(), "a value is written");
    }

    /// The values of the lanes of a step outlive the `StepLanes` they are read from: what a
    /// consumer returns from a function that took them.
    #[test]
    fn the_values_of_a_step_outlive_their_lanes() {
        fn values_of_step(
            slot: &SlotChannels,
            channel: PublishChannel<u32>,
        ) -> impl Iterator<Item = &u32> {
            slot.of_step(channel, 0).values()
        }
        let bones = crate::test_support::test_channel("test.frame.channel_outlive");
        let mut slot = SlotChannels::new(1);
        if let Some(lane) = slot.lane_mut(bones) {
            lane.push(9);
        }
        slot.close_step();
        assert!(values_of_step(&slot, bones).eq([&9]));
    }

    /// The marks of a key that takes channels alone, of slots that hold no lane of them, go with
    /// their steps: a join puts those of the newer slot after those of the older, one run for steps
    /// in a row, a step that leaves the index takes its mark with it, and a slot started again or
    /// trimmed has none (issue #83).
    #[test]
    fn the_marks_left_apart_go_with_their_steps() {
        let closed = |steps: usize, key: Option<u32>| {
            let mut slot = SlotChannels::new(8);
            for _ in 0..steps {
                slot.close_step();
            }
            if let Some(key) = key {
                slot.ready_marks(1, steps);
                slot.mark_alone(key);
            }
            slot
        };
        let had = |slot: &SlotChannels, key: u32| -> Vec<usize> {
            (0..slot.closed())
                .filter(|&step| slot.had_alone(step, key))
                .collect()
        };
        let mut slot = closed(1, None);
        for mut newer in [
            closed(2, Some(3)),
            closed(1, Some(3)),
            closed(1, None),
            closed(1, Some(5)),
        ] {
            slot.join(&mut newer, &mut RoomPool::default(), &mut []);
            assert!(newer.alone.is_empty(), "the newer keeps no mark");
        }
        assert_eq!(had(&slot, 3), [1, 2, 3]);
        assert_eq!(had(&slot, 5), [5]);
        assert_eq!(slot.alone.len(), 2, "one run for the steps in a row");
        slot.forget_step(2);
        assert_eq!(had(&slot, 3), [1, 2]);
        assert_eq!(had(&slot, 5), [4]);
        slot.forget_step(4);
        assert_eq!(had(&slot, 5), [0_usize; 0], "its step gone, its mark too");
        slot.restart();
        assert_eq!(had(&slot, 3), [0_usize; 0]);
        assert!(slot.alone.is_empty());
        let mut trimmed = closed(1, Some(3));
        let share = TrimShare::OfNeed {
            keep_permille: t3dd_base::PERMILLE_U32,
        };
        trimmed.release_capacity_keeping(share, false, &mut GoneLanes::default());
        assert!(trimmed.alone.is_empty(), "a slot trimmed has none");
    }

    /// The room `ready_marks` made for the joins stays with the slot the steps are joined to, even
    /// when it held no mark itself: a key that had one step out of two leaves a run at each, and
    /// no join allocates (issue #83).
    #[test]
    fn the_room_made_for_the_marks_of_the_joins_stays_with_the_older_slot() {
        const JOINS: usize = 16;
        let closed = |marked: bool| {
            let mut slot = SlotChannels::new(1);
            slot.close_step();
            slot.ready_marks(1, 1);
            if marked {
                slot.mark_alone(3);
            }
            slot
        };
        let mut slot = closed(false);
        slot.ready_marks(0, JOINS + 1);
        let mut newer: Vec<SlotChannels> = (0..JOINS).map(|at| closed(at % 2 == 0)).collect();
        let mut room = RoomPool::default();
        let allocated = t3dd_base::test_support::allocations_of!(|| {
            for newer in &mut newer {
                slot.join(newer, &mut room, &mut []);
            }
        });
        assert_eq!(slot.alone.len(), JOINS / 2, "a run per step had");
        assert_eq!(allocated, 0, "within the room made before");
    }
}

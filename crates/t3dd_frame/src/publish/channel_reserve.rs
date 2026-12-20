//! The lanes the publication keeps ready for the channels of the modules
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image`, A71.6): for each channel its systems write,
//! one reserve of lanes per family (`LaneReserve`, the one the placements use), and the empty
//! families of the slots that never wrote the channel. A slot that holds more steps of a channel
//! than it ever did, or takes its first step of it late, takes its lanes by exchange, and no step
//! allocates for it.

use core::any::Any;

use t3dd_alloc::MemoryAccount;

use super::channel::{ChannelFamilies, KeptLane, PublishChannel, SlotChannels};
use super::join_room::{ChannelRoom, PublicationRoom, hold_in};
use super::lanes::{GoneLanes, KeptLanes, LaneReserve, TrimBytes, WindowBytes};
use crate::ring::FrameSlot;

/// The values a lane of each family of a channel holds at least: what its writers reserve their
/// cases at, so that no case they hand over is ever short of the room of the lanes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ChannelRooms {
    /// The room of the head lanes.
    pub(crate) head: usize,
    /// The room of the lanes of the blocks.
    pub(crate) blocks: usize,
}

/// The lanes kept ready for one channel: a reserve per family, and the empty families of the
/// slots of the ring that did not write it yet.
pub(crate) struct ChannelReserves<T> {
    /// The reserve of the head lanes.
    pub(crate) head: LaneReserve<T>,
    /// The reserve of the lanes of the blocks.
    pub(crate) blocks: LaneReserve<T>,
    account: MemoryAccount,
    /// The empty families kept for the slots that did not write the channel yet.
    parts: Vec<KeptLane>,
    /// The slots that have their families, kept here or taken.
    made: usize,
    /// The slots of the ring.
    slots: usize,
    /// The steps the index of those families holds.
    steps: usize,
}

impl<T: Copy + Send + 'static> ChannelReserves<T> {
    /// The reserves of a channel no step wrote yet, its lanes counted under `account`.
    pub(crate) fn new(account: MemoryAccount, (slots, backlogs): (usize, usize)) -> Self {
        let mut reserves = Self {
            head: LaneReserve::default(),
            blocks: LaneReserve::default(),
            account,
            parts: Vec::new(),
            made: 0,
            slots: 0,
            steps: 0,
        };
        reserves.follow_ring(slots, backlogs);
        reserves
    }

    /// The families of a slot of `steps` steps that writes the channel for the first time: the
    /// part kept for it, or families made now, the first time a ring of such slots writes it.
    #[cold]
    #[inline(never)]
    pub(crate) fn take_part(&mut self, steps: usize) -> KeptLane {
        if self.steps != steps {
            // Slots of another ring: none of them has its families yet.
            self.steps = steps;
            self.parts.clear();
            self.made = 0;
        }
        self.parts.pop().unwrap_or_else(|| {
            self.made += 1;
            KeptLane::empty::<T>(self.account, steps)
        })
    }
}

/// The reserves of one channel, their type erased (D14): what the launch of a lot, the closing
/// node of a step and the trim of the lot of service do without knowing it.
pub(crate) trait ChannelReserve: Any + Send {
    /// Follows the ring: its slots, and the backlogs it may hold at once. Counts only: the next
    /// step makes what a stage added asks.
    fn follow_ring(&mut self, slots: usize, backlogs: usize);

    /// Takes back the lanes a free slot keeps past those of a step (`LaneFamily::give_idle_lanes`).
    fn take_idle(&mut self, kept: &mut KeptLane);

    /// Lanes for `steps` more steps in `kept` (`LaneFamily::make_ready`).
    fn make_ready(&mut self, kept: &mut KeptLane, steps: usize);

    /// The index of each part kept for the slots made ready to hold `room` steps: before a lot
    /// writes in a slot that holds more steps than its lots, where the channel may write for the
    /// first time (`SlotChannels::lanes_mut`). Off the steps.
    fn ready_parts(&mut self, room: usize);

    /// The part kept for a slot of `steps` steps that holds no lane of the channel
    /// (`ChannelReserves::take_part`).
    fn part(&mut self, steps: usize) -> KeptLane;

    /// Sets apart in the room of the joins of the channel, a `ChannelRoom` of its type made the
    /// first time one is needed, `at` its rank among `rooms` and the round of the launch
    /// (`hold_in`), a vector for each family of `kept` that `steps` more steps would make short
    /// (`LaneFamily::room_wanted`). At the launch of a lot, off the steps; nothing when none is
    /// short.
    fn hold_join_room(
        &self,
        kept: &KeptLane,
        steps: usize,
        rooms: &mut Vec<Option<Box<dyn Any + Send>>>,
        at: (usize, u64),
    );

    /// Gives back what the room of the joins of the channel, `room`, a `ChannelRoom` of its type,
    /// holds past `keep_permille` thousandths of its vectors (`ChannelRoom::trim`), those given up
    /// left in `gone`; the bytes given back. On the worker of the lot of service that trims.
    fn trim_join_room(
        &self,
        room: &mut (dyn Any + Send),
        keep_permille: u32,
        gone: &mut GoneLanes,
    ) -> usize;

    /// The end of a step that wrote the channel in `kept`: the marks raised, the lanes made for
    /// `spare_steps` steps and the families of the slots that miss them. Whether the room or the
    /// width of a family moved.
    fn end_step(&mut self, kept: &mut KeptLane, spare_steps: usize) -> bool;

    /// Whether a slot settled since the last call held lanes of a peak (`LaneReserve::take_left_rose`).
    fn take_left_rose(&mut self) -> bool;

    /// Moves the buffers its trims gave up into `gone` (`LaneReserve::take_gone`).
    fn take_gone(&mut self, gone: &mut GoneLanes);

    /// Opens a window (`LaneReserve::open_window`).
    fn open_window(&mut self);

    /// What the window under way says of the memory of the channel.
    fn window_bytes(&self) -> WindowBytes;

    /// The rooms the writers of the channel reserve their cases at.
    fn rooms(&self) -> ChannelRooms;

    /// The trim of the lot of service, off the steps: the marks brought to what the last lots of
    /// `slots` needed of the channel of `rank`, the share `keep_permille`, or after a peak
    /// (`after_peak`) to what the window saw, then their lanes and the spares
    /// (`LaneReserve::begin_trim`). What was freed and made.
    fn trim(
        &mut self,
        rank: usize,
        slots: &mut [FrameSlot],
        keep_permille: u32,
        after_peak: bool,
    ) -> TrimBytes;
}

impl<T: Copy + Send + 'static> ChannelReserve for ChannelReserves<T> {
    fn follow_ring(&mut self, slots: usize, backlogs: usize) {
        self.slots = slots;
        for reserve in [&mut self.head, &mut self.blocks] {
            reserve.follow_ring(slots, None);
            reserve.follow_backlogs(backlogs, &mut Vec::new());
        }
    }

    fn take_idle(&mut self, kept: &mut KeptLane) {
        if let Some(families) = kept.families_mut::<T>() {
            families.head.give_idle_lanes(&mut self.head);
            families.blocks.give_idle_lanes(&mut self.blocks);
        }
    }

    fn make_ready(&mut self, kept: &mut KeptLane, steps: usize) {
        if let Some(families) = kept.families_mut::<T>() {
            families.head.make_ready(&mut self.head, steps);
            families.blocks.make_ready(&mut self.blocks, steps);
        }
    }

    fn ready_parts(&mut self, room: usize) {
        for part in &mut self.parts {
            part.reserve_steps(room);
        }
    }

    fn part(&mut self, steps: usize) -> KeptLane {
        self.take_part(steps)
    }

    fn hold_join_room(
        &self,
        kept: &KeptLane,
        steps: usize,
        rooms: &mut Vec<Option<Box<dyn Any + Send>>>,
        (rank, round): (usize, u64),
    ) {
        let Some(families) = kept.families::<T>() else {
            return;
        };
        let head = families.head.room_wanted(&self.head, steps);
        let blocks = families.blocks.room_wanted(&self.blocks, steps);
        if head.is_none() && blocks.is_none() {
            return;
        }
        if rooms.len() <= rank {
            rooms.resize_with(rank + 1, || None);
        }
        let Some(place) = rooms.get_mut(rank) else {
            return;
        };
        let room: &mut dyn Any =
            &mut **place.get_or_insert_with(|| Box::new(ChannelRoom::<T>::default()));
        if let Some(room) = room.downcast_mut::<ChannelRoom<T>>() {
            if let Some(total) = head {
                hold_in(&mut room.head, total, 1, round);
            }
            if let Some(total) = blocks {
                hold_in(&mut room.blocks, total, 1, round);
            }
        }
    }

    fn trim_join_room(
        &self,
        room: &mut (dyn Any + Send),
        keep_permille: u32,
        gone: &mut GoneLanes,
    ) -> usize {
        let room: &mut dyn Any = room;
        room.downcast_mut::<ChannelRoom<T>>()
            .map_or(0, |room| room.trim(keep_permille, gone))
    }

    fn end_step(&mut self, kept: &mut KeptLane, spare_steps: usize) -> bool {
        let Some(families) = kept.families_mut::<T>() else {
            return false;
        };
        let moved = self
            .head
            .end_step(&mut families.head, spare_steps, self.account)
            | self
                .blocks
                .end_step(&mut families.blocks, spare_steps, self.account);
        while self.made < self.slots {
            self.parts
                .push(KeptLane::empty::<T>(self.account, self.steps));
            self.made += 1;
        }
        moved
    }

    fn rooms(&self) -> ChannelRooms {
        ChannelRooms {
            head: self.head.room(),
            blocks: self.blocks.room(),
        }
    }

    fn take_left_rose(&mut self) -> bool {
        self.head.take_left_rose() | self.blocks.take_left_rose()
    }

    fn take_gone(&mut self, gone: &mut GoneLanes) {
        self.head.take_gone(gone);
        self.blocks.take_gone(gone);
    }

    fn open_window(&mut self) {
        self.head.open_window();
        self.blocks.open_window();
    }

    fn window_bytes(&self) -> WindowBytes {
        let mut bytes = self.head.window_bytes();
        bytes.add(self.blocks.window_bytes());
        bytes
    }

    fn trim(
        &mut self,
        rank: usize,
        slots: &mut [FrameSlot],
        keep_permille: u32,
        after_peak: bool,
    ) -> TrimBytes {
        let mut kept = (None, None);
        let mut lent = 0;
        each_family::<T>(rank, slots, &mut |_, families| {
            lent += 1;
            let (head, blocks) = families.take_measured();
            kept.0 = KeptLanes::join(kept.0, head);
            kept.1 = KeptLanes::join(kept.1, blocks);
        });
        if after_peak {
            kept = (
                Some(self.head.kept_after_peak(keep_permille)),
                Some(self.blocks.kept_after_peak(keep_permille)),
            );
        }
        let mut bytes = TrimBytes::default();
        self.head.begin_trim(kept.0, lent, keep_permille);
        self.blocks.begin_trim(kept.1, lent, keep_permille);
        let (head, blocks) = (&mut self.head, &mut self.blocks);
        each_family::<T>(rank, slots, &mut |_, families| {
            bytes.add(families.head.bring_to(head));
            bytes.add(families.blocks.bring_to(blocks));
        });
        bytes.add(head.settle_spares());
        bytes.add(blocks.settle_spares());
        each_family::<T>(rank, slots, &mut |steps, families| {
            families.head.set_shape(head.shape(steps));
            families.blocks.set_shape(blocks.shape(steps));
        });
        bytes
    }
}

/// Gives `f` the families of the channel of `rank` of each of `slots` that has them, with the
/// steps the slot holds.
fn each_family<T: Copy + Send + 'static>(
    rank: usize,
    slots: &mut [FrameSlot],
    f: &mut dyn FnMut(usize, &mut ChannelFamilies<T>),
) {
    for slot in slots {
        let steps = slot.capacity();
        let channels = slot.publication_mut().channels_mut();
        if let Some(families) = channels
            .kept_at_mut(rank)
            .and_then(KeptLane::families_mut::<T>)
        {
            f(steps, families);
        }
    }
}

/// The reserves of every channel the steps of a track wrote, by the rank of the channel, carried
/// with those of the placements (`PublishReserves`).
#[derive(Default)]
pub(crate) struct ChannelsReserve {
    channels: Vec<Option<Box<dyn ChannelReserve>>>,
    /// The lists of channels of the slots that have no place for every rank written yet.
    tables: Vec<Vec<Option<KeptLane>>>,
    /// The ranks those lists hold, and the slots that have one, kept here or taken.
    ranks: usize,
    tables_made: usize,
    slots: usize,
    backlogs: usize,
    /// Whether a mark of a channel rose, or a slot held lanes of a peak, since it was last asked
    /// (`take_moved`).
    moved: bool,
}

impl ChannelsReserve {
    /// Whether no step of the track wrote a channel.
    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.channels.is_empty()
    }

    /// Follows the ring: its slots, and the backlogs it may hold at once. Two comparisons when
    /// neither moved.
    #[inline]
    pub(crate) fn follow_ring(&mut self, slots: usize, backlogs: usize) {
        if (self.slots, self.backlogs) == (slots, backlogs) {
            return;
        }
        self.slots = slots;
        self.backlogs = backlogs;
        for reserve in self.channels.iter_mut().flatten() {
            reserve.follow_ring(slots, backlogs);
        }
    }

    /// Takes back the lanes `channels`, those of a free slot, keep past those of a step.
    #[inline]
    pub(crate) fn take_idle(&mut self, channels: &mut SlotChannels) {
        for (rank, reserve) in self.channels.iter_mut().enumerate() {
            if let Some(reserve) = reserve
                && let Some(kept) = channels.kept_at_mut(rank)
            {
                reserve.take_idle(kept);
            }
        }
    }

    /// Lanes for `steps` more steps in each channel `channels` holds (`LaneFamily::make_ready`);
    /// for a channel it holds none of yet, the index of the parts made ready to the room of the
    /// slot (`ChannelReserve::ready_parts`).
    pub(crate) fn make_ready(&mut self, channels: &mut SlotChannels, steps: usize) {
        let room = channels.room();
        for (rank, reserve) in self.channels.iter_mut().enumerate() {
            let Some(reserve) = reserve else {
                continue;
            };
            match channels.kept_at_mut(rank) {
                Some(kept) => reserve.make_ready(kept, steps),
                None => reserve.ready_parts(room),
            }
        }
    }

    /// Makes the room, in `room`, of the joins `channels`, those of a slot a late view joins
    /// `steps` more steps to, will need: the part kept for the slot put in place for each channel
    /// a step of the track wrote that it holds none of (`SlotChannels::place_part`), then for each
    /// channel a vector for its index and for each of its families that will be short. At the
    /// launch of a lot, off the steps.
    pub(crate) fn hold_join_room(
        &mut self,
        channels: &mut SlotChannels,
        steps: usize,
        room: &mut PublicationRoom,
    ) {
        let total = channels.closed().saturating_add(steps);
        let mut short = 0;
        for (rank, reserve) in self.channels.iter_mut().enumerate() {
            let (Some(reserve), Ok(raw)) = (reserve, u16::try_from(rank)) else {
                continue;
            };
            channels.place_part(raw, |slot_steps| reserve.part(slot_steps));
            let Some(kept) = channels.kept(raw) else {
                continue;
            };
            short += usize::from(!kept.holds_steps(total));
            reserve.hold_join_room(kept, steps, &mut room.channels, (rank, room.round));
        }
        hold_in(&mut room.ends, total.next_power_of_two(), short, room.round);
    }

    /// Gives back what the room of the joins of each channel, by rank among `rooms`, holds past
    /// `keep_permille` thousandths of its vectors (`ChannelReserve::trim_join_room`), those given
    /// up left in `gone`; the bytes given back. On the worker of the lot of service that trims.
    pub(crate) fn trim_join_room(
        &self,
        rooms: &mut [Option<Box<dyn Any + Send>>],
        keep_permille: u32,
        gone: &mut GoneLanes,
    ) -> usize {
        let mut given = 0_usize;
        for (rank, room) in rooms.iter_mut().enumerate() {
            if let (Some(room), Some(Some(reserve))) = (room.as_mut(), self.channels.get(rank)) {
                given =
                    given.saturating_add(reserve.trim_join_room(&mut **room, keep_permille, gone));
            }
        }
        given
    }

    /// The reserves of `channel`, made the first time a step writes it; `None` for a channel of
    /// another type.
    #[inline]
    pub(crate) fn of<T: Copy + Send + 'static>(
        &mut self,
        channel: PublishChannel<T>,
    ) -> Option<&mut ChannelReserves<T>> {
        let rank = usize::from(channel.rank().raw());
        if self.channels.get(rank).is_none_or(Option::is_none) {
            self.add(rank, channel);
        }
        let reserve: &mut dyn Any = &mut **self.channels.get_mut(rank)?.as_mut()?;
        reserve.downcast_mut()
    }

    /// The cold path of `of`: a channel no step wrote before.
    #[cold]
    #[inline(never)]
    fn add<T: Copy + Send + 'static>(&mut self, rank: usize, channel: PublishChannel<T>) {
        if self.channels.len() <= rank {
            self.channels.resize_with(rank + 1, || None);
        }
        let ring = (self.slots, self.backlogs);
        if let Some(place) = self.channels.get_mut(rank) {
            *place = Some(Box::new(ChannelReserves::<T>::new(channel.account(), ring)));
        }
    }

    /// Gives the list of `channels` a place for every rank written so far, kept ready for the
    /// slot, when its own has fewer.
    #[inline]
    pub(crate) fn ready_table(&mut self, channels: &mut SlotChannels) {
        if channels.ranks_room() < self.channels.len() {
            self.follow_ranks();
            channels.take_table(self.tables.pop().unwrap_or_else(|| {
                self.tables_made += 1;
                Vec::with_capacity(self.ranks)
            }));
        }
    }

    /// Forgets the lists too short for every rank written so far: each slot needs a longer one.
    #[inline]
    fn follow_ranks(&mut self) {
        if self.ranks != self.channels.len() {
            self.ranks = self.channels.len();
            self.tables.clear();
            self.tables_made = 0;
        }
    }

    /// The end of a step for the channel of `rank`, written in `channels`
    /// (`ChannelReserve::end_step`). The rooms its writers reserve at when they moved.
    #[inline]
    pub(crate) fn end_step(
        &mut self,
        rank: u16,
        channels: &mut SlotChannels,
        spare_steps: usize,
    ) -> Option<ChannelRooms> {
        // A channel written for the first time in this step: the lists made now hold its rank.
        self.follow_ranks();
        while self.tables_made < self.slots {
            self.tables.push(Vec::with_capacity(self.ranks));
            self.tables_made += 1;
        }
        let rank = usize::from(rank);
        let reserve = self.channels.get_mut(rank)?.as_mut()?;
        let rose = reserve.end_step(channels.kept_at_mut(rank)?, spare_steps);
        self.moved |= rose | reserve.take_left_rose();
        rose.then(|| reserve.rooms())
    }

    /// Whether a mark of a channel rose, or a slot held lanes of a peak, since the last call.
    #[inline]
    pub(crate) fn take_moved(&mut self) -> bool {
        core::mem::take(&mut self.moved)
    }

    /// Opens a window for every channel (`LaneReserve::open_window`).
    pub(crate) fn open_window(&mut self) {
        for reserve in self.channels.iter_mut().flatten() {
            reserve.open_window();
        }
    }

    /// What the window under way says of the memory of every channel.
    pub(crate) fn window_bytes(&self) -> WindowBytes {
        let mut bytes = WindowBytes::default();
        for reserve in self.channels.iter().flatten() {
            bytes.add(reserve.window_bytes());
        }
        bytes
    }

    /// The rooms the writers of the channel of `rank` reserve their cases at; none for a channel
    /// no step wrote.
    pub(crate) fn rooms(&self, rank: u16) -> Option<ChannelRooms> {
        self.channels
            .get(usize::from(rank))?
            .as_ref()
            .map(|reserve| reserve.rooms())
    }

    /// The trim of the lot of service, off the steps, of every channel (`ChannelReserve::trim`).
    pub(crate) fn trim(
        &mut self,
        slots: &mut [FrameSlot],
        keep_permille: u32,
        after_peak: bool,
    ) -> TrimBytes {
        let mut bytes = TrimBytes::default();
        for (rank, reserve) in self.channels.iter_mut().enumerate() {
            if let Some(reserve) = reserve {
                bytes.add(reserve.trim(rank, slots, keep_permille, after_peak));
            }
        }
        bytes
    }

    /// Moves the buffers the trims of every channel gave up into `gone`.
    pub(crate) fn take_gone(&mut self, gone: &mut GoneLanes) {
        for reserve in self.channels.iter_mut().flatten() {
            reserve.take_gone(gone);
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_alloc::FrameBuffer;

    use super::*;

    /// The first step that writes a channel makes the families and the list of channels of every
    /// slot of the ring: a slot taken only then allocates nothing in its own first step of it.
    #[test]
    fn the_first_step_of_a_channel_makes_the_part_of_every_slot() {
        /// Fixed (test): the steps a slot of the test holds, and the slots of its ring.
        const STEPS: usize = 4;
        const SLOTS: usize = 3;
        let channel = crate::test_support::test_channel("test.frame.channel_parts");
        let mut reserves = ChannelsReserve::default();
        reserves.follow_ring(SLOTS, 1);
        let mut case = FrameBuffer::new(channel.account(), 1);
        let mut step = |slot: &mut SlotChannels| {
            reserves.ready_table(slot);
            let Some(reserve) = reserves.of(channel) else {
                panic!("the reserves of the channel");
            };
            case.push(1);
            if let Some(lanes) = slot.lanes_mut(channel, reserve) {
                lanes
                    .blocks
                    .exchange_reserved(&mut case, 1, &mut reserve.blocks);
                reserve.blocks.note_case(1);
            }
            case.recycle();
            let _moved = reserves.end_step(channel.rank().raw(), slot, STEPS - 1);
        };
        let mut slots: Vec<SlotChannels> = (0..SLOTS).map(|_| SlotChannels::new(STEPS)).collect();
        let [first, late @ ..] = &mut slots[..] else {
            panic!("the slots");
        };
        step(first);
        for slot in late {
            let counted = t3dd_base::test_support::allocations_of!(|| step(slot));
            assert_eq!(counted, 0, "a slot first taken late allocated");
        }
    }
}

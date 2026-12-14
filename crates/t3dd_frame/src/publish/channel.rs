//! The typed channels of publication (`docs/design/frame.md` §3.9): what a module
//! publishes beside the transforms (the lights of the render, the bones of the module of the
//! skeletons), one lane per channel in each slot, filled by the steps of the slot, read by the
//! output step by step, with the same index by step as the records. A channel is declared
//! once, by the registry of the channels (`ChannelRegistry`, amendment 55 point 13): a typed
//! handle, a rank among the channels; neither a name looked up nor a conversion on the way.

use core::any::Any;
use core::marker::PhantomData;

use t3dd_alloc::{FrameBuffer, MemoryAccount};

use super::lanes::TrimShare;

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

/// The lane of one channel in a slot, its type erased; its channel finds its type again by
/// seeing it as `Any`.
trait ChannelLane: Any + Send {
    /// The values written.
    fn written(&self) -> usize;
    /// Empties it, its capacity kept.
    fn recycle(&mut self);
    /// Empties it and gives back its capacity above what `share` keeps of it; returns the bytes
    /// given back. Off the frame.
    fn release_capacity_keeping(&mut self, share: TrimShare) -> usize;
    /// The bytes its room holds.
    fn bytes(&self) -> usize;
}

impl<T: Send + 'static> ChannelLane for FrameBuffer<T> {
    fn written(&self) -> usize {
        self.len()
    }

    fn recycle(&mut self) {
        FrameBuffer::recycle(self);
    }

    fn release_capacity_keeping(&mut self, share: TrimShare) -> usize {
        let keep = share.kept(self.len(), self.capacity());
        FrameBuffer::recycle(self);
        FrameBuffer::release_capacity(self, keep)
    }

    fn bytes(&self) -> usize {
        self.capacity().saturating_mul(size_of::<T>())
    }
}

/// The lane of one channel in a slot and the end of each step's values in it, closed with the
/// slot's index of its steps; and, in a slot, the consumer key that took it, 0 for none
/// (`frame.md` amendment 55 point 5). Exchanged whole against an empty lane of the same type by
/// a consumer that takes it (`SlotChannels::take_lane`).
pub(crate) struct KeptLane {
    values: Box<dyn ChannelLane>,
    ends: Vec<u32>,
    taken_by: u32,
    /// The consumer key the slot was lent to, its reserve short, 0 for none: a mark of its own,
    /// which the trim never reads, the lane staying the slot's own (`frame.md` amendment 56).
    lent_to: u32,
}

impl KeptLane {
    /// An empty lane of values `T`, counted under `account`, its index reserved for `steps`
    /// steps. Off the image.
    pub(crate) fn empty<T: Copy + Send + 'static>(account: MemoryAccount, steps: usize) -> Self {
        Self {
            values: Box::new(FrameBuffer::<T>::new(account, 0)),
            ends: Vec::with_capacity(steps),
            taken_by: 0,
            lent_to: 0,
        }
    }

    /// Whether its index has room for `steps` steps.
    #[inline]
    pub(crate) fn holds_steps(&self, steps: usize) -> bool {
        self.ends.capacity() >= steps
    }

    /// Room for `steps` steps in its index. Off the image.
    pub(crate) fn reserve_steps(&mut self, steps: usize) {
        self.ends.reserve(steps.saturating_sub(self.ends.len()));
    }

    /// The values it holds, when they are of `T`.
    fn values<T: Copy + Send + 'static>(&self) -> Option<&[T]> {
        let values: &dyn Any = &*self.values;
        values
            .downcast_ref::<FrameBuffer<T>>()
            .map(|lane| &lane[..])
    }

    /// The values of `T` of the step of rank `step` among the steps of its slot; empty past
    /// them, or for another type.
    pub(crate) fn of_step<T: Copy + Send + 'static>(&self, step: usize) -> &[T] {
        let Some(values) = self.values::<T>() else {
            return &[];
        };
        let end = self.ends.get(step).map_or(0, |&end| end as usize);
        let start = step
            .checked_sub(1)
            .and_then(|before| self.ends.get(before))
            .map_or(0, |&start| start as usize);
        values.get(start..end).unwrap_or(&[])
    }

    /// Empties it, its capacity kept, and forgets who took it.
    #[inline]
    pub(crate) fn recycle(&mut self) {
        self.values.recycle();
        self.ends.clear();
        self.taken_by = 0;
        self.lent_to = 0;
    }

    /// The bytes its values and its index hold.
    pub(crate) fn bytes(&self) -> usize {
        self.values
            .bytes()
            .saturating_add(self.ends.capacity().saturating_mul(size_of::<u32>()))
    }
}

/// The lanes of the channels of a slot, by the rank of their channel; a lane is made the
/// first time its channel writes into the slot, then kept with its capacity. The values of
/// each step are read apart (`of_step`), even when a slot holds several steps.
pub struct SlotChannels {
    lanes: Vec<Option<KeptLane>>,
    /// The steps the slot holds at most: what the index of each lane is reserved for.
    steps: usize,
    /// The steps closed in the slot.
    closed: usize,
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
            closed: 0,
        }
    }

    /// The lane of `channel` in this slot, to write the values of the step under way; made the
    /// first time, its index reserved for the steps of the slot, then kept: one allocation per
    /// slot and channel, off the steady state.
    pub fn lane_mut<T: Copy + Send + 'static>(
        &mut self,
        channel: PublishChannel<T>,
    ) -> Option<&mut FrameBuffer<T>> {
        let rank = usize::from(channel.rank);
        if self.lanes.len() <= rank {
            self.lanes.resize_with(rank + 1, || None);
        }
        let (steps, closed) = (self.steps, self.closed);
        let kept = self.lanes.get_mut(rank)?.get_or_insert_with(|| {
            // A lane made after some steps closed: they wrote nothing in it.
            let mut lane = KeptLane::empty::<T>(channel.account, steps);
            lane.ends.resize(closed, 0);
            lane
        });
        let values: &mut dyn Any = &mut *kept.values;
        values.downcast_mut::<FrameBuffer<T>>()
    }

    /// Everything `channel` published in this slot, every step together; empty when it wrote
    /// nothing.
    pub fn lane<T: Copy + Send + 'static>(&self, channel: PublishChannel<T>) -> &[T] {
        self.kept(channel.rank)
            .and_then(KeptLane::values::<T>)
            .unwrap_or(&[])
    }

    /// What `channel` published at the step of rank `step` among the steps of the slot
    /// (`PublishedStep::rank`); empty past them, or when it wrote nothing then.
    pub fn of_step<T: Copy + Send + 'static>(
        &self,
        channel: PublishChannel<T>,
        step: usize,
    ) -> &[T] {
        self.kept(channel.rank)
            .map_or(&[], |kept| kept.of_step::<T>(step))
    }

    /// The lane of the channel of `rank`, when it was made.
    #[inline]
    pub(crate) fn kept(&self, rank: u16) -> Option<&KeptLane> {
        self.lanes.get(usize::from(rank))?.as_ref()
    }

    /// Whether the key `key` took the lane of the channel of `rank`, or had it lent.
    #[inline]
    pub(crate) fn had_by(&self, rank: u16, key: u32) -> bool {
        self.kept(rank)
            .is_some_and(|kept| kept.taken_by == key || kept.lent_to == key)
    }

    /// Notes the lane of the channel of `rank` was lent to `key`, nothing exchanged: a slot lent
    /// to a consumer whose reserve was short. A mark apart from the taking, which the trim never
    /// reads: the lane stays the slot's, its need measured. A channel the slot holds no lane of is
    /// left.
    #[inline]
    pub(crate) fn mark_lent(&mut self, rank: u16, key: u32) {
        if let Some(kept) = self
            .lanes
            .get_mut(usize::from(rank))
            .and_then(Option::as_mut)
        {
            kept.lent_to = key;
        }
    }

    /// Exchanges the lane of the channel of `rank`, its values and the ends of its steps, against
    /// `empty`, a lane of the same type emptied, which the slot keeps for its next lot of steps,
    /// its index saying the steps closed already wrote nothing in it: the lane taken comes back
    /// in `empty`, and the slot notes `key` took it. Whether the slot held a lane of it: a channel
    /// it holds no lane of is not taken, `empty` left as it was. Three words moved per vector,
    /// no value copied; no allocation while `empty` has room for the index of the slot.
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
        // The steps already closed wrote nothing in the lane the slot keeps.
        kept.ends.clear();
        kept.ends.resize(closed, 0);
        kept.taken_by = key;
        empty.taken_by = 0;
        empty.lent_to = 0;
        true
    }

    /// Closes the step under way: the end of its values in each lane, and whether the step wrote
    /// a value in any of them (its end past the one of the step before). Within the steps the
    /// slot holds, which its index never passes: no allocation.
    #[inline]
    pub(crate) fn close_step(&mut self) -> bool {
        if self.closed >= self.steps {
            return false;
        }
        self.closed += 1;
        let mut wrote = false;
        for kept in self.lanes.iter_mut().flatten() {
            let end = t3dd_base::noise::saturated_u32(kept.values.written());
            wrote |= kept.ends.last().map_or(end > 0, |&before| end > before);
            kept.ends.push(end);
        }
        wrote
    }

    /// Empties every lane, their capacity kept, and forgets who took them.
    #[inline]
    pub(crate) fn restart(&mut self) {
        self.closed = 0;
        for kept in self.lanes.iter_mut().flatten() {
            kept.recycle();
        }
    }

    /// Empties every lane and gives back its capacity above what `share` keeps of it; returns
    /// the bytes given back. On a free slot, at the trim of the lot of service (node S5): the
    /// lanes stay, with the room of their index, for the next lot.
    pub(crate) fn release_capacity_keeping(&mut self, share: TrimShare) -> usize {
        self.closed = 0;
        let mut given = 0;
        for kept in self.lanes.iter_mut().flatten() {
            kept.ends.clear();
            // A lane a consumer took is an empty one of another slot: its room is its need.
            let share = if kept.taken_by == 0 {
                share
            } else {
                share.of_room()
            };
            kept.taken_by = 0;
            kept.lent_to = 0;
            given += kept.values.release_capacity_keeping(share);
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
        assert_eq!(slot.lane(bones), [3, 5]);
        assert!(slot.lane(lights).is_empty());
        slot.restart();
        assert!(slot.lane(bones).is_empty());
        assert_eq!(registry.len(), 2);
    }

    /// A lane taken leaves the slot an empty lane of the same type, its index saying the steps
    /// closed wrote nothing, and its mark; the lane taken keeps the values and their ends.
    #[test]
    fn a_lane_taken_leaves_an_empty_lane_and_its_mark() {
        let Ok(account) = declare_account("test.frame.channel_take") else {
            panic!("an account");
        };
        let registry = ChannelRegistry::new(1);
        let Ok(bones) = registry.declare::<u32>(
            name_key("bones"),
            t3dd_base::ModuleName("frame_test"),
            account,
        ) else {
            panic!("a channel");
        };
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
        assert_eq!(empty.of_step::<u32>(0), [7]);
        assert_eq!(empty.of_step::<u32>(1), [8, 9]);
        assert!(slot.had_by(bones.rank().raw(), 3));
        assert!(slot.of_step(bones, 1).is_empty());
        if let Some(lane) = slot.lane_mut(bones) {
            lane.push(10);
        }
        slot.close_step();
        assert_eq!(slot.of_step(bones, 2), [10]);
        slot.restart();
        assert!(!slot.had_by(bones.rank().raw(), 3));
    }
}

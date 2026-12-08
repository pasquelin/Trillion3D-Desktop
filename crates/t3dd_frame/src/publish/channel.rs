//! The typed channels of publication (`docs/design/frame.md` §3.9): what a module
//! publishes beside the transforms (the lights of the render, the bones of the module of the
//! skeletons), one lane per channel in each slot, filled by the steps of the slot, read by the
//! output step by step, with the same index by step as the records. A channel is declared
//! once, at the module's `declare`: a typed handle, a rank among the channels; neither a name
//! looked up nor a conversion on the way.

use core::any::Any;
use core::marker::PhantomData;

use t3dd_alloc::{FrameBuffer, MemoryAccount};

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

/// The channels declared, in their order: what hands each its rank. Off the frame.
#[derive(Debug, Default)]
pub struct ChannelDecls {
    declared: u16,
}

/// No rank is left for one more channel.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ChannelsFull;

impl ChannelDecls {
    /// No channel yet.
    pub const fn new() -> Self {
        Self { declared: 0 }
    }

    /// Declares a channel of `T`, its lanes counted under `account`.
    ///
    /// # Errors
    ///
    /// `ChannelsFull` past the ranks of a `u16`.
    pub fn declare<T: Copy + Send + 'static>(
        &mut self,
        account: MemoryAccount,
    ) -> Result<PublishChannel<T>, ChannelsFull> {
        let rank = self.declared;
        self.declared = rank.checked_add(1).ok_or(ChannelsFull)?;
        Ok(PublishChannel {
            rank,
            account,
            _values: PhantomData,
        })
    }

    /// The channels declared.
    pub fn len(&self) -> usize {
        usize::from(self.declared)
    }

    /// Whether none is declared.
    pub fn is_empty(&self) -> bool {
        self.declared == 0
    }
}

/// The lane of one channel in a slot, its type erased; its channel finds its type again by
/// seeing it as `Any`.
trait ChannelLane: Any + Send {
    /// The values written.
    fn written(&self) -> usize;
    /// The values it holds without growing.
    fn room(&self) -> usize;
    /// Empties it, its capacity kept.
    fn recycle(&mut self);
    /// Gives back its capacity above `keep` values and above the values held; returns the
    /// bytes given back. Off the frame.
    fn release_capacity(&mut self, keep: usize) -> usize;
}

impl<T: Send + 'static> ChannelLane for FrameBuffer<T> {
    fn written(&self) -> usize {
        self.len()
    }

    fn room(&self) -> usize {
        self.capacity()
    }

    fn recycle(&mut self) {
        FrameBuffer::recycle(self);
    }

    fn release_capacity(&mut self, keep: usize) -> usize {
        FrameBuffer::release_capacity(self, keep)
    }
}

/// The lane of one channel in a slot and the end of each step's values in it, closed with the
/// slot's index of its steps.
struct KeptLane {
    values: Box<dyn ChannelLane>,
    ends: Vec<u32>,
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
            let mut ends = Vec::with_capacity(steps);
            ends.resize(closed, 0);
            KeptLane {
                values: Box::new(FrameBuffer::<T>::new(channel.account, 0)),
                ends,
            }
        });
        let values: &mut dyn Any = &mut *kept.values;
        values.downcast_mut::<FrameBuffer<T>>()
    }

    /// Everything `channel` published in this slot, every step together; empty when it wrote
    /// nothing.
    pub fn lane<T: Copy + Send + 'static>(&self, channel: PublishChannel<T>) -> &[T] {
        self.kept(channel).map_or(&[], |(_, values)| values)
    }

    /// What `channel` published at the step of rank `step` among the steps of the slot
    /// (`PublishedStep::rank`); empty past them, or when it wrote nothing then.
    pub fn of_step<T: Copy + Send + 'static>(
        &self,
        channel: PublishChannel<T>,
        step: usize,
    ) -> &[T] {
        let Some((kept, values)) = self.kept(channel) else {
            return &[];
        };
        let end = kept.ends.get(step).map_or(0, |&end| end as usize);
        let start = step
            .checked_sub(1)
            .and_then(|before| kept.ends.get(before))
            .map_or(0, |&start| start as usize);
        values.get(start..end).unwrap_or(&[])
    }

    /// The lane of `channel` and its values, when it was made.
    fn kept<T: Copy + Send + 'static>(
        &self,
        channel: PublishChannel<T>,
    ) -> Option<(&KeptLane, &[T])> {
        let kept = self.lanes.get(usize::from(channel.rank))?.as_ref()?;
        let values: &dyn Any = &*kept.values;
        let lane = values.downcast_ref::<FrameBuffer<T>>()?;
        Some((kept, &lane[..]))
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

    /// Empties every lane, their capacity kept.
    #[inline]
    pub(crate) fn restart(&mut self) {
        self.closed = 0;
        for kept in self.lanes.iter_mut().flatten() {
            kept.values.recycle();
            kept.ends.clear();
        }
    }

    /// Empties every lane and gives back its capacity above what `share` keeps of it; returns
    /// the bytes given back. On a free slot, at the trim of the lot of service (node S5): the
    /// lanes stay, with the room of their index, for the next lot.
    pub(crate) fn release_capacity_keeping(&mut self, share: super::lanes::TrimShare) -> usize {
        self.closed = 0;
        let mut given = 0;
        for kept in self.lanes.iter_mut().flatten() {
            let keep = share.kept(kept.values.written(), kept.values.room());
            kept.values.recycle();
            kept.ends.clear();
            given += kept.values.release_capacity(keep);
        }
        given
    }
}

#[cfg(test)]
mod tests {
    use t3dd_alloc::declare_account;

    use super::*;

    #[test]
    fn a_channel_reads_what_it_wrote_and_nothing_of_another() {
        let Ok(account) = declare_account("test.frame.channels") else {
            panic!("an account");
        };
        let mut decls = ChannelDecls::new();
        let (Ok(lights), Ok(bones)) = (
            decls.declare::<[f32; 4]>(account),
            decls.declare::<u32>(account),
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
        assert_eq!(decls.len(), 2);
    }
}

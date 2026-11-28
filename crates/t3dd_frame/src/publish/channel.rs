//! The typed channels of publication (`docs/design/frame.md` §3.9): what a module publishes
//! beside the transforms (the lights in P3, the bones in P6b), one lane per channel in each
//! slot, filled by the steps of the slot, read by the output. A channel is declared once, at
//! the module's `declare`: a typed handle, a rank among the channels; neither a name looked up
//! nor a conversion on the way.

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

/// The lane of one channel in a slot, its type erased.
trait ChannelLane: Any + Send {
    /// Empties it, its capacity kept.
    fn recycle(&mut self);
    /// The lane as `Any`, for its channel to find its type.
    fn as_any(&self) -> &dyn Any;
    /// The same, to write.
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<T: Send + 'static> ChannelLane for FrameBuffer<T> {
    fn recycle(&mut self) {
        FrameBuffer::recycle(self);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// The lanes of the channels of a slot, by the rank of their channel; a lane is made the
/// first time its channel writes into the slot, then kept with its capacity.
#[derive(Default)]
pub struct SlotChannels {
    lanes: Vec<Option<Box<dyn ChannelLane>>>,
}

impl core::fmt::Debug for SlotChannels {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SlotChannels")
            .field("lanes", &self.lanes.len())
            .finish()
    }
}

impl SlotChannels {
    /// The lane of `channel` in this slot, to write; made the first time, then kept: one
    /// allocation per slot and channel, off the steady state.
    pub fn lane_mut<T: Copy + Send + 'static>(
        &mut self,
        channel: PublishChannel<T>,
    ) -> Option<&mut FrameBuffer<T>> {
        let rank = usize::from(channel.rank);
        if self.lanes.len() <= rank {
            self.lanes.resize_with(rank + 1, || None);
        }
        let lane = self.lanes.get_mut(rank)?;
        let lane = lane.get_or_insert_with(|| Box::new(FrameBuffer::<T>::new(channel.account, 0)));
        lane.as_any_mut().downcast_mut::<FrameBuffer<T>>()
    }

    /// What `channel` published in this slot; empty when it wrote nothing.
    pub fn lane<T: Copy + Send + 'static>(&self, channel: PublishChannel<T>) -> &[T] {
        self.lanes
            .get(usize::from(channel.rank))
            .and_then(Option::as_deref)
            .and_then(|lane| lane.as_any().downcast_ref::<FrameBuffer<T>>())
            .map_or(&[], |lane| lane)
    }

    /// Empties every lane, their capacity kept.
    #[inline]
    pub fn restart(&mut self) {
        for lane in self.lanes.iter_mut().flatten() {
            lane.recycle();
        }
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
        let mut slot = SlotChannels::default();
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

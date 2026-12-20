//! The room the slots of a track join in (`frame.md` §3.9, point 5): the vectors a slot needs
//! to hold the steps a late view joins to it — the lanes of each family and the index of each
//! channel — kept for the whole track, not by slot. A join takes from it a vector large enough
//! and leaves there the one it replaces; a free slot gives back what it holds past its own room.
//! So the vectors go from slot to slot, as the spare lanes do, and a delay as long as one before
//! finds its room, whatever slots it falls in. The conductor makes the room at the launch of a
//! lot (`FrameRing::ready_joins`): never in a step, nor at the return of an image.

use core::any::Any;

use t3dd_alloc::FrameBuffer;

use super::channel::LaneEnds;
use super::record::TransformRecord;

/// Room in `vector` for `total` elements: kept when it has it; otherwise the smallest vector of
/// `pool` that has it takes its elements, moved, and `vector`, emptied, goes to `pool` in its
/// place. Whether `vector` has the room now: when not, the caller grows it. A walk of `pool`,
/// no allocation.
pub(crate) fn fit_from<X>(vector: &mut Vec<X>, total: usize, pool: &mut Vec<Vec<X>>) -> bool {
    if vector.capacity() >= total {
        return true;
    }
    let found = pool
        .iter()
        .enumerate()
        .filter(|(_, room)| room.capacity() >= total)
        .min_by_key(|(_, room)| room.capacity())
        .map(|(at, _)| at);
    let Some(at) = found else {
        return false;
    };
    let mut room = pool.swap_remove(at);
    room.append(vector);
    core::mem::swap(vector, &mut room);
    pool.push(room);
    true
}

/// Gives back to `pool` the room of `vector` past `kept`, what a slot holds of its own: the
/// smallest vector of `pool` that holds `kept` and the elements of `vector`, smaller than it,
/// takes them, moved, and `vector`, emptied, goes to `pool` in its place. Whether `vector` still
/// holds room past `kept`: no smaller vector was left. A walk of `pool`, no allocation.
pub(crate) fn give_room_back<X>(vector: &mut Vec<X>, kept: usize, pool: &mut Vec<Vec<X>>) -> bool {
    if vector.capacity() <= kept {
        return false;
    }
    let need = kept.max(vector.len());
    let found = pool
        .iter()
        .enumerate()
        .filter(|(_, room)| room.capacity() >= need && room.capacity() < vector.capacity())
        .min_by_key(|(_, room)| room.capacity())
        .map(|(at, _)| at);
    let Some(at) = found else {
        return true;
    };
    let mut room = pool.swap_remove(at);
    room.append(vector);
    core::mem::swap(vector, &mut room);
    pool.push(room);
    false
}

/// Makes sure `pool` holds `count` vectors of `total` elements at least: those missing made
/// with that room. At the launch of a lot, off the steps. A walk of `pool`.
pub(crate) fn hold_in<X>(pool: &mut Vec<Vec<X>>, total: usize, count: usize) {
    let held = pool.iter().filter(|room| room.capacity() >= total).count();
    for _ in held..count {
        pool.push(Vec::with_capacity(total));
    }
}

/// The vectors of lanes of the two families of one channel, values `T`, kept for the joins.
pub(crate) struct ChannelRoom<T> {
    pub(crate) head: Vec<Vec<FrameBuffer<T>>>,
    pub(crate) blocks: Vec<Vec<FrameBuffer<T>>>,
}

impl<T> Default for ChannelRoom<T> {
    fn default() -> Self {
        Self {
            head: Vec::new(),
            blocks: Vec::new(),
        }
    }
}

/// The room the publications of the slots of a track join in: the vectors of lanes of the two
/// families of the placements, the indexes of the channels, and the vectors of lanes of each
/// channel, by its rank, their type erased (`ChannelRoom`).
#[derive(Default)]
pub(crate) struct PublicationRoom {
    pub(crate) transforms: Vec<Vec<FrameBuffer<TransformRecord>>>,
    pub(crate) sets: Vec<Vec<FrameBuffer<TransformRecord>>>,
    pub(crate) ends: Vec<Vec<LaneEnds>>,
    pub(crate) channels: Vec<Option<Box<dyn Any + Send>>>,
}

impl core::fmt::Debug for PublicationRoom {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PublicationRoom")
            .field("transforms", &self.transforms.len())
            .field("sets", &self.sets.len())
            .field("ends", &self.ends.len())
            .field("channels", &self.channels.len())
            .finish()
    }
}

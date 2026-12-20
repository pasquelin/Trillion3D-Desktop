//! The room the slots of a track join in (`frame.md` §3.9, point 5): the vectors a slot needs
//! to hold the steps a late view joins to it — the lanes of each family and the index of each
//! channel — kept for the whole track, not by slot. A join takes from it a vector large enough
//! and leaves there the one it replaces; a slot that starts again gives back what it holds past
//! its own room. So the vectors go from slot to slot, as the spare lanes do, and a delay as long
//! as one before finds its room, whatever slots it falls in. The conductor makes the room at the
//! launch of a lot (`FrameRing::ready_joins`): never in a step, nor at the return of an image. The
//! trim of the lot of service gives back what it holds past the share it keeps (`trim_pool`).

use core::any::Any;
use core::cmp::Reverse;
use core::ops::{Deref, DerefMut};

use t3dd_alloc::FrameBuffer;

use super::channel::LaneEnds;
use super::lanes::{GoneLanes, TrimShare};
use super::record::TransformRecord;

/// The vectors of `X` kept for the joins of a track, and how many of them, the first ones, the
/// launch of a lot set apart for the joins it made the room of (`hold_in`): each join it makes the
/// room of has its own vector, never one for two.
pub(crate) struct RoomPool<X> {
    vectors: Vec<Vec<X>>,
    /// The vectors set apart, first in `vectors`, at the launch of round `round`.
    held: usize,
    round: u64,
}

impl<X> Default for RoomPool<X> {
    fn default() -> Self {
        Self {
            vectors: Vec::new(),
            held: 0,
            round: 0,
        }
    }
}

impl<X> Deref for RoomPool<X> {
    type Target = Vec<Vec<X>>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.vectors
    }
}

impl<X> DerefMut for RoomPool<X> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.vectors
    }
}

/// Room in `vector` for `total` elements: kept when it has it; otherwise the smallest vector of
/// `pool` that has it takes its elements, moved, and `vector`, emptied, goes to `pool` in its
/// place. When `pool` has none, the caller grows `vector`. A walk of `pool`, no allocation.
pub(crate) fn fit_from<X>(vector: &mut Vec<X>, total: usize, pool: &mut [Vec<X>]) {
    if vector.capacity() < total {
        trade_for_smallest(vector, total, usize::MAX, pool);
    }
}

/// Gives back to `pool` the room of `vector` past `kept`, what a slot holds of its own: the
/// smallest vector of `pool` that holds `kept` and the elements of `vector`, smaller than it,
/// takes them, moved, and `vector`, emptied, goes to `pool` in its place. A walk of `pool`, no
/// allocation.
pub(crate) fn give_room_back<X>(vector: &mut Vec<X>, kept: usize, pool: &mut [Vec<X>]) {
    if vector.capacity() > kept {
        let need = kept.max(vector.len());
        trade_for_smallest(vector, need, vector.capacity(), pool);
    }
}

/// The smallest vector of `pool` of `need` elements at least and of fewer than `below` takes the
/// elements of `vector`, moved, and the two trade places. Nothing when `pool` has none.
fn trade_for_smallest<X>(vector: &mut Vec<X>, need: usize, below: usize, pool: &mut [Vec<X>]) {
    let found = pool
        .iter_mut()
        .filter(|room| room.capacity() >= need && room.capacity() < below)
        .min_by_key(|room| room.capacity());
    if let Some(room) = found {
        room.append(vector);
        core::mem::swap(vector, room);
    }
}

/// Sets apart in `pool`, for the launch of round `round`, `count` vectors of `total` elements at
/// least, past those already set apart in that round: for each, the smallest one left that has the
/// room, or one made with it. So two joins the same launch makes the room of never count on one
/// vector. At the launch of a lot, off the steps. A walk of `pool` per vector.
pub(crate) fn hold_in<X>(pool: &mut RoomPool<X>, total: usize, count: usize, round: u64) {
    if pool.round != round {
        pool.round = round;
        pool.held = 0;
    }
    for _ in 0..count {
        let held = pool.held;
        let found = pool
            .vectors
            .iter()
            .enumerate()
            .skip(held)
            .filter(|(_, room)| room.capacity() >= total)
            .min_by_key(|(_, room)| room.capacity())
            .map(|(at, _)| at);
        let at = found.unwrap_or_else(|| {
            pool.vectors.push(Vec::with_capacity(total));
            pool.vectors.len() - 1
        });
        pool.vectors.swap(held, at);
        pool.held = held + 1;
    }
}

/// Gives back what `pool` holds past `keep_permille` thousandths of its vectors, the largest
/// kept (`TrimShare::OfNeed`, rounded up): at 1 000 nothing, at 0 everything. The vectors given
/// up wait in `gone`, freed off the steps. On the worker of the lot of service that trims; the
/// bytes given back.
pub(crate) fn trim_pool<X: Send + 'static>(
    pool: &mut RoomPool<X>,
    keep_permille: u32,
    gone: &mut GoneLanes,
) -> usize {
    pool.held = 0;
    let kept = TrimShare::OfNeed { keep_permille }.kept(pool.vectors.len(), 0);
    if kept >= pool.vectors.len() {
        return 0;
    }
    pool.vectors
        .sort_unstable_by_key(|room| Reverse(room.capacity()));
    let given: Vec<Vec<X>> = pool.vectors.drain(kept..).collect();
    let bytes = given
        .iter()
        .map(|room| room.capacity().saturating_mul(size_of::<X>()))
        .sum();
    gone.add_whole(given);
    bytes
}

/// The vectors of lanes of the two families of one channel, values `T`, kept for the joins.
pub(crate) struct ChannelRoom<T> {
    pub(crate) head: RoomPool<FrameBuffer<T>>,
    pub(crate) blocks: RoomPool<FrameBuffer<T>>,
}

impl<T> Default for ChannelRoom<T> {
    fn default() -> Self {
        Self {
            head: RoomPool::default(),
            blocks: RoomPool::default(),
        }
    }
}

impl<T: Send + 'static> ChannelRoom<T> {
    /// `trim_pool` for both families; the bytes given back.
    pub(crate) fn trim(&mut self, keep_permille: u32, gone: &mut GoneLanes) -> usize {
        trim_pool(&mut self.head, keep_permille, gone).saturating_add(trim_pool(
            &mut self.blocks,
            keep_permille,
            gone,
        ))
    }
}

/// The room the publications of the slots of a track join in: the vectors of lanes of the two
/// families of the placements, the indexes of the channels, and the vectors of lanes of each
/// channel, by its rank, their type erased (`ChannelRoom`); and the round of the launch that
/// makes room in it (`hold_in`).
#[derive(Default)]
pub(crate) struct PublicationRoom {
    pub(crate) transforms: RoomPool<FrameBuffer<TransformRecord>>,
    pub(crate) sets: RoomPool<FrameBuffer<TransformRecord>>,
    pub(crate) ends: RoomPool<LaneEnds>,
    pub(crate) channels: Vec<Option<Box<dyn Any + Send>>>,
    pub(crate) round: u64,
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

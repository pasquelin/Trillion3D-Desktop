//! The room the slots of a track join in
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.9,
//! point 5): the vectors a slot needs to hold the steps a late view joins to it — the lanes of each
//! family and the index of each channel — kept for the whole track, not by slot. A join takes from
//! it a vector large enough and leaves there the one it replaces; a slot that starts again gives
//! back what it holds past its own room. So the vectors go from slot to slot, as the spare lanes
//! do, and a delay as long as one before finds its room, whatever slots it falls in. The conductor
//! makes the room at the launch of a lot (`FrameRing::ready_joins`): never in a step, nor at the
//! return of an image. The lot of service that trims takes what the joins under way do not hold
//! (`lend_pool`), with the room the free slots it trims give back, and gives it all back below the
//! whole share (`trim_pool`).

use core::any::Any;
use core::ops::{Deref, DerefMut};

use t3dd_alloc::FrameBuffer;
use t3dd_base::PERMILLE_U32;

use super::channel::ChannelStep;
use super::lanes::GoneLanes;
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
pub(crate) fn fit_from<X>(vector: &mut Vec<X>, total: usize, pool: &mut RoomPool<X>) {
    if vector.capacity() < total {
        trade_for_smallest(vector, total, usize::MAX, pool);
    }
}

/// Gives back to `pool` the room of `vector` past `kept`, what a slot holds of its own: the
/// smallest vector of `pool` that holds `kept` and the elements of `vector`, smaller than it,
/// takes them, moved, and `vector`, emptied, goes to `pool` in its place. A walk of `pool`, no
/// allocation. With `make`, at the trim of the lot of service only, on its worker: when `pool`
/// has no such vector, one of `kept` elements is made for `vector`, which goes to `pool` whole.
/// Whether room is left past `kept` that its own elements hold, more than `kept`: one more try
/// may serve once they are fewer, whatever `pool` holds.
pub(crate) fn give_room_back<X>(
    vector: &mut Vec<X>,
    kept: usize,
    pool: &mut RoomPool<X>,
    make: bool,
) -> bool {
    if vector.capacity() <= kept {
        return false;
    }
    let need = kept.max(vector.len());
    if !trade_for_smallest(vector, need, vector.capacity(), pool) && make && need == kept {
        let mut own = Vec::with_capacity(kept);
        own.append(vector);
        pool.vectors.push(core::mem::replace(vector, own));
    }
    vector.capacity() > kept && vector.len() > kept
}

/// The smallest vector of `pool` of `need` elements at least and of fewer than `below` takes the
/// elements of `vector`, moved, and the two trade places: whether one did.
fn trade_for_smallest<X>(
    vector: &mut Vec<X>,
    need: usize,
    below: usize,
    pool: &mut RoomPool<X>,
) -> bool {
    let found = pool
        .vectors
        .iter_mut()
        .filter(|room| room.capacity() >= need && room.capacity() < below)
        .min_by_key(|room| room.capacity());
    let Some(room) = found else {
        return false;
    };
    room.append(vector);
    core::mem::swap(vector, room);
    true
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

/// Moves to `into`, the pool of the lot of service that trims, the vectors of `pool` the joins
/// under way do not hold. `held`: the round of the last launch while a slot it set room apart for
/// still waits or is out in an image; its vectors set apart stay then, for the joins the images
/// may make while the lot is out (`FrameRing::lend_room`). With `None` no join is left: every
/// vector goes. At the launch of that lot, on the conductor: the list of `into` grows when it
/// holds more than ever before.
pub(crate) fn lend_pool<X>(pool: &mut RoomPool<X>, into: &mut RoomPool<X>, held: Option<u64>) {
    let kept = if held == Some(pool.round) {
        pool.held.min(pool.vectors.len())
    } else {
        0
    };
    pool.held = kept;
    into.vectors.extend(pool.vectors.drain(kept..));
}

/// Takes back what the lot of service carried in `from`, what its trim left, after the vectors
/// kept. On the conductor, at the return of that lot: the list of `pool` grows when it holds more
/// than ever before.
pub(crate) fn take_back_pool<X>(pool: &mut RoomPool<X>, from: &mut RoomPool<X>) {
    pool.vectors.append(&mut from.vectors);
}

/// Gives back every vector of `pool` below the whole share, `keep_permille` under 1 000; keeps
/// them all at the whole share. The room of the joins holds no need of the last lot, only room
/// for a delay to come: the share of no need is nothing. So a second trim at the same share
/// finds nothing more, and a vector a free slot gave (`give_room_back`) never stays. The vectors
/// given up wait in `gone`, freed off the steps. On the worker of the lot of service that trims;
/// the bytes given back.
pub(crate) fn trim_pool<X: Send + 'static>(
    pool: &mut RoomPool<X>,
    keep_permille: u32,
    gone: &mut GoneLanes,
) -> usize {
    pool.held = 0;
    if keep_permille >= PERMILLE_U32 || pool.vectors.is_empty() {
        return 0;
    }
    // The list keeps its room for the next lend; the one given up is made here, on the worker.
    let given = pool.vectors.split_off(0);
    let bytes = given
        .iter()
        .map(|room| room.capacity().saturating_mul(size_of::<X>()))
        .sum();
    gone.add_whole(given);
    bytes
}

/// The room of the joins of one channel, its type erased: what the room of the publication holds
/// by rank (`PublicationRoom::channels`), lent and trimmed without the type of its values.
pub(crate) trait ChannelRoomOf: Any + Send {
    /// Itself, to be read as its type (`ChannelRoom`).
    fn as_any_mut(&mut self) -> &mut dyn Any;
    /// `lend_pool` for both families, into `into`, made of its type when none.
    fn lend_into(&mut self, into: &mut Option<Box<dyn ChannelRoomOf>>, held: Option<u64>);
    /// `take_back_pool` for both families, from `from`, of its type.
    fn take_back(&mut self, from: &mut dyn ChannelRoomOf);
    /// `trim_pool` for both families; the bytes given back.
    fn trim(&mut self, keep_permille: u32, gone: &mut GoneLanes) -> usize;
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

impl<T: Send + 'static> ChannelRoomOf for ChannelRoom<T> {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn lend_into(&mut self, into: &mut Option<Box<dyn ChannelRoomOf>>, held: Option<u64>) {
        let into = into.get_or_insert_with(|| Box::new(Self::default()));
        if let Some(into) = into.as_any_mut().downcast_mut::<Self>() {
            lend_pool(&mut self.head, &mut into.head, held);
            lend_pool(&mut self.blocks, &mut into.blocks, held);
        }
    }

    fn take_back(&mut self, from: &mut dyn ChannelRoomOf) {
        if let Some(from) = from.as_any_mut().downcast_mut::<Self>() {
            take_back_pool(&mut self.head, &mut from.head);
            take_back_pool(&mut self.blocks, &mut from.blocks);
        }
    }

    fn trim(&mut self, keep_permille: u32, gone: &mut GoneLanes) -> usize {
        trim_pool(&mut self.head, keep_permille, gone).saturating_add(trim_pool(
            &mut self.blocks,
            keep_permille,
            gone,
        ))
    }
}

/// The room the publications of the slots of a track join in: the vectors of lanes of the two
/// families of the placements, the indexes of the channels, and the vectors of lanes of each
/// channel, by its rank, their type erased (`ChannelRoomOf`); and the round of the launch that
/// makes room in it (`hold_in`).
#[derive(Default)]
pub(crate) struct PublicationRoom {
    pub(crate) transforms: RoomPool<FrameBuffer<TransformRecord>>,
    pub(crate) sets: RoomPool<FrameBuffer<TransformRecord>>,
    pub(crate) ends: RoomPool<ChannelStep>,
    pub(crate) channels: Vec<Option<Box<dyn ChannelRoomOf>>>,
    pub(crate) round: u64,
}

impl PublicationRoom {
    /// Lends to `into`, the empty room of the lot of service that trims, what the joins under way
    /// do not hold (`lend_pool`). At the launch of that lot, on the conductor: the lists of
    /// `into` grow, and the room of a channel is made, when it holds more than ever before.
    pub(crate) fn lend_into(&mut self, into: &mut Self, held: Option<u64>) {
        lend_pool(&mut self.transforms, &mut into.transforms, held);
        lend_pool(&mut self.sets, &mut into.sets, held);
        lend_pool(&mut self.ends, &mut into.ends, held);
        if into.channels.len() < self.channels.len() {
            into.channels.resize_with(self.channels.len(), || None);
        }
        for (room, into) in self.channels.iter_mut().zip(&mut into.channels) {
            if let Some(room) = room {
                room.lend_into(into, held);
            }
        }
    }

    /// Takes back what the lot of service carried, `from` (`take_back_pool`), every rank of
    /// channel: the room of a channel the ring holds none of goes to it whole. On the conductor,
    /// at the return of that lot: the list of the ranks grows when the lot holds more.
    pub(crate) fn take_back(&mut self, from: &mut Self) {
        take_back_pool(&mut self.transforms, &mut from.transforms);
        take_back_pool(&mut self.sets, &mut from.sets);
        take_back_pool(&mut self.ends, &mut from.ends);
        if self.channels.len() < from.channels.len() {
            self.channels.resize_with(from.channels.len(), || None);
        }
        for (room, from) in self.channels.iter_mut().zip(&mut from.channels) {
            if let Some(room) = room.as_mut() {
                if let Some(from) = from.as_mut() {
                    room.take_back(&mut **from);
                }
            } else {
                core::mem::swap(room, from);
            }
        }
    }

    /// `trim_pool` for every pool; the bytes given back.
    pub(crate) fn trim(&mut self, keep_permille: u32, gone: &mut GoneLanes) -> usize {
        let mut given = trim_pool(&mut self.transforms, keep_permille, gone)
            .saturating_add(trim_pool(&mut self.sets, keep_permille, gone))
            .saturating_add(trim_pool(&mut self.ends, keep_permille, gone));
        for room in self.channels.iter_mut().flatten() {
            given = given.saturating_add(room.trim(keep_permille, gone));
        }
        given
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A trim keeps every vector at the whole share, and gives them all back below it.
    #[test]
    fn a_trim_below_the_whole_share_gives_the_pool_back() {
        let mut pool = RoomPool::<u64>::default();
        for _ in 0..8 {
            pool.push(Vec::with_capacity(4));
        }
        let mut gone = GoneLanes::default();
        assert_eq!(trim_pool(&mut pool, PERMILLE_U32, &mut gone), 0);
        assert_eq!(pool.len(), 8, "all kept at the whole share");
        assert!(trim_pool(&mut pool, PERMILLE_U32 / 2, &mut gone) > 0);
        assert!(pool.is_empty(), "all given back below it");
        assert!(!gone.is_empty(), "the vectors given up wait to be freed");
    }

    /// The lot of service brings back the room of a channel the room of the ring has no rank
    /// for, or an empty one: kept at its rank, never left in the room of the lot.
    #[test]
    fn the_room_back_keeps_the_channels_the_ring_lacks() {
        let mut ring = PublicationRoom::default();
        ring.channels.push(None);
        let mut from = PublicationRoom::default();
        for _ in 0..2 {
            let mut channel = ChannelRoom::<u32>::default();
            channel.head.push(Vec::with_capacity(8));
            from.channels.push(Some(Box::new(channel)));
        }
        ring.take_back(&mut from);
        let held: Vec<usize> = ring
            .channels
            .iter_mut()
            .map(|room| {
                room.as_mut()
                    .and_then(|room| room.as_any_mut().downcast_mut::<ChannelRoom<u32>>())
                    .map_or(0, |room| room.head.len())
            })
            .collect();
        assert_eq!(held, [1, 1], "every rank back in the ring");
    }
}

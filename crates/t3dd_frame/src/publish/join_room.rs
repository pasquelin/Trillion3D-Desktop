//! The room the slots of a track join in (`frame.md` §3.9, point 5): the vectors a slot needs
//! to hold the steps a late view joins to it — the lanes of each family and the index of each
//! channel — kept for the whole track, not by slot. A join takes from it a vector large enough
//! and leaves there the one it replaces; a slot that starts again gives back what it holds past
//! its own room. So the vectors go from slot to slot, as the spare lanes do, and a delay as long
//! as one before finds its room, whatever slots it falls in. The conductor makes the room at the
//! launch of a lot (`FrameRing::ready_joins`): never in a step, nor at the return of an image. The
//! lot of service that trims takes what the joins under way do not hold (`lend_pool`), with the
//! room the free slots it trims give back, and gives back what passes the share it keeps
//! (`trim_pool`).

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
    /// The share in thousandths the last trim kept, while nothing came in since: a trim at a share
    /// as high gives nothing more (`trim_pool`), as a slot trimmed twice (`FrameSlot::trimmed_at`).
    trimmed_at: Option<u32>,
}

impl<X> Default for RoomPool<X> {
    fn default() -> Self {
        Self {
            vectors: Vec::new(),
            held: 0,
            round: 0,
            trimmed_at: None,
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
        pool.trimmed_at = None;
    }
    vector.capacity() > kept && vector.len() > kept
}

/// The smallest vector of `pool` of `need` elements at least and of fewer than `below` takes the
/// elements of `vector`, moved, and the two trade places: whether one did. A vector came in:
/// the next trim sees the pool whole.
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
    pool.trimmed_at = None;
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
            pool.trimmed_at = None;
            pool.vectors.len() - 1
        });
        pool.vectors.swap(held, at);
        pool.held = held + 1;
    }
}

/// Moves to `into`, the pool of the lot of service that trims, empty, the vectors of `pool` the
/// launch of round `round`, the last one, did not set apart: those it set apart stay for the joins
/// under way, which the images may make while the lot is out (`FrameRing::lend_room`). At the
/// launch of that lot, on the conductor: the list of `into` grows the first time only.
pub(crate) fn lend_pool<X>(pool: &mut RoomPool<X>, into: &mut RoomPool<X>, round: u64) {
    let held = if pool.round == round { pool.held } else { 0 };
    into.vectors
        .extend(pool.vectors.drain(held.min(pool.vectors.len())..));
    into.trimmed_at = pool.trimmed_at;
}

/// Takes back what the lot of service carried in `from`, what its trim left, after the vectors it
/// kept: within the room of its list, which held them before. The note of the trim is that of
/// `from` unless a join changed `pool` meanwhile.
pub(crate) fn take_back_pool<X>(pool: &mut RoomPool<X>, from: &mut RoomPool<X>) {
    pool.vectors.append(&mut from.vectors);
    pool.trimmed_at = pool.trimmed_at.and(from.trimmed_at);
}

/// Gives back what `pool` holds past `keep_permille` thousandths of its vectors, the largest
/// kept, rounded up: at 1 000 nothing, at 0 everything. A trim at a share as high as the last one
/// since nothing came in gives nothing; a lower one gives back down to that share of what the
/// last one saw (`TrimShare`). The vectors given up wait in `gone`, freed off the steps. On the
/// worker of the lot of service that trims; the bytes given back.
pub(crate) fn trim_pool<X: Send + 'static>(
    pool: &mut RoomPool<X>,
    keep_permille: u32,
    gone: &mut GoneLanes,
) -> usize {
    pool.held = 0;
    let share = match pool.trimmed_at {
        None => TrimShare::OfNeed { keep_permille },
        Some(kept_permille) if keep_permille < kept_permille => TrimShare::OfRoom {
            keep_permille,
            kept_permille,
        },
        Some(_) => return 0,
    };
    pool.trimmed_at = Some(keep_permille);
    let count = pool.vectors.len();
    let kept = share.kept(count, count);
    if kept >= count {
        return 0;
    }
    pool.vectors
        .sort_unstable_by_key(|room| Reverse(room.capacity()));
    let given = pool.vectors.split_off(kept);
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
    fn lend_into(&mut self, into: &mut Option<Box<dyn ChannelRoomOf>>, round: u64);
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

    fn lend_into(&mut self, into: &mut Option<Box<dyn ChannelRoomOf>>, round: u64) {
        let into = into.get_or_insert_with(|| Box::new(Self::default()));
        if let Some(into) = into.as_any_mut().downcast_mut::<Self>() {
            lend_pool(&mut self.head, &mut into.head, round);
            lend_pool(&mut self.blocks, &mut into.blocks, round);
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
    pub(crate) ends: RoomPool<LaneEnds>,
    pub(crate) channels: Vec<Option<Box<dyn ChannelRoomOf>>>,
    pub(crate) round: u64,
}

impl PublicationRoom {
    /// Lends to `into`, the empty room of the lot of service that trims, what the joins under way
    /// do not hold (`lend_pool`). At the launch of that lot, on the conductor.
    pub(crate) fn lend_into(&mut self, into: &mut Self) {
        let round = self.round;
        lend_pool(&mut self.transforms, &mut into.transforms, round);
        lend_pool(&mut self.sets, &mut into.sets, round);
        lend_pool(&mut self.ends, &mut into.ends, round);
        if into.channels.len() < self.channels.len() {
            into.channels.resize_with(self.channels.len(), || None);
        }
        for (room, into) in self.channels.iter_mut().zip(&mut into.channels) {
            if let Some(room) = room {
                room.lend_into(into, round);
            }
        }
    }

    /// Takes back what the lot of service carried, `from` (`take_back_pool`).
    pub(crate) fn take_back(&mut self, from: &mut Self) {
        take_back_pool(&mut self.transforms, &mut from.transforms);
        take_back_pool(&mut self.sets, &mut from.sets);
        take_back_pool(&mut self.ends, &mut from.ends);
        for (room, from) in self.channels.iter_mut().zip(&mut from.channels) {
            if let (Some(room), Some(from)) = (room, from) {
                room.take_back(&mut **from);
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

    /// A trim at a share as high as the last one gives nothing more; a lower one gives back down
    /// to that share of what the last one saw; a launch that fills the room again lets the next
    /// trim see it whole.
    #[test]
    fn a_trim_at_the_same_share_gives_nothing_more() {
        let mut pool = RoomPool::<u64>::default();
        for _ in 0..8 {
            pool.push(Vec::with_capacity(4));
        }
        let half = t3dd_base::PERMILLE_U32 / 2;
        let mut gone = GoneLanes::default();
        assert!(trim_pool(&mut pool, half, &mut gone) > 0);
        assert_eq!(pool.len(), 4);
        assert_eq!(
            trim_pool(&mut pool, half, &mut gone),
            0,
            "nothing more at the same share"
        );
        assert_eq!(pool.len(), 4);
        assert!(trim_pool(&mut pool, half / 2, &mut gone) > 0);
        assert_eq!(pool.len(), 2, "a lower share of what the last trim saw");
        hold_in(&mut pool, 16, 3, 1);
        assert_eq!(pool.len(), 5);
        assert!(trim_pool(&mut pool, half, &mut gone) > 0);
        assert_eq!(pool.len(), 3, "the room filled again, seen whole");
    }
}

//! The lanes a consumer keeps ready to exchange against those of a backlog
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image`, A71.12): each family of a package keeps the
//! lanes of one step, and the lanes one backlog takes past them are shared by every package of the
//! reserve. A package takes a slot only when it gives as many lanes as it takes, so that the reserve
//! of the publication stays whole whatever the consumers hold; without enough of them, the slot is
//! lent, its lanes read in the call of the consumer, and no step allocates for it.

use t3dd_alloc::{FrameBuffer, MemoryAccount};
use t3dd_base::TrackId;

use super::reserve::Package;
use crate::publish::channel::{ChannelFamilies, KeptLane};
use crate::publish::lanes::{FamilyShape, GoneLanes, LaneFamily};

/// The stock of lanes of one family of the packages of a consumer, and the shape the slots ask
/// of that family
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md` `010-reglages.md` A71).
pub(crate) struct LaneStock<T> {
    /// The lanes shared by the packages, emptied, at the room of the shape.
    loose: Vec<FrameBuffer<T>>,
    /// The shape of the family each package holds: one covering every shape a slot asked since
    /// its packages last took one; none before a slot asked one.
    pub(super) shape: Option<FamilyShape>,
    /// The last shape every package took: what a package made later is given, so that a package
    /// added after the shapes converged is never short of it; brought down with the shape a trim
    /// brings down.
    pub(super) floor: Option<FamilyShape>,
    /// The last shape the slots of each track asked: a smaller one of the same track is the mark of
    /// a trim of that track, and the packages come down to what every track asks still (`note`).
    /// Room for one track more is kept, made off the image (`settle`).
    asked: Vec<(TrackId, FamilyShape)>,
    /// Whether a package taken was short of the shape its slot keeps, or the stock short with no
    /// package held, since the conductor last grew it: every empty package and the stock are given
    /// the shape at the next point of service of its stage, off the image.
    reshape: bool,
    /// The buffers given up as the shapes came down or rose: freed apart (`take_gone`), never on
    /// the thread of the conductor, which gives the shapes between two images.
    pub(super) gone: Vec<FrameBuffer<T>>,
}

impl<T> Default for LaneStock<T> {
    fn default() -> Self {
        Self {
            loose: Vec::new(),
            shape: None,
            floor: None,
            asked: Vec::with_capacity(1),
            reshape: false,
            gone: Vec::new(),
        }
    }
}

impl<T> LaneStock<T> {
    /// Whether its packages are to be given the shape.
    #[inline]
    pub(super) fn reshape(&self) -> bool {
        self.reshape
    }

    /// The shape its packages are to hold: the one asked, or the last they all took.
    #[inline]
    pub(super) fn wanted(&self) -> Option<FamilyShape> {
        self.shape.or(self.floor)
    }

    /// Notes `shape`, the one a slot of `track` about to be taken asks. The slots of a track come in
    /// the order of their steps: a shape smaller than its last one is the mark of a trim of that
    /// track, or of fewer steps kept ready (`frame.publish.reserve_ticks`), and the shapes of the
    /// packages follow (`lower`); smaller than that of another track, it is none. One comparison
    /// per track that asks, nothing allocated: a track without a place gets one at the next point
    /// of service.
    #[inline]
    pub(super) fn note(&mut self, track: TrackId, shape: FamilyShape) {
        if let Some((_, last)) = self.asked.iter_mut().find(|(of, _)| *of == track) {
            if *last != shape {
                let falls = shape.falls_below(*last);
                *last = shape;
                if falls {
                    self.lower();
                }
            }
        } else if self.asked.len() < self.asked.capacity() {
            self.asked.push((track, shape));
        } else {
            self.reshape = true;
        }
    }

    /// A package short of `shape` takes its slot: a shape that holds it and those of every track
    /// joins the one every empty package is given at the next point of service of its stage. The
    /// shape asked is forgotten once every package holds it.
    #[cold]
    #[inline(never)]
    pub(super) fn want(&mut self, shape: FamilyShape) {
        self.shape = Some(shape.covering(self.shape).covering(self.asked_by_all()));
        self.reshape = true;
    }

    /// Forgets the shapes of the tracks `lives` says gone, when a track was removed: the packages
    /// come down to what the others ask, to nothing when none is left. Off the image.
    pub(super) fn keep_tracks(&mut self, lives: &dyn Fn(TrackId) -> bool) {
        let held = self.asked.len();
        self.asked.retain(|&(track, _)| lives(track));
        if self.asked.len() != held {
            self.lower();
        }
    }

    /// The smallest shape that holds the last one of each track.
    fn asked_by_all(&self) -> Option<FamilyShape> {
        let shapes = self.asked.iter().map(|&(_, shape)| shape);
        shapes.reduce(|one, other| one.covering(Some(other)))
    }

    /// The cold path of a trim of a track, or of its removal: the shape asked, if any, and the floor
    /// brought down to what the tracks ask still, so that no package is made again at the peak gone,
    /// nor one made too small for another track. The lanes the packages share never go round in a
    /// calm play: they are brought down at the next point of service, off the image.
    #[cold]
    #[inline(never)]
    fn lower(&mut self) {
        let all = self.asked_by_all().unwrap_or_default();
        if self.wanted().is_some_and(|than| all.falls_below(than)) {
            if self.shape.is_some() {
                self.shape = Some(all);
            }
            self.floor = Some(all);
            self.reshape = true;
        }
    }

    /// The lanes `given`, the family of a package, misses to take one of `taken` lanes whose slot
    /// keeps `shape`; none for a package short of the shape, which takes the slot all the same
    /// until it is given it, nor past what the stock holds when it is whole: the project then
    /// asked for fewer spares than a backlog takes (`frame.publish.reserve_ticks`).
    #[inline]
    fn missing(
        given: &[FrameBuffer<T>],
        capacity: usize,
        taken: usize,
        shape: FamilyShape,
    ) -> usize {
        let missing = taken.saturating_sub(given.len());
        if missing == 0 || missing > shape.spare || !shape.held_by(given, capacity) {
            0
        } else {
            missing
        }
    }

    /// Whether the stock covers what `given` misses to take a family of `taken` lanes of a slot
    /// that keeps `shape`. Without any package held (`idle`), a stock that does not lost lanes, or
    /// was never made: it is asked whole again for the next point of service.
    #[inline]
    pub(super) fn covers(
        &mut self,
        (given, capacity): (&[FrameBuffer<T>], usize),
        taken: usize,
        shape: Option<FamilyShape>,
        idle: bool,
    ) -> bool {
        let Some(shape) = shape else {
            return true;
        };
        let covers = Self::missing(given, capacity, taken, shape) <= self.loose.len();
        if !covers && idle {
            self.want(shape);
        }
        covers
    }

    /// Moves into `given` the lanes it misses to take a family of `taken` lanes of a slot that
    /// keeps `shape`, the stock covering them (`covers`). Within the room of its vector, which
    /// holds every lane of a slot: nothing allocated.
    #[inline]
    pub(super) fn balance(
        &mut self,
        given: &mut Vec<FrameBuffer<T>>,
        taken: usize,
        shape: Option<FamilyShape>,
    ) {
        let Some(shape) = shape else {
            return;
        };
        let missing = Self::missing(given, given.capacity(), taken, shape)
            .min(given.capacity() - given.len());
        if missing > 0 {
            let from = self.loose.len().saturating_sub(missing);
            given.extend(self.loose.drain(from..));
        }
    }

    /// Takes back from `given`, the family of a package given back, emptied, the lanes past those
    /// it keeps, at the room, while the stock has a place: a lane refused goes round with the
    /// package. One that comes back short of the lanes it keeps is to be given them. Moves only,
    /// nothing allocated nor freed.
    #[inline]
    pub(super) fn collect(&mut self, given: &mut Vec<FrameBuffer<T>>) {
        let Some(shape) = self.wanted() else {
            return;
        };
        while given.len() > shape.kept
            && self.loose.len() < self.loose.capacity().min(shape.spare)
            && let Some(lane) = given.pop_if(|lane| lane.capacity() >= shape.room)
        {
            self.loose.push(lane);
        }
        // A slot that held fewer lanes than it keeps gave them: made up at the next point of
        // service, while the package is empty, or the want would go round for ever.
        self.reshape |= given.len() < shape.kept;
    }

    /// The lanes `held`, the family of a package in flight, holds past those it keeps: of the
    /// stock, until it is given back.
    #[inline]
    pub(super) fn lent_to(&self, held: &[FrameBuffer<T>]) -> usize {
        self.wanted()
            .map_or(0, |shape| held.len().saturating_sub(shape.kept))
    }

    /// Makes the stock whole, off the image, under `account`: the lanes one backlog takes past
    /// those a package keeps, less those `lent` to the packages in flight, each at the room, the
    /// ones past them given up (`gone`); then the shape is forgotten once every package holds it,
    /// unless `lacking`. A place is kept for the shapes of one track more.
    pub(super) fn settle(&mut self, lent: usize, lacking: bool, account: MemoryAccount) {
        if let Some(shape) = self.wanted() {
            let kept = shape.spare.saturating_sub(lent);
            self.gone
                .extend(self.loose.drain(kept.min(self.loose.len())..));
            FamilyShape {
                lanes: shape.spare,
                kept,
                ..shape
            }
            .give_to(&mut self.loose, account, &mut self.gone);
        }
        self.asked.reserve(1);
        self.reshape = lacking;
        if !lacking && let Some(shape) = self.shape.take() {
            self.floor = Some(shape);
        }
    }

    /// The bytes its lanes hold.
    pub(super) fn bytes(&self) -> usize {
        self.loose
            .iter()
            .map(|lane| lane.capacity().saturating_mul(size_of::<T>()))
            .sum()
    }
}

/// The stocks of one channel a consumer wants, one per family, their type erased.
pub(crate) trait ChannelStock: Send {
    /// A slot of `track` that holds the channel in `slot` is to be taken by a package whose lanes
    /// of it are `package`: its shapes noted, and asked when the package is short of them. Whether
    /// the stock covers what the package misses (`LaneStock::covers`).
    fn covers(&mut self, track: TrackId, package: &KeptLane, slot: &KeptLane, idle: bool) -> bool;

    /// Gives `package` the lanes it misses to take those of `slot` (`LaneStock::balance`).
    fn balance(&mut self, package: &mut KeptLane, slot: &KeptLane);

    /// Takes back the lanes of `package`, given back (`LaneStock::collect`).
    fn collect(&mut self, package: &mut KeptLane);

    /// Whether its packages are to be given a shape.
    fn reshape(&self) -> bool;

    /// Gives every package of `empty` the shapes asked, at the place `place` of its channels, then
    /// makes the stock whole, less what the packages of `held` hold. Off the image.
    fn grow(&mut self, place: usize, empty: &mut [Package], held: &[Package]);

    /// Forgets the shapes of the tracks gone (`LaneStock::keep_tracks`).
    fn keep_tracks(&mut self, lives: &dyn Fn(TrackId) -> bool);

    /// Moves the buffers given up into `gone`.
    fn take_gone(&mut self, gone: &mut GoneLanes);

    /// The bytes its lanes hold.
    fn bytes(&self) -> usize;
}

/// The stocks of a channel of values `T`.
struct ChannelStocks<T> {
    head: LaneStock<T>,
    blocks: LaneStock<T>,
    account: MemoryAccount,
}

/// The stocks of a channel of values `T`, empty, their lanes counted under `account`.
pub(crate) fn channel_stock<T: Copy + Send + 'static>(
    account: MemoryAccount,
) -> Box<dyn ChannelStock> {
    Box::new(ChannelStocks::<T> {
        head: LaneStock::default(),
        blocks: LaneStock::default(),
        account,
    })
}

/// One family of a channel a slot keeps, `slot`, about to be taken against `package`: its shape
/// asked of `stock`, and whether the stock covers what the package misses.
fn covers_family<T>(
    stock: &mut LaneStock<T>,
    track: TrackId,
    (package, slot): (&LaneFamily<T>, &LaneFamily<T>),
    idle: bool,
) -> bool {
    let shape = slot.shape();
    if let Some(shape) = shape {
        stock.note(track, shape);
        if !shape.held_by(package.held(), package.room_of_lanes()) {
            stock.want(shape);
        }
    }
    stock.covers(
        (package.held(), package.room_of_lanes()),
        slot.held().len(),
        shape,
        idle,
    )
}

/// Whether the family `family` of a package holds the shape its stock wants.
fn holds<T>(stock: &LaneStock<T>, family: &LaneFamily<T>) -> bool {
    stock
        .wanted()
        .is_none_or(|shape| shape.held_by(family.held(), family.room_of_lanes()))
}

impl<T: Copy + Send + 'static> ChannelStocks<T> {
    /// Whether the families of `package` hold the shapes the stocks want.
    fn holds(&self, package: &ChannelFamilies<T>) -> bool {
        holds(&self.head, &package.head) && holds(&self.blocks, &package.blocks)
    }
}

impl<T: Copy + Send + 'static> ChannelStock for ChannelStocks<T> {
    fn covers(&mut self, track: TrackId, package: &KeptLane, slot: &KeptLane, idle: bool) -> bool {
        let (Some(package), Some(slot)) = (package.families::<T>(), slot.families::<T>()) else {
            return true;
        };
        // Both are asked their shape, whatever the first answers.
        covers_family(&mut self.head, track, (&package.head, &slot.head), idle)
            & covers_family(
                &mut self.blocks,
                track,
                (&package.blocks, &slot.blocks),
                idle,
            )
    }

    fn balance(&mut self, package: &mut KeptLane, slot: &KeptLane) {
        if let (Some(package), Some(slot)) = (package.families_mut::<T>(), slot.families::<T>()) {
            for (stock, package, slot) in [
                (&mut self.head, &mut package.head, &slot.head),
                (&mut self.blocks, &mut package.blocks, &slot.blocks),
            ] {
                stock.balance(package.held_mut(), slot.held().len(), slot.shape());
            }
        }
    }

    fn collect(&mut self, package: &mut KeptLane) {
        if let Some(package) = package.families_mut::<T>() {
            self.head.collect(package.head.held_mut());
            self.blocks.collect(package.blocks.held_mut());
        }
    }

    fn reshape(&self) -> bool {
        self.head.reshape() || self.blocks.reshape()
    }

    fn grow(&mut self, place: usize, empty: &mut [Package], held: &[Package]) {
        for package in empty {
            let families = package
                .channel_mut(place)
                .and_then(KeptLane::families_mut::<T>);
            let Some(families) = families else {
                continue;
            };
            for (stock, family) in [
                (&mut self.head, &mut families.head),
                (&mut self.blocks, &mut families.blocks),
            ] {
                if let Some(shape) = stock.wanted() {
                    shape.give_to(family.held_mut(), self.account, &mut stock.gone);
                }
            }
        }
        let (mut lent, mut lacking) = ((0, 0), false);
        for package in held {
            let families = package.channel(place).and_then(KeptLane::families::<T>);
            if let Some(families) = families {
                lent.0 += self.head.lent_to(families.head.held());
                lent.1 += self.blocks.lent_to(families.blocks.held());
                lacking |= !self.holds(families);
            }
        }
        self.head.settle(lent.0, lacking, self.account);
        self.blocks.settle(lent.1, lacking, self.account);
    }

    fn keep_tracks(&mut self, lives: &dyn Fn(TrackId) -> bool) {
        self.head.keep_tracks(lives);
        self.blocks.keep_tracks(lives);
    }

    fn take_gone(&mut self, gone: &mut GoneLanes) {
        gone.add(&mut self.head.gone);
        gone.add(&mut self.blocks.gone);
    }

    fn bytes(&self) -> usize {
        self.head.bytes().saturating_add(self.blocks.bytes())
    }
}

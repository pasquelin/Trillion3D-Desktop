//! The reserve of a consumer
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
//! A55.3 (c), (d), point 14): the empty families of lanes it exchanges against those
//! of the slots, and the packages it holds, each with the image that took it, until it gives them
//! back.
//!
//! The vectors go round, they never multiply: a package taken leaves the slot an empty family of
//! a package given back before, with its capacity; given back, the lanes of a package are emptied
//! and kept with their capacity, ready for the next exchange. Every allocation of a consumer is
//! off the image: at its making (`new`, `add_channel`) and when the conductor grows it, at the
//! point of service of its stage.

use core::any::TypeId;
use core::num::NonZeroU32;
use core::ops::Range;

use t3dd_alloc::{FrameBuffer, MemoryAccount};
use t3dd_base::{EngineError, FrameIndex, TrackId, message};

use super::stock::{ChannelStock, LaneStock, channel_stock};
use super::{ChannelRanks, ConsumerWants, KeptSlots, TakenStep, Taking};
use crate::publish::channel::{KeptLane, PublishChannel, StepLanes};
use crate::publish::lanes::{FamilyShape, GoneLanes, segment_of};
use crate::publish::record::TransformRecord;
use crate::publish::registry::ChannelRegistry;
use crate::ring::FrameSlot;
use crate::track::FrameError;

/// What makes the empty lanes of one channel a consumer wants, its type erased.
#[derive(Clone, Copy, Debug)]
struct LaneMaker {
    make: fn(MemoryAccount, usize) -> KeptLane,
    account: MemoryAccount,
    values: TypeId,
}

impl LaneMaker {
    /// An empty lane, its index reserved for `steps` steps.
    #[inline]
    fn make(&self, steps: usize) -> KeptLane {
        (self.make)(self.account, steps)
    }
}

/// A slot taken by a consumer: the image that took it, its track, the copy of the index of its
/// steps, the family of the lanes of the transforms and where they end, and the lanes of its
/// channels, by the place of the channel among those the consumer wants.
pub(crate) struct Package {
    image: FrameIndex,
    track: TrackId,
    steps: Vec<TakenStep>,
    transforms: Vec<FrameBuffer<TransformRecord>>,
    used: u32,
    lanes: Vec<Option<KeptLane>>,
    /// By place, whether the lane holds what the slot published (a slot that held no lane of
    /// the channel gave none).
    filled: u64,
}

impl Package {
    /// An empty package, for `channels` channels, its index reserved for `steps` steps.
    fn new(makers: &[Option<LaneMaker>], steps: usize) -> Self {
        Self {
            image: FrameIndex(0),
            track: TrackId::MAIN,
            steps: Vec::with_capacity(steps),
            transforms: Vec::new(),
            used: 0,
            lanes: makers
                .iter()
                .map(|maker| maker.map(|maker| maker.make(steps)))
                .collect(),
            filled: 0,
        }
    }

    /// The track of the slot it took.
    #[inline]
    pub(crate) fn track(&self) -> TrackId {
        self.track
    }

    /// The steps of the slot it took.
    #[inline]
    pub(crate) fn steps(&self) -> &[TakenStep] {
        &self.steps
    }

    /// The lanes of the transforms of `segment`, none past those the slot used.
    #[inline]
    pub(crate) fn lanes(&self, segment: Range<u32>) -> &[FrameBuffer<TransformRecord>] {
        segment_of(&self.transforms, self.used as usize, segment)
    }

    /// The lanes of `T` of the channel of place `place` at the step of rank `step`, its head
    /// lanes apart from its blocks.
    #[inline]
    pub(crate) fn channel_of_step<T: Copy + Send + 'static>(
        &self,
        place: usize,
        step: usize,
    ) -> StepLanes<'_, T> {
        if self.filled & bit(place) == 0 {
            return StepLanes::default();
        }
        self.lanes
            .get(place)
            .and_then(Option::as_ref)
            .map_or_else(StepLanes::default, |lane| lane.of_step::<T>(step))
    }

    /// Whether it holds the index of `steps` steps in its copy and in each of its lanes.
    #[inline]
    fn holds_steps(&self, steps: usize) -> bool {
        self.steps.capacity() >= steps
            && self
                .lanes
                .iter()
                .flatten()
                .all(|lane| lane.holds_steps(steps))
    }

    /// Whether its family of the transforms has the shape `shape` a slot keeps
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md`
    /// `010-reglages.md` A71), or a larger one; any family, without a shape.
    #[inline]
    fn holds_shape(&self, shape: Option<FamilyShape>) -> bool {
        shape.is_none_or(|shape| shape.held_by(&self.transforms, self.transforms.capacity()))
    }

    /// Whether it holds the index of `steps` steps and the shape `shape` (`holds_steps`,
    /// `holds_shape`).
    #[inline]
    fn holds(&self, steps: usize, shape: Option<FamilyShape>) -> bool {
        self.holds_steps(steps) && self.holds_shape(shape)
    }

    /// Room for the index of `steps` steps, and its family of the transforms given `shape`: the
    /// family a slot gets in the exchange holds the lanes it keeps, at their room, and room for
    /// every lane the slot may hold, so that no step takes a spare for it nor grows it. Off the
    /// image; the buffers given up left in `gone`.
    fn reserve_steps(
        &mut self,
        steps: usize,
        shape: Option<FamilyShape>,
        account: MemoryAccount,
        gone: &mut Vec<FrameBuffer<TransformRecord>>,
    ) {
        self.steps.reserve(steps.saturating_sub(self.steps.len()));
        if let Some(shape) = shape {
            shape.give_to(&mut self.transforms, account, gone);
        }
        for lane in self.lanes.iter_mut().flatten() {
            lane.reserve_steps(steps);
        }
    }

    /// Takes what `slot` holds that the consumer wants, for `image`: its index copied from its step
    /// of rank `opening` on (0, but for the slot that opens a run of the consumer), the
    /// family of the transforms exchanged when `taking` wants it, each channel it wants
    /// exchanged; the slot marks its key took them, and had each of their steps. No allocation:
    /// the package holds the index of the slot, checked before.
    #[inline]
    pub(crate) fn take(
        &mut self,
        slot: &mut FrameSlot,
        image: FrameIndex,
        taking: &Taking,
        opening: usize,
    ) {
        self.image = image;
        self.track = slot.track();
        TakenStep::copy_index(slot, opening, &mut self.steps);
        // Before the taking marks them all.
        for (rank, step) in (opening..).zip(&mut self.steps) {
            step.had = slot.had_at(rank, taking);
        }
        slot.mark_had(taking);
        let publication = slot.publication_mut();
        self.used = publication.transforms().used();
        if taking.placements {
            publication.take_transforms(&mut self.transforms, taking.key);
        }
        for (place, rank) in taking.channels.as_slice().iter().enumerate() {
            let Some(lane) = self.lanes.get_mut(place).and_then(Option::as_mut) else {
                continue;
            };
            if publication
                .channels_mut()
                .take_lane(rank.raw(), lane, taking.key)
            {
                self.filled |= bit(place);
            }
        }
    }

    /// Its lanes of the channel of place `place`.
    #[inline]
    pub(super) fn channel(&self, place: usize) -> Option<&KeptLane> {
        self.lanes.get(place)?.as_ref()
    }

    /// The same, to write.
    #[inline]
    pub(super) fn channel_mut(&mut self, place: usize) -> Option<&mut KeptLane> {
        self.lanes.get_mut(place)?.as_mut()
    }

    /// Empties it, its lanes kept with their capacity: one emptying of length per lane.
    #[inline]
    fn recycle(&mut self) {
        self.steps.clear();
        for lane in &mut self.transforms {
            lane.recycle();
        }
        for lane in self.lanes.iter_mut().flatten() {
            lane.recycle();
        }
        self.used = 0;
        self.filled = 0;
    }

    /// The bytes its lanes and its index hold.
    fn bytes(&self) -> usize {
        let transforms: usize = self
            .transforms
            .iter()
            .map(|lane| lane.capacity().saturating_mul(size_of::<TransformRecord>()))
            .sum();
        let channels: usize = self.lanes.iter().flatten().map(KeptLane::bytes).sum();
        transforms
            .saturating_add(channels)
            .saturating_add(self.steps.capacity().saturating_mul(size_of::<TakenStep>()))
    }
}

/// Why a slot is lent to a consumer instead of taken (`ConsumerReserve::take_for`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum NotTaken {
    /// No empty package is left, or none holds the index of the steps of the slot.
    Packages,
    /// The stock of lanes does not cover the backlog the slot holds: the packages in flight hold
    /// one already.
    Lanes,
}

/// The bit of the place `place` in a word of places.
#[inline]
fn bit(place: usize) -> u64 {
    u32::try_from(place)
        .ok()
        .and_then(|place| 1_u64.checked_shl(place))
        .unwrap_or(0)
}

/// The reserve of a consumer: the empty packages it exchanges against the slots, and the
/// packages it holds, in the order of their images. Made by its module, off the image; grown by
/// the conductor, off the image.
pub struct ConsumerReserve {
    channels: ChannelRanks,
    makers: Vec<Option<LaneMaker>>,
    empty: Vec<Package>,
    held: Vec<Package>,
    /// The packages its consumer said: the images in flight times the slots an image takes.
    said: usize,
    /// The slots an image takes, as its consumer said: what a margin of images is counted in.
    slots_per_image: usize,
    /// The index of the steps each package holds.
    steps: usize,
    /// The account the lanes of the transforms its packages are given are made under
    /// (`frame.consumer_lanes`).
    account: MemoryAccount,
    /// The lanes of the placements its packages share, and the shape the slots ask of them.
    placements: LaneStock<TransformRecord>,
    /// The same for each channel it wants, by place, once its lanes are added.
    stocks: Vec<Option<Box<dyn ChannelStock>>>,
    /// The images a package of it was lent at, its reserve short.
    short: u64,
    /// Whether an image found it short since the conductor last grew it.
    short_now: bool,
    /// Whether its index of steps was found too short for a slot since it last grew.
    steps_wanted: bool,
    /// Whether it holds its bound of packages (`frame.consumers.reserve_growth_max_images`):
    /// a slot lent then is only counted.
    at_bound: bool,
    /// Whether an image said it short at its bound: said once.
    bound_said: bool,
}

impl core::fmt::Debug for ConsumerReserve {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ConsumerReserve")
            .field("empty", &self.empty.len())
            .field("held", &self.held.len())
            .field("short", &self.short)
            .finish_non_exhaustive()
    }
}

impl ConsumerReserve {
    /// The reserve of a consumer that wants `wants`, whose images stay in flight `images` images
    /// at most, taking at most `slots_per_image` slots each: that many empty packages, made now,
    /// without the lanes of its channels, which `add_channel` adds. Off the image.
    ///
    /// # Errors
    ///
    /// `frame.consumers_full` when the packages asked, images times slots, overflow the count of
    /// a list: the guard of the building. What the counts may be is judged at the inscription,
    /// against `frame.tracks.limit` and the images a reserve may hold.
    pub fn new(
        wants: &ConsumerWants,
        images: NonZeroU32,
        slots_per_image: NonZeroU32,
    ) -> Result<Self, FrameError> {
        let packages = images
            .checked_mul(slots_per_image)
            .and_then(|packages| usize::try_from(packages.get()).ok())
            .ok_or_else(|| reserve_too_large(images, slots_per_image))?;
        let account = t3dd_alloc::declare_account(CONSUMER_LANES_ACCOUNT).map_err(|full| {
            EngineError::new(
                t3dd_base::HasErrorCode::code(&full),
                message!("the account of the lanes of the consumers cannot be declared: every memory account is declared already";
                         hint = "declare fewer memory accounts"),
            )
        })?;
        let makers = vec![None; wants.channels.as_slice().len()];
        let stocks = makers.iter().map(|_| None).collect();
        let mut empty = Vec::with_capacity(packages);
        empty.extend((0..packages).map(|_| Package::new(&makers, 0)));
        Ok(Self {
            channels: wants.channels,
            makers,
            empty,
            held: Vec::with_capacity(packages),
            said: packages,
            slots_per_image: usize::try_from(slots_per_image.get()).unwrap_or(usize::MAX),
            steps: 0,
            account,
            placements: LaneStock::default(),
            stocks,
            short: 0,
            short_now: false,
            steps_wanted: false,
            at_bound: false,
            bound_said: false,
        })
    }

    /// Gives every package of the reserve empty lanes of `channel`, one the consumer wants. Off
    /// the image: each lane is made now.
    ///
    /// # Errors
    ///
    /// `frame.channels_full` for a channel the consumer does not want (its room is the channels
    /// it wants); `frame.channel_type_mismatch` for a channel added already with another type.
    pub fn add_channel<T: Copy + Send + 'static>(
        &mut self,
        channel: PublishChannel<T>,
    ) -> Result<(), FrameError> {
        let rank = channel.rank();
        let Some(place) = self.channels.place_of(rank) else {
            return Err(not_wanted(rank.raw()));
        };
        let maker = LaneMaker {
            make: KeptLane::empty::<T>,
            account: channel.account(),
            values: TypeId::of::<T>(),
        };
        let Some(held) = self.makers.get_mut(place) else {
            return Err(not_wanted(rank.raw()));
        };
        match held {
            Some(held) if held.values != maker.values => {
                return Err(super::super::registry::type_mismatch_of_rank(rank.raw()));
            }
            Some(_) => return Ok(()),
            None => *held = Some(maker),
        }
        if let Some(stock) = self.stocks.get_mut(place) {
            *stock = Some(channel_stock::<T>(maker.account));
        }
        let steps = self.steps;
        for package in self.empty.iter_mut().chain(self.held.iter_mut()) {
            if let Some(lane) = package.lanes.get_mut(place) {
                *lane = Some(maker.make(steps));
            }
        }
        Ok(())
    }

    /// Gives back every package of the images up to `image`, included: their lanes emptied and
    /// kept with their capacity, ready for the next exchange. No allocation. The packages given
    /// back.
    pub fn release_through(&mut self, image: FrameIndex) -> u32 {
        let through = self
            .held
            .iter()
            .position(|package| package.image > image)
            .unwrap_or(self.held.len());
        for mut package in self.held.drain(..through) {
            package.recycle();
            self.placements.collect(&mut package.transforms);
            for (place, stock) in self.stocks.iter_mut().enumerate() {
                if let (Some(stock), Some(lane)) = (stock, package.channel_mut(place)) {
                    stock.collect(lane);
                }
            }
            self.empty.push(package);
        }
        t3dd_base::saturated_u32(through)
    }

    /// The slots taken at the image `image`, read again after its call: their steps and their lanes
    /// as the call gave them, by a borrow, without a copy nor an allocation. For a consumer whose
    /// image was lost before its passes copied them: it applies them again at a later image, in the
    /// order of the images. `None` once they are given back (`release_through`), and for an image
    /// that took no slot into the reserve: the number of an image never comes twice on a stage, so
    /// the lanes of a package taken again since are never read for those of `image`. A slot lent
    /// for its call only (`TakenSlot::held` false) is not among them. During a call, the packages
    /// of that very image are read by its feed, not here.
    pub fn kept(&self, image: FrameIndex) -> Option<KeptSlots<'_>> {
        let from = self.held.partition_point(|package| package.image < image);
        let to = self.held.partition_point(|package| package.image <= image);
        let packages = self.held.get(from..to).filter(|held| !held.is_empty())?;
        Some(KeptSlots::new(packages, &self.channels))
    }

    /// The packages held.
    pub fn held(&self) -> u32 {
        t3dd_base::saturated_u32(self.held.len())
    }

    /// The images a slot was lent at, the reserve short.
    pub fn short(&self) -> u64 {
        self.short
    }

    /// An empty package that holds the index of `steps` steps, to take a slot with; `None` when
    /// none is left, or none holds such an index: the reserve is short, said once per image by
    /// `note_short`. A package whose family of the transforms is smaller than `shape`, the one
    /// its slot keeps, is taken all the same, and the shape noted: every empty package gets it at
    /// the next point of service of its stage (`reshape_now`). No allocation.
    #[inline]
    pub(crate) fn take_empty(
        &mut self,
        track: TrackId,
        steps: usize,
        shape: Option<FamilyShape>,
    ) -> Option<Package> {
        if let Some(shape) = shape {
            self.placements.note(track, shape);
        }
        if let Some(package) = self.empty.last()
            && package.holds_steps(steps)
        {
            if !package.holds_shape(shape) {
                return self.take_short_of(steps, shape);
            }
            return self.empty.pop();
        }
        if steps > self.steps {
            // An index too short for the slots, whatever the count of packages: it grows.
            self.steps = steps;
            self.steps_wanted = true;
        }
        None
    }

    /// The cold path of `take_empty` when its last empty package is short of `shape`: an empty
    /// package that holds it and the index of `steps` steps, if any (one given back since the
    /// shape was given, from an image in flight then), taken first, so that no slot gets a family
    /// short of its shape; otherwise the last one, all the same, the shape asked (`LaneStock::want`).
    /// A walk of the empty packages, no allocation.
    #[cold]
    #[inline(never)]
    fn take_short_of(&mut self, steps: usize, shape: Option<FamilyShape>) -> Option<Package> {
        if let Some(shape) = shape {
            self.placements.want(shape);
        }
        match self
            .empty
            .iter()
            .rposition(|package| package.holds(steps, shape))
        {
            Some(at) => Some(self.empty.swap_remove(at)),
            None => self.empty.pop(),
        }
    }

    /// The package that takes `slot`, what `taking` wants of it: an empty one (`take_empty`) given
    /// as many lanes as it takes, by the stock of each family, so that the slot goes back with the
    /// lanes of the backlog it held and the reserve of the publication stays whole. `NotTaken` when
    /// the slot is to be lent: no package is left, or the stock does not cover the backlog. No
    /// allocation.
    #[inline]
    pub(crate) fn take_for(
        &mut self,
        slot: &FrameSlot,
        taking: &Taking,
    ) -> Result<Package, NotTaken> {
        let publication = slot.publication();
        let family = publication.transforms().family();
        // A consumer that does not take the placements is given no shape of their family.
        let shape = family.shape().filter(|_| taking.placements);
        // The index of the slot may hold more steps than its lots write, for a late view: the
        // package left in it gets that many, so that no lot after grows it.
        let mut package = self
            .take_empty(slot.track(), slot.room(), shape)
            .ok_or(NotTaken::Packages)?;
        let idle = self.held.is_empty();
        // A slot whose steps wrote no lane of the placements keeps its own.
        let placed = taking.placements && family.used() != 0;
        let mut covered = !placed
            || self.placements.covers(
                (&package.transforms, package.transforms.capacity()),
                family.held().len(),
                shape,
                idle,
            );
        let wanted = || taking.channels.as_slice().iter().enumerate();
        for (place, rank) in wanted() {
            if let Some(stock) = self.stocks.get_mut(place).and_then(Option::as_mut)
                && let Some(lane) = package.channel(place)
                && let Some(kept) = publication.channels().kept(rank.raw())
            {
                covered &= stock.covers(slot.track(), lane, kept, idle);
            }
        }
        if !covered {
            self.empty.push(package);
            return Err(NotTaken::Lanes);
        }
        if placed {
            self.placements
                .balance(&mut package.transforms, family.held().len(), shape);
        }
        for (place, rank) in wanted() {
            if let Some(stock) = self.stocks.get_mut(place).and_then(Option::as_mut)
                && let Some(lane) = package.channel_mut(place)
                && let Some(kept) = publication.channels().kept(rank.raw())
            {
                stock.balance(lane, kept);
            }
        }
        Ok(package)
    }

    /// Notes an image that lent a slot for want of lanes alone, its packages enough: counted once
    /// per image as a slot lent, and no growth asked; the stock covers one backlog, and the next
    /// image given back brings its lanes back.
    #[inline]
    pub(crate) fn note_lent(&mut self) {
        self.short = self.short.saturating_add(1);
    }

    /// Whether a package taken since it last grew had a family smaller than the shape its slot
    /// keeps, or a stock is to be made whole: its packages and its stocks are given that shape at
    /// the next point of service of its stage, none added.
    #[inline]
    pub(crate) fn reshape_now(&self) -> bool {
        self.placements.reshape() || self.stocks.iter().flatten().any(|stock| stock.reshape())
    }

    /// Notes an image that found it short: counted once per image; below its bound, or with an
    /// index too short, grown at the next point of service of its stage. At its bound, the slot
    /// lent is only counted: no growth asked, nothing told again. Whether the image says it
    /// (`frame.consumer_reserve_short`): below its bound, and once as it reaches it.
    #[inline]
    pub(crate) fn note_short(&mut self) -> bool {
        self.short = self.short.saturating_add(1);
        if self.at_bound && !self.steps_wanted {
            return !core::mem::replace(&mut self.bound_said, true);
        }
        self.short_now = true;
        true
    }

    /// Whether an image found it short since it last grew.
    #[inline]
    pub(crate) fn short_now(&self) -> bool {
        self.short_now
    }

    /// Takes the packages of an image into the packages held, in their order. Within the room of
    /// the list, which holds every package of the reserve: no allocation.
    #[inline]
    pub(crate) fn hold(&mut self, packages: impl Iterator<Item = Package>) {
        self.held.extend(packages);
    }

    /// Grows the reserve by the packages of `images` images more (the slots an image takes, as
    /// its consumer said, per image), never past `most` images more than its consumer said
    /// (`frame.consumers.reserve_growth_max_images`): past them, its slots are lent and counted,
    /// the vectors it holds bounded
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A55.14 (b)). Each package gets an index of `steps` steps at least, and each
    /// new one the shape of the largest family of lanes the reserve holds, so that the lots of
    /// steps that take it allocate nothing; the room of both lists follows, so that moving a
    /// package never allocates. Off the image: at the inscription of the consumer, and at the point
    /// of service of its stage after an image found it short.
    pub(crate) fn grow(&mut self, images: usize, steps: usize, most: usize) {
        self.steps = self.steps.max(steps);
        let packages = self.empty.len() + self.held.len();
        let bound = self
            .said
            .saturating_add(most.saturating_mul(self.slots_per_image));
        let more = images
            .saturating_mul(self.slots_per_image)
            .min(bound.saturating_sub(packages));
        let total = packages + more;
        self.empty.reserve(total.saturating_sub(self.empty.len()));
        self.held.reserve(total.saturating_sub(self.held.len()));
        let shape = if more > 0 {
            self.widest_family()
        } else {
            Vec::new()
        };
        for _ in 0..more {
            let mut package = Package::new(&self.makers, self.steps);
            package.transforms = shape
                .iter()
                .map(|&room| FrameBuffer::new(self.account, room))
                .collect();
            self.empty.push(package);
        }
        // Only the empty packages are given the index and the shape: a package held is in flight,
        // its lanes read by its consumer. The shape stays asked while one held lacks it, for the
        // next point of service, once its image gave it back. One that holds more is given it too:
        // a package no image reaches would keep the room of a peak a trim gave back.
        let (steps, shape, account) = (self.steps, self.placements.wanted(), self.account);
        for package in &mut self.empty {
            package.reserve_steps(steps, shape, account, &mut self.placements.gone);
        }
        let lacking = self.held.iter().any(|package| !package.holds(steps, shape));
        let lent = self
            .held
            .iter()
            .map(|package| self.placements.lent_to(&package.transforms))
            .sum();
        self.placements.settle(lent, lacking, account);
        for (place, stock) in self.stocks.iter_mut().enumerate() {
            if let Some(stock) = stock {
                stock.grow(place, &mut self.empty, &self.held);
            }
        }
        self.short_now = false;
        self.steps_wanted = false;
        self.at_bound = total >= bound;
    }

    /// Forgets the shapes of the tracks `lives` says gone (`LaneStock::keep_tracks`): its packages
    /// come down at the next point of service of its stage. Off the image.
    pub(crate) fn keep_tracks(&mut self, lives: &dyn Fn(TrackId) -> bool) {
        self.placements.keep_tracks(lives);
        for stock in self.stocks.iter_mut().flatten() {
            stock.keep_tracks(lives);
        }
    }

    /// Moves every package and every lane it holds into `gone`, as its consumer leaves: what it
    /// held at the largest step it ever took would otherwise be freed by the thread that drops the
    /// consumer. It gives nothing after. Off the image.
    pub(crate) fn let_go(&mut self, gone: &mut GoneLanes) {
        gone.add_whole((
            core::mem::take(&mut self.empty),
            core::mem::take(&mut self.held),
            core::mem::take(&mut self.placements),
            core::mem::take(&mut self.stocks),
        ));
    }

    /// Moves the buffers its growths gave up into `gone`: freed where they fall.
    pub(crate) fn take_gone(&mut self, gone: &mut GoneLanes) {
        gone.add(&mut self.placements.gone);
        for stock in self.stocks.iter_mut().flatten() {
            stock.take_gone(gone);
        }
    }

    /// The room of each lane of the largest family of lanes of the transforms the reserve holds:
    /// what a package made now is warmed to. Off the image.
    fn widest_family(&self) -> Vec<usize> {
        self.empty
            .iter()
            .chain(&self.held)
            .max_by_key(|package| {
                package
                    .transforms
                    .iter()
                    .map(FrameBuffer::capacity)
                    .sum::<usize>()
            })
            .map(|package| {
                package
                    .transforms
                    .iter()
                    .map(FrameBuffer::capacity)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The images in flight its consumer said, and the slots an image takes: what its
    /// inscription judges.
    #[inline]
    pub(crate) fn said(&self) -> (usize, usize) {
        let slots = self.slots_per_image.max(1);
        (self.said / slots, self.slots_per_image)
    }

    /// The channels the consumer it was made for wants, in their order: what its inscription
    /// compares with what the consumer says it wants.
    #[inline]
    pub(crate) fn channels(&self) -> &ChannelRanks {
        &self.channels
    }

    /// The place among the channels it wants of a channel without lanes in the reserve, or whose
    /// lanes are not of the type `registry` declares it with: what refuses its inscription.
    pub(crate) fn lanes_unlike(&self, registry: &ChannelRegistry) -> Option<u16> {
        self.channels
            .as_slice()
            .iter()
            .zip(&self.makers)
            .find(|(rank, maker)| {
                maker.is_none_or(|maker| !registry.declares(rank.raw(), maker.values))
            })
            .map(|(rank, _)| rank.raw())
    }

    /// The bytes its packages hold, held or empty, and its stocks of lanes.
    pub(crate) fn bytes(&self) -> usize {
        self.empty
            .iter()
            .chain(&self.held)
            .map(Package::bytes)
            .sum::<usize>()
            .saturating_add(self.placements.bytes())
            .saturating_add(
                self.stocks
                    .iter()
                    .flatten()
                    .map(|stock| stock.bytes())
                    .sum(),
            )
    }
}

/// A reserve of more packages than a list holds.
fn reserve_too_large(images: NonZeroU32, slots: NonZeroU32) -> FrameError {
    EngineError::new(
        crate::publish::codes::CONSUMERS_FULL,
        message!("a reserve of {images} images of {slots} slots overflows the count of a list", images = images.get(), slots = slots.get();
                 hint = "say the images the graphics card holds in flight, and the slots an image takes"),
    )
}

/// Fixed (format): the account the lanes of the transforms a consumer's packages are given are
/// made under
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md` `010-reglages.md` A71).
const CONSUMER_LANES_ACCOUNT: &str = "frame.consumer_lanes";

/// A channel the consumer does not want.
fn not_wanted(rank: u16) -> FrameError {
    EngineError::new(
        super::super::codes::CHANNELS_FULL,
        message!("the consumer does not want the channel of rank {rank}: its reserve holds the channels it wants, and no other", rank = rank;
                 hint = "add the channel to what the consumer wants"),
    )
}

#[cfg(test)]
mod tests {
    use t3dd_base::ModuleName;
    use t3dd_base::test_support::name_key;

    use super::*;
    use crate::publish::{ConsumerKey, ConsumerTracks};

    /// What the consumer of the tests of a reserve wants: every track, the placements, no
    /// channel.
    fn scene_wants() -> ConsumerWants {
        ConsumerWants {
            key: ConsumerKey(name_key("scene")),
            module: ModuleName("reserve_unit"),
            tracks: ConsumerTracks::All,
            placements: true,
            channels: ChannelRanks::new(),
        }
    }

    /// A reserve whose count of packages, images times slots, overflows the count of a list is
    /// refused at its making, nothing made: the one guard of the building. What the counts may be
    /// is judged at the inscription (`frame.tracks.limit`, the images a reserve may hold).
    #[test]
    fn a_reserve_whose_count_overflows_is_refused() {
        let wants = scene_wants();
        let (Some(images), Some(slots)) = (NonZeroU32::new(u32::MAX), NonZeroU32::new(2)) else {
            panic!("counts");
        };
        let refused = ConsumerReserve::new(&wants, images, slots);
        assert!(
            refused.is_err_and(|error| error.code == crate::publish::codes::CONSUMERS_FULL),
            "a count past a u32"
        );
    }

    /// A package smaller than the shape its slot keeps takes the slot all the same; at the point
    /// of service only the empty packages are given the shape, a package held (in flight) keeps
    /// its lanes, and the shape stays asked until it came back and took it
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md`
    /// `010-reglages.md` A71).
    #[test]
    fn a_package_in_flight_is_never_reshaped() {
        let wants = ConsumerWants {
            key: ConsumerKey(name_key("scene")),
            module: ModuleName("reserve_unit"),
            tracks: ConsumerTracks::All,
            placements: true,
            channels: ChannelRanks::new(),
        };
        let (Some(one), Some(two)) = (NonZeroU32::new(1), NonZeroU32::new(2)) else {
            panic!("counts");
        };
        let steps = 4;
        let mut reserve =
            ConsumerReserve::new(&wants, two, one).unwrap_or_else(|error| panic!("{error}"));
        reserve.grow(0, steps, 1);
        let shape = Some(FamilyShape {
            lanes: steps,
            kept: 1,
            room: 64,
            spare: 0,
        });
        let taken = reserve.take_empty(TrackId::MAIN, steps, shape);
        assert!(taken.is_some(), "taken all the same");
        assert!(reserve.reshape_now());
        reserve.hold(taken.into_iter());
        reserve.grow(0, steps, 1);
        assert!(
            reserve
                .empty
                .iter()
                .all(|package| package.holds_shape(shape))
        );
        assert!(
            reserve
                .held
                .iter()
                .all(|package| package.transforms.is_empty()),
            "the package in flight keeps its lanes"
        );
        assert!(reserve.reshape_now(), "asked while one held lacks it");
        assert_eq!(reserve.release_through(FrameIndex(0)), 1);
        reserve.grow(0, steps, 1);
        assert!(
            reserve
                .empty
                .iter()
                .all(|package| package.holds_shape(shape))
        );
        assert!(!reserve.reshape_now(), "every package holds it");
    }

    /// A package given back short of the shape, its image in flight when the shape was given,
    /// is not the one a slot takes while an empty package holds the shape.
    #[test]
    fn a_package_short_of_the_shape_is_taken_last() {
        let wants = ConsumerWants {
            key: ConsumerKey(name_key("scene")),
            module: ModuleName("reserve_unit"),
            tracks: ConsumerTracks::All,
            placements: true,
            channels: ChannelRanks::new(),
        };
        let (Some(one), Some(two)) = (NonZeroU32::new(1), NonZeroU32::new(2)) else {
            panic!("counts");
        };
        let steps = 4;
        let mut reserve =
            ConsumerReserve::new(&wants, two, one).unwrap_or_else(|error| panic!("{error}"));
        reserve.grow(0, steps, 1);
        let shape = Some(FamilyShape {
            lanes: steps,
            kept: 1,
            room: 64,
            spare: 0,
        });
        let taken = reserve.take_empty(TrackId::MAIN, steps, shape);
        reserve.hold(taken.into_iter());
        reserve.grow(0, steps, 1);
        // The package in flight comes back short, last among the empty ones.
        assert_eq!(reserve.release_through(FrameIndex(0)), 1);
        let taken = reserve.take_empty(TrackId::MAIN, steps, shape);
        assert!(taken.is_some_and(|package| package.holds_shape(shape)));
    }

    /// A package added after the shapes converged is given the last shape every package took;
    /// after a trim, a slot asks a smaller shape, which takes the place of the one asked before
    /// instead of being covered by it
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md`
    /// `010-reglages.md` A71).
    #[test]
    fn a_package_added_late_has_the_last_shape() {
        let wants = ConsumerWants {
            key: ConsumerKey(name_key("scene")),
            module: ModuleName("reserve_unit"),
            tracks: ConsumerTracks::All,
            placements: true,
            channels: ChannelRanks::new(),
        };
        let Some(one) = NonZeroU32::new(1) else {
            panic!("counts");
        };
        let steps = 4;
        let mut reserve =
            ConsumerReserve::new(&wants, one, one).unwrap_or_else(|error| panic!("{error}"));
        reserve.grow(0, steps, 4);
        let peak = FamilyShape {
            lanes: steps,
            kept: 1,
            room: 4_096,
            spare: 0,
        };
        let taken = reserve.take_empty(TrackId::MAIN, steps, Some(peak));
        reserve.hold(taken.into_iter());
        let _ = reserve.release_through(FrameIndex(0));
        reserve.grow(0, steps, 4);
        assert!(!reserve.reshape_now(), "converged");
        // One image more: its package has the shape of the peak.
        reserve.grow(1, steps, 4);
        assert!(
            reserve
                .empty
                .iter()
                .all(|package| package.holds_shape(Some(peak)))
        );
        // After a trim a smaller shape is asked of a package that lacks it: it replaces the
        // peak.
        let small = FamilyShape {
            lanes: steps,
            kept: 2,
            room: 64,
            spare: 0,
        };
        let taken = reserve.take_empty(TrackId::MAIN, steps, Some(small));
        assert!(taken.is_some());
        assert_eq!(
            reserve.placements.shape,
            Some(small),
            "never covered by the peak"
        );
        assert_eq!(
            reserve.placements.floor,
            Some(small),
            "the floor follows the trim"
        );
    }

    /// A trim of the track brings its shape under the peak still asked: a package that holds
    /// the smaller shape is taken, and both the shape asked and the floor come down, so that the
    /// next growth never makes the empty packages again at the peak.
    #[test]
    fn a_trim_brings_the_shape_asked_down() {
        let wants = ConsumerWants {
            key: ConsumerKey(name_key("scene")),
            module: ModuleName("reserve_unit"),
            tracks: ConsumerTracks::All,
            placements: true,
            channels: ChannelRanks::new(),
        };
        let (Some(one), Some(two)) = (NonZeroU32::new(1), NonZeroU32::new(2)) else {
            panic!("counts");
        };
        let steps = 4;
        let mut reserve =
            ConsumerReserve::new(&wants, two, one).unwrap_or_else(|error| panic!("{error}"));
        let small = FamilyShape {
            lanes: steps,
            kept: 1,
            room: 64,
            spare: 0,
        };
        let peak = FamilyShape {
            room: 4_096,
            ..small
        };
        // Every package at the small shape, then the peak asked of one that lacks it.
        reserve.placements.floor = Some(small);
        reserve.grow(0, steps, 1);
        let taken = reserve.take_empty(TrackId::MAIN, steps, Some(peak));
        reserve.hold(taken.into_iter());
        assert_eq!(reserve.placements.shape, Some(peak));
        // The trim: the empty package holds the smaller shape the slot now asks.
        let _taken = reserve.take_empty(TrackId::MAIN, steps, Some(small));
        assert_eq!(
            reserve.placements.shape,
            Some(small),
            "the shape asked comes down"
        );
        assert_eq!(
            reserve.placements.floor,
            Some(small),
            "the floor comes down"
        );
    }

    /// The lanes the packages share follow a trim of the track, though every package holds the
    /// smaller shape: at the next point of service, those past the spares asked are freed, the
    /// others brought down to the room; so too when the project lowers the steps kept ready alone.
    #[test]
    fn the_shared_lanes_come_down_with_a_trim() {
        let Some(one) = NonZeroU32::new(1) else {
            panic!("counts");
        };
        let steps = 16;
        let mut reserve = ConsumerReserve::new(&scene_wants(), one, one)
            .unwrap_or_else(|error| panic!("{error}"));
        let peak = FamilyShape {
            lanes: steps,
            kept: 1,
            room: 4_096,
            spare: 15,
        };
        let trimmed = FamilyShape { room: 64, ..peak };
        let lowered = FamilyShape {
            spare: 2,
            ..trimmed
        };
        reserve.placements.floor = Some(peak);
        reserve.grow(0, steps, 1);
        for shape in [peak, trimmed, lowered] {
            let taken = reserve.take_empty(TrackId::MAIN, steps, Some(shape));
            reserve.hold(taken.into_iter());
            let _ = reserve.release_through(FrameIndex(0));
            if reserve.reshape_now() {
                reserve.grow(0, steps, 1);
            }
            assert_eq!(
                reserve.placements.bytes(),
                shape.spare * shape.room * size_of::<TransformRecord>(),
                "{shape:?}"
            );
            assert!(!reserve.reshape_now(), "converged");
        }
    }

    /// A consumer of every track: a smaller shape asked by another track than the one that
    /// asked the shape before is covered, never taken for a trim, and never brings the floor
    /// down, so that no family is made too small for the first track.
    #[test]
    fn a_smaller_shape_of_another_track_is_no_trim() {
        let wants = ConsumerWants {
            key: ConsumerKey(name_key("scene")),
            module: ModuleName("reserve_unit"),
            tracks: ConsumerTracks::All,
            placements: true,
            channels: ChannelRanks::new(),
        };
        let (Some(one), Some(four)) = (NonZeroU32::new(1), NonZeroU32::new(4)) else {
            panic!("counts");
        };
        let steps = 4;
        let mut reserve =
            ConsumerReserve::new(&wants, four, one).unwrap_or_else(|error| panic!("{error}"));
        reserve.grow(0, steps, 4);
        let large = FamilyShape {
            lanes: steps,
            kept: 1,
            room: 1_024,
            spare: 0,
        };
        let small = FamilyShape { room: 64, ..large };
        let other = TrackId::from_raw(1);
        let _first = reserve.take_empty(TrackId::MAIN, steps, Some(large));
        let _second = reserve.take_empty(other, steps, Some(small));
        assert_eq!(
            reserve.placements.shape,
            Some(large),
            "covered, not replaced"
        );
        // Converged on the large shape; the smaller shape of the other track, which the packages
        // hold, never brings the floor down under what the main track asks.
        reserve.grow(0, steps, 4);
        assert_eq!(reserve.placements.floor, Some(large));
        let _third = reserve.take_empty(other, steps, Some(small));
        assert_eq!(
            reserve.placements.floor,
            Some(large),
            "the floor of the main track kept"
        );
    }

    /// A consumer of every track: when the track that held the peak is trimmed, the packages and
    /// the lanes they share come down to what the tracks ask still, the largest of them.
    #[test]
    fn a_trim_of_the_largest_track_brings_the_packages_of_every_track_down() {
        let Some(one) = NonZeroU32::new(1) else {
            panic!("counts");
        };
        let steps = 16;
        let mut reserve = ConsumerReserve::new(&scene_wants(), one, one)
            .unwrap_or_else(|error| panic!("{error}"));
        reserve.grow(0, steps, 1);
        let peak = FamilyShape {
            lanes: steps,
            kept: 1,
            room: 4_096,
            spare: 15,
        };
        let other = FamilyShape { room: 512, ..peak };
        let trimmed = FamilyShape { room: 64, ..peak };
        let mut take = |track: TrackId, shape: FamilyShape| {
            let taken = reserve.take_empty(track, steps, Some(shape));
            reserve.hold(taken.into_iter());
            let _ = reserve.release_through(FrameIndex(0));
            while reserve.reshape_now() {
                reserve.grow(0, steps, 1);
            }
            reserve.placements.bytes()
        };
        let bytes_at = |shape: FamilyShape| shape.spare * shape.room * size_of::<TransformRecord>();
        let second = TrackId::from_raw(1);
        // A track's first shape is noted when a place is kept for it: twice, at the most.
        for _ in 0..2 {
            assert_eq!(take(TrackId::MAIN, peak), bytes_at(peak));
            assert_eq!(take(second, other), bytes_at(peak), "covered");
        }
        assert_eq!(
            take(TrackId::MAIN, trimmed),
            bytes_at(other),
            "down to what the other track asks"
        );
        assert_eq!(take(second, trimmed), bytes_at(trimmed), "down with it");
    }

    /// The shape of a peak of `lanes` lanes.
    fn peak_of(lanes: usize) -> FamilyShape {
        FamilyShape {
            lanes,
            kept: 1,
            room: 4_096,
            spare: lanes - 1,
        }
    }

    /// Takes a slot of `track` that asks `shape`, gives it back, and grows `reserve` while it asks.
    fn take_and_grow(reserve: &mut ConsumerReserve, track: TrackId, shape: FamilyShape) {
        let taken = reserve.take_empty(track, shape.lanes, Some(shape));
        reserve.hold(taken.into_iter());
        let _ = reserve.release_through(FrameIndex(0));
        while reserve.reshape_now() {
            reserve.grow(0, shape.lanes, 1);
        }
    }

    /// A track removed asks nothing more: the packages and the lanes they share come down to what
    /// the others ask, to nothing without another.
    #[test]
    fn a_track_removed_keeps_no_lane() {
        let Some(one) = NonZeroU32::new(1) else {
            panic!("counts");
        };
        let mut reserve = ConsumerReserve::new(&scene_wants(), one, one)
            .unwrap_or_else(|error| panic!("{error}"));
        let peak = peak_of(16);
        let other = FamilyShape { room: 64, ..peak };
        let second = TrackId::from_raw(1);
        for _ in 0..2 {
            take_and_grow(&mut reserve, TrackId::MAIN, other);
            take_and_grow(&mut reserve, second, peak);
        }
        let bytes_at = |shape: FamilyShape| shape.spare * shape.room * size_of::<TransformRecord>();
        assert_eq!(reserve.placements.bytes(), bytes_at(peak));
        for (lives, bytes) in [(Some(TrackId::MAIN), bytes_at(other)), (None, 0)] {
            reserve.keep_tracks(&|track| Some(track) == lives);
            assert!(reserve.reshape_now(), "brought down");
            reserve.grow(0, 16, 1);
            assert_eq!(reserve.placements.bytes(), bytes);
            reserve.keep_tracks(&|track| Some(track) == lives);
            assert!(!reserve.reshape_now(), "once");
        }
    }

    /// A consumer that leaves leaves the whole memory of its reserve, not freed, to the worker
    /// that takes it.
    #[test]
    fn a_reserve_let_go_holds_nothing_and_frees_nothing() {
        let (mut reserve, account) = counted_reserve("test.frame.reserve_let_go");
        take_and_grow(&mut reserve, TrackId::MAIN, peak_of(16));
        let held = account.stats().reserved_bytes;
        assert!(held > 0);
        let mut gone = GoneLanes::default();
        reserve.let_go(&mut gone);
        assert_eq!(reserve.bytes(), 0);
        assert_eq!(account.stats().reserved_bytes, held, "freed there");
        drop(gone);
        assert_eq!(account.stats().reserved_bytes, 0, "freed with what took it");
    }

    /// A reserve of one package of a slot, its lanes of the placements counted under an account of
    /// the test alone.
    fn counted_reserve(name: &'static str) -> (ConsumerReserve, MemoryAccount) {
        let (Some(one), Ok(account)) = (NonZeroU32::new(1), t3dd_alloc::declare_account(name))
        else {
            panic!("a count and an account");
        };
        let mut reserve = ConsumerReserve::new(&scene_wants(), one, one)
            .unwrap_or_else(|error| panic!("{error}"));
        reserve.account = account;
        reserve.grow(0, 16, 1);
        (reserve, account)
    }

    /// The lanes a larger step makes again are not freed on the thread of the conductor either: they
    /// wait with those given up.
    #[test]
    fn the_lanes_made_larger_wait_for_a_worker() {
        let (mut reserve, account) = counted_reserve("test.frame.reserve_larger");
        let peak = peak_of(16);
        take_and_grow(
            &mut reserve,
            TrackId::MAIN,
            FamilyShape { room: 64, ..peak },
        );
        let before = account.stats().reserved_bytes;
        take_and_grow(&mut reserve, TrackId::MAIN, peak);
        let mut gone = GoneLanes::default();
        reserve.take_gone(&mut gone);
        let both = account.stats().reserved_bytes;
        drop(gone);
        assert_eq!(both - account.stats().reserved_bytes, before, "freed there");
    }

    /// The buffers a reserve gives up as it comes down are not freed there, on the thread of the
    /// conductor: they wait, whole, for the worker that takes them.
    #[test]
    fn the_lanes_given_up_wait_for_a_worker() {
        let Some(one) = NonZeroU32::new(1) else {
            panic!("counts");
        };
        let mut reserve = ConsumerReserve::new(&scene_wants(), one, one)
            .unwrap_or_else(|error| panic!("{error}"));
        let peak = peak_of(16);
        reserve.grow(0, peak.lanes, 1);
        take_and_grow(&mut reserve, TrackId::MAIN, peak);
        let trimmed = FamilyShape {
            room: 64,
            spare: 2,
            ..peak
        };
        take_and_grow(&mut reserve, TrackId::MAIN, trimmed);
        let waiting: usize = reserve
            .placements
            .gone
            .iter()
            .map(FrameBuffer::capacity)
            .sum();
        let packages = reserve.empty.len();
        assert_eq!(waiting, (peak.spare + packages * peak.kept) * peak.room);
        let mut gone = GoneLanes::default();
        reserve.take_gone(&mut gone);
        assert!(!gone.is_empty() && reserve.placements.gone.is_empty());
    }

    /// A track removed leaves nothing either in the lanes of a channel its consumer reads.
    #[test]
    fn a_track_removed_keeps_no_lane_of_a_channel() {
        let Some(one) = NonZeroU32::new(1) else {
            panic!("counts");
        };
        let channel = crate::test_support::test_channel("test.frame.reserve_channel");
        let mut wants = scene_wants();
        assert!(wants.channels.push(channel).is_ok());
        let mut reserve =
            ConsumerReserve::new(&wants, one, one).unwrap_or_else(|error| panic!("{error}"));
        reserve
            .add_channel(channel)
            .unwrap_or_else(|error| panic!("{error}"));
        let peak = peak_of(16);
        let other = FamilyShape { room: 64, ..peak };
        let gone = TrackId::from_raw(1);
        let account = channel.account();
        // A slot of each track that asks its shape of the channel, again once the growth made the
        // place of its track.
        for (track, shape) in [(TrackId::MAIN, other), (gone, peak)].repeat(2) {
            if reserve.reshape_now() {
                reserve.grow(0, 16, 1);
            }
            let mut slot = KeptLane::empty::<u32>(account, 16);
            let Some(families) = slot.families_mut::<u32>() else {
                panic!("the families of the channel");
            };
            families.head.set_shape(shape);
            let package = KeptLane::empty::<u32>(account, 16);
            let Some(Some(stock)) = reserve.stocks.first_mut() else {
                panic!("the stock of the channel");
            };
            let _short = stock.covers(track, &package, &slot, true);
        }
        let channel_bytes = |reserve: &mut ConsumerReserve| {
            reserve.grow(0, 16, 1);
            reserve
                .stocks
                .iter()
                .flatten()
                .map(|stock| stock.bytes())
                .sum::<usize>()
        };
        let bytes_at = |shape: FamilyShape| shape.spare * shape.room * size_of::<u32>();
        assert_eq!(channel_bytes(&mut reserve), bytes_at(peak));
        reserve.keep_tracks(&|track| track != gone);
        assert!(reserve.reshape_now(), "brought down");
        assert_eq!(channel_bytes(&mut reserve), bytes_at(other));
    }

    /// A reserve below its bound asks to grow at each image found short; at its bound, a slot
    /// lent is only counted: it says it once as it reaches the bound, and asks nothing more.
    #[test]
    fn at_its_bound_a_reserve_is_only_counted() {
        let wants = scene_wants();
        let Some(one) = NonZeroU32::new(1) else {
            panic!("a reserve");
        };
        let steps = 4;
        let mut reserve =
            ConsumerReserve::new(&wants, one, one).unwrap_or_else(|error| panic!("{error}"));
        // Said one package, bound two: one image more at most.
        reserve.grow(0, steps, 1);
        let taken = reserve.take_empty(TrackId::MAIN, steps, None);
        reserve.hold(taken.into_iter());
        assert!(reserve.take_empty(TrackId::MAIN, steps, None).is_none());
        assert!(reserve.note_short(), "below its bound, said");
        assert!(reserve.short_now(), "below its bound, grown");
        reserve.grow(1, steps, 1);
        let taken = reserve.take_empty(TrackId::MAIN, steps, None);
        reserve.hold(taken.into_iter());
        assert!(reserve.take_empty(TrackId::MAIN, steps, None).is_none());
        assert!(reserve.note_short(), "said once as it reaches its bound");
        assert!(!reserve.short_now(), "at its bound, no growth asked");
        assert!(!reserve.note_short(), "never said again");
        assert!(!reserve.short_now());
        assert_eq!(reserve.short(), 3, "every slot lent counted");
        assert_eq!(reserve.held(), 2, "no package past its bound");
    }
}

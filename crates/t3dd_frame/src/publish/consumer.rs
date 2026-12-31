//! The consumers of the slots
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` and
//! `005-scene-immobile-et-latence.md`, `002-architecture-conducteur-et-lots.md` A55.2 to 5): what a module receives at each
//! image of its output stage, without waiting, without allocating, without copying a record.
//!
//! - **What a consumer is.** An object of its module (`SlotConsumer`), which says once, when it
//!   is inscribed, what it wants (`ConsumerWants`): its key (the scene it feeds), the tracks it
//!   follows, whether it takes the lanes of the transforms, and its channels. It lives in the
//!   owned input of the images of its stage (`ImageInput`), next to the slots taken; only the
//!   head node of the image reaches it, in `&mut`: no lock, nothing shared.
//! - **The exchange, without a copy.** For each slot the image took, of a track it follows and
//!   that its key has not taken yet, the vector of the lanes of the transforms is exchanged
//!   against an empty vector of its reserve (three words, whatever the count of the lanes), and
//!   each channel it wants against an empty lane of the same type; the index of the steps of
//!   the slot is copied into the package (a few numbers and ends, never a record). The slot
//!   keeps empty lanes with their capacity for its next lot of steps.
//! - **The call.** `SlotConsumer::receive`, once per image even without a slot: the number of
//!   the image, the instant shown, the channel presented late, and the packages taken.
//! - **Given back after the images in flight.** A package stays in the reserve of its consumer,
//!   with its lanes, until the consumer gives it back (`ConsumerReserve::release_through`): the
//!   render gives back what the graphics card finished reading.
//! - **A short reserve makes nothing wait.** Without an empty package, the slot is lent for the
//!   call only (`TakenSlot::held` false), counted, and the reserve grows at the next point of
//!   service of the stage, off the image.
//! - **One taking per family and per channel.** What a key took of a slot is no longer in it for
//!   the next stage: the slot marks it, and a consumer of the same key further on receives the
//!   numbers of the steps with `already_taken` true, and nothing else.

mod reserve;
mod stock;

use t3dd_alloc::FrameBuffer;
use t3dd_base::{FrameIndex, ModuleName, NameKey, TrackId};

pub use reserve::ConsumerReserve;
pub(crate) use reserve::{NotTaken, Package};

use super::channel::{ChannelRank, PublishChannel, StepLanes};
use super::record::TransformRecord;
use crate::clock::{RealAnchor, SimClock};
use crate::interp::DisplayInstant;
use crate::ring::FrameSlot;
use crate::settings::CONSUMER_CHANNELS_MOST;

/// Fixed (structure): the room of the ranks a consumer says it wants, the highest bound of
/// `frame.consumers.max_channels`.
const RANKS_ROOM: usize = CONSUMER_CHANNELS_MOST as usize;

/// The key of a consumer: the scene it feeds. The render gives one per scene of the graphics
/// card, so one per device, and a consumer per stage it serves, all of the same key: what one
/// of them took of a slot, the others find taken.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ConsumerKey(pub NameKey);

/// The tracks a consumer follows.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ConsumerTracks {
    /// Every track.
    All,
    /// One track.
    One(TrackId),
}

impl ConsumerTracks {
    /// Whether it follows `track`.
    #[inline]
    pub fn follows(self, track: TrackId) -> bool {
        match self {
            Self::All => true,
            Self::One(one) => one == track,
        }
    }

    /// Whether it and `other` follow a track in common.
    #[inline]
    pub(crate) fn meets(self, other: Self) -> bool {
        match (self, other) {
            (Self::One(a), Self::One(b)) => a == b,
            _ => true,
        }
    }
}

/// The ranks of the channels a consumer wants, kept in place: at most
/// `frame.consumers.max_channels` of them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ChannelRanks {
    ranks: [ChannelRank; RANKS_ROOM],
    len: u8,
}

impl Default for ChannelRanks {
    fn default() -> Self {
        Self::new()
    }
}

impl ChannelRanks {
    /// No channel.
    pub const fn new() -> Self {
        // The room past `len` is never read: the first rank fills it.
        Self {
            ranks: [ChannelRank::of(0); RANKS_ROOM],
            len: 0,
        }
    }

    /// Adds the rank of `channel`; a rank already there is kept once.
    ///
    /// # Errors
    ///
    /// The rank comes back past the highest bound of `frame.consumers.max_channels`.
    pub fn push<T: Copy + Send + 'static>(
        &mut self,
        channel: PublishChannel<T>,
    ) -> Result<(), ChannelRank> {
        let rank = channel.rank();
        if self.contains(rank) {
            return Ok(());
        }
        let Some(place) = self.ranks.get_mut(usize::from(self.len)) else {
            return Err(rank);
        };
        *place = rank;
        self.len += 1;
        Ok(())
    }

    /// The ranks, in the order they were added.
    #[inline]
    pub fn as_slice(&self) -> &[ChannelRank] {
        self.ranks.get(..usize::from(self.len)).unwrap_or(&[])
    }

    /// The place of `rank` among them.
    #[inline]
    pub(crate) fn place_of(&self, rank: ChannelRank) -> Option<usize> {
        self.as_slice().iter().position(|&held| held == rank)
    }

    /// Whether `rank` is among them.
    #[inline]
    pub(crate) fn contains(&self, rank: ChannelRank) -> bool {
        self.as_slice().contains(&rank)
    }

    /// Whether `other` names the same channels, in any order: each rank is kept once (`push`), so
    /// the same count and each rank of one in the other say it.
    #[inline]
    pub(crate) fn same_set(&self, other: &Self) -> bool {
        self.len == other.len && self.as_slice().iter().all(|&rank| other.contains(rank))
    }
}

/// What a consumer wants, said once at its inscription.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ConsumerWants {
    /// Its key: the scene it feeds.
    pub key: ConsumerKey,
    /// Its module.
    pub module: ModuleName,
    /// The tracks it follows.
    pub tracks: ConsumerTracks,
    /// Whether it takes the lanes of the transforms, the head lane among them.
    pub placements: bool,
    /// The channels it takes.
    pub channels: ChannelRanks,
}

/// What a consumer takes of a slot, under the number of its key: the mark it leaves in the slot,
/// whether it takes the family of the transforms, and its channels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Taking {
    /// The number of its key (never 0).
    pub(crate) key: u32,
    /// Whether it takes the lanes of the transforms.
    pub(crate) placements: bool,
    /// The channels it takes.
    pub(crate) channels: ChannelRanks,
}

/// A consumer of the slots of an output stage, inscribed by its module through the board of
/// the outputs (`OutputBoard::add_consumer`).
pub trait SlotConsumer: Send {
    /// What it wants: read once, when it is inscribed.
    fn wants(&self) -> &ConsumerWants;
    /// Its reserve: the empty families of lanes it exchanges, and the packages it holds. Emptied
    /// as the consumer leaves its stage, before it falls: its `Drop` finds no package in it.
    fn reserve(&mut self) -> &mut ConsumerReserve;
    /// What the image gives it, once per image of its stage, slots or not: it never waits and
    /// never allocates; it keeps nothing of `feed` past the call, but its packages, which are its
    /// own until it gives them back.
    fn receive(&mut self, feed: &SlotFeed<'_>);
    /// It missed steps since it was inscribed (an image that took them was lost before its call
    /// returned, or its stage was hidden), and the complete publication that makes up for them was
    /// asked again: it comes with the next step of the tracks it follows. On a paused track no step
    /// comes by itself: whoever may ask one learns it here. Once per loss, on the conductor's
    /// thread, its image home: it never waits and never allocates. Nothing by default.
    fn publication_asked_again(&mut self) {}
}

/// A step of a slot taken, as its consumer reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TakenStep {
    /// The step (`clock.tick`, its number) and its instants.
    pub clock: SimClock,
    /// Whether it is a complete publication, which opens a run of publications: the consumer
    /// replaces its whole state of the track by it.
    pub complete: bool,
    /// The real anchor of the lot that played it.
    pub real: Option<RealAnchor>,
    /// Whether placements of steps before it were left out, its stage being late: its records say
    /// all they said, and what each entity was at the step before is not known, so that none
    /// slides into it.
    pub after_gap: bool,
    /// Whether the key of the package that holds it had it already as the package took its slot:
    /// what cuts the runs of a package read again (`KeptSlots`). False in the steps lent.
    had: bool,
    /// Its rank among the steps of its slot: what its values in a channel are read by.
    rank: u32,
    /// Where its segment of the lanes of the transforms starts and ends.
    from: u32,
    to: u32,
}

impl TakenStep {
    /// The steps of `slot` from that of rank `opening` on, in their order, pushed into `into`.
    /// Within its room: no allocation.
    #[inline]
    pub(crate) fn copy_index(slot: &FrameSlot, opening: usize, into: &mut Vec<Self>) {
        let steps = slot.step_index();
        let mut before = opening
            .checked_sub(1)
            .and_then(|last| steps.get(last))
            .map_or(0, |step| step.ends.transforms);
        for (rank, step) in steps.iter().enumerate().skip(opening) {
            into.push(Self {
                clock: step.clock,
                complete: step.complete,
                real: step.real,
                after_gap: step.after_gap,
                had: false,
                rank: t3dd_base::saturated_u32(rank),
                from: before,
                to: step.ends.transforms,
            });
            before = step.ends.transforms;
        }
    }

    /// The segment of the lanes of the transforms.
    #[inline]
    fn segment(&self) -> core::ops::Range<u32> {
        self.from..self.to
    }
}

/// How the image gave a consumer a run of the steps of one slot, in their order: steps its key
/// had already, in a stage before, or steps it had not. A joined slot may give several runs, the
/// marks of its steps cut it (`FrameSlot::had_at`; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` A38.14 (c), issue
/// request 61).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FeedEntry {
    /// Where the run is read.
    pub(crate) from: FeedSource,
    /// Its steps, from and to: among the steps of the package for a slot taken, among the steps
    /// lent otherwise.
    pub(crate) steps: (u32, u32),
    /// Whether its key had these steps already: their numbers only.
    pub(crate) already: bool,
}

/// Where a run of the steps of a slot is read (`FeedEntry`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FeedSource {
    /// Taken: the package of this place among the packages taken by the image.
    Held(u16),
    /// Lent for the call: the slot of this place among the slots taken, its steps in the steps
    /// lent.
    Lent(u16),
    /// Had already by its key, every step of it: the track of the slot, its steps in the steps
    /// lent.
    Had(TrackId),
}

/// What the image gives each of its consumers (`SlotConsumer::receive`).
pub struct SlotFeed<'f> {
    /// The number of the image.
    pub image: FrameIndex,
    /// The instant it shows.
    pub instant: DisplayInstant,
    /// The channel presented late of the image: a record per entity presented late.
    pub late: &'f [TransformRecord],
    /// The version of `late`: it moves only when a record of it changes.
    pub late_version: u64,
    pub(crate) entries: &'f [FeedEntry],
    pub(crate) packages: &'f [Package],
    pub(crate) slots: &'f [FrameSlot],
    pub(crate) lent_steps: &'f [TakenStep],
    pub(crate) channels: &'f ChannelRanks,
}

impl<'f> SlotFeed<'f> {
    /// The slots taken at this image, in the order of the steps: a joined slot whose key had only
    /// some of its steps comes once per run, the steps that key had already apart from the
    /// others, in their order.
    #[inline]
    pub fn taken(&self) -> TakenSlots<'f> {
        TakenSlots {
            entries: self.entries.iter(),
            packages: self.packages,
            slots: self.slots,
            lent_steps: self.lent_steps,
            channels: self.channels,
        }
    }
}

/// The slots taken by an image, for one consumer: no allocation.
pub struct TakenSlots<'f> {
    entries: core::slice::Iter<'f, FeedEntry>,
    packages: &'f [Package],
    slots: &'f [FrameSlot],
    lent_steps: &'f [TakenStep],
    channels: &'f ChannelRanks,
}

impl<'f> Iterator for TakenSlots<'f> {
    type Item = TakenSlot<'f>;

    #[inline]
    fn next(&mut self) -> Option<TakenSlot<'f>> {
        let entry = *self.entries.next()?;
        let (from, to) = entry.steps;
        let run = |steps: &'f [TakenStep]| steps.get(from as usize..to as usize).unwrap_or(&[]);
        let (track, steps, source) = match entry.from {
            FeedSource::Held(package) => {
                let package = self.packages.get(usize::from(package))?;
                (
                    package.track(),
                    run(package.steps()),
                    TakenSource::Package(package),
                )
            }
            FeedSource::Lent(slot) => {
                let slot = self.slots.get(usize::from(slot))?;
                (slot.track(), run(self.lent_steps), TakenSource::Slot(slot))
            }
            FeedSource::Had(track) => (track, run(self.lent_steps), TakenSource::Taken),
        };
        let source = if entry.already {
            TakenSource::Taken
        } else {
            source
        };
        Some(TakenSlot {
            track,
            steps,
            source,
            channels: self.channels,
        })
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.entries.size_hint()
    }
}

impl ExactSizeIterator for TakenSlots<'_> {}

/// The slots of the packages a consumer holds of one image, read again after its call
/// (`ConsumerReserve::kept`): given as `SlotFeed::taken` gave them, the steps the key had already
/// apart from the others. A borrow of the reserve: no copy, no allocation.
pub struct KeptSlots<'r> {
    packages: core::slice::Iter<'r, Package>,
    /// The package being read, and its steps not given yet.
    open: Option<(&'r Package, &'r [TakenStep])>,
    channels: &'r ChannelRanks,
}

impl<'r> KeptSlots<'r> {
    /// The slots of `packages`, of a consumer that wants `channels`.
    fn new(packages: &'r [Package], channels: &'r ChannelRanks) -> Self {
        Self {
            packages: packages.iter(),
            open: None,
            channels,
        }
    }
}

impl<'r> Iterator for KeptSlots<'r> {
    type Item = TakenSlot<'r>;

    #[inline]
    fn next(&mut self) -> Option<TakenSlot<'r>> {
        loop {
            if let Some((package, steps)) = self.open
                && let Some(first) = steps.first()
            {
                let run = steps.iter().take_while(|step| step.had == first.had);
                let (steps, left) = steps.split_at(run.count());
                self.open = Some((package, left));
                return Some(TakenSlot {
                    track: package.track(),
                    steps,
                    source: if first.had {
                        TakenSource::Taken
                    } else {
                        TakenSource::Package(package)
                    },
                    channels: self.channels,
                });
            }
            let package = self.packages.next()?;
            self.open = Some((package, package.steps()));
        }
    }
}

/// Where a slot taken is read.
#[derive(Clone, Copy)]
enum TakenSource<'f> {
    /// The package the consumer holds.
    Package(&'f Package),
    /// The slot itself, lent for the call.
    Slot(&'f FrameSlot),
    /// Nothing: its key took it already.
    Taken,
}

/// One slot an image gave a consumer.
pub struct TakenSlot<'f> {
    track: TrackId,
    steps: &'f [TakenStep],
    source: TakenSource<'f>,
    channels: &'f ChannelRanks,
}

impl<'f> TakenSlot<'f> {
    /// The track that wrote it.
    #[inline]
    pub fn track(&self) -> TrackId {
        self.track
    }

    /// Its steps, in their order.
    #[inline]
    pub fn steps(&self) -> &'f [TakenStep] {
        self.steps
    }

    /// The lanes of every entity `step` changed, the head lane first: the disappearance of an
    /// index always before the record of its new owner. Empty for a slot its key took already.
    #[inline]
    pub fn placements(&self, step: &TakenStep) -> &'f [FrameBuffer<TransformRecord>] {
        match self.source {
            TakenSource::Package(package) => package.lanes(step.segment()),
            TakenSource::Slot(slot) => slot.publication().transforms().segment(step.segment()),
            TakenSource::Taken => &[],
        }
    }

    /// The lanes `channel` published at `step`, its head lanes apart from the lanes of its blocks
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A57.8 (b)); empty for a channel the consumer does not want, or a slot its key
    /// took already.
    #[inline]
    pub fn channel<T: Copy + Send + 'static>(
        &self,
        channel: PublishChannel<T>,
        step: &TakenStep,
    ) -> StepLanes<'f, T> {
        let rank = step.rank as usize;
        match self.source {
            TakenSource::Package(package) => self
                .channels
                .place_of(channel.rank())
                .map_or_else(StepLanes::default, |place| {
                    package.channel_of_step::<T>(place, rank)
                }),
            TakenSource::Slot(slot) => {
                if self.channels.place_of(channel.rank()).is_none() {
                    return StepLanes::default();
                }
                slot.publication().channels().of_step(channel, rank)
            }
            TakenSource::Taken => StepLanes::default(),
        }
    }

    /// Whether its key took it already, in a stage before: only the numbers of its steps are
    /// given.
    #[inline]
    pub fn already_taken(&self) -> bool {
        matches!(self.source, TakenSource::Taken)
    }

    /// Whether the consumer holds it until it gives it back (`ConsumerReserve::release_through`),
    /// and may read it again until then (`ConsumerReserve::kept`);
    /// false for a slot lent for the call only, its reserve short, which the consumer copies
    /// what it keeps of, under its own care.
    #[inline]
    pub fn held(&self) -> bool {
        matches!(self.source, TakenSource::Package(_))
    }
}

/// What feeding the consumers of an image did (`ImageInput::feed_consumers`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FeedReport {
    /// The consumers called.
    pub consumers: u16,
    /// The slots taken into a package.
    pub slots_taken: u32,
    /// The steps given, every consumer together.
    pub steps_given: u32,
    /// The slots lent for want of an empty package.
    pub lent: u32,
}

//! The consumers of the slots on the conductor's side
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` and
//! `009-surface-de-commande.md`, `002-architecture-conducteur-et-lots.md` A55.2, 5, 7 and 9): the queue of the requests of
//! inscription on the board of the outputs, the lease a module keeps, the places of the consumers
//! and what the commands read of them, the application of the requests and of the leases dropped
//! between two cycles, the conflicts, and what the head node of an image feeds each consumer with.
//!
//! **Inscribing.** A module deposits its consumer on the board (`OutputBoard::add_consumer`), off
//! the image, from any thread: a case of answer and a place of the queue of
//! `frame.consumers.requests_max` requests, taken by compare-exchange, the news raised in the
//! summary word of the requests; no lock, no allocation. It keeps the lease (`ConsumerLease`).
//! The conductor applies the request between two cycles, once the input of the stage is home
//! (never during an image): the conflicts judged, its place taken, its reserve grown by the
//! margin, a complete publication asked of each track it follows; then the case says `Added` or
//! `Refused(code)`.
//!
//! **Leaving.** The lease dropped raises the bit « leaving » of the place of the consumer, only in
//! its own generation, and the news: the conductor takes the consumer out of the input of its
//! stage between two cycles, once its image is home; the consumer falls on the conductor's
//! thread, waiting for nothing.

use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use arc_swap::ArcSwapOption;
use t3dd_alloc::{FrameBuffer, MemoryAccount};
use t3dd_base::{EngineError, ErrorCode, FrameIndex, NameKey, TrackId, message};

use super::activity::{
    CaseView, LeaseHold, OutputBoard, PLACE_HELD, RequestDesk, left, place_generation,
    raise_leaving, room,
};
use super::output::OutputId;
use super::request::ImageRequests;
use crate::commands::{FrameChannelListCommand, FrameConsumerListCommand};
use crate::interp::DisplayInstant;
use crate::publish::{
    ChannelRanks, ChannelRegistry, ConsumerKey, ConsumerTracks, ConsumerWants, FeedEntry,
    FeedReport, FeedSource, GoneLanes, NotTaken, Package, SlotConsumer, SlotFeed, TakenStep,
    Taking, TransformRecord, type_mismatch_of_rank,
};
use crate::ring::FrameSlot;
use crate::settings::FrameConsumerSettings;
use crate::track::FrameError;

/// Fixed (structure): the segments of the table of the places of the consumers, each twice as
/// long as the one before, from one: enough for every place a `u16` names.
const PLACE_SEGMENTS: usize = u16::BITS as usize + 1;

/// A request of a module to inscribe a consumer of the slots of a stage.
pub(crate) struct ConsumerRequest {
    /// The stage.
    pub(crate) stage: OutputId,
    /// The generation of its place, as the module was given it.
    pub(crate) generation: u32,
    /// The consumer.
    pub(crate) consumer: Box<dyn SlotConsumer>,
}

/// What the commands read of a consumer: written by the conductor when it is inscribed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ConsumerView {
    /// Its stage.
    pub(crate) stage: u16,
    /// Its module.
    pub(crate) module: &'static str,
    /// Its key.
    pub(crate) key: NameKey,
    /// The tracks it follows.
    pub(crate) tracks: ConsumerTracks,
    /// Whether it takes the lanes of the transforms.
    pub(crate) placements: bool,
    /// The channels it takes.
    pub(crate) channels: ChannelRanks,
}

/// What a consumer did, as the conductor writes it back after each image of its stage.
#[derive(Default, Debug)]
struct ConsumerCounts {
    images: AtomicU64,
    steps: AtomicU64,
    held: AtomicU64,
    bytes: AtomicU64,
    lent: AtomicU64,
    /// Raised by `frame.consumer.list` and when the place is taken: the bytes of the reserve,
    /// a walk of its packages, are counted again at the next image of its stage, and only then.
    bytes_wanted: AtomicBool,
}

/// The place of a consumer on the board: its word (generation, held, leaving), what the commands
/// read of it, and its counts.
#[derive(Debug, Default)]
struct ConsumerPlace {
    life: AtomicU64,
    view: ArcSwapOption<ConsumerView>,
    counts: ConsumerCounts,
}

/// A consumer as `frame.consumer.list` gives it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ConsumerListed {
    /// Its place.
    pub(crate) place: u16,
    /// What it is.
    pub(crate) view: ConsumerView,
    /// The images it was fed.
    pub(crate) images: u64,
    /// The steps given to it.
    pub(crate) steps: u64,
    /// The packages it holds.
    pub(crate) held: u64,
    /// The bytes its reserve holds, as of the image after the place was taken or after the
    /// last listing.
    pub(crate) bytes: u64,
    /// The images a slot was lent to it, its reserve short.
    pub(crate) lent: u64,
}

/// The consumers a board holds: the desk of their requests, their places, and the defaults of
/// their settings. Shared by the board, the leases and the conductor.
#[derive(Debug)]
pub(crate) struct ConsumerDesk {
    pub(crate) desk: RequestDesk<ConsumerRequest>,
    requests: Arc<ImageRequests>,
    places: [OnceLock<Box<[ConsumerPlace]>>; PLACE_SEGMENTS],
    /// The places made, published after each is.
    made: AtomicUsize,
    /// Whether a lease dropped since the conductor last looked.
    leaving: AtomicBool,
    /// The packages thrown because a consumer panicked in its call, every stage together.
    thrown: AtomicU64,
    /// The calls of a consumer that panicked, every stage together.
    panics: AtomicU64,
    /// The settings of the consumers where the copies of a stage say none.
    pub(crate) settings: FrameConsumerSettings,
    /// By case of answer, the stage and the generation its last request named (the stage in the
    /// high half, the generation in the low): what `frame.consumer.list` says of each lease that
    /// waits. Written at the deposit, after the case is taken: a listing at that instant may name
    /// the stage of the request before it.
    named: Box<[AtomicU64]>,
}

/// A request of inscription whose answer is not read yet, as `frame.consumer.list` gives it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WaitingLease {
    /// The rank of its case.
    pub(crate) case: u16,
    /// The stage it names, and the generation of that stage.
    pub(crate) output: u16,
    pub(crate) generation: u32,
    /// What its case holds.
    pub(crate) state: CaseView,
}

impl ConsumerDesk {
    /// The consumers of a board whose requests are `requests`, under `settings`, its queue
    /// reserved now for `frame.consumers.requests_max` requests. Off the frame.
    pub(crate) fn new(requests: Arc<ImageRequests>, settings: FrameConsumerSettings) -> Self {
        let desk = RequestDesk::new(settings.requests_max);
        // One word per case of the desk, as many as it holds.
        let named = (0..desk.case_count()).map(|_| AtomicU64::new(0)).collect();
        Self {
            desk,
            requests,
            places: core::array::from_fn(|_| OnceLock::new()),
            made: AtomicUsize::new(0),
            leaving: AtomicBool::new(false),
            thrown: AtomicU64::new(0),
            panics: AtomicU64::new(0),
            named,
            settings,
        }
    }

    /// Deposits `request` (`OutputBoard::add_consumer`), the stage it names noted by its case.
    pub(crate) fn deposit(&self, request: ConsumerRequest) -> Result<u16, ConsumerRequest> {
        let named =
            t3dd_base::word_of_halves(request.generation, u32::from(request.stage.to_raw()));
        let case = self.desk.deposit(request, &self.requests)?;
        if let Some(word) = self.named.get(usize::from(case)) {
            word.store(named, Ordering::Relaxed);
        }
        Ok(case)
    }

    /// Each request of inscription whose answer is not read yet, in the order of the cases: its
    /// case, the stage it names and what its case holds. Off the image.
    pub(crate) fn waiting_leases(&self) -> impl Iterator<Item = WaitingLease> + '_ {
        self.desk.taken_cases().map(|(case, state)| {
            let named = self
                .named
                .get(usize::from(case))
                .map_or(0, |word| word.load(Ordering::Relaxed));
            WaitingLease {
                case,
                output: t3dd_base::saturated_u16_of_u32(t3dd_base::high_half(named)),
                generation: t3dd_base::low_half(named),
                state,
            }
        })
    }

    /// The place `place`, when it is made.
    #[inline]
    fn place(&self, place: u16) -> Option<&ConsumerPlace> {
        let at = usize::from(place);
        if at >= self.made.load(Ordering::Acquire) {
            return None;
        }
        let (segment, at) = t3dd_collections::doubling_segment(at, 1);
        self.places.get(segment)?.get()?.get(at)
    }

    /// A free place for a consumer inscribed, held now, and its generation; a new one when none
    /// is free. `None` when the 65 536 places are held. Off the frame, by the conductor alone.
    pub(crate) fn take_place(&self, view: ConsumerView) -> Option<(u16, u32)> {
        let made = self.made.load(Ordering::Acquire);
        let free = (0..made).find_map(|at| {
            let raw = u16::try_from(at).ok()?;
            let place = self.place(raw)?;
            (place.life.load(Ordering::Acquire) & PLACE_HELD == 0).then_some((raw, place))
        });
        let (raw, place) = match free {
            Some(found) => found,
            None => {
                let raw = u16::try_from(made).ok()?;
                let (segment, _) = t3dd_collections::doubling_segment(made, 1);
                let cell = self.places.get(segment)?;
                let length = 1_usize << segment;
                cell.get_or_init(|| (0..length).map(|_| ConsumerPlace::default()).collect());
                self.made.store(made + 1, Ordering::Release);
                (raw, self.place(raw)?)
            }
        };
        place.view.store(Some(Arc::new(view)));
        for count in [
            &place.counts.images,
            &place.counts.steps,
            &place.counts.held,
            &place.counts.bytes,
            &place.counts.lent,
        ] {
            count.store(0, Ordering::Relaxed);
        }
        place.counts.bytes_wanted.store(true, Ordering::Relaxed);
        let life = place.life.fetch_or(PLACE_HELD, Ordering::AcqRel);
        Some((raw, place_generation(life)))
    }

    /// Gives back the place `place`: its generation raised, its bits lowered, so that an old
    /// lease never touches the consumer that takes it again. Off the frame, by the conductor.
    pub(crate) fn give_place_back(&self, place: u16) {
        let Some(held) = self.place(place) else {
            return;
        };
        let generation = place_generation(held.life.load(Ordering::Acquire));
        held.view.store(None);
        held.life
            .store(u64::from(generation.wrapping_add(1)), Ordering::Release);
    }

    /// Whether the lease of the consumer of `place`, of `generation`, dropped.
    pub(crate) fn leaving(&self, place: u16, generation: u32) -> bool {
        self.place(place)
            .is_some_and(|held| left(&held.life, generation))
    }

    /// Counts `packages` thrown because a consumer panicked in its call: by the conductor.
    pub(crate) fn count_thrown(&self, packages: u64) {
        self.thrown.fetch_add(packages, Ordering::Relaxed);
    }

    /// Counts a call of a consumer that panicked: by the conductor.
    pub(crate) fn count_panic(&self) {
        self.panics.fetch_add(1, Ordering::Relaxed);
    }

    /// The calls of a consumer that panicked.
    pub(crate) fn panics(&self) -> u64 {
        self.panics.load(Ordering::Relaxed)
    }

    /// The packages thrown because a consumer panicked in its call.
    pub(crate) fn thrown(&self) -> u64 {
        self.thrown.load(Ordering::Relaxed)
    }

    /// Whether a lease dropped since the last look: read and lowered by the conductor.
    pub(crate) fn take_leaving(&self) -> bool {
        self.leaving.load(Ordering::Acquire) && self.leaving.swap(false, Ordering::AcqRel)
    }

    /// What a lease does when it drops, the consumer of `place` of `generation` added: its bit
    /// « leaving » raised in its own generation only, and the news told. No lock, no
    /// allocation, no wait.
    fn leave(&self, place: u16, generation: u32) {
        let Some(held) = self.place(place) else {
            return;
        };
        if raise_leaving(&held.life, generation) {
            self.leaving.store(true, Ordering::Release);
            self.requests.raise_stage_news();
        }
    }

    /// Writes back what `entry` did: after an image of its stage, on the conductor's thread. The
    /// bytes of its reserve only when a command asked for them since.
    pub(crate) fn write_counts(&self, entry: &mut ConsumerEntry) {
        let Some(held) = self.place(entry.place) else {
            return;
        };
        let counts = &held.counts;
        counts.images.store(entry.images, Ordering::Relaxed);
        counts.steps.store(entry.steps, Ordering::Relaxed);
        let reserve = entry.consumer.reserve();
        counts
            .held
            .store(u64::from(reserve.held()), Ordering::Relaxed);
        counts.lent.store(reserve.short(), Ordering::Relaxed);
        if counts.bytes_wanted.load(Ordering::Relaxed)
            && counts.bytes_wanted.swap(false, Ordering::Relaxed)
        {
            let bytes = u64::try_from(reserve.bytes()).unwrap_or(u64::MAX);
            counts.bytes.store(bytes, Ordering::Relaxed);
        }
    }

    /// The consumers held, of the stage `output` alone when given, in the order of their places:
    /// what `frame.consumer.list` reads. Off the frame.
    pub(crate) fn list(&self, output: Option<OutputId>) -> Vec<ConsumerListed> {
        let made = self.made.load(Ordering::Acquire);
        (0..made)
            .filter_map(|at| {
                let raw = u16::try_from(at).ok()?;
                let place = self.place(raw)?;
                if place.life.load(Ordering::Acquire) & PLACE_HELD == 0 {
                    return None;
                }
                let view = *place.view.load_full()?;
                if output.is_some_and(|output| output.to_raw() != view.stage) {
                    return None;
                }
                let counts = &place.counts;
                counts.bytes_wanted.store(true, Ordering::Relaxed);
                Some(ConsumerListed {
                    place: raw,
                    view,
                    images: counts.images.load(Ordering::Relaxed),
                    steps: counts.steps.load(Ordering::Relaxed),
                    held: counts.held.load(Ordering::Relaxed),
                    bytes: counts.bytes.load(Ordering::Relaxed),
                    lent: counts.lent.load(Ordering::Relaxed),
                })
            })
            .collect()
    }
}

/// The answer to a request of inscription, as its lease reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ConsumerState {
    /// The conductor has not applied the request yet.
    Waiting,
    /// The consumer is inscribed: it is fed from the next image of its stage.
    Added,
    /// The request was refused by this code: the consumer fell on the conductor's thread.
    Refused(ErrorCode),
}

/// The lease of a consumer a module inscribed (`OutputBoard::add_consumer`): owned by its module,
/// neither cloned nor copied. It holds its case of answer until the answer is read (`state`),
/// then the place of the consumer. Dropped, it takes the consumer out between two cycles: the one
/// way to remove it, which the stop of a module, its panic and a host dropped without a stop all
/// take. A drop never fails, never waits, never allocates.
#[derive(Debug)]
pub struct ConsumerLease {
    desk: Arc<ConsumerDesk>,
    held: LeaseHold,
}

impl ConsumerLease {
    /// The lease of the request of the case `case` of `desk`.
    pub(crate) fn of_case(desk: Arc<ConsumerDesk>, case: u16) -> Self {
        Self {
            desk,
            held: LeaseHold::Case(case),
        }
    }

    /// The answer to the request; read final, its case is given back at once.
    pub fn state(&mut self) -> ConsumerState {
        match self.desk.desk.read(&mut self.held) {
            LeaseHold::Case(_) => ConsumerState::Waiting,
            LeaseHold::Added { .. } => ConsumerState::Added,
            LeaseHold::Refused(code) => ConsumerState::Refused(code),
        }
    }
}

impl Drop for ConsumerLease {
    fn drop(&mut self) {
        if let Some((place, generation)) = self.desk.desk.let_go(self.held) {
            self.desk.leave(place, generation);
        }
    }
}

/// A consumer in the input of its stage: the consumer, its place and its generation on the
/// board, the key it takes under, what it wants, and what it was given.
pub(crate) struct ConsumerEntry {
    consumer: Box<dyn SlotConsumer>,
    pub(crate) place: u16,
    pub(crate) generation: u32,
    tracks: ConsumerTracks,
    taking: Taking,
    /// The tracks that published before it was inscribed, whose complete publication asked for it
    /// has not come yet: it is given nothing of them before.
    awaited: Vec<TrackId>,
    images: u64,
    steps: u64,
    /// Whether its last image lent it a slot, its reserve short: said once, when the image is
    /// home.
    pub(crate) short_image: bool,
    /// Whether the journal said its last panic: said once while it panics at each image, the
    /// panics after it counted only; lowered by a call that returns.
    pub(crate) panic_said: bool,
    /// Whether a complete publication was asked again for it, and it was not told yet.
    asked_again: bool,
    /// Whether it was told at an image it was lost at, and none fed it since: the losses after it
    /// are told only once an image feeds it, so that a consumer that fails at every image never
    /// asks a step for each.
    told_unfed: bool,
}

impl ConsumerEntry {
    /// Feeds the consumer at one image (`ImageInput::feed_consumers`): the slots exchanged into
    /// packages of its reserve, lent when it is short, given by their steps alone when its key
    /// took them already; then the call; then the packages into the reserve. No allocation: the
    /// scratch and the reserve are reserved off the image.
    pub(crate) fn feed(
        &mut self,
        taken: &mut [FrameSlot],
        scratch: &mut FeedScratch,
        (image, instant, late): (FrameIndex, DisplayInstant, &LateChannel),
        report: &mut FeedReport,
    ) {
        scratch.entries.clear();
        scratch.lent_steps.clear();
        let reserve = self.consumer.reserve();
        let (mut short, mut lanes_short) = (false, false);
        let mut steps = 0_u32;
        for (at, slot) in taken.iter_mut().enumerate() {
            if !self.tracks.follows(slot.track()) {
                continue;
            }
            let Some(opening) = opening_step(&mut self.awaited, &self.taking, slot) else {
                continue;
            };
            let Ok(at) = u16::try_from(at) else {
                break;
            };
            let passed = t3dd_base::saturated_u32(opening);
            steps = steps.saturating_add(slot.ticks().saturating_sub(passed));
            // The runs of the steps its key had already and of those it had not, read before the
            // taking marks them all: where they are read is said once it is known.
            let first = scratch.entries.len();
            if !scratch.push_runs(slot, &self.taking, opening) {
                // Every step had already: their numbers only.
                let from = scratch.lend_steps(slot, opening);
                scratch.place_runs(first, FeedSource::Had(slot.track()), from);
                continue;
            }
            match reserve.take_for(slot, &self.taking) {
                Ok(mut package) => {
                    package.take(slot, image, &self.taking, opening);
                    let place = t3dd_base::saturated_u16(scratch.packages.len());
                    scratch.packages.push(package);
                    scratch.place_runs(first, FeedSource::Held(place), 0);
                    report.slots_taken = report.slots_taken.saturating_add(1);
                }
                Err(why) => {
                    // Lent, it is had all the same: a consumer of the same key on a stage after
                    // never takes it again. A mark of its own, which the trim never reads.
                    slot.mark_lent(&self.taking);
                    let from = scratch.lend_steps(slot, opening);
                    scratch.place_runs(first, FeedSource::Lent(at), from);
                    match why {
                        NotTaken::Packages => short = true,
                        NotTaken::Lanes => lanes_short = true,
                    }
                    report.lent = report.lent.saturating_add(1);
                }
            }
        }
        self.short_image = short && reserve.note_short();
        if lanes_short && !short {
            reserve.note_lent();
        }
        let feed = SlotFeed {
            image,
            instant,
            late: &late.records,
            late_version: late.version,
            entries: &scratch.entries,
            packages: &scratch.packages,
            slots: taken,
            lent_steps: &scratch.lent_steps,
            channels: &self.taking.channels,
        };
        // Noted before the call and lowered after it: a call that panics leaves it raised, so the
        // conductor knows which consumer panicked when the image is home.
        scratch.calling = Some(self.place);
        self.consumer.receive(&feed);
        self.consumer.reserve().hold(scratch.packages.drain(..));
        scratch.calling = None;
        self.panic_said = false;
        self.images = self.images.saturating_add(1);
        self.steps = self.steps.saturating_add(u64::from(steps));
        report.consumers = report.consumers.saturating_add(1);
        report.steps_given = report.steps_given.saturating_add(steps);
    }

    /// The complete publication of `track` was asked for it: until it comes, a step that says only
    /// what moved is not given to it. Off the image: it allocates.
    pub(crate) fn await_complete(&mut self, track: TrackId) {
        if self.tracks.follows(track) && !self.awaited.contains(&track) {
            self.awaited.push(track);
        }
    }

    /// It missed steps of `track`, whose complete publication is asked again: until it comes it is
    /// given nothing of the track, and it is told once its image is home (`tell_asked_again`).
    /// Within the room reserved for the tracks: no allocation.
    pub(crate) fn await_complete_again(&mut self, track: TrackId) {
        if self.tracks.follows(track) {
            self.await_complete(track);
            self.asked_again = true;
        }
    }

    /// Room to await `tracks` tracks. Off the image.
    pub(crate) fn reserve_tracks(&mut self, tracks: usize) {
        self.awaited
            .reserve(tracks.saturating_sub(self.awaited.len()));
    }

    /// Its image is home, `fed` whether every consumer returned from its call: tells it that a
    /// complete publication was asked again for it, if one was. Two reads at the other images.
    #[inline]
    pub(crate) fn tell_asked_again(&mut self, fed: bool) {
        if self.asked_again && (fed || !self.told_unfed) {
            self.asked_again = false;
            self.told_unfed = !fed;
            self.consumer.publication_asked_again();
        } else if fed {
            self.told_unfed = false;
        }
    }

    /// Whether it takes channels, and not the placements: its key marks a slot that holds no lane
    /// of them apart (`FrameSlot::mark_had`).
    #[inline]
    pub(crate) fn takes_channels_alone(&self) -> bool {
        !self.taking.placements
    }

    /// Whether its reserve was found short since it last grew.
    #[inline]
    pub(crate) fn short_now(&mut self) -> bool {
        self.consumer.reserve().short_now()
    }

    /// Whether its packages are to be given the shape of the family of the transforms a slot
    /// keeps (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md`
    /// `010-reglages.md` A71), none added.
    #[inline]
    pub(crate) fn reshape_now(&mut self) -> bool {
        self.consumer.reserve().reshape_now()
    }

    /// Grows its reserve by the packages of `images` images, never past `most` images more than
    /// its consumer said, each holding the index of `steps` steps: at the point of service of its
    /// stage after an image found it short. Off the image.
    pub(crate) fn grow(&mut self, images: usize, steps: usize, most: usize) {
        self.consumer.reserve().grow(images, steps, most);
    }

    /// Forgets what the tracks `lives` says gone asked of its packages
    /// (`ConsumerReserve::keep_tracks`). Off the image.
    pub(crate) fn keep_tracks(&mut self, lives: &dyn Fn(TrackId) -> bool) {
        self.awaited.retain(|track| lives(*track));
        self.consumer.reserve().keep_tracks(lives);
    }

    /// Moves the buffers its growths gave up into `gone` (`ConsumerReserve::take_gone`).
    pub(crate) fn take_gone(&mut self, gone: &mut GoneLanes) {
        self.consumer.reserve().take_gone(gone);
    }
}

/// The rank of the first step of `slot` given to a consumer that takes `taking`, `awaited` the
/// tracks whose complete publication it still awaits: the first step, once nothing is awaited of
/// the track. Until then, none for a slot published by a lot already on its way, or waiting for the
/// stage, as the consumer was inscribed: it says what moved in a scene the consumer never received,
/// and is left to the others. The slot that holds the complete publication ends the wait: it is
/// given from that step on, so that a run always opens with a complete publication
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` A21.1). A slot its key had whole already is given as ever, by the
/// numbers of its steps. On the path of an image: one read once nothing is awaited, no allocation.
#[inline]
fn opening_step(awaited: &mut Vec<TrackId>, taking: &Taking, slot: &FrameSlot) -> Option<usize> {
    let Some(at) = awaited.iter().position(|track| *track == slot.track()) else {
        return Some(0);
    };
    let steps = slot.step_index();
    if let Some(complete) = steps.iter().position(|step| step.complete) {
        awaited.swap_remove(at);
        return Some(complete);
    }
    (0..steps.len())
        .all(|step| slot.had_at(step, taking))
        .then_some(0)
}

/// The entries `slots` slots taken of `steps` steps each give a consumer at most: a run per step at
/// most, the steps its key had already apart from the others (`FeedScratch::push_runs`); one per
/// slot before the steps are known (`FeedScratch::new`).
#[inline]
fn entries_of(slots: usize, steps: usize) -> usize {
    slots.saturating_mul(steps.max(1))
}

/// What the head node of an image hands its consumers, reserved off the image: the packages
/// taken at this image, how each slot was given, and the steps of the slots lent or taken
/// already.
pub(crate) struct FeedScratch {
    packages: Vec<Package>,
    entries: Vec<FeedEntry>,
    lent_steps: Vec<TakenStep>,
    /// The steps of a slot the steps lent have room for, at each slot it may take.
    steps_room: usize,
    /// The packages thrown since the conductor last read it: those a consumer that panicked in
    /// its call never received into its reserve.
    thrown: u64,
    /// The place of the consumer in its call: still set when the image is home, its call
    /// panicked.
    calling: Option<u16>,
}

impl FeedScratch {
    /// Room for `slots` slots taken.
    pub(crate) fn new(slots: usize) -> Self {
        Self {
            packages: Vec::with_capacity(slots),
            entries: Vec::with_capacity(entries_of(slots, 0)),
            lent_steps: Vec::new(),
            steps_room: 0,
            thrown: 0,
            calling: None,
        }
    }

    /// The place of the consumer whose call panicked at the image just home, read and lowered:
    /// by the conductor. None when every call returned.
    #[inline]
    pub(crate) fn take_panicked(&mut self) -> Option<u16> {
        self.calling.take()
    }

    /// Room for `slots` slots of `steps` steps each, lent or taken already. Off the image: at an
    /// inscription, and before an image leaves, when the slots it takes hold more steps than
    /// before (`frame.pipeline.max_pending_ticks` raised): one comparison otherwise.
    #[inline]
    pub(crate) fn reserve(&mut self, slots: usize, steps: usize) {
        if entries_of(slots, steps) <= self.entries.capacity() && steps <= self.steps_room {
            return;
        }
        self.reserve_more(slots, steps);
    }

    /// The cold path of `reserve`.
    #[cold]
    #[inline(never)]
    fn reserve_more(&mut self, slots: usize, steps: usize) {
        self.steps_room = self.steps_room.max(steps);
        self.packages
            .reserve(slots.saturating_sub(self.packages.len()));
        self.entries
            .reserve(entries_of(slots, self.steps_room).saturating_sub(self.entries.len()));
        let room = slots
            .max(self.packages.capacity())
            .saturating_mul(self.steps_room);
        self.lent_steps
            .reserve(room.saturating_sub(self.lent_steps.len()));
    }

    /// When the image is home, on the conductor's thread, and again at the start of the next: the
    /// packages a consumer that panicked in its call left never reached its reserve; they are
    /// thrown, counted, never given to another consumer. One test otherwise.
    #[inline]
    pub(crate) fn throw_left(&mut self) {
        if !self.packages.is_empty() {
            self.throw_left_now();
        }
    }

    /// The cold path of `throw_left`: on the path of a panic only.
    #[cold]
    #[inline(never)]
    fn throw_left_now(&mut self) {
        let left = u64::try_from(self.packages.len()).unwrap_or(u64::MAX);
        self.thrown = self.thrown.saturating_add(left);
        self.packages.clear();
    }

    /// The packages thrown since the last read, read and set back to zero: by the conductor,
    /// when the image is home.
    #[inline]
    pub(crate) fn take_thrown(&mut self) -> u64 {
        core::mem::take(&mut self.thrown)
    }

    /// Pushes the runs of the steps of `slot` the key of `taking` had already and of those it had
    /// not, from its step of rank `opening` on, in their order (`FrameSlot::had_at`), their steps
    /// counted from that one; where they are read is said after (`place_runs`). Whether the key lacks a step. Within the
    /// entries reserved: a run per step at most, no allocation.
    #[inline]
    fn push_runs(&mut self, slot: &FrameSlot, taking: &Taking, opening: usize) -> bool {
        let count = slot.step_index().len();
        let mut lacks = false;
        let mut run: Option<(usize, bool)> = None;
        let close = |entries: &mut Vec<FeedEntry>, (start, already): (usize, bool), end| {
            entries.push(FeedEntry {
                from: FeedSource::Had(slot.track()),
                steps: (
                    t3dd_base::saturated_u32(start - opening),
                    t3dd_base::saturated_u32(end - opening),
                ),
                already,
            });
        };
        for step in opening..count {
            let had = slot.had_at(step, taking);
            lacks |= !had;
            match run {
                Some((_, already)) if already == had => {}
                Some(open) => {
                    close(&mut self.entries, open, step);
                    run = Some((step, had));
                }
                None => run = Some((step, had)),
            }
        }
        if let Some(open) = run {
            close(&mut self.entries, open, count);
        }
        lacks
    }

    /// Says where the runs pushed from `first` on are read: in `from`, their steps from `base` on.
    #[inline]
    fn place_runs(&mut self, first: usize, from: FeedSource, base: u32) {
        for entry in self.entries.get_mut(first..).unwrap_or(&mut []) {
            entry.from = from;
            entry.steps = (
                base.saturating_add(entry.steps.0),
                base.saturating_add(entry.steps.1),
            );
        }
    }

    /// Copies the index of `slot`, from its step of rank `opening` on, into the steps lent: where
    /// its steps start.
    #[inline]
    fn lend_steps(&mut self, slot: &FrameSlot, opening: usize) -> u32 {
        let from = self.lent_end();
        TakenStep::copy_index(slot, opening, &mut self.lent_steps);
        from
    }

    /// Where the steps lent end.
    #[inline]
    fn lent_end(&self) -> u32 {
        t3dd_base::saturated_u32(self.lent_steps.len())
    }
}

/// The channel presented late of an image, and the one of the image before: its version moves
/// only when a record changes
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` A55.4).
pub(crate) struct LateChannel {
    records: FrameBuffer<TransformRecord>,
    shown: FrameBuffer<TransformRecord>,
    version: u64,
    /// The records its reserve holds (`frame.consumers.late_reserve`): the most an image takes.
    reserved: usize,
    /// The records refused at this image, past the reserve (`LateFiller::push`).
    refused: u32,
    /// The records refused at the last image fed, said once back (`frame.late_overflow`).
    over: u32,
}

/// What the stage fills the channel presented late of an image with (`ImageInput::late_mut`):
/// bounded by its reserve (`frame.consumers.late_reserve`). A record past it is refused and
/// counted, lost for this image, said by `frame.late_overflow` when the image is home, and the
/// reserve grows before the next image: nothing grows in the image
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A56.7).
pub struct LateFiller<'a> {
    late: &'a mut LateChannel,
}

impl LateFiller<'_> {
    /// Adds `record`, when the reserve has room; refused and counted otherwise. No allocation.
    #[inline]
    pub fn push(&mut self, record: TransformRecord) -> bool {
        let late = &mut *self.late;
        if late.records.len() >= late.reserved {
            late.refused = late.refused.saturating_add(1);
            return false;
        }
        late.records.push(record);
        true
    }

    /// The records it holds at this image.
    #[inline]
    pub fn len(&self) -> usize {
        self.late.records.len()
    }

    /// Whether it holds none at this image.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.late.records.is_empty()
    }
}

impl LateChannel {
    /// A channel of `reserved` records, under `account`. Off the image.
    pub(crate) fn new((account, reserved): (MemoryAccount, usize)) -> Self {
        Self {
            records: FrameBuffer::new(account, reserved),
            shown: FrameBuffer::new(account, reserved),
            version: 0,
            reserved,
            refused: 0,
            over: 0,
        }
    }

    /// What the stage fills it with at this image, bounded by its reserve.
    #[inline]
    pub(crate) fn filler(&mut self) -> LateFiller<'_> {
        LateFiller { late: self }
    }

    /// At the start of an image: the records of the image before kept to compare, the channel
    /// empty. No allocation.
    #[inline]
    pub(crate) fn restart(&mut self) {
        core::mem::swap(&mut self.records, &mut self.shown);
        self.records.recycle();
        self.refused = 0;
        self.over = 0;
    }

    /// Once the stage filled it: its version moved when a record changed, and the records past
    /// its reserve counted.
    #[inline]
    pub(crate) fn follow(&mut self) {
        // Compared bit for bit: a record with a `NaN` is the same record again, and `-0.0` is
        // not `0.0` to the card.
        let same = self.records.len() == self.shown.len()
            && self
                .records
                .iter()
                .zip(self.shown.iter())
                .all(|(record, shown)| record.same_bits(shown));
        if !same {
            self.version = self.version.wrapping_add(1);
        }
        self.over = self.refused;
    }

    /// The records refused past the reserve at the last image fed.
    #[inline]
    pub(crate) fn over(&self) -> u32 {
        self.over
    }

    /// Whether its reserve may still grow: below the highest bound of
    /// `frame.consumers.late_reserve`. At it, the records past the reserve are refused and
    /// counted, image after image, and nothing grows.
    #[inline]
    pub(crate) fn can_grow(&self) -> bool {
        self.reserved < LATE_RESERVE_MOST
    }

    /// Grows the reserve by `more` records, never past the highest bound of
    /// `frame.consumers.late_reserve`, both buffers made again at it, empty: at the point of
    /// service of its stage after it overflowed, off the image. The version moves, the records of
    /// the image before being gone from the comparison: one rewrite more of what the consumers
    /// keep of it, once. At that bound, nothing is made again.
    pub(crate) fn grow(&mut self, more: usize) {
        if !self.can_grow() {
            return;
        }
        self.reserved = self.reserved.saturating_add(more).min(LATE_RESERVE_MOST);
        let account = self.records.account();
        self.records = FrameBuffer::new(account, self.reserved);
        self.shown = FrameBuffer::new(account, self.reserved);
        self.version = self.version.wrapping_add(1);
        self.refused = 0;
        self.over = 0;
    }
}

/// An active consumer, as the conductor judges the conflicts by.
#[derive(Clone, Copy, Debug)]
struct Claim {
    place: u16,
    generation: u32,
    tracks: ConsumerTracks,
    taking: Taking,
}

/// What the conductor keeps of the consumers inscribed: their claims, the numbers of their keys,
/// and the requests that wait for the image of their stage to be home.
#[derive(Default)]
pub(crate) struct ConsumerHall {
    claims: Vec<Claim>,
    /// Each key held, and its number: the mark it leaves in the slots it takes.
    keys: Vec<(ConsumerKey, u32)>,
    /// The number of the next key: never 0, never given twice, so that no mark of a key gone is
    /// ever read as the mark of another.
    next_key: u32,
    /// The requests whose stage had its image out.
    pub(crate) waiting: Vec<(u16, ConsumerRequest)>,
}

/// What the stage of a request says, as the conductor found it.
pub(crate) struct StageOfRequest<'a> {
    /// Its input, home.
    pub(crate) input: &'a mut super::lot::ImageInput,
    /// The registry of the channels.
    pub(crate) registry: &'a ChannelRegistry,
    /// The most slots an image takes, one per track: `frame.tracks.limit`, or the tracks that
    /// live past a limit lowered, as the port of end counts them.
    pub(crate) tracks_most: usize,
    /// The index of the steps a package holds.
    pub(crate) steps: usize,
    /// The settings of the consumers of the stage.
    pub(crate) settings: FrameConsumerSettings,
}

impl ConsumerHall {
    /// Inscribes the consumer of `request` in the input of its stage: refused by
    /// `frame.consumers_full` when the stage holds its most consumers or every place is held, by
    /// `frame.channels_full` when it wants more channels than a consumer takes, by
    /// `frame.channel_type_mismatch` when the lanes of its reserve are not those of the channels
    /// it wants, by `frame.consumer_conflict` when another key takes what it takes. Its place and
    /// its generation, and the tracks it follows; refused, the consumer falls here, on the
    /// conductor's thread, and the error says why. Off the image: it allocates (its reserve grows
    /// by the margin).
    pub(crate) fn inscribe(
        &mut self,
        desk: &ConsumerDesk,
        request: ConsumerRequest,
        stage: StageOfRequest<'_>,
    ) -> Result<(u16, u32, ConsumerTracks), Box<FrameError>> {
        let StageOfRequest {
            input,
            registry,
            tracks_most,
            steps,
            settings,
        } = stage;
        let mut request = request;
        let wants = *request.consumer.wants();
        if input.consumers.len() >= input.consumers_most {
            return Err(Box::new(consumers_full(input.consumers_most)));
        }
        let most = room(settings.max_channels);
        if wants.channels.as_slice().len() > most {
            return Err(Box::new(too_many_channels(most)));
        }
        // What its reserve was made for, judged against what exists: never more slots an image
        // takes than tracks (`frame.tracks.limit`, or the tracks that live past a limit lowered;
        // one slot of each track an image), never more images in flight than a reserve may hold.
        let (images, slots) = request.consumer.reserve().said();
        if slots > tracks_most || images > IMAGES_HELD_MOST {
            return Err(Box::new(reserve_past_what_exists(
                (images, slots),
                tracks_most,
            )));
        }
        // Its reserve was made for these channels, in any order: the consumer takes them in the
        // order of its reserve, the place of a channel in its packages.
        let channels = *request.consumer.reserve().channels();
        if !channels.same_set(&wants.channels) {
            return Err(Box::new(reserve_unlike_wants()));
        }
        if let Some(rank) = request.consumer.reserve().lanes_unlike(registry) {
            return Err(Box::new(type_mismatch_of_rank(rank)));
        }
        if let Some(holder) = self.conflict(desk, &wants) {
            return Err(Box::new(conflict(holder)));
        }
        if let Some(key) = self.key_wants_otherwise(desk, &wants) {
            return Err(Box::new(key_wants_otherwise(key)));
        }
        let view = ConsumerView {
            stage: input.output().to_raw(),
            module: wants.module.0,
            key: wants.key.0,
            tracks: wants.tracks,
            placements: wants.placements,
            channels: wants.channels,
        };
        let Some((place, generation)) = desk.take_place(view) else {
            return Err(Box::new(consumers_full(usize::from(u16::MAX) + 1)));
        };
        let taking = Taking {
            key: self.key_of(wants.key),
            placements: wants.placements,
            channels,
        };
        request.consumer.reserve().grow(
            room(settings.reserve_margin_images),
            steps,
            room(settings.reserve_growth_max_images),
        );
        input.feed.reserve(input.taken.capacity(), steps);
        self.claims.push(Claim {
            place,
            generation,
            tracks: wants.tracks,
            taking,
        });
        input.consumers.push(ConsumerEntry {
            consumer: request.consumer,
            place,
            generation,
            tracks: wants.tracks,
            taking,
            awaited: Vec::with_capacity(tracks_most.max(input.taken.capacity())),
            images: 0,
            steps: 0,
            short_image: false,
            panic_said: false,
            asked_again: false,
            told_unfed: false,
        });
        Ok((place, generation, wants.tracks))
    }

    /// The claims of the consumers whose lease has not dropped: one that leaves takes nothing any
    /// more for what is inscribed now.
    fn standing<'a>(&'a self, desk: &'a ConsumerDesk) -> impl Iterator<Item = &'a Claim> + 'a {
        self.claims
            .iter()
            .filter(|claim| !desk.leaving(claim.place, claim.generation))
    }

    /// The key that holds what `wants` would take, when it is another key's: the same family of
    /// the transforms on a track in common, or the same channel on a track in common. A consumer
    /// whose lease dropped holds nothing.
    fn conflict(&self, desk: &ConsumerDesk, wants: &ConsumerWants) -> Option<NameKey> {
        let own = self.number_of(wants.key);
        let held = self.standing(desk).find(|claim| {
            Some(claim.taking.key) != own
                && claim.tracks.meets(wants.tracks)
                && ((claim.taking.placements && wants.placements)
                    || claim
                        .taking
                        .channels
                        .as_slice()
                        .iter()
                        .any(|&rank| wants.channels.contains(rank)))
        })?;
        self.keys
            .iter()
            .find(|(_, number)| *number == held.taking.key)
            .map(|(key, _)| key.0)
    }

    /// The key of `wants`, when a consumer of that key already takes other families or other
    /// channels: a key is one scene, which takes the same things on every stage, so that what it
    /// took of a slot on one stage is all it wants of it on the next (`FrameSlot::had_at`). The
    /// channels are compared as sets; a consumer whose lease dropped holds nothing.
    fn key_wants_otherwise(&self, desk: &ConsumerDesk, wants: &ConsumerWants) -> Option<NameKey> {
        let number = self.number_of(wants.key)?;
        self.standing(desk)
            .any(|claim| {
                claim.taking.key == number
                    && (claim.taking.placements != wants.placements
                        || !claim.taking.channels.same_set(&wants.channels))
            })
            .then_some(wants.key.0)
    }

    /// The number `key` holds, if it holds one.
    fn number_of(&self, key: ConsumerKey) -> Option<u32> {
        self.keys
            .iter()
            .find(|(held, _)| *held == key)
            .map(|(_, number)| *number)
    }

    /// The number of `key`: the one it holds, or a new one.
    fn key_of(&mut self, key: ConsumerKey) -> u32 {
        if let Some(number) = self.number_of(key) {
            return number;
        }
        self.next_key = self.next_key.wrapping_add(1).max(1);
        self.keys.push((key, self.next_key));
        self.next_key
    }

    /// Takes the consumer at `at` out of `input`: its place given back on `desk`, its claim
    /// forgotten, and its key when no other consumer holds it. The memory of its reserve moves into
    /// `gone`, freed apart. The entry, which the conductor drops on its thread once it said the
    /// removal. Off the image; the order of the others kept.
    pub(crate) fn take_out(
        &mut self,
        desk: &ConsumerDesk,
        input: &mut super::lot::ImageInput,
        at: usize,
        gone: &mut GoneLanes,
    ) -> Option<ConsumerEntry> {
        if at >= input.consumers.len() {
            return None;
        }
        let mut entry = input.consumers.remove(at);
        entry.consumer.reserve().let_go(gone);
        desk.give_place_back(entry.place);
        if let Some(claim) = self
            .claims
            .iter()
            .position(|claim| claim.place == entry.place)
        {
            let gone = self.claims.remove(claim);
            if !self
                .claims
                .iter()
                .any(|claim| claim.taking.key == gone.taking.key)
            {
                self.keys.retain(|(_, number)| *number != gone.taking.key);
            }
        }
        Some(entry)
    }
}

/// Fixed (format): the account of the channels presented late of the stages.
pub(crate) const CONSUMERS_ACCOUNT: &str = "frame.consumers";

/// Says each loss of a channel of the registry of `board`
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A57.6 (c)): one line of the journal per channel and per run of losses, with the
/// values lost, written by the conductor between two cycles, never by node 10. One word read per
/// cycle when nothing was lost.
#[inline]
pub(crate) fn say_channel_losses(board: &OutputBoard) {
    board.channels().say_losses(&mut |channel, lost| {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the writers of the channel {} (rank {}, module {}) lost {} values for want of room: the next step is a complete publication, in cases grown by what they missed",
            channel.name.as_str(),
            channel.rank,
            channel.module.0,
            lost
        );
    });
}

/// The account of the channels presented late refused (`memory.accounts_full`).
pub(crate) fn account_refused(code: ErrorCode) -> FrameError {
    EngineError::new(
        code,
        message!("the account of the consumers of the slots could not be declared: {code}", code = code;
                 hint = "read the accounts of the memory"; hint_command = t3dd_command::grammar::cited_below::MEMORY_STATUS),
    )
}

/// The settings of the consumers of a stage: its copies of the set, when they hold it, else
/// `defaults`, the board's.
pub(crate) fn consumer_settings(
    copies: &t3dd_settings::PublishedCopies,
    defaults: &FrameConsumerSettings,
) -> FrameConsumerSettings {
    copies
        .get(FrameConsumerSettings::DECL)
        .and_then(|set| t3dd_reflect::value_as::<FrameConsumerSettings>(set))
        .map_or_else(|| defaults.clone(), Clone::clone)
}

/// The stage holds its most consumers.
fn consumers_full(most: usize) -> FrameError {
    EngineError::new(
        crate::publish::codes::CONSUMERS_FULL,
        message!("the stage holds its {most} consumers: the consumer is refused", most = most;
                 hint = "raise frame.consumers.max_per_stage, or remove a consumer"; hint_command = FrameConsumerListCommand::NAME),
    )
}

/// The consumer wants more channels than a consumer takes.
fn too_many_channels(most: usize) -> FrameError {
    EngineError::new(
        crate::publish::codes::CHANNELS_FULL,
        message!("the consumer wants more than the {most} channels a consumer takes: it is refused", most = most;
                 hint = "raise frame.consumers.max_channels"; hint_command = FrameChannelListCommand::NAME),
    )
}

/// The most images in flight a reserve is made for: the highest bound of
/// `frame.consumers.reserve_growth_max_images`, the images a reserve may grow by past what its
/// consumer said. The capacity of the images in flight of a device (`gpu.images_in_flight_capacity`)
/// is not readable here (`t3dd_gpu` depends on this crate): this bound stands for it.
const IMAGES_HELD_MOST: usize =
    *FrameConsumerSettings::RESERVE_GROWTH_MAX_IMAGES_RANGE.end() as usize;

/// The most records the channel presented late of an image holds: the highest bound of
/// `frame.consumers.late_reserve`, past which its reserve never grows.
const LATE_RESERVE_MOST: usize = *FrameConsumerSettings::LATE_RESERVE_RANGE.end() as usize;

/// A reserve made for more slots an image takes than tracks, or more images in flight than a
/// reserve may hold.
fn reserve_past_what_exists((images, slots): (usize, usize), tracks: usize) -> FrameError {
    EngineError::new(
        crate::publish::codes::CONSUMERS_FULL,
        message!("the reserve of the consumer is made for {images} images of {slots} slots: an image takes at most {tracks} slots (frame.tracks.limit, or the tracks that live past a limit lowered), and a reserve holds at most {most} images in flight", images = images, slots = slots, tracks = tracks, most = IMAGES_HELD_MOST;
                 hint = "make the reserve for the images the graphics card holds in flight and one slot per track"),
    )
}

/// Another key takes what the consumer would take.
fn conflict(holder: NameKey) -> FrameError {
    EngineError::new(
        crate::publish::codes::CONSUMER_CONFLICT,
        message!("the key {holder} already takes the same lanes or the same channel on a track the consumer follows: it is refused", holder = holder.as_str();
                 hint = "give it the key of the scene it feeds, or take another channel"; hint_command = FrameConsumerListCommand::NAME),
    )
}

/// The reserve of the consumer made for other channels than it wants.
fn reserve_unlike_wants() -> FrameError {
    EngineError::new(
        crate::publish::codes::CHANNEL_TYPE_MISMATCH,
        message!("the reserve of the consumer was made for other channels than it wants: it is refused";
                 hint = "make the reserve with what the consumer wants"),
    )
}

/// A consumer of `key` already takes other families or other channels.
fn key_wants_otherwise(key: NameKey) -> FrameError {
    EngineError::new(
        crate::publish::codes::CONSUMER_CONFLICT,
        message!("a consumer of the key {key} already takes other lanes or other channels: one key takes the same on every stage", key = key.as_str();
                 hint = "give the consumer the same wants as the others of its key, or another key"; hint_command = FrameConsumerListCommand::NAME),
    )
}

/// Why a module stopped being fed, in the words of `frame.consumer_removed`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ConsumerEnd {
    /// Its lease dropped.
    LeaseDropped,
    /// Its stage was removed.
    StageRemoved,
}

// Each end at its rank, the word of the event.
t3dd_base::define_choice_table!(pub(crate) ConsumerEnd {
    LeaseDropped,
    StageRemoved
} wide);

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;

    use t3dd_alloc::declare_account;
    use t3dd_base::test_support::name_key;
    use t3dd_base::{ModuleName, SimInstant, TrackId};
    use t3dd_math::{Quat, Vec3, WorldPosition};
    use t3dd_settings::PublishedCopies;

    use super::*;
    use crate::clock::SimClock;
    use crate::conductor::lot::ImageInput;
    use crate::publish::{ConsumerReserve, FamilyShape};
    use crate::ring::{FrameRing, RingOrder};

    /// A consumer that panics in its call while `panics` is set.
    struct Panicky {
        wants: ConsumerWants,
        reserve: ConsumerReserve,
        panics: Arc<AtomicBool>,
    }

    impl SlotConsumer for Panicky {
        fn wants(&self) -> &ConsumerWants {
            &self.wants
        }

        fn reserve(&mut self) -> &mut ConsumerReserve {
            &mut self.reserve
        }

        fn receive(&mut self, _: &SlotFeed<'_>) {
            assert!(
                !self.panics.load(Ordering::Acquire),
                "the consumer panics, as the test asks"
            );
        }
    }

    /// The account of these tests.
    fn account() -> MemoryAccount {
        declare_account("test.frame.consumers_unit").unwrap_or_else(|_| panic!("an account"))
    }

    /// A slot of one step that published one record.
    fn published_slot() -> FrameSlot {
        let mut slot = FrameSlot::new(TrackId::MAIN, 4);
        let mut case = FrameBuffer::new(account(), 1);
        case.push(TransformRecord::default());
        slot.publication_mut().transforms_mut().exchange(&mut case);
        assert!(slot.close_tick(SimClock::default()).is_ok());
        slot
    }

    /// The instant of the images of these tests.
    const SHOWN: DisplayInstant = DisplayInstant {
        tau: SimInstant(0),
        fraction: 0.0,
    };

    /// A consumer taken out, its lease dropped or its stage gone, falls on the thread of the
    /// conductor without the memory of its reserve, which is left to a worker of the background.
    #[test]
    fn a_consumer_taken_out_leaves_the_memory_of_its_reserve() {
        let wants = ConsumerWants {
            key: ConsumerKey(name_key("scene")),
            module: ModuleName("consumers_unit"),
            tracks: ConsumerTracks::All,
            placements: true,
            channels: ChannelRanks::new(),
        };
        let (Some(images), Some(slots)) = (NonZeroU32::new(4), NonZeroU32::new(1)) else {
            panic!("a reserve");
        };
        let mut reserve =
            ConsumerReserve::new(&wants, images, slots).unwrap_or_else(|error| panic!("{error}"));
        reserve.grow(0, 4, 4);
        let shape = FamilyShape {
            lanes: 4,
            kept: 1,
            room: 4_096,
            spare: 3,
        };
        let _short = reserve.take_empty(TrackId::MAIN, 4, Some(shape));
        reserve.grow(0, 4, 4);
        assert!(reserve.bytes() > 0);
        let mut input = ImageInput::new(
            OutputId::from_raw(0),
            PublishedCopies::default(),
            1,
            (2, 1, (account(), 0)),
        );
        input.consumers.push(ConsumerEntry {
            consumer: Box::new(Panicky {
                wants,
                reserve,
                panics: Arc::new(AtomicBool::new(false)),
            }),
            place: 0,
            generation: 0,
            tracks: ConsumerTracks::All,
            taking: Taking {
                key: 1,
                placements: true,
                channels: ChannelRanks::new(),
            },
            awaited: Vec::new(),
            images: 0,
            steps: 0,
            short_image: false,
            panic_said: false,
            asked_again: false,
            told_unfed: false,
        });
        let board = OutputBoard::new(
            crate::conductor::waiter::WakeHandle::of_current_thread(),
            t3dd_base::MonotonicClock::start(),
            1,
            &crate::settings::OutputBoardSettings::default(),
        );
        let mut gone = GoneLanes::default();
        let taken = ConsumerHall::default().take_out(board.consumers(), &mut input, 0, &mut gone);
        let Some(mut entry) = taken else {
            panic!("the consumer taken out");
        };
        assert_eq!(entry.consumer.reserve().bytes(), 0, "it falls with nothing");
        assert!(!gone.is_empty());
    }

    /// A consumer that panicked in its call leaves the packages it was handed in the scratch of
    /// the image: the next image throws them, counted, and never gives them to a reserve.
    #[test]
    fn a_panic_in_a_call_leaves_no_package_behind() {
        let wants = ConsumerWants {
            key: ConsumerKey(name_key("scene")),
            module: ModuleName("consumers_unit"),
            tracks: ConsumerTracks::All,
            placements: true,
            channels: ChannelRanks::new(),
        };
        let (Some(images), Some(slots)) = (NonZeroU32::new(4), NonZeroU32::new(1)) else {
            panic!("a reserve");
        };
        let mut reserve =
            ConsumerReserve::new(&wants, images, slots).unwrap_or_else(|error| panic!("{error}"));
        reserve.grow(0, 4, 4);
        let panics = Arc::new(AtomicBool::new(true));
        let mut input = ImageInput::new(
            OutputId::from_raw(0),
            PublishedCopies::default(),
            1,
            (2, 1, (account(), 0)),
        );
        input.feed.reserve(2, 4);
        input.consumers.push(ConsumerEntry {
            consumer: Box::new(Panicky {
                wants,
                reserve,
                panics: Arc::clone(&panics),
            }),
            place: 0,
            generation: 0,
            tracks: ConsumerTracks::All,
            taking: Taking {
                key: 1,
                placements: true,
                channels: ChannelRanks::new(),
            },
            awaited: Vec::new(),
            images: 0,
            steps: 0,
            short_image: false,
            panic_said: false,
            asked_again: false,
            told_unfed: false,
        });
        input.taken.push(published_slot());
        let unwound = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            input.feed_consumers(SHOWN);
        }));
        assert!(unwound.is_err(), "the call panicked");
        // The image home, as the conductor takes it: the package left thrown and counted, the
        // consumer that panicked named.
        input.feed.throw_left();
        assert_eq!(input.feed.take_thrown(), 1, "the package left is thrown");
        assert_eq!(input.feed.take_panicked(), Some(0), "the consumer named");
        // The next image: another slot, the consumer calm again.
        input.taken.clear();
        input.taken.push(published_slot());
        panics.store(false, Ordering::Release);
        let report = input.feed_consumers(SHOWN);
        assert_eq!(report.slots_taken, 1);
        let held = input
            .consumers
            .first_mut()
            .map(|entry| entry.consumer.reserve().held());
        assert_eq!(held, Some(1), "only the package of this image held");
        assert_eq!(input.feed.take_thrown(), 0, "nothing left this time");
        assert_eq!(input.feed.take_panicked(), None, "every call returned");
    }

    /// A consumer that counts what it is given: the steps its key took already, those it holds,
    /// and those lent to it.
    struct Counting {
        wants: ConsumerWants,
        reserve: ConsumerReserve,
        counts: Arc<[AtomicU64; 3]>,
    }

    impl SlotConsumer for Counting {
        fn wants(&self) -> &ConsumerWants {
            &self.wants
        }

        fn reserve(&mut self) -> &mut ConsumerReserve {
            &mut self.reserve
        }

        fn receive(&mut self, feed: &SlotFeed<'_>) {
            for slot in feed.taken() {
                let steps = u64::try_from(slot.steps().len()).unwrap_or(u64::MAX);
                let at = match (slot.already_taken(), slot.held()) {
                    (true, _) => 0,
                    (false, true) => 1,
                    (false, false) => 2,
                };
                if let Some(count) = self.counts.get(at) {
                    count.fetch_add(steps, Ordering::Relaxed);
                }
            }
        }
    }

    /// What the key of the tests of the joins takes: the placements.
    const JOINED_TAKING: Taking = Taking {
        key: 1,
        placements: true,
        channels: ChannelRanks::new(),
    };

    /// A ring of two views, the first before the second.
    fn two_views() -> FrameRing {
        let order = RingOrder::new(2, 0);
        FrameRing::new(TrackId::MAIN, 4, 4, order).unwrap_or_else(|error| panic!("a ring: {error}"))
    }

    /// A step of one record published from `first` and read by the first view, lent to the key
    /// of the tests or not.
    fn publish_read(ring: &mut FrameRing, first: u64, lent: bool) {
        let Some(mut slot) = ring.take_for_steps(t3dd_base::TickIndex(first)) else {
            panic!("a slot for steps");
        };
        let mut case = FrameBuffer::new(account(), 1);
        case.push(TransformRecord::default());
        slot.publication_mut().transforms_mut().exchange(&mut case);
        assert!(slot.close_tick(SimClock::default()).is_ok());
        ring.publish(slot, &[]);
        let mut out = Vec::new();
        ring.take_for_image(0, false, |mut slot| {
            if lent {
                slot.mark_lent(&JOINED_TAKING);
            }
            out.push(slot);
            Ok(())
        });
        for slot in out {
            ring.read_by(slot, 0, &[]);
        }
    }

    /// The input of an image of one counting consumer of the key of the tests, its reserve
    /// grown, and what it counts.
    fn counting_input() -> (ImageInput, Arc<[AtomicU64; 3]>) {
        let wants = ConsumerWants {
            key: ConsumerKey(name_key("scene")),
            module: ModuleName("consumers_unit"),
            tracks: ConsumerTracks::All,
            placements: true,
            channels: ChannelRanks::new(),
        };
        let (Some(images), Some(slots)) = (NonZeroU32::new(4), NonZeroU32::new(1)) else {
            panic!("a reserve");
        };
        let mut reserve =
            ConsumerReserve::new(&wants, images, slots).unwrap_or_else(|error| panic!("{error}"));
        reserve.grow(0, 4, 4);
        let counts = Arc::new([AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)]);
        let mut input = ImageInput::new(
            OutputId::from_raw(0),
            PublishedCopies::default(),
            1,
            (2, 1, (account(), 0)),
        );
        input.feed.reserve(2, 4);
        input.consumers.push(ConsumerEntry {
            consumer: Box::new(Counting {
                wants,
                reserve,
                counts: Arc::clone(&counts),
            }),
            place: 0,
            generation: 0,
            tracks: ConsumerTracks::All,
            taking: JOINED_TAKING,
            awaited: Vec::new(),
            images: 0,
            steps: 0,
            short_image: false,
            panic_said: false,
            asked_again: false,
            told_unfed: false,
        });
        (input, counts)
    }

    /// What `counts` counted since the last read: the steps taken already, held and lent.
    fn counted(counts: &[AtomicU64; 3]) -> [u64; 3] {
        counts
            .each_ref()
            .map(|count| count.swap(0, Ordering::Relaxed))
    }

    /// The key that took the first step of a view that is late stops taking: the slot of the next
    /// step joins the first, and the key, on the late view, is given the first step as taken
    /// already and takes the second
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.14 (c)). Then a slot it takes again on the view before joins to one it
    /// did not: it has the step it took, and takes the other (request 61).
    #[test]
    fn a_slot_joined_after_its_key_stopped_gives_it_the_steps_it_lacks() {
        let mut ring = two_views();
        let (mut input, counts) = counting_input();
        let mut feed = |ring: &mut FrameRing| {
            ring.take_for_image(1, false, |slot| {
                input.taken.push(slot);
                Ok(())
            });
            input.feed_consumers(SHOWN);
            for slot in input.taken.drain(..) {
                ring.read_by(slot, 1, &[]);
            }
            let [already, held, lent] = counted(&counts);
            (already, held + lent)
        };
        publish_read(&mut ring, 0, true);
        publish_read(&mut ring, 1, false);
        assert_eq!(
            feed(&mut ring),
            (1, 1),
            "the first step taken already, the second taken"
        );
        publish_read(&mut ring, 2, false);
        publish_read(&mut ring, 3, true);
        assert_eq!(
            feed(&mut ring),
            (1, 1),
            "the step the key took is had, the one before it is taken: each step its own mark"
        );
    }

    /// What a consumer reads again of one image: for each slot, whether its key had it already,
    /// the count of its steps, and the instance and the address of each record it still holds.
    type KeptSeen = Vec<(bool, usize, Vec<(u32, usize)>)>;

    /// What the one consumer of `input` reads again of the image `image`.
    fn kept_of(input: &mut ImageInput, image: u64) -> Option<KeptSeen> {
        let reserve = input.consumers.first_mut()?.consumer.reserve();
        let slots = reserve.kept(FrameIndex(image))?;
        let seen = slots.map(|slot| {
            let records = slot
                .steps()
                .iter()
                .flat_map(|step| slot.placements(step))
                .flat_map(|lane| lane.iter())
                .map(|record| (record.instance, core::ptr::from_ref(record).addr()));
            (slot.already_taken(), slot.steps().len(), records.collect())
        });
        Some(seen.collect())
    }

    /// Feeds the consumer of `input`, at the image `image`, a slot that holds a record of the
    /// instance `instance`: the address the step wrote it at.
    fn feed_instance(input: &mut ImageInput, image: u64, instance: u32) -> usize {
        let mut slot = FrameSlot::new(TrackId::MAIN, 4);
        let mut case = FrameBuffer::new(account(), 1);
        case.push(TransformRecord::new(
            instance,
            0,
            t3dd_math::WorldPosition::from_array([0.0; 3]),
            t3dd_math::Quat::IDENTITY,
            t3dd_math::Vec3::ONE,
        ));
        let written = case.as_ptr().addr();
        slot.publication_mut().transforms_mut().exchange(&mut case);
        assert!(slot.close_tick(SimClock::default()).is_ok());
        input.taken.clear();
        input.taken.push(slot);
        input.image = FrameIndex(image);
        assert_eq!(input.feed_consumers(SHOWN).slots_taken, 1);
        written
    }

    /// A package held is read again at the images after its own: the records its step wrote, where
    /// it wrote them, nothing copied nor allocated. Given back, it is read no more, its lanes taken
    /// again by another image included. Faults: the packages of every image given for the one asked;
    /// a package given back still found by its image.
    #[test]
    fn a_package_kept_is_read_again_until_given_back() {
        let (mut input, _) = counting_input();
        let first = feed_instance(&mut input, 7, 42);
        assert_eq!(
            kept_of(&mut input, 7),
            Some(vec![(false, 1, vec![(42, first)])])
        );
        let second = feed_instance(&mut input, 8, 43);
        assert_eq!(
            kept_of(&mut input, 7),
            Some(vec![(false, 1, vec![(42, first)])]),
            "the same bytes at the next image"
        );
        assert_eq!(
            kept_of(&mut input, 8),
            Some(vec![(false, 1, vec![(43, second)])])
        );
        assert_eq!(kept_of(&mut input, 9), None, "an image that took nothing");
        let Some(entry) = input.consumers.first_mut() else {
            panic!("the consumer");
        };
        let reserve = entry.consumer.reserve();
        let allocated = t3dd_base::test_support::allocations_of!(|| {
            let kept = reserve.kept(FrameIndex(7)).into_iter().flatten();
            assert_eq!(kept.map(|slot| slot.steps().len()).sum::<usize>(), 1);
        });
        assert_eq!(allocated, 0, "a borrow");
        assert_eq!(reserve.release_through(FrameIndex(7)), 1);
        assert_eq!(kept_of(&mut input, 7), None, "given back");
        assert_eq!(
            kept_of(&mut input, 8),
            Some(vec![(false, 1, vec![(43, second)])])
        );
        // Its place and its lanes taken again, by another image.
        let _ = feed_instance(&mut input, 9, 44);
        assert_eq!(
            kept_of(&mut input, 7),
            None,
            "never what another image took"
        );
    }

    /// A slot whose key had some of its steps already is read again as it was given: those steps by
    /// their numbers alone, the others with their lanes. Fault: every step of a package given again
    /// as taken here.
    #[test]
    fn a_package_kept_says_the_steps_its_key_had() {
        let mut ring = two_views();
        let (mut input, _) = counting_input();
        publish_read(&mut ring, 0, true);
        publish_read(&mut ring, 1, false);
        ring.take_for_image(1, false, |slot| {
            input.taken.push(slot);
            Ok(())
        });
        input.image = FrameIndex(3);
        input.feed_consumers(SHOWN);
        let kept: Option<Vec<_>> = kept_of(&mut input, 3).map(|slots| {
            slots
                .iter()
                .map(|(had, steps, records)| (*had, *steps, records.len()))
                .collect()
        });
        assert_eq!(kept, Some(vec![(true, 1, 0), (false, 1, 1)]));
    }

    /// A slot joined after its key stopped taking, fed once its reserve is warm: the steps the key
    /// took already, then the others, held or lent, nothing allocated in the image
    /// (`FeedScratch::push_runs`, two runs for the slot, read in the package or in the steps
    /// lent).
    #[test]
    fn a_slot_joined_after_its_key_stopped_feeds_without_allocating() {
        for lent in [false, true] {
            let (mut input, counts) = counting_input();
            let joined = |taken: &mut Vec<FrameSlot>| {
                let mut ring = two_views();
                publish_read(&mut ring, 0, true);
                publish_read(&mut ring, 1, false);
                ring.take_for_image(1, false, |slot| {
                    taken.push(slot);
                    Ok(())
                });
            };
            // Warm: a first image of the same slot, its package given back.
            joined(&mut input.taken);
            input.feed_consumers(SHOWN);
            input.taken.clear();
            if let Some(entry) = input.consumers.first_mut() {
                entry
                    .consumer
                    .reserve()
                    .release_through(FrameIndex(u64::MAX));
            }
            if lent {
                // The packages held by images not yet home: the reserve is short.
                while input.feed_consumers(SHOWN).lent == 0 {
                    input.taken.clear();
                    input.taken.push(published_slot());
                }
                input.taken.clear();
            }
            let _ = counted(&counts);
            joined(&mut input.taken);
            let allocated = t3dd_base::test_support::allocations_of!(|| {
                input.feed_consumers(SHOWN);
            });
            let expected = if lent { [1, 0, 1] } else { [1, 1, 0] };
            assert_eq!(counted(&counts), expected, "lent: {lent}");
            assert_eq!(allocated, 0, "lent: {lent}");
        }
    }

    /// The worst case of the runs (request 61): steps that write a channel, lent to the key on the
    /// view before by turns, joined while the view behind is late, more than a lot writes. Each
    /// step is a run of its own; the room the image reserves before it leaves
    /// (`FeedScratch::reserve`, as the cycle calls it) holds them all, nothing allocated; half the
    /// steps are given as had already.
    #[test]
    fn the_runs_of_steps_had_by_turns_fit_the_room_reserved() {
        const STEPS: u64 = 8;
        let channel = crate::test_support::test_channel("test.frame.consumers_by_turns");
        let mut channels = ChannelRanks::new();
        assert!(channels.push(channel).is_ok());
        let taking = Taking {
            key: JOINED_TAKING.key,
            placements: true,
            channels,
        };
        let mut ring = two_views();
        for step in 0..STEPS {
            publish_step(&mut ring, step, Some(channel));
            let mut out = Vec::new();
            ring.take_for_image(0, false, |mut slot| {
                if step % 2 == 0 {
                    slot.mark_lent(&taking);
                }
                out.push(slot);
                Ok(())
            });
            for slot in out {
                ring.read_by(slot, 0, &[]);
            }
        }
        let mut taken = Vec::new();
        ring.take_for_image(1, false, |slot| {
            taken.push(slot);
            Ok(())
        });
        let held: Vec<usize> = taken.iter().map(|slot| slot.step_index().len()).collect();
        assert_eq!(held, [8], "every step waits for the late view, in one slot");
        let mut scratch = FeedScratch::new(1);
        let room = taken.iter().map(FrameSlot::room).max().unwrap_or(0);
        scratch.reserve(taken.len(), room);
        let mut had = 0_usize;
        let allocated = t3dd_base::test_support::allocations_of!(|| {
            for slot in &taken {
                let first = scratch.entries.len();
                let _ = scratch.push_runs(slot, &taking, 0);
                scratch.place_runs(first, FeedSource::Had(slot.track()), 0);
            }
            had = scratch.entries.iter().filter(|entry| entry.already).count();
        });
        assert_eq!(scratch.entries.len(), 8, "a run per step");
        assert_eq!(had, 4, "the steps had by turns");
        assert_eq!(allocated, 0, "the runs fit the room reserved");
        for slot in taken {
            ring.read_by(slot, 1, &[]);
        }
    }

    /// What a consumer was given, step by step: its number, whether its key took it already, and
    /// the values of the channel of the test it read.
    type Given = Arc<std::sync::Mutex<Vec<(u64, bool, Vec<u32>)>>>;

    /// A consumer that notes each step it is given, and the values of one channel at it.
    struct Noting {
        wants: ConsumerWants,
        reserve: ConsumerReserve,
        channel: crate::publish::PublishChannel<u32>,
        given: Given,
    }

    impl SlotConsumer for Noting {
        fn wants(&self) -> &ConsumerWants {
            &self.wants
        }

        fn reserve(&mut self) -> &mut ConsumerReserve {
            &mut self.reserve
        }

        fn receive(&mut self, feed: &SlotFeed<'_>) {
            let mut given = self
                .given
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for slot in feed.taken() {
                for step in slot.steps() {
                    let values = slot.channel(self.channel, step).values().copied().collect();
                    given.push((step.clock.tick.0, slot.already_taken(), values));
                }
            }
        }
    }

    /// The input of an image of one consumer of the key of the tests, which wants `channel`, and
    /// the placements when `placements`, its reserve grown.
    fn noting_input(
        channel: crate::publish::PublishChannel<u32>,
        placements: bool,
    ) -> (ImageInput, Given) {
        let mut channels = ChannelRanks::new();
        assert!(channels.push(channel).is_ok());
        let wants = ConsumerWants {
            key: ConsumerKey(name_key("scene")),
            module: ModuleName("consumers_unit"),
            tracks: ConsumerTracks::All,
            placements,
            channels,
        };
        let (Some(images), Some(slots)) = (NonZeroU32::new(4), NonZeroU32::new(1)) else {
            panic!("a reserve");
        };
        let mut reserve =
            ConsumerReserve::new(&wants, images, slots).unwrap_or_else(|error| panic!("{error}"));
        reserve
            .add_channel(channel)
            .unwrap_or_else(|error| panic!("{error}"));
        reserve.grow(0, 4, 4);
        let given = Given::default();
        let mut input = ImageInput::new(
            OutputId::from_raw(0),
            PublishedCopies::default(),
            1,
            (2, 1, (account(), 0)),
        );
        input.feed.reserve(2, 4);
        input.consumers.push(ConsumerEntry {
            consumer: Box::new(Noting {
                wants,
                reserve,
                channel,
                given: Arc::clone(&given),
            }),
            place: 0,
            generation: 0,
            tracks: ConsumerTracks::All,
            taking: Taking {
                key: JOINED_TAKING.key,
                placements,
                channels,
            },
            awaited: Vec::new(),
            images: 0,
            steps: 0,
            short_image: false,
            panic_said: false,
            asked_again: false,
            told_unfed: false,
        });
        (input, given)
    }

    /// What `given` noted since the last read.
    fn given_by(given: &Given) -> Vec<(u64, bool, Vec<u32>)> {
        core::mem::take(
            &mut *given
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    /// The step `tick`, one record and the value `tick` of `channel`, if any, published in `ring`.
    fn publish_step(
        ring: &mut FrameRing,
        tick: u64,
        channel: Option<crate::publish::PublishChannel<u32>>,
    ) {
        let Some(mut slot) = ring.take_for_steps(t3dd_base::TickIndex(tick)) else {
            panic!("a slot for steps");
        };
        write_step(&mut slot, tick, channel);
        ring.publish(slot, &[]);
    }

    /// Closes the step `tick` in `slot`: one record and the value `tick` of `channel`, if any.
    fn write_step(
        slot: &mut FrameSlot,
        tick: u64,
        channel: Option<crate::publish::PublishChannel<u32>>,
    ) {
        let mut case = FrameBuffer::new(account(), 1);
        case.push(TransformRecord::default());
        slot.publication_mut().transforms_mut().exchange(&mut case);
        if let Some(channel) = channel
            && let Some(lane) = slot.publication_mut().channels_mut().lane_mut(channel)
        {
            lane.push(u32::try_from(tick).unwrap_or(u32::MAX));
        }
        let clock = SimClock {
            tick: t3dd_base::TickIndex(tick),
            ..SimClock::default()
        };
        assert!(slot.close_tick(clock).is_ok());
    }

    /// No empty package left to the first consumer of `input`: its reserve is short.
    fn empty_reserve(input: &mut ImageInput) {
        if let Some(entry) = input.consumers.first_mut() {
            while entry
                .consumer
                .reserve()
                .take_empty(TrackId::MAIN, 4, None)
                .is_some()
            {}
        }
    }

    /// A consumer that awaits its complete publication is given nothing of a slot without it, then,
    /// of the slot that holds it, that step first and those after it, its package taken or the slot
    /// lent (request 309). Fault: the steps before it given.
    #[test]
    fn the_first_step_given_is_the_complete_publication() {
        let channel = crate::test_support::test_channel("test.frame.consumers_opening");
        for lent in [false, true] {
            let (mut input, given) = noting_input(channel, true);
            if let Some(entry) = input.consumers.first_mut() {
                entry.await_complete(TrackId::MAIN);
            }
            if lent {
                empty_reserve(&mut input);
            }
            let mut feed = |steps: &[(u64, bool)]| {
                let mut slot = FrameSlot::new(TrackId::MAIN, 4);
                for &(tick, complete) in steps {
                    if complete {
                        slot.publication_mut().mark_complete();
                    }
                    write_step(&mut slot, tick, Some(channel));
                }
                input.taken.clear();
                input.taken.push(slot);
                input.ready_feed();
                input.feed_consumers(SHOWN);
                given_by(&given)
            };
            assert!(
                feed(&[(0, false)]).is_empty(),
                "nothing before it, lent: {lent}"
            );
            assert_eq!(
                feed(&[(1, false), (2, true), (3, false)]),
                [(2, false, vec![2]), (3, false, vec![3])],
                "it comes first, lent: {lent}"
            );
        }
    }

    /// An image of `stage`: its slots fed to the consumers of `input`, then read.
    fn show(ring: &mut FrameRing, stage: u16, input: &mut ImageInput) {
        ring.take_for_image(stage, false, |slot| {
            input.taken.push(slot);
            Ok(())
        });
        input.ready_feed();
        input.feed_consumers(SHOWN);
        for slot in input.taken.drain(..) {
            ring.read_by(slot, stage, &[]);
        }
    }

    /// The key takes the first step on the view before; that view is hidden and passed, the second
    /// step passes it unread, with a value of the channel; the view comes back and the key takes the
    /// third step. The view behind, late, joins the three steps: the key is given the third as
    /// taken already, and the second, its value once (S4, request 61). The first, whose lanes left
    /// with the key, tells the late view nothing and is folded.
    #[test]
    fn a_value_passed_while_the_view_before_was_hidden_reaches_the_late_view() {
        let channel = crate::test_support::test_channel("test.frame.consumers_passed");
        let mut ring = two_views();
        let (mut before, _) = noting_input(channel, true);
        let (mut behind, given) = noting_input(channel, true);
        publish_step(&mut ring, 0, Some(channel));
        show(&mut ring, 0, &mut before);
        ring.pass_stage(0, &[]);
        publish_step(&mut ring, 1, Some(channel));
        ring.unpass_stage(0);
        publish_step(&mut ring, 2, Some(channel));
        show(&mut ring, 0, &mut before);
        show(&mut ring, 1, &mut behind);
        assert_eq!(
            given_by(&given),
            [(1, false, vec![1]), (2, true, Vec::new())],
            "the step that passed the hidden view reaches the key once, the third taken already; \
             the first, whose lanes the key took, folded"
        );
    }

    /// A key that takes channels alone, on two views, of a slot that holds no lane of them: the
    /// second view is given its steps as taken already, whether the first took the slot or had it
    /// lent. Then a step the first view passed joins one it had: the second is given it once, and
    /// the other as taken already (request 83).
    #[test]
    fn a_key_of_channels_alone_is_given_once_the_steps_that_wrote_none() {
        let channel = crate::test_support::test_channel("test.frame.consumers_channels_alone");
        for lent in [false, true] {
            let mut ring = two_views();
            let (mut before, first) = noting_input(channel, false);
            let (mut behind, second) = noting_input(channel, false);
            if lent {
                empty_reserve(&mut before);
            }
            publish_step(&mut ring, 0, None);
            show(&mut ring, 0, &mut before);
            show(&mut ring, 1, &mut behind);
            assert_eq!(given_by(&first), [(0, false, Vec::new())], "lent: {lent}");
            assert_eq!(given_by(&second), [(0, true, Vec::new())], "lent: {lent}");
            publish_step(&mut ring, 1, None);
            show(&mut ring, 0, &mut before);
            ring.pass_stage(0, &[]);
            publish_step(&mut ring, 2, None);
            ring.unpass_stage(0);
            show(&mut ring, 1, &mut behind);
            assert_eq!(
                given_by(&second),
                [(1, true, Vec::new()), (2, false, Vec::new())],
                "each step its own mark, lent: {lent}"
            );
        }
    }

    /// The mark of a key that takes no placements, of a slot that holds no lane of what it takes,
    /// has its room before the image leaves (`ImageInput::ready_feed`): the image that takes the
    /// slot allocates nothing, the first time included, and the next is given its step as taken
    /// already (request 83).
    #[test]
    fn the_mark_of_a_key_without_placements_allocates_nothing_in_the_image() {
        let (mut input, counts) = counting_input();
        if let Some(entry) = input.consumers.first_mut() {
            entry.taking.placements = false;
        }
        input.taken.push(published_slot());
        input.ready_feed();
        let allocated = t3dd_base::test_support::allocations_of!(|| {
            input.feed_consumers(SHOWN);
        });
        assert_eq!(counted(&counts), [0, 1, 0], "the step taken");
        assert_eq!(allocated, 0, "nothing allocated in the image");
        input.feed_consumers(SHOWN);
        assert_eq!(counted(&counts), [1, 0, 0], "the step taken already");
    }

    /// A consumer that does not take the placements is given no shape of their family: its
    /// packages are never reshaped for lanes it never reads; one that takes them is
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md`
    /// `010-reglages.md` A71).
    #[test]
    fn a_consumer_without_the_placements_is_given_no_shape() {
        for placements in [false, true] {
            let wants = ConsumerWants {
                key: ConsumerKey(name_key("scene")),
                module: ModuleName("consumers_unit"),
                tracks: ConsumerTracks::All,
                placements,
                channels: ChannelRanks::new(),
            };
            let (Some(images), Some(slots)) = (NonZeroU32::new(4), NonZeroU32::new(1)) else {
                panic!("a reserve");
            };
            let mut reserve = ConsumerReserve::new(&wants, images, slots)
                .unwrap_or_else(|error| panic!("{error}"));
            reserve.grow(0, 4, 4);
            let mut input = ImageInput::new(
                OutputId::from_raw(0),
                PublishedCopies::default(),
                1,
                (2, 1, (account(), 0)),
            );
            input.feed.reserve(2, 4);
            input.consumers.push(ConsumerEntry {
                consumer: Box::new(Panicky {
                    wants,
                    reserve,
                    panics: Arc::new(AtomicBool::new(false)),
                }),
                place: 0,
                generation: 0,
                tracks: ConsumerTracks::All,
                taking: Taking {
                    key: 1,
                    placements,
                    channels: ChannelRanks::new(),
                },
                awaited: Vec::new(),
                images: 0,
                steps: 0,
                short_image: false,
                panic_said: false,
                asked_again: false,
                told_unfed: false,
            });
            // A slot settled by a publication whose lanes hold 8 records: it asks that shape.
            let mut slot = FrameSlot::new(TrackId::MAIN, 4);
            let mut lanes = crate::publish::LaneReserve::default();
            lanes.note_step(1, 8, account());
            slot.publication_mut()
                .transforms_mut()
                .settle(&mut lanes, 4);
            let mut case = FrameBuffer::new(account(), 8);
            case.push(TransformRecord::default());
            slot.publication_mut()
                .transforms_mut()
                .exchange_reserved(&mut case, &mut lanes);
            assert!(slot.close_tick(SimClock::default()).is_ok());
            input.taken.push(slot);
            input.feed_consumers(SHOWN);
            let reshape = input.consumers.first_mut().map(|entry| entry.reshape_now());
            assert_eq!(reshape, Some(placements), "placements taken: {placements}");
        }
    }

    /// The channel presented late holds its reserve and no more: a record past it is refused and
    /// counted, nothing allocated in the image; the count is what `frame.late_overflow` says.
    #[test]
    fn the_late_channel_refuses_past_its_reserve() {
        let mut late = LateChannel::new((account(), 2));
        late.restart();
        let room = late.records.capacity();
        let counted = t3dd_base::test_support::allocations_of!(|| {
            let mut filler = late.filler();
            assert!(filler.push(TransformRecord::default()));
            assert!(filler.push(TransformRecord::default()));
            assert!(!filler.push(TransformRecord::default()), "past the reserve");
            assert!(!filler.push(TransformRecord::default()), "past the reserve");
        });
        assert_eq!(counted, 0, "nothing grows in the image");
        late.follow();
        assert_eq!(late.over(), 2, "the records refused, counted");
        assert_eq!(late.records.len(), 2);
        assert_eq!(late.records.capacity(), room);
        late.restart();
        late.follow();
        assert_eq!(late.over(), 0, "counted again at each image");
    }

    /// The channel presented late grows no further than the highest bound of
    /// `frame.consumers.late_reserve`: past it, what overflows is refused and counted.
    #[test]
    fn the_late_channel_grows_no_further_than_its_bound() {
        let mut late = LateChannel::new((account(), LATE_RESERVE_MOST - 1));
        late.grow(10);
        assert!(!late.can_grow(), "at the bound");
        let version = late.version;
        late.grow(10);
        assert_eq!(late.version, version, "nothing made again past the bound");
        late.restart();
        let mut filler = late.filler();
        for _ in 0..=LATE_RESERVE_MOST {
            let _ = filler.push(TransformRecord::default());
        }
        late.follow();
        assert_eq!(late.over(), 1, "what overflows the bound is counted");
    }

    /// The version of the channel presented late follows the bits of its records: a `NaN` again
    /// is no change, `-0.0` after `0.0` is one.
    #[test]
    fn the_late_channel_compares_bits() {
        let mut late = LateChannel::new((account(), 4));
        let record = |x: f64| {
            TransformRecord::new(
                1,
                0,
                WorldPosition::from_array([x, 0.0, 0.0]),
                Quat::IDENTITY,
                Vec3::ONE,
            )
        };
        let show = |late: &mut LateChannel, x: f64| {
            late.restart();
            late.records.push(record(x));
            late.follow();
            late.version
        };
        let first = show(&mut late, f64::NAN);
        assert_eq!(
            show(&mut late, f64::NAN),
            first,
            "a NaN again changes nothing"
        );
        let zero = show(&mut late, 0.0);
        assert_ne!(show(&mut late, -0.0), zero, "-0.0 is not 0.0 to the card");
    }
}

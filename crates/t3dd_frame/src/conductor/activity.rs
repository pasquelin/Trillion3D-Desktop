//! The board of the outputs and the activity of an output stage
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` and
//! `008-api-publique.md`, `005-scene-immobile-et-latence.md` A22.2 and 3, A24.3 and 4): what changes
//! the image of a stage continuously says so, so that a stage that draws only on news draws while
//! it moves and sleeps once it stops.
//!
//! **The board.** `OutputBoard` is made before the conductor, on the thread that will lead it,
//! and given to the modules at their installation (`ServiceContext::output`): it holds the table
//! of the image requests, the places of activity of each stage, and the count of the places of
//! each module. The conductor receives it when it is made; its `image_requests`,
//! `output_activity`, `release_activities` and `activity_releaser` are views of it.
//!
//! **A place.** A module takes a place of a stage once, off the frame (`OutputActivity::register`);
//! the table of a stage holds `frame.output.activity_holders_max` places, reserved when the
//! stage is added: nothing is allocated after. A place is one atomic word: whether it is taken,
//! its epoch (which taking it is: a key of a taking before is dead), the generation of its holds
//! (a hold of a generation before is dead), and the count of its holds. Its key (`ActivityKey`)
//! is not clonable: it belongs to the module, and gives the place back when it drops, every hold
//! still out with it. A hold (`ActivityHold`) gives its share back when it drops, after an
//! unwinding panic too.
//!
//! **The total of a stage never goes below zero**, by the order of the writes: a hold adds to the
//! total first, then to its place; if the generation of the place moved between the two, it takes
//! back what it added and gives a dead hold. A drop lowers its place, then the total, only in its
//! own generation. A reset or a place given back reads the count it clears, and takes it from the
//! total. At worst, one image more, never a wrong total.
//!
//! **What it wakes.** The hold that brings the total of a stage from 0 to 1 asks an image of the
//! stage by the route of the requests (it wakes the conductor only when it rests); the drop that
//! brings it back to 0 asks one last image, the output having maybe changed as it stopped.
//!
//! **What it costs.** At the start of an image, a relaxed read of the total of the stage; one
//! atomic write per hold taken and per hold given back, two at a change of the total between 0 and
//! 1; at the end of a module, one read for a module that holds no place. No lock, no allocation on
//! these paths.
//!
//! **The places of the stages and their generation**
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` A39.5).
//! The board keeps the places of the stages: at most 65 536, each with one atomic
//! word, its generation, raised when its stage leaves, a bit held and a bit leaving. A place given
//! back is taken again by the next stage added whose bound of activity is the one of the table
//! already made for it; otherwise a new place is made. An activity carries the generation of its
//! taking: one of a generation past is refused.
//!
//! **The stages a module adds and removes while the conductor runs** (A39.2 to
//! 4). A module deposits its stage and the bound graph of its image on the board
//! (`OutputBoard::add_stage`), off the frame: a case of answer taken, a place of the bounded
//! queue, the news raised in the summary word of the requests, which wakes the conductor as a
//! request does; no allocation, no lock, no wait. The conductor applies the requests when the
//! load of the main track is home, and writes the answer in the case. A case is one atomic word,
//! moved by compare-exchanges only: free, waiting, added (its place and its generation), refused
//! (its code), cancelled. The lease (`StageLease`) gives its case back as soon as it reads a final
//! answer, so that `frame.output.stage_requests_max` bounds the requests in flight, never the
//! stages alive. Dropped, the lease raises the bit leaving of its place, only in its own
//! generation: the conductor ends the stage once its image is home.
//!
//! **The graph of a stage replaced while the conductor runs**
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` F1). A module deposits the new graph of the image of
//! its stage with its lease (`OutputBoard::replace_graph`), off the frame, from any thread: the
//! names of its nodes kept first, then a case and a place of the queue of the desk of the graphs,
//! and the same news. The conductor takes it when the load of the main track is home, and
//! exchanges it between two images of the stage; the graph before draws until then. The lease
//! holds the rank of that case in one atomic word, and lets go the one of the graph it deposited
//! before: the last graph wins (`StageLease::graph_state`).

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, Weak};

use t3dd_alloc::CacheAligned;
use t3dd_base::{
    EngineError, ErrorCode, HasErrorCode, ModuleName, MonotonicClock, NameKey, Nanos, TrackId,
    message,
};
use t3dd_collections::{BoundedQueue, NameId};
use t3dd_command::{EventPayload, InvocationId, Registry};
use t3dd_tasks::{BoundGraph, GraphCompiler, graph_codes};

use super::codes;
use super::consumers::{ConsumerDesk, ConsumerLease, ConsumerRequest};
use super::output::{OutputId, OutputStage};
use super::request::{ImageRequestHandle, ImageRequests};
use super::waiter::WakeHandle;
use crate::commands::FrameOutputActivityListCommand;
use crate::publish::{ChannelRegistry, SlotConsumer};
use crate::settings::{FrameChannelSettings, FrameConsumerSettings, OutputBoardSettings};
use crate::track::FrameError;

/// Fixed (format): the bits of the count of the holds of a place, the low ones of its word.
const COUNT_BITS: u32 = 32;
/// Fixed (format): the mask of the count of the holds of a place.
const COUNT_MASK: u64 = (1 << COUNT_BITS) - 1;
/// Fixed (format): where the generation of the holds of a place starts in its word.
const GENERATION_SHIFT: u32 = COUNT_BITS;
/// Fixed (format): the bits of the generation of the holds of a place.
const GENERATION_BITS: u32 = 16;
/// Fixed (format): the mask of the generation, once shifted down.
const GENERATION_MASK: u64 = (1 << GENERATION_BITS) - 1;
/// Fixed (format): where the epoch of a place starts in its word: which taking of the place it is.
const EPOCH_SHIFT: u32 = GENERATION_SHIFT + GENERATION_BITS;
/// Fixed (format): the bits of the epoch of a place, all but the last two of the word.
const EPOCH_BITS: u32 = u64::BITS - 2 - EPOCH_SHIFT;
/// Fixed (format): the mask of the epoch, once shifted down.
const EPOCH_MASK: u64 = (1 << EPOCH_BITS) - 1;
/// Fixed (format): the bit of a place whose taking writes its names and its count, before its
/// key is given: no release nor reset reads it meanwhile. The one before the last of its word.
const WRITING: u64 = 1 << (u64::BITS - 2);
/// Fixed (format): the bit of a place taken, the last of its word.
const TAKEN: u64 = 1 << (u64::BITS - 1);

// The limits of the format. The count of the holds of a place is bounded by `COUNT_MASK`: a hold
// past it is dead. The generation turns every 2^16 clears of a place: a hold kept across that
// many clears would be taken for one of the generation in force. The epoch turns every 2^14
// takings of a place: a key or a hold kept across that many takings would be taken for one of the
// taking in force. Both are far past what a module does with its place (a clear is a command of
// diagnosis, a taking happens at the start of a module).

/// Fixed (structure): the segments of the tables of the stages, enough for every identifier of a
/// stage, as the table of the requests (`request.rs`).
const STAGE_SEGMENTS: usize = u16::BITS as usize + 1;
/// Fixed (structure): the segments of the counts of the modules, each twice as long as the one
/// before: enough for any count of modules a host has.
const MODULE_SEGMENTS: usize = 32;

/// Fixed (format): the bit of the word of a place that says a stage (or a consumer, for the
/// places of the consumers) holds it, above its generation.
pub(crate) const PLACE_HELD: u64 = 1 << u32::BITS;
/// Fixed (format): the bit of the word of a place that says the lease of its stage dropped: the
/// stage leaves; the next.
const PLACE_LEAVING: u64 = PLACE_HELD << 1;

/// The generation of the word of a place: its low half.
#[inline]
pub(crate) fn place_generation(word: u64) -> u32 {
    t3dd_base::low_half(word)
}

/// Whether the word of a place says the stage of `generation` holds it.
#[inline]
fn held_by(word: u64, generation: u32) -> bool {
    word & PLACE_HELD != 0 && place_generation(word) == generation
}

/// The count of the holds of the word `word`.
#[inline]
const fn count_of(word: u64) -> u64 {
    word & COUNT_MASK
}

/// The generation of the holds of the word `word`.
#[inline]
const fn generation_of(word: u64) -> u64 {
    (word >> GENERATION_SHIFT) & GENERATION_MASK
}

/// The epoch of the word `word`.
#[inline]
const fn epoch_of(word: u64) -> u64 {
    (word >> EPOCH_SHIFT) & EPOCH_MASK
}

/// The word of a place taken or not, of `epoch`, `generation` and `count`.
#[inline]
const fn word_of(taken: bool, epoch: u64, generation: u64, count: u64) -> u64 {
    let taken = if taken { TAKEN } else { 0 };
    taken
        | ((epoch & EPOCH_MASK) << EPOCH_SHIFT)
        | ((generation & GENERATION_MASK) << GENERATION_SHIFT)
        | (count & COUNT_MASK)
}

/// Whether the word `word` is of a place that stands taken: taken, out of writing.
#[inline]
const fn standing(word: u64) -> bool {
    word & (TAKEN | WRITING) == TAKEN
}

/// The word of a place given back: free, its next epoch, its next generation, no hold.
#[inline]
const fn freed(word: u64) -> u64 {
    word_of(false, epoch_of(word) + 1, generation_of(word) + 1, 0)
}

/// The word of a place reset: still taken, the same epoch, its next generation, no hold.
#[inline]
const fn cleared(word: u64) -> u64 {
    word_of(true, epoch_of(word), generation_of(word) + 1, 0)
}

/// Why the holds of a place ended all at once, as the event `frame.output_activity_released`
/// says it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum ReleaseCause {
    /// The key of the place dropped: its module gave the place back.
    KeyDropped,
    /// The host gave back the places of a module that stopped.
    ModuleStopped,
    /// `frame.output.activity.clear` cleared the holds of the place, which stays taken.
    Command,
    /// The stage of the place was removed
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` A39.5).
    StageRemoved,
}

// The causes in the order of their words in the event: 0 `key_dropped`, 1 `module_stopped`,
// 2 `command`, 3 `stage_removed`.
t3dd_base::define_choice_table!(pub(crate) ReleaseCause {
    KeyDropped,
    ModuleStopped,
    Command,
    StageRemoved
} wide);

/// One place of activity of a stage.
#[derive(Debug)]
struct Place {
    /// Taken, epoch, generation, count.
    word: AtomicU64,
    /// The name of its holder, interned, plus one; 0: none.
    holder: AtomicU32,
    /// The name of its module, interned, plus one; 0: none.
    module: AtomicU32,
    /// When it was taken, on the clock of the board.
    since: AtomicU64,
}

impl Place {
    fn new() -> Self {
        Self {
            word: AtomicU64::new(0),
            holder: AtomicU32::new(0),
            module: AtomicU32::new(0),
            since: AtomicU64::new(0),
        }
    }

    /// Swaps the word for `next(word)` while the place stands as the taking of `epoch`. Its
    /// names (holder, module), read first, while they are still this taking's, and the word
    /// replaced; `None` once given back or taken again by another.
    #[inline]
    fn swap_taking(&self, epoch: u64, next: impl Fn(u64) -> u64) -> Option<((u32, u32), u64)> {
        let names = (
            self.holder.load(Ordering::Acquire),
            self.module.load(Ordering::Acquire),
        );
        self.word
            .try_update(Ordering::AcqRel, Ordering::Acquire, |word| {
                (standing(word) && epoch_of(word) == epoch).then(|| next(word))
            })
            .ok()
            .map(|word| (names, word))
    }

    /// What a taking wrote in the place (its holder, its module, when it was taken) and the word
    /// of that taking, if it stands taken: the word read first, a place in writing skipped, its
    /// names not yet its own; what is read belongs to the taking of that word only if it still
    /// stands after, the same epoch (its holds may have moved meanwhile). Given back or taken
    /// again meanwhile, it is read again: each turn is a taking or a giving back another thread
    /// ended, never a wait.
    fn standing_taking(&self) -> Option<(Taking, u64)> {
        let mut word = self.word.load(Ordering::Acquire);
        while standing(word) {
            #[cfg(test)]
            tests::meanwhile(tests::Point::PlaceRead);
            let taking = Taking {
                holder: self.holder.load(Ordering::Acquire),
                module: self.module.load(Ordering::Acquire),
                since: Nanos(self.since.load(Ordering::Acquire)),
            };
            let after = self.word.load(Ordering::Acquire);
            if standing(after) && epoch_of(after) == epoch_of(word) {
                return Some((taking, word));
            }
            word = after;
        }
        None
    }
}

/// What one taking of a place wrote in it, read whole (`Place::standing_taking`).
struct Taking {
    /// The name of its holder, interned, plus one.
    holder: u32,
    /// The name of its module, interned, plus one.
    module: u32,
    /// When it was taken, on the clock of the board.
    since: Nanos,
}

impl Taking {
    /// Whether it is the taking of `holder` of `module` (interned, plus one).
    #[inline]
    fn is_of(&self, holder: u32, module: u32) -> bool {
        (self.holder, self.module) == (holder, module)
    }
}

/// A count of what happened to the stage that holds a place, in one word with the generation of
/// that stage (its high half): what a thread counts for a stage that left meanwhile is never
/// counted to the stage that took its place again.
#[derive(Debug)]
struct StageCount(AtomicU64);

impl StageCount {
    /// Nothing counted, for the stage of `generation`.
    const fn word(generation: u32) -> u64 {
        (generation as u64) << u32::BITS
    }

    /// Starts again from nothing for the stage of `generation`: by the conductor alone, before
    /// that stage holds the place.
    fn restart(&self, generation: u32) {
        self.0.store(Self::word(generation), Ordering::Release);
    }

    /// Counts one more for the stage of `generation`, up to the most the count holds; nothing once
    /// another generation is counted.
    fn raise(&self, generation: u32) {
        let _ = self
            .0
            .try_update(Ordering::AcqRel, Ordering::Acquire, |word| {
                let same = word & !COUNT_MASK == Self::word(generation);
                (same && word & COUNT_MASK < COUNT_MASK).then(|| word + 1)
            });
    }

    /// The count.
    fn read(&self) -> u64 {
        count_of(self.0.load(Ordering::Acquire))
    }
}

/// The places of activity of one stage, and their total.
#[derive(Debug)]
struct StageActivity {
    /// The holds of every place of the stage, alone on its line: read at each image of the stage.
    total: CacheAligned<AtomicU64>,
    /// The word of the place of the stage: its generation, whether a stage holds it, whether that
    /// stage leaves
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` A39.5). Written by the conductor, and by a lease that drops for the bit
    /// leaving.
    life: AtomicU64,
    places: Box<[Place]>,
    /// The places refused at the bound.
    refused: StageCount,
    /// The clears of a place (`frame.output.activity.clear`), each counted once whatever the
    /// holds it cleared.
    resets: StageCount,
}

impl StageActivity {
    fn new(places: u32) -> Self {
        Self {
            total: CacheAligned(AtomicU64::new(0)),
            life: AtomicU64::new(0),
            places: (0..places).map(|_| Place::new()).collect(),
            refused: StageCount(AtomicU64::new(StageCount::word(0))),
            resets: StageCount(AtomicU64::new(StageCount::word(0))),
        }
    }

    /// The bound of its table of places of activity: the key of a place given back.
    #[inline]
    fn bound(&self) -> u32 {
        t3dd_base::saturated_u32(self.places.len())
    }

    /// What `frame.output.activity.list` says of the stage, of place `place`, at `now`: each place
    /// taken read whole.
    fn view(&self, place: usize, now: Nanos) -> StageActivityView {
        let places = self
            .places
            .iter()
            .filter_map(|held| {
                let (taking, word) = held.standing_taking()?;
                Some(PlaceView {
                    holder: text_of(taking.holder),
                    module: text_of(taking.module),
                    holds: count_of(word),
                    since_ns: now.saturating_since(taking.since).0,
                    generation: generation_of(word),
                })
            })
            .collect();
        StageActivityView {
            output: t3dd_base::saturated_u16(place),
            total: self.total.load(Ordering::Acquire),
            bound: self.bound(),
            refused: self.refused.read(),
            resets: self.resets.read(),
            places,
        }
    }

    /// What `read` says of the stage that holds the place, and the generation of that stage: read
    /// again when the stage left meanwhile, what was read being of two stages. `None` when no stage
    /// holds the place.
    fn of_one_stage<T>(&self, mut read: impl FnMut() -> T) -> Option<(T, u32)> {
        let mut life = self.life.load(Ordering::Acquire);
        while life & PLACE_HELD != 0 {
            let generation = place_generation(life);
            let said = read();
            life = self.life.load(Ordering::Acquire);
            if held_by(life, generation) {
                return Some((said, generation));
            }
        }
        None
    }

    /// Whether the stage of generation `generation` still holds the place, read in the one total
    /// order of `SeqCst` with the place given back (`Board::give_place_back`).
    #[inline]
    fn holds_generation(&self, generation: u32) -> bool {
        held_by(self.life.load(Ordering::SeqCst), generation)
    }
}

/// The count of the places one module holds, by its name.
#[derive(Debug)]
struct ModuleCount {
    /// The name of the module, interned, plus one; 0: the entry is free.
    name: AtomicU32,
    /// The places it holds, on every stage.
    places: AtomicU32,
    /// Whether a refusal at the bound was said in the journal for it: once per module.
    refusal_said: AtomicBool,
}

impl ModuleCount {
    fn new() -> Self {
        Self {
            name: AtomicU32::new(0),
            places: AtomicU32::new(0),
            refusal_said: AtomicBool::new(false),
        }
    }
}

/// What the board shares between its handles.
struct Board {
    requests: Arc<ImageRequests>,
    /// The stages whose table is made, published after it.
    stages: AtomicUsize,
    /// The tables of the stages, by segment, each made when its first stage is added.
    tables: [OnceLock<Box<[OnceLock<StageActivity>]>>; STAGE_SEGMENTS],
    /// The counts of the modules, by segment; the first segment holds the modules the host has
    /// when it makes the board.
    modules: [OnceLock<Box<[ModuleCount]>>; MODULE_SEGMENTS],
    first_modules: usize,
    /// The places of a stage whose scope does not say its own (`frame.output.activity_holders_max`).
    holders_max: u32,
    clock: MonotonicClock,
    /// The registry the events go to, once the host gave it.
    events: OnceLock<Arc<Registry>>,
    /// The requests of stages and their cases of answer.
    desk: RequestDesk<StageRequest>,
    /// The requests that replace the graph of a stage and their cases of answer (F1.4).
    graphs: RequestDesk<GraphRequest>,
    /// What compiles the graph of a stage, lent by the conductor.
    compiler: OnceLock<GraphCompiler>,
    /// The consumers of the slots: the requests of their inscription and their places
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A55.2).
    consumers: Arc<ConsumerDesk>,
    /// The registry of the channels of publication (`008-api-publique.md` A55.13).
    channels: ChannelRegistry,
}

impl core::fmt::Debug for Board {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Board")
            .field("stages", &self.stages.load(Ordering::Relaxed))
            .field("holders_max", &self.holders_max)
            .field("events", &self.events.get().is_some())
            .field("desk", &self.desk)
            .field("graphs", &self.graphs)
            .finish_non_exhaustive()
    }
}

/// The name of `text`, interned: the one way the board keeps a name.
fn interned(text: &str) -> Result<NameId, FrameError> {
    t3dd_collections::intern(text).map_err(|error| {
        EngineError::new(
            error.code(),
            message!("the name of an activity of output could not be kept: {code}", code = error.code();
                     hint = "read the names"; hint_command = t3dd_command::grammar::cited_below::NAME_STATUS),
        )
    })
}

/// The text of a name kept plus one; empty for none.
fn text_of(raw: u32) -> &'static str {
    raw.checked_sub(1)
        .and_then(NameId::from_raw)
        .map_or("", NameId::text)
}

impl Board {
    /// The table of the stage of place `place`, if it is made.
    #[inline]
    fn stage(&self, place: usize) -> Option<&StageActivity> {
        if place >= self.stages.load(Ordering::Acquire) {
            return None;
        }
        let (segment, at) = t3dd_collections::doubling_segment(place, 1);
        self.tables.get(segment)?.get()?.get(at)?.get()
    }

    /// The count of the module of rank `rank`, if its segment is made.
    #[inline]
    fn module(&self, rank: usize) -> Option<&ModuleCount> {
        let (segment, at) = t3dd_collections::doubling_segment(rank, self.first_modules);
        self.modules.get(segment)?.get()?.get(at)
    }

    /// The rank of the module named `name` (interned, plus one), found or, with `make`, taken for
    /// it: off the frame. `None` when it is not found, or when every rank is taken.
    fn module_rank(&self, name: u32, make: bool) -> Option<usize> {
        let mut rank = 0_usize;
        for segment in 0..MODULE_SEGMENTS {
            let length = self.first_modules.saturating_mul(
                u32::try_from(segment)
                    .ok()
                    .and_then(|shift| 1_usize.checked_shl(shift))
                    .unwrap_or(usize::MAX),
            );
            let cell = self.modules.get(segment)?;
            let counts = match cell.get() {
                Some(counts) => counts,
                None if make => {
                    cell.get_or_init(|| (0..length).map(|_| ModuleCount::new()).collect())
                }
                None => return None,
            };
            for count in counts {
                let mut seen = count.name.load(Ordering::Acquire);
                if seen == 0 && make {
                    match count
                        .name
                        .compare_exchange(0, name, Ordering::AcqRel, Ordering::Acquire)
                    {
                        Ok(_) => return Some(rank),
                        Err(other) => seen = other,
                    }
                }
                if seen == name {
                    return Some(rank);
                }
                rank += 1;
            }
        }
        None
    }

    /// Takes `amount` holds from the total of the stage of place `stage`; brought to 0, the stage
    /// is asked one last image.
    #[inline]
    fn lower_total(&self, stage: u16, activity: &StageActivity, amount: u64) {
        if amount == 0 {
            return;
        }
        let before = activity.total.fetch_sub(amount, Ordering::AcqRel);
        if before == amount {
            self.requests.request(OutputId(stage));
        }
    }

    /// Gives back the place `at` of the stage of place `stage`, if it is still taken by the
    /// taking of `epoch`: free again, its holds taken from the total, its module's count lowered,
    /// the event emitted. The holds it cleared, or `None` when it was given back already.
    ///
    /// `cause` none: nothing said, for a place a module took as its stage left and gives back at
    /// once, which no stage held for it.
    fn give_back(
        &self,
        stage: u16,
        at: usize,
        epoch: u64,
        cause: Option<ReleaseCause>,
    ) -> Option<u64> {
        let activity = self.stage(usize::from(stage))?;
        let place = activity.places.get(at)?;
        let ((holder, module), word) = place.swap_taking(epoch, freed)?;
        let holds = count_of(word);
        self.lower_total(stage, activity, holds);
        if let Some(count) = self
            .module_rank(module, false)
            .and_then(|rank| self.module(rank))
        {
            count.places.fetch_sub(1, Ordering::AcqRel);
        }
        if let Some(cause) = cause {
            self.released(stage, (holder, module), holds, cause);
        }
        Some(holds)
    }

    /// Emits `frame.output_activity_released` for a place of the stage `stage` whose holder and
    /// module are `names` (interned, plus one), once the host gave the registry: `{output, holder,
    /// module, holds, cause}`, the names by their number of name.
    fn released(&self, stage: u16, names: (u32, u32), holds: u64, cause: ReleaseCause) {
        let (holder, module) = (names.0.saturating_sub(1), names.1.saturating_sub(1));
        self.emit(
            crate::commands::OUTPUT_ACTIVITY_RELEASED.name,
            [
                u64::from(stage),
                u64::from(holder),
                u64::from(module),
                holds,
                cause.wide_word(),
                0,
            ],
        );
    }

    /// Emits the event of the topic named `topic` with `words`, once the host gave the registry.
    fn emit(&self, topic: &str, words: EventPayload) {
        let Some(registry) = self.events.get() else {
            return;
        };
        let Some(topic) = registry.topic(topic) else {
            return;
        };
        registry.emit(
            topic,
            TrackId::MAIN,
            t3dd_base::TickIndex(0),
            InvocationId::NONE,
            words,
        );
    }

    /// Makes the place `place` of a stage, the next one made, off the frame: its flag of requests
    /// and its table of `holders` places of activity. Only the conductor adds.
    fn make_place(&self, place: usize, holders: u32) {
        // The flag of its requests first: an activity of the stage, which a module may take as
        // soon as its table is published, always reaches it.
        self.requests.reserve(place);
        let (segment, at) = t3dd_collections::doubling_segment(place, 1);
        if let Some(cell) = self.tables.get(segment) {
            let length = 1_usize << segment;
            let table = cell.get_or_init(|| (0..length).map(|_| OnceLock::new()).collect());
            if let Some(stage) = table.get(at) {
                stage.get_or_init(|| StageActivity::new(holders));
            }
        }
        self.stages
            .fetch_max(place.saturating_add(1), Ordering::Release);
    }

    /// The places of activity of a stage whose scope says `holders`: its bound, or the board's.
    #[inline]
    fn bound_of(&self, holders: Option<u32>) -> u32 {
        holders.unwrap_or(self.holders_max)
    }

    /// The place of a stage added whose places of activity are `holders` (the bound of its scope,
    /// or the board's), held now, and its generation: `again`, a place given back that the
    /// conductor names, when its table has that bound; else a new place. Never a search: the
    /// conductor keeps the places given back, by their bound. `None` when the 65 536 places are
    /// made. Off the frame, by the conductor alone.
    fn take_place(&self, holders: Option<u32>, again: Option<u16>) -> Option<(u16, u32)> {
        let holders = self.bound_of(holders);
        if let Some(place) = again
            && let Some(activity) = self.stage(usize::from(place))
        {
            let life = activity.life.load(Ordering::Acquire);
            if life & PLACE_HELD == 0 && activity.bound() == holders {
                activity.life.store(life | PLACE_HELD, Ordering::Release);
                return Some((place, place_generation(life)));
            }
        }
        let made = self.stages.load(Ordering::Acquire);
        // The places of an identifier of a stage, a `u16`: 65 536, and not one more.
        let Ok(raw) = u16::try_from(made) else {
            return None;
        };
        self.make_place(made, holders);
        let activity = self.stage(made)?;
        let life = activity.life.fetch_or(PLACE_HELD, Ordering::AcqRel);
        Some((raw, place_generation(life)))
    }

    /// Gives back the place `place` its stage held: its generation raised, its bits held and
    /// leaving lowered, so that an old lease or an old activity never touches the stage that takes
    /// it again; its counts of refusals and clears set back to zero; then each place of activity
    /// still taken given back, with the cause `stage_removed`. The generation the stage held, and
    /// the bound of its table. Off the frame, by the conductor alone.
    ///
    /// The word of the place is written, and each place of activity read, in the one total order
    /// of `SeqCst`, as `OutputActivity::register` ends its writing then reads the word: either it
    /// finds the generation raised and gives its place back itself, or this pass finds its place
    /// out of writing and gives it back. Never neither.
    fn give_place_back(&self, place: u16) -> Option<(u32, u32)> {
        let activity = self.stage(usize::from(place))?;
        let generation = place_generation(activity.life.load(Ordering::Acquire));
        let next = generation.wrapping_add(1);
        activity.life.store(u64::from(next), Ordering::SeqCst);
        activity.refused.restart(next);
        activity.resets.restart(next);
        for (at, held) in activity.places.iter().enumerate() {
            let word = held.word.load(Ordering::SeqCst);
            if standing(word) {
                let _ = self.give_back(place, at, epoch_of(word), Some(ReleaseCause::StageRemoved));
            }
        }
        Some((generation, activity.bound()))
    }

    /// Whether the stage of the place `place`, of generation `generation`, still holds it.
    #[inline]
    fn holds_place(&self, place: u16, generation: u32) -> bool {
        self.stage(usize::from(place))
            .is_some_and(|activity| activity.holds_generation(generation))
    }

    /// Raises the bit leaving of the place `place`, only while its generation is `generation`
    /// and a stage holds it, then tells the conductor: what a lease does when it drops. A place
    /// taken again by another stage is never touched. No lock, no allocation, no wait.
    fn leave(&self, place: u16, generation: u32) {
        let Some(activity) = self.stage(usize::from(place)) else {
            return;
        };
        if raise_leaving(&activity.life, generation) {
            self.requests.raise_stage_news();
        }
    }
}

/// Raises the bit leaving of the word of a place `life` (a stage's, or a consumer's), only while
/// its generation is `generation` and it is held: what a lease does when it drops. Whether it
/// raised it; a place taken again by another holder is never touched. No lock, no allocation,
/// no wait.
pub(crate) fn raise_leaving(life: &AtomicU64, generation: u32) -> bool {
    let mut word = life.load(Ordering::Acquire);
    loop {
        if !held_by(word, generation) || word & PLACE_LEAVING != 0 {
            return false;
        }
        match life.compare_exchange_weak(
            word,
            word | PLACE_LEAVING,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => return true,
            Err(seen) => word = seen,
        }
    }
}

/// Whether the lease of the holder of the place whose word is `life`, of `generation`, dropped.
#[inline]
pub(crate) fn left(life: &AtomicU64, generation: u32) -> bool {
    let word = life.load(Ordering::Acquire);
    word & PLACE_LEAVING != 0 && held_by(word, generation)
}

/// A count of a setting as a length, or the room of a list.
#[inline]
pub(crate) fn room(count: u32) -> usize {
    usize::try_from(count).unwrap_or(usize::MAX)
}

/// The board of the outputs (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A24.4): the table of the image requests, the places of activity of each stage and
/// the count of the places of each module. Shared infrastructure, made off the frame before the
/// conductor, on the thread that will lead it; clone it for each module that asks images or holds
/// an activity.
#[derive(Clone, Debug)]
pub struct OutputBoard {
    board: Arc<Board>,
}

/// The door of the commands to the board of the outputs: the host publishes it before its registry
/// of commands freezes, and opens it once the board is made, on the thread that leads the
/// conductor. It does not hold the board, which holds the registry its events go to: the board gone
/// with its conductor, the door leads nowhere.
#[derive(Debug, Default)]
pub struct OutputBoardDoor(OnceLock<Weak<Board>>);

impl OutputBoardDoor {
    /// The door of `board`, open.
    pub fn of(board: &OutputBoard) -> Self {
        let door = Self::default();
        door.open(board);
        door
    }

    /// Opens the door on `board`, once in its life. Whether it opened it.
    pub fn open(&self, board: &OutputBoard) -> bool {
        self.0.set(Arc::downgrade(&board.board)).is_ok()
    }

    /// The board it leads to; none before it is made and once it is gone.
    pub(crate) fn board(&self) -> Option<OutputBoard> {
        let board = self.0.get()?.upgrade()?;
        Some(OutputBoard { board })
    }
}

impl OutputBoard {
    /// The board of a conductor woken by `wake` (the handle of the thread that will lead it), with
    /// room for the counts of `modules` modules (more are counted in segments made when they
    /// come), its stages taking `settings.activity_holders_max` places when their scope says no
    /// other, and its times read on `clock`. The queue of the consumers and the registry of the
    /// channels are reserved now, at the declared values of `frame.consumers.requests_max` and
    /// `frame.channels.max`; a host that reads them gives them ([`Self::under`]).
    pub fn new(
        wake: WakeHandle,
        clock: MonotonicClock,
        modules: usize,
        settings: &OutputBoardSettings,
    ) -> Self {
        let consumers = FrameConsumerSettings::default();
        let channels = FrameChannelSettings::default();
        Self::under(wake, clock, modules, (settings, consumers, &channels))
    }

    /// The same, its queue of the consumers and its registry of the channels reserved as
    /// `consumers` (`frame.consumers.requests_max`) and `channels` (`frame.channels.max`) say.
    pub fn under(
        wake: WakeHandle,
        clock: MonotonicClock,
        modules: usize,
        (settings, consumers, channels): (
            &OutputBoardSettings,
            FrameConsumerSettings,
            &FrameChannelSettings,
        ),
    ) -> Self {
        let requests = Arc::new(ImageRequests::new(wake));
        let board = Board {
            consumers: Arc::new(ConsumerDesk::new(Arc::clone(&requests), consumers)),
            channels: ChannelRegistry::new(channels.max),
            compiler: OnceLock::new(),
            requests,
            stages: AtomicUsize::new(0),
            tables: core::array::from_fn(|_| OnceLock::new()),
            modules: core::array::from_fn(|_| OnceLock::new()),
            first_modules: modules.max(1),
            holders_max: settings.activity_holders_max,
            clock,
            events: OnceLock::new(),
            desk: RequestDesk::new(settings.stage_requests_max),
            graphs: RequestDesk::new(settings.graph_requests_max),
        };
        if let Some(first) = board.modules.first() {
            let length = board.first_modules;
            first.get_or_init(|| (0..length).map(|_| ModuleCount::new()).collect());
        }
        Self {
            board: Arc::new(board),
        }
    }

    /// The handle that asks images of the stages.
    pub fn image_requests(&self) -> ImageRequestHandle {
        ImageRequestHandle::new(Arc::clone(&self.board.requests))
    }

    /// The activity of `module` on `stage` of `generation` (as `StageState::Added`, or
    /// `FrameConductor::add_output_stage`, gave them), from which the module takes its places.
    ///
    /// # Errors
    ///
    /// `frame.unknown_output` when no stage of that generation holds the place `stage`: never
    /// added, or gone, its place maybe taken again by another stage; a name of module that cannot
    /// be kept (`name.*`).
    pub fn output_activity(
        &self,
        stage: OutputId,
        generation: u32,
        module: ModuleName,
    ) -> Result<OutputActivity, FrameError> {
        // An identifier kept past its stage never reaches the stage that took its place.
        if !self.board.holds_place(stage.to_raw(), generation) {
            return Err(super::errors::unknown_output(stage.to_raw()));
        }
        let name = interned(module.0)?.raw().saturating_add(1);
        if self.board.module_rank(name, true).is_none() {
            return Err(modules_full(stage));
        }
        Ok(OutputActivity {
            board: Arc::clone(&self.board),
            stage: stage.to_raw(),
            generation,
            module: name,
        })
    }

    /// The handle that gives back the places of a module, for the host of the modules.
    pub fn activity_releaser(&self) -> ActivityReleaser {
        ActivityReleaser {
            board: Arc::clone(&self.board),
        }
    }

    /// Gives the board the registry its events go to (`frame.output_activity_released`): the
    /// host, once its registry is made. Whether it took it: the first registry given is kept.
    pub fn send_events_to(&self, registry: Arc<Registry>) -> bool {
        self.board.events.set(registry).is_ok()
    }

    /// The table of the requests, for the conductor.
    pub(crate) fn requests(&self) -> &ImageRequests {
        &self.board.requests
    }

    /// The bound of the places of activity of a stage whose scope says `holders`: the key of the
    /// places given back the conductor keeps.
    pub(crate) fn places_bound(&self, holders: Option<u32>) -> u32 {
        self.board.bound_of(holders)
    }

    /// The place of a stage added, held now, and its generation (`Board::take_place`): `again`,
    /// a place given back of that bound, or a new one, its flag of requests and its table of
    /// `holders` places of activity made. `None` when the 65 536 places are made. Off the frame;
    /// only the conductor adds.
    pub(crate) fn take_place(
        &self,
        holders: Option<u32>,
        again: Option<u16>,
    ) -> Option<(u16, u32)> {
        self.board.take_place(holders, again)
    }

    /// Gives back the place of a stage removed (`Board::give_place_back`): the generation it held
    /// and the bound of its table.
    pub(crate) fn give_place_back(&self, place: u16) -> Option<(u32, u32)> {
        self.board.give_place_back(place)
    }

    /// Whether a stage holds the place of `output`: what `frame.consumer.list` asks of a stage
    /// named.
    pub(crate) fn holds_stage(&self, output: OutputId) -> bool {
        self.board
            .stage(usize::from(output.to_raw()))
            .is_some_and(|activity| activity.life.load(Ordering::Acquire) & PLACE_HELD != 0)
    }

    /// Whether the lease of the stage of the place `place`, of generation `generation`, dropped:
    /// read by the conductor at a news of the stages.
    pub(crate) fn leaving(&self, place: u16, generation: u32) -> bool {
        self.board
            .stage(usize::from(place))
            .is_some_and(|activity| left(&activity.life, generation))
    }

    /// Emits the event of the topic named `topic` with `words`, once the host gave the registry:
    /// what the conductor says of the stages it adds and removes.
    pub(crate) fn emit(&self, topic: &str, words: EventPayload) {
        self.board.emit(topic, words);
    }

    /// Asks the conductor to add a stage of a module
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A39.2):
    /// `request` names it, and holds the stage and the bound graph of its image, compiled by
    /// `graph_compiler`. A case of answer and a place of the queue taken, the news said to the
    /// conductor, which adds the stage when the load of the main track is home, between two cycles;
    /// the lease given back says the answer, and removes the stage when it drops. Off the frame,
    /// from any thread: no allocation, no lock, no wait.
    ///
    /// # Errors
    ///
    /// The request comes back whole when every case or every place of the queue is taken
    /// (`frame.output.stage_requests_max` requests in flight), or when the conductor closed:
    /// counted, never lost; the module asks again at its next point of service.
    pub fn add_stage(&self, request: StageRequest) -> Result<StageLease, StageRequest> {
        let case = self.board.desk.deposit(request, &self.board.requests)?;
        Ok(StageLease {
            board: Arc::clone(&self.board),
            held: LeaseHold::Case(case),
            graph_case: AtomicU32::new(NO_GRAPH_CASE),
        })
    }

    /// Deposits `graph`, compiled by `graph_compiler` and bound by the module, to take the place
    /// of the graph of the image of the stage of `lease`
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` F1). The conductor takes it when the load of the main
    /// track is home, exchanges it between two images of the stage, then asks one image; the graph
    /// before draws until then, and an image out ends with it. `StageLease::graph_state` says the
    /// answer. A second graph deposited before the exchange takes the place of the first; an answer
    /// not read gives its case back here. Off the image, from any thread, the deposits of one lease
    /// one after the other: made at once, none is the last. No wait; the names of its nodes new to
    /// the process are kept here, which locks the table of names and allocates.
    ///
    /// # Errors
    ///
    /// The graph comes back whole, counted, when the stage is not added yet, is refused or left
    /// already, when every case or every place of the queue is taken
    /// (`frame.output.graph_requests_max` requests in flight), when the conductor closed, or when
    /// `lease` is of another board. The graph deposited before, if any, still waits. The module
    /// deposits again at its next point of service, unless its stage left.
    pub fn replace_graph(&self, lease: &StageLease, graph: BoundGraph) -> Result<(), BoundGraph> {
        let desk = &self.board.graphs;
        let Some((output, generation)) = self.living_stage_of(lease) else {
            return Err(desk.counted_refused(graph));
        };
        graph.keep_names();
        lease.give_answer_back();
        let request = GraphRequest {
            output,
            generation,
            graph,
        };
        let case = desk
            .deposit(request, &self.board.requests)
            .map_err(|request| request.graph)?;
        lease.let_graph_go(graph_case_word(case));
        Ok(())
    }

    /// The stage of `lease`, a lease of this board, and the generation of its place, while it holds
    /// it; read without giving its case of answer back.
    fn living_stage_of(&self, lease: &StageLease) -> Option<(OutputId, u32)> {
        if !Arc::ptr_eq(&self.board, &lease.board) {
            return None;
        }
        match self.board.desk.peek(lease.held) {
            LeaseHold::Added { place, generation } => self
                .board
                .holds_place(place, generation)
                .then_some((OutputId(place), generation)),
            LeaseHold::Case(_) | LeaseHold::Refused(_) => None,
        }
    }

    /// The desk of the requests that replace the graph of a stage, for the conductor.
    pub(crate) fn graphs(&self) -> &RequestDesk<GraphRequest> {
        &self.board.graphs
    }

    /// Inscribes `consumer` as a consumer of the slots of the stage `stage` of `generation` (as
    /// `StageState::Added`, or `FrameConductor::add_output_stage`, gave them)
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A55.2): a case of answer and a place of the queue taken, the news said to the
    /// conductor, which inscribes it between two cycles, once the input of the stage is home, never
    /// during an image. The lease given back says the answer, and takes the consumer out when it
    /// drops. Off the image, from any thread: no allocation, no lock, no wait.
    ///
    /// # Errors
    ///
    /// The consumer comes back whole when every case or every place of the queue is taken
    /// (`frame.consumers.requests_max` requests in flight), or when the conductor closed:
    /// counted, never lost; the module asks again at its next point of service.
    pub fn add_consumer(
        &self,
        stage: OutputId,
        generation: u32,
        consumer: Box<dyn SlotConsumer>,
    ) -> Result<ConsumerLease, Box<dyn SlotConsumer>> {
        let consumers = &self.board.consumers;
        let request = ConsumerRequest {
            stage,
            generation,
            consumer,
        };
        match consumers.deposit(request) {
            Ok(case) => Ok(ConsumerLease::of_case(Arc::clone(consumers), case)),
            Err(request) => Err(request.consumer),
        }
    }

    /// The registry of the channels of publication: the one way to declare a channel
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A55.6 (a)).
    pub fn channels(&self) -> &ChannelRegistry {
        &self.board.channels
    }

    /// The consumers of the slots the board holds, for the conductor and the commands.
    pub(crate) fn consumers(&self) -> &ConsumerDesk {
        &self.board.consumers
    }

    /// What compiles the graph of the image of a stage a module adds, lent by the conductor from
    /// its scheduler when it is made; `None` while no conductor took the board.
    pub fn graph_compiler(&self) -> Option<GraphCompiler> {
        self.board.compiler.get().copied()
    }

    /// Lends the board the compiler of the scheduler of its conductor: when the conductor is made.
    /// Whether it took it: a board serves one conductor, and refuses a second.
    pub(crate) fn lend_compiler(&self, compiler: GraphCompiler) -> bool {
        self.board.compiler.set(compiler).is_ok()
    }

    /// The next request of a stage deposited, and the rank of its case: the conductor empties the
    /// queue when the load of the main track is home.
    pub(crate) fn next_stage_request(&self) -> Option<(u16, StageRequest)> {
        self.board.desk.next()
    }

    /// Whether the request of the case `case` was cancelled by its lease before the conductor
    /// applies it; its case is then given back.
    pub(crate) fn request_cancelled(&self, case: u16) -> bool {
        self.board.desk.cancelled_given_back(case)
    }

    /// Answers the request of the case `case`: added at `place`, of `generation`. `false` when its
    /// lease cancelled it meanwhile: its case is given back, and the conductor removes the stage
    /// it just added.
    pub(crate) fn answer_added(&self, case: u16, place: u16, generation: u32) -> bool {
        self.board.desk.answer_added(case, place, generation)
    }

    /// Answers the request of the case `case`: refused by `code`. A case its lease cancelled is
    /// given back.
    pub(crate) fn answer_refused(&self, case: u16, code: ErrorCode) {
        self.board.desk.answer_refused(case, code);
    }

    /// Closes the desks of the requests of stages, of graphs and of consumers: no request deposited after
    /// it waits. Written before the conductor empties the queues a last time, in the one total
    /// order of each queue.
    pub(crate) fn close_requests(&self) {
        self.board.desk.close();
        self.board.graphs.close();
        self.board.consumers.desk.close();
    }

    /// What `frame.status` says of the requests of stages.
    pub(crate) fn stage_request_counts(&self) -> StageRequestCounts {
        self.board.desk.counts()
    }

    /// The holds of the stage of place `place`: one relaxed read, at each image of the stage.
    #[inline]
    pub(crate) fn activity_total(&self, place: usize) -> u64 {
        self.board
            .stage(place)
            .map_or(0, |stage| stage.total.load(Ordering::Relaxed))
    }

    /// The places of the stages, `output` alone when given, as `frame.output.activity.list`
    /// gives them: off the frame.
    pub(crate) fn list(&self, output: Option<OutputId>) -> Vec<StageActivityView> {
        let now = self.board.clock.now();
        let stages = self.board.stages.load(Ordering::Acquire);
        let mut views = Vec::new();
        for place in 0..stages {
            if output.is_some_and(|output| usize::from(output.to_raw()) != place) {
                continue;
            }
            let Some(activity) = self.board.stage(place) else {
                continue;
            };
            // A place no stage holds: nothing to say.
            if let Some((view, _)) = activity.of_one_stage(|| activity.view(place, now)) {
                views.push(view);
            }
        }
        views
    }

    /// The holds of the place of `holder` of `module` on `output`, read without clearing them:
    /// what a reset would clear.
    ///
    /// # Errors
    ///
    /// `frame.unknown_output`; `frame.unknown_activity_holder` when no taken place of the stage
    /// has this holder of this module.
    pub(crate) fn holds_of(
        &self,
        output: OutputId,
        module: &str,
        holder: &str,
    ) -> Result<u64, FrameError> {
        let found = self.place_of(output, module, holder)?;
        Ok(count_of(found.place.word.load(Ordering::Acquire)))
    }

    /// Clears the holds of the place of `holder` of `module` on `output`
    /// (`frame.output.activity.clear`), the taking found and no other: the generation of its
    /// holds moves on, the place and its key stay, the holds that follow count. The holds cleared.
    ///
    /// # Errors
    ///
    /// As `holds_of`.
    pub(crate) fn reset(
        &self,
        output: OutputId,
        module: &str,
        holder: &str,
    ) -> Result<u64, FrameError> {
        let stage = output.to_raw();
        loop {
            let FoundPlace {
                activity,
                generation,
                place,
                epoch,
            } = self.place_of(output, module, holder)?;
            #[cfg(test)]
            tests::meanwhile(tests::Point::PlaceFound);
            // Given back since it was found: the holder may have taken a place again, this one or
            // another. Searched again; it is unknown only once no place has its names.
            let Some((names, word)) = place.swap_taking(epoch, cleared) else {
                continue;
            };
            let holds = count_of(word);
            self.board.lower_total(stage, activity, holds);
            activity.resets.raise(generation);
            self.board
                .released(stage, names, holds, ReleaseCause::Command);
            return Ok(holds);
        }
    }

    /// The taken place of the stage `output` whose holder is `holder` of `module`, of one stage
    /// whole: a reset acts only on that taking, and is counted to that stage alone.
    fn place_of(
        &self,
        output: OutputId,
        module: &str,
        holder: &str,
    ) -> Result<FoundPlace<'_>, FrameError> {
        let activity = self
            .board
            .stage(usize::from(output.to_raw()))
            .ok_or_else(|| super::errors::unknown_output(output.to_raw()))?;
        let name_of = |text: &str| {
            t3dd_collections::find_name(text)
                .map(|name| name.raw().saturating_add(1))
                .ok_or_else(|| unknown_holder(output))
        };
        let (holder, module) = (name_of(holder)?, name_of(module)?);
        let search = || {
            activity.places.iter().find_map(|place| {
                let (taking, word) = place.standing_taking()?;
                taking
                    .is_of(holder, module)
                    .then_some((place, epoch_of(word)))
            })
        };
        match activity.of_one_stage(search) {
            Some((Some((place, epoch)), generation)) => Ok(FoundPlace {
                activity,
                generation,
                place,
                epoch,
            }),
            Some((None, _)) | None => Err(unknown_holder(output)),
        }
    }
}

/// The place of a holder, as a search found it (`OutputBoard::place_of`).
struct FoundPlace<'b> {
    /// The activity of its stage.
    activity: &'b StageActivity,
    /// The generation of that stage.
    generation: u32,
    place: &'b Place,
    /// The epoch of its taking.
    epoch: u64,
}

/// One stage, as `frame.output.activity.list` reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StageActivityView {
    pub(crate) output: u16,
    pub(crate) total: u64,
    pub(crate) bound: u32,
    pub(crate) refused: u64,
    pub(crate) resets: u64,
    pub(crate) places: Vec<PlaceView>,
}

/// One taken place, as `frame.output.activity.list` reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlaceView {
    pub(crate) holder: &'static str,
    pub(crate) module: &'static str,
    pub(crate) holds: u64,
    pub(crate) since_ns: u64,
    pub(crate) generation: u64,
}

/// The refusal of a place on `stage`, every one of its `bound` places taken.
fn holders_full(stage: OutputId, bound: usize) -> FrameError {
    EngineError::new(
        codes::ACTIVITY_HOLDERS_FULL,
        message!("every place of activity of the output stage {output} is taken ({bound}): the module asks an image at each image it prepares instead",
                 output = stage.to_raw(), bound = bound;
                 hint = t3dd_base::joined_text!(
                     "read the holders, or raise ",
                     OutputBoardSettings::ACTIVITY_HOLDERS_MAX_NAME
                 );
                 hint_command = FrameOutputActivityListCommand::NAME),
    )
}

/// The table of the modules is full: no count is left for one more module.
fn modules_full(stage: OutputId) -> FrameError {
    EngineError::new(
        codes::ACTIVITY_MODULES_FULL,
        message!("the board of the outputs counts no more module: the activity of the output stage {output} is refused",
                 output = stage.to_raw();
                 hint = "read the holders"; hint_command = FrameOutputActivityListCommand::NAME),
    )
}

/// The module already holds a place of `stage` under the holder named.
fn holder_taken(stage: OutputId) -> FrameError {
    EngineError::new(
        codes::ACTIVITY_HOLDER_TAKEN,
        message!("this module already holds a place of activity of the output stage {output} under this holder",
                 output = stage.to_raw();
                 hint = "keep the key of the place, or name another holder"; hint_command = FrameOutputActivityListCommand::NAME),
    )
}

/// No taken place of `output` has the holder named.
fn unknown_holder(output: OutputId) -> FrameError {
    EngineError::new(
        codes::UNKNOWN_ACTIVITY_HOLDER,
        message!("no place of activity of the output stage {output} has this holder of this module", output = output.to_raw();
                 hint = "read the holders"; hint_command = FrameOutputActivityListCommand::NAME),
    )
}

/// The activity of one module on one stage
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` A22.3):
/// what changes the image of the stage continuously takes a place of it, then holds it
/// while its output moves. `Send + Sync`; clone it for each thread that takes a place.
#[derive(Clone, Debug)]
pub struct OutputActivity {
    board: Arc<Board>,
    stage: u16,
    /// The generation of the place of the stage when the activity was made: once that stage
    /// left, no place is taken any more.
    generation: u32,
    /// The name of the module, interned, plus one.
    module: u32,
}

impl OutputActivity {
    /// Takes a place of the stage for `holder` (the camera, the effects, an animation), off the
    /// frame: at the preparation of the module, or when it learns of the stage.
    ///
    /// # Errors
    ///
    /// `frame.activity_holders_full` when every place of the stage is taken: said in the journal
    /// once per module, and counted; the module is not stopped, it asks an image of the stage at
    /// each image it prepares while its output moves (`ImageRequestHandle::request`). A name of
    /// holder that cannot be kept (`name.*`). `frame.activity_holder_taken` when this module
    /// already holds a place of the stage under this name: a place is named by its module and
    /// its holder, once. `frame.unknown_output` once the stage of the activity left: its place
    /// held by another stage, or by none.
    pub fn register(&self, holder: &'static str) -> Result<ActivityKey, FrameError> {
        let stage = OutputId(self.stage);
        let Some(activity) = self
            .board
            .stage(usize::from(self.stage))
            .filter(|activity| activity.holds_generation(self.generation))
        else {
            return Err(super::errors::unknown_output(self.stage));
        };
        #[cfg(test)]
        tests::meanwhile(tests::Point::StageSeen);
        let holder_name = interned(holder)?.raw().saturating_add(1);
        let named_already = activity.places.iter().any(|place| {
            place
                .standing_taking()
                .is_some_and(|(taking, _)| taking.is_of(holder_name, self.module))
        });
        if named_already {
            return Err(holder_taken(stage));
        }
        for (at, place) in activity.places.iter().enumerate() {
            let mut word = place.word.load(Ordering::Acquire);
            while word & TAKEN == 0 {
                // Taken and in writing: its names and its count are written before any release,
                // reset or list reads them, then the writing ends with a release.
                let taken = word | TAKEN | WRITING;
                match place.word.compare_exchange_weak(
                    word,
                    taken,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                ) {
                    Ok(_) => {
                        place.holder.store(holder_name, Ordering::Release);
                        place.module.store(self.module, Ordering::Release);
                        place
                            .since
                            .store(self.board.clock.now().0, Ordering::Release);
                        if let Some(count) = self
                            .board
                            .module_rank(self.module, false)
                            .and_then(|rank| self.board.module(rank))
                        {
                            count.places.fetch_add(1, Ordering::AcqRel);
                        }
                        // Out of writing, then the stage read again, in the one total order of
                        // `SeqCst` with the stage given back (`Board::give_place_back`): a stage
                        // that left meanwhile has its place given back here, or there.
                        place.word.fetch_and(!WRITING, Ordering::SeqCst);
                        #[cfg(test)]
                        tests::meanwhile(tests::Point::PlaceTaken);
                        if !activity.holds_generation(self.generation) {
                            let _ = self.board.give_back(self.stage, at, epoch_of(taken), None);
                            return Err(super::errors::unknown_output(self.stage));
                        }
                        return Ok(ActivityKey {
                            board: Arc::clone(&self.board),
                            stage: self.stage,
                            place: at,
                            epoch: epoch_of(taken),
                        });
                    }
                    Err(seen) => word = seen,
                }
            }
        }
        // Every place taken, or its stage gone meanwhile: a stage gone is not the stage that took
        // its place again, which counts and says nothing of this refusal.
        if !activity.holds_generation(self.generation) {
            return Err(super::errors::unknown_output(self.stage));
        }
        #[cfg(test)]
        tests::meanwhile(tests::Point::Refused);
        activity.refused.raise(self.generation);
        let said = self
            .board
            .module_rank(self.module, false)
            .and_then(|rank| self.board.module(rank))
            .is_none_or(|count| count.refusal_said.swap(true, Ordering::AcqRel));
        if !said {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                code = codes::ACTIVITY_HOLDERS_FULL,
                "every place of activity of the output stage {} is taken ({}); the module {} draws by its requests",
                self.stage,
                activity.places.len(),
                text_of(self.module)
            );
        }
        Err(holders_full(stage, activity.places.len()))
    }
}

/// A place of activity of a stage: owned by its module, never cloned, dropped with it. Dropped,
/// it gives the place back, every hold still out with it.
#[derive(Debug)]
pub struct ActivityKey {
    board: Arc<Board>,
    stage: u16,
    place: usize,
    epoch: u64,
}

impl ActivityKey {
    /// Holds the activity: while one hold of the stage is out, each due image of the stage is
    /// drawn. Adds to the total of the stage first, then to the place; the total brought from 0
    /// to 1 asks an image of the stage, which wakes the conductor when it rests. A key whose place
    /// was given back (its module stopped) gives a hold that holds nothing. No lock, no
    /// allocation.
    pub fn hold(&self) -> ActivityHold {
        let dead = ActivityHold {
            board: None,
            stage: self.stage,
            place: self.place,
            epoch: self.epoch,
            generation: 0,
        };
        let Some(activity) = self.board.stage(usize::from(self.stage)) else {
            return dead;
        };
        let Some(place) = activity.places.get(self.place) else {
            return dead;
        };
        let mut word = place.word.load(Ordering::Acquire);
        if word & TAKEN == 0 || epoch_of(word) != self.epoch {
            return dead;
        }
        let generation = generation_of(word);
        // The total first: a reset that clears the place meanwhile never takes this hold from it.
        if activity.total.fetch_add(1, Ordering::AcqRel) == 0 {
            self.board.requests.request(OutputId(self.stage));
        }
        loop {
            let alive = word & TAKEN != 0
                && epoch_of(word) == self.epoch
                && generation_of(word) == generation
                && count_of(word) < COUNT_MASK;
            if !alive {
                self.board.lower_total(self.stage, activity, 1);
                return dead;
            }
            match place.word.compare_exchange_weak(
                word,
                word + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    return ActivityHold {
                        board: Some(Arc::clone(&self.board)),
                        stage: self.stage,
                        place: self.place,
                        epoch: self.epoch,
                        generation,
                    };
                }
                Err(seen) => word = seen,
            }
        }
    }
}

impl Drop for ActivityKey {
    fn drop(&mut self) {
        let _ = self.board.give_back(
            self.stage,
            self.place,
            self.epoch,
            Some(ReleaseCause::KeyDropped),
        );
    }
}

/// One hold of an activity: dropped, it gives its share back, after an unwinding panic too, and
/// only in its own generation; the total brought back to 0 asks one last image of the stage.
#[derive(Debug)]
pub struct ActivityHold {
    /// `None`: a dead hold, which holds nothing.
    board: Option<Arc<Board>>,
    stage: u16,
    place: usize,
    epoch: u64,
    generation: u64,
}

impl ActivityHold {
    /// Whether it holds the activity: a hold taken on a place given back, or cleared as it was
    /// taken, holds nothing.
    pub fn holds(&self) -> bool {
        self.board.is_some()
    }
}

impl Drop for ActivityHold {
    fn drop(&mut self) {
        let Some(board) = self.board.take() else {
            return;
        };
        let Some(activity) = board.stage(usize::from(self.stage)) else {
            return;
        };
        let Some(place) = activity.places.get(self.place) else {
            return;
        };
        let mut word = place.word.load(Ordering::Acquire);
        loop {
            let own = word & TAKEN != 0
                && epoch_of(word) == self.epoch
                && generation_of(word) == self.generation
                && count_of(word) > 0;
            if !own {
                return;
            }
            match place.word.compare_exchange_weak(
                word,
                word - 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(seen) => word = seen,
            }
        }
        board.lower_total(self.stage, activity, 1);
    }
}

/// The handle that gives back the places of a module without holding the conductor
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A24.3):
/// the host of the modules holds it.
#[derive(Clone, Debug)]
pub struct ActivityReleaser {
    board: Arc<Board>,
}

impl ActivityReleaser {
    /// Gives back every place `module` holds on every stage, a stage added after the handle was
    /// made included (cause `module_stopped`): the places given back. For a module that holds no
    /// place, one read. Off the frame, at the end of a module; no lock, no allocation.
    ///
    /// A place still in writing (taken by `register` this very moment) is passed over: its
    /// names are not yet its own. The host calls `release` after the stop of the module, when no
    /// `register` of it runs any more, and before the next instance of the module starts
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A36.12):
    /// no place of it is then in writing.
    pub fn release(&self, module: ModuleName) -> u32 {
        let Some(name) = t3dd_collections::find_name(module.0) else {
            return 0;
        };
        let name = name.raw().saturating_add(1);
        let Some(count) = self
            .board
            .module_rank(name, false)
            .and_then(|rank| self.board.module(rank))
        else {
            return 0;
        };
        if count.places.load(Ordering::Acquire) == 0 {
            return 0;
        }
        let mut released = 0_u32;
        let stages = self.board.stages.load(Ordering::Acquire);
        for stage in 0..stages {
            let Some(activity) = self.board.stage(stage) else {
                continue;
            };
            let Ok(raw) = u16::try_from(stage) else {
                break;
            };
            for (at, place) in activity.places.iter().enumerate() {
                // The word first: a place in writing is skipped, its names not yet its own; the
                // names read after belong to the taking of that word, which `give_back` checks.
                let word = place.word.load(Ordering::Acquire);
                if !standing(word) || place.module.load(Ordering::Acquire) != name {
                    continue;
                }
                if self
                    .board
                    .give_back(raw, at, epoch_of(word), Some(ReleaseCause::ModuleStopped))
                    .is_some()
                {
                    released = released.saturating_add(1);
                }
            }
        }
        released
    }
}

/// Fixed (format): the bits of the state of a case of answer, its low ones.
const CASE_STATE_BITS: u32 = 3;
/// Fixed (format): the mask of the state of a case of answer.
const CASE_STATE: u64 = (1 << CASE_STATE_BITS) - 1;
/// Fixed (format): a case no request holds.
const CASE_FREE: u64 = 0;
/// Fixed (format): a case whose request waits for the conductor.
const CASE_WAITING: u64 = 1;
/// Fixed (format): a case whose stage was added: its place and its generation above its state.
const CASE_ADDED: u64 = 2;
/// Fixed (format): a case whose request was refused: the rank of its code above its state.
const CASE_REFUSED: u64 = 3;
/// Fixed (format): a case whose lease dropped while its request waited.
const CASE_CANCELLED: u64 = 4;
/// Fixed (format): where the generation of the stage starts in a case added, above its place.
const CASE_GENERATION_SHIFT: u32 = CASE_STATE_BITS + u16::BITS;

/// Fixed (format): the codes a request of a stage, of a graph or of a consumer may be refused by, in the order
/// of their ranks in a case
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` A39.3, A55.9); the last one says any
/// other refusal of the scheduler, which the conductor's adding cannot meet in a slot it reserved
/// itself.
static REFUSALS: [&ErrorCode; 15] = [
    &graph_codes::PORT_TABLE_FULL,
    &graph_codes::TOO_MANY_GRAPHS,
    &graph_codes::GRAPH_BUSY,
    &graph_codes::UNKNOWN_GRAPH,
    &graph_codes::INBOX_TOO_SMALL,
    &codes::OUTPUT_PLACES_FULL,
    &codes::CONDUCTOR_CLOSED,
    &t3dd_settings::codes::OUT_OF_RANGE,
    &codes::UNKNOWN_OUTPUT,
    &crate::publish::codes::CONSUMERS_FULL,
    &crate::publish::codes::CONSUMER_CONFLICT,
    &crate::publish::codes::CHANNELS_FULL,
    &crate::publish::codes::CHANNEL_TYPE_MISMATCH,
    &codes::OUTPUT_GRAPH_SUPERSEDED,
    &codes::SCHEDULER_REFUSED,
];

/// The word of a case added: the stage at `place`, of `generation`.
#[inline]
fn added_word(place: u16, generation: u32) -> u64 {
    CASE_ADDED
        | (u64::from(place) << CASE_STATE_BITS)
        | (u64::from(generation) << CASE_GENERATION_SHIFT)
}

/// The word of a case refused by `code`; a code past the table says any other refusal of the
/// scheduler, the last of the table.
#[inline]
fn refused_word(code: ErrorCode) -> u64 {
    let rank = REFUSALS
        .iter()
        .position(|&known| *known == code)
        .unwrap_or(REFUSALS.len() - 1);
    CASE_REFUSED | (u64::try_from(rank).unwrap_or(u64::MAX) << CASE_STATE_BITS)
}

/// What a final word of a case says, read by its lease.
#[inline]
fn final_of(word: u64) -> Option<LeaseHold> {
    match word & CASE_STATE {
        CASE_ADDED => Some(LeaseHold::Added {
            place: u16::try_from((word >> CASE_STATE_BITS) & u64::from(u16::MAX)).ok()?,
            generation: u32::try_from(word >> CASE_GENERATION_SHIFT).ok()?,
        }),
        CASE_REFUSED => {
            let rank = usize::try_from(word >> CASE_STATE_BITS).ok()?;
            // A rank past the table: the last, any other refusal of the scheduler.
            let code = REFUSALS
                .get(rank)
                .map_or(codes::SCHEDULER_REFUSED, |code| **code);
            Some(LeaseHold::Refused(code))
        }
        _ => None,
    }
}

/// The requests a board holds of one kind, and their cases of answer
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A39.2 and 2 bis, A55.2
/// (c)): both reserved when the board is made, for a bound of requests in flight. The stages, the
/// graphs that replace theirs and the consumers each have one: the same machine of the cases, the
/// same lease.
pub(crate) struct RequestDesk<R> {
    /// The requests deposited, each with the rank of its case: emptied by the conductor.
    queue: BoundedQueue<(u16, R)>,
    /// The cases of answer, one word each.
    cases: Box<[AtomicU64]>,
    /// Whether the conductor closed: no request waits after it. Written and read in the one total
    /// order of the queue.
    closed: AtomicBool,
    /// The requests refused: given back to their module (every case or place of the queue taken,
    /// or the conductor closed), or answered refused (by the conductor, or by the deposit that
    /// found it closed).
    refused: AtomicU64,
    /// The requests whose lease dropped while they waited.
    cancelled: AtomicU64,
    /// The cases taken.
    in_flight: AtomicU32,
}

impl<R> core::fmt::Debug for RequestDesk<R> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RequestDesk")
            .field("cases", &self.cases.len())
            .field("in_flight", &self.in_flight.load(Ordering::Relaxed))
            .field("closed", &self.closed.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl<R> RequestDesk<R> {
    /// A desk for `bound` requests in flight, all reserved now.
    pub(crate) fn new(bound: u32) -> Self {
        let bound = NonZeroUsize::new(room(bound)).unwrap_or(NonZeroUsize::MIN);
        Self {
            queue: BoundedQueue::new(bound),
            cases: (0..bound.get())
                .map(|_| AtomicU64::new(CASE_FREE))
                .collect(),
            closed: AtomicBool::new(false),
            refused: AtomicU64::new(0),
            cancelled: AtomicU64::new(0),
            in_flight: AtomicU32::new(0),
        }
    }

    /// Deposits `request`: a case of answer and a place of the queue taken, the news raised on
    /// `requests`, which wakes the conductor. The rank of its case. No allocation, no lock, no
    /// wait.
    ///
    /// # Errors
    ///
    /// The request comes back whole when every case or every place of the queue is taken, or
    /// when the conductor closed: counted, never lost.
    pub(crate) fn deposit(&self, request: R, requests: &ImageRequests) -> Result<u16, R> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(self.counted_refused(request));
        }
        #[cfg(test)]
        tests::meanwhile(tests::Point::DeskOpen);
        let Some(case) = self.take_case() else {
            return Err(self.counted_refused(request));
        };
        if let Err((_, request)) = self.queue.push((case, request)) {
            self.give_case_back(case);
            return Err(self.counted_refused(request));
        }
        #[cfg(test)]
        tests::meanwhile(tests::Point::Deposited);
        requests.raise_stage_news();
        // The conductor may have closed meanwhile. Its bit and the queue are in one total order:
        // either it finds the request in the queue as it empties it, or this reading finds the
        // bit; never neither.
        if self.closed.load(Ordering::SeqCst) {
            let _ = self.answer(case, refused_word(codes::CONDUCTOR_CLOSED));
        }
        Ok(case)
    }

    /// `request`, given back to its module, one more refused.
    fn counted_refused<T>(&self, request: T) -> T {
        self.refused.fetch_add(1, Ordering::Relaxed);
        request
    }

    /// The next request deposited, and the rank of its case.
    #[inline]
    pub(crate) fn next(&self) -> Option<(u16, R)> {
        self.queue.pop()
    }

    /// Closes the desk: no request deposited after it waits. Written before the conductor empties
    /// the queue a last time, in the one total order of the queue.
    pub(crate) fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }

    /// Each case taken, by its rank, and what it holds: what `frame.consumer.list` says of each
    /// lease waiting. Off the image, without a lock; a case read as it changes says one state or
    /// the other, never a mix (one word).
    pub(crate) fn taken_cases(&self) -> impl Iterator<Item = (u16, CaseView)> + '_ {
        self.cases.iter().enumerate().filter_map(|(rank, case)| {
            let word = case.load(Ordering::Acquire);
            let view = match word & CASE_STATE {
                CASE_FREE => return None,
                CASE_WAITING => CaseView::Waiting,
                CASE_CANCELLED => CaseView::Cancelled,
                _ => match final_of(word)? {
                    LeaseHold::Added { place, .. } => CaseView::Added { place },
                    LeaseHold::Refused(code) => CaseView::Refused(code),
                    LeaseHold::Case(_) => return None,
                },
            };
            Some((u16::try_from(rank).ok()?, view))
        })
    }

    /// The cases of answer the desk holds.
    #[inline]
    pub(crate) fn case_count(&self) -> usize {
        self.cases.len()
    }

    /// What `frame.status` and `frame.consumer.list` say of the requests of the desk.
    pub(crate) fn counts(&self) -> StageRequestCounts {
        StageRequestCounts {
            refused: self.refused.load(Ordering::Relaxed),
            cancelled: self.cancelled.load(Ordering::Relaxed),
            in_flight: self.in_flight.load(Ordering::Relaxed),
            bound: t3dd_base::saturated_u32(self.cases.len()),
        }
    }

    /// The case of rank `case`.
    #[inline]
    fn case(&self, case: u16) -> Option<&AtomicU64> {
        self.cases.get(usize::from(case))
    }

    /// Takes the first free case, waiting from now: its rank, or `None` when every case is taken.
    fn take_case(&self) -> Option<u16> {
        for (rank, case) in self.cases.iter().enumerate() {
            if case
                .compare_exchange(CASE_FREE, CASE_WAITING, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
            {
                self.in_flight.fetch_add(1, Ordering::Relaxed);
                return u16::try_from(rank).ok();
            }
        }
        None
    }

    /// Gives the case `case` back: free for the next request.
    fn give_case_back(&self, case: u16) {
        if let Some(word) = self.case(case) {
            word.store(CASE_FREE, Ordering::Release);
            self.in_flight.fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// Writes the final word `answer` in the case `case` while it waits, by one compare-exchange.
    /// Whether it was written; a case cancelled by its lease is given back instead, and a case
    /// already final (answered by the deposit after a close, or by the conductor) is left.
    fn answer(&self, case: u16, answer: u64) -> bool {
        let Some(word) = self.case(case) else {
            return false;
        };
        match word.compare_exchange(CASE_WAITING, answer, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => {
                if answer & CASE_STATE == CASE_REFUSED {
                    self.refused.fetch_add(1, Ordering::Relaxed);
                }
                true
            }
            Err(CASE_CANCELLED) => {
                self.give_case_back(case);
                false
            }
            Err(_) => false,
        }
    }

    /// Answers the request of the case `case`: added at `place`, of `generation`. `false` when its
    /// lease cancelled it meanwhile: its case is given back, and the conductor takes back what it
    /// just added.
    pub(crate) fn answer_added(&self, case: u16, place: u16, generation: u32) -> bool {
        self.answer(case, added_word(place, generation))
    }

    /// Answers the request of the case `case`: refused by `code`. A case its lease cancelled is
    /// given back.
    pub(crate) fn answer_refused(&self, case: u16, code: ErrorCode) {
        let _ = self.answer(case, refused_word(code));
    }

    /// Whether the case `case` was cancelled by its lease: then given back.
    pub(crate) fn cancelled_given_back(&self, case: u16) -> bool {
        let cancelled = self
            .case(case)
            .is_some_and(|word| word.load(Ordering::Acquire) == CASE_CANCELLED);
        if cancelled {
            self.give_case_back(case);
        }
        cancelled
    }

    /// What a lease holding `held` reads: its answer once final, its case then given back at once
    /// and the answer kept in `held`.
    pub(crate) fn read(&self, held: &mut LeaseHold) -> LeaseHold {
        let said = self.peek(*held);
        if let LeaseHold::Case(case) = *held
            && said != *held
        {
            self.give_case_back(case);
            *held = said;
        }
        said
    }

    /// What a lease holding `held` would read, its case kept: its answer once final, `held`
    /// itself until then.
    fn peek(&self, held: LeaseHold) -> LeaseHold {
        let LeaseHold::Case(case) = held else {
            return held;
        };
        self.case(case)
            .and_then(|word| final_of(word.load(Ordering::Acquire)))
            .unwrap_or(held)
    }

    /// What a lease holding `held` does when it drops (`008-api-publique.md` A39.2 bis): a request not
    /// applied yet is cancelled; an answer not read gives its case back. The place and the
    /// generation of what was added, which the lease then takes back; none otherwise. Never a
    /// failure, a wait or an allocation.
    pub(crate) fn let_go(&self, held: LeaseHold) -> Option<(u16, u32)> {
        match held {
            LeaseHold::Case(case) => {
                let word = self.case(case)?;
                let mut seen = word.load(Ordering::Acquire);
                loop {
                    match seen & CASE_STATE {
                        // Not applied yet: cancelled; the conductor drops the request and gives
                        // the case back, or, applying it now, takes back what it adds.
                        CASE_WAITING => match word.compare_exchange(
                            CASE_WAITING,
                            CASE_CANCELLED,
                            Ordering::AcqRel,
                            Ordering::Acquire,
                        ) {
                            Ok(_) => {
                                self.cancelled.fetch_add(1, Ordering::Relaxed);
                                return None;
                            }
                            Err(now) => seen = now,
                        },
                        // Answered, unread: the case given back, and what was added taken back.
                        _ => {
                            let hold = final_of(seen)?;
                            self.give_case_back(case);
                            return match hold {
                                LeaseHold::Added { place, generation } => Some((place, generation)),
                                _ => None,
                            };
                        }
                    }
                }
            }
            LeaseHold::Added { place, generation } => Some((place, generation)),
            LeaseHold::Refused(_) => None,
        }
    }
}

/// What `frame.status` says of the requests of stages of a board.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct StageRequestCounts {
    /// The requests refused: given back to their module (every case or place of the queue taken,
    /// or the conductor closed), or answered refused (by the conductor, or by the deposit that
    /// found it closed).
    pub(crate) refused: u64,
    /// The requests whose lease dropped while they waited.
    pub(crate) cancelled: u64,
    /// The cases taken: the requests whose answer is not read yet.
    pub(crate) in_flight: u32,
    /// The bound of the requests in flight (`frame.output.stage_requests_max`).
    pub(crate) bound: u32,
}

/// A request of a module to add an output stage while the conductor runs (`OutputBoard::add_stage`,
/// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A39.2).
pub struct StageRequest {
    /// The name of the stage: the scope of its settings.
    pub name: NameKey,
    /// The stage.
    pub stage: Box<dyn OutputStage>,
    /// The graph of its image, compiled by `OutputBoard::graph_compiler` and bound by the module:
    /// the conductor installs it, and holds it while the stage lives.
    pub graph: BoundGraph,
}

/// The answer to a request of a stage, as its lease reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StageState {
    /// The conductor has not applied the request yet.
    Waiting,
    /// The stage was added: its identifier, and the generation of its place.
    Added {
        /// The stage.
        output: OutputId,
        /// The generation of its place: the stages that held it before have lower ones.
        generation: u32,
    },
    /// The request was refused by this code: nothing of it was kept.
    Refused(ErrorCode),
}

/// A graph that replaces the one of the image of a stage (`OutputBoard::replace_graph`), on its
/// way to the conductor.
pub(crate) struct GraphRequest {
    /// The stage.
    pub(crate) output: OutputId,
    /// The generation of its place: past, the graph never reaches the stage that took the place.
    pub(crate) generation: u32,
    /// The graph.
    pub(crate) graph: BoundGraph,
}

/// The answer to the last graph deposited with a lease (`OutputBoard::replace_graph`), as the
/// lease reads it (`StageLease::graph_state`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GraphState {
    /// No graph was deposited, or its answer was read already.
    Idle,
    /// The conductor has not exchanged it yet: the graph before draws.
    Waiting,
    /// The exchange is done: the images that leave from now on are of the new graph.
    InForce,
    /// Refused by this code: the graph before stays, and draws.
    Refused(ErrorCode),
}

/// What a case of answer taken holds, as the commands read it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CaseView {
    /// Its request waits for the conductor.
    Waiting,
    /// Added at the place `place`, its answer not read yet.
    Added { place: u16 },
    /// Refused by this code, its answer not read yet.
    Refused(ErrorCode),
    /// Its lease dropped while it waited; the conductor gives the case back.
    Cancelled,
}

/// What a lease holds: its case while its answer is not read, then the answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LeaseHold {
    /// The rank of its case.
    Case(u16),
    /// The place and the generation of what was added.
    Added { place: u16, generation: u32 },
    /// The code that refused it.
    Refused(ErrorCode),
}

/// The lease of a stage a module asked (`OutputBoard::add_stage`): owned by its module, neither
/// cloned nor copied. It holds its case of answer until the answer is read (`state`), then the
/// place and the generation of its stage. Dropped, it removes the stage: the one way to remove
/// it, which cannot be forgotten — the stop of a module, its panic and a host dropped without a
/// stop drop it. A drop never fails, never waits, never allocates. The graph it deposited last for
/// its stage (`OutputBoard::replace_graph`) goes with it.
#[derive(Debug)]
pub struct StageLease {
    board: Arc<Board>,
    held: LeaseHold,
    /// The case of the last graph deposited whose answer is not read yet (`graph_case_word`);
    /// `NO_GRAPH_CASE`: none.
    graph_case: AtomicU32,
}

/// Fixed (format): the word of a lease that holds no case of a graph.
const NO_GRAPH_CASE: u32 = 0;

/// The word of a lease that holds the case of rank `case` of the desk of the graphs: its rank,
/// plus one.
#[inline]
fn graph_case_word(case: u16) -> u32 {
    u32::from(case) + 1
}

/// The case the word `word` of a lease holds, if any.
#[inline]
fn graph_case_of(word: u32) -> Option<u16> {
    word.checked_sub(1)
        .and_then(|case| u16::try_from(case).ok())
}

impl StageLease {
    /// The answer to the request. Read final (added or refused), its case is given back at once:
    /// a module that keeps a thousand stages holds no case.
    pub fn state(&mut self) -> StageState {
        match self.board.desk.read(&mut self.held) {
            LeaseHold::Case(_) => StageState::Waiting,
            LeaseHold::Added { place, generation } => StageState::Added {
                output: OutputId(place),
                generation,
            },
            LeaseHold::Refused(code) => StageState::Refused(code),
        }
    }

    /// The answer to the last graph deposited with this lease (`OutputBoard::replace_graph`). Read
    /// final (in force or refused), its case is given back at once, and the next reading says
    /// `Idle`: a module reads it at its next point of service. An answer never read keeps its case
    /// until the next deposit or the drop of the lease, counted in flight.
    pub fn graph_state(&mut self) -> GraphState {
        let word = self.graph_case.get_mut();
        let Some(case) = graph_case_of(*word) else {
            return GraphState::Idle;
        };
        let answer = match self.board.graphs.read(&mut LeaseHold::Case(case)) {
            LeaseHold::Case(_) => return GraphState::Waiting,
            LeaseHold::Added { .. } => GraphState::InForce,
            LeaseHold::Refused(code) => GraphState::Refused(code),
        };
        *word = NO_GRAPH_CASE;
        answer
    }

    /// Gives back the case of an answer final and not read, before the next deposit takes its own:
    /// with every case taken by such answers, a deposit would come back without end. A graph that
    /// waits keeps its case.
    fn give_answer_back(&self) {
        let held = graph_case_of(self.graph_case.load(Ordering::Acquire)).map(LeaseHold::Case);
        if held.is_some_and(|held| self.board.graphs.peek(held) != held) {
            self.let_graph_go(NO_GRAPH_CASE);
        }
    }

    /// Holds the case of the word `next` from now on, and lets the one it held go: a graph not
    /// exchanged yet is cancelled, an answer not read gives its case back.
    fn let_graph_go(&self, next: u32) {
        if let Some(case) = graph_case_of(self.graph_case.swap(next, Ordering::AcqRel)) {
            let _ = self.board.graphs.let_go(LeaseHold::Case(case));
        }
    }
}

impl Drop for StageLease {
    fn drop(&mut self) {
        // Its graph first: cancelled before the news of the stage that leaves.
        self.let_graph_go(NO_GRAPH_CASE);
        if let Some((place, generation)) = self.board.desk.let_go(self.held) {
            self.board.leave(place, generation);
        }
    }
}

impl Board {
    /// The counts of the modules that hold places, by name: for the tests of the crate.
    #[cfg(test)]
    fn held_by_module(&self) -> Vec<(&'static str, u32)> {
        self.modules
            .iter()
            .map_while(OnceLock::get)
            .flat_map(|segment| segment.iter())
            .filter_map(|count| {
                let places = count.places.load(Ordering::Acquire);
                (places > 0).then(|| (text_of(count.name.load(Ordering::Acquire)), places))
            })
            .collect()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use t3dd_base::test_support::Lift;

    fn board(holders: u32) -> OutputBoard {
        let board = OutputBoard::new(
            WakeHandle::of_current_thread(),
            MonotonicClock::start(),
            2,
            &OutputBoardSettings {
                activity_holders_max: holders,
                ..OutputBoardSettings::default()
            },
        );
        assert_eq!(
            board.take_place(None, None),
            Some((0, 0)),
            "the first place"
        );
        board
    }

    /// The queues and the registry of a board are as long as the settings say. Fault to see failing:
    /// the declared values, whatever the settings.
    #[test]
    fn a_board_is_reserved_as_its_settings_say() {
        let consumers = FrameConsumerSettings {
            requests_max: 5,
            ..FrameConsumerSettings::default()
        };
        let settings = OutputBoardSettings {
            stage_requests_max: 3,
            graph_requests_max: 4,
            ..OutputBoardSettings::default()
        };
        let board = OutputBoard::under(
            WakeHandle::of_current_thread(),
            MonotonicClock::start(),
            0,
            (&settings, consumers, &FrameChannelSettings { max: 7 }),
        );
        assert_eq!(board.board.desk.counts().bound, 3);
        assert_eq!(board.board.graphs.counts().bound, 4);
        assert_eq!(board.board.consumers.desk.counts().bound, 5);
        assert_eq!(board.channels().ranks(), 7);
    }

    #[test]
    fn the_board_crosses_threads() {
        fn shared<T: Send + Sync>() {}
        shared::<OutputBoard>();
        shared::<OutputActivity>();
        shared::<ActivityKey>();
        shared::<ActivityHold>();
        shared::<ActivityReleaser>();
        shared::<StageLease>();
    }

    /// A lease kept past its stage never removes the stage that took its place again: the bit
    /// leaving is raised only in the generation of the lease
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` A39.5). A board serves one conductor (`frame.board_served`), so a lease that
    /// outlives its stage is made here, at the board: its stage given back, its place taken again.
    #[test]
    fn an_old_lease_never_removes_a_place_taken_again() {
        let board = board(4);
        let lease_of = |generation: u32| StageLease {
            board: Arc::clone(&board.board),
            held: LeaseHold::Added {
                place: 0,
                generation,
            },
            graph_case: AtomicU32::new(NO_GRAPH_CASE),
        };
        let old = lease_of(0);
        assert_eq!(board.give_place_back(0), Some((0, 4)));
        assert_eq!(board.take_place(None, Some(0)), Some((0, 1)), "taken again");
        drop(old);
        assert!(!board.leaving(0, 1), "the old lease removed nothing");
        drop(lease_of(1));
        assert!(board.leaving(0, 1), "its own lease removes it");
    }

    /// The table of the places of the stages holds the 65 536 places of an identifier of a stage
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` A39.5), and refuses one more; a place given back is taken again, one
    /// generation higher, and only by a stage whose bound of activity is its table's.
    #[test]
    fn a_full_table_of_places_refuses_the_add() {
        let board = OutputBoard::new(
            WakeHandle::of_current_thread(),
            MonotonicClock::start(),
            1,
            &OutputBoardSettings {
                activity_holders_max: 1,
                ..OutputBoardSettings::default()
            },
        );
        for place in 0..=u16::MAX {
            assert_eq!(
                board.take_place(None, None),
                Some((place, 0)),
                "the place {place}"
            );
        }
        assert_eq!(board.take_place(None, None), None, "no 65 537th place");
        assert_eq!(board.give_place_back(7), Some((0, 1)));
        // Another bound of activity: the place given back is not its table, and none is left.
        assert_eq!(board.take_place(Some(2), Some(7)), None);
        assert_eq!(
            board.take_place(None, Some(7)),
            Some((7, 1)),
            "taken again, one generation higher"
        );
        assert_eq!(board.take_place(None, Some(7)), None, "held: none is left");
    }

    #[test]
    fn a_word_keeps_its_parts() {
        let word = word_of(true, 5, 9, 3);
        assert_eq!(
            (
                word & TAKEN != 0,
                epoch_of(word),
                generation_of(word),
                count_of(word)
            ),
            (true, 5, 9, 3)
        );
        let free = freed(word);
        assert_eq!(
            (
                free & TAKEN != 0,
                epoch_of(free),
                generation_of(free),
                count_of(free)
            ),
            (false, 6, 10, 0)
        );
        // The parts wrap within their bits, never into the next.
        let wrapped = word_of(true, EPOCH_MASK + 1, GENERATION_MASK + 1, 0);
        assert_eq!((epoch_of(wrapped), generation_of(wrapped)), (0, 0));
        assert!(wrapped & TAKEN != 0);
    }

    #[test]
    fn holds_count_and_drop_back() -> Result<(), FrameError> {
        let board = board(4);
        let activity = board.output_activity(OutputId(0), 0, ModuleName("frame_test.camera"))?;
        let key = activity.register("camera")?;
        let first = key.hold();
        let second = key.hold();
        assert!(first.holds() && second.holds());
        assert_eq!(board.activity_total(0), 2);
        drop(first);
        assert_eq!(board.activity_total(0), 1);
        drop(second);
        assert_eq!(board.activity_total(0), 0);
        assert_eq!(
            board.board.held_by_module(),
            [("frame_test.camera", 1)],
            "the module holds one place"
        );
        drop(key);
        assert!(board.board.held_by_module().is_empty());
        Ok(())
    }

    /// A key that gives its place back and a release of a module allocate nothing.
    #[test]
    fn release_and_give_back_allocate_nothing() -> Result<(), FrameError> {
        let module = ModuleName("frame_test.alloc");
        let board = board(4);
        let activity = board.output_activity(OutputId(0), 0, module)?;
        let releaser = board.activity_releaser();
        let first = activity.register("first")?;
        let second = activity.register("second")?;
        let hold = second.hold();
        let mut out = Some((first, second, hold));
        let mut released = 0;
        let allocations = t3dd_base::test_support::allocations_of!(|| {
            if let Some((first, second, hold)) = out.take() {
                // Its key given back: `give_back`.
                drop(first);
                // The rest of the module, its hold out with it: `release`.
                released = releaser.release(module);
                drop(hold);
                drop(second);
            }
        });
        assert_eq!(allocations, 0, "nothing allocated");
        assert_eq!(released, 1);
        assert_eq!(board.activity_total(0), 0);
        Ok(())
    }

    /// A place is named by its module and its holder, once: a second taking under the same names
    /// is refused by its code; another module may use the name; once the key drops, the name is
    /// free again.
    #[test]
    fn a_holder_is_registered_once_per_module() -> Result<(), FrameError> {
        let board = board(4);
        let camera = board.output_activity(OutputId(0), 0, ModuleName("frame_test.camera"))?;
        let other = board.output_activity(OutputId(0), 0, ModuleName("frame_test.other"))?;
        let key = camera.register("view")?;
        let Err(error) = camera.register("view") else {
            panic!("the same holder of the same module is refused");
        };
        assert_eq!(error.code, codes::ACTIVITY_HOLDER_TAKEN);
        let beside = other.register("view")?;
        drop(key);
        let again = camera.register("view")?;
        drop((again, beside));
        Ok(())
    }

    /// The race of a release with a place taken again: module A gives its place back while the
    /// host releases A, and module B takes the one place again meanwhile. The release never
    /// frees B's taking, even while B writes its names over A's.
    #[test]
    fn a_release_never_frees_a_place_taken_again() -> Result<(), FrameError> {
        let board = board(1);
        let first = board.output_activity(OutputId(0), 0, ModuleName("frame_test.first"))?;
        let second = board.output_activity(OutputId(0), 0, ModuleName("frame_test.second"))?;
        let releaser = board.activity_releaser();
        let done = AtomicBool::new(false);
        std::thread::scope(|scope| -> Result<(), FrameError> {
            // Raised as it falls, a failure included: the releaser ends before the scope waits.
            let releasing = Lift::releasing(&done);
            scope.spawn(|| {
                while !done.load(Ordering::Acquire) {
                    let _ = releaser.release(ModuleName("frame_test.first"));
                }
            });
            for _ in 0..20_000 {
                // Given back by its key, or by the release, whichever comes first.
                if let Ok(key) = first.register("first") {
                    drop(key);
                }
                let key = second.register("second")?;
                let hold = key.hold();
                assert!(hold.holds(), "the place of the second module stays its own");
                drop(hold);
                drop(key);
            }
            drop(releasing);
            Ok(())
        })?;
        assert!(board.board.held_by_module().is_empty());
        assert_eq!(board.activity_total(0), 0);
        Ok(())
    }

    /// Where another thread may act in the middle of a call of the board: what a test plays there.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(in crate::conductor) enum Point {
        /// A desk seen open, the request not in its queue yet.
        DeskOpen,
        /// A request in the queue of its desk, the desk not seen open again yet.
        Deposited,
        /// A stage seen on the board, no place of it taken yet.
        StageSeen,
        /// A place of a stage taken, the stage not seen again yet.
        PlaceTaken,
        /// A place seen taken, its names not read yet.
        PlaceRead,
        /// The place of a holder found, its holds not cleared yet.
        PlaceFound,
        /// A place refused at the bound, not counted yet.
        Refused,
    }

    /// What a test plays once at a point.
    type Meanwhile = Option<(Point, Box<dyn FnOnce()>)>;

    thread_local! {
        /// What the test of this thread plays at its point, once.
        static MEANWHILE: core::cell::RefCell<Meanwhile> = const { core::cell::RefCell::new(None) };
    }

    /// Plays what the test asked at `point`, once.
    pub(super) fn meanwhile(point: Point) {
        let due = MEANWHILE.with_borrow_mut(|play| play.take_if(|(at, _)| *at == point));
        if let Some((_, play)) = due {
            play();
        }
    }

    /// Asks `play` to be played the next time this thread reaches `point`.
    pub(in crate::conductor) fn play_at(point: Point, play: impl FnOnce() + 'static) {
        MEANWHILE.set(Some((point, Box::new(play))));
    }

    /// Whether what the test asked was played.
    pub(in crate::conductor) fn played() -> bool {
        MEANWHILE.with_borrow(Option::is_none)
    }

    /// The one row of the list of `board` and its one place taken.
    fn the_place(board: &OutputBoard) -> PlaceView {
        let mut rows = board.list(None);
        assert_eq!(rows.len(), 1);
        let Some(place) = rows.pop().and_then(|mut row| row.places.pop()) else {
            panic!("one place taken");
        };
        place
    }

    /// A place given back and taken again by another module while the list reads it: the row says
    /// one taking whole, never the holds of one under the names of the other.
    #[test]
    fn a_place_taken_again_under_the_list_is_read_whole() -> Result<(), FrameError> {
        let board = board(1);
        let first = board.output_activity(OutputId(0), 0, ModuleName("frame_test.before"))?;
        let second = board.output_activity(OutputId(0), 0, ModuleName("frame_test.after"))?;
        let key = first.register("before")?;
        let hold = key.hold();
        let kept = std::rc::Rc::new(core::cell::RefCell::new(None));
        let keep = std::rc::Rc::clone(&kept);
        play_at(Point::PlaceRead, move || {
            drop((hold, key));
            keep.replace(second.register("after").ok());
        });
        let place = the_place(&board);
        assert!(played() && kept.borrow().is_some());
        assert_eq!(
            (place.module, place.holder, place.holds),
            ("frame_test.after", "after", 0)
        );
        Ok(())
    }

    /// A stage that leaves while the list reads its places: nothing is said of it.
    #[test]
    fn a_stage_gone_under_the_list_is_not_listed() -> Result<(), FrameError> {
        let board = Arc::new(board(1));
        let activity = board.output_activity(OutputId(0), 0, ModuleName("frame_test.left"))?;
        let key = activity.register("left")?;
        let gone = Arc::clone(&board);
        play_at(Point::PlaceRead, move || {
            let _ = gone.give_place_back(0);
        });
        assert!(board.list(None).is_empty());
        assert!(played());
        drop(key);
        Ok(())
    }

    /// A holder whose place is given back and taken again while a clear looks for it: the clear
    /// clears its new place; it is unknown only when it holds none.
    #[test]
    fn a_clear_finds_a_holder_that_took_its_place_again() -> Result<(), FrameError> {
        const MODULE: &str = "frame_test.again";
        let board = board(2);
        let activity = board.output_activity(OutputId(0), 0, ModuleName(MODULE))?;
        let key = activity.register("view")?;
        let kept = std::rc::Rc::new(core::cell::RefCell::new(None));
        let keep = std::rc::Rc::clone(&kept);
        let again = activity.clone();
        play_at(Point::PlaceFound, move || {
            drop(key);
            let key = again.register("view").ok();
            let hold = key.as_ref().map(ActivityKey::hold);
            keep.replace(key.zip(hold));
        });
        assert_eq!(board.reset(OutputId(0), MODULE, "view")?, 1);
        assert!(played());
        assert_eq!(board.list(None)[0].resets, 1);
        let last = kept.take();
        play_at(Point::PlaceFound, move || drop(last));
        let Err(error) = board.reset(OutputId(0), MODULE, "view") else {
            panic!("no place has this holder any more");
        };
        assert!(played());
        assert_eq!(error.code, codes::UNKNOWN_ACTIVITY_HOLDER);
        Ok(())
    }

    /// A stage that leaves while a clear looks for a holder, its places not given back yet: the
    /// clear finds none, and counts none to the stage that takes the place next.
    #[test]
    fn a_clear_under_a_stage_that_leaves_is_not_counted_to_the_next() -> Result<(), FrameError> {
        const MODULE: &str = "frame_test.leaving";
        let board = Arc::new(board(1));
        let activity = board.output_activity(OutputId(0), 0, ModuleName(MODULE))?;
        let key = activity.register("view")?;
        let leaving = Arc::clone(&board);
        // What `Board::give_place_back` writes first, before it gives the places back.
        play_at(Point::PlaceRead, move || {
            if let Some(stage) = leaving.board.stage(0) {
                stage.life.store(1, Ordering::SeqCst);
                stage.resets.restart(1);
            }
        });
        let cleared = board.reset(OutputId(0), MODULE, "view");
        assert!(played());
        assert_eq!(
            cleared.map_err(|error| error.code),
            Err(codes::UNKNOWN_ACTIVITY_HOLDER)
        );
        assert_eq!(
            board.board.stage(0).map(|stage| stage.resets.read()),
            Some(0)
        );
        drop(key);
        Ok(())
    }

    /// A stage that leaves while a module takes a place of it, before the place is taken and after:
    /// the module gets no key, and the place is free for the stage that takes its place.
    #[test]
    fn a_stage_gone_under_a_taking_keeps_no_place() -> Result<(), FrameError> {
        for point in [Point::StageSeen, Point::PlaceTaken] {
            let board = Arc::new(board(1));
            let activity = board.output_activity(OutputId(0), 0, ModuleName("frame_test.late"))?;
            let leaving = Arc::clone(&board);
            play_at(point, move || {
                let _ = leaving.give_place_back(0);
            });
            let taken = activity.register("late");
            assert!(played());
            assert_eq!(
                taken.err().map(|error| error.code),
                Some(codes::UNKNOWN_OUTPUT),
                "{point:?}"
            );
            assert_eq!(board.take_place(None, Some(0)), Some((0, 1)));
            let fresh = board.output_activity(OutputId(0), 1, ModuleName("frame_test.next"))?;
            assert!(fresh.register("next").is_ok(), "{point:?}: its place free");
        }
        Ok(())
    }

    /// A stage that leaves as a module is refused a place, its place taken again by another stage
    /// before the refusal is counted: the new stage counts none.
    #[test]
    fn a_refusal_of_a_stage_gone_is_not_counted_to_the_next() -> Result<(), FrameError> {
        let board = Arc::new(board(1));
        let activity = board.output_activity(OutputId(0), 0, ModuleName("frame_test.late"))?;
        let key = activity.register("kept")?;
        assert!(activity.register("refused").is_err());
        assert_eq!(board.list(None)[0].refused, 1, "counted to its own stage");
        let moved = Arc::clone(&board);
        play_at(Point::Refused, move || {
            let _ = moved.give_place_back(0);
            let _ = moved.take_place(None, Some(0));
        });
        assert!(activity.register("late").is_err());
        assert!(played());
        assert_eq!(board.list(None)[0].refused, 0);
        drop(key);
        Ok(())
    }
}

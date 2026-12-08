//! The board of the outputs and the activity of an output stage (`docs/design/frame.md`
//! amendment 22 points 2 and 3, amendment 24 points 3 and 4): what changes the image of a stage
//! continuously says so, so that a stage that draws only on news draws while it moves and sleeps
//! once it stops.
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

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use t3dd_alloc::CacheAligned;
use t3dd_base::{EngineError, HasErrorCode, ModuleName, MonotonicClock, Nanos, message};
use t3dd_collections::NameId;
use t3dd_command::{InvocationId, Registry};

use super::codes;
use super::output::OutputId;
use super::request::{ImageRequestHandle, ImageRequests};
use super::waiter::WakeHandle;
use crate::settings::OutputBoardSettings;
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

/// The word of a place given back: free, its next epoch, its next generation, no hold.
#[inline]
const fn freed(word: u64) -> u64 {
    word_of(false, epoch_of(word) + 1, generation_of(word) + 1, 0)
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
}

impl ReleaseCause {
    /// Fixed (format): the causes in the order of their words in the event: 0 `key_dropped`, 1
    /// `module_stopped`, 2 `command`.
    const ALL: [Self; 3] = [Self::KeyDropped, Self::ModuleStopped, Self::Command];

    /// The word of the cause in the event: its rank in `ALL`.
    fn word(self) -> u64 {
        Self::ALL
            .iter()
            .position(|&cause| cause == self)
            .and_then(|rank| u64::try_from(rank).ok())
            .unwrap_or(u64::MAX)
    }
}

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
}

/// The places of activity of one stage, and their total.
#[derive(Debug)]
struct StageActivity {
    /// The holds of every place of the stage, alone on its line: read at each image of the stage.
    total: CacheAligned<AtomicU64>,
    places: Box<[Place]>,
    /// The places refused at the bound.
    refused: AtomicU64,
    /// The clears of a place (`frame.output.activity.clear`), each counted once whatever the
    /// holds it cleared.
    resets: AtomicU64,
}

impl StageActivity {
    fn new(places: u32) -> Self {
        Self {
            total: CacheAligned(AtomicU64::new(0)),
            places: (0..places).map(|_| Place::new()).collect(),
            refused: AtomicU64::new(0),
            resets: AtomicU64::new(0),
        }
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
}

impl core::fmt::Debug for Board {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Board")
            .field("stages", &self.stages.load(Ordering::Relaxed))
            .field("holders_max", &self.holders_max)
            .field("events", &self.events.get().is_some())
            .finish_non_exhaustive()
    }
}

/// The name of `text`, interned: the one way the board keeps a name.
fn interned(text: &str) -> Result<NameId, FrameError> {
    t3dd_collections::intern(text).map_err(|error| {
        EngineError::new(
            error.code(),
            message!("the name of an activity of output could not be kept: {code}", code = error.code();
                     hint = "read the names"; hint_command = "name.status"),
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
    fn give_back(&self, stage: u16, at: usize, epoch: u64, cause: ReleaseCause) -> Option<u64> {
        let activity = self.stage(usize::from(stage))?;
        let place = activity.places.get(at)?;
        // Its names read while it is still this taking's: once free, another may take it and
        // write its own.
        let (holder, module) = (
            place.holder.load(Ordering::Acquire),
            place.module.load(Ordering::Acquire),
        );
        let mut word = place.word.load(Ordering::Acquire);
        loop {
            if word & TAKEN == 0 || word & WRITING != 0 || epoch_of(word) != epoch {
                return None;
            }
            match place.word.compare_exchange_weak(
                word,
                freed(word),
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(seen) => word = seen,
            }
        }
        let holds = count_of(word);
        self.lower_total(stage, activity, holds);
        if let Some(count) = self
            .module_rank(module, false)
            .and_then(|rank| self.module(rank))
        {
            count.places.fetch_sub(1, Ordering::AcqRel);
        }
        self.released(stage, (holder, module), holds, cause);
        Some(holds)
    }

    /// Emits `frame.output_activity_released` for a place of the stage `stage` whose holder and
    /// module are `names` (interned, plus one), once the host gave the registry: `{output, holder,
    /// module, holds, cause}`, the names by their number of name.
    fn released(&self, stage: u16, names: (u32, u32), holds: u64, cause: ReleaseCause) {
        let Some(registry) = self.events.get() else {
            return;
        };
        let Some(topic) = registry.topic(crate::commands::OUTPUT_ACTIVITY_RELEASED.name) else {
            return;
        };
        let (holder, module) = (names.0.saturating_sub(1), names.1.saturating_sub(1));
        registry.emit(
            topic,
            t3dd_command::MAIN_TRACK,
            t3dd_base::TickIndex(0),
            InvocationId::NONE,
            [
                u64::from(stage),
                u64::from(holder),
                u64::from(module),
                holds,
                cause.word(),
                0,
            ],
        );
    }
}

/// The board of the outputs (`frame.md` amendment 24 point 4): the table of the image requests,
/// the places of activity of each stage and the count of the places of each module. Shared
/// infrastructure, made off the frame before the conductor, on the thread that will lead it;
/// clone it for each module that asks images or holds an activity.
#[derive(Clone, Debug)]
pub struct OutputBoard {
    board: Arc<Board>,
}

impl OutputBoard {
    /// The board of a conductor woken by `wake` (the handle of the thread that will lead it), with
    /// room for the counts of `modules` modules (more are counted in segments made when they
    /// come), its stages taking `settings.activity_holders_max` places when their scope says no
    /// other, and its times read on `clock`.
    pub fn new(
        wake: WakeHandle,
        clock: MonotonicClock,
        modules: usize,
        settings: &OutputBoardSettings,
    ) -> Self {
        let board = Board {
            requests: Arc::new(ImageRequests::new(wake)),
            stages: AtomicUsize::new(0),
            tables: core::array::from_fn(|_| OnceLock::new()),
            modules: core::array::from_fn(|_| OnceLock::new()),
            first_modules: modules.max(1),
            holders_max: settings.activity_holders_max,
            clock,
            events: OnceLock::new(),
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

    /// The activity of `module` on `stage`, from which the module takes its places.
    ///
    /// # Errors
    ///
    /// `frame.unknown_output` when no stage `stage` was added yet; a name of module that cannot
    /// be kept (`name.*`).
    pub fn output_activity(
        &self,
        stage: OutputId,
        module: ModuleName,
    ) -> Result<OutputActivity, FrameError> {
        if self.board.stage(usize::from(stage.to_raw())).is_none() {
            return Err(super::errors::unknown_output(stage.to_raw()));
        }
        let name = interned(module.0)?.raw().saturating_add(1);
        if self.board.module_rank(name, true).is_none() {
            return Err(modules_full(stage));
        }
        Ok(OutputActivity {
            board: Arc::clone(&self.board),
            stage: stage.to_raw(),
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

    /// Reserves the place `place` of a stage, the next one added: its flag of requests and its
    /// table of `holders` places of activity (the bound of its scope, or the board's), off the
    /// frame. Only the conductor adds.
    pub(crate) fn reserve_stage(&self, place: usize, holders: Option<u32>) {
        // The flag of its requests first: an activity of the stage, which a module may take as
        // soon as its table is published, always reaches it.
        self.board.requests.reserve(place);
        let (segment, at) = t3dd_collections::doubling_segment(place, 1);
        if let Some(cell) = self.board.tables.get(segment) {
            let length = 1_usize << segment;
            let table = cell.get_or_init(|| (0..length).map(|_| OnceLock::new()).collect());
            if let Some(stage) = table.get(at) {
                stage.get_or_init(|| StageActivity::new(holders.unwrap_or(self.board.holders_max)));
            }
        }
        self.board
            .stages
            .store(place.saturating_add(1), Ordering::Release);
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
            let places = activity
                .places
                .iter()
                .filter_map(|held| {
                    let word = held.word.load(Ordering::Acquire);
                    (word & TAKEN != 0 && word & WRITING == 0).then(|| PlaceView {
                        holder: text_of(held.holder.load(Ordering::Acquire)),
                        module: text_of(held.module.load(Ordering::Acquire)),
                        holds: count_of(word),
                        since_ns: now
                            .saturating_since(Nanos(held.since.load(Ordering::Acquire)))
                            .0,
                        generation: generation_of(word),
                    })
                })
                .collect();
            views.push(StageActivityView {
                output: u16::try_from(place).unwrap_or(u16::MAX),
                total: activity.total.load(Ordering::Acquire),
                bound: u32::try_from(activity.places.len()).unwrap_or(u32::MAX),
                refused: activity.refused.load(Ordering::Acquire),
                resets: activity.resets.load(Ordering::Acquire),
                places,
            });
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
        let (_, place, _) = self.place_of(output, module, holder)?;
        Ok(count_of(place.word.load(Ordering::Acquire)))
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
        let (activity, place, epoch) = self.place_of(output, module, holder)?;
        let names = (
            place.holder.load(Ordering::Acquire),
            place.module.load(Ordering::Acquire),
        );
        let mut word = place.word.load(Ordering::Acquire);
        loop {
            // Given back, or taken again by another, since it was found: not the place named.
            if word & TAKEN == 0 || word & WRITING != 0 || epoch_of(word) != epoch {
                return Err(unknown_holder(output));
            }
            let cleared = word_of(true, epoch_of(word), generation_of(word) + 1, 0);
            match place.word.compare_exchange_weak(
                word,
                cleared,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(seen) => word = seen,
            }
        }
        let holds = count_of(word);
        self.board.lower_total(stage, activity, holds);
        activity.resets.fetch_add(1, Ordering::Relaxed);
        self.board
            .released(stage, names, holds, ReleaseCause::Command);
        Ok(holds)
    }

    /// The stage `output`, its taken place whose holder is `holder` of `module`, and the epoch of
    /// that taking: a reset acts only on that taking.
    fn place_of(
        &self,
        output: OutputId,
        module: &str,
        holder: &str,
    ) -> Result<(&StageActivity, &Place, u64), FrameError> {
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
        activity
            .places
            .iter()
            .find_map(|place| {
                let word = place.word.load(Ordering::Acquire);
                if word & TAKEN == 0 || word & WRITING != 0 {
                    return None;
                }
                let named = place.holder.load(Ordering::Acquire) == holder
                    && place.module.load(Ordering::Acquire) == module;
                // The names read belong to the taking of `word` only if it still stands, as in
                // `register`.
                let after = place.word.load(Ordering::Acquire);
                let stands =
                    after & (TAKEN | WRITING) == TAKEN && epoch_of(after) == epoch_of(word);
                (named && stands).then_some((activity, place, epoch_of(word)))
            })
            .ok_or_else(|| unknown_holder(output))
    }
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
                 hint = "read the holders, or raise frame.output.activity_holders_max"; hint_command = "frame.output.activity.list"),
    )
}

/// The table of the modules is full: no count is left for one more module.
fn modules_full(stage: OutputId) -> FrameError {
    EngineError::new(
        codes::ACTIVITY_MODULES_FULL,
        message!("the board of the outputs counts no more module: the activity of the output stage {output} is refused",
                 output = stage.to_raw();
                 hint = "read the holders"; hint_command = "frame.output.activity.list"),
    )
}

/// The module already holds a place of `stage` under the holder named.
fn holder_taken(stage: OutputId) -> FrameError {
    EngineError::new(
        codes::ACTIVITY_HOLDER_TAKEN,
        message!("this module already holds a place of activity of the output stage {output} under this holder",
                 output = stage.to_raw();
                 hint = "keep the key of the place, or name another holder"; hint_command = "frame.output.activity.list"),
    )
}

/// No taken place of `output` has the holder named.
fn unknown_holder(output: OutputId) -> FrameError {
    EngineError::new(
        codes::UNKNOWN_ACTIVITY_HOLDER,
        message!("no place of activity of the output stage {output} has this holder of this module", output = output.to_raw();
                 hint = "read the holders"; hint_command = "frame.output.activity.list"),
    )
}

/// The activity of one module on one stage (`frame.md` amendment 22 point 3): what changes the
/// image of the stage continuously takes a place of it, then holds it while its output moves.
/// `Send + Sync`; clone it for each thread that takes a place.
#[derive(Clone, Debug)]
pub struct OutputActivity {
    board: Arc<Board>,
    stage: u16,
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
    /// its holder, once.
    pub fn register(&self, holder: &'static str) -> Result<ActivityKey, FrameError> {
        let stage = OutputId(self.stage);
        let activity = self
            .board
            .stage(usize::from(self.stage))
            .ok_or_else(|| super::errors::unknown_output(self.stage))?;
        let holder_name = interned(holder)?.raw().saturating_add(1);
        let named_already = activity.places.iter().any(|place| {
            let word = place.word.load(Ordering::Acquire);
            if word & TAKEN == 0 || word & WRITING != 0 {
                return false;
            }
            let named = place.module.load(Ordering::Acquire) == self.module
                && place.holder.load(Ordering::Acquire) == holder_name;
            // The names read belong to the taking of `word` only if it still stands: taken, out
            // of writing, the same epoch (its holds may have moved meanwhile).
            let after = place.word.load(Ordering::Acquire);
            named && after & (TAKEN | WRITING) == TAKEN && epoch_of(after) == epoch_of(word)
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
                        place.word.fetch_and(!WRITING, Ordering::Release);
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
        activity.refused.fetch_add(1, Ordering::Relaxed);
        let said = self
            .board
            .module_rank(self.module, false)
            .and_then(|rank| self.board.module(rank))
            .is_none_or(|count| count.refusal_said.swap(true, Ordering::AcqRel));
        if !said {
            t3dd_journal::journal!(
                warn,
                "frame",
                "frame.activity_holders_full: every place of activity of the output stage {} is taken ({}); the module {} draws by its requests",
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
        let _ = self
            .board
            .give_back(self.stage, self.place, self.epoch, ReleaseCause::KeyDropped);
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
/// (`frame.md` amendment 24 point 3): the host of the modules holds it.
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
    /// (`frame.md` amendment 36 point 12): no place of it is then in writing.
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
                if word & TAKEN == 0
                    || word & WRITING != 0
                    || place.module.load(Ordering::Acquire) != name
                {
                    continue;
                }
                if self
                    .board
                    .give_back(raw, at, epoch_of(word), ReleaseCause::ModuleStopped)
                    .is_some()
                {
                    released = released.saturating_add(1);
                }
            }
        }
        released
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
mod tests {
    use super::*;

    fn board(holders: u32) -> OutputBoard {
        let board = OutputBoard::new(
            WakeHandle::of_current_thread(),
            MonotonicClock::start(),
            2,
            &OutputBoardSettings {
                activity_holders_max: holders,
            },
        );
        board.reserve_stage(0, None);
        board
    }

    #[test]
    fn the_board_crosses_threads() {
        fn shared<T: Send + Sync>() {}
        shared::<OutputBoard>();
        shared::<OutputActivity>();
        shared::<ActivityKey>();
        shared::<ActivityHold>();
        shared::<ActivityReleaser>();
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
        let activity = board.output_activity(OutputId(0), ModuleName("frame_test.camera"))?;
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
        let activity = board.output_activity(OutputId(0), module)?;
        let releaser = board.activity_releaser();
        let first = activity.register("first")?;
        let second = activity.register("second")?;
        let hold = second.hold();
        let mut out = Some((first, second, hold));
        let mut released = 0;
        let allocations = allocation_counter::measure(|| {
            if let Some((first, second, hold)) = out.take() {
                // Its key given back: `give_back`.
                drop(first);
                // The rest of the module, its hold out with it: `release`.
                released = releaser.release(module);
                drop(hold);
                drop(second);
            }
        });
        assert_eq!(allocations.count_total, 0, "nothing allocated");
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
        let camera = board.output_activity(OutputId(0), ModuleName("frame_test.camera"))?;
        let other = board.output_activity(OutputId(0), ModuleName("frame_test.other"))?;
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
        let first = board.output_activity(OutputId(0), ModuleName("frame_test.first"))?;
        let second = board.output_activity(OutputId(0), ModuleName("frame_test.second"))?;
        let releaser = board.activity_releaser();
        let done = AtomicBool::new(false);
        std::thread::scope(|scope| -> Result<(), FrameError> {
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
            done.store(true, Ordering::Release);
            Ok(())
        })?;
        assert!(board.board.held_by_module().is_empty());
        assert_eq!(board.activity_total(0), 0);
        Ok(())
    }
}

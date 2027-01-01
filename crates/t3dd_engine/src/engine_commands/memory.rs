//! What `memory.arena.list`, `memory.pool.list`, `memory.trim` and `memory.pressure.simulate`
//! read and ask
//! (`docs/specs/P1-coeur-du-moteur/189-socle-commandes-de-memoire/001-socle-commandes-de-memoire.md`).
//!
//! A trim is a request, never a wait: the job of the command, or a rise of the pressure, puts a
//! ticket in [`TrimAsks`]; the lots of service of the main track serve the tickets one by one;
//! the job, parked meanwhile, is woken when its ticket is answered. A host without a track has
//! no world and no module: its tickets are answered at once.

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};

use t3dd_alloc::settings::arena_policy_in_force;
use t3dd_alloc::{
    AllocatorRelease, FOOTPRINT_UNAVAILABLE, MemoryPressure, MemorySettingsValues, NudgeReport,
    TrimReport, TrimScope, memory_returns_to_system, pressure, pressure_trim_in_force,
    resident_bytes,
};
use t3dd_base::sync::{CondvarThroughPoison, MutexThroughPoison};
use t3dd_base::{MonotonicClock, Nanos, TickIndex, TrackId};
use t3dd_collections::BoundedQueue;
use t3dd_command::{CommandError, InvocationId, JobId, Plan, Registry, codes};
use t3dd_module::ModuleDemand;
use t3dd_module::commands::board_of;
use t3dd_reflect::Reflect;
use t3dd_tasks::{Band, Scheduler, SchedulerHandle, TaskTraits};

use super::forms::DOMAIN_TEXT_MAX_BYTES;
use super::state;

/// Fixed (structure): the trims that wait at once; one more is refused, never waited for. A trim
/// takes one lot, so a queue this long only fills when a caller asks without waiting. Not a setting: more
/// places would trim nothing more, each trim giving back what the memory holds then.
const TRIMS_WAITING: NonZeroUsize = match NonZeroUsize::new(64) {
    Some(places) => places,
    None => NonZeroUsize::MIN,
};

/// Fixed (text): the level that is no level, as `memory.pressure.simulate` takes and gives it.
const NONE: &str = "none";

// ----- the forms --------------------------------------------------------------------------

/// The arena of one worker.
#[t3dd_command::command_result]
#[reflect(name = "memory.arena_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryArenaEntry {
    /// The place of the worker among the participants of the scheduler.
    pub worker: u64,
    /// The bytes the arena keeps.
    pub capacity_bytes: u64,
    /// The most bytes one stage asked of it.
    pub high_water_bytes: u64,
    /// How many times it was emptied, at the end of a stage.
    pub resets: u64,
}

/// The result of `memory.arena.list`.
#[t3dd_command::command_result]
#[reflect(name = "memory.arena_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryArenaList {
    /// The arenas, in the order of the places of their workers.
    pub arenas: Vec<MemoryArenaEntry>,
}

/// The arguments of `memory.pool.list`.
#[t3dd_command::command_args]
#[reflect(name = "memory.pool_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryPoolListArgs {
    /// Only the pools of this tag of the memory.
    #[reflect(length(0..=DOMAIN_TEXT_MAX_BYTES))]
    pub tag: Option<String>,
}

/// One pool.
#[t3dd_command::command_result]
#[reflect(name = "memory.pool_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryPoolEntry {
    /// The tag of the memory it counts on.
    #[reflect(trusted)]
    pub tag: String,
    /// How it lays its values out.
    #[reflect(trusted)]
    pub layout: String,
    /// What it does when it is full.
    #[reflect(trusted)]
    pub overflow: String,
    /// The slots it keeps.
    pub capacity_slots: u64,
    /// The bytes of a slot.
    pub slot_bytes: u64,
    /// Its values, when its owner last published its counts.
    pub live: u64,
    /// The blocks it holds.
    pub blocks_held: u32,
    /// The blocks it gave back and may take again.
    pub blocks_given_back: u32,
    /// The most blocks it may hold.
    pub max_blocks: u32,
    /// How many times it grew.
    pub growths: u64,
    /// The slots whose generations are used up.
    pub retired_slots: u64,
}

/// The result of `memory.pool.list`.
#[t3dd_command::command_result]
#[reflect(name = "memory.pool_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryPoolList {
    /// The pools alive, in the order of the directory.
    pub pools: Vec<MemoryPoolEntry>,
}

/// What `memory.trim` gives back.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "memory.trim_scope")]
pub enum MemoryTrimScope {
    /// The arenas of the workers.
    Arenas,
    /// The pools and the chunks of the stores.
    Pools,
    /// The buffers kept for reuse, the free slots of the frames among them.
    Buffers,
    /// All three.
    #[default]
    All,
    /// All three, then what the global allocator keeps.
    Allocator,
}

impl MemoryTrimScope {
    /// The scope of `t3dd_alloc`.
    const fn scope(self) -> TrimScope {
        match self {
            Self::Arenas => TrimScope::Arenas,
            Self::Pools => TrimScope::Pools,
            Self::Buffers => TrimScope::Buffers,
            Self::All => TrimScope::All,
            Self::Allocator => TrimScope::Allocator,
        }
    }
}

/// The arguments of `memory.trim`.
#[t3dd_command::command_args]
#[reflect(name = "memory.trim_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryTrimArgs {
    /// What to give back; `all` when absent.
    pub scope: Option<MemoryTrimScope>,
}

/// What one owner gave back.
#[t3dd_command::command_result]
#[reflect(name = "memory.trim_owner", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryTrimOwner {
    /// The owner.
    #[reflect(trusted)]
    pub owner: String,
    /// The bytes.
    pub bytes: u64,
}

/// What became of one part of the scope asked.
#[t3dd_command::command_result]
#[reflect(name = "memory.trim_part", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryTrimPart {
    /// `arenas`, `pools`, `buffers` or `allocator`.
    #[reflect(trusted)]
    pub part: String,
    /// `done`; `asked`, each worker trims its arena at its next stage or rest, and
    /// `memory.arena.list` shows it; `without_object`, this host has no world; `refused`, the
    /// machine did not give the block of the allocator; `not_run`, the stop came first or the
    /// task was refused.
    #[reflect(trusted)]
    pub state: String,
}

/// The result of `memory.trim`.
#[t3dd_command::command_result]
#[reflect(name = "memory.trim_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryTrimResult {
    /// The scope asked.
    #[reflect(trusted)]
    pub scope: String,
    /// The bytes given back, owner by owner, once each.
    pub owners: Vec<MemoryTrimOwner>,
    /// Their sum. The arenas are not in it: their workers trim them later.
    pub total_bytes: u64,
    /// Each part of the scope.
    pub parts: Vec<MemoryTrimPart>,
    /// The memory the system says the process holds, before; absent when it does not read.
    pub resident_before_bytes: Option<u64>,
    /// The same, after.
    pub resident_after_bytes: Option<u64>,
    /// Why the memory of the process does not read, when it does not.
    #[reflect(trusted)]
    pub footprint_unavailable: String,
}

/// A level `memory.pressure.simulate` takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "memory.pressure_choice")]
pub enum MemoryPressureChoice {
    /// The level read of the system again.
    #[default]
    None,
    /// `normal`.
    Normal,
    /// `warning`.
    Warning,
    /// `critical`.
    Critical,
}

impl MemoryPressureChoice {
    /// The level to simulate; none to give the reading back.
    pub(super) const fn level(self) -> Option<MemoryPressure> {
        match self {
            Self::None => None,
            Self::Normal => Some(MemoryPressure::Normal),
            Self::Warning => Some(MemoryPressure::Warning),
            Self::Critical => Some(MemoryPressure::Critical),
        }
    }

    /// The choice that simulates `level` again, or gives the reading back when none was.
    pub(super) const fn of(level: Option<MemoryPressure>) -> Self {
        match level {
            None => Self::None,
            Some(MemoryPressure::Normal) => Self::Normal,
            Some(MemoryPressure::Warning) => Self::Warning,
            Some(MemoryPressure::Critical) => Self::Critical,
        }
    }
}

/// The arguments of `memory.pressure.simulate`.
#[t3dd_command::command_args]
#[reflect(name = "memory.pressure_simulate_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryPressureSimulateArgs {
    /// The level, or `none` to give the reading back; required.
    pub level: Option<MemoryPressureChoice>,
}

/// The result of `memory.pressure.simulate`.
#[t3dd_command::command_result]
#[reflect(name = "memory.pressure_simulate_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryPressureSimulateResult {
    /// The level in force now.
    #[reflect(trusted)]
    pub level: String,
    /// The level simulated before, or `none`: what a second call takes to come back.
    #[reflect(trusted)]
    pub previous: String,
}

/// The name of the level simulated, or `none`.
pub(super) fn simulated_name(level: Option<MemoryPressure>) -> String {
    level.map_or(NONE, MemoryPressure::as_str).to_owned()
}

// ----- the lists --------------------------------------------------------------------------

/// The scheduler of the host.
fn scheduler_of(registry: &Registry) -> Result<Arc<Scheduler>, CommandError> {
    state::<SchedulerHandle>(registry, "scheduler")?.scheduler()
}

/// `memory.arena.list`.
pub(super) fn arena_list(registry: &Registry) -> Result<MemoryArenaList, CommandError> {
    Ok(MemoryArenaList {
        arenas: scheduler_of(registry)?
            .arena_list()
            .map(|counts| MemoryArenaEntry {
                worker: u64::try_from(counts.participant.0).unwrap_or(u64::MAX),
                capacity_bytes: counts.capacity_bytes,
                high_water_bytes: counts.high_water_bytes,
                resets: counts.resets,
            })
            .collect(),
    })
}

/// `memory.pool.list`.
pub(super) fn pool_list(tag: Option<&str>) -> MemoryPoolList {
    MemoryPoolList {
        pools: t3dd_alloc::pools()
            .map(|stats| (stats.account.stats().name, stats))
            .filter(|(name, _)| tag.is_none_or(|tag| *name == tag))
            .map(|(name, stats)| MemoryPoolEntry {
                tag: name.to_owned(),
                layout: stats.layout.as_str().to_owned(),
                overflow: stats.overflow.as_str().to_owned(),
                capacity_slots: stats.capacity_slots,
                slot_bytes: u64::try_from(stats.slot_bytes).unwrap_or(u64::MAX),
                live: stats.live,
                blocks_held: stats.blocks_held,
                blocks_given_back: stats.blocks_given_back,
                max_blocks: stats.max_blocks,
                growths: stats.growths,
                retired_slots: stats.retired_slots,
            })
            .collect(),
    }
}

// ----- the trims asked --------------------------------------------------------------------

/// How a trim ended.
#[derive(Debug)]
pub(crate) enum TrimOutcome {
    /// Served: what each owner gave back, and whether the host has a world and modules.
    Done {
        /// What each owner gave back.
        report: TrimReport,
        /// Whether the host has a world and modules to trim.
        world: bool,
    },
    /// The lots that carried it came back without trimming.
    Lost,
}

/// What became of the nudge of the global allocator after a trim.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Nudge {
    /// The settings ask none after this scope.
    NotAsked,
    /// The stop came first, or the task was refused.
    NotRun,
    /// It ran.
    Ran(NudgeReport),
}

/// A trim that waits for an answer.
#[derive(Debug)]
pub(crate) struct TrimTicket {
    scope: TrimScope,
    /// The job to wake; none for a trim set off by the pressure.
    job: Option<JobId>,
    outcome: OnceLock<TrimOutcome>,
    nudge: OnceLock<Nudge>,
}

impl TrimTicket {
    /// What to give back.
    pub(crate) fn scope(&self) -> TrimScope {
        self.scope
    }
}

/// The trims asked of a host, published with its registry. Read at the return of a lot of the
/// main track by atomics alone.
pub(crate) struct TrimAsks {
    waiting: BoundedQueue<Arc<TrimTicket>>,
    /// The values of the memory in force, copied when they change and when a trim is asked,
    /// never by a lot that trims nothing.
    values: Mutex<MemorySettingsValues>,
    /// The registry of the host, for the wakes from a task.
    registry: OnceLock<Weak<Registry>>,
    /// The level last told by `memory.pressure.changed`, by its byte.
    told: AtomicU8,
    /// The level whose trim is asked, by its byte, lowered with the pressure: a pressure that
    /// lasts trims once, one that rises again trims again. `normal` when none is owed.
    handled: AtomicU8,
    /// The level of the last trim the pressure set off, by its byte, and when it was asked on
    /// `clock`; `normal` when none was. A pressure that comes and goes trims at most once per
    /// `memory.arena.high_water_window_s`, so that the images do not make again and again what
    /// each trim gave back.
    trimmed: (AtomicU8, AtomicU64),
    clock: MonotonicClock,
    /// Whether the host stops, and who waits for it.
    stopping: (Mutex<bool>, Condvar),
}

impl TrimAsks {
    /// No trim asked, for a host that starts with the values `values`. A level a former host of
    /// the process left simulated goes: a host starts on the level read.
    pub(crate) fn of_a_new_host(values: MemorySettingsValues) -> Self {
        t3dd_alloc::simulate_pressure(None);
        Self {
            waiting: BoundedQueue::new(TRIMS_WAITING),
            values: Mutex::new(values),
            registry: OnceLock::new(),
            told: AtomicU8::new(pressure().byte()),
            handled: AtomicU8::new(MemoryPressure::Normal.byte()),
            trimmed: (
                AtomicU8::new(MemoryPressure::Normal.byte()),
                AtomicU64::new(0),
            ),
            clock: MonotonicClock::start(),
            stopping: (Mutex::new(false), Condvar::new()),
        }
    }

    /// The registry whose jobs the answers wake.
    pub(crate) fn follow_registry(&self, registry: &Arc<Registry>) {
        let _held = self.registry.get_or_init(|| Arc::downgrade(registry));
    }

    /// The values of the memory now in force.
    pub(crate) fn put_values(&self, values: MemorySettingsValues) {
        *self.values.locked() = values;
    }

    /// For the tests: the lock of the values, held.
    #[cfg(test)]
    pub(crate) fn hold_values(&self) -> std::sync::MutexGuard<'_, MemorySettingsValues> {
        self.values.locked()
    }

    /// Asks a trim of `scope`, answered to `job` when there is one.
    ///
    /// # Errors
    ///
    /// `memory.release_unavailable` for the allocator; `command.unavailable` when too many wait.
    pub(crate) fn ask(
        self: &Arc<Self>,
        registry: &Registry,
        scope: TrimScope,
        job: Option<JobId>,
    ) -> Result<Arc<TrimTicket>, CommandError> {
        let by_a_lot = scope.covers_pools() || scope.covers_buffers();
        if by_a_lot && self.waiting.is_full() {
            // Before the request: a trim refused moves no number of the arenas.
            return Err(too_many());
        }
        // Moves the request number of the arenas when the scope covers them.
        let release_on = self.values.locked().release_on;
        t3dd_alloc::request_trim(scope, release_on, memory_returns_to_system())
            .map_err(|refused| release_refused(&refused))?;
        let ticket = Arc::new(TrimTicket {
            scope,
            job,
            outcome: OnceLock::new(),
            nudge: OnceLock::new(),
        });
        let board = board_of(registry).ok();
        match board.filter(|_| by_a_lot) {
            Some(board) => {
                self.waiting
                    .push(Arc::clone(&ticket))
                    .map_err(|_| too_many())?;
                // After the push: the queue is read once this bit is lowered, never before.
                board.raise(ModuleDemand::TRIM_LEFT);
            }
            None => self.finish(
                registry,
                &ticket,
                TrimOutcome::Done {
                    report: TrimReport::new(),
                    world: board.is_some(),
                },
            ),
        }
        Ok(ticket)
    }

    /// The next trim to serve.
    pub(crate) fn next(&self) -> Option<Arc<TrimTicket>> {
        self.waiting.pop()
    }

    /// Whether a trim waits for a lot: one atomic read or two.
    pub(crate) fn waits(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Answers `ticket` with how its trim ended. Tells `memory.trimmed`, starts the
    /// nudge of the allocator the settings ask, and wakes the job once nothing is left to do.
    pub(crate) fn finish(
        self: &Arc<Self>,
        registry: &Registry,
        ticket: &Arc<TrimTicket>,
        outcome: TrimOutcome,
    ) {
        let served = matches!(outcome, TrimOutcome::Done { .. });
        if !served && ticket.job.is_none() {
            // Nobody asks again the trim of the pressure: a lot does once the window of this one
            // is over, if the pressure lasts.
            self.handled
                .store(MemoryPressure::Normal.byte(), Ordering::Relaxed);
        }
        if let TrimOutcome::Done { report, .. } = &outcome
            && let Some(topic) = registry.topic(super::set::MEMORY_TRIMMED.name)
        {
            let owners = u64::try_from(report.given_back().len()).unwrap_or(u64::MAX);
            let _told = registry.emit(
                topic,
                TrackId::MAIN,
                TickIndex(0),
                InvocationId::NONE,
                [
                    u64::from(ticket.scope.byte()),
                    report.total_bytes(),
                    owners,
                    0,
                    0,
                    0,
                ],
            );
        }
        let _first = ticket.outcome.set(outcome);
        let values = *self.values.locked();
        if !(served && values.nudge_after(ticket.scope)) {
            self.end_nudge(registry, ticket, Nudge::NotAsked);
        } else if !self.post_nudge(registry, ticket, values) {
            self.end_nudge(registry, ticket, Nudge::NotRun);
        }
    }

    /// Writes what became of the nudge, the last word of a trim, then wakes its job.
    fn end_nudge(&self, registry: &Registry, ticket: &TrimTicket, nudge: Nudge) {
        let _first = ticket.nudge.set(nudge);
        if let Some(job) = ticket.job {
            let _woken = registry.wake_job(job);
        }
    }

    /// Posts the nudge of the allocator, which waits its delay on a worker that may block; false
    /// when it is refused.
    fn post_nudge(
        self: &Arc<Self>,
        registry: &Registry,
        ticket: &Arc<TrimTicket>,
        values: MemorySettingsValues,
    ) -> bool {
        let Ok(scheduler) = scheduler_of(registry) else {
            return false;
        };
        let (asks, ticket) = (Arc::clone(self), Arc::clone(ticket));
        scheduler
            .spawn_boxed(
                Band::Service,
                TaskTraits {
                    blocking: true,
                    ..TaskTraits::default()
                },
                Box::new(move |_context| {
                    let nudge = asks.nudge(&values);
                    if let Some(registry) = asks.registry.get().and_then(Weak::upgrade) {
                        asks.end_nudge(&registry, &ticket, nudge);
                    }
                }),
            )
            .inspect_err(|refused| {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the nudge of the allocator after a trim is refused: {}",
                    refused.to_string()
                );
            })
            .is_ok()
    }

    /// Waits the delay of the nudge, or the stop of the host, then nudges the allocator.
    fn nudge(&self, values: &MemorySettingsValues) -> Nudge {
        let mut release = AllocatorRelease::new();
        if release
            .request(Nanos(0), values, memory_returns_to_system())
            .is_err()
        {
            return Nudge::NotRun;
        }
        let delay = values.release_nudge_delay();
        let (stopping, stopped) = &self.stopping;
        let wait = core::time::Duration::from_nanos(delay.0);
        let (held, _ran_out) =
            stopped.wait_timeout_while_locked(stopping.locked(), wait, |stops| !*stops);
        if *held {
            return Nudge::NotRun;
        }
        drop(held);
        release
            .poll(Nanos(delay.0), values)
            .map_or(Nudge::NotRun, Nudge::Ran)
    }

    /// The host stops: a nudge that waits ends now.
    pub(crate) fn close(&self) {
        *self.stopping.0.locked() = true;
        self.stopping.1.notify_all();
    }

    /// Follows the pressure in force, at a service point of the host: tells
    /// `memory.pressure.changed` when the level changed, and asks the trim the settings set off
    /// at a rise, once for a pressure that lasts. One that comes back, no higher, within the
    /// window of the last trim waits for its end: trimmed by the first lot after it, if it still
    /// lasts. Without a change: atomic reads alone, and one of the clock while it waits.
    pub(crate) fn follow_pressure(self: &Arc<Self>, registry: &Registry) {
        // One thread follows a host: relaxed counts of its own.
        let level = pressure();
        let before = self.told.load(Ordering::Relaxed);
        if before != level.byte() {
            self.told.store(level.byte(), Ordering::Relaxed);
            if let Some(topic) = registry.topic(super::set::MEMORY_PRESSURE_CHANGED.name) {
                let (_read, simulated) = t3dd_alloc::pressure_parts();
                let _told = registry.emit(
                    topic,
                    TrackId::MAIN,
                    TickIndex(0),
                    InvocationId::NONE,
                    [
                        u64::from(level.byte()),
                        u64::from(before),
                        u64::from(simulated.is_some()),
                        0,
                        0,
                        0,
                    ],
                );
            }
        }
        let Some(scope) = pressure_trim_in_force(level) else {
            self.handled
                .store(MemoryPressure::Normal.byte(), Ordering::Relaxed);
            return;
        };
        let handled = self.handled.load(Ordering::Relaxed);
        if handled >= level.byte() {
            if handled != level.byte() {
                self.handled.store(level.byte(), Ordering::Relaxed);
            }
            return;
        }
        let now = self.clock.now();
        let (last_level, last_at) = &self.trimmed;
        if last_level.load(Ordering::Relaxed) >= level.byte()
            && now.saturating_since(Nanos(last_at.load(Ordering::Relaxed)))
                < arena_policy_in_force().high_water_window
        {
            return;
        }
        let mut asked = self.ask(registry, scope, None);
        if let Err(refused) = &asked
            && refused.code() == t3dd_alloc::codes::RELEASE_UNAVAILABLE
        {
            // The allocator refused: the rest of the scope is still given back.
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the trim of {} set off by the memory pressure is refused ({}): trimmed as all",
                scope.as_str(),
                refused.to_string()
            );
            asked = self.ask(registry, TrimScope::All, None);
        }
        // Refused, too many trims wait: asked again at the next lot.
        if asked.is_ok() {
            last_level.store(level.byte(), Ordering::Relaxed);
            last_at.store(now.0, Ordering::Relaxed);
            self.handled.store(level.byte(), Ordering::Relaxed);
        }
    }
}

/// The template of the refusals whose text is made off the frame, whole: it names the setting to
/// change, which an encoded value would cut.
static REASON: t3dd_base::MessageTemplate =
    t3dd_base::MessageTemplate::checked("{reason}", &["reason"], None, None);

/// `memory.release_unavailable`, with its reason.
fn release_refused(refused: &t3dd_alloc::ReleaseUnavailable) -> CommandError {
    CommandError::built(
        t3dd_alloc::codes::RELEASE_UNAVAILABLE,
        &REASON,
        refused.to_string(),
        Vec::new(),
    )
}

/// The refusal of a trim past `TRIMS_WAITING`.
fn too_many() -> CommandError {
    CommandError::new(
        codes::UNAVAILABLE,
        t3dd_base::message!("too many trims wait for the service: ask again once one is answered"),
    )
}

/// The trims of the host.
fn asks_of(registry: &Registry) -> Result<&Arc<TrimAsks>, CommandError> {
    state::<Arc<TrimAsks>>(registry, "trims asked")
}

/// What the job of `memory.trim` keeps between its steps.
pub(super) struct TrimWork {
    ticket: Arc<TrimTicket>,
    resident_before: Option<u64>,
}

impl TrimWork {
    /// Asks the trim, at the first step of the job.
    pub(super) fn start(
        registry: &Registry,
        args: &MemoryTrimArgs,
        job: JobId,
    ) -> Result<Self, CommandError> {
        let resident_before = resident_bytes();
        let scope = args.scope.unwrap_or_default().scope();
        Ok(Self {
            ticket: asks_of(registry)?.ask(registry, scope, Some(job))?,
            resident_before,
        })
    }

    /// The answer, once the trim is done; none while it is not.
    ///
    /// # Errors
    ///
    /// `command.unavailable` when the lots lost the trim.
    pub(super) fn answer(&self) -> Result<Option<MemoryTrimResult>, CommandError> {
        // The nudge is the last word written: it is read first.
        let (Some(nudge), Some(outcome)) = (self.ticket.nudge.get(), self.ticket.outcome.get())
        else {
            return Ok(None);
        };
        let TrimOutcome::Done { report, world } = outcome else {
            return Err(CommandError::new(
                codes::UNAVAILABLE,
                t3dd_base::message!(
                    "the lots of service that carried the trim failed before it: ask again"
                ),
            ));
        };
        let scope = self.ticket.scope;
        let resident_after_bytes = resident_bytes();
        let of_the_world = if *world { "done" } else { "without_object" };
        let of_the_allocator = match nudge {
            Nudge::NotAsked => None,
            Nudge::NotRun => Some("not_run"),
            Nudge::Ran(NudgeReport::Done { .. }) => Some("done"),
            Nudge::Ran(NudgeReport::Refused { .. }) => Some("refused"),
        };
        let parts = [
            ("arenas", scope.covers_arenas().then_some("asked")),
            ("pools", scope.covers_pools().then_some(of_the_world)),
            ("buffers", scope.covers_buffers().then_some(of_the_world)),
            ("allocator", of_the_allocator),
        ];
        Ok(Some(MemoryTrimResult {
            scope: scope.as_str().to_owned(),
            owners: report
                .given_back()
                .iter()
                .map(|(owner, bytes)| MemoryTrimOwner {
                    owner: (*owner).to_owned(),
                    bytes: *bytes,
                })
                .collect(),
            total_bytes: report.total_bytes(),
            parts: parts
                .into_iter()
                .filter_map(|(part, state)| {
                    Some(MemoryTrimPart {
                        part: part.to_owned(),
                        state: state?.to_owned(),
                    })
                })
                .collect(),
            resident_before_bytes: self.resident_before,
            footprint_unavailable: if resident_after_bytes.is_none() {
                FOOTPRINT_UNAVAILABLE.to_owned()
            } else {
                String::new()
            },
            resident_after_bytes,
        }))
    }
}

/// The plan of `memory.trim`: nothing is removed, `Plan::bytes_removed` stays zero; what the
/// counts of the arenas let expect goes in `Plan::bytes_given_back`, with that of the pools in the
/// changes.
pub(super) fn trim_plan(registry: &Registry, args: &MemoryTrimArgs) -> Result<Plan, CommandError> {
    let scope = args.scope.unwrap_or_default().scope();
    if scope.covers_allocator() {
        let release_on = asks_of(registry)?.values.locked().release_on;
        t3dd_alloc::check_allocator_release(release_on, memory_returns_to_system())
            .map_err(|refused| release_refused(&refused))?;
    }
    let mut changes = Vec::new();
    let mut bytes_given_back = 0;
    if scope.covers_arenas() {
        let bytes: u64 = scheduler_of(registry)?
            .arena_list()
            .map(|arena| arena.capacity_bytes.saturating_sub(arena.high_water_bytes))
            .sum();
        bytes_given_back = bytes;
        changes.push(format!(
            "arenas: about {bytes} bytes above their high water, at their last stage"
        ));
    }
    if scope.covers_pools() || scope.covers_buffers() {
        changes.push(if board_of(registry).is_ok() {
            String::from("the world and the modules: known once they are trimmed")
        } else {
            String::from("pools and buffers: this host has no world to trim")
        });
    }
    if scope.covers_allocator() {
        changes.push(String::from(
            "the global allocator: what it keeps, asked last",
        ));
    }
    Ok(Plan {
        summary: format!("memory given back: {}", scope.as_str()),
        changes,
        bytes_given_back,
        ..Plan::default()
    })
}

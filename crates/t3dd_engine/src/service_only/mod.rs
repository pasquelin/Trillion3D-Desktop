//! The service loop of a host without a track: on the thread of the facade, it runs a lot when the
//! registry wakes it (a call deposited, the end of a job, room made for an answer, a boundary that
//! left calls or reads to serve), when a task of the service gives back what it read, or at its
//! next due (the settings, the reading of the pressure), and sleeps otherwise: no wait that spins,
//! no wake that serves nothing, no timer to see a call (D16). The first record of the journal
//! into an empty ring wakes it asleep too, but runs no lot: the loop posts the drain and sleeps
//! again.
//!
//! A lot: S1 (`begin_lot`, `apply_waiting`, `start_due_saves`); the boundary « commands only »
//! of the main track (`apply_surface_writes` on `TrackId::MAIN`, no simulation) and the reads of
//! node 2, when the facade holds that track (a program that holds it plays them on its own
//! thread, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`); S2 (`apply_global_writes`, the lent state
//! presenting `SettingsService` and `SchedulerHandle`); `close_pass`, `give_back_version`, the
//! changed sets put in force;
//! `free_released`, `service_storage`; then the scheduler's side: its topics and the facts it
//! gives back; then the events of the lot sorted, after its last emitter, by the one sorter of
//! the host, which the loop takes at its birth (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): an
//! event emitted in a lot is numbered in that lot, and a reader of its topic is woken. An event
//! another thread emits between two lots (a job, the gate) wakes the loop asleep without a mark:
//! the loop sorts it alone, where it decides to sleep, and runs no lot for it. Nothing else runs
//! in a lot: the
//! drain of the journal and the rereading of the topology and of the energy are tasks of the
//! band `Service`, which a lot posts at its end, and the loop where it decides to sleep; the
//! journal wakes the loop asleep when a record comes (its armed wake), and a drain the scheduler
//! refused there is posted again after `engine.post_retry_us`, still without a lot.
//! Without a worker of service (`task.service_workers = 0`), the loop plays that work itself, by
//! slices of at most the budget of a lot: after each lot, and where it decides to sleep.
//! No file is written on the path of a lot. The main track has a state of
//! commands without entities (`ServiceOnlyWorld`), not a world of the ECS: a host without a
//! simulation pays for no storage. A lot where nothing changes allocates nothing.

#[cfg(test)]
pub(crate) mod test_host;
#[cfg(test)]
mod tests;
mod world;

use core::any::{Any, TypeId};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, fence};
use std::sync::{Arc, OnceLock};
use std::task::{Wake, Waker};
use std::thread::Thread;
use std::time::Duration;

use t3dd_alloc::pressure_parts;
use t3dd_base::{MonotonicClock, NanoDuration, Nanos, Rate, TickIndex, TrackId, US_PER_SECOND};
use t3dd_collections::SequencedRing;
use t3dd_command::{
    BoundaryBudget, BoundaryInput, BoundaryReport, CallRecordEntry, CallSource, GlobalCommands,
    NoDocuments, PlayLimits, ReadReport, Registry, ServiceWaker, TrackCommands, WorldAccess,
    WorldRead, apply_global_writes, apply_surface_writes, boundary_read_count, play_boundary_reads,
};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::fact_names::{MEMORY_ALLOWED_BYTES, MEMORY_PRESSURE};
use t3dd_settings::{FactSet, FactValue, SettingSetDecl, SettingsEntry};
use t3dd_tasks::{
    Band, Family, LoopPlayer, LoopSleep, Scheduler, SchedulerHandle, TaskContext, TaskError,
    TaskKind, TaskPayload,
};

pub use world::ServiceOnlyWorld;

use crate::boot::limits::MemoryWatcher;
use crate::engine_commands::StopAsk;
use crate::engine_commands::memory::TrimAsks;
use crate::events::{HostSorter, RestPass};
use crate::host::{HostState, ProgramStep};
use crate::settings::apply::{ChangedParts, FoundationInForce, Targets};
use crate::settings::boundary::BOUNDARY_READER;
use crate::settings::command::{CommandPlaySettings, CommandSettings};
use crate::settings::foundation::{EngineSettings, LOT_BUDGET_US_HIGHEST, ServiceOnlySettings};
use crate::settings::memory::PRESSURE_READING_OFF;
use crate::settings::{memory_sets, resolved, task_sets};
use crate::tasks::upkeep::TopologyWait;
use crate::tasks::{EnergyFollower, scheduler_config};

/// What wakes the loop: the registry, a task of the service, the end of the server, the stop.
/// A wake is a mark the loop takes before it sleeps, and an unpark: one that comes while the
/// loop decides to sleep is seen by its last look, or ends its park at once. The journal and an
/// emitter of events on another thread only unpark it, raising no mark: the loop posts the drain,
/// or sorts the events, where it decides to sleep, and runs no lot for them.
pub struct LoopWaker {
    /// The thread that runs the loop, known at its first run: a host may be started on one
    /// thread and served on another.
    thread: OnceLock<Thread>,
    /// Woken since the loop last looked.
    woken: AtomicBool,
    /// The wakes of the registry, as the state of the host counts them: with `journal_wakes`
    /// and `event_wakes`, the one thing of that state it holds, so that nothing the registry
    /// holds holds the registry.
    wakes: Arc<AtomicU64>,
    /// The wakes of the journal, as the state of the host counts them.
    journal_wakes: Arc<AtomicU64>,
    /// The wakes for a due of the stop armed on the thread of a program, as the state of the host
    /// counts them.
    due_wakes: Arc<AtomicU64>,
    /// The wakes of the emitters of events on other threads, as the state of the host counts
    /// them.
    event_wakes: Arc<AtomicU64>,
}

impl LoopWaker {
    /// The waker of a loop not run yet, whose wakes by the registry `state` counts.
    pub fn new(state: &HostState) -> Self {
        Self {
            thread: OnceLock::new(),
            woken: AtomicBool::new(false),
            wakes: Arc::clone(&state.wakes),
            journal_wakes: Arc::clone(&state.journal_wakes),
            due_wakes: Arc::clone(&state.due_wakes),
            event_wakes: Arc::clone(&state.event_wakes),
        }
    }

    /// Wakes the loop: lock-free, allocates nothing. Before its first run, the wake waits for
    /// it.
    pub fn wake(&self) {
        if !self.woken.swap(true, Ordering::AcqRel)
            && let Some(thread) = self.thread.get()
        {
            thread.unpark();
        }
    }

    /// Wakes the loop for the journal: its thread unparked, no mark raised, so that the loop
    /// runs no lot for it and counts no sleep; it asks whether a ring waits for a drain where it
    /// decides to sleep again. Lock-free, allocates nothing. Before the first run, nothing: the
    /// loop starts with a lot, whose end posts the drain.
    fn wake_for_journal(&self) {
        // Relaxed: a count read by `engine.host.status` and the tests, ordering nothing.
        self.journal_wakes.fetch_add(1, Ordering::Relaxed);
        self.unpark();
    }

    /// Wakes the loop to decide its sleep again, no mark raised: it runs no lot and counts no
    /// sleep, and reads its dues anew. The boundary of a program that holds the main track arms
    /// the due of a stop held behind stuck calls on the thread of the program: the loop, asleep
    /// without that due, or until a later one, sleeps until it from now on (`sleep_due`). Counted
    /// in `due_wakes`, which `engine.host.status` says. Lock-free, allocates nothing.
    pub(crate) fn look_again(&self) {
        // Relaxed: a count read by `engine.host.status` and the tests, ordering nothing.
        self.due_wakes.fetch_add(1, Ordering::Relaxed);
        self.unpark();
    }

    /// Unparks the thread of the loop, once it ran.
    fn unpark(&self) {
        if let Some(thread) = self.thread.get() {
            thread.unpark();
        }
    }

    /// Whether a wake came since the last look, and forgets it.
    pub(crate) fn take(&self) -> bool {
        self.woken.swap(false, Ordering::AcqRel)
    }
}

/// The waker of the player of the loop: a task of the service another thread posts, or a timer it
/// arms, while the service has no worker, or a setting that takes its last worker away, unparks the
/// loop, no mark raised, so that the loop runs no lot and counts no sleep: it decides its sleep
/// again, and plays.
pub(crate) struct PlayerWaker(pub(crate) Arc<LoopWaker>);

impl Wake for PlayerWaker {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
    fn wake_by_ref(self: &Arc<Self>) {
        self.0.unpark();
    }
}

/// The waker the journal holds: the loop's, shared, as the waker of a task of the standard
/// library. It unparks the loop and raises no mark (`LoopWaker::wake_for_journal`).
pub struct JournalWaker(pub Arc<LoopWaker>);

impl Wake for JournalWaker {
    fn wake(self: Arc<Self>) {
        self.0.wake_for_journal();
    }
    fn wake_by_ref(self: &Arc<Self>) {
        self.0.wake_for_journal();
    }
}

/// Whether a drain of the journal is posted and not ended: one at a time in the process, as the
/// journal is one.
static DRAIN_POSTED: AtomicBool = AtomicBool::new(false);

/// The tasks of the drain of the journal that run now, from before the flag is lowered to past
/// their last look at the rings: a drain whose flag is lowered already still drains again when
/// that look finds a ring marked.
static DRAINS_AT_WORK: AtomicU32 = AtomicU32::new(0);

/// Whether a drain of the journal is posted and not ended, its last look at the rings included:
/// two loads at most, for a reader that tells a loop at rest from one whose drain is still on its
/// way.
pub fn journal_drain_on_its_way() -> bool {
    drain_on_its_way(&DRAIN_POSTED, &DRAINS_AT_WORK)
}

/// Whether a drain is on its way, by the flag `posted` and the count `at_work`.
fn drain_on_its_way(posted: &AtomicBool, at_work: &AtomicU32) -> bool {
    // Acquire, in this order: a flag a drain lowered comes with the count that drain raised
    // before; a count lowered comes with all that drain did.
    posted.load(Ordering::Acquire) || at_work.load(Ordering::Acquire) != 0
}

/// Forgets a drain posted by the host of the process before this one: queued to a scheduler
/// that stopped, it never runs. At worst, that scheduler outlived its host and still runs it:
/// two drains run, and `t3dd_journal::drain` lets one work at a time.
pub(crate) fn forget_posted_drain() {
    DRAIN_POSTED.store(false, Ordering::Release);
}

/// The drain of the journal, a task of the band `Service`: the records of every ring moved to
/// the history and the file. Records written while it drained are drained by it too, unless the
/// loop posted a drain meanwhile.
///
/// A drain that panics — the observer of the records is given by the host — lowers the flag all the
/// same, on its way to the worker that catches the panic: the next record posts a drain again.
fn drain_journal(_context: &TaskContext<'_>, _payload: TaskPayload) {
    drain_while_pending(
        &DRAIN_POSTED,
        &DRAINS_AT_WORK,
        &|| {
            let _drained = t3dd_journal::drain();
        },
        &t3dd_journal::any_ring_pending,
    );
}

/// Lowers the flag of the drain posted as it goes, a panic of the drain included.
struct LowerOnExit<'a>(&'a AtomicBool);

impl Drop for LowerOnExit<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// A drain at work in the count, while it lives: a panic of the drain lowers the count too.
struct AtWork<'a>(&'a AtomicU32);

impl<'a> AtWork<'a> {
    /// Counts one more drain in `at_work`. Relaxed: the flag lowered after it publishes it.
    fn in_count(at_work: &'a AtomicU32) -> Self {
        at_work.fetch_add(1, Ordering::Relaxed);
        Self(at_work)
    }
}

impl Drop for AtWork<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

/// Drains by `drain`, the flag `posted` raised, until `pending` finds no ring marked or the loop
/// posted a drain meanwhile; the flag is lowered after each drain. Counted in `at_work` until its
/// last look is done.
fn drain_while_pending(
    posted: &AtomicBool,
    at_work: &AtomicU32,
    drain: &dyn Fn(),
    pending: &dyn Fn() -> bool,
) {
    let _at_work = AtWork::in_count(at_work);
    loop {
        {
            let _lowered = LowerOnExit(posted);
            drain();
        }
        // Between the flag lowered and the last look at the rings: either this look sees the
        // mark of a record written meanwhile, or the writer's barrier comes after this one, and
        // the loop, woken by it or deciding to sleep after it (its arming's barrier then comes
        // after this one), finds the flag lowered and posts the drain.
        fence(Ordering::SeqCst);
        if !pending() || posted.swap(true, Ordering::AcqRel) {
            return;
        }
    }
}

/// The task of the drain of the journal.
static JOURNAL_DRAIN: TaskKind = TaskKind {
    name: "engine.journal.drain",
    run: drain_journal,
};

/// Fixed (math): the microseconds in a second, in the width of a rate.
const US_PER_SECOND_32: u32 = t3dd_base::exact_u32_of_u64(US_PER_SECOND);

/// Fixed (structure): the rate of the longest lot `engine.service_only.lot_budget_us` admits,
/// its highest bound: the rate of a budget that gives none.
const SLOWEST_LOT_RATE: Rate = Rate::new_const(
    US_PER_SECOND_32,
    t3dd_base::exact_u32_of_u64(LOT_BUDGET_US_HIGHEST),
);

/// The rate of the steps of a lot of `us` microseconds: the step the budget of the boundary
/// reads. The rate of the longest lot admitted when the budget gives no rate.
pub fn lot_rate(us: u64) -> Rate {
    u32::try_from(us)
        .ok()
        .and_then(|us| Rate::new(US_PER_SECOND_32, us).ok())
        .unwrap_or(SLOWEST_LOT_RATE)
}

/// The waker the registry holds: the loop's, shared.
pub struct RegistryWaker(pub Arc<LoopWaker>);

impl ServiceWaker for RegistryWaker {
    fn wake(&self) {
        self.0.wakes.fetch_add(1, Ordering::Relaxed);
        self.0.wake();
    }

    /// The loop's thread unparked, no mark raised, so that the loop sorts the events alone,
    /// without a lot, where it decides to sleep (`Registry::events_pending`); counted in
    /// `event_wakes`. Lock-free, allocates nothing. Before the first run, nothing: the loop
    /// starts with a lot, which sorts.
    fn wake_for_events(&self) {
        // Relaxed: a count read by `engine.host.status` and the tests, ordering nothing.
        self.0.event_wakes.fetch_add(1, Ordering::Relaxed);
        self.0.unpark();
    }
}

/// What the service lot lends to node S2: the settings service and the handle of the
/// scheduler, as resources, without a lock.
pub struct Lent {
    /// The settings service.
    pub service: SettingsService,
    /// The handle of the scheduler.
    pub scheduler: SchedulerHandle,
}

impl WorldRead for Lent {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        one_of_two(id, &self.service, &self.scheduler, f)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for Lent {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        one_of_two_mut(id, &mut self.service, &mut self.scheduler, f)
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Disarms the wake of the journal when dropped: on the way out of the loop, a return as an
/// unwinding. Nothing to hold, nothing to allocate.
struct DisarmOnExit;

impl Drop for DisarmOnExit {
    fn drop(&mut self) {
        t3dd_journal::disarm_idle_wake();
    }
}

/// Fixed (structure): the name of the participant the thread of the loop attaches as, to play the
/// work of a family itself while it has no worker; named for the diagnostics.
const PLAYER_NAME: &str = "service-loop-player";

/// What plays the work of a family without a worker on the thread of the loop: made at each run of
/// the loop, on its thread, and attached only once a family has no worker.
struct ServicePlayer {
    player: LoopPlayer,
    /// A refusal of the scheduler was said: once per run of the loop.
    refusal_told: bool,
}

impl ServicePlayer {
    /// The player on `scheduler` of a run of the loop `waker` wakes, not attached yet.
    fn new(scheduler: &Scheduler, waker: Waker) -> Self {
        Self {
            player: LoopPlayer::new(scheduler, PLAYER_NAME, Family::Service, waker),
            refusal_told: false,
        }
    }

    /// While a family of `scheduler` has no worker, plays one slice of at most `slice` of its work
    /// — a drain of the journal, the write of a file of the player, a task of a frame another
    /// thread posts —; with a worker in both, reads the counts and gives back the place it may
    /// hold. Whether it played anything, a task that panicked included. Refused, the work waits,
    /// and that is said.
    fn play(&mut self, scheduler: &Scheduler, slice: NanoDuration) -> bool {
        let workers = scheduler.worker_counts();
        if workers.frame != 0 && workers.service != 0 {
            self.player.leave();
            return false;
        }
        match self.player.pump(scheduler, slice) {
            Ok(report) => report.ran > 0,
            Err(refused) => {
                if !self.refusal_told {
                    self.refusal_told = true;
                    t3dd_journal::journal!(
                        warn,
                        crate::CHANNEL,
                        "the loop does not play the work of a family without a worker: {}",
                        refused.to_string()
                    );
                }
                false
            }
        }
    }

    /// The loop is about to sleep until `until` at most (`LoopPlayer::falls_asleep`).
    fn falls_asleep(&self, until: Option<Nanos>) -> Option<LoopSleep<'_>> {
        self.player.falls_asleep(until)
    }
}

/// What a try to post the drain of the journal did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DrainPost {
    /// No ring holds records: nothing to drain.
    NoRecord,
    /// A drain is on its way, and takes them.
    OnItsWay,
    /// The drain is posted.
    Posted,
    /// The scheduler refused it while it runs: a shelf of the service or the reserve is full.
    Refused,
    /// The scheduler refused it because it stops: the stop of the host drains the journal when
    /// the host holds its file, and the first lot of a next host posts the drain otherwise.
    Stopping,
}

/// What one lot did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LotReport {
    /// Whether a pass changed a set.
    pub changed: bool,
    /// The calls the boundary and node S2 applied.
    pub applied: u32,
}

/// The main track a facade holds: its world without entities and what its boundary holds.
pub(crate) struct FacadeTrack {
    /// Its world: the tables of its boundary, no entity.
    pub(crate) world: ServiceOnlyWorld,
    /// What its boundary holds of its own.
    pub(crate) commands: TrackCommands,
}

/// The wait of a loop for a step of the facade's track: a step lasts the budget of a lot, and the
/// steps before the one waited for, where nothing is due, need no lot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StepWait {
    /// When the step of the last lot began, and that step.
    from: (Nanos, u64),
    /// The step waited for, after that of the last lot.
    until: u64,
    /// How long a step lasts.
    step: NanoDuration,
}

impl StepWait {
    /// The wait, from the step `tick` that began at `began`, for the step `dated` of the
    /// nearest action: the next step when none is known (an action dated by an instant) or when it
    /// is come already.
    fn new(began: Nanos, tick: u64, dated: Option<TickIndex>, step: NanoDuration) -> Self {
        let next = tick.saturating_add(1);
        Self {
            from: (began, tick),
            until: dated.map_or(next, |dated| dated.0.max(next)),
            step,
        }
    }

    /// When the step waited for begins.
    fn due(&self) -> Nanos {
        let steps = self.until.saturating_sub(self.from.1);
        let wait = self.step.0.saturating_mul(steps);
        self.from.0.saturating_add(NanoDuration(wait))
    }

    /// When the step of a lot that begins at `now` began, and that step: the steps gone by are
    /// counted, never past the one waited for, so that no action is late; the one after the last
    /// lot at the least. A lot that comes within a step keeps the beginning of that step, so that
    /// no lot puts the date off; one that begins a step early, or a whole step late, begins its own.
    fn step_at(&self, now: Nanos) -> (Nanos, u64) {
        let gone = now.0.saturating_sub(self.from.0.0);
        let steps = gone
            .checked_div(self.step.0)
            .unwrap_or(0)
            .min(self.until.saturating_sub(self.from.1));
        let tick = self.from.1.saturating_add(steps.max(1));
        let into = gone.saturating_sub(self.step.0.saturating_mul(steps));
        let began = if steps > 0 && into < self.step.0 {
            Nanos(now.0.saturating_sub(into))
        } else {
            now
        };
        (began, tick)
    }
}

/// The loop of a host without a track, and everything a lot works on.
pub struct ServiceOnlyLoop {
    pub(crate) commands: Arc<Registry>,
    pub(crate) lent: Lent,
    /// The main track, when the facade holds it; none when the program holds it
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): a lot then plays neither its boundary nor
    /// its reads.
    pub(crate) facade_track: Option<FacadeTrack>,
    pub(crate) history: NoDocuments,
    pub(crate) tick: u64,
    /// What node S2 holds of its own: its waiting table, reserved once, and its range of the
    /// identities of the session.
    pub(crate) global: GlobalCommands,
    pub(crate) record: Option<SequencedRing<CallRecordEntry>>,
    pub(crate) saves: CallSource,
    pub(crate) budget: BoundaryBudget,
    pub(crate) play: PlayLimits,
    pub(crate) lot_budget: NanoDuration,
    /// The delay after which a drain of the journal the scheduler refused is posted again,
    /// `engine.post_retry_us`.
    pub(crate) drain_retry: NanoDuration,
    /// When the loop posts again the drain of the journal the scheduler refused where it
    /// decided to sleep: a due of its sleep alone, never of `next_due` nor of `has_work`, so
    /// that it runs no lot and counts no sleep. Set or cleared at each decision to sleep, before
    /// the sleep reads it.
    pub(crate) drain_retry_due: Option<Nanos>,
    /// Reads of the boundary not begun at the end of the budget of the last lot: the next lot
    /// plays them, with every read that waits in the table, and the loop does not sleep before.
    pub(crate) reads_left: bool,
    /// The wait for the next step of the main track that a lot must play, while a game action of
    /// the facade's track waits for its date. `None` when none waits.
    pub(crate) next_step: Option<StepWait>,
    /// The cause of the stop the loop took, if it ended on one (`stop_taken`).
    pub(crate) stopped_by: Option<crate::ExitCause>,
    pub(crate) clock: MonotonicClock,
    pub(crate) waker: Arc<LoopWaker>,
    /// What wakes the loop for its player (`PlayerWaker`), made once: a run allocates none.
    pub(crate) player_waker: Waker,
    pub(crate) upkeep: crate::tasks::upkeep::SchedulerUpkeep,
    /// The panics of the workers this loop read, at each lot.
    pub(crate) panics: crate::tasks::upkeep::WorkerPanicWatch,
    pub(crate) energy: EnergyFollower,
    pub(crate) pressure: MemoryWatcher,
    pub(crate) next_pressure: Option<Nanos>,
    pub(crate) socle: FoundationInForce,
    pub(crate) scheduler: Arc<Scheduler>,
    pub(crate) resolution_ns: u64,
    pub(crate) state: Arc<HostState>,
    pub(crate) host_sets: Arc<[&'static SettingSetDecl]>,
    /// The facts a lot gathers for the registry: none when nothing changed.
    pub(crate) pending_facts: Option<FactSet>,
    /// Whether the lots start the write of every file of the player that waits, whatever its
    /// delay: the stop.
    pub(crate) writes_saves: bool,
    /// The end of the waits of the stop, for the files of the player and for the jobs
    /// (`engine.stop.user_files_budget_ms`): a due of the loop, which sleeps until it.
    pub(crate) stop_due: Option<Nanos>,
    /// Whether a lot applied a call or changed a set since the last reading of the pressure.
    pub(crate) active_since_poll: bool,
    /// The watch of the stop signals of the system, let go at the end of the stop.
    pub(crate) signals: Option<crate::signals::SignalWatch>,
    /// The one sorter of the events of the host, taken at its birth: each lot sorts what it
    /// emitted, the loop at rest what another thread emitted, and the stop what its last look
    /// told.
    pub(crate) sorter: HostSorter,
}

/// Fixed (structure): a lot that applied no call.
const NO_CALL: u32 = 0;
/// Fixed (structure): the reads of a boundary are played from the first.
const FIRST_READ: u32 = 0;

/// One boundary « commands only » of `track` — the main track, or that a program holds beside
/// it — and the reads of node 2, whoever holds the track: the facade at each lot, the program on its own thread (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
/// Each boundary opens a step of the commands of the track: the ranks of its calls start
/// again at each. Every read that waits in the table is played — those a former boundary left at
/// the end of its budget with those of this one — until `reads_deadline`, or, `None`, the end the
/// boundary leaves them. Nothing allocates when nothing comes.
pub(crate) fn play_commands_boundary(
    registry: &Registry,
    track: TrackId,
    world: &mut dyn WorldAccess,
    commands: &mut TrackCommands,
    step: ProgramStep<'_>,
    reads_deadline: Option<Nanos>,
) -> (BoundaryReport, ReadReport) {
    let boundary = apply_surface_writes(
        registry,
        BoundaryInput {
            world: &mut *world,
            steps: step.steps,
            tick: step.tick,
            opens_step: true,
            track,
            budget: step.budget,
            play_limits: step.limits,
            commands,
            hook: None,
            owner_state: None,
        },
    );
    let waiting = boundary_read_count(&*world);
    let reads = play_boundary_reads(
        registry,
        &*world,
        FIRST_READ..waiting,
        reads_deadline.unwrap_or(boundary.reads_deadline),
    );
    (boundary, reads)
}

impl ServiceOnlyLoop {
    /// The budget of a lot, `engine.service_only.lot_budget_us`.
    pub fn lot_budget(&self) -> NanoDuration {
        self.lot_budget
    }

    /// One lot. Nothing allocates when nothing changes.
    pub fn lot(&mut self) -> LotReport {
        // A batch again: the journal no longer wakes the loop, which drains at its lots.
        t3dd_journal::disarm_idle_wake();
        let now = self.clock.now();
        let deadline = now.saturating_add(self.lot_budget);
        let mut step_began = now;
        if let Some(wait) = self.next_step.take() {
            (step_began, self.tick) = wait.step_at(now);
        }
        let service = &mut self.lent.service;
        service.begin_lot(now, &self.commands);
        service.apply_waiting();
        if self.writes_saves {
            service.start_saves_at_the_stop(&self.commands, &mut self.saves);
        } else {
            service.start_due_saves(&self.commands, &mut self.saves, now);
        }
        // The boundary of the main track and its reads, when the facade holds it; the program
        // that holds it plays them on its own thread.
        let boundary_applied = match &mut self.facade_track {
            Some(track) => {
                let (boundary, reads) = play_commands_boundary(
                    &self.commands,
                    TrackId::MAIN,
                    &mut track.world,
                    &mut track.commands,
                    ProgramStep {
                        steps: &mut self.history,
                        tick: TickIndex(self.tick),
                        budget: self.budget,
                        limits: self.play,
                    },
                    Some(deadline),
                );
                self.reads_left = reads.left > 0;
                // An action dated waits for a step: without a due, a loop at rest would reach it
                // only by the wakes of other work. The steps before it run no lot.
                self.next_step = (track.commands.dated() > 0).then(|| {
                    let dated = track.commands.next_dated_step();
                    StepWait::new(step_began, self.tick, dated, self.lot_budget)
                });
                boundary.applied
            }
            None => NO_CALL,
        };
        // The pass receives the end of the budget of the lot, on the clock of the host, which is
        // the registry's: what it does not begin by then waits for the next lot.
        let global = apply_global_writes(
            &self.commands,
            self.global.input(
                &mut self.lent,
                &mut self.history,
                TickIndex(self.tick),
                self.record.as_mut(),
                Some(deadline),
            ),
        );
        self.tick += 1;
        let service = &mut self.lent.service;
        if let Some(version) = service.close_pass(&self.commands) {
            service.give_back_version(version);
        }
        let changed = !service.take_changed_sets().is_empty();
        // A topology read again the changes just gave the scheduler is not given again in
        // the same lot: refused, it waits for the next pass.
        let gave_read = changed && self.put_changes_in_force();
        self.apply_topology_read(changed && !gave_read);
        self.lent.service.free_released();
        let _woken = self.commands.service_storage();
        // The answers and the progress of the providers outside the host (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md
        // , §3.14.1): one atomic read when none came.
        #[cfg(feature = "federation")]
        let _answered = self.commands.service_providers();
        let applied = boundary_applied.saturating_add(global.applied);
        self.active_since_poll |= changed || applied != NO_CALL;
        self.serve_scheduler();
        if let Some(trims) = self.trims() {
            trims.follow_pressure(&self.commands);
        }
        // After the last emitter of the lot (the pass, the sets put in force, the scheduler's
        // topics): what this lot emitted is numbered in it, and its readers woken; so is what
        // another thread emitted since the last pass. When nothing was emitted: one atomic read;
        // nothing allocates once a topic has its ring.
        self.sorter.sort(&self.commands);
        // Refused here, it is posted again where the loop decides to sleep, which also sets or
        // clears the due of a drain tried again.
        self.post_journal_drain();
        // Release: who reads this count (in acquire) reads with it the sleep that came before
        // this lot.
        self.state.lots.fetch_add(1, Ordering::Release);
        LotReport { changed, applied }
    }

    /// The sets a pass changed, put in force: the foundation, the scheduler, the loop's own
    /// settings, the sets of the program followed. Off any frame. Whether the configuration
    /// given held the topology read again, taken or refused.
    fn put_changes_in_force(&mut self) -> bool {
        self.state.changed_lots.fetch_add(1, Ordering::Relaxed);
        let registry = self.lent.service.registry();
        let mut parts = ChangedParts::default();
        for set in registry.marked_decls() {
            parts.mark(set);
        }
        for (set, _fields, values) in registry.changed_sets() {
            self.state.tell_follower(&self.host_sets, set, values);
        }
        let mut memory = None;
        // The configuration given now holds the topology read again once its facts are
        // resolved: never before.
        let gives_read = parts.scheduler && self.topology_read_ready();
        if parts.foundation_changed() {
            let topology = match &self.upkeep.topology_read {
                Some(read) if gives_read => read,
                _ => &self.upkeep.topology,
            };
            let applied = self.socle.apply_changed(
                registry,
                Targets {
                    commands: &self.commands,
                    scheduler: &self.scheduler,
                    topology,
                    pressure: &mut self.pressure.watcher,
                    resolution_ns: self.resolution_ns,
                },
                parts,
            );
            memory = applied.memory;
            match applied.scheduler {
                Ok(()) if gives_read => self.upkeep.topology_taken(),
                Ok(()) => {}
                Err(refused) => {
                    t3dd_journal::journal!(
                        warn,
                        crate::CHANNEL,
                        "the scheduler kept its configuration: {}",
                        refused.to_string()
                    );
                    if gives_read {
                        self.upkeep.topology_waits = TopologyWait::Refused;
                    }
                }
            }
        }
        if parts.service_loop {
            self.follow_loop_settings();
        }
        if let Some(values) = memory
            && let Some(trims) = self.trims()
        {
            trims.put_values(values);
        }
        // The values of the memory the pass put in force: none computed again.
        if parts.pressure
            && let Some(values) = memory
        {
            self.next_pressure = (values.pressure_poll_interval_ms != PRESSURE_READING_OFF)
                .then(|| self.clock.now());
        }
        gives_read
    }

    /// The trims asked of the host.
    pub(crate) fn trims(&self) -> Option<&Arc<TrimAsks>> {
        t3dd_command::published(&self.commands)
    }

    /// The loop's own settings, read again after a change: the budget of a lot, the budget of
    /// the boundary and the bounds of the main track.
    fn follow_loop_settings(&mut self) {
        let registry = self.lent.service.registry();
        let own = resolved::<ServiceOnlySettings>(registry, ServiceOnlySettings::DECL);
        self.lot_budget = NanoDuration::from_micros(own.lot_budget_us);
        self.drain_retry = NanoDuration::from_micros(
            resolved::<EngineSettings>(registry, EngineSettings::DECL).post_retry_us,
        );
        if let (Some(budget), Some(play)) = (
            registry.current(CommandSettings::DECL, None),
            registry.current(CommandPlaySettings::DECL, None),
        ) {
            (self.budget, self.play) =
                (BOUNDARY_READER.read)(budget, play, lot_rate(own.lot_budget_us));
        }
    }

    /// The scheduler's side of a lot: its topics, the facts it gives back, a rereading of the
    /// topology asked or ended, the reading of the pressure when due.
    fn serve_scheduler(&mut self) {
        self.upkeep
            .serve(&self.commands, &self.scheduler, &mut self.pending_facts);
        // Whether a panic stops the engine is the rule the scheduler applied when the frontier
        // of the worker caught it, not the value the registry holds now: a value the scheduler
        // refused is never followed, and a panic under `suspend` read after a change to `stop`
        // stops nothing.
        self.panics.look(&self.commands, &self.scheduler);
        self.energy
            .follow(&self.scheduler, self.lent.service.registry());
        if self.scheduler.take_reread_request() {
            let ratio = task_sets(self.lent.service.registry())
                .topology
                .same_level_ratio;
            let waker = Arc::clone(&self.waker);
            self.upkeep
                .post_reread(&self.scheduler, ratio, move || waker.wake());
        }
        if self.upkeep.reread_ended() {
            self.upkeep.take_reread(&mut self.pending_facts);
        }
        if self
            .next_pressure
            .is_some_and(|due| due <= self.clock.now())
        {
            self.poll_pressure();
        }
        if let Some(facts) = self.pending_facts.take() {
            // Full, the facts wait for the next lot: nothing is lost.
            match self.lent.service.push(SettingsEntry::Facts(facts)) {
                Err(SettingsEntry::Facts(back)) => self.pending_facts = Some(back),
                _ => self.upkeep.facts_pushed(),
            }
        }
    }

    /// Whether the topology read again goes to the scheduler with the configuration built now:
    /// its facts pushed, none left waiting to settle.
    fn topology_read_ready(&self) -> bool {
        self.upkeep
            .topology_waits
            .ready(self.lent.service.registry().next_fact_due().is_none())
    }

    /// Gives the scheduler the topology read again, the pass of its facts over: its
    /// configuration built on the values they resolved. While facts settle, it waits with
    /// them; refused, it waits for a pass that changes a set without giving it (`retry`). Nothing
    /// when a changed set of the scheduler gave it already.
    fn apply_topology_read(&mut self, retry: bool) {
        let registry = self.lent.service.registry();
        let settled = registry.next_fact_due().is_none();
        let (scheduler, resolution_ns) = (&self.scheduler, self.resolution_ns);
        self.upkeep.apply_topology_read(retry, settled, |read| {
            let config = scheduler_config(registry, &memory_sets(registry), resolution_ns);
            scheduler.apply(&config, read).map(drop)
        });
    }

    /// Posts the drain of the journal when its rings hold records and no drain is on its way;
    /// says what it did.
    fn post_journal_drain(&mut self) -> DrainPost {
        if !t3dd_journal::any_ring_pending() {
            return DrainPost::NoRecord;
        }
        if DRAIN_POSTED.swap(true, Ordering::AcqRel) {
            return DrainPost::OnItsWay;
        }
        if let Err(refused) =
            self.scheduler
                .spawn_fixed(&JOURNAL_DRAIN, TaskPayload::default(), Band::Service)
        {
            // Said by nobody: a record of the journal would wait for the same drain. The loop
            // posts it again at its retry due, where it decided to sleep, or at the end of its
            // next lot.
            DRAIN_POSTED.store(false, Ordering::Release);
            return match refused {
                // A full shelf of the service, or a full reserve: the workers empty it.
                TaskError::QueueFull | TaskError::PoolFull => DrainPost::Refused,
                // The scheduler stops, the host with it: nothing to try again (`Stopping`).
                TaskError::Stopping => DrainPost::Stopping,
                // No other refusal comes from the post of a task of fixed payload that does
                // not block; the error is open to more: any other is tried again at the due
                // as well.
                _ => DrainPost::Refused,
            };
        }
        // Relaxed: a count read by `engine.host.status` and the tests, ordering nothing.
        self.state.drains_posted.fetch_add(1, Ordering::Relaxed);
        DrainPost::Posted
    }

    /// Reads the pressure and the allowed memory, pushes what changed, and says when to read
    /// again.
    fn poll_pressure(&mut self) {
        // At rest when no lot since the last reading applied a call or changed a set: the
        // interval then grows to its ceiling.
        let poll = self.pressure.poll(!self.active_since_poll);
        self.active_since_poll = false;
        let now = self.clock.now();
        self.next_pressure = poll
            .next_poll_ms
            .map(|ms| now.saturating_add(NanoDuration::from_millis(u64::from(ms))));
        if poll.changed {
            // The level read: the settings service keeps a simulated one in its place itself.
            let (read, _simulated) = pressure_parts();
            self.pending_facts
                .get_or_insert_with(FactSet::new)
                .set(MEMORY_PRESSURE, FactValue::Text(Box::from(read.as_str())));
        }
        if poll.allowed_changed {
            self.socle.memory_facts.allowed_bytes = poll.allowed_bytes;
            self.pending_facts.get_or_insert_with(FactSet::new).set(
                MEMORY_ALLOWED_BYTES,
                FactValue::Unsigned(poll.allowed_bytes),
            );
        }
    }

    /// When the loop has work next, `None` when it has none until a wake: among them, when the
    /// facade holds the main track, the step of the nearest game action that waits for its date,
    /// and the due by which a lot lets `engine.stop` pass calls stuck before it
    /// (`Registry::stop_due`). When the program holds it, that due is no due of a lot: the sleep
    /// reads it (`sleep_due`), and its end wakes the track of the program.
    pub fn next_due(&self) -> Option<Nanos> {
        let stop_passes = self
            .facade_track
            .as_ref()
            .and_then(|_| self.commands.stop_due());
        [
            self.lent.service.next_due(),
            self.next_pressure,
            self.stop_due,
            self.next_step.map(|wait| wait.due()),
            stop_passes,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// The track the program holds, if any: the main one when the facade
    /// does not play it, or the one beside it.
    pub(crate) fn track_of_program(&self) -> Option<TrackId> {
        match self.facade_track {
            Some(_) => self.commands.program_track(),
            None => Some(TrackId::MAIN),
        }
    }

    /// Whether work waits that a lot would serve now: a wake, the registry's global work, a
    /// due past, facts to push, a rereading ended. Records of the journal are no lot's work:
    /// their drain is posted where the loop decides to sleep (`post_drain_at_rest`), and the
    /// due of a drain tried again is no due of a lot; nor are events another thread emitted,
    /// which the loop sorts alone there (`sort_at_rest`).
    fn has_work(&self) -> bool {
        self.waker.take()
            || self.commands.global_work()
            || self.reads_left
            || self.pending_facts.is_some()
            || self.upkeep.topology_waits == TopologyWait::Pass
            || self.upkeep.reread_ended()
            || (self.writes_saves && crate::stop::a_save_waits(self.lent.service.user_saves()))
            || self.next_due().is_some_and(|due| due <= self.clock.now())
    }

    /// When the loop wakes of itself from its sleep: its next due, the due of a drain of the
    /// journal tried again, or, events waiting, the end of the interval between two passes of
    /// the sorter at rest, the nearer; `None` when only a wake ends its sleep. When the program
    /// holds the main track, the due of the stop held behind stuck calls too, as the conductor
    /// reads it (`Registry::stop_due_or_wake`): before it, the loop sleeps until it; past it, the
    /// track of the program is woken by its mark and the loop sleeps without it, never a lot run
    /// for nothing (D16).
    fn sleep_due(&self) -> Option<Nanos> {
        let events = self.sorter.next_at_rest(&self.commands);
        let stop_passes = self
            .facade_track
            .is_none()
            .then(|| self.commands.stop_due_or_wake())
            .flatten();
        [self.next_due(), self.drain_retry_due, events, stop_passes]
            .into_iter()
            .flatten()
            .min()
    }

    /// The journal's part of the decision to sleep, evaluated on the loop's thread right after
    /// the arming, never in `has_work`: when a ring waits, its drain is posted, and no lot is
    /// run for it. The arming's full barrier is the one this needs: either the exchange of the
    /// flag of the drain reads the flag lowered by the drain on its way, or a later write, or
    /// that drain's last look sees the record. Once per decision, and so once per return of the
    /// park too, which decides again. A drain the scheduler refuses while it runs is posted
    /// again at a due `engine.post_retry_us` later, where the loop wakes of itself
    /// and decides again, still without a lot; any other outcome clears that due.
    fn post_drain_at_rest(&mut self) {
        self.drain_retry_due = match self.post_journal_drain() {
            DrainPost::Refused => Some(self.clock.now().saturating_add(self.drain_retry)),
            DrainPost::NoRecord | DrainPost::OnItsWay | DrainPost::Posted | DrainPost::Stopping => {
                None
            }
        };
    }

    /// Runs lots until `done` holds after a lot, asleep between two when no work waits: the
    /// thread parks until a wake, its next due, or the due of a drain of the journal tried
    /// again. A sleep is counted once the loop woke to work; a return of the park with nothing
    /// to do (the mark of a wake a lot served already, a wake of the journal, whose drain is
    /// posted on the way back to sleep, or the due of a drain tried again) parks again,
    /// uncounted. On its way out, a panic included, the loop disarms the wake of the journal,
    /// as a lot does: a loop that left rests no more, and a record written before a next loop
    /// rests wakes nothing.
    pub fn run_until(&mut self, done: &dyn Fn(&Self) -> bool) {
        let _disarm = DisarmOnExit;
        self.run_lots(done, true);
    }

    /// `run_until` for the stop, while the files of the player are written and the jobs ended: a
    /// stop asked meanwhile is not taken, the lots end on `done` alone.
    pub(crate) fn run_at_the_stop(&mut self, done: &dyn Fn(&Self) -> bool) {
        let _disarm = DisarmOnExit;
        self.run_lots(done, false);
    }

    /// The lots and the rests of `run_until`, until `done` holds, or a stop asked when
    /// `takes_stop`: it may hold at a return of the park with nothing to do, the wake still
    /// armed.
    fn run_lots(&mut self, done: &dyn Fn(&Self) -> bool, takes_stop: bool) {
        let _runs_here = self.waker.thread.get_or_init(std::thread::current);
        // The sorter sorts here from now on: an emitter of the lots of this thread wakes
        // nothing, one of another thread wakes the loop.
        self.commands.sort_on_this_thread();
        let mut player = ServicePlayer::new(&self.scheduler, self.player_waker.clone());
        loop {
            self.lot();
            // A stop asked is taken first: what ended the loop decides the code of the host.
            if (takes_stop && self.stop_taken()) || done(self) {
                return;
            }
            // After each lot, so that lots in a row never keep work without a worker waiting.
            let _played = player.play(&self.scheduler, self.lot_budget);
            while !self.has_work() {
                self.sort_at_rest();
                if done(self) {
                    return;
                }
                // Asleep, the loop is woken by the journal's first record; the rings looked at
                // once more after the arming, a record written meanwhile is never missed: it
                // wakes the loop, or its drain is posted here.
                t3dd_journal::arm_idle_wake();
                self.post_drain_at_rest();
                // It played: what it played may have left work, or more of it still waits.
                // It decides again, and sleeps only once nothing is left for it to play.
                if player.play(&self.scheduler, self.lot_budget) {
                    continue;
                }
                if self.has_work() {
                    break;
                }
                // Read after the arming, in the order of the emitter's raise: an event emitted
                // past this read unparks the loop, whose park then returns at once. Events whose
                // pass may come now are sorted before the sleep; those of an interval not ended
                // end it (`sleep_due`).
                if self.event_sort_due() {
                    continue;
                }
                // A task of a family without a worker posted from here on unparks the loop, and,
                // without a worker of service, the deadline of the timers bounds its sleep; one
                // posted since it played is played first.
                let Some(asleep) = player.falls_asleep(self.sleep_due()) else {
                    continue;
                };
                self.state.asleep.store(true, Ordering::Release);
                match asleep.until() {
                    Some(due) => {
                        let wait = due.0.saturating_sub(self.clock.now().0);
                        std::thread::park_timeout(Duration::from_nanos(wait));
                    }
                    None => std::thread::park(),
                }
                self.state.asleep.store(false, Ordering::Release);
                drop(asleep);
                if self.has_work() {
                    // Release: who reads this count (in acquire) reads the loop awake.
                    self.state.sleeps.fetch_add(1, Ordering::Release);
                    break;
                }
            }
        }
    }

    /// Sorts, without a lot, the events another thread emitted since the last pass (a job that
    /// tells its progress, the gate that asks a confirmation), when their pass may come: the pass
    /// numbers them and wakes the endpoint for their readers; nothing else of a lot runs, so that
    /// an emitter in a burst costs passes of the sorter, never lots. Two passes at rest are at
    /// least `event.sort_interval_us` apart: before the end of that
    /// interval, nothing here; the loop goes on deciding to sleep as ever (the stop looked at,
    /// the journal armed and drained) and sleeps until that end (`sleep_due`), so that an emitter
    /// faster than a pass never keeps a core at work (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). It
    /// never sleeps itself.
    fn sort_at_rest(&mut self) {
        let clock = &self.clock;
        if self.sorter.sort_at_rest(&self.commands, || clock.now()) == RestPass::Sorted {
            // Relaxed: a count read by `engine.host.status` and the tests, ordering nothing.
            self.state.event_sorts.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Whether events wait for the sorter and their pass at rest may come now: the interval
    /// since the last pass at rest ended. One atomic read when none wait.
    fn event_sort_due(&self) -> bool {
        self.sorter.due_at_rest(&self.commands, || self.clock.now())
    }

    /// Whether a stop was asked since the last look: the loop then returns, once, and keeps its
    /// cause, which decides the code the host ends with.
    fn stop_taken(&mut self) -> bool {
        let taken = t3dd_command::published::<StopAsk>(&self.commands).and_then(StopAsk::take);
        if let Some(cause) = taken {
            self.stopped_by = Some(cause);
        }
        taken.is_some()
    }

    /// From now on, the files of the player that wait are written at once, and the loop has a
    /// due at `deadline`, the end of the wait of the stop.
    pub fn flush_saves(&mut self, deadline: Nanos) {
        self.lent.service.hold_user_saves();
        self.writes_saves = true;
        self.stop_due = Some(deadline);
        self.waker.wake();
    }

    /// Whether the end of the wait of the stop has come.
    pub fn stop_due_past(&self) -> bool {
        self.stop_due.is_some_and(|due| due <= self.clock.now())
    }

    /// The clock of the loop.
    pub fn now(&self) -> Nanos {
        self.clock.now()
    }

    /// The waker of the loop.
    pub fn waker(&self) -> &Arc<LoopWaker> {
        &self.waker
    }

    /// The budget of the boundary of the main track and the bounds of node 1 in force.
    pub fn boundary(&self) -> (BoundaryBudget, PlayLimits) {
        (self.budget, self.play)
    }

    /// When the pressure is read next; `None` when its reading is off.
    pub fn next_pressure_reading(&self) -> Option<Nanos> {
        self.next_pressure
    }
}

/// Gives `f` the one of `first` and `second` whose type is `id`; `false` for another type: the
/// resources of a world of the service of two values.
fn one_of_two<A: Any, B: Any>(
    id: TypeId,
    first: &A,
    second: &B,
    f: &mut dyn FnMut(&dyn Any),
) -> bool {
    if id == TypeId::of::<A>() {
        f(first);
        true
    } else if id == TypeId::of::<B>() {
        f(second);
        true
    } else {
        false
    }
}

/// [`one_of_two`], to change it.
fn one_of_two_mut<A: Any, B: Any>(
    id: TypeId,
    first: &mut A,
    second: &mut B,
    f: &mut dyn FnMut(&mut dyn Any),
) -> bool {
    if id == TypeId::of::<A>() {
        f(first);
        true
    } else if id == TypeId::of::<B>() {
        f(second);
        true
    } else {
        false
    }
}

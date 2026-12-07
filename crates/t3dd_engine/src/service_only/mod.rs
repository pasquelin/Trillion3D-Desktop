//! The service loop of a host without a track: on the thread of the facade, it runs a lot when the
//! registry wakes it (a call deposited, the end of a job, room made for an answer, a boundary that
//! left calls or reads to serve), when a task of the service gives back what it read, or at its
//! next due (the settings, the reading of the pressure), and sleeps otherwise: no wait that spins,
//! no wake that serves nothing, no timer to see a call (D16). The first record of the journal
//! into an empty ring wakes it asleep too, but runs no lot: the loop posts the drain and sleeps
//! again.
//!
//! A lot: S1 (`begin_lot`, `apply_waiting`, `start_due_saves`); the boundary « commands only »
//! of the main track (`apply_surface_writes` on `MAIN_TRACK`, no simulation) and the reads of
//! node 2; S2 (`apply_global_writes`, the lent state presenting `SettingsService` and
//! `SchedulerHandle`); `close_pass`, `give_back_version`, the changed sets put in force;
//! `free_released`, `service_storage`; then the scheduler's side: its topics and the facts it
//! gives back. Nothing else runs in a lot: the
//! drain of the journal and the rereading of the topology and of the energy are tasks of the
//! band `Service`, which a lot posts at its end, and the loop where it decides to sleep; the
//! journal wakes the loop asleep when a record comes (its armed wake), and a drain the scheduler
//! refused there is posted again after `engine.post_retry_us`, still without a lot.
//! No file is written on the path of a lot. The main track has a state of
//! commands without entities (`ServiceOnlyWorld`), not a world of the ECS: a host without a
//! simulation pays for no storage. A lot where nothing changes allocates nothing.

#[cfg(test)]
pub(crate) mod test_host;
#[cfg(test)]
mod tests;
mod world;

use core::any::{Any, TypeId};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering, fence};
use std::sync::{Arc, OnceLock};
use std::task::Wake;
use std::thread::Thread;
use std::time::Duration;

use t3dd_alloc::{PressureWatcher, pressure};
use t3dd_base::{
    MonotonicClock, NS_PER_MS, NS_PER_US, NanoDuration, Nanos, Rate, TickIndex, US_PER_SECOND,
};
use t3dd_collections::SequencedRing;
use t3dd_command::{
    BoundaryBudget, BoundaryInput, CallRecordEntry, CallSource, GlobalCommands, MAIN_TRACK,
    NoDocuments, PlayLimits, Registry, ServiceWaker, TrackCommands, WorldAccess, WorldRead,
    apply_global_writes, apply_surface_writes, boundary_read_count, play_boundary_reads,
};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::fact_names::{MEMORY_ALLOWED_BYTES, MEMORY_PRESSURE};
use t3dd_settings::{FactSet, FactValue, SettingSetDecl, SettingsEntry};
use t3dd_tasks::{
    Band, Scheduler, SchedulerHandle, TaskContext, TaskError, TaskKind, TaskPayload, TaskTraits,
};
use t3dd_topology::{CpuTopology, EnergyState, read_energy_state, read_topology};

pub use world::ServiceOnlyWorld;

use crate::boot::facts::{energy_facts, topology_facts};
use crate::engine_commands::StopAsk;
use crate::host::{HostState, rank_of};
use crate::settings::apply::{ChangedParts, SocleInForce, Targets};
use crate::settings::boundary::BOUNDARY_READER;
use crate::settings::command::{CommandPlaySettings, CommandSettings};
use crate::settings::foundation::{EngineSettings, LOT_BUDGET_US_HIGHEST, ServiceOnlySettings};
use crate::settings::memory::PRESSURE_READING_OFF;
use crate::settings::{memory_sets, resolved, task_sets};
use crate::tasks::{EnergyFollower, scheduler_config};

/// What wakes the loop: the registry, a task of the service, the end of the server, the stop.
/// A wake is a mark the loop takes before it sleeps, and an unpark: one that comes while the
/// loop decides to sleep is seen by its last look, or ends its park at once. The journal only
/// unparks it, raising no mark: the loop posts the drain where it decides to sleep, and runs no
/// lot for it.
pub struct LoopWaker {
    /// The thread that runs the loop, known at its first run: a host may be started on one
    /// thread and served on another.
    thread: OnceLock<Thread>,
    /// Woken since the loop last looked.
    woken: AtomicBool,
    /// The wakes of the registry, as the state of the host counts them: with `journal_wakes`,
    /// the one thing of that state it holds, so that nothing the registry holds holds the
    /// registry.
    wakes: Arc<AtomicU64>,
    /// The wakes of the journal, as the state of the host counts them.
    journal_wakes: Arc<AtomicU64>,
}

impl LoopWaker {
    /// The waker of a loop not run yet, whose wakes by the registry `state` counts.
    pub fn new(state: &HostState) -> Self {
        Self {
            thread: OnceLock::new(),
            woken: AtomicBool::new(false),
            wakes: Arc::clone(&state.wakes),
            journal_wakes: Arc::clone(&state.journal_wakes),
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
        if let Some(thread) = self.thread.get() {
            thread.unpark();
        }
    }

    /// Whether a wake came since the last look, and forgets it.
    fn take(&self) -> bool {
        self.woken.swap(false, Ordering::AcqRel)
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

/// Whether a drain of the journal is posted and not ended: one relaxed load, for a reader that
/// tells a loop at rest from one whose drain is still on its way.
pub fn journal_drain_on_its_way() -> bool {
    DRAIN_POSTED.load(Ordering::Relaxed)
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
fn drain_journal(_context: &TaskContext<'_>, _payload: TaskPayload) {
    loop {
        let _drained = t3dd_journal::drain();
        DRAIN_POSTED.store(false, Ordering::Release);
        // Between the flag lowered and the last look at the rings: either this look sees the
        // mark of a record written meanwhile, or the writer's barrier comes after this one, and
        // the loop, woken by it or deciding to sleep after it (its arming's barrier then comes
        // after this one), finds the flag lowered and posts the drain.
        fence(Ordering::SeqCst);
        if !t3dd_journal::any_ring_pending() || DRAIN_POSTED.swap(true, Ordering::AcqRel) {
            return;
        }
    }
}

/// The task of the drain of the journal.
static JOURNAL_DRAIN: TaskKind = TaskKind {
    name: "engine.journal.drain",
    run: drain_journal,
};

/// What a rereading of the topology gives back: the topology and the energy read, or why the
/// topology could not be read.
type Reread = Result<(CpuTopology, EnergyState), String>;

/// Fixed (math): the microseconds in a second, in the width of a rate.
const US_PER_SECOND_32: u32 = {
    assert!(US_PER_SECOND <= u32::MAX as u64);
    US_PER_SECOND as u32
};

/// Fixed (structure): the rate of the longest lot `engine.service_only.lot_budget_us` admits,
/// its highest bound: the rate of a budget that gives none.
const SLOWEST_LOT_RATE: Rate = {
    assert!(LOT_BUDGET_US_HIGHEST <= u32::MAX as u64);
    Rate::new_const(US_PER_SECOND_32, LOT_BUDGET_US_HIGHEST as u32)
};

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
        if id == TypeId::of::<SettingsService>() {
            f(&self.service);
            true
        } else if id == TypeId::of::<SchedulerHandle>() {
            f(&self.scheduler);
            true
        } else {
            false
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for Lent {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        if id == TypeId::of::<SettingsService>() {
            f(&mut self.service);
            true
        } else if id == TypeId::of::<SchedulerHandle>() {
            f(&mut self.scheduler);
            true
        } else {
            false
        }
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Where a topology read again stands on its way to the scheduler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopologyWait {
    /// None waits.
    None,
    /// Its facts wait to be pushed to the registry.
    Facts,
    /// Its facts are pushed: the next pass resolves them, then the scheduler takes it.
    Pass,
    /// Facts the pass left waiting to settle (`setting.fact_settle_ms`): it waits with them,
    /// without running the loop, which their due wakes.
    Settling,
    /// The scheduler refused the configuration that held it: it is given again at the next
    /// pass that changes a set.
    Refused,
}

/// Disarms the wake of the journal when dropped: on the way out of the loop, a return as an
/// unwinding. Nothing to hold, nothing to allocate.
struct DisarmOnExit;

impl Drop for DisarmOnExit {
    fn drop(&mut self) {
        t3dd_journal::disarm_idle_wake();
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

/// The loop of a host without a track, and everything a lot works on.
pub struct ServiceOnlyLoop {
    pub(crate) commands: Arc<Registry>,
    pub(crate) lent: Lent,
    pub(crate) world: ServiceOnlyWorld,
    pub(crate) main: TrackCommands,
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
    /// The cause of the stop the loop took, if it ended on one (`stop_taken`).
    pub(crate) stopped_by: Option<crate::ExitCause>,
    pub(crate) clock: MonotonicClock,
    pub(crate) waker: Arc<LoopWaker>,
    pub(crate) upkeep: crate::tasks::upkeep::SchedulerUpkeep,
    pub(crate) energy: EnergyFollower,
    pub(crate) pressure: PressureWatcher,
    pub(crate) next_pressure: Option<Nanos>,
    pub(crate) socle: SocleInForce,
    pub(crate) scheduler: Arc<Scheduler>,
    pub(crate) topology: CpuTopology,
    pub(crate) resolution_ns: u64,
    pub(crate) state: Arc<HostState>,
    pub(crate) host_sets: &'static [&'static SettingSetDecl],
    /// The facts a lot gathers for the registry: none when nothing changed.
    pub(crate) pending_facts: Option<FactSet>,
    /// Whether the files of the player that wait are written now, their delay ended: the
    /// stop.
    pub(crate) flush: bool,
    /// The end of the wait of the stop for the files of the player
    /// (`engine.stop.user_files_budget_ms`): a due of the loop, which sleeps until it.
    pub(crate) stop_due: Option<Nanos>,
    /// Whether a lot applied a call or changed a set since the last reading of the pressure.
    pub(crate) active_since_poll: bool,
    /// The rereading of the topology posted and not taken yet.
    pub(crate) reread: Option<Arc<OnceLock<Reread>>>,
    /// The topology read again, until the scheduler takes it: `topology` stays the one it runs
    /// on.
    pub(crate) topology_read: Option<CpuTopology>,
    /// Where the topology read again stands on its way to the scheduler.
    pub(crate) topology_waits: TopologyWait,
}

/// Fixed (structure): a lot that applied no call.
const NO_CALL: u32 = 0;
/// Fixed (structure): the reads of a boundary are played from the first.
const FIRST_READ: u32 = 0;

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
        let deadline = Nanos(now.0.saturating_add(self.lot_budget.0));
        let service = &mut self.lent.service;
        service.begin_lot(now, &self.commands);
        service.apply_waiting();
        let saves_due = if self.flush { Nanos(u64::MAX) } else { now };
        service.start_due_saves(&self.commands, &mut self.saves, saves_due);
        let boundary = apply_surface_writes(
            &self.commands,
            BoundaryInput {
                world: &mut self.world,
                steps: &mut self.history,
                tick: TickIndex(self.tick),
                // Each lot is a step of the commands of the main track: the ranks of its calls
                // start again at each lot, as they did.
                opens_step: true,
                track: MAIN_TRACK,
                budget: self.budget,
                play_limits: self.play,
                commands: &mut self.main,
                hook: None,
            },
        );
        // Every read that waits in the table, those a former lot left at the end of its budget
        // with those of this boundary: none waits for a read new to it.
        let waiting = boundary_read_count(&self.world);
        let reads = play_boundary_reads(&self.commands, &self.world, FIRST_READ..waiting, deadline);
        self.reads_left = reads.left > 0;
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
        let applied = boundary.applied.saturating_add(global.applied);
        self.active_since_poll |= changed || applied != NO_CALL;
        self.serve_scheduler();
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
        for (set, _fields, values) in registry.changed_sets() {
            parts.mark(set);
            if let Some(rank) = rank_of(self.host_sets, set)
                && let Some(follower) = self.state.followers.get(rank).and_then(|slot| slot.get())
            {
                follower(values);
            }
        }
        let mut memory = None;
        // The configuration given now holds the topology read again once its facts are
        // resolved: never before.
        let gives_read = parts.scheduler && self.topology_read_ready();
        if parts.foundation_changed() {
            let topology = match &self.topology_read {
                Some(read) if gives_read => read,
                _ => &self.topology,
            };
            let applied = self.socle.apply_changed(
                registry,
                Targets {
                    commands: &self.commands,
                    scheduler: &self.scheduler,
                    topology,
                    pressure: &mut self.pressure,
                    resolution_ns: self.resolution_ns,
                },
                parts,
            );
            memory = applied.memory;
            match applied.scheduler {
                Ok(()) if gives_read => self.topology_taken(),
                Ok(()) => {}
                Err(refused) => {
                    t3dd_journal::journal!(
                        warn,
                        "engine",
                        "the scheduler kept its configuration: {}",
                        refused.to_string()
                    );
                    if gives_read {
                        self.topology_waits = TopologyWait::Refused;
                    }
                }
            }
        }
        if parts.service_loop {
            self.follow_loop_settings();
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

    /// The loop's own settings, read again after a change: the budget of a lot, the budget of
    /// the boundary and the bounds of the main track.
    fn follow_loop_settings(&mut self) {
        let registry = self.lent.service.registry();
        let own = resolved::<ServiceOnlySettings>(registry, ServiceOnlySettings::DECL);
        self.lot_budget = Self::duration_of_us(own.lot_budget_us);
        self.drain_retry = Self::duration_of_us(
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
        self.energy
            .follow(&self.scheduler, self.lent.service.registry().facts());
        if self.scheduler.take_reread_request() {
            self.post_reread();
        }
        if self.reread_ended() {
            self.take_reread();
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
                _ if self.topology_waits == TopologyWait::Facts => {
                    self.topology_waits = TopologyWait::Pass;
                }
                _ => {}
            }
        }
    }

    /// Whether the topology read again goes to the scheduler with the configuration built now:
    /// its facts pushed, none left waiting to settle.
    fn topology_read_ready(&self) -> bool {
        matches!(
            self.topology_waits,
            TopologyWait::Pass | TopologyWait::Settling | TopologyWait::Refused
        ) && self.lent.service.registry().next_fact_due().is_none()
    }

    /// The scheduler took the topology read again: it runs on it.
    fn topology_taken(&mut self) {
        if let Some(read) = self.topology_read.take() {
            self.topology = read;
        }
        self.topology_waits = TopologyWait::None;
    }

    /// Gives the scheduler the topology read again, the pass of its facts over: its
    /// configuration built on the values they resolved. While facts settle, it waits with
    /// them; refused, it waits for a pass that changes a set without giving it (`retry`). Nothing
    /// when a changed set of the scheduler gave it already.
    fn apply_topology_read(&mut self, retry: bool) {
        let tries = match self.topology_waits {
            TopologyWait::Pass | TopologyWait::Settling => true,
            TopologyWait::Refused => retry,
            TopologyWait::None | TopologyWait::Facts => false,
        };
        if !tries {
            return;
        }
        if !self.topology_read_ready() {
            self.topology_waits = TopologyWait::Settling;
            return;
        }
        let Some(read) = &self.topology_read else {
            self.topology_waits = TopologyWait::None;
            return;
        };
        let registry = self.lent.service.registry();
        let config = scheduler_config(registry, &memory_sets(registry), self.resolution_ns);
        match self.scheduler.apply(&config, read) {
            Ok(_) => self.topology_taken(),
            Err(refused) => {
                t3dd_journal::journal!(
                    warn,
                    "engine",
                    "the scheduler kept its topology: {}",
                    refused.to_string()
                );
                self.topology_waits = TopologyWait::Refused;
            }
        }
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

    /// Posts the rereading of the topology and of the energy that `task.topology.reread`
    /// asked, as a task of the band `Service` that blocks in the system: it gives back what it
    /// read, and wakes the loop.
    fn post_reread(&mut self) {
        if self.reread.is_some() {
            return;
        }
        let slot = Arc::new(OnceLock::new());
        let (filled, waker) = (Arc::clone(&slot), Arc::clone(&self.waker));
        let (line, page) = (self.topology.line_bytes(), self.topology.page_bytes());
        let ratio = task_sets(self.lent.service.registry())
            .topology
            .same_level_ratio;
        let posted = self.scheduler.spawn_boxed(
            Band::Service,
            TaskTraits {
                blocking: true,
                ..TaskTraits::default()
            },
            Box::new(move |_context| {
                let read = read_topology(line, page, ratio)
                    .map(|topology| (topology, read_energy_state()))
                    .map_err(|refused| refused.to_string());
                let _first = filled.set(read);
                // Given back before the wake: the loop finds the result its own.
                drop(filled);
                waker.wake();
            }),
        );
        match posted {
            Ok(_) => self.reread = Some(slot),
            Err(refused) => t3dd_journal::journal!(
                warn,
                "engine",
                "the rereading of the topology was not posted: {}",
                refused.to_string()
            ),
        }
    }

    /// Whether the rereading posted has ended.
    fn reread_ended(&self) -> bool {
        self.reread
            .as_ref()
            .is_some_and(|slot| slot.get().is_some())
    }

    /// Takes what the rereading read: the facts that changed go to the registry, the scheduler
    /// takes the new topology. A topology that could not be read is said, and the old one kept.
    fn take_reread(&mut self) {
        let Some(slot) = self.reread.take() else {
            return;
        };
        let read = match Arc::try_unwrap(slot) {
            Ok(lock) => lock.into_inner(),
            Err(still_held) => {
                self.reread = Some(still_held);
                return;
            }
        };
        match read {
            Some(Ok((topology, energy))) => {
                let facts = self.pending_facts.get_or_insert_with(FactSet::new);
                topology_facts(facts, &topology);
                energy_facts(facts, &energy);
                // The scheduler takes it once the registry resolved its facts: the classes
                // its rules read (the workers of service) are those of the new topology.
                self.topology_read = Some(topology);
                self.topology_waits = TopologyWait::Facts;
            }
            Some(Err(why)) => t3dd_journal::journal!(
                warn,
                "engine",
                "the topology could not be read again, the one read before is kept: {}",
                why
            ),
            None => {}
        }
    }

    /// Reads the pressure and the allowed memory, pushes what changed, and says when to read
    /// again.
    fn poll_pressure(&mut self) {
        // At rest when no lot since the last reading applied a call or changed a set: the
        // interval then grows to its ceiling.
        let poll = self.pressure.poll(!self.active_since_poll);
        self.active_since_poll = false;
        let now = self.clock.now();
        self.next_pressure = poll.next_poll_ms.map(|ms| {
            Nanos(
                now.0
                    .saturating_add(u64::from(ms).saturating_mul(NS_PER_MS)),
            )
        });
        if poll.changed {
            self.pending_facts.get_or_insert_with(FactSet::new).set(
                MEMORY_PRESSURE,
                FactValue::Text(Box::from(pressure().as_str())),
            );
        }
        if poll.allowed_changed {
            self.socle.memory_facts.allowed_bytes = poll.allowed_bytes;
            self.pending_facts.get_or_insert_with(FactSet::new).set(
                MEMORY_ALLOWED_BYTES,
                FactValue::Unsigned(poll.allowed_bytes),
            );
        }
    }

    /// When the loop has work next, `None` when it has none until a wake.
    pub fn next_due(&self) -> Option<Nanos> {
        [
            self.lent.service.next_due(),
            self.next_pressure,
            self.stop_due,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// Whether work waits that a lot would serve now: a wake, the registry's global work, a
    /// due past, facts to push, a rereading ended. Records of the journal are no lot's work:
    /// their drain is posted where the loop decides to sleep (`post_drain_at_rest`), and the
    /// due of a drain tried again is no due of a lot.
    fn has_work(&self) -> bool {
        self.waker.take()
            || self.commands.global_work()
            || self.reads_left
            || self.pending_facts.is_some()
            || self.topology_waits == TopologyWait::Pass
            || self.reread_ended()
            || self.next_due().is_some_and(|due| due <= self.clock.now())
    }

    /// When the loop wakes of itself from its sleep: its next due, or the due of a drain of the
    /// journal tried again, the nearer; `None` when only a wake ends its sleep.
    fn sleep_due(&self) -> Option<Nanos> {
        [self.next_due(), self.drain_retry_due]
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
            DrainPost::Refused => {
                Some(Nanos(self.clock.now().0.saturating_add(self.drain_retry.0)))
            }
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
        self.run_lots(done);
    }

    /// The lots and the rests of `run_until`, until `done` holds: it may hold at a return of
    /// the park with nothing to do, the wake still armed.
    fn run_lots(&mut self, done: &dyn Fn(&Self) -> bool) {
        let _runs_here = self.waker.thread.get_or_init(std::thread::current);
        loop {
            self.lot();
            // A stop asked is taken first: what ended the loop decides the code of the host.
            if self.stop_taken() || done(self) {
                return;
            }
            while !self.has_work() {
                if done(self) {
                    return;
                }
                // Asleep, the loop is woken by the journal's first record; the rings looked at
                // once more after the arming, a record written meanwhile is never missed: it
                // wakes the loop, or its drain is posted here.
                t3dd_journal::arm_idle_wake();
                self.post_drain_at_rest();
                if self.has_work() {
                    break;
                }
                self.state.asleep.store(true, Ordering::Release);
                match self.sleep_due() {
                    Some(due) => {
                        let wait = due.0.saturating_sub(self.clock.now().0);
                        std::thread::park_timeout(Duration::from_nanos(wait));
                    }
                    None => std::thread::park(),
                }
                self.state.asleep.store(false, Ordering::Release);
                if self.has_work() {
                    // Release: who reads this count (in acquire) reads the loop awake.
                    self.state.sleeps.fetch_add(1, Ordering::Release);
                    break;
                }
            }
        }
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

    /// The cause of the stop the loop took, if it ended on one: `engine.stop`, or a panic.
    pub(crate) fn stopped_by(&self) -> Option<crate::ExitCause> {
        self.stopped_by
    }

    /// From now on, the files of the player that wait are written at once, and the loop has a
    /// due at `deadline`, the end of the wait of the stop.
    pub fn flush_saves(&mut self, deadline: Nanos) {
        self.flush = true;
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

    /// Whether no file of the player is being written, and none waits that a flush has not
    /// tried once: written, or its write ended in failure.
    pub fn saves_settled(&self) -> bool {
        self.lent
            .service
            .user_saves()
            .iter()
            .all(|save| !save.writing && (!self.flush || save.due > self.clock.now()))
    }

    /// The waker of the loop.
    pub fn waker(&self) -> &Arc<LoopWaker> {
        &self.waker
    }

    /// The budget of the boundary of the main track and the bounds of node 1 in force.
    pub fn boundary(&self) -> (BoundaryBudget, PlayLimits) {
        (self.budget, self.play)
    }

    /// The duration of `us` microseconds: a lot, or the delay of a drain tried again.
    pub fn duration_of_us(us: u64) -> NanoDuration {
        NanoDuration(us.saturating_mul(NS_PER_US))
    }

    /// When the pressure is read next; `None` when its reading is off.
    pub fn next_pressure_reading(&self) -> Option<Nanos> {
        self.next_pressure
    }
}

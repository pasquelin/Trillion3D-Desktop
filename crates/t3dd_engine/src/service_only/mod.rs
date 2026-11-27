//! The service loop of a host without a track (docs/design/core.md amendment 25 point 7): on
//! the thread of the facade, it runs a lot when the registry wakes it, when an operation of
//! storage was answered, or at its next due (the settings, the reading of the pressure), and
//! sleeps otherwise: no wait that spins, no wake that serves nothing (D16).
//!
//! A lot: S1 (`begin_lot`, `apply_waiting`, `start_due_saves`); the boundary « commands only »
//! of the main track (`apply_surface_writes` on `MAIN_TRACK`, no simulation) and the reads of
//! node 2; S2 (`apply_global_writes`, the lent state presenting `SettingsService` and
//! `SchedulerHandle`); `close_pass`, `give_back_version`, the changed sets put in force;
//! `free_released`, `service_storage`; then the scheduler's side: its topics, its request of a
//! rereading of the topology, the facts it gives back. The main track has a state of commands
//! without entities (`ServiceOnlyWorld`), not a world of the ECS: a host without a simulation
//! pays for no storage. A lot where nothing changes allocates nothing.

mod world;

use core::any::{Any, TypeId};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::Thread;
use std::time::Duration;

use t3dd_alloc::{PressureWatcher, pressure};
use t3dd_base::{IdSource, MonotonicClock, NS_PER_MS, NS_PER_US, NanoDuration, Nanos, TickIndex};
use t3dd_collections::SequencedRing;
use t3dd_command::{
    BoundaryBudget, BoundaryInput, CallRecordEntry, CallSource, Envelope, GlobalInput, MAIN_TRACK,
    NoDocuments, PlayLimits, Registry, ServiceWaker, TrackCommands, WorldAccess, WorldRead,
    apply_global_writes, apply_surface_writes, play_boundary_reads,
};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{FactSet, FactValue, SettingSetDecl, SettingsEntry};
use t3dd_tasks::{Scheduler, SchedulerHandle, TaskEvents, ThrottleEvents};
use t3dd_topology::{CpuTopology, read_energy_state};

pub use world::ServiceOnlyWorld;

use crate::boot::facts::{ALLOWED, available_total, levels_of};
use crate::host::HostState;
use crate::settings::apply::{ChangedParts, SocleInForce, Targets};
use crate::tasks::{EnergyFollower, SchedulerFacts};

/// Fixed (format): the number of the local source by which the service calls
/// `setting.user.save`; the source of the agent of the server follows it.
pub const SAVES_SOURCE: u32 = 1;

/// What wakes the loop: the registry when global work comes, the end of the server, the stop.
pub struct LoopWaker {
    /// The thread that runs the loop, known at its first run: a host may be started on one
    /// thread and served on another.
    thread: OnceLock<Thread>,
    /// Woken since the loop last looked.
    woken: AtomicBool,
    /// The state of the host, which counts the wakes.
    state: Arc<HostState>,
}

impl LoopWaker {
    /// The waker of a loop not run yet.
    pub fn new(state: Arc<HostState>) -> Self {
        Self {
            thread: OnceLock::new(),
            woken: AtomicBool::new(false),
            state,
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

    /// Whether a wake came since the last look, and forgets it.
    fn take(&self) -> bool {
        self.woken.swap(false, Ordering::AcqRel)
    }
}

/// The waker the registry holds: the loop's, shared.
pub struct RegistryWaker(pub Arc<LoopWaker>);

impl ServiceWaker for RegistryWaker {
    fn wake(&self) {
        self.0.state.wakes.fetch_add(1, Ordering::Relaxed);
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
    pub(crate) waiting: VecDeque<Box<Envelope>>,
    pub(crate) ids: IdSource,
    pub(crate) record: Option<SequencedRing<CallRecordEntry>>,
    pub(crate) saves: CallSource,
    pub(crate) budget: BoundaryBudget,
    pub(crate) play: PlayLimits,
    pub(crate) lot_budget: NanoDuration,
    pub(crate) clock: MonotonicClock,
    pub(crate) waker: Arc<LoopWaker>,
    pub(crate) throttle: ThrottleEvents,
    pub(crate) task_events: TaskEvents,
    pub(crate) facts: SchedulerFacts,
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
    /// Whether a lot applied a call or changed a set since the last reading of the pressure.
    pub(crate) active_since_poll: bool,
}

/// A duration of microseconds as nanoseconds.
fn micros(us: u64) -> NanoDuration {
    NanoDuration(us.saturating_mul(NS_PER_US))
}

impl ServiceOnlyLoop {
    /// The budget of a lot, `engine.service_only.lot_budget_us`.
    pub fn lot_budget(&self) -> NanoDuration {
        self.lot_budget
    }

    /// One lot. Nothing allocates when nothing changes.
    pub fn lot(&mut self) -> LotReport {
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
                track: MAIN_TRACK,
                budget: self.budget,
                play_limits: self.play,
                commands: &mut self.main,
            },
        );
        let _reads = play_boundary_reads(&self.commands, &self.world, 0..boundary.reads, deadline);
        let global = apply_global_writes(
            &self.commands,
            GlobalInput {
                lent: &mut self.lent,
                steps: &mut self.history,
                tick: TickIndex(self.tick),
                waiting: &mut self.waiting,
                ids: &mut self.ids,
                record: self.record.as_mut(),
                deadline,
            },
        );
        self.tick += 1;
        let service = &mut self.lent.service;
        if let Some(version) = service.close_pass(&self.commands) {
            service.give_back_version(version);
        }
        let changed = !service.take_changed_sets().is_empty();
        if changed {
            self.put_changes_in_force();
        }
        self.lent.service.free_released();
        let _woken = self.commands.service_storage();
        let applied = boundary.applied.saturating_add(global.applied);
        self.active_since_poll |= changed || applied != u32::MIN;
        self.serve_scheduler();
        // The journal is a task of the service: its rings drained when they hold records.
        if t3dd_journal::any_ring_pending() {
            let _drained = t3dd_journal::drain();
        }
        self.state.lots.fetch_add(1, Ordering::Relaxed);
        LotReport { changed, applied }
    }

    /// The sets a pass changed, put in force: the foundation, the scheduler, the sets of the
    /// program followed. Off any frame.
    fn put_changes_in_force(&mut self) {
        self.state.changed_lots.fetch_add(1, Ordering::Relaxed);
        let registry = self.lent.service.registry();
        let mut parts = ChangedParts::default();
        for (set, _fields, values) in registry.changed_sets() {
            parts.mark(set);
            if let Some(rank) = self
                .host_sets
                .iter()
                .position(|held| core::ptr::eq(*held, set))
                && let Some(follower) = self.state.followers.get(rank).and_then(|slot| slot.get())
            {
                follower(values);
            }
        }
        if parts.any() {
            // A refusal of the scheduler keeps it as it ran; the registry checked the values.
            let _kept = self.socle.apply_changed(
                registry,
                Targets {
                    commands: &self.commands,
                    scheduler: &self.scheduler,
                    topology: &self.topology,
                    pressure: &mut self.pressure,
                    resolution_ns: self.resolution_ns,
                },
                parts,
            );
        }
    }

    /// The scheduler's side of a lot: its topics, the facts it gives back, a rereading of the
    /// topology asked, the reading of the pressure when due.
    fn serve_scheduler(&mut self) {
        let reading = self.scheduler.throttle_reading();
        let _told = self.throttle.observe(&self.commands, &reading);
        let _emitted = self.task_events.observe(&self.commands, &self.scheduler);
        self.facts.changed(&reading, &mut self.pending_facts);
        self.energy
            .follow(&self.scheduler, self.lent.service.registry().facts());
        if self.scheduler.take_reread_request() {
            self.reread_topology();
        }
        if self
            .next_pressure
            .is_some_and(|due| due <= self.clock.now())
        {
            self.poll_pressure();
        }
        if let Some(facts) = self.pending_facts.take() {
            // Full, the facts wait for the next lot: nothing is lost.
            if let Err(SettingsEntry::Facts(back)) =
                self.lent.service.push(SettingsEntry::Facts(facts))
            {
                self.pending_facts = Some(back);
            }
        }
    }

    /// Reads the topology and the energy again, as `task.topology.reread` asks: the facts that
    /// changed go to the registry, the scheduler takes the new topology.
    fn reread_topology(&mut self) {
        let ratio = crate::settings::task_sets(self.lent.service.registry())
            .topology
            .same_level_ratio;
        if let Ok(topology) = t3dd_topology::read_topology(
            self.topology.line_bytes(),
            self.topology.page_bytes(),
            ratio,
        ) {
            let facts = self.pending_facts.get_or_insert_with(FactSet::new);
            facts.set(crate::boot::facts::LEVELS, levels_of(&topology));
            facts.set(
                "cpu.allowed_units",
                FactValue::Unsigned(available_total(&topology)),
            );
            facts.set(
                "cpu.available_total",
                FactValue::Unsigned(available_total(&topology)),
            );
            crate::boot::facts::energy_facts(facts, &read_energy_state());
            let config = crate::tasks::scheduler_config(
                self.lent.service.registry(),
                &crate::settings::memory_sets(self.lent.service.registry()),
                &crate::settings::command_sets(self.lent.service.registry()),
                self.resolution_ns,
            );
            let _kept = self.scheduler.apply(&config, &topology);
            self.topology = topology;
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
                "memory.pressure",
                FactValue::Text(Box::from(pressure().as_str())),
            );
        }
        if poll.allowed_changed {
            self.socle.memory_facts.allowed_bytes = poll.allowed_bytes;
            self.pending_facts
                .get_or_insert_with(FactSet::new)
                .set(ALLOWED, FactValue::Unsigned(poll.allowed_bytes));
        }
    }

    /// When the loop has work next, `None` when it has none until a wake.
    pub fn next_due(&self) -> Option<Nanos> {
        match (self.lent.service.next_due(), self.next_pressure) {
            (Some(settings), Some(pressure)) => Some(settings.min(pressure)),
            (settings, pressure) => settings.or(pressure),
        }
    }

    /// Whether work waits that a lot would serve now: a wake, the registry's global work, a
    /// due past, facts to push.
    fn has_work(&self) -> bool {
        self.waker.take()
            || self.commands.global_work()
            || self.pending_facts.is_some()
            || self.next_due().is_some_and(|due| due <= self.clock.now())
    }

    /// Runs lots until `done` holds after a lot, asleep between two when no work waits: the
    /// thread parks until a wake or its next due, never on a delay of its own.
    pub fn run_until(&mut self, done: &dyn Fn(&Self) -> bool) {
        let _runs_here = self.waker.thread.get_or_init(std::thread::current);
        loop {
            self.lot();
            if done(self) {
                return;
            }
            while !self.has_work() {
                if done(self) {
                    return;
                }
                self.state.sleeps.fetch_add(1, Ordering::Relaxed);
                match self.next_due() {
                    Some(due) => {
                        let wait = due.0.saturating_sub(self.clock.now().0);
                        std::thread::park_timeout(Duration::from_nanos(wait));
                    }
                    None => std::thread::park(),
                }
            }
        }
    }

    /// From now on, the files of the player that wait are written at once: the stop.
    pub fn flush_saves(&mut self) {
        self.flush = true;
        self.waker.wake();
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

    /// The step a lot's budget stands for, in microseconds.
    pub fn lot_budget_us(us: u64) -> NanoDuration {
        micros(us)
    }
}

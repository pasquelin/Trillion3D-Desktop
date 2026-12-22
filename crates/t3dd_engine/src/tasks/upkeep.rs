//! What every host serves of its scheduler, written once (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 30
//! point 2 (b)): the topics of its state and of its throttling told to the registry of the
//! commands, the facts it gives back (`cpu.throttled`, `cpu.level_ratio`), and the rereading of
//! its topology (`task.topology.reread`), whose topology goes to the scheduler once the
//! registry resolved its facts. The loop of a host without a track serves it at each of its
//! lots; a host with a conductor, by the task of its pump (`engine.scheduler_upkeep`), off the
//! image, the topology read given by node S3 and the job of `task.*` (point 2 (c)).

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::Thread;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_collections::BoundedQueue;
use t3dd_command::Registry;
use t3dd_frame::conductor::WakeHandle;
use t3dd_module::{ModuleBoard, ModuleDemand};
use t3dd_settings::{FactSet, SettingsRegistry, fact_names};
use t3dd_tasks::{
    Band, HostWake, Scheduler, SchedulerConfig, SchedulerControl, TaskContext, TaskError,
    TaskEvents, TaskKind, TaskPayload, TaskTraits, ThrottleEvents, WORKER_PANIC_FAMILY,
    WORKER_PANIC_HEAD, WORKER_PANIC_ORIGIN, WORKER_PANIC_PLACE,
};
use t3dd_topology::{CpuTopology, EnergyState, read_energy_state, read_topology};

use super::{SchedulerFacts, scheduler_config};
use crate::boot::facts::{LevelsGiven, energy_facts, frame_worker_facts, read_topology_facts};
use crate::boot::limits::say_quota;
use crate::boot::over_given;
use crate::settings::{memory_sets, task_sets};

/// What a rereading of the topology gives back: the topology and the energy read, or why the
/// topology could not be read.
pub(crate) type Reread = Result<(CpuTopology, EnergyState), String>;

/// Where a topology read again stands on its way to the scheduler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TopologyWait {
    /// None waits.
    None,
    /// Its facts wait to be pushed to the registry.
    Facts,
    /// Its facts are pushed: the next pass resolves them, then the scheduler takes it.
    Pass,
    /// Facts the pass left waiting to settle (`setting.fact_settle_ms`): it waits with them,
    /// without running a lot, which their due wakes.
    Settling,
    /// The scheduler refused the configuration that held it: it is given again at the next
    /// pass that changes a set.
    Refused,
    /// In a host with a conductor, the pass of its facts over: the job of `task.*` gives it to
    /// the scheduler, with the configuration node S3 built on the values they resolved.
    Given,
}

t3dd_base::define_choice_table!(pub(crate) TopologyWait {
    None,
    Facts,
    Pass,
    Settling,
    Refused,
    Given
} read byte);

impl TopologyWait {
    /// The state of `word`; `None` for a word no state writes.
    fn of_word(word: u8) -> Self {
        Self::from_byte(word).unwrap_or(Self::None)
    }

    /// Whether the topology read again goes to the scheduler with a configuration built now:
    /// its facts pushed, and `settled`, none left waiting to settle (`next_fact_due()` empty).
    pub(crate) fn ready(self, settled: bool) -> bool {
        matches!(self, Self::Pass | Self::Settling | Self::Refused) && settled
    }
}

/// The state of what a host serves of its scheduler: its topics and the facts it gives back,
/// and the rereading of its topology.
pub(crate) struct SchedulerUpkeep {
    throttle: ThrottleEvents,
    task_events: TaskEvents,
    facts: SchedulerFacts,
    /// The topology the scheduler runs on.
    pub(crate) topology: CpuTopology,
    /// The rereading of the topology posted and not taken yet.
    pub(crate) reread: Option<Arc<OnceLock<Reread>>>,
    /// The topology read again, until the scheduler takes it: `topology` stays the one it runs
    /// on.
    pub(crate) topology_read: Option<CpuTopology>,
    /// Where the topology read again stands on its way to the scheduler.
    pub(crate) topology_waits: TopologyWait,
}

/// The panics of the workers a host has read, kept by the one thread that owns the stop on
/// them: the facade of a host with a conductor, at each cycle of the conductor, or the loop of
/// a host without a track, at each lot; both a last time at the end of the stop, once the
/// scheduler stopped, the host with a conductor by the watch its source hands over before it is
/// let go (`FacadeServices::take_panic_watch`). The pump of the scheduler, at the lowest class of
/// the service, never reads them: under a load it may not run (decision of the maintainer of
/// 2026-12-10).
pub(crate) struct WorkerPanicWatch {
    /// The count of the panics that stop the engine read last.
    seen: core::cell::Cell<u64>,
}

impl WorkerPanicWatch {
    /// The watch of `scheduler`, from the panics that stop the engine counted so far.
    pub(crate) fn new(scheduler: &Scheduler) -> Self {
        Self {
            seen: core::cell::Cell::new(scheduler.stopping_worker_panic_count()),
        }
    }

    /// A panic of a worker that stops the engine, come since the last look, stops it in order
    /// (`stop_on_worker_panic`): one caught under `task.panic.on_system = stop`, whatever the
    /// rule in force now; one caught under `suspend` is never read here, even once the rule
    /// became `stop`. One atomic load when none came: no lock, no allocation.
    pub(crate) fn look(&self, commands: &Registry, scheduler: &Scheduler) {
        let mut seen = self.seen.get();
        let Some(words) = scheduler.stopping_worker_panic_since(&mut seen) else {
            return;
        };
        self.seen.set(seen);
        stop_on_worker_panic(commands, &words);
    }
}

/// A panic of a worker caught under `task.panic.on_system = stop` stops the engine in order,
/// its words those of `task.worker_panicked`.
fn stop_on_worker_panic(commands: &Registry, words: &t3dd_command::EventPayload) {
    crate::engine_commands::stop_on_panic(
        commands,
        crate::engine_commands::PanicSource::Worker,
        [
            words[WORKER_PANIC_FAMILY],
            words[WORKER_PANIC_PLACE],
            words[WORKER_PANIC_ORIGIN],
            words[WORKER_PANIC_HEAD],
        ],
    );
}

impl SchedulerUpkeep {
    /// The upkeep of `scheduler`, which runs on `topology`, its topics declared in `commands`.
    pub(crate) fn new(commands: &Registry, scheduler: &Scheduler, topology: CpuTopology) -> Self {
        Self {
            throttle: ThrottleEvents::new(commands),
            task_events: TaskEvents::new(commands, scheduler),
            facts: SchedulerFacts::default(),
            topology,
            reread: None,
            topology_read: None,
            topology_waits: TopologyWait::None,
        }
    }

    /// One pass: the reading of the throttling, the topics told (`task.worker_panicked`
    /// among them: the stop on a panic is `WorkerPanicWatch`'s), the facts that changed into
    /// `out`. Takes the lock of the reading of the scheduler: never on the thread of an image.
    pub(crate) fn serve(
        &mut self,
        commands: &Registry,
        scheduler: &Scheduler,
        out: &mut Option<FactSet>,
    ) {
        let reading = scheduler.throttle_reading();
        let _told = self.throttle.observe(commands, &reading);
        let _emitted = self.task_events.observe(commands, scheduler);
        let (throttled, level_ratio) = (self.facts.throttled, self.facts.level_ratio);
        self.facts.changed(&reading, out);
        journal_changes(
            (throttled, level_ratio),
            (self.facts.throttled, self.facts.level_ratio),
        );
    }

    /// Posts the rereading of the topology and of the energy that `task.topology.reread` asked,
    /// two cores of one level within `ratio`, as a task of the band `Service` that blocks in the
    /// system: it gives back what it read, then calls `woken`. Nothing while one is posted.
    pub(crate) fn post_reread(
        &mut self,
        scheduler: &Scheduler,
        ratio: f64,
        woken: impl FnOnce() + Send + 'static,
    ) {
        if self.reread.is_some() {
            return;
        }
        let slot = Arc::new(OnceLock::new());
        let filled = Arc::clone(&slot);
        let (line, page) = (self.topology.line_bytes(), self.topology.page_bytes());
        #[cfg(test)]
        let trial = TRIAL_READ.locked().take();
        let posted = scheduler.spawn_boxed(
            Band::Service,
            TaskTraits {
                blocking: true,
                ..TaskTraits::default()
            },
            Box::new(move |_context| {
                #[cfg(test)]
                let read = match trial {
                    Some(topology) => Ok(topology),
                    None => read_topology(line, page, ratio),
                };
                #[cfg(not(test))]
                let read = read_topology(line, page, ratio);
                let read = read
                    .map(|topology| (topology, read_energy_state()))
                    .map_err(|refused| refused.to_string());
                let _first = filled.set(read);
                // Given back before the wake: who is woken finds the result its own.
                drop(filled);
                woken();
            }),
        );
        match posted {
            Ok(_) => self.reread = Some(slot),
            Err(refused) => t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the rereading of the topology was not posted: {}",
                refused.to_string()
            ),
        }
    }

    /// Whether the rereading posted has ended.
    pub(crate) fn reread_ended(&self) -> bool {
        self.reread
            .as_ref()
            .is_some_and(|slot| slot.get().is_some())
    }

    /// Takes what the rereading read: its facts into `out`, the topology kept until the
    /// registry resolved them (`TopologyWait::Facts`). A topology that could not be read is
    /// said, and the old one kept.
    pub(crate) fn take_reread(&mut self, out: &mut Option<FactSet>) {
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
                let facts = out.get_or_insert_with(FactSet::new);
                read_topology_facts(facts, &topology);
                energy_facts(facts, &energy);
                say_quota(
                    self.topology_read.as_ref().unwrap_or(&self.topology),
                    &topology,
                );
                // The scheduler takes it once the registry resolved its facts: the classes
                // its rules read (the workers of service) are those of the new topology.
                self.topology_read = Some(topology);
                self.topology_waits = TopologyWait::Facts;
            }
            Some(Err(why)) => t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the topology could not be read again, the one read before is kept: {}",
                why
            ),
            None => {}
        }
    }

    /// The facts of the rereading were pushed to the registry: its next pass resolves them.
    pub(crate) fn facts_pushed(&mut self) {
        if self.topology_waits == TopologyWait::Facts {
            self.topology_waits = TopologyWait::Pass;
        }
    }

    /// The scheduler took the topology read again: it runs on it.
    pub(crate) fn topology_taken(&mut self) {
        if let Some(read) = self.topology_read.take() {
            self.topology = read;
        }
        self.topology_waits = TopologyWait::None;
    }

    /// Gives the scheduler the topology read again by `apply`, the pass of its facts over and
    /// `settled`, none left waiting to settle. While facts settle, it waits with them; refused,
    /// it waits for a pass that changes a set without giving it (`retry`).
    pub(crate) fn apply_topology_read(
        &mut self,
        retry: bool,
        settled: bool,
        apply: impl FnOnce(&CpuTopology) -> Result<(), TaskError>,
    ) {
        let tries = match self.topology_waits {
            TopologyWait::Pass | TopologyWait::Settling => true,
            TopologyWait::Refused => retry,
            TopologyWait::None | TopologyWait::Facts | TopologyWait::Given => false,
        };
        if !tries {
            return;
        }
        if !self.topology_waits.ready(settled) {
            self.topology_waits = TopologyWait::Settling;
            return;
        }
        let Some(read) = &self.topology_read else {
            self.topology_waits = TopologyWait::None;
            return;
        };
        match apply(read) {
            Ok(()) => self.topology_taken(),
            Err(refused) => {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the scheduler kept its topology: {}",
                    refused.to_string()
                );
                self.topology_waits = TopologyWait::Refused;
            }
        }
    }
}

/// Writes to the journal each fact of the scheduler that changed from `before` to `after`: the
/// registry publishes a version for it, which allocates, so that a change is named where it is
/// read (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 35 point 9). Nothing is written when nothing changed.
fn journal_changes(before: (Option<bool>, Option<f64>), after: (Option<bool>, Option<f64>)) {
    if after.0 != before.0 {
        t3dd_journal::journal!(
            info,
            t3dd_tasks::CHANNEL,
            t3dd_base::joined_text!(
                "the scheduler gives back the fact ",
                fact_names::CPU_THROTTLED,
                ": {}"
            ),
            match after.0 {
                Some(true) => "true",
                Some(false) => "false",
                None => "absent",
            }
        );
    }
    if after.1 != before.1 {
        match after.1 {
            Some(ratio) => t3dd_journal::journal!(
                info,
                t3dd_tasks::CHANNEL,
                t3dd_base::joined_text!(
                    "the scheduler gives back the fact ",
                    fact_names::CPU_LEVEL_RATIO,
                    ": {}"
                ),
                ratio
            ),
            None => t3dd_journal::journal!(
                info,
                t3dd_tasks::CHANNEL,
                t3dd_base::joined_text!(
                    "the scheduler gives back the fact ",
                    fact_names::CPU_LEVEL_RATIO,
                    ": absent"
                )
            ),
        }
    }
}

/// What the pump of a host with a conductor passes, without a lock: the facts it gives back to
/// node S3, the energy state node S3 deposits for it, the ratio of the levels node S3 resolved
/// for a rereading, the state of a rereading node S3 reads, and the wake of the conductor.
pub(crate) struct UpkeepOut {
    /// The facts the pump gave back, one place: node S3 takes them.
    facts: BoundedQueue<FactSet>,
    /// The facts wait for node S3.
    facts_waiting: AtomicBool,
    /// The energy state the facts gave, deposited by node S3, the last wins.
    energy: BoundedQueue<EnergyState>,
    /// `task.topology.same_level_ratio` as node S3 resolved it last, its bits.
    ratio: AtomicU64,
    /// Where the topology read again stands (`TopologyWait`, its word): the pump writes it,
    /// node S3 and the facade read it and move it on, the job of `task.*` ends it.
    topology_waits: AtomicU8,
    /// A rereading asked or ended waits for the pump: the facade asks a lot for it.
    reread_waits: AtomicBool,
    /// The board of the modules, which the pump raises when a topology read again goes to the
    /// scheduler without a pass.
    board: Arc<ModuleBoard>,
    /// Wakes the conductor when facts wait.
    wake: WakeHandle,
}

impl UpkeepOut {
    /// A passage that wakes the conductor by `wake`, the ratio of the levels `ratio`, `board`
    /// the board of the modules of the host.
    fn new(wake: WakeHandle, ratio: f64, board: Arc<ModuleBoard>) -> Self {
        Self {
            facts: BoundedQueue::new(NonZeroUsize::MIN),
            facts_waiting: AtomicBool::new(false),
            energy: BoundedQueue::new(NonZeroUsize::MIN),
            ratio: AtomicU64::new(ratio.to_bits()),
            topology_waits: AtomicU8::new(TopologyWait::None.byte()),
            reread_waits: AtomicBool::new(false),
            board,
            wake,
        }
    }

    /// Whether facts of the pump wait for node S3: one atomic word.
    pub(crate) fn facts_waiting(&self) -> bool {
        self.facts_waiting.load(Ordering::Acquire)
    }

    /// Adds to `into` the facts the pump gave back; those of a rereading taken are then on
    /// their way to the registry, which resolves them in the pass of this lot.
    pub(crate) fn take_facts(&self, into: &mut FactSet) {
        if !self.facts_waiting.swap(false, Ordering::AcqRel) {
            return;
        }
        if let Some(facts) = self.facts.pop() {
            for (name, value) in facts.iter() {
                into.set(name, value.clone());
            }
        }
        let _moved = self.move_topology(TopologyWait::Facts, TopologyWait::Pass);
    }

    /// Node S3 deposits the energy state the facts gave: passed to the scheduler by the next
    /// pass of the pump, the last wins.
    pub(crate) fn deposit_energy(&self, state: EnergyState) {
        crate::run::put_last(&self.energy, state);
    }

    /// Node S3 resolved `task.topology.same_level_ratio` to `ratio`: the next rereading reads
    /// with it.
    pub(crate) fn deposit_ratio(&self, ratio: f64) {
        self.ratio.store(ratio.to_bits(), Ordering::Relaxed);
    }

    /// Whether a rereading asked or ended waits for the pump: one atomic word.
    pub(crate) fn reread_waits(&self) -> bool {
        self.reread_waits.load(Ordering::Acquire)
    }

    /// A rereading was asked, or ended, facts wait in the pump, or an application of `task.*` ended,
    /// whose changes the pump tells: the conductor woken, the facade
    /// asks a lot, whose return posts the pump.
    fn wants_the_pump(&self) {
        self.reread_waits.store(true, Ordering::Release);
        self.wake.wake();
    }

    /// Takes the wait of a rereading that ended, before the pump is posted: whether one waited.
    pub(crate) fn take_reread_wait(&self) -> bool {
        self.reread_waits.swap(false, Ordering::AcqRel)
    }

    /// The post of the pump was refused: the rereading still asks a lot. A pump in flight takes
    /// it by its pass once more (`post_pump_by`).
    pub(crate) fn reread_still_waits(&self) {
        self.reread_waits.store(true, Ordering::Release);
    }

    /// Where the topology read again stands.
    fn topology_waits(&self) -> TopologyWait {
        TopologyWait::of_word(self.topology_waits.load(Ordering::Acquire))
    }

    /// Moves the topology read again from `from` to `to`; whether it stood at `from`.
    fn move_topology(&self, from: TopologyWait, to: TopologyWait) -> bool {
        self.topology_waits
            .compare_exchange(from.byte(), to.byte(), Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    /// Node S3, its pass over: the topology read again goes to the scheduler with the
    /// configuration built now when its facts are resolved and `settled`, none left waiting to
    /// settle (`next_fact_due()` empty); a refused one only with the configuration of a changed
    /// set (`changed_set`). While its facts settle, it waits with them. Whether the
    /// configuration built now holds it.
    pub(crate) fn topology_at_node(&self, settled: bool, changed_set: bool) -> bool {
        let waits = self.topology_waits();
        if waits == TopologyWait::Refused && !changed_set {
            return false;
        }
        if waits.ready(settled) {
            return self.move_topology(waits, TopologyWait::Given);
        }
        if waits == TopologyWait::Pass {
            let _moved = self.move_topology(TopologyWait::Pass, TopologyWait::Settling);
        }
        false
    }
}

/// What the task of the pump owns: held in a cell of the process, one conductor per process
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 25 point 205), which only the tasks of the scheduler, the start and the
/// stop take.
struct Pump {
    upkeep: SchedulerUpkeep,
    commands: Arc<Registry>,
    scheduler: Arc<Scheduler>,
    out: Arc<UpkeepOut>,
    /// Facts not given back yet: the place of the passage was full.
    pending: Option<FactSet>,
    /// The configuration the scheduler took last: a topology read again whose facts move
    /// nothing in the registry goes to the scheduler with it.
    in_force: SchedulerConfig,
    /// The unit of each frame worker, as `cpu.levels` says them last
    /// (`SchedulerControl::frame_worker_units`); `None` when the person gives frame workers in
    /// `cpu.levels` (one level given at least with `frame_workers` above 0, `LevelsGiven`): the
    /// pump never says the frame workers over them. Levels given without their frame workers
    /// are filled, on those levels.
    frame_units: Option<Vec<u16>>,
    /// The facts the person gives (`--fact`, a file of facts): they win over every fact the
    /// pump pushes, and the levels given without their frame workers stay the levels the frame
    /// workers are said on. A topology given is never read again (`Scheduler::close_rereads`).
    given: FactSet,
    /// The facts given that win over those the pump pushes: all of `given`, but `cpu.levels`
    /// when the person gives it without frame workers — the pump fills those levels itself
    /// (`frame_worker_facts`), and the levels given, their frame workers at 0, would undo it.
    pushed_under: FactSet,
}

/// The pump of the host that runs a conductor, while it runs.
static PUMP: Mutex<Option<Pump>> = Mutex::new(None);

/// A task of the pump is posted and has not ended.
static PUMP_POSTED: AtomicBool = AtomicBool::new(false);

/// A return of a lot found the pump in flight: the task in flight serves once more before it
/// ends, so that what came since its pass is not left for a lot that may not come.
static PUMP_AGAIN: AtomicBool = AtomicBool::new(false);

/// The stop waits for the task in flight: the task that lowers `PUMP_POSTED` wakes
/// `PUMP_STOPPER`.
static STOP_WAITS: AtomicBool = AtomicBool::new(false);

/// The thread of the stop that waits for the task in flight: taken by the stop and, only while
/// it waits, by the task that ends; never a thread of the frame.
static PUMP_STOPPER: Mutex<Option<Thread>> = Mutex::new(None);

/// For the tests: the next pass of the pump panics.
#[cfg(test)]
pub(crate) static PUMP_PANICS_ONCE: AtomicBool = AtomicBool::new(false);

/// The task of the pump.
pub(crate) static SCHEDULER_UPKEEP: TaskKind = TaskKind {
    name: "engine.scheduler_upkeep",
    run: pump,
};

/// What a host with a conductor gives its pump at the start.
pub(crate) struct PumpParts<'a> {
    /// The registry of the commands, whose topics the pump tells.
    pub(crate) commands: &'a Arc<Registry>,
    /// The scheduler the pump serves.
    pub(crate) scheduler: &'a Arc<Scheduler>,
    /// The registry of the settings, resolved and frozen.
    pub(crate) settings: &'a SettingsRegistry,
    /// The topology the scheduler started on.
    pub(crate) topology: CpuTopology,
    /// The fact `clock.resolution_ns`.
    pub(crate) resolution_ns: u64,
    /// The board of the modules of the host.
    pub(crate) board: Arc<ModuleBoard>,
    /// Wakes the conductor.
    pub(crate) wake: WakeHandle,
    /// The unit of each frame worker, as the start wrote them in `cpu.levels`; `None` when the
    /// person gives frame workers in `cpu.levels` (`LevelsGiven::WithFrameWorkers`), which win
    /// over them.
    pub(crate) frame_units: Option<Vec<u16>>,
    /// The facts the person gives (`--fact`, a file of facts), which win over every reading.
    pub(crate) given: FactSet,
}

/// Puts the pump of a host with a conductor in its cell, on the configuration and the ratio of
/// the levels the resolved values give, the post of its task forgotten (a host before in the
/// process may have left it raised); gives its passage.
pub(crate) fn start_pump(parts: PumpParts<'_>) -> Arc<UpkeepOut> {
    let PumpParts {
        commands,
        scheduler,
        settings,
        topology,
        resolution_ns,
        board,
        wake,
        frame_units,
        given,
    } = parts;
    let ratio = task_sets(settings).topology.same_level_ratio;
    let out = Arc::new(UpkeepOut::new(wake, ratio, board));
    // `task.topology.reread` asks the pump, at rest too; a panic of a worker that stops the
    // engine wakes the conductor, whose next cycle reads it (`WorkerPanicWatch`), and so does a
    // system resumed, whose track may sleep.
    let asked = Arc::clone(&out);
    let _taken = scheduler.set_host_waker(Box::new(move |why| match why {
        HostWake::RereadAsked => asked.wants_the_pump(),
        HostWake::WorkerPanicked | HostWake::SystemResumed => asked.wake.wake(),
    }));
    let upkeep = SchedulerUpkeep::new(commands, scheduler, topology);
    PUMP_POSTED.store(false, Ordering::Release);
    *PUMP.locked() = Some(Pump {
        upkeep,
        commands: Arc::clone(commands),
        scheduler: Arc::clone(scheduler),
        out: Arc::clone(&out),
        pending: None,
        in_force: scheduler_config(settings, &memory_sets(settings), resolution_ns),
        frame_units,
        pushed_under: pushed_under(&given),
        given,
    });
    out
}

/// Posts the task of the pump, unless one is in flight: a task of fixed payload, no allocation,
/// no lock. Whether a pass of the pump comes after this call (`post_pump_by`); refused, it is
/// tried at the next return of a lot.
pub(crate) fn post_pump(scheduler: &Scheduler) -> bool {
    post_pump_by(|| {
        scheduler
            .spawn_fixed(&SCHEDULER_UPKEEP, TaskPayload::default(), Band::Service)
            .is_ok()
    })
}

/// `post_pump`, the post made by `post`: whether a pass of the pump comes after this call — the
/// task posted now, or the one in flight, which passes once more (`PUMP_AGAIN`); `false` only
/// when `post` refused the task. A task in flight that waits for a worker never makes the caller
/// ask a lot for it: a lot would only find it in flight again, at each return.
pub(crate) fn post_pump_by(post: impl FnOnce() -> bool) -> bool {
    // Asked again before the exchange: a task in flight that lowers its flag after this
    // exchange reads the request (both in the one order of `SeqCst`).
    PUMP_AGAIN.store(true, Ordering::SeqCst);
    if PUMP_POSTED.swap(true, Ordering::SeqCst) {
        return true;
    }
    let posted = post();
    if !posted {
        // Refused: tried again at the next return of a lot.
        PUMP_POSTED.store(false, Ordering::Release);
    }
    posted
}

/// For the tests: the topology the next rereading reads, in place of the machine.
#[cfg(test)]
static TRIAL_READ: Mutex<Option<CpuTopology>> = Mutex::new(None);

/// For the tests: the next rereading reads `topology`, in place of the machine.
#[cfg(test)]
pub(crate) fn trial_next_read(topology: CpuTopology) {
    *TRIAL_READ.locked() = Some(topology);
}

/// For the tests: the topology the pump runs on, read again and refused by the scheduler.
#[cfg(test)]
pub(crate) fn trial_refused_read() {
    let mut cell = PUMP.locked();
    if let Some(pump) = cell.as_mut() {
        pump.upkeep.topology_read = Some(pump.upkeep.topology.clone());
        pump.out
            .topology_waits
            .store(TopologyWait::Refused.byte(), Ordering::Release);
    }
}

/// For the tests: a rereading ended that read the topology the pump runs on, the same machine,
/// taken by the pump; the fact `cpu.levels` it leaves to push, and the frame workers the pump
/// holds as said.
#[cfg(test)]
pub(crate) fn trial_same_machine_reread() -> Option<(t3dd_settings::FactValue, Option<Vec<u16>>)> {
    let mut cell = PUMP.locked();
    let pump = cell.as_mut()?;
    let read = Arc::new(OnceLock::new());
    let energy = EnergyState {
        low_power: None,
        thermal: None,
        absent: Vec::new(),
    };
    let _first = read.set(Ok((pump.upkeep.topology.clone(), energy)));
    pump.upkeep.reread = Some(read);
    pump.take_reread();
    let levels = pump.pending.as_ref()?.get(fact_names::CPU_LEVELS).clone();
    Some((levels, pump.frame_units.clone()))
}

/// For the tests: the frame workers of `cpu.levels` the pump holds to push, all levels
/// together, if it holds the fact; the facts it holds taken, as a pass of the pump takes them.
#[cfg(test)]
pub(crate) fn trial_take_frame_workers_pending() -> Option<u32> {
    let mut cell = PUMP.locked();
    let pending = cell.as_mut()?.pending.take()?;
    match pending.get(fact_names::CPU_LEVELS) {
        t3dd_settings::FactValue::Levels(levels) => {
            Some(levels.iter().map(|level| level.frame_workers).sum())
        }
        _ => None,
    }
}

/// For the tests: the topology the pump runs on, read again, its facts on their way through the
/// registry (`TopologyWait::Pass`): a real wait, not a refusal.
#[cfg(test)]
pub(crate) fn trial_waiting_read() {
    let mut cell = PUMP.locked();
    if let Some(pump) = cell.as_mut() {
        pump.upkeep.topology_read = Some(pump.upkeep.topology.clone());
        pump.out
            .topology_waits
            .store(TopologyWait::Pass.byte(), Ordering::Release);
    }
}

/// For the tests: a rereading refused, then another taken whose facts the pump has not pushed
/// yet (the passage full): the state in the pump `Facts`, the shared one still `Refused`.
#[cfg(test)]
pub(crate) fn trial_read_facts_after_a_refusal() {
    let mut cell = PUMP.locked();
    if let Some(pump) = cell.as_mut() {
        pump.upkeep.topology_read = Some(pump.upkeep.topology.clone());
        pump.upkeep.topology_waits = TopologyWait::Facts;
        pump.out
            .topology_waits
            .store(TopologyWait::Refused.byte(), Ordering::Release);
    }
}

/// For the tests: whether a topology read again waits, and where it stands.
#[cfg(test)]
pub(crate) fn read_waits() -> Option<(bool, TopologyWait)> {
    let cell = PUMP.locked();
    cell.as_ref().map(|pump| {
        (
            pump.upkeep.topology_read.is_some(),
            pump.out.topology_waits(),
        )
    })
}

/// Whether a task of the pump is in flight: for the tests.
#[cfg(test)]
pub(crate) fn pump_posted() -> bool {
    PUMP_POSTED.load(Ordering::Acquire)
}

/// The stop: the task in flight awaited — played here by `help` when no worker took it yet,
/// asleep otherwise until it ends (it holds the cell only while it runs) —, then the pump taken
/// from its cell and dropped, with its holds of the registry and of the scheduler.
pub(crate) fn stop_pump(help: &mut dyn FnMut() -> bool) {
    *PUMP_STOPPER.locked() = Some(std::thread::current());
    // `SeqCst` here and in `posted_ended`: either the task that lowers the flag after this store
    // reads that the stop waits and wakes it, or this load reads the flag lowered. A wake that
    // comes before the park is kept by the token of the thread.
    STOP_WAITS.store(true, Ordering::SeqCst);
    while PUMP_POSTED.load(Ordering::SeqCst) {
        // The task of the pump no worker took yet is played here; taken by a worker, it wakes
        // this thread as it ends.
        if !help() {
            std::thread::park();
        }
    }
    STOP_WAITS.store(false, Ordering::SeqCst);
    *PUMP_STOPPER.locked() = None;
    let _pump = PUMP.locked().take();
}

/// The stop when no thread plays the task of the pump posted (`task.service_workers` at 0 and
/// the conductor refused to play it): it is not awaited, said to the journal, its flag lowered
/// for the next host of the process; the pump taken from its cell and dropped. A task that runs
/// after all finds the cell empty, and only lowers the flag again.
pub(crate) fn stop_pump_unplayed() {
    if PUMP_POSTED.swap(false, Ordering::SeqCst) {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the task of the pump of the scheduler posted is not awaited at the stop: no thread plays the service"
        );
    }
    let _pump = PUMP.locked().take();
}

/// For the tests: the task of the pump taken as posted ends, as one that ran would.
#[cfg(test)]
pub(crate) fn trial_posted_ended() {
    posted_ended();
}

/// The task of the pump is no longer in flight: its flag lowered, then the stop woken when it
/// waits. One atomic load when no stop waits.
fn posted_ended() {
    PUMP_POSTED.store(false, Ordering::SeqCst);
    if STOP_WAITS.load(Ordering::SeqCst)
        && let Some(stopper) = PUMP_STOPPER.locked().as_ref()
    {
        stopper.unpark();
    }
}

/// Ends the post of the task of the pump when a pass unwinds: without it, the flag would stay
/// raised, no pump would be posted again and the stop would wait for ever.
struct PostedOnUnwind;

impl Drop for PostedOnUnwind {
    fn drop(&mut self) {
        if std::thread::panicking() {
            posted_ended();
        }
    }
}

/// The body of `SCHEDULER_UPKEEP`: the scheduler served, a rereading asked posted and one ended
/// taken, the energy deposited passed to it, the facts that changed given back to node S3, the
/// conductor woken for them.
fn pump(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    let _unwind = PostedOnUnwind;
    loop {
        PUMP_AGAIN.store(false, Ordering::SeqCst);
        {
            let mut cell = PUMP.locked();
            if let Some(pump) = cell.as_mut() {
                #[cfg(test)]
                assert!(
                    !PUMP_PANICS_ONCE.swap(false, Ordering::SeqCst),
                    "the trial pump panics"
                );
                pump.serve();
            }
        }
        posted_ended();
        // A return asked again during the pass, and no task took its place since: once more.
        if !PUMP_AGAIN.load(Ordering::SeqCst) || PUMP_POSTED.swap(true, Ordering::SeqCst) {
            return;
        }
    }
}

/// The facts given that win over those the pump pushes: `given`, without `cpu.levels` when it
/// gives the levels to fill (`LevelsGiven::to_fill`), which the pump writes with their frame
/// workers on those very levels.
fn pushed_under(given: &FactSet) -> FactSet {
    let fills = LevelsGiven::of(given).to_fill().is_some();
    let mut under = FactSet::new();
    for (name, value) in given.iter() {
        if !(fills && name == fact_names::CPU_LEVELS) {
            under.set(name, value.clone());
        }
    }
    under
}

impl Pump {
    /// The frame workers of each level told again in `cpu.levels` (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md amendment
    /// 49 point 3), once the scheduler took a plan, on the units `units` it gives them: when it
    /// placed them otherwise than the fact says — the facts of another machine read again say
    /// none, `take_reread` forgets them —, or when `retold`: the scheduler runs on another
    /// machine, whose levels are other ones. Nothing while a topology read again really waits
    /// for the scheduler — its facts not pushed yet, or on their way (`Facts`, `Pass`,
    /// `Settling`, `Given`): the application that takes it says them, on its levels; nor when the
    /// person gives frame workers in `cpu.levels`. A topology read again that the scheduler
    /// refused (`Refused`) may wait for ever: the frame workers are then said on the topology the
    /// scheduler runs on, over the levels of the facts read again, which the registry holds
    /// meanwhile — a mix until the topology read is taken, or read again. The fact goes with the
    /// next pass of the pump; its pass in the registry recomputes the settings that read it. Off
    /// the frame: it allocates.
    fn tell_frame_workers(&mut self, units: Vec<u16>, retold: bool) {
        // The facts of a topology read again not pushed yet (the passage full, its state in the
        // pump alone, the shared one still that of a reading before), or a real wait.
        if self.upkeep.topology_waits == TopologyWait::Facts
            || (self.upkeep.topology_read.is_some()
                && self.out.topology_waits() != TopologyWait::Refused)
        {
            return;
        }
        let Some(said) = self.frame_units.as_mut() else {
            return;
        };
        if !retold && units == *said {
            return;
        }
        frame_worker_facts(
            self.pending.get_or_insert_with(FactSet::new),
            &self.upkeep.topology,
            &units,
            LevelsGiven::of(&self.given).to_fill(),
        );
        *said = units;
        self.out.wants_the_pump();
    }

    /// One pass of the pump, its cell held.
    fn serve(&mut self) {
        self.upkeep
            .serve(&self.commands, &self.scheduler, &mut self.pending);
        if self.scheduler.take_reread_request() {
            let ratio = f64::from_bits(self.out.ratio.load(Ordering::Relaxed));
            let out = Arc::clone(&self.out);
            self.upkeep
                .post_reread(&self.scheduler, ratio, move || out.wants_the_pump());
        }
        if self.upkeep.reread_ended() {
            self.take_reread();
        }
        if let Some(state) = self.out.energy.pop() {
            self.scheduler.set_energy_state(&state);
        }
        if let Some(facts) = self.pending.take() {
            // No fact of the pump wins over a fact the person gives.
            match self.out.facts.push(over_given(facts, &self.pushed_under)) {
                Ok(()) => {
                    // The state of the rereading before the facts: node S3 that takes them
                    // reads it.
                    if self.upkeep.topology_waits == TopologyWait::Facts {
                        self.upkeep.topology_waits = TopologyWait::None;
                        self.out
                            .topology_waits
                            .store(TopologyWait::Facts.byte(), Ordering::Release);
                    }
                    self.out.facts_waiting.store(true, Ordering::Release);
                    self.out.wake.wake();
                }
                Err(back) => self.pending = Some(back),
            }
        }
    }

    /// Takes the rereading that ended. A topology whose facts are those in force moves nothing
    /// in the registry, so that no pass of node S3 would give it: it goes to the scheduler at
    /// once, by the job of `task.*`, with the configuration in force.
    fn take_reread(&mut self) {
        self.upkeep.take_reread(&mut self.pending);
        let Some(read) = &self.upkeep.topology_read else {
            return;
        };
        // The facts the person gives win over those read again when the pass pushes them
        // (`serve`), as at the start; a topology given is never read again.
        if self.upkeep.topology_waits == TopologyWait::Facts
            && let Some(said) = self.frame_units.as_mut()
        {
            if read.same_machine(&self.upkeep.topology) {
                // The same machine: its levels keep the frame workers the scheduler placed now,
                // counted afresh, and `cpu.levels` does not change for nothing.
                let units = self.scheduler.control().frame_worker_units();
                frame_worker_facts(
                    self.pending.get_or_insert_with(FactSet::new),
                    read,
                    &units,
                    LevelsGiven::of(&self.given).to_fill(),
                );
                *said = units;
            } else {
                // Another machine: its facts say no frame worker; the application that takes it
                // tells those the scheduler placed (`tell_frame_workers`).
                said.clear();
            }
        }
        let (mut now, mut before) = (FactSet::new(), FactSet::new());
        read_topology_facts(&mut now, read);
        read_topology_facts(&mut before, &self.upkeep.topology);
        if now == before {
            self.upkeep.topology_waits = TopologyWait::None;
            self.out
                .topology_waits
                .store(TopologyWait::Given.byte(), Ordering::Release);
            // The job is posted at the return of a lot, which the work raised asks.
            self.out.board.raise(ModuleDemand::TASK_VALUES);
            self.out.board.raise(ModuleDemand::WORK);
        }
    }
}

/// The job of `task.*` of a host with a conductor: `config`, the values node S3 deposited, or
/// none, given to the scheduler by `control`, on the topology it runs on or, once the pass of
/// its facts is over (`TopologyWait::Given`), on the topology read again, which it then runs on;
/// with no values, the configuration in force goes with a topology read again, and nothing else
/// is applied. A refusal is said, and the configuration in force kept; a topology read again
/// refused waits for the next changed set whose pass finds its facts settled. The topology the
/// scheduler runs on after the application, when it is another machine than before it or when
/// the scheduler says it changed what the process may use (`task.topology.changed`): told even
/// when the application fails after the scheduler took it, never when it took nothing.
pub(crate) fn apply_task_values(
    control: &SchedulerControl,
    config: Option<SchedulerConfig>,
) -> Option<CpuTopology> {
    // What to apply, taken under the cell; applied out of it, which may make threads.
    let (config, topology, with_read) = {
        let cell = PUMP.locked();
        let pump = cell.as_ref()?;
        // Only once node S3 gave it, its facts resolved and settled (`topology_at_node`): a
        // refused one goes again with a changed set through that node, never before its facts
        // settle.
        let with_read = pump.out.topology_waits() == TopologyWait::Given;
        let read = pump.upkeep.topology_read.as_ref().filter(|_| with_read);
        if config.is_none() && read.is_none() {
            return None;
        }
        let topology = read.unwrap_or(&pump.upkeep.topology).clone();
        let config = config.unwrap_or(pump.in_force);
        (config, topology, read.is_some())
    };
    // The topology in force read before and after: an application that fails part way (a
    // growth refused) may have taken it all the same, and one refused before took nothing.
    let before = control.topology();
    let applied = control.apply(&config, &topology);
    let after = control.topology();
    let changed = !after.same_machine(&before);
    // Where the frame workers are now, read out of the cell: a growth refused part way may have
    // placed some all the same.
    let units = control.frame_worker_units();
    let mut cell = PUMP.locked();
    let Some(pump) = cell.as_mut() else {
        return changed.then_some(after);
    };
    let told = match applied {
        Ok(report) => {
            pump.in_force = config;
            if with_read {
                t3dd_journal::journal!(
                    info,
                    crate::CHANNEL,
                    "the scheduler runs on the topology read again"
                );
                pump.upkeep.topology = topology.clone();
                // A newer rereading taken meanwhile keeps its topology and its state.
                if pump
                    .out
                    .move_topology(TopologyWait::Given, TopologyWait::None)
                {
                    pump.upkeep.topology_read = None;
                }
            }
            if changed {
                pump.upkeep.topology = after.clone();
            }
            (changed || report.topology_changed).then_some(after)
        }
        Err(refused) => {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the scheduler kept its configuration: {}",
                refused.to_string()
            );
            // Taken all the same before the failure: the pump runs on it from now on. When it
            // is the topology read again, nothing is left to give: its wait ends, as on success.
            let read_taken = with_read && after.same_machine(&topology) && changed;
            if read_taken {
                if pump
                    .out
                    .move_topology(TopologyWait::Given, TopologyWait::None)
                {
                    pump.upkeep.topology_read = None;
                }
            } else if with_read {
                let _moved = pump
                    .out
                    .move_topology(TopologyWait::Given, TopologyWait::Refused);
            }
            if changed {
                pump.upkeep.topology = after.clone();
            }
            changed.then_some(after)
        }
    };
    // Another machine: its levels are other ones, whatever the units of the workers.
    pump.tell_frame_workers(units, changed);
    // What the scheduler tells of this application (`task.workers.changed`), the pump posted at
    // the return that posted this job may have looked before it: one more lot posts it again,
    // the conductor at rest too.
    pump.out.wants_the_pump();
    told
}

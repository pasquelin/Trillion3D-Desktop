//! What every host serves of its scheduler, written once (`docs/design/core.md` amendment 30
//! point 2 (b)): the topics of its state and of its throttling told to the registry of the
//! commands, and the facts it gives back (`cpu.throttled`, `cpu.level_ratio`). The loop of a
//! host without a track serves it at each of its lots; a host with a conductor, by the task of
//! its pump (`engine.scheduler_upkeep`), off the image.

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use t3dd_collections::BoundedQueue;
use t3dd_command::Registry;
use t3dd_frame::conductor::WakeHandle;
use t3dd_settings::FactSet;
use t3dd_tasks::{Band, Scheduler, TaskContext, TaskEvents, TaskKind, TaskPayload, ThrottleEvents};
use t3dd_topology::EnergyState;

use super::SchedulerFacts;

/// The state of what a host serves of its scheduler.
pub(crate) struct SchedulerUpkeep {
    throttle: ThrottleEvents,
    task_events: TaskEvents,
    facts: SchedulerFacts,
}

impl SchedulerUpkeep {
    /// The upkeep of `scheduler`, its topics declared in `commands`.
    pub(crate) fn new(commands: &Registry, scheduler: &Scheduler) -> Self {
        Self {
            throttle: ThrottleEvents::new(commands),
            task_events: TaskEvents::new(commands, scheduler),
            facts: SchedulerFacts::default(),
        }
    }

    /// One pass: the reading of the throttling, the topics told, the facts that changed into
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
}

/// Writes to the journal each fact of the scheduler that changed from `before` to `after`: the
/// registry publishes a version for it, which allocates, so that a change is named where it is
/// read (`docs/design/core.md` amendment 35 point 9). Nothing is written when nothing changed.
fn journal_changes(before: (Option<bool>, Option<f64>), after: (Option<bool>, Option<f64>)) {
    if after.0 != before.0 {
        t3dd_journal::journal!(
            info,
            "task",
            "the scheduler gives back the fact cpu.throttled: {}",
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
                "task",
                "the scheduler gives back the fact cpu.level_ratio: {}",
                ratio
            ),
            None => t3dd_journal::journal!(
                info,
                "task",
                "the scheduler gives back the fact cpu.level_ratio: absent"
            ),
        }
    }
}

/// What the pump of a host with a conductor passes, without a lock: the facts it gives back to
/// node S3, the energy state node S3 deposits for it, and the wake of the conductor.
pub(crate) struct UpkeepOut {
    /// The facts the pump gave back, one place: node S3 takes them.
    facts: BoundedQueue<FactSet>,
    /// The facts wait for node S3.
    facts_waiting: AtomicBool,
    /// The energy state the facts gave, deposited by node S3, the last wins.
    energy: BoundedQueue<EnergyState>,
    /// Wakes the conductor when facts wait.
    wake: WakeHandle,
}

impl UpkeepOut {
    /// A passage that wakes the conductor by `wake`.
    pub(crate) fn new(wake: WakeHandle) -> Self {
        Self {
            facts: BoundedQueue::new(NonZeroUsize::MIN),
            facts_waiting: AtomicBool::new(false),
            energy: BoundedQueue::new(NonZeroUsize::MIN),
            wake,
        }
    }

    /// Whether facts of the pump wait for node S3: one atomic word.
    pub(crate) fn facts_waiting(&self) -> bool {
        self.facts_waiting.load(Ordering::Acquire)
    }

    /// Adds to `into` the facts the pump gave back.
    pub(crate) fn take_facts(&self, into: &mut FactSet) {
        if !self.facts_waiting.swap(false, Ordering::AcqRel) {
            return;
        }
        if let Some(facts) = self.facts.pop() {
            for (name, value) in facts.iter() {
                into.set(name, value.clone());
            }
        }
    }

    /// Node S3 deposits the energy state the facts gave: passed to the scheduler by the next
    /// pass of the pump, the last wins.
    pub(crate) fn deposit_energy(&self, state: EnergyState) {
        if let Err(refused) = self.energy.push(state) {
            let _older = self.energy.pop();
            let _ = self.energy.push(refused);
        }
    }
}

/// What the task of the pump owns: held in a cell of the process, one conductor per process
/// (`core.md` amendment 25 point 205), which only the task, the start and the stop take.
struct Pump {
    upkeep: SchedulerUpkeep,
    commands: Arc<Registry>,
    scheduler: Arc<Scheduler>,
    out: Arc<UpkeepOut>,
    /// Facts not given back yet: the place of the passage was full.
    pending: Option<FactSet>,
}

/// The pump of the host that runs a conductor, while it runs.
static PUMP: Mutex<Option<Pump>> = Mutex::new(None);

/// A task of the pump is posted and has not ended.
static PUMP_POSTED: AtomicBool = AtomicBool::new(false);

/// The task of the pump.
pub(crate) static SCHEDULER_UPKEEP: TaskKind = TaskKind {
    name: "engine.scheduler_upkeep",
    run: pump,
};

/// Puts the pump of a host with a conductor in its cell, the post of its task forgotten (a host
/// before in the process may have left it raised).
pub(crate) fn start_pump(commands: Arc<Registry>, scheduler: Arc<Scheduler>, out: Arc<UpkeepOut>) {
    let upkeep = SchedulerUpkeep::new(&commands, &scheduler);
    PUMP_POSTED.store(false, Ordering::Release);
    *PUMP.lock().unwrap_or_else(PoisonError::into_inner) = Some(Pump {
        upkeep,
        commands,
        scheduler,
        out,
        pending: None,
    });
}

/// Posts the task of the pump, unless one is in flight: a task of fixed payload, no allocation,
/// no lock. Whether it was posted; refused, it is tried at the next return of a lot.
pub(crate) fn post_pump(scheduler: &Scheduler) -> bool {
    post_pump_by(|| {
        scheduler
            .spawn_fixed(&SCHEDULER_UPKEEP, TaskPayload::default(), Band::Service)
            .is_ok()
    })
}

/// `post_pump`, the post made by `post`: whether it took the task.
pub(crate) fn post_pump_by(post: impl FnOnce() -> bool) -> bool {
    if PUMP_POSTED.swap(true, Ordering::AcqRel) {
        return false;
    }
    let posted = post();
    if !posted {
        // Refused: tried again at the next return of a lot.
        PUMP_POSTED.store(false, Ordering::Release);
    }
    posted
}

/// Whether a task of the pump is in flight: for the tests.
#[cfg(test)]
pub(crate) fn pump_posted() -> bool {
    PUMP_POSTED.load(Ordering::Acquire)
}

/// The stop: the task in flight awaited (it holds the cell only while it runs), then the pump
/// taken from its cell and dropped, with its holds of the registry and of the scheduler.
pub(crate) fn stop_pump() {
    while PUMP_POSTED.load(Ordering::Acquire) {
        std::thread::yield_now();
    }
    let _pump = PUMP.lock().unwrap_or_else(PoisonError::into_inner).take();
}

/// The body of `SCHEDULER_UPKEEP`: the scheduler served, the energy deposited passed to it, the
/// facts that changed given back to node S3, the conductor woken for them.
fn pump(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    {
        let mut cell = PUMP.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(pump) = cell.as_mut() {
            pump.upkeep
                .serve(&pump.commands, &pump.scheduler, &mut pump.pending);
            if let Some(state) = pump.out.energy.pop() {
                pump.scheduler.set_energy_state(&state);
            }
            if let Some(facts) = pump.pending.take() {
                match pump.out.facts.push(facts) {
                    Ok(()) => {
                        pump.out.facts_waiting.store(true, Ordering::Release);
                        pump.out.wake.wake();
                    }
                    Err(back) => pump.pending = Some(back),
                }
            }
        }
    }
    PUMP_POSTED.store(false, Ordering::Release);
}

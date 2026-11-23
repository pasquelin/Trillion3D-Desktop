//! The loop of a worker (§3.9, §3.15, §3.16): it poses its class on itself first, makes its
//! arena, then takes work in the order of §3.6 and runs it; with nothing to do, it spins for
//! the time its family allows, runs the speed probe or joins a measure when its turn comes,
//! announces its sleep, checks once more, and parks. Asked to leave, it finishes the task
//! it runs and leaves at its next rest; its class changed, it poses it again at its rest.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_alloc::{TaskScratch, WorkerArena, trim_requested_epoch};
use t3dd_base::NanoDuration;
use t3dd_topology::{WorkerPlacement, place_current_thread};

use super::take::{Found, has_work};
use super::{Family, Occupant, Shared, TaskContext, take_class};
use crate::counters::Counter;
use crate::fixed::PooledTask;
use crate::queue::Band;
use crate::sleep::{calibrate_as_ponger, spin};
use crate::threads::{CoreOccupancy, PinState, ThreadKind, ThreadRecord, ThreadState};

/// Wakes the participant of place `place`, if it has a thread.
#[inline]
pub(crate) fn unpark_participant(shared: &Shared, place: usize) {
    if let Some(slot) = shared.slots.get(place)
        && let Ok(thread) = slot.thread.try_borrow()
        && let Some(thread) = thread.as_ref()
    {
        thread.unpark();
    }
}

/// Runs the task of slot `slot` of the reserve on participant `place`, in `band`, with the
/// arena lent as `scratch`; then frees the slot and wakes who waits for it.
#[inline]
pub(crate) fn run_pooled(
    shared: &Shared,
    place: usize,
    band: Band,
    scratch: &TaskScratch<'_>,
    slot: u32,
) {
    let Some(task) = shared.pool.take(slot) else {
        return;
    };
    let ctx = TaskContext {
        shared,
        participant: place,
        band,
        scratch,
        pooled: Some(slot),
        started: (!band.is_frame()).then(|| shared.clock.now()),
        node_rank: super::NodeRank::default(),
        version: 0,
    };
    match task {
        PooledTask::Fixed { kind, payload } => (kind.run)(&ctx, payload),
        PooledTask::Boxed(body) => body(&ctx),
    }
    if let Some(waiter) = shared.pool.finish(slot) {
        unpark_participant(shared, waiter);
    }
}

/// The stage a participant's arena was last reset at, and the request of trim it last saw.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Stage {
    epoch: u64,
    trim: u64,
}

impl Stage {
    /// The stage now.
    pub(crate) fn now(shared: &Shared) -> Self {
        Self {
            epoch: shared.stage_epoch.load(Ordering::Acquire),
            trim: trim_requested_epoch(),
        }
    }
}

/// Runs a task found by participant `place`, whose arena is `arena`, and counts it.
#[inline]
pub(crate) fn run_found(
    shared: &Shared,
    place: usize,
    arena: &mut WorkerArena,
    stage: &mut Stage,
    found: Found,
) {
    // The arena of a stage that ended is reset before the next task, with exclusive access:
    // one atomic read per task (§3.16); the request of trim is read once per stage.
    let now = shared.stage_epoch.load(Ordering::Acquire);
    if now != stage.epoch {
        stage.epoch = now;
        let trim = trim_requested_epoch();
        let scope = (trim != stage.trim).then_some(t3dd_alloc::TrimScope::Arenas);
        stage.trim = trim;
        arena.end_stage(scope);
    }
    let slot = &shared.slots[place];
    slot.state.running.store(
        u8::try_from(found.band.index() + 1).unwrap_or(0),
        Ordering::Release,
    );
    if let Some(pooled) = found.task.pool_slot() {
        let scratch = arena.lend();
        run_pooled(shared, place, found.band, &scratch, pooled);
    }
    slot.state.running.store(0, Ordering::Release);
    if found.blocking {
        shared.running_blocking.fetch_sub(1, Ordering::AcqRel);
    }
    if shared.counting() {
        slot.counters.add(Counter::tasks_of(found.band), 1);
    }
}

/// What a worker is told when it starts.
pub(crate) struct WorkerStart {
    /// Its place.
    pub(crate) place: usize,
    /// Its family.
    pub(crate) family: Family,
    /// Its place in the list of threads.
    pub(crate) thread_place: usize,
    /// The units `task.pin_workers` gives it; `None`: not placed.
    pub(crate) placed_on: Option<WorkerPlacement>,
}

/// Starts a worker of `family` in place `place`, through the provider.
pub(crate) fn spawn_worker(
    shared: &Arc<Shared>,
    place: usize,
    family: Family,
    placed_on: Option<WorkerPlacement>,
) -> Result<(), super::TaskError> {
    let class = shared.tunables.class_of(family);
    let stack = shared.stack_bytes[family.index()];
    let name = format!("t3dd-{}-{place}", family.name());
    let enlisted = shared.threads.enlist(ThreadRecord {
        name: name.clone(),
        kind: ThreadKind::Worker(family),
        requested: class,
        read_back: t3dd_topology::ReadBack::NotReadable,
        state: ThreadState::Ok,
        stack_bytes: Some(stack),
        occupancy: CoreOccupancy::Sleeping,
        participant: Some(super::ParticipantIndex(place)),
        pinned: PinState::NotAsked,
    })?;
    let slot = &shared.slots[place];
    let occupant = match family {
        Family::Frame => Occupant::FrameWorker,
        Family::Service => Occupant::ServiceWorker,
    };
    slot.state.departing.store(false, Ordering::Release);
    slot.state.occupant.store(occupant as u8, Ordering::Release);
    slot.state.thread_place.store(
        u64::try_from(enlisted.at).unwrap_or(0) + 1,
        Ordering::Release,
    );
    shared.live_workers.fetch_add(1, Ordering::AcqRel);
    let owned = Arc::clone(shared);
    let start = WorkerStart {
        place,
        family,
        thread_place: enlisted.at,
        placed_on,
    };
    let spawned = shared
        .provider
        .spawn(&name, stack, Box::new(move || worker_main(&owned, start)));
    if let Err(error) = spawned {
        slot.state
            .occupant
            .store(Occupant::Free as u8, Ordering::Release);
        shared.threads.release(enlisted.at);
        shared.live_workers.fetch_sub(1, Ordering::AcqRel);
        return Err(error);
    }
    Ok(())
}

/// The body of a worker.
fn worker_main(shared: &Arc<Shared>, start: WorkerStart) {
    let place = start.place;
    let slot = &shared.slots[place];
    if let Ok(mut thread) = slot.thread.try_borrow_mut() {
        *thread = Some(std::thread::current());
    }
    slot.state
        .os_id
        .store(os_thread_id(place), Ordering::Release);
    // The journal gives the thread its ring now, off the frame; without it, the first
    // record would make it.
    let _ = t3dd_journal::register_current_thread();
    let mut family = start.family;
    take_class(shared, start.thread_place, shared.tunables.class_of(family));
    // `task.pin_workers`: off, no call is made; refused, the thread runs on where the
    // system puts it, and the refusal is kept for `task.worker.list`.
    if let Some(placement) = &start.placed_on {
        let pinned = match place_current_thread(placement) {
            Ok(()) => PinState::Placed,
            Err(refusal) => PinState::Refused(refusal),
        };
        shared
            .threads
            .update(start.thread_place, |record| record.pinned = pinned);
    }
    let mut class_epoch = shared.tunables.class_epoch.load(Ordering::Acquire);
    let mut arena = WorkerArena::new(shared.account, shared.arena_initial_bytes);
    let mut stage = Stage::now(shared);
    super::scheduler::worker_ready(shared, place);
    while !shared.gate_open.load(Ordering::Acquire) && !shared.stopping.load(Ordering::Acquire) {
        std::thread::park();
    }
    if let Some(pinger) = super::scheduler::ponger_role(shared, place) {
        calibrate_as_ponger(shared, pinger);
    } else if let Some(ponger) = super::scheduler::pinger_role(shared, place) {
        super::scheduler::calibrate(shared, ponger);
    }
    let mut seeker = super::Seeker::new(place, slot.occupant());
    let mut joined_epoch = 0_u64;
    let mut searching = false;
    loop {
        if shared.stopping.load(Ordering::Acquire) || slot.state.departing.load(Ordering::Acquire) {
            break;
        }
        if let Some(found) = seeker.find(shared) {
            if searching {
                searching = false;
                if shared.sleep.end_search(family) {
                    // The last searcher found work: it wakes the next, and the rise in
                    // load follows the work.
                    crate::sleep::notify(shared, family, place);
                }
            }
            run_found(shared, place, &mut arena, &mut stage, found);
            continue;
        }
        if shared.counting() {
            slot.counters.add(Counter::EmptySearches, 1);
        }
        // At rest: a class changed is posed again on the thread itself, and read back.
        let now_class = shared.tunables.class_epoch.load(Ordering::Acquire);
        if now_class != class_epoch {
            class_epoch = now_class;
            if let Some(now_family) = slot.occupant().family() {
                family = now_family;
                seeker = super::Seeker::new(place, slot.occupant());
            }
            take_class(shared, start.thread_place, shared.tunables.class_of(family));
        }
        // The measure of the ratio of the levels, when one runs and this worker has not
        // joined it yet.
        if let Some(epoch) = shared.throttle.measure_epoch()
            && epoch != joined_epoch
        {
            joined_epoch = epoch;
            shared.throttle.join_measure(shared, epoch);
            continue;
        }
        let spin_for =
            NanoDuration(shared.tunables.spin_ns[family.index()].load(Ordering::Relaxed));
        let may_spin = searching
            || shared.sleep.searching(family)
                < shared.tunables.max_searching[family.index()].load(Ordering::Relaxed);
        if may_spin && spin_for.0 > 0 {
            if !searching {
                searching = true;
                shared.sleep.begin_search(family);
            }
            let occupant = slot.occupant();
            let (found, spent) = spin(shared, spin_for, || has_work(shared, occupant, place));
            if shared.counting() {
                slot.counters.add(Counter::SpinNanos, spent.0);
            }
            if found {
                continue;
            }
        }
        if searching {
            shared.sleep.end_search(family);
        }
        if family == Family::Frame {
            shared.throttle.maybe_probe(shared, place);
            shared.throttle.maybe_launch(shared);
        }
        let rest = sleep(shared, place, family, &seeker);
        searching = rest.woken;
        if let Some((kind, payload)) = rest.due {
            run_due(shared, place, &arena, kind, payload);
        }
    }
    if searching {
        shared.sleep.end_search(family);
    }
    leave(shared, place, start.thread_place);
}

/// What a rest ended with.
struct Rest {
    /// Woken by another: it counts as searching.
    woken: bool,
    /// What the keeper of time found due.
    due: Option<(&'static crate::fixed::TaskKind, crate::fixed::TaskPayload)>,
}

/// Announces the sleep of participant `place`, checks once more, and parks; the keeper of
/// time parks until its deadline.
fn sleep(shared: &Shared, place: usize, family: Family, seeker: &super::Seeker) -> Rest {
    let slot = &shared.slots[place];
    let sleepers = &shared.sleep.sleepers[family.index()];
    sleepers.insert(place, Ordering::SeqCst);
    core::sync::atomic::fence(Ordering::SeqCst);
    if has_work(shared, seeker.occupant, place)
        || shared.stopping.load(Ordering::Acquire)
        || slot.state.departing.load(Ordering::Acquire)
        || shared.throttle.measure_epoch().is_some()
    {
        return Rest {
            woken: !sleepers.remove(place, Ordering::SeqCst),
            due: None,
        };
    }
    if shared.counting() {
        slot.counters.add(Counter::Sleeps, 1);
    }
    let keeper = if family == Family::Service {
        shared.sleep.become_keeper(place)
    } else {
        None
    };
    let mut due = None;
    match keeper {
        Some(deadline) => {
            let now = shared.clock.now();
            if deadline > now {
                std::thread::park_timeout(core::time::Duration::from_nanos(
                    deadline.saturating_since(now).0,
                ));
            }
            shared.sleep.leave_keeper(place);
            due = shared.sleep.take_due(shared.clock.now());
        }
        None => std::thread::park(),
    }
    let woken = !sleepers.remove(place, Ordering::SeqCst);
    if woken && shared.counting() {
        slot.counters.add(Counter::WakesReceived, 1);
    }
    Rest { woken, due }
}

/// Runs what the keeper of time found due, on its own thread, in the band `Service`.
pub(crate) fn run_due(
    shared: &Shared,
    place: usize,
    arena: &WorkerArena,
    kind: &'static crate::fixed::TaskKind,
    payload: crate::fixed::TaskPayload,
) {
    let scratch = arena.lend();
    let ctx = TaskContext {
        shared,
        participant: place,
        band: Band::Service,
        scratch: &scratch,
        pooled: None,
        started: Some(shared.clock.now()),
        node_rank: super::NodeRank::default(),
        version: 0,
    };
    (kind.run)(&ctx, payload);
}

/// The worker of place `place` leaves.
fn leave(shared: &Shared, place: usize, thread_place: usize) {
    let slot = &shared.slots[place];
    if let Ok(mut thread) = slot.thread.try_borrow_mut() {
        *thread = None;
    }
    slot.state
        .occupant
        .store(Occupant::Free as u8, Ordering::Release);
    slot.state.thread_place.store(0, Ordering::Release);
    shared.threads.release(thread_place);
    shared.live_workers.fetch_sub(1, Ordering::AcqRel);
    super::scheduler::wake_waiter(shared);
}

/// The id given to the conseil de performance: the system's under Linux.
#[cfg(target_os = "linux")]
fn os_thread_id(_place: usize) -> u64 {
    u64::from(
        rustix::thread::gettid()
            .as_raw_nonzero()
            .get()
            .unsigned_abs(),
    )
}

/// The id given to the conseil de performance: the engine's number of the thread, where no
/// id of the system is read.
#[cfg(not(target_os = "linux"))]
fn os_thread_id(place: usize) -> u64 {
    u64::try_from(place).unwrap_or(u64::MAX)
}

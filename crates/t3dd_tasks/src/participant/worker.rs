//! The loop of a worker (§3.9, §3.15, §3.16): at its birth it places itself on its units, makes
//! its arena and its cache at the class it was born with — the start waits for a worker of
//! service until then, a bound at most —, then poses its class on itself (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`; a
//! worker born under its own class raises it first); it then takes work in the order of §3.6
//! and runs it; with nothing to do, it spins for the time its family allows, runs the speed
//! probe or joins a measure when its turn comes, announces its sleep, checks once more, and
//! parks. Asked to leave, it finishes the task
//! it runs and leaves at its next rest; its class changed, it poses it again at its rest.
//!
//! A waited worker (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) has a loop of its own: the shelf of the waited steps alone,
//! no spinning, no timer, no measure; it sleeps without a deadline in the mask of its kind.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_alloc::{TaskScratch, WorkerArena, trim_requested_epoch};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NanoDuration, Nanos};
use t3dd_topology::{WorkerPlacement, place_current_thread, worker_placement};

use super::perf_hint::{perf_hint_pending, serve_perf_hint};
use super::post::notify_shelf;
use super::rest::{back_from_rest, go_to_rest, leave_place, stop_seen_at_work};
use super::take::{Found, has_work, take_as_waited, waited_has_work, waited_leaves};
use super::{Family, Occupant, Shared, TaskContext, WaitedAbsence, put_cell, take_class_said};
use crate::atomics::{Hardware, take_spins_before_yield};
use crate::counters::Counter;
use crate::fixed::PooledTask;
use crate::queue::{Band, Shelf, Token};
use crate::sleep::{
    StopSearch, calibrate_as_ponger, hand_over_time, keeper_leaves, park, pass_time_on, spin,
    stop_searching,
};
use crate::threads::{CoreOccupancy, PinState, ThreadKind, ThreadRecord, ThreadState};

/// Wakes the participant of place `place`, if it has a thread.
#[inline]
pub(crate) fn unpark_participant(shared: &Shared, place: usize) {
    if let Some(slot) = shared.slots.get(place)
        && let Ok(thread) = slot.thread.try_borrow()
        && let Some(thread) = thread.as_ref()
    {
        thread.wake();
    }
}

/// Runs the task of slot `slot` of the reserve on participant `place`, in `band`, with the
/// arena lent as `scratch`; then frees the slot and wakes who waits for it. A child of a node
/// of a graph (`node`) runs with its node, so that its own children count there, and its
/// panic is caught and given back, a panic of the node (lot L3).
#[inline]
pub(crate) fn run_pooled(
    shared: &Shared,
    place: usize,
    band: Band,
    scratch: &TaskScratch<'_>,
    slot: u32,
    node: Option<crate::graph::NodeOfTask<'_>>,
) -> Option<Box<dyn core::any::Any + Send>> {
    let task = shared.pool.take(slot)?;
    let ctx = TaskContext {
        shared,
        participant: place,
        band,
        scratch,
        pooled: Some(slot),
        started: (!band.is_frame()).then(|| shared.clock.now()),
        node_rank: super::NodeRank::default(),
        version: 0,
        node,
        job: None,
    };
    // The name of its kind: the text of its zone, and the name the probe of allocation
    // gives it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 11).
    let name = match &task {
        PooledTask::Fixed { kind, .. } => Some(kind.name),
        PooledTask::Boxed(_) => None,
    };
    // The guard covers the call alone: posed once the task is handed to it, it falls right
    // after it, so that the code of the end, which follows, is out of its reach, and no flag
    // outlives the call.
    let panicked = {
        let mut end = TaskEnd {
            shared,
            slot,
            returned: false,
        };
        let panicked = in_task_zone(name, move || {
            let run = move || match task {
                PooledTask::Fixed { kind, payload } => (kind.run)(&ctx, payload),
                PooledTask::Boxed(body) => body(&ctx),
            };
            if node.is_some() {
                std::panic::catch_unwind(core::panic::AssertUnwindSafe(run)).err()
            } else {
                run();
                None
            }
        });
        // A child of a node whose panic was caught returned: its panic is its node's.
        end.returned = true;
        panicked
    };
    end_task(shared, slot);
    panicked
}

/// Runs `run` as a task named `name` (`None`: a boxed task): under a zone `task.run` whose
/// text is the name (§3.17), nothing without instrumentation, and in a measure of the probe
/// of allocation named after it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 11), ended on a panic of the task too.
/// What the zone allocates is the scheduler's, outside every measure of the probe.
/// Inlined: no call through a pointer, and `run` stays on the stack.
#[inline]
pub(crate) fn in_task_zone<R>(name: Option<&'static str>, run: impl FnOnce() -> R) -> R {
    let zone = crate::probe::outside(|| {
        let zone = t3dd_profiling::cpu_zone!("task.run");
        if let Some(name) = name {
            zone.attach_text(name);
        }
        zone
    });
    let result = crate::probe::probed(name.unwrap_or("boxed"), run);
    crate::probe::outside(|| drop(zone));
    result
}

/// Shows the calling worker in the profiler by its role and its place (§3.17), at its
/// start; nothing made without instrumentation.
pub(crate) fn name_for_profiler(role: &str, place: usize) {
    if t3dd_profiling::INSTRUMENTED {
        t3dd_profiling::name_current_thread(&format!("t3dd {role} worker {place}"));
    }
}

/// Runs on the spot a task that found every queue full (`Placed::RunNow`), on participant
/// `place`, marking it as the task it runs so that the probe sees it in flight; the band it
/// ran before, if it was inside a task, is marked again after.
pub(crate) fn run_inline(
    shared: &Shared,
    place: usize,
    band: Band,
    scratch: &TaskScratch<'_>,
    slot: u32,
) {
    let state = &shared.slots[place].state;
    let before = state
        .running
        .swap(u8::try_from(band.rank() + 1).unwrap_or(0), Ordering::AcqRel);
    let running = RunningMark {
        running: &state.running,
        after: before,
    };
    run_pooled(shared, place, band, scratch, slot, None);
    drop(running);
}

/// The mark `running` of a participant, put back by its drop: when the task it frames ends,
/// and when the task panics out to a caller that catches the panic — a wait the thread asks
/// later is then not taken for one from inside a task. The one store it makes is the one the
/// task's end makes anyway.
struct RunningMark<'a> {
    /// The mark.
    running: &'a core::sync::atomic::AtomicU8,
    /// What it holds once the task ended: 0, or the band of the task it ran inside.
    after: u8,
}

impl Drop for RunningMark<'_> {
    fn drop(&mut self) {
        self.running.store(self.after, Ordering::Release);
    }
}

/// Gives back the blocking place (`task.service.max_blocking`) the task the participant of
/// `place` ran held, if it held one, by the order of the release (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (h),
/// (R)): the occupant is read then only, never for a task that held none. Then the place of a
/// step of preparation under the bound of memory, if it held one (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
/// point 6 (c)).
#[inline]
fn give_places_back(
    shared: &Shared,
    place: usize,
    held: bool,
    preparation: Option<crate::preparation::Taker>,
) {
    if held {
        let by = super::take::Releaser::of(shared.slots[place].occupant());
        super::release_blocking_place(shared, by);
    }
    if let Some(taker) = preparation {
        crate::preparation::creation_ended(shared, taker);
    }
}

/// The place of a blocking task, given back as the task ends, whatever way it leaves: on the
/// return by the code after it, which marks the guard `returned`; unwound by a panic, by the
/// guard as it falls, out of line, off the path of a task that returns. Either way by the order
/// of the release (`release_blocking_place`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (h), (R)): atomic operations,
/// a barrier, and at most one wake — of a waited worker, or of a sleeper of service — when a
/// waited token or a blocking task waits for the place.
struct BlockingPlace<'a> {
    shared: &'a Shared,
    /// The participant that runs the task.
    place: usize,
    /// Whether the task holds a blocking place: read where the task found says it, never
    /// copied ahead.
    held: &'a bool,
    /// A step of preparation, and who took it: its place under the bound of memory, given back
    /// the same way (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6 (c)).
    preparation: Option<crate::preparation::Taker>,
    /// Whether the task returned.
    returned: bool,
}

/// A blocking task was unwound by a panic: its place is given back. Given values, not the
/// guard, so that the guard is never stored for it.
#[cold]
#[inline(never)]
fn blocking_task_unwound(
    shared: &Shared,
    place: usize,
    held: bool,
    preparation: Option<crate::preparation::Taker>,
) {
    give_places_back(shared, place, held, preparation);
}

impl Drop for BlockingPlace<'_> {
    #[inline]
    fn drop(&mut self) {
        if !self.returned {
            blocking_task_unwound(self.shared, self.place, *self.held, self.preparation);
        }
    }
}

/// Ends the task of the reserve in `slot`: its generation moves, its slot goes back to its free
/// list, its waiter is woken.
#[inline]
fn end_task(shared: &Shared, slot: u32) {
    if let Some(waiter) = shared.pool.finish(slot) {
        unpark_participant(shared, waiter);
    }
}

/// The end of a task of the reserve, whatever way it leaves (§3.24 « 1 bis »): its slot is
/// given back to its free list, its generation moves, its waiter is woken. On the return, by the
/// code after it, which marks the guard `returned`, so that a task that returns runs what it ran
/// before; unwound by a panic, by the guard as it falls, out of line, which first writes in the
/// slot the generation that panicked. Atomic operations and a wake only: nothing in it can
/// panic during an unwinding.
struct TaskEnd<'a> {
    shared: &'a Shared,
    slot: u32,
    /// Whether the task returned.
    returned: bool,
}

/// The task of the reserve in `slot` was unwound by a panic: the generation that panicked is
/// written, then the task ends, and the thread is marked with the number of that panic, a panic
/// of the application (§3.24 « 1 bis »). Given values, not the guard, so that the guard is never
/// stored for it.
#[cold]
#[inline(never)]
fn task_unwound(shared: &Shared, slot: u32) {
    shared.pool.mark_panicked(slot);
    end_task(shared, slot);
    crate::diagnostics::mark_application_panic();
}

impl Drop for TaskEnd<'_> {
    #[inline]
    fn drop(&mut self) {
        if !self.returned {
            task_unwound(self.shared, self.slot);
        }
    }
}

/// The participant of place `place` leaves: what its queues hold goes to the global queues
/// of their bands (what does not fit stays there, stolen as before), and the bit of each
/// queue emptied leaves its mask. Its place is free again once its queues are empty.
pub(crate) fn hand_over_queues(shared: &Shared, place: usize) {
    let Some(slot) = shared.slots.get(place) else {
        return;
    };
    for band in Band::ALL {
        let queue = &slot.queues[band.rank()];
        while let Some(task) = queue.pop() {
            if let Err(task) = shared.globals.push(Shelf::Band(band), task) {
                // The global queue is full: the task goes back where thieves find it.
                let _ = queue.push(task);
                break;
            }
            notify_shelf(shared, Shelf::Band(band), place, false);
        }
        if queue.len() == 0 {
            shared.band_masks[band.rank()].remove(place, Ordering::SeqCst);
        }
    }
}

/// The stage a participant's arena was last reset at, the request of trim it last saw, and
/// its cache of the graphs it runs (lot L3).
pub(crate) struct Stage {
    epoch: u64,
    trim: u64,
    pub(crate) graphs: crate::graph::GraphCache,
}

impl Stage {
    /// The stage now.
    pub(crate) fn now(shared: &Shared) -> Self {
        Self {
            epoch: shared.stage_epoch.load(Ordering::Acquire),
            trim: trim_requested_epoch(),
            graphs: shared.graphs.new_cache(),
        }
    }

    /// Ends the stage of `arena` on its thread: its reset, and its trim when one was asked since
    /// the last (one relaxed read), then its counts published in `place`. At a stage that ended
    /// and at each rest, so that a trim is served in a host that plays no frame too; never per
    /// task.
    pub(crate) fn end_arena(&mut self, arena: &mut WorkerArena, place: &super::SlotState) {
        let trim = trim_requested_epoch();
        let scope = (trim != self.trim).then_some(t3dd_alloc::TrimScope::Arenas);
        self.trim = trim;
        arena.end_stage(scope);
        place.publish_arena(arena);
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
        stage.end_arena(arena, &shared.slots[place].state);
    }
    let slot = &shared.slots[place];
    // Declared before the mark, so that it falls after it, whatever way the task leaves.
    let mut blocking = BlockingPlace {
        shared,
        place,
        held: &found.blocking,
        preparation: found.preparation,
        returned: false,
    };
    slot.state.running.store(
        u8::try_from(found.band.rank() + 1).unwrap_or(0),
        Ordering::Release,
    );
    let running = RunningMark {
        running: &slot.state.running,
        after: 0,
    };
    if let Some(pooled) = found.task.pool_slot() {
        let scratch = arena.lend();
        run_pooled(shared, place, found.band, &scratch, pooled, None);
    } else if let Some(task) = found.task.graph_work() {
        let scratch = arena.lend();
        crate::graph::run_task(shared, place, &scratch, &mut stage.graphs, task, found.band);
    } else if let Some(token) = found.task.as_token() {
        // A token (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4): a step of a job, a drain of a lane, the
        // retirement of the bodies replaced, which reads no arena.
        match token {
            Token::Job {
                place: job,
                generation,
            } => {
                let scratch = arena.lend();
                crate::job::run_step(shared, place, found.band, &scratch, job, generation);
            }
            Token::Lane { case, generation } => {
                let scratch = arena.lend();
                crate::lane::run_drain(shared, place, found.band, &scratch, case, generation);
            }
            Token::Retire => crate::graph::run_retirement(shared),
        }
    }
    drop(running);
    blocking.returned = true;
    give_places_back(shared, place, found.blocking, found.preparation);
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
    /// It is a waited worker of the service family (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    pub(crate) waited: bool,
    /// Its place in the list of threads.
    pub(crate) thread_place: usize,
    /// The units it is born on, and the number of the placements they were computed at.
    pub(crate) placed: BirthPlacement,
    /// The number of priming published when it took its place: it plays every enlistment up to
    /// it before its first task.
    pub(crate) published: u64,
    /// The class noted on the thread that made it (`posed_class_here`), when lower than its
    /// own: its thread is born under its class, and raises it before it makes what it keeps
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`); a raise refused leaves it at this class (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    pub(crate) born_under: Option<t3dd_topology::ThreadClass>,
}

/// Where a worker is placed at its birth, computed by the thread that makes it.
#[derive(Default)]
pub(crate) struct BirthPlacement {
    /// The units `task.pin_workers` gives it; `None`: not placed.
    pub(crate) units: Option<WorkerPlacement>,
    /// `Tunables::placement_epoch`, read before the units were computed: a placement that changes
    /// before the worker comes into its turns moves it past this number, and the worker places
    /// itself again at its first rest. Not looked at for a waited worker, which is never placed.
    pub(crate) epoch: u64,
}

impl WorkerStart {
    /// Its role, as its thread and the profiler name it: its family, or `waited`.
    fn role(&self) -> &'static str {
        role_of(self.family, self.waited)
    }

    /// The class it poses on itself: that of its family, or `task.waited_class`.
    fn class(&self, shared: &Shared) -> t3dd_topology::ThreadClass {
        class_of_worker(shared, self.family, self.waited)
    }
}

/// Fixed (structure): the role of a waited worker, as the name of its thread says it.
pub(crate) const WAITED_ROLE: &str = "waited";

/// Fixed (structure): what the name of the thread of every worker begins with, before its role
/// and its place (`t3dd-<role>-<place>`).
pub(crate) const WORKER_THREAD_PREFIX: &str = "t3dd-";

/// The role of a worker of `family`, or of a waited worker.
const fn role_of(family: Family, waited: bool) -> &'static str {
    if waited { WAITED_ROLE } else { family.name() }
}

/// The class a worker of `family` poses on itself, or a waited worker: `task.waited_class`.
fn class_of_worker(shared: &Shared, family: Family, waited: bool) -> t3dd_topology::ThreadClass {
    if waited {
        shared.tunables.waited_class()
    } else {
        shared.tunables.class_of(family)
    }
}

/// Starts a worker of `family` in place `place`, through the provider; `waited`: a waited
/// worker of the service family (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), counted among the waited workers alive before
/// its thread is asked, so that the steps of the commands declared `interactive` go to the
/// shelf of the waited steps from then on — taken by the workers of service until it counts
/// itself free.
pub(crate) fn spawn_worker(
    shared: &Arc<Shared>,
    place: usize,
    family: Family,
    placed: BirthPlacement,
    waited: bool,
) -> Result<(), super::TaskError> {
    let class = class_of_worker(shared, family, waited);
    let stack = shared.creation.locked().stack_bytes[family.rank()];
    let name = format!("{WORKER_THREAD_PREFIX}{}-{place}", role_of(family, waited));
    let enlisted = shared.threads.enlist(ThreadRecord {
        name: name.clone(),
        kind: if waited {
            ThreadKind::WaitedWorker
        } else {
            ThreadKind::Worker(family)
        },
        requested: class,
        read_back: t3dd_topology::ReadBack::NotReadable,
        state: ThreadState::Ok,
        stack_bytes: Some(stack),
        occupancy: CoreOccupancy::Sleeping,
        participant: Some(super::ParticipantIndex(place)),
        pinned: PinState::NotAsked,
        slack_refused: false,
        refusal: None,
        fallback: None,
    })?;
    let slot = &shared.slots[place];
    let occupant = if waited {
        Occupant::WaitedWorker
    } else {
        Occupant::of_family(family)
    };
    // Its number played to zero, its word of departure written whole — a request of priming
    // left on the place is cleared, since the birth reads the number published after —, then
    // its occupant, a barrier, and the number published read (§3.11).
    let published = crate::priming::take_place::<Hardware>(
        &slot.state.played,
        || {
            slot.state
                .departure
                .store(super::STAYING, Ordering::Release);
            // Nothing made yet in this place: its new worker says when it made what it keeps.
            slot.state.provisioned.store(0, Ordering::Release);
            // The arena of a worker gone is not shown as that of the new one.
            slot.state.arena_capacity.store(0, Ordering::Relaxed);
            slot.state.arena_high_water.store(0, Ordering::Relaxed);
            slot.state.arena_resets.store(0, Ordering::Relaxed);
            // Born at rest, a worker of service; a worker of frame has no mark, nothing reads it.
            if family == Family::Service {
                slot.state.resting.store(true, Ordering::Release);
            }
            shared.graphs.place_taken(place);
            slot.state
                .occupant
                .store(occupant.byte(), Ordering::Release);
        },
        shared.priming.published(),
    );
    slot.state.thread_place.store(
        u64::try_from(enlisted.at).unwrap_or(0) + 1,
        Ordering::Release,
    );
    shared.live_workers.fetch_add(1, Ordering::AcqRel);
    if waited {
        shared.waited_live.fetch_add(1, Ordering::AcqRel);
    }
    let owned = Arc::clone(shared);
    let start = WorkerStart {
        place,
        family,
        waited,
        thread_place: enlisted.at,
        placed,
        published,
        born_under: super::posed_class_here().filter(|posed| posed.priority() < class.priority()),
    };
    // The stop read again behind the barrier of `take_place`, facing the stop, which writes
    // itself, a barrier, then looks at the places (`write_stop`): it sees this place taken, or it
    // is seen here and no thread is made. No worker is born behind a stop that said all had left.
    let spawned = if shared.stopping.load(Ordering::Acquire) {
        Err(super::TaskError::Stopping)
    } else {
        shared
            .provider
            .spawn(&name, stack, Box::new(move || worker_main(&owned, start)))
    };
    if let Err(error) = spawned {
        give_back_place(shared, place, enlisted.at);
        if waited {
            shared.waited_live.fetch_sub(1, Ordering::AcqRel);
        }
        // A stop that saw the place taken may wait for it.
        super::scheduler::wake_waiter(shared);
        return Err(error);
    }
    Ok(())
}

/// Whether the class `read_back` a waited worker read on itself, asked at `waited`, still gains
/// beside `service`, the class of the workers of service read in the same word
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
/// point 5 (f)): above it; or, where no class above it is left (`waited_worker_gains`), not under
/// the one asked — a thread the system kept lower leaves its work to the workers of service. A
/// class the system does not let read counts as taken, unless the system refused it (`refused`, as
/// `take_class_said` says it).
fn waited_class_holds(
    (waited, service): (t3dd_topology::ThreadClass, t3dd_topology::ThreadClass),
    (read_back, refused): (t3dd_topology::ReadBack, bool),
) -> bool {
    match read_back {
        t3dd_topology::ReadBack::Exact(class) | t3dd_topology::ReadBack::Differs(class) => {
            class.priority() > service.priority()
                || (crate::commands::waited_worker_gains(class, service)
                    && class.priority() >= waited.priority())
        }
        t3dd_topology::ReadBack::NotReadable => !refused,
    }
}

/// A waited worker read back a class not above that of the workers of service: it leaves, and
/// the waited steps go to the workers of service until a new one is born (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5
/// (f), (g)). Off every image: once per waited worker.
///
/// It leaves by one exchange to `LEAVING` (`leave_at_once`), so that `occupants_staying` no
/// longer counts it, an application that follows makes a new one, and no growth keeps it. Only
/// a worker that was staying — not one a reduction asked to leave already, which that reduction
/// took out of the count — lowers the count applied by one; the count moves by differences
/// only (`apply_waited`), so a refusal at any moment of an application stays counted. The one
/// that brings it to zero writes why none runs, then reads the count again: a growth that raised
/// it meanwhile, whose worker holds, gets `None` back by one exchange. Before it leaves, it
/// writes `application`, the one that wrote the classes it refused, read with them in one word
/// (`WaitedClasses`): that application grows no waited worker in its place, and the next one
/// does; a later application, whose classes it never read, grows one (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
#[cold]
fn waited_class_refused(shared: &Shared, place: usize, application: u64) {
    #[cfg(test)]
    tests::hold_at_point(
        &shared.waited_test.hold_before_refusal,
        &shared.waited_test.held_before_refusal,
    );
    // Before the exchange: an application that no longer counts it among those staying reads it.
    shared
        .waited_refused_in
        .fetch_max(application, Ordering::AcqRel);
    // One exchange to `LEAVING`: a growth that keeps the workers asked to leave can no longer
    // keep it. A worker a reduction asked to leave already left the count applied then.
    let was_staying = shared.slots[place].state.leave_at_once() == super::STAYING;
    if was_staying {
        let before = shared.tunables.wanted_waited.try_update(
            Ordering::AcqRel,
            Ordering::Acquire,
            |applied| Some(applied.saturating_sub(1)),
        );
        if before.is_ok_and(|applied| applied <= 1) {
            shared.set_waited_absence(WaitedAbsence::ClassRefused);
            if shared.tunables.wanted_waited.load(Ordering::Acquire) > 0 {
                let _back = shared.waited_absence.compare_exchange(
                    WaitedAbsence::ClassRefused.byte(),
                    WaitedAbsence::None.byte(),
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
            }
        }
    }
    t3dd_journal::journal!(
        warn,
        crate::CHANNEL,
        "the waited worker {} read back a class not above that of the workers of service: it leaves, and the work a person waits for goes to the workers of service",
        place
    );
}

/// Poses the class of the worker of `start` on its thread and reads it back, the epoch of the
/// class read before: a change written meanwhile is posed again at its first rest, never
/// missed. The application whose classes a waited worker refused (`pose_its_class`).
fn take_its_class(shared: &Shared, start: &WorkerStart) -> (u64, Option<u64>) {
    let class_epoch = shared.tunables.class_epoch.load(Ordering::Acquire);
    (class_epoch, pose_its_class(shared, start))
}

/// Poses the class of the worker of `start` on its thread and reads it back; for a waited
/// worker, whether it holds (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (f)): `None` when it does — always for a
/// worker of the two families —, else the application that wrote the classes it refused.
///
/// A waited worker reads its class, the class of the service it judges it against and the
/// number of the application that wrote both in one load (`Tunables::waited_classes`), so the
/// number it names is that of the classes it posed, whatever application wrote others since:
/// one word, no order to keep between them. Its epoch, read before with `Acquire`, gives a word
/// at least as recent as the change that moved it: no change missed.
fn pose_its_class(shared: &Shared, start: &WorkerStart) -> Option<u64> {
    if !start.waited {
        let _posed = take_class_said(shared, start.thread_place, start.class(shared));
        return None;
    }
    let classes = shared.tunables.waited_classes();
    let posed = take_class_said(shared, start.thread_place, classes.waited);
    // A test may give the class read back in place of the system's.
    #[cfg(test)]
    let posed = tests::given_read_back(shared, posed);
    (!waited_class_holds((classes.waited, classes.service), posed)).then_some(classes.application)
}

/// The body of a worker.
fn worker_main(shared: &Arc<Shared>, start: WorkerStart) {
    // Its hold of life, first: a stop that waits for it lends it its class by waiting on it,
    // until it counts as gone (`ParticipantSlot::life`, `rests`, `leave`).
    let mut life: Life<'_> = Some(shared.slots[start.place].life.locked());
    // Its thread never waits nor is attached (§3.10): marked once, for its life.
    let _worker = super::caller::WorkerThread::mark(start.family, shared, start.place);
    let place = start.place;
    let slot = &shared.slots[place];
    put_cell(&slot.thread, Some(super::PlacedThread::current()));
    slot.state
        .os_id
        .store(os_thread_id(place), Ordering::Release);
    // Born into a stop — a worker of service the stop did not wait for, kept off the cores
    // since its spawn —, it leaves before it makes anything: no ring of the journal, no arena,
    // no node of the reads of a command, no class posed (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 13). It allocates nothing in a process
    // that runs on, and its end wakes no loop of the journal: a ring it never made has nothing to
    // give back. The stop written after this read, it leaves by the way below, its ring made.
    if start.family == Family::Service
        && shared.stopping.load(Ordering::Acquire)
        && leaves_rest_into_stop(shared, slot)
    {
        leaves_having_run_nothing(shared, &start, &mut life);
        return;
    }
    // A step it plays may answer a command in an image: nothing is left to make there. Made
    // after the look at the stop: the node it takes is made by an allocation when every node
    // is held by a thread still alive, as under a load that keeps the threads of the stop
    // from their end.
    t3dd_command::prime_this_thread();
    // The journal gives the thread its ring now, off the frame; without it, the first
    // record would make it.
    let _ = t3dd_journal::register_current_thread();
    // Its panics are captured by the switch of its scheduler (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 13).
    crate::diagnostics::capture_for_this_thread(Some(&shared.graphs.tunables.capture_backtrace));
    let family = start.family;
    name_for_profiler(start.role(), place);
    // Born under its own class — grown from a task of service for a family above it —, it
    // raises its class first, so that what it makes is made at its class (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    // Its thread has the class of the thread that made it: noted first, so that a raise the
    // system refuses leaves that class noted, never the one asked (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    let raised = start.born_under.map(|class| {
        super::note_posed_class(class);
        take_its_class(shared, &start)
    });
    // `task.pin_workers`: off, no call is made; refused, the thread runs on where the
    // system puts it, and the refusal is kept for `task.worker.list`. Placed before its arena
    // is made, so that the arena's pages are first touched on its units.
    let pinned =
        start.placed.units.as_ref().is_some_and(|placement| {
            place_and_record(shared, start.thread_place, placement, false)
        });
    // Everything the worker keeps is made here, at the class it was born with, before it
    // poses its own (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): a worker of service poses a low class, which a loaded
    // machine may keep off the cores for seconds. Made after that class, its arena and its
    // cache would be asked of the global heap in the middle of the images of a steady state;
    // made before, the start waits for them, `task.service.start_wait_ms` at most. So does what
    // the read back of its class keeps on the thread (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), made below.
    // The policy of the scheduler from its start: the one in force when it applied none.
    let (policy, arena_sequence) = shared.arena_words.read_whole();
    let mut arena = WorkerArena::with_policy(shared.account, shared.arena_initial_bytes, policy);
    // What a test reads: the sequence its arena took.
    #[cfg(test)]
    slot.state
        .arena_sequence
        .store(arena_sequence, Ordering::Release);
    slot.state.publish_arena(&arena);
    let mut stage = Stage::now(shared);
    // The first read of its class, made with what it keeps: the read back after its class
    // posed allocates nothing (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`). Already made by a worker that raised its class
    // first; the call then reads nothing.
    t3dd_topology::ready_class_read_back();
    // What `task.worker.list` says and a test reads: whether a class was posed on this thread
    // before what it keeps was made.
    slot.state.provisioned.store(
        1 + u8::from(super::posed_class_here().is_some()),
        Ordering::Release,
    );
    if family == Family::Service {
        super::scheduler::service_worker_provisioned(shared);
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        if !start.waited {
            // Held by a test before its class while it asks (`Shared::service_held_before_class`).
            super::wait_let_go(
                shared.service_held_before_class.as_deref(),
                &shared.stopping,
            );
        }
    }
    let (class_epoch, refused) = raised.unwrap_or_else(|| take_its_class(shared, &start));
    // The timer slack of the service saves energy on work nobody waits for: a waited worker
    // serves the work a person waits for, and takes none (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 11).
    if family == Family::Service && !start.waited {
        take_timer_slack(shared, start.thread_place);
    }
    let spins = shared.tunables.spins_before_yield.load(Ordering::Relaxed);
    take_spins_before_yield(spins);
    super::scheduler::worker_ready(shared, family);
    while !shared.gate_open.load(Ordering::Acquire) && !shared.stopping.load(Ordering::Acquire) {
        std::thread::park();
    }
    if let Some(pinger) = super::scheduler::ponger_role(shared, place) {
        calibrate_as_ponger(shared, &|| super::unpark_participant(shared, pinger));
    } else if let Some(ponger) = super::scheduler::pinger_role(shared, place) {
        super::scheduler::calibrate(shared, ponger);
    }
    // Born at rest, it goes to work: a worker of service the stop saw outside its loop — kept
    // off the cores since it began, its class lowered on itself — leaves here, having run
    // nothing.
    if family == Family::Service && leaves_rest_into_stop(shared, slot) {
        leaves_having_run_nothing(shared, &start, &mut life);
        return;
    }
    if let Some(application) = refused {
        waited_class_refused(shared, place, application);
        rests(shared, slot, place, &mut life);
        // Never counted free, never searching: it played nothing.
        let mut marks = Marks::NONE;
        gives_back_and_leaves(
            shared,
            &start,
            (&mut marks, false, false),
            &mut stage.graphs,
            &mut life,
        );
        return;
    }
    // Born, it plays the priming tasks published before its birth, before its first search: a
    // worker of service is back at work already (§3.11).
    crate::priming::play_born(shared, place, start.published);
    // A waited worker takes the shelf of the waited steps alone (`take_as_waited`): it never
    // searches as the two families do.
    let mut seeker = (!start.waited).then(|| super::Seeker::new(place, slot.occupant()));
    let mut turns = Turns {
        joined_epoch: 0,
        marks: Marks::BORN,
        waited_free: false,
        waited_entered: false,
        pinned,
        placement_epoch: start.placed.epoch,
        class_epoch,
        arena_sequence,
        spins,
        life,
    };
    // Its loop of turns runs behind its frontier: a panic of the code of the application, its
    // guards fallen, is taken up, and the loop starts again at the top of a turn, its state kept;
    // any other panic gives its place back and goes on, and the thread ends (§3.24 « 1 bis »).
    // Paid at its birth and after each panic only: nothing per task, nothing per turn.
    let mut frontier = Frontier::born();
    loop {
        let turned = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            frontier.let_go();
            match seeker.as_mut() {
                Some(seeker) => {
                    let held = Held {
                        arena: &mut arena,
                        stage: &mut stage,
                        seeker,
                    };
                    run_turns(shared, slot, &start, held, &mut turns);
                }
                None => run_waited_turns(shared, slot, &start, &mut arena, &mut stage, &mut turns),
            }
        }));
        let Err(payload) = turned else {
            break;
        };
        if let Err((_, payload)) =
            frontier.caught(shared, place, Some(family), start.role(), payload)
        {
            // Not taken up: it leaves by its own way, its count of search, its role of keeper and
            // its place given back — the stop no longer waits for it —, then the panic goes on.
            // Its cache is said clean, and the retirement posted, as on its ordinary way out: the
            // last participant behind a replacement leaves no body waiting for the next one.
            gives_back_and_leaves(
                shared,
                &start,
                (&mut turns.marks, turns.waited_free, turns.waited_entered),
                &mut stage.graphs,
                &mut turns.life,
            );
            drop(arena);
            drop(stage);
            if !start.waited {
                let played = !turns.marks.played_nothing();
                super::scheduler::SchedulerControl::of(shared).replace_last_of(family, played);
            }
            std::panic::resume_unwind(payload);
        }
    }
    // Leaving, it runs nothing more: a worker of service poses its mark first, so that a stop
    // waits no longer for it — one that was at work when the stop came is waited for until
    // its task ends, not until it leaves.
    if family == Family::Service {
        rests(shared, slot, place, &mut turns.life);
        #[cfg(test)]
        tests::hold_at_point(&slot.state.hold_at_rest, &slot.state.held_at_rest);
    }
    gives_back_and_leaves(
        shared,
        &start,
        (&mut turns.marks, turns.waited_free, turns.waited_entered),
        &mut stage.graphs,
        &mut turns.life,
    );
    #[cfg(test)]
    tests::hold_at_point(&slot.state.hold_after_leave, &slot.state.held_after_leave);
}

/// The hold of life of a worker (`ParticipantSlot::life`): `None` once it counts as gone for a
/// stop.
pub(crate) type Life<'a> = Option<std::sync::MutexGuard<'a, ()>>;

/// What the loop of a worker lends to each task — its arena, its stage, how it searches —, each
/// a local of its own in the body of the worker, outside its frontier: the loop addresses each
/// where it lies on the stack, as a loop without a frontier would, never through a common base.
struct Held<'a> {
    /// Its arena, lent to each task.
    arena: &'a mut WorkerArena,
    /// The stage its arena was last reset at, and its cache of the graphs.
    stage: &'a mut Stage,
    /// How it searches.
    seeker: &'a mut super::Seeker,
}

/// What the loop of a worker keeps from one turn to the next, held outside its frontier: a turn
/// a panic cut short leaves it as its last write made it, and the loop starts again from it.
struct Turns<'a> {
    /// The epoch of the measure it last took a place in.
    joined_epoch: u64,
    /// Whether it counts as searching, and whether it left the role of keeper.
    marks: Marks,
    /// A waited worker: whether it counts among the free waited workers (`waited_free`).
    waited_free: bool,
    /// A waited worker: whether it counted itself among those that came into their turns
    /// (`waited_entered`, once in its life, a turn cut by a panic included).
    waited_entered: bool,
    /// Whether it is placed on units (`task.pin_workers`).
    pinned: bool,
    /// The epoch of the placement it took.
    placement_epoch: u64,
    /// The epoch of the class it took.
    class_epoch: u64,
    /// The sequence of the policy of the arenas its arena took.
    arena_sequence: u64,
    /// The turns its waits on another thread spin.
    spins: u32,
    /// Its hold of life, until it counts as gone.
    life: Life<'a>,
}

/// The marks the first task of a turn settles — whether the worker counts as searching, whether
/// it left the role of keeper of time when it woke, and whether it played nothing since its
/// birth —, kept in one byte: that task reads them with one load, and writes nothing when none is
/// posed, though they live outside the frontier, in memory.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Marks(u8);

impl Marks {
    /// No mark.
    const NONE: Self = Self(0);
    /// The marks of a worker at its birth: it played nothing yet.
    const BORN: Self = Self(Self::PLAYED_NOTHING);
    /// Fixed (structure): the bit of the mark « it counts as searching ».
    const SEARCHING: u8 = 1;
    /// Fixed (structure): the bit of the mark « it kept time in its last sleep and left the role
    /// when it woke ».
    const LEFT_KEEPER: u8 = 2;
    /// Fixed (structure): the bit of the mark « it played no task and no deadline since its
    /// birth ».
    const PLAYED_NOTHING: u8 = 4;

    /// Whether it counts as searching.
    fn searching(self) -> bool {
        self.0 & Self::SEARCHING != 0
    }

    /// Whether it left the role of keeper.
    fn left_keeper(self) -> bool {
        self.0 & Self::LEFT_KEEPER != 0
    }

    /// Whether it played no task and no deadline since its birth.
    fn played_nothing(self) -> bool {
        self.0 & Self::PLAYED_NOTHING != 0
    }

    /// Poses or takes off the mark « it counts as searching ».
    fn set_searching(&mut self, on: bool) {
        self.set(Self::SEARCHING, on);
    }

    /// Poses or takes off the mark « it left the role of keeper ».
    fn set_left_keeper(&mut self, on: bool) {
        self.set(Self::LEFT_KEEPER, on);
    }

    /// Takes the mark « it left the role of keeper » off: whether it was posed.
    fn take_left_keeper(&mut self) -> bool {
        let was = self.left_keeper();
        self.set(Self::LEFT_KEEPER, false);
        was
    }

    /// Poses or takes off the mark of `bit`.
    fn set(&mut self, bit: u8, on: bool) {
        if on {
            self.0 |= bit;
        } else {
            self.0 &= !bit;
        }
    }
}

/// The way out of a worker, ordinary or after a panic not taken up: its count of search given
/// back, by the rule of a worker that leaves, its role of keeper of time handed over — for a
/// waited worker, its count among the free waited workers given back, `waited_free` saying
/// whether it held one, `waited_entered` whether it came into its turns, by the rule of a waited
/// worker that leaves —, its cache of the graphs said clean, then its place given back.
fn gives_back_and_leaves(
    shared: &Shared,
    start: &WorkerStart,
    (marks, waited_free, waited_entered): (&mut Marks, bool, bool),
    graphs: &mut crate::graph::GraphCache,
    life: &mut Life<'_>,
) {
    let (place, family) = (start.place, start.family);
    if start.waited {
        waited_leaves(shared, waited_free, waited_entered);
        shared.graphs.at_rest(shared, place, graphs, true);
        leave(shared, place, start.thread_place, life);
        return;
    }
    // Leaving while counted as searching: by the rule, the wake goes on if work waits. Not
    // counted, a worker of service may have posted again, without a wake, the token of a job
    // it would have taken itself (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4): counted a moment, it leaves by the
    // same rule.
    if !marks.searching() && family == Family::Service {
        shared.sleep.begin_search(family);
        marks.set_searching(true);
    }
    if marks.searching() {
        marks.set_searching(false);
        stop_searching(shared, family, place, StopSearch::Leaving);
    }
    // The keeper of time that leaves — a reduction — gave the role back when it woke,
    // counted as searching or not: the deadline left — one it posed itself without a wake
    // after what was due, as well — goes to a worker of service asleep (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1,
    // `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1).
    if marks.take_left_keeper() && family == Family::Service {
        keeper_leaves(shared, place);
    }
    // With no worker of service left to keep it, a deadline posed nearer while this one kept time
    // was told to it alone, and goes to the loop that plays the work of the service from now on.
    if family == Family::Service {
        pass_time_on(shared);
    }
    shared.graphs.at_rest(shared, place, graphs, true);
    leave(shared, place, start.thread_place, life);
}

/// A panic a frontier caught and did not take up: where it came from, and its payload.
pub(crate) type NotTakenUp = (
    crate::diagnostics::PanicSource,
    Box<dyn core::any::Any + Send>,
);

/// The frontier of a worker (§3.24 « 1 bis »), of the player of a loop (`LoopPlayer`), and of the
/// thread of the timekeeper: what it keeps from one panic it caught to the next.
pub(crate) struct Frontier {
    /// The count of the panics of the thread at its last catch; at the birth of the worker,
    /// before its first.
    counted: u64,
    /// When it last wrote a panic to the journal.
    told_at: Option<Nanos>,
    /// The payload of the last panic it took up, let go at the next turn.
    kept: Option<Box<dyn core::any::Any + Send>>,
}

impl Frontier {
    /// The frontier of a thread born now: no panic caught yet.
    pub(crate) fn born() -> Self {
        Self {
            counted: crate::diagnostics::panics_counted(),
            told_at: None,
            kept: None,
        }
    }

    /// Lets go the payload of the panic it took up last, inside the frontier.
    pub(crate) fn let_go(&mut self) {
        if let Some(payload) = self.kept.take() {
            let_go_payload(payload);
        }
    }

    /// A panic caught on the worker of `place`: written to the journal, at most one line per
    /// interval `task.overflow_report_interval_ms` for those taken up, with the stack the hook
    /// captured. `Ok` when taken up — its payload kept, to be let go at the next turn —, its
    /// source and its payload back otherwise: a panic of the engine or of a site no guard covers,
    /// or any panic under `task.panic.on_system = stop`. `role` names the worker in the journal:
    /// its family, or `waited` for a waited worker of the service family. After a panic only.
    #[cold]
    #[inline(never)]
    pub(crate) fn caught(
        &mut self,
        shared: &Shared,
        place: usize,
        family: Option<Family>,
        role: &str,
        payload: Box<dyn core::any::Any + Send>,
    ) -> Result<(), NotTakenUp> {
        // Its stack first: nothing that runs after can put another in its place.
        let stack = crate::diagnostics::take_panic_stack();
        let source = crate::diagnostics::caught_panic_source(&mut self.counted);
        let stops = shared.graphs.tunables.panic_stop.load(Ordering::Relaxed);
        let taken_up = source == crate::diagnostics::PanicSource::Application && !stops;
        let message = t3dd_base::panic_text(payload.as_ref());
        // Counted in `worker_panics` and told by `task.worker_panicked`, each panic; the host
        // woken for it only when it stops the engine.
        shared
            .signals
            .worker_panicked(place, family, source, message, stops);
        let now = shared.clock.now();
        let interval = shared.signals.report_interval();
        let tells = !taken_up
            || self
                .told_at
                .is_none_or(|told| now.saturating_since(told).0 >= interval.0);
        if tells {
            self.told_at = Some(now);
            match (taken_up, source) {
                (true, _) => t3dd_journal::journal!(
                    error,
                    crate::CHANNEL,
                    "the worker {} ({}) caught a panic of the application and goes on: {}",
                    place,
                    role,
                    message
                ),
                (false, crate::diagnostics::PanicSource::Application) => t3dd_journal::journal!(
                    error,
                    crate::CHANNEL,
                    t3dd_base::joined_text!(
                        "the worker {} ({}) caught a panic of the application, not taken up under `",
                        crate::TaskPanicSettings::ON_SYSTEM_NAME,
                        " = stop`: it gives its place back and leaves: {}"
                    ),
                    place,
                    role,
                    message
                ),
                (false, crate::diagnostics::PanicSource::Engine) => t3dd_journal::journal!(
                    error,
                    crate::CHANNEL,
                    "the worker {} ({}) caught a panic of the engine, or of a site no guard covers: not taken up, it gives its place back and leaves: {}",
                    place,
                    role,
                    message
                ),
            }
            if let Some(stack) = stack {
                shared
                    .signals
                    .keep_worker_stack(crate::diagnostics::WorkerStack {
                        place,
                        family,
                        stack,
                    });
            }
        }
        if taken_up {
            self.kept = Some(payload);
            Ok(())
        } else {
            Err((source, payload))
        }
    }
}

/// Lets go the payload of a panic the frontier took up: its destructor is code of the
/// application, and a panic of it one of the application, marked as a guard marks it.
#[inline(never)]
fn let_go_payload(payload: Box<dyn core::any::Any + Send>) {
    let call = crate::diagnostics::ApplicationCall::begin();
    drop(payload);
    call.returned();
}

/// The mark of the worker of service that runs what was due as the keeper of time, taken off
/// as it falls, on the return as on the unwinding of a panic of the timer.
struct ReturningKeeper<'a>(&'a crate::sleep::Sleep);

impl Drop for ReturningKeeper<'_> {
    fn drop(&mut self) {
        self.0.mark_returning_keeper(None);
    }
}

/// Runs the task `found` of the worker of `place`, then takes the look of the next turn, its band
/// in hand: whether it leaves. The compiler puts it in line in the loop of the turns (`run_turns`)
/// on its own — read in the machine code, without any attribute (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, points 31 and
/// 35 (b)) — so a turn runs its task and takes the look of the next one without a call, as a loop
/// written in one piece would: the frontier that takes the turns up past a panic (§3.24) costs no
/// call.
fn runs_then_looks(
    shared: &Shared,
    slot: &super::ParticipantSlot,
    place: usize,
    held: &mut Held<'_>,
    found: Found,
) -> bool {
    // Its band, which `run_found` keeps across the task for its count already.
    let band = found.band;
    run_found(shared, place, held.arena, held.stage, found);
    ends_turn(shared, slot, place, Some(band))
}

/// The loop of turns of a worker, until it must leave; `held`, what it lends to each task, and
/// `turns`, what it keeps from one turn to the next.
fn run_turns(
    shared: &Shared,
    slot: &super::ParticipantSlot,
    start: &WorkerStart,
    mut held: Held<'_>,
    turns: &mut Turns<'_>,
) {
    let place = start.place;
    let family = start.family;
    'turns: loop {
        // A fault of the engine a test posed: the code of the crate panics here, out of every
        // guard.
        #[cfg(test)]
        tests::engine_fault(shared);
        // The look of a turn with no task in hand (its birth, a rest, a measure): a request of
        // priming waits for its rest, so that a worker woken for a task runs it first.
        if ends_turn(shared, slot, place, None) {
            break;
        }
        if let Some(first) = held.seeker.find(shared) {
            // The keeper of time that takes work hands the role over now, when a deadline is
            // left that nobody keeps — one it posed itself without a wake, after what was due,
            // as well — and only if it is not counted as searching at this moment: counted,
            // the chain of wakes sees to it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 3, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1).
            // Settled at the first task of the turn: the next ones read none of it; with no
            // mark posed, one read and nothing written. All are taken off before any call.
            if turns.marks != Marks::NONE {
                let marks = core::mem::replace(&mut turns.marks, Marks::NONE);
                if marks.searching() {
                    // The last searcher found work: it wakes the next, and the rise in load
                    // follows the work.
                    stop_searching(shared, family, place, StopSearch::Found);
                } else if marks.left_keeper() {
                    // Only a worker of service takes the role of keeper (`park`).
                    debug_assert!(family == Family::Service);
                    hand_over_time(shared, place, false);
                }
            }
            if runs_then_looks(shared, slot, place, &mut held, first) {
                break 'turns;
            }
            while let Some(found) = held.seeker.find(shared) {
                if runs_then_looks(shared, slot, place, &mut held, found) {
                    break 'turns;
                }
            }
        }
        // Nothing found: it goes to rest. Once per rest, never per task.
        if family == Family::Service {
            rests(shared, slot, place, &mut turns.life);
            #[cfg(test)]
            tests::hold_at_point(&slot.state.hold_at_rest, &slot.state.held_at_rest);
        }
        if shared.counting() {
            slot.counters.add(Counter::EmptySearches, 1);
        }
        takes_changes_at_rest(shared, start, held.arena, turns);
        // The measure of the ratio of the levels, when one runs and this worker has a place
        // in it it has not taken yet; a measure past its deadline is closed by who sees it.
        if let Some(epoch) = shared.throttle.place_for(shared, turns.joined_epoch) {
            // A measure is work: a worker of service goes back to work first, and one the
            // stop left leaves without taking a place in it.
            if family == Family::Service && leaves_rest_into_stop(shared, slot) {
                break;
            }
            // The keeper of time that came back hands the role over before the measure,
            // which lasts until its own deadline (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 3).
            if turns.marks.take_left_keeper() && family == Family::Service {
                hand_over_time(shared, place, turns.marks.searching());
            }
            turns.joined_epoch = epoch;
            shared.throttle.join_measure(shared, epoch);
            continue;
        }
        shared.throttle.close_if_due(shared);
        // A worker of service at rest is the keeper of time and the owner of the performance
        // hint. Serving it calls the sink of the application: work, so it goes back to work
        // first — one the stop left leaves without calling anything — then to rest again.
        // Only when something waits for the sink, never per task.
        if family == Family::Service && perf_hint_pending(shared) {
            if leaves_rest_into_stop(shared, slot) {
                break;
            }
            // The sink is called outside a task: a wait it asks is refused by its own code.
            super::caller::outside_task(|| serve_perf_hint(shared));
            rests(shared, slot, place, &mut turns.life);
        }
        let spin_for = NanoDuration(shared.tunables.spin_ns[family.rank()].load(Ordering::Relaxed));
        let may_spin = turns.marks.searching()
            || shared.sleep.searching(family)
                < shared.tunables.max_searching[family.rank()].load(Ordering::Relaxed);
        if may_spin && spin_for.0 > 0 {
            if !turns.marks.searching() {
                turns.marks.set_searching(true);
                shared.sleep.begin_search(family);
            }
            #[cfg(test)]
            tests::hold_at_point(&slot.state.hold_in_search, &slot.state.held_in_search);
            let occupant = slot.occupant();
            let (found, spent) = spin(shared, spin_for, || has_work(shared, occupant, place));
            if shared.counting() {
                slot.counters.add(Counter::SpinNanos, spent.0);
            }
            if found {
                if family == Family::Service && leaves_rest_into_stop(shared, slot) {
                    break;
                }
                continue;
            }
        }
        if turns.marks.searching() {
            turns.marks.set_searching(false);
            stop_searching(
                shared,
                family,
                place,
                StopSearch::Sleeping { attached: false },
            );
        }
        // At rest, no longer counted as searching, where the probe runs: a request of priming,
        // its word read here once — only the worker takes its request off, so a request posed
        // after this read is seen by the check before it sleeps. A task posted meanwhile wakes
        // another worker. A worker of service goes back to work first — one the stop left
        // leaves — then to rest again.
        if plays_priming_at_rest(shared, slot, (place, family), &mut turns.life) {
            break;
        }
        if family == Family::Frame {
            shared.throttle.maybe_probe(shared, place);
            shared.throttle.maybe_launch(shared);
        }
        // At rest, its cache of the graphs drops the bodies replaced (§3.7), and its arena
        // is reset: without a frame, what its tasks wrote there never piles up (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
        // point 8).
        shared
            .graphs
            .at_rest(shared, place, &mut held.stage.graphs, false);
        held.stage.end_arena(held.arena, &slot.state);
        let rest = sleep(shared, place, family, held.seeker, turns);
        turns.marks.set_searching(rest.woken);
        if rest.declined && !rest.woken {
            // It declined to sleep — work seen, a departure, the stop: it counts again as
            // searching, so that leaving from here passes the wake on.
            shared.sleep.begin_search(family);
            turns.marks.set_searching(true);
        }
        // It left the role of keeper; whether it hands it over is decided when it finds work.
        turns.marks.set_left_keeper(rest.kept_time);
        // Woken, it goes back to work: a worker of service the stop did not wait for leaves
        // here, without running what was due nor anything else.
        if family == Family::Service && leaves_rest_into_stop(shared, slot) {
            break;
        }
        if let Some((kind, payload)) = rest.due {
            turns.marks.set(Marks::PLAYED_NOTHING, false);
            // Its own pose of the next deadline wakes nobody: it sees it when it sleeps again,
            // or hands the role over when it takes work (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1). The mark is
            // taken off as its guard falls, a panic of the timer included.
            shared.sleep.mark_returning_keeper(Some(place));
            let returning = ReturningKeeper(&shared.sleep);
            run_due(shared, place, held.arena, kind, payload);
            drop(returning);
            // What the timers wrote in the arena goes, frame or not (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1).
            held.stage.end_arena(held.arena, &slot.state);
        }
    }
}

/// What a worker takes at its rest of what changed (§3.15): its class, posed again on the
/// thread itself and read back, its placement — never for a waited worker, which is not placed
/// —, the policy of its arena, the turns of its waits on another thread. The application whose
/// classes it refused: only a waited worker, whose class read back is not above that of the
/// workers of service (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (f), (g), `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
fn takes_changes_at_rest(
    shared: &Shared,
    start: &WorkerStart,
    arena: &mut WorkerArena,
    turns: &mut Turns<'_>,
) -> Option<u64> {
    let place = start.place;
    let mut refused = None;
    let now_class = shared.tunables.class_epoch.load(Ordering::Acquire);
    if now_class != turns.class_epoch {
        turns.class_epoch = now_class;
        refused = pose_its_class(shared, start);
    }
    // A placement or a topology changed, the worker places itself again.
    let now_placement = shared.tunables.placement_epoch.load(Ordering::Acquire);
    if now_placement != turns.placement_epoch {
        turns.placement_epoch = now_placement;
        if !start.waited {
            turns.pinned = replace_at_rest(
                shared,
                place,
                start.family,
                start.thread_place,
                turns.pinned,
            );
        }
    }
    // The policy of the arenas changed, its arena takes it; and the turns its waits on another
    // thread spin (`task.spins_before_yield`). Read without a lock: a write under way leaves it
    // for the next rest.
    if shared.arena_words.sequence() != turns.arena_sequence
        && let Some((policy, sequence)) = shared.arena_words.read()
    {
        turns.arena_sequence = sequence;
        arena.set_policy(policy);
        #[cfg(test)]
        shared.slots[place]
            .state
            .arena_sequence
            .store(sequence, Ordering::Release);
    }
    let now_spins = shared.tunables.spins_before_yield.load(Ordering::Relaxed);
    if now_spins != turns.spins {
        turns.spins = now_spins;
        take_spins_before_yield(now_spins);
    }
    refused
}

/// A request of priming read at the rest of the worker of `place`, its word read here once:
/// played. A worker of service goes back to work first — one the stop left leaves — then to
/// rest again. Whether it leaves instead.
fn plays_priming_at_rest(
    shared: &Shared,
    slot: &super::ParticipantSlot,
    (place, family): (usize, Family),
    life: &mut Life<'_>,
) -> bool {
    if !super::priming_asked(slot.state.departure.load(Ordering::Relaxed)) {
        return false;
    }
    if family == Family::Service && leaves_rest_into_stop(shared, slot) {
        return true;
    }
    crate::priming::play_asked(shared, place);
    if family == Family::Service {
        rests(shared, slot, place, life);
    }
    false
}

/// The loop of turns of a waited worker (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (b), (h)), until it must leave:
/// counted free, it takes a waited step by the order of the take (T) and plays it, then counts
/// free again; with none, it goes to rest — its class, the policy of its arena, a request of
/// priming —, then sleeps without a deadline (S). It never spins, never keeps time, never joins
/// a measure, never steals: what it does at rest costs nothing while no waited step comes.
fn run_waited_turns(
    shared: &Shared,
    slot: &super::ParticipantSlot,
    start: &WorkerStart,
    arena: &mut WorkerArena,
    stage: &mut Stage,
    turns: &mut Turns<'_>,
) {
    let place = start.place;
    // The band of the task just played: a request of priming is played at the look after a
    // step, a task of no band of an image.
    let mut after = None;
    #[cfg(test)]
    super::wait_let_go(
        shared.waited_test.hold_before_turns.as_deref(),
        &shared.stopping,
    );
    loop {
        #[cfg(test)]
        tests::engine_fault(shared);
        if !turns.waited_free {
            // Counted free at its birth, after each step — before the look after it: a departure
            // decided there gives the count back —, and after a panic of the application taken
            // up during one. `SeqCst`: the write a post reads at P4 and a leave at its last look.
            shared.waited_free.fetch_add(1, Ordering::SeqCst);
            turns.waited_free = true;
        }
        if ends_turn(shared, slot, place, after.take()) {
            break;
        }
        // The take gives its count back first (T1), and takes it again when it finds nothing.
        turns.waited_free = false;
        let found = take_as_waited(shared);
        // Come into its turns once its first take ended — counted free again when it found
        // nothing, never in the instant of T1 —: counted once, then the start that waits for it
        // is told (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` and `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
        if !turns.waited_entered {
            turns.waited_entered = true;
            shared.waited_entered.fetch_add(1, Ordering::AcqRel);
            super::scheduler::wake_waiter(shared);
        }
        if let Some(found) = found {
            let pooled = found.task.pool_slot().is_some();
            {
                let _running = WaitedRunning::enter(shared);
                run_found(shared, place, arena, stage, found);
            }
            if pooled {
                shared.jobs.waited_task_ran();
            }
            after = Some(Band::Service);
            continue;
        }
        turns.waited_free = true;
        rests(shared, slot, place, &mut turns.life);
        #[cfg(test)]
        tests::hold_at_point(&slot.state.hold_at_rest, &slot.state.held_at_rest);
        if shared.counting() {
            slot.counters.add(Counter::EmptySearches, 1);
        }
        if let Some(application) = takes_changes_at_rest(shared, start, arena, turns) {
            waited_class_refused(shared, place, application);
            break;
        }
        if plays_priming_at_rest(shared, slot, (place, start.family), &mut turns.life) {
            break;
        }
        shared
            .graphs
            .at_rest(shared, place, &mut stage.graphs, false);
        stage.end_arena(arena, &slot.state);
        sleep_waited(shared, place, turns.class_epoch);
        if leaves_rest_into_stop(shared, slot) {
            break;
        }
    }
}

/// The sleep of the waited worker of `place` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (h), (S)): its sleep
/// announced — its bit in the mask of the waited workers —, a barrier, then its last look: a
/// waited token that does not block, or a blocking one and a place of the cap
/// (`waited_has_work`), the stop, its word of departure, a class changed since `class_epoch`;
/// any of them, it does not park. Otherwise it parks without a deadline. The announcement and
/// its barrier face those of a post (P2, P3), of a release of a place (R1, R2) and of a change
/// of class: one of the two always sees the other.
fn sleep_waited(shared: &Shared, place: usize, class_epoch: u64) {
    let slot = &shared.slots[place];
    let sleepers = &shared.sleep.waited_sleepers;
    sleepers.insert(place, Ordering::SeqCst);
    core::sync::atomic::fence(Ordering::SeqCst);
    if waited_has_work(shared)
        || shared.stopping.load(Ordering::SeqCst)
        || slot.state.departure.load(Ordering::SeqCst) != 0
        || shared.tunables.class_epoch.load(Ordering::SeqCst) != class_epoch
    {
        sleepers.remove(place, Ordering::SeqCst);
        return;
    }
    if shared.counting() {
        slot.counters.add(Counter::Sleeps, 1);
    }
    #[cfg(test)]
    slot.state.parked.store(true, Ordering::Release);
    park(shared, place, false);
    #[cfg(test)]
    slot.state.parked.store(false, Ordering::Release);
    // Its bit taken by who woke it: woken; still there, a wake from nowhere or the stop.
    if !sleepers.remove(place, Ordering::SeqCst) && shared.counting() {
        slot.counters.add(Counter::WakesReceived, 1);
    }
}

/// The look of a worker at the top of a turn (§3.15, §3.11): the stop, then its word of
/// departure read once, whole. While it is zero — no departure, no request of priming — nothing
/// more is read nor tested: the same reads as without priming. A request of priming alone is
/// left for its rest, decided on the word in hand without a call nor a write, unless the task it
/// just ran was of no band of an image: its rest reads the bit again. `after` is the band of the
/// task it just ran, `None` with no task in hand; `slot` is the place `place`, held by the loop.
/// With no task in hand, no request of priming is played here: only a departure is decided, in
/// line, without a call — a frame for a call would cost more than the exchange of the word, on
/// some targets. Whether it leaves.
#[inline(always)]
fn ends_turn(
    shared: &Shared,
    slot: &super::ParticipantSlot,
    place: usize,
    after: Option<Band>,
) -> bool {
    if stop_seen_at_work::<Hardware>(&shared.stopping) {
        return true;
    }
    let word = slot.state.departure.load(Ordering::Acquire);
    if word == 0 {
        return false;
    }
    match after {
        None => word != super::PRIMING_ASKED && decides_to_leave(slot, word),
        Some(band) => {
            let off_image = !band.is_frame();
            (word != super::PRIMING_ASKED || off_image)
                && asked_at_turn(shared, slot, place, word, off_image)
        }
    }
}

/// Whether the word of departure `word` of the worker of `slot` asks it to leave and it decides
/// so; kept by a growth meanwhile, it stays. Read by `ends_turn`, at the look of a turn with no
/// task in hand, and by `asked_at_turn`.
#[inline]
fn decides_to_leave(slot: &super::ParticipantSlot, word: u32) -> bool {
    super::departure_of(word) != super::STAYING && slot.state.decide_to_leave()
}

/// The word of departure of the worker of `place`, read non-zero at its look after a task. Asked
/// to leave, it decides here; kept by a growth meanwhile, it stays. A request of priming is played
/// now when the task it just ran was of no band of an image (`off_image`) — a step of the
/// background, a task of service — and otherwise at its rest, which reads the bit: never between
/// two tasks of an image. Whether it leaves.
#[cold]
#[inline(never)]
fn asked_at_turn(
    shared: &Shared,
    slot: &super::ParticipantSlot,
    place: usize,
    word: u32,
    off_image: bool,
) -> bool {
    #[cfg(test)]
    if super::priming_asked(word) {
        shared.priming.asked_calls.fetch_add(1, Ordering::Relaxed);
    }
    if decides_to_leave(slot, word) {
        return true;
    }
    if super::priming_asked(word) && off_image {
        crate::priming::play_asked(shared, place);
    }
    false
}

/// A worker of service leaves its rest for work (`rest::back_from_rest`): whether it must
/// leave instead, the stop not waiting for it, having run nothing (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 17). A
/// write, a barrier and a read per return from rest, never per task.
#[inline]
fn leaves_rest_into_stop(shared: &Shared, slot: &super::ParticipantSlot) -> bool {
    back_from_rest::<Hardware>(&slot.state.resting, &shared.stopping)
}

/// A worker of service that read the stop on its return from rest leaves, having run nothing:
/// its rest posed, the leave of a waited worker told (never counted free), its place given back.
fn leaves_having_run_nothing(shared: &Shared, start: &WorkerStart, life: &mut Life<'_>) {
    rests(shared, &shared.slots[start.place], start.place, life);
    if start.waited {
        waited_leaves(shared, false, false);
    }
    leave(shared, start.place, start.thread_place, life);
}

/// A worker of service goes to rest, its work ended (`rest::go_to_rest`): its mark posed,
/// then, while a stop is written, the thread that stops woken, which looks at the marks again
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 17). Its mark posed with the stop written, it runs nothing more — its
/// return to work reads the stop and leaves —: when the stop counts it gone there — its cache
/// clean of every installation as well (`GraphRuntime::gone_at_rest`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1 (b)) —,
/// its hold of life is let go there, before it wakes the stop, so that a stop that waits on it
/// never waits for the rest of its way out, which may be kept off the cores
/// (`ParticipantSlot::life`). Its cache behind, the stop waits for it until it gives its place
/// back, its cache emptied before: it keeps the hold until then (`leave`), so that the stop
/// still lends it its class. Without a stop, a barrier and two reads: no lock, no wake. Once
/// per rest, never per task.
#[inline]
fn rests(shared: &Shared, slot: &super::ParticipantSlot, place: usize, life: &mut Life<'_>) {
    let wake = go_to_rest::<Hardware>(&slot.state.resting, &shared.stopping, &shared.waiter_waits);
    // After the barrier of `go_to_rest`: a stop not read here reads the mark posed, and does
    // not wait on the hold unless the cache is behind — kept, then, until the place is given
    // back. The same reading as the stop's look (`look_at_workers`).
    if shared.stopping.load(Ordering::Relaxed)
        && shared.graphs.gone_at_rest(place, &slot.state.resting)
    {
        *life = None;
    }
    if wake {
        super::scheduler::unpark_waiter(shared);
    }
}

/// What a rest ended with.
struct Rest {
    /// Woken by another: it counts as searching.
    woken: bool,
    /// It did not park: its last look saw work, a departure, the stop.
    declined: bool,
    /// It parked as the keeper of time.
    kept_time: bool,
    /// What the keeper of time found due.
    due: Option<(&'static crate::fixed::TaskKind, crate::fixed::TaskPayload)>,
}

/// Whether a class or a placement changed since the worker of `turns` took its own: read in the
/// last look of its sleep, after its bit and a barrier. Who changes them writes the epoch, a
/// barrier, then walks the bits once (`sleep::wake_all`): one of the two sees the other. Two reads
/// per sleep, never per task.
#[inline]
fn changes_wait(shared: &Shared, turns: &Turns<'_>) -> bool {
    shared.tunables.class_epoch.load(Ordering::Acquire) != turns.class_epoch
        || shared.tunables.placement_epoch.load(Ordering::Acquire) != turns.placement_epoch
}

/// Announces the sleep of participant `place`, checks once more, and parks; the keeper of
/// time parks until its deadline.
fn sleep(
    shared: &Shared,
    place: usize,
    family: Family,
    seeker: &super::Seeker,
    turns: &Turns<'_>,
) -> Rest {
    let slot = &shared.slots[place];
    let sleepers = &shared.sleep.sleepers[family.rank()];
    sleepers.insert(place, Ordering::SeqCst);
    core::sync::atomic::fence(Ordering::SeqCst);
    #[cfg(test)]
    tests::hold_at_point(
        &slot.state.hold_before_last_look,
        &slot.state.held_before_last_look,
    );
    if has_work(shared, seeker.occupant, place)
        || shared.stopping.load(Ordering::Acquire)
        // The whole word: a request of priming keeps it from sleeping, as a departure does; it
        // plays at its next rest.
        || slot.state.departure.load(Ordering::Acquire) != 0
        || shared
            .throttle
            .place_for(shared, turns.joined_epoch)
            .is_some()
        || changes_wait(shared, turns)
        || (family == Family::Service && perf_hint_pending(shared))
    {
        return Rest {
            woken: !sleepers.remove(place, Ordering::SeqCst),
            declined: true,
            kept_time: false,
            due: None,
        };
    }
    if shared.counting() {
        slot.counters.add(Counter::Sleeps, 1);
    }
    #[cfg(test)]
    slot.state.parked.store(true, Ordering::Release);
    let kept_time = park(shared, place, family == Family::Service);
    #[cfg(test)]
    slot.state.parked.store(false, Ordering::Release);
    #[cfg(test)]
    if kept_time {
        tests::hold_at_point(&slot.state.hold_after_sleep, &slot.state.held_after_sleep);
    }
    let due = if kept_time {
        shared.sleep.take_due_as_keeper(shared.clock.now())
    } else {
        None
    };
    let woken = !sleepers.remove(place, Ordering::SeqCst);
    if woken && shared.counting() {
        slot.counters.add(Counter::WakesReceived, 1);
    }
    // The role of keeper is handed over only when it takes work (the loop): a deadline set
    // again, which wakes the keeper only, the next deadline it poses after what was due, or a
    // wake from nowhere, wakes no second worker.
    Rest {
        woken,
        declined: false,
        kept_time,
        due,
    }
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
        node: None,
        job: None,
    };
    (kind.run)(&ctx, payload);
}

/// A worker of service poses `task.service.timer_slack_us` on itself, when non-zero (amendment
/// 21 point 14): under Linux and Android; elsewhere nothing is called. A refusal is written to
/// the journal and to the record of the thread.
fn take_timer_slack(shared: &Shared, thread_place: usize) {
    if !cfg!(any(target_os = "linux", target_os = "android")) {
        return;
    }
    let micros = shared.creation.locked().service_timer_slack_us;
    let Some(nanos) = core::num::NonZeroU64::new(NanoDuration::from_micros(u64::from(micros)).0)
    else {
        return;
    };
    if super::scheduler::set_current_timer_slack(Some(nanos)).is_err() {
        shared
            .threads
            .update(thread_place, |record| record.slack_refused = true);
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the timer slack of {} us asked for a worker of service was refused: it keeps the system's",
            micros
        );
    }
}

/// Gives back place `place` and its thread's record `thread_place`, and counts one worker less:
/// the record out of the list before the place reads free, so that a stop that sees the place
/// given back, and says every worker left, finds no record of it either. The one way a worker
/// or a helper of preparation that leaves, or whose thread could not be made, gives its place
/// back.
pub(crate) fn give_back_place(shared: &Shared, place: usize, thread_place: usize) {
    let state = &shared.slots[place].state;
    state.thread_place.store(0, Ordering::Release);
    shared.threads.release(thread_place);
    state
        .occupant
        .store(Occupant::Free.byte(), Ordering::Release);
    shared.live_workers.fetch_sub(1, Ordering::AcqRel);
}

/// The worker of place `place` leaves: its queues handed over, its place given back, then its
/// hold of life `life` let go.
pub(crate) fn leave(shared: &Shared, place: usize, thread_place: usize, life: &mut Life<'_>) {
    let slot = &shared.slots[place];
    hand_over_queues(shared, place);
    put_cell(&slot.thread, None);
    let free = || {
        give_back_place(shared, place, thread_place);
        // Its hold of life let go just after its place is given back, never before: a stop
        // that waited on the hold wakes to a place given back, and never parks without the
        // class it was lent; and a worker born again on the place waits at most these few
        // writes, never for this thread to end.
        *life = None;
    };
    #[cfg(test)]
    tests::hold_at_point(&slot.state.hold_giving_back, &slot.state.held_giving_back);
    if leave_place::<Hardware>(free, &shared.waiter_waits) {
        super::scheduler::unpark_waiter(shared);
    }
}

/// Places the calling worker on `placement` and records the answer: refused, the thread runs
/// on where the system puts it, and the refusal is kept for `task.worker.list`. Whether it
/// is placed.
fn place_and_record(
    shared: &Shared,
    thread_place: usize,
    placement: &WorkerPlacement,
    placed_before: bool,
) -> bool {
    let (state, placed) = match place_current_thread(placement) {
        Ok(()) => (PinState::Placed, true),
        // Placed before, it stays on the units it had, and the record says so.
        Err(refusal) if placed_before => (PinState::ReleaseRefused(refusal), true),
        Err(refusal) => (PinState::Refused(refusal), false),
    };
    shared
        .threads
        .update(thread_place, |record| record.pinned = state);
    placed
}

/// The worker of place `place` places itself again at its rest, by the rule on the plan and
/// the topology in force. Placed before and given no unit now (`off`, or the rule gives
/// none), it is given back every unit the process may use (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4); never
/// placed, nothing is called. The record says what holds. Whether it is placed now.
fn replace_at_rest(
    shared: &Shared,
    place: usize,
    family: Family,
    thread_place: usize,
    pinned: bool,
) -> bool {
    let rank = usize::try_from(shared.slots[place].state.rank.load(Ordering::Relaxed))
        .unwrap_or(usize::MAX);
    let placement = shared.tunables.placement();
    let units = {
        let plan = shared.plan.locked();
        worker_placement(
            &shared.topology.locked(),
            &plan,
            placement,
            family == Family::Frame,
            rank,
        )
    };
    match units {
        // Refused, a worker placed before stays on the units it had: still placed.
        Some(units) => place_and_record(shared, thread_place, &units, pinned),
        None if pinned => {
            let everywhere = WorkerPlacement {
                units: shared.topology.locked().permitted_units().clone(),
                soft: false,
            };
            let (state, still) = match place_current_thread(&everywhere) {
                Ok(()) => (PinState::NotAsked, false),
                Err(refusal) => (PinState::ReleaseRefused(refusal), true),
            };
            shared
                .threads
                .update(thread_place, |record| record.pinned = state);
            still
        }
        None => {
            shared
                .threads
                .update(thread_place, |record| record.pinned = PinState::NotAsked);
            false
        }
    }
}

/// The id given to the performance hint: the system's under Linux and Android.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn os_thread_id(_place: usize) -> u64 {
    u64::from(
        rustix::thread::gettid()
            .as_raw_nonzero()
            .get()
            .unsigned_abs(),
    )
}

/// The id given to the performance hint: the engine's number of the thread, where no id of
/// the system is read.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn os_thread_id(place: usize) -> u64 {
    u64::try_from(place).unwrap_or(u64::MAX)
}

#[cfg(test)]
pub(super) mod tests {
    use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    use core::time::Duration;
    use std::time::Instant;
    use t3dd_topology::CpuTopology;
    use t3dd_topology::test_support::TEST_CORES;

    use t3dd_base::NanoDuration;
    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_base::test_support::{Lift, held_until, held_while};

    use crate::fixed::{PooledTask, TaskKind, TaskPayload};
    use crate::participant::{
        Count, Family, Occupant, Scheduler, SchedulerConfig, TaskContext, TaskError,
    };
    use crate::queue::{Band, Shelf, TaskRef};

    use crate::participant::test_waits::{service_asleep, until};

    static RELEASE: AtomicBool = AtomicBool::new(false);
    static HOLDING: AtomicU64 = AtomicU64::new(0);
    static AFTER: AtomicU64 = AtomicU64::new(0);

    fn after(_: &TaskContext<'_>, _: TaskPayload) {
        AFTER.fetch_add(1, Ordering::AcqRel);
    }

    static AFTER_KIND: TaskKind = TaskKind {
        name: "test.after",
        run: after,
    };

    /// Queues work in the worker's own queue, then holds the worker until the test lets go.
    fn hold(ctx: &TaskContext<'_>, _: TaskPayload) {
        for _ in 0..4 {
            let _ = ctx.spawn_fixed(&AFTER_KIND, TaskPayload::default(), Band::Frame);
        }
        HOLDING.fetch_add(1, Ordering::AcqRel);
        // Let go by the guard of the test, whatever way it ends.
        held_until(&RELEASE);
    }

    static HOLD: TaskKind = TaskKind {
        name: "test.hold",
        run: hold,
    };

    /// Tests only: the class a waited worker reads back, given by `WaitedTestHooks::read_back`
    /// in place of the system's `posed` when a test sets it. Not by `ClassTestHooks::refuse_above`,
    /// which forces the answer of every pose of the scheduler: the workers of frame and of
    /// service and the timekeeper would take it too, and a test of the waited workers would
    /// change the class of the workers it judges them against.
    pub(crate) fn given_read_back(
        shared: &super::Shared,
        posed: (t3dd_topology::ReadBack, bool),
    ) -> (t3dd_topology::ReadBack, bool) {
        match shared.waited_test.read_back.load(Ordering::Acquire) {
            0 => posed,
            given => t3dd_topology::ThreadClass::from_byte(given - 1).map_or(posed, |class| {
                (t3dd_topology::ReadBack::Exact(class), posed.1)
            }),
        }
    }

    /// Tests only: holds the calling worker at a point of the tests while `ask` is set
    /// (`Lift::holding`), and says so by `held` — by the one wait of a hold (`held_while`), whose
    /// bound of last resort, the bound of a whole test, outlasts every wait of the test.
    pub(crate) fn hold_at_point(ask: &AtomicBool, held: &AtomicBool) {
        if ask.load(Ordering::Acquire) {
            held.store(true, Ordering::Release);
            held_while(ask);
        }
        held.store(false, Ordering::Release);
    }

    /// A frame worker that leaves with work in its own queue hands it over: the work runs,
    /// and no queue of a frame is left marked as holding work.
    #[test]
    fn a_leaving_worker_hands_its_queued_work_over() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(2, 0);
        let scheduler = Scheduler::start(&config, &topology)?;
        let released = Lift::releasing(&RELEASE);
        for _ in 0..2 {
            scheduler.spawn_fixed(&HOLD, TaskPayload::default(), Band::Frame)?;
        }
        assert!(until(|| HOLDING.load(Ordering::Acquire) == 2));
        config.frame_workers = Count::Set(1);
        scheduler.apply(&config, &topology)?;
        drop(released);
        assert!(until(|| AFTER.load(Ordering::Acquire) == 8));
        assert!(until(|| scheduler.status().live_workers == 1));
        assert!(until(|| !scheduler.shared.frame_queued()));
        Ok(())
    }

    /// A family shrunk then grown again: one worker asked to leave is gone, another is kept;
    /// the new worker takes the rank the one gone left, never one a kept worker holds.
    #[test]
    fn a_new_worker_never_takes_a_rank_held() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(8)?;
        let mut config = SchedulerConfig::for_tests(4, 1);
        let scheduler = Scheduler::start(&config, &topology)?;
        let shared = &scheduler.shared;
        let frame_places: Vec<usize> = (0..shared.worker_places)
            .filter(|place| shared.slots[*place].occupant().family() == Some(Family::Frame))
            .collect();
        let [.., gone, kept] = frame_places[..] else {
            panic!("four frame workers: {frame_places:?}");
        };
        // Asked to leave, both; only one is woken to go, the other sleeps on, still asked.
        assert!(shared.slots[kept].state.ask_to_leave());
        assert!(shared.slots[gone].state.ask_to_leave());
        super::unpark_participant(shared, gone);
        assert!(until(|| shared.slots[gone].occupant() == Occupant::Free));
        config.frame_workers = Count::Set(4);
        scheduler.apply(&config, &topology)?;
        assert!(until(|| scheduler.status().live_workers == 5));
        let mut ranks: Vec<u32> = (0..shared.worker_places)
            .filter(|place| shared.slots[*place].occupant().family() == Some(Family::Frame))
            .map(|place| shared.slots[place].state.rank.load(Ordering::Acquire))
            .collect();
        ranks.sort_unstable();
        assert_eq!(ranks, [0, 1, 2, 3]);
        Ok(())
    }

    static LEFT_BEHIND: AtomicU64 = AtomicU64::new(0);

    fn left_behind(_: &TaskContext<'_>, _: TaskPayload) {
        LEFT_BEHIND.fetch_add(1, Ordering::AcqRel);
    }

    static LEFT_BEHIND_KIND: TaskKind = TaskKind {
        name: "test.left_behind",
        run: left_behind,
    };

    /// A frame worker woken for a task, asked to leave before it found it, passes the wake
    /// on as it leaves: the other frame worker, asleep, runs the task. The post is played by
    /// hand, so that the one woken is the one that leaves.
    #[test]
    fn a_worker_that_leaves_passes_its_wake_on() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let config = SchedulerConfig::for_tests(2, 0);
        let scheduler = Scheduler::start(&config, &topology)?;
        let shared = &scheduler.shared;
        let frame_sleepers = &shared.sleep.sleepers[Family::Frame.rank()];
        assert!(until(|| frame_sleepers.count() == 2));
        // The task in the global queue, nobody told yet.
        let posted = shared
            .pool
            .put(PooledTask::Fixed {
                kind: &LEFT_BEHIND_KIND,
                payload: TaskPayload::default(),
            })
            .map_err(|_| TaskError::PoolFull)?;
        let shelf = Shelf::Band(Band::Frame);
        assert!(
            shared
                .globals
                .push(shelf, TaskRef::pooled(posted.slot))
                .is_ok()
        );
        // One worker is woken for the task as a post wakes — counted as searching, its bit
        // taken — and asked to leave before it runs: it sees it must leave before it looks
        // for the task. Its bit is taken first: a wake from nowhere before that only delays
        // the play (it sleeps again), one after it finds the task itself, which the test
        // also accepts.
        let leaving = (0..shared.worker_places)
            .find(|place| shared.slots[*place].occupant() == Occupant::FrameWorker)
            .ok_or(TaskError::Stopping)?;
        assert!(until(|| {
            shared.sleep.begin_search(Family::Frame);
            if frame_sleepers.remove(leaving, Ordering::SeqCst) {
                return true;
            }
            // Awake by itself for now: given back, tried again once it sleeps.
            shared.sleep.end_search(Family::Frame);
            false
        }));
        assert!(shared.slots[leaving].state.ask_to_leave());
        super::unpark_participant(shared, leaving);
        assert!(
            until(|| LEFT_BEHIND.load(Ordering::Acquire) == 1),
            "the wake left with the worker: the task waits forever"
        );
        Ok(())
    }

    /// Whether the timer of the busy keeper fired.
    static KEEPER_FIRED: AtomicBool = AtomicBool::new(false);

    fn fire_keeper(_: &TaskContext<'_>, _: TaskPayload) {
        KEEPER_FIRED.store(true, Ordering::Release);
    }

    static FIRE_KEEPER: TaskKind = TaskKind {
        name: "test.fire_keeper",
        run: fire_keeper,
    };

    /// A scheduler on `cores` cores of one level, one worker of frame and `service` workers of
    /// service, whose provider refuses the thread of the timekeeper: the workers of service keep
    /// time themselves. Started, its workers of service all parked, not only their bits posed: a
    /// worker before the last look of its sleep would see the task of the test and take it itself.
    fn keepers_scheduler(cores: u16, service: u32) -> Result<Scheduler, TaskError> {
        let topology = CpuTopology::given_one_level(cores)?;
        let config = SchedulerConfig::for_tests(1, service);
        let scheduler = Scheduler::start_with(
            &config,
            &topology,
            Box::new(crate::test_support::WithoutTimekeeper),
        )?;
        assert!(until(|| service_asleep(&scheduler)));
        Ok(scheduler)
    }

    /// Sets a deadline no test reaches: the place of the worker of service that keeps the time,
    /// every worker of service parked again.
    fn keeper_of_a_far_deadline(scheduler: &Scheduler) -> Result<usize, TaskError> {
        let shared = &scheduler.shared;
        let far = shared
            .clock
            .now()
            .saturating_add(NanoDuration::from_duration(FAR_DUE));
        crate::sleep::Sleep::set_deadline(
            shared,
            Some((far, &NOTHING_DUE, TaskPayload::default())),
        );
        assert!(until(
            || shared.sleep.keeper_place().is_some() && service_asleep(scheduler)
        ));
        shared.sleep.keeper_place().ok_or(TaskError::Stopping)
    }

    /// The keeper of time, not counted as searching, takes a long task while a deadline is
    /// set: it hands the role over, and a timer fires while the task still runs. The play is made
    /// by hand: a phantom searcher, there while the task is posted only, keeps the post from
    /// waking anyone, and the keeper is woken directly, as a deadline set again wakes it; nobody
    /// searches when it hands the role over. No clock is read: the task lasts until the test saw
    /// the role taken and the timer fired.
    #[test]
    fn a_keeper_that_takes_work_hands_its_timer_over() -> Result<(), TaskError> {
        let scheduler = keepers_scheduler(TEST_CORES, 2)?;
        let keeper = keeper_of_a_far_deadline(&scheduler)?;
        let shared = &scheduler.shared;
        let release = std::sync::Arc::new(AtomicBool::new(false));
        let released = Lift::releasing(&release);
        let held = std::sync::Arc::clone(&release);
        // A phantom searcher: the post wakes nobody, no chain follows.
        shared.sleep.begin_search(Family::Service);
        let busy = scheduler.spawn_boxed(
            Band::Service,
            crate::fixed::TaskTraits::default(),
            Box::new(move |_| held_until(&held)),
        )?;
        shared.sleep.end_search(Family::Service);
        // The keeper woken directly: it takes the task, the other sleeps on.
        super::unpark_participant(shared, keeper);
        assert!(
            until(|| shared
                .sleep
                .keeper_place()
                .is_some_and(|place| place != keeper)),
            "the busy keeper did not hand its role over"
        );
        crate::sleep::Sleep::set_deadline(
            shared,
            Some((shared.clock.now(), &FIRE_KEEPER, TaskPayload::default())),
        );
        assert!(
            until(|| KEEPER_FIRED.load(Ordering::Acquire)),
            "the timer waited for its busy keeper"
        );
        assert!(!scheduler.is_finished(busy), "the keeper was not busy");
        drop(released);
        Ok(())
    }

    /// The place of the participant that ran the task a counted keeper finds, plus one, by test.
    static KEEPER_COUNTED_RAN: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];

    fn keeper_counted_ran(ctx: &TaskContext<'_>, payload: TaskPayload) {
        if let Some(ran) = usize::try_from(payload.0[0])
            .ok()
            .and_then(|at| KEEPER_COUNTED_RAN.get(at))
        {
            ran.store(ctx.participant + 1, Ordering::Release);
        }
    }

    static KEEPER_COUNTED_TASK: TaskKind = TaskKind {
        name: "test.keeper_counted",
        run: keeper_counted_ran,
    };

    /// The keeper of time `keeper` woken without being counted (as a deadline set again wakes
    /// it), then held in its search, counted there and alone, while the returned guard stands.
    fn counted_keeper(scheduler: &Scheduler, keeper: usize) -> Lift<'_> {
        let shared = &scheduler.shared;
        let state = &shared.slots[keeper].state;
        let search = Lift::holding(&state.hold_in_search);
        // Any spinning at all: its first look comes before it reads the clock.
        shared.tunables.spin_ns[Family::Service.rank()].store(1, Ordering::Relaxed);
        super::unpark_participant(shared, keeper);
        assert!(until(|| state.held_in_search.load(Ordering::Acquire)));
        assert_eq!(shared.sleep.searching(Family::Service), 1);
        search
    }

    /// The wakes the workers of `scheduler` received, and the calls that hand the role over. A
    /// role handed over by a counted keeper wakes nobody more when the chain woke one already:
    /// only the calls tell it.
    fn wakes_and_hand_overs(scheduler: &Scheduler) -> (u64, u64) {
        let shared = &scheduler.shared;
        let wakes = shared
            .slots
            .iter()
            .map(|slot| slot.counters.get(crate::counters::Counter::WakesReceived))
            .sum();
        (wakes, shared.sleep.hand_overs.load(Ordering::Relaxed))
    }

    /// The keeper of time woken without being counted (as a deadline set again wakes it)
    /// spins — counted as searching — and finds a task posted meanwhile: counted when it finds
    /// it, it hands no role over; the chain alone wakes one worker (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 3).
    /// The keeper is held in its search until the post returned: the post made its look at the
    /// searchers while the keeper was counted, so it wakes nobody itself.
    #[test]
    fn a_keeper_counted_when_it_finds_work_hands_nothing_over() -> Result<(), TaskError> {
        let scheduler = keepers_scheduler(6, 3)?;
        let keeper = keeper_of_a_far_deadline(&scheduler)?;
        let service = &scheduler.shared.sleep.sleepers[Family::Service.rank()];
        let before = wakes_and_hand_overs(&scheduler);
        let search = counted_keeper(&scheduler, keeper);
        scheduler.spawn_fixed(
            &KEEPER_COUNTED_TASK,
            TaskPayload([0, 0, 0, 0]),
            Band::Service,
        )?;
        drop(search);
        assert!(until(|| KEEPER_COUNTED_RAN[0].load(Ordering::Acquire) != 0));
        assert_eq!(KEEPER_COUNTED_RAN[0].load(Ordering::Acquire), keeper + 1);
        assert!(until(|| service.count() == 3));
        assert_eq!(
            wakes_and_hand_overs(&scheduler),
            (before.0 + 1, before.1),
            "a counted keeper handed its role over"
        );
        Ok(())
    }

    /// The wakes of workers of service for one task posted, a deadline set or not: three
    /// workers, so that a wake more than that of the post and that of the chain finds a sleeper.
    fn wakes_for_one_task(deadline: bool) -> Result<u64, TaskError> {
        let scheduler = keepers_scheduler(6, 3)?;
        if deadline {
            keeper_of_a_far_deadline(&scheduler)?;
        }
        let service = &scheduler.shared.sleep.sleepers[Family::Service.rank()];
        let (before, _) = wakes_and_hand_overs(&scheduler);
        let posted = scheduler.spawn_boxed(
            Band::Service,
            crate::fixed::TaskTraits::default(),
            Box::new(|_| {}),
        )?;
        assert!(until(|| scheduler.is_finished(posted)));
        assert!(until(|| service.count() == 3));
        Ok(wakes_and_hand_overs(&scheduler).0 - before)
    }

    /// The same task, a worker of service keeper of time or not: the keeper adds no wake of its
    /// own to that of the post and that of the chain.
    #[test]
    fn a_keeper_costs_no_wake_for_a_task() -> Result<(), TaskError> {
        assert_eq!(wakes_for_one_task(false)?, 2);
        assert_eq!(
            wakes_for_one_task(true)?,
            2,
            "the keeper added wakes for one task"
        );
        Ok(())
    }

    /// The other order of the same play: the counted keeper finds the task and gives its count
    /// back between the push of the post and its look at the searchers. The post then sees nobody
    /// searching and wakes a worker too: one wake more than the chain, for nothing, and still no
    /// role handed over. Allowed (§3.9): a poster that reads no searcher must wake, or a wake
    /// could be lost.
    #[test]
    fn a_post_that_looks_after_the_find_wakes_one_more() -> Result<(), TaskError> {
        let scheduler = keepers_scheduler(6, 3)?;
        let keeper = keeper_of_a_far_deadline(&scheduler)?;
        let shared = &scheduler.shared;
        let service = &shared.sleep.sleepers[Family::Service.rank()];
        let before = wakes_and_hand_overs(&scheduler);
        let search = counted_keeper(&scheduler, keeper);
        // The push of the post alone, its look at the searchers still to come.
        let posted = shared
            .pool
            .put(PooledTask::Fixed {
                kind: &KEEPER_COUNTED_TASK,
                payload: TaskPayload([1, 0, 0, 0]),
            })
            .map_err(|_| TaskError::PoolFull)?;
        assert!(
            shared
                .globals
                .push(Shelf::Band(Band::Service), TaskRef::pooled(posted.slot))
                .is_ok()
        );
        drop(search);
        assert!(until(|| KEEPER_COUNTED_RAN[1].load(Ordering::Acquire) != 0));
        assert_eq!(KEEPER_COUNTED_RAN[1].load(Ordering::Acquire), keeper + 1);
        assert!(until(|| service.count() == 3));
        assert_eq!(wakes_and_hand_overs(&scheduler), (before.0 + 1, before.1));
        // Its look, now.
        crate::sleep::notify(shared, Family::Service, 0);
        assert!(until(|| service.count() == 3));
        assert_eq!(wakes_and_hand_overs(&scheduler), (before.0 + 2, before.1));
        Ok(())
    }

    fn primed(_: crate::fixed::TaskPayload) -> Result<(), t3dd_base::ErrorCode> {
        Ok(())
    }

    /// A priming task that does nothing.
    static PRIMED: crate::priming::PrimingKind = crate::priming::PrimingKind {
        name: "test.primed",
        run: primed,
    };

    /// Its enlistment.
    fn primed_spec() -> crate::priming::PrimingSpec {
        crate::priming::PrimingSpec {
            kind: &PRIMED,
            payload: TaskPayload::default(),
            module: t3dd_base::ModuleName("test.priming"),
        }
    }

    /// The tasks a test of the reads posts, and those that ran.
    static COUNTED_RAN: AtomicU64 = AtomicU64::new(0);

    fn counted(_: &TaskContext<'_>, _: TaskPayload) {
        COUNTED_RAN.fetch_add(1, Ordering::AcqRel);
    }

    static COUNTED: TaskKind = TaskKind {
        name: "test.counted",
        run: counted,
    };

    /// The rounds of the test of the reads, each a burst of tasks then a rest of every worker.
    const ROUNDS: u64 = 100;
    /// The tasks of a round.
    const PER_ROUND: u64 = 100;

    /// Without an enlistment, nothing is read for priming beyond the word of a departure and
    /// the number a birth reads: ten thousand tasks, a hundred rests, workers added.
    #[test]
    fn no_priming_reads_nothing() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(8)?;
        // Places for the families grown at half the rounds.
        let mut config = crate::test_support::growing((2, 1), (4, 2));
        let scheduler = Scheduler::start(&config, &topology)?;
        let asleep = |scheduler: &Scheduler| {
            until(|| {
                let status = scheduler.status();
                status.asleep.iter().sum::<u32>() == status.live_workers
            })
        };
        for round in 1..=ROUNDS {
            for at in 0..PER_ROUND {
                let band = if at % 2 == 0 {
                    Band::Frame
                } else {
                    Band::Service
                };
                scheduler.spawn_fixed(&COUNTED, TaskPayload::default(), band)?;
            }
            assert!(until(
                || COUNTED_RAN.load(Ordering::Acquire) == round * PER_ROUND
            ));
            assert!(asleep(&scheduler));
            if round == ROUNDS / 2 {
                config.frame_workers = Count::Set(4);
                config.service_workers = Count::Set(2);
                scheduler.apply(&config, &topology)?;
                assert!(until(|| scheduler.status().live_workers == 6));
            }
        }
        assert_eq!(
            scheduler.shared.priming.looks.load(Ordering::Relaxed),
            0,
            "a read made for priming without an enlistment"
        );
        Ok(())
    }

    /// Let go of the hold of the test of a request during a run.
    static CHAIN_GO: AtomicBool = AtomicBool::new(false);
    static CHAIN_HOLDING: AtomicBool = AtomicBool::new(false);
    /// The tasks of the chain left to run.
    static CHAIN_LEFT: AtomicU64 = AtomicU64::new(0);
    /// What the last task of the chain read: the reads made for priming, plus one, the calls
    /// out of line of the looks with a request, and whether the request was still posed on its
    /// worker.
    static CHAIN_LOOKS: AtomicU64 = AtomicU64::new(0);
    static CHAIN_CALLS: AtomicU64 = AtomicU64::new(0);
    static CHAIN_ASKED: AtomicBool = AtomicBool::new(false);

    /// The tasks of an image the chain runs, each posting the next in its own queue.
    const CHAIN: u64 = 1_000;

    fn chain(ctx: &TaskContext<'_>, payload: TaskPayload) {
        if CHAIN_LEFT.fetch_sub(1, Ordering::AcqRel) > 1 {
            let _ = ctx.spawn_fixed(&CHAIN_KIND, payload, Band::Frame);
        } else {
            CHAIN_CALLS.store(
                ctx.shared.priming.asked_calls.load(Ordering::Relaxed),
                Ordering::Release,
            );
            CHAIN_LOOKS.store(
                ctx.shared.priming.looks.load(Ordering::Relaxed) + 1,
                Ordering::Release,
            );
            CHAIN_ASKED.store(
                crate::participant::priming_asked(
                    ctx.shared.slots[ctx.participant]
                        .state
                        .departure
                        .load(Ordering::Acquire),
                ),
                Ordering::Release,
            );
        }
    }

    static CHAIN_KIND: TaskKind = TaskKind {
        name: "test.chain",
        run: chain,
    };

    /// Holds its worker until the test lets go, by a guard (`Lift`) whatever way it ends, its
    /// chain posted in its own queue; at most the bound of a whole test, as a last resort
    /// (`held_until`).
    fn chain_hold(ctx: &TaskContext<'_>, payload: TaskPayload) {
        let _ = ctx.spawn_fixed(&CHAIN_KIND, payload, Band::Frame);
        CHAIN_HOLDING.store(true, Ordering::Release);
        held_until(&CHAIN_GO);
    }

    static CHAIN_HOLD: TaskKind = TaskKind {
        name: "test.chain_hold",
        run: chain_hold,
    };

    /// A worker of frame asked to play while it runs a chain of tasks of an image, a run open:
    /// a thousand tasks read nothing more for priming — not the table, not the runs open — and
    /// its request stays posed; it plays at its rest.
    #[test]
    fn a_frame_worker_with_a_request_reads_nothing_more_per_task() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let config = SchedulerConfig::for_tests(1, 0);
        let scheduler = Scheduler::start(&config, &topology)?;
        let go = Lift::releasing(&CHAIN_GO);
        CHAIN_LEFT.store(CHAIN, Ordering::Release);
        scheduler.open_frame_run();
        scheduler.spawn_fixed(&CHAIN_HOLD, TaskPayload::default(), Band::Frame)?;
        assert!(until(|| CHAIN_HOLDING.load(Ordering::Acquire)));
        let priming = scheduler.enlist_priming(primed_spec())?;
        let before = scheduler.shared.priming.looks.load(Ordering::Relaxed);
        let calls_before = scheduler.shared.priming.asked_calls.load(Ordering::Relaxed);
        drop(go);
        assert!(until(|| CHAIN_LOOKS.load(Ordering::Acquire) != 0));
        assert_eq!(
            CHAIN_LOOKS.load(Ordering::Acquire) - 1,
            before,
            "a task of the chain read for priming"
        );
        assert_eq!(
            CHAIN_CALLS.load(Ordering::Acquire),
            calls_before,
            "a task of the chain called out of line for priming"
        );
        assert!(
            CHAIN_ASKED.load(Ordering::Acquire),
            "played between two tasks of an image"
        );
        assert!(until(
            || priming.state() == crate::priming::PrimingState::Played
        ));
        scheduler.close_frame_run();
        Ok(())
    }

    /// The state of the scheduler whose worker panics at its next turn, by its address; 0:
    /// none. Posed by one test at a time (`FAULTS_ALONE`).
    static ENGINE_FAULT: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
    /// The tests that pose a fault of the engine, one at a time.
    static FAULTS_ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Whether the fault stays posed: every worker panics at each turn, until the test takes it
    /// off.
    static ENGINE_FAULT_STAYS: AtomicBool = AtomicBool::new(false);

    /// Tests only: the code of the crate panics here, out of every guard, when a test posed the
    /// fault for this scheduler: once, or at each turn while it stays.
    pub(crate) fn engine_fault(shared: &crate::participant::Shared) {
        let at = core::ptr::from_ref(shared).addr();
        if ENGINE_FAULT.load(Ordering::Relaxed) == at
            && (ENGINE_FAULT_STAYS.load(Ordering::Acquire)
                || ENGINE_FAULT
                    .compare_exchange(at, 0, Ordering::AcqRel, Ordering::Relaxed)
                    .is_ok())
        {
            panic!("a fault of the engine posed by a test");
        }
    }

    /// The threads of the workers of frame of `scheduler` in their places now.
    fn frame_threads(scheduler: &Scheduler) -> Vec<std::thread::ThreadId> {
        scheduler
            .shared
            .slots
            .iter()
            .filter(|slot| slot.occupant() == Occupant::FrameWorker)
            .filter_map(|slot| {
                crate::participant::read_cell(&slot.thread, |thread| {
                    thread.as_ref().map(crate::participant::PlacedThread::id)
                })
            })
            .collect()
    }

    /// Once the one worker of frame of `scheduler` sleeps, poses a fault of the engine on its
    /// next turn, wakes it by a task posted for it, and waits until it left: the fault was not
    /// taken up. A new worker may have taken its place, when it had played anything.
    fn engine_fault_ends_the_worker(scheduler: &Scheduler) -> Result<(), TaskError> {
        let shared = &scheduler.shared;
        assert!(until(|| shared.sleep.sleepers[Family::Frame.rank()]
            .count()
            == 1));
        let before = frame_threads(scheduler);
        assert_eq!(before.len(), 1);
        ENGINE_FAULT.store(core::ptr::from_ref(&**shared).addr(), Ordering::Release);
        scheduler.spawn_fixed(&AFTER_KIND, TaskPayload::default(), Band::Frame)?;
        assert!(
            until(|| scheduler.status().worker_panics_engine == 1
                && !frame_threads(scheduler).contains(&before[0])),
            "the panic of the engine was taken up"
        );
        Ok(())
    }

    /// One worker of frame, none of service, the test thread attached as `Main` to wait.
    fn one_frame_worker() -> Result<(Scheduler, crate::participant::AttachedThread), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let config = SchedulerConfig::for_tests(1, 0);
        let scheduler = Scheduler::start(&config, &topology)?;
        let me = scheduler.attach_current_thread(
            crate::participant::AttachedRole::Main,
            crate::threads::CoreOccupancy::Sleeping,
        )?;
        Ok((scheduler, me))
    }

    /// A panic of the code of the crate on a worker, out of every guard, is not taken up: the
    /// worker gives its place back and leaves, the stop waits for nothing, and the panic is
    /// counted as one of the engine.
    #[test]
    fn a_panic_of_the_engine_is_not_taken_up_and_gives_the_place_back() -> Result<(), TaskError> {
        let _alone = FAULTS_ALONE.locked();
        let (scheduler, me) = one_frame_worker()?;
        engine_fault_ends_the_worker(&scheduler)?;
        let shared = &scheduler.shared;
        // It played nothing: no worker is born in its place.
        assert!(
            until(|| scheduler.status().live_workers == 0
                && (0..shared.worker_places)
                    .all(|place| shared.slots[place].occupant() == Occupant::Free)),
            "a place of worker is still held"
        );
        let status = scheduler.status();
        assert_eq!(
            (
                status.worker_panics_application,
                status.worker_panics_engine
            ),
            (0, 1)
        );
        drop(me);
        assert_eq!(scheduler.stop().workers_left, 0);
        Ok(())
    }

    /// A worker that leaves after a panic not taken up says its cache of the graphs clean, as on
    /// its ordinary way out: its place announces the mark of a participant gone, so that no body
    /// retired waits for it.
    #[test]
    fn a_worker_that_leaves_after_a_panic_not_taken_up_says_its_cache_clean()
    -> Result<(), TaskError> {
        let _alone = FAULTS_ALONE.locked();
        let (scheduler, me) = one_frame_worker()?;
        let shared = &scheduler.shared;
        let place = (0..shared.worker_places)
            .find(|place| shared.slots[*place].occupant() == Occupant::FrameWorker)
            .ok_or(TaskError::Stopping)?;
        assert_ne!(
            shared.graphs.announced_at(place),
            Some(u64::MAX),
            "the worker of frame is said gone before it left"
        );
        engine_fault_ends_the_worker(&scheduler)?;
        assert_eq!(
            shared.graphs.announced_at(place),
            Some(u64::MAX),
            "the worker left after a panic not taken up with its cache not said clean"
        );
        drop(me);
        assert_eq!(scheduler.stop().workers_left, 0);
        Ok(())
    }

    /// A task of the reserve catches itself a panic of its code that crossed a guard of the
    /// crate; a fault of the engine on the same worker then is not taken up: the mark the guard
    /// left holds the number of the panic caught, not of this one.
    #[test]
    fn a_panic_caught_outside_the_crate_leaves_no_application_mark() -> Result<(), TaskError> {
        let _alone = FAULTS_ALONE.locked();
        let (scheduler, mut me) = one_frame_worker()?;
        let handle = scheduler.spawn_boxed(
            Band::Frame,
            crate::fixed::TaskTraits::default(),
            Box::new(|_| {
                let caught = std::panic::catch_unwind(|| {
                    let _call = crate::diagnostics::ApplicationCall::begin();
                    panic!("a panic of the task, caught by the task");
                });
                assert!(caught.is_err());
            }),
        )?;
        assert_eq!(
            me.wait_task(handle),
            Ok(crate::participant::WaitReport::Done)
        );
        engine_fault_ends_the_worker(&scheduler)?;
        assert_eq!(scheduler.status().worker_panics_engine, 1);
        Ok(())
    }

    /// An exclusive node whose code panics through a guard of the crate around a call to the
    /// code of the application: the guard marks the thread, and the protection of the node
    /// catches the panic.
    struct PanicsThroughAGuard;

    impl crate::graph::ExclusiveTask for PanicsThroughAGuard {
        fn run(
            &self,
            _: &TaskContext<'_>,
            _: &mut dyn crate::graph::RunInput,
        ) -> Result<crate::graph::ExclusiveOutcome, crate::graph::TaskFault> {
            let _call = crate::diagnostics::ApplicationCall::begin();
            panic!("a node of the test panics through a guard");
        }
    }

    /// A port of end that keeps nothing.
    struct Forgets;

    impl crate::graph::CompletionPort for Forgets {
        fn finish(
            &self,
            _: Box<dyn crate::graph::RunInput>,
            _: &crate::graph::RunReport,
            _: crate::graph::RunOutcome,
        ) {
        }
    }

    /// A node run by a worker catches, by its protection, a panic of its code that crossed a
    /// guard of the crate; a fault of the engine on the same worker then is not taken up: the
    /// mark the guard left holds the number of the panic the node caught, not of this one.
    #[test]
    fn a_panic_caught_by_a_node_leaves_no_application_mark() -> Result<(), TaskError> {
        let _alone = FAULTS_ALONE.locked();
        let (scheduler, mut me) = one_frame_worker()?;
        let slot = crate::test_support::reserved_slot(&scheduler);
        crate::test_support::installed(
            &scheduler,
            slot,
            crate::graph::GraphSpec::new(
                "test",
                vec![crate::graph::NodeSpec::new(
                    "panics",
                    t3dd_base::test_support::TEST_MODULE,
                    crate::graph::NodeKind::Exclusive(Box::new(PanicsThroughAGuard)),
                )],
            ),
        );
        let port = scheduler
            .register_port(std::sync::Arc::new(Forgets))
            .map_err(|_| TaskError::Stopping)?;
        let ticket = me
            .run_graph_owned(
                slot,
                Band::Frame,
                crate::graph::VersionBase(0),
                Box::new(crate::graph::NoInput),
                port,
            )
            .map_err(|_| TaskError::Stopping)?;
        assert!(
            until(|| matches!(
                me.wait(ticket),
                Ok(crate::participant::RunWait::Finished(_))
            )),
            "the run never ended"
        );
        engine_fault_ends_the_worker(&scheduler)?;
        assert_eq!(scheduler.status().worker_panics_engine, 1);
        Ok(())
    }

    /// Under `task.panic.on_system = stop`, a task of the reserve that panics on a worker is not
    /// taken up: the worker leaves, the panic is counted as one of the application that stops the
    /// engine, and the topic `task.worker_panicked` has it to tell, with its place and its origin.
    #[test]
    fn on_system_stop_takes_up_no_panic() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(1, 0);
        config.graph.panic_on_system = crate::graph::PanicPolicy::Stop;
        let scheduler = Scheduler::start(&config, &topology)?;
        let place = (0..scheduler.shared.worker_places)
            .find(|place| scheduler.shared.slots[*place].occupant() == Occupant::FrameWorker)
            .ok_or(TaskError::Stopping)?;
        let before = frame_threads(&scheduler);
        assert_eq!(before.len(), 1);
        scheduler.spawn_boxed(
            Band::Frame,
            crate::fixed::TaskTraits::default(),
            Box::new(|_| panic!("a task of the test panics under stop")),
        )?;
        assert!(
            until(|| scheduler.stopping_worker_panic_count() == 1
                && !frame_threads(&scheduler).contains(&before[0])),
            "the panic was taken up"
        );
        let status = scheduler.status();
        assert_eq!(
            (
                status.worker_panics_application,
                status.worker_panics_engine
            ),
            (1, 0)
        );
        let (told, word) = scheduler
            .shared
            .signals
            .read(crate::diagnostics::Signal::WorkerPanicked);
        assert_eq!(told, 1, "the topic has the panic to tell");
        let [at, kind] = t3dd_base::pair_of_word(word);
        assert_eq!(usize::try_from(at).ok(), Some(place));
        let (_, origin) = crate::diagnostics::panic_kind_parts(kind);
        assert_eq!(origin, 0, "the origin: the application");
        Ok(())
    }

    /// Under `task.panic.on_system = stop`, the one worker of service panics twice in a row: each
    /// time it leaves, and a new one plays the work of the service that waits, which the stop of
    /// a host may await. Fault posed: nobody takes its place → the work is never played.
    #[test]
    fn the_last_worker_of_service_lost_to_a_panic_is_replaced() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.graph.panic_on_system = crate::graph::PanicPolicy::Stop;
        let scheduler = Scheduler::start(&config, &topology)?;
        let service = |run: Box<dyn FnOnce(&TaskContext<'_>) + Send>| {
            scheduler.spawn_boxed(Band::Service, crate::fixed::TaskTraits::default(), run)
        };
        for panics in 1..=2 {
            service(Box::new(|_| {
                panic!("a task of the service panics under stop")
            }))?;
            let played = std::sync::Arc::new(AtomicBool::new(false));
            let mark = std::sync::Arc::clone(&played);
            service(Box::new(move |_| mark.store(true, Ordering::Release)))?;
            assert!(
                until(|| played.load(Ordering::Acquire)),
                "the work of the service waits for a worker after the panic {panics}"
            );
            assert_eq!(scheduler.status().worker_panics_application, panics);
        }
        assert_eq!(scheduler.shared.workers_of(Family::Service), 1);
        Ok(())
    }

    /// Under `task.panic.on_system = stop`, the one worker of frame panics twice in a row, a worker
    /// of service at rest: each time a new one plays the work of the image that waits, whether the
    /// service never helps the frame, or helps it and leaves the last task to the fast family. Each
    /// panic stays counted as one that stops the engine. Fault posed: nobody takes its place → the
    /// work is never played.
    #[test]
    fn the_last_worker_of_frame_lost_to_a_panic_is_replaced() -> Result<(), TaskError> {
        use crate::participant::Choice;
        // Two levels: a helper of service leaves the last task to the fast family
        // (`task.tail_fast_only`).
        let topology = CpuTopology::given_levels(&[("Performance", 2), ("Efficiency", 2)])?;
        for helps in [Choice::Off, Choice::On] {
            let mut config = SchedulerConfig::for_tests(1, 1);
            config.graph.panic_on_system = crate::graph::PanicPolicy::Stop;
            config.service_helps_frame = helps;
            let scheduler = Scheduler::start(&config, &topology)?;
            let frame = |run: Box<dyn FnOnce(&TaskContext<'_>) + Send>| {
                scheduler.spawn_boxed(Band::Frame, crate::fixed::TaskTraits::default(), run)
            };
            for panics in 1..=2 {
                frame(Box::new(|_| panic!("a task of an image panics under stop")))?;
                assert!(until(|| scheduler.stopping_worker_panic_count() == panics));
                let played = std::sync::Arc::new(AtomicBool::new(false));
                let mark = std::sync::Arc::clone(&played);
                frame(Box::new(move |_| mark.store(true, Ordering::Release)))?;
                assert!(
                    until(|| played.load(Ordering::Acquire)),
                    "the work of the image waits for a worker after the panic {panics}, the help of the service {helps:?}"
                );
            }
            assert_eq!(scheduler.shared.workers_of(Family::Frame), 1);
        }
        Ok(())
    }

    /// A fault of the engine that every worker of service meets before it plays anything ends the
    /// replacements: the worker that played a task is replaced, the one born in its place, which
    /// played nothing, is not. Fault posed: every last worker replaced → workers are born and
    /// panic without end, and their threads never leave the state of the scheduler.
    #[test]
    fn a_worker_of_service_that_played_nothing_is_not_replaced() -> Result<(), TaskError> {
        let _alone = FAULTS_ALONE.locked();
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(0, 1), &topology)?;
        let shared = &scheduler.shared;
        let service = || {
            scheduler.spawn_boxed(
                Band::Service,
                crate::fixed::TaskTraits::default(),
                Box::new(|_| {}),
            )
        };
        let played = service()?;
        // The timekeeper in its place too: it took its own hold of the state, counted below.
        assert!(until(|| scheduler.is_finished(played)
            && service_asleep(&scheduler)
            && scheduler.shared.sleep.timekeeper_place().is_some()));
        // The thread of a worker at work holds the state of the scheduler twice, until its last
        // acts; one born and not begun, once. Births without end thus never go two holds under
        // this count.
        let holds = std::sync::Arc::strong_count(shared);
        ENGINE_FAULT_STAYS.store(true, Ordering::Release);
        ENGINE_FAULT.store(core::ptr::from_ref(&**shared).addr(), Ordering::Release);
        let waits = service();
        let ended = until(|| {
            scheduler.status().worker_panics_engine >= 2
                && std::sync::Arc::strong_count(shared) + 2 <= holds
        });
        // Taken off before anything may fail: the other tests pose a fault that comes once.
        ENGINE_FAULT.store(0, Ordering::Release);
        ENGINE_FAULT_STAYS.store(false, Ordering::Release);
        assert!(ended, "workers of service are born and panic without end");
        assert_eq!(scheduler.status().worker_panics_engine, 2);
        assert_eq!(shared.workers_of(Family::Service), 0);
        assert!(!scheduler.is_finished(waits?));
        assert_eq!(scheduler.stop().workers_left, 0);
        Ok(())
    }

    /// The place that ran `place_noted_due`, plus one.
    static FIRED_ON: AtomicU64 = AtomicU64::new(0);

    fn place_noted_due(ctx: &TaskContext<'_>, _: TaskPayload) {
        FIRED_ON.store(
            u64::try_from(ctx.participant).unwrap_or(u64::MAX - 1) + 1,
            Ordering::Release,
        );
    }

    static PLACE_NOTED_DUE: TaskKind = TaskKind {
        name: "test.place_noted_due",
        run: place_noted_due,
    };

    /// The thread of the timekeeper, attached as a participant, fires what is due itself, on its
    /// own place: the task of the timers never waits for a worker of service, whatever its class
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    #[test]
    fn the_timekeeper_fires_what_is_due_on_its_own_place() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let config = SchedulerConfig::for_tests(1, 1);
        let scheduler = Scheduler::start(&config, &topology)?;
        let shared = &scheduler.shared;
        assert!(until(|| shared.sleep.timekeeper_place().is_some()));
        scheduler.arm_timer(crate::timer::TimerSpec {
            name: "test.place_noted_due",
            module: t3dd_base::test_support::TEST_MODULE,
            kind: &PLACE_NOTED_DUE,
            payload: TaskPayload::default(),
            first_due: shared.clock.now(),
            period: None,
            tolerance_ns: None,
        })?;
        assert!(until(|| FIRED_ON.load(Ordering::Acquire) != 0));
        let fired_on = usize::try_from(FIRED_ON.load(Ordering::Acquire) - 1).ok();
        assert_eq!(
            fired_on,
            shared.sleep.timekeeper_place(),
            "what was due ran on a worker"
        );
        assert!(fired_on.is_some_and(|place| place >= shared.worker_places));
        Ok(())
    }

    /// A scheduler of one worker of service, no worker of frame, its threads by `provider`,
    /// `config` changed by `change`; its timekeeper running when `provider` gives it.
    fn timekeeper_scheduler(
        change: impl FnOnce(&mut SchedulerConfig),
        provider: Box<dyn crate::threads::ThreadProvider>,
    ) -> Result<Scheduler, TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(0, 1);
        change(&mut config);
        Scheduler::start_with(&config, &topology, provider)
    }

    /// The listing of the thread of the timekeeper in `task.thread.list`, if it is listed.
    fn timekeeper_listed(scheduler: &Scheduler) -> Option<crate::threads::ThreadRecord> {
        scheduler
            .shared
            .threads
            .list()
            .into_iter()
            .find(|record| record.kind == crate::threads::ThreadKind::Timekeeper)
    }

    /// Nothing: the timer of the test whose deadline is in place, far away.
    fn nothing_due(_: &TaskContext<'_>, _: TaskPayload) {}

    static NOTHING_DUE: TaskKind = TaskKind {
        name: "test.nothing_due",
        run: nothing_due,
    };

    /// The instant `near_noted` ran, on the clock of the scheduler, plus one.
    static NEAR_FIRED_AT: AtomicU64 = AtomicU64::new(0);

    fn near_noted(ctx: &TaskContext<'_>, _: TaskPayload) {
        NEAR_FIRED_AT.store(ctx.shared.clock.now().0 + 1, Ordering::Release);
    }

    static NEAR_NOTED: TaskKind = TaskKind {
        name: "test.near_noted",
        run: near_noted,
    };

    /// Fixed (test): the deadline in place, far past every wait of the test.
    const FAR_DUE: Duration = Duration::from_secs(600);
    /// Fixed (test): how far ahead the nearer timer is posed.
    const NEAR_DUE: Duration = Duration::from_millis(20);
    /// Fixed (test): the most a timer told to the timekeeper may fire past its due on a loaded
    /// machine.
    const ON_TIME: Duration = Duration::from_secs(5);

    /// A deadline nearer than the one in place reaches the timekeeper directly: the only worker
    /// of service busy with a task of its band, a timer posed before the deadline in place fires
    /// at its due, not at the deadline the timekeeper slept until (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` amendment
    /// 38).
    #[test]
    fn a_nearer_deadline_reaches_the_timekeeper_past_a_busy_worker() -> Result<(), TaskError> {
        let scheduler = timekeeper_scheduler(|_| {}, Box::new(crate::threads::NativeThreads))?;
        let shared = &scheduler.shared;
        assert!(until(|| shared.sleep.timekeeper_place().is_some()));
        scheduler.arm_timer(crate::timer::TimerSpec {
            name: "test.far_due",
            module: t3dd_base::test_support::TEST_MODULE,
            kind: &NOTHING_DUE,
            payload: TaskPayload::default(),
            first_due: t3dd_base::Nanos(
                shared.clock.now().0 + NanoDuration::from_duration(FAR_DUE).0,
            ),
            period: None,
            tolerance_ns: Some(0),
        })?;
        let began = std::sync::Arc::new(AtomicBool::new(false));
        let release = std::sync::Arc::new(AtomicBool::new(false));
        let (running, held) = (
            std::sync::Arc::clone(&began),
            std::sync::Arc::clone(&release),
        );
        scheduler.spawn_boxed(
            Band::Service,
            crate::fixed::TaskTraits::default(),
            Box::new(move |_| {
                running.store(true, Ordering::Release);
                held_until(&held);
            }),
        )?;
        let released = Lift::releasing(&release);
        assert!(
            until(|| began.load(Ordering::Acquire)),
            "the worker is busy"
        );
        let due = shared.clock.now().0 + NanoDuration::from_duration(NEAR_DUE).0;
        scheduler.arm_timer(crate::timer::TimerSpec {
            name: "test.near_due",
            module: t3dd_base::test_support::TEST_MODULE,
            kind: &NEAR_NOTED,
            payload: TaskPayload::default(),
            first_due: t3dd_base::Nanos(due),
            period: None,
            tolerance_ns: Some(0),
        })?;
        let fired = until(|| NEAR_FIRED_AT.load(Ordering::Acquire) != 0);
        drop(released);
        assert!(fired, "the nearer timer never fired");
        let late = (NEAR_FIRED_AT.load(Ordering::Acquire) - 1).saturating_sub(due);
        assert!(
            late < NanoDuration::from_duration(ON_TIME).0,
            "the nearer timer fired {late} ns late"
        );
        Ok(())
    }

    fn panicking_on_the_timekeeper(_: &TaskContext<'_>, _: TaskPayload) {
        panic!("a timer of the test panics on the timekeeper");
    }

    static PANICKING_ON_THE_TIMEKEEPER: TaskKind = TaskKind {
        name: "test.panicking_on_the_timekeeper",
        run: panicking_on_the_timekeeper,
    };

    /// A timer that panics on the timekeeper under `task.panic.on_system = stop` ends its thread:
    /// its listing is given back as the panic unwinds, `task.thread.list` no longer shows it,
    /// and the stop no longer waits for it.
    #[test]
    fn the_timekeeper_gives_its_listing_back_after_a_panic_not_taken_up() -> Result<(), TaskError> {
        let scheduler = timekeeper_scheduler(
            |config| config.graph.panic_on_system = crate::graph::PanicPolicy::Stop,
            Box::new(crate::threads::NativeThreads),
        )?;
        let shared = &scheduler.shared;
        assert!(until(|| shared.sleep.timekeeper_place().is_some()));
        assert!(
            timekeeper_listed(&scheduler).is_some(),
            "the timekeeper listed"
        );
        scheduler.arm_timer(crate::timer::TimerSpec {
            name: "test.panicking_on_the_timekeeper",
            module: t3dd_base::test_support::TEST_MODULE,
            kind: &PANICKING_ON_THE_TIMEKEEPER,
            payload: TaskPayload::default(),
            first_due: shared.clock.now(),
            period: None,
            tolerance_ns: Some(0),
        })?;
        assert!(
            until(|| timekeeper_listed(&scheduler).is_none()),
            "the listing of the timekeeper stayed after its panic"
        );
        assert!(until(|| !shared.sleep.timekeeper_alive()));
        Ok(())
    }

    /// The thread of the timekeeper has a place of its own: the attached threads
    /// `task.attached_participants_max` admits all take part beside it.
    #[test]
    fn the_attached_threads_all_take_part_beside_the_timekeeper() -> Result<(), TaskError> {
        let scheduler = timekeeper_scheduler(|_| {}, Box::new(crate::threads::NativeThreads))?;
        assert!(until(|| scheduler
            .shared
            .sleep
            .timekeeper_place()
            .is_some()));
        let attached = SchedulerConfig::default().attached_participants_max as usize;
        let together = std::sync::Barrier::new(attached + 1);
        let taken = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..attached)
                .map(|_| {
                    scope.spawn(|| {
                        let me = scheduler.attach_current_thread(
                            crate::participant::AttachedRole::Participant("test.beside"),
                            crate::threads::CoreOccupancy::Sleeping,
                        );
                        let _ = together.wait();
                        me.is_ok()
                    })
                })
                .collect();
            let _ = together.wait();
            threads
                .into_iter()
                .map(std::thread::ScopedJoinHandle::join)
                .filter(|taken| matches!(taken, Ok(true)))
                .count()
        });
        assert_eq!(taken, attached, "an attached thread was refused its place");
        Ok(())
    }

    /// Tests only: the threads of the system, the body of each thread whose name `holds` says
    /// held until the test lets it go, as a loaded machine keeps it off the cores; `waiting`
    /// counts the bodies held.
    pub(in crate::participant) struct HeldThreads {
        holds: fn(&str) -> bool,
        pub(in crate::participant) let_go: std::sync::Arc<AtomicBool>,
        waiting: std::sync::Arc<AtomicU64>,
    }

    impl HeldThreads {
        pub(in crate::participant) fn new(holds: fn(&str) -> bool) -> Self {
            Self {
                holds,
                let_go: std::sync::Arc::default(),
                waiting: std::sync::Arc::default(),
            }
        }
    }

    impl crate::threads::ThreadProvider for HeldThreads {
        fn spawn(
            &self,
            name: &str,
            stack_bytes: usize,
            body: Box<dyn FnOnce() + Send>,
        ) -> Result<(), TaskError> {
            let body: Box<dyn FnOnce() + Send> = if (self.holds)(name) {
                let let_go = std::sync::Arc::clone(&self.let_go);
                let waiting = std::sync::Arc::clone(&self.waiting);
                Box::new(move || {
                    waiting.fetch_add(1, Ordering::AcqRel);
                    // Let go by a guard of the test, whatever way it ends.
                    held_until(&let_go);
                    body();
                })
            } else {
                body
            };
            crate::threads::ThreadProvider::spawn(
                &crate::threads::NativeThreads,
                name,
                stack_bytes,
                body,
            )
        }

        fn max_threads(&self) -> u32 {
            u32::MAX
        }

        fn caller_may_block(&self) -> bool {
            true
        }
    }

    /// The thread of the timekeeper, held.
    fn holds_the_timekeeper(name: &str) -> bool {
        name == crate::sleep::TIMEKEEPER_THREAD
    }

    /// A worker of service, held: `t3dd-<role>-<place>`, as `spawn_worker` writes it.
    fn holds_a_worker_of_service(name: &str) -> bool {
        name.strip_prefix("t3dd-")
            .and_then(|rest| rest.rsplit_once('-'))
            .is_some_and(|(role, _)| role == Family::Service.name())
    }

    /// A growth asked from inside a task never waits for the thread of the timekeeper to take
    /// its place: the task ends while the thread is held, and the timekeeper runs once let go.
    #[test]
    fn a_growth_inside_a_task_never_waits_for_the_timekeeper() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let config = SchedulerConfig::for_tests(1, 0);
        let held = HeldThreads::new(holds_the_timekeeper);
        let let_go = std::sync::Arc::clone(&held.let_go);
        let scheduler = Scheduler::start_with(&config, &topology, Box::new(held))?;
        let released = Lift::releasing(&let_go);
        let control = scheduler.control();
        let mut grown = config;
        grown.service_workers = Count::Set(1);
        let applied = std::sync::Arc::new(AtomicBool::new(false));
        let done = std::sync::Arc::clone(&applied);
        scheduler.spawn_boxed(
            Band::Frame,
            crate::fixed::TaskTraits::default(),
            Box::new(move |_| {
                let _ = control.apply(&grown, &topology);
                done.store(true, Ordering::Release);
            }),
        )?;
        let ended = until(|| applied.load(Ordering::Acquire));
        drop(released);
        assert!(ended, "the growth inside a task waited for the timekeeper");
        assert!(until(|| scheduler
            .shared
            .sleep
            .timekeeper_place()
            .is_some()));
        Ok(())
    }

    /// Every worker, of the frame or of service, makes its arena and its cache before it
    /// poses its class (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): a worker of service never asks the global heap for them
    /// at a low class that a loaded machine keeps off the cores until the images of a steady
    /// state.
    #[test]
    fn a_worker_makes_what_it_keeps_before_it_poses_its_class() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(2, 2), &topology)?;
        let workers: Vec<usize> = (0..scheduler.shared.worker_places)
            .filter(|place| scheduler.shared.slots[*place].occupant() != Occupant::Free)
            .collect();
        assert_eq!(workers.len(), 4, "two workers of the frame, two of service");
        for place in workers {
            let state = &scheduler.shared.slots[place].state;
            assert!(until(|| state.provisioned.load(Ordering::Acquire) != 0));
            assert_eq!(
                state.provisioned.load(Ordering::Acquire),
                1,
                "the worker of place {place} posed its class before it made its arena and its cache"
            );
        }
        Ok(())
    }

    /// The start returns once every worker of service made what it keeps (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): the
    /// workers of service held, then let go by another thread once both are held and this start
    /// waits for them (the mark of its thread), its bound at the most of its range; the start
    /// returns with both provisioned.
    #[test]
    fn the_start_returns_with_every_worker_of_service_provisioned() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(1, 2);
        config.service_start_wait = NanoDuration::from_millis(u64::from(
            *crate::commands::TaskServiceSettings::START_WAIT_MS_RANGE.end(),
        ));
        let held = HeldThreads::new(holds_a_worker_of_service);
        let (let_go, waiting) = (
            std::sync::Arc::clone(&held.let_go),
            std::sync::Arc::clone(&held.waiting),
        );
        let waits = std::sync::Arc::new(AtomicBool::new(false));
        crate::participant::scheduler::START_WAIT_MARK.set(Some(std::sync::Arc::clone(&waits)));
        let releaser = std::thread::spawn(move || {
            // The workers let go as the guard falls, whatever way the wait ends.
            let released = Lift::releasing(&let_go);
            let both =
                until(|| waiting.load(Ordering::Acquire) == 2 && waits.load(Ordering::Acquire));
            drop(released);
            both
        });
        let scheduler = Scheduler::start_with(&config, &topology, Box::new(held));
        crate::participant::scheduler::START_WAIT_MARK.set(None);
        let scheduler = scheduler?;
        let provisioned = scheduler.shared.service_provisioned.load(Ordering::Acquire);
        assert!(
            releaser.join().unwrap_or(false),
            "both workers of service were held"
        );
        assert_eq!(
            provisioned, 2,
            "the start returned before its workers of service made what they keep"
        );
        Ok(())
    }

    /// Fixed (test): the bound of the start in the test of a worker of service held past it.
    const HELD_SERVICE_WAIT: NanoDuration = NanoDuration::from_millis(1);

    /// A worker of service held past `task.service.start_wait_ms`: the start returns all the
    /// same, says so to the journal, and the worker, let go, makes what it keeps.
    #[test]
    fn the_start_goes_on_past_its_bound_and_says_so() -> Result<(), TaskError> {
        // Only the records written after the start begins: the history is a ring that
        // overwrites its oldest.
        t3dd_journal::test_support::settle();
        let after = t3dd_journal::newest_sequence();
        let said = || {
            t3dd_journal::test_support::settle();
            t3dd_journal::test_support::count_after(
                after,
                Some(crate::CHANNEL),
                "did not wait longer for its workers of service",
            )
            .0
        };
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.service_start_wait = HELD_SERVICE_WAIT;
        let held = HeldThreads::new(holds_a_worker_of_service);
        let let_go = std::sync::Arc::clone(&held.let_go);
        let scheduler = Scheduler::start_with(&config, &topology, Box::new(held))?;
        let released = Lift::releasing(&let_go);
        let provisioned = || scheduler.shared.service_provisioned.load(Ordering::Acquire);
        assert_eq!(provisioned(), 0, "the held worker of service made nothing");
        assert!(until(|| said() > 0), "the start did not say it went on");
        drop(released);
        assert!(until(|| provisioned() == 1));
        Ok(())
    }

    /// Holds no thread: the threads of the system, as `NativeThreads` gives them.
    fn holds_nothing(_: &str) -> bool {
        false
    }

    /// The records of the channel `task` written past `after` that hold `text`, once every record
    /// written before is in the history.
    fn said_after(after: u64, text: &str) -> usize {
        t3dd_journal::test_support::settle();
        t3dd_journal::test_support::count_after(after, Some(crate::CHANNEL), text).0
    }

    /// What a start says as it stops waiting for its one waited worker, bounded by `bound`: only
    /// a start of that bound says it, whatever other tests start meanwhile.
    fn waited_went_on(bound: NanoDuration) -> String {
        format!(
            "did not wait longer for its waited workers: 0 of 1 came into their turns within task.service.start_wait_ms ({} ms)",
            bound.0 / t3dd_base::NS_PER_MS
        )
    }

    /// What a start says as it stops waiting for its workers of service, bounded by `bound`.
    fn service_went_on(bound: NanoDuration) -> String {
        format!(
            "made what they keep within task.service.start_wait_ms ({} ms)",
            bound.0 / t3dd_base::NS_PER_MS
        )
    }

    /// A scheduler of one worker of service at `economy` and one waited worker, its start
    /// bounded by `bound`, its waited worker held before its turns while `hold` is set and reading
    /// back the class `read_back` gives (0: the system's), its threads made by `threads`.
    fn start_waited(
        bound: NanoDuration,
        hold: &std::sync::Arc<AtomicBool>,
        read_back: u8,
        threads: HeldThreads,
    ) -> Result<Scheduler, TaskError> {
        use crate::participant::scheduler::{WAITED_HELD_AT_BIRTH, WAITED_READ_BACK_AT_BIRTH};
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(0, 1);
        config.service_class = Some(t3dd_topology::ThreadClass::Economy);
        config.waited_workers = 1;
        config.service_start_wait = bound;
        WAITED_HELD_AT_BIRTH.set(Some(std::sync::Arc::clone(hold)));
        WAITED_READ_BACK_AT_BIRTH.set(read_back);
        let started = Scheduler::start_with(&config, &topology, Box::new(threads));
        WAITED_HELD_AT_BIRTH.set(None);
        WAITED_READ_BACK_AT_BIRTH.set(0);
        started
    }

    /// Fixed (test): the first bound of the start of
    /// `the_start_says_once_it_stopped_waiting_for_its_waited_workers`, its own value and its own
    /// doubles, so that what it says is told from what other tests say.
    const WAITED_SAID_WAIT: NanoDuration = NanoDuration::from_millis(37);

    /// The waited worker held before its turns past the bound (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6 (b)): the
    /// start goes on, and says so once to the journal. The worker of service comes first in the
    /// same bound: a loaded machine that spends it all on that worker is told by the start itself,
    /// which then waits for no waited worker, and the start is made again within twice the bound.
    /// Fault seen failing: the warning not written — said 0 times.
    #[test]
    fn the_start_says_once_it_stopped_waiting_for_its_waited_workers() -> Result<(), TaskError> {
        t3dd_journal::test_support::settle();
        let after = t3dd_journal::newest_sequence();
        let mut bound = WAITED_SAID_WAIT;
        loop {
            let hold = std::sync::Arc::new(AtomicBool::new(false));
            let held = Lift::holding(&hold);
            let started = start_waited(bound, &hold, 0, HeldThreads::new(holds_nothing));
            // Raised before the start, which waits on it, and rebound after it, so that the guard
            // falls before the scheduler, whose stop waits for the worker held, whatever way the
            // test ends.
            let held = held;
            let line = waited_went_on(bound);
            let service_late = || said_after(after, &service_went_on(bound)) > 0;
            let seen = until(|| said_after(after, &line) > 0 || service_late());
            let said = said_after(after, &line);
            drop(held);
            started?.stop();
            assert!(seen, "the start did not say it stopped waiting");
            if !service_late() {
                assert_eq!(said, 1, "the start said it {said} times");
                return Ok(());
            }
            bound = NanoDuration(bound.0 * 2);
            assert!(
                bound <= SHARED_BOUND,
                "the worker of service was late in every start"
            );
        }
    }

    /// Fixed (test): the bound of the start of
    /// `the_wait_for_the_waited_workers_takes_what_is_left_of_the_bound`, long enough that a
    /// loaded machine starts its threads well within it.
    const SHARED_BOUND: NanoDuration = NanoDuration::from_millis(3_000);

    /// Fixed (test): how long that test keeps its worker of service held once its start waits for
    /// it, within `SHARED_BOUND`.
    const SERVICE_LATE: Duration = Duration::from_millis(1_800);

    /// The two waits of the start share one bound (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6 (b)): the worker of
    /// service held `SERVICE_LATE` once the start waits for it, the waited worker held past
    /// the bound; the start returns about `SHARED_BOUND` after its first wait began, never
    /// `SERVICE_LATE` later. Fault seen failing: the wait for the waited worker counting its bound
    /// from its own beginning — the start about `SERVICE_LATE + SHARED_BOUND` long.
    #[test]
    fn the_wait_for_the_waited_workers_takes_what_is_left_of_the_bound() -> Result<(), TaskError> {
        let threads = HeldThreads::new(holds_a_worker_of_service);
        let let_go = std::sync::Arc::clone(&threads.let_go);
        let waits = std::sync::Arc::new(AtomicBool::new(false));
        crate::participant::scheduler::START_WAIT_MARK.set(Some(std::sync::Arc::clone(&waits)));
        let began = std::sync::Arc::new(std::sync::Mutex::new(None));
        let releaser = {
            let began = std::sync::Arc::clone(&began);
            std::thread::spawn(move || {
                // The worker let go as the guard falls, whatever way the wait ends.
                let released = Lift::releasing(&let_go);
                let waiting = until(|| waits.load(Ordering::Acquire));
                *began.locked() = Some(Instant::now());
                std::thread::sleep(SERVICE_LATE);
                drop(released);
                waiting
            })
        };
        let hold = std::sync::Arc::new(AtomicBool::new(false));
        let held = Lift::holding(&hold);
        let started = start_waited(SHARED_BOUND, &hold, 0, threads);
        // Raised before the start, which waits on it, and rebound after it, so that the guard
        // falls before the scheduler, whose stop waits for the worker held, whatever way the test
        // ends.
        let held = held;
        let returned = Instant::now();
        crate::participant::scheduler::START_WAIT_MARK.set(None);
        drop(held);
        let waited = releaser.join().unwrap_or(false);
        started?.stop();
        let began = *began.locked();
        assert!(waited, "the start never waited for its worker of service");
        let long = began.map_or(Duration::MAX, |began| {
            returned.saturating_duration_since(began)
        });
        // Midway between the bound and the bound counted twice from two beginnings.
        let most = Duration::from_nanos(SHARED_BOUND.0) + SERVICE_LATE / 2;
        assert!(
            long < most,
            "the start waited {long:?} past its first wait, {most:?} at most"
        );
        Ok(())
    }

    /// Fixed (test): the bound of the start of
    /// `no_wait_for_the_waited_workers_follows_a_wait_for_service_past_its_bound`, its own value.
    const SERVICE_PAST_WAIT: NanoDuration = NanoDuration::from_millis(41);

    /// The wait for the workers of service passed its bound (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6 (b)): the start
    /// says so, and waits for no waited worker after it — nothing said of them. Fault seen
    /// failing: the wait for the waited workers following all the same — past the bound already,
    /// it says it stopped at once.
    #[test]
    fn no_wait_for_the_waited_workers_follows_a_wait_for_service_past_its_bound()
    -> Result<(), TaskError> {
        t3dd_journal::test_support::settle();
        let after = t3dd_journal::newest_sequence();
        let threads = HeldThreads::new(holds_a_worker_of_service);
        let let_go = std::sync::Arc::clone(&threads.let_go);
        let hold = std::sync::Arc::new(AtomicBool::new(false));
        let held = (Lift::releasing(&let_go), Lift::holding(&hold));
        let started = start_waited(SERVICE_PAST_WAIT, &hold, 0, threads);
        // Raised before the start, which waits on it, and rebound after it, so that the guard
        // falls before the scheduler, whose stop waits for the workers held, whatever way the test
        // ends.
        let held = held;
        let service_said = until(|| said_after(after, &service_went_on(SERVICE_PAST_WAIT)) > 0);
        let waited_said = said_after(after, &waited_went_on(SERVICE_PAST_WAIT));
        drop(held);
        started?.stop();
        assert!(
            service_said,
            "the start did not say it stopped waiting for the service"
        );
        assert_eq!(waited_said, 0, "a wait for the waited workers followed");
        Ok(())
    }

    /// Fixed (test): the bound of the start of `a_waited_worker_that_left_is_not_waited_for`,
    /// its own value, long enough that waiting it out is seen.
    const LEFT_WAIT: NanoDuration = NanoDuration::from_millis(9_007);

    /// A waited worker that left is not waited for (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6 (b)): born reading back
    /// the class of the workers of service, it leaves before its turns (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5
    /// (f)); the start returns well within its bound and says nothing of it. Fault seen failing:
    /// the start waiting for the count it started rather than for the waited workers alive —
    /// the whole bound, then said.
    #[test]
    fn a_waited_worker_that_left_is_not_waited_for() -> Result<(), TaskError> {
        t3dd_journal::test_support::settle();
        let after = t3dd_journal::newest_sequence();
        let economy = t3dd_topology::ThreadClass::Economy.byte() + 1;
        let hold = std::sync::Arc::new(AtomicBool::new(false));
        let begun = Instant::now();
        let started = start_waited(LEFT_WAIT, &hold, economy, HeldThreads::new(holds_nothing));
        let long = begun.elapsed();
        let scheduler = started?;
        let left = scheduler.shared.waited_live.load(Ordering::Acquire);
        scheduler.stop();
        assert_eq!(left, 0, "the waited worker did not leave");
        assert!(
            long < Duration::from_nanos(LEFT_WAIT.0 / 2),
            "the start waited {long:?} for a waited worker that left"
        );
        assert_eq!(said_after(after, &waited_went_on(LEFT_WAIT)), 0);
        Ok(())
    }

    /// A worker born on a thread the engine posed under its own class — grown from a task of
    /// service for a family above it — raises its class before it makes what it keeps.
    #[test]
    fn a_worker_born_under_its_class_raises_it_first() -> Result<(), TaskError> {
        super::super::note_posed_class(t3dd_topology::ThreadClass::Economy);
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(1, 0);
        config.frame_class = t3dd_topology::ThreadClass::Critical;
        let scheduler = Scheduler::start(&config, &topology)?;
        let place = (0..scheduler.shared.worker_places)
            .find(|place| scheduler.shared.slots[*place].occupant() == Occupant::FrameWorker);
        let state = &scheduler.shared.slots[place.unwrap_or(0)].state;
        assert!(until(|| state.provisioned.load(Ordering::Acquire) != 0));
        assert_eq!(
            state.provisioned.load(Ordering::Acquire),
            2,
            "the worker born under its class made what it keeps before it raised it"
        );
        Ok(())
    }

    /// The thread of the timekeeper is made at the class `task.timekeeper_class`.
    #[test]
    fn the_timekeeper_takes_its_class_from_its_setting() -> Result<(), TaskError> {
        let scheduler = timekeeper_scheduler(
            |config| config.timekeeper_class = t3dd_topology::ThreadClass::Economy,
            Box::new(crate::threads::NativeThreads),
        )?;
        assert!(until(|| scheduler
            .shared
            .sleep
            .timekeeper_place()
            .is_some()));
        assert_eq!(
            timekeeper_listed(&scheduler).map(|record| record.requested),
            Some(t3dd_topology::ThreadClass::Economy)
        );
        Ok(())
    }

    /// `task.timekeeper_class` changed in play is taken by the thread of the timekeeper at its
    /// next wake (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6 (a)): posed, read back and listed.
    #[test]
    fn the_timekeeper_takes_a_new_class_at_its_next_wake() -> Result<(), TaskError> {
        // The class of before is said, not left to its rule, which follows the system.
        let scheduler = timekeeper_scheduler(
            |config| config.timekeeper_class = t3dd_topology::ThreadClass::Standard,
            Box::new(crate::threads::NativeThreads),
        )?;
        assert!(until(|| scheduler
            .shared
            .sleep
            .timekeeper_place()
            .is_some()));
        assert_eq!(
            timekeeper_listed(&scheduler).map(|record| record.requested),
            Some(t3dd_topology::ThreadClass::Standard)
        );
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(0, 1);
        config.timekeeper_class = t3dd_topology::ThreadClass::Economy;
        scheduler.apply(&config, &topology)?;
        // A deadline posed wakes it too: its class is taken at that wake, never later.
        scheduler.arm_timer(crate::timer::TimerSpec {
            name: "test.far_due",
            module: t3dd_base::test_support::TEST_MODULE,
            kind: &NOTHING_DUE,
            payload: TaskPayload::default(),
            first_due: t3dd_base::Nanos(
                scheduler.shared.clock.now().0 + NanoDuration::from_duration(FAR_DUE).0,
            ),
            period: None,
            tolerance_ns: Some(0),
        })?;
        assert!(
            until(|| timekeeper_listed(&scheduler)
                .is_some_and(|record| record.requested == t3dd_topology::ThreadClass::Economy)),
            "the timekeeper took the class changed in play"
        );
        Ok(())
    }

    /// A thread of the timekeeper born in play, with a first worker of service added, takes the
    /// class in force then, not the one of the start (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6
    /// (a)).
    #[test]
    fn a_timekeeper_born_in_play_takes_the_class_in_force() -> Result<(), TaskError> {
        let scheduler = timekeeper_scheduler(
            |config| config.service_workers = Count::Set(0),
            Box::new(crate::threads::NativeThreads),
        )?;
        assert!(
            timekeeper_listed(&scheduler).is_none(),
            "no timekeeper without a worker of service"
        );
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(0, 1);
        config.timekeeper_class = t3dd_topology::ThreadClass::Economy;
        scheduler.apply(&config, &topology)?;
        assert!(
            until(|| timekeeper_listed(&scheduler)
                .is_some_and(|record| record.requested == t3dd_topology::ThreadClass::Economy)),
            "the timekeeper born in play took the class in force"
        );
        Ok(())
    }

    /// How many times `CountedTimekeeper` was asked the thread of the timekeeper.
    static TIMEKEEPER_SPAWNS: AtomicU64 = AtomicU64::new(0);

    /// Tests only: the threads of the system, the asks of the thread of the timekeeper counted.
    struct CountedTimekeeper;

    impl crate::threads::ThreadProvider for CountedTimekeeper {
        fn spawn(
            &self,
            name: &str,
            stack_bytes: usize,
            body: Box<dyn FnOnce() + Send>,
        ) -> Result<(), TaskError> {
            if name == crate::sleep::TIMEKEEPER_THREAD {
                TIMEKEEPER_SPAWNS.fetch_add(1, Ordering::AcqRel);
            }
            crate::threads::ThreadProvider::spawn(
                &crate::threads::NativeThreads,
                name,
                stack_bytes,
                body,
            )
        }

        fn max_threads(&self) -> u32 {
            u32::MAX
        }

        fn caller_may_block(&self) -> bool {
            true
        }
    }

    /// A stop written after the growth read it, before the growth asks the timekeeper (the
    /// growth read the stop, then the stop came, then `spawn_timekeeper`): the flag of the
    /// thread is taken back, its listing given back, and no thread is made that the stop, which
    /// read the flag down, would not wait for.
    #[test]
    fn a_stop_written_before_the_timekeeper_is_asked_makes_no_thread() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let config = SchedulerConfig::for_tests(1, 0);
        let scheduler = Scheduler::start_with(&config, &topology, Box::new(CountedTimekeeper))?;
        let shared = &scheduler.shared;
        crate::participant::rest::write_stop::<crate::atomics::Hardware>(&shared.stopping);
        crate::sleep::spawn_timekeeper(shared);
        assert_eq!(
            TIMEKEEPER_SPAWNS.load(Ordering::Acquire),
            0,
            "the thread of the timekeeper was made after the stop"
        );
        assert!(!shared.sleep.timekeeper_alive(), "the stop would wait");
        assert!(
            timekeeper_listed(&scheduler).is_none(),
            "the listing of the timekeeper stayed"
        );
        Ok(())
    }

    /// The place of the keeper that ran `panicking_due`, plus one.
    static PANICKED_ON: AtomicU64 = AtomicU64::new(0);
    /// Whether `noted_due` ran.
    static NOTED_DUE: AtomicBool = AtomicBool::new(false);

    fn panicking_due(ctx: &TaskContext<'_>, _: TaskPayload) {
        PANICKED_ON.store(
            u64::try_from(ctx.participant).unwrap_or(u64::MAX - 1) + 1,
            Ordering::Release,
        );
        panic!("a timer of the test panics on its keeper");
    }

    static PANICKING_DUE: TaskKind = TaskKind {
        name: "test.panicking_due",
        run: panicking_due,
    };

    fn noted_due(_: &TaskContext<'_>, _: TaskPayload) {
        NOTED_DUE.store(true, Ordering::Release);
    }

    static NOTED_DUE_KIND: TaskKind = TaskKind {
        name: "test.noted_due",
        run: noted_due,
    };

    /// A timer that panics on the worker of service that keeps time leaves no mark of the
    /// returning keeper: a deadline that worker poses later, as any poser, wakes a sleeper of
    /// service to keep it — two workers of service asleep, no keeper, and the deadline is kept.
    /// The provider refuses the thread of the timekeeper: the workers of service keep time
    /// themselves.
    #[test]
    fn a_panicking_timer_takes_the_mark_of_the_returning_keeper_off() -> Result<(), TaskError> {
        let scheduler = keepers_scheduler(TEST_CORES, 2)?;
        let shared = &scheduler.shared;
        let service = &shared.sleep.sleepers[Family::Service.rank()];
        scheduler.arm_timer(crate::timer::TimerSpec {
            name: "test.panicking_due",
            module: t3dd_base::test_support::TEST_MODULE,
            kind: &PANICKING_DUE,
            payload: TaskPayload::default(),
            first_due: shared.clock.now(),
            period: None,
            tolerance_ns: None,
        })?;
        assert!(until(|| PANICKED_ON.load(Ordering::Acquire) != 0));
        let keeper = usize::try_from(PANICKED_ON.load(Ordering::Acquire) - 1)
            .map_err(|_| TaskError::Stopping)?;
        // Both asleep again, nobody keeping time, nothing set.
        assert!(until(|| service.count() == 2
            && shared.sleep.keeper_place().is_none()
            && shared.sleep.deadline().is_none()));
        assert_eq!(scheduler.status().live_workers, 3, "a worker ended");
        let soon = shared.clock.now().saturating_add(NanoDuration(1_000_000));
        crate::sleep::Sleep::set_deadline_from(
            shared,
            Some((soon, &NOTED_DUE_KIND, TaskPayload::default())),
            keeper,
        );
        assert!(
            until(|| NOTED_DUE.load(Ordering::Acquire)),
            "the deadline was left to nobody: the mark of the returning keeper stayed"
        );
        Ok(())
    }

    /// The stop clears the table of priming: an enlistment is in it no more, even while the
    /// state the scheduler shared lives on — held here through the stop.
    #[test]
    fn the_stop_clears_the_table_of_priming() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let config = SchedulerConfig::for_tests(1, 0);
        let scheduler = Scheduler::start(&config, &topology)?;
        let priming = scheduler.enlist_priming(primed_spec())?;
        assert!(until(
            || priming.state() == crate::priming::PrimingState::Played
        ));
        let shared = std::sync::Arc::clone(&scheduler.shared);
        let _report = scheduler.stop();
        assert_eq!(
            priming.state_in(&shared),
            crate::priming::NOT_IN_TABLE,
            "an enlistment left in the table after the stop"
        );
        Ok(())
    }

    thread_local! {
        /// Whether this thread runs the element of the lane of the test that posts children.
        static IN_ELEMENT: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
    }

    /// The mark `IN_ELEMENT`, taken off as the element ends, by its return or its panic.
    struct InElement;

    impl Drop for InElement {
        fn drop(&mut self) {
            IN_ELEMENT.with(|inside| inside.set(false));
        }
    }

    /// The most children the element posts before it gives up: past it, the queues never
    /// filled, and the test fails on its count of panics.
    const MOST_CHILDREN: u32 = 1 << 20;

    /// A child of the element: run on the spot inside it — every queue full — it panics; run
    /// later from a queue, it does nothing.
    fn child_of_element(_: &TaskContext<'_>, _: TaskPayload) {
        if IN_ELEMENT.with(core::cell::Cell::get) {
            panic!("a child run on the spot inside the element of a lane panics");
        }
    }

    static CHILD_OF_ELEMENT: TaskKind = TaskKind {
        name: "test.child_of_element",
        run: child_of_element,
    };

    /// The element of the lane: it posts children in the band of the frame until one runs on
    /// the spot, inside it, and panics there.
    fn posts_children(ctx: &TaskContext<'_>, _: TaskPayload) {
        IN_ELEMENT.with(|inside| inside.set(true));
        let _inside = InElement;
        for _ in 0..MOST_CHILDREN {
            let _ = ctx.spawn_fixed(&CHILD_OF_ELEMENT, TaskPayload::default(), Band::Frame);
        }
    }

    static POSTS_CHILDREN: TaskKind = TaskKind {
        name: "test.posts_children",
        run: posts_children,
    };

    /// `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 3 (a): an element of a lane of the band of the frame posts children
    /// until one runs on the spot (`RunNow`) and panics there. The guard of the end of that child
    /// marks the thread, and so does the call of the element the panic goes through: it is one
    /// of the application, taken up — the worker stays — and the element is counted lost. Fault
    /// posed: the call of the element that takes the mark off, as before `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` — the
    /// panic read as one of the engine, the worker gone.
    #[test]
    fn a_child_run_on_the_spot_in_a_lane_that_panics_is_taken_up() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let config = SchedulerConfig::for_tests(1, 0);
        let scheduler = Scheduler::start(&config, &topology)?;
        let lane = scheduler.open_lane(crate::lane::LaneSpec {
            name: "test.lane_of_children",
            max_concurrent: core::num::NonZeroU32::MIN,
            capacity: core::num::NonZeroU32::MIN,
            band: Band::Frame,
        })?;
        lane.push(&POSTS_CHILDREN, TaskPayload::default(), None)?;
        assert!(
            until(|| {
                let status = scheduler.status();
                status.worker_panics_application + status.worker_panics_engine != 0
            }),
            "the child never panicked"
        );
        let status = scheduler.status();
        assert_eq!(
            (
                status.worker_panics_application,
                status.worker_panics_engine
            ),
            (1, 0),
            "the panic through the lane was not read as one of the application"
        );
        assert_eq!(status.live_workers, 1, "the worker was not taken up");
        assert_eq!(
            scheduler.lane_list().first().map(|lane| lane.activity.lost),
            Some(1),
            "the element that panicked was not counted lost"
        );
        drop(lane);
        Ok(())
    }
}

/// A waited worker counted running a step (`Shared::waited_running`) while it lives: the count
/// is lowered by its drop, so that a panic taken up at the bound of the worker never leaves it
/// raised — the helpers of preparation would then take the steps a person waits for at the lowest
/// priority (ordonnanceur `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 5 point 1).
struct WaitedRunning<'a>(&'a core::sync::atomic::AtomicU32);

impl<'a> WaitedRunning<'a> {
    /// Counts the waited worker running. `SeqCst`: the count a helper reads before the shelf of
    /// the steps of preparation a person waits for (`preparation::helper_shelves`).
    fn enter(shared: &'a Shared) -> Self {
        shared.waited_running.fetch_add(1, Ordering::SeqCst);
        Self(&shared.waited_running)
    }
}

impl Drop for WaitedRunning<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The waited workers (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 13, tests (a) to (j), (m) to (r)):
/// the steps of the jobs of the commands declared `interactive` run on them, at their class,
/// within the cap of the blocking tasks and their budget; nobody is woken for nothing, and no
/// step is ever left. Every wait is bounded by `test_waits::until`, never by a duration of the
/// clock.
#[cfg(test)]
mod waited_tests {
    use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use core::time::Duration;
    use std::sync::{Arc, Mutex};
    use t3dd_topology::test_support::TEST_CORES;

    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_base::test_support::{Lift, held_until, held_while};
    use t3dd_command::{JobPriority, JobStep};
    use t3dd_topology::{CpuTopology, Placement, ReadBack, ThreadClass};

    use crate::counters::Counter;
    use crate::fixed::TaskTraits;
    use crate::job::{JobHandle, JobTraits, SteppedJob, SteppedJobState};
    use crate::participant::test_waits::{parked_of, service_asleep, staying_parked, until};
    use crate::participant::{
        Count, Family, Occupant, ParticipantSlot, Scheduler, SchedulerConfig, Shared, TaskContext,
        TaskError,
    };
    use crate::queue::{Band, Shelf};
    use crate::test_support::TEST_POLL;
    use crate::test_support::{WorkerRole, current_worker_role, spawn_command_steps};
    use crate::threads::ThreadKind;

    /// What ran: the name of the job of each step, and the role of its thread, in order.
    type Log = Arc<Mutex<Vec<(&'static str, &'static str)>>>;

    /// The role of the calling thread, by its name (`t3dd-<role>-<place>`, as `spawn_worker`
    /// writes it): `waited`, `service`, or `other`.
    fn role_of_thread() -> &'static str {
        current_worker_role()
            .filter(|role| role.of_service_family())
            .map_or("other", WorkerRole::name)
    }

    /// The count of the free waited workers of `scheduler` reaches `wanted`.
    fn waited_free_reaches(scheduler: &Scheduler, wanted: u32) -> bool {
        until(|| scheduler.shared.waited_free.load(Ordering::Acquire) == wanted)
    }

    /// The steps of `name` in `log`, by the role of their thread.
    fn roles(log: &Log, name: &str) -> Vec<&'static str> {
        log.locked()
            .iter()
            .filter(|(job, _)| *job == name)
            .map(|(_, role)| *role)
            .collect()
    }

    /// A job of the tests: `left` steps, each noted in `log` with the role of its thread; its
    /// first step held until `latch` is set, when given; each step at least `lasts` long; the
    /// steps of the jobs that share `running` counted while they run, their most at once kept in
    /// `most`.
    struct Probe {
        name: &'static str,
        left: u32,
        latch: Option<Arc<AtomicBool>>,
        lasts: Duration,
        log: Log,
        running: Option<Arc<(AtomicU32, AtomicU32)>>,
        /// A task of the band `Frame` its first step posts as it ends, from its worker.
        then_post: Option<&'static crate::fixed::TaskKind>,
    }

    impl Probe {
        fn new(name: &'static str, left: u32, log: &Log) -> Self {
            Self {
                name,
                left,
                latch: None,
                lasts: Duration::ZERO,
                log: Arc::clone(log),
                running: None,
                then_post: None,
            }
        }
    }

    impl SteppedJob for Probe {
        fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep {
            if let Some(running) = &self.running {
                let now = running.0.fetch_add(1, Ordering::AcqRel) + 1;
                running.1.fetch_max(now, Ordering::AcqRel);
            }
            self.log.locked().push((self.name, role_of_thread()));
            if let Some(latch) = self.latch.take() {
                held_until(&latch);
            }
            if let Some(kind) = self.then_post.take() {
                let posted =
                    ctx.spawn_fixed(kind, crate::fixed::TaskPayload::default(), Band::Frame);
                assert!(posted.is_ok(), "{posted:?}");
            }
            if !self.lasts.is_zero() {
                std::thread::sleep(self.lasts);
            }
            if let Some(running) = &self.running {
                running.0.fetch_sub(1, Ordering::AcqRel);
            }
            self.left = self.left.saturating_sub(1);
            if self.left == 0 {
                JobStep::Done
            } else {
                JobStep::Continue
            }
        }

        fn name(&self) -> &'static str {
            self.name
        }
    }

    /// Fixed (test condition): the class of the workers of service in these tests, below the
    /// waited class `prompt` and below `standard`, to which (e), (p), (r) and the refusal while
    /// an application counts lower it. Never `idle`: a system may keep its lowest class off the
    /// cores for as long as the machine is busy (macOS: the quality of service `background`,
    /// throttled), and every test here waits, at most `LIMIT`, for a worker of service to
    /// start, to sleep, or to run a step. `economy` is the next class up, taken by the workers
    /// of service by default on a machine with slower levels (but under Windows), where `idle` is not
    /// (`service_class_of_host`); every class from `prompt` down needs no privilege of the
    /// system (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    const SERVICE_CLASS: ThreadClass = ThreadClass::Economy;

    /// A scheduler of `service` workers of service at `SERVICE_CLASS`, no worker of frame, one
    /// waited worker at `prompt`, the counters on, `change` applied; started, its waited workers
    /// counted free when it asks them.
    fn waited_scheduler(
        service: u32,
        change: impl FnOnce(&mut SchedulerConfig),
    ) -> Result<(Scheduler, SchedulerConfig, CpuTopology), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(0, service);
        config.service_class = Some(SERVICE_CLASS);
        config.waited_workers = 1;
        config.waited_class = ThreadClass::Prompt;
        config.counters = true;
        change(&mut config);
        let scheduler = Scheduler::start(&config, &topology)?;
        let wanted = scheduler.worker_counts().waited;
        assert!(waited_free_reaches(&scheduler, wanted));
        Ok((scheduler, config, topology))
    }

    /// The waited job `test.first` of one step, noted in `log`, held until `latch` is set.
    fn spawn_first(
        scheduler: &Scheduler,
        log: &Log,
        latch: &Arc<AtomicBool>,
    ) -> Result<JobHandle, TaskError> {
        let mut first = Probe::new("test.first", 1, log);
        first.latch = Some(Arc::clone(latch));
        spawn_command_steps(scheduler, Box::new(first), JobPriority::Interactive)
    }

    /// The waited job `test.second` of one step, noted in `log`.
    fn spawn_second(scheduler: &Scheduler, log: &Log) -> Result<JobHandle, TaskError> {
        spawn_command_steps(
            scheduler,
            Box::new(Probe::new("test.second", 1, log)),
            JobPriority::Interactive,
        )
    }

    /// A scheduler of `waited_scheduler` with one worker of service, its waited worker asleep.
    fn waited_asleep_scheduler() -> Result<(Scheduler, SchedulerConfig, CpuTopology), TaskError> {
        let started = waited_scheduler(1, |_| {})?;
        assert!(until(|| waited_asleep(&started.0)));
        Ok(started)
    }

    /// Gives the class the system reads back on the waited workers of `scheduler`: that of the
    /// workers of service, which they refuse, when `refused`; else the system's.
    fn read_back_refused(scheduler: &Scheduler, refused: bool) {
        let read = if refused { SERVICE_CLASS.byte() + 1 } else { 0 };
        scheduler
            .shared
            .waited_test
            .read_back
            .store(read, Ordering::Release);
    }

    /// Applies `config` on a thread of its own, and waits until that application raises `held`,
    /// a hold of the tests it stops at.
    fn apply_aside(
        scheduler: &Scheduler,
        config: SchedulerConfig,
        topology: &CpuTopology,
        held: &AtomicBool,
    ) -> std::thread::JoinHandle<Result<(), TaskError>> {
        let control = scheduler.control();
        let given = topology.clone();
        let applying = std::thread::spawn(move || control.apply(&config, &given).map(drop));
        assert!(until(|| held.load(Ordering::Acquire)));
        applying
    }

    /// The application `applying` ended well.
    fn assert_applied(applying: std::thread::JoinHandle<Result<(), TaskError>>) {
        let applied = applying.join();
        assert!(matches!(applied, Ok(Ok(()))), "{applied:?}");
    }

    /// One waited worker of `scheduler` came back, free, nothing said absent.
    fn assert_one_waited(scheduler: &Scheduler) {
        assert!(waited_free_reaches(scheduler, 1));
        assert_eq!(scheduler.worker_counts().waited, 1);
        assert_eq!(absent(scheduler), "");
    }

    /// The place of the waited worker of `scheduler`, if one stays.
    fn waited_place(scheduler: &Scheduler) -> Option<usize> {
        let shared = &scheduler.shared;
        (0..shared.worker_places).find(|place| {
            let slot = &shared.slots[*place];
            slot.occupant() == Occupant::WaitedWorker && !slot.state.departure_asked()
        })
    }

    /// Whether no place of `scheduler` is occupied by a waited worker, even one asked to leave.
    fn no_waited_place(scheduler: &Scheduler) -> bool {
        let shared = &scheduler.shared;
        (0..shared.worker_places)
            .all(|place| shared.slots[place].occupant() != Occupant::WaitedWorker)
    }

    /// One worker of service of `scheduler` asleep — its bit posed, and parked —, the other not
    /// asleep.
    fn one_service_asleep(scheduler: &Scheduler) -> bool {
        scheduler.shared.sleep.sleepers[Family::Service.rank()].count() == 1
            && parked_of(scheduler, Occupant::ServiceWorker) == 1
    }

    /// The waited worker of `scheduler` is asleep: its bit posed, and parked.
    fn waited_asleep(scheduler: &Scheduler) -> bool {
        scheduler.shared.sleep.waited_sleepers.count() == scheduler.worker_counts().waited
            && staying_parked(scheduler, Occupant::WaitedWorker)
    }

    /// Every worker of `scheduler`, of service and waited, is asleep now.
    fn everyone_asleep_now(scheduler: &Scheduler) -> bool {
        service_asleep(scheduler) && waited_asleep(scheduler)
    }

    /// Every worker of `scheduler`, of service and waited, comes to sleep: a worker of service
    /// still in its first search, or in the last look of its sleep, would take a waited step in
    /// the window where no waited worker counts free (point 5 (c), test (q)). Read by
    /// `stays_asleep`.
    fn everyone_asleep(scheduler: &Scheduler) -> bool {
        stays_asleep(scheduler, everyone_asleep_now)
    }

    /// The workers `asleep_now` reads come to sleep for good: asleep twice, `TEST_POLL` apart,
    /// with no sleep nor wake counted between (a park may return at once).
    fn stays_asleep(scheduler: &Scheduler, asleep_now: fn(&Scheduler) -> bool) -> bool {
        until(|| {
            if !asleep_now(scheduler) {
                return false;
            }
            let before = rests_counted(scheduler);
            std::thread::sleep(TEST_POLL);
            asleep_now(scheduler) && rests_counted(scheduler) == before
        })
    }

    /// The sleeps and the wakes counted by every place of `scheduler`.
    fn rests_counted(scheduler: &Scheduler) -> (u64, u64) {
        let slots = &scheduler.shared.slots;
        let sum = |counter| slots.iter().map(|slot| slot.counters.get(counter)).sum();
        (sum(Counter::Sleeps), sum(Counter::WakesReceived))
    }

    /// The wakes the workers occupied by `occupant` received.
    fn wakes_of(scheduler: &Scheduler, occupant: Occupant) -> u64 {
        scheduler
            .shared
            .slots
            .iter()
            .filter(|slot| slot.occupant() == occupant)
            .map(|slot| slot.counters.get(Counter::WakesReceived))
            .sum()
    }

    /// Whether the job of `handle` ended.
    fn ended(scheduler: &Scheduler, handle: JobHandle) -> bool {
        scheduler.job_spawner().job_state(handle) == SteppedJobState::Finished
    }

    /// Why no waited worker runs, as `task.worker.list` says it.
    fn absent(scheduler: &Scheduler) -> String {
        crate::diagnostics::workers_of(scheduler, None).waited_absent
    }

    /// A job in steps of the engine, blocking, of priority `normal`, that holds its worker and a
    /// place of the cap until `latch` is set; with the guard that sets it (`Lift::releasing`),
    /// raised before the job is posted so that the job is let go whatever way the test ends. The
    /// caller declares the guard after the scheduler: it falls before the stop.
    fn hold_the_cap<'a>(
        scheduler: &Scheduler,
        log: &Log,
        latch: &'a Arc<AtomicBool>,
    ) -> Result<(JobHandle, Lift<'a>), TaskError> {
        hold_the_cap_as(scheduler, log, latch, |_| {})
    }

    /// `hold_the_cap`, its job `test.holder` shaped by `shape` before it is posted.
    fn hold_the_cap_as<'a>(
        scheduler: &Scheduler,
        log: &Log,
        latch: &'a Arc<AtomicBool>,
        shape: impl FnOnce(&mut Probe),
    ) -> Result<(JobHandle, Lift<'a>), TaskError> {
        let opens = Lift::releasing(latch);
        let mut holder = Probe::new("test.holder", 1, log);
        holder.latch = Some(Arc::clone(latch));
        shape(&mut holder);
        let handle = scheduler.job_spawner().spawn_job(
            Box::new(holder),
            JobTraits {
                priority: JobPriority::Normal,
                blocking: true,
                indivisible: false,
                preparation: false,
            },
        )?;
        assert!(until(|| !roles(log, "test.holder").is_empty()));
        Ok((handle, opens))
    }

    /// A task of the band `Service`, noted `test.busy` in `log`, held until `latch` is set,
    /// posted with no sleeper of service woken: the worker of service that holds the cap
    /// (`hold_the_cap`) takes it first once it gives its place back — the band `Service` comes
    /// before the shelf of the waited steps in its search —, and stays in it. A waited step
    /// posted meanwhile then goes to the waited worker alone: the worker that gives the place
    /// back never takes it in the window where the waited worker it woke has given back its
    /// count among the free ones (T1) and not yet taken its token (T3), which the order of the
    /// take allows (point 5 (h), test (q)). For a scheduler of one worker of service, the one
    /// that holds the cap, and no searcher of service: another, still in the last look of its
    /// sleep, could see the task, take it, and wake the first; a searcher could take it. Returns
    /// the guard (`Lift::releasing`) that sets `latch`, which the caller declares after the
    /// scheduler: it lets the task end once the test leaves, early or not, before the stop.
    fn keep_the_releaser_busy<'a>(
        scheduler: &Scheduler,
        log: &Log,
        latch: &'a Arc<AtomicBool>,
    ) -> Result<Lift<'a>, TaskError> {
        let opens = Lift::releasing(latch);
        let (note, latch) = (noting("test.busy", log), Arc::clone(latch));
        let shared = &scheduler.shared;
        assert_eq!(shared.occupants_staying(Occupant::ServiceWorker), 1);
        assert_eq!(shared.sleep.searching(Family::Service), 0);
        // A phantom searcher: the post wakes nobody.
        shared.sleep.begin_search(Family::Service);
        let posted = scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(move |ctx| {
                note(ctx);
                held_until(&latch);
            }),
        );
        shared.sleep.end_search(Family::Service);
        posted.map(|_| opens)
    }

    /// The waited worker too makes its arena and its cache before it poses its class, and the
    /// start counts it among the workers of service it waits for (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    #[test]
    fn a_waited_worker_makes_what_it_keeps_before_it_poses_its_class() -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_scheduler(1, |_| {})?;
        let place = waited_place(&scheduler);
        assert!(place.is_some(), "a waited worker stays");
        let state = &scheduler.shared.slots[place.unwrap_or(0)].state;
        assert!(until(|| state.provisioned.load(Ordering::Acquire) != 0));
        assert_eq!(
            state.provisioned.load(Ordering::Acquire),
            1,
            "the waited worker posed its class before it made its arena and its cache"
        );
        assert!(
            until(|| scheduler.shared.service_provisioned.load(Ordering::Acquire) == 2),
            "the worker of service and the waited worker"
        );
        Ok(())
    }

    /// (a) The workers of service at `SERVICE_CLASS`, a job of a command declared `interactive`
    /// runs on a thread of the role `waited`, counted.
    #[test]
    fn a_waited_task_runs_on_the_waited_worker() -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_scheduler(1, |_| {})?;
        assert!(everyone_asleep(&scheduler));
        let log = Log::default();
        let job = spawn_command_steps(
            &scheduler,
            Box::new(Probe::new("test.waited", 3, &log)),
            JobPriority::Interactive,
        )?;
        assert!(until(|| ended(&scheduler, job)));
        assert_eq!(roles(&log, "test.waited"), ["waited"; 3]);
        assert_eq!(scheduler.status().jobs.waited_tasks_run, 3);
        Ok(())
    }

    /// The wait of the tests for the sleep of the workers: a worker of service whose bit in the
    /// mask of the sleepers is posed but that has not made the last look of its sleep — kept
    /// off the cores there, as a loaded machine does — is not asleep for them, though the bits
    /// alone say it is. A waited step posted then, while the waited worker it wakes has given
    /// back its count among the free ones (T1) and not yet taken its token (T3), goes to that
    /// worker of service: its last look sees it (point 5 (h), test (q)), and the bits alone
    /// would have let a test expect the waited worker.
    #[test]
    fn a_worker_of_service_before_its_last_look_is_not_asleep() -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_scheduler(1, |_| {})?;
        assert!(everyone_asleep(&scheduler));
        let shared = &scheduler.shared;
        let Some(place) = (0..shared.worker_places)
            .find(|place| shared.slots[*place].occupant() == Occupant::ServiceWorker)
        else {
            panic!("a worker of service runs");
        };
        let state = &shared.slots[place].state;
        let hooks = &shared.waited_test;
        let hold_before_last_look_raised = Lift::holding(&state.hold_before_last_look);
        let log = Log::default();
        // Woken by a task of its band, it runs it and goes back to sleep, held before its last
        // look: held there once the task ran, never in a sleep it had not ended, whose last look
        // would find the task.
        let _ = scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            noting("test.wake", &log),
        )?;
        assert!(until(|| !roles(&log, "test.wake").is_empty()));
        assert!(until(|| state
            .held_before_last_look
            .load(Ordering::Acquire)));
        assert!(waited_asleep(&scheduler));
        let bits_alone = shared.sleep.sleepers[Family::Service.rank()].count()
            == shared.occupants_staying(Occupant::ServiceWorker)
            && shared.sleep.waited_sleepers.count() == scheduler.worker_counts().waited;
        assert!(bits_alone, "the bits say everyone asleep");
        assert!(!everyone_asleep_now(&scheduler));
        let hold_in_take_raised = Lift::holding(&hooks.hold_in_take);
        let job = spawn_command_steps(
            &scheduler,
            Box::new(Probe::new("test.window", 1, &log)),
            JobPriority::Interactive,
        )?;
        assert!(until(|| hooks.held_in_take.load(Ordering::Acquire)));
        drop(hold_before_last_look_raised);
        assert!(until(|| !roles(&log, "test.window").is_empty()));
        drop(hold_in_take_raised);
        assert!(until(|| ended(&scheduler, job)));
        assert_eq!(roles(&log, "test.window"), ["service"]);
        // Once parked, it is asleep again for the tests.
        assert!(everyone_asleep(&scheduler));
        Ok(())
    }

    /// A task of the reserve noted in `log` under `name` with the role of its thread.
    fn noting(name: &'static str, log: &Log) -> Box<dyn FnOnce(&TaskContext<'_>) + Send> {
        let log = Arc::clone(log);
        Box::new(move |_ctx| {
            log.locked().push((name, role_of_thread()));
        })
    }

    /// (b) What nobody waits for never takes the waited worker: a job of a command `normal` or
    /// `background`, a blocking job in steps of the engine `normal` or `background`, a task of the
    /// reserve of the band `Service` or `Deferred`, blocking or not, not posted `waited`.
    #[test]
    fn an_unwaited_task_never_takes_the_waited_worker() -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_scheduler(1, |_| {})?;
        let log = Log::default();
        let mut handles = Vec::new();
        for priority in [JobPriority::Normal, JobPriority::Background] {
            handles.push(spawn_command_steps(
                &scheduler,
                Box::new(Probe::new("test.unwaited", 3, &log)),
                priority,
            )?);
            handles.push(scheduler.job_spawner().spawn_job(
                Box::new(Probe::new("test.unwaited", 3, &log)),
                JobTraits {
                    priority,
                    blocking: true,
                    indivisible: false,
                    preparation: false,
                },
            )?);
        }
        for band in [Band::Service, Band::Deferred] {
            for blocking in [false, true] {
                let traits = TaskTraits {
                    blocking,
                    ..TaskTraits::default()
                };
                scheduler.spawn_boxed(band, traits, noting("test.unwaited", &log))?;
            }
        }
        assert!(until(|| handles.iter().all(|job| ended(&scheduler, *job))));
        assert!(until(|| roles(&log, "test.unwaited").len() == 16));
        let seen = roles(&log, "test.unwaited");
        assert!(!seen.contains(&"waited"), "{seen:?}");
        assert_eq!(scheduler.status().jobs.waited_tasks_run, 0);
        Ok(())
    }

    /// (t) The work of the engine a person waits for — a blocking job in steps of priority
    /// `Interactive`, as the preparation of a module switched on; a task of the reserve posted
    /// `waited`, blocking or not, as the application of `task.*` and the compilation of the graphs
    /// — runs on the waited worker while the one worker of service is held (as the system holds a
    /// thread at `idle` off the cores under a load of other programs), counted. Fault posed: the
    /// mark not read (the job in steps of the engine on the blocking shelf of `Deferred`, the
    /// tasks on the shelves of their band) — nothing runs while the worker of service is held.
    #[test]
    fn the_work_of_the_engine_a_person_waits_for_runs_on_the_waited_worker() -> Result<(), TaskError>
    {
        let (scheduler, _, _) = waited_scheduler(1, |_| {})?;
        let held = Arc::new(AtomicBool::new(false));
        let release = Arc::new(AtomicBool::new(false));
        let (holding, freed) = (Arc::clone(&held), Arc::clone(&release));
        scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(move |_ctx| {
                holding.store(true, Ordering::Release);
                held_until(&freed);
            }),
        )?;
        let released = Lift::releasing(&release);
        assert!(until(|| held.load(Ordering::Acquire)), "the service held");
        let log = Log::default();
        let job = scheduler.job_spawner().spawn_job(
            Box::new(Probe::new("test.prepare", 2, &log)),
            JobTraits {
                priority: JobPriority::Interactive,
                blocking: true,
                indivisible: false,
                preparation: false,
            },
        )?;
        for blocking in [true, false] {
            let traits = TaskTraits {
                blocking,
                waited: true,
                ..TaskTraits::default()
            };
            scheduler.spawn_boxed(Band::Service, traits, noting("test.apply", &log))?;
        }
        let done = until(|| ended(&scheduler, job) && roles(&log, "test.apply").len() == 2);
        drop(released);
        assert!(done, "the waited work ran while the service was held");
        assert_eq!(roles(&log, "test.prepare"), ["waited"; 2]);
        assert_eq!(roles(&log, "test.apply"), ["waited"; 2]);
        // A task of the reserve is counted once its body returned: the count itself is awaited.
        assert!(until(|| scheduler.status().jobs.waited_tasks_run == 4));
        Ok(())
    }

    /// A waited task that panics, taken up at the bound of the waited worker, leaves no waited
    /// worker counted running: the helpers of preparation still leave the steps a person waits
    /// for to it (ordonnanceur `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 5 point 1). Fault planted: the count raised
    /// before the run and lowered after it, the panic skipping the lowering for good.
    #[test]
    fn a_waited_task_that_panics_leaves_no_waited_worker_running() -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_scheduler(1, |_| {})?;
        let waited = TaskTraits {
            waited: true,
            ..TaskTraits::default()
        };
        scheduler.spawn_boxed(
            Band::Service,
            waited,
            Box::new(|_| panic!("a waited task of the test panics")),
        )?;
        assert!(
            until(|| scheduler.status().worker_panics_application == 1),
            "the waited task never panicked"
        );
        assert!(
            waited_free_reaches(&scheduler, 1),
            "the waited worker was not taken up"
        );
        assert_eq!(
            scheduler.shared.waited_running.load(Ordering::SeqCst),
            0,
            "a waited worker left counted running after a panic"
        );
        Ok(())
    }

    /// (u) The one place of the cap of the blocking tasks held by a blocking step of the
    /// background: a waited task of the reserve that does not block — the compilation of the
    /// graphs — runs on the waited worker at once, holding no place; a blocking one — the
    /// application of `task.*` — waits for the place, and runs once it is given back, on the
    /// waited worker: the worker of service that held the cap kept busy once it gives its place
    /// back (`keep_the_releaser_busy`). Fault posed: every waited task under the cap — the one
    /// that does not block waits too.
    #[test]
    fn a_waited_task_that_does_not_block_never_waits_for_the_cap() -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_scheduler(1, |config| config.max_blocking = Count::Set(1))?;
        let log = Log::default();
        let latch = Arc::new(AtomicBool::new(false));
        let busy = Arc::new(AtomicBool::new(false));
        let (held, latch_released) = hold_the_cap(&scheduler, &log, &latch)?;
        let _busy_released = keep_the_releaser_busy(&scheduler, &log, &busy)?;
        let blocking = TaskTraits {
            blocking: true,
            waited: true,
            ..TaskTraits::default()
        };
        scheduler.spawn_boxed(Band::Service, blocking, noting("test.blocking", &log))?;
        let free = TaskTraits {
            waited: true,
            ..TaskTraits::default()
        };
        scheduler.spawn_boxed(Band::Service, free, noting("test.free", &log))?;
        let ran = until(|| roles(&log, "test.free") == ["waited"]);
        let blocking_waited = roles(&log, "test.blocking").is_empty();
        drop(latch_released);
        assert!(
            ran,
            "the waited task that does not block waited for the cap"
        );
        assert!(blocking_waited, "a blocking waited task passed the cap");
        assert!(until(
            || ended(&scheduler, held) && roles(&log, "test.blocking") == ["waited"]
        ));
        assert!(until(|| scheduler.status().jobs.waited_tasks_run == 2));
        assert!(until(|| roles(&log, "test.busy") == ["service"]));
        Ok(())
    }

    /// A step of the flow of test (v): counted when it begins, and counted apart when it begins
    /// while a blocking token waits on the shelf of the blocking waited steps — a take of the flow
    /// that passed it.
    struct Flow {
        left: u32,
        shared: Arc<Shared>,
        began: Arc<AtomicU32>,
        passed: Arc<AtomicU32>,
    }

    /// Fixed (test condition): how long a step of the flow of test (v) lasts, so that its takers
    /// are busy with it most of the time.
    const FLOW_STEP_LASTS: Duration = Duration::from_micros(200);

    impl SteppedJob for Flow {
        fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
            self.began.fetch_add(1, Ordering::AcqRel);
            if !self.shared.globals.is_empty(Shelf::Waited) {
                self.passed.fetch_add(1, Ordering::AcqRel);
            }
            std::thread::sleep(FLOW_STEP_LASTS);
            self.left = self.left.saturating_sub(1);
            if self.left == 0 {
                JobStep::Done
            } else {
                JobStep::Continue
            }
        }
    }

    /// (v) A flow of waited steps that do not block and post themselves again — more jobs than
    /// takers, so their shelf is never empty — never keeps a blocking waited task from a free
    /// place of the cap more than one take per taker (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4 (c)): the two shelves
    /// are taken in turn. Counted by the steps of the flow that begin while the blocking token
    /// waits on its shelf, whatever a load does to the order of their notes. Fault posed: the
    /// shelf of the steps that do not block always looked at first — the flow passes the blocking
    /// task until it ends.
    #[test]
    fn a_flow_of_waited_work_that_does_not_block_never_starves_a_blocking_one()
    -> Result<(), TaskError> {
        const JOBS: usize = 4;
        const STEPS: u32 = 200;
        let (scheduler, _, _) = waited_scheduler(1, |config| {
            config.max_blocking = Count::Set(1);
            config.waited_job_budget_ms = 600_000;
        })?;
        let began = Arc::new(AtomicU32::new(0));
        let passed = Arc::new(AtomicU32::new(0));
        let mut flow = Vec::with_capacity(JOBS);
        for _ in 0..JOBS {
            let job = Flow {
                left: STEPS,
                shared: Arc::clone(&scheduler.shared),
                began: Arc::clone(&began),
                passed: Arc::clone(&passed),
            };
            flow.push(scheduler.job_spawner().spawn_job(
                Box::new(job),
                JobTraits {
                    priority: JobPriority::Interactive,
                    blocking: false,
                    indivisible: false,
                    preparation: false,
                },
            )?);
        }
        assert!(until(|| began.load(Ordering::Acquire) >= 8));
        let log = Log::default();
        let blocking = TaskTraits {
            blocking: true,
            waited: true,
            ..TaskTraits::default()
        };
        scheduler.spawn_boxed(Band::Service, blocking, noting("test.blocking", &log))?;
        assert!(until(|| !roles(&log, "test.blocking").is_empty()));
        // The takers of the waited steps: the waited worker, and the workers of service while it
        // is busy. Each passes the blocking token one take at most (the promise), plus one take
        // in flight: chosen from the flow before the token was posted, its step begun after.
        let counts = scheduler.worker_counts();
        let bound = 2 * (counts.waited + counts.service);
        let passed = passed.load(Ordering::Acquire);
        assert!(
            passed <= bound,
            "{passed} steps of the flow passed the blocking task, past {bound}"
        );
        assert!(until(|| flow.iter().all(|job| ended(&scheduler, *job))));
        Ok(())
    }

    /// (w) Every boxed slot of the reserve filled with blocking waited tasks, the cap held: the
    /// token of a step of a blocking job a person waits for still finds room on the shelf of the
    /// waited steps, never its list of resumes (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5).
    #[test]
    fn a_waited_step_never_finds_its_shelf_full_of_waited_tasks() -> Result<(), TaskError> {
        let boxed = *crate::commands::TaskSettings::BOXED_TASK_SLOTS_RANGE.start();
        let (scheduler, _, _) = waited_scheduler(1, |config| {
            config.max_blocking = Count::Set(1);
            config.boxed_task_slots = Count::Set(boxed);
            config.jobs.job_slots =
                Count::Set(*crate::commands::TaskSettings::JOB_SLOTS_RANGE.start());
            config.jobs.command_places = t3dd_command::settings::bounds::JOB_MAX_RUNNING_LEAST;
        })?;
        let log = Log::default();
        let latch = Arc::new(AtomicBool::new(false));
        let (held, latch_released) = hold_the_cap(&scheduler, &log, &latch)?;
        let blocking = TaskTraits {
            blocking: true,
            waited: true,
            ..TaskTraits::default()
        };
        let mut posted = 0_u32;
        let refused = loop {
            match scheduler.spawn_boxed(Band::Service, blocking, noting("test.task", &log)) {
                Ok(_) => posted += 1,
                Err(error) => break error,
            }
        };
        let before = scheduler.status().jobs.overflowed;
        let job = scheduler.job_spawner().spawn_job(
            Box::new(Probe::new("test.step", 1, &log)),
            JobTraits {
                priority: JobPriority::Interactive,
                blocking: true,
                indivisible: false,
                preparation: false,
            },
        )?;
        let overflowed = scheduler.status().jobs.overflowed - before;
        drop(latch_released);
        assert_eq!(refused, TaskError::PoolFull);
        assert_eq!(posted, boxed);
        assert_eq!(overflowed, 0, "the step found its shelf full");
        assert!(until(|| ended(&scheduler, job) && ended(&scheduler, held)));
        assert!(until(|| roles(&log, "test.task").len() == posted as usize));
        Ok(())
    }

    /// Fixed (test): how late the waited worker of
    /// `the_start_returns_once_its_waited_worker_is_in_its_turns` comes to its turns, and that of
    /// `the_start_returns_once_the_first_take_of_its_waited_worker_ended` ends its first take, far
    /// above a start without the wait.
    const LATE_BIRTH: Duration = Duration::from_millis(30);

    /// (y) The start of the scheduler returns once its waited worker came into its turns
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, which precises `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): the first waited work posted after it finds
    /// that worker there. The waited worker held `LATE_BIRTH` before its turns, as a loaded
    /// machine keeps it; the count read at once, with no wait of the test. Fault seen failing:
    /// the start that waits only for what the workers of service keep — counted 0.
    #[test]
    fn the_start_returns_once_its_waited_worker_is_in_its_turns() -> Result<(), TaskError> {
        // Read as `task.worker.list` gives it (`waited_entered`).
        let entered = read_once_started_late(
            &crate::participant::scheduler::WAITED_HELD_AT_BIRTH,
            |scheduler| crate::diagnostics::workers_of(scheduler, None).waited_entered,
        )?;
        assert_eq!(entered, 1, "the waited worker not in its turns");
        Ok(())
    }

    /// What `read` reads of a scheduler of one worker of service at `SERVICE_CLASS` and one
    /// waited worker, at once when its start returned, with no wait of the test (0 when the
    /// start failed): its waited worker held `LATE_BIRTH` by the hook `held_at_birth` gives the
    /// thread that starts it, the bound of the start at its top.
    fn read_once_started_late(
        held_at_birth: &'static std::thread::LocalKey<core::cell::RefCell<Option<Arc<AtomicBool>>>>,
        read: impl FnOnce(&Scheduler) -> u32,
    ) -> Result<u32, TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(0, 1);
        config.service_class = Some(SERVICE_CLASS);
        config.waited_workers = 1;
        // The top of `task.service.start_wait_ms`: far above `LATE_BIRTH` on a loaded machine.
        config.service_start_wait = t3dd_base::NanoDuration::from_millis(u64::from(
            *crate::commands::TaskServiceSettings::START_WAIT_MS_RANGE.end(),
        ));
        let hold = Arc::new(AtomicBool::new(false));
        // Raised now, lowered `LATE_BIRTH` later as the guard falls on the thread that lets it
        // go, whatever way the test ends.
        let held = Lift::holding(&hold);
        held_at_birth.set(Some(Arc::clone(&hold)));
        let (started, value) = std::thread::scope(|scope| {
            let letting_go = scope.spawn(move || {
                std::thread::sleep(LATE_BIRTH);
                drop(held);
            });
            let started = Scheduler::start(&config, &topology);
            held_at_birth.set(None);
            let value = started.as_ref().map_or(0, read);
            let _ = letting_go.join();
            (started, value)
        });
        started?.stop();
        Ok(value)
    }

    /// (z) The start of the scheduler returns once the first take of its waited worker ended,
    /// that worker counted free again (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, which precises `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6 (b)): the
    /// first waited work posted after the start finds it free, never in the instant its take has
    /// its count given back (T1), when a post wakes a sleeper of service and an attached thread
    /// that helps takes it. The waited worker held `LATE_BIRTH` in its takes, between T1 and T3,
    /// as a loaded machine keeps it off the cores there; the count of the free waited workers read
    /// at once, with no wait of the test. Fault seen failing: the start told at the first count
    /// among the free ones, before that take — 0 free.
    #[test]
    fn the_start_returns_once_the_first_take_of_its_waited_worker_ended() -> Result<(), TaskError> {
        let free = read_once_started_late(
            &crate::participant::scheduler::WAITED_HELD_IN_TAKE_AT_BIRTH,
            |scheduler| scheduler.shared.waited_free.load(Ordering::SeqCst),
        )?;
        assert_eq!(
            free, 1,
            "the waited worker not free once the start returned"
        );
        Ok(())
    }

    /// (x) A worker of service awake never takes a waited token while a waited worker is free
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 3 (c), the rule of `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (c) kept): the waited worker
    /// counted free but held at its rest — as a worker the system has not yet put on a core —, the
    /// one worker of service at `SERVICE_CLASS`, below the waited class, two blocking waited tasks
    /// posted, then a task of the band `Deferred`, which a worker of service looks at only after
    /// the waited steps: once it ran there, the worker of service searched past the waited tokens
    /// and left them. Fault seen failing: a worker of service that takes the waited tokens beyond
    /// the free waited workers — it plays them at its low class, and holds a place of the cap
    /// there. Never `idle` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): under a load of 200 to 260, the one worker of service
    /// posed `idle` stayed runnable in its pose of class from its birth, never on a core, past
    /// five minutes — the rule is the same for every class below the waited one. A failure
    /// says the state of the worker of service: `running` with no search is a machine that keeps
    /// it off the cores, `asleep` a wake lost.
    ///
    /// Once let go, the waited worker takes the first of the two tokens, the worker of service
    /// asleep — parked, past the last look of its sleep — before the hold is let go, so that it
    /// never searches in the instant of T1 to T3, where the rule lets it take one. The token the
    /// waited worker plays holds it until the other ran: counted free no more, its take woke the
    /// sleeper of service for the token left (T4, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (h)), which plays it. So
    /// one token runs on each, in either order — the worker of service may play its step before
    /// the waited worker comes to its own —: the test proves T4 as well. Fault seen failing: T4
    /// that wakes nobody — the other token never runs while the waited worker holds.
    ///
    /// The risk known: a park that returns with no wake. The contract of `std::thread::park`
    /// allows it; its implementations of today loop on their state and make none in practice:
    /// rare, not ruled out. At any time while the waited worker holds its token, it gives the
    /// same roles as T4, so a T4 broken would pass with it. Right in the instant of T1 to T3, it
    /// lets the worker of service take a token, as the rule allows there: one, and the waited
    /// worker takes the other at T3 — the test passes without T4 put to the proof —; both, the
    /// waited worker off the cores, and the test fails. The other token runs on the worker of
    /// service, of its class of economy, as the search of `test.after` does.
    #[test]
    fn a_worker_of_service_leaves_the_waited_tokens_to_a_free_waited_worker()
    -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_scheduler(1, |config| {
            config.max_blocking = Count::Set(3);
        })?;
        let Some(place) = waited_place(&scheduler) else {
            panic!("no waited worker");
        };
        let slot = &scheduler.shared.slots[place];
        let hold_at_rest_raised = Lift::holding(&slot.state.hold_at_rest);
        let log = Log::default();
        let waited = TaskTraits {
            blocking: true,
            waited: true,
            ..TaskTraits::default()
        };
        scheduler.spawn_boxed(Band::Service, waited, noting("test.lure", &log))?;
        let held_free = until(|| {
            slot.state.held_at_rest.load(Ordering::Acquire)
                && scheduler.shared.waited_free.load(Ordering::SeqCst) == 1
        });
        let waited_released = Arc::new(AtomicBool::new(false));
        // Raised as it falls: a failure before the end never holds the waited worker on.
        let waited_let_go = Lift::releasing(&waited_released);
        for _ in 0..2 {
            scheduler.spawn_boxed(
                Band::Service,
                waited,
                noting_held_on_waited("test.waited", &log, &waited_released),
            )?;
        }
        scheduler.spawn_boxed(
            Band::Deferred,
            TaskTraits::default(),
            noting("test.after", &log),
        )?;
        let searched = until(|| roles(&log, "test.after") == ["service"]);
        let service_parked = searched && stays_asleep(&scheduler, service_asleep);
        // Read once the worker of service sleeps, before the hold is let go: nothing it took
        // while it searched or until it slept escapes.
        let taken_meanwhile = roles(&log, "test.waited");
        // Read only on a failure, before the hold is let go.
        let service = if service_parked {
            Vec::new()
        } else {
            service_states(&scheduler)
        };
        drop(hold_at_rest_raised);
        assert!(
            held_free,
            "the waited worker never came to its rest, counted free"
        );
        assert!(
            searched,
            "the worker of service never searched; its state and class: {service:?}"
        );
        assert!(
            taken_meanwhile.is_empty(),
            "taken while the waited worker was free: {taken_meanwhile:?}"
        );
        assert!(
            service_parked,
            "the worker of service never slept; its state and class: {service:?}"
        );
        let mut ran = Vec::new();
        let both_ran = until(|| {
            ran = roles(&log, "test.waited");
            ran.len() == 2
        });
        ran.sort_unstable();
        let one_on_each = ran == ["service", "waited"];
        let service = if one_on_each {
            Vec::new()
        } else {
            service_states(&scheduler)
        };
        drop(waited_let_go);
        assert!(
            both_ran,
            "the other waited token never ran while the waited worker held: {ran:?}; the state \
             and class of the worker of service: {service:?}"
        );
        assert!(
            one_on_each,
            "the waited tokens ran on {ran:?}, not one on each; the state and class of the worker \
             of service: {service:?}"
        );
        Ok(())
    }

    /// The state and the class read back of each worker of service of `scheduler`, said by a
    /// failure.
    fn service_states(scheduler: &Scheduler) -> Vec<(String, String)> {
        crate::diagnostics::workers_of(scheduler, None)
            .workers
            .into_iter()
            .filter(|worker| worker.role == "service")
            .map(|worker| (worker.state, worker.read_back))
            .collect()
    }

    /// A task of the reserve noted in `log` under `name` with the role of its thread; on a
    /// waited worker, it then holds it until `released` is raised.
    fn noting_held_on_waited(
        name: &'static str,
        log: &Log,
        released: &Arc<AtomicBool>,
    ) -> Box<dyn FnOnce(&TaskContext<'_>) + Send> {
        let note = noting(name, log);
        let released = Arc::clone(released);
        Box::new(move |ctx| {
            note(ctx);
            if role_of_thread() == "waited" {
                held_until(&released);
            }
        })
    }

    /// (c) A budget of 1 ms, a job of three steps of 2 ms: the first on the waited worker, the
    /// next on a worker of service, the job counted as sent back once.
    #[test]
    fn a_waited_job_past_its_budget_goes_back_to_the_service() -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_scheduler(1, |config| config.waited_job_budget_ms = 1)?;
        // Everyone asleep, as in (n): the first step goes to the waited worker, free.
        assert!(everyone_asleep(&scheduler));
        let log = Log::default();
        let mut probe = Probe::new("test.long", 3, &log);
        probe.lasts = Duration::from_millis(2);
        let job = spawn_command_steps(&scheduler, Box::new(probe), JobPriority::Interactive)?;
        assert!(until(|| ended(&scheduler, job)));
        assert_eq!(roles(&log, "test.long"), ["waited", "service", "service"]);
        let jobs = scheduler.status().jobs;
        assert_eq!((jobs.waited_jobs_demoted, jobs.waited_tasks_run), (1, 1));
        Ok(())
    }

    /// A budget of 1 ms, a job of one step of 2 ms: past its budget at its last step, nothing
    /// goes back to the service, and the journal says nothing (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    #[test]
    fn a_waited_job_that_ends_past_its_budget_is_not_sent_back() -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_scheduler(1, |config| config.waited_job_budget_ms = 1)?;
        assert!(everyone_asleep(&scheduler));
        let log = Log::default();
        let mut probe = Probe::new("test.last", 1, &log);
        probe.lasts = Duration::from_millis(2);
        let job = spawn_command_steps(&scheduler, Box::new(probe), JobPriority::Interactive)?;
        assert!(until(|| ended(&scheduler, job)));
        assert_eq!(roles(&log, "test.last"), ["waited"]);
        let jobs = scheduler.status().jobs;
        assert_eq!((jobs.waited_jobs_demoted, jobs.waited_tasks_run), (0, 1));
        Ok(())
    }

    /// A class refused by the system and not read back is refused; one read back, exact or taken
    /// otherwise, holds only above that of the workers of service; one not readable and not
    /// refused holds.
    #[test]
    fn a_waited_class_refused_and_not_read_back_is_refused() {
        assert!(!super::waited_class_holds(
            (ThreadClass::Prompt, SERVICE_CLASS),
            (ReadBack::NotReadable, true)
        ));
        assert!(super::waited_class_holds(
            (ThreadClass::Prompt, SERVICE_CLASS),
            (ReadBack::NotReadable, false)
        ));
        assert!(super::waited_class_holds(
            (ThreadClass::Prompt, SERVICE_CLASS),
            (ReadBack::Exact(ThreadClass::Prompt), false)
        ));
        assert!(!super::waited_class_holds(
            (ThreadClass::Prompt, SERVICE_CLASS),
            (ReadBack::Exact(SERVICE_CLASS), false)
        ));
        assert!(!super::waited_class_holds(
            (ThreadClass::Prompt, SERVICE_CLASS),
            (ReadBack::Exact(ThreadClass::Idle), false)
        ));
        // Taken otherwise than asked: the class the system took decides, above or not.
        assert!(super::waited_class_holds(
            (ThreadClass::Prompt, SERVICE_CLASS),
            (ReadBack::Differs(ThreadClass::Standard), true)
        ));
        assert!(!super::waited_class_holds(
            (ThreadClass::Prompt, SERVICE_CLASS),
            (ReadBack::Differs(SERVICE_CLASS), true)
        ));
        // The service at `prompt`, nothing above it to ask: the class asked holds, whatever it
        // is; one the system kept lower does not.
        for asked in [ThreadClass::Prompt, ThreadClass::Standard] {
            let classes = (asked, ThreadClass::Prompt);
            assert!(super::waited_class_holds(
                classes,
                (ReadBack::Exact(asked), false)
            ));
            assert!(!super::waited_class_holds(
                classes,
                (ReadBack::Differs(ThreadClass::Economy), true)
            ));
        }
    }

    /// (d) The workers of service at `standard`, `task.waited_class` at `standard`: no thread,
    /// and `task.worker.list` says why.
    #[test]
    fn no_waited_worker_when_the_service_class_is_not_below() -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_scheduler(1, |config| {
            config.service_class = Some(ThreadClass::Standard);
            config.waited_class = ThreadClass::Standard;
        })?;
        assert_eq!(scheduler.worker_counts().waited, 0);
        assert_eq!(waited_place(&scheduler), None);
        assert_eq!(absent(&scheduler), "service_class_not_below");
        Ok(())
    }

    /// The workers of service at `prompt`, the highest class under the images: the waited worker
    /// runs at `prompt` as at a lower class an author wrote, keeps the class it reads back, and
    /// plays the work a person waits for while the only worker of service is held by a long one.
    /// Fault seen failing: the service at `prompt` refused, or the equality alone let through.
    #[test]
    fn a_waited_worker_at_prompt_runs_beside_a_service_at_prompt() -> Result<(), TaskError> {
        for class in [
            ThreadClass::Prompt,
            ThreadClass::Standard,
            ThreadClass::Economy,
        ] {
            waited_work_passes_a_held_service_at_prompt(class)?;
        }
        Ok(())
    }

    /// The case above, the waited worker at `class`.
    fn waited_work_passes_a_held_service_at_prompt(class: ThreadClass) -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_scheduler(1, |config| {
            config.service_class = Some(ThreadClass::Prompt);
            config.waited_class = class;
            config.max_blocking = Count::Set(2);
        })?;
        assert_eq!(scheduler.worker_counts().waited, 1, "{class:?}");
        let log = Log::default();
        let latch = Arc::new(AtomicBool::new(false));
        let (held, latch_released) = hold_the_cap_as(&scheduler, &log, &latch, |_| {})?;
        let waited = spawn_command_steps(
            &scheduler,
            Box::new(Probe::new("test.waited", 1, &log)),
            JobPriority::Interactive,
        )?;
        assert!(until(|| ended(&scheduler, waited)));
        assert!(!ended(&scheduler, held), "the long work was not held");
        assert_eq!(roles(&log, "test.waited"), ["waited"]);
        assert_eq!(absent(&scheduler), "");
        drop(latch_released);
        assert!(until(|| ended(&scheduler, held)));
        Ok(())
    }

    /// The record of the waited worker of `scheduler` in `task.thread.list`.
    fn waited_listed(scheduler: &Scheduler) -> Option<crate::threads::ThreadRecord> {
        scheduler
            .thread_list()
            .into_iter()
            .find(|record| record.kind == ThreadKind::WaitedWorker)
    }

    /// (e) The waited worker poses `task.waited_class` on itself and reads it back; changed in
    /// play, the class is taken at its next wake.
    #[test]
    fn the_waited_worker_takes_its_class_and_reads_it_back() -> Result<(), TaskError> {
        let (scheduler, mut config, topology) = waited_scheduler(1, |_| {})?;
        let record = waited_listed(&scheduler);
        assert_eq!(
            record.as_ref().map(|record| record.requested),
            Some(ThreadClass::Prompt)
        );
        if cfg!(target_vendor = "apple") {
            assert_ne!(
                record.map(|record| record.read_back),
                Some(ReadBack::NotReadable)
            );
        }
        config.waited_class = ThreadClass::Standard;
        scheduler.apply(&config, &topology)?;
        assert!(until(|| {
            waited_listed(&scheduler)
                .is_some_and(|record| record.requested == ThreadClass::Standard)
        }));
        Ok(())
    }

    /// (f) The cap of one blocking task held by a step of the background, a second blocking job
    /// of the background then a waited job posted: at the place given back, the waited step
    /// runs first, and never two blocking steps at once.
    #[test]
    fn the_waited_worker_counts_in_the_blocking_cap() -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_scheduler(1, |config| config.max_blocking = Count::Set(1))?;
        let log = Log::default();
        let latch = Arc::new(AtomicBool::new(false));
        let running = Arc::new((AtomicU32::new(0), AtomicU32::new(0)));
        let (held, latch_released) = hold_the_cap_as(&scheduler, &log, &latch, |holder| {
            holder.running = Some(Arc::clone(&running));
        })?;
        let blocking = JobTraits {
            priority: JobPriority::Normal,
            blocking: true,
            indivisible: false,
            preparation: false,
        };
        let spawner = scheduler.job_spawner();
        let mut later = Probe::new("test.later", 1, &log);
        later.running = Some(Arc::clone(&running));
        let later = spawner.spawn_job(Box::new(later), blocking)?;
        let mut waited = Probe::new("test.waited", 1, &log);
        waited.running = Some(Arc::clone(&running));
        let waited = spawn_command_steps(&scheduler, Box::new(waited), JobPriority::Interactive)?;
        drop(latch_released);
        assert!(until(|| [held, later, waited]
            .iter()
            .all(|job| ended(&scheduler, *job))));
        let order: Vec<&str> = log.locked().iter().map(|(name, _)| *name).collect();
        assert_eq!(order, ["test.holder", "test.waited", "test.later"]);
        assert_eq!(
            running.1.load(Ordering::Acquire),
            1,
            "two blocking steps at once"
        );
        Ok(())
    }

    /// (g) The waited worker asleep, work of the service and of the background that no person
    /// waits for wakes it never.
    #[test]
    fn the_waited_worker_costs_no_wake_at_rest() -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_asleep_scheduler()?;
        let before = wakes_of(&scheduler, Occupant::WaitedWorker);
        let turns = scheduler.shared.waited_test.turns.load(Ordering::Acquire);
        let log = Log::default();
        let mut handles = Vec::new();
        for priority in [JobPriority::Normal, JobPriority::Background] {
            for _ in 0..8 {
                handles.push(spawn_command_steps(
                    &scheduler,
                    Box::new(Probe::new("test.unwaited", 2, &log)),
                    priority,
                )?);
            }
        }
        for _ in 0..16 {
            let _ =
                scheduler.spawn_boxed(Band::Service, TaskTraits::default(), Box::new(|_| {}))?;
        }
        assert!(until(|| handles.iter().all(|job| ended(&scheduler, *job))));
        assert_eq!(wakes_of(&scheduler, Occupant::WaitedWorker), before);
        assert_eq!(
            scheduler.shared.waited_test.turns.load(Ordering::Acquire),
            turns,
            "the waited worker searched"
        );
        assert!(waited_asleep(&scheduler));
        Ok(())
    }

    /// (h) `task.waited_workers` from 1 to 0, then to 1, in play.
    #[test]
    fn a_waited_worker_added_or_removed_in_play() -> Result<(), TaskError> {
        let (scheduler, mut config, topology) = waited_scheduler(1, |_| {})?;
        assert!(waited_place(&scheduler).is_some());
        config.waited_workers = 0;
        scheduler.apply(&config, &topology)?;
        // Its place given back: the one place reserved for a waited worker is free again.
        assert!(until(|| no_waited_place(&scheduler)));
        assert_eq!(scheduler.worker_counts().waited, 0);
        assert_eq!(absent(&scheduler), "none_asked");
        config.waited_workers = 1;
        scheduler.apply(&config, &topology)?;
        assert!(waited_free_reaches(&scheduler, 1));
        assert_eq!(absent(&scheduler), "");
        assert!(everyone_asleep(&scheduler));
        let log = Log::default();
        let job = spawn_command_steps(
            &scheduler,
            Box::new(Probe::new("test.waited", 1, &log)),
            JobPriority::Interactive,
        )?;
        assert!(until(|| ended(&scheduler, job)));
        assert_eq!(roles(&log, "test.waited"), ["waited"]);
        Ok(())
    }

    /// (i) `task.service_workers = 0`: no waited worker, said.
    #[test]
    fn no_waited_worker_without_a_service_worker() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(1, 0);
        config.waited_workers = 1;
        let scheduler = Scheduler::start(&config, &topology)?;
        assert_eq!(scheduler.worker_counts().waited, 0);
        assert_eq!(waited_place(&scheduler), None);
        assert_eq!(absent(&scheduler), "no_service_worker");
        Ok(())
    }

    /// (j) A growth asked from a task of service, its thread at `economy`, under
    /// `task.waited_class`: no thread, said; asked from the thread of the test, which the engine
    /// never posed: the thread is born.
    #[test]
    fn a_growth_from_a_lower_thread_waits_for_a_higher_creator() -> Result<(), TaskError> {
        // A place reserved for a waited worker, none born: the workers of service are not
        // under `task.waited_class` at start.
        let (scheduler, mut config, topology) = waited_scheduler(1, |config| {
            config.service_class = Some(ThreadClass::Economy);
            config.waited_class = ThreadClass::Economy;
        })?;
        assert_eq!(waited_place(&scheduler), None);
        config.waited_class = ThreadClass::Prompt;
        let applied = apply_from_service(&scheduler, config, &topology)?;
        assert!(until(|| applied.load(Ordering::Acquire)));
        assert_eq!(waited_place(&scheduler), None);
        assert_eq!(absent(&scheduler), "waiting_for_a_higher_creator");
        scheduler.apply(&config, &topology)?;
        assert!(waited_free_reaches(&scheduler, 1));
        assert_eq!(absent(&scheduler), "");
        Ok(())
    }

    /// (j') Two places reserved at the start, one waited worker left running; a second asked,
    /// `task.waited_class` raised in the same application, from a task of service whose thread
    /// is under the new class: none made, and
    /// `task.worker.list` says the growth waits while one runs — never a silent refusal; asked
    /// again from the thread of the test, which the engine never posed: the second is born, and
    /// the list says nothing more. Fault posed: the mark not written — the list says nothing.
    #[test]
    fn a_growth_left_waiting_while_one_runs_is_said() -> Result<(), TaskError> {
        let (scheduler, mut config, topology) = waited_scheduler(1, |config| {
            config.service_class = Some(ThreadClass::Economy);
            config.waited_class = ThreadClass::Standard;
            config.waited_workers = 2;
        })?;
        config.waited_workers = 1;
        scheduler.apply(&config, &topology)?;
        assert!(until(|| (0..scheduler.shared.worker_places)
            .filter(|place| { scheduler.shared.slots[*place].occupant() == Occupant::WaitedWorker })
            .count()
            == 1));
        assert!(!growth_waits(&scheduler));
        config.waited_class = ThreadClass::Prompt;
        config.waited_workers = 2;
        let applied = apply_from_service(&scheduler, config, &topology)?;
        assert!(until(|| applied.load(Ordering::Acquire)));
        assert_eq!(scheduler.worker_counts().waited, 1);
        assert!(growth_waits(&scheduler), "the growth left waiting is said");
        assert_eq!(absent(&scheduler), "");
        scheduler.apply(&config, &topology)?;
        assert!(waited_free_reaches(&scheduler, 2));
        assert!(!growth_waits(&scheduler));
        Ok(())
    }

    /// Whether `task.worker.list` says a growth of the waited workers waits.
    fn growth_waits(scheduler: &Scheduler) -> bool {
        crate::diagnostics::workers_of(scheduler, None).waited_growth_waits
    }

    /// (m) The waited worker held by a waited step, as by a `gpu.queue.wait` that sleeps: a
    /// second waited job runs on a worker of service meanwhile.
    #[test]
    fn a_waited_step_goes_to_the_service_when_every_waited_worker_is_held() -> Result<(), TaskError>
    {
        let (scheduler, _, _) = waited_scheduler(1, |config| config.max_blocking = Count::Set(2))?;
        let log = Log::default();
        let latch = Arc::new(AtomicBool::new(false));
        let latch_released = Lift::releasing(&latch);
        let first = spawn_first(&scheduler, &log, &latch)?;
        assert!(until(|| roles(&log, "test.first") == ["waited"]));
        let second = spawn_second(&scheduler, &log)?;
        let ran_meanwhile = until(|| ended(&scheduler, second));
        drop(latch_released);
        assert!(ran_meanwhile, "the second waited step waited for the first");
        assert_eq!(roles(&log, "test.second"), ["service"]);
        assert!(until(|| ended(&scheduler, first)));
        Ok(())
    }

    /// (n) A waited job of several steps while the waited worker is free: no worker of service
    /// is woken.
    #[test]
    fn the_waited_shelf_wakes_no_service_worker_while_a_waited_worker_is_free()
    -> Result<(), TaskError> {
        // Two places of the cap: a post while a waited step runs finds one free.
        let (scheduler, _, _) = waited_scheduler(2, |config| config.max_blocking = Count::Set(2))?;
        assert!(everyone_asleep(&scheduler));
        let before = wakes_of(&scheduler, Occupant::ServiceWorker);
        let log = Log::default();
        let job = spawn_command_steps(
            &scheduler,
            Box::new(Probe::new("test.waited", 8, &log)),
            JobPriority::Interactive,
        )?;
        assert!(until(|| ended(&scheduler, job)));
        assert_eq!(roles(&log, "test.waited"), ["waited"; 8]);
        // A worker of service woken counts its wake before it sleeps again.
        assert!(until(|| service_asleep(&scheduler)));
        assert_eq!(wakes_of(&scheduler, Occupant::ServiceWorker), before);
        Ok(())
    }

    /// (o) The shelf of the waited steps of one place, both takers kept off by the cap: the
    /// second token goes to the list of resumes, counted, then runs. The worker of service that
    /// held the cap kept busy once it gives its place back (`keep_the_releaser_busy`): both
    /// tokens run on the waited worker, the second taken up from the list of resumes.
    #[test]
    fn a_token_refused_by_the_waited_shelf_is_taken_up_again() -> Result<(), TaskError> {
        // The shelf of one place, by the hook of the tests: the table of the jobs never fills it.
        crate::participant::scheduler::WAITED_SHELF_SLOTS_FOR_TESTS
            .with(|slots| slots.set(Some(core::num::NonZeroUsize::MIN)));
        let started = waited_scheduler(1, |config| config.max_blocking = Count::Set(1));
        crate::participant::scheduler::WAITED_SHELF_SLOTS_FOR_TESTS.with(|slots| slots.set(None));
        let (scheduler, _, _) = started?;
        let log = Log::default();
        let latch = Arc::new(AtomicBool::new(false));
        let busy = Arc::new(AtomicBool::new(false));
        let (held, latch_released) = hold_the_cap(&scheduler, &log, &latch)?;
        let _busy_released = keep_the_releaser_busy(&scheduler, &log, &busy)?;
        let before = scheduler.status().jobs.overflowed;
        let jobs = [
            spawn_command_steps(
                &scheduler,
                Box::new(Probe::new("test.waited", 1, &log)),
                JobPriority::Interactive,
            )?,
            spawn_command_steps(
                &scheduler,
                Box::new(Probe::new("test.waited", 1, &log)),
                JobPriority::Interactive,
            )?,
        ];
        assert_eq!(scheduler.status().jobs.overflowed, before + 1);
        drop(latch_released);
        assert!(until(|| jobs.iter().all(|job| ended(&scheduler, *job))));
        assert!(until(|| ended(&scheduler, held)));
        assert!(until(|| roles(&log, "test.busy") == ["service"]));
        assert_eq!(roles(&log, "test.waited"), ["waited"; 2]);
        Ok(())
    }

    /// (p) The class lowered, then read back refused: the waited worker leaves, said; raised
    /// again from the thread of the test, a new one is born.
    #[test]
    fn a_class_lowered_then_raised_and_refused_brings_a_new_waited_worker() -> Result<(), TaskError>
    {
        let (scheduler, mut config, topology) = waited_scheduler(1, |_| {})?;
        assert!(waited_place(&scheduler).is_some());
        read_back_refused(&scheduler, true);
        config.waited_class = ThreadClass::Standard;
        scheduler.apply(&config, &topology)?;
        // Its place given back, not its count alone: the worker has left.
        assert!(until(|| no_waited_place(&scheduler)));
        assert_eq!(absent(&scheduler), "class_refused");
        assert_eq!(scheduler.worker_counts().waited, 0);
        read_back_refused(&scheduler, false);
        config.waited_class = ThreadClass::Prompt;
        scheduler.apply(&config, &topology)?;
        assert!(waited_free_reaches(&scheduler, 1));
        assert!(waited_place(&scheduler).is_some());
        Ok(())
    }

    /// A change of the classes, then of the placement, wakes each worker asleep of the two families
    /// once, though the thread that applies it looks at the sleepers again only once the worker it
    /// woke is asleep again. Fault posed: sleepers taken until none is left → the same worker woken
    /// at each look.
    #[test]
    fn a_change_of_class_or_placement_wakes_each_worker_once() -> Result<(), TaskError> {
        // Fixed (test): the looks held until a worker is asleep again, above the one of each family.
        const LOOKS_HELD: u32 = 6;
        let families = [Occupant::FrameWorker, Occupant::ServiceWorker];
        let asleep = |scheduler: &Scheduler| {
            service_asleep(scheduler) && staying_parked(scheduler, Occupant::FrameWorker)
        };
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.counters = true;
        config.service_class = Some(ThreadClass::Economy);
        config.pin_workers = Some(Placement::Off);
        let scheduler = Scheduler::start(&config, &topology)?;
        let held = &scheduler.shared.waited_test.families_asleep_again_waits;
        for (change, class, placement) in [
            ("the classes", ThreadClass::Standard, Placement::Off),
            ("the placement", ThreadClass::Standard, Placement::LevelSoft),
        ] {
            config.service_class = Some(class);
            config.pin_workers = Some(placement);
            assert!(stays_asleep(&scheduler, asleep));
            let before = families.map(|family| wakes_of(&scheduler, family));
            held.store(LOOKS_HELD, Ordering::Release);
            scheduler.apply(&config, &topology)?;
            held.store(0, Ordering::Release);
            assert!(stays_asleep(&scheduler, asleep));
            let after = families.map(|family| wakes_of(&scheduler, family));
            assert_eq!(
                [after[0] - before[0], after[1] - before[1]],
                [1, 1],
                "the wakes of the worker of frame and of service for a change of {change}"
            );
        }
        Ok(())
    }

    /// A worker about to sleep when the classes change, not announced yet to who wakes the sleepers,
    /// takes its new class all the same, without a wake: its last look reads the change. Fault
    /// posed: the last look blind to it → the worker sleeps under its former class.
    #[test]
    fn a_worker_about_to_sleep_takes_the_class_changed_meanwhile() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(0, 1);
        config.service_class = Some(ThreadClass::Economy);
        let scheduler = Scheduler::start(&config, &topology)?;
        let shared = &scheduler.shared;
        assert!(until(|| service_asleep(&scheduler)));
        let place = (0..shared.worker_places)
            .find(|place| shared.slots[*place].occupant() == Occupant::ServiceWorker)
            .ok_or(TaskError::Stopping)?;
        let slot = &shared.slots[place];
        let sleepers = &shared.sleep.sleepers[Family::Service.rank()];
        let last_look = Lift::holding(&slot.state.hold_before_last_look);
        let _task =
            scheduler.spawn_boxed(Band::Service, TaskTraits::default(), Box::new(|_| {}))?;
        assert!(until(|| slot
            .state
            .held_before_last_look
            .load(Ordering::Acquire)));
        // Its announcement taken off while the change is applied: the walk of the sleepers passes
        // before it.
        assert!(sleepers.remove(place, Ordering::SeqCst));
        config.service_class = Some(ThreadClass::Standard);
        scheduler.apply(&config, &topology)?;
        sleepers.insert(place, Ordering::SeqCst);
        drop(last_look);
        assert!(
            until(|| scheduler.thread_list().iter().any(|record| {
                record.kind == ThreadKind::Worker(Family::Service)
                    && record.requested == ThreadClass::Standard
            })),
            "the worker sleeps under its former class"
        );
        Ok(())
    }

    /// (q) The waited worker held between its count given back (T1) and its take (T3), a second
    /// waited step posted then: once let go, the first step holds its worker, and the second
    /// runs without waiting for it.
    #[test]
    fn a_second_waited_step_posted_in_the_window_is_never_left() -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_scheduler(1, |config| config.max_blocking = Count::Set(2))?;
        // Everyone asleep: only the wakes of the order of the takes and posts move the steps.
        assert!(everyone_asleep(&scheduler));
        let hooks = &scheduler.shared.waited_test;
        let hold_in_take_raised = Lift::holding(&hooks.hold_in_take);
        let log = Log::default();
        let latch = Arc::new(AtomicBool::new(false));
        let latch_released = Lift::releasing(&latch);
        let first = spawn_first(&scheduler, &log, &latch)?;
        assert!(until(|| hooks.held_in_take.load(Ordering::Acquire)));
        let second = spawn_second(&scheduler, &log)?;
        drop(hold_in_take_raised);
        let ran_meanwhile = until(|| ended(&scheduler, second));
        drop(latch_released);
        assert!(ran_meanwhile, "the second waited step was left");
        assert!(until(|| ended(&scheduler, first)));
        Ok(())
    }

    /// (r) The cap held by a step of the background, a waited step posted, the waited worker
    /// woken once meanwhile (a class changed): it parks again after two turns at most, woken
    /// twice at most; the place given back, the step runs once, no worker of service woken, the
    /// waited worker woken once more at most — the wake of the place given back —: on the waited
    /// worker; or on the worker of service that gave the place back, in the window where the
    /// waited worker it woke has given back its count among the free ones (T1) and not yet taken
    /// its token (T3) — that wake then spent for nothing, the waited worker parked again
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 9).
    #[test]
    fn a_held_cap_with_a_waited_token_costs_bounded_wakes_and_turns() -> Result<(), TaskError> {
        let (scheduler, mut config, topology) =
            waited_scheduler(2, |config| config.max_blocking = Count::Set(1))?;
        let shared = &scheduler.shared;
        let log = Log::default();
        let latch = Arc::new(AtomicBool::new(false));
        let (held, latch_released) = hold_the_cap(&scheduler, &log, &latch)?;
        assert!(until(|| waited_asleep(&scheduler)));
        let (turns, wakes) = (
            shared.waited_test.turns.load(Ordering::Acquire),
            wakes_of(&scheduler, Occupant::WaitedWorker),
        );
        let job = spawn_command_steps(
            &scheduler,
            Box::new(Probe::new("test.waited", 1, &log)),
            JobPriority::Interactive,
        )?;
        // The thread that changes the class looks again only once the worker it woke is asleep
        // again, more often than the bound below. The fault: it woke that worker each time.
        shared
            .waited_test
            .asleep_again_waits
            .store(4, Ordering::Release);
        config.waited_class = ThreadClass::Standard;
        scheduler.apply(&config, &topology)?;
        shared
            .waited_test
            .asleep_again_waits
            .store(0, Ordering::Release);
        assert!(until(|| {
            waited_listed(&scheduler)
                .is_some_and(|record| record.requested == ThreadClass::Standard)
        }));
        assert!(
            until(|| waited_asleep(&scheduler)),
            "the waited worker turned"
        );
        assert!(shared.waited_test.turns.load(Ordering::Acquire) - turns <= 2);
        assert!(wakes_of(&scheduler, Occupant::WaitedWorker) - wakes <= 2);
        // The worker of service that holds the cap aside, the other asleep.
        assert!(until(|| one_service_asleep(&scheduler)));
        let service_wakes = wakes_of(&scheduler, Occupant::ServiceWorker);
        let waited_wakes = wakes_of(&scheduler, Occupant::WaitedWorker);
        drop(latch_released);
        assert!(until(|| ended(&scheduler, job) && ended(&scheduler, held)));
        // Run once, on the waited worker; or on the worker of service that gave the place back,
        // which searches right after and takes the step while the waited worker it woke has
        // given back its count among the free ones (T1) and not yet taken it (T3): the order
        // of the take allows it (point 5 (h), test (q)), and that worker was never woken for it,
        // which the count of the wakes below checks. A worker kept busy in its place instead
        // would make the other worker of service, still in the last look of its sleep, see that
        // work and wake it.
        let ran = roles(&log, "test.waited");
        assert!(ran == ["waited"] || ran == ["service"], "{ran:?}");
        // The one wake of the place given back, counted before the waited worker took the step,
        // or before it found the token taken and parked again.
        assert!(
            until(|| waited_asleep(&scheduler)),
            "the waited worker parked again"
        );
        assert!(wakes_of(&scheduler, Occupant::WaitedWorker) - waited_wakes <= 1);
        // A worker of service woken counts its wake before it sleeps again.
        assert!(until(|| service_asleep(&scheduler)));
        assert_eq!(wakes_of(&scheduler, Occupant::ServiceWorker), service_wakes);
        Ok(())
    }

    /// Held while raised, by a guard of the test (`Lift::holding`): the task of a frame the worker
    /// of service that gives its place back in (s) takes first.
    static FRAME_TASK_HELD: AtomicBool = AtomicBool::new(false);

    /// The held task of a frame ended: let go, or past the bound of its wait.
    static FRAME_TASK_DONE: AtomicBool = AtomicBool::new(false);

    fn held_frame_task(_: &TaskContext<'_>, _: crate::fixed::TaskPayload) {
        held_while(&FRAME_TASK_HELD);
        FRAME_TASK_DONE.store(true, Ordering::Release);
    }

    static HELD_FRAME_TASK: crate::fixed::TaskKind = crate::fixed::TaskKind {
        name: "test.held_frame_task",
        run: held_frame_task,
    };

    /// (s) The waited worker held by a waited step, the other place of the cap held by a step of
    /// the background on a worker of service, a second waited step posted. The worker of service
    /// that gives its place back takes first a task of a frame of its own queue, which it posted
    /// at the end of its step (the service helps the frame, the last task left to the fast
    /// family: nobody else is woken for it): the place given back wakes the other worker of
    /// service, asleep, which plays the waited step without waiting for that task (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
    /// point 11 (a)).
    #[test]
    fn a_waited_step_never_waits_for_the_next_task_of_the_worker_that_gives_its_place_back()
    -> Result<(), TaskError> {
        // Two levels: the last task of a frame is left to the fast family (`task.tail_fast_only`).
        let topology = CpuTopology::given_levels(&[("Performance", 2), ("Efficiency", 2)])?;
        let mut config = SchedulerConfig::for_tests(0, 2);
        config.service_class = Some(SERVICE_CLASS);
        config.waited_workers = 1;
        config.max_blocking = Count::Set(2);
        config.service_helps_frame = crate::participant::Choice::On;
        let scheduler = Scheduler::start(&config, &topology)?;
        assert!(waited_free_reaches(&scheduler, 1));
        let log = Log::default();
        let held_waited = Arc::new(AtomicBool::new(false));
        // Each held step let go as its guard falls, whatever way the test ends.
        let waited_released = Lift::releasing(&held_waited);
        let first = spawn_first(&scheduler, &log, &held_waited)?;
        assert!(until(|| roles(&log, "test.first") == ["waited"]));
        let held_cap = Arc::new(AtomicBool::new(false));
        let (holder, cap_released) = hold_the_cap_as(&scheduler, &log, &held_cap, |holder| {
            holder.then_post = Some(&HELD_FRAME_TASK);
        })?;
        let second = spawn_second(&scheduler, &log)?;
        // The worker of service that does not hold the cap asleep.
        assert!(until(|| one_service_asleep(&scheduler)));
        let frame_task_held = Lift::holding(&FRAME_TASK_HELD);
        drop(cap_released);
        // Ended while the task of a frame still held its worker, never after it.
        let ran_meanwhile =
            until(|| ended(&scheduler, second)) && !FRAME_TASK_DONE.load(Ordering::Acquire);
        drop(frame_task_held);
        assert!(
            ran_meanwhile,
            "the waited step waited for the next task of the worker"
        );
        // On the other worker of service, woken: never on the waited worker, still held.
        assert_eq!(roles(&log, "test.second"), ["service"]);
        assert!(until(|| ended(&scheduler, holder)));
        drop(waited_released);
        assert!(until(|| ended(&scheduler, first)));
        Ok(())
    }

    /// A waited worker refuses its class between the count of those staying and the change of
    /// the count applied by an application that grows them from one to two: the count applied
    /// says the one born, never the one gone (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 12).
    #[test]
    fn a_refusal_while_an_application_counts_stays_counted() -> Result<(), TaskError> {
        // The waited worker asleep, then held at its rest once woken, before it poses its class
        // again: it refuses only once the application read `have`.
        let (scheduler, mut config, topology) = waited_asleep_scheduler()?;
        let shared = &scheduler.shared;
        let hooks = &shared.waited_test;
        let Some(place) = waited_place(&scheduler) else {
            panic!("a waited worker runs");
        };
        let rest = &shared.slots[place].state;
        let hold_at_rest_raised = Lift::holding(&rest.hold_at_rest);
        read_back_refused(&scheduler, true);
        let hold_in_apply_raised = Lift::holding(&hooks.hold_in_apply);
        config.waited_workers = 2;
        config.waited_class = ThreadClass::Standard;
        let applying = apply_aside(&scheduler, config, &topology, &hooks.held_in_apply);
        drop(hold_at_rest_raised);
        // The change of class woke the waited worker, which now refuses it and leaves, while the
        // application holds the count of those staying it read (one).
        assert!(until(|| no_waited_place(&scheduler)));
        read_back_refused(&scheduler, false);
        drop(hold_in_apply_raised);
        assert_applied(applying);
        assert_one_waited(&scheduler);
        assert_eq!(shared.occupants_staying(Occupant::WaitedWorker), 1);
        Ok(())
    }

    /// A waited worker refuses the class an application wrote before that application counts
    /// those staying, its place still held: the application grows none, and the refusal stays
    /// the reason — never `no_thread`, never a thread made to read the same class; the next
    /// application grows one (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    #[test]
    fn a_refusal_before_an_application_counts_grows_none() -> Result<(), TaskError> {
        let (scheduler, mut config, topology) = waited_asleep_scheduler()?;
        let shared = &scheduler.shared;
        let hooks = &shared.waited_test;
        read_back_refused(&scheduler, true);
        let hold_before_count_raised = Lift::holding(&hooks.hold_before_count);
        config.waited_class = ThreadClass::Standard;
        let applying = apply_aside(&scheduler, config, &topology, &hooks.held_before_count);
        // The change of class woke the waited worker, which refuses it and leaves before the
        // application counts those staying.
        assert!(until(|| shared.occupants_staying(Occupant::WaitedWorker)
            == 0
            && absent(&scheduler) == "class_refused"));
        drop(hold_before_count_raised);
        assert_applied(applying);
        assert_eq!(scheduler.worker_counts().waited, 0);
        // Its place given back, no other made.
        assert!(until(|| no_waited_place(&scheduler)));
        assert_eq!(absent(&scheduler), "class_refused");
        // The next application grows one, the class now read back above.
        read_back_refused(&scheduler, false);
        scheduler.apply(&config, &topology)?;
        assert_one_waited(&scheduler);
        Ok(())
    }

    /// A waited worker refuses the classes of one application, kept off the cores until the next
    /// one wrote classes that hold and holds before its count: the refusal names the application
    /// whose classes it read, so the next one grows a waited worker — never left with none until
    /// a third (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (g), `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    #[test]
    fn a_refusal_of_the_classes_before_grows_one() -> Result<(), TaskError> {
        let (scheduler, mut config, topology) = waited_asleep_scheduler()?;
        let hooks = &scheduler.shared.waited_test;
        // The classes of the first application refused, the worker held before it names them.
        read_back_refused(&scheduler, true);
        let hold_before_refusal_raised = Lift::holding(&hooks.hold_before_refusal);
        let first = config.waited_class;
        config.waited_class = ThreadClass::Standard;
        scheduler.apply(&config, &topology)?;
        assert!(until(|| hooks.held_before_refusal.load(Ordering::Acquire)));
        // The next application writes classes that hold, and is held before its count.
        read_back_refused(&scheduler, false);
        let hold_before_count_raised = Lift::holding(&hooks.hold_before_count);
        config.waited_class = first;
        let applying = apply_aside(&scheduler, config, &topology, &hooks.held_before_count);
        // The refusal comes now, its place given back before the count.
        drop(hold_before_refusal_raised);
        assert!(until(|| no_waited_place(&scheduler)));
        drop(hold_before_count_raised);
        assert_applied(applying);
        assert_one_waited(&scheduler);
        Ok(())
    }

    /// An application changes the classes of the waited workers, and the waited worker, kept off
    /// the cores, has not read them yet when the next one, which changes no class, applies: its
    /// refusal names the first, whose classes it read, never the second, which then grows one
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (g), `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    #[test]
    fn a_refusal_names_the_application_that_wrote_the_classes() -> Result<(), TaskError> {
        let (scheduler, mut config, topology) = waited_asleep_scheduler()?;
        let shared = &scheduler.shared;
        let hooks = &shared.waited_test;
        let Some(place) = waited_place(&scheduler) else {
            panic!("a waited worker runs");
        };
        let rest = &shared.slots[place].state;
        // Woken by the change of class, it is held at its rest before it reads it.
        let hold_at_rest_raised = Lift::holding(&rest.hold_at_rest);
        read_back_refused(&scheduler, true);
        config.waited_class = ThreadClass::Standard;
        scheduler.apply(&config, &topology)?;
        assert!(until(|| rest.held_at_rest.load(Ordering::Acquire)));
        // The next application writes the same classes, held before its count.
        let hold_before_count_raised = Lift::holding(&hooks.hold_before_count);
        let applying = apply_aside(&scheduler, config, &topology, &hooks.held_before_count);
        // The worker reads the classes, refuses them and leaves, its place given back.
        drop(hold_at_rest_raised);
        assert!(until(|| no_waited_place(&scheduler)));
        read_back_refused(&scheduler, false);
        drop(hold_before_count_raised);
        assert_applied(applying);
        assert_one_waited(&scheduler);
        Ok(())
    }

    /// Applies `config` from a task of service, whose thread is under the waited class of these
    /// tests: whether it applied, once the task ran.
    fn apply_from_service(
        scheduler: &Scheduler,
        config: SchedulerConfig,
        topology: &CpuTopology,
    ) -> Result<Arc<AtomicBool>, TaskError> {
        let control = scheduler.control();
        let given = topology.clone();
        let applied = Arc::new(AtomicBool::new(false));
        let done = Arc::clone(&applied);
        scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(move |_| {
                if control.apply(&config, &given).is_ok() {
                    done.store(true, Ordering::Release);
                }
            }),
        )?;
        Ok(applied)
    }

    /// A waited worker refuses the classes of an application made from a thread under
    /// `task.waited_class`, before it counts: the refusal is the reason, never a creator too low
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 2). The next application from such a thread, the classes held, says
    /// to the journal the growth left waiting for a higher creator, which the refusal did not
    /// say (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 9).
    #[test]
    fn a_refusal_from_a_lower_thread_says_the_refusal() -> Result<(), TaskError> {
        let (scheduler, mut config, topology) = waited_asleep_scheduler()?;
        let shared = &scheduler.shared;
        let hooks = &shared.waited_test;
        read_back_refused(&scheduler, true);
        let hold_before_count_raised = Lift::holding(&hooks.hold_before_count);
        // Raised above the class of the task of service that applies it.
        config.waited_class = ThreadClass::Standard;
        let applied = apply_from_service(&scheduler, config, &topology)?;
        assert!(until(|| hooks.held_before_count.load(Ordering::Acquire)));
        // The change of class woke the waited worker, which refuses it and leaves before the
        // application counts those staying.
        assert!(until(
            || shared.occupants_staying(Occupant::WaitedWorker) == 0
        ));
        drop(hold_before_count_raised);
        assert!(until(|| applied.load(Ordering::Acquire)));
        assert_eq!(scheduler.worker_counts().waited, 0);
        assert_eq!(absent(&scheduler), "class_refused");
        // Its creator too low, the next growth still waits for a higher one: said by the mark.
        assert!(shared.waited_growth_waits.load(Ordering::Acquire));
        // The next one, from a task of service too, the classes held: the growth waits for a
        // higher creator, said once to the journal. Only the records written from here: the
        // history is a ring that overwrites its oldest.
        read_back_refused(&scheduler, false);
        t3dd_journal::test_support::settle();
        let after = t3dd_journal::newest_sequence();
        let applied = apply_from_service(&scheduler, config, &topology)?;
        assert!(until(|| applied.load(Ordering::Acquire)));
        assert_eq!(absent(&scheduler), "waiting_for_a_higher_creator");
        assert!(shared.waited_growth_waits.load(Ordering::Acquire));
        let line = "1 waited worker(s) more wait for an application of task.* from a thread at the class standard or above";
        let said = || {
            t3dd_journal::test_support::settle();
            t3dd_journal::test_support::count_after(after, Some(crate::CHANNEL), line).0
        };
        assert!(until(|| said() > 0), "the growth left waiting was not said");
        // Once: no other test of the crate applies from a thread under `standard` raised to it.
        assert_eq!(said(), 1);
        Ok(())
    }

    /// Two applications led at once, from two handles, run one after the other: the second,
    /// begun while the first is held between its number and its write of the classes, takes no
    /// number and writes no word before the first ended; then its word stays — a waited worker
    /// never compares itself to the classes of one with the settings of the other.
    #[test]
    fn two_applications_led_at_once_run_one_after_the_other() -> Result<(), TaskError> {
        let (scheduler, mut config, topology) = waited_scheduler(1, |_| {})?;
        let shared = &scheduler.shared;
        let hooks = &shared.waited_test;
        let first = shared.applications.load(Ordering::Acquire) + 1;
        hooks.tune_held_for.store(first, Ordering::Release);
        let hold_before_tune_raised = Lift::holding(&hooks.hold_before_tune);
        // The first keeps the classes of the start; held before it writes them.
        let applying = apply_aside(&scheduler, config, &topology, &hooks.held_before_tune);
        // The second changes the class of the waited workers, led from another handle.
        config.waited_class = ThreadClass::Standard;
        let control = scheduler.control();
        let given = topology.clone();
        let second = std::thread::spawn(move || control.apply(&config, &given).map(drop));
        // The first holds the applications: the second waits, its number not taken.
        assert!(shared.applying.try_lock().is_err());
        assert_eq!(shared.applications.load(Ordering::Acquire), first);
        drop(hold_before_tune_raised);
        assert_applied(applying);
        assert_applied(second);
        let classes = shared.tunables.waited_classes();
        assert_eq!(classes.application, first + 1);
        assert_eq!(classes.waited, ThreadClass::Standard);
        Ok(())
    }

    /// The classes of the waited workers and their application come back whole from their word.
    #[test]
    fn the_waited_classes_come_back_whole() {
        let classes = crate::participant::WaitedClasses {
            waited: ThreadClass::Prompt,
            service: SERVICE_CLASS,
            application: 1 << 40,
        };
        assert_eq!(
            crate::participant::WaitedClasses::of(classes.word()),
            classes
        );
    }

    /// A step past the budget of a job on the waited workers and past the budget of a step at
    /// once: its job is counted sent back to the service, whatever its overruns did (amendment
    /// 46 point 12).
    #[test]
    fn a_step_past_both_budgets_is_counted_sent_back() -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_scheduler(1, |config| {
            config.waited_job_budget_ms = 1;
            config.initial_frame_period = Some(t3dd_base::NanoDuration::from_millis(1));
            config.jobs.step_overruns_before_demotion = 1;
        })?;
        // Everyone asleep, as in (n): the first step goes to the waited worker, free.
        assert!(everyone_asleep(&scheduler));
        let log = Log::default();
        let mut probe = Probe::new("test.both", 2, &log);
        probe.lasts = Duration::from_millis(2);
        let job = spawn_command_steps(&scheduler, Box::new(probe), JobPriority::Interactive)?;
        assert!(until(|| ended(&scheduler, job)));
        let jobs = scheduler.status().jobs;
        assert!(jobs.demotions >= 1, "{jobs:?}");
        assert_eq!(jobs.waited_jobs_demoted, 1, "{jobs:?}");
        Ok(())
    }

    /// A waited worker asked past the places reserved at start never takes a place of the two
    /// families (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 12, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1): the service family shrunk, a
    /// second waited worker asked is not born, and the family grows back without
    /// `task.too_many_threads`.
    #[test]
    fn a_waited_worker_never_takes_a_place_of_the_families() -> Result<(), TaskError> {
        let (scheduler, mut config, topology) = waited_scheduler(2, |config| {
            // Exactly the places of the two families, and the one of the waited worker.
            config.max_participants = Count::Set(2);
        })?;
        let shared = &scheduler.shared;
        config.service_workers = Count::Set(1);
        scheduler.apply(&config, &topology)?;
        // The worker of service asked to leave gave its place back.
        assert!(until(|| shared.occupants_staying(Occupant::ServiceWorker)
            == 1
            && (0..shared.worker_places)
                .filter(|place| shared.slots[*place].occupant() == Occupant::ServiceWorker)
                .count()
                == 1));
        config.waited_workers = 2;
        scheduler.apply(&config, &topology)?;
        assert_eq!(shared.occupants_staying(Occupant::WaitedWorker), 1);
        assert_eq!(scheduler.worker_counts().waited, 1);
        config.service_workers = Count::Set(2);
        let grown = scheduler.apply(&config, &topology);
        assert!(grown.is_ok(), "{grown:?}");
        assert_eq!(scheduler.worker_counts().service, 2);
        Ok(())
    }

    /// No waited worker past the places reserved at start, said when none runs: asked from none
    /// to two with one place, one is born; asked from none to one with none, none, `no_thread`.
    #[test]
    fn a_waited_worker_past_the_places_reserved_is_said() -> Result<(), TaskError> {
        let (scheduler, mut config, topology) =
            waited_scheduler(1, |config| config.waited_workers = 0)?;
        config.waited_workers = 1;
        scheduler.apply(&config, &topology)?;
        assert_eq!(scheduler.worker_counts().waited, 0);
        assert_eq!(absent(&scheduler), "no_thread");
        Ok(())
    }

    /// Fixed (test): the budget of one pump of the attached thread of the test, far above what
    /// one step that does nothing takes on a loaded machine.
    const PUMP_BUDGET: t3dd_base::NanoDuration = t3dd_base::NanoDuration(1_000_000_000);

    /// A thread that waits on work of the service it posted plays it itself (`pump_service`),
    /// whatever worker of the service exists and whatever the cap of the blocking tasks: the
    /// cap at 1 and the only worker of service holding it with a blocking job — as the system
    /// holds one at `idle` off the cores under a load of other programs —, a second blocking
    /// job of the engine posted is left to the service by `pump`, and played on the attached
    /// thread by `pump_service`, which takes no place of the cap. Faults posed: `pump_service`
    /// searching as `pump` does, or taking a place of the cap as a worker does; the job never
    /// ends while the worker is held.
    #[test]
    fn a_thread_that_waits_plays_the_service_its_workers_leave() -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_scheduler(1, |config| config.max_blocking = Count::Set(1))?;
        let log = Log::default();
        let latch = Arc::new(AtomicBool::new(false));
        let (held, opens) = hold_the_cap(&scheduler, &log, &latch)?;
        let helped = scheduler.job_spawner().spawn_job(
            Box::new(Probe::new("test.helped", 1, &log)),
            JobTraits {
                priority: JobPriority::Normal,
                blocking: true,
                indivisible: false,
                preparation: false,
            },
        )?;
        let mut me = scheduler.attach_current_thread(
            crate::participant::AttachedRole::Participant("test"),
            crate::threads::CoreOccupancy::Sleeping,
        )?;
        let pumped = me.pump(PUMP_BUDGET)?;
        let left = !ended(&scheduler, helped) && roles(&log, "test.helped").is_empty();
        let served = me.pump_service(PUMP_BUDGET)?;
        let played = ended(&scheduler, helped);
        drop(opens);
        assert!(until(|| ended(&scheduler, held)));
        assert!(left, "`pump` took the work of the service: {pumped:?}");
        assert!(
            played,
            "`pump_service` left the job to the worker held: {served:?}"
        );
        assert_eq!(roles(&log, "test.helped"), ["other"]);
        Ok(())
    }

    /// A thread that waits on a blocking waited task it posted — the application of `task.*` at
    /// the stop — plays it itself while the waited worker is free but the cap of the blocking
    /// tasks is full: the cap at 1, held by the only worker of service, the waited worker counted
    /// free and asleep, a task of the reserve posted blocking and waited is played by
    /// `pump_service` on the attached thread. Fault posed: the waited shelves left to a free
    /// waited worker whatever the cap — the task waits for the worker of service held.
    #[test]
    fn a_thread_that_waits_plays_a_blocking_waited_task_the_full_cap_leaves()
    -> Result<(), TaskError> {
        let (scheduler, _, _) = waited_scheduler(1, |config| config.max_blocking = Count::Set(1))?;
        let log = Log::default();
        let latch = Arc::new(AtomicBool::new(false));
        let (held, opens) = hold_the_cap(&scheduler, &log, &latch)?;
        assert!(
            until(|| waited_asleep(&scheduler)),
            "the waited worker asleep"
        );
        let traits = TaskTraits {
            blocking: true,
            waited: true,
            ..TaskTraits::default()
        };
        scheduler.spawn_boxed(Band::Service, traits, noting("test.apply", &log))?;
        // The waited worker, woken by the post and kept from the token by the full cap, is
        // counted free again: without the help under the full cap, the task is left to it.
        assert!(waited_free_reaches(&scheduler, 1), "the waited worker free");
        let mut me = scheduler.attach_current_thread(
            crate::participant::AttachedRole::Participant("test"),
            crate::threads::CoreOccupancy::Sleeping,
        )?;
        let served = me.pump_service(PUMP_BUDGET)?;
        let played = roles(&log, "test.apply");
        drop(opens);
        assert!(until(|| ended(&scheduler, held)));
        assert_eq!(
            played,
            ["other"],
            "`pump_service` left the task to the waited worker, which the full cap keeps from it: \
             {served:?}"
        );
        Ok(())
    }

    /// The place of the worker of service of `scheduler`, the only one it runs.
    fn service_slot(scheduler: &Scheduler) -> &ParticipantSlot {
        let shared = &scheduler.shared;
        (0..shared.worker_places)
            .find(|place| shared.slots[*place].occupant() == Occupant::ServiceWorker)
            .map(|place| &shared.slots[place])
            .unwrap_or_else(|| panic!("a worker of service runs"))
    }

    /// Fixed (test): how long a task of the service may wait for the worker born again on a
    /// place, its thread just started: far above a start on a loaded machine, and far below
    /// `LIMIT`, past which the thread that left is let go by its point of the tests.
    const BORN_AGAIN_PLAYS_WITHIN: Duration = Duration::from_secs(10);

    /// A worker holds its hold of life at work, and lets it go before it gives its place back
    /// (`ParticipantSlot::life`): a worker born again on that place plays its work while the
    /// thread that left is held after it left, before its end. Fault posed: the hold let go as
    /// the thread ends — the worker born again waits on it, and plays nothing while the thread
    /// that left is held.
    #[test]
    fn a_worker_born_again_on_a_place_never_waits_for_the_thread_that_left() -> Result<(), TaskError>
    {
        let (scheduler, mut config, topology) = waited_scheduler(1, |_| {})?;
        let slot = service_slot(&scheduler);
        let held = || slot.life_held();
        assert!(until(held), "the hold of life of a worker is taken");
        let hold_after_leave_raised = Lift::holding(&slot.state.hold_after_leave);
        config.service_workers = Count::Set(0);
        scheduler.apply(&config, &topology)?;
        assert!(
            until(|| slot.state.held_after_leave.load(Ordering::Acquire)),
            "the worker of service never left"
        );
        config.service_workers = Count::Set(1);
        scheduler.apply(&config, &topology)?;
        let played = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&played);
        scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(move |_| seen.store(true, Ordering::Release)),
        )?;
        let in_time =
            t3dd_base::test_support::until_within(BORN_AGAIN_PLAYS_WITHIN, TEST_POLL, &mut || {
                played.load(Ordering::Acquire)
            });
        let born_here = slot.occupant() == Occupant::ServiceWorker;
        let still_held = slot.state.held_after_leave.load(Ordering::Acquire);
        drop(hold_after_leave_raised);
        assert!(born_here, "the worker born again took another place");
        assert!(still_held, "the thread that left was let go too early");
        assert!(
            in_time,
            "the worker born again waited for the thread that left"
        );
        Ok(())
    }

    /// A worker that leaves lets its hold of life go only once its place is given back
    /// (`ParticipantSlot::life`): held just before it gives its place back, it still holds it,
    /// so that a stop waiting on the hold never wakes to a place still held, and never parks
    /// there without the class it was lent; let go, the place is given back and the hold free.
    /// Fault posed: the hold let go before the place is given back — it is free while the worker
    /// is held there.
    #[test]
    fn a_worker_lets_its_hold_of_life_go_only_once_its_place_is_given_back() -> Result<(), TaskError>
    {
        let (scheduler, mut config, topology) = waited_scheduler(1, |_| {})?;
        let slot = service_slot(&scheduler);
        let held = || slot.life_held();
        assert!(until(held), "the hold of life of a worker is taken");
        let hold_giving_back_raised = Lift::holding(&slot.state.hold_giving_back);
        config.service_workers = Count::Set(0);
        scheduler.apply(&config, &topology)?;
        let came = until(|| slot.state.held_giving_back.load(Ordering::Acquire));
        let kept = held();
        let place_held = slot.occupant() == Occupant::ServiceWorker;
        drop(hold_giving_back_raised);
        assert!(came, "the worker of service never left");
        assert!(place_held, "the place was given back before the point");
        assert!(
            kept,
            "the worker let its hold of life go before it gave its place back"
        );
        assert!(
            until(|| slot.occupant() == Occupant::Free && !held()),
            "the worker never gave its place back, nor let its hold go"
        );
        Ok(())
    }
}

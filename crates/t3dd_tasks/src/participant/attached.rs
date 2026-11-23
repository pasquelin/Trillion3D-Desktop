//! The attached threads (§3.10, §3.11): a thread the scheduler did not make, that owns a
//! datum or a loop — the main thread, the conductor of the frame, a test, a tool. It gets its
//! class posed and read back and its place in the list of threads; a `Main` or a
//! `Participant` gets a place of participant, an arena and an inbox ranged by the same bands
//! as every queue. A `Main` runs only what is bound to it, at its service point (`pump`); a
//! `Participant` takes work like a worker while it waits — and, with zero worker threads, it
//! is the only one that runs anything. Where the calling thread may not block (the main
//! thread of the browser), no wait ever parks: it answers "not yet".

use core::marker::PhantomData;
use core::num::{NonZeroU64, NonZeroUsize};
use core::sync::atomic::Ordering;
use std::rc::Rc;
use std::sync::Arc;

use t3dd_alloc::WorkerArena;
use t3dd_base::NanoDuration;
use t3dd_collections::BoundedQueue;
use t3dd_topology::{ReadBack, ThreadClass, current_thread_class};

use super::perf_hint::{perf_hint_pending, serve_perf_hint};
use super::post::{Placed, Poster, post};
use super::scheduler::{TaskHandle, set_current_timer_slack};
use super::take::{Seeker, between_runs, has_work};
use super::worker::{Stage, hand_over_queues, run_due, run_found, run_inline};
use super::{Family, Occupant, ParticipantIndex, Shared, TaskError, lock, put_cell, take_class};
use crate::counters::Counter;
use crate::fixed::WaitFor;
use crate::fixed::{PooledTask, TaskKind, TaskPayload, TaskTraits};
use crate::queue::{Band, Shelf, TaskRef};
use crate::sleep::{notify, park, spin, wake_one_after_write, wake_worker};
use crate::threads::{CoreOccupancy, PinState, ThreadKind, ThreadRecord, ThreadState};

/// The role of an attached thread: whether it runs tasks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AttachedRole {
    /// It submits runs, receives their end by its port, sleeps the rest of the time: no
    /// place of participant, no arena, no queue.
    Conductor,
    /// It runs only the tasks bound to it, at each turn of its loop; it never steals.
    Main,
    /// It takes work of the bands of a frame while it waits; named for the diagnostics.
    Participant(&'static str),
}

/// The place of an attached thread that runs tasks: the affinity of a node or of a task of
/// fixed payload bound to it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AttachedId(pub(crate) usize);

impl AttachedId {
    /// Its place among the participants.
    pub fn participant(self) -> ParticipantIndex {
        ParticipantIndex(self.0)
    }
}

/// What a turn of `pump` did.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PumpReport {
    /// The tasks run.
    pub ran: u32,
    /// Whether it stopped because nothing was left (otherwise its budget was spent).
    pub idle: bool,
}

/// What a wait gave.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WaitReport {
    /// The task finished.
    Done,
    /// Not yet, and the calling thread may not block: the host asks again later.
    NotYet,
}

/// An attached thread. It belongs to the thread that attached: neither `Send` nor `Sync`.
pub struct AttachedThread {
    shared: Arc<Shared>,
    role: AttachedRole,
    /// Its place of participant (`Main`, `Participant`).
    place: Option<usize>,
    /// Its place in the list of threads.
    thread_place: usize,
    /// Its arena, lent to each task it runs.
    arena: Option<WorkerArena>,
    /// The stage its arena was last reset at.
    stage: Stage,
    /// How it searches.
    seeker: Option<Seeker>,
    /// The class it posed on itself: compared with `task.conductor_class`, one read.
    class: Option<ThreadClass>,
    /// Not `Send`: an attached thread stays on its thread. A marker only, no data.
    _thread_bound: PhantomData<Rc<()>>,
}

/// Attaches the calling thread (`Scheduler::attach_current_thread`).
pub(crate) fn attach(
    shared: &Arc<Shared>,
    role: AttachedRole,
    occupancy: CoreOccupancy,
) -> Result<AttachedThread, TaskError> {
    let name = match role {
        AttachedRole::Conductor => "conductor",
        AttachedRole::Main => "main",
        AttachedRole::Participant(name) => name,
    };
    let class = attached_class(shared, role);
    let enlisted = shared.threads.enlist(ThreadRecord {
        name: name.to_owned(),
        kind: ThreadKind::Attached(role),
        requested: class.unwrap_or(t3dd_topology::ThreadClass::Critical),
        read_back: ReadBack::NotReadable,
        state: ThreadState::Ok,
        stack_bytes: None,
        occupancy,
        participant: None,
        pinned: PinState::NotAsked,
    })?;
    let read_back = match class {
        Some(class) => take_class(shared, enlisted.at, class),
        None => {
            let read_back = current_thread_class();
            shared
                .threads
                .update(enlisted.at, |record| record.read_back = read_back);
            read_back
        }
    };
    let occupant = match role {
        AttachedRole::Conductor => None,
        AttachedRole::Main => Some(Occupant::AttachedMain),
        AttachedRole::Participant(_) => Some(Occupant::AttachedParticipant),
    };
    let mut attached = AttachedThread {
        shared: Arc::clone(shared),
        role,
        place: None,
        thread_place: enlisted.at,
        arena: None,
        stage: Stage::now(shared),
        seeker: None,
        class,
        _thread_bound: PhantomData,
    };
    let Some(occupant) = occupant else {
        return Ok(attached);
    };
    let place = (shared.worker_places..shared.slots.len()).find(|place| {
        let slot = &shared.slots[*place];
        slot.queues_empty()
            && slot
                .state
                .occupant
                .compare_exchange(
                    Occupant::Free as u8,
                    occupant as u8,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
    });
    let Some(place) = place else {
        // `attached` frees its place in the list of threads when dropped.
        return Err(TaskError::TooManyThreads {
            places: "the attached threads (`task.attached_participants_max`)",
        });
    };
    let slot = &shared.slots[place];
    let inbox_slots = usize::try_from(lock(&shared.creation).inbox_slots)
        .ok()
        .and_then(NonZeroUsize::new)
        .unwrap_or(NonZeroUsize::MIN);
    // Both are written whatever a stale waker or poster reads at the same moment: the
    // write waits out its borrow, it is never skipped.
    put_cell(
        &slot.inbox,
        Some(
            Band::ALL
                .iter()
                .map(|_| BoundedQueue::new(inbox_slots))
                .collect(),
        ),
    );
    put_cell(&slot.thread, Some(std::thread::current()));
    slot.state
        .os_id
        .store(u64::try_from(place).unwrap_or(u64::MAX), Ordering::Release);
    shared.threads.update(enlisted.at, |record| {
        record.participant = Some(ParticipantIndex(place))
    });
    if role == AttachedRole::Main {
        shared.throttle.take_main_sign(read_back);
        shared
            .main_participant
            .store(u64::try_from(place).unwrap_or(0) + 1, Ordering::Release);
    }
    let _ = t3dd_journal::register_current_thread();
    attached.place = Some(place);
    attached.arena = Some(WorkerArena::new(shared.account, shared.arena_initial_bytes));
    attached.seeker = Some(Seeker::new(place, occupant));
    Ok(attached)
}

/// The class an attached thread of `role` is given: `task.conductor_class` for the conductor
/// and a participant; none for the main thread, which keeps the class the system gives it
/// and is only read.
fn attached_class(shared: &Shared, role: AttachedRole) -> Option<ThreadClass> {
    match role {
        AttachedRole::Conductor | AttachedRole::Participant(_) => {
            Some(shared.tunables.attached_class())
        }
        AttachedRole::Main => None,
    }
}

impl AttachedThread {
    /// Its role.
    pub fn role(&self) -> AttachedRole {
        self.role
    }

    /// Its place of participant, when it runs tasks.
    pub fn id(&self) -> Option<AttachedId> {
        self.place.map(AttachedId)
    }

    /// Poses its class again when `task.conductor_class` changed (§9: at once, here at its
    /// next call), and reads it back. Only its own class counts: a change of the classes of
    /// the workers costs it one read, never a call to the system nor the lock of the list.
    fn refresh_class(&mut self) {
        let wanted = attached_class(&self.shared, self.role);
        if wanted == self.class {
            return;
        }
        self.class = wanted;
        if let Some(class) = wanted {
            take_class(&self.shared, self.thread_place, class);
        }
    }

    /// Runs the tasks it may take — bound to it for a `Main`; for a `Participant`, the
    /// bands of a frame, and every band when no worker of service exists — until none is
    /// left or `budget` is spent. Without workers of service, the deadline of the keeper of
    /// time is checked here too.
    pub fn pump(&mut self, budget: NanoDuration) -> PumpReport {
        self.refresh_class();
        let shared = &self.shared;
        let (Some(place), Some(arena), Some(seeker)) =
            (self.place, self.arena.as_mut(), self.seeker.as_mut())
        else {
            return PumpReport { ran: 0, idle: true };
        };
        let started = shared.clock.now();
        let mut ran = 0_u32;
        loop {
            if keeps_time(shared, seeker.occupant) && keep_time(shared, place, arena) {
                ran += 1;
            }
            let Some(found) = seeker.find(shared) else {
                return PumpReport { ran, idle: true };
            };
            run_found(shared, place, arena, &mut self.stage, found);
            ran += 1;
            if shared.clock.now().saturating_since(started) >= budget {
                return PumpReport { ran, idle: false };
            }
        }
    }

    /// Posts a task of fixed payload: as a participant for a `Participant` (its own queue
    /// first, and run here at once when every queue of a frame band is full), from outside
    /// otherwise.
    ///
    /// # Errors
    ///
    /// `task.pool_full`, `task.queue_full`.
    pub fn spawn_fixed(
        &mut self,
        kind: &'static TaskKind,
        payload: TaskPayload,
        band: Band,
    ) -> Result<(), TaskError> {
        self.refresh_class();
        let poster = match (self.role, self.place) {
            (AttachedRole::Participant(_), Some(place)) => Poster::Participant(place),
            _ => Poster::Outside,
        };
        let placed = post(
            &self.shared,
            PooledTask::Fixed { kind, payload },
            band,
            TaskTraits::default(),
            poster,
        )?;
        if let (Placed::RunNow(posted), Some(place), Some(arena)) =
            (placed, self.place, self.arena.as_ref())
        {
            let scratch = arena.lend();
            run_inline(&self.shared, place, band, &scratch, posted.slot);
        }
        Ok(())
    }

    /// Waits for the task of `handle` (§3.10): a `Participant` runs work while it waits,
    /// spins, then parks until the task, or new work it serves, wakes it; a `Main` runs its
    /// inbox, then parks; the conductor never waits (it answers "not yet"). Where the
    /// calling thread may not block, no wait ever parks: "not yet".
    ///
    /// # Errors
    ///
    /// `task.wait_taken` when another thread already waits for this task: one waiter per
    /// task.
    pub fn wait_task(&mut self, handle: TaskHandle) -> Result<WaitReport, TaskError> {
        self.refresh_class();
        let may_block = self.shared.provider.caller_may_block();
        // The families it was woken in, counted as searching by who woke it: the count is
        // given back once it found work (and the next is woken), or before it sleeps again.
        let mut searching = Searching::default();
        let answer = loop {
            let shared = &self.shared;
            if shared.pool.is_finished(handle.posted) {
                break Ok(WaitReport::Done);
            }
            let (Some(place), Some(arena), Some(seeker)) =
                (self.place, self.arena.as_mut(), self.seeker.as_mut())
            else {
                break Ok(WaitReport::NotYet);
            };
            // Without workers of service it keeps time while it waits, as at its pump
            // (amendment 7 point 2): a task that waits for a timer is never stuck.
            let keeper = keeps_time(shared, seeker.occupant);
            if keeper && keep_time(shared, place, arena) {
                continue;
            }
            if let Some(found) = seeker.find(shared) {
                searching.stop(shared, place, Stop::Found);
                run_found(shared, place, arena, &mut self.stage, found);
                continue;
            }
            if !may_block {
                break Ok(WaitReport::NotYet);
            }
            let occupant = seeker.occupant;
            let spin_for = NanoDuration(
                shared.tunables.spin_ns[Family::Frame.index()].load(Ordering::Relaxed),
            );
            let (found, _) = spin(shared, spin_for, || {
                shared.pool.is_finished(handle.posted) || has_work(shared, occupant, place)
            });
            if found {
                continue;
            }
            match shared.pool.wait_for(handle.posted, place) {
                WaitFor::Finished => break Ok(WaitReport::Done),
                WaitFor::Taken => break Err(TaskError::WaitTaken),
                WaitFor::Wait => {}
            }
            // Nothing found: it stops searching before it sleeps again.
            searching.stop(shared, place, Stop::Sleeping);
            // It sleeps among the families it serves, so that work posted for them wakes it
            // too: never a wait on a task while the work that leads to it sits unseen.
            let families = served_families(shared, occupant);
            for family in families.iter().flatten() {
                shared.sleep.sleepers[family.index()].insert(place, Ordering::SeqCst);
            }
            core::sync::atomic::fence(Ordering::SeqCst);
            let mut kept_time = false;
            if !shared.pool.is_finished(handle.posted)
                && !has_work(shared, occupant, place)
                && !(keeper && perf_hint_pending(shared))
            {
                if shared.counting() {
                    shared.slots[place].counters.add(Counter::BlockingWaits, 1);
                }
                // The keeper of time sleeps until its deadline at most.
                kept_time = park(shared, place, keeper);
            }
            for family in families.iter().flatten() {
                if !shared.sleep.sleepers[family.index()].remove(place, Ordering::SeqCst) {
                    // A poster took its bit and counted it as searching.
                    searching.woken(*family);
                }
            }
            if kept_time {
                // It kept time: what is due runs now, whoever keeps time from here on.
                if let Some((kind, payload)) = shared.sleep.take_due(shared.clock.now()) {
                    run_due(shared, place, arena, kind, payload);
                }
                // The role is handed over (amendment 8 point 6): a worker of service came
                // meanwhile and a deadline is still set, the service keeps it.
                if !keeps_time(shared, occupant) && shared.sleep.deadline().is_some() {
                    wake_one_after_write(shared, Family::Service, 0);
                }
            }
        };
        if let Some(place) = self.place {
            searching.stop(&self.shared, place, Stop::Leaving);
        }
        answer
    }

    /// Wakes up to `count` sleepers of `family` ahead of a frame (§3.9).
    pub fn prewake(&self, family: Family, count: u32) {
        crate::sleep::prewake(&self.shared, family, count);
    }

    /// The timer slack of this thread (frame.md §3.16): under Linux and Android, posed by
    /// `rustix`; `None` gives the thread back the slack of its process.
    ///
    /// # Errors
    ///
    /// `task.unsupported_on_platform` elsewhere, or when the system refuses it.
    pub fn set_timer_slack(&self, ns: Option<NonZeroU64>) -> Result<(), TaskError> {
        set_current_timer_slack(ns)
    }
}

impl Drop for AttachedThread {
    fn drop(&mut self) {
        let shared = &self.shared;
        if let Some(place) = self.place {
            let slot = &shared.slots[place];
            // No poster finds this thread as the main thread any more; a main thread attached
            // since keeps its mark.
            if self.role == AttachedRole::Main {
                let mark = u64::try_from(place).unwrap_or(0) + 1;
                let _replaced = shared
                    .main_participant
                    .compare_exchange(mark, 0, Ordering::AcqRel, Ordering::Acquire)
                    .is_err();
            }
            // The inbox leaves its place in one step, once the posts under way are in it:
            // a later post finds no inbox and is refused, none is lost between the two. The
            // tasks it holds are bound to this thread: they leave with it, finished, so that
            // whoever waits for them is woken.
            for queue in put_cell(&slot.inbox, None).iter().flatten() {
                while let Some(bits) = queue.pop() {
                    if let Some(pooled) = TaskRef::from_bits(bits).pool_slot() {
                        drop(shared.pool.take(pooled));
                        if let Some(waiter) = shared.pool.finish(pooled) {
                            super::unpark_participant(shared, waiter);
                        }
                    }
                }
            }
            // Its own queues go to the global ones, so that the place is free again.
            hand_over_queues(shared, place);
            put_cell(&slot.thread, None);
            slot.state
                .occupant
                .store(Occupant::Free as u8, Ordering::Release);
        }
        shared.threads.release(self.thread_place);
    }
}

/// Whether an attached thread of `occupant` keeps time: a participant, when there is no
/// worker of service.
fn keeps_time(shared: &Shared, occupant: Occupant) -> bool {
    occupant == Occupant::AttachedParticipant && shared.family_size(Family::Service) == 0
}

/// The work of the keeper of time, on an attached participant: the performance hint served,
/// and what is due run. Whether something due ran.
fn keep_time(shared: &Shared, place: usize, arena: &WorkerArena) -> bool {
    serve_perf_hint(shared);
    match shared.sleep.take_due(shared.clock.now()) {
        Some((kind, payload)) => {
            run_due(shared, place, arena, kind, payload);
            true
        }
        None => false,
    }
}

/// The families an attached participant was woken in while it waited, counted as searching
/// by who woke it.
#[derive(Default)]
struct Searching([bool; Family::ALL.len()]);

impl Searching {
    /// Woken in `family`.
    fn woken(&mut self, family: Family) {
        self.0[family.index()] = true;
    }

    /// It stops searching. As a worker, the last searcher of a family that found work wakes
    /// the next (§3.9). One that found none passes the wake it was given only for work left
    /// in its family that it does not take: the shelf of the frame workers goes to a frame
    /// worker asleep, never to another attached thread — two of them never pass a wake
    /// back and forth. One that leaves (its task finished, a wait refused) passes it for any
    /// work left, which it no longer takes.
    fn stop(&mut self, shared: &Shared, place: usize, how: Stop) {
        for family in Family::ALL {
            if !core::mem::take(&mut self.0[family.index()]) || !shared.sleep.end_search(family) {
                continue;
            }
            match how {
                Stop::Found => notify(shared, family, place),
                Stop::Sleeping => {
                    if shelf_waits(shared, family) {
                        wake_worker(shared, family);
                    }
                }
                Stop::Leaving => {
                    if shelf_waits(shared, family) {
                        wake_worker(shared, family);
                    } else if has_work(shared, family_occupant(shared, family), place) {
                        notify(shared, family, place);
                    }
                }
            }
        }
    }
}

/// Why an attached thread stops searching.
#[derive(Clone, Copy)]
enum Stop {
    /// It found work.
    Found,
    /// It found none, and sleeps again.
    Sleeping,
    /// It leaves the wait.
    Leaving,
}

/// Whether the shelf of the frame workers holds work they take now and an attached thread
/// does not: between two runs, with frame workers.
fn shelf_waits(shared: &Shared, family: Family) -> bool {
    family == Family::Frame
        && shared.family_size(Family::Frame) > 0
        && between_runs(shared)
        && shared.globals.len(Shelf::DeferredForFrame) > 0
}

/// Who serves the bands of `family`, for the look at the work left: its workers, or the
/// attached participants when it has none.
fn family_occupant(shared: &Shared, family: Family) -> Occupant {
    match family {
        Family::Frame => Occupant::FrameWorker,
        Family::Service if shared.family_size(Family::Service) > 0 => Occupant::ServiceWorker,
        Family::Service => Occupant::AttachedParticipant,
    }
}

/// The families whose sleepers an attached participant joins while it waits: the frame
/// family always, the service family when it has no worker (the caller serves it).
fn served_families(shared: &Shared, occupant: Occupant) -> [Option<Family>; 2] {
    match occupant {
        Occupant::AttachedParticipant => [
            Some(Family::Frame),
            (shared.family_size(Family::Service) == 0).then_some(Family::Service),
        ],
        _ => [None, None],
    }
}

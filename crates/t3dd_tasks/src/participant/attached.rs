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
use std::task::Waker;

use t3dd_alloc::WorkerArena;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NanoDuration, Nanos};
use t3dd_collections::BoundedQueue;
use t3dd_topology::{ReadBack, ThreadClass, current_thread_class};

use super::perf_hint::{perf_hint_pending, serve_perf_hint};
use super::post::{Placed, Poster, post};
use super::scheduler::{TaskHandle, set_current_timer_slack};
use super::take::{Found, Seeker, has_work};
use super::worker::{Stage, hand_over_queues, run_due, run_found};
use super::{
    Family, LoopSleep, Occupant, ParticipantIndex, PlacedThread, Shared, TaskError, put_cell,
};
use crate::counters::Counter;
use crate::fixed::{PooledTask, TaskKind, TaskPayload, TaskTraits};
use crate::fixed::{TaskOutcome, WaitFor};
use crate::graph::{
    GraphError, GraphSlot, NoInput, PortId, RunInput, RunOutcome, RunRefused, RunTicket,
    VersionBase,
};
use crate::queue::{Band, TaskRef};
use crate::sleep::{StopSearch, park, pass_time_on, spin, stop_searching, wake_one_after_write};
use crate::threads::{CoreOccupancy, PinState, ThreadKind, ThreadRecord, ThreadState};
use crate::wait::Awaited;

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

/// The place of an attached thread that runs tasks, and the number of its attachment: the
/// affinity of a node or of a task of fixed payload bound to it. A thread attached later to the
/// same place has another number: what is bound to the one that left never reaches it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AttachedId {
    /// Its place among the participants.
    pub(crate) place: usize,
    /// The number of its attachment (`Shared::attachments`), never 0: an `Option` of it takes
    /// no more room.
    pub(crate) attachment: NonZeroU64,
}

impl AttachedId {
    /// Its place among the participants.
    pub fn participant(self) -> ParticipantIndex {
        ParticipantIndex(self.place)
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

/// What waiting for a run gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunWait {
    /// The run ended, so.
    Finished(RunOutcome),
    /// Not yet, and the calling thread may not block: the host asks again later.
    NotYet,
}

/// An attached thread. It belongs to the thread that attached: neither `Send` nor `Sync`.
pub struct AttachedThread {
    shared: Arc<Shared>,
    role: AttachedRole,
    /// Its place of participant (`Main`, `Participant`).
    place: Option<usize>,
    /// The number of its attachment to that place (`Shared::attachments`); 0 without a place.
    attachment: u64,
    /// Its place in the list of threads.
    thread_place: usize,
    /// Its listing is given back when it is dropped: all but the thread of the timekeeper, which
    /// listed itself and gives its listing back as it ends.
    owns_listing: bool,
    /// Its arena, lent to each task it runs.
    arena: Option<WorkerArena>,
    /// The stage its arena was last reset at.
    stage: Stage,
    /// How it searches.
    seeker: Option<Seeker>,
    /// The class it posed on itself: compared with `task.conductor_class`, one read; refused,
    /// posed again at a change of the frame, service or waited class (`class_epoch`),
    /// or of its own. A `Participant` without one is the player of a loop: the
    /// class of its thread is not its own to pose; or the timekeeper, which keeps its own and
    /// never comes through `refresh_class`.
    class: Option<super::PosedClass>,
    /// The class posed on the thread as the listing of the player of a loop says it.
    listed_class: Option<ThreadClass>,
    /// Whether a bit of its own queues may be left posed on a queue a thief empties since:
    /// posed when one stays at the end of `run_here`, `wait_for` or `pump`, lowered when none
    /// does, and without reading the queues at a pump that ends at rest or a wait whose last
    /// search found nothing, no task run since; only then does a post or a launch read its
    /// queues and the masks.
    bits_left: bool,
    /// The turns its waits on another thread spin (`task.spins_before_yield`), as it took
    /// them last: read again at the entry of its waits, `pump` and `wait_for`, one atomic
    /// read, and taken when they moved.
    spins: u32,
    /// The name of its taking of the turns, by which the thread gets back those it had.
    spins_name: u64,
    /// The sequence of the policy of the arenas its arena took (`arena_words`): read again
    /// at the entry of its waits, with its turns, one atomic read.
    arena_sequence: u64,
    /// Not `Send`: an attached thread stays on its thread. A marker only, no data.
    _thread_bound: PhantomData<Rc<()>>,
}

/// Attaches the calling thread (`Scheduler::attach_current_thread`).
pub(crate) fn attach(
    shared: &Arc<Shared>,
    role: AttachedRole,
    occupancy: CoreOccupancy,
) -> Result<AttachedThread, TaskError> {
    attach_on(
        shared,
        role,
        occupancy,
        attached_class(shared, role),
        PlacesAsked::Attached,
    )
}

/// Attaches the calling thread, the main thread of the process, in the role `Main` at the class
/// `class`, posed and read back (`TaskOpener::attach_main`): the loop of the system's events of
/// the module `window` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`), whose class is its own setting.
pub(crate) fn attach_main(
    shared: &Arc<Shared>,
    class: ThreadClass,
    occupancy: CoreOccupancy,
) -> Result<AttachedThread, TaskError> {
    attach_on(
        shared,
        AttachedRole::Main,
        occupancy,
        Some(class),
        PlacesAsked::Attached,
    )
}

/// Attaches the calling thread as the player of a loop (`Scheduler::attach_conductor_player`):
/// a `Participant` named `name`, on the place kept for it first, out of the count of
/// `task.attached_participants_max`; that place taken, on a place of the attached threads. No class
/// is posed: the conductor has its own already, and the thread of a host without a track keeps
/// the one it came with.
pub(crate) fn attach_player(
    shared: &Arc<Shared>,
    name: &'static str,
    occupancy: CoreOccupancy,
) -> Result<AttachedThread, TaskError> {
    let role = AttachedRole::Participant(name);
    let mut attached = attach_on(shared, role, occupancy, None, PlacesAsked::PlayerFirst)?;
    attached.list_kept_class();
    Ok(attached)
}

/// The places of participant an attachment looks for, in this order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PlacesAsked {
    /// The places of the attached threads.
    Attached,
    /// The place kept for the conductor's player, then those of the attached threads.
    PlayerFirst,
    /// The place kept for the timekeeper alone.
    Timekeeper,
}

impl PlacesAsked {
    /// The places looked for, in order: a first range, then a second, empty but for the player.
    fn ranges(self, shared: &Shared) -> (core::ops::Range<usize>, core::ops::Range<usize>) {
        match self {
            Self::Attached => (shared.attached_places(), 0..0),
            Self::PlayerFirst => {
                let kept = shared.player_slot();
                (kept..kept + 1, shared.attached_places())
            }
            Self::Timekeeper => {
                let kept = shared.timekeeper_slot();
                (kept..kept + 1, 0..0)
            }
        }
    }

    /// The places a refusal names.
    fn named(self) -> &'static str {
        match self {
            Self::Attached => t3dd_base::joined_text!(
                "the attached threads (`",
                crate::TaskSettings::ATTACHED_PARTICIPANTS_MAX_NAME,
                "`)"
            ),
            Self::PlayerFirst => t3dd_base::joined_text!(
                "the place of the conductor's player and the attached threads (`",
                crate::TaskSettings::ATTACHED_PARTICIPANTS_MAX_NAME,
                "`)"
            ),
            Self::Timekeeper => "the place of the timekeeper",
        }
    }
}

/// `attach`, its class `class` posed (none: read only), its places of participant looked for in
/// `places`.
fn attach_on(
    shared: &Arc<Shared>,
    role: AttachedRole,
    occupancy: CoreOccupancy,
    class: Option<ThreadClass>,
    places: PlacesAsked,
) -> Result<AttachedThread, TaskError> {
    // A task, or a worker, is never attached: refused before anything is taken.
    super::caller::refuse_wait(None)?;
    let name = match role {
        AttachedRole::Conductor => "conductor",
        AttachedRole::Main => "main",
        AttachedRole::Participant(name) => name,
    };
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
        slack_refused: false,
        refusal: None,
        fallback: None,
    })?;
    let class = class.map_or(ClassAtAttach::Read, ClassAtAttach::Pose);
    attach_enlisted(shared, role, enlisted.at, class, places, true)
}

/// What attaching a thread does with its class.
enum ClassAtAttach {
    /// Poses this class and reads it back.
    Pose(ThreadClass),
    /// Reads the class of the thread only, and lists it.
    Read,
    /// Posed already by the thread, read back so and listed (the thread of the timekeeper):
    /// neither read again nor listed again.
    Posed(ReadBack),
}

/// Gives the thread of the timekeeper, already listed at `thread_place` with its class, the
/// place of participant kept for it, out of the count of `task.attached_participants_max`, its
/// arena and its inbox, so that it runs what is due itself (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
/// Its listing stays its own: given back by the thread as it ends, a place refused included.
/// Refused `task.stopping` once the stop is written: its place taken, a barrier, then the stop
/// read — the stop writes the stop, a barrier, then waits for the thread — so a stop never
/// returns while the thread fires.
pub(crate) fn attach_timekeeper(
    shared: &Arc<Shared>,
    thread_place: usize,
    read_back: ReadBack,
) -> Result<AttachedThread, TaskError> {
    super::caller::refuse_wait(None)?;
    let role = AttachedRole::Participant(crate::sleep::TIMEKEEPER_THREAD);
    let attached = attach_enlisted(
        shared,
        role,
        thread_place,
        ClassAtAttach::Posed(read_back),
        PlacesAsked::Timekeeper,
        false,
    )?;
    core::sync::atomic::fence(Ordering::SeqCst);
    if shared.stopping.load(Ordering::Relaxed) {
        return Err(TaskError::Stopping);
    }
    Ok(attached)
}

/// Attaches the calling thread, listed at `thread_place`: its class `class` posed and read back
/// (none: read only), a place of participant among `places`, in their order, when its role runs
/// tasks. `owns_listing`: its listing is given back when it is dropped.
fn attach_enlisted(
    shared: &Arc<Shared>,
    role: AttachedRole,
    thread_place: usize,
    class: ClassAtAttach,
    places: PlacesAsked,
    owns_listing: bool,
) -> Result<AttachedThread, TaskError> {
    // A step it runs may answer a command in an image: nothing is left to make there.
    t3dd_command::prime_this_thread();
    // Its waits on another thread spin the turns of its scheduler.
    let spins = shared
        .tunables
        .spins_before_yield
        .load(core::sync::atomic::Ordering::Relaxed);
    // Taken once the thread is enlisted, the turns it had kept: refused before, it keeps its
    // own; refused after, or detached, it gets them back (`Drop`).
    let spins_name = super::caller::note_attachment(spins, role == AttachedRole::Conductor);
    let (class, read_back) = match class {
        ClassAtAttach::Pose(class) => {
            let (posed, read_back) = super::PosedClass::take(shared, thread_place, class);
            (Some(posed), read_back)
        }
        ClassAtAttach::Read => {
            let read_back = current_thread_class();
            shared
                .threads
                .update(thread_place, |record| record.read_back = read_back);
            (None, read_back)
        }
        ClassAtAttach::Posed(read_back) => (None, read_back),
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
        attachment: 0,
        thread_place,
        owns_listing,
        arena: None,
        stage: Stage::now(shared),
        seeker: None,
        class,
        listed_class: None,
        bits_left: false,
        spins,
        spins_name,
        arena_sequence: 0,
        _thread_bound: PhantomData,
    };
    let Some(occupant) = occupant else {
        return Ok(attached);
    };
    let (first, then) = places.ranges(shared);
    let place = first.chain(then).find(|place| {
        let slot = &shared.slots[*place];
        slot.queues_empty()
            && slot
                .state
                .occupant
                .compare_exchange(
                    Occupant::Free.byte(),
                    occupant.byte(),
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
    });
    let Some(place) = place else {
        // `attached` frees its place in the list of threads when dropped.
        return Err(TaskError::TooManyThreads {
            places: places.named(),
        });
    };
    shared.graphs.place_taken_idle(place);
    let slot = &shared.slots[place];
    let inbox_slots = usize::try_from(shared.creation.locked().inbox_slots)
        .ok()
        .and_then(NonZeroUsize::new)
        .unwrap_or(NonZeroUsize::MIN);
    // Its number before its inbox: a poster that finds the inbox reads the number of the thread
    // the inbox belongs to.
    let attachment = shared.attachments.fetch_add(1, Ordering::AcqRel) + 1;
    slot.attachment.store(attachment, Ordering::Release);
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
    put_cell(&slot.thread, Some(PlacedThread::current()));
    slot.state
        .os_id
        .store(u64::try_from(place).unwrap_or(u64::MAX), Ordering::Release);
    shared.threads.update(thread_place, |record| {
        record.participant = Some(ParticipantIndex(place))
    });
    if role == AttachedRole::Main {
        shared.throttle.take_main_sign(read_back);
        shared
            .main_participant
            .store(u64::try_from(place).unwrap_or(0) + 1, Ordering::Release);
    }
    let _ = t3dd_journal::register_current_thread();
    // Its panics are captured by the switch of this scheduler.
    crate::diagnostics::capture_for_this_thread(Some(&shared.graphs.tunables.capture_backtrace));
    attached.place = Some(place);
    attached.attachment = attachment;
    // A task it runs is told to a wait of another attachment of this thread.
    super::caller::note_attached(attached.spins_name, shared, place);
    // Its arena follows the policy of the scheduler, as a worker's does.
    let (policy, sequence) = shared.arena_words.read_whole();
    attached.arena = Some(WorkerArena::with_policy(
        shared.account,
        shared.arena_initial_bytes,
        policy,
    ));
    attached.arena_sequence = sequence;
    attached.seeker = Some(Seeker::new(place, occupant));
    // Its place taken — its number played left at zero by who freed it —, a barrier, the
    // number published read; then every enlistment of priming up to it played, before the
    // handle is given (§3.11).
    let published = crate::priming::placed::<crate::atomics::Hardware>(shared.priming.published());
    super::caller::unmarked_task(|| crate::priming::play_born(shared, place, published));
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
    /// The loop of the thread of the timekeeper, attached as a participant (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`):
    /// at the class `task.timekeeper_class`, it sleeps until the deadline and,
    /// told of every deadline posed, once it passed,
    /// fires what is due itself — the deadline taken, the task of the timers played on its own
    /// place — then reads the next deadline; without a deadline, it sleeps until told. A body of a
    /// timer stays short: long work it posts to the workers, which play it at their class. At
    /// rest, its cache of the graphs is said clean and the priming asked of it played, as a
    /// worker's at its rest. Behind the frontier of a worker: a panic of a timer taken up, it goes
    /// on; any other ends it, and every keeper of time sleeps until its deadline itself again
    /// (`TimekeeperEnd`, dropped by the thread after this attachment). It leaves at the stop,
    /// which waits for it.
    pub(crate) fn keep_the_time(&mut self, mut class: super::PosedClass) {
        let shared = Arc::clone(&self.shared);
        let Some(place) = self.place else {
            return;
        };
        shared.sleep.set_timekeeper(std::thread::current(), place);
        // Its thread given, a barrier, then the stop read at its first turn: a stop that wrote
        // the stop, a barrier, then looked for the thread to wake either found it or is seen.
        core::sync::atomic::fence(Ordering::SeqCst);
        let mut frontier = super::worker::Frontier::born();
        loop {
            let turned = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
                frontier.let_go();
                self.keep_time_turns(&shared, place, &mut class);
            }));
            let Err(payload) = turned else {
                break;
            };
            if let Err((_, payload)) = frontier.caught(
                &shared,
                place,
                Some(Family::Service),
                Family::Service.name(),
                payload,
            ) {
                std::panic::resume_unwind(payload);
            }
        }
    }

    /// Lists the class the thread of a player has: the one posed on it, or, never posed, the one
    /// the system gave it. Where the system does not read a class back, a class never posed stays
    /// listed `Critical`, as that of any attachment without one.
    fn list_kept_class(&mut self) {
        let read_back = current_thread_class();
        self.listed_class = super::posed_class_here();
        let requested = self.listed_class.or(match read_back {
            ReadBack::Exact(class) | ReadBack::Differs(class) => Some(class),
            ReadBack::NotReadable => None,
        });
        self.shared.threads.update(self.thread_place, |record| {
            record.read_back = read_back;
            if let Some(class) = requested {
                record.requested = class;
            }
        });
    }

    /// A panic of what this thread ran, caught by `frontier` on the thread of a loop
    /// (`LoopPlayer`): told as one of `family`, under `role`. `Ok` when taken up.
    pub(super) fn caught(
        &self,
        frontier: &mut super::worker::Frontier,
        family: Family,
        role: &str,
        payload: Box<dyn core::any::Any + Send>,
    ) -> Result<(), super::worker::NotTakenUp> {
        match self.place {
            Some(place) => frontier.caught(&self.shared, place, Some(family), role, payload),
            // Without a place it runs no task: nothing of the application to take up.
            None => Err((crate::diagnostics::PanicSource::Engine, payload)),
        }
    }

    /// The turns of the timekeeper at participant `place`, until the stop, its class `class`: at
    /// each wake, `task.timekeeper_class` read again (one atomic read, one comparison), and a class
    /// changed posed, read back and listed
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/003-ordonnanceur-architecture.md`
    /// §3.4); a class the system refused is posed again at a change of the frame, service or waited
    /// class (`class_epoch`), as at a change of its own.
    fn keep_time_turns(&mut self, shared: &Shared, place: usize, class: &mut super::PosedClass) {
        let thread_place = self.thread_place;
        let Some(arena) = self.arena.as_mut() else {
            return;
        };
        loop {
            if shared.stopping.load(Ordering::Acquire) {
                return;
            }
            class.refresh(shared, thread_place, shared.tunables.timekeeper_class());
            let now = shared.clock.now();
            match shared.sleep.deadline() {
                Some(at) if at <= now => {
                    #[cfg(test)]
                    {
                        let state = &shared.slots[place].state;
                        super::hold_at_point(&state.hold_after_sleep, &state.held_after_sleep);
                    }
                    if let Some((kind, payload)) = shared.sleep.take_due(now) {
                        // The stop written meanwhile: what is due never fires once the stop
                        // began; it is let go, as a worker that leaves lets it go.
                        if shared.stopping.load(Ordering::Acquire) {
                            return;
                        }
                        // Its own pose of the next deadline wakes nobody: it reads it at its next
                        // turn (`Sleep::set_deadline_from`).
                        super::caller::unmarked_task(|| {
                            run_due(shared, place, arena, kind, payload);
                        });
                        // What the timers wrote in the arena goes, and a
                        // trim asked is served.
                        self.stage.end_arena(arena, &shared.slots[place].state);
                    }
                }
                deadline => {
                    shared
                        .graphs
                        .at_rest(shared, place, &mut self.stage.graphs, false);
                    if super::priming_asked(
                        shared.slots[place].state.departure.load(Ordering::Acquire),
                    ) {
                        super::caller::unmarked_task(|| crate::priming::play_asked(shared, place));
                        continue;
                    }
                    match deadline {
                        Some(at) => std::thread::park_timeout(core::time::Duration::from_nanos(
                            at.saturating_since(now).0,
                        )),
                        None => std::thread::park(),
                    }
                }
            }
        }
    }

    /// Its role.
    pub fn role(&self) -> AttachedRole {
        self.role
    }

    /// The sequence of the policy of the arenas its arena took: what a test reads.
    #[cfg(test)]
    pub(crate) fn arena_sequence(&self) -> u64 {
        self.arena_sequence
    }

    /// Its place of participant, when it runs tasks.
    pub fn id(&self) -> Option<AttachedId> {
        self.place
            .zip(NonZeroU64::new(self.attachment))
            .map(|(place, attachment)| AttachedId { place, attachment })
    }

    /// Takes the turns of spinning of its scheduler again when they moved since it took them
    /// (`task.spins_before_yield`): at the entry of a wait, one
    /// atomic read, never on a post.
    fn refresh_spins(&mut self) {
        let spins = self
            .shared
            .tunables
            .spins_before_yield
            .load(core::sync::atomic::Ordering::Relaxed);
        if spins != self.spins {
            self.spins = spins;
            crate::atomics::take_spins_before_yield(spins);
        }
    }

    /// Takes the policy of the arenas again when its sequence moved since its arena took it:
    /// at the entry of a wait, one atomic read, never on a post;
    /// read without a lock, a write under way leaves it for the next wait.
    fn refresh_arena(&mut self) {
        let words = &self.shared.arena_words;
        if let Some(arena) = self.arena.as_mut()
            && words.sequence() != self.arena_sequence
            && let Some((policy, sequence)) = words.read()
        {
            self.arena_sequence = sequence;
            arena.set_policy(policy);
        }
    }

    /// Plays the priming tasks asked of it (§3.11): at the entry of its waits and pumps, one
    /// read of its own word, never per task.
    fn refresh_priming(&self) {
        if let Some(place) = self.place
            && super::priming_asked(
                self.shared.slots[place]
                    .state
                    .departure
                    .load(Ordering::Acquire),
            )
        {
            super::caller::unmarked_task(|| crate::priming::play_asked(&self.shared, place));
        }
    }

    /// Poses its class again when `task.conductor_class` changed (§9: at once, here at its
    /// next call), and reads it back; a class the system refused, again at a change of the
    /// frame, service or waited class (`class_epoch`), the main thread's included,
    /// whose class no setting changes. Only its own class counts: a change of the classes of the
    /// workers costs it one read, never a call to the system nor the lock of the list, unless its
    /// own was refused.
    fn refresh_class(&mut self) {
        let wanted = attached_class(&self.shared, self.role);
        match (wanted, self.class.as_mut()) {
            (Some(wanted), Some(posed)) => posed.refresh(&self.shared, self.thread_place, wanted),
            // The player of a loop: another attachment of its thread — the conductor's — may have
            // posed a new class. One read local to the thread, the listing written after a change
            // only.
            (Some(_), None) => {
                if super::posed_class_here() != self.listed_class {
                    self.list_kept_class();
                }
            }
            (None, Some(posed)) => posed.retry(&self.shared, self.thread_place),
            (None, None) => {}
        }
    }

    /// Runs the tasks it may take — bound to it for a `Main`; for a `Participant`, the
    /// bands of a frame, and every band when no worker of service exists — until none is
    /// left or `budget` is spent. Without workers of service, the deadline of the keeper of
    /// time is checked here too.
    ///
    /// # Errors
    ///
    /// `task.wait_inside_task` from inside a task this thread runs for another of its
    /// attachments: at once, nothing run — a task never runs other tasks inside it.
    pub fn pump(&mut self, budget: NanoDuration) -> Result<PumpReport, TaskError> {
        self.pump_bands::<false>(budget)
    }

    /// Runs, as `pump` does, the tasks it may take, and for a `Participant` every band of the
    /// service too, whether workers of service exist or not: what a thread does while it waits
    /// on work of the service it posted (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.7, the start that waits cooperatively for
    /// its preparations), so that its wait never hangs on a worker of the
    /// service the system keeps off the cores for its class. Off every image. The shelf of the
    /// indivisible steps is one of those bands, taken only while no run of a frame band is open
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    ///
    /// # Errors
    ///
    /// Those of `pump`.
    pub fn pump_service(&mut self, budget: NanoDuration) -> Result<PumpReport, TaskError> {
        self.pump_bands::<true>(budget)
    }

    /// The body of `pump` and `pump_service`: `SERVING` says whether a `Participant` takes the
    /// bands of the service whatever workers of service exist; a constant, so that `pump` pays
    /// no test for it per task.
    fn pump_bands<const SERVING: bool>(
        &mut self,
        budget: NanoDuration,
    ) -> Result<PumpReport, TaskError> {
        // From inside a task, never: refused at once, as a wait is.
        super::caller::refuse_wait(Some(self.spins_name))?;
        self.refresh_class();
        self.refresh_spins();
        self.refresh_arena();
        self.refresh_priming();
        let shared = &self.shared;
        let (Some(place), Some(arena), Some(seeker)) =
            (self.place, self.arena.as_mut(), self.seeker.as_mut())
        else {
            return Ok(PumpReport { ran: 0, idle: true });
        };
        shared.graphs.reads_graphs(place);
        // A bit of its own queues may be left posed from here on, until its ordinary exit says
        // otherwise: a panic of what it runs leaves it so (§3.24 « 1 bis »).
        self.bits_left = true;
        let started = shared.clock.now();
        let mut ran = 0_u32;
        loop {
            if keeps_time(shared, seeker.occupant) && keep_time(shared, place, arena) {
                ran += 1;
            }
            let found = if SERVING {
                seeker.find_serving_service(shared)
            } else {
                seeker.find(shared)
            };
            let Some(found) = found else {
                // At rest: its cache of the graphs drops the bodies replaced (§3.7), all of them
                // for the main thread (`at_rest`), and its arena is reset.
                let empties = self.role == AttachedRole::Main;
                shared
                    .graphs
                    .at_rest(shared, place, &mut self.stage.graphs, empties);
                self.stage.end_arena(arena, &shared.slots[place].state);
                // `find` found its own queues empty and took their bits out.
                self.bits_left = false;
                return Ok(PumpReport { ran, idle: true });
            };
            run_found(shared, place, arena, &mut self.stage, found);
            ran += 1;
            if shared.clock.now().saturating_since(started) >= budget {
                // It may stop on a task it took back from its own queue: the bit of that
                // queue, empty now, leaves its mask here.
                self.drop_empty_bits();
                self.main_at_rest();
                return Ok(PumpReport { ran, idle: false });
            }
        }
    }

    /// Posts a task of fixed payload: as a launcher for a `Participant` (a task of a frame band
    /// on the global shelf, run here at once when it is full), from outside otherwise.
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
        self.drop_left_bits();
        let poster = self.poster();
        let placed = post(
            &self.shared,
            PooledTask::Fixed { kind, payload },
            band,
            TaskTraits::default(),
            poster,
        )?;
        if let Placed::RunNow(posted) = placed {
            // Run here as any task this thread takes: its arena's stage, its count.
            self.run_here(TaskRef::pooled(posted.slot), band);
        }
        Ok(())
    }

    /// The loop of this thread sleeps by a wait of its own that `waker` ends: whoever wakes this
    /// participant ends that wait too. Said once, before the first `falls_asleep`; nothing without
    /// a place of participant.
    pub fn woken_by(&self, waker: Waker) {
        if let Some(place) = self.participant_place() {
            let slot = &self.shared.slots[place];
            put_cell(&slot.thread, Some(PlacedThread::of_loop(waker)));
        }
    }

    /// Its place, when it runs tasks as a `Participant`.
    fn participant_place(&self) -> Option<usize> {
        self.place
            .filter(|_| matches!(self.role, AttachedRole::Participant(_)))
    }

    /// The loop of this thread is about to sleep, until `until` at most, by a wait of its own
    /// (`woken_by`), nothing left for it to play: a `Participant` sleeps among the sleepers of
    /// each family without a worker, so that a task of that family posted meanwhile, or, without a
    /// worker of service, a deadline of the timers posed nearer, ends the sleep. The sleep to make,
    /// held for as long as it lasts; `None` when work came meanwhile: the loop plays it instead of
    /// sleeping.
    pub fn falls_asleep(&self, until: Option<Nanos>) -> Option<LoopSleep<'_>> {
        match self.participant_place() {
            Some(place) => LoopSleep::among_the_sleepers(&self.shared, place, until),
            None => Some(LoopSleep::alone(until)),
        }
    }

    /// Waits for the task of `handle` (§3.10): a `Participant` runs work while it waits,
    /// spins, then parks until the task, or new work it serves, wakes it; a `Main` runs its
    /// inbox, then parks; the conductor never waits (it answers "not yet"). Where the
    /// calling thread may not block, no wait ever parks: "not yet".
    ///
    /// # Errors
    ///
    /// `task.wait_taken` when another thread already waits for this task: one waiter per
    /// task. `task.wait_inside_task` from inside a task this thread runs for another of its
    /// attachments: at once, never a wait. Once the task finished: `task.task_panicked` when
    /// it panicked; `task.outcome_lost` when a later task of its place panicked before this
    /// reading, so that whether it did is no longer kept.
    pub fn wait_task(&mut self, handle: TaskHandle) -> Result<WaitReport, TaskError> {
        let report = self.wait_for(Awaited::Task(handle.posted))?;
        if report == WaitReport::Done {
            match self.shared.pool.outcome(handle.posted) {
                TaskOutcome::Returned => {}
                TaskOutcome::Panicked => return Err(TaskError::TaskPanicked),
                TaskOutcome::Lost => return Err(TaskError::OutcomeLost),
            }
        }
        Ok(report)
    }

    /// Waits for the run of `ticket` (§3.10), as `wait_task` waits for a task: a `Participant`
    /// runs work of its graph and of the bands it serves while it waits, then parks until the
    /// last node wakes it; the conductor never waits ("not yet": its port tells it). It gives
    /// how the run ended — kept until the next run of its graph ends.
    ///
    /// # Errors
    ///
    /// `task.wait_taken` when another thread already waits for this run;
    /// `task.wait_inside_task` from inside a task, at once.
    pub fn wait(&mut self, ticket: RunTicket) -> Result<RunWait, TaskError> {
        Ok(match self.wait_for(Awaited::Run(ticket))? {
            WaitReport::Done => RunWait::Finished(
                crate::graph::run_done(&self.shared, ticket).unwrap_or(RunOutcome::Done),
            ),
            WaitReport::NotYet => RunWait::NotYet,
        })
    }

    /// How the run of `ticket` ended, once it did: `None` while it runs.
    pub fn is_done(&self, ticket: RunTicket) -> Option<RunOutcome> {
        crate::graph::run_done(&self.shared, ticket)
    }

    /// Starts a run of the graph of `slot` (§3.8): `input` is moved in, without allocation, and
    /// comes back through the port `port` with the report, whatever happens. One task of start
    /// posted; no plan evaluated, nothing run — unless the queues it may use are full and this
    /// thread takes the bands of a frame, then it runs the start here.
    ///
    /// After the move, the input is no longer the caller's: the compiler says so.
    ///
    /// ```compile_fail,E0382
    /// # use t3dd_tasks::{AttachedThread, GraphSlot, PortId, RunInput, VersionBase, Band};
    /// # fn moved(me: &mut AttachedThread, slot: GraphSlot, port: PortId, input: Box<dyn RunInput>) {
    /// let _ = me.run_graph_owned(slot, Band::Frame, VersionBase(0), input, port);
    /// let _ = input.step_mark();
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// `RunRefused`, with the input: `task.graph_busy`, `task.unknown_graph`,
    /// `task.unknown_port`, `task.queue_full` — to post again at the next cycle.
    pub fn run_graph_owned(
        &mut self,
        slot: GraphSlot,
        band: Band,
        version_base: VersionBase,
        input: Box<dyn RunInput>,
        port: PortId,
    ) -> Result<RunTicket, RunRefused> {
        self.launch(slot, band, version_base, Some(input), Some(port))
            .map_err(|(error, input)| RunRefused {
                error,
                input: input.unwrap_or_else(|| Box::new(NoInput)),
            })
    }

    /// Starts a run of the graph of `slot` without input nor port: its end is read by
    /// `is_done` or waited for by `wait`.
    ///
    /// # Errors
    ///
    /// `task.graph_busy`, `task.unknown_graph`, `task.queue_full`.
    pub fn run_graph(
        &mut self,
        slot: GraphSlot,
        band: Band,
        version_base: VersionBase,
    ) -> Result<RunTicket, GraphError> {
        self.launch(slot, band, version_base, None, None)
            .map_err(|(error, _)| error)
    }

    /// Starts a run (§3.8), running its task of start here when the queues it may use refused
    /// it.
    fn launch(
        &mut self,
        slot: GraphSlot,
        band: Band,
        base: VersionBase,
        input: Option<Box<dyn RunInput>>,
        port: Option<PortId>,
    ) -> Result<RunTicket, (GraphError, Option<Box<dyn RunInput>>)> {
        self.refresh_class();
        self.at_rest();
        let what = crate::graph::RunStart {
            slot,
            band,
            base,
            input,
            port,
            poster: self.poster(),
            armed: false,
        };
        let started = crate::graph::start(&self.shared, what)?;
        if let Some(task) = started.run_now {
            self.run_here(task, band);
        }
        Ok(started.ticket)
    }

    /// Arms a run of the graph of `slot` to start at the end of the run of `after` (§3.7, D3),
    /// without waiting: at once when that run ended already. Its base of versions is the one
    /// its slot reached at its last run.
    ///
    /// # Errors
    ///
    /// `task.graph_busy` (this graph runs, or another run is armed after `after`),
    /// `task.unknown_graph`, `task.queue_full`.
    pub fn run_graph_after(
        &mut self,
        slot: GraphSlot,
        band: Band,
        after: RunTicket,
    ) -> Result<RunTicket, GraphError> {
        self.refresh_class();
        self.at_rest();
        let poster = self.poster();
        let started = crate::graph::start_after(&self.shared, slot, band, after, poster)?;
        if let Some(task) = started.run_now {
            self.run_here(task, band);
        }
        Ok(started.ticket)
    }

    /// Between two tasks, when it launches a run: its cache of the
    /// graphs drops the bodies replaced, so that a thread that launches without ever pumping
    /// nor waiting never holds a retirement back. The main thread empties its cache: it sleeps
    /// where no retirement wakes it to clean it.
    pub(super) fn at_rest(&mut self) {
        if let Some(place) = self.place {
            let empties = self.role == AttachedRole::Main;
            self.shared
                .graphs
                .at_rest(&self.shared, place, &mut self.stage.graphs, empties);
        }
        self.drop_left_bits();
    }

    /// Its turn over, the main thread goes back to the loop of the system, whose sleep no wake of a
    /// participant ends: at rest, it holds no graph.
    fn main_at_rest(&mut self) {
        if self.role == AttachedRole::Main {
            self.at_rest();
        }
    }

    /// At a post or a launch: the bits of its own queues emptied leave their masks only when
    /// one may be left posed; otherwise nothing is read.
    fn drop_left_bits(&mut self) {
        if self.bits_left {
            self.drop_empty_bits();
        }
    }

    /// The bits of its own queues emptied leave their masks:
    /// a task it ran here, the queues it may use full, posted its follow-ups in its own queue,
    /// and a thief may empty it later. Whether a bit stays is noted in `bits_left`, so that a
    /// bit left posed lasts at most until its next post or launch, and that a post or a
    /// launch reads nothing when none is.
    fn drop_empty_bits(&mut self) {
        if let Some(place) = self.place {
            self.bits_left = self.shared.clear_frame_bits(place);
        }
    }

    /// Whether a bit of its own queues may be left posed (the tests of the flag).
    #[cfg(test)]
    pub(crate) fn bits_left(&self) -> bool {
        self.bits_left
    }

    /// Who posts from this thread, outside a task it runs: a `Participant` as a launcher —
    /// a task of a frame band on the global shelf, never in its own queue
    /// — any other from outside.
    fn poster(&self) -> Poster {
        match (self.role, self.place) {
            (AttachedRole::Participant(_), Some(place)) => Poster::Launcher(place),
            _ => Poster::Outside,
        }
    }

    /// Runs here a task that the queues it may use refused, this thread serving its band.
    fn run_here(&mut self, task: TaskRef, band: Band) {
        if let (Some(place), Some(arena)) = (self.place, self.arena.as_mut()) {
            let found = Found {
                task,
                band,
                blocking: false,
                preparation: None,
            };
            // A panic of the task leaves a bit possibly posed (§3.24 « 1 bis »).
            self.bits_left = true;
            self.shared.graphs.reads_graphs(place);
            run_found(&self.shared, place, arena, &mut self.stage, found);
            // Its follow-ups may already be taken: the bits of its queues emptied leave their
            // masks.
            self.drop_empty_bits();
        }
    }

    /// The one cooperative wait, for a task of the reserve or for a run of a graph.
    fn wait_for(&mut self, awaited: Awaited) -> Result<WaitReport, TaskError> {
        // From inside a task, never a wait: refused at once.
        super::caller::refuse_wait(Some(self.spins_name))?;
        self.refresh_class();
        self.refresh_spins();
        self.refresh_arena();
        self.refresh_priming();
        let may_block = self.shared.provider.caller_may_block();
        // A bit of its own queues may be left posed from here on, until its ordinary exit
        // says otherwise: a panic of what it runs leaves it so, and the next post reads its
        // queues (§3.24 « 1 bis »). One write per wait.
        if let Some(place) = self.place {
            self.bits_left = true;
            self.shared.graphs.reads_graphs(place);
        }
        // The families it was woken in, counted as searching by who woke it: the count is
        // given back once it found work (and the next is woken), or before it sleeps again,
        // or as it falls.
        let mut searching = Searching {
            shared: &self.shared,
            place: self.place,
            families: [false; Family::ALL.len()],
        };
        // Whether its last search found nothing and no task ran since, whatever the exit: that
        // search found its own queues empty and took their bits out.
        // True after each empty search, false again as soon as a task runs.
        let mut emptied = false;
        // Whether a deadline may have been told to it alone in its last sleep, and it has not slept
        // since: it kept time, or was woken among the sleepers of the service.
        let mut told_time = false;
        let answer = loop {
            let shared = &self.shared;
            if awaited.finished(shared) {
                break Ok(WaitReport::Done);
            }
            let (Some(place), Some(arena), Some(seeker)) =
                (self.place, self.arena.as_mut(), self.seeker.as_mut())
            else {
                break Ok(WaitReport::NotYet);
            };
            // Without workers of service it keeps time while it waits, as at its pump:
            // a task that waits for a timer is never stuck.
            let keeper = keeps_time(shared, seeker.occupant);
            if keeper && keep_time(shared, place, arena) {
                emptied = false;
                continue;
            }
            if let Some(found) = seeker.find(shared) {
                searching.stop(StopSearch::Found);
                if core::mem::take(&mut told_time) {
                    pass_time_on(shared);
                }
                run_found(shared, place, arena, &mut self.stage, found);
                emptied = false;
                continue;
            }
            emptied = true;
            if !may_block {
                break Ok(WaitReport::NotYet);
            }
            let occupant = seeker.occupant;
            let spin_for =
                NanoDuration(shared.tunables.spin_ns[Family::Frame.rank()].load(Ordering::Relaxed));
            let (found, _) = spin(shared, spin_for, || {
                awaited.finished(shared) || has_work(shared, occupant, place)
            });
            if found {
                continue;
            }
            // At rest: its cache of the graphs drops the bodies replaced (§3.7), and its arena
            // is reset: without a frame, what its tasks wrote never piles up.
            shared
                .graphs
                .at_rest(shared, place, &mut self.stage.graphs, false);
            self.stage.end_arena(arena, &shared.slots[place].state);
            match awaited.register(shared, place) {
                WaitFor::Finished => break Ok(WaitReport::Done),
                WaitFor::Taken => break Err(TaskError::WaitTaken),
                WaitFor::Wait => {}
            }
            // Nothing found: it stops searching before it sleeps again.
            searching.stop(StopSearch::Sleeping { attached: true });
            // It sleeps among the families it serves, so that work posted for them wakes it
            // too: never a wait on a task while the work that leads to it sits unseen.
            let families = served_families(shared, occupant);
            for family in families.iter().flatten() {
                shared.sleep.sleepers[family.rank()].insert(place, Ordering::SeqCst);
            }
            core::sync::atomic::fence(Ordering::SeqCst);
            let mut kept_time = false;
            let mut parked = false;
            if !awaited.finished(shared)
                && !has_work(shared, occupant, place)
                && !(keeper && perf_hint_pending(shared))
            {
                if shared.counting() {
                    shared.slots[place].counters.add(Counter::BlockingWaits, 1);
                }
                // The keeper of time sleeps until its deadline at most.
                kept_time = park(shared, place, keeper);
                told_time = kept_time;
                parked = true;
            }
            for family in families.iter().flatten() {
                if !shared.sleep.sleepers[family.rank()].remove(place, Ordering::SeqCst) {
                    // A poster took its bit and counted it as searching.
                    searching.woken(*family);
                    told_time |= *family == Family::Service;
                } else if !parked {
                    // It declined to sleep — work seen, its task ended: it counts again as
                    // searching, so that leaving from here passes the wake on.
                    shared.sleep.begin_search(*family);
                    searching.woken(*family);
                }
            }
            if kept_time {
                // It kept time: what is due runs now, whoever keeps time from here on.
                if let Some((kind, payload)) = shared.sleep.take_due_as_keeper(shared.clock.now()) {
                    super::caller::unmarked_task(|| run_due(shared, place, arena, kind, payload));
                    arena.end_stage(None);
                    emptied = false;
                }
                // The role is handed over: a worker of service came
                // meanwhile and a deadline is still set, the service keeps it.
                if !keeps_time(shared, occupant) && shared.sleep.deadline().is_some() {
                    wake_one_after_write(shared, Family::Service, 0);
                }
            }
        };
        // It leaves its search, and the time told to it.
        drop(searching);
        if told_time {
            pass_time_on(&self.shared);
        }
        if self.place.is_some() {
            if emptied {
                // `find` found its own queues empty and took their bits out.
                self.bits_left = false;
            } else {
                // It may leave on a task it took back from its own queue: the bit of that
                // queue, empty now, leaves its mask here, not at a take that does not come.
                self.drop_empty_bits();
            }
            self.main_at_rest();
        }
        answer
    }

    /// Wakes up to `count` sleepers of `family` ahead of a frame (§3.9).
    pub fn prewake(&self, family: Family, count: u32) {
        crate::sleep::prewake(&self.shared, family, count);
    }

    /// The timer slack of this thread
    /// (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md §3.16):
    /// under Linux and Android, posed by `rustix`; `None` gives the thread back the slack of its
    /// process.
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
        // No longer attached: the thread gets back the turns it had, and another attachment
        // that stays on it keeps its own.
        super::caller::forget_attached(self.spins_name);
        let shared = &self.shared;
        if let Some(place) = self.place {
            // The thread lives on, no longer for this scheduler: its panics are left alone.
            crate::diagnostics::capture_for_this_thread(None);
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
                    let task = TaskRef::from_bits(bits);
                    if let Some(pooled) = task.pool_slot() {
                        drop(shared.pool.take(pooled));
                        if let Some(waiter) = shared.pool.finish(pooled) {
                            super::unpark_participant(shared, waiter);
                        }
                    } else {
                        // A node bound to this thread goes back to its run, which fails and
                        // drains to its port.
                        crate::graph::orphaned(shared, task);
                    }
                }
            }
            shared
                .graphs
                .at_rest(shared, place, &mut self.stage.graphs, true);
            // Its own queues go to the global ones, so that the place is free again.
            hand_over_queues(shared, place);
            put_cell(&slot.thread, None);
            // The next occupant starts from no priming played and its request taken off, both
            // before the place is free: it plays every enlistment at its attach. A request posed
            // after, by an enlister that still saw this thread, costs the next occupant one look.
            slot.state.played.store(0, Ordering::Relaxed);
            let _left =
                super::take_priming_request_in::<crate::atomics::Hardware>(&slot.state.departure);
            // Its listing out of the list before its place reads free, as a worker that leaves:
            // whoever sees the place free finds no record of this thread either.
            if self.owns_listing {
                shared.threads.release(self.thread_place);
            }
            slot.state
                .occupant
                .store(Occupant::Free.byte(), Ordering::Release);
            // The scheduler stopped while this thread was attached: what the stop left for it.
            if super::rest::stop_seen_at_work::<crate::atomics::Hardware>(&shared.stopping) {
                shared.graphs.free_retired_at_stop(shared);
            }
        } else if self.owns_listing {
            shared.threads.release(self.thread_place);
        }
    }
}

/// Whether an attached thread of `occupant` keeps time: a participant, when there is no
/// worker of service.
fn keeps_time(shared: &Shared, occupant: Occupant) -> bool {
    occupant == Occupant::AttachedParticipant && shared.family_size(Family::Service) == 0
}

/// The work of the keeper of time, on an attached participant: the performance hint served,
/// as a task no place marks — a wait the sink asks is refused, as on a worker —, framed only
/// when something waits for the sink; and what is due run — then its arena reset, frame or not.
/// Whether something due ran.
fn keep_time(shared: &Shared, place: usize, arena: &mut WorkerArena) -> bool {
    if perf_hint_pending(shared) {
        super::caller::unmarked_task(|| serve_perf_hint(shared));
    }
    match shared.sleep.take_due_as_keeper(shared.clock.now()) {
        Some((kind, payload)) => {
            super::caller::unmarked_task(|| run_due(shared, place, arena, kind, payload));
            arena.end_stage(None);
            true
        }
        None => false,
    }
}

/// The families an attached participant was woken in while it waited, counted as searching
/// by who woke it. Given back as it falls, by the rule of a participant that leaves its search
/// (`StopSearch::Leaving`): at the end of the wait as on the unwinding of a panic of what the
/// wait ran (§3.24 « 1 bis »).
struct Searching<'a> {
    shared: &'a Shared,
    /// The place of the participant that waits; `None`: it runs no task, nobody counts it.
    place: Option<usize>,
    families: [bool; Family::ALL.len()],
}

impl Searching<'_> {
    /// Woken in `family`.
    fn woken(&mut self, family: Family) {
        self.families[family.rank()] = true;
    }

    /// It stops counting as searching in every family it was counted in, by the one rule
    /// (`stop_searching`).
    fn stop(&mut self, why: StopSearch) {
        let Some(place) = self.place else {
            return;
        };
        for family in Family::ALL {
            if core::mem::take(&mut self.families[family.rank()]) {
                stop_searching(self.shared, family, place, why);
            }
        }
    }
}

impl Drop for Searching<'_> {
    fn drop(&mut self) {
        self.stop(StopSearch::Leaving);
    }
}

/// The families whose sleepers an attached participant joins while it waits: the frame
/// family always, the service family when it has no worker (the caller serves it).
fn served_families(shared: &Shared, occupant: Occupant) -> [Option<Family>; Family::COUNT] {
    match occupant {
        Occupant::AttachedParticipant => [
            Some(Family::Frame),
            (shared.family_size(Family::Service) == 0).then_some(Family::Service),
        ],
        _ => [None, None],
    }
}

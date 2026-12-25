//! The helpers of preparation (amendment 72 point 4): a third sort of threads, named
//! `preparation-N`, neither workers nor dedicated threads. Each holds a place of participant of
//! its own, reserved at start after the places of the two families, so that a step it runs has an
//! arena, a context and its priming tasks played as on any thread that runs tasks; it takes the
//! shelf of preparation alone — never a node, never a step of a frame, never a blocking step,
//! never another background work. They are not counted against `task.max_dedicated_threads`.
//!
//! Two sets, one per rule: the set follows the rule, not the kind of the window. A set is born the
//! first time its rule applies; out of it, its helpers sleep on a wait of the system — a mark,
//! a barrier, a last look, `park` —, and nothing reads nor wakes them while the window is closed.
//! The helper `i` of a set takes a step only while `i < H`. A post on the shelf, the end of a
//! creation and a raise of `H` or of `M` wake one helper asleep; one that takes a step and sees
//! another waiting wakes the next. A class changed makes the set leave as its helpers wake, and a
//! new one is born at the next rule. The stop wakes every helper and waits for each to leave.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering, fence};
use std::sync::Arc;

use t3dd_alloc::WorkerArena;
use t3dd_base::sync::MutexThroughPoison;

use super::{HelperSet, Taker};
use crate::atomics::Hardware;
use crate::participant::{
    Frontier, Occupant, ParticipantIndex, Shared, WorkerThread, put_cell, unpark_participant,
};
use crate::queue::Band;
use crate::threads::{CoreOccupancy, PinState, ThreadKind, ThreadRecord, ThreadState};

/// The state of one set of helpers.
pub(crate) struct HelperSetState {
    /// The number of its birth: a helper born under another leaves.
    generation: AtomicU32,
    /// Each helper asleep, by its index.
    pub(crate) asleep: Box<[AtomicBool]>,
    /// The helpers born and not left.
    alive: AtomicU32,
    /// Each place claimed by a birth or held by a helper, by its index: taken by one exchange.
    claimed: Box<[AtomicBool]>,
    /// Tests only: the helpers born since the start.
    #[cfg(test)]
    births: core::sync::atomic::AtomicU64,
}

impl HelperSetState {
    pub(super) fn new(places: usize) -> Self {
        Self {
            generation: AtomicU32::new(0),
            asleep: (0..places).map(|_| AtomicBool::new(false)).collect(),
            alive: AtomicU32::new(0),
            claimed: (0..places).map(|_| AtomicBool::new(false)).collect(),
            #[cfg(test)]
            births: core::sync::atomic::AtomicU64::new(0),
        }
    }

    /// The helpers born and not left.
    pub(crate) fn alive(&self) -> u32 {
        self.alive.load(Ordering::Acquire)
    }

    /// Tests only: the number of its birth.
    #[cfg(test)]
    pub(super) fn generation(&self) -> u32 {
        self.generation.load(Ordering::Acquire)
    }

    /// Tests only: the helpers born since the start.
    #[cfg(test)]
    pub(super) fn births(&self) -> u64 {
        self.births.load(Ordering::Acquire)
    }

    /// The set is to be born again: its helpers leave as they wake.
    pub(super) fn renew(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }
}

/// What `task.preparation.status` says of a set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SetReading {
    pub(crate) alive: u32,
    pub(crate) allowed: u32,
    pub(crate) busy: u32,
}

/// The reading of `set`.
pub(super) fn set_reading(shared: &Shared, set: HelperSet) -> SetReading {
    let state = &shared.preparation;
    let busy = state
        .places_of(set)
        .filter(|place| {
            shared
                .slots
                .get(*place)
                .is_some_and(|slot| slot.state.running_band(Ordering::Acquire).is_some())
        })
        .count();
    SetReading {
        alive: state.sets[set.rank()].alive.load(Ordering::Acquire),
        allowed: state.allowed(set),
        busy: t3dd_base::noise::saturated_u32(busy),
    }
}

/// Whether the helper `index` of `set` may take a step now: within `H`.
fn allowed_now(shared: &Shared, set: HelperSet, index: usize) -> bool {
    u32::try_from(index).is_ok_and(|index| index < shared.preparation.allowed(set))
}

/// Whether the helper `index` of `set` would take a step now: allowed, a step on the shelf and a
/// place under the bound of memory.
fn has_work(shared: &Shared, set: HelperSet, index: usize) -> bool {
    allowed_now(shared, set, index) && super::helper_holds(shared) && super::admits(shared)
}

/// Wakes one helper asleep of the set whose rule applies, among those allowed: the set of the one
/// woken, none when none was. After a barrier of the caller.
pub(super) fn wake_one(shared: &Shared) -> Option<HelperSet> {
    let state = &shared.preparation;
    let set = state.rule()?;
    let allowed = usize::try_from(state.allowed(set)).unwrap_or(usize::MAX);
    let held = &state.sets[set.rank()];
    for (index, place) in state.places_of(set).enumerate().take(allowed) {
        // A load first: a mark already taken is not written again, its line left shared.
        let asleep = &held.asleep[index];
        if asleep.load(Ordering::Relaxed) && asleep.swap(false, Ordering::SeqCst) {
            #[cfg(test)]
            state.helper_wakes.fetch_add(1, Ordering::AcqRel);
            unpark_participant(shared, place);
            return Some(set);
        }
    }
    None
}

/// Wakes every helper asleep of `set`: a set to be born again, which leaves.
pub(super) fn wake_set(shared: &Shared, set: HelperSet) {
    let state = &shared.preparation;
    let held = &state.sets[set.rank()];
    for (index, place) in state.places_of(set).enumerate() {
        held.asleep[index].store(false, Ordering::SeqCst);
        unpark_participant(shared, place);
    }
}

/// Wakes every helper asleep: the stop.
pub(super) fn wake_all(shared: &Shared) {
    for set in HelperSet::ALL {
        wake_set(shared, set);
    }
}

/// Makes the helpers of `set` up to `size` in its free places: a set is born the first time its
/// rule applies, and grows when its size rises. Each place is claimed by one atomic exchange
/// (`HelperSetState::claimed`): two births at once — an opening and an application — never make
/// two helpers in one place. Off the frame: each birth makes a thread.
pub(super) fn spawn_helpers_of(shared: &Arc<Shared>, set: HelperSet, size: u32) {
    let state = &shared.preparation;
    if shared.stopping.load(Ordering::Acquire) {
        return;
    }
    let held = &state.sets[set.rank()];
    let generation = held.generation.load(Ordering::Acquire);
    let wanted = usize::try_from(size).unwrap_or(usize::MAX);
    #[cfg(test)]
    if wanted > 0 {
        state.born_on.locked().push(std::thread::current().id());
    }
    for (index, place) in state.places_of(set).enumerate().take(wanted) {
        // The claim of the place, by an exchange: a place held by a helper, or claimed by another
        // birth, is passed over.
        if held.claimed[index]
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            continue;
        }
        match spawn_helper(shared, set, index, place, generation) {
            Ok(true) => {}
            Ok(false) => {
                // The stop came during the birth: nothing more is made.
                return;
            }
            Err(error) => {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "a helper of preparation was not made ({}): the steps of preparation go to the workers of service",
                    error.to_string()
                );
                return;
            }
        }
    }
}

/// Fixed (structure): what the name of the thread of a helper begins with, before the letter of
/// its set and its index (`t3dd-prep-l-0`): within the 15 bytes a name of a thread holds under
/// Linux.
const HELPER_THREAD_PREFIX: &str = "t3dd-prep-";

/// What a helper is told when it starts.
struct HelperStart {
    set: HelperSet,
    index: usize,
    place: usize,
    thread_place: usize,
    generation: u32,
    published: u64,
}

/// Makes the helper `index` of `set` in `place`, its place claimed by the caller: `Ok(false)`
/// when the stop came during the birth — the place given back, no thread made.
fn spawn_helper(
    shared: &Arc<Shared>,
    set: HelperSet,
    index: usize,
    place: usize,
    generation: u32,
) -> Result<bool, crate::participant::TaskError> {
    let state = &shared.preparation;
    let held = &state.sets[set.rank()];
    let name = format!("{HELPER_THREAD_PREFIX}{}-{index}", set.letter());
    let stack = state.stack_bytes();
    let enlisted = match shared.threads.enlist(ThreadRecord {
        name: name.clone(),
        kind: ThreadKind::Preparation(set),
        requested: t3dd_topology::ThreadClass::Idle,
        read_back: t3dd_topology::ReadBack::NotReadable,
        state: ThreadState::Ok,
        stack_bytes: Some(stack),
        occupancy: helper_main_occupies(set),
        participant: Some(ParticipantIndex(place)),
        pinned: PinState::NotAsked,
        slack_refused: false,
        refusal: None,
        fallback: None,
    }) {
        Ok(enlisted) => enlisted,
        Err(error) => {
            held.claimed[index].store(false, Ordering::Release);
            return Err(error);
        }
    };
    let slot = &shared.slots[place];
    let published = crate::priming::take_place::<Hardware>(
        &slot.state.played,
        || {
            slot.state
                .departure
                .store(crate::participant::STAYING, Ordering::Release);
            // Nothing made yet in this place, as for a worker.
            slot.state.provisioned.store(0, Ordering::Release);
            shared.graphs.place_taken(place);
            slot.state
                .occupant
                .store(Occupant::PreparationHelper.byte(), Ordering::Release);
        },
        shared.priming.published(),
    );
    slot.state.thread_place.store(
        u64::try_from(enlisted.at).unwrap_or(0) + 1,
        Ordering::Release,
    );
    shared.live_workers.fetch_add(1, Ordering::AcqRel);
    held.alive.fetch_add(1, Ordering::AcqRel);
    // After the barrier of `take_place`: a stop written before it is seen here, and its walk of
    // the places, if it came after, sees this one taken and waits for it — which then never
    // comes, so the birth gives the place back itself.
    if shared.stopping.load(Ordering::SeqCst) {
        undo_birth(shared, set, index, place, enlisted.at);
        return Ok(false);
    }
    let start = HelperStart {
        set,
        index,
        place,
        thread_place: enlisted.at,
        generation,
        published,
    };
    let owned = Arc::clone(shared);
    let spawned = shared
        .provider
        .spawn(&name, stack, Box::new(move || helper_main(&owned, start)));
    if let Err(error) = spawned {
        undo_birth(shared, set, index, place, enlisted.at);
        return Err(error);
    }
    Ok(true)
}

/// Gives back what a birth took, no thread made: the place, its thread, its record, its counts
/// and its claim; the stop that waits is woken.
fn undo_birth(shared: &Shared, set: HelperSet, index: usize, place: usize, thread_place: usize) {
    crate::participant::give_back_place(shared, place, thread_place);
    let held = &shared.preparation.sets[set.rank()];
    held.alive.fetch_sub(1, Ordering::AcqRel);
    held.claimed[index].store(false, Ordering::Release);
    crate::participant::wake_waiter(shared);
}

/// What a helper of `set` declares of the core it holds during the frame (§3.19, amendment 72
/// point 5 (c)): asleep at the screen of loading; in play, it runs during the image, at the
/// lowest, and yields to every worker — never counted among the threads that occupy a core.
const fn helper_main_occupies(set: HelperSet) -> CoreOccupancy {
    match set {
        HelperSet::LoadingScreen => CoreOccupancy::Sleeping,
        HelperSet::InPlay => CoreOccupancy::Yielding,
    }
}

/// The body of a helper: born into a stop or into a set renewed, it leaves before it makes
/// anything; otherwise its turns run behind a frontier, as a worker's (§3.24 « 1 bis »): a panic
/// of the code of the application is taken up and the turns start again; any other gives
/// everything back, then unwinds on, ending the thread.
fn helper_main(shared: &Arc<Shared>, start: HelperStart) {
    let place = start.place;
    let slot = &shared.slots[place];
    // Its hold of life, as a worker's: the stop waits on it until the helper left.
    let mut life = Some(slot.life.locked());
    put_cell(
        &slot.thread,
        Some(crate::participant::PlacedThread::current()),
    );
    // Its thread never waits nor is attached, as a worker's: a step it runs that asks a wait, an
    // attach or a stop from here is refused.
    let _mark = WorkerThread::mark_helper(shared, place);
    // As a worker's: nothing is left to make in an image to answer a command.
    t3dd_command::prime_this_thread();
    #[cfg(test)]
    {
        shared.preparation.sets[start.set.rank()]
            .births
            .fetch_add(1, Ordering::AcqRel);
        while shared.preparation.hold_at_birth.load(Ordering::Acquire) {
            std::thread::yield_now();
        }
    }
    if leaves(shared, &start) {
        // Born into a stop or a set renewed: no ring of the journal, no arena, no priority.
        let mut graphs = shared.graphs.new_cache();
        gives_back(shared, &start, &mut graphs, &mut life);
        born_again(shared, &start);
        return;
    }
    let _ = t3dd_journal::register_current_thread();
    crate::diagnostics::capture_for_this_thread(Some(&shared.graphs.tunables.capture_backtrace));
    crate::participant::name_for_profiler(super::PREPARATION_NAME, place);
    // What it keeps is made first, at the class it was born with: posed after its priority, the
    // arena would be asked of the heap by a thread the system may keep off the cores
    // (amendment 53, as a worker of service does).
    let (policy, _) = shared.arena_words.read_whole();
    let mut arena = WorkerArena::with_policy(shared.account, shared.arena_initial_bytes, policy);
    let mut stage = crate::participant::Stage::now(shared);
    // The first read of its class allocates: made here too, as a worker of service does.
    t3dd_topology::ready_class_read_back();
    let group = super::priority::ready_group(shared, start.set);
    // Said before its priority, the lowest of the system in play, which may keep it off the cores
    // from here on.
    slot.state.provisioned.store(1, Ordering::Release);
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    crate::participant::wait_let_go(
        shared.service_held_before_class.as_deref(),
        &shared.stopping,
    );
    // Its priority, posed by itself, once: it never raises it (amendment 72 point 4 (a)).
    super::priority::pose(shared, start.set, start.thread_place, group);
    crate::priming::play_born(shared, place, start.published);
    let mut frontier = Frontier::born();
    loop {
        let turned = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            frontier.let_go();
            run_turns(shared, &start, &mut arena, &mut stage);
        }));
        let Err(payload) = turned else {
            break;
        };
        if let Err((_, payload)) =
            frontier.caught(shared, place, None, super::PREPARATION_NAME, payload)
        {
            gives_back(shared, &start, &mut stage.graphs, &mut life);
            drop(arena);
            drop(stage);
            std::panic::resume_unwind(payload);
        }
    }
    gives_back(shared, &start, &mut stage.graphs, &mut life);
    drop(arena);
    born_again(shared, &start);
}

/// A helper of a set renewed while its rule still applies asks the new set as it leaves — by its
/// ordinary way or before it made anything —: its place free now, the new set born in it
/// (amendment 76 point 7), by a task of service, never on this thread — on it only without a
/// worker of service (amendment 81 point 1). Not in a stop.
fn born_again(shared: &Arc<Shared>, start: &HelperStart) {
    if !shared.stopping.load(Ordering::Acquire) && leaves(shared, start) {
        super::ask_birth_after_leave(shared);
    }
}

/// What a helper gives back as it leaves: its cache said clean, its count, its place, its record
/// and its claim.
fn gives_back(
    shared: &Shared,
    start: &HelperStart,
    graphs: &mut crate::graph::GraphCache,
    life: &mut crate::participant::Life<'_>,
) {
    shared.graphs.at_rest(shared, start.place, graphs, true);
    let held = &shared.preparation.sets[start.set.rank()];
    held.alive.fetch_sub(1, Ordering::AcqRel);
    crate::participant::leave(shared, start.place, start.thread_place, life);
    held.claimed[start.index].store(false, Ordering::Release);
}

/// The turns of a helper, until it leaves.
fn run_turns(
    shared: &Shared,
    start: &HelperStart,
    arena: &mut WorkerArena,
    stage: &mut crate::participant::Stage,
) {
    let place = start.place;
    let slot = &shared.slots[place];
    let held = &shared.preparation.sets[start.set.rank()];
    let mut woken = false;
    loop {
        if leaves(shared, start) {
            return;
        }
        // Tests only: a panic of the turns themselves, out of any step, for the frontier.
        #[cfg(test)]
        if shared
            .preparation
            .panic_next_turn
            .swap(false, Ordering::AcqRel)
        {
            panic!("a test panics in the turns of a helper of preparation");
        }
        let word = slot.state.departure.load(Ordering::Acquire);
        if crate::participant::priming_asked(word) {
            crate::priming::play_asked(shared, place);
        }
        let still_allowed = || allowed_now(shared, start.set, start.index);
        if still_allowed()
            && let Some(task) = super::take(shared, Taker::Helper, still_allowed)
        {
            woken = false;
            // Another step waits: the next helper is woken, as a chain.
            if has_work(shared, start.set, start.index.saturating_add(1)) {
                fence(Ordering::SeqCst);
                let _ = wake_one(shared);
            }
            crate::participant::run_found(
                shared,
                place,
                arena,
                stage,
                crate::participant::Found {
                    task,
                    band: Band::Deferred,
                    blocking: false,
                    preparation: Some(Taker::Helper),
                },
            );
            continue;
        }
        if woken {
            // Woken for a step it can no longer take — its `H` lowered, the bound full —: the
            // wake passes on, so that the step never waits for nobody (amendment 76 point 6).
            woken = false;
            fence(Ordering::SeqCst);
            if super::holds(shared) {
                super::wake_service_for_shelf(shared);
            }
        }
        // What its steps wrote in the arena goes, and a trim asked is served: a helper may see no
        // stage end.
        stage.end_arena(arena, &slot.state);
        // Its sleep: its mark, a barrier, a last look, then `park` until a wake takes its mark.
        let asleep = &held.asleep[start.index];
        asleep.store(true, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if has_work(shared, start.set, start.index) || leaves(shared, start) {
            asleep.store(false, Ordering::SeqCst);
            continue;
        }
        while asleep.load(Ordering::SeqCst)
            && !leaves(shared, start)
            && !crate::participant::priming_asked(slot.state.departure.load(Ordering::Acquire))
        {
            std::thread::park();
        }
        // Its mark taken by a waker, not by itself: it was woken for a step.
        woken = !asleep.swap(false, Ordering::SeqCst);
        // Tests only: a helper woken that the system keeps off the cores.
        #[cfg(test)]
        t3dd_base::test_support::held_while(&shared.preparation.hold_woken);
    }
}

/// Whether the helper of `start` leaves now: the stop, or its set to be born again.
fn leaves(shared: &Shared, start: &HelperStart) -> bool {
    shared.stopping.load(Ordering::Acquire)
        || shared.preparation.sets[start.set.rank()]
            .generation
            .load(Ordering::Acquire)
            != start.generation
}

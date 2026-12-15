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
use crate::participant::{Occupant, ParticipantIndex, Shared, put_cell, unpark_participant};
use crate::queue::{Band, Shelf};
use crate::threads::{CoreOccupancy, PinState, ThreadKind, ThreadRecord, ThreadState};

/// The state of one set of helpers.
pub(crate) struct HelperSetState {
    /// The number of its birth: a helper born under another leaves.
    generation: AtomicU32,
    /// Each helper asleep, by its index.
    asleep: Box<[AtomicBool]>,
    /// The helpers born and not left.
    alive: AtomicU32,
}

impl HelperSetState {
    pub(super) fn new(places: usize) -> Self {
        Self {
            generation: AtomicU32::new(0),
            asleep: (0..places).map(|_| AtomicBool::new(false)).collect(),
            alive: AtomicU32::new(0),
        }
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
    allowed_now(shared, set, index)
        && !shared.globals.is_empty(Shelf::Preparation)
        && super::admits(shared)
}

/// Wakes one helper asleep of the set whose rule applies, among those allowed: whether one was.
/// After a barrier of the caller.
pub(super) fn wake_one(shared: &Shared) -> bool {
    let state = &shared.preparation;
    let Some(set) = state.rule() else {
        return false;
    };
    let allowed = usize::try_from(state.allowed(set)).unwrap_or(usize::MAX);
    let held = &state.sets[set.rank()];
    for (index, place) in state.places_of(set).enumerate().take(allowed) {
        // A load first: a mark already taken is not written again, its line left shared.
        let asleep = &held.asleep[index];
        if asleep.load(Ordering::Relaxed) && asleep.swap(false, Ordering::SeqCst) {
            unpark_participant(shared, place);
            return true;
        }
    }
    false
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
/// rule applies, and grows when its size rises. Off the frame: each birth makes a thread.
pub(super) fn spawn_helpers_of(shared: &Arc<Shared>, set: HelperSet, size: u32) {
    let state = &shared.preparation;
    if shared.stopping.load(Ordering::Acquire) {
        return;
    }
    let generation = state.sets[set.rank()].generation.load(Ordering::Acquire);
    let wanted = usize::try_from(size).unwrap_or(usize::MAX);
    for (index, place) in state.places_of(set).enumerate().take(wanted) {
        let slot = &shared.slots[place];
        if slot.occupant() != Occupant::Free {
            continue;
        }
        if let Err(error) = spawn_helper(shared, set, index, place, generation) {
            t3dd_journal::journal!(
                warn,
                "task",
                "a helper of preparation was not made ({}): the steps of preparation go to the workers of service",
                error.to_string()
            );
            return;
        }
    }
}

/// Fixed (structure): what the name of the thread of a helper begins with, before its set and its
/// index (`t3dd-preparation-<set>-<index>`).
const HELPER_THREAD_PREFIX: &str = "t3dd-preparation-";

/// What a helper is told when it starts.
struct HelperStart {
    set: HelperSet,
    index: usize,
    place: usize,
    thread_place: usize,
    generation: u32,
    published: u64,
}

/// Makes the helper `index` of `set` in `place`.
fn spawn_helper(
    shared: &Arc<Shared>,
    set: HelperSet,
    index: usize,
    place: usize,
    generation: u32,
) -> Result<(), crate::participant::TaskError> {
    let state = &shared.preparation;
    let name = format!("{HELPER_THREAD_PREFIX}{}-{index}", set.name());
    let stack = state.stack_bytes();
    let enlisted = shared.threads.enlist(ThreadRecord {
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
    })?;
    let slot = &shared.slots[place];
    let published = crate::priming::take_place::<Hardware>(
        &slot.state.played,
        || {
            slot.state
                .departure
                .store(crate::participant::STAYING, Ordering::Release);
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
    state.sets[set.rank()].alive.fetch_add(1, Ordering::AcqRel);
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
        slot.state
            .occupant
            .store(Occupant::Free.byte(), Ordering::Release);
        shared.threads.release(enlisted.at);
        shared.live_workers.fetch_sub(1, Ordering::AcqRel);
        state.sets[set.rank()].alive.fetch_sub(1, Ordering::AcqRel);
        return Err(error);
    }
    Ok(())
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

/// The body of a helper.
fn helper_main(shared: &Arc<Shared>, start: HelperStart) {
    let place = start.place;
    let slot = &shared.slots[place];
    // Its hold of life, as a worker's: the stop waits on it until the helper left.
    let mut life = Some(slot.life.locked());
    put_cell(&slot.thread, Some(std::thread::current()));
    let _ = t3dd_journal::register_current_thread();
    crate::diagnostics::capture_for_this_thread(Some(&shared.graphs.tunables.capture_backtrace));
    // What it keeps is made first, at the class it was born with: posed after its priority, the
    // arena would be asked of the heap by a thread the system may keep off the cores
    // (amendment 53, as a worker of service does).
    let (policy, _) = shared.arena_words.read_whole();
    let mut arena = WorkerArena::with_policy(shared.account, shared.arena_initial_bytes, policy);
    let mut stage = crate::participant::Stage::now(shared);
    // Its priority, posed by itself, once: it never raises it (amendment 72 point 4 (a)).
    super::priority::pose(shared, start.set, start.thread_place);
    crate::priming::play_born(shared, place, start.published);
    let held = &shared.preparation.sets[start.set.rank()];
    loop {
        if leaves(shared, &start) {
            break;
        }
        let word = slot.state.departure.load(Ordering::Acquire);
        if crate::participant::priming_asked(word) {
            crate::priming::play_asked(shared, place);
        }
        if allowed_now(shared, start.set, start.index)
            && let Some(task) = super::take(shared, Taker::Helper)
        {
            // Another step waits: the next helper is woken, as a chain.
            if has_work(shared, start.set, start.index.saturating_add(1)) {
                fence(Ordering::SeqCst);
                let _ = wake_one(shared);
            }
            crate::participant::run_found(
                shared,
                place,
                &mut arena,
                &mut stage,
                crate::participant::Found {
                    task,
                    band: Band::Deferred,
                    blocking: false,
                    preparation: Some(Taker::Helper),
                },
            );
            continue;
        }
        // Its sleep: its mark, a barrier, a last look, then `park` until a wake takes its mark.
        let asleep = &held.asleep[start.index];
        asleep.store(true, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if has_work(shared, start.set, start.index) || leaves(shared, &start) {
            asleep.store(false, Ordering::SeqCst);
            continue;
        }
        while asleep.load(Ordering::SeqCst)
            && !leaves(shared, &start)
            && !crate::participant::priming_asked(slot.state.departure.load(Ordering::Acquire))
        {
            std::thread::park();
        }
        asleep.store(false, Ordering::SeqCst);
    }
    shared
        .graphs
        .at_rest(shared, place, &mut stage.graphs, true);
    drop(arena);
    held.alive.fetch_sub(1, Ordering::AcqRel);
    crate::participant::leave(shared, place, start.thread_place, &mut life);
}

/// Whether the helper of `start` leaves now: the stop, or its set to be born again.
fn leaves(shared: &Shared, start: &HelperStart) -> bool {
    shared.stopping.load(Ordering::Acquire)
        || shared.preparation.sets[start.set.rank()]
            .generation
            .load(Ordering::Acquire)
            != start.generation
}

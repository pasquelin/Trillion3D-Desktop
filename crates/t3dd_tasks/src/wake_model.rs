//! A model of the protocol of search and sleep (§3.9, §3.14, amendment 9), explored by the
//! model checker (`loom`) as the queue of a participant is. It keeps the memory orders of the
//! engine: the count of the searchers and the bits of the sleepers in sequential consistency,
//! the work read with `Acquire` (as `has_work` reads the queues and the state of the runs),
//! the barriers where the engine has them; a wake is an `unpark`, as in the engine, without a
//! lock the engine does not take.
//!
//! The participants of one family — workers and attached participants — take work, spin
//! (counted as searching), sleep in two steps (their bit, a barrier, a last look, `park`),
//! are woken, and stop searching by the one rule of `crate::sleep::stop_searching`, with the
//! one predicate of `crate::participant::sleeper_work`: work any sleeper takes (the bands, and
//! the shelf of the frame family when it has no worker) and work only the workers take (that
//! shelf, between two runs, when it has workers). The scenarios are those of amendment 9
//! point 5; in each, every task posted is taken while one participant stays — a lost wake
//! leaves every thread parked, which the checker reports. They set no deadline.
//!
//! The keeper of time has a scenario of its own (amendment 11 point 4): a worker that parks
//! while a deadline is set keeps time when nobody does; the last searcher that leaves with
//! no work left, a deadline set and no keeper wakes a worker asleep (amendment 10 point 3),
//! as does a keeper that leaves uncounted (amendment 11 point 1); a deadline set wakes the
//! keeper or, with none, a sleeper. At the end, a deadline left has a keeper, or the worker
//! is not asleep.
//!
//! The keeper woken at its deadline runs what is due and poses the next deadline without a
//! wake (amendment 22 point 1): it sleeps again and keeps it, waking nobody; or it takes work
//! and hands the role over, uncounted — unless another worker searches, which keeps it when it
//! sleeps —, or leaves the wake to the chain, counted; or it leaves. Its pose skips the wake of
//! a sleeper only: a keeper in place whose deadline is later is told (amendment 24 point 2).
//! The deadline is a value: at the end, a deadline left has a keeper that sleeps until it at
//! the latest, or was told, or the worker is not asleep.
//!
//! The loop that plays the work of the service while it has no worker sleeps among its sleepers
//! without the role of keeper: it reads the deadline once its bit is posed, and sleeps until it at
//! most. A task posted, a deadline posed nearer, a participant told of a deadline that then works or
//! leaves, each wakes it. Without a worker in either family, it sleeps among the sleepers of both
//! by one sleep: its two bits, one barrier, a look at the work of each.
//!
//! The shelf of the indivisible steps without a worker of service has a scenario of its own
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, its first point): the post of a step and the close of the last run
//! cross, each with its barrier between its write and its look; the attached participant that
//! sleeps is woken by one of them once no run is open. The shelf of preparation under the bound of
//! memory has one too (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): the end of a creation and the sleep of a
//! helper cross, and the step left waiting is taken.

use std::sync::OnceLock;

use loom::sync::Arc;
use loom::sync::atomic::{AtomicBool, AtomicU32, Ordering, fence};
use loom::thread::{self, Thread};

/// What a participant is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Worker,
    Attached,
    /// The player of a loop, attached, asleep by the wait of its loop: it takes what an attached
    /// participant takes, and never keeps time (`participant::LoopSleep`).
    Loop,
}

/// What a sleeper of the family would take (`sleeper_work`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Work {
    Nothing,
    Anyone,
    WorkersOnly,
}

/// Why a participant stops searching (`StopSearch`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Why {
    Found,
    Sleeping,
    Leaving,
}

/// What the participants share.
struct World {
    /// The kind of each participant, by place; the workers first.
    kinds: Vec<Kind>,
    /// The workers of the family.
    workers: u32,
    /// Tasks any sleeper takes (the bands), and tasks on the shelf of the frame family.
    bands: AtomicU32,
    shelf: AtomicU32,
    /// Runs of a frame band open: the shelf waits while one is.
    runs_open: AtomicU32,
    /// The participants searching, and those asleep (one bit each).
    searching: AtomicU32,
    sleepers: AtomicU32,
    /// The tasks taken, and how many are posted in all.
    taken: AtomicU32,
    /// The deadline, `NO_DEADLINE` for none, and the keeper of time: its place plus one, 0
    /// for none.
    deadline: AtomicU32,
    keeper: AtomicU32,
    /// The worker running what was due as the keeper: its place plus one, 0 for none.
    returning: AtomicU32,
    /// The keepers told a deadline changed (one bit each), and the deadline the sleeper of a
    /// targeted scenario keeps time until.
    told: AtomicU32,
    keeps_until: AtomicU32,
    /// Asked to leave, by place.
    leave: Vec<AtomicBool>,
    /// The participants may start, once their threads are known.
    go: AtomicBool,
    /// The threads, to wake them: set once before the participants start.
    threads: OnceLock<Vec<Option<Thread>>>,
    /// The thread that waits for the tasks to be taken.
    main: Thread,
}

impl World {
    fn unpark(&self, place: u32) {
        if let Some(Some(thread)) = self
            .threads
            .get()
            .and_then(|threads| threads.get(place as usize))
        {
            thread.unpark();
        }
    }

    fn between_runs(&self) -> bool {
        self.runs_open.load(Ordering::Acquire) == 0
    }

    /// The one predicate (`sleeper_work`).
    fn sleeper_work(&self) -> Work {
        if self.bands.load(Ordering::Acquire) > 0 {
            return Work::Anyone;
        }
        if self.between_runs() && self.shelf.load(Ordering::Acquire) > 0 {
            return if self.workers > 0 {
                Work::WorkersOnly
            } else {
                Work::Anyone
            };
        }
        Work::Nothing
    }

    /// Whether participant `kind` has work (`has_work`, through the same predicate).
    fn has_work(&self, kind: Kind) -> bool {
        !matches!(
            (kind, self.sleeper_work()),
            (_, Work::Nothing) | (Kind::Attached | Kind::Loop, Work::WorkersOnly)
        )
    }

    /// Takes a task participant `kind` takes: whether it took one.
    fn take(&self, kind: Kind) -> bool {
        let take = |count: &AtomicU32| {
            count
                .fetch_update(Ordering::AcqRel, Ordering::Acquire, |left| {
                    left.checked_sub(1)
                })
                .is_ok()
        };
        if take(&self.bands) {
            return true;
        }
        let shelf_is_mine = kind == Kind::Worker || self.workers == 0;
        shelf_is_mine && self.between_runs() && take(&self.shelf)
    }

    fn begin_search(&self) {
        self.searching.fetch_add(1, Ordering::SeqCst);
    }

    /// One searcher stops; whether it was the last.
    fn end_search(&self) -> bool {
        self.searching
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |count| {
                Some(count.saturating_sub(1))
            })
            .is_ok_and(|before| before == 1)
    }

    /// Takes one sleeper, as `ParticipantMask::take_one`: the word read in sequential
    /// consistency, its lowest bit taken by a compare-and-swap, again while the word moves.
    fn take_one(&self) -> Option<u32> {
        let mut bits = self.sleepers.load(Ordering::SeqCst);
        while bits != 0 {
            let bit = 1 << bits.trailing_zeros();
            match self.sleepers.compare_exchange(
                bits,
                bits & !bit,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => return Some(bits.trailing_zeros()),
                Err(now) => bits = now,
            }
        }
        None
    }

    /// Takes one worker asleep, as `wake_worker` walks the bits: the word read once with
    /// `Acquire` (`ParticipantMask::each_from`), from `start` and wrapping, then each worker
    /// seen there removed in sequential consistency (`ParticipantMask::remove`) until one was
    /// still asleep; the place taken.
    fn take_worker(&self, start: u32) -> Option<u32> {
        let seen = self.sleepers.load(Ordering::Acquire) & self.worker_bits();
        let places = u32::try_from(self.kinds.len()).unwrap_or(0);
        for step in 0..places {
            let place = (start + step) % places;
            let bit = 1 << place;
            if seen & bit != 0 && self.sleepers.fetch_and(!bit, Ordering::SeqCst) & bit != 0 {
                return Some(place);
            }
        }
        None
    }

    fn worker_bits(&self) -> u32 {
        (1 << self.workers) - 1
    }

    /// `wake_one`, with its retry. Within one word, as the engine, the lowest bit is taken
    /// whatever the start.
    fn wake_one(&self) {
        if self.sleepers.load(Ordering::SeqCst) == 0 {
            return;
        }
        loop {
            self.begin_search();
            if let Some(place) = self.take_one() {
                self.unpark(place);
                return;
            }
            if !self.end_search() || self.sleepers.load(Ordering::SeqCst) == 0 {
                return;
            }
        }
    }

    /// `wake_worker`, with its retry and its barrier.
    fn wake_worker(&self, start: u32) {
        // As the engine: any sleeper lets it in (amendment 10 point 6).
        if self.sleepers.load(Ordering::SeqCst) == 0 {
            return;
        }
        loop {
            self.begin_search();
            if let Some(place) = self.take_worker(start) {
                self.unpark(place);
                return;
            }
            if !self.end_search() {
                return;
            }
            fence(Ordering::SeqCst);
            // As the engine walks the bits of the sleepers: with `Acquire`.
            if self.sleepers.load(Ordering::Acquire) & self.worker_bits() != 0 {
                continue;
            }
            // No worker asleep: work any sleeper takes, posted meanwhile while its wake was
            // left to this count, goes to one (amendment 10 point 1).
            if self.sleeper_work() == Work::Anyone && self.searching.load(Ordering::SeqCst) == 0 {
                self.wake_one();
            }
            return;
        }
    }

    /// `wake_all`: the barrier, the word read once with `Acquire`, then each sleeper seen there
    /// counted as searching and its bit taken; a bit another took first, the count given back by the
    /// rule of a participant that leaves.
    fn wake_all(&self) {
        fence(Ordering::SeqCst);
        let seen = self.sleepers.load(Ordering::Acquire);
        for (place, kind) in (0..).zip(&self.kinds) {
            let bit = 1 << place;
            if seen & bit == 0 {
                continue;
            }
            self.begin_search();
            if self.sleepers.fetch_and(!bit, Ordering::SeqCst) & bit != 0 {
                self.unpark(place);
            } else {
                self.stop_searching(place, *kind, Why::Leaving);
            }
        }
    }

    /// `notify`: the barrier, then a wake when nobody searches.
    fn notify(&self) {
        fence(Ordering::SeqCst);
        if self.searching.load(Ordering::SeqCst) == 0 {
            self.wake_one();
        }
    }

    /// A post in the bands.
    fn post_band(&self) {
        self.bands.fetch_add(1, Ordering::AcqRel);
        self.notify();
    }

    /// A post on the shelf: the frame told only between two runs (`notify_shelf`).
    fn post_shelf(&self) {
        self.shelf.fetch_add(1, Ordering::AcqRel);
        // Between the write and the look at the runs (amendment 10 point 5).
        fence(Ordering::SeqCst);
        if self.between_runs() {
            self.notify();
        }
    }

    /// The last run closed: the frame told when the shelf waits (`close_frame_run`).
    fn close_run(&self) {
        self.runs_open.store(0, Ordering::Release);
        // Between the write and the look at the shelf (amendment 10 point 5).
        fence(Ordering::SeqCst);
        if self.shelf.load(Ordering::Acquire) > 0 {
            self.notify();
        }
    }

    /// `become_keeper`: a worker about to park becomes the keeper of time when a deadline is
    /// set and nobody keeps it; the deadline it keeps time until.
    fn become_keeper(&self, me: u32, kind: Kind) -> Option<u32> {
        if kind != Kind::Worker {
            return None;
        }
        if self.deadline.load(Ordering::Acquire) == NO_DEADLINE
            || self
                .keeper
                .compare_exchange(0, me + 1, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
        {
            return None;
        }
        // The role taken, a barrier, the deadline read again: facing a poser — its deadline
        // written, a barrier, the look at the keeper — one of the two sees the other.
        fence(Ordering::SeqCst);
        Some(self.deadline.load(Ordering::Acquire))
    }

    /// The keeper `keeper` (its place plus one) is told a deadline changed.
    fn tell(&self, keeper: u32) {
        self.told.fetch_or(1 << (keeper - 1), Ordering::SeqCst);
        self.unpark(keeper - 1);
    }

    /// `leave_keeper`: the role given back, once woken.
    fn leave_keeper(&self, me: u32) {
        let _ = self
            .keeper
            .compare_exchange(me + 1, 0, Ordering::AcqRel, Ordering::Acquire);
    }

    /// `park`: the keeper of time parks until woken (the deadline is far: never timed out),
    /// then gives the role back.
    fn park(&self, me: u32, kind: Kind) {
        let keeps = self.become_keeper(me, kind).is_some();
        thread::park();
        if keeps {
            self.leave_keeper(me);
        }
    }

    /// `Sleep::set_deadline`: the deadline written, a barrier, then the keeper told, or with
    /// none a sleeper woken.
    fn set_deadline(&self) {
        self.set_deadline_at(FAR);
    }

    /// `set_deadline` at `at`: the table poses the smallest of its timers.
    fn set_deadline_at(&self, at: u32) {
        self.deadline.fetch_min(at, Ordering::AcqRel);
        fence(Ordering::SeqCst);
        match self.keeper.load(Ordering::Acquire) {
            0 => {
                self.wake_one();
            }
            keeper => self.tell(keeper),
        }
    }

    /// `Sleep::set_deadline(None)`: the deadline cleared, a barrier, then the keeper alone told
    /// (amendment 24 point 3): nobody else has anything to keep.
    fn clear_deadline(&self) {
        self.deadline.store(NO_DEADLINE, Ordering::Release);
        fence(Ordering::SeqCst);
        let keeper = self.keeper.load(Ordering::Acquire);
        if keeper != 0 {
            self.tell(keeper);
        }
    }

    /// `Sleep::set_deadline_from`: posed by the worker running what was due as the keeper, no
    /// sleeper is woken; a keeper in place, another, is told when the deadline comes before the
    /// one there. Posed by another, as `set_deadline`.
    fn set_deadline_from(&self, me: u32, at: u32) {
        if self.returning.load(Ordering::Relaxed) != me + 1 {
            self.set_deadline_at(at);
            return;
        }
        let before = self.deadline.fetch_min(at, Ordering::AcqRel);
        if at >= before {
            return;
        }
        fence(Ordering::SeqCst);
        let keeper = self.keeper.load(Ordering::Acquire);
        if keeper != 0 && keeper != me + 1 {
            self.tell(keeper);
        }
    }

    /// What was due run by the keeper `me` woken at its deadline: the next deadline posed, at
    /// `at`.
    fn run_due_at(&self, me: u32, at: u32) {
        self.returning.store(me + 1, Ordering::Relaxed);
        self.set_deadline_from(me, at);
        self.returning.store(0, Ordering::Relaxed);
    }

    /// `hand_over_time`: a keeper that gave the role back takes work; the barrier, then a
    /// deadline left that nobody keeps, and that no other searcher will see, goes to a worker
    /// asleep. `counted`: it counts among the searchers itself.
    fn hand_over_time(&self, me: u32, counted: bool) {
        fence(Ordering::SeqCst);
        if self.deadline.load(Ordering::Acquire) != NO_DEADLINE
            && self.keeper.load(Ordering::Acquire) == 0
            && self.searching.load(Ordering::SeqCst) <= u32::from(counted)
        {
            // The last worker, its departure on its way: any sleeper.
            if self.workers == 0 {
                self.wake_one();
            } else {
                self.wake_worker(me);
            }
        }
    }

    /// `pass_time_on`, the service without a worker: a participant that kept time gave the role
    /// back, or was woken for a deadline, and works or leaves; a deadline left that nobody keeps
    /// goes to any sleeper.
    fn pass_time_on(&self) {
        fence(Ordering::SeqCst);
        if self.deadline.load(Ordering::Acquire) != NO_DEADLINE
            && self.keeper.load(Ordering::Acquire) == 0
        {
            self.wake_one();
        }
    }

    /// `keeper_leaves`: a keeper that leaves gave the role back; a deadline left, nobody
    /// keeping it and nobody searching, a worker asleep keeps it.
    fn keeper_leaves(&self, me: u32) {
        fence(Ordering::SeqCst);
        if self.deadline.load(Ordering::Acquire) != NO_DEADLINE
            && self.keeper.load(Ordering::Acquire) == 0
            && self.searching.load(Ordering::SeqCst) == 0
        {
            self.wake_worker(me);
        }
    }

    /// The one rule (`stop_searching`).
    fn stop_searching(&self, me: u32, kind: Kind, why: Why) {
        if !self.end_search() {
            return;
        }
        match (why, kind) {
            (Why::Found, _) => {
                self.notify();
                return;
            }
            // A worker going to sleep: nothing to pass on, no barrier, as the engine.
            (Why::Sleeping, Kind::Worker) => return,
            (Why::Sleeping, Kind::Attached | Kind::Loop) | (Why::Leaving, _) => {}
        }
        fence(Ordering::SeqCst);
        // The predicate read once, every arm decides on it.
        match (why, self.sleeper_work()) {
            (Why::Sleeping | Why::Leaving, Work::WorkersOnly) => self.wake_worker(me),
            (Why::Leaving, Work::Anyone) if self.searching.load(Ordering::SeqCst) == 0 => {
                self.wake_one();
            }
            // Leaving — or an attached participant sleeping — with no work left, a deadline
            // set and nobody keeping it: a worker asleep keeps it.
            (Why::Leaving | Why::Sleeping, Work::Nothing)
                if self.deadline.load(Ordering::Acquire) != NO_DEADLINE
                    && self.keeper.load(Ordering::Acquire) == 0
                    && self.searching.load(Ordering::SeqCst) == 0 =>
            {
                self.wake_worker(me);
            }
            _ => {}
        }
    }
}

/// The loop of participant `me`.
fn participant(world: &World, me: u32) {
    while !world.go.load(Ordering::Acquire) {
        thread::park();
    }
    let kind = world.kinds[me as usize];
    let bit = 1 << me;
    let mut searching = false;
    let mut spun = false;
    loop {
        if world.leave[me as usize].load(Ordering::SeqCst) {
            break;
        }
        if world.take(kind) {
            if searching {
                searching = false;
                world.stop_searching(me, kind, Why::Found);
            }
            world.taken.fetch_add(1, Ordering::SeqCst);
            world.main.unpark();
            continue;
        }
        if !searching && !spun {
            // It spins before it sleeps: counted as searching, posts leave their wake to it.
            spun = true;
            world.begin_search();
            searching = true;
            continue;
        }
        spun = false;
        if searching {
            searching = false;
            world.stop_searching(me, kind, Why::Sleeping);
        }
        world.sleepers.fetch_or(bit, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        let declines = world.has_work(kind) || world.leave[me as usize].load(Ordering::SeqCst);
        if !declines {
            world.park(me, kind);
        }
        let woken = world.sleepers.fetch_and(!bit, Ordering::SeqCst) & bit == 0;
        if woken {
            searching = true;
        } else if declines {
            world.begin_search();
            searching = true;
        }
    }
    if searching {
        world.stop_searching(me, kind, Why::Leaving);
    }
}

/// A scenario: the participants, the runs open at first, and what happens.
struct Scenario {
    kinds: Vec<Kind>,
    runs_open: u32,
    /// The tasks posted in all.
    tasks: u32,
}

/// Runs `scenario`: `act` plays the posts and the departures on the main thread and on
/// threads of its own; then the main thread waits for every task to be taken.
fn run(scenario: &Scenario, act: impl FnOnce(&Arc<World>) -> Vec<thread::JoinHandle<()>>) {
    let places = scenario.kinds.len();
    let world = new_world(scenario.kinds.clone(), 0, scenario.runs_open);
    let participants: Vec<_> = (0..places)
        .map(|me| {
            let world = Arc::clone(&world);
            let me = u32::try_from(me).unwrap_or(0);
            thread::spawn(move || participant(&world, me))
        })
        .collect();
    let threads: Vec<Option<Thread>> = participants
        .iter()
        .map(|handle| Some(handle.thread().clone()))
        .collect();
    assert!(world.threads.set(threads).is_ok());
    world.go.store(true, Ordering::Release);
    for place in 0..places {
        world.unpark(u32::try_from(place).unwrap_or(0));
    }
    let actors = act(&world);
    // Every task is taken by one that stays — or every thread is parked, which the checker
    // reports.
    while world.taken.load(Ordering::SeqCst) < scenario.tasks {
        thread::park();
    }
    for actor in actors {
        assert!(actor.join().is_ok());
    }
    for place in 0..places {
        world.leave[place].store(true, Ordering::SeqCst);
        world.unpark(u32::try_from(place).unwrap_or(0));
    }
    for handle in participants {
        assert!(handle.join().is_ok());
    }
}

/// A poster of its own, posting `count` tasks in the bands.
fn poster(world: &Arc<World>, count: u32) -> thread::JoinHandle<()> {
    let world = Arc::clone(world);
    thread::spawn(move || {
        for _ in 0..count {
            world.post_band();
        }
    })
}

/// Asks participant `place` to leave.
fn depart(world: &World, place: u32) {
    world.leave[place as usize].store(true, Ordering::SeqCst);
    world.unpark(place);
}

/// How deep the checker explores, by scenario: the switches where a thread could have gone
/// on. One task: the bound shared by the checkers of the protocols of the crate
/// (`atomics::PROTOCOL_BOUND`: two by default, `LOOM_MAX_PREEMPTIONS` up to three). Two tasks:
/// one, whatever is asked — two already take a quarter of an hour in an optimized build.
const ONE_TASK_BOUND: (usize, usize) = crate::atomics::PROTOCOL_BOUND;
const TWO_TASKS_BOUND: (usize, usize) = (1, 1);

/// (a) A poster of its own in a race with a departure: the attached participant leaves as
/// a task is posted; the worker takes it.
#[test]
fn wake_protocol_a_poster_races_a_departure() {
    crate::atomics::bounded_checker(ONE_TASK_BOUND).check(|| {
        let scenario = Scenario {
            kinds: vec![Kind::Worker, Kind::Attached],
            runs_open: 0,
            tasks: 1,
        };
        run(&scenario, |world| {
            let actor = poster(world, 1);
            depart(world, 1);
            vec![actor]
        });
    });
}

/// (b) The shelf only the worker takes, posted during a run; the run closes. The attached
/// participant woken for it does not take it: going to sleep, it wakes the worker.
#[test]
fn wake_protocol_the_shelf_goes_to_the_worker() {
    crate::atomics::bounded_checker(ONE_TASK_BOUND).check(|| {
        let scenario = Scenario {
            kinds: vec![Kind::Worker, Kind::Attached],
            runs_open: 1,
            tasks: 1,
        };
        run(&scenario, |world| {
            world.post_shelf();
            world.close_run();
            Vec::new()
        });
    });
}

/// (c) Two tasks in a row: the chain of wakes brings a second participant.
#[test]
fn wake_protocol_two_tasks_chain() {
    crate::atomics::bounded_checker(TWO_TASKS_BOUND).check(|| {
        let scenario = Scenario {
            kinds: vec![Kind::Worker, Kind::Attached],
            runs_open: 0,
            tasks: 2,
        };
        run(&scenario, |world| vec![poster(world, 2)]);
    });
}

/// (d) Two posters at once: the retry of `wake_one` when a sleeper falls asleep while the
/// count is held.
#[test]
fn wake_protocol_two_posters() {
    crate::atomics::bounded_checker(TWO_TASKS_BOUND).check(|| {
        let scenario = Scenario {
            kinds: vec![Kind::Worker, Kind::Attached],
            runs_open: 0,
            tasks: 2,
        };
        run(&scenario, |world| vec![poster(world, 1), poster(world, 1)]);
    });
}

/// (e) No worker, two attached participants, the shelf: they take it; one leaves as it is
/// posted, the other takes it.
#[test]
fn wake_protocol_the_shelf_without_workers() {
    crate::atomics::bounded_checker(ONE_TASK_BOUND).check(|| {
        let scenario = Scenario {
            kinds: vec![Kind::Attached, Kind::Attached],
            runs_open: 0,
            tasks: 1,
        };
        run(&scenario, |world| {
            let shelf = {
                let world = Arc::clone(world);
                thread::spawn(move || world.post_shelf())
            };
            depart(world, 0);
            vec![shelf]
        });
    });
}

/// A world of places of `kinds`, `asleep` already asleep (bits set without threads, in a
/// targeted scenario: participants that never wake), the runs open at first.
fn new_world(kinds: Vec<Kind>, asleep: u32, runs_open: u32) -> Arc<World> {
    let places = kinds.len();
    Arc::new(World {
        workers: u32::try_from(kinds.iter().filter(|kind| **kind == Kind::Worker).count())
            .unwrap_or(0),
        kinds,
        bands: AtomicU32::new(0),
        shelf: AtomicU32::new(0),
        runs_open: AtomicU32::new(runs_open),
        searching: AtomicU32::new(0),
        sleepers: AtomicU32::new(asleep),
        taken: AtomicU32::new(0),
        deadline: AtomicU32::new(NO_DEADLINE),
        keeper: AtomicU32::new(0),
        returning: AtomicU32::new(0),
        told: AtomicU32::new(0),
        keeps_until: AtomicU32::new(NO_DEADLINE),
        leave: (0..places).map(|_| AtomicBool::new(false)).collect(),
        go: AtomicBool::new(false),
        threads: OnceLock::new(),
        main: thread::current(),
    })
}

/// Where the sleeper of a targeted scenario stands.
const LOOKING: u32 = 0;
const PARKED: u32 = 1;
const AWAKE: u32 = 2;

/// One sleep of participant `me`, after `before` played on its own thread, as `sleep()`: its
/// bit, the barrier, its last look, then `park` when it sees nothing to take — the keeper of
/// time if a deadline is set and nobody keeps it. It says where it stands; it ends only when
/// the main thread lets it, so that nobody wakes an ended thread.
fn sleep_once(
    world: &World,
    me: u32,
    stands: &AtomicU32,
    release: &AtomicBool,
    before: impl FnOnce(&World),
) {
    before(world);
    let bit = 1 << me;
    let kind = world.kinds[me as usize];
    world.sleepers.fetch_or(bit, Ordering::SeqCst);
    fence(Ordering::SeqCst);
    if world.has_work(kind) {
        stands.store(AWAKE, Ordering::SeqCst);
    } else {
        let keeps = world.become_keeper(me, kind);
        let until = match kind {
            // The deadline read after its bit and its barrier, without the role.
            Kind::Loop => Some(world.deadline.load(Ordering::Acquire)),
            _ => keeps,
        };
        if let Some(until) = until {
            world.keeps_until.store(until, Ordering::SeqCst);
        }
        stands.store(PARKED, Ordering::SeqCst);
        thread::park();
        stands.store(AWAKE, Ordering::SeqCst);
        if keeps.is_some() {
            world.leave_keeper(me);
        }
    }
    let woken = world.sleepers.fetch_and(!bit, Ordering::SeqCst) & bit == 0;
    if woken && kind == Kind::Loop {
        // Its bit taken, it was counted: the count given back as it wakes.
        world.stop_searching(me, kind, Why::Leaving);
    }
    while !release.load(Ordering::SeqCst) {
        thread::park();
    }
}

/// What another thread of a targeted scenario plays.
type Actor = Box<dyn FnOnce(&World) + Send>;

/// Runs a targeted scenario: the sleeper of place `sleeper` on its own thread, `others` on
/// theirs, then `main` on the main thread. Once all have played, a wake is lost when the
/// sleeper is parked, not woken, and work it takes waits while nobody searches who would find it — or a deadline is left that nobody keeps. Then
/// the sleeper is let go. Whether it stayed asleep: parked, its bit still set.
fn targeted(
    world: &Arc<World>,
    sleeper: u32,
    others: Vec<Actor>,
    main: impl FnOnce(&World),
) -> bool {
    targeted_after(world, sleeper, Box::new(|_| {}), others, main)
}

/// `targeted`, the sleeper playing `before` on its own thread before it sleeps.
fn targeted_after(
    world: &Arc<World>,
    sleeper: u32,
    before: Actor,
    others: Vec<Actor>,
    main: impl FnOnce(&World),
) -> bool {
    let stands = Arc::new(AtomicU32::new(LOOKING));
    let release = Arc::new(AtomicBool::new(false));
    let asleep = {
        let (world, stands, release) =
            (Arc::clone(world), Arc::clone(&stands), Arc::clone(&release));
        thread::spawn(move || sleep_once(&world, sleeper, &stands, &release, before))
    };
    // The sleeper's thread known before anyone may wake it.
    let places = world.kinds.len();
    let mut threads: Vec<Option<Thread>> = (0..places).map(|_| None).collect();
    if let Some(place) = threads.get_mut(sleeper as usize) {
        *place = Some(asleep.thread().clone());
    }
    assert!(world.threads.set(threads).is_ok());
    let others: Vec<_> = others
        .into_iter()
        .map(|other| {
            let world = Arc::clone(world);
            thread::spawn(move || other(&world))
        })
        .collect();
    main(world);
    for other in others {
        assert!(other.join().is_ok());
    }
    while stands.load(Ordering::SeqCst) == LOOKING {
        thread::yield_now();
    }
    let bit = 1 << sleeper;
    // Whoever takes its bit counts it as searching first, and it says it is awake before it gives the
    // count back: nobody searching, then parked still, nobody wakes it — its bit never posed as well.
    let lost = world.has_work(world.kinds[sleeper as usize])
        && world.searching.load(Ordering::SeqCst) == 0
        && stands.load(Ordering::SeqCst) == PARKED;
    assert!(
        !lost,
        "a wake lost: the sleeper is parked before work it takes"
    );
    // The keeper read first: a keeper woken says it is awake before it gives the role back,
    // so a role seen given back is never taken for a keeper still parked.
    let time_lost = world.keeper.load(Ordering::SeqCst) == 0
        && stands.load(Ordering::SeqCst) == PARKED
        && world.sleepers.load(Ordering::SeqCst) & bit != 0
        && world.deadline.load(Ordering::SeqCst) != NO_DEADLINE
        // A loop sleeps until the deadline it read, without the role.
        && (world.kinds[sleeper as usize] != Kind::Loop
            || world.deadline.load(Ordering::SeqCst) < world.keeps_until.load(Ordering::SeqCst));
    assert!(
        !time_lost,
        "a deadline lost: the worker is parked and nobody keeps time"
    );
    // The keeper parked until a later deadline than the one set, and never told: late.
    let late = world.keeper.load(Ordering::SeqCst) == sleeper + 1
        && stands.load(Ordering::SeqCst) == PARKED
        && world.sleepers.load(Ordering::SeqCst) & bit != 0
        && world.deadline.load(Ordering::SeqCst) < world.keeps_until.load(Ordering::SeqCst)
        && world.told.load(Ordering::SeqCst) & bit == 0;
    assert!(
        !late,
        "a nearer deadline not told to its keeper: it sleeps past it"
    );
    let stayed_asleep =
        stands.load(Ordering::SeqCst) == PARKED && world.sleepers.load(Ordering::SeqCst) & bit != 0;
    release.store(true, Ordering::SeqCst);
    asleep.thread().unpark();
    assert!(asleep.join().is_ok());
    stayed_asleep
}

/// The depth of the targeted scenarios.
const TARGETED_BOUND: (usize, usize) = (3, 3);

/// A loop asleep without a worker of service (`LoopSleep`): a task posted, or a deadline posed, as
/// it falls asleep is seen by its last look or wakes it. Faults posed: the bit of the loop not
/// posed, or its barrier gone → the loop parked before the task, or past the deadline.
#[test]
fn wake_protocol_targeted_a_loop_misses_no_post_nor_deadline() {
    for deadline in [false, true] {
        crate::atomics::bounded_checker(TARGETED_BOUND).check(move || {
            let world = new_world(vec![Kind::Loop], 0, 0);
            targeted(&world, 0, Vec::new(), |world| {
                if deadline {
                    world.set_deadline_at(NEAR);
                } else {
                    world.post_band();
                }
            });
        });
    }
}

/// A loop asleep without a worker in either family (`LoopSleep`), a world each, the sleepers of one
/// never those of the other: a task of the frame and one of the service posted as it falls asleep,
/// each by its thread. Its last look sees a task or a post wakes it, never parked before one;
/// awake, its counts of searcher are given back in both worlds. `among_the_frame` off reconstructs
/// a loop among the sleepers of the service alone.
fn loop_of_two_families_scenario(among_the_frame: bool) {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(move || {
        let families = [
            new_world(vec![Kind::Loop], 0, 0),
            new_world(vec![Kind::Loop], 0, 0),
        ];
        let stands = Arc::new(AtomicU32::new(LOOKING));
        let release = Arc::new(AtomicBool::new(false));
        let asleep = {
            let (families, stands, release) =
                (families.clone(), Arc::clone(&stands), Arc::clone(&release));
            thread::spawn(move || {
                let served = &families[usize::from(!among_the_frame)..];
                for world in served {
                    world.sleepers.fetch_or(1, Ordering::SeqCst);
                }
                fence(Ordering::SeqCst);
                if !served.iter().any(|world| world.has_work(Kind::Loop)) {
                    stands.store(PARKED, Ordering::SeqCst);
                    thread::park();
                }
                stands.store(AWAKE, Ordering::SeqCst);
                for world in served {
                    if world.sleepers.fetch_and(!1, Ordering::SeqCst) & 1 == 0 {
                        world.stop_searching(0, Kind::Loop, Why::Leaving);
                    }
                }
                while !release.load(Ordering::SeqCst) {
                    thread::park();
                }
            })
        };
        for world in &families {
            assert!(
                world
                    .threads
                    .set(vec![Some(asleep.thread().clone())])
                    .is_ok()
            );
        }
        let [frame, service] = &families;
        let poster = {
            let frame = Arc::clone(frame);
            thread::spawn(move || frame.post_band())
        };
        service.post_band();
        assert!(poster.join().is_ok());
        while stands.load(Ordering::SeqCst) == LOOKING {
            thread::yield_now();
        }
        // Parked still, a count posed in a family says its wake is on its way.
        let lost = stands.load(Ordering::SeqCst) == PARKED
            && families
                .iter()
                .any(|world| world.searching.load(Ordering::SeqCst) == 0)
            && stands.load(Ordering::SeqCst) == PARKED;
        release.store(true, Ordering::SeqCst);
        asleep.thread().unpark();
        assert!(asleep.join().is_ok());
        assert!(
            !lost,
            "a wake lost: the loop is parked before a task of a family"
        );
        for world in &families {
            assert_eq!(world.searching.load(Ordering::SeqCst), 0, "a count kept");
        }
    });
}

/// The loop without a worker in either family misses no post of one (issue #166).
#[test]
fn wake_protocol_targeted_a_loop_of_two_families_misses_no_post() {
    loop_of_two_families_scenario(true);
}

/// Fault planted: the loop among the sleepers of the service alone — a task of the frame posted in
/// its sleep is left to nobody.
#[test]
#[should_panic(expected = "a wake lost: the loop is parked before a task of a family")]
fn wake_protocol_targeted_a_loop_out_of_the_frame_is_found() {
    loop_of_two_families_scenario(false);
}

/// A loop asleep until a deadline while another participant keeps time: a deadline posed nearer is
/// told to that keeper alone, which gives the role back and works — an attached participant that
/// waited (`pass_time_on`), or the last worker of service, its departure on its way
/// (`hand_over_time`). The loop never sleeps past the nearer one. Faults posed: the time not passed
/// on, or handed over to a worker alone → the deadline left to nobody.
#[test]
fn wake_protocol_targeted_a_keeper_hands_the_time_to_the_loop() {
    for last_worker in [true, false] {
        crate::atomics::bounded_checker(TARGETED_BOUND).check(move || {
            // Place 0: the loop; place 1: the keeper, which wakes then works. No worker counts any
            // more.
            let world = new_world(vec![Kind::Loop, Kind::Attached], 0, 0);
            world.deadline.store(FAR, Ordering::SeqCst);
            world.keeper.store(2, Ordering::SeqCst);
            targeted(
                &world,
                0,
                vec![Box::new(move |world: &World| {
                    world.leave_keeper(1);
                    if last_worker {
                        world.hand_over_time(1, false);
                    } else {
                        world.pass_time_on();
                    }
                })],
                |world| world.set_deadline_at(NEAR),
            );
        });
    }
}

/// A deadline posed while a loop and an attached participant sleep, nobody keeping time: its poser
/// wakes the participant alone, whose wait ends meanwhile. It leaves, and passes the deadline to
/// the loop. Fault posed: the time passed on by a keeper alone → the deadline left to nobody.
#[test]
fn wake_protocol_targeted_a_participant_woken_for_a_deadline_passes_it_on() {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(|| {
        // Place 0: the participant asleep, its wait about to end; place 1: the loop.
        let world = new_world(vec![Kind::Attached, Kind::Loop], 1, 0);
        targeted(
            &world,
            1,
            vec![Box::new(|world: &World| {
                if world.sleepers.fetch_and(!1, Ordering::SeqCst) & 1 == 0 {
                    world.stop_searching(0, Kind::Attached, Why::Leaving);
                    world.pass_time_on();
                }
            })],
            |world| world.set_deadline_at(NEAR),
        );
    });
}

/// The retry of `wake_one`: a waker whose bit was taken by a sleeper that woke by itself
/// holds a count while a poster leaves its wake to it and a sleeper falls asleep; giving the
/// last count back, it tries again and wakes the sleeper.
#[test]
fn wake_protocol_targeted_wake_one_retries() {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(|| {
        // Place 0: the sleeper (a worker); place 1: one asleep that wakes by itself.
        let world = new_world(vec![Kind::Worker, Kind::Attached], 1 << 1, 0);
        targeted(
            &world,
            0,
            vec![
                Box::new(|world: &World| world.post_band()),
                Box::new(|world: &World| {
                    world.sleepers.fetch_and(!(1 << 1), Ordering::SeqCst);
                }),
            ],
            |world| world.wake_one(),
        );
    });
}

/// The walk of `wake_all`: it counts for a sleeper that woke by itself meanwhile, while a poster
/// leaves its wake to that count and another falls asleep; giving the count back by the rule of a
/// participant that leaves, it wakes the sleeper. Fault posed: the count given back alone → the wake
/// is lost.
#[test]
fn wake_protocol_targeted_wake_all_passes_a_wake_on() {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(|| {
        // Place 0: the sleeper (a worker); place 1: one asleep that wakes by itself.
        let world = new_world(vec![Kind::Worker, Kind::Attached], 1 << 1, 0);
        targeted(
            &world,
            0,
            vec![
                Box::new(|world: &World| world.post_band()),
                Box::new(|world: &World| {
                    world.sleepers.fetch_and(!(1 << 1), Ordering::SeqCst);
                }),
            ],
            World::wake_all,
        );
    });
}

/// A class changed, then the one walk of `wake_all`, facing a worker that goes to sleep: the
/// change is written, a barrier, the bits read; the worker poses its bit, a barrier, then reads the
/// change in its last look. It never stays parked under its former class. Fault posed: the last
/// look blind to the change, or either barrier gone → the worker parked for good, which the checker
/// reports.
#[test]
fn wake_protocol_targeted_wake_all_leaves_no_change_unseen() {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(|| {
        let world = new_world(vec![Kind::Worker], 0, 0);
        let epoch = Arc::new(AtomicU32::new(0));
        let worker = {
            let (world, epoch) = (Arc::clone(&world), Arc::clone(&epoch));
            thread::spawn(move || {
                world.sleepers.fetch_or(1, Ordering::SeqCst);
                fence(Ordering::SeqCst);
                if epoch.load(Ordering::Acquire) == 0 {
                    thread::park();
                }
                world.sleepers.fetch_and(!1, Ordering::SeqCst);
                assert_eq!(epoch.load(Ordering::Acquire), 1, "woken before the change");
            })
        };
        assert!(
            world
                .threads
                .set(vec![Some(worker.thread().clone())])
                .is_ok()
        );
        epoch.fetch_add(1, Ordering::AcqRel);
        world.wake_all();
        assert!(worker.join().is_ok());
    });
}

/// The barrier and the retry of `wake_worker`: an attached participant asleep lets it in,
/// it finds no worker asleep, a worker falls asleep while a post of the workers' shelf leaves
/// its wake to the count; giving the last count back, it looks again — after the barrier —
/// and wakes the worker.
#[test]
fn wake_protocol_targeted_wake_worker_retries() {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(|| {
        // Place 0: the sleeper (a worker); place 1: an attached participant asleep for good.
        let world = new_world(vec![Kind::Worker, Kind::Attached], 1 << 1, 0);
        targeted(
            &world,
            0,
            vec![Box::new(|world: &World| world.post_shelf())],
            |world| world.wake_worker(1),
        );
    });
}

/// `wake_worker` with no worker asleep while work any sleeper takes is posted, its wake left
/// to the count: giving the last count back, it wakes that sleeper (amendment 10 point 1).
#[test]
fn wake_protocol_targeted_wake_worker_hands_over_to_wake_one() {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(|| {
        // Place 0: a worker, busy (never asleep); place 1: the sleeper, attached.
        let world = new_world(vec![Kind::Worker, Kind::Attached], 0, 0);
        targeted(
            &world,
            1,
            vec![Box::new(|world: &World| world.post_band())],
            |world| world.wake_worker(1),
        );
    });
}

/// The post on the workers' shelf and the close of the last run, at once: each has its
/// barrier between its write and its look, so one of them always tells the worker asleep.
#[test]
fn wake_protocol_targeted_shelf_post_races_the_close() {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(|| {
        // Place 0: the sleeper (a worker); a run open at first.
        let world = new_world(vec![Kind::Worker], 0, 1);
        targeted(
            &world,
            0,
            vec![Box::new(|world: &World| world.post_shelf())],
            World::close_run,
        );
    });
}

/// Where the keeper of time stands at the start of a scenario of the deadline.
#[derive(Clone, Copy)]
enum KeeperAtStart {
    /// None, and no deadline yet: the main thread sets it.
    NoDeadline,
    /// Another worker, asleep for good, keeps it; the main thread sets it again. The worker
    /// going to sleep stays asleep: nobody wakes it for a deadline kept.
    InPlace,
    /// The one that leaves kept it and gave the role back when it woke, then found work and
    /// ran it: it leaves by the rule alone, counted.
    LeftThenWorked,
    /// The one that leaves keeps it and leaves uncounted (a reduction).
    LeavesUncounted,
    /// The one that leaves keeps it, no deadline yet: the main thread arms one as it leaves
    /// uncounted (amendment 11 point 5).
    ArmedAsItLeavesUncounted,
    /// The same, the one that leaves counted: the rule, then the role given back.
    ArmedAsItLeavesCounted,
}

/// The scenario of the deadline (amendment 11 points 4 and 5), three threads: the worker of
/// place 0 goes to sleep and may become the keeper; another leaves with no work left; the
/// main thread sets the deadline, or not when it is set already. With a keeper elsewhere,
/// it is place 1, asleep for good, and the one that leaves is place 2: a wake from there
/// reaches the worker of place 0 first. Otherwise the one that leaves is place 1.
fn deadline_scenario(start: KeeperAtStart) {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(move || {
        let keeper_elsewhere = matches!(start, KeeperAtStart::InPlace);
        let (kinds, asleep, leaver): (_, u32, u32) = if keeper_elsewhere {
            (vec![Kind::Worker, Kind::Worker, Kind::Worker], 1 << 1, 2)
        } else {
            (vec![Kind::Worker, Kind::Worker], 0, 1)
        };
        let world = new_world(kinds, asleep, 0);
        // The deadline at first, the keeper (place plus one), the one that leaves counted.
        let (deadline, keeper, counted) = match start {
            KeeperAtStart::NoDeadline => (false, 0, true),
            KeeperAtStart::InPlace => (false, 2, true),
            KeeperAtStart::LeftThenWorked => (true, 2, true),
            KeeperAtStart::LeavesUncounted => (true, 2, false),
            KeeperAtStart::ArmedAsItLeavesUncounted => (false, 2, false),
            KeeperAtStart::ArmedAsItLeavesCounted => (false, 2, true),
        };
        world
            .deadline
            .store(if deadline { FAR } else { NO_DEADLINE }, Ordering::SeqCst);
        world.keeper.store(keeper, Ordering::SeqCst);
        world.searching.store(u32::from(counted), Ordering::SeqCst);
        let leaves: Actor = match start {
            KeeperAtStart::NoDeadline | KeeperAtStart::InPlace => Box::new(move |world: &World| {
                world.stop_searching(leaver, Kind::Worker, Why::Leaving);
            }),
            KeeperAtStart::LeftThenWorked => Box::new(move |world: &World| {
                world.leave_keeper(leaver);
                world.stop_searching(leaver, Kind::Worker, Why::Leaving);
            }),
            KeeperAtStart::LeavesUncounted | KeeperAtStart::ArmedAsItLeavesUncounted => {
                Box::new(move |world: &World| {
                    world.leave_keeper(leaver);
                    world.keeper_leaves(leaver);
                })
            }
            KeeperAtStart::ArmedAsItLeavesCounted => Box::new(move |world: &World| {
                world.leave_keeper(leaver);
                world.stop_searching(leaver, Kind::Worker, Why::Leaving);
                world.keeper_leaves(leaver);
            }),
        };
        let stayed_asleep = targeted(&world, 0, vec![leaves], move |world| {
            if !deadline {
                world.set_deadline();
            }
        });
        if keeper_elsewhere {
            assert!(stayed_asleep, "a worker woken for a deadline already kept");
        }
    });
}

/// A searcher leaves with no work left while a deadline is set; a keeper may be in place,
/// or it may be the one that leaves, as a deadline is armed or after: a deadline left always
/// has a keeper, or the worker is not asleep; a deadline kept wakes nobody.
#[test]
fn wake_protocol_targeted_a_deadline_left_is_kept() {
    for start in [
        KeeperAtStart::NoDeadline,
        KeeperAtStart::InPlace,
        KeeperAtStart::LeftThenWorked,
        KeeperAtStart::LeavesUncounted,
        KeeperAtStart::ArmedAsItLeavesUncounted,
        KeeperAtStart::ArmedAsItLeavesCounted,
    ] {
        deadline_scenario(start);
    }
}

/// What the keeper woken at its deadline does once it ran what was due.
#[derive(Clone, Copy)]
enum AfterDue {
    /// It sleeps again: it keeps the deadline it posed, and nobody else is woken.
    Sleeps,
    /// It takes work, uncounted: it hands the role over.
    Works,
    /// It takes work, counted as searching (a post woke it too): the chain of wakes.
    WorksCounted,
    /// It leaves, uncounted (a reduction).
    Leaves,
    /// It leaves, counted: the rule, then the role given back.
    LeavesCounted,
    /// It takes work, uncounted, while another worker searches: no wake, that one keeps time
    /// when it sleeps (amendment 24 point 3).
    WorksWhileAnotherSearches,
    /// It sleeps again while another arms a later timer, which a worker going to sleep keeps:
    /// its pose of a nearer deadline tells that keeper (amendment 24 point 2).
    SleepsWhileAnotherArms,
}

/// The deadline the keeper poses after what was due, and the later one another arms.
const NEAR: u32 = 20;
const FAR: u32 = 100;
/// No deadline, in the model.
const NO_DEADLINE: u32 = u32::MAX;

/// The scenario of the keeper that ran what was due (amendment 22 point 1). It gave the role
/// back when it woke; the copy of the deadline was cleared when it took what was due; it poses
/// the next one without a wake. Sleeping again, it is the sleeper of place 0 and plays its pose
/// on its own thread first, while place 1, a worker asleep for good, must stay asleep.
/// Otherwise it is place 1, on a thread of its own, while the worker of place 0 goes to sleep.
fn returning_keeper_scenario(after: AfterDue) {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(move || {
        let counted = matches!(
            after,
            AfterDue::WorksCounted | AfterDue::LeavesCounted | AfterDue::WorksWhileAnotherSearches
        );
        let asleep = if matches!(after, AfterDue::Sleeps) {
            1 << 1
        } else {
            0
        };
        let world = new_world(vec![Kind::Worker, Kind::Worker], asleep, 0);
        world.searching.store(u32::from(counted), Ordering::SeqCst);
        if matches!(after, AfterDue::Sleeps) {
            let stayed_asleep = targeted_after(
                &world,
                0,
                Box::new(|world: &World| world.run_due_at(0, NEAR)),
                Vec::new(),
                |_| {},
            );
            assert!(stayed_asleep, "the keeper did not sleep until its deadline");
            assert!(
                world.sleepers.load(Ordering::SeqCst) & (1 << 1) != 0,
                "a second worker woken by the keeper's own pose of the deadline"
            );
            return;
        }
        let returns: Actor = Box::new(move |world: &World| {
            world.run_due_at(1, NEAR);
            match after {
                AfterDue::Works | AfterDue::WorksWhileAnotherSearches => {
                    world.hand_over_time(1, false);
                }
                AfterDue::WorksCounted => world.stop_searching(1, Kind::Worker, Why::Found),
                AfterDue::Leaves => world.keeper_leaves(1),
                AfterDue::LeavesCounted => {
                    world.stop_searching(1, Kind::Worker, Why::Leaving);
                    world.keeper_leaves(1);
                }
                // It sleeps again: the role is taken, or it takes it (not played further).
                AfterDue::SleepsWhileAnotherArms | AfterDue::Sleeps => {}
            }
        });
        match after {
            // The worker of place 0 searched: it stops, then sleeps.
            AfterDue::WorksWhileAnotherSearches => {
                targeted_after(
                    &world,
                    0,
                    Box::new(|world: &World| world.stop_searching(0, Kind::Worker, Why::Sleeping)),
                    vec![returns],
                    |_| {},
                );
            }
            // Another arms a later timer as the keeper comes back.
            AfterDue::SleepsWhileAnotherArms => {
                targeted(&world, 0, vec![returns], |world| world.set_deadline_at(FAR));
            }
            _ => {
                targeted(&world, 0, vec![returns], |_| {});
            }
        }
    });
}

/// The keeper woken at its deadline poses the next one without a wake: sleeping again, it
/// keeps it and wakes nobody; taking work or leaving, a deadline left always has a keeper, or
/// the worker is not asleep.
#[test]
fn wake_protocol_targeted_the_keeper_poses_its_next_deadline_quietly() {
    for after in [
        AfterDue::Sleeps,
        AfterDue::Works,
        AfterDue::WorksCounted,
        AfterDue::Leaves,
        AfterDue::LeavesCounted,
        AfterDue::WorksWhileAnotherSearches,
        AfterDue::SleepsWhileAnotherArms,
    ] {
        returning_keeper_scenario(after);
    }
}

/// The shelf of steps (amendment 21 point 7), two families: a worker of frame and a worker of
/// service, each in the bits of its family. The frame takes the shelf between two runs, the
/// service at any time. A post on it pushes, passes a barrier, wakes a worker of service asleep
/// when nobody of service searches, and otherwise — between two runs — tells the frame
/// (`notify_shelf`); the close of the last run tells the frame when the shelf holds work
/// (`close_frame_run`). Each worker sleeps once as the engine does: its bit, a barrier, its last
/// look, then `park`.
struct Steps {
    shelf: AtomicU32,
    runs_open: AtomicU32,
    /// The bits of the sleepers, by worker.
    asleep: [AtomicBool; 2],
    /// The searchers, by family of the worker.
    searching: [AtomicU32; 2],
    /// Where each worker stands.
    stands: [AtomicU32; 2],
    release: AtomicBool,
    threads: OnceLock<[Thread; 2]>,
}

/// The places of the two workers.
const FRAME_WORKER: usize = 0;
const SERVICE_WORKER: usize = 1;

impl Steps {
    fn unpark(&self, worker: usize) {
        if let Some(thread) = self.threads.get().and_then(|threads| threads.get(worker)) {
            thread.unpark();
        }
    }

    fn between_runs(&self) -> bool {
        self.runs_open.load(Ordering::Acquire) == 0
    }

    /// What `worker` takes (`sleeper_work`, the shelf only).
    fn has_work(&self, worker: usize) -> bool {
        self.shelf.load(Ordering::Acquire) > 0 && (worker == SERVICE_WORKER || self.between_runs())
    }

    /// Takes the bit of `worker` asleep (`wake_worker`): whether it woke it.
    fn wake(&self, worker: usize) -> bool {
        if !self.asleep[worker].load(Ordering::SeqCst) {
            return false;
        }
        self.searching[worker].fetch_add(1, Ordering::SeqCst);
        if self.asleep[worker]
            .compare_exchange(true, false, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            self.unpark(worker);
            return true;
        }
        self.searching[worker].fetch_sub(1, Ordering::SeqCst);
        false
    }

    /// `notify` of the frame: the barrier, then a wake when nobody searches.
    fn notify_frame(&self) {
        fence(Ordering::SeqCst);
        if self.searching[FRAME_WORKER].load(Ordering::SeqCst) == 0 {
            self.wake(FRAME_WORKER);
        }
    }

    /// A post on the shelf of steps (`notify_shelf`).
    fn post(&self) {
        self.shelf.fetch_add(1, Ordering::AcqRel);
        fence(Ordering::SeqCst);
        if self.searching[SERVICE_WORKER].load(Ordering::SeqCst) == 0 && self.wake(SERVICE_WORKER) {
            return;
        }
        if self.between_runs() {
            self.notify_frame();
        }
    }

    /// The last run closes (`close_frame_run`).
    fn close_run(&self) {
        self.runs_open.store(0, Ordering::Release);
        fence(Ordering::SeqCst);
        if self.shelf.load(Ordering::Acquire) > 0 {
            self.notify_frame();
        }
    }

    /// One sleep of `worker`, as `sleep_once`; it ends when the main thread lets it.
    fn sleep_once(&self, worker: usize) {
        self.asleep[worker].store(true, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if self.has_work(worker) {
            self.stands[worker].store(AWAKE, Ordering::SeqCst);
        } else {
            self.stands[worker].store(PARKED, Ordering::SeqCst);
            thread::park();
            self.stands[worker].store(AWAKE, Ordering::SeqCst);
        }
        while !self.release.load(Ordering::SeqCst) {
            thread::park();
        }
    }

    /// Whether `worker` stays parked, its bit still set: nobody woke it.
    fn stayed_asleep(&self, worker: usize) -> bool {
        self.stands[worker].load(Ordering::SeqCst) == PARKED
            && self.asleep[worker].load(Ordering::SeqCst)
    }
}

/// A step posted while both workers fall asleep, a run open or not, the run closing or not:
/// a worker that takes it is awake, or saw it before it parked.
fn shelf_of_steps(run_open: bool, closes: bool) {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(move || {
        let world = Arc::new(Steps {
            shelf: AtomicU32::new(0),
            runs_open: AtomicU32::new(u32::from(run_open)),
            asleep: [AtomicBool::new(false), AtomicBool::new(false)],
            searching: [AtomicU32::new(0), AtomicU32::new(0)],
            stands: [AtomicU32::new(LOOKING), AtomicU32::new(LOOKING)],
            release: AtomicBool::new(false),
            threads: OnceLock::new(),
        });
        let workers = [FRAME_WORKER, SERVICE_WORKER].map(|worker| {
            let world = Arc::clone(&world);
            thread::spawn(move || world.sleep_once(worker))
        });
        let threads = [workers[0].thread().clone(), workers[1].thread().clone()];
        assert!(world.threads.set(threads).is_ok());
        let poster = {
            let world = Arc::clone(&world);
            thread::spawn(move || world.post())
        };
        if closes {
            world.close_run();
        }
        assert!(poster.join().is_ok());
        for stands in &world.stands {
            while stands.load(Ordering::SeqCst) == LOOKING {
                thread::yield_now();
            }
        }
        // Lost: the service parked, nobody woke it, and the frame does not take the step —
        // a run open, or the frame parked and never woken either.
        let lost = world.stayed_asleep(SERVICE_WORKER)
            && (!world.between_runs() || world.stayed_asleep(FRAME_WORKER));
        assert!(
            !lost,
            "a step posted on the shelf of steps was left to nobody"
        );
        world.release.store(true, Ordering::SeqCst);
        for (worker, handle) in workers.into_iter().enumerate() {
            world.unpark(worker);
            assert!(handle.join().is_ok());
        }
    });
}

/// The shelf of steps, a run open or not, the run closing as the step is posted: the step is
/// taken (amendment 21 point 7).
#[test]
fn wake_protocol_targeted_the_shelf_of_steps_is_taken() {
    for (run_open, closes) in [(false, false), (true, false), (true, true)] {
        shelf_of_steps(run_open, closes);
    }
}

/// The last timer disarmed while nobody keeps time (amendment 24 point 3): the deadline is
/// cleared, the participant asleep stays asleep — the clear tells the keeper alone.
#[test]
fn wake_protocol_targeted_a_cleared_deadline_wakes_nobody() {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(|| {
        // Place 0, an attached participant, never keeps time; place 1, a worker, is busy.
        let world = new_world(vec![Kind::Attached, Kind::Worker], 0, 0);
        let stayed_asleep = targeted(&world, 0, Vec::new(), |world| {
            // The sleeper fell asleep; one is posed, its poser not yet at its
            // wake, and the last timer is disarmed at once.
            while world.sleepers.load(Ordering::SeqCst) & 1 == 0 {
                thread::yield_now();
            }
            world.deadline.store(FAR, Ordering::SeqCst);
            world.clear_deadline();
        });
        assert!(stayed_asleep, "a participant woken for a deadline cleared");
    });
}

/// The one sleeper of the scenarios of a shelf (`Indivisible`, `Preparation`, `FailedTake`,
/// `Lowered`, `WaitedPreparation`): its mark of sleep, where it stands, the release the main
/// thread gives it, and its thread, to wake it.
struct Sleeper {
    asleep: AtomicBool,
    stands: AtomicU32,
    release: AtomicBool,
    thread: OnceLock<Thread>,
}

impl Sleeper {
    /// A sleeper that looks, its mark of sleep at first `asleep`.
    fn new(asleep: bool) -> Self {
        Self {
            asleep: AtomicBool::new(asleep),
            stands: AtomicU32::new(LOOKING),
            release: AtomicBool::new(false),
            thread: OnceLock::new(),
        }
    }

    /// Starts the thread of the sleeper of `world`, which plays `body`, and keeps that thread to
    /// wake it.
    fn start<W: Send + Sync + 'static>(
        &self,
        world: &Arc<W>,
        body: fn(&W),
    ) -> thread::JoinHandle<()> {
        let handle = {
            let world = Arc::clone(world);
            thread::spawn(move || body(&world))
        };
        assert!(self.thread.set(handle.thread().clone()).is_ok());
        handle
    }

    /// Wakes the sleeper: its mark taken, then `unpark`.
    fn wake(&self) {
        if self
            .asleep
            .compare_exchange(true, false, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
            && let Some(thread) = self.thread.get()
        {
            thread.unpark();
        }
    }

    /// One sleep, as `sleep_once`: its mark, a barrier, its last look (`has_work`), then `park`
    /// when it sees nothing; it ends when the main thread lets it.
    fn sleep_once(&self, has_work: impl FnOnce() -> bool) {
        self.asleep.store(true, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if has_work() {
            self.stands.store(AWAKE, Ordering::SeqCst);
        } else {
            self.stands.store(PARKED, Ordering::SeqCst);
            thread::park();
            self.stands.store(AWAKE, Ordering::SeqCst);
        }
        while !self.release.load(Ordering::SeqCst) {
            thread::park();
        }
    }

    /// Once the sleeper looked: whether it is parked, its mark still set (nobody took it to wake
    /// it).
    fn parked_asleep(&self) -> bool {
        while self.stands.load(Ordering::SeqCst) == LOOKING {
            thread::yield_now();
        }
        self.stands.load(Ordering::SeqCst) == PARKED && self.asleep.load(Ordering::SeqCst)
    }

    /// Lets the sleeper go, and waits for its thread `handle`.
    fn let_go(&self, handle: thread::JoinHandle<()>) {
        self.release.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.get() {
            thread.unpark();
        }
        assert!(handle.join().is_ok());
    }
}

/// The shelf of the indivisible steps without a worker of service (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, its
/// first point): an attached participant takes it only while no run of a frame band is open. A
/// post pushes, passes a barrier and wakes it when the engine's rule says someone takes the shelf
/// (`indivisible_takeable_by`); the close of the last run passes a barrier and wakes it when the
/// shelf holds a step (`close_frame_run`). It sleeps once as the engine does: its bit, a barrier,
/// its last look by the same rule (`sleeper_work`), then `park`.
struct Indivisible {
    shelf: AtomicU32,
    runs_open: AtomicU32,
    sleeper: Sleeper,
    /// The close leaves the shelf unread (fault planted: `ClosedWithoutLook`).
    close_looks: bool,
}

/// Fixed (model): the workers of service of the scenario of the indivisible shelf: none.
const NO_SERVICE_WORKER: u32 = 0;

impl Indivisible {
    /// Whether someone takes the shelf now, by the engine's rule.
    fn takeable(&self) -> bool {
        crate::participant::indivisible_takeable_by(
            NO_SERVICE_WORKER,
            self.runs_open.load(Ordering::SeqCst),
        )
    }

    /// What it takes: a step, the shelf takeable.
    fn has_work(&self) -> bool {
        self.shelf.load(Ordering::SeqCst) > 0 && self.takeable()
    }

    /// A post on the shelf (`notify_shelf`).
    fn post(&self) {
        self.shelf.fetch_add(1, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if self.takeable() {
            self.sleeper.wake();
        }
    }

    /// The last run closes (`close_frame_run`).
    fn close_run(&self) {
        self.runs_open.store(0, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if self.close_looks && self.shelf.load(Ordering::SeqCst) > 0 {
            self.sleeper.wake();
        }
    }

    /// One sleep, as `sleep_once`; it ends when the main thread lets it.
    fn sleep_once(&self) {
        self.sleeper.sleep_once(|| self.has_work());
    }
}

/// An indivisible step posted while the attached participant falls asleep and the last run
/// closes — the crossed wake of the post and of the close —: once the run closed, the participant
/// that takes it is awake, or saw it before it parked. `close_looks` off reconstructs a close of
/// the run that never looks at the shelf.
fn indivisible_shelf_scenario(close_looks: bool) {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(move || {
        let world = Arc::new(Indivisible {
            shelf: AtomicU32::new(0),
            runs_open: AtomicU32::new(1),
            sleeper: Sleeper::new(false),
            close_looks,
        });
        let sleeper = world.sleeper.start(&world, Indivisible::sleep_once);
        let poster = {
            let world = Arc::clone(&world);
            thread::spawn(move || world.post())
        };
        world.close_run();
        assert!(poster.join().is_ok());
        let lost = world.sleeper.parked_asleep();
        world.sleeper.let_go(sleeper);
        assert!(
            !lost,
            "an indivisible step was left to nobody once the run closed"
        );
    });
}

/// The post of an indivisible step and the close of the last run cross: the step is taken
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, its first point).
#[test]
fn wake_protocol_targeted_the_indivisible_shelf_is_taken_once_the_run_closes() {
    indivisible_shelf_scenario(true);
}

/// Fault planted: the close of the last run that never looks at the shelf of the indivisible
/// steps — a step posted during the run is left to nobody.
#[test]
#[should_panic(expected = "an indivisible step was left to nobody once the run closed")]
fn wake_protocol_targeted_a_close_without_its_look_is_found() {
    indivisible_shelf_scenario(false);
}

/// The shelf of preparation under the bound of memory (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6
/// (c)): a helper finds a step waiting but no place under the bound, and sleeps — its mark, a
/// barrier, its last look by the engine's rule (`admits_by`), then `park` —, while the creation in
/// flight ends — its place given back, a barrier, then the shelf read and a helper asleep woken
/// (`creation_ended`). The step is taken once the creation ended.
struct Preparation {
    shelf: AtomicU32,
    in_flight: AtomicU32,
    sleeper: Sleeper,
    /// The end of a creation reads the shelf (fault planted: off).
    end_looks: bool,
}

/// Fixed (model): the creations the bound of memory admits at once in the scenario: one.
const ADMITTED: u32 = 1;

impl Preparation {
    /// What the helper takes: a step, and a place under the bound.
    fn has_work(&self) -> bool {
        self.shelf.load(Ordering::SeqCst) > 0
            && crate::preparation::admits_by(self.in_flight.load(Ordering::SeqCst), ADMITTED)
    }

    /// The creation in flight ends (`creation_ended`).
    fn end_creation(&self) {
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if self.end_looks && self.shelf.load(Ordering::SeqCst) > 0 {
            self.sleeper.wake();
        }
    }

    /// One sleep of the helper, as its loop sleeps; it ends when the main thread lets it.
    fn sleep_once(&self) {
        self.sleeper.sleep_once(|| self.has_work());
    }
}

/// A step waits on the shelf of preparation while a creation holds the one place of the bound; the
/// helper falls asleep as the creation ends. `end_looks` off reconstructs an end of a creation that
/// never wakes the taker of a step left waiting.
fn preparation_shelf_scenario(end_looks: bool) {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(move || {
        let world = Arc::new(Preparation {
            shelf: AtomicU32::new(1),
            in_flight: AtomicU32::new(ADMITTED),
            sleeper: Sleeper::new(false),
            end_looks,
        });
        let sleeper = world.sleeper.start(&world, Preparation::sleep_once);
        world.end_creation();
        let lost = world.sleeper.parked_asleep();
        world.sleeper.let_go(sleeper);
        assert!(
            !lost,
            "a step of preparation was left to nobody once the creation ended"
        );
    });
}

/// The end of a creation and the sleep of a helper cross: the step left on the shelf is taken
/// (`preparation_wakes_follow_the_model`).
#[test]
fn preparation_wakes_follow_the_model() {
    preparation_shelf_scenario(true);
}

/// Fault planted: an end of a creation that never looks at the shelf of preparation.
#[test]
#[should_panic(expected = "a step of preparation was left to nobody once the creation ended")]
fn wake_protocol_targeted_an_end_of_creation_without_its_look_is_found() {
    preparation_shelf_scenario(false);
}

/// A take that fails (`give_place_back`): a taker held the one place of the bound for a step
/// another took meanwhile, while a step is posted and a helper falls asleep on the bound full. The
/// post pushes, passes a barrier and wakes the helper only when the bound admits; the failed take
/// gives its place back, passes a barrier and wakes the helper when the shelf holds a step
/// (amendment 76 point 6 (b)). Three threads cross: the step posted is taken.
struct FailedTake {
    shelf: AtomicU32,
    in_flight: AtomicU32,
    sleeper: Sleeper,
    /// The give-back looks at the shelf (fault planted: off).
    give_looks: bool,
}

impl FailedTake {
    fn admits(&self) -> bool {
        crate::preparation::admits_by(self.in_flight.load(Ordering::SeqCst), ADMITTED)
    }

    /// The post of a step (`notify_shelf`, `wake_for_shelf`).
    fn post(&self) {
        self.shelf.fetch_add(1, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if self.admits() {
            self.sleeper.wake();
        }
    }

    /// The take that found nothing gives its place back (`give_place_back`).
    fn give_back(&self) {
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if self.give_looks && self.shelf.load(Ordering::SeqCst) > 0 {
            self.sleeper.wake();
        }
    }

    /// One sleep of the helper, as its loop sleeps; it ends when the main thread lets it.
    fn sleep_once(&self) {
        self.sleeper
            .sleep_once(|| self.shelf.load(Ordering::SeqCst) > 0 && self.admits());
    }
}

/// The scenario of the failed take; `give_looks` off reconstructs a give-back that never looks.
fn failed_take_scenario(give_looks: bool) {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(move || {
        let world = Arc::new(FailedTake {
            shelf: AtomicU32::new(0),
            in_flight: AtomicU32::new(ADMITTED),
            sleeper: Sleeper::new(false),
            give_looks,
        });
        let sleeper = world.sleeper.start(&world, FailedTake::sleep_once);
        let poster = {
            let world = Arc::clone(&world);
            thread::spawn(move || world.post())
        };
        world.give_back();
        assert!(poster.join().is_ok());
        let lost = world.sleeper.parked_asleep();
        world.sleeper.let_go(sleeper);
        assert!(
            !lost,
            "a step of preparation was left to nobody once a failed take gave its place back"
        );
    });
}

/// A take that fails gives its place back and the step posted meanwhile is taken
/// (`preparation_wakes_after_a_take_that_fails`).
#[test]
fn preparation_wakes_after_a_take_that_fails() {
    failed_take_scenario(true);
}

/// Fault planted: a give-back that never looks at the shelf.
#[test]
#[should_panic(
    expected = "a step of preparation was left to nobody once a failed take gave its place back"
)]
fn wake_protocol_targeted_a_failed_take_without_its_look_is_found() {
    failed_take_scenario(false);
}

/// The helpers allowed fall to zero while a step waits that a helper was woken for: a worker of
/// service asleep must take it. `refresh` lowers `H`, passes a barrier and wakes a sleeper of
/// service when the shelf holds a step (amendment 76 point 6 (a)); the helper woken that can no
/// longer take passes the wake on (`pass_on`).
struct Lowered {
    shelf: AtomicU32,
    allowed: AtomicU32,
    sleeper: Sleeper,
    refresh_looks: bool,
    pass_on: bool,
}

impl Lowered {
    /// `refresh` lowers `H`.
    fn lower(&self) {
        self.allowed.store(0, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if self.refresh_looks && self.shelf.load(Ordering::SeqCst) > 0 {
            self.sleeper.wake();
        }
    }

    /// The helper woken: it takes the step while allowed, or passes its wake on.
    fn helper(&self) {
        if self.allowed.load(Ordering::SeqCst) > 0 {
            let _taken = self
                .shelf
                .compare_exchange(1, 0, Ordering::SeqCst, Ordering::SeqCst);
        } else if self.pass_on {
            fence(Ordering::SeqCst);
            if self.shelf.load(Ordering::SeqCst) > 0 {
                self.sleeper.wake();
            }
        }
    }

    /// The worker of service, asleep from the start; it takes the step once woken.
    fn service(&self) {
        let sleeper = &self.sleeper;
        sleeper.stands.store(PARKED, Ordering::SeqCst);
        while sleeper.asleep.load(Ordering::SeqCst) && !sleeper.release.load(Ordering::SeqCst) {
            thread::park();
        }
        if !sleeper.asleep.load(Ordering::SeqCst) {
            let _ = self
                .shelf
                .compare_exchange(1, 0, Ordering::SeqCst, Ordering::SeqCst);
            sleeper.stands.store(AWAKE, Ordering::SeqCst);
        }
    }
}

fn lowered_scenario(refresh_looks: bool, pass_on: bool) {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(move || {
        let world = Arc::new(Lowered {
            shelf: AtomicU32::new(1),
            allowed: AtomicU32::new(1),
            sleeper: Sleeper::new(true),
            refresh_looks,
            pass_on,
        });
        let service = world.sleeper.start(&world, Lowered::service);
        let helper = {
            let world = Arc::clone(&world);
            thread::spawn(move || world.helper())
        };
        world.lower();
        assert!(helper.join().is_ok());
        let lost =
            world.shelf.load(Ordering::SeqCst) == 1 && world.sleeper.asleep.load(Ordering::SeqCst);
        world.sleeper.let_go(service);
        assert!(
            !lost,
            "a step of preparation was left to nobody once the helpers fell"
        );
    });
}

/// `H` falls while a step waits: a worker of service takes it.
#[test]
fn preparation_wakes_the_service_when_the_helpers_fall() {
    lowered_scenario(true, true);
}

/// Fault planted: a fall of `H` that looks at nothing, and a helper that keeps its wake.
#[test]
#[should_panic(expected = "a step of preparation was left to nobody once the helpers fell")]
fn wake_protocol_targeted_a_fall_of_the_helpers_without_its_look_is_found() {
    lowered_scenario(false, false);
}

/// A step of preparation a person waits for, posted while the one waited worker, counted free,
/// falls asleep, a helper awake beside it (amendment 76 point 2, round 5 points 1 and 9). The post
/// pushes on the shelf `PreparationWaited`, passes a barrier and wakes the waited worker counted
/// free (`wake_for_shelf`), no helper for that one step; the waited worker marks its sleep, passes
/// a barrier and looks at that shelf last (`waited_has_work`); the helper leaves the shelf while a
/// waited worker alive runs no step (`helper_shelves`). Three threads cross: the step is taken by
/// the waited worker, never left to nobody, never by the helper.
struct WaitedPreparation {
    shelf: AtomicU32,
    waited_free: AtomicU32,
    waited_live: AtomicU32,
    waited_running: AtomicU32,
    sleeper: Sleeper,
    taken_by_helper: AtomicBool,
    /// The last look of the waited worker reads the shelf (fault planted: off).
    looks: bool,
}

impl WaitedPreparation {
    /// The post of the step (`wake_for_shelf`): a waited worker free woken, no helper.
    fn post(&self) {
        self.shelf.fetch_add(1, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if self.waited_free.load(Ordering::SeqCst) > 0 {
            self.sleeper.wake();
        }
    }

    /// The helper awake: it takes the shelf only while every waited worker alive runs a step.
    fn helper(&self) {
        let running = self.waited_running.load(Ordering::SeqCst);
        if self.waited_live.load(Ordering::SeqCst) <= running
            && self
                .shelf
                .compare_exchange(1, 0, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        {
            self.taken_by_helper.store(true, Ordering::SeqCst);
        }
    }

    /// One sleep of the waited worker, counted free; it ends when the main thread lets it.
    fn sleep_once(&self) {
        let sleeper = &self.sleeper;
        sleeper.asleep.store(true, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if self.looks && self.shelf.load(Ordering::SeqCst) > 0 {
            sleeper.asleep.store(false, Ordering::SeqCst);
            sleeper.stands.store(AWAKE, Ordering::SeqCst);
        } else {
            sleeper.stands.store(PARKED, Ordering::SeqCst);
            while sleeper.asleep.load(Ordering::SeqCst) && !sleeper.release.load(Ordering::SeqCst) {
                thread::park();
            }
            sleeper.stands.store(AWAKE, Ordering::SeqCst);
        }
    }
}

/// The scenario of the waited step of preparation; `looks` off reconstructs a waited worker whose
/// last look never reads the shelf `PreparationWaited`.
fn waited_preparation_scenario(looks: bool) {
    crate::atomics::bounded_checker(TARGETED_BOUND).check(move || {
        let world = Arc::new(WaitedPreparation {
            shelf: AtomicU32::new(0),
            waited_free: AtomicU32::new(1),
            waited_live: AtomicU32::new(1),
            waited_running: AtomicU32::new(0),
            sleeper: Sleeper::new(false),
            taken_by_helper: AtomicBool::new(false),
            looks,
        });
        let sleeper = world.sleeper.start(&world, WaitedPreparation::sleep_once);
        let helper = {
            let world = Arc::clone(&world);
            thread::spawn(move || world.helper())
        };
        world.post();
        assert!(helper.join().is_ok());
        let lost = world.sleeper.parked_asleep() && world.shelf.load(Ordering::SeqCst) > 0;
        world.sleeper.let_go(sleeper);
        assert!(
            !world.taken_by_helper.load(Ordering::SeqCst),
            "a helper took a step a person waits for beside a waited worker free"
        );
        assert!(
            !lost,
            "a step of preparation a person waits for was left to nobody"
        );
    });
}

/// A step a person waits for and the sleep of the waited worker cross: the waited worker takes
/// it, no helper does (`waited_preparation_wakes_follow_the_model`).
#[test]
fn waited_preparation_wakes_follow_the_model() {
    waited_preparation_scenario(true);
}

/// Fault planted: a last look of the waited worker that never reads the shelf `PreparationWaited`.
#[test]
#[should_panic(expected = "a step of preparation a person waits for was left to nobody")]
fn wake_protocol_targeted_a_waited_worker_blind_to_its_preparation_is_found() {
    waited_preparation_scenario(false);
}

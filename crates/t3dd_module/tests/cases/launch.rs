//! The launch of the host when the scheduler refuses a preparation in the middle of a rank: the
//! preparations of that rank already posted are awaited, each to its own outcome, and nothing
//! of the launch stays prepared or running; the switch-on refused fails with the code of the
//! refusal itself.

use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use super::common::{
    DIRECTORY, Heard, Log, Outcome, Step, Witness, board_registry, closed, commands, head_of,
    hold_job_places, prepare_on, present, scheduler, scheduler_refusing_preparations,
    scheduler_with_low_service, scheduler_with_one_blocking_place, service_asleep, until, values,
    witness,
};
use t3dd_base::{EngineError, MonotonicClock, NanoDuration};
use t3dd_command::Registry;
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, PrepareContext, PrepareInputs,
    PreparedModule, PresentModule, codes,
};
use t3dd_settings::FactSet;
use t3dd_tasks::test_support::{WorkerRole, current_worker_role};
use t3dd_tasks::{AttachedRole, CoreOccupancy, Scheduler};
use t3dd_topology::{ReadBack, ThreadClass};

static FIRST_LOG: Log = Log::new();
static FIRST: Witness = witness("first_of_rank", &FIRST_LOG);
static P_FIRST: PresentModule = present("first_of_rank", &[], &FIRST);
static SECOND_LOG: Log = Log::new();
static SECOND: Witness = witness("second_of_rank", &SECOND_LOG);
static P_SECOND: PresentModule = present("second_of_rank", &[], &SECOND);

/// A rank of two modules whose second preparation the scheduler refuses, its table of jobs
/// full: the refused job gives « interrupted » as it drops, before the first preparation can
/// end; the launch still waits for the outcome of the first, then drops it, so that the first
/// module ends off, prepared once and never left in its preparation.
#[test]
fn a_launch_refusal_waits_for_the_preparations_already_posted() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_FIRST, &P_SECOND], DIRECTORY, values(), clock)?;
    let board = host.board();
    // Every place of the table of the jobs but one is held: the first preparation takes the
    // last, behind the holders on the one worker of service; the second is refused.
    let places = scheduler.status().jobs.stepped_places;
    let held = hold_job_places(&scheduler, places.saturating_sub(1))?;
    let (launched, refusal_recorded) = std::thread::scope(|scope| {
        // Lets the holders go once the refusal of the second is in the history: its outcome
        // « interrupted » is then the first of the queue, whatever the speed of the machine.
        let history = &board;
        let watcher = scope.spawn(move || {
            let recorded = until(|| {
                let mut recorded = false;
                history.history().read_after(0, |_, _| recorded = true);
                recorded
            });
            drop(held);
            recorded
        });
        let launched = prepare_on(&mut host, true, &scheduler, &commands, clock);
        (launched, watcher.join().unwrap_or(false))
    });
    assert!(refusal_recorded, "the refusal never reached the history");
    assert_eq!(
        launched.err().map(|error| error.code),
        Some(codes::STEP_FAILED)
    );
    assert_eq!(FIRST_LOG.of(Step::Prepare), ["first_of_rank"]);
    assert!(SECOND_LOG.of(Step::Prepare).is_empty());
    assert_eq!(board.state_of("first_of_rank"), Some(ModuleState::Off));
    assert_eq!(board.state_of("second_of_rank"), Some(ModuleState::Off));
    scheduler.stop();
    drop(commands);
    drop(board);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static LONG_LOG: Log = Log::new();
static LONG: Witness = witness(
    "a_module_whose_name_is_long_enough_to_cut_a_message",
    &LONG_LOG,
);
static P_LONG: PresentModule = present(
    "a_module_whose_name_is_long_enough_to_cut_a_message",
    &[],
    &LONG,
);

/// A preparation the scheduler refuses at the launch fails the launch and its switch-on with the
/// code of the refusal itself, whatever the length of the name of its module: the switch-on is
/// said failed — `module.start_failed`, the invocation 0 of the launch — and the change it
/// records — `module.stopped` — says the head of that code, not of a code that wraps it in a
/// message; the module stays off, never prepared.
#[test]
fn a_launch_refusal_says_the_code_of_the_scheduler() -> Outcome {
    let scheduler = scheduler_refusing_preparations()?;
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_LONG], DIRECTORY, values(), clock)?;
    let commands = Arc::new(board_registry(&host, DIRECTORY)?);
    host.attach_commands(Arc::clone(&commands));
    let mut heard = Heard::of(&commands, &["module.start_failed", "module.stopped"])?;
    let launched = prepare_on(&mut host, true, &scheduler, &commands, clock);
    assert_eq!(
        launched.err().map(|error| error.code),
        Some(codes::STEP_FAILED)
    );
    let refused = head_of(t3dd_tasks::codes::BLOCKING_WITHOUT_WORKER.as_str());
    let said: Vec<(usize, u64, u64)> = heard
        .switches(&commands)
        .iter()
        .map(|said| (said.topic, said.invocation, said.code))
        .collect();
    assert!(said.contains(&(0, 0, refused)), "{said:?}");
    assert!(said.contains(&(1, 0, refused)), "{said:?}");
    assert_eq!(said.len(), 2, "{said:?}");
    assert_eq!(
        host.board()
            .state_of("a_module_whose_name_is_long_enough_to_cut_a_message"),
        Some(ModuleState::Off)
    );
    assert!(LONG_LOG.of(Step::Prepare).is_empty());
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static HELPED_LOG: Log = Log::new();
static HELPED: Witness = witness("helped", &HELPED_LOG);
static P_HELPED: PresentModule = present("helped", &[], &HELPED);

/// Fixed (test): the budget of one turn of the help of the thread of the test, far above what a
/// preparation of the tests takes on a loaded machine.
const HELP_BUDGET: NanoDuration = NanoDuration(1_000_000_000);

/// Fixed (test): the longest the launch may take, far above what one preparation takes on a
/// loaded machine; past it, the launch is held and the test fails.
const LAUNCH_BOUND: std::time::Duration = std::time::Duration::from_secs(60);

/// The launch waits cooperatively (`core.md` §3.7): the one worker of service held on the one
/// place of the blocking tasks — as the system holds one at `idle` off the cores under a load
/// of other programs —, the thread that launches plays the preparation itself by its help,
/// which takes no place of the cap, and the launch ends while the worker is still held. The
/// thread attaches once the worker holds, so that it never takes the holder itself. Faults
/// posed: a help that plays nothing, or a help held by the cap; the launch waits for the
/// worker.
#[test]
fn a_launch_plays_its_preparations_while_the_service_is_held() -> Outcome {
    let scheduler = scheduler_with_one_blocking_place()?;
    let commands = commands()?;
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_HELPED], DIRECTORY, values(), clock)?;
    let held = hold_job_places(&scheduler, 1)?;
    if !until(|| held.started() == 1) {
        return Err("the worker of service never took the holder".into());
    }
    let (ended, launched) = std::sync::mpsc::channel();
    let launch = std::thread::scope(|scope| {
        let runner = scope.spawn(|| {
            // Sent at every end, an error included, so that the test reads it at once.
            let outcome = (|| {
                let mut me = scheduler.attach_current_thread(
                    AttachedRole::Participant("launch"),
                    CoreOccupancy::Sleeping,
                )?;
                let mut help = || {
                    me.pump_service(HELP_BUDGET)
                        .is_ok_and(|report| report.ran > 0)
                };
                host.prepare_all(
                    &scheduler.job_spawner(),
                    &scheduler.task_opener(),
                    &|_| true,
                    &mut |_| PrepareInputs::new(Arc::clone(&commands), FactSet::default(), clock),
                    &mut |_| {},
                    &mut help,
                )?;
                Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
            })();
            let _sent = ended.send(());
            outcome.map(|()| std::thread::current().id())
        });
        // Ended while the worker is held, or past the bound: the worker let go either way, so
        // that a launch held ends and the scope joins.
        let in_time = launched.recv_timeout(LAUNCH_BOUND).is_ok();
        drop(held);
        (in_time, runner.join())
    });
    let (in_time, joined) = launch;
    let launcher = match joined {
        Ok(Ok(launcher)) => launcher,
        Ok(Err(error)) => panic!("the launch failed: {error}"),
        Err(_) => panic!("the launch panicked"),
    };
    assert!(in_time, "the launch waited for the worker of service held");
    assert_eq!(HELPED_LOG.of(Step::Prepare), ["helped"]);
    assert_eq!(
        HELPED_LOG.threads_of(Step::Prepare),
        [launcher],
        "the preparation played by the thread of the launch"
    );
    scheduler.stop();
    Ok(())
}

/// Where each preparation of `P_NOTES_WHERE` ran: the role of its worker and its class read
/// back.
static PREPARED_ON: std::sync::Mutex<Vec<(Option<WorkerRole>, ReadBack)>> =
    std::sync::Mutex::new(Vec::new());

static NOTES_WHERE_LOG: Log = Log::new();

/// A witness whose preparation notes, first, the thread that plays it and its class.
struct NotesWhere(Witness);

impl ModuleDefinition for NotesWhere {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        self.0.declare()
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        PREPARED_ON
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((current_worker_role(), t3dd_topology::current_thread_class()));
        self.0.prepare(context)
    }
}

static NOTES_WHERE: NotesWhere = NotesWhere(witness("notes_where", &NOTES_WHERE_LOG));
static P_NOTES_WHERE: PresentModule = present("notes_where", &[], &NOTES_WHERE);

/// A person waits for the launch (`core.md` amendment 58, `ordonnanceur.md` amendment 56): with
/// the one worker of service posed `economy`, then `idle` — the class a loaded system keeps off
/// the cores — and no help of the thread of the launch, the preparation is played by the waited
/// worker, at its class (`standard`, where the class reads back). The start of the scheduler
/// returns once the waited worker counts free; the test waits for the worker of service to sleep,
/// so that only the rule of the post decides who is woken. Fault seen failing: the preparations
/// of the launch posted `normal` — played by `t3dd-service-<n>`, read back `economy`, then `idle`.
#[test]
fn a_launch_is_prepared_by_the_waited_worker_at_its_class() -> Outcome {
    let commands = commands()?;
    let clock = MonotonicClock::start();
    for low in [ThreadClass::Economy, ThreadClass::Idle] {
        let scheduler = scheduler_with_low_service(low, 1)?;
        let prepared = prepared_where(&scheduler, &commands, clock);
        scheduler.stop();
        match prepared?.as_slice() {
            [
                (
                    Some(WorkerRole::Waited),
                    ReadBack::NotReadable | ReadBack::Exact(ThreadClass::Standard),
                ),
            ] => {}
            prepared => {
                return Err(format!("{low:?}: the preparation ran on {prepared:?}").into());
            }
        }
    }
    Ok(())
}

/// The launch of `P_NOTES_WHERE` on `scheduler` once its worker of service sleeps, without help:
/// where its preparation ran.
fn prepared_where(
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
    clock: MonotonicClock,
) -> Outcome<Vec<(Option<WorkerRole>, ReadBack)>> {
    if !until(|| service_asleep(scheduler, 1)) {
        return Err("the worker of service never slept".into());
    }
    let mut host = ModuleHost::declare(&[&P_NOTES_WHERE], DIRECTORY, values(), clock)?;
    prepare_on(&mut host, true, scheduler, commands, clock)?;
    Ok(PREPARED_ON
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .drain(..)
        .collect())
}

/// Fixed (test): the preparations of the rank of `a_rank_of_waited_preparations_runs_at_once`;
/// its scheduler has one worker of service less, so that with the waited worker there are as
/// many players as preparations, within the cap of the blocking tasks.
const RANK: u32 = 4;

/// Fixed (test): how long a preparation of that rank waits for the others to run with it, far
/// above what a wake takes on a loaded machine; past it, it ends alone, and the test fails.
const TOGETHER_BOUND: std::time::Duration = std::time::Duration::from_secs(5);

/// Fixed (test): the pause between two looks of a preparation of that rank at the others.
const TOGETHER_PAUSE: std::time::Duration = std::time::Duration::from_millis(1);

/// The preparations of the rank running now, and the most seen running at once.
static RUNNING: AtomicU32 = AtomicU32::new(0);
static MOST_AT_ONCE: AtomicU32 = AtomicU32::new(0);

/// A witness whose preparation waits, `TOGETHER_BOUND` at most, until the whole rank was seen
/// running at once.
struct Together(Witness);

impl ModuleDefinition for Together {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        self.0.declare()
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let now = RUNNING.fetch_add(1, Ordering::SeqCst) + 1;
        MOST_AT_ONCE.fetch_max(now, Ordering::SeqCst);
        let began = std::time::Instant::now();
        while MOST_AT_ONCE.load(Ordering::SeqCst) < RANK && began.elapsed() < TOGETHER_BOUND {
            std::thread::sleep(TOGETHER_PAUSE);
        }
        let prepared = self.0.prepare(context);
        RUNNING.fetch_sub(1, Ordering::SeqCst);
        prepared
    }
}

static TOGETHER_LOG: Log = Log::new();
static TOGETHER_A: Together = Together(witness("together_a", &TOGETHER_LOG));
static TOGETHER_B: Together = Together(witness("together_b", &TOGETHER_LOG));
static TOGETHER_C: Together = Together(witness("together_c", &TOGETHER_LOG));
static TOGETHER_D: Together = Together(witness("together_d", &TOGETHER_LOG));
static P_TOGETHER_A: PresentModule = present("together_a", &[], &TOGETHER_A);
static P_TOGETHER_B: PresentModule = present("together_b", &[], &TOGETHER_B);
static P_TOGETHER_C: PresentModule = present("together_c", &[], &TOGETHER_C);
static P_TOGETHER_D: PresentModule = present("together_d", &[], &TOGETHER_D);

/// A rank of more waited preparations than free waited workers keeps its parallelism
/// (`ordonnanceur.md` amendment 56): four slow preparations of one rank, one waited worker and
/// three workers of service posed `economy`, a place of the cap for each, no help of the thread
/// of the launch — the four run at once: each post beyond the free waited workers wakes a worker
/// of service too. Fault seen failing: the post wakes only the waited worker while one is free,
/// and a worker of service takes a waited token only while none is.
#[test]
fn a_rank_of_waited_preparations_runs_at_once() -> Outcome {
    let commands = commands()?;
    let clock = MonotonicClock::start();
    let scheduler = scheduler_with_low_service(ThreadClass::Economy, RANK - 1)?;
    let launched = (|| -> Outcome {
        if !until(|| service_asleep(&scheduler, RANK - 1)) {
            return Err("the workers of service never slept".into());
        }
        let mut host = ModuleHost::declare(
            &[&P_TOGETHER_A, &P_TOGETHER_B, &P_TOGETHER_C, &P_TOGETHER_D],
            DIRECTORY,
            values(),
            clock,
        )?;
        prepare_on(&mut host, true, &scheduler, &commands, clock)?;
        Ok(())
    })();
    scheduler.stop();
    launched?;
    let most = MOST_AT_ONCE.load(Ordering::SeqCst);
    if most < RANK {
        return Err(format!("{most} of the {RANK} preparations of the rank ran at once").into());
    }
    Ok(())
}

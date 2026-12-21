//! The launch of the host when the scheduler refuses a preparation in the middle of a rank: the
//! preparations of that rank already posted are awaited, each to its own outcome, and nothing
//! of the launch stays prepared or running; the switch-on refused fails with the code of the
//! refusal itself.

use core::sync::atomic::AtomicBool;
use std::sync::Arc;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{Lift, Outcome, TEST_WAIT_LIMIT};

use super::common::{
    Heard, HeldPlaces, Log, Step, Witness, board_registry, closed, commands, head_of, prepare_on,
    present, scheduler, scheduler_refusing_preparations, scheduler_with_low_service,
    scheduler_with_one_blocking_place, until, values, witness,
};
use t3dd_base::{EngineError, MonotonicClock, NO_MODULES, NanoDuration};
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
    let mut host = ModuleHost::declare(&[&P_FIRST, &P_SECOND], NO_MODULES, values(), clock)?;
    let board = host.board();
    // Every place of the table of the jobs but one is held: the first preparation takes the
    // last, behind the holders on the one worker of service; the second is refused.
    let places = scheduler.status().jobs.stepped_places;
    let holders = HeldPlaces::default();
    let held = holders.hold(&scheduler, places.saturating_sub(1))?;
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
    let mut host = ModuleHost::declare(&[&P_LONG], NO_MODULES, values(), clock)?;
    let commands = Arc::new(board_registry(&host, NO_MODULES)?);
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

/// The launch waits cooperatively (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.7): the one worker of service held on the one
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
    let mut host = ModuleHost::declare(&[&P_HELPED], NO_MODULES, values(), clock)?;
    let places = HeldPlaces::default();
    let held = places.hold_one(&scheduler)?;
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
        let in_time = launched.recv_timeout(TEST_WAIT_LIMIT).is_ok();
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
            .locked()
            .push((current_worker_role(), t3dd_topology::current_thread_class()));
        self.0.prepare(context)
    }
}

static NOTES_WHERE: NotesWhere = NotesWhere(witness("notes_where", &NOTES_WHERE_LOG));
static P_NOTES_WHERE: PresentModule = present("notes_where", &[], &NOTES_WHERE);

/// A person waits for the launch (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): with
/// one worker of service and no help of the thread of the launch, the preparation is played by
/// the waited worker, at its class (`standard`, where the class reads back): the start of the scheduler
/// returns once the first take of the waited worker ended, that worker counted free
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), and a worker of service never takes a waited token while a
/// waited worker is free (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 3). The worker of service is held before it poses
/// its class until the preparation ran (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): it never searches while the waited worker
/// takes the token, the instant that worker reads busy (T1 to T3), when a worker of service that
/// searched could take it. The test no longer waits for it to sleep, which a machine under load
/// never gave the worker posed `idle`, kept runnable in its pose of class from its birth (seen
/// under a load of 266: « the worker of service never slept »). Fault seen failing: the
/// preparations of the launch posted `normal` — played by `t3dd-service-<n>` once its hold passed
/// its bound (60 s), read back `economy`. One round: the worker of service never poses its class
/// while it is held, so its class, `economy`, below `task.waited_class`, serves only to make the
/// waited worker born (amendment 42 point 5 (f)); which class it is changes nothing the test reads.
#[test]
fn a_launch_is_prepared_by_the_waited_worker_at_its_class() -> Outcome {
    let commands = commands()?;
    let clock = MonotonicClock::start();
    let hold = Arc::new(AtomicBool::new(false));
    let held = Lift::holding(&hold);
    let scheduler = scheduler_with_low_service(ThreadClass::Economy, &hold)?;
    // Bound again after the scheduler, so that it falls before it.
    let held = held;
    let prepared = prepared_where(&scheduler, &commands, clock);
    drop(held);
    scheduler.stop();
    match prepared?.as_slice() {
        [
            (
                Some(WorkerRole::Waited),
                ReadBack::NotReadable | ReadBack::Exact(ThreadClass::Standard),
            ),
        ] => Ok(()),
        prepared => Err(format!("the preparation ran on {prepared:?}").into()),
    }
}

/// The launch of `P_NOTES_WHERE` on `scheduler`, without help: where its preparation ran.
fn prepared_where(
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
    clock: MonotonicClock,
) -> Outcome<Vec<(Option<WorkerRole>, ReadBack)>> {
    let mut host = ModuleHost::declare(&[&P_NOTES_WHERE], NO_MODULES, values(), clock)?;
    prepare_on(&mut host, true, scheduler, commands, clock)?;
    Ok(PREPARED_ON.locked().drain(..).collect())
}

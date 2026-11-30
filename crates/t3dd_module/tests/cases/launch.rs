//! The launch of the host when the scheduler refuses a preparation in the middle of a rank: the
//! preparations of that rank already posted are awaited, each to its own outcome, and nothing
//! of the launch stays prepared or running; the switch-on refused fails with the code of the
//! refusal itself.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::common::{
    DIRECTORY, Heard, Log, Outcome, Step, Witness, board_registry, closed, commands, head_of,
    present, scheduler, scheduler_refusing_preparations, until, values, witness,
};
use t3dd_base::MonotonicClock;
use t3dd_command::{JobPriority, JobStep};
use t3dd_module::{ModuleHost, ModuleState, PrepareInputs, PresentModule, codes};
use t3dd_settings::FactSet;
use t3dd_tasks::{JobTraits, SteppedJob, TaskContext};

/// A job of the background that holds its place of the table of the jobs until it is let go.
struct Holder {
    go: Arc<AtomicBool>,
}

impl SteppedJob for Holder {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        // Bounded: a test that fails before it lets go ends, its worker freed.
        let _ = until(|| self.go.load(Ordering::Acquire));
        JobStep::Done
    }
}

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
    let spawner = scheduler.job_spawner();
    // Every place of the table of the jobs but one is held: the first preparation takes the
    // last, behind the holders on the one worker of service; the second is refused.
    let go = Arc::new(AtomicBool::new(false));
    let places = scheduler.status().jobs.stepped_places;
    let traits = JobTraits {
        priority: JobPriority::Normal,
        blocking: true,
    };
    for _ in 1..places {
        spawner.spawn_job(
            Box::new(Holder {
                go: Arc::clone(&go),
            }),
            traits,
        )?;
    }
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_FIRST, &P_SECOND], DIRECTORY, values(), clock)?;
    let board = host.board();
    let launched = std::thread::scope(|scope| {
        // Lets the holders go once the refusal of the second is in the history: its outcome
        // « interrupted » is then the first of the queue, whatever the speed of the machine.
        let watcher = scope.spawn(|| {
            let _ = until(|| {
                let mut recorded = false;
                board.history().read_after(0, |_, _| recorded = true);
                recorded
            });
            go.store(true, Ordering::Release);
        });
        let launched = host.prepare_all(
            &spawner,
            &scheduler.task_opener(),
            &|_| true,
            &mut |_| PrepareInputs::new(Arc::clone(&commands), FactSet::default(), clock),
            &mut |_| {},
        );
        let _ = watcher.join();
        launched
    });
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
/// code of the refusal itself, whatever the length of the name of its module: the change it
/// records — `module.stopped` — says the head of that code, not of a code that wraps it in a
/// message; the module stays off, never prepared.
#[test]
fn a_launch_refusal_says_the_code_of_the_scheduler() -> Outcome {
    let scheduler = scheduler_refusing_preparations()?;
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_LONG], DIRECTORY, values(), clock)?;
    let commands = Arc::new(board_registry(&host, DIRECTORY)?);
    host.attach_commands(Arc::clone(&commands));
    let mut heard = Heard::of(&commands, &["module.stopped"])?;
    let launched = host.prepare_all(
        &scheduler.job_spawner(),
        &scheduler.task_opener(),
        &|_| true,
        &mut |_| PrepareInputs::new(Arc::clone(&commands), FactSet::default(), clock),
        &mut |_| {},
    );
    assert_eq!(
        launched.err().map(|error| error.code),
        Some(codes::STEP_FAILED)
    );
    let said: Vec<u64> = heard
        .said(&commands)
        .iter()
        .map(|(_, words)| words[5])
        .collect();
    assert_eq!(
        said,
        [head_of(t3dd_tasks::codes::BLOCKING_WITHOUT_WORKER.as_str())]
    );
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

//! The launch of the host when the scheduler refuses a preparation in the middle of a rank: the
//! preparations of that rank already posted are awaited, each to its own outcome, and nothing
//! of the launch stays prepared or running.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::common::{
    DIRECTORY, Log, Outcome, Step, Witness, commands, present, scheduler, until, values, witness,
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
    Ok(())
}

//! The launch of the host when the scheduler refuses a preparation in the middle of a rank: the
//! preparations of that rank already posted are awaited, each to its own outcome, and nothing
//! of the launch stays prepared or running; the switch-on refused fails with the code of the
//! refusal itself.

use std::sync::Arc;

use super::common::{
    DIRECTORY, Heard, Log, Outcome, Step, Witness, board_registry, closed, commands, head_of,
    hold_job_places, prepare_every, present, scheduler, scheduler_refusing_preparations, until,
    values, witness,
};
use t3dd_base::MonotonicClock;
use t3dd_module::{ModuleHost, ModuleState, PresentModule, codes};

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
        let launched = prepare_every(&mut host, &scheduler, &commands, clock);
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
    let launched = prepare_every(&mut host, &scheduler, &commands, clock);
    assert_eq!(
        launched.err().map(|error| error.code),
        Some(codes::STEP_FAILED)
    );
    let refused = head_of(t3dd_tasks::codes::BLOCKING_WITHOUT_WORKER.as_str());
    let said: Vec<(usize, u64, u64)> = heard
        .said(&commands)
        .iter()
        .map(|(topic, words)| match topic {
            // `module.start_failed`: the invocation, then the code.
            0 => (0, words[2], words[3]),
            // `module.stopped`: the code last.
            _ => (1, 0, words[5]),
        })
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

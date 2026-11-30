//! A preparation the scheduler refuses while the host runs: the switch-on fails with the code
//! of the refusal itself, as at the launch, whatever the length of the name of its module.

use super::common::{
    Heard, Log, Outcome, Step, TRACK, Witness, ask, closed, head_of, history, present, said_host,
    scheduler_refusing_preparations, serve, witness, world,
};
use t3dd_module::{ChangeCause, ModuleState, PresentModule, ServiceContext};

static LONG_LOG: Log = Log::new();
static LONG: Witness = witness(
    "a_module_refused_while_the_host_runs_with_a_long_name",
    &LONG_LOG,
);
static P_LONG: PresentModule = present(
    "a_module_refused_while_the_host_runs_with_a_long_name",
    &[],
    &LONG,
);

/// The invocation that asks the module on.
const ASKED_BY: u64 = 61;

/// `module.enable` while the scheduler refuses the job of the preparation: `module.start_failed`
/// says the invocation and the code of the scheduler, and the change recorded — `module.stopped`,
/// a failure — says that code too, not a code that wraps it in a message.
#[test]
fn a_preparation_refused_while_running_says_the_code_of_the_scheduler() -> Outcome {
    let scheduler = scheduler_refusing_preparations()?;
    let name = "a_module_refused_while_the_host_runs_with_a_long_name";
    let (mut host, commands) = said_host(&[&P_LONG], false, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.start_failed", "module.stopped"])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let place = u32::try_from(host.board().place_of(name).ok_or("the module")?)?;
    ask(&host, name, true, ASKED_BY)?;
    let report = serve(&mut host, &mut ctx);
    assert_eq!(report.failed, 1, "{report:?}");
    assert_eq!(host.board().state_of(name), Some(ModuleState::Off));
    let refused = head_of(t3dd_tasks::codes::BLOCKING_WITHOUT_WORKER.as_str());
    let said = heard.said(&commands);
    // `module.start_failed`: the invocation, then the code; `module.stopped`: the code last.
    let failed: Vec<[u64; 2]> = said
        .iter()
        .filter(|(topic, _)| *topic == 0)
        .map(|(_, words)| [words[2], words[3]])
        .collect();
    let stopped: Vec<u64> = said
        .iter()
        .filter(|(topic, _)| *topic == 1)
        .map(|(_, words)| words[5])
        .collect();
    assert_eq!(failed, [[ASKED_BY, refused]], "{said:?}");
    assert_eq!(stopped, [refused], "{said:?}");
    assert_eq!(history(&host), [(place, ChangeCause::Failure)]);
    assert!(LONG_LOG.of(Step::Prepare).is_empty());
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

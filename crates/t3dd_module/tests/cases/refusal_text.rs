//! The text `module.status` gives the code of the last refusal of graphs: found among the codes
//! of the graphs and of the participants of the scheduler too, where such a refusal most often
//! comes from.

use super::common::{Bench, Log, Witness, board_registry, present, result, witness};
use t3dd_base::test_support::Outcome;
use t3dd_base::{ErrorCode, NO_MODULES};
use t3dd_module::PresentModule;
use t3dd_module::commands::HostStatus;
use t3dd_module::commands::ModuleStatusCommand;

static REFUSED_LOG: Log = Log::new();
static REFUSED: Witness = witness("refused_graphs", &REFUSED_LOG);
static P_REFUSED: PresentModule = present("refused_graphs", &[], &REFUSED);

/// A refusal of graphs with a code of the graphs of the scheduler, then one with a code of its
/// participants: `module.status` says each in full.
#[test]
fn a_refusal_by_the_scheduler_is_said_in_full() -> Outcome {
    let mut bench = Bench::prepared(&[&P_REFUSED], false)?;
    let registry = board_registry(&bench.host, NO_MODULES)?;
    let refusals: [(u64, ErrorCode); 2] = [
        (2, t3dd_tasks::graph_codes::GRAPH_CYCLE),
        (3, t3dd_tasks::codes::BLOCKING_WITHOUT_WORKER),
    ];
    for (generation, code) in refusals {
        bench.host.graphs_refused(generation, code);
        let status: HostStatus = result(&registry, ModuleStatusCommand::NAME, "{}")?;
        assert_eq!(
            (status.refused_generation, status.refused_code.as_str()),
            (generation, code.as_str())
        );
    }
    drop(registry);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

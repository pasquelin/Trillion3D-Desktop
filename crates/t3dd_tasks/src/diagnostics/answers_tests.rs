//! The answers that flatten a reading of the scheduler (`ordonnanceur.md` amendment 69) keep the
//! form they had when they wrote every field themselves: the same schema, documentation
//! included, the same fingerprint, the same JSON for the same value. Each form written before
//! is kept here as it was, its stable name and its texts included.

use t3dd_command::test_support::written_as_before;

use super::{LaneEntry, NodeEntry};
use crate::graph::NodeActivity;
use crate::lane::LaneActivity;

/// A node of a graph, as `task.graph.get` gave it before.
#[t3dd_command::command_result]
#[reflect(name = "task.graph_node", default)]
#[derive(Clone, Debug, Default, PartialEq)]
struct NodeEntryBefore {
    /// Its rank.
    rank: u32,
    /// Its name.
    #[reflect(trusted)]
    name: String,
    /// Its module.
    #[reflect(trusted)]
    module: String,
    /// `parallel`, `exclusive` or `milestone`.
    #[reflect(trusted)]
    kind: String,
    /// Its band.
    #[reflect(trusted)]
    band: String,
    /// `system` or `template`.
    #[reflect(trusted)]
    origin: String,
    /// `required` or `free`.
    #[reflect(trusted)]
    determinism: String,
    /// Its GPU version, declared and never chosen in this version.
    gpu_variant: Option<u32>,
    /// The keys it reads.
    reads: Vec<u32>,
    /// The keys it writes.
    writes: Vec<u32>,
    /// Its successors, by rank.
    successors: Vec<u32>,
    /// The blocks of the plan the node last kept: 0 with no plan, or for a node that is not
    /// parallel. See `task.graph.get` for when a plan is kept.
    plan_blocks: u32,
    /// The rows of the plan the node last kept, when it gave them: absent with no plan.
    plan_rows: Option<u32>,
    /// The blocks of a batch in the plan the node last kept: 0 with no plan.
    batch_blocks: u32,
    /// The batches it ran in the last run ended.
    last_batches: u32,
    /// Its time in the last run ended, in nanoseconds: its batches, or its exclusive run,
    /// summed; 0 when it did not run in it (suspended, switched off, absent, its plan
    /// empty); none when `task.node_timing` was off at the start of that run.
    last_run_ns: Option<u64>,
    /// The cost learnt per row, in nanoseconds; 0: not learnt.
    cost_per_row_ns: f64,
    /// The batches past their budget.
    overruns: u32,
    /// The longest of them, in nanoseconds.
    longest_ns: u64,
    /// Whether it is suspended after a panic.
    suspended: bool,
    /// Whether it is switched off: it plans nothing until it is switched on.
    switched_off: bool,
    /// The steps it ran in, over the runs of the graph ended since it was compiled.
    runs: u64,
    /// The steps of those runs it did not run in (held, its module absent, its plan nothing,
    /// its bound thread gone, its task refused or its input taken before it ran, its run
    /// failed or ended before it).
    skips: u64,
    /// Its time summed over the runs ended it ran in timed, in nanoseconds; none until the
    /// first of them.
    total_ns: Option<u64>,
}

/// A lane, as `task.lane.list` gave it before.
#[t3dd_command::command_result]
#[reflect(name = "task.lane", default)]
#[derive(Clone, Debug, Default, PartialEq)]
struct LaneEntryBefore {
    /// Its name.
    #[reflect(trusted)]
    name: String,
    /// Its band.
    #[reflect(trusted)]
    band: String,
    /// The most of its elements that run together.
    max_concurrent: u32,
    /// The places taken now.
    active: u32,
    /// The elements that wait, the head stopped included.
    waiting: u64,
    /// Whether its head waits for a prerequisite.
    stopped: bool,
    /// The elements dropped at the closes of the lanes of its case, since start.
    dropped: u64,
    /// The elements lost to a panic since start: the element whose call panicked, or a head a
    /// drain could not keep.
    lost: u64,
}

#[test]
fn a_node_is_answered_as_before() -> Result<(), String> {
    let now = NodeEntry {
        rank: 3,
        name: "physics.step".to_owned(),
        module: "physics".to_owned(),
        kind: "parallel".to_owned(),
        band: "frame".to_owned(),
        origin: "system".to_owned(),
        determinism: "required".to_owned(),
        gpu_variant: Some(2),
        reads: vec![1, 4],
        writes: vec![7],
        successors: vec![5, 6],
        activity: NodeActivity {
            plan_blocks: 8,
            plan_rows: Some(800),
            batch_blocks: 2,
            last_batches: 4,
            last_run_ns: Some(12_345),
            cost_per_row_ns: 1.5,
            overruns: 1,
            longest_ns: 9_000,
            suspended: true,
            switched_off: false,
            runs: 40,
            skips: 2,
            total_ns: None,
        },
    };
    let before = NodeEntryBefore {
        rank: 3,
        name: "physics.step".to_owned(),
        module: "physics".to_owned(),
        kind: "parallel".to_owned(),
        band: "frame".to_owned(),
        origin: "system".to_owned(),
        determinism: "required".to_owned(),
        gpu_variant: Some(2),
        reads: vec![1, 4],
        writes: vec![7],
        successors: vec![5, 6],
        plan_blocks: 8,
        plan_rows: Some(800),
        batch_blocks: 2,
        last_batches: 4,
        last_run_ns: Some(12_345),
        cost_per_row_ns: 1.5,
        overruns: 1,
        longest_ns: 9_000,
        suspended: true,
        switched_off: false,
        runs: 40,
        skips: 2,
        total_ns: None,
    };
    written_as_before(&now, &before, true)?;
    written_as_before(&NodeEntry::default(), &NodeEntryBefore::default(), true)
}

#[test]
fn a_lane_is_answered_as_before() -> Result<(), String> {
    let now = LaneEntry {
        name: "audio.mix".to_owned(),
        band: "service".to_owned(),
        activity: LaneActivity {
            max_concurrent: 2,
            active: 1,
            waiting: 5,
            stopped: true,
            dropped: 3,
            lost: 1,
        },
    };
    let before = LaneEntryBefore {
        name: "audio.mix".to_owned(),
        band: "service".to_owned(),
        max_concurrent: 2,
        active: 1,
        waiting: 5,
        stopped: true,
        dropped: 3,
        lost: 1,
    };
    written_as_before(&now, &before, true)?;
    written_as_before(&LaneEntry::default(), &LaneEntryBefore::default(), true)
}

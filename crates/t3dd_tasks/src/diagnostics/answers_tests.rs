//! The answers that flatten a reading of the scheduler (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) keep the
//! form they had when they wrote every field themselves: the same schema, documentation
//! included, the same fingerprint, the same JSON for the same values. Each form is kept in
//! `forms/`: the form of the structures as `develop` held them at `c1b2614e5`, before the
//! readings were flattened, passed through the `form_of` of this branch, for the values below
//! and the default value.

use t3dd_command::test_support::written_as_kept;

use super::{LaneEntry, NodeEntry};
use crate::graph::NodeActivity;
use crate::lane::LaneActivity;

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
    written_as_kept(
        &[&now, &NodeEntry::default()],
        include_str!("forms/task.graph_node.json"),
        &[],
    )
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
    written_as_kept(
        &[&now, &LaneEntry::default()],
        include_str!("forms/task.lane.json"),
        &[],
    )
}

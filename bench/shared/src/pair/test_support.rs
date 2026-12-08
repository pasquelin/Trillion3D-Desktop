//! What the tests of the benches of two builds share, written once (the reading and the
//! decision of `bench/ordonnanceur` and `bench/gpu-plan`, and those of this frame): the launches
//! of a path `one-shot` drawn from a deterministic rule, their lots, a control passed, a net loss.
//! Behind the two barriers of the test aids (docs/regles/07-conventions-rust.md): the option
//! `test-support`, which a bench asks in its `[dev-dependencies]` only, and the debug assertions,
//! which no build of a measure has.

use serde_json::{Value, json};

use super::{Build, Control, Launch};

/// Fixed (test): the step of the clock of the machine of the moment, 24 MHz.
pub const STEP: f64 = 41.67;
/// Fixed (test): N, the fires of a lot.
pub const FIRES: u64 = 1000;
/// Fixed (test): the launches of each build.
pub const EXECUTIONS: u64 = 10;
/// Fixed (test): the middle of the lots, in ns per fire.
pub const MIDDLE: f64 = 30.0;
/// Fixed (test): the step between the ten levels of the middle of the lots: an
/// interquartile range of all the lots of five of them.
pub const LEVEL: f64 = 1e-5;
/// Fixed (test): the most a lot of the tail is lengthened by, a share of the middle: 2 %.
pub const MOST_TAIL: f64 = 0.02;

/// A launch of `build` that played `one-shot` with `values`, refused or not.
pub fn launch(rank: u64, build: Build, values: &[f64], refused: bool) -> Launch {
    Launch {
        rank,
        build,
        output: json!({ "result": {
            "clock_step_ns": STEP,
            "paths": [{
                "path": "one-shot",
                "units_per_lot": FIRES,
                "resolution_ns": STEP,
                "values": values,
                "refused": if refused { json!({ "lot": 0, "expected": FIRES, "counted": FIRES - 1 }) } else { Value::Null },
                "table": {},
                "scheduler_config": format!("{} build", build.name()),
            }],
        }}),
        not_at_rest: Vec::new(),
    }
}

/// The 100 lots of one launch: the middle at `around`, on ten levels; the last lot, 1 % of
/// them, lengthened by the share `tail` of the middle (none at 0).
pub fn lots(around: f64, tail: f64) -> Vec<f64> {
    (0..100)
        .map(|i| {
            if i == 99 {
                around * (1.0 + tail)
            } else {
                around + f64::from(i % 10) * LEVEL
            }
        })
        .collect()
}

/// The launches of a run, the two builds in turn: launch `e` of the head plays
/// `head(e)`, launch `e` of the reference `reference(e)`.
pub fn run(head: impl Fn(u64) -> Vec<f64>, reference: impl Fn(u64) -> Vec<f64>) -> Vec<Launch> {
    (0..EXECUTIONS)
        .flat_map(|e| {
            [
                launch(2 * e, Build::Reference, &reference(e), false),
                launch(2 * e + 1, Build::Head, &head(e), false),
            ]
        })
        .collect()
}

/// The share execution `e` lengthens its tail by, from 0 to `MOST_TAIL`, `shift` tenths of
/// the range further: the same deterministic rule, a different share in each execution.
pub fn tail_share(e: u64, shift: u64) -> f64 {
    MOST_TAIL * (e + shift) as f64 / EXECUTIONS as f64
}

/// A control read and passed, kept as nothing: what a measure that may decide holds.
pub fn passed() -> Control {
    Control::Passed {
        file: "control.json".to_owned(),
        kept: Value::Null,
    }
}

/// The net loss the measures of these tests read: issue 2 when a control serves.
pub fn loss() -> Vec<Launch> {
    run(
        |e| lots(MIDDLE + 1.0, tail_share(e, 0)),
        |e| lots(MIDDLE, tail_share(e, 0)),
    )
}

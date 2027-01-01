//! The settings of the bench: each one a variable with a default, read and checked before the lock
//! and the build (README.md, « Réglages »). The machine side's own settings are `bench-runner`'s.

use bench_runner::{Stop, mode_setting, whole_setting};
use serde_json::{Value, json};

use crate::fields;

/// Setting default (bench.demarrage.runs): 20 rounds, a start being short and its spread wide.
/// Read from `T3DD_DEMARRAGE_RUNS`.
pub const DEFAULT_RUNS: u64 = 20;
/// Setting default (bench.demarrage.runs): one in a trial.
pub const TRIAL_RUNS: u64 = 1;
/// Setting default (bench.demarrage.wait_limit_ms): a minute, past the longest measure of the
/// copies. Read from `T3DD_DEMARRAGE_WAIT_LIMIT_MS`.
pub const DEFAULT_WAIT_LIMIT_MS: u64 = 60_000;
/// Setting default (bench.demarrage.calls): the calls of the stopwatch of a sample, long before the
/// step of the clock. Read from `T3DD_DEMARRAGE_CALLS`.
pub const DEFAULT_CALLS: u64 = 1_000_000;
/// Setting default (bench.demarrage.calls): ten thousand in a trial.
pub const TRIAL_CALLS: u64 = 10_000;
/// Setting default (bench.demarrage.samples): the samples of each way of calling the stopwatch,
/// in a run. Read from `T3DD_DEMARRAGE_SAMPLES`.
pub const DEFAULT_SAMPLES: u64 = 11;
/// Setting default (bench.demarrage.seed): the seed of the order of the launches. Read from
/// `T3DD_DEMARRAGE_SEED`.
pub const DEFAULT_SEED: u64 = 20_270_101;
/// Setting default (bench.demarrage.budget_ms): 20 ms, the budget of the start on the machine of
/// measure of the moment (Q-7). Read from `T3DD_DEMARRAGE_BUDGET_MS`.
pub const DEFAULT_BUDGET_MS: u64 = 20;

/// The setting: the rounds.
pub const RUNS: &str = "runs";
/// The setting: the seed of the order of the launches.
pub const SEED: &str = "seed";
/// The setting: the budget of the start, in milliseconds.
pub const BUDGET_MS: &str = "budget_ms";

/// The settings of a measure, or of a trial.
pub fn read(trial: bool) -> Result<Value, Stop> {
    Ok(json!({
        RUNS: mode_setting("T3DD_DEMARRAGE_RUNS", trial, DEFAULT_RUNS, TRIAL_RUNS, 1)?,
        fields::WAIT_LIMIT_MS: whole_setting(
            "T3DD_DEMARRAGE_WAIT_LIMIT_MS", DEFAULT_WAIT_LIMIT_MS, 1,
        )?,
        fields::CALLS: mode_setting(
            "T3DD_DEMARRAGE_CALLS", trial, DEFAULT_CALLS, TRIAL_CALLS, 1,
        )?,
        fields::SAMPLES: whole_setting("T3DD_DEMARRAGE_SAMPLES", DEFAULT_SAMPLES, 1)?,
        SEED: whole_setting("T3DD_DEMARRAGE_SEED", DEFAULT_SEED, 0)?,
        BUDGET_MS: whole_setting("T3DD_DEMARRAGE_BUDGET_MS", DEFAULT_BUDGET_MS, 1)?,
    }))
}

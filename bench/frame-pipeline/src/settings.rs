//! The settings of the bench: each one a variable with a default, read and checked before the lock
//! and the build (README.md, « Réglages »). Those of the machine side are `bench-runner`'s.

use bench_runner::{Stop, least_in, least_samples, whole_setting};
use serde_json::{Value, json};

use crate::fields;

/// Setting default (bench.frame_pipeline.rounds): 2000 rounds, enough for a median and a 95th
/// percentile read on a hundred values. Read from `T3DD_FRAME_PIPELINE_ROUNDS`.
pub const ROUNDS_DEFAULT: u64 = 2000;

/// Setting default (bench.frame_pipeline.warmup_rounds): 200 rounds not kept, the caches filled and
/// the lists of the scheduler at their size. Read from `T3DD_FRAME_PIPELINE_WARMUP_ROUNDS`.
pub const WARMUP_ROUNDS_DEFAULT: u64 = 200;

/// Setting bound (bench.frame_pipeline.warmup_rounds): one round at least: the first exchange of a
/// process allocates what the next ones find.
pub const WARMUP_ROUNDS_LEAST: u64 = 1;

/// Setting default (bench.frame_pipeline.nodes): 32 nodes in the graph of an image, by reasoning:
/// the order of the passes of a whole image. Read from `T3DD_FRAME_PIPELINE_NODES`.
pub const NODES_DEFAULT: u64 = 32;

/// Setting bound (bench.frame_pipeline.nodes): one node at least; a graph has one.
pub const NODES_LEAST: u64 = 1;

/// Setting default (bench.frame_pipeline.seed): the seed of the order of the kinds in a round: the
/// date the bench was written, any value would do. Read from `T3DD_FRAME_PIPELINE_SEED`.
pub const SEED_DEFAULT: u64 = 20_261_230;

/// Setting default (bench.frame_pipeline.exchange_most_ns): 10 µs, the budget of F1.11. Read from
/// `T3DD_FRAME_PIPELINE_EXCHANGE_MOST_NS`.
pub const EXCHANGE_MOST_NS_DEFAULT: u64 = 10_000;

/// The settings of a run.
#[derive(Debug, Clone, Copy)]
pub struct Settings {
    rounds: u64,
    warmup_rounds: u64,
    nodes: u64,
    seed: u64,
    /// The most an exchange may delay its cycle, in nanoseconds.
    pub exchange_most_ns: u64,
}

impl Settings {
    /// What the measured program reads.
    pub fn params(&self) -> Value {
        json!({
            fields::ROUNDS: self.rounds,
            fields::WARMUP_ROUNDS: self.warmup_rounds,
            fields::NODES: self.nodes,
            fields::SEED: self.seed,
        })
    }

    /// The settings as the result writes them.
    pub fn written(&self) -> Value {
        let mut written = self.params();
        written["exchange_most_ns"] = json!(self.exchange_most_ns);
        written
    }

    /// What names a result made with other settings than the defaults that change its figures.
    pub fn variant(&self) -> Vec<String> {
        [("nodes", self.nodes, NODES_DEFAULT)]
            .into_iter()
            .filter(|(_, value, default)| value != default)
            .map(|(name, value, _)| format!("{name}{value}"))
            .collect()
    }
}

/// Every setting, its default when unset; a trial lowers the least rounds to one.
pub fn read(trial: bool) -> Result<Settings, Stop> {
    Ok(Settings {
        rounds: whole_setting(
            "T3DD_FRAME_PIPELINE_ROUNDS",
            ROUNDS_DEFAULT,
            least_samples(trial),
        )?,
        warmup_rounds: whole_setting(
            "T3DD_FRAME_PIPELINE_WARMUP_ROUNDS",
            WARMUP_ROUNDS_DEFAULT,
            least_in(trial, WARMUP_ROUNDS_LEAST),
        )?,
        nodes: whole_setting("T3DD_FRAME_PIPELINE_NODES", NODES_DEFAULT, NODES_LEAST)?,
        seed: whole_setting("T3DD_FRAME_PIPELINE_SEED", SEED_DEFAULT, 0)?,
        exchange_most_ns: whole_setting(
            "T3DD_FRAME_PIPELINE_EXCHANGE_MOST_NS",
            EXCHANGE_MOST_NS_DEFAULT,
            1,
        )?,
    })
}

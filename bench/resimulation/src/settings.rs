//! The settings of the bench: each one a variable with a default, read and checked before the lock
//! and the build (README.md, « Réglages »). Those of the machine side are `bench-runner`'s.

use bench_runner::{Stop, least_in, least_samples, whole_setting};
use serde_json::{Value, json};

use crate::fields;

/// Setting default (bench.resimulation.rounds): 400 rounds, enough for a 95th percentile read on
/// twenty values. Read from `T3DD_RESIMULATION_ROUNDS`.
pub const ROUNDS_DEFAULT: u64 = 400;

/// Setting default (bench.resimulation.warmup_rounds): 40 rounds not kept: the caches filled, and
/// what a step costs known, which decides how a burst is spread. Read from
/// `T3DD_RESIMULATION_WARMUP_ROUNDS`.
pub const WARMUP_ROUNDS_DEFAULT: u64 = 40;

/// Setting bound (bench.resimulation.warmup_rounds): one round at least: the first burst leaves whole,
/// its cost not known.
pub const WARMUP_ROUNDS_LEAST: u64 = 1;

/// Setting default (bench.resimulation.entities): the 100 000 entities of the spec. Read from
/// `T3DD_RESIMULATION_ENTITIES`.
pub const ENTITIES_DEFAULT: u64 = 100_000;

/// Setting default (bench.resimulation.predicted_small): the 2 000 predicted entities of the spec, the
/// set the rule judges. Read from `T3DD_RESIMULATION_PREDICTED_SMALL`.
pub const PREDICTED_SMALL_DEFAULT: u64 = 2_000;

/// Setting default (bench.resimulation.predicted_large): the 20 000 predicted entities of the spec.
/// Read from `T3DD_RESIMULATION_PREDICTED_LARGE`.
pub const PREDICTED_LARGE_DEFAULT: u64 = 20_000;

/// Setting default (bench.resimulation.rate_hz): the 120 steps a second of the spec. Read from
/// `T3DD_RESIMULATION_RATE_HZ`.
pub const RATE_HZ_DEFAULT: u64 = 120;

/// Setting default (bench.resimulation.workers): 0, every unit of the machine but two. Read from
/// `T3DD_RESIMULATION_WORKERS`.
pub const WORKERS_DEFAULT: u64 = 0;

/// Setting default (bench.resimulation.seed): the seed of the order of the lengths in a round: the
/// date the bench was written, any value would do. Read from `T3DD_RESIMULATION_SEED`.
pub const SEED_DEFAULT: u64 = 20_270_101;

/// Setting default (bench.resimulation.burst_most_us): 4.2 ms, half a step at 120 steps a second: the
/// target of the spec, to be confirmed by this bench. Read from `T3DD_RESIMULATION_BURST_MOST_US`.
pub const BURST_MOST_US_DEFAULT: u64 = 4_200;

/// Fixed (structure): the steps of a burst, those the spec names: one step late, a tenth of a second,
/// and the window of two tenths.
const STEPS: [u64; 3] = [1, 12, 24];

/// Fixed (structure): the sets of predicted entities measured: the small one and the large one.
const PREDICTED_SETS: usize = 2;

/// The settings of a run.
#[derive(Debug, Clone, Copy)]
pub struct Settings {
    rounds: u64,
    warmup_rounds: u64,
    entities: u64,
    predicted: [u64; PREDICTED_SETS],
    rate_hz: u64,
    workers: u64,
    seed: u64,
    /// The most the burst judged may take, in microseconds.
    pub burst_most_us: u64,
}

impl Settings {
    /// What the measured program reads.
    pub fn params(&self) -> Value {
        json!({
            fields::ROUNDS: self.rounds,
            fields::WARMUP_ROUNDS: self.warmup_rounds,
            fields::ENTITIES: self.entities,
            fields::PREDICTED: self.predicted,
            fields::STEPS: STEPS,
            fields::RATE_HZ: self.rate_hz,
            fields::WORKERS: self.workers,
            fields::SEED: self.seed,
        })
    }

    /// The settings as the result writes them.
    pub fn written(&self) -> Value {
        let mut written = self.params();
        written["burst_most_us"] = json!(self.burst_most_us);
        written
    }

    /// The case the rule judges: the predicted entities and the steps of its burst.
    pub fn judged(&self) -> (u64, u64) {
        let [small, large] = self.predicted;
        (small.min(large), STEPS.into_iter().fold(0, u64::max))
    }

    /// What names a result made with other settings than the defaults that change its figures.
    pub fn variant(&self) -> Vec<String> {
        let [small, large] = self.predicted;
        [
            ("entities", self.entities, ENTITIES_DEFAULT),
            ("small", small, PREDICTED_SMALL_DEFAULT),
            ("large", large, PREDICTED_LARGE_DEFAULT),
            ("rate", self.rate_hz, RATE_HZ_DEFAULT),
            ("workers", self.workers, WORKERS_DEFAULT),
        ]
        .into_iter()
        .filter(|(_, value, default)| value != default)
        .map(|(name, value, _)| format!("{name}{value}"))
        .collect()
    }

    /// The declared defaults.
    #[cfg(test)]
    pub fn defaults() -> Self {
        Self {
            rounds: ROUNDS_DEFAULT,
            warmup_rounds: WARMUP_ROUNDS_DEFAULT,
            entities: ENTITIES_DEFAULT,
            predicted: [PREDICTED_SMALL_DEFAULT, PREDICTED_LARGE_DEFAULT],
            rate_hz: RATE_HZ_DEFAULT,
            workers: WORKERS_DEFAULT,
            seed: SEED_DEFAULT,
            burst_most_us: BURST_MOST_US_DEFAULT,
        }
    }
}

/// Every setting, its default when unset; a trial lowers the least rounds to one.
pub fn read(trial: bool) -> Result<Settings, Stop> {
    let predicted = [
        whole_setting(
            "T3DD_RESIMULATION_PREDICTED_SMALL",
            PREDICTED_SMALL_DEFAULT,
            1,
        )?,
        whole_setting(
            "T3DD_RESIMULATION_PREDICTED_LARGE",
            PREDICTED_LARGE_DEFAULT,
            1,
        )?,
    ];
    Ok(Settings {
        rounds: whole_setting(
            "T3DD_RESIMULATION_ROUNDS",
            ROUNDS_DEFAULT,
            least_samples(trial),
        )?,
        warmup_rounds: whole_setting(
            "T3DD_RESIMULATION_WARMUP_ROUNDS",
            WARMUP_ROUNDS_DEFAULT,
            least_in(trial, WARMUP_ROUNDS_LEAST),
        )?,
        // No fewer bodies than are predicted.
        entities: whole_setting(
            "T3DD_RESIMULATION_ENTITIES",
            ENTITIES_DEFAULT,
            predicted.into_iter().fold(1, u64::max),
        )?,
        predicted,
        rate_hz: whole_setting("T3DD_RESIMULATION_RATE_HZ", RATE_HZ_DEFAULT, 1)?,
        workers: whole_setting("T3DD_RESIMULATION_WORKERS", WORKERS_DEFAULT, 0)?,
        seed: whole_setting("T3DD_RESIMULATION_SEED", SEED_DEFAULT, 0)?,
        burst_most_us: whole_setting("T3DD_RESIMULATION_BURST_MOST_US", BURST_MOST_US_DEFAULT, 1)?,
    })
}

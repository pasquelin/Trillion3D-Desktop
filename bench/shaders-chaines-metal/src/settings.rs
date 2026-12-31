//! The settings of the bench: each one a variable with a default, read and checked before the
//! lock and the build (README.md, « Réglages »). The machine side's own settings are
//! `bench-runner`'s.

use crate::fields;
use bench_runner::{Lookup, Stop, bounded_whole_setting, mode_setting, whole_setting};
use serde_json::{Value, json};

/// The public key of development of the machine, which the layer reads when it is compiled: it
/// takes the packages of this machine alone.
pub const TRUST_KEY: &str = "T3DD_GPU_SHADER_TRUST_KEY";

/// Setting default (bench.shader_chains.elements): the elements a computation writes, 2^18: a
/// buffer of 4 MiB, past the caches nearest a core of the card.
pub const DEFAULT_ELEMENTS: u64 = 1 << 18;
/// Setting bound (bench.shader_chains.elements): one group of threads at least.
pub const LEAST_ELEMENTS: u64 = 64;
/// Setting bound (bench.shader_chains.elements): 2^22, 65536 groups of 64 threads.
pub const MOST_ELEMENTS: u64 = 1 << 22;
/// Setting default (bench.shader_chains.rounds): the turns of the loops of `alu` and `memory`,
/// 64: the count the bench without the card reads the instructions of.
pub const DEFAULT_ROUNDS: u64 = 64;
/// Setting default (bench.shader_chains.lights): the lights a material reads, 32.
pub const DEFAULT_LIGHTS: u64 = 32;
/// Setting default (bench.shader_chains.dispatches): the computations of a sample, 16: enough for
/// the cost of a submission to weigh little; the result gives that cost beside.
pub const DEFAULT_DISPATCHES: u64 = 16;
/// Setting bound (bench.shader_chains.rounds): 4096, past which one sample lasts seconds; that of
/// the lights and of the computations too.
pub const MOST_TURNS: u64 = 4096;
/// Setting default (bench.shader_chains.samples): the samples kept, 101.
pub const DEFAULT_SAMPLES: u64 = 101;
/// Setting default (bench.shader_chains.samples): 3 in a trial.
pub const TRIAL_SAMPLES: u64 = 3;
/// Setting default (bench.shader_chains.warmup): the rounds set aside, 10: the clock of the card
/// rises during the first ones.
pub const DEFAULT_WARMUP: u64 = 10;
/// Setting default (bench.shader_chains.warmup): 1 in a trial.
pub const TRIAL_WARMUP: u64 = 1;
/// Setting default (bench.shader_chains.wait_limit_ms): the most a wait lasts, two minutes, the
/// deadline of a compiler of the engine.
pub const DEFAULT_WAIT_LIMIT_MS: u64 = 120_000;
/// Setting default (bench.shader_chains.seed): the day the bench was written.
pub const DEFAULT_SEED: u64 = 20_261_221;
/// Setting default (bench.shader_chains.gap_permille): the largest gap between the values of two
/// ways, in thousandths, 10: the ways reckon in the fast mode, whose last bits differ and add up
/// in a loop.
pub const DEFAULT_GAP_PERMILLE: u64 = 10;
/// Setting bound (bench.shader_chains.gap_permille): 1000, a gap as large as the value.
pub const MOST_GAP_PERMILLE: u64 = 1000;

/// Fixed (structure): the elements a light takes, its place and its colour.
const ELEMENTS_PER_LIGHT: u64 = 2;

/// The name of the setting of the gap, which the rule reads.
pub const GAP_PERMILLE: &str = "gap_permille";

/// Reads and checks every setting: refused without the key the layer must trust, read by
/// `lookup`.
pub fn read(lookup: Lookup<'_>, trial: bool) -> Result<Value, Stop> {
    if lookup(TRUST_KEY)?.is_none_or(|key| key.is_empty()) {
        return Err(Stop::Usage(format!(
            "{TRUST_KEY} is not set: the card would refuse every package; README.md gives the \
             line that sets it"
        )));
    }
    let elements = bounded_whole_setting(
        "T3DD_SHADER_CHAINS_ELEMENTS",
        DEFAULT_ELEMENTS,
        LEAST_ELEMENTS,
        MOST_ELEMENTS,
    )?;
    if elements % LEAST_ELEMENTS != 0 {
        return Err(Stop::Usage(format!(
            "T3DD_SHADER_CHAINS_ELEMENTS is a multiple of {LEAST_ELEMENTS}, not {elements}"
        )));
    }
    let turns = |name, default| bounded_whole_setting(name, default, 1, MOST_TURNS);
    Ok(json!({
        fields::ELEMENTS: elements,
        fields::ROUNDS: turns("T3DD_SHADER_CHAINS_ROUNDS", DEFAULT_ROUNDS)?,
        fields::LIGHTS: bounded_whole_setting(
            "T3DD_SHADER_CHAINS_LIGHTS", DEFAULT_LIGHTS, 1, MOST_TURNS.min(elements / ELEMENTS_PER_LIGHT),
        )?,
        fields::DISPATCHES: turns("T3DD_SHADER_CHAINS_DISPATCHES", DEFAULT_DISPATCHES)?,
        fields::SAMPLES: mode_setting(
            "T3DD_SHADER_CHAINS_SAMPLES", trial, DEFAULT_SAMPLES, TRIAL_SAMPLES, 1,
        )?,
        fields::WARMUP: mode_setting(
            "T3DD_SHADER_CHAINS_WARMUP", trial, DEFAULT_WARMUP, TRIAL_WARMUP, 0,
        )?,
        fields::WAIT_LIMIT_MS: whole_setting(
            "T3DD_SHADER_CHAINS_WAIT_LIMIT_MS", DEFAULT_WAIT_LIMIT_MS, 1,
        )?,
        fields::SEED: whole_setting("T3DD_SHADER_CHAINS_SEED", DEFAULT_SEED, 0)?,
        GAP_PERMILLE: bounded_whole_setting(
            "T3DD_SHADER_CHAINS_GAP_PERMILLE", DEFAULT_GAP_PERMILLE, 1, MOST_GAP_PERMILLE,
        )?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without the key, nothing is built. Fault: a build of minutes whose every pipeline is then
    /// refused.
    #[test]
    fn a_run_without_the_key_is_refused_at_once() {
        for given in [None, Some(String::new())] {
            let refused = read(&|_| Ok(given.clone()), true);
            assert!(matches!(refused, Err(Stop::Usage(why)) if why.contains(TRUST_KEY)));
        }
    }
}

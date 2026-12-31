//! The part « graph replaced while the conductor runs »
//! (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md, F1.11 and F1.15): in each
//! round, one cycle of each kind, in an order drawn anew: the image of a stage whose graph was
//! never replaced, the image of a stage whose graph was, and the cycle that exchanges a graph
//! before its image. The three launch one image; only the last finds a graph waiting. The conductor
//! walks its stages in their order, so the place of a stage may cost: two pairs of stages, in
//! mirrored places, play one round out of two each. The times of each pair are given beside those of
//! both, so that the cost of a place is seen.

use bench_runner::{ParamsReader, SplitMix64, clock_step_changes, clock_step_or_refusal, spread};
use serde_json::{Value, json};

use crate::fields;
use crate::rig::{Rig, Stage};

/// The times of [`fields::CYCLE_NS`] for each pair of stages alone, the first pair first: only
/// the measured program names it, the rules of the command judge the whole.
const CYCLE_NS_BY_PAIR: &str = "cycle_ns_by_pair";

/// Fixed (structure): the kinds of cycle, one of each in a round.
const KINDS: [&str; 3] = [
    fields::NEVER_REPLACED,
    fields::NONE_WAITING,
    fields::EXCHANGE,
];

/// Fixed (structure): the pairs of stages, each a stage never replaced and one replaced.
const PAIRS: usize = 2;

/// The times of the cycles of each kind, in nanoseconds.
type Times = [Vec<f64>; KINDS.len()];

/// Plays the rounds and gives the times of each kind.
pub fn run(r: &ParamsReader) -> Result<Value, String> {
    let rounds = r.whole(fields::ROUNDS)?;
    let warmup = r.whole(fields::WARMUP_ROUNDS)?;
    let tick = clock_step_or_refusal(clock_step_changes()?)?;
    let mut order = SplitMix64::new(r.whole(fields::SEED)?);
    let mut rig = Rig::start(r.whole_u32(fields::NODES)?)?;
    // The places: never, replaced, replaced, never.
    let first = rig.stage("never_first")?;
    let mut replaced = [rig.stage("replaced_second")?, rig.stage("replaced_third")?];
    let kept: [Stage; PAIRS] = [first, rig.stage("never_fourth")?];
    let mut exchanges = 0_u64;
    // Each replaced once before the rounds: `none_waiting` is an image after an exchange.
    for stage in &mut replaced {
        exchange(&mut rig, stage)?;
        exchanges += 1;
    }
    let mut taken: [Times; PAIRS] = Default::default();
    for (round, pair) in (0..warmup + rounds).zip((0..PAIRS).cycle()) {
        let (kept, replaced) = (&kept[pair], &mut replaced[pair]);
        let mut kinds: [usize; KINDS.len()] = core::array::from_fn(|i| i);
        order.shuffle(&mut kinds);
        for kind in kinds {
            let ns = match KINDS[kind] {
                fields::NEVER_REPLACED => rig.time_image(kept)?,
                fields::NONE_WAITING => rig.time_image(replaced)?,
                _ => {
                    let ns = exchange(&mut rig, replaced)?;
                    exchanges += 1;
                    ns
                }
            };
            if round >= warmup {
                taken[pair][kind].push(ns);
            }
        }
    }
    rig.stop()?;
    let by_pair: Vec<Value> = taken.iter().map(spreads).collect();
    let both: Times = core::array::from_fn(|kind| {
        taken
            .iter()
            .flat_map(|pair| pair[kind].iter().copied())
            .collect()
    });
    Ok(json!({
        fields::TICK_NS: tick,
        "exchanges": exchanges,
        fields::CYCLE_NS: spreads(&both),
        CYCLE_NS_BY_PAIR: by_pair,
    }))
}

/// The times of each kind, spread, by the name of the kind.
fn spreads(times: &Times) -> Value {
    KINDS
        .iter()
        .zip(times)
        .map(|(kind, ns)| ((*kind).to_owned(), spread(ns)))
        .collect::<serde_json::Map<String, Value>>()
        .into()
}

/// Times the cycle that exchanges a graph of `stage` before its image, in nanoseconds: the graph is
/// made and deposited off the time, as its module does.
fn exchange(rig: &mut Rig, stage: &mut Stage) -> Result<f64, String> {
    let graph = rig.graph()?;
    rig.replace(stage, graph)?;
    let ns = rig.time_image(stage)?;
    if !rig.exchanged(stage) {
        return Err("the cycle timed exchanged no graph".into());
    }
    Ok(ns)
}

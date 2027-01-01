//! The part « steps of a track played again »
//! (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/011-plan-de-tests-et-mesures.md, « rafales,
//! mesurées »): one world per count of predicted entities; in each round, one burst of each length, in
//! an order drawn anew, then one ordinary step, so that no two rounds play the same steps. A burst
//! goes back to a step kept, then plays again every step since. Its time is the one the frame loop
//! says: from the going back to the end of its last step, the spread over several lots comprised.

use bench_runner::{ParamsReader, SplitMix64, spread};
use serde_json::{Value, json};

use crate::fields;
use crate::rig::Rig;

/// The steps played by all the bursts of a case, the warm-up comprised.
const STEPS_PLAYED: &str = "steps_played";

/// Plays the rounds of each world and gives the times of each case.
pub fn run(r: &ParamsReader) -> Result<Value, String> {
    let rounds = r.whole(fields::ROUNDS)?;
    let warmup = r.whole(fields::WARMUP_ROUNDS)?;
    let entities = r.whole_u32(fields::ENTITIES)?;
    let rate_hz = r.whole_u32(fields::RATE_HZ)?;
    let whole = |value: &Value| value.as_u64();
    let predicted = r.list(fields::PREDICTED, "a whole number", whole)?;
    let lengths = r.list(fields::STEPS, "a whole number", whole)?;
    let longest = lengths.iter().copied().max().ok_or("no length of burst")?;
    let mut order = SplitMix64::new(r.whole(fields::SEED)?);
    let mut cases = Vec::new();
    let mut workers = 0;
    for marked in predicted {
        let count = u32::try_from(marked).map_err(|e| format!("{marked} entities: {e}"))?;
        let mut rig = Rig::start(r.whole_u32(fields::WORKERS)?, rate_hz, entities, count)?;
        workers = rig.workers();
        rig.keep(longest, rate_hz)?;
        // The window full before the first burst: the oldest step a burst goes back to is kept.
        rig.play(longest + 1)?;
        let mut last = longest;
        let mut taken = vec![(Vec::new(), 0_u64); lengths.len()];
        for round in 0..warmup + rounds {
            let mut ranks: Vec<usize> = (0..lengths.len()).collect();
            order.shuffle(&mut ranks);
            for rank in ranks {
                let said = rig.again(last - lengths[rank])?;
                if (said.to, said.steps) != (last, lengths[rank]) {
                    return Err(format!("a burst played other steps: {said:?}"));
                }
                taken[rank].1 += said.steps;
                if round >= warmup {
                    // Under 2⁵³ µs, centuries: exact.
                    taken[rank].0.push(said.duration_us as f64);
                }
            }
            rig.play(1)?;
            last += 1;
        }
        rig.stop()?;
        cases.extend(lengths.iter().zip(&taken).map(|(steps, (times, played))| {
            json!({
                fields::PREDICTED: marked,
                fields::STEPS: steps,
                STEPS_PLAYED: played,
                fields::BURST_US: spread(times),
            })
        }));
    }
    Ok(json!({ fields::WORKERS: workers, fields::CASES: cases }))
}

//! The rule of the measure of `memory.copy_saturation_threads` (`docs/design/frame.md` §3.9,
//! amendment 13 point 95 (e)): from the best throughput of the copies of the processor measured
//! for one thread, two, three and so on, the threads past which one more no longer gains. A
//! pure function of the throughputs: where the series of copies runs, and where its fact is
//! kept, are the measures of the machine made at start.

use t3dd_base::PERMILLE;

/// Fixed (structure): two counts of threads side by side, what a gain is read between.
const NEIGHBOURS: usize = 2;

/// The threads past which the copies stop gaining, from `throughputs`, the best throughput
/// measured with one thread, two, three and so on (in any unit, the same for all), and
/// `min_gain_permille` (`frame.publish.probe.min_gain_permille`): the first count whose next
/// gains less than that, in thousandths of its own throughput; the last count when every one
/// gains. `None` without a throughput, or when the first is zero (nothing was copied). Exact:
/// integers on 128 bits.
pub fn copy_saturation_threads(throughputs: &[u64], min_gain_permille: u32) -> Option<u32> {
    let first = *throughputs.first()?;
    if first == 0 {
        return None;
    }
    let wanted = u128::from(min_gain_permille);
    let mut best = u128::from(first);
    for (threads, pair) in (1_u32..).zip(throughputs.windows(NEIGHBOURS)) {
        let [_, next] = *pair else {
            break;
        };
        let next = u128::from(next);
        // The gain of one thread more, against the best so far: `(next − best) / best` in
        // thousandths, compared without a division.
        let gain = next.saturating_sub(best) * u128::from(PERMILLE);
        if gain < wanted * best {
            return Some(threads);
        }
        best = next;
    }
    u32::try_from(throughputs.len()).ok()
}

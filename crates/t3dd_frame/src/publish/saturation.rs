//! The rule of the measure of `memory.copy_saturation_threads` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.9):
//! from the best throughput of the copies of the processor measured for one thread, two, three
//! and so on, the threads past which one more no longer gains. A
//! pure function of the throughputs: where the series of copies runs, and where its fact is
//! kept, are the measures of the machine made at start.

use t3dd_base::PERMILLE;

/// The threads past which the copies stop gaining, from `throughputs`, the best throughput
/// measured with one thread, two, three and so on (in any unit, the same for all), and
/// `min_gain_permille` (`frame.publish.probe.min_gain_permille`): the first count whose next
/// falls, or gains less than that, in thousandths of its own throughput; the last count when
/// every one gains. A fall is never a gain, whatever the threshold. `None` without a
/// throughput, or when the first is zero (nothing was copied). Exact: integers on 128 bits.
pub fn copy_saturation_threads(throughputs: &[u64], min_gain_permille: u32) -> Option<u32> {
    let first = *throughputs.first()?;
    if first == 0 {
        return None;
    }
    let wanted = u128::from(min_gain_permille);
    let mut current = u128::from(first);
    for (threads, &next) in (1_u32..).zip(throughputs.iter().skip(1)) {
        let next = u128::from(next);
        // The gain of one thread more, against the throughput of `threads`:
        // `(next − current) / current` in thousandths, compared without a division.
        let Some(gain) = next.checked_sub(current) else {
            return Some(threads);
        };
        if gain * u128::from(PERMILLE) < wanted * current {
            return Some(threads);
        }
        current = next;
    }
    u32::try_from(throughputs.len()).ok()
}

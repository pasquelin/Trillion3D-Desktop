//! The ratio of the levels of cores, measured where the system does not give their capacity
//! (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/008-ordonnanceur-ce-que-les-mesures-de-prep-ordonn.md §3.25 point 3): every participant plays the loop of the probe
//! until a common deadline; this crate reads what they brought back, the way the bench
//! reads it (`bench/prep-ordonnanceur`, part Aprobe): the interrupted loops left out first,
//! then the durations cut in as many groups as levels, the ratio of the medians of the
//! slowest and the fastest group, kept only when they part beyond the noise. The scheduler
//! runs the participants (lot L2); nothing here starts a thread.

use t3dd_base::NanoDuration;
use t3dd_base::noise::{Gap, NoiseRule, median_and_range, noise_gap, real};
use t3dd_math::transcendental::ln;

use crate::topology::CpuTopology;

/// How the interrupted loops are told (`task.throttle.level_interrupt_factor`,
/// `task.throttle.level_least_durations`), and the slowest group told from the fastest
/// (`task.noise.*`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LevelRatioRule {
    /// Past this many times the duration expected, a loop was interrupted.
    pub interrupt_factor: f64,
    /// The fewest durations a participant must keep for its median to set the duration
    /// expected.
    pub least_durations: u32,
    /// The rule of the noise the two groups must part beyond.
    pub noise: NoiseRule,
}

/// Fixed (structure): a ratio compares two groups at least, the fastest and the slowest.
const LEAST_GROUPS: usize = 2;

/// Why the ratio is absent; every reason is kept, none overwritten by another.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LevelRatioAbsence {
    /// No participant kept `least_durations` durations: no duration is expected, no loop
    /// can be told interrupted.
    NoParticipantAtLeastDurations,
    /// A participant kept no duration: the participants do not cover every permitted core.
    ParticipantsNotCovering,
    /// The slowest group and the fastest do not part beyond the noise.
    GroupsNotParted,
    /// A batch was posed while the measure ran: it stopped (the scheduler says so).
    MeasureCut,
    /// The probe is off: nothing is measured (DEC-101).
    ProbeOff,
}

impl LevelRatioAbsence {
    /// The name of the reason, as `task.topology.get` gives it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::NoParticipantAtLeastDurations => "no_participant_at_least_durations",
            Self::ParticipantsNotCovering => "participants_not_covering",
            Self::GroupsNotParted => "groups_not_parted",
            Self::MeasureCut => "measure_cut",
            Self::ProbeOff => "probe_off",
        }
    }
}

/// What a measure of the ratio read.
#[derive(Clone, PartialEq, Debug)]
pub struct LevelRatioReading {
    /// The ratio of the median of the slowest group to that of the fastest; `None` with
    /// at least one reason in `absent`.
    pub ratio: Option<f64>,
    /// Why the ratio is absent.
    pub absent: Vec<LevelRatioAbsence>,
    /// The groups the durations were cut in.
    pub groups: u32,
    /// The durations kept, the interrupted ones left out.
    pub durations_kept: u64,
    /// The loops left out as interrupted (`task.topology.get` says it).
    pub loops_interrupted: u64,
    /// The median of the fastest group, in nanoseconds.
    pub fastest_median_ns: Option<f64>,
    /// The median of the slowest group, in nanoseconds.
    pub slowest_median_ns: Option<f64>,
}

/// Reads the ratio of the levels from the durations each participant kept,
/// `by_participant` (sorted here, in place), `levels_read` the levels the process may use
/// (`CpuTopology::levels_in_use`, not every level of the machine: a level closed to the
/// process is never met; two groups when fewer than two), `clock_resolution` the step of the clock
/// that timed them. Off the frame, after the measure: it allocates one list of the kept
/// durations.
pub fn read_level_ratio(
    by_participant: &mut [Vec<NanoDuration>],
    levels_read: u32,
    clock_resolution: NanoDuration,
    rule: &LevelRatioRule,
) -> LevelRatioReading {
    let mut reading = LevelRatioReading {
        ratio: None,
        absent: Vec::new(),
        groups: 0,
        durations_kept: 0,
        loops_interrupted: 0,
        fastest_median_ns: None,
        slowest_median_ns: None,
    };
    if by_participant.is_empty() || by_participant.iter().any(Vec::is_empty) {
        reading
            .absent
            .push(LevelRatioAbsence::ParticipantsNotCovering);
    }
    let least = usize::try_from(rule.least_durations).unwrap_or(usize::MAX);
    let mut expected: Option<f64> = None;
    // One list for every participant's durations, then for those kept.
    let mut nanos: Vec<u64> = Vec::new();
    for durations in by_participant.iter_mut() {
        durations.sort_unstable();
        if durations.len() < least {
            continue;
        }
        nanos.clear();
        nanos.extend(durations.iter().map(|d| d.0));
        if let Some((median, _)) = median_and_range(&nanos) {
            expected = Some(expected.map_or(median, |seen: f64| seen.max(median)));
        }
    }
    let Some(expected) = expected else {
        reading
            .absent
            .push(LevelRatioAbsence::NoParticipantAtLeastDurations);
        return reading;
    };
    let longest = rule.interrupt_factor * expected;
    let mut kept = nanos;
    kept.clear();
    kept.reserve(by_participant.iter().map(Vec::len).sum());
    for durations in by_participant.iter() {
        let shorter = durations.partition_point(|d| real(d.0) <= longest);
        kept.extend(durations[..shorter].iter().map(|d| d.0));
        reading.loops_interrupted += u64::try_from(durations.len() - shorter).unwrap_or(u64::MAX);
    }
    kept.sort_unstable();
    reading.durations_kept = u64::try_from(kept.len()).unwrap_or(u64::MAX);
    let groups = usize::try_from(levels_read)
        .unwrap_or(usize::MAX)
        .max(LEAST_GROUPS);
    let Some(bounds) = optimal_groups(&kept, groups) else {
        reading.absent.push(LevelRatioAbsence::GroupsNotParted);
        return reading;
    };
    reading.groups = t3dd_base::saturated_u32(bounds.len() + 1);
    let fastest = &kept[..bounds[0]];
    let slowest = &kept[bounds[bounds.len() - 1]..];
    let (Some(fast), Some(slow)) = (median_and_range(fastest), median_and_range(slowest)) else {
        reading.absent.push(LevelRatioAbsence::GroupsNotParted);
        return reading;
    };
    reading.fastest_median_ns = Some(fast.0);
    reading.slowest_median_ns = Some(slow.0);
    if noise_gap(&rule.noise, fast, slow, Some(real(clock_resolution.0))) != Gap::FirstLower {
        reading.absent.push(LevelRatioAbsence::GroupsNotParted);
    }
    if reading.absent.is_empty() {
        reading.ratio = Some(slow.0 / fast.0);
    }
    reading
}

/// The cut of `sorted` into at most `groups` contiguous groups that leaves the least
/// spread within each, on the logarithm of the values: the sum of the squared distances to
/// the mean of each group, smallest. Exact, by dynamic programming over the distinct
/// values weighted by their counts (equal values never need to be parted), with the
/// divide-and-conquer form of the recurrence, the best cut point moving forward with the end
/// of a group (the sum of squares meets the quadrangle inequality). The index where each group
/// after the first starts; `None` when fewer than two distinct values exist.
fn optimal_groups(sorted: &[u64], groups: usize) -> Option<Vec<usize>> {
    let mut distinct: Vec<(f64, u64, usize)> = Vec::new();
    for (at, &value) in sorted.iter().enumerate() {
        match distinct.last_mut() {
            Some((_, count, _)) if sorted[at - 1] == value => *count += 1,
            _ => distinct.push((ln(real(value.max(1))), 1, at)),
        }
    }
    let points = distinct.len();
    if points < LEAST_GROUPS {
        return None;
    }
    let groups = groups.min(points);
    let total: f64 = distinct.iter().map(|&(x, c, _)| x * real(c)).sum();
    let weight: f64 = distinct.iter().map(|&(_, c, _)| real(c)).sum();
    let center = total / weight;
    let mut sums = Prefix::with_capacity(points + 1);
    for &(x, count, _) in &distinct {
        sums.push(x - center, real(count));
    }
    let mut previous: Vec<f64> = (0..=points).map(|end| sums.cost(0, end)).collect();
    let mut cuts: Vec<Vec<usize>> = Vec::with_capacity(groups.saturating_sub(1));
    for group in LEAST_GROUPS..=groups {
        let mut current = vec![f64::INFINITY; points + 1];
        let mut arg = vec![0_usize; points + 1];
        let mut solver = Solver {
            sums: &sums,
            previous: &previous,
            current: &mut current,
            arg: &mut arg,
            group,
        };
        solver.solve(group, points, group - 1, points - 1);
        cuts.push(arg);
        previous = current;
    }
    let mut bounds = Vec::with_capacity(groups - 1);
    let mut end = points;
    for arg in cuts.iter().rev() {
        end = arg[end];
        bounds.push(end);
    }
    bounds.reverse();
    Some(bounds.into_iter().map(|start| distinct[start].2).collect())
}

/// The weighted sums of the points, from the first: weights, values, squares.
struct Prefix {
    weights: Vec<f64>,
    values: Vec<f64>,
    squares: Vec<f64>,
}

impl Prefix {
    fn with_capacity(capacity: usize) -> Self {
        let mut prefix = Self {
            weights: Vec::with_capacity(capacity),
            values: Vec::with_capacity(capacity),
            squares: Vec::with_capacity(capacity),
        };
        prefix.weights.push(0.0);
        prefix.values.push(0.0);
        prefix.squares.push(0.0);
        prefix
    }

    fn push(&mut self, value: f64, weight: f64) {
        let last = self.weights.len() - 1;
        self.weights.push(self.weights[last] + weight);
        self.values.push(self.values[last] + value * weight);
        self.squares
            .push(self.squares[last] + value * value * weight);
    }

    /// The spread of the points `start..end`: the sum of their squared distances to their
    /// mean.
    fn cost(&self, start: usize, end: usize) -> f64 {
        let weight = self.weights[end] - self.weights[start];
        if weight <= 0.0 {
            return 0.0;
        }
        let sum = self.values[end] - self.values[start];
        let squares = self.squares[end] - self.squares[start];
        (squares - sum * sum / weight).max(0.0)
    }
}

/// One row of the recurrence: the best spread of the first `end` points in `group` groups.
struct Solver<'a> {
    sums: &'a Prefix,
    previous: &'a [f64],
    current: &'a mut [f64],
    arg: &'a mut [usize],
    group: usize,
}

impl Solver<'_> {
    /// Fills the ends `low..=high`, whose best cut lies in `cut_low..=cut_high`.
    fn solve(&mut self, low: usize, high: usize, cut_low: usize, cut_high: usize) {
        if low > high {
            return;
        }
        let middle = low.midpoint(high);
        let first = cut_low.max(self.group - 1);
        let last = cut_high.min(middle - 1);
        let mut best = (f64::INFINITY, first);
        for cut in first..=last {
            let spread = self.previous[cut] + self.sums.cost(cut, middle);
            if spread < best.0 {
                best = (spread, cut);
            }
        }
        self.current[middle] = best.0;
        self.arg[middle] = best.1;
        if middle > low {
            self.solve(low, middle - 1, cut_low, best.1);
        }
        self.solve(middle + 1, high, best.1, cut_high);
    }
}

/// How many participants the measure takes (§3.25 point 3): one per permitted physical
/// core where the topology tells cores from hardware threads (two threads of one core would
/// slow each other and form a group that is not a level); otherwise one per permitted
/// logical processor, and `task.topology.get` says so.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LevelRatioParticipants {
    /// The participants.
    pub count: u32,
    /// Whether they are one per physical core (`false`: one per logical processor, the
    /// limit `level_ratio_hardware_threads_not_told`).
    pub per_core: bool,
}

/// The reason given when cores and hardware threads are not told apart.
pub const HARDWARE_THREADS_NOT_TOLD: &str = "level_ratio_hardware_threads_not_told";

/// The participants of the measure on `topology`.
pub fn level_ratio_participants(topology: &CpuTopology) -> LevelRatioParticipants {
    if topology.hardware_threads_told() {
        let cores: u32 = topology
            .levels()
            .iter()
            .map(|level| u32::from(level.cores_permitted))
            .sum();
        LevelRatioParticipants {
            count: cores.max(1),
            per_core: true,
        }
    } else {
        LevelRatioParticipants {
            count: topology.permitted_units().len().max(1),
            per_core: false,
        }
    }
}

/// The room each participant reserves before the start, in durations (§9, rule of
/// `task.throttle.level_least_durations`): `max(least_durations, ⌈calibration ÷ best⌉ + 1)`,
/// `best` the best duration of the loop seen at its calibration; every loop the window lets
/// the fastest play fits, and the least always does. Reserved off the frame.
pub fn level_ratio_room(
    least_durations: u32,
    calibration: NanoDuration,
    best: NanoDuration,
) -> u64 {
    let loops = calibration.0.div_ceil(best.0.max(1)).saturating_add(1);
    loops.max(u64::from(least_durations))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_groups_leave_the_least_spread() {
        let values = [100, 101, 99, 300, 302, 299, 900, 905];
        let mut sorted = values.to_vec();
        sorted.sort_unstable();
        assert_eq!(optimal_groups(&sorted, 2), Some(vec![3]));
        assert_eq!(optimal_groups(&sorted, 3), Some(vec![3, 6]));
        assert_eq!(optimal_groups(&[5, 5, 5], 2), None);
        assert_eq!(optimal_groups(&[5, 5, 9], 3), Some(vec![2]));
    }

    #[test]
    fn the_room_holds_every_loop_of_the_window() {
        // Values of the test, none of them a default: 32 durations at least, a window of
        // 10 ms, loops of 4 µs.
        assert_eq!(
            level_ratio_room(32, NanoDuration(10_000_000), NanoDuration(4_000)),
            2_501
        );
        assert_eq!(
            level_ratio_room(32, NanoDuration(1_000), NanoDuration(4_000)),
            32
        );
        assert_eq!(level_ratio_room(1, NanoDuration(10), NanoDuration(0)), 11);
        assert_eq!(LevelRatioAbsence::MeasureCut.name(), "measure_cut");
    }
}

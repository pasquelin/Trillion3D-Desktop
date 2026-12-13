//! The rule of the numbers of workers (docs/design/ordonnanceur.md §3.3): a pure function of
//! what the process may use, replayed whenever that changes; with it, the domain of each
//! worker (§3.23 point 1), the cores kept for the threads that occupy one during the frame
//! (§3.24 point 2), and how the frame workers are placed (§3.4).

use t3dd_base::noise::{real, saturated_u32_of, whole_of, whole_rounded_up};

use crate::topology::CpuTopology;
use crate::units::UnitSet;

/// The values of the rule (§3.3), each a setting of the scheduler (`task.rule.*`,
/// docs/design/ordonnanceur.md amendment 26 point 4): a rule derived from the facts reads
/// other settings too (`reglages.md` §3.3). This crate keeps none of them: the scheduler
/// passes those it resolved, and a test passes others to explore a change of the rule.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct WorkerRules {
    /// `task.rule.frame_min_share`: the least share of the units the frame family takes,
    /// whatever the shape of the machine.
    pub frame_min_share: f64,
    /// `task.rule.service_min_share`: the least share of the units the service family takes.
    pub service_min_share: f64,
    /// `task.rule.fast_level_min_capacity`: a level whose capacity is known and at least
    /// this share of the fastest level's is fast.
    pub fast_level_min_capacity: f64,
    /// `task.rule.blocking_share`: the share of the service workers that may run blocking
    /// tasks.
    pub blocking_share: f64,
    /// `task.rule.count_hardware_threads`: whether the rule counts hardware threads rather
    /// than cores.
    pub count_hardware_threads: bool,
}

/// `count` times `share`, rounded up after the tolerance of the rounding down
/// (`t3dd_base::noise::whole_rounded_up`); none for a share of none or less, or under its
/// tolerance: the floor of the service is raised to one worker after it, and the frame
/// workers are held to one at least.
fn share_rounded_up(count: u32, share: f64) -> u32 {
    saturated_u32_of(whole_rounded_up(real(u64::from(count)) * share))
}

/// `count` times `share`, rounded down.
fn share_rounded_down(count: u32, share: f64) -> u32 {
    saturated_u32_of(whole_of(real(u64::from(count)) * share))
}

/// What the rule gives on a topology.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WorkerPlan {
    /// The workers of the frame family.
    pub frame: u32,
    /// The workers of the service family.
    pub service: u32,
    /// The blocking tasks the service family may run at once.
    pub blocking: u32,
    /// Whether the plan makes more threads than units (one unit left: one frame worker and
    /// one service worker).
    pub oversubscribed: bool,
    /// The units the rule counted (`N`): cores, or threads when counted, permitted, bounded
    /// by the quota rounded up.
    pub units: u32,
    /// The units of the fast levels (`F`).
    pub fast_units: u32,
    /// The domain of each frame worker, by its index in `CpuTopology::domains`.
    pub frame_domains: Vec<u16>,
    /// The domain of each service worker.
    pub service_domains: Vec<u16>,
    /// The units a frame worker's mask holds where workers are placed: the fast levels'
    /// permitted units, the cores kept for occupying threads taken out (§3.4, §3.24).
    pub frame_units: UnitSet,
    /// The units of the cores kept for the threads that occupy a core during the frame,
    /// where the system lets a thread be placed: no frame worker is placed there.
    pub kept_free: UnitSet,
}

/// The rule of the numbers of workers (§3.3), pure: `occupying` threads declare they
/// occupy a core during the frame (§3.19). Nothing here reads the system.
pub fn plan_workers(topology: &CpuTopology, occupying: u32, rules: &WorkerRules) -> WorkerPlan {
    let counted = |cores: u16, units: u16| -> u32 {
        if rules.count_hardware_threads {
            u32::from(units)
        } else {
            u32::from(cores)
        }
    };
    let fast = fast_levels(topology, rules);
    let mut units: u32 = 0;
    let mut fast_units: u32 = 0;
    for level in topology.levels() {
        let level_units = counted(level.cores_permitted, level.units_permitted);
        units += level_units;
        if fast.contains(&level.rank) {
            fast_units += level_units;
        }
    }
    if let Some(quota) = topology.quota() {
        units = units.min(quota.whole_processors());
    }
    if let Some(bound) = topology.units_bound() {
        units = units.min(bound);
    }
    let units = units.max(1);
    let available = units.saturating_sub(occupying).max(1);
    let (frame, service) = if available == 1 {
        (1, 1)
    } else {
        let service_floor = share_rounded_up(available, rules.service_min_share).max(1);
        let frame_floor = share_rounded_up(available, rules.frame_min_share);
        // At least one frame worker, whatever shares a test passes.
        let frame_ceiling = available.saturating_sub(service_floor).max(1);
        let frame = fast_units
            .saturating_sub(occupying)
            .max(frame_floor)
            .clamp(1, frame_ceiling);
        (frame, available - frame)
    };
    let blocking = share_rounded_down(service, rules.blocking_share).max(1);
    let oversubscribed = frame + service > units.saturating_sub(occupying);
    let kept_free = kept_free_cores(topology, &fast, occupying);
    let fast_set = fast_units_set(topology, &fast);
    let mut frame_units = fast_set.difference(&kept_free);
    if frame_units.is_empty() {
        frame_units = topology.permitted_units().difference(&kept_free);
    }
    let (frame_domains, service_domains) =
        assign_domains(topology, &fast_set, &kept_free, frame, service, rules);
    WorkerPlan {
        frame,
        service,
        blocking,
        oversubscribed,
        units,
        fast_units,
        frame_domains,
        service_domains,
        frame_units,
        kept_free,
    }
}

/// The ranks of the fast levels: the fastest level in use, and every level in use whose
/// capacity is known and at least `fast_level_min_capacity` of that level's (§3.3, rule 2;
/// the capacities are relative to it). Where only names are given, the fastest level in use
/// alone: no unknown level is put to background work by the rule.
fn fast_levels(topology: &CpuTopology, rules: &WorkerRules) -> Vec<u8> {
    let fastest = topology.used_levels().next().map(|level| level.rank);
    topology
        .used_levels()
        .filter(|level| {
            Some(level.rank) == fastest
                || level
                    .capacity
                    .is_some_and(|capacity| f64::from(capacity) >= rules.fast_level_min_capacity)
        })
        .map(|level| level.rank)
        .collect()
}

/// The permitted units of the fast levels.
fn fast_units_set(topology: &CpuTopology, fast: &[u8]) -> UnitSet {
    let mut set = UnitSet::new();
    for &rank in fast {
        set.add_all(&topology.permitted_units_of_level(rank));
    }
    set
}

/// The units of the cores kept for `occupying` threads: whole cores (all their threads), the
/// last ones of the fast levels first, then the last other permitted ones; never every
/// permitted core, so that a frame worker always has somewhere to go.
fn kept_free_cores(topology: &CpuTopology, fast: &[u8], occupying: u32) -> UnitSet {
    if occupying == 0 {
        return UnitSet::new();
    }
    let permitted = topology.permitted_units();
    let mut fast_cores: Vec<u32> = Vec::new();
    let mut other_cores: Vec<u32> = Vec::new();
    for unit in topology.units() {
        if !permitted.contains(unit.os_id) {
            continue;
        }
        let cores = if fast.contains(&unit.level) {
            &mut fast_cores
        } else {
            &mut other_cores
        };
        if !cores.contains(&unit.core) {
            cores.push(unit.core);
        }
    }
    let total = fast_cores.len() + other_cores.len();
    let keep = usize::try_from(occupying)
        .unwrap_or(usize::MAX)
        .min(total.saturating_sub(1));
    let kept: Vec<u32> = fast_cores
        .iter()
        .rev()
        .chain(other_cores.iter().rev())
        .take(keep)
        .copied()
        .collect();
    topology
        .units()
        .iter()
        .filter(|unit| kept.contains(&unit.core) && permitted.contains(unit.os_id))
        .map(|unit| unit.os_id)
        .collect()
}

/// The domain of each frame worker and each service worker (§3.23 point 1): first one
/// worker for each domain that has permitted units, while workers remain (a frame worker
/// where the domain has fast units, a service worker otherwise, the other family when one
/// runs out); then the rest of each family where it is least served, in proportion to its
/// units in each domain (the fast units for the frame family; the slow units for the service
/// family, or all units on a machine of one speed). Pure and deterministic: ties go to the
/// first domain.
fn assign_domains(
    topology: &CpuTopology,
    fast_set: &UnitSet,
    kept_free: &UnitSet,
    frame: u32,
    service: u32,
    rules: &WorkerRules,
) -> (Vec<u16>, Vec<u16>) {
    let permitted = topology.permitted_units().difference(kept_free);
    let weight = |units: &UnitSet| -> u64 {
        let counted = if rules.count_hardware_threads {
            units.len()
        } else {
            cores_in(topology, units)
        };
        u64::from(counted)
    };
    let mut frame_weights = Vec::with_capacity(topology.domains().len());
    let mut slow_weights = Vec::with_capacity(topology.domains().len());
    let mut all_weights = Vec::with_capacity(topology.domains().len());
    for domain in topology.domains() {
        let units = domain.units.intersection(&permitted);
        let fast = units.intersection(fast_set);
        frame_weights.push(weight(&fast));
        slow_weights.push(weight(&units.difference(&fast)));
        all_weights.push(weight(&units));
    }
    let service_weights = if slow_weights.iter().any(|&w| w > 0) {
        slow_weights
    } else {
        all_weights.clone()
    };
    let frame_weights = if frame_weights.iter().any(|&w| w > 0) {
        frame_weights
    } else {
        all_weights.clone()
    };
    let domains = topology.domains().len();
    let mut frame_counts = vec![0_u32; domains];
    let mut service_counts = vec![0_u32; domains];
    let (mut frame_left, mut service_left) = (frame, service);
    for domain in 0..domains {
        if all_weights[domain] == 0 || frame_left + service_left == 0 {
            continue;
        }
        let wants_frame = frame_weights[domain] > 0;
        if (wants_frame && frame_left > 0) || service_left == 0 {
            frame_counts[domain] += 1;
            frame_left -= 1;
        } else {
            service_counts[domain] += 1;
            service_left -= 1;
        }
    }
    spread(&mut frame_counts, &frame_weights, frame_left);
    spread(&mut service_counts, &service_weights, service_left);
    (expand(&frame_counts), expand(&service_counts))
}

/// The cores of `units`.
fn cores_in(topology: &CpuTopology, units: &UnitSet) -> u32 {
    let mut cores: Vec<u32> = topology
        .units()
        .iter()
        .filter(|unit| units.contains(unit.os_id))
        .map(|unit| unit.core)
        .collect();
    cores.sort_unstable();
    cores.dedup();
    t3dd_base::noise::saturated_u32(cores.len())
}

/// Gives `left` more workers, one at a time, to the domain where `(count + 1) / weight` is
/// lowest: in proportion to the weights, exactly, in whole workers.
fn spread(counts: &mut [u32], weights: &[u64], left: u32) {
    for _ in 0..left {
        let mut best: Option<usize> = None;
        for (domain, &weight) in weights.iter().enumerate() {
            if weight == 0 {
                continue;
            }
            let better = match best {
                None => true,
                Some(chosen) => {
                    let mine = u64::from(counts[domain] + 1) * weights[chosen];
                    let theirs = u64::from(counts[chosen] + 1) * weight;
                    mine < theirs
                }
            };
            if better {
                best = Some(domain);
            }
        }
        // Every family has a weight somewhere: the weights of all units are its fallback.
        let Some(chosen) = best.or_else(|| (!counts.is_empty()).then_some(0)) else {
            return;
        };
        counts[chosen] += 1;
    }
}

/// The domain of each worker, workers of one domain together, in the order of the domains.
fn expand(counts: &[u32]) -> Vec<u16> {
    counts
        .iter()
        .enumerate()
        .flat_map(|(domain, &count)| {
            let domain = u16::try_from(domain).unwrap_or(u16::MAX);
            (0..count).map(move |_| domain)
        })
        .collect()
}

/// The family of system the engine runs on, for the rules that depend on it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SystemKind {
    /// macOS.
    MacOs,
    /// iOS, iPadOS, tvOS, visionOS, watchOS.
    AppleMobile,
    /// Linux.
    Linux,
    /// Android.
    Android,
    /// Windows.
    Windows,
    /// The browser.
    Web,
    /// Any other system.
    Other,
}

impl SystemKind {
    /// The system this build runs on.
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(target_vendor = "apple") {
            Self::AppleMobile
        } else if cfg!(target_os = "android") {
            Self::Android
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_family = "wasm") {
            Self::Web
        } else {
            Self::Other
        }
    }
}

/// How the frame workers are placed (`task.pin_workers`, §3.4). Its `Default` is `off`, what
/// `placement_rule` gives where it knows nothing: the value a set of settings holds before the
/// rule is read.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Placement {
    /// Not placed: the class alone steers them.
    #[default]
    Off,
    /// Each frame worker's mask is the units of the fast levels (`WorkerPlan::frame_units`).
    Level,
    /// The same preference, soft: the system may move the thread under contention; the only
    /// placement that crosses the groups of 64 processors of Windows.
    LevelSoft,
    /// One core per worker, along the domains: on a measure only, never a default.
    Core,
}

impl Placement {
    /// Fixed (structure): every placement, in the order of its rank as a setting.
    pub const ALL: [Self; 4] = [Self::Off, Self::Level, Self::LevelSoft, Self::Core];

    /// The name of the choice.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Level => "level",
            Self::LevelSoft => "level_soft",
            Self::Core => "core",
        }
    }
}

/// The derived default of `task.pin_workers` (`pin_rule`, reads `[os, cpu.levels]`): `off`
/// under macOS and the Apple systems (no pinning exists), under Android (the system moves
/// threads by load: Google's rule, §3.23 point 2), in the browser, and on a machine of one
/// level; `level` under Linux when several levels have a known capacity; `level_soft` under
/// Windows with several levels; `core` never by default.
pub fn placement_rule(system: SystemKind, topology: &CpuTopology) -> Placement {
    if topology.levels_in_use() <= 1 {
        return Placement::Off;
    }
    match system {
        SystemKind::Linux if topology.capacities_given() => Placement::Level,
        SystemKind::Windows => Placement::LevelSoft,
        _ => Placement::Off,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_round_exactly() {
        assert_eq!(share_rounded_up(5, 0.5), 3);
        assert_eq!(share_rounded_down(5, 0.5), 2);
        assert_eq!(share_rounded_up(17, 1.0 / 16.0), 2);
        assert_eq!(share_rounded_up(3, 0.0), 0);
        assert_eq!(share_rounded_up(u32::MAX, 2.0), u32::MAX);
        assert_eq!(whole_of(f64::NAN), 0);
        // A product a hair above a whole number gives that number, both ways (amendment 26
        // point 19 (e)): 50 × 0.14 is 7.000000000000001 in reals.
        assert_eq!(share_rounded_up(50, 0.14), 7);
        assert_eq!(share_rounded_down(50, 0.14), 7);
        assert_eq!(share_rounded_up(25, 0.28), 7);
        assert_eq!(share_rounded_up(100, 0.07), 7);
    }

    #[test]
    fn spreading_follows_the_weights() {
        let mut counts = vec![0, 0, 0];
        spread(&mut counts, &[2, 1, 0], 6);
        assert_eq!(counts, [4, 2, 0]);
        let mut none = vec![0];
        spread(&mut none, &[0], 2);
        assert_eq!(none, [2]);
        assert_eq!(expand(&[2, 0, 1]), [0, 0, 2]);
        assert_eq!(Placement::LevelSoft.name(), "level_soft");
    }
}

//! Where a worker is placed (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/003-ordonnanceur-architecture.md §3.4, `task.pin_workers`;
//! `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, point 10): the units each worker is given by the rule, a pure function, and
//! the call that fixes the calling thread to them. Under Linux and Android, by `rustix`
//! (`sched_setaffinity` of the calling thread); under Windows, by `gdt-cpus`, the only safe
//! interface that crosses the groups of 64 processors (soft affinity). macOS, iOS and the
//! browser fix no thread to a unit: the call says so, never silently, and the scheduler
//! keeps the refusal for `task.worker.list`. No `unsafe` here.

use t3dd_base::Placement;

use crate::rule::WorkerPlan;
use crate::topology::CpuTopology;
use crate::units::UnitSet;

/// Why a thread was not fixed to its units.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PinRefusal {
    /// The system fixes no thread to a unit here (macOS, iOS, the browser), or not in this
    /// mode (soft affinity exists under Windows only).
    UnsupportedOnPlatform,
    /// No unit to fix it to, or a unit the system cannot name.
    UnitOutOfRange,
    /// The system refused.
    SystemRefused,
}

impl PinRefusal {
    /// The name of the reason, as `task.worker.list` gives it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::UnsupportedOnPlatform => "unsupported_on_platform",
            Self::UnitOutOfRange => "unit_out_of_range",
            Self::SystemRefused => "system_refused",
        }
    }
}

/// The units a worker is placed on, and whether softly.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WorkerPlacement {
    /// The units.
    pub units: UnitSet,
    /// Soft: the system prefers them, and may move the thread under contention.
    pub soft: bool,
}

/// The units the worker of rank `rank` of its family is given (§3.4), pure: `off`, none;
/// `level` and `level_soft`, the frame workers get the units of the fast levels
/// (`WorkerPlan::frame_units`), the service workers none; `core`, one unit per worker, along
/// the domains of `plan` — the frame workers among the frame units, the service workers
/// among the other units the process may use. `None` when the rule gives no unit.
pub fn worker_placement(
    topology: &CpuTopology,
    plan: &WorkerPlan,
    placement: Placement,
    frame: bool,
    rank: usize,
) -> Option<WorkerPlacement> {
    let soft = placement == Placement::LevelSoft;
    match placement {
        Placement::Off => None,
        Placement::Level | Placement::LevelSoft => frame.then(|| WorkerPlacement {
            units: plan.frame_units.clone(),
            soft,
        }),
        Placement::Core => {
            let (pool, domains) = if frame {
                (plan.frame_units.clone(), &plan.frame_domains)
            } else {
                (
                    topology
                        .permitted_units()
                        .difference(&plan.frame_units)
                        .difference(&plan.kept_free),
                    &plan.service_domains,
                )
            };
            let unit =
                unit_in_domain(topology, &pool, domains, rank).or_else(|| pool.iter().nth(rank))?;
            Some(WorkerPlacement {
                units: UnitSet::of([unit]),
                soft: false,
            })
        }
    }
}

/// The unit of the worker of rank `rank` in its domain: the domain the plan gives it, and
/// in it the unit after those the earlier workers of the same domain took.
fn unit_in_domain(
    topology: &CpuTopology,
    pool: &UnitSet,
    domains: &[u16],
    rank: usize,
) -> Option<u16> {
    let domain = *domains.get(rank)?;
    let before = domains[..rank]
        .iter()
        .filter(|other| **other == domain)
        .count();
    let units = &topology.domains().get(usize::from(domain))?.units;
    units.intersection(pool).iter().nth(before)
}

/// Fixes the calling thread to `unit` alone.
///
/// # Errors
///
/// Why it was not: `UnsupportedOnPlatform` under macOS, iOS and the browser.
pub fn pin_current_thread(unit: u16) -> Result<(), PinRefusal> {
    place_current_thread(&WorkerPlacement {
        units: UnitSet::of([unit]),
        soft: false,
    })
}

/// Places the calling thread on `placement`. Off the frame: at the start of a worker.
///
/// # Errors
///
/// Why it was not placed; the thread runs on, where the system puts it.
pub fn place_current_thread(placement: &WorkerPlacement) -> Result<(), PinRefusal> {
    if placement.units.is_empty() {
        return Err(PinRefusal::UnitOutOfRange);
    }
    system::place(placement)
}

/// Linux and Android: the mask of the calling thread, by `rustix`.
#[cfg(any(target_os = "linux", target_os = "android"))]
mod system {
    use rustix::thread::{CpuSet, sched_setaffinity};

    use super::{PinRefusal, WorkerPlacement};

    pub(super) fn place(placement: &WorkerPlacement) -> Result<(), PinRefusal> {
        if placement.soft {
            return Err(PinRefusal::UnsupportedOnPlatform);
        }
        let mut set = CpuSet::new();
        for unit in placement.units.iter() {
            let unit = usize::from(unit);
            if unit >= CpuSet::MAX_CPU {
                return Err(PinRefusal::UnitOutOfRange);
            }
            set.set(unit);
        }
        sched_setaffinity(None, &set).map_err(|_| PinRefusal::SystemRefused)
    }
}

/// Windows: hard or soft affinity, by `gdt-cpus`.
#[cfg(target_os = "windows")]
mod system {
    use gdt_cpus::{AffinityMask, Error, set_thread_affinity, set_thread_soft_affinity};

    use super::{PinRefusal, WorkerPlacement};

    pub(super) fn place(placement: &WorkerPlacement) -> Result<(), PinRefusal> {
        let units: Vec<usize> = placement.units.iter().map(usize::from).collect();
        let mask = AffinityMask::from_cores(&units);
        let placed = if placement.soft {
            set_thread_soft_affinity(&mask)
        } else {
            set_thread_affinity(&mask)
        };
        placed.map_err(|error| match error {
            Error::Unsupported(_) => PinRefusal::UnsupportedOnPlatform,
            Error::InvalidCoreId(_) => PinRefusal::UnitOutOfRange,
            _ => PinRefusal::SystemRefused,
        })
    }
}

/// Elsewhere (macOS, iOS, the browser): no thread is fixed to a unit.
#[cfg(not(any(target_os = "linux", target_os = "android", target_os = "windows")))]
mod system {
    use super::{PinRefusal, WorkerPlacement};

    pub(super) fn place(_placement: &WorkerPlacement) -> Result<(), PinRefusal> {
        Err(PinRefusal::UnsupportedOnPlatform)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::description::{DomainDescription, LevelDescription, TopologyDescription};
    use crate::rule::{SystemKind, placement_rule, plan_workers};

    /// A machine of Linux, given: 4 fast cores of capacity 1 and 4 slow of capacity 0.4,
    /// a domain each.
    fn linux_machine() -> Option<CpuTopology> {
        let mut fast = LevelDescription::cores("Performance", 4);
        fast.capacity = Some(1.0);
        let mut slow = LevelDescription::cores("Efficiency", 4);
        slow.capacity = Some(0.4);
        let mut description = TopologyDescription::of_levels(vec![fast, slow], 64, 4_096);
        description.domains = vec![
            DomainDescription {
                units: UnitSet::range(0, 4),
                last_level_bytes: None,
                memory_node: 0,
            },
            DomainDescription {
                units: UnitSet::range(4, 4),
                last_level_bytes: None,
                memory_node: 0,
            },
        ];
        CpuTopology::from_description(&description).ok()
    }

    #[test]
    fn each_worker_gets_its_units_by_the_rule() {
        let Some(topology) = linux_machine() else {
            panic!("the test machine is a machine");
        };
        let plan = plan_workers(&topology, 0, &crate::fixture::values::workers::DESIGN_RULES);
        // Under Linux, with capacities known, the rule places on the fast level.
        assert_eq!(
            placement_rule(SystemKind::Linux, &topology),
            Placement::Level
        );
        assert_eq!(placement_rule(SystemKind::MacOs, &topology), Placement::Off);
        let level = worker_placement(&topology, &plan, Placement::Level, true, 0);
        assert_eq!(
            level.map(|placement| placement.units),
            Some(UnitSet::range(0, 4))
        );
        assert_eq!(
            worker_placement(&topology, &plan, Placement::Level, false, 0),
            None
        );
        assert_eq!(
            worker_placement(&topology, &plan, Placement::Off, true, 0),
            None
        );
        let soft = worker_placement(&topology, &plan, Placement::LevelSoft, true, 1);
        assert!(soft.is_some_and(|placement| placement.soft));
        // One unit per worker: the frame workers on the fast units, the service workers on
        // the others, each a unit of its own.
        let frame: Vec<UnitSet> = (0..plan.frame as usize)
            .filter_map(|rank| worker_placement(&topology, &plan, Placement::Core, true, rank))
            .map(|placement| placement.units)
            .collect();
        let service: Vec<UnitSet> = (0..plan.service as usize)
            .filter_map(|rank| worker_placement(&topology, &plan, Placement::Core, false, rank))
            .map(|placement| placement.units)
            .collect();
        assert_eq!(frame.len(), plan.frame as usize);
        assert_eq!(service.len(), plan.service as usize);
        let mut all = UnitSet::new();
        for units in frame.iter().chain(&service) {
            assert_eq!(units.len(), 1);
            assert!(!all.meets(units), "two workers on one unit");
            all.add_all(units);
        }
        assert!(frame.iter().all(|units| plan.frame_units.meets(units)));
        assert!(service.iter().all(|units| !plan.frame_units.meets(units)));
    }

    #[test]
    fn an_empty_placement_is_refused_and_named() {
        let empty = WorkerPlacement {
            units: UnitSet::new(),
            soft: false,
        };
        assert_eq!(
            place_current_thread(&empty),
            Err(PinRefusal::UnitOutOfRange)
        );
        assert_eq!(
            PinRefusal::UnsupportedOnPlatform.name(),
            "unsupported_on_platform"
        );
        if cfg!(target_vendor = "apple") {
            assert_eq!(
                pin_current_thread(0),
                Err(PinRefusal::UnsupportedOnPlatform)
            );
        }
    }
}

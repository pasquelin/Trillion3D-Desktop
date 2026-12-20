//! What the tests of this crate and of the crates that run on a machine given rather than read
//! share, and nothing the crate ships (docs/regles/07-conventions-rust.md, the section on the test
//! aids shared between crates; `005-ordonnanceur-de-taches/amendements/040-l-audit-du-code-de-t3dd-tasks-et-de-t3dd-topology.md` point 3).
//!
//! Exception (1) of the rule, named by `005-ordonnanceur-de-taches/amendements/040-l-audit-du-code-de-t3dd-tasks-et-de-t3dd-topology.md` point 1: the machines given
//! here are under `cfg(any(test, feature = "test-support"))` alone, without the barrier of the
//! debug assertions, because the tests of `t3dd_gpu_metal` build them under the profile
//! `bridge-alloc`, which turns the debug assertions off to count the allocations. The cores of
//! the machine given to a test ([`TEST_CORES`], `005-ordonnanceur-de-taches/amendements/080-les-curs-de-la-machine-donnee-aux-essais-ecrits-une-fois.md`) stay behind the
//! two barriers of the rule: no test built under that profile takes them; so does the energy state
//! a test gives a scheduler ([`energy_state`], `005-ordonnanceur-de-taches/amendements/082-l-etat-d-energie-qu-un-essai-donne-a-l-ordonnanceur-ecrit.md`).

use crate::{CpuTopology, LevelDescription, TopologyDescription, TopologyError};

/// Fixed (format): the cache line of a machine given to a test, in bytes. Exception (1) of the
/// rule: under the barrier of the module alone, for the profile `bridge-alloc`.
const GIVEN_LINE_BYTES: u32 = 128;

/// Fixed (format): the page of a machine given to a test, in bytes. Exception (1) of the rule:
/// under the barrier of the module alone, for the profile `bridge-alloc`.
const GIVEN_PAGE_BYTES: u32 = 16_384;

/// The label of the one level of [`CpuTopology::given_one_level`].
const ONE_LEVEL_LABEL: &str = "Performance";

// Exception (1) of the rule: under the barrier of the module alone, for the profile
// `bridge-alloc`, without debug assertions, under which the tests of `t3dd_gpu_metal` call it.
impl CpuTopology {
    /// A machine given rather than read: one level of cores per pair of `levels` (its label,
    /// its cores), the line and the page of a machine of the tests. A machine given is not a
    /// machine assumed (DEC-148): a test that wants another line or page writes its
    /// description by [`TopologyDescription::of_levels`].
    pub fn given_levels(levels: &[(&str, u16)]) -> Result<CpuTopology, TopologyError> {
        let levels = levels
            .iter()
            .map(|&(label, cores)| LevelDescription::cores(label, cores))
            .collect();
        let description =
            TopologyDescription::of_levels(levels, GIVEN_LINE_BYTES, GIVEN_PAGE_BYTES);
        CpuTopology::from_description(&description)
    }

    /// A machine given rather than read: one level of `cores` cores.
    pub fn given_one_level(cores: u16) -> Result<CpuTopology, TopologyError> {
        CpuTopology::given_levels(&[(ONE_LEVEL_LABEL, cores)])
    }
}

// Exception (1) of the rule (`005-ordonnanceur-de-taches/amendements/041-la-machine-d-une-rangee-donnee-aux-essais-qui-ne-portent.md`): under the barrier
// of the module alone, for the profile `bridge-alloc`, without debug assertions, under which the
// tests of `t3dd_gpu_metal` call it.
/// A machine given rather than read: one level of `cores` cores, for a test that cannot carry an
/// error; a description refused fails the test, saying why.
pub fn one_level_machine(cores: u16) -> CpuTopology {
    levels_machine(&[(ONE_LEVEL_LABEL, cores)])
}

// Exception (1) of the rule (`005-ordonnanceur-de-taches/amendements/045-les-aides-d-essai-de-l-ordonnanceur-telles-que-le-lot-11.md` point 6): under the barrier
// of the module alone, because `one_level_machine`, which the tests of `t3dd_gpu_metal` call under
// the profile `bridge-alloc`, takes it.
/// A machine given rather than read: one level per `(label, cores)`, for a test that cannot
/// carry an error; a description refused fails the test, saying why.
pub fn levels_machine(levels: &[(&str, u16)]) -> CpuTopology {
    CpuTopology::given_levels(levels).unwrap_or_else(|error| panic!("a test topology: {error}"))
}

/// Fixed (structure): the cores of the machine given, rather than read, to the scheduler of a
/// test (`one_level_machine`, `CpuTopology::given_one_level`): the same machine on every computer
/// (`005-ordonnanceur-de-taches/amendements/080-les-curs-de-la-machine-donnee-aux-essais-ecrits-une-fois.md`). Behind the two barriers of the rule, not under exception (1):
/// no test built under the profile `bridge-alloc` takes it.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub const TEST_CORES: u16 = 4;

/// The energy state a test gives a scheduler: not on low power unless `low_power`, at the thermal
/// level `thermal`, nothing absent (`005-ordonnanceur-de-taches/amendements/082-l-etat-d-energie-qu-un-essai-donne-a-l-ordonnanceur-ecrit.md`). Behind the two barriers of the
/// rule.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub fn energy_state(low_power: bool, thermal: crate::ThermalLevel) -> crate::EnergyState {
    crate::EnergyState {
        low_power: Some(low_power),
        thermal: Some(thermal),
        absent: Vec::new(),
    }
}

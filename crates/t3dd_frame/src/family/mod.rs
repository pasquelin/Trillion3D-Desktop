//! Families of systems with a cadence and a budget: the cadence gate, sub-steps, and the
//! quota computed for each step.
//!
//! `docs/design/frame.md` §3.16.
//!
//! - **A family** (`SystemFamily`, declared by its module) has a name of one segment, a
//!   cadence and a default budget, a fraction of the step. A name taken by another family is
//!   refused (`frame.family_duplicate`), and so is a budget out of its bounds.
//! - **The cadence.** At each step; one step in n, spread **entity by entity**
//!   (`StepQuota::is_due`: each entity at its own step of the n, a comparison per row, the
//!   divisor prepared once, the target moved at each step); at a rate of its own (the gate
//!   shut off its cadence, node 1 keeping the instant it opens next); or
//!   up to n passes per step (`SubSteps`): the template compiles the bound of n, one node per
//!   pass for each system of the family, ranked pass by pass, each pass after the one before;
//!   the n of the step is the module's setting, read again by node 1 when its copy changes,
//!   and the gate of a pass k ≥ n is shut.
//! - **The quota is the family's.** Node 1 turns the budget of the family into a count of
//!   units for the step, by the mean duration of one unit over the steps before
//!   (`frame.family.quota_weight`), and shares it, at the opening of the step, among the nodes
//!   of the family in the step (systems × passes), pass by pass, in the order of the members
//!   in a pass, one task each: never by an
//!   atomic take of the parallel nodes, whose order of arrival would change the world. What
//!   does not fit waits for the next step: the step never slows down. The quota of a step is
//!   what the history records.

mod quota;

pub(crate) use quota::{FamilyNode, FamilyNodes, FamilyReads};
pub use quota::{FamilySteps, QuotaNeed, StepQuota};

use core::num::NonZeroU32;
use core::ops::RangeInclusive;

use t3dd_base::{EngineError, NameKey, Rate, message};
use t3dd_settings::{KeyDefault, SettingSetDecl, SettingSetValue};

use crate::track::FrameError;

/// Setting bound (frame.family.*.budget_permille): the budget of a family, in thousandths of
/// the nominal step, one thousandth at least, the whole step at most; the default a module
/// declares with its family holds in it.
pub const FAMILY_BUDGET_PERMILLE: RangeInclusive<u32> = FAMILY_BUDGET_LEAST..=FAMILY_BUDGET_MOST;

/// Setting bound (frame.family.*.budget_permille): the least budget of a family, one thousandth
/// of the step.
pub const FAMILY_BUDGET_LEAST: u32 = 1;

/// Setting bound (frame.family.*.budget_permille): the most budget of a family, the whole step.
pub const FAMILY_BUDGET_MOST: u32 = 1_000;

/// Setting default (frame.family.*.budget_permille): the budget of a key whose module gave no
/// default of its own, a tenth of the step; every family of a module declares its own with
/// the family (`SystemFamily`), which the host gives its key at the freeze.
pub const FAMILY_BUDGET_DEFAULT_PERMILLE: u32 = 100;

/// The codes of the domain `frame` the families give.
pub mod codes {
    t3dd_base::error_codes! {
        /// A family of this name is already declared.
        pub FAMILY_DUPLICATE = "frame.family_duplicate";
        /// A system names a family no module declared.
        pub FAMILY_UNKNOWN = "frame.family_unknown";
        /// A family of several passes whose systems declare several phases.
        pub FAMILY_ACROSS_PHASES = "frame.family_across_phases";
    }
}

/// When the systems of a family run.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FamilyCadence {
    /// At each step.
    EveryStep,
    /// One step in n for each entity, each at its own step of the n (`StepQuota::is_due`).
    OneIn(NonZeroU32),
    /// At a rate of its own, slower than the steps: at each step its rate crosses.
    Rate(Rate),
    /// Up to n passes per step, one after the other, each over `dt / n`: the bound the graph
    /// is compiled for.
    SubSteps(NonZeroU32),
}

impl FamilyCadence {
    /// The passes the graph compiles for each step: the bound of a family of sub-steps.
    pub fn passes(self) -> u32 {
        self.pass_bound().get()
    }

    /// The passes the graph compiles for each step, never none.
    fn pass_bound(self) -> NonZeroU32 {
        match self {
            Self::SubSteps(passes) => passes,
            Self::EveryStep | Self::OneIn(_) | Self::Rate(_) => NonZeroU32::MIN,
        }
    }
}

/// Where the module of a family of sub-steps keeps its setting `n`: the set that holds it,
/// and the reading of the value in a copy of that set. Node 1 reads it again when the copy
/// changes.
#[derive(Clone, Copy)]
pub struct FamilyPasses {
    /// The set of the module that holds `n`.
    pub set: &'static SettingSetDecl,
    /// The value of `n` in a copy of the set.
    pub read: fn(&dyn SettingSetValue) -> Option<u32>,
}

impl core::fmt::Debug for FamilyPasses {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("FamilyPasses")
            .field("set", &self.set.type_name)
            .finish_non_exhaustive()
    }
}

/// A family of systems, declared by its module: its name, its cadence, the default of its
/// budget, in thousandths of the nominal step, and, for a family of sub-steps, where its
/// setting `n` is read.
#[derive(Clone, Debug)]
pub struct SystemFamily {
    /// Its name: one segment, the `<family>` of `frame.family.<family>.budget_permille`.
    pub name: NameKey,
    /// When its systems run.
    pub cadence: FamilyCadence,
    /// Its budget by default, in thousandths of the nominal step: the default its module gives
    /// the key of the family, its value, its module and the constant that gives it, written by
    /// `t3dd_settings::key_default!`.
    pub default_budget: KeyDefault,
    /// Where its setting `n` is read; `None`: the bound of its cadence at each step.
    pub passes: Option<FamilyPasses>,
}

impl SystemFamily {
    /// Its budget by default, in thousandths of the nominal step: the value of its default,
    /// which its declaration judged a whole number within `FAMILY_BUDGET_PERMILLE`.
    pub fn default_budget_permille(&self) -> Option<u32> {
        self.default_budget
            .value
            .as_unsigned()
            .and_then(|value| u32::try_from(value).ok())
            .filter(|value| FAMILY_BUDGET_PERMILLE.contains(value))
    }
}

/// The families declared, in the order of their declarations.
#[derive(Clone, Default, Debug)]
pub struct Families {
    list: Vec<SystemFamily>,
}

impl Families {
    /// No family.
    pub fn new() -> Self {
        Self::default()
    }

    /// Declares `family`, off the frame.
    ///
    /// # Errors
    ///
    /// A family of the same name is declared (`frame.family_duplicate`); its budget by default
    /// is not a whole number within `FAMILY_BUDGET_PERMILLE` (`setting.out_of_range`, the
    /// constant that gives it named).
    pub fn declare(&mut self, family: SystemFamily) -> Result<(), FrameError> {
        if self.get(family.name.as_str()).is_some() {
            return Err(EngineError::new(
                codes::FAMILY_DUPLICATE,
                message!("the family {name} is already declared", name = family.name.as_str();
                         hint = "give the family of each module a name of its own"),
            ));
        }
        if family.default_budget_permille().is_none() {
            return Err(EngineError::new(
                t3dd_settings::codes::OUT_OF_RANGE,
                message!(
                    "the budget of the family {name}, {budget} thousandths of a step, is not a whole number of {low} to {high}",
                    name = family.name.as_str(),
                    budget = family.default_budget.text,
                    low = *FAMILY_BUDGET_PERMILLE.start(),
                    high = *FAMILY_BUDGET_PERMILLE.end()
                ),
            ));
        }
        self.list.push(family);
        Ok(())
    }

    /// The family `name`.
    pub fn get(&self, name: &str) -> Option<&SystemFamily> {
        self.list.get(self.position(name)?)
    }

    /// The place of the family `name` in the order of the declarations.
    pub fn position(&self, name: &str) -> Option<usize> {
        self.list
            .iter()
            .position(|family| family.name.as_str() == name)
    }

    /// The families, in the order of their declarations.
    pub fn iter(&self) -> impl Iterator<Item = &SystemFamily> {
        self.list.iter()
    }

    /// The families declared.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Whether no family is declared.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

/// The error of a system that names a family no module declared.
pub(crate) fn unknown_family(system: &'static str, family: &'static str) -> FrameError {
    EngineError::new(
        codes::FAMILY_UNKNOWN,
        message!("the system {system} is in the family {family}, which no module declared", system = system, family = family;
                 hint = "declare the family with the module of the system"),
    )
}

/// Declares in `families` the family `name` of the tests, of `cadence` and `passes`, its budget by
/// default that of a family of `module`: the declaration the tests of the crate and its programs
/// of tests make, written once.
///
/// # Errors
///
/// As [`Families::declare`].
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub fn declare_test_family(
    families: &mut Families,
    module: t3dd_base::ModuleName,
    name: NameKey,
    cadence: FamilyCadence,
    passes: Option<FamilyPasses>,
) -> Result<(), FrameError> {
    families.declare(SystemFamily {
        name,
        cadence,
        default_budget: t3dd_settings::key_default!(module, FAMILY_BUDGET_DEFAULT_PERMILLE),
        passes,
    })
}

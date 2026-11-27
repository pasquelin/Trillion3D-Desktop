//! Families of systems with a cadence and a budget: the cadence gate, sub-steps, and the
//! quota computed for each step.
//!
//! Written by the lot frame-L3 (`docs/design/frame.md` §3.16 point 9, amendment 10 point 36).
//!
//! - **A family** (`SystemFamily`, declared by its module) has a name of one segment, a
//!   cadence and a default budget, a fraction of the step. A name taken by another family is
//!   refused (`frame.family_duplicate`).
//! - **The cadence.** At each step, one step in n (spread by the rank of each system, so that
//!   the systems of a family do not all run at the same step), at a rate of its own, or n
//!   passes per step (`SubSteps`): the template builds one node per pass for each system of
//!   the family, ranks them pass by pass and orders each pass after the one before.
//! - **The gate.** A system of a family takes a `StepQuota`: its gate, read by the plan before
//!   any version, is shut off its cadence, past the passes of the step, or when the quota of the
//!   step is zero: the node plans nothing, for one read.
//! - **The quota.** Node 1 turns the budget into a count of units for the step, by the mean
//!   duration of a unit over the steps before (`frame.family.quota_weight`): what does not fit
//!   waits for the next step. The step never slows down. The quota of a step is what the
//!   history records (frame-L6).

mod quota;
mod settings;

pub use quota::{FamilySteps, QuotaNeed, StepQuota, next_quota};
pub use settings::FrameFamilySettings;

use core::num::NonZeroU32;

use t3dd_base::{EngineError, NameKey, Rate, message};

use crate::clock::SimClock;
use crate::track::FrameError;

/// The codes of the domain `frame` the families give.
pub mod codes {
    t3dd_base::error_code!(
        /// A family of this name is already declared.
        pub FAMILY_DUPLICATE = "frame.family_duplicate"
    );
    t3dd_base::error_code!(
        /// A system names a family no module declared.
        pub FAMILY_UNKNOWN = "frame.family_unknown"
    );
}

/// When the systems of a family run.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FamilyCadence {
    /// At each step.
    EveryStep,
    /// One step in n, each system at its own phase.
    OneIn(NonZeroU32),
    /// At a rate of its own, slower than the steps: at each step its rate crosses.
    Rate(Rate),
    /// n passes per step, one after the other, each over `dt / n`.
    SubSteps(NonZeroU32),
}

impl FamilyCadence {
    /// The passes of each step.
    pub fn passes(self) -> u32 {
        match self {
            Self::SubSteps(passes) => passes.get(),
            Self::EveryStep | Self::OneIn(_) | Self::Rate(_) => 1,
        }
    }

    /// Whether the system of phase `phase` runs at the step of `clock`.
    pub fn runs_at(self, clock: SimClock, phase: u32) -> bool {
        match self {
            Self::EveryStep | Self::SubSteps(_) => true,
            Self::OneIn(every) => {
                clock.tick.0.wrapping_add(u64::from(phase)) % u64::from(every.get()) == 0
            }
            Self::Rate(rate) => rate.index_at_ns(clock.end.0) > rate.index_at_ns(clock.start.0),
        }
    }
}

/// A family of systems, declared by its module: its name, its cadence, and the default of
/// its budget, in thousandths of the nominal step.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SystemFamily {
    /// Its name: one segment, the `<family>` of `frame.family.<family>.budget_permille`.
    pub name: NameKey,
    /// When its systems run.
    pub cadence: FamilyCadence,
    /// Its budget by default, in thousandths of the nominal step.
    pub default_budget_permille: u32,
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
    /// A family of the same name is declared (`frame.family_duplicate`).
    pub fn declare(&mut self, family: SystemFamily) -> Result<(), FrameError> {
        if self.get(family.name.as_str()).is_some() {
            return Err(EngineError::new(
                codes::FAMILY_DUPLICATE,
                message!("the family {name} is already declared", name = family.name.as_str();
                         hint = "give the family of each module a name of its own"),
            ));
        }
        self.list.push(family);
        Ok(())
    }

    /// The family `name`.
    pub fn get(&self, name: &str) -> Option<&SystemFamily> {
        self.list.iter().find(|family| family.name.as_str() == name)
    }

    /// The families, in the order of their declarations.
    pub fn iter(&self) -> impl Iterator<Item = &SystemFamily> {
        self.list.iter()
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

//! What the tests of the crate and its programs of tests share, and nothing the crate ships:
//! declared by `lib.rs` under `cfg(any(test, all(feature = "test-support", debug_assertions)))`
//! (docs/regles/07-conventions-rust.md).

use t3dd_base::NameKey;

use crate::family::{
    FAMILY_BUDGET_DEFAULT_PERMILLE, Families, FamilyCadence, FamilyPasses, SystemFamily,
};
use crate::track::FrameError;

/// Declares in `families` the family `name` of the tests, of `cadence` and `passes`, its budget by
/// default that of a family of `module`: the declaration the tests of the crate and its programs
/// of tests make, written once.
///
/// # Errors
///
/// As [`Families::declare`].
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

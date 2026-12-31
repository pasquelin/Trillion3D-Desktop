//! A choice without a starting value, which the tests of the files and of the commands write in
//! lists: written once for the programs of tests that hold it.

use t3dd_reflect::Reflect;
use t3dd_settings::SettingChoice;

/// A choice without a starting value, as the scopes of the link are.
#[derive(Clone, Copy, PartialEq, Eq, Debug, SettingChoice, Reflect)]
#[reflect(name = "pick.choice")]
pub enum PickChoice {
    /// The first.
    Alpha,
    /// The second.
    Beta,
    /// The third.
    Gamma,
}

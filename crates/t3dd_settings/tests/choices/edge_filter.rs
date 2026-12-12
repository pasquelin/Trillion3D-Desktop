//! A choice of the shadows, which the tests of the derivation and of the files declare: written
//! once for the programs of tests that hold it.

use t3dd_reflect::Reflect;
use t3dd_settings::SettingChoice;

/// What a shadow looks like at its edge.
#[derive(Clone, Copy, PartialEq, Eq, Debug, SettingChoice, Reflect)]
#[reflect(name = "shadow.edge_filter")]
pub enum EdgeFilter {
    /// Hard edges.
    Hard,
    /// Soft edges, filtered.
    SoftFiltered,
    /// Edges that widen with the distance to the occluder.
    Contact,
}

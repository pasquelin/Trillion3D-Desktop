//! The setting the families read (`docs/design/frame.md` §9, `frame.family.quota_weight`),
//! declared by the lot frame-L3; frame-L6 inscribes the sets of the domain.

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

/// The settings `frame.family.*` common to every family.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.family_settings", version = 1, default)]
#[settings(domain = "frame.family", group = none)]
pub struct FrameFamilySettings {
    /// The weight of a new measure in the mean duration of a unit of work of a family, from
    /// which the quota of each step is computed.
    #[reflect(range(0.00390625..=1.0), unit = "none")]
    #[setting(default = 0.125, machine = none,
              origin = "reasoning: the weight of a new measure in the mean duration per unit, as task.cost_learning_weight; what comes out is recorded, so a replay does not depend on the machine",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the graph of the steps is compiled with it"))]
    pub quota_weight: f64,
}

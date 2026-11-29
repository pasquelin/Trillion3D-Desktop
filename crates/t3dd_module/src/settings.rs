//! The settings of the host of the modules that `t3dd_module` declares itself
//! (`docs/design/core.md` §9): read by the host from its own sets, at node S3.

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

/// The settings `module.*` of the host of the modules that this crate declares.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "module.state_settings", version = 1, default)]
#[settings(domain = "module", group = none)]
pub struct ModuleStateSettings {
    /// Margin added to the time a module's threads may take to end after its stop, before a
    /// thread still alive is reported
    #[reflect(range(1..=600000), unit = "ms")]
    #[setting(default = 1000, machine = none,
              origin = "reasoning: a thread asked to stop leaves at its next read of its stop, between two waits its module bounds itself by stop_wait; one second covers the scheduling of a loaded machine",
              sources = "project, session", writer = author, scope = global,
              takes_effect = next_boundary)]
    pub thread_stop_grace_ms: u32,
}

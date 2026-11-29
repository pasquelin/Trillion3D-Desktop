//! The settings of the host of the modules that `t3dd_module` declares itself
//! (`docs/design/core.md` §9): read by the host from its own sets, at node S3.

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

/// The settings `module.*` of the host of the modules that this crate declares.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "module.state_settings", version = 1, default)]
#[settings(domain = "module", group = none)]
pub struct ModuleStateSettings {
    /// How long a dedicated thread of a module may still run after it was asked to stop
    /// before the host says it outlived its stop: once, in the journal and by
    /// `module.stop_left_over`. A diagnostic: nothing waits for the thread, nothing joins it.
    #[reflect(range(1..=600000), unit = "ms")]
    #[setting(default = 5000, machine = none,
              origin = "reasoning: a dedicated thread reads its stop between two bounded waits, and the longest wait of a stop a design gives a thread is the close of the graphics device, gpu.device.close_wait_ms, 2 s by default; the margin tells a slow thread from a lost one",
              sources = "project, session", writer = author,
              takes_effect = next_boundary)]
    pub thread_stop_grace_ms: u32,
}

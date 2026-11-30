//! The settings of the host of the modules that `t3dd_module` declares itself
//! (`docs/design/core.md` §9): read by the host from its own sets, at node S3.

use t3dd_reflect::Reflect;
use t3dd_settings::commands::MANIFEST_ORIGIN_PREFIX;
use t3dd_settings::{KeyedSetting, SettingChoice, Settings};

/// Whether a module present is switched on at the launch of its host.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "module.initial_state_choice")]
pub enum InitialChoice {
    /// Switched on.
    #[default]
    On,
    /// Left off.
    Off,
}

impl InitialChoice {
    /// The choice of a module on, or off.
    pub const fn of(on: bool) -> Self {
        if on { Self::On } else { Self::Off }
    }

    /// Whether it says on.
    pub const fn is_on(self) -> bool {
        matches!(self, Self::On)
    }

    /// Its value, as the registry of the settings holds a choice: the rank of its variant.
    pub fn value(self) -> t3dd_settings::SettingValue {
        t3dd_settings::SettingType::to_value(&self)
    }
}

/// Fixed (format): the key of the manifest of a module that gives the default of its key of
/// `module.*.initial_state`, as the text of that default names it after its beginning.
const INITIAL_STATE_KEY: &str = " initial-state";

/// Where the default of a key of `module.*.initial_state` comes from: the key `initial-state`
/// of the manifest of its module, never a constant. Built at compile time on the beginning the
/// registry of the settings reads (`MANIFEST_ORIGIN_PREFIX`), written there only.
pub const INITIAL_STATE_ORIGIN: &str = match core::str::from_utf8(&INITIAL_STATE_ORIGIN_BYTES) {
    Ok(text) => text,
    Err(_) => panic!("the origin of the initial state is not a text"),
};

/// The bytes of `INITIAL_STATE_ORIGIN`: the beginning, then the key.
const INITIAL_STATE_ORIGIN_BYTES: [u8; MANIFEST_ORIGIN_PREFIX.len() + INITIAL_STATE_KEY.len()] =
    joined(MANIFEST_ORIGIN_PREFIX, INITIAL_STATE_KEY);

/// The bytes of `first` then those of `second`, at compile time: `N` is the sum of their
/// lengths, which the type of the result checks.
const fn joined<const N: usize>(first: &str, second: &str) -> [u8; N] {
    let mut out = [0; N];
    let (first, second) = (first.as_bytes(), second.as_bytes());
    let mut at = 0;
    while at < first.len() {
        out[at] = first[at];
        at += 1;
    }
    let mut from = 0;
    while from < second.len() {
        out[at] = second[from];
        at += 1;
        from += 1;
    }
    out
}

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

    /// Whether each module present is switched on at the launch of the host
    #[setting(default = InitialChoice::On, machine = none,
              origin = "reasoning: a module present is one the project took; each module gives the default of its key from its manifest, for the profile of the launch",
              sources = "project, session", writer = author, keys = "modules",
              name = "module.*.initial_state",
              takes_effect = reload(host, reason = "the modules on at the launch are prepared before the first image"))]
    pub initial_state: KeyedSetting<InitialChoice>,
}

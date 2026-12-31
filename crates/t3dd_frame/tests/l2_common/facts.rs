//! The facts of the machine a test world of the crate is made for, and the registry of settings
//! of the tests and its entries, written once: read by the tests of integration (`l2_common`)
//! and by the tests of the crate itself, which take this file by its path (`014-decoupage-en-lots.md` A13.87).

use t3dd_base::HostKind;
use t3dd_settings::{
    EntryValue, SettingSetDecl, SettingValue, SettingsEntry, SettingsRegistry, Source,
};

/// The rules of a test world.
pub use t3dd_ecs::test_support::test_rules;

/// A registry of settings of `sets`, each with the module that declares it.
pub fn registry_of(sets: &[(&'static str, &'static SettingSetDecl)]) -> SettingsRegistry {
    let registry = t3dd_settings::test_support::registry_of_sets(
        HostKind::Game,
        sets,
        t3dd_settings::FactSet::new(),
        None,
    );
    registry.unwrap_or_else(|error| panic!("the registry of settings of the tests: {error}"))
}

/// The entry that writes `value` to the setting named `name` (with its address, `name@track`),
/// in the session: by its text, where `t3dd_settings::test_support::session_write` takes a
/// reference.
pub fn named_session_write(name: &str, value: SettingValue) -> SettingsEntry {
    t3dd_settings::test_support::named_write(Source::Session, name, EntryValue::Value(value))
}

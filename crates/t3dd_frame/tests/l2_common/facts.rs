//! The facts of the machine a test world of the crate is made for, and the registry of settings
//! of the tests and its entries, written once: read by the tests of integration (`l2_common`)
//! and by the tests of the crate itself, which take this file by its path (amendment 13 point
//! 87).

use t3dd_base::{HostKind, HostProfile, ModuleName};
use t3dd_ecs::EcsRules;
use t3dd_settings::{
    EntryValue, SettingSetDecl, SettingTarget, SettingValue, SettingsBuilder, SettingsEntry,
    SettingsRegistry, Source, WriteRequest,
};

/// The rules of a test world.
pub fn test_rules() -> EcsRules {
    EcsRules::with_rules(t3dd_ecs::test_support::test_facts())
}

/// A registry of settings of `sets`, each with the module that declares it.
pub fn registry_of(sets: &[(&'static str, &'static SettingSetDecl)]) -> SettingsRegistry {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    for (module, set) in sets {
        if let Err(error) = builder.add_set(ModuleName(module), set) {
            panic!("a set of the tests: {error}");
        }
    }
    match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry of settings freezes: {error}"),
    }
}

/// The entry that writes `value` to `name` (with its address), in the session.
pub fn session_write(name: &str, value: SettingValue) -> SettingsEntry {
    SettingsEntry::Write(WriteRequest {
        target: SettingTarget::Name(Box::from(name)),
        value: EntryValue::Value(value),
        source: Source::Session,
        dry_run: false,
    })
}

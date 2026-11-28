//! The facts of the machine a test world of the crate is made for, and the registry of settings
//! of the tests and its entries, written once: read by the tests of integration (`l2_common`)
//! and by the tests of the crate itself, which take this file by its path (amendment 13 point
//! 87).

use t3dd_base::{HostKind, HostProfile, ModuleName};
use t3dd_ecs::{EcsFacts, EcsRules};
use t3dd_settings::{
    EntryValue, SettingSetDecl, SettingTarget, SettingValue, SettingsBuilder, SettingsEntry,
    SettingsRegistry, Source, WriteRequest,
};

/// The facts of the machine of a test world, with `l1d_bytes` of cache of first level: what
/// sizes the blocks of a query.
pub fn test_facts_with_l1d(l1d_bytes: u32) -> EcsFacts {
    EcsFacts {
        l1d_bytes: Some(l1d_bytes),
        page_bytes: 4 * 1024,
        allowed_bytes: 16 << 30,
        returns_to_system: true,
        memory_budget_bytes: 8 << 30,
        max_backlog_ticks: 16,
        step_nanos: 8_333_333,
    }
}

/// The cache of first level of the machine of a test world, unless a test sizes it.
pub const TEST_L1D_BYTES: u32 = 128 * 1024;

/// The rules of a test world.
pub fn test_rules() -> EcsRules {
    EcsRules::with_rules(test_facts_with_l1d(TEST_L1D_BYTES))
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

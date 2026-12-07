//! What the tests of the derivation share: a registry of one derived set read with a project
//! file, and the value of a setting in it.

use t3dd_base::{HostKind, HostProfile, ModuleName};
pub use t3dd_settings::test_support::effective_value as value;
use t3dd_settings::test_support::project_file;
use t3dd_settings::{DeclaredKey, SettingSetDecl, SettingValue, SettingsBuilder, SettingsRegistry};

/// A registry of a development host with the derived set `set` of `module`, each set of keys
/// of `key_sets` with its keys, and a project file that sets `values`, each by the name
/// written.
pub fn registry_with_file(
    (module, set): (&'static str, &'static SettingSetDecl),
    key_sets: &[(&'static str, &[DeclaredKey])],
    values: &[(&str, SettingValue)],
) -> SettingsRegistry {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    for (key_set, keys) in key_sets {
        builder.declare_keys(key_set, keys);
    }
    if let Err(error) = builder.add_set(ModuleName(module), set) {
        panic!("the derived set is taken: {error}");
    }
    let parsed = project_file(builder.decl_index(), values);
    builder.add_source_file(parsed);
    match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry freezes: {error}"),
    }
}

//! What the tests of the derivation share: a registry of one derived set read with a project
//! file, and the value of a setting in it.

use t3dd_base::{HostKind, HostProfile, ModuleName};
use t3dd_collections::ContentHash;
use t3dd_settings::{
    Address, DeclaredKey, EntryValue, FileLayer, FileOrigin, FilePosition, Lookup,
    ParsedSettingsFile, SettingSetDecl, SettingValue, SettingsBuilder, SettingsRegistry,
};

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
    let path = "settings/project.toml";
    let mut parsed = ParsedSettingsFile::new(FileOrigin {
        layer: FileLayer::Project,
        path: Box::from(path),
        content: ContentHash::of(path.as_bytes()),
    });
    for (line, (name, value)) in (1..).zip(values) {
        parsed.push_value(
            builder.decl_index(),
            name,
            EntryValue::Value(value.clone()),
            FilePosition { line, column: 1 },
        );
    }
    builder.add_source_file(parsed);
    match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry freezes: {error}"),
    }
}

/// The effective common value of `name`.
pub fn value(registry: &SettingsRegistry, name: &str) -> SettingValue {
    let Lookup::Found { key, .. } = registry.decl_index().lookup(name) else {
        panic!("{name} is declared");
    };
    match registry.effective(key, Address::Common) {
        Some(value) => value.clone(),
        None => panic!("{name} has a value"),
    }
}

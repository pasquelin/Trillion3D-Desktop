//! The host of the commands of the tests of the crate and their registry, and the entry of a
//! file of the project, written once: read by the tests of L3 and by the tests of the crate
//! itself, which take this file by its path (amendment 13 point 87).

use t3dd_base::{HostKind, HostProfile, SessionSeed};
use t3dd_collections::ContentHash;
use t3dd_command::{
    Capabilities, CommandSettingsValues, HostFacts, Registry, RegistryBuilder, ShippedOutput,
};
use t3dd_settings::{
    DeclIndex, EntryValue, FileLayer, FileOrigin, FilePosition, ParsedSettingsFile, SettingValue,
    SettingsEntry, SourceSnapshot, prepare_source,
};

/// The facts of the host of the tests.
pub fn test_host() -> HostFacts {
    HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0x5e),
        steps_per_second: 120,
        project_fingerprint: 0x5e7,
    }
}

/// The registry of commands of the tests: no command, the host of the tests.
pub fn test_commands() -> Registry {
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    match RegistryBuilder::new(&[], &settings, test_host()).freeze() {
        Ok(registry) => registry,
        Err(error) => panic!("the registry of commands freezes: {error}"),
    }
}

/// The entry that swaps in a file of the project holding `value` for `name`, the `made`-th
/// one: its content differs from the files before, so that it is never taken as unchanged.
pub fn project_write(
    index: &DeclIndex,
    name: &str,
    value: SettingValue,
    made: u64,
) -> SettingsEntry {
    let mut file = ParsedSettingsFile::new(FileOrigin {
        layer: FileLayer::Project,
        path: Box::from("settings/project.toml"),
        content: ContentHash::of(&made.to_le_bytes()),
    });
    file.push_value(
        index,
        name,
        EntryValue::Value(value),
        FilePosition { line: 1, column: 1 },
    );
    SettingsEntry::SwapSource(Box::new(prepare_source(&SourceSnapshot::default(), file)))
}

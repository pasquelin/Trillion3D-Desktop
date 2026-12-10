//! The host of the commands of the tests of the crate and their registry, the settings service
//! of a registry, and the entry of a file of the project, written once: read by the tests of
//! the step and by the tests of the crate itself, which take this file by its path.

use t3dd_base::{KnownModule, MonotonicClock};
use t3dd_collections::ContentHash;
use t3dd_command::{
    CallSource, CommandSet, CommandSettingsValues, HostFacts, Registry, RegistryBuilder,
};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{
    DeclIndex, EntryValue, FileLayer, FileOrigin, FilePosition, ParsedSettingsFile, SettingValue,
    SettingsEntry, SettingsRegistry, SourceSnapshot, prepare_source,
};

/// The registry of commands of the tests: no command, the host of the tests, reading its
/// deadlines on `clock` when given.
pub fn test_commands(clock: Option<MonotonicClock>) -> Registry {
    commands_on(clock, &[], &[])
}

/// The registry of commands of the tests with the modules `directory` and the commands of
/// `sets`, the host of the tests, reading its deadlines on `clock` when given
/// (`RegistryBuilder::with_clock`), as the facade gives it the clock of its host.
pub fn commands_on(
    clock: Option<MonotonicClock>,
    directory: &'static [KnownModule],
    sets: &[&'static CommandSet],
) -> Registry {
    commands_with(
        clock,
        directory,
        sets,
        &t3dd_command::test_support::test_command_settings(),
    )
}

/// The registry of `commands_on`, on the settings of the commands `settings`.
pub fn commands_with(
    clock: Option<MonotonicClock>,
    directory: &'static [KnownModule],
    sets: &[&'static CommandSet],
    settings: &CommandSettingsValues,
) -> Registry {
    let mut builder = RegistryBuilder::new(directory, settings, HostFacts::for_tests());
    if let Some(clock) = clock {
        builder.with_clock(clock);
    }
    for set in sets {
        if let Err(error) = builder.add_set(set) {
            panic!("the commands of the tests: {error}");
        }
    }
    match builder.freeze() {
        Ok(registry) => registry,
        Err(error) => panic!("the registry of commands freezes: {error}"),
    }
}

/// The number of the source of calls of the interface the service of the tests saves by.
pub const SAVES_SOURCE: u32 = 9;

/// The settings service of `registry`, its saves on a source of calls of the interface.
pub fn test_settings_service(registry: SettingsRegistry) -> SettingsService {
    let compiler = registry.profile_compiler();
    SettingsService::new(registry, compiler, CallSource::interface(SAVES_SOURCE).id())
}

/// The entry that swaps in a file of the project holding `value` for `name`, the `made`-th
/// one: its content differs from the files before, so that it is never taken as unchanged.
pub fn project_write(
    index: &DeclIndex,
    name: &str,
    value: SettingValue,
    made: u64,
) -> SettingsEntry {
    project_writes(index, [(name, value)], made)
}

/// `project_write`, the file holding each of `values` for its name, one per line.
pub fn project_writes<'a>(
    index: &DeclIndex,
    values: impl IntoIterator<Item = (&'a str, SettingValue)>,
    made: u64,
) -> SettingsEntry {
    let mut file = ParsedSettingsFile::new(FileOrigin {
        layer: FileLayer::Project,
        path: Box::from("settings/project.toml"),
        content: ContentHash::of(&made.to_le_bytes()),
    });
    for (line, (name, value)) in (1..).zip(values) {
        file.push_value(
            index,
            name,
            EntryValue::Value(value),
            FilePosition { line, column: 1 },
        );
    }
    SettingsEntry::SwapSource(Box::new(prepare_source(&SourceSnapshot::default(), file)))
}

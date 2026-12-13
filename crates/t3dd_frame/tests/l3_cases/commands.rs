//! The host of the commands of the tests of the crate and their registry, the settings service
//! of a registry, and the entry of a file of the project, written once: read by the tests of
//! the step and by the tests of the crate itself, which take this file by its path.

use t3dd_base::{KnownModule, MonotonicClock};
use t3dd_command::{CommandSet, CommandSettingsValues, HostFacts, Registry, RegistryBuilder};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::test_support::project_swap;
use t3dd_settings::{DeclIndex, SettingValue, SettingsEntry, SettingsRegistry};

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
    t3dd_settings::test_support::test_settings_service(registry, SAVES_SOURCE)
}

/// The entry that swaps in a file of the project holding `value` for `name`, the `made`-th
/// one: its content differs from the files before, so that it is never taken as unchanged.
pub fn project_write(
    index: &DeclIndex,
    name: &str,
    value: SettingValue,
    made: u64,
) -> SettingsEntry {
    project_swap(index, &[(name, value)], made)
}

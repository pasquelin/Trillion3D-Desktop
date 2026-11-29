//! The arguments of a launch (docs/design/core.md amendment 25 point 9): `--project <folder>`
//! and `--grant <scopes>` read here; `--set`, `--fact` and `--settings-file` read by the one
//! reader of the registry (`t3dd_settings::file::read_command_line`). Any other argument is
//! refused, named: nothing is ignored in silence.

use t3dd_settings::file::{CommandLineRead, read_command_line};
use t3dd_settings::{CommandLineSetting, DeclIndex, EntryValue, RegistrySettings, SettingValue};

use super::error::{self, EngineError};
use crate::host::LaunchGrants;

/// The flag of the folder of the project.
const PROJECT_FLAG: &str = "--project";
/// The flag of the scopes granted to the connection of an agent.
const GRANT_FLAG: &str = "--grant";
/// The flags the registry reads.
const REGISTRY_FLAGS: &[&str] = &["--set", "--fact", "--settings-file"];
/// The setting `--project` gives.
const PROJECT_SETTING: &str = "engine.project_dir";

/// What the arguments of a launch give.
pub struct Launched {
    /// What the registry reads: values of the session, facts, files.
    pub read: CommandLineRead,
    /// The scopes `--grant` gives.
    pub grants: LaunchGrants,
}

/// The value of `argument` when it is `flag`: `Some(None)` for the flag alone, its value next;
/// `Some(Some(value))` for `flag=value`.
fn flag_value<'a>(argument: &'a str, flag: &str) -> Option<Option<&'a str>> {
    let rest = argument.strip_prefix(flag)?;
    if rest.is_empty() {
        Some(None)
    } else {
        rest.strip_prefix('=').map(Some)
    }
}

/// Reads `arguments`, the program's name left out, with the names of the settings of `index`.
pub fn read_arguments(
    arguments: &[String],
    index: &DeclIndex,
    own: &RegistrySettings,
) -> Result<Launched, EngineError> {
    let mut for_registry: Vec<&str> = Vec::with_capacity(arguments.len());
    // The rank in the launch of each argument the registry reads: what its provenance and
    // its refusals name.
    let mut ranks: Vec<u32> = Vec::with_capacity(arguments.len());
    let mut project = None;
    let mut grants = LaunchGrants::default();
    let mut at = 0;
    while at < arguments.len() {
        let argument = arguments[at].as_str();
        let rank = u32::try_from(at).unwrap_or(u32::MAX);
        let ours = [PROJECT_FLAG, GRANT_FLAG]
            .into_iter()
            .find_map(|flag| flag_value(argument, flag).map(|value| (flag, value)));
        if let Some((flag, value)) = ours {
            let value = match value {
                Some(value) => value,
                None => {
                    at += 1;
                    arguments
                        .get(at)
                        .map(String::as_str)
                        .ok_or_else(|| error::argument(format!("{flag} needs a value")))?
                }
            };
            if flag == PROJECT_FLAG {
                project = Some((value, rank));
            } else {
                // Every `--grant` adds its scopes: none replaces another in silence.
                grants = grants.read(value).map_err(error::argument)?;
            }
            at += 1;
            continue;
        }
        let registry_flag = REGISTRY_FLAGS
            .iter()
            .find_map(|flag| flag_value(argument, flag));
        match registry_flag {
            Some(inline) => {
                for_registry.push(argument);
                ranks.push(rank);
                if inline.is_none() {
                    at += 1;
                    if let Some(value) = arguments.get(at) {
                        for_registry.push(value);
                        ranks.push(u32::try_from(at).unwrap_or(u32::MAX));
                    } else {
                        return Err(error::argument(format!("{argument} needs a value")));
                    }
                }
            }
            None => {
                return Err(error::argument(format!(
                    "argument {rank}, `{argument}`, is not an argument of the host"
                )));
            }
        }
        at += 1;
    }
    let in_launch = |argument: u32| {
        usize::try_from(argument)
            .ok()
            .and_then(|at| ranks.get(at))
            .copied()
            .unwrap_or(argument)
    };
    let mut read = read_command_line(&for_registry, index, own);
    if let Some(refused) = read.errors.first() {
        return Err(error::argument(format!(
            "argument {}: {}: {}",
            in_launch(refused.argument),
            refused.code,
            refused.message
        )));
    }
    for setting in &mut read.settings {
        setting.argument = in_launch(setting.argument);
    }
    if let Some((folder, argument)) = project {
        read.settings.push(CommandLineSetting {
            target: Box::from(PROJECT_SETTING),
            value: EntryValue::Value(SettingValue::Text(Box::from(folder))),
            argument,
        });
    }
    Ok(Launched { read, grants })
}

/// The folder of the project the arguments give, the last one that names it; `None` when none
/// does.
pub fn project_given(read: &CommandLineRead) -> Option<&str> {
    read.settings
        .iter()
        .rev()
        .find(|setting| &*setting.target == PROJECT_SETTING)
        .and_then(|setting| match &setting.value {
            EntryValue::Value(SettingValue::Text(folder)) => Some(&**folder),
            _ => None,
        })
}

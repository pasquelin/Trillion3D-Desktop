//! The arguments of a launch: `--project <folder>` and `--grant <scopes>` read here; `--set`,
//! `--fact` and `--settings-file` read by the one reader of the registry
//! (`t3dd_settings::file::read_command_line`). Any other argument is refused, named: nothing is
//! ignored in silence.

use t3dd_settings::file::{
    CommandLineRead, FACT_FLAG, FILE_FLAG, SET_FLAG, flag_value, read_command_line,
};
use t3dd_settings::{CommandLineSetting, DeclIndex, EntryValue, RegistrySettings, SettingValue};

use std::path::{Path, PathBuf};

use super::error::{self, EngineError};
use super::files::absolute_in;
use crate::host::LaunchGrants;

/// The flag of the folder of the project.
const PROJECT_FLAG: &str = "--project";
/// The flag of the scopes granted to the connection of an agent.
const GRANT_FLAG: &str = "--grant";
/// The flags the facade reads itself.
const OWN_FLAGS: &[&str] = &[PROJECT_FLAG, GRANT_FLAG];
/// The flags the registry reads.
const REGISTRY_FLAGS: &[&str] = &[SET_FLAG, FACT_FLAG, FILE_FLAG];
/// Every argument of the host, with the value it takes: what a refused argument lists.
const HOST_ARGUMENTS: &[(&str, &str)] = &[
    (PROJECT_FLAG, "<folder>"),
    (SET_FLAG, "<name>=<value>"),
    (FILE_FLAG, "<path>"),
    (FACT_FLAG, "<name>=<value>"),
    (GRANT_FLAG, "<scopes>"),
];
/// The setting `--project` gives: admitted from the command line only.
pub(super) const PROJECT_SETTING: &str = "engine.project_dir";

/// An argument refused for `why`: the refusal lists the arguments of the host.
fn not_taken(why: String) -> EngineError {
    let taken: Vec<String> = HOST_ARGUMENTS
        .iter()
        .map(|(flag, value)| format!("{flag} {value}"))
        .collect();
    error::argument(&why, &taken.join(", "))
}

/// What the arguments of a launch give.
pub struct Launched {
    /// What the registry reads: values of the session, facts, files.
    pub read: CommandLineRead,
    /// The scopes `--grant` gives.
    pub grants: LaunchGrants,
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
        let ours = OWN_FLAGS
            .iter()
            .find_map(|&flag| flag_value(argument, flag).map(|value| (flag, value)));
        if let Some((flag, value)) = ours {
            let value = match value {
                Some(value) => value,
                None => {
                    at += 1;
                    arguments
                        .get(at)
                        .map(String::as_str)
                        .ok_or_else(|| not_taken(format!("{flag} needs a value")))?
                }
            };
            if flag == PROJECT_FLAG {
                project = Some((value, rank));
            } else {
                // Every `--grant` adds its scopes: none replaces another in silence.
                grants = grants.read(value).map_err(not_taken)?;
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
                        return Err(not_taken(format!("{argument} needs a value")));
                    }
                }
            }
            None => {
                return Err(not_taken(format!(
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
        return Err(not_taken(format!(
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

/// The folder of the project: the last value of the launch that names it (`--project`, or
/// `--set engine.project_dir`), made absolute on the working folder `working` by its text
/// (`--project .` is the working folder, its name that of the project); the working folder
/// when none does. That value of the launch is written as the absolute path, here where it is
/// made: `engine.project_dir` says the folder the host takes.
pub fn project_folder(read: &mut CommandLineRead, working: &Path) -> PathBuf {
    let given = read
        .settings
        .iter_mut()
        .rev()
        .find(|setting| &*setting.target == PROJECT_SETTING);
    let Some(EntryValue::Value(SettingValue::Text(folder))) =
        given.map(|setting| &mut setting.value)
    else {
        return working.to_path_buf();
    };
    let absolute = absolute_in(working, Path::new(&**folder));
    if let Some(text) = absolute.to_str() {
        *folder = Box::from(text);
    }
    absolute
}

#[cfg(test)]
mod tests {
    use t3dd_settings::{DeclIndex, RegistrySettings};

    use super::{OWN_FLAGS, REGISTRY_FLAGS, read_arguments};
    use crate::boot::error::said;

    /// An argument the host does not take: its refusal lists every argument the host reads.
    #[test]
    fn a_refused_argument_lists_every_argument_of_the_host() {
        let refused = match read_arguments(
            &[String::from("--unknown")],
            &DeclIndex::default(),
            &RegistrySettings::default(),
        ) {
            Ok(_) => panic!("an argument the host does not take is refused"),
            Err(error) => said(&error),
        };
        for flag in OWN_FLAGS.iter().chain(REGISTRY_FLAGS) {
            assert!(refused.contains(flag), "{flag}: {refused}");
        }
    }
}

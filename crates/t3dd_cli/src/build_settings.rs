//! `project.build_setting.*`, served by the tool: the configuration of the build of a project, which
//! gives the settings fixed by the build their values
//! (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md §3.13).
//! A numeric setting is a variable of the section `[env]` of the configuration of Cargo of the
//! project, which the build reads; a choice or a switch is an option of a crate, taken by the
//! manifest of the game, and is listed without being written here.

use t3dd_base::{
    BUILD_VALUE_LEAST, BUILD_VALUE_MOST, BUILD_VARIABLE_PREFIX, read_unsigned_decimal,
};
use t3dd_command::{CommandError, JobCtx, StorageError, StoragePath, StorageRoot};
use t3dd_command::{command_args, command_result};
use t3dd_settings::commands::SettingsCatalog;
use t3dd_settings::{DeclIndex, DefaultRule, Lookup, SettingKey, SettingValue, TakesEffect};
use toml_edit::{DocumentMut, Item, Table, Value};

use crate::settings::PATH_BYTES_MOST;

/// Fixed (standard): where Cargo reads the configuration of a project, under its folder.
const CONFIGURATION: &str = ".cargo/config.toml";

/// Fixed (standard): the section of that file that gives the variables of the build.
const VARIABLES: &str = "env";

/// Fixed (standard): the key of a variable written as a table that holds its text.
const VARIABLE_TEXT: &str = "value";

/// Fixed (format): the longest name of a setting, and the longest value given: a number is shorter.
const NAME_BYTES: u32 = t3dd_base::exact_u32_of_usize(t3dd_base::NAME_MAX_BYTES);

/// The arguments of `project.build_setting.list`.
#[command_args]
#[reflect(name = "project.build_setting_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ListArgs {
    /// The folder of the game in the project, such as `games/castle`; empty: the project itself.
    #[reflect(length(0..=PATH_BYTES_MOST))]
    pub folder: String,
}

/// The arguments of `project.build_setting.set`.
#[command_args]
#[reflect(name = "project.build_setting_set_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SetArgs {
    /// The setting, as `project.build_setting.list` names it.
    #[reflect(length(1..=NAME_BYTES))]
    pub name: String,
    /// A whole number within its bounds, or `least` or `most`.
    #[reflect(length(1..=NAME_BYTES))]
    pub value: String,
    /// The folder of the game in the project, such as `games/castle`; empty: the project itself.
    #[reflect(length(0..=PATH_BYTES_MOST))]
    pub folder: String,
}

/// One setting fixed by the build.
#[command_result]
#[reflect(name = "project.build_setting", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Row {
    /// The setting.
    #[reflect(trusted)]
    pub name: String,
    /// The value the configuration of the project gives the next build; absent: its default.
    #[reflect(untrusted)]
    pub configured: Option<String>,
    /// The value the program that answers was built with. A game says its own by `setting.get`.
    #[reflect(trusted)]
    pub built: String,
    /// The value a build takes when nothing is configured.
    #[reflect(trusted)]
    pub default_value: String,
    /// The variable of the build that gives it; absent for an option of a crate, which the manifest
    /// of the game takes.
    #[reflect(trusted)]
    pub variable: Option<String>,
    /// Why the build fixes it.
    #[reflect(trusted)]
    pub reason: String,
}

/// The settings fixed by the build.
#[command_result]
#[reflect(name = "project.build_setting_rows", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Rows {
    /// The configuration read.
    #[reflect(trusted)]
    pub file: String,
    /// The settings, by name.
    pub settings: Vec<Row>,
}

/// What was configured.
#[command_result]
#[reflect(name = "project.build_setting_written", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Written {
    /// The configuration written; empty when it gave this value already.
    #[reflect(trusted)]
    pub file: String,
    /// The value it gave before; absent: none.
    #[reflect(untrusted)]
    pub former: Option<String>,
}

/// The refusal of an argument.
fn refused(why: String) -> CommandError {
    CommandError::new(
        t3dd_command::codes::INVALID_ARGUMENTS,
        t3dd_base::message!("{why}", why = why),
    )
}

/// The configuration of the build of the game in `folder` of the project.
fn configuration(folder: &str) -> Result<StoragePath, CommandError> {
    let relative = if folder.is_empty() {
        CONFIGURATION.to_owned()
    } else {
        format!("{}/{CONFIGURATION}", folder.trim_end_matches('/'))
    };
    StoragePath::new(StorageRoot::Project, &relative)
        .ok_or_else(|| refused(format!("{folder} is no folder of the project")))
}

/// The configuration at `path`, read and understood; an empty one when there is no file.
fn read(ctx: &mut JobCtx<'_>, path: &StoragePath) -> Result<DocumentMut, CommandError> {
    let bytes = match ctx.files().read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.not_found => Vec::new(),
        Err(error) => return Err(StorageError::into_command(error)),
    };
    let invalid = |why: String| {
        CommandError::new(
            t3dd_settings::codes::FILE_INVALID,
            t3dd_base::message!(
                "{path} cannot be read: {why}",
                path = path.to_text(),
                why = why;
                hint = "correct the file, then call again: it is never written over"
            ),
        )
    };
    let text = String::from_utf8(bytes).map_err(|error| invalid(error.to_string()))?;
    let document: DocumentMut = text
        .parse()
        .map_err(|error: toml_edit::TomlError| invalid(error.to_string()))?;
    if document
        .get(VARIABLES)
        .is_some_and(|variables| variables.as_table_like().is_none())
    {
        return Err(invalid(format!("{VARIABLES} is no table")));
    }
    Ok(document)
}

/// The text the configuration gives `variable`.
fn configured(document: &DocumentMut, variable: &str) -> Option<String> {
    let given = document.get(VARIABLES)?.as_table_like()?.get(variable)?;
    given
        .as_str()
        .or_else(|| given.as_table_like()?.get(VARIABLE_TEXT)?.as_str())
        .map(str::to_owned)
}

/// Gives `variable` the text `text`, every other line and comment of the file left as it is.
fn configure(document: &mut DocumentMut, variable: &str, text: &str) {
    let variables = document
        .entry(VARIABLES)
        .or_insert_with(|| Item::Table(Table::new()));
    let Some(variables) = variables.as_table_like_mut() else {
        return;
    };
    let given = match variables.get_mut(variable) {
        Some(given) if given.is_table_like() => given
            .as_table_like_mut()
            .and_then(|table| table.get_mut(VARIABLE_TEXT)),
        other => other,
    };
    match given.and_then(Item::as_value_mut) {
        Some(given) => {
            let decor = given.decor().clone();
            *given = Value::from(text);
            *given.decor_mut() = decor;
        }
        None => {
            variables.insert(variable, toml_edit::value(text));
        }
    }
}

/// A setting fixed by the build: its value compiled in, its default, why it is fixed.
struct Fixed {
    built: SettingValue,
    declared: SettingValue,
    reason: &'static str,
}

/// What the build fixes of the setting `key`, if it does.
fn fixed(index: &DeclIndex, key: SettingKey) -> Option<Fixed> {
    let (set, field) = index.location(key)?;
    let decl = index.decl(key)?;
    let TakesEffect::Build { reason } = decl.takes_effect else {
        return None;
    };
    let DefaultRule::Built { declared } = decl.default else {
        return None;
    };
    Some(Fixed {
        built: (set.new_default)(&index.host()?).read(field),
        declared: declared(),
        reason,
    })
}

/// The variable of the build of the setting `name`: its name in capitals, each dot an underscore.
fn variable_of(name: &str) -> String {
    format!(
        "{BUILD_VARIABLE_PREFIX}{}",
        name.replace('.', "_").to_ascii_uppercase()
    )
}

/// The names the tool knows, published with its registry.
fn index<'r>(registry: &'r t3dd_command::Registry) -> Result<&'r DeclIndex, CommandError> {
    t3dd_command::published::<SettingsCatalog>(registry)
        .map(SettingsCatalog::index)
        .ok_or_else(|| {
            CommandError::new(
                t3dd_command::codes::UNAVAILABLE,
                t3dd_base::message!("this program publishes no settings"),
            )
        })
}

/// The variable of the build that `args` gives a value, both checked.
fn asked(index: &DeclIndex, args: &SetArgs) -> Result<String, CommandError> {
    let name = &args.name;
    let Lookup::Found { key, .. } = index.lookup(name) else {
        return Err(CommandError::new(
            t3dd_settings::codes::UNKNOWN,
            t3dd_base::message!(
                "no setting is named {name}", name = name.clone();
                hint_command = "project.build_setting.list"
            ),
        ));
    };
    let Some(fixed) = fixed(index, key) else {
        return Err(refused(format!(
            "{name} is not fixed by the build: setting.set or setting.project.set writes it"
        )));
    };
    if !matches!(fixed.declared, SettingValue::Unsigned(_)) {
        return Err(refused(format!(
            "{name} is an option of a crate, taken by the manifest of the game: {}",
            fixed.reason
        )));
    }
    if args.value != BUILD_VALUE_LEAST && args.value != BUILD_VALUE_MOST {
        let number = read_unsigned_decimal(&args.value).ok_or_else(|| {
            refused(format!(
                "{} is neither a whole number nor {BUILD_VALUE_LEAST} nor {BUILD_VALUE_MOST}",
                args.value
            ))
        })?;
        within_bounds(index, key, number)
            .map_err(|why| refused(format!("{name} does not take {number}: {why}")))?;
    }
    // By its present name, whatever former one the call gave.
    Ok(variable_of(index.name(key)))
}

/// Whether the setting `key` admits `number`, by the bounds of its declaration.
fn within_bounds(index: &DeclIndex, key: SettingKey, number: u64) -> Result<(), String> {
    let ((set, field), host) = index
        .location(key)
        .zip(index.host())
        .ok_or_else(|| String::from("it is not declared"))?;
    let mut tried = (set.new_default)(&host);
    tried
        .write(field, &SettingValue::Unsigned(number))
        .map_err(|_| String::from("the number is too wide"))?;
    let tried: &dyn t3dd_reflect::Reflect = &*tried;
    t3dd_reflect::check_fields_bounds(tried).map_err(|error| error.to_string())
}

/// The commands of the configuration of the build that the tool serves.
#[t3dd_command::command_set]
pub(crate) mod build_setting_commands {
    use t3dd_command::{CommandError, FileWrite, JobCtx, JobStep, ObserveCtx, Plan};

    use super::{
        ListArgs, Row, Rows, SetArgs, SettingValue, Written, asked, configuration, configure,
        configured, fixed, index, read, variable_of,
    };

    /// List the settings fixed by the build, with the value the project configures for its next build.
    ///
    /// A numeric one is written by `project.build_setting.set`; a switch or a choice is an option of a
    /// crate, which the manifest of the game takes. `built` is the value of the program that answers:
    /// a game says its own by `setting.get`.
    #[command(
        name = "project.build_setting.list",
        effect = observe,
        phase = background,
        scope = global,
        errors(t3dd_settings::codes::FILE_INVALID),
        example(args = "{}"),
    )]
    pub(crate) fn build_setting_list(
        args: &ListArgs,
        out: &mut Rows,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let path = configuration(&args.folder)?;
        let document = read(ctx, &path)?;
        let index = index(ctx.registry())?;
        let keys = (0..index.len()).filter_map(|at| u32::try_from(at).ok());
        out.settings = keys
            .map(t3dd_settings::SettingKey)
            .filter_map(|key| {
                let fixed = fixed(index, key)?;
                let name = index.name(key);
                let variable =
                    matches!(fixed.declared, SettingValue::Unsigned(_)).then(|| variable_of(name));
                Some(Row {
                    name: name.to_owned(),
                    configured: variable
                        .as_deref()
                        .and_then(|variable| configured(&document, variable)),
                    built: fixed.built.to_string(),
                    default_value: fixed.declared.to_string(),
                    variable,
                    reason: fixed.reason.to_owned(),
                })
            })
            .collect();
        out.settings.sort_by(|a, b| a.name.cmp(&b.name));
        out.file = path.to_text();
        Ok(JobStep::Done)
    }

    /// Configure the value of a numeric setting fixed by the build, for the next build of the project.
    ///
    /// Written in the section `[env]` of `.cargo/config.toml`, its comments kept; a variable already
    /// set where Cargo runs goes before it. Nothing changes before the project is built again. The
    /// former file is kept: `backup.restore` puts it back.
    #[command(
        name = "project.build_setting.set",
        effect = persist,
        undone_by = t3dd_command::BACKUP_RESTORE,
        undo = recoverable,
        phase = background,
        scope = global,
        errors(t3dd_settings::codes::FILE_INVALID, t3dd_settings::codes::UNKNOWN),
        example(args = r#"{"name": "profiling.zone_text_max_bytes", "value": "512"}"#),
    )]
    pub(crate) fn build_setting_set(
        args: &SetArgs,
        out: &mut Written,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let variable = asked(index(ctx.registry())?, args)?;
        let path = configuration(&args.folder)?;
        let mut document = read(ctx, &path)?;
        out.former = configured(&document, &variable);
        if out.former.as_deref() == Some(args.value.as_str()) {
            return Ok(JobStep::Done);
        }
        configure(&mut document, &variable, &args.value);
        ctx.replace_files(&[FileWrite {
            path: &path,
            bytes: document.to_string().as_bytes(),
        }])?;
        out.file = path.to_text();
        Ok(JobStep::Done)
    }

    /// What `project.build_setting.set` would write.
    #[plan]
    fn build_setting_set_plan(args: &SetArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let variable = asked(index(ctx.registry())?, args)?;
        let path = configuration(&args.folder)?.to_text();
        Ok(Plan {
            summary: format!("give {variable} the value {} in {path}", args.value),
            changes: vec![path],
            ..Plan::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{DocumentMut, configure, configured, variable_of};
    use t3dd_base::test_support::Outcome;

    #[test]
    fn the_names_of_the_set_are_pinned() {
        t3dd_command::test_support::assert_names_pinned(
            &super::build_setting_commands::SET,
            &["project.build_setting.list", "project.build_setting.set"],
        );
    }

    /// The comments and the other lines stay, and a variable written as a table stays one. Fault this
    /// test is made to see: the table of a variable replaced by its text, its `force` lost.
    #[test]
    fn a_variable_is_given_its_text_in_place() -> Outcome {
        let text = "# The build.\n[build]\njobs = 4\n\n[env]\n# Kept.\nT3DD_A_B = \"1\" # one\nT3DD_C_D = { value = \"2\", force = true }\n";
        let mut document: DocumentMut = text.parse()?;
        for name in ["a.b", "c.d", "e.f"] {
            configure(&mut document, &variable_of(name), "9");
            assert_eq!(
                configured(&document, &variable_of(name)).as_deref(),
                Some("9")
            );
        }
        let written = text.replace("\"1\"", "\"9\"").replace("\"2\"", "\"9\"");
        assert_eq!(document.to_string(), written + "T3DD_E_F = \"9\"\n");
        Ok(())
    }
}

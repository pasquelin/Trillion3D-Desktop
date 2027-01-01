//! `dev.setting.*`: the settings of the tooling read and written by the commands of the tool
//! itself (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `044-reglages-de-l-outillage-liste-lecture-et-ecriture.md`), the same forms as the commands `setting.*` of
//! a host, answered by the same functions of `t3dd_settings` (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md,
//! `232-reglages-decision-054-la-reponse-du-schema-et-les-listes-de-codes-d.md`),
//! on the registry of the tooling resolved at each call (`crate::settings::resolve`).
//!
//! Three sources: the declared default, the repository (`settings/project.toml` at its root,
//! versioned) and the session, made of the arguments of a call. A write goes to the file of the
//! repository alone, never to the file for all the projects nor to the file of the player: one
//! write through the native storage of the tool (a temporary file, a copy of the former version
//! kept in the reserve of the tooling, a resume record, a rename), comments and order kept. The
//! root of the repository and the folder of data are those the surroundings of the call give
//! (`crate::commands::surroundings`): the file the commands read is the one the storage writes.

use t3dd_base::ErrorCode;
use t3dd_command::{command_args, command_set};
use t3dd_settings::commands::forms::NamedValue;
use t3dd_settings::commands::{AUTHOR_ERRORS, FILE_WRITE_ERRORS, LIST_ERRORS, READ_ERRORS};

use crate::settings::PROJECT_FILE_INVALID;

/// The arguments of `dev.setting.save`: the values written together, one write of the file. The
/// host saves from its session (`setting.save {names, to}`); the tool keeps no session from one
/// call to the next, so the caller gives the values.
#[command_args]
#[reflect(name = "dev.setting_values", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingValues {
    /// The values, each by the name of its setting; one name once.
    pub values: Vec<NamedValue>,
}

/// The codes of `family`, then those of `more`: the codes of a command of the host, followed by
/// those the tool adds. `N` is their count, given by `codes_then!`: a wrong one stops the build.
const fn with_codes<const N: usize>(
    family: &[&'static ErrorCode],
    more: &[&'static ErrorCode],
) -> [&'static ErrorCode; N] {
    let mut codes = [more[0]; N];
    let mut at = 0;
    while at < family.len() {
        codes[at] = family[at];
        at += 1;
    }
    let mut added = 0;
    while added < more.len() {
        codes[at + added] = more[added];
        added += 1;
    }
    codes
}

/// The codes of the list `family`, then those of the list `more`, each list named once.
macro_rules! codes_then {
    ($family:expr, $more:expr) => {
        &with_codes::<{ $family.len() + $more.len() }>($family, $more)
    };
}

/// The codes the tool adds to those of a read: the file of the repository that does not read.
const READ_MORE: &[&ErrorCode] = &[&PROJECT_FILE_INVALID];

/// The codes the tool adds to those of a write: the file of the repository that does not read,
/// and no folder of data to keep the former version in.
const WRITE_MORE: &[&ErrorCode] = &[&PROJECT_FILE_INVALID, &t3dd_command::codes::NO_DATA_DIR];

/// `dev.setting.describe` and `dev.setting.source.list`: those of a name, then `READ_MORE`.
const READ_CODES: &[&ErrorCode] = codes_then!(READ_ERRORS, READ_MORE);

/// `dev.setting.list`: those of a list, then `READ_MORE`.
const LIST_CODES: &[&ErrorCode] = codes_then!(LIST_ERRORS, READ_MORE);

/// `dev.setting.set`, `.clear` and `.save`: those of a write of a file of the author, then
/// `WRITE_MORE`.
const AUTHOR_CODES: &[&ErrorCode] = codes_then!(AUTHOR_ERRORS, WRITE_MORE);

/// `dev.setting.schema.generate`: those of a file written, then `WRITE_MORE`.
const SCHEMA_CODES: &[&ErrorCode] = codes_then!(FILE_WRITE_ERRORS, WRITE_MORE);

/// The name of the detail that names the setting given twice to `dev.setting.save`.
const NAME_DETAIL: &str = "name";

/// The commands of the settings of the tooling.
#[command_set]
pub mod commands {
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};

    use t3dd_base::{BuiltDetail, ErrorCode};
    use t3dd_command::settings::SearchSettings;
    use t3dd_command::{Applied, CommandError, HandlerResult, ObserveCtx, PersistCtx, Plan, codes};
    use t3dd_settings::commands::forms::{
        FileWritten, ListArgs, ListResult, NameArgs, NamedValue, NamesArgs, ProjectSetArgs,
        ProvenanceResult, SchemaArgs, SchemaGenerateArgs, SchemaResult, SchemaWritten,
    };
    use t3dd_settings::commands::{
        AuthorClear, AuthorFile, AuthorTarget, AuthorWrite, FileSettings, NameOrder,
        SCHEMA_DIRECTIVE_DEFAULT, SCHEMA_PATH_DEFAULT, SettingsCatalog, SettingsSearch,
        author_values_to_clear, author_values_to_set, file_write_plan, project_path_fits,
        push_refused_entries, schema_answer, schema_file, setting_provenance, settings_file_error,
        settings_page, write_author_values, written_not_applied, written_states,
    };
    use t3dd_settings::file::{AuthorValue, FileLimits};
    use t3dd_settings::{Address, Position, SettingKey, SettingValue, SettingsRegistry, Source};

    use super::{AUTHOR_CODES, LIST_CODES, NAME_DETAIL, READ_CODES, SCHEMA_CODES, SettingValues};
    use crate::commands::{BUILT, built, refusal, surroundings};
    use crate::settings::{
        Refused, Resolved, Session, declared, project_error, read_back, resolve,
    };

    /// The root of the repository the surroundings of the call give; outside a repository, the
    /// file of the settings has no place; a root that cannot be read is a failure before the
    /// work of the command (`command.internal`), with why.
    fn repository() -> Result<PathBuf, CommandError> {
        match surroundings().repository.read() {
            Ok(Some(root)) => Ok(root),
            Ok(None) => Err(project_error(
                "no repository holds the folder the tool was started from: the settings of the \
                 tooling have no file to read or write"
                    .to_owned(),
            )),
            Err(why) => Err(built(
                codes::INTERNAL,
                format!("the root of the repository cannot be read: {why}"),
            )),
        }
    }

    /// The root of the repository, for a command that writes or reads the reserve: refused
    /// `persist.no_data_dir` first when the system gives no folder of data, before anything is
    /// judged or read.
    fn writable_repository() -> Result<PathBuf, CommandError> {
        if surroundings().data_folder.is_none() {
            return Err(refusal(
                codes::NO_DATA_DIR,
                "the tool keeps no copy of what it would write".to_owned(),
                "no folder of data was read: the system gives none to the person",
            ));
        }
        repository()
    }

    /// The settings of the tooling of `root`, without a session: a write poses nothing there.
    fn resolved(root: &Path) -> Result<Resolved, CommandError> {
        resolve(root, &Session::new())
    }

    /// The schema a file the tool makes names on its first line: the default of
    /// `setting.schema_directive` and of `setting.schema_path`, which the registry of the
    /// tooling does not declare.
    fn new_file_schema() -> Option<&'static str> {
        SCHEMA_DIRECTIVE_DEFAULT.then_some(SCHEMA_PATH_DEFAULT)
    }

    /// The values `write` gives the file of the repository, judged by the functions of the host
    /// on `registry`, and the settings the answer speaks of: those written, or those the file
    /// held for a clear. A refusal is the host's, code and message.
    fn judged(
        registry: &mut SettingsRegistry,
        write: &AuthorWrite<'_>,
    ) -> Result<(Vec<AuthorValue>, Vec<SettingKey>), CommandError> {
        let one;
        let given: &[NamedValue] = match write {
            AuthorWrite::Set { name, value } => {
                one = [NamedValue {
                    name: (*name).to_owned(),
                    value: (*value).to_owned(),
                }];
                &one
            }
            AuthorWrite::Values(given) => given,
            AuthorWrite::Clear(args) => {
                let AuthorClear { values, held } =
                    author_values_to_clear(registry, AuthorTarget::Project, args)?;
                return Ok((values, held));
            }
        };
        let values = author_values_to_set(registry, AuthorTarget::Project, given)?;
        let keys = values.iter().map(|value| value.key).collect();
        Ok((values, keys))
    }

    /// The entry of the file of the repository for `key`, as `registry` reads it: its value
    /// and whether it is `auto`; none when the file holds none.
    fn project_entry(registry: &SettingsRegistry, key: SettingKey) -> Option<(bool, SettingValue)> {
        let row = registry
            .provenance(key, Address::Common)?
            .rows
            .into_iter()
            .next()?;
        row.candidates
            .into_iter()
            .find_map(|candidate| match candidate.position {
                Position::Direct {
                    source: Source::Project,
                    auto,
                    ..
                } => Some((auto, candidate.value)),
                _ => None,
            })
    }

    /// The writes of the settings of the tooling: judged by the host's functions, one write of
    /// the file of the repository through the storage of the tool, read back
    /// (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `044-reglages-de-l-outillage-liste-lecture-et-ecriture.md`, point 3).
    fn write_file(
        write: &AuthorWrite<'_>,
        result: &mut FileWritten,
        ctx: &mut PersistCtx<'_>,
    ) -> HandlerResult {
        let root = writable_repository()?;
        let mut before = resolved(&root)?;
        let (values, keys) = judged(before.registry_mut(), write)?;
        let registry = before.registry();
        let file = AuthorFile::of(registry, AuthorTarget::Project, new_file_schema())?;
        let out = write_author_values(
            ctx,
            &file,
            &values,
            &FileLimits::default(),
            registry.decl_index(),
        )?;
        let written = out.written.map(|written| written.files).unwrap_or_default();
        result.files = written.iter().map(|file| file.path.to_text()).collect();
        // The tool publishes no version: none, as in a dry run of the host.
        result.version = None;
        // Nothing changed, nothing written: the registry resolved before is the one after.
        let none_refused = Refused::default();
        let read = if written.is_empty() {
            None
        } else {
            Some(read_back(&root)?)
        };
        let after = read
            .as_ref()
            .map_or((registry, &none_refused), |(after, refused)| {
                (after.registry(), refused)
            });
        answer_read_back(registry, after, write, &keys, result, &mut |code| {
            ctx.site().warn(code);
        })
    }

    /// The answer of a write of the file of the repository, from the registry `before` it and
    /// the file read back `after` it, with what the registry refused there: the settings whose
    /// line changed, every entry refused, the state of the settings `keys` written, the warnings
    /// of what does not act (`warn`); `setting.written_not_applied` when an entry written is
    /// refused once read back, the line kept in the file, as `setting.project.set` answers
    /// (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `044-reglages-de-l-outillage-liste-lecture-et-ecriture.md`, point 3 (4) and (5)).
    pub(crate) fn answer_read_back(
        before: &SettingsRegistry,
        (after, refused): (&SettingsRegistry, &Refused),
        write: &AuthorWrite<'_>,
        keys: &[SettingKey],
        result: &mut FileWritten,
        warn: &mut dyn FnMut(ErrorCode),
    ) -> HandlerResult {
        result.changed = t3dd_base::saturated_u32(
            keys.iter()
                .filter(|key| project_entry(before, **key) != project_entry(after, **key))
                .count(),
        );
        let index = after.decl_index();
        for (_, _, error) in &refused.errors {
            push_refused_entries(index, error, &mut result.refused);
        }
        // Written then refused: an entry the registry refused, never a fault of the reading.
        let written_refused: Vec<SettingKey> = refused
            .errors
            .iter()
            .skip(refused.read)
            .filter_map(|(_, _, error)| error.key.filter(|key| keys.contains(key)))
            .collect();
        let states = written_states(after, AuthorTarget::Project, write, keys, &written_refused)?;
        result.states = states.states;
        for warning in states.warnings {
            warn(warning);
        }
        if !written_refused.is_empty() {
            let names: Vec<String> = written_refused
                .iter()
                .map(|key| after.name(*key).to_owned())
                .collect();
            return Err(written_not_applied(&names));
        }
        Ok(if result.files.is_empty() {
            Applied::Unchanged
        } else {
            Applied::Done
        })
    }

    /// The plan of a write of the settings of the tooling: what the host plans for the same
    /// write, the values judged first on a registry the plan drops; nothing is read but the file
    /// of the repository, nothing is written.
    fn write_plan(write: &AuthorWrite<'_>) -> Result<Plan, CommandError> {
        let root = writable_repository()?;
        let mut resolved = resolved(&root)?;
        judged(resolved.registry_mut(), write)?;
        let registry = resolved.registry();
        let catalog = SettingsCatalog::freeze(registry);
        let search = SettingsSearch::freeze(registry, &catalog, &SearchSettings::default());
        Ok(file_write_plan(
            registry,
            &catalog,
            &search,
            AuthorTarget::Project,
            write,
        ))
    }

    /// The write of `dev.setting.save`, the same for the call and its plan: refused when one
    /// name comes twice; none when no value is given.
    fn values_to_save(args: &SettingValues) -> Result<Option<AuthorWrite<'_>>, CommandError> {
        once_each(&args.values)?;
        Ok((!args.values.is_empty()).then_some(AuthorWrite::Values(&args.values)))
    }

    /// Where `dev.setting.schema.generate` writes, the call and its plan alike: refused
    /// `persist.no_data_dir` first without a folder of data, then outside a repository, then a
    /// path the host refuses, by its own check (`project_path_fits`).
    fn schema_place(args: &SchemaGenerateArgs) -> Result<&str, CommandError> {
        writable_repository()?;
        let path = args.path.as_deref().unwrap_or(SCHEMA_PATH_DEFAULT);
        project_path_fits(path)?;
        Ok(path)
    }

    /// The values of `dev.setting.save`, refused when one name comes twice: a line of the file
    /// takes one value of a call.
    fn once_each(values: &[NamedValue]) -> Result<(), CommandError> {
        let mut seen = HashSet::with_capacity(values.len());
        match values
            .iter()
            .find(|value| !seen.insert(value.name.as_str()))
        {
            Some(twice) => Err(CommandError::built(
                codes::INVALID_ARGUMENTS,
                &BUILT,
                format!(
                    "{} is given twice: a line of the file takes one value of a call",
                    twice.name
                ),
                vec![(NAME_DETAIL, BuiltDetail::Text(twice.name.clone()))],
            )),
            None => Ok(()),
        }
    }

    /// Give the schema of the settings of the tooling, JSON Schema 2020-12, or only its
    /// fingerprint.
    ///
    /// The answer of `setting.get_schema` of a host, on the registry of the tooling: `index`
    /// gives the names, the types, the bounds and one line of description; `full` every
    /// description.
    #[command(name = "dev.setting.describe", effect = observe, phase = immediate,
              scope = global, idempotent, errors = READ_CODES,
              example(args = r#"{"format":"index"}"#),
              example(args = r#"{"format":"full","fingerprint_only":true}"#))]
    pub fn describe(
        args: &SchemaArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<SchemaResult, CommandError> {
        let resolved = resolved(&repository()?)?;
        Ok(schema_answer(
            &SettingsCatalog::freeze(resolved.registry()),
            args,
        ))
    }

    /// List the settings of the tooling, a page at a time, with their value and its source.
    ///
    /// The answer of `setting.list` of a host: filtered by prefix, group, value changed from the
    /// default; `next` is the cursor of the next page. The sources are the default, the
    /// repository (`settings/project.toml`) and the session; nothing waits for a reload.
    #[command(name = "dev.setting.list", effect = observe, phase = immediate,
              scope = global, idempotent, errors = LIST_CODES,
              example(args = "{}"), example(args = r#"{"prefix":"dev.check.","limit":10}"#))]
    pub fn list(args: &ListArgs, _ctx: &ObserveCtx<'_>) -> Result<ListResult, CommandError> {
        let resolved = resolved(&repository()?)?;
        let registry = resolved.registry();
        settings_page(
            registry,
            &NameOrder::of(registry.decl_index()),
            args,
            FileSettings::LIST_PAGE_SIZE_DEFAULT,
        )
    }

    /// Give each source of a value of a setting of the tooling, and the one that wins.
    ///
    /// The answer of `setting.source.list` of a host: the default, the repository and the
    /// session, each with its value, and what would come back if the winning value went.
    #[command(name = "dev.setting.source.list", effect = observe, phase = immediate,
              scope = global, idempotent, errors = READ_CODES,
              example(args = r#"{"name":"dev.check.tail_lines"}"#))]
    pub fn source_list(
        args: &NameArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<ProvenanceResult, CommandError> {
        let resolved = resolved(&repository()?)?;
        setting_provenance(resolved.registry(), args)
    }

    /// Set a value of the tooling in `settings/project.toml` of the repository, keeping its form.
    ///
    /// Judged as `setting.project.set` judges it; the line written, its comments and the order
    /// of the file kept, the former version kept in the reserve of the tooling. Takes effect at
    /// the next call of the tool that reads it.
    #[command(name = "dev.setting.set", effect = persist, phase = immediate,
              no_way_back(reason = "the former file, but for its copy in the reserve of the tooling"),
              scope = global, idempotent, errors = AUTHOR_CODES,
              example(args = r#"{"name":"dev.check.tail_lines","value":"40"}"#))]
    pub fn set(
        args: &ProjectSetArgs,
        result: &mut FileWritten,
        ctx: &mut PersistCtx<'_>,
    ) -> HandlerResult {
        write_file(
            &AuthorWrite::Set {
                name: &args.name,
                value: &args.value,
            },
            result,
            ctx,
        )
    }

    /// The value written in the repository.
    #[plan]
    pub fn set_plan(args: &ProjectSetArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        write_plan(&AuthorWrite::Set {
            name: &args.name,
            value: &args.value,
        })
    }

    /// Remove values of the tooling from `settings/project.toml`: by name, by prefix, or all.
    ///
    /// Each removed line goes with its comment, the others kept; the former version kept in the
    /// reserve of the tooling. The answer speaks only of the settings the file held.
    #[command(name = "dev.setting.clear", effect = persist, phase = immediate,
              no_way_back(reason = "the former file, but for its copy in the reserve of the tooling"),
              scope = global, idempotent, errors = AUTHOR_CODES,
              example(args = r#"{"names":["dev.check.tail_lines"]}"#))]
    pub fn clear(
        args: &NamesArgs,
        result: &mut FileWritten,
        ctx: &mut PersistCtx<'_>,
    ) -> HandlerResult {
        write_file(&AuthorWrite::Clear(args), result, ctx)
    }

    /// The values removed from the repository.
    #[plan]
    pub fn clear_plan(args: &NamesArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        write_plan(&AuthorWrite::Clear(args))
    }

    /// Write several values of the tooling to `settings/project.toml` at once.
    ///
    /// One write of the file and one kept copy for all the values; each judged as
    /// `setting.project.set` judges it, those of one set together. A name given twice is
    /// refused; no value answers `unchanged`.
    #[command(name = "dev.setting.save", effect = persist, phase = immediate,
              no_way_back(reason = "the former file, but for its copy in the reserve of the tooling"),
              scope = global, idempotent, errors = AUTHOR_CODES,
              example(args = r#"{"values":[{"name":"dev.check.tail_lines","value":"40"}]}"#))]
    pub fn save(
        args: &SettingValues,
        result: &mut FileWritten,
        ctx: &mut PersistCtx<'_>,
    ) -> HandlerResult {
        match values_to_save(args)? {
            Some(write) => write_file(&write, result, ctx),
            None => Ok(Applied::Unchanged),
        }
    }

    /// The values written together in the repository.
    #[plan]
    pub fn save_plan(args: &SettingValues, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        match values_to_save(args)? {
            Some(write) => write_plan(&write),
            None => Ok(Plan {
                summary: "writes nothing: no value is given".to_owned(),
                ..Plan::default()
            }),
        }
    }

    /// Write the schema of the settings of the tooling in the repository, for the editors of
    /// TOML.
    ///
    /// Written at the path a file the tool makes names on its first line unless a path is
    /// given, the former file kept in the reserve of the tooling; `unchanged` when the file
    /// holds the schema already.
    #[command(name = "dev.setting.schema.generate", effect = persist, phase = immediate,
              no_way_back(reason = "the former file, but for its copy in the reserve of the tooling"),
              scope = global, idempotent, errors = SCHEMA_CODES, example(args = "{}"))]
    pub fn schema_generate(
        args: &SchemaGenerateArgs,
        result: &mut SchemaWritten,
        ctx: &mut PersistCtx<'_>,
    ) -> HandlerResult {
        let path = schema_place(args)?;
        let declared = declared()?;
        let catalog = SettingsCatalog::freeze(declared.registry());
        let file = schema_file(&catalog, path).map_err(|error| settings_file_error(&error))?;
        result.path = file.path.to_text();
        result.fingerprint = file.fingerprint.to_string();
        // Read no more than the schema and one byte: enough to know the file holds it.
        let held = match ctx.files()?.read_at_most(&file.path, file.bytes.len()) {
            Ok(bytes) => bytes == file.bytes,
            Err(error) if error.not_found => false,
            Err(error) => return Err(error.into_command()),
        };
        if held {
            return Ok(Applied::Unchanged);
        }
        ctx.replace_file(&file.path, file.bytes)?;
        Ok(Applied::Done)
    }

    /// What `dev.setting.schema.generate` would write.
    #[plan]
    pub fn schema_generate_plan(
        args: &SchemaGenerateArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let path = schema_place(args)?;
        Ok(Plan {
            summary: format!("writes the schema of the settings of the tooling at {path}"),
            ..Plan::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::io;
    use std::path::{Path, PathBuf};

    use serde_json::Value;
    use t3dd_base::test_support::{TestFolder, write_file};
    use t3dd_command::settings::SearchSettings;
    use t3dd_command::test_support::{answered_json, result_json};
    use t3dd_command::{Applied, Envelope, Plan, Status, codes};
    use t3dd_reflect::Reflect;
    use t3dd_settings::PROJECT_FILE;
    use t3dd_settings::codes as setting_codes;
    use t3dd_settings::commands::forms::{
        FileWritten, ListArgs, ListResult, NameArgs, NamedValue, ProvenanceResult, SchemaArgs,
        SchemaFormat, SchemaResult, SchemaWritten,
    };
    use t3dd_settings::commands::{
        AuthorFile, AuthorTarget, AuthorWrite, FileSettings, NameOrder, SCHEMA_PATH_DEFAULT,
        SETTING_COMMANDS, SettingsCatalog, SettingsSearch, author_values_to_set, file_write_plan,
        project_path_fits, schema_answer, setting_provenance, settings_page,
    };

    use super::commands::answer_read_back;
    use crate::commands::{TOOLING_RESERVE, Tool};
    use crate::process::{RepositoryRoot, Surroundings};
    use crate::settings::{PROJECT_FILE_INVALID, Resolved, SETS, Session, read_back, resolve};

    /// A file of the repository as its author keeps it: a head comment, a comment over each
    /// value, a comment at the end of a line.
    const COMMENTED: &str = r#"# The settings of the tooling of this repository.
format = "t3dd.settings.v1"

[values]
# The lines kept of a step.
"dev.check.tail_lines" = 20   # tuned by hand

# The files read per batch.
"dev.conformity.files_per_batch" = 64
"#;

    /// The call that sets `dev.check.tail_lines` to 40.
    const SET_TAIL: &str = r#"{"name":"dev.check.tail_lines","value":"40"}"#;

    /// A repository and a folder of data of a test, and the tool that serves them.
    struct Trial {
        folder: TestFolder,
        tool: Tool,
    }

    impl Trial {
        /// A trial whose repository holds `project` as `settings/project.toml` when given, and
        /// whose person has a folder of data when `data`.
        fn new(label: &str, project: Option<&str>, data: bool) -> Self {
            let folder = TestFolder::new(label);
            let repository = folder.path().join("repository");
            if let Err(error) = std::fs::create_dir_all(&repository) {
                panic!("the repository of the test is made: {error}");
            }
            if let Some(text) = project {
                write_file(&repository.join(PROJECT_FILE), text);
            }
            let surroundings = Surroundings {
                is_set: |_| false,
                cargo: OsString::from("cargo"),
                machine_lock: folder.path().join("machine.flock"),
                repository: RepositoryRoot::given(Some(repository)),
                data_folder: data.then(|| folder.path().join("data")),
            };
            let tool = match Tool::with_surroundings(surroundings) {
                Ok(tool) => tool,
                Err(error) => panic!("the tool of the test is made: {error}"),
            };
            Self { folder, tool }
        }

        /// The root of the repository.
        fn repository(&self) -> PathBuf {
            self.folder.path().join("repository")
        }

        /// The reserve of the tooling, under the folder of data.
        fn reserve(&self) -> PathBuf {
            self.folder.path().join("data").join(TOOLING_RESERVE)
        }

        /// The text of `settings/project.toml`; none when there is none.
        fn project(&self) -> Option<String> {
            std::fs::read_to_string(self.repository().join(PROJECT_FILE)).ok()
        }

        /// The envelope of a call of `name` with `args`, a dry run when `dry_run`.
        fn answer(&self, name: &str, args: &str, dry_run: bool) -> Box<Envelope> {
            match self.tool.call(name, args, dry_run, Box::new(io::sink())).0 {
                Ok(envelope) => envelope,
                Err(message) => panic!("{name} ends in the call: {message}"),
            }
        }

        /// The envelope of a call of `name` with `args`.
        fn call(&self, name: &str, args: &str) -> Box<Envelope> {
            self.answer(name, args, false)
        }

        /// The envelope of a dry run of `name` with `args`.
        fn dry_run(&self, name: &str, args: &str) -> Box<Envelope> {
            self.answer(name, args, true)
        }

        /// The envelope of `envelope` as JSON.
        fn json_of(&self, envelope: &Envelope) -> Value {
            match serde_json::from_str(&envelope.to_json(&self.tool.registry)) {
                Ok(value) => value,
                Err(error) => panic!("the envelope reads as JSON: {error}"),
            }
        }

        /// The settings of the tooling of the repository, without a session.
        fn resolved(&self) -> Resolved {
            match resolve(&self.repository(), &Session::new()) {
                Ok(resolved) => resolved,
                Err(error) => panic!("the settings of the repository resolve: {error:?}"),
            }
        }
    }

    /// Every file under `folder`; none when it is absent.
    fn files_under(folder: &Path) -> Vec<PathBuf> {
        let mut files = Vec::new();
        let mut folders = vec![folder.to_path_buf()];
        while let Some(at) = folders.pop() {
            let Ok(entries) = std::fs::read_dir(&at) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    files.push(path);
                }
            }
        }
        files.sort();
        files
    }

    /// The kept copies of `settings/project.toml` in the reserve of `trial`.
    fn copies(trial: &Trial) -> Vec<PathBuf> {
        // Its name with the separator of the system.
        let named = PROJECT_FILE.replace('/', std::path::MAIN_SEPARATOR_STR);
        files_under(&trial.reserve())
            .into_iter()
            .filter(|path| path.to_string_lossy().contains(&named))
            .collect()
    }

    /// The result of `envelope` as `T`; a failure of the test when it has none.
    fn result<T: Reflect + Clone + 'static>(envelope: &Envelope) -> T {
        match envelope.result_as::<T>() {
            Some(result) => result.clone(),
            None => panic!("a result of its form: {envelope:?}"),
        }
    }

    /// The lines of `after` that are not in `before`, and those of `before` not in `after`.
    fn changed_lines<'a>(before: &'a str, after: &'a str) -> (Vec<&'a str>, Vec<&'a str>) {
        let added = after
            .lines()
            .filter(|line| !before.lines().any(|old| old == *line));
        let removed = before
            .lines()
            .filter(|line| !after.lines().any(|new| new == *line));
        (added.collect(), removed.collect())
    }

    /// The declaration of the command `name` among `decls`.
    fn decl_of(
        mut decls: impl Iterator<Item = &'static t3dd_command::CommandDecl>,
        name: &str,
    ) -> &'static t3dd_command::CommandDecl {
        match decls.find(|decl| decl.name == name) {
            Some(decl) => decl,
            None => panic!("{name} is declared"),
        }
    }

    #[test]
    fn dev_setting_list_answers_what_a_call_without_arguments_takes() {
        let trial = Trial::new("dev-setting-list", None, true);
        let envelope = trial.call("dev.setting.list", "{}");
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
        let page: ListResult = result(&envelope);
        // One page holds every setting of the registry of the tooling: the page size of the
        // host, not that of a setting of the editor.
        let held = trial.resolved().registry().decl_index().len();
        assert_eq!(page.rows.len(), held);
        assert!(held <= usize::try_from(FileSettings::LIST_PAGE_SIZE_DEFAULT).unwrap_or(0));
        assert_eq!(page.next, None);
        for set in SETS {
            for setting in set.settings {
                assert!(
                    page.rows.iter().any(|row| row.name == setting.name),
                    "{}",
                    setting.name
                );
            }
        }
    }

    #[test]
    fn dev_setting_describe_covers_every_set_of_the_tooling() {
        let trial = Trial::new("dev-setting-describe", None, true);
        let envelope = trial.call("dev.setting.describe", r#"{"format":"full"}"#);
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
        let answer: SchemaResult = result(&envelope);
        let schema: Value = match serde_json::from_str(&answer.schema) {
            Ok(schema) => schema,
            Err(error) => panic!("the schema reads as JSON: {error}"),
        };
        for set in SETS {
            let domain = &schema["x-t3dd-domains"][set.domain];
            assert!(
                domain.is_object(),
                "the set {} is in the schema",
                set.domain
            );
            for setting in set.settings {
                let listed = domain["settings"]
                    .as_array()
                    .is_some_and(|names| names.iter().any(|name| name == setting.name));
                assert!(listed, "{} is in its set", setting.name);
                let sentence = schema["$defs"][setting.name]["description"].as_str();
                assert!(
                    sentence.is_some_and(|text| !text.is_empty()),
                    "{} has its sentence",
                    setting.name
                );
            }
        }
    }

    /// The command of the host whose forms a command `dev.setting.*` takes.
    const FORMS_OF_THE_HOST: &[(&str, &str)] = &[
        ("dev.setting.describe", "setting.get_schema"),
        ("dev.setting.list", "setting.list"),
        ("dev.setting.source.list", "setting.source.list"),
        ("dev.setting.set", "setting.project.set"),
        ("dev.setting.clear", "setting.project.clear"),
        ("dev.setting.schema.generate", "setting.schema.generate"),
    ];

    #[test]
    fn dev_setting_answers_are_the_forms_of_the_host() {
        let trial = Trial::new("dev-setting-forms", Some(COMMENTED), true);
        for (tool_name, host_name) in FORMS_OF_THE_HOST {
            let ours = decl_of(trial.tool.registry.decls(), tool_name);
            let host = decl_of(SETTING_COMMANDS.commands.iter().copied(), host_name);
            assert_eq!(ours.args.stable_name, host.args.stable_name, "{tool_name}");
            assert_eq!(
                ours.result.stable_name, host.result.stable_name,
                "{tool_name}"
            );
        }
        // The one form of its own: the values of `dev.setting.save`; its result that of a write
        // of a file of the author.
        let save = decl_of(trial.tool.registry.decls(), "dev.setting.save");
        let set = decl_of(
            SETTING_COMMANDS.commands.iter().copied(),
            "setting.project.set",
        );
        assert_eq!(save.args.stable_name, "dev.setting_values");
        assert_eq!(save.result.stable_name, set.result.stable_name);
        // The answers are those of the functions of the host on the same registry, byte for
        // byte.
        let resolved = trial.resolved();
        let registry = resolved.registry();
        let order = NameOrder::of(registry.decl_index());
        for (text, args) in [
            ("{}", ListArgs::default()),
            (
                r#"{"prefix":"dev.check.","limit":1}"#,
                ListArgs {
                    prefix: Some("dev.check.".to_owned()),
                    limit: 1,
                    ..ListArgs::default()
                },
            ),
            (
                r#"{"changed_only":true}"#,
                ListArgs {
                    changed_only: true,
                    ..ListArgs::default()
                },
            ),
        ] {
            let page = settings_page(
                registry,
                &order,
                &args,
                FileSettings::LIST_PAGE_SIZE_DEFAULT,
            );
            let Ok(page) = page else {
                panic!("the page of the host: {page:?}");
            };
            assert_eq!(
                answered_json(&trial.call("dev.setting.list", text)),
                result_json(&page),
                "{text}"
            );
        }
        let name = NameArgs {
            name: "dev.check.tail_lines".to_owned(),
        };
        let provenance: Result<ProvenanceResult, _> = setting_provenance(registry, &name);
        let Ok(provenance) = provenance else {
            panic!("the provenance of the host: {provenance:?}");
        };
        assert_eq!(
            answered_json(&trial.call(
                "dev.setting.source.list",
                r#"{"name":"dev.check.tail_lines"}"#
            )),
            result_json(&provenance)
        );
        let catalog = SettingsCatalog::freeze(registry);
        let full = SchemaArgs {
            format: SchemaFormat::Full,
            ..SchemaArgs::default()
        };
        assert_eq!(
            answered_json(&trial.call("dev.setting.describe", r#"{"format":"full"}"#)),
            result_json(&schema_answer(&catalog, &full))
        );
    }

    #[test]
    fn dev_setting_save_writes_the_file_once_and_keeps_its_comments() {
        let trial = Trial::new("dev-setting-save", Some(COMMENTED), true);
        let save = r#"{"values":[{"name":"dev.check.tail_lines","value":"40"},{"name":"dev.build_time.trials","value":"7"}]}"#;
        let envelope = trial.call("dev.setting.save", save);
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
        let written: FileWritten = result(&envelope);
        assert_eq!(written.files, vec![format!("project:{PROJECT_FILE}")]);
        assert_eq!(written.changed, 2);
        assert_eq!(written.version, None);
        assert_eq!(written.states.len(), 2);
        // One write, one copy: the former version.
        assert_eq!(copies(&trial).len(), 1);
        let after = trial.project().unwrap_or_default();
        let (added, removed) = changed_lines(COMMENTED, &after);
        assert_eq!(
            added,
            vec![
                r#""dev.check.tail_lines" = 40   # tuned by hand"#,
                r#""dev.build_time.trials" = 7"#
            ]
        );
        assert_eq!(
            removed,
            vec![r#""dev.check.tail_lines" = 20   # tuned by hand"#]
        );
        // The value removed in the next call: its line goes with the comment over it, every
        // other comment stays.
        let envelope = trial.call(
            "dev.setting.clear",
            r#"{"names":["dev.conformity.files_per_batch"]}"#,
        );
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
        let cleared = trial.project().unwrap_or_default();
        let (added, removed) = changed_lines(&after, &cleared);
        assert!(added.is_empty(), "{added:?}");
        let gone = "# The files read per batch.";
        assert_eq!(
            removed,
            vec![gone, r#""dev.conformity.files_per_batch" = 64"#]
        );
        for comment in COMMENTED
            .lines()
            .filter(|line| line.starts_with('#') && *line != gone)
        {
            assert!(cleared.contains(comment), "{comment}");
        }
        assert_eq!(copies(&trial).len(), 2);
        // The same values again: nothing written, no copy.
        let envelope = trial.call("dev.setting.save", save);
        assert_eq!(envelope.status, Status::Unchanged, "{envelope:?}");
        assert_eq!(trial.project().unwrap_or_default(), cleared);
        assert_eq!(copies(&trial).len(), 2);
        // Read at the next call.
        let page: ListResult =
            result(&trial.call("dev.setting.list", r#"{"prefix":"dev.check.tail_lines"}"#));
        assert_eq!(page.rows.first().map(|row| row.value.as_str()), Some("40"));
    }

    #[test]
    fn dev_setting_set_dry_run_plans_and_writes_nothing() {
        let trial = Trial::new("dev-setting-dry-run", Some(COMMENTED), true);
        let planned = trial.dry_run("dev.setting.set", SET_TAIL);
        assert_eq!(planned.status, Status::Done, "{planned:?}");
        let plan: Plan = result(&planned);
        // The plan of the host for the same write, on the same registry.
        let resolved = trial.resolved();
        let registry = resolved.registry();
        let catalog = SettingsCatalog::freeze(registry);
        let search = SettingsSearch::freeze(registry, &catalog, &SearchSettings::default());
        let expected = file_write_plan(
            registry,
            &catalog,
            &search,
            AuthorTarget::Project,
            &AuthorWrite::Set {
                name: "dev.check.tail_lines",
                value: "40",
            },
        );
        assert_eq!(plan, expected);
        assert!(
            plan.summary.contains("dev.check.tail_lines = 40"),
            "{plan:?}"
        );
        assert_eq!(trial.project().as_deref(), Some(COMMENTED));
        assert!(files_under(&trial.reserve()).is_empty());
        // A value refused is refused by the dry run too.
        let planned = trial.dry_run(
            "dev.setting.set",
            r#"{"name":"dev.build_time.trials","value":"0"}"#,
        );
        assert_eq!(planned.status, Status::Failed, "{planned:?}");
    }

    #[test]
    fn dev_setting_set_refused_writes_nothing() {
        let trial = Trial::new("dev-setting-refused", Some(COMMENTED), true);
        for (name, value, code) in [
            ("dev.check.no_such_setting", "1", setting_codes::UNKNOWN),
            ("dev.build_time.trials", "0", setting_codes::OUT_OF_RANGE),
            // A setting the session alone gives: the tooling declares no rule of a set.
            (
                "dev.conformity.header_stem_chars",
                "3",
                setting_codes::SOURCE_NOT_ALLOWED,
            ),
        ] {
            let args = format!(r#"{{"name":"{name}","value":"{value}"}}"#);
            let envelope = trial.call("dev.setting.set", &args);
            assert_eq!(envelope.status, Status::Failed, "{envelope:?}");
            assert_eq!(envelope.error_code(), Some(code), "{name}");
            // The code and the message of the host's judgment.
            let mut resolved = trial.resolved();
            let given = [NamedValue {
                name: name.to_owned(),
                value: value.to_owned(),
            }];
            let refused =
                author_values_to_set(resolved.registry_mut(), AuthorTarget::Project, &given);
            let Err(refused) = refused else {
                panic!("the host refuses {name} = {value}");
            };
            assert_eq!(envelope.error.as_ref(), Some(&refused), "{name}");
            assert_eq!(trial.project().as_deref(), Some(COMMENTED));
            assert!(files_under(&trial.reserve()).is_empty());
        }
    }

    #[test]
    fn dev_setting_set_never_writes_all_projects() {
        let trial = Trial::new("dev-setting-not-global", None, true);
        let envelope = trial.call("dev.setting.set", SET_TAIL);
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
        let written: FileWritten = result(&envelope);
        assert_eq!(written.files, vec![format!("project:{PROJECT_FILE}")]);
        // Only the repository and the reserve hold files: no file for all the projects.
        for file in files_under(trial.folder.path()) {
            assert!(
                file.starts_with(trial.repository()) || file.starts_with(trial.reserve()),
                "{}",
                file.display()
            );
        }
        // The registry of the tooling has no file for all the projects to aim at.
        let resolved = trial.resolved();
        assert!(AuthorFile::of(resolved.registry(), AuthorTarget::AllProjects, None).is_err());
    }

    #[test]
    fn dev_setting_save_refuses_one_name_twice() {
        let trial = Trial::new("dev-setting-twice", Some(COMMENTED), true);
        let args = r#"{"values":[{"name":"dev.check.tail_lines","value":"40"},{"name":"dev.check.tail_lines","value":"41"}]}"#;
        for envelope in [
            trial.call("dev.setting.save", args),
            trial.dry_run("dev.setting.save", args),
        ] {
            assert_eq!(envelope.error_code(), Some(codes::INVALID_ARGUMENTS));
            let answer = trial.json_of(&envelope);
            assert_eq!(
                answer["error"]["details"]["name"], "dev.check.tail_lines",
                "{answer}"
            );
        }
        assert_eq!(trial.project().as_deref(), Some(COMMENTED));
        assert!(files_under(&trial.reserve()).is_empty());
        // No value: nothing read, nothing written.
        let envelope = trial.call("dev.setting.save", r#"{"values":[]}"#);
        assert_eq!(envelope.status, Status::Unchanged, "{envelope:?}");
    }

    #[test]
    fn dev_setting_clear_says_only_what_the_file_held() {
        let trial = Trial::new("dev-setting-clear", Some(COMMENTED), true);
        let envelope = trial.call("dev.setting.clear", r#"{"all":true}"#);
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
        let written: FileWritten = result(&envelope);
        let mut named: Vec<&str> = written
            .states
            .iter()
            .map(|state| state.name.as_str())
            .collect();
        named.sort_unstable();
        assert_eq!(
            named,
            vec!["dev.check.tail_lines", "dev.conformity.files_per_batch"]
        );
        assert_eq!(written.changed, 2);
    }

    #[test]
    fn dev_setting_copies_go_to_the_reserve_of_the_tooling() {
        let trial = Trial::new("dev-setting-reserve", Some(COMMENTED), true);
        let envelope = trial.call("dev.setting.set", SET_TAIL);
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
        let kept = copies(&trial);
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert_eq!(
            kept.first()
                .and_then(|copy| std::fs::read_to_string(copy).ok())
                .as_deref(),
            Some(COMMENTED)
        );
        // Nothing under the reserve of the engine, in the same folder of data.
        for file in files_under(&trial.folder.path().join("data")) {
            assert!(file.starts_with(trial.reserve()), "{}", file.display());
        }
        assert_eq!(trial.tool.registry.backup_dir(), Some(trial.reserve()));
    }

    #[test]
    fn dev_setting_without_a_folder_of_data_says_no_data_dir_and_reads_nothing() {
        // A file that does not read: read, it would answer `dev.settings.project_file_invalid`.
        let unreadable = "this is not = = toml";
        let trial = Trial::new("dev-setting-no-data", Some(unreadable), false);
        for (name, args) in [
            ("dev.setting.set", SET_TAIL),
            ("dev.setting.clear", r#"{"all":true}"#),
            (
                "dev.setting.save",
                r#"{"values":[{"name":"dev.check.tail_lines","value":"40"}]}"#,
            ),
            ("dev.setting.schema.generate", "{}"),
        ] {
            for envelope in [trial.call(name, args), trial.dry_run(name, args)] {
                assert_eq!(envelope.error_code(), Some(codes::NO_DATA_DIR), "{name}");
                let answer = trial.json_of(&envelope);
                assert!(
                    answer["error"]["details"]["reason"]
                        .as_str()
                        .is_some_and(|reason| reason.contains("no folder of data")),
                    "{answer}"
                );
            }
        }
        assert_eq!(trial.project().as_deref(), Some(unreadable));
        assert_eq!(files_under(trial.folder.path()).len(), 1);
        // A read reads the file, and says it does not read.
        let envelope = trial.call("dev.setting.list", "{}");
        assert_eq!(envelope.error_code(), Some(PROJECT_FILE_INVALID));
    }

    #[test]
    fn dev_setting_list_pages_with_its_cursor() {
        let trial = Trial::new("dev-setting-pages", None, true);
        let held = trial.resolved().registry().decl_index().len();
        let mut seen: Vec<String> = Vec::new();
        let mut args = r#"{"limit":10}"#.to_owned();
        loop {
            let page: ListResult = result(&trial.call("dev.setting.list", &args));
            seen.extend(page.rows.iter().map(|row| row.name.clone()));
            match page.next {
                Some(next) => {
                    assert_eq!(page.rows.len(), 10);
                    args = format!(r#"{{"limit":10,"cursor":"{next}"}}"#);
                }
                None => {
                    assert!(
                        page.rows.len() < 10 || held.is_multiple_of(10),
                        "{}",
                        page.rows.len()
                    );
                    break;
                }
            }
        }
        assert_eq!(seen.len(), held);
        let mut once = seen.clone();
        once.sort();
        once.dedup();
        assert_eq!(once.len(), held);
    }

    /// A tool whose root of the repository is read, at its first use, from `start`, a folder of a
    /// test; with a folder of data under it.
    fn tool_started_in(folder: &TestFolder, start: &Path) -> Tool {
        let surroundings = Surroundings {
            is_set: |_| false,
            cargo: OsString::from("cargo"),
            machine_lock: folder.path().join("machine.flock"),
            repository: RepositoryRoot::of_folder(Ok(start.to_path_buf())),
            data_folder: Some(folder.path().join("data")),
        };
        match Tool::with_surroundings(surroundings) {
            Ok(tool) => tool,
            Err(error) => panic!("the tool of the test is made: {error}"),
        }
    }

    /// The envelope of a call of `name` with `args` on `tool`.
    fn called(tool: &Tool, name: &str, args: &str) -> Box<Envelope> {
        match tool.call(name, args, false, Box::new(io::sink())).0 {
            Ok(envelope) => envelope,
            Err(message) => panic!("{name} ends in the call: {message}"),
        }
    }

    #[test]
    fn the_catalogue_and_the_help_never_read_the_root_of_the_repository() {
        // A folder of a test, in a repository or not: what holds it is not what is proved.
        let folder = TestFolder::new("dev-setting-lazy-root");
        let tool = tool_started_in(&folder, folder.path());
        // What the entry points `catalog` and `help` do: the registry made and frozen, its
        // storage with it, then the catalogue or the help written.
        assert!(!tool.registry.catalog().full.is_empty());
        assert!(!crate::commands::help(&tool.registry).is_empty());
        assert!(!tool.surroundings.repository.was_read());
        // A command of the repository reads it, once, for the copies of the surroundings too.
        called(&tool, "dev.setting.list", "{}");
        assert!(tool.surroundings.repository.was_read());
    }

    #[test]
    fn the_store_of_a_repository_is_no_repository() {
        // Inside the `.git` of a repository, git gives no root: no repository, never a failure.
        let folder = TestFolder::new("dev-setting-in-a-store");
        let store = folder.path().join("repository").join(".git");
        if let Err(error) = std::fs::create_dir_all(&store) {
            panic!("the store of the test is made: {error}");
        }
        let tool = tool_started_in(&folder, &store);
        assert_eq!(tool.surroundings.repository.read(), Ok(None));
        let envelope = called(&tool, "dev.setting.list", "{}");
        assert_eq!(
            envelope.error_code(),
            Some(PROJECT_FILE_INVALID),
            "{envelope:?}"
        );
    }

    #[test]
    fn a_work_tree_made_under_a_store_is_a_work_tree() {
        // A work tree under the `.git` of a repository holds its own `.git`, met first: git is
        // asked (here it refuses the made-up link), never « outside a repository ».
        let folder = TestFolder::new("dev-setting-tree-under-a-store");
        let tree = folder.path().join("repository").join(".git").join("wt");
        write_file(&tree.join(".git"), "not a link to a repository\n");
        let tool = tool_started_in(&folder, &tree);
        assert!(
            tool.surroundings.repository.read().is_err(),
            "{:?}",
            tool.surroundings.repository.read()
        );
    }

    #[test]
    fn a_root_that_cannot_be_read_says_why_and_is_no_absence() {
        // A `.git` git refuses: the root cannot be read, which is not « outside a repository ».
        let folder = TestFolder::new("dev-setting-broken-root");
        write_file(&folder.path().join(".git"), "not a link to a repository\n");
        let tool = tool_started_in(&folder, folder.path());
        let envelope = called(&tool, "dev.setting.list", "{}");
        assert_eq!(envelope.error_code(), Some(codes::INTERNAL), "{envelope:?}");
        assert!(
            envelope
                .error_text()
                .is_some_and(|text| text.contains("the root of the repository cannot be read")),
            "{envelope:?}"
        );
        // Nothing of git is taken for its absence.
        assert!(!matches!(tool.surroundings.repository.read(), Ok(None)));
    }

    #[test]
    fn a_write_read_back_with_an_entry_refused_says_it() {
        // A file whose entry the registry refuses once read: the session alone gives it.
        let refused_text = format!("{COMMENTED}\n\"dev.conformity.header_stem_chars\" = 3\n");
        let trial = Trial::new("dev-setting-read-back", Some(&refused_text), true);
        let (after, refused) = match read_back(&trial.repository()) {
            Ok(read) => read,
            Err(error) => panic!("the file is read back whole: {error:?}"),
        };
        assert!(!refused.errors.is_empty());
        let key_of = |name: &str| match after.registry().decl_index().lookup(name) {
            t3dd_settings::Lookup::Found { key, .. } => key,
            _ => panic!("{name} is declared"),
        };
        let tail = key_of("dev.check.tail_lines");
        // The file is the same before and after the write: one reading is both.
        let before = after.registry();
        // The write answered as the host answers it, against `refused` once read back.
        let answer = |refused: &crate::settings::Refused,
                      write: &AuthorWrite<'_>,
                      key: t3dd_settings::SettingKey| {
            let mut result = FileWritten {
                files: vec![format!("project:{PROJECT_FILE}")],
                ..FileWritten::default()
            };
            let answered = answer_read_back(
                before,
                (after.registry(), refused),
                write,
                &[key],
                &mut result,
                &mut |_| {},
            );
            (answered, result)
        };
        // The write done, the entry refused said.
        let done_with_stem_refused =
            |(answered, result): (t3dd_command::HandlerResult, FileWritten)| {
                assert_eq!(answered, Ok(Applied::Done));
                assert!(
                    result
                        .refused
                        .iter()
                        .any(|entry| entry.name == "dev.conformity.header_stem_chars"),
                    "{result:?}"
                );
            };
        // Another entry refused: the write is done, the entry said.
        let write = AuthorWrite::Set {
            name: "dev.check.tail_lines",
            value: "20",
        };
        done_with_stem_refused(answer(&refused, &write, tail));
        // The entry written refused once read back, by the reading of the file (the source does
        // not take it): a fault of the reading, counted as the host counts it, never a refusal
        // of the registry; the write is done, the entry said, as the host answers. The count of
        // the faults of the preparation of the source is proved where the freeze counts them
        // (`the_freeze_counts_the_faults_of_the_reading_as_a_swap_counts_them`, `t3dd_settings`):
        // a file of TOML gives no setting twice to the tooling, which has no former name.
        let stem = key_of("dev.conformity.header_stem_chars");
        assert!(
            refused.errors[..refused.read]
                .iter()
                .any(|(_, _, error)| error.key == Some(stem)),
            "{:?}",
            refused.errors
        );
        let write = AuthorWrite::Set {
            name: "dev.conformity.header_stem_chars",
            value: "3",
        };
        done_with_stem_refused(answer(&refused, &write, stem));
        // The same entry taken as a refusal of the registry (no fault of the reading): the
        // guard the tooling cannot reach by a file, written then refused, the call failed.
        let by_the_registry = crate::settings::Refused {
            read: 0,
            errors: refused.errors.clone(),
        };
        let (answered, _) = answer(&by_the_registry, &write, stem);
        assert!(
            format!("{answered:?}").contains("written_not_applied"),
            "{answered:?}"
        );
    }

    #[test]
    fn the_path_of_the_schema_is_judged_as_the_host_judges_it() {
        // Within the characters of the argument, past the bytes of a path.
        let long = format!("{}.json", "\u{20ac}".repeat(1500));
        for path in ["/.t3dd/schema/x.json/", "a//b.json", long.as_str()] {
            let args = serde_json::json!({ "path": path }).to_string();
            let refused = match project_path_fits(path) {
                Err(refused) => refused,
                Ok(()) => panic!("the host refuses {path}"),
            };
            let trial = Trial::new("dev-setting-schema-path", None, true);
            for envelope in [
                trial.call("dev.setting.schema.generate", &args),
                trial.dry_run("dev.setting.schema.generate", &args),
            ] {
                assert_eq!(envelope.error.as_ref(), Some(&refused), "{path}");
            }
            assert!(files_under(&trial.repository()).is_empty(), "{path}");
        }
    }

    #[test]
    fn the_schema_is_written_whatever_the_file_of_the_settings_holds() {
        let trial = Trial::new(
            "dev-setting-schema-broken",
            Some("this is not = = toml"),
            true,
        );
        let envelope = trial.call("dev.setting.schema.generate", "{}");
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
        assert!(trial.repository().join(SCHEMA_PATH_DEFAULT).is_file());
        let planned = trial.dry_run("dev.setting.schema.generate", "{}");
        assert_eq!(planned.status, Status::Done, "{planned:?}");
    }

    #[test]
    fn the_commands_read_the_root_the_storage_writes() {
        let trial = Trial::new("dev-setting-root", None, true);
        // The folder the tests run in is not the repository of the trial.
        let here = std::env::current_dir().unwrap_or_default();
        assert!(!here.starts_with(trial.folder.path()));
        let envelope = trial.call(
            "dev.setting.set",
            r#"{"name":"dev.check.tail_lines","value":"33"}"#,
        );
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
        assert!(trial.project().is_some_and(|text| text.contains("= 33")));
        let page: ListResult =
            result(&trial.call("dev.setting.list", r#"{"prefix":"dev.check.tail_lines"}"#));
        let row = page.rows.first();
        assert_eq!(row.map(|row| row.value.as_str()), Some("33"));
        assert_eq!(row.map(|row| row.source.as_str()), Some("project"));
    }

    #[test]
    fn a_file_made_by_the_tool_names_the_schema_of_its_default_path() {
        let trial = Trial::new("dev-setting-directive", None, true);
        let envelope = trial.call("dev.setting.set", SET_TAIL);
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
        let made = trial.project().unwrap_or_default();
        let named = made
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("#:schema "))
            .unwrap_or_default()
            .to_owned();
        assert!(named.ends_with(SCHEMA_PATH_DEFAULT), "{named}");
        // The schema written at that very path, without an argument.
        let envelope = trial.call("dev.setting.schema.generate", "{}");
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
        let written: SchemaWritten = result(&envelope);
        assert_eq!(written.path, format!("project:{SCHEMA_PATH_DEFAULT}"));
        let path = trial.repository().join(SCHEMA_PATH_DEFAULT);
        // The directive, read from the folder of the file, names the schema written.
        let from_the_file = trial.repository().join(PROJECT_FILE);
        let named = from_the_file
            .parent()
            .map(|folder| folder.join(&named))
            .and_then(|named| named.canonicalize().ok());
        assert_eq!(named, path.canonicalize().ok());
        let schema: Value = match std::fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|text| serde_json::from_str(&text).map_err(|error| error.to_string()))
        {
            Ok(schema) => schema,
            Err(error) => panic!("the schema is written as JSON: {error}"),
        };
        // It validates the file: its format and its value, read as JSON.
        let validator = match jsonschema::validator_for(&schema) {
            Ok(validator) => validator,
            Err(error) => panic!("the schema is one: {error}"),
        };
        let file = serde_json::json!({
            "format": "t3dd.settings.v1",
            "values": { "dev.check.tail_lines": 40 },
        });
        assert!(validator.is_valid(&file));
        let wrong = serde_json::json!({ "values": { "dev.check.tail_lines": "forty" } });
        assert!(!validator.is_valid(&wrong));
        // Written again: the file holds it already.
        let envelope = trial.call("dev.setting.schema.generate", "{}");
        assert_eq!(envelope.status, Status::Unchanged, "{envelope:?}");
    }
}

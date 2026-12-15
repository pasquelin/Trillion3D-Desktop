//! The answers of the commands of the files of the author, one public function each, which the
//! host calls and a tool calls on a registry it froze (`docs/design/reglages.md`, amendment 52):
//! the same bytes from both, the same refusals, a page whose cost does not grow with the registry,
//! and a write of a file of the author by a command `persist` of a tool.

#[cfg(feature = "author-files")]
use core::cell::RefCell;
#[cfg(feature = "author-files")]
use std::sync::Arc;

use t3dd_base::test_support::{Outcome, name_key};
use t3dd_base::{HostKind, HostProfile, ModuleName};
#[cfg(feature = "author-files")]
use t3dd_command::test_support::{HeldJobs, interface_person, test_command_settings};
#[cfg(feature = "author-files")]
use t3dd_command::{
    CallRequest, CallSource, CallTicket, HostFacts, MemoryStorage, Plan, Registry, RegistryBuilder,
    Status, StoragePath,
};
use t3dd_command::{Envelope, published};
use t3dd_reflect::Reflect;
#[cfg(feature = "author-files")]
use t3dd_reflect::ValueToSerde;
use t3dd_reflect::value_as;
use t3dd_settings::commands::forms::ListArgs;
#[cfg(feature = "author-files")]
use t3dd_settings::commands::forms::{FileWritten, NameArgs, NamedValue, NamesArgs, WinningSource};
use t3dd_settings::commands::forms::{SchemaArgs, SchemaFormat, SchemaResult};
use t3dd_settings::commands::{
    AUTHOR_ERRORS, FILE_WRITE_ERRORS, FileSettings, LIST_ERRORS, NameOrder, READ_ERRORS,
    SCHEMA_DIRECTIVE_DEFAULT, SCHEMA_PATH_DEFAULT, SettingsCatalog, SettingsSearch, schema_answer,
    settings_page,
};
#[cfg(feature = "author-files")]
use t3dd_settings::commands::{
    AuthorFile, AuthorTarget, AuthorValuesWritten, AuthorWrite, author_values_to_clear,
    author_values_to_set, file_write_plan, setting_provenance, written_states,
};
#[cfg(feature = "author-files")]
use t3dd_settings::file::{AuthorValue, FileLimits, NewAuthorFile, author_values_text};
#[cfg(feature = "author-files")]
use t3dd_settings::{DeclIndex, SettingKey, codes};
use t3dd_settings::{DeclaredKey, KeyedSetting, Settings, SettingsBuilder, SettingsRegistry};

use crate::host::{Host, Start};
#[cfg(feature = "author-files")]
use crate::host::{all_projects_path, project_path};
#[cfg(feature = "author-files")]
use t3dd_settings::PROJECT_FILE;

#[cfg(feature = "author-files")]
/// A file of the project as its author keeps it: comments, blank lines, a value of a set with a
/// check.
const COMMENTED: &str = r#"# The settings of the tests.
format = "t3dd.settings.v1"

[values]
# A few items.
"calls.count" = 7   # tuned by hand

# The low bound, under the high one.
"duo.low" = 2
"#;

#[cfg(feature = "author-files")]
/// The JSON of a result, written by the writer the envelope writes its result with.
fn json(result: &dyn Reflect) -> String {
    match serde_json::to_string(&ValueToSerde(result)) {
        Ok(text) => text,
        Err(error) => panic!("the result is written: {error}"),
    }
}

#[cfg(feature = "author-files")]
/// The JSON of the result of an envelope.
fn answered(envelope: &Envelope) -> String {
    match envelope.result.as_deref() {
        Some(result) => json(result),
        None => panic!("an answer with a result: {envelope:?}"),
    }
}

/// The JSON of what the plan of a dry run of the host says before its job runs: the dry run of a
/// prepared command runs its job, which adds the files it would write (`writes …`, the bytes, that
/// it starts a job) to the plan its `#[plan]` made; those are taken off, the rest written as the
/// envelope writes it.
#[cfg(feature = "author-files")]
fn said_plan(envelope: &Envelope) -> Result<String, String> {
    let mut plan = envelope
        .result_as::<Plan>()
        .ok_or_else(|| format!("a plan: {envelope:?}"))?
        .clone();
    while plan
        .changes
        .last()
        .is_some_and(|line| line.starts_with("writes ") || line.starts_with("removes "))
    {
        plan.changes.pop();
    }
    plan.bytes_written = 0;
    plan.bytes_removed = 0;
    plan.starts_job = false;
    Ok(json(&plan))
}

/// The catalogue and the search the host published.
fn published_answers(host: &Host) -> (&SettingsCatalog, &SettingsSearch) {
    match (
        published::<SettingsCatalog>(&host.commands),
        published::<SettingsSearch>(&host.commands),
    ) {
        (Some(catalog), Some(search)) => (catalog, search),
        _ => panic!("the host publishes its catalogue and its search"),
    }
}

#[cfg(feature = "author-files")]
/// The settings of the files the registry of the host runs.
fn file_settings(registry: &SettingsRegistry) -> &FileSettings {
    match registry
        .current(FileSettings::DECL, None)
        .and_then(|set| value_as::<FileSettings>(set))
    {
        Some(settings) => settings,
        None => panic!("the host declares the settings of the files"),
    }
}

#[cfg(feature = "author-files")]
/// The schema a new file of the project names, as the host reads it.
fn schema_of(registry: &SettingsRegistry) -> Option<String> {
    let settings = file_settings(registry);
    settings
        .schema_directive
        .then(|| settings.schema_path.clone())
}

#[cfg(feature = "author-files")]
/// A value given by name.
fn named(name: &str, value: &str) -> NamedValue {
    NamedValue {
        name: String::from(name),
        value: String::from(value),
    }
}

#[cfg(feature = "author-files")]
/// The text of the file of the project.
fn project_text(host: &Host) -> Option<String> {
    host.file(&project_path(PROJECT_FILE))
}

// ----- a tool: a command `persist` that writes values, as `dev.setting.save` does ---------------

#[cfg(feature = "author-files")]
/// What the command of the tool writes, and what it read and wrote, on its thread.
struct Trial {
    file: AuthorFile,
    values: Vec<AuthorValue>,
    limits: FileLimits,
    index: DeclIndex,
    out: Option<AuthorValuesWritten>,
}

#[cfg(feature = "author-files")]
thread_local! {
    /// The trial of the call running on this thread: the command of the tool reads it.
    static TRIAL: RefCell<Option<Trial>> = const { RefCell::new(None) };
}

#[cfg(feature = "author-files")]
/// The commands of the tool of the tests.
#[t3dd_command::command_set]
mod trial_tool {
    use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx, PersistCtx, Plan};

    /// Write the values of the trial of this thread to its file of the author.
    #[command(name = "dev.author_values.save", effect = persist, phase = immediate,
              scope = global, example(args = "{}"))]
    fn write(_args: &NoArgs, ctx: &mut PersistCtx<'_>) -> Result<NoResult, CommandError> {
        super::TRIAL.with(|trial| {
            let mut trial = trial.borrow_mut();
            let Some(trial) = trial.as_mut() else {
                return Err(CommandError::new(
                    t3dd_command::codes::INTERNAL,
                    t3dd_base::message!("no trial on this thread"),
                ));
            };
            trial.out = Some(t3dd_settings::commands::write_author_values(
                ctx,
                &trial.file,
                &trial.values,
                &trial.limits,
                &trial.index,
            )?);
            Ok(NoResult::default())
        })
    }

    /// What `dev.author_values.save` would write.
    #[plan]
    fn write_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

#[cfg(feature = "author-files")]
/// A tool: a registry of commands of the repository's tooling, its storage in memory.
struct Tool {
    registry: Registry,
    storage: Arc<MemoryStorage>,
    jobs: Arc<HeldJobs>,
    source: CallSource,
}

#[cfg(feature = "author-files")]
impl Tool {
    /// A tool whose storage holds `text` at `path` when given.
    fn new(path: &StoragePath, text: Option<&str>) -> Self {
        let storage = Arc::new(MemoryStorage::new());
        if let Some(text) = text {
            t3dd_settings::test_support::put_text(&storage, path, text);
        }
        let facts = HostFacts {
            kind: HostKind::Tool,
            ..HostFacts::for_tests()
        };
        let mut builder = RegistryBuilder::new(&[], &test_command_settings(), facts);
        for set in [&t3dd_command::CORE_SET, &trial_tool::SET] {
            if let Err(error) = builder.add_set(set) {
                panic!("the tool takes its commands: {error}");
            }
        }
        builder.with_storage(Box::new(Arc::clone(&storage)));
        let registry = match builder.freeze() {
            Ok(registry) => registry,
            Err(error) => panic!("the tool freezes its registry: {error}"),
        };
        let jobs = Arc::new(HeldJobs::default());
        registry.set_runner(Box::new(Arc::clone(&jobs)));
        Self {
            registry,
            storage,
            jobs,
            source: interface_person(),
        }
    }

    /// Calls `name` with `args`, its jobs run to their end: its final envelope.
    fn run(&mut self, request: CallRequest) -> Envelope {
        let pending = match self.registry.call(&mut self.source, request) {
            CallTicket::Ready(envelope) if envelope.status != Status::Pending => return *envelope,
            CallTicket::Ready(envelope) => envelope.invocation,
            CallTicket::Queued(invocation) => invocation,
        };
        while self.jobs.run_once(&self.registry) > 0 {}
        let found = core::iter::from_fn(|| self.registry.take_outbound())
            .find(|envelope| envelope.invocation == pending && envelope.status != Status::Pending);
        match found {
            Some(envelope) => *envelope,
            None => panic!("the call of the tool ends in the call"),
        }
    }

    /// Writes the values of `trial` to its file: the envelope, and what the write read and wrote.
    fn write(&mut self, trial: Trial) -> (Envelope, AuthorValuesWritten) {
        let (envelope, out) = self.call(trial, false);
        match out {
            Some(out) => (envelope, out),
            None => panic!("the command of the tool wrote: {envelope:?}"),
        }
    }

    /// Calls the command of the tool on `trial`, a dry run when `dry`: the envelope, and what the
    /// write read and wrote when it ran.
    fn call(&mut self, trial: Trial, dry: bool) -> (Envelope, Option<AuthorValuesWritten>) {
        TRIAL.with(|held| *held.borrow_mut() = Some(trial));
        let request = CallRequest::json("dev.author_values.save", "{}");
        let envelope = self.run(if dry { request.dry_run() } else { request });
        let out = TRIAL.with(|held| held.borrow_mut().take().and_then(|trial| trial.out));
        (envelope, out)
    }

    /// The text of the file at `path`.
    fn file(&self, path: &StoragePath) -> Option<String> {
        self.storage
            .read(path)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
    }

    /// The copies of former versions the storage keeps.
    fn kept_copies(&self) -> usize {
        self.storage
            .snapshot()
            .keys()
            .filter(|path| path.root == t3dd_command::StorageRoot::Backup)
            .count()
    }
}

#[cfg(feature = "author-files")]
/// The trial of `values` written to the file `target` of the registry of `host`.
fn trial_of(host: &Host, target: AuthorTarget, values: Vec<AuthorValue>) -> Trial {
    let registry = host.lent.0.registry();
    let file = match AuthorFile::of(registry, target, schema_of(registry).as_deref()) {
        Ok(file) => file,
        Err(error) => panic!("the file of the author has a place: {error:?}"),
    };
    Trial {
        file,
        values,
        limits: file_settings(registry).file_limits(),
        index: registry.decl_index().clone(),
        out: None,
    }
}

#[cfg(feature = "author-files")]
/// The text a tool writes from `before` with `values` for the file `target` of `host`.
fn tool_text(
    host: &Host,
    target: AuthorTarget,
    before: Option<&str>,
    values: Vec<AuthorValue>,
) -> Option<String> {
    let trial = trial_of(host, target, values);
    let path = trial.file.path().clone();
    let mut tool = Tool::new(&path, before);
    let (envelope, _) = tool.write(trial);
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    tool.file(&path)
}

#[cfg(feature = "author-files")]
/// The warnings of what does not act an answer says.
fn acting_warnings(envelope: &Envelope) -> Vec<t3dd_base::ErrorCode> {
    envelope
        .warnings
        .codes()
        .iter()
        .copied()
        .filter(|code| *code == codes::warnings::MASKED || *code == codes::warnings::OUTWEIGHS)
        .collect()
}

#[cfg(feature = "author-files")]
/// The states and the warnings a host answered for a write are those of `written_states`.
fn same_states(
    host: &Host,
    envelope: &Envelope,
    write: &AuthorWrite<'_>,
    written: &[SettingKey],
) -> Outcome {
    let answer = envelope
        .result_as::<FileWritten>()
        .ok_or("the answer of a write of a file")?;
    let states = written_states(
        host.lent.0.registry(),
        AuthorTarget::Project,
        write,
        written,
        &[],
    )
    .map_err(|error| format!("{error:?}"))?;
    assert_eq!(answer.states, states.states);
    assert_eq!(acting_warnings(envelope), states.warnings);
    Ok(())
}

#[cfg(feature = "author-files")]
#[test]
fn the_host_and_the_public_functions_answer_the_same_bytes() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(COMMENTED),
        marked: true,
        ..Start::default()
    });
    // `setting.list`, in each of its forms; then `setting.source.list`.
    let first = host.run(
        t3dd_settings::commands::commands::ListCommand::NAME,
        r#"{"limit":3}"#,
    );
    let next = first
        .result_as::<t3dd_settings::commands::forms::ListResult>()
        .and_then(|page| page.next.clone())
        .ok_or("a first page with a next one")?;
    let lists = [
        (String::from("{}"), ListArgs::default()),
        (
            String::from(r#"{"prefix":"calls."}"#),
            ListArgs {
                prefix: Some(String::from("calls.")),
                ..ListArgs::default()
            },
        ),
        (
            format!(r#"{{"cursor":"{next}","limit":3}}"#),
            ListArgs {
                cursor: Some(next.clone()),
                limit: 3,
                ..ListArgs::default()
            },
        ),
        (
            String::from(r#"{"changed_only":true}"#),
            ListArgs {
                changed_only: true,
                ..ListArgs::default()
            },
        ),
        (
            String::from(r#"{"winning_source":"project"}"#),
            ListArgs {
                winning_source: Some(WinningSource::Project),
                ..ListArgs::default()
            },
        ),
    ];
    for (text, args) in &lists {
        let envelope = host.run(t3dd_settings::commands::commands::ListCommand::NAME, text);
        let (_, search) = published_answers(&host);
        let registry = host.lent.0.registry();
        let page = settings_page(
            registry,
            search.name_order(),
            args,
            file_settings(registry).list_page_size,
        )
        .map_err(|error| format!("{error:?}"))?;
        assert_eq!(answered(&envelope), json(&page), "setting.list {text}");
    }
    for name in ["calls.count", "duo.low", "gate.folder"] {
        let envelope = host.run(
            t3dd_settings::commands::commands::SourceListCommand::NAME,
            &format!(r#"{{"name":"{name}"}}"#),
        );
        let provenance = setting_provenance(
            host.lent.0.registry(),
            &NameArgs {
                name: String::from(name),
            },
        )
        .map_err(|error| format!("{error:?}"))?;
        assert_eq!(answered(&envelope), json(&provenance), "{name}");
    }
    // The plans of a write and of a clear, the session masking one value, a setting marked
    // `admin` written.
    host.run(
        t3dd_settings::commands::commands::SetCommand::NAME,
        r#"{"name":"duo.low","value":"3"}"#,
    );
    let clear_args = NamesArgs {
        names: vec![String::from("calls.count"), String::from("gate.folder")],
        ..NamesArgs::default()
    };
    let plans: [(&str, String, AuthorWrite<'_>); 4] = [
        (
            t3dd_settings::commands::commands::ProjectSetCommand::NAME,
            String::from(r#"{"name":"calls.count","value":"9"}"#),
            AuthorWrite::Set {
                name: "calls.count",
                value: "9",
            },
        ),
        (
            t3dd_settings::commands::commands::ProjectSetCommand::NAME,
            String::from(r#"{"name":"duo.low","value":"4"}"#),
            AuthorWrite::Set {
                name: "duo.low",
                value: "4",
            },
        ),
        (
            t3dd_settings::commands::commands::ProjectSetCommand::NAME,
            String::from(r#"{"name":"gate.folder","value":"trusted"}"#),
            AuthorWrite::Set {
                name: "gate.folder",
                value: "trusted",
            },
        ),
        (
            t3dd_settings::commands::commands::ProjectClearCommand::NAME,
            String::from(r#"{"names":["calls.count","gate.folder"]}"#),
            AuthorWrite::Clear(&clear_args),
        ),
    ];
    let mut lines = 0;
    for (command, text, write) in &plans {
        let envelope = host.run_dry(command, text);
        let (catalog, search) = published_answers(&host);
        let public = file_write_plan(
            host.lent.0.registry(),
            catalog,
            search,
            AuthorTarget::Project,
            write,
        );
        assert_eq!(said_plan(&envelope)?, json(&public), "{command} {text}");
        lines += public.changes.len();
    }
    // The value the session masks and the setting marked `admin` say lines of their own.
    assert!(lines >= 2, "{lines} lines");
    // The bytes of the file after `setting.project.set`, from the same text and with the same
    // values as a tool writes them; and the states read back.
    let before = project_text(&host);
    let given = [named("calls.count", "9")];
    let values = author_values_to_set(host.lent.0.registry_mut(), AuthorTarget::Project, &given)
        .map_err(|error| format!("{error:?}"))?;
    let set = host.run(
        t3dd_settings::commands::commands::ProjectSetCommand::NAME,
        r#"{"name":"calls.count","value":"9"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let keys: Vec<SettingKey> = values.iter().map(|value| value.key).collect();
    assert_eq!(
        tool_text(&host, AuthorTarget::Project, before.as_deref(), values),
        project_text(&host)
    );
    same_states(
        &host,
        &set,
        &AuthorWrite::Set {
            name: "calls.count",
            value: "9",
        },
        &keys,
    )?;
    // After `setting.project.clear`.
    let before = project_text(&host);
    let cleared = NamesArgs {
        names: vec![String::from("duo.low")],
        ..NamesArgs::default()
    };
    let clear = author_values_to_clear(host.lent.0.registry(), AuthorTarget::Project, &cleared)
        .map_err(|error| format!("{error:?}"))?;
    let envelope = host.run(
        t3dd_settings::commands::commands::ProjectClearCommand::NAME,
        r#"{"names":["duo.low"]}"#,
    );
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    assert_eq!(
        tool_text(
            &host,
            AuthorTarget::Project,
            before.as_deref(),
            clear.values
        ),
        project_text(&host)
    );
    same_states(&host, &envelope, &AuthorWrite::Clear(&cleared), &clear.held)?;
    // After `setting.save {to: project}`: one value the file holds, one new.
    host.run(
        t3dd_settings::commands::commands::SetCommand::NAME,
        r#"{"name":"calls.count","value":"11"}"#,
    );
    host.run(
        t3dd_settings::commands::commands::SetCommand::NAME,
        r#"{"name":"duo.high","value":"30"}"#,
    );
    let before = project_text(&host);
    let saved = [named("calls.count", "11"), named("duo.high", "30")];
    let values = author_values_to_set(host.lent.0.registry_mut(), AuthorTarget::Project, &saved)
        .map_err(|error| format!("{error:?}"))?;
    let keys: Vec<SettingKey> = values.iter().map(|value| value.key).collect();
    let envelope = host.run(
        t3dd_settings::commands::commands::SaveCommand::NAME,
        r#"{"to":"project","names":["calls.count","duo.high"]}"#,
    );
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    assert_eq!(
        tool_text(&host, AuthorTarget::Project, before.as_deref(), values),
        project_text(&host)
    );
    same_states(&host, &envelope, &AuthorWrite::Values(&saved), &keys)?;
    // The comments of the author are kept all along.
    let text = project_text(&host).ok_or("the file of the project")?;
    assert!(
        text.contains("\"calls.count\" = 11   # tuned by hand"),
        "{text}"
    );
    Ok(())
}

#[cfg(feature = "author-files")]
#[test]
fn author_values_to_set_refuses_as_the_host_refuses() -> Outcome {
    let mut host = Host::new(Start::default());
    for (name, value) in [
        ("calls.nothing", "1"),
        ("calls.count", "1000"),
        ("setting.follow_platform", "true"),
        (t3dd_settings::RegistrySettings::AUTHOR_FILES_NAME, "false"),
        ("calls.count@0", "3"),
        ("duo.low", "20"),
    ] {
        let envelope = host.run(
            t3dd_settings::commands::commands::ProjectSetCommand::NAME,
            &format!(r#"{{"name":"{name}","value":"{value}"}}"#),
        );
        let refused = envelope.error.as_ref().ok_or("the host refuses")?;
        let public = author_values_to_set(
            host.lent.0.registry_mut(),
            AuthorTarget::Project,
            &[named(name, value)],
        );
        match public {
            Err(error) => assert_eq!(
                (error.code(), error.to_string()),
                (refused.code(), refused.to_string()),
                "{name} = {value}"
            ),
            Ok(values) => panic!("{name} = {value} refused by the host, not here: {values:?}"),
        }
    }
    // Two values of the same set judged once, together: each alone breaks the rule of its set,
    // both together keep it.
    let together = [named("duo.low", "20"), named("duo.high", "30")];
    let values = author_values_to_set(host.lent.0.registry_mut(), AuthorTarget::Project, &together)
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(values.len(), 2);
    let crossed = [named("duo.low", "30"), named("duo.high", "20")];
    let refused = author_values_to_set(host.lent.0.registry_mut(), AuthorTarget::Project, &crossed);
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(codes::INVALID_COMBINATION)
    );
    Ok(())
}

#[cfg(feature = "author-files")]
#[test]
fn a_clear_on_an_absent_file_makes_its_minimal_file_as_today() -> Outcome {
    // The file of the project: the format, the directive of its schema.
    let mut host = Host::new(Start::default());
    assert_eq!(project_text(&host), None);
    let envelope = host.run(
        t3dd_settings::commands::commands::ProjectClearCommand::NAME,
        r#"{"names":["calls.count"]}"#,
    );
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    let made = project_text(&host).ok_or("the file of the project is made")?;
    let registry = host.lent.0.registry();
    let key = t3dd_settings::test_support::setting_key(registry.decl_index(), "calls.count");
    let removed = [AuthorValue { key, value: None }];
    let schema = schema_of(registry).ok_or("the directive is on by default")?;
    let directive = t3dd_settings::file::schema_directive(PROJECT_FILE, &schema);
    let text = author_values_text(
        None,
        &removed,
        NewAuthorFile::Made {
            directive: Some(&directive),
        },
        registry.decl_index(),
    )
    .map_err(|error| format!("{error:?}"))?;
    assert_eq!(text.as_deref(), Some(made.as_str()));
    assert_eq!(
        made,
        "#:schema ../.t3dd/schema/settings.schema.json\nformat = \"t3dd.settings.v1\"\n"
    );
    // A tool makes the same file.
    let fresh = Host::new(Start::default());
    assert_eq!(
        tool_text(&fresh, AuthorTarget::Project, None, removed.to_vec()),
        Some(made)
    );
    // The file for all the projects: the format alone, no directive.
    let mut host = Host::new(Start {
        config_folder: true,
        ..Start::default()
    });
    let envelope = host.run(
        t3dd_settings::commands::commands::AllProjectsClearCommand::NAME,
        r#"{"names":["calls.count"]}"#,
    );
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    let made = host
        .file(&all_projects_path())
        .ok_or("the file for all the projects is made")?;
    let text = author_values_text(
        None,
        &removed,
        NewAuthorFile::Made { directive: None },
        host.lent.0.registry().decl_index(),
    )
    .map_err(|error| format!("{error:?}"))?;
    assert_eq!(text.as_deref(), Some(made.as_str()));
    assert_eq!(made, "format = \"t3dd.settings.v1\"\n");
    let fresh = Host::new(Start {
        config_folder: true,
        ..Start::default()
    });
    assert_eq!(
        tool_text(&fresh, AuthorTarget::AllProjects, None, removed.to_vec()),
        Some(made)
    );
    Ok(())
}

#[cfg(feature = "author-files")]
#[test]
fn write_author_values_keeps_a_copy_and_writes_once() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(COMMENTED),
        ..Start::default()
    });
    let given = [named("calls.count", "9"), named("duo.high", "30")];
    let values = author_values_to_set(host.lent.0.registry_mut(), AuthorTarget::Project, &given)
        .map_err(|error| format!("{error:?}"))?;
    let path = project_path(PROJECT_FILE);
    // A dry run: the command of a tool runs at once, so its dry run answers its plan without
    // running it: nothing read, nothing written, nothing kept.
    let mut tool = Tool::new(&path, Some(COMMENTED));
    let (envelope, dry) = tool.call(trial_of(&host, AuthorTarget::Project, values.clone()), true);
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    assert!(envelope.dry_run && dry.is_none(), "{envelope:?}");
    assert_eq!(tool.file(&path).as_deref(), Some(COMMENTED));
    assert_eq!(tool.kept_copies(), 0);
    // The write: one file written, once, its former version kept.
    let (envelope, out) = tool.write(trial_of(&host, AuthorTarget::Project, values));
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    let read = out.read.ok_or("the text read")?;
    assert_eq!(read.text, COMMENTED);
    let written = out.written.ok_or("the file written")?;
    assert!(!written.dry_run);
    assert_eq!(written.files.len(), 1);
    assert!(written.files.iter().all(|file| file.backup.is_some()));
    assert_eq!(tool.kept_copies(), 1);
    assert_eq!(tool.file(&path), out.text);
    // `backup.restore` gives the former file back.
    let restore = tool.run(CallRequest::json(
        "backup.restore",
        &format!(r#"{{"path":"{}","copy":1}}"#, path.to_text()),
    ));
    assert_eq!(restore.status, Status::Done, "{restore:?}");
    assert_eq!(tool.file(&path).as_deref(), Some(COMMENTED));
    Ok(())
}

#[cfg(feature = "author-files")]
#[test]
fn no_value_on_an_absent_file_writes_nothing() -> Outcome {
    // The host leaves a file idle when a call has no value for it: the tool does too, an absent
    // file not made. Fault seen failing: the minimal file was made.
    let host = Host::new(Start::default());
    let path = project_path(PROJECT_FILE);
    let mut tool = Tool::new(&path, None);
    let (envelope, out) = tool.write(trial_of(&host, AuthorTarget::Project, Vec::new()));
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    assert!(out.read.is_none() && out.text.is_none() && out.written.is_none());
    assert_eq!(tool.file(&path), None);
    // Nor is a file that is there read: one past the bound of a read is left as it is, where a
    // read would refuse it. Fault seen failing: the call failed on the bound of the file.
    let mut tool = Tool::new(&path, Some(COMMENTED));
    let mut trial = trial_of(&host, AuthorTarget::Project, Vec::new());
    trial.limits.max_bytes = 8;
    let (envelope, out) = tool.write(trial);
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    assert!(out.read.is_none() && out.text.is_none() && out.written.is_none());
    assert_eq!(tool.file(&path).as_deref(), Some(COMMENTED));
    Ok(())
}

/// A file of the project that holds the floor of a value high.
#[cfg(feature = "author-files")]
const FLOORED: &str = "format = \"t3dd.settings.v1\"\n\n[values]\n\"floor.least\" = 10\n";

#[cfg(feature = "author-files")]
#[test]
fn several_values_are_judged_together_in_the_plan() -> Outcome {
    let host = Host::new(Start {
        project: Some(FLOORED),
        floored: true,
        ..Start::default()
    });
    let (catalog, search) = published_answers(&host);
    let registry = host.lent.0.registry();
    let lines = |values: &[NamedValue]| {
        file_write_plan(
            registry,
            catalog,
            search,
            AuthorTarget::Project,
            &AuthorWrite::Values(values),
        )
        .changes
    };
    // The value asked alone, under the floor of the file: the floor acts in its place.
    let alone = lines(&[named("floor.wanted", "5")]);
    assert_eq!(alone, ["outweighed by floor.least: 10"]);
    // With a floor under it written in the same call: nothing outweighs it. Fault seen failing:
    // each value was judged against the file alone, and the plan said the floor of the file.
    assert!(
        lines(&[named("floor.wanted", "5"), named("floor.least", "3")]).is_empty(),
        "judged together"
    );
    // With a floor over it written in the same call: the new floor, said by both.
    assert_eq!(
        lines(&[named("floor.wanted", "5"), named("floor.least", "8")]),
        ["outweighed by floor.least: 8", "outweighs floor.wanted: 5"]
    );
    // A setting named twice is written with its last value: only that one is said, once. Fault
    // seen failing: both values were posed and both said.
    assert_eq!(
        lines(&[
            named("floor.least", "3"),
            named("floor.least", "8"),
            named("floor.wanted", "5"),
        ]),
        ["outweighs floor.wanted: 5", "outweighed by floor.least: 8"]
    );
    // A name with an address, which a file of the author refuses, says nothing: beside a common
    // value of the same set, only the lines of the common value stay.
    assert_eq!(
        lines(&[named("floor.wanted@0", "1"), named("floor.wanted", "5")]),
        ["outweighed by floor.least: 10"]
    );
    // A setting named twice whose last value is refused: nothing said of it, never its first
    // value. Fault seen failing: the first value was judged and said.
    assert!(
        lines(&[named("floor.least", "20"), named("floor.least", "many")]).is_empty(),
        "the last value of a setting named twice"
    );
    Ok(())
}

#[cfg(feature = "author-files")]
#[test]
fn author_values_that_change_nothing_write_nothing() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(COMMENTED),
        ..Start::default()
    });
    // A value equal to the one the file holds, and a removal of a value it does not hold.
    let mut values = author_values_to_set(
        host.lent.0.registry_mut(),
        AuthorTarget::Project,
        &[named("calls.count", "7")],
    )
    .map_err(|error| format!("{error:?}"))?;
    let absent = NamesArgs {
        names: vec![String::from("duo.high")],
        ..NamesArgs::default()
    };
    let clear = author_values_to_clear(host.lent.0.registry(), AuthorTarget::Project, &absent)
        .map_err(|error| format!("{error:?}"))?;
    assert!(clear.held.is_empty());
    values.extend(clear.values);
    let index = host.lent.0.registry().decl_index().clone();
    assert_eq!(
        author_values_text(
            Some(COMMENTED),
            &values,
            NewAuthorFile::Made { directive: None },
            &index
        ),
        Ok(None)
    );
    // No write, no copy.
    let path = project_path(PROJECT_FILE);
    let mut tool = Tool::new(&path, Some(COMMENTED));
    let (envelope, out) = tool.write(trial_of(&host, AuthorTarget::Project, values));
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    assert!(out.text.is_none() && out.written.is_none());
    assert_eq!(tool.kept_copies(), 0);
    assert_eq!(tool.file(&path).as_deref(), Some(COMMENTED));
    Ok(())
}

#[test]
fn name_order_is_made_once_per_freeze() -> Outcome {
    let mut host = Host::new(Start::default());
    let (catalog, search) = published_answers(&host);
    assert_eq!(search.name_order(), &NameOrder::of(catalog.index()));
    // A preview on another device pages as a read of this one: the same names, the same cursor.
    let names = |envelope: &Envelope| {
        envelope
            .result_as::<t3dd_settings::commands::forms::GetResult>()
            .map(|result| {
                let targets: Vec<String> = result
                    .states
                    .iter()
                    .map(|state| state.target.clone())
                    .collect();
                (targets, result.next.clone())
            })
    };
    let here = host.run(
        t3dd_settings::commands::commands::GetCommand::NAME,
        r#"{"prefix":"calls.","limit":2}"#,
    );
    let there = host.run(
        t3dd_settings::commands::commands::GetCommand::NAME,
        r#"{"prefix":"calls.","limit":2,"facts":[{"name":"cpu.allowed_units","value":"2"}]}"#,
    );
    let here = names(&here).ok_or("a read")?;
    assert!(here.1.is_some(), "{here:?}");
    assert_eq!(Some(here), names(&there));
    Ok(())
}

// ----- the answer of the schema and the codes, as a tool takes them ----------------------------

/// The codes the command `name` of the host declares.
fn declared_codes(name: &str) -> Vec<t3dd_base::ErrorCode> {
    match t3dd_settings::commands::SETTING_COMMANDS
        .commands
        .iter()
        .find(|decl| decl.name == name)
    {
        Some(decl) => decl.errors.iter().map(|code| **code).collect(),
        None => panic!("the host declares {name}"),
    }
}

/// The codes of a list.
fn listed(list: &[&t3dd_base::ErrorCode]) -> Vec<t3dd_base::ErrorCode> {
    list.iter().map(|code| **code).collect()
}

#[test]
fn the_answers_and_codes_of_the_tool_are_those_of_the_host() -> Outcome {
    let mut host = Host::new(Start::default());
    // `setting.get_schema`, in each of its forms, is `schema_answer` on the catalogue the host
    // published, byte for byte.
    for (text, args) in [
        (r#"{"format":"index"}"#, SchemaArgs::default()),
        (
            r#"{"format":"full"}"#,
            SchemaArgs {
                format: SchemaFormat::Full,
                ..SchemaArgs::default()
            },
        ),
        (
            r#"{"format":"full","fingerprint_only":true}"#,
            SchemaArgs {
                format: SchemaFormat::Full,
                fingerprint_only: true,
            },
        ),
    ] {
        let envelope = host.run(
            t3dd_settings::commands::commands::GetSchemaCommand::NAME,
            text,
        );
        let answer = envelope
            .result_as::<SchemaResult>()
            .ok_or("the answer of the schema")?;
        let (catalog, _) = published_answers(&host);
        assert_eq!(*answer, schema_answer(catalog, &args), "{text}");
    }
    // The codes the commands of the host declare are those of the four lists a tool takes.
    assert_eq!(
        declared_codes(t3dd_settings::commands::commands::ListCommand::NAME),
        listed(LIST_ERRORS)
    );
    assert_eq!(
        declared_codes(t3dd_settings::commands::commands::SourceListCommand::NAME),
        listed(READ_ERRORS)
    );
    assert_eq!(
        declared_codes(t3dd_settings::commands::commands::ProjectClearCommand::NAME),
        listed(AUTHOR_ERRORS)
    );
    assert_eq!(
        declared_codes(t3dd_settings::commands::commands::SchemaGenerateCommand::NAME),
        listed(FILE_WRITE_ERRORS)
    );
    // `setting.project.set` chooses a profile too: its codes are those of a write of the author,
    // then those of a profile.
    let project_set = declared_codes(t3dd_settings::commands::commands::ProjectSetCommand::NAME);
    assert!(project_set.starts_with(&listed(AUTHOR_ERRORS)));
    // The defaults of the schema a new file names, read in the registry, are the two constants.
    let registry = host.lent.0.registry();
    let settings = registry
        .current(FileSettings::DECL, None)
        .and_then(|set| value_as::<FileSettings>(set))
        .ok_or("the host declares the settings of the files")?;
    assert_eq!(settings.schema_directive, SCHEMA_DIRECTIVE_DEFAULT);
    assert_eq!(settings.schema_path, SCHEMA_PATH_DEFAULT);
    Ok(())
}

// ----- the cost of a page -----------------------------------------------------------------------

/// A weight per key of a set of keys as large as the test wants: a registry of any size.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "heap.settings", version = 1, default)]
#[settings(domain = "heap", group = none)]
pub struct HeapSettings {
    /// The weight of a key.
    #[reflect(range(1..=50), unit = "none")]
    #[setting(default = 5, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player, keys = "heap_keys")]
    pub weight: KeyedSetting<u32>,
}

/// A registry of `count` settings of the heap, beside those every registry declares.
fn heap_registry(count: usize) -> SettingsRegistry {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    let keys: Vec<DeclaredKey> = (0..count)
        .map(|rank| DeclaredKey::plain(name_key(&format!("k{rank:05}"))))
        .collect();
    builder.declare_keys("heap_keys", &keys);
    if let Err(error) = builder.add_set(ModuleName("heap"), HeapSettings::DECL) {
        panic!("the heap is declared: {error}");
    }
    match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the heap freezes: {error}"),
    }
}

#[test]
fn a_page_costs_the_same_allocations_whatever_the_registry_holds() -> Outcome {
    let args = ListArgs {
        limit: 10,
        ..ListArgs::default()
    };
    let mut costs = Vec::new();
    for count in [100, 10_000] {
        let registry = heap_registry(count);
        let order = NameOrder::of(registry.decl_index());
        // Once to warm what the reads keep, then measured.
        settings_page(&registry, &order, &args, 100).map_err(|error| format!("{error:?}"))?;
        let mut rows = 0;
        let counted = allocation_counter::measure(|| {
            if let Ok(page) = settings_page(&registry, &order, &args, 100) {
                rows = page.rows.len();
            }
        });
        assert_eq!(rows, 10);
        costs.push((counted.count_total, counted.bytes_total));
    }
    assert_eq!(
        costs[0], costs[1],
        "a page of ten rows on 100 and on 10 000 settings"
    );
    Ok(())
}

#[test]
fn a_setting_written_not_applied_is_named_once() {
    let named = |names: &[&str]| {
        let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        t3dd_settings::commands::written_not_applied(&names)
    };
    assert_eq!(
        named(&["calls.count", "duo.low", "calls.count"]),
        named(&["calls.count", "duo.low"])
    );
}

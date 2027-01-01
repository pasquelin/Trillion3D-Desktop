//! The surface of the commands `setting.*`: every one reachable by every surface (C-8), none
//! sent by a system, the texts of their results marked, their order kept among the global
//! commands, a write read back.

use std::collections::BTreeSet;

use t3dd_base::test_support::Outcome;
use t3dd_command::test_support::CountingSink;
use t3dd_command::{
    CallTicket, Status, WorldAccess, catalog_to_openapi, not_sendable, run_sent_erased,
    unclassified_text_fields,
};
use t3dd_command::{StoragePath, StorageRoot};
use t3dd_reflect::{FieldFlags, Reflected};
use t3dd_settings::codes;
use t3dd_settings::commands::SETTING_COMMANDS;
use t3dd_settings::commands::commands::{
    ClearCommand, DescribeCommand, DiffCommand, ExportCommand, FactSimulateCommand,
    FileMigrateCommand, GetCommand, GetFingerprintCommand, ImportCommand, ProfileDiffCommand,
    SaveCommand, SchemaGenerateCommand, SearchCommand, SetCommand, SourceListCommand,
    UserClearCommand, UserCreateCommand, UserRemoveCommand, UserSetCommand,
};
use t3dd_settings::commands::forms::{
    CandidateRow, Description, DiffArgs, Exported, GetResult, PendingRow, RefusedEntry,
    SearchResult, SelectorRow, SetArgs, SettingRow, SettingState, Written,
};

use crate::host::{Host, Start, queued, schema_path_host, value};
use crate::plain_hosts::{player_host, project_host};

/// The project file the surface starts from, a count of 7; the calls of a later answer and
/// of the file for all the projects start from it too.
pub(crate) const PROJECT: &str = "format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.count\" = 7\n";

/// The value of `calls.count` the project gives; its default in a build without the files of
/// the author, which reads no project file.
const PROJECT_COUNT: &str = if cfg!(feature = "author-files") {
    "7"
} else {
    "4"
};

/// The commands of `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/171-reglages-surface-de-commande.md` §9, `setting.user.save` included, and the two of the
/// file for all the projects (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`), in the order of their names.
const SECTION_9_COMMANDS: [&str; 52] = [
    "setting.all_projects.clear",
    "setting.all_projects.set",
    "setting.clear",
    "setting.coverage.check",
    "setting.describe",
    "setting.diff",
    "setting.export",
    "setting.fact.clear",
    "setting.fact.list",
    "setting.fact.simulate",
    "setting.file.check",
    "setting.file.list",
    "setting.file.merge",
    "setting.file.migrate",
    "setting.file.reload",
    "setting.get",
    "setting.get_fingerprint",
    "setting.get_schema",
    "setting.import",
    "setting.list",
    "setting.machine.check",
    "setting.pending.list",
    "setting.platform.clear",
    "setting.platform.create",
    "setting.platform.list",
    "setting.platform.match.clear",
    "setting.platform.match.set",
    "setting.platform.order.set",
    "setting.platform.remove",
    "setting.platform.set",
    "setting.profile.check",
    "setting.profile.clear",
    "setting.profile.create",
    "setting.profile.describe",
    "setting.profile.diff",
    "setting.profile.list",
    "setting.profile.remove",
    "setting.profile.set",
    "setting.project.clear",
    "setting.project.set",
    "setting.save",
    "setting.schema.generate",
    "setting.search",
    "setting.selector.list",
    "setting.set",
    "setting.source.list",
    "setting.user.clear",
    "setting.user.create",
    "setting.user.list",
    "setting.user.remove",
    "setting.user.save",
    "setting.user.set",
];

#[test]
fn setting_commands_reachable() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(PROJECT),
        user_place: true,
        ..Start::default()
    });
    let catalog = String::from_utf8(host.commands.catalog().full.clone())?;
    let openapi = String::from_utf8(catalog_to_openapi(&host.commands.catalog().full)?)?;
    let mut names = Vec::new();
    for decl in SETTING_COMMANDS.commands {
        // The terminal and MCP read the catalogue; UTCP and OpenAPI are drawn from it.
        assert!(
            host.commands.find(decl.name).is_some(),
            "{} registered",
            decl.name
        );
        assert!(
            catalog.contains(&format!("\"{}\"", decl.name)),
            "{} in the catalogue",
            decl.name
        );
        assert!(
            openapi.contains(&format!("{}{}", t3dd_command::COMMANDS_ROUTE, decl.name)),
            "{} in the OpenAPI form",
            decl.name
        );
        names.push(decl.name);
    }
    // Every command of §9, none more, none less.
    names.sort_unstable();
    assert_eq!(names, SECTION_9_COMMANDS, "the commands of §9");
    // Each called with its first example, as the terminal calls it: an answer of the command,
    // never an unknown command, a refused argument or a fault of the engine.
    for decl in SETTING_COMMANDS.commands {
        let Some(example) = decl.examples.first() else {
            panic!("{} has an example", decl.name);
        };
        let envelope = host.run(decl.name, example.args);
        let code = envelope.error_code();
        for wrong in [
            t3dd_command::codes::UNKNOWN_COMMAND,
            t3dd_command::codes::INVALID_ARGUMENTS,
            t3dd_command::codes::INTERNAL,
            t3dd_command::codes::UNAVAILABLE,
        ] {
            assert_ne!(code, Some(wrong), "{}: {envelope:?}", decl.name);
        }
    }
    Ok(())
}

#[test]
fn system_cannot_send_setting_command() -> Outcome {
    // Every command `setting.*` sent by a system, by the path the commands of a system take
    // when their type is not known (`run_sent_erased`): the rule of `t3dd_command` refuses each
    // (the compilation refused for a typed one is proven by the documentation of
    // `t3dd_settings::commands::commands`).
    let mut host = Host::new(Start::default());
    for decl in SETTING_COMMANDS.commands {
        let (Some(args), Some(result)) = (decl.args.default_value, decl.result.default_value)
        else {
            return Err(format!("{}: its forms have a starting value", decl.name).into());
        };
        let (args, mut result) = (args(), result());
        let world: &mut dyn WorldAccess = &mut host.lent;
        // A sink of its own for each: one send, refused, before any step is written.
        let mut sink = CountingSink::new(
            &host.commands,
            t3dd_base::IdSource::new(t3dd_base::SessionSeed(4), 1)?,
        );
        run_sent_erased(decl, args.as_ref(), result.as_mut(), world, &mut sink);
        assert_eq!(
            (sink.done, sink.unchanged, sink.failed, sink.pending),
            (0, 0, 1, 0),
            "{} sent by a system",
            decl.name
        );
        // What the rule reads: a system sends only a game action or a command of control of
        // its track, which no command of the settings is. (The sink of a system is told a
        // status, no error: the code of the refusal cannot be read here.)
        assert!(
            decl.scope != t3dd_command::Scope::Track
                || !matches!(
                    decl.entry,
                    t3dd_command::Entry::Play(_) | t3dd_command::Entry::Control(_)
                ),
            "{} is sendable by a system",
            decl.name
        );
    }
    Ok(())
}

#[test]
fn untyped_setting_command_from_system_refused() -> Outcome {
    let mut host = Host::new(Start::default());
    let set = SETTING_COMMANDS
        .commands
        .iter()
        .find(|decl| decl.name == SetCommand::NAME)
        .ok_or("setting.set is declared")?;
    // A system reaching it by a name read in its data: refused by name.
    assert_eq!(
        not_sendable(set).code(),
        t3dd_command::codes::NOT_SENDABLE_FROM_SYSTEM
    );
    let mut sink = CountingSink::new(
        &host.commands,
        t3dd_base::IdSource::new(t3dd_base::SessionSeed(3), 1)?,
    );
    let args = SetArgs {
        name: String::from("calls.count"),
        value: String::from("9"),
    };
    let mut result = Written::default();
    let world: &mut dyn WorldAccess = &mut host.lent;
    run_sent_erased(set, &args, &mut result, world, &mut sink);
    assert_eq!(
        (sink.done, sink.unchanged, sink.failed, sink.pending),
        (0, 0, 1, 0)
    );
    // Nothing was written.
    let envelope = host.run(GetCommand::NAME, r#"{"names":["calls.count"]}"#);
    let states = envelope.result_as::<GetResult>().ok_or("a state")?;
    assert_eq!(states.states[0].value, "4");
    Ok(())
}

/// Whether the field `name` of `T` is marked as coming from data.
fn untrusted<T: Reflected>(name: &str) -> bool {
    T::TYPE_DESC
        .fields
        .iter()
        .find(|field| field.name == name)
        .is_some_and(|field| field.flags.contains(FieldFlags::UNTRUSTED))
}

/// Every text field of the results of the commands `setting.*`, by the name of the type that
/// holds it and its own, with whether it is marked untrusted: the marks of every field, read
/// as the schema reads them (an item of a list or an optional value takes the mark of its
/// field).
fn text_marks() -> BTreeSet<(&'static str, &'static str, bool)> {
    fn visit_type(
        desc: &'static t3dd_reflect::TypeDesc,
        out: &mut BTreeSet<(&'static str, &'static str, bool)>,
        depth: usize,
    ) {
        if depth > 32 {
            return;
        }
        let fields: Vec<&'static t3dd_reflect::FieldDesc> = match desc.kind {
            t3dd_reflect::TypeKind::Struct => desc.fields.iter().collect(),
            t3dd_reflect::TypeKind::Enum => desc
                .variants
                .iter()
                .flat_map(|variant| variant.fields)
                .collect(),
            t3dd_reflect::TypeKind::Tuple | t3dd_reflect::TypeKind::Opaque => {
                if let Some(item) = desc.item() {
                    visit_type(item.type_desc(), out, depth + 1);
                } else if desc.is_wrapper()
                    && let Some(field) = desc.fields.first()
                {
                    visit_type(field.type_desc(), out, depth + 1);
                }
                return;
            }
        };
        for field in fields {
            if matches!(
                field.item_kind,
                t3dd_reflect::ValueKind::Text | t3dd_reflect::ValueKind::Name
            ) {
                out.insert((
                    desc.stable_name,
                    field.name,
                    field.flags.contains(FieldFlags::UNTRUSTED),
                ));
            } else {
                visit_type(field.type_desc(), out, depth + 1);
            }
        }
    }
    let mut marks = BTreeSet::new();
    for decl in SETTING_COMMANDS.commands {
        visit_type(decl.result, &mut marks, 0);
    }
    marks
}

/// The mark each text field of the results must carry: `true` for what a person or a file
/// wrote (a value, a path, an entry or a name read from a file, a platform, a user profile),
/// `false` for what the code of the engine wrote (a name declared, a code, a kind, a moment).
/// A field added to a result is added here, its mark chosen (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
/// `001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`, points 9 and 15).
const TEXT_MARKS: &[(&str, &str, bool)] = &[
    ("setting.candidate", "origin", false),
    ("setting.candidate", "position", true),
    ("setting.candidate", "value", true),
    ("setting.conflict", "base", true),
    ("setting.conflict", "name", true),
    ("setting.conflict", "ours", true),
    ("setting.conflict", "section", true),
    ("setting.conflict", "theirs", true),
    ("setting.coverage_result", "measured_without_machine", false),
    ("setting.coverage_result", "named_constants", false),
    ("setting.coverage_result", "to_measure", false),
    ("setting.coverage_row", "lacks", false),
    ("setting.coverage_row", "name", false),
    ("setting.description", "default", false),
    ("setting.description", "default_module", false),
    ("setting.description", "default_origin", false),
    ("setting.description", "default_reads", false),
    ("setting.description", "description", false),
    ("setting.description", "fact_limits", false),
    ("setting.description", "fact_limits_missing", false),
    ("setting.description", "group", false),
    ("setting.description", "kind", false),
    ("setting.description", "limit_max", true),
    ("setting.description", "limit_max_from", true),
    ("setting.description", "limit_min", true),
    ("setting.description", "limit_min_from", true),
    ("setting.description", "module", false),
    ("setting.description", "name", false),
    ("setting.description", "reason", false),
    ("setting.description", "rebuilds", false),
    ("setting.description", "renamed_from", false),
    ("setting.description", "schema", false),
    ("setting.description", "scope", false),
    ("setting.description", "since", false),
    ("setting.description", "sources", false),
    ("setting.description", "takes_effect", false),
    ("setting.description", "unit", false),
    ("setting.description", "writer", false),
    ("setting.difference", "a", true),
    ("setting.difference", "b", true),
    ("setting.difference", "name", true),
    ("setting.export_result", "written", true),
    ("setting.exported", "name", false),
    ("setting.exported", "position", true),
    ("setting.exported", "value", true),
    ("setting.fact_row", "name", false),
    ("setting.fact_row", "provider", false),
    ("setting.fact_row", "value", true),
    ("setting.facts_result", "unknown", true),
    ("setting.file_row", "errors", true),
    ("setting.file_row", "fingerprint", false),
    ("setting.file_row", "format", false),
    ("setting.file_row", "path", true),
    ("setting.file_row", "source", false),
    ("setting.file_written", "files", true),
    ("setting.finding", "code", false),
    ("setting.finding", "file", true),
    ("setting.finding", "message", true),
    ("setting.fingerprint_result", "fingerprint", false),
    ("setting.fingerprint_result", "names", false),
    ("setting.get_result", "next", false),
    ("setting.list_result", "next", false),
    ("setting.machine_row", "clamped", false),
    ("setting.machine_row", "machine", false),
    ("setting.machine_row", "platforms", true),
    ("setting.merge_result", "written", true),
    ("setting.migrate_result", "path", true),
    ("setting.migrated_entry", "from", true),
    ("setting.migrated_entry", "to", true),
    ("setting.migrated_entry", "value", true),
    ("setting.pending_row", "name", false),
    ("setting.pending_row", "running", true),
    ("setting.pending_row", "target", true),
    ("setting.pending_row", "waiting", true),
    ("setting.pending_row", "waits_for", false),
    ("setting.platform_row", "file", true),
    ("setting.platform_row", "limits", true),
    ("setting.platform_row", "platform", true),
    ("setting.platform_row", "reasons", true),
    ("setting.profile_row", "after", true),
    ("setting.profile_row", "extends", true),
    ("setting.profile_row", "file", true),
    ("setting.profile_row", "profile", true),
    ("setting.profile_row", "selector", false),
    ("setting.profile_value", "name", false),
    ("setting.profile_value", "origin", true),
    ("setting.profile_value", "value", true),
    ("setting.refused_entry", "code", false),
    ("setting.refused_entry", "message", true),
    ("setting.refused_entry", "name", true),
    ("setting.row", "kind", false),
    ("setting.row", "name", false),
    ("setting.row", "source", true),
    ("setting.row", "unit", false),
    ("setting.row", "value", true),
    ("setting.schema_result", "fingerprint", false),
    ("setting.schema_result", "schema", false),
    ("setting.schema_written", "fingerprint", false),
    ("setting.schema_written", "path", true),
    ("setting.search_hit", "name", false),
    ("setting.search_hit", "summary", false),
    ("setting.selector_list_result", "departing_groups", false),
    ("setting.selector_row", "chooses", false),
    ("setting.selector_row", "chosen", true),
    ("setting.selector_row", "departing", true),
    ("setting.selector_row", "level_chooses", true),
    ("setting.selector_row", "name", false),
    ("setting.selector_row", "profiles", true),
    ("setting.selector_row", "source", true),
    ("setting.session_value", "name", false),
    ("setting.session_value", "value", true),
    ("setting.state", "derived_reads", false),
    ("setting.state", "limit", true),
    ("setting.state", "name", false),
    ("setting.state", "outweighed_by", true),
    ("setting.state", "outweighs", true),
    ("setting.state", "position", true),
    ("setting.state", "running", true),
    ("setting.state", "target", true),
    ("setting.state", "value", true),
    ("setting.state", "waits_for", false),
    ("setting.user_created", "profile", true),
    ("setting.user_row", "file", true),
    ("setting.user_row", "profile", true),
    ("setting.user_saved", "path", true),
    ("setting.written", "masked_by", true),
];

#[test]
fn export_marks_file_texts_untrusted() {
    for decl in SETTING_COMMANDS.commands {
        let unclassified = unclassified_text_fields(decl.result);
        assert!(
            unclassified.is_empty(),
            "{}: texts neither trusted nor untrusted: {unclassified:?}",
            decl.name
        );
    }
    // What a file or a person wrote is never taken for an instruction: a value, an entry of a
    // file, a name of a user profile or of a platform, what masks a value, where a value comes
    // from (a platform names it).
    assert!(untrusted::<Exported>("value"));
    assert!(untrusted::<Exported>("position"));
    assert!(untrusted::<SettingRow>("value"));
    assert!(untrusted::<SettingRow>("source"));
    assert!(untrusted::<RefusedEntry>("message"));
    assert!(untrusted::<RefusedEntry>("name"));
    assert!(untrusted::<Written>("masked_by"));
    assert!(untrusted::<SettingState>("target"));
    assert!(untrusted::<t3dd_settings::commands::forms::ProfileValue>(
        "origin"
    ));
    assert!(untrusted::<SettingState>("position"));
    assert!(untrusted::<CandidateRow>("position"));
    assert!(untrusted::<PendingRow>("target"));
    assert!(untrusted::<SelectorRow>("departing"));
    assert!(untrusted::<SelectorRow>("source"));
    // Every text field, its mark: not only that it has one.
    let expected: BTreeSet<(&str, &str, bool)> = TEXT_MARKS.iter().copied().collect();
    let marks = text_marks();
    let wrong: Vec<_> = marks.symmetric_difference(&expected).collect();
    assert!(wrong.is_empty(), "marks not as expected: {wrong:?}");
}

#[test]
fn an_optional_name_too_long_is_refused_as_an_argument() -> Outcome {
    let mut host = player_host();
    let set = host.run(SetCommand::NAME, r#"{"name":"calls.count","value":"6"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    // A name of platform one byte longer than a name holds, given where nothing reads it.
    let long = "p".repeat(t3dd_base::NAME_KEY_MAX_BYTES + 1);
    let save = host.run(
        SaveCommand::NAME,
        &format!(r#"{{"names":["calls.count"],"to":"user","platform":"{long}"}}"#),
    );
    assert_eq!(
        save.error_code(),
        Some(t3dd_command::codes::INVALID_ARGUMENTS),
        "{save:?}"
    );
    // Nothing done: the value stays in the session.
    let get = host.run(GetCommand::NAME, r#"{"names":["calls.count"]}"#);
    let get = get.result_as::<GetResult>().ok_or("a state")?;
    assert_eq!(get.states.first().ok_or("one state")?.position, "session");
    Ok(())
}

#[test]
fn a_path_too_long_is_refused_as_an_argument() {
    let mut host = Host::new(Start::default());
    let refused = |envelope: &t3dd_command::Envelope| {
        envelope.error_code() == Some(t3dd_command::codes::INVALID_ARGUMENTS)
    };
    // A path as long as a path holds is taken; one character more is refused.
    let extension = t3dd_base::JSON_EXTENSION;
    let relative = 4096 - "project:".len() - extension.len();
    let full = format!("project:{}{extension}", "a".repeat(relative));
    assert_eq!(full.len(), 4096);
    let export = host.run(ExportCommand::NAME, &crate::host::path_args(&full));
    assert_eq!(export.status, Status::Done, "{export:?}");
    let long = format!("project:{}{extension}", "a".repeat(relative + 1));
    let export = host.run(ExportCommand::NAME, &crate::host::path_args(&long));
    assert!(refused(&export), "{export:?}");
    // Within the bound in characters, beyond it in bytes: four bytes a character.
    let wide = format!("project:{}{extension}", "\u{1F600}".repeat(1100));
    assert!(wide.chars().count() < 4096 && wide.len() > 4096);
    let export = host.run(ExportCommand::NAME, &crate::host::path_args(&wide));
    assert!(refused(&export), "{export:?}");
}

#[test]
fn a_schema_path_too_long_is_refused() {
    let mut host = Host::new(Start::default());
    // Within the bound in characters, beyond it in bytes: four bytes a character. The bound
    // is that of the length of `setting.schema_path`, a path of the engine.
    let most = usize::try_from(*t3dd_settings::commands::FileSettings::SCHEMA_PATH_LENGTH.end())
        .unwrap_or(usize::MAX);
    let wide = '\u{1F600}';
    let relative = format!(
        "{}.json",
        wide.to_string().repeat(most / wide.len_utf8() + 1)
    );
    assert!(relative.chars().count() < most && relative.len() > most);
    // Prepared at node S2, where the path is chosen: refused there, before any job starts.
    let generate = host.run(
        SchemaGenerateCommand::NAME,
        &crate::host::path_args(&relative),
    );
    assert_eq!(generate.status, Status::Failed, "{generate:?}");
    assert_eq!(
        generate.error_code(),
        Some(t3dd_command::codes::INVALID_ARGUMENTS),
        "{generate:?}"
    );
    // Nothing written where the path, relative to the project, names a file.
    let path = StoragePath::new(StorageRoot::Project, &relative);
    assert!(
        path.is_some_and(|path| host.file(&path).is_none()),
        "written"
    );
}

#[test]
fn schema_is_written_at_the_path_of_its_setting() {
    let mut host = schema_path_host();
    // A call that names no path writes at the path of the setting, read at its call.
    let generate = host.run(SchemaGenerateCommand::NAME, "{}");
    assert_eq!(generate.status, Status::Done, "{generate:?}");
    let written = StoragePath::new(StorageRoot::Project, "tools/settings.schema.json");
    assert!(
        written.is_some_and(|path| host.file(&path).is_some()),
        "the schema is at the path of setting.schema_path"
    );
    let former = StoragePath::new(StorageRoot::Project, ".t3dd/schema/settings.schema.json");
    assert!(
        former.is_some_and(|path| host.file(&path).is_none()),
        "nothing written at the former path"
    );
}

#[test]
fn a_source_too_long_is_refused_as_an_argument() {
    let mut host = Host::new(Start::default());
    // The field an error names, by its names in the arguments; empty when it names none.
    let field_of = |diff: &t3dd_command::Envelope| {
        let mut names = String::new();
        if let Some(error) = &diff.error
            && !error.0.field.is_empty()
            && t3dd_reflect::write_path_names(DiffArgs::TYPE_DESC, &error.0.field, &mut names)
                .is_err()
        {
            names.clear();
        }
        names
    };
    let diff_of = |host: &mut Host, source: &str| {
        host.run(
            DiffCommand::NAME,
            &format!(r#"{{"a":{{"source":"{source}"}},"b":{{"source":"default"}}}}"#),
        )
    };
    // As long as `platform:<name>` holds: past the check of the arguments, refused by the
    // reading of the source (no platform of that name), which names no field.
    let full = format!("platform:{}", "p".repeat(t3dd_base::NAME_KEY_MAX_BYTES));
    assert_eq!(full.len(), 40);
    let diff = diff_of(&mut host, &full);
    assert_eq!(
        diff.error_code(),
        Some(t3dd_command::codes::INVALID_ARGUMENTS),
        "{diff:?}"
    );
    assert_eq!(field_of(&diff), "", "{diff:?}");
    // One character more: refused by the check of the arguments, which names the field.
    let long = format!("{full}p");
    let diff = diff_of(&mut host, &long);
    assert_eq!(
        diff.error_code(),
        Some(t3dd_command::codes::INVALID_ARGUMENTS),
        "{diff:?}"
    );
    assert_eq!(field_of(&diff), "/a/source", "{diff:?}");
}

#[test]
fn a_prefix_too_long_is_refused_as_an_argument() {
    let mut host = Host::new(Start::default());
    let prefix = "a".repeat(257);
    let get = host.run(GetCommand::NAME, &format!(r#"{{"prefix":"{prefix}"}}"#));
    assert_eq!(
        get.error_code(),
        Some(t3dd_command::codes::INVALID_ARGUMENTS),
        "{get:?}"
    );
}

#[test]
fn every_error_a_command_answers_is_declared() -> Outcome {
    let mut host = player_host();
    // Calls that fail, each for a cause of its own: a name, a value, an address, a source, a
    // profile, a file.
    let path = StoragePath::new(StorageRoot::User, "player/broken.json").ok_or("a path")?;
    if host.storage.write(&path, &[0xff]).is_err() {
        return Err("the file is written".into());
    }
    let failing = [
        (DescribeCommand::NAME, r#"{"name":"calls.nope"}"#),
        (GetCommand::NAME, r#"{"names":["calls.count@output:none"]}"#),
        (SourceListCommand::NAME, r#"{"name":"calls.count@99"}"#),
        (SetCommand::NAME, r#"{"name":"calls.count","value":"900"}"#),
        (SetCommand::NAME, r#"{"name":"calls.title","value":""}"#),
        (SetCommand::NAME, r#"{"name":"calls.steps@99","value":"3"}"#),
        (
            UserSetCommand::NAME,
            r#"{"name":"calls.title","value":"x"}"#,
        ),
        (ClearCommand::NAME, r#"{"names":["calls.steps@99"]}"#),
        (
            ProfileDiffCommand::NAME,
            r#"{"selector":"calls.tier","a":"x","b":"y"}"#,
        ),
        (
            FactSimulateCommand::NAME,
            r#"{"facts":[{"name":"cpu.allowed_units","value":"99999999999999999999999"}]}"#,
        ),
        (UserRemoveCommand::NAME, r#"{"profile":"nobody"}"#),
        (
            SaveCommand::NAME,
            r#"{"names":["calls.count@1"],"to":"user"}"#,
        ),
        (
            ImportCommand::NAME,
            r#"{"values":[],"path":"user:player/broken.json"}"#,
        ),
        (ImportCommand::NAME, r#"{"path":"user:player/broken.json"}"#),
        (
            FileMigrateCommand::NAME,
            r#"{"path":"user:player/broken.json"}"#,
        ),
        (ExportCommand::NAME, r#"{"path":"user:player/export.txt"}"#),
        (GetFingerprintCommand::NAME, r#"{"track":99}"#),
    ];
    for (name, args) in failing {
        let envelope = host.run(name, args);
        let code = envelope
            .error_code()
            .ok_or_else(|| format!("{name} {args}: fails"))?;
        let decl = SETTING_COMMANDS
            .commands
            .iter()
            .find(|decl| decl.name == name)
            .ok_or(name)?;
        let mut declared = decl.errors.iter().chain(t3dd_command::codes::GENERAL);
        assert!(
            declared.any(|held| **held == code),
            "{name} {args}: answers {code}, which it does not declare"
        );
    }
    // A command that writes or removes files may meet an interrupted write that can neither
    // complete nor roll back: each declares the refusal the storage then gives. Every command
    // of class `persist` writes in a job, but those answered at their preparation, whose
    // handler never runs.
    let answered_at_preparation = [
        UserSetCommand::NAME,
        UserClearCommand::NAME,
        UserCreateCommand::NAME,
    ];
    for decl in SETTING_COMMANDS.commands {
        let writes = decl.entry.effect() == t3dd_command::Effect::Persist
            && !answered_at_preparation.contains(&decl.name);
        if writes {
            assert!(
                decl.errors
                    .iter()
                    .any(|held| **held == t3dd_command::codes::WRITE_TORN),
                "{}: writes files, does not declare {}",
                decl.name,
                t3dd_command::codes::WRITE_TORN
            );
        }
    }
    Ok(())
}

#[test]
fn setting_order_kept_among_global_commands() -> Outcome {
    let mut host = Host::new(Start::default());
    // A write, then a command of another module that turns the module of the setting off,
    // then a write again: S2 runs them in the order of the main track.
    let before = queued(host.call(SetCommand::NAME, r#"{"name":"calls.count","value":"5"}"#));
    let off = queued(host.call("order.module.disable", "{}"));
    let after = queued(host.call(SetCommand::NAME, r#"{"name":"calls.count","value":"6"}"#));
    host.settle();
    let before = host.answer(before);
    let off = host.answer(off);
    let after = host.answer(after);
    assert_eq!(before.status, Status::Done, "{before:?}");
    assert_eq!(off.status, Status::Done, "{off:?}");
    assert!(
        !before
            .warnings
            .codes()
            .contains(&codes::warnings::MODULE_OFF)
    );
    assert!(
        after
            .warnings
            .codes()
            .contains(&codes::warnings::MODULE_OFF),
        "{after:?}"
    );
    Ok(())
}

/// The warnings of an answer, as the two of `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`:
/// `setting.masked`, `setting.outweighs`.
pub fn outweighing_warned(envelope: &t3dd_command::Envelope) -> (bool, bool) {
    let codes = envelope.warnings.codes();
    (
        codes.contains(&codes::warnings::MASKED),
        codes.contains(&codes::warnings::OUTWEIGHS),
    )
}

/// A host that declares a value and its floor (`FloorSettings`), with a place for the player's
/// file when `user_place`.
fn floored_host(user_place: bool) -> Host {
    Host::new(Start {
        floored: true,
        user_place,
        ..Start::default()
    })
}

/// The floor and the value it holds both set to 1 in the session.
#[track_caller]
fn set_floor_both(host: &mut Host) {
    for (name, value) in [("floor.least", "1"), ("floor.wanted", "1")] {
        let set = host.run(
            SetCommand::NAME,
            &format!(r#"{{"name":"{name}","value":"{value}"}}"#),
        );
        assert_eq!(set.status, Status::Done, "{set:?}");
    }
}

/// `name` called with `args`, which must be done: what its warnings say of the floor.
#[track_caller]
fn run_done(host: &mut Host, name: &str, args: &str) -> (bool, bool) {
    let answer = host.run(name, args);
    assert_eq!(answer.status, Status::Done, "{name} {args}: {answer:?}");
    outweighing_warned(&answer)
}

/// The lines of the plan a dry run answers; none without a plan.
pub fn plan_changes(envelope: &t3dd_command::Envelope) -> Vec<String> {
    envelope
        .result_as::<t3dd_command::Plan>()
        .map(|plan| plan.changes.clone())
        .unwrap_or_default()
}

/// A value another setting of its set acts in place of is never without effect in silence
/// (REG-14, `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`): written under its floor, it answers
/// `setting.masked` and names the floor and its value, in `masked_by` and in its state, which
/// `setting.get` gives too; written at the floor or above, nothing; the floor written above it
/// answers `setting.outweighs` and names it. Fault seen failing: the write answered `done`
/// without a warning, as the floor of the class of service did.
#[test]
fn a_value_under_its_floor_names_the_floor() -> Outcome {
    let mut host = floored_host(false);
    let mut write = |name: &str, value: &str| {
        let envelope = host.run(
            SetCommand::NAME,
            &format!(r#"{{"name":"{name}","value":"{value}"}}"#),
        );
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
        let warned = outweighing_warned(&envelope);
        let written = envelope.result_as::<Written>().cloned();
        (warned, written)
    };
    let (warned, written) = write("floor.wanted", "1");
    let written = written.ok_or("the state read back")?;
    assert_eq!(warned, (true, false), "{written:?}");
    assert_eq!(written.masked_by.as_deref(), Some("floor.least: 2"));
    assert_eq!(written.state.value, "1");
    assert_eq!(
        written.state.outweighed_by.as_deref(),
        Some("floor.least: 2")
    );
    assert!(written.version.is_some(), "the value itself changed");
    let (warned, written) = write("floor.wanted", "3");
    let written = written.ok_or("the state read back")?;
    assert_eq!(warned, (false, false), "{written:?}");
    assert_eq!(written.masked_by, None);
    assert_eq!(written.state.outweighed_by, None);
    let (warned, written) = write("floor.least", "5");
    let written = written.ok_or("the state read back")?;
    assert_eq!(warned, (false, true), "{written:?}");
    assert_eq!(written.masked_by, None);
    assert_eq!(written.state.outweighs, ["floor.wanted: 3"]);
    let get = host.run(GetCommand::NAME, r#"{"names":["floor.wanted"]}"#);
    let states = get.result_as::<GetResult>().ok_or("states")?;
    assert_eq!(
        states.states[0].outweighed_by.as_deref(),
        Some("floor.least: 5")
    );
    Ok(())
}

/// A setting of the build answers the value compiled, never its default, says that the build
/// gives it, and keeps its declared default in its description; a write is refused. Fault seen
/// failing: `setting.get` answered 4, the default, where the build had compiled 9.
#[test]
fn a_setting_of_the_build_answers_the_value_compiled() -> Outcome {
    let mut host = Host::new(Start {
        forged: true,
        ..Start::default()
    });
    let get = host.run(
        GetCommand::NAME,
        r#"{"names":["forged.room","forged.depth"]}"#,
    );
    let states = get.result_as::<GetResult>().ok_or("states")?;
    let said: Vec<(&str, &str)> = states
        .states
        .iter()
        .map(|state| (state.value.as_str(), state.position.as_str()))
        .collect();
    assert_eq!(said, [("9", "default, by the build"), ("3", "default")]);
    let described = host.run(DescribeCommand::NAME, r#"{"name":"forged.room"}"#);
    let description = described.result_as::<Description>().ok_or("described")?;
    assert_eq!(description.default, "4");
    let write = host.run(SetCommand::NAME, r#"{"name":"forged.room","value":"5"}"#);
    assert_eq!(
        write.error.as_ref().map(|error| error.code()),
        Some(codes::BUILD_TIME),
        "{write:?}"
    );
    Ok(())
}

/// The dry run of a write says in its plan what another setting of its set would do to the
/// value (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`): outweighed by the floor under it; the floor
/// written over the value, outweighing it; a value masked by the session, only that. Nothing
/// posed. Fault seen failing: the plan without the line.
#[test]
fn the_plan_of_a_write_says_what_outweighs_it() -> Outcome {
    let mut host = floored_host(false);
    let changes = |host: &mut Host, name: &str, value: &str, source: &str| {
        plan_changes(&host.run_dry(
            &format!("setting.{source}set"),
            &format!(r#"{{"name":"{name}","value":"{value}"}}"#),
        ))
    };
    let wanted = changes(&mut host, "floor.wanted", "1", "");
    assert!(
        wanted
            .iter()
            .any(|line| line == "outweighed by floor.least: 2"),
        "{wanted:?}"
    );
    let least = changes(&mut host, "floor.least", "5", "user.");
    assert!(
        least.iter().any(|line| line == "outweighs floor.wanted: 4"),
        "{least:?}"
    );
    assert_eq!(value(&mut host, "floor.least")?, "2", "nothing posed");
    let set = host.run(SetCommand::NAME, r#"{"name":"floor.least","value":"1"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    let masked = changes(&mut host, "floor.least", "5", "user.");
    assert!(
        masked.iter().all(|line| !line.starts_with("outweighs")),
        "{masked:?}"
    );
    Ok(())
}

/// A clear says what the value that shows again does (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`):
/// the floor of the session cleared brings back the default floor over a value under it,
/// `setting.outweighs`; that value cleared then brings back its default, above the floor,
/// nothing. Fault seen failing: the clear answered without a warning.
#[test]
fn a_clear_says_what_shows_again() -> Outcome {
    let mut host = floored_host(false);
    set_floor_both(&mut host);
    let cleared = host.run(ClearCommand::NAME, r#"{"names":["floor.least"]}"#);
    assert_eq!(cleared.status, Status::Done, "{cleared:?}");
    assert_eq!(outweighing_warned(&cleared), (false, true), "{cleared:?}");
    let cleared = host.run(ClearCommand::NAME, r#"{"names":["floor.wanted"]}"#);
    assert_eq!(cleared.status, Status::Done, "{cleared:?}");
    assert_eq!(outweighing_warned(&cleared), (false, false), "{cleared:?}");
    Ok(())
}

/// A save of the session to the user source says what the values saved do, as any write
/// (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`, point 15 (d)): a value under its floor,
/// `setting.masked`; a floor saved over the value, `setting.outweighs`; a value the session
/// keeps over the one saved, `setting.masked`. Fault seen failing: the save said nothing.
#[test]
fn a_save_to_the_user_says_what_its_values_do() -> Outcome {
    let mut host = floored_host(true);
    run_done(
        &mut host,
        SetCommand::NAME,
        r#"{"name":"floor.wanted","value":"1"}"#,
    );
    assert_eq!(
        run_done(
            &mut host,
            SaveCommand::NAME,
            r#"{"names":["floor.wanted"],"to":"user"}"#
        ),
        (true, false)
    );
    run_done(
        &mut host,
        SetCommand::NAME,
        r#"{"name":"floor.least","value":"3"}"#,
    );
    assert_eq!(
        run_done(
            &mut host,
            SaveCommand::NAME,
            r#"{"names":["floor.least"],"to":"user"}"#
        ),
        (false, true)
    );
    run_done(
        &mut host,
        SetCommand::NAME,
        r#"{"name":"floor.wanted","value":"9"}"#,
    );
    assert_eq!(
        run_done(
            &mut host,
            SaveCommand::NAME,
            r#"{"names":["floor.wanted"],"to":"user","keep_in_session":true}"#
        ),
        (true, false)
    );
    Ok(())
}

/// A clear says what it removed, and only that (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`,
/// point 15 (c), review round 2): a clear by a prefix, or of every entry, reads back each setting it
/// removed; a clear of a value the source does not hold says nothing of the value it did not
/// touch; a clear under a stronger source says nothing of the value of that source. Faults seen
/// failing: the prefix said nothing; the value not held said `setting.outweighs`; the value of the
/// session said `setting.outweighs` for a clear of the user source.
#[test]
fn a_clear_names_once() -> Outcome {
    // A name given twice beside a prefix that reaches it reads back once, in the order of the
    // names, then the keys the prefix alone reaches (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`,
    // point 16 (e)). Fault seen failing: the name read back twice.
    let mut host = floored_host(false);
    set_floor_both(&mut host);
    let cleared = host.run(
        ClearCommand::NAME,
        r#"{"names":["floor.wanted","floor.wanted"],"prefix":"floor."}"#,
    );
    assert_eq!(cleared.status, Status::Done, "{cleared:?}");
    let names: Vec<String> = cleared
        .result_as::<t3dd_settings::commands::forms::Cleared>()
        .ok_or("the states")?
        .states
        .iter()
        .map(|state| state.name.clone())
        .collect();
    assert_eq!(names, ["floor.wanted", "floor.least"]);
    Ok(())
}

#[test]
fn a_clear_says_what_it_removed_alone() -> Outcome {
    let mut host = floored_host(true);
    set_floor_both(&mut host);
    // By a prefix: the default floor comes back over the value of the session.
    assert_eq!(
        run_done(&mut host, ClearCommand::NAME, r#"{"prefix":"floor.least"}"#),
        (false, true)
    );
    run_done(
        &mut host,
        SetCommand::NAME,
        r#"{"name":"floor.least","value":"1"}"#,
    );
    assert_eq!(
        run_done(&mut host, ClearCommand::NAME, r#"{"all":true}"#),
        (false, false)
    );
    run_done(
        &mut host,
        SetCommand::NAME,
        r#"{"name":"floor.wanted","value":"1"}"#,
    );
    // The user source holds nothing of the floor: its clear touches nothing.
    let untouched = host.run(UserClearCommand::NAME, r#"{"names":["floor.least"]}"#);
    assert_eq!(untouched.status, Status::Unchanged, "{untouched:?}");
    assert_eq!(outweighing_warned(&untouched), (false, false));
    // The session holds a floor over the one of the user cleared: nothing said of it.
    run_done(
        &mut host,
        UserSetCommand::NAME,
        r#"{"name":"floor.least","value":"1"}"#,
    );
    run_done(
        &mut host,
        SetCommand::NAME,
        r#"{"name":"floor.least","value":"5"}"#,
    );
    assert_eq!(
        run_done(
            &mut host,
            UserClearCommand::NAME,
            r#"{"names":["floor.least"]}"#
        ),
        (false, false)
    );
    Ok(())
}

#[test]
fn set_is_read_back_and_listed() -> Outcome {
    let mut host = project_host(PROJECT);
    let envelope = host.run(SetCommand::NAME, r#"{"name":"calls.count","value":"12"}"#);
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    let written = envelope
        .result_as::<Written>()
        .ok_or("the state read back")?;
    assert_eq!(written.state.value, "12");
    assert!(written.version.is_some());
    // Unchanged the second time: no version.
    let again = host.run(SetCommand::NAME, r#"{"name":"calls.count","value":"12"}"#);
    assert_eq!(again.status, Status::Unchanged);
    // Refused without conversion, with its code.
    let refused = host.run(
        SetCommand::NAME,
        r#"{"name":"calls.count","value":"\"12\""}"#,
    );
    assert_eq!(refused.error_code(), Some(codes::WRONG_TYPE), "{refused:?}");
    let unknown = host.run(SetCommand::NAME, r#"{"name":"calls.cont","value":"1"}"#);
    assert_eq!(unknown.error_code(), Some(codes::UNKNOWN));
    // The provenance says the session wins over the project.
    let get = host.run(GetCommand::NAME, r#"{"names":["calls.count"]}"#);
    let states = get.result_as::<GetResult>().ok_or("states")?;
    assert_eq!(states.states[0].value, "12");
    assert_eq!(states.states[0].position, "session");
    // A dry run plans at S2 and poses nothing.
    let plan = host.run_dry(SetCommand::NAME, r#"{"name":"calls.count","value":"30"}"#);
    assert!(plan.dry_run);
    let get = host.run(GetCommand::NAME, r#"{"names":["calls.count"]}"#);
    assert_eq!(
        get.result_as::<GetResult>().ok_or("states")?.states[0].value,
        "12"
    );
    // Cleared, the project shows again.
    let cleared = host.run(ClearCommand::NAME, r#"{"names":["calls.count"]}"#);
    assert_eq!(cleared.status, Status::Done);
    let get = host.run(GetCommand::NAME, r#"{"names":["calls.count"]}"#);
    assert_eq!(
        get.result_as::<GetResult>().ok_or("states")?.states[0].value,
        PROJECT_COUNT
    );
    // The search finds it by its words, at once.
    let ticket = host.call(SearchCommand::NAME, r#"{"query":"count"}"#);
    let CallTicket::Ready(found) = ticket else {
        panic!("a search answers at once");
    };
    let hits = found.result_as::<SearchResult>().ok_or("hits")?;
    assert!(
        hits.hits.iter().any(|hit| hit.name == "calls.count"),
        "{hits:?}"
    );
    Ok(())
}

#[test]
fn describe_reads_the_schema_of_each_setting() -> Outcome {
    let mut host = Host::new(Start::default());
    let catalog = t3dd_settings::commands::SettingsCatalog::freeze(host.lent.0.registry());
    let full: serde_json::Value = serde_json::from_slice(&catalog.schema().full)?;
    for name in [
        "calls.count",
        "calls.title",
        "calls.tier",
        t3dd_settings::commands::FileSettings::LIST_PAGE_SIZE_NAME,
    ] {
        let envelope = host.run(DescribeCommand::NAME, &format!(r#"{{"name":"{name}"}}"#));
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
        let description = envelope.result_as::<Description>().ok_or("a description")?;
        let schema: serde_json::Value = serde_json::from_str(&description.schema)?;
        assert_eq!(schema, full["$defs"][name], "{name}");
        assert!(!description.default.is_empty(), "{name}: {description:?}");
        assert!(
            !description.default_origin.is_empty(),
            "{name}: {description:?}"
        );
    }
    Ok(())
}

/// A clear by a prefix speaks of each place that held an entry, by its own address: an entry of
/// the session held on one world alone is read back on the row of that world. Fault seen
/// failing: the common row was read, and the world, whose value changed, was not.
#[test]
fn a_clear_by_a_prefix_reads_back_the_world_that_held_the_entry() -> Outcome {
    let mut host = Host::new(Start::default());
    host.main_world_born();
    let set = host.run(SetCommand::NAME, r#"{"name":"ridge.high@0","value":"7"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    let cleared = host.run(ClearCommand::NAME, r#"{"prefix":"ridge."}"#);
    assert_eq!(cleared.status, Status::Done, "{cleared:?}");
    let cleared = cleared
        .result_as::<t3dd_settings::commands::forms::Cleared>()
        .ok_or("the clear")?;
    assert_eq!(cleared.removed, 1, "{cleared:?}");
    let places: Vec<(&str, &str)> = cleared
        .states
        .iter()
        .map(|state| (state.name.as_str(), state.target.as_str()))
        .collect();
    assert_eq!(places.len(), 1, "{places:?}");
    assert_eq!(places[0].0, "ridge.high", "{places:?}");
    assert!(!places[0].1.is_empty(), "{places:?}");
    Ok(())
}

/// A prefix is every name that begins with the text, not a domain: `ridge` reaches `ridgeline`
/// too, and a final full stop keeps to the one domain.
#[test]
fn a_prefix_is_a_text_and_a_final_full_stop_keeps_to_one_domain() -> Outcome {
    for (prefix, line) in [("ridge", "3"), ("ridge.", "9")] {
        let mut host = Host::new(Start {
            ridgeline: true,
            ..Start::default()
        });
        for (name, value) in [("ridge.cap", "20"), ("ridgeline.length", "9")] {
            let set = host.run(
                SetCommand::NAME,
                &format!(r#"{{"name":"{name}","value":"{value}"}}"#),
            );
            assert_eq!(set.status, Status::Done, "{set:?}");
        }
        let cleared = host.run(ClearCommand::NAME, &format!(r#"{{"prefix":"{prefix}"}}"#));
        assert_eq!(cleared.status, Status::Done, "{cleared:?}");
        assert_eq!(value(&mut host, "ridge.cap")?, "16", "{prefix}");
        assert_eq!(value(&mut host, "ridgeline.length")?, line, "{prefix}");
    }
    Ok(())
}

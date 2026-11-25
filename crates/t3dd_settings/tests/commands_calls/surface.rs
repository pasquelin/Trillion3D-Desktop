//! The surface of the commands `setting.*`: every one reachable by every surface (C-8), none
//! sent by a system, the texts of their results marked, their order kept among the global
//! commands, a write read back.

use t3dd_command::{
    CallTicket, CommandId, Registry, SentCommandSink, Status, StepSink, WorldAccess,
    catalog_to_openapi, not_sendable, run_sent_erased, unclassified_text_fields,
};
use t3dd_command::{StoragePath, StorageRoot};
use t3dd_reflect::{FieldFlags, Reflected};
use t3dd_settings::codes;
use t3dd_settings::commands::SETTING_COMMANDS;
use t3dd_settings::commands::forms::{
    CandidateRow, Description, Exported, GetResult, PendingRow, RefusedEntry, SearchResult,
    SelectorRow, SetArgs, SettingRow, SettingState, Written,
};

use crate::host::{Host, Outcome, Start, queued};

/// The project file the surface starts from.
const PROJECT: &str = "format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.count\" = 7\n";

/// The value of `calls.count` the project gives; its default in a build without the files of
/// the author, which reads no project file.
const PROJECT_COUNT: &str = if cfg!(feature = "author-files") {
    "7"
} else {
    "4"
};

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
            openapi.contains(&format!("/v1/commands/{}", decl.name)),
            "{} in the OpenAPI form",
            decl.name
        );
        names.push(decl.name);
    }
    assert!(names.len() >= 45, "every command of §9: {}", names.len());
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

/// A sink of the commands a system sends, that keeps their outcome.
struct Sink<'r> {
    registry: &'r Registry,
    history: t3dd_command::HistoryStore,
    ids: t3dd_base::IdSource,
    outcomes: Vec<Status>,
}

impl SentCommandSink for Sink<'_> {
    fn registry(&self) -> &Registry {
        self.registry
    }
    fn tick(&self) -> t3dd_base::TickIndex {
        t3dd_base::TickIndex(0)
    }
    fn track(&self) -> t3dd_base::TrackId {
        t3dd_command::MAIN_TRACK
    }
    fn steps(&mut self) -> &mut dyn StepSink {
        &mut self.history
    }
    fn ids(&mut self) -> &mut t3dd_base::IdSource {
        &mut self.ids
    }
    fn next_rank(&mut self) -> u32 {
        0
    }
    fn record(&mut self, _command: CommandId, status: Status) {
        self.outcomes.push(status);
    }
}

#[test]
fn system_cannot_send_setting_command() -> Outcome {
    // Every command `setting.*` sent by a system, by the path the commands of a system take
    // when their type is not known (`run_sent_erased`): the rule of `t3dd_command` refuses each
    // (the compilation refused for a typed one is proven by the documentation of
    // `t3dd_settings::commands::commands`).
    let mut host = Host::new(Start::default());
    let mut sink = Sink {
        registry: &host.commands,
        history: t3dd_command::HistoryStore::new(t3dd_command::HistoryBounds {
            max_steps: 10,
            max_bytes: 1 << 16,
        }),
        ids: t3dd_base::IdSource::new(t3dd_base::SessionSeed(4), 1)?,
        outcomes: Vec::new(),
    };
    for decl in SETTING_COMMANDS.commands {
        let (Some(args), Some(result)) = (decl.args.default_value, decl.result.default_value)
        else {
            return Err(format!("{}: its forms have a starting value", decl.name).into());
        };
        let (args, mut result) = (args(), result());
        let world: &mut dyn WorldAccess = &mut host.lent;
        sink.outcomes.clear();
        run_sent_erased(decl, args.as_ref(), result.as_mut(), world, &mut sink);
        assert_eq!(
            sink.outcomes,
            [Status::Failed],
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
        .find(|decl| decl.name == "setting.set")
        .ok_or("setting.set is declared")?;
    // A system reaching it by a name read in its data: refused by name.
    assert_eq!(
        not_sendable(set).code(),
        t3dd_command::codes::NOT_SENDABLE_FROM_SYSTEM
    );
    let mut sink = Sink {
        registry: &host.commands,
        history: t3dd_command::HistoryStore::new(t3dd_command::HistoryBounds {
            max_steps: 10,
            max_bytes: 1 << 16,
        }),
        ids: t3dd_base::IdSource::new(t3dd_base::SessionSeed(3), 1)?,
        outcomes: Vec::new(),
    };
    let args = SetArgs {
        name: String::from("calls.count"),
        value: String::from("9"),
    };
    let mut result = Written::default();
    let world: &mut dyn WorldAccess = &mut host.lent;
    run_sent_erased(set, &args, &mut result, world, &mut sink);
    assert_eq!(sink.outcomes, [Status::Failed]);
    // Nothing was written.
    let envelope = host.run("setting.get", r#"{"names":["calls.count"]}"#);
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
}

#[test]
fn every_error_a_command_answers_is_declared() -> Outcome {
    let mut host = Host::new(Start {
        user_place: true,
        ..Start::default()
    });
    // Calls that fail, each for a cause of its own: a name, a value, an address, a source, a
    // profile, a file.
    let path = StoragePath::new(StorageRoot::User, "player/broken.json").ok_or("a path")?;
    if host.storage.write(&path, &[0xff]).is_err() {
        return Err("the file is written".into());
    }
    let failing = [
        ("setting.describe", r#"{"name":"calls.nope"}"#),
        ("setting.get", r#"{"names":["calls.count@output:none"]}"#),
        ("setting.source.list", r#"{"name":"calls.count@99"}"#),
        ("setting.set", r#"{"name":"calls.count","value":"900"}"#),
        ("setting.set", r#"{"name":"calls.title","value":""}"#),
        ("setting.set", r#"{"name":"calls.steps@99","value":"3"}"#),
        ("setting.user.set", r#"{"name":"calls.title","value":"x"}"#),
        ("setting.clear", r#"{"names":["calls.steps@99"]}"#),
        (
            "setting.profile.diff",
            r#"{"selector":"calls.tier","a":"x","b":"y"}"#,
        ),
        (
            "setting.fact.simulate",
            r#"{"facts":[{"name":"cpu.allowed_units","value":"99999999999999999999999"}]}"#,
        ),
        ("setting.user.remove", r#"{"profile":"nobody"}"#),
        ("setting.save", r#"{"names":["calls.count@1"],"to":"user"}"#),
        (
            "setting.import",
            r#"{"values":[],"path":"user:player/broken.json"}"#,
        ),
        ("setting.import", r#"{"path":"user:player/broken.json"}"#),
        (
            "setting.file.migrate",
            r#"{"path":"user:player/broken.json"}"#,
        ),
        ("setting.export", r#"{"path":"user:player/export.txt"}"#),
        ("setting.get_fingerprint", r#"{"track":99}"#),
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
        "setting.user.set",
        "setting.user.clear",
        "setting.user.create",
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
    let before = queued(host.call("setting.set", r#"{"name":"calls.count","value":"5"}"#));
    let off = queued(host.call("order.module.disable", "{}"));
    let after = queued(host.call("setting.set", r#"{"name":"calls.count","value":"6"}"#));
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

#[test]
fn set_is_read_back_and_listed() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(PROJECT),
        ..Start::default()
    });
    let envelope = host.run("setting.set", r#"{"name":"calls.count","value":"12"}"#);
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    let written = envelope
        .result_as::<Written>()
        .ok_or("the state read back")?;
    assert_eq!(written.state.value, "12");
    assert!(written.version.is_some());
    // Unchanged the second time: no version.
    let again = host.run("setting.set", r#"{"name":"calls.count","value":"12"}"#);
    assert_eq!(again.status, Status::Unchanged);
    // Refused without conversion, with its code.
    let refused = host.run("setting.set", r#"{"name":"calls.count","value":"\"12\""}"#);
    assert_eq!(refused.error_code(), Some(codes::WRONG_TYPE), "{refused:?}");
    let unknown = host.run("setting.set", r#"{"name":"calls.cont","value":"1"}"#);
    assert_eq!(unknown.error_code(), Some(codes::UNKNOWN));
    // The provenance says the session wins over the project.
    let get = host.run("setting.get", r#"{"names":["calls.count"]}"#);
    let states = get.result_as::<GetResult>().ok_or("states")?;
    assert_eq!(states.states[0].value, "12");
    assert_eq!(states.states[0].position, "session");
    // A dry run plans at S2 and poses nothing.
    let plan = host.run_dry("setting.set", r#"{"name":"calls.count","value":"30"}"#);
    assert!(plan.dry_run);
    let get = host.run("setting.get", r#"{"names":["calls.count"]}"#);
    assert_eq!(
        get.result_as::<GetResult>().ok_or("states")?.states[0].value,
        "12"
    );
    // Cleared, the project shows again.
    let cleared = host.run("setting.clear", r#"{"names":["calls.count"]}"#);
    assert_eq!(cleared.status, Status::Done);
    let get = host.run("setting.get", r#"{"names":["calls.count"]}"#);
    assert_eq!(
        get.result_as::<GetResult>().ok_or("states")?.states[0].value,
        PROJECT_COUNT
    );
    // The search finds it by its words, at once.
    let ticket = host.call("setting.search", r#"{"query":"count"}"#);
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
    let catalog = t3dd_settings::commands::SettingsCatalog::freeze(host.lent.service().registry());
    let full: serde_json::Value = serde_json::from_slice(&catalog.schema().full)?;
    for name in [
        "calls.count",
        "calls.title",
        "calls.tier",
        "setting.list_page_size",
    ] {
        let envelope = host.run("setting.describe", &format!(r#"{{"name":"{name}"}}"#));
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

//! The surface of the commands `setting.*`: every one reachable by every surface (C-8), none
//! sent by a system, the texts of their results marked, their order kept among the global
//! commands, a write read back.

use t3dd_command::{
    CallTicket, CommandId, Registry, SentCommandSink, Status, StepSink, WorldAccess,
    catalog_to_openapi, not_sendable, run_sent_erased, unclassified_text_fields,
};
use t3dd_reflect::{FieldFlags, Reflected};
use t3dd_settings::codes;
use t3dd_settings::commands::SETTING_COMMANDS;
use t3dd_settings::commands::forms::{
    Exported, GetResult, RefusedEntry, SearchResult, SetArgs, SettingRow, Written,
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
fn system_cannot_send_setting_command() {
    // A command a system sends is of scope `track`: `DeferredWriter::send` takes only
    // `SystemSendable`, which no command `setting.*` has (the compilation refused is proven by
    // the documentation of `t3dd_settings::commands::commands`).
    for decl in SETTING_COMMANDS.commands {
        let sendable = decl.scope == t3dd_command::Scope::Track
            && decl.effect() == t3dd_command::Effect::Control
            && decl.phase != t3dd_command::Phase::Background;
        assert!(!sendable, "{} is not sendable by a system", decl.name);
    }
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
    // What a file or a person wrote is never taken for an instruction.
    assert!(untrusted::<Exported>("value"));
    assert!(untrusted::<SettingRow>("value"));
    assert!(untrusted::<RefusedEntry>("message"));
    assert!(untrusted::<RefusedEntry>("name"));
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

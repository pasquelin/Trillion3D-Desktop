//! The writes marked `admin` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8, §9; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md`
//! §3.9.2): a command that writes a setting marked `admin` by its name, a former name, a prefix
//! or `all`, or a fact its derived default reads, passes only with the scope `admin` of its
//! caller; without it, the call waits for a person, even when its class is granted, and no
//! setting lifts that wait. Three callers: an agent granted every class, none under
//! confirmation, without `admin`; a caller at the defaults of MCP (`observe` granted, the other
//! classes under confirmation); a person, with `admin` and `approve` (the source of the host).

use serde_json::{Value, json};
use t3dd_base::test_support::Outcome;
use t3dd_command::test_support::listen;
use t3dd_command::{
    AuthorKind, CALL_BY_NAME, COMMAND_LIST, CONFIRMATION_LIST, CallOrigin, CallRequest, CallSource,
    CallTicket, Effect, Envelope, EventSorter, EventsRead, Grants, InvocationId, JOB_CANCEL, Plan,
    Registry, ScriptReport, Status, StoragePath, StorageRoot, TopicId, codes,
};
use t3dd_settings::commands::commands::{
    ClearCommand, DescribeCommand, ExportCommand, FactClearCommand, FactSimulateCommand,
    FileMergeCommand, FileMigrateCommand, FileReloadCommand, GetCommand, ImportCommand,
    PlatformClearCommand, PlatformSetCommand, ProjectClearCommand, ProjectSetCommand, SaveCommand,
    SchemaGenerateCommand, SetCommand, SourceListCommand, UserClearCommand, UserSaveCommand,
    UserSetCommand,
};
#[cfg(feature = "author-files")]
use t3dd_settings::commands::commands::{
    PlatformCreateCommand, PlatformRemoveCommand, ProfileCheckCommand, ProfileCreateCommand,
    ProfileSetCommand,
};
use t3dd_settings::commands::forms::{Description, GetResult, ProvenanceResult};
use t3dd_settings::commands::{
    SETTING_CHANGED, SETTING_COMMANDS, SettingChangedEvent, SettingsCatalog, settings_manual,
};
use t3dd_settings::{Lookup, RegistrySettings, SettingValue};

use crate::host::{GATE_MODULE, GateSettings, Host, Start, value};
use crate::player::{player_file, save_delay_ms};

/// A setting marked `admin` that the player's file holds.
const SCOPES: &str = "gate.scopes";
/// A setting marked `admin` of the project, its default derived from a fact.
const FOLDER: &str = "gate.folder";
/// The fact the default of [`FOLDER`] reads.
const FOLDER_FACT: &str = t3dd_settings::fact_names::USER_CONFIG_DIR;
/// An ordinary setting.
const COUNT: &str = "calls.count";

/// A host with the settings marked `admin` and the place of the player's file.
fn host() -> Host {
    Host::new(Start {
        marked: true,
        user_place: true,
        ..Start::default()
    })
}

/// An agent of the link granted `grants`.
fn agent_with(number: u32, grants: Grants) -> CallSource {
    CallSource::new(
        number,
        CallOrigin::Link,
        grants,
        (AuthorKind::Agent, number),
        false,
    )
}

/// An agent granted every class, none under confirmation, without `admin`: what `--grant`
/// without `admin` gives, with no class left to confirm.
fn agent() -> CallSource {
    agent_with(20, Grants::NONE.grant_all())
}

/// A caller at the defaults of MCP: `observe` granted, every other class under confirmation.
fn mcp() -> CallSource {
    let mut grants = Grants::NONE.grant(Effect::Observe);
    for effect in Effect::ALL
        .into_iter()
        .filter(|effect| *effect != Effect::Observe)
    {
        grants = grants.under_confirmation(effect);
    }
    agent_with(21, grants)
}

/// The envelope of a call, as a client reads it.
fn json_of(host: &Host, envelope: &Envelope) -> Outcome<Value> {
    Ok(serde_json::from_str(&envelope.to_json(&host.commands))?)
}

/// A call parked for a person: its invocation, its token and its plan.
struct Asked {
    invocation: InvocationId,
    token: String,
    plan: String,
}

/// Calls `name` from `source`, which waits for a person: its token and its plan; a failure
/// when the call runs or is refused.
fn asked(host: &mut Host, source: &mut CallSource, name: &str, args: &str) -> Outcome<Asked> {
    let envelope = match host.call_from(source, name, args) {
        CallTicket::Ready(envelope) => envelope,
        CallTicket::Queued(_) => {
            host.settle();
            return Err(format!("{name} {args}: run without a person").into());
        }
    };
    let text = json_of(host, &envelope)?;
    if envelope.error_code() != Some(codes::NEEDS_CONFIRMATION) {
        return Err(format!("{name} {args}: no person asked: {text}").into());
    }
    let detail = |field: &str| {
        text["error"]["details"][field]
            .as_str()
            .map(String::from)
            .ok_or_else(|| format!("{name}: a {field}: {text}"))
    };
    Ok(Asked {
        invocation: envelope.invocation,
        token: detail("token")?,
        plan: detail("plan")?,
    })
}

/// The value and the position of each of `names`, in their order, as one `setting.get` reads
/// them back.
fn states(host: &mut Host, names: &[&str]) -> Outcome<Vec<(String, String)>> {
    let envelope = host.run(GetCommand::NAME, &json!({ "names": names }).to_string());
    let read = envelope.result_as::<GetResult>().ok_or("the states")?;
    names
        .iter()
        .map(|name| {
            read.states
                .iter()
                .find(|state| state.name == *name)
                .map(|state| (state.value.clone(), state.position.clone()))
                .ok_or_else(|| format!("the state of {name}: {read:?}").into())
        })
        .collect()
}

/// The value and the position of `name`, as `setting.get` reads them back.
fn state(host: &mut Host, name: &str) -> Outcome<(String, String)> {
    states(host, &[name])?
        .pop()
        .ok_or_else(|| format!("the state of {name}").into())
}

/// Asserts that `refused` answers `code` at the line 3 of its script, its text saying each of
/// `said`; then, once settled, that `COUNT` is still `before`: the first line never played.
#[track_caller]
fn refused_at_line_3(
    host: &mut Host,
    refused: &Envelope,
    code: t3dd_base::ErrorCode,
    said: &[&str],
    before: &(String, String),
) -> Outcome {
    assert_eq!(refused.error_code(), Some(code), "{refused:?}");
    let text = json_of(host, refused)?.to_string();
    assert!(text.contains("line 3"), "{text}");
    for said in said {
        assert!(text.contains(said), "{said}: {text}");
    }
    host.settle();
    assert_eq!(&state(host, COUNT)?, before, "the first line never played");
    Ok(())
}

/// What reads the events of a topic, subscribed before the calls of a test.
struct Watched {
    topic: TopicId,
    sorter: EventSorter,
}

impl Watched {
    /// Subscribed now to `topic`, for the person of the interface `number`.
    fn on(host: &Host, topic: &str, number: u32) -> Outcome<Self> {
        let (topics, sorter) =
            listen(&host.commands, &[topic], CallSource::interface(number).id())?;
        Ok(Self {
            topic: topics[0],
            sorter,
        })
    }

    /// The events said on the topic since the subscription, in their order.
    fn read(&mut self, host: &Host) -> EventsRead {
        host.commands.sort_events(&mut self.sorter);
        host.commands.read_events(&[self.topic], 0, 1024)
    }
}

/// What reads the events `setting.changed`, subscribed before the calls of a test.
struct Changes(Watched);

impl Changes {
    /// Subscribed now.
    fn watch(host: &Host) -> Outcome<Self> {
        Watched::on(host, SETTING_CHANGED.name, 70).map(Self)
    }

    /// How many times `name` changed since the subscription.
    fn of(&mut self, host: &mut Host, name: &str) -> Outcome<usize> {
        let Lookup::Found { key, .. } = host.lent.0.registry().decl_index().lookup(name) else {
            return Err(format!("{name} is a setting").into());
        };
        Ok(self
            .0
            .read(host)
            .events
            .iter()
            .filter_map(|record| SettingChangedEvent::from_words(&record.payload))
            .filter(|event| event.key == key)
            .count())
    }
}

/// The writes of `gate.*`, by name, prefix, all and fact, each with the setting its plan names.
fn marked_writes() -> Vec<(&'static str, String, &'static str)> {
    let scopes = json!({"name": SCOPES, "value": "[\"admin\"]"}).to_string();
    vec![
        (SetCommand::NAME, scopes.clone(), SCOPES),
        (
            ClearCommand::NAME,
            json!({"names": [SCOPES]}).to_string(),
            SCOPES,
        ),
        (
            ClearCommand::NAME,
            json!({"prefix": "gate."}).to_string(),
            SCOPES,
        ),
        (ClearCommand::NAME, json!({"all": true}).to_string(), SCOPES),
        (UserSetCommand::NAME, scopes.clone(), SCOPES),
        (
            UserClearCommand::NAME,
            json!({"names": [SCOPES]}).to_string(),
            SCOPES,
        ),
        (
            SaveCommand::NAME,
            json!({"names": [SCOPES], "to": "user"}).to_string(),
            SCOPES,
        ),
        (
            ImportCommand::NAME,
            json!({"values": [{"name": SCOPES, "value": "[\"admin\"]"}]}).to_string(),
            SCOPES,
        ),
        (
            ProjectSetCommand::NAME,
            json!({"name": FOLDER, "value": "\"elsewhere\""}).to_string(),
            FOLDER,
        ),
        (
            ProjectClearCommand::NAME,
            json!({"names": [FOLDER]}).to_string(),
            FOLDER,
        ),
        // `gate.folder` takes no value from a platform: a person is asked before the call is
        // refused for it.
        (
            PlatformSetCommand::NAME,
            json!({"platform": "small", "name": FOLDER, "value": "\"elsewhere\""}).to_string(),
            FOLDER,
        ),
        (
            PlatformClearCommand::NAME,
            json!({"platform": "small", "names": [FOLDER]}).to_string(),
            FOLDER,
        ),
        (
            PlatformClearCommand::NAME,
            json!({"platform": "small", "limits": [FOLDER]}).to_string(),
            FOLDER,
        ),
        (
            PlatformClearCommand::NAME,
            json!({"platform": "small", "all": true}).to_string(),
            FOLDER,
        ),
        (
            FactSimulateCommand::NAME,
            json!({"facts": [{"name": FOLDER_FACT, "value": "/elsewhere"}]}).to_string(),
            FOLDER,
        ),
        (
            FactClearCommand::NAME,
            json!({"names": [FOLDER_FACT]}).to_string(),
            FOLDER,
        ),
    ]
}

#[test]
fn a_marked_write_waits_for_a_person_even_when_its_class_is_granted() -> Outcome {
    let mut host = host();
    let mut changes = Changes::watch(&host)?;
    let before = states(&mut host, &[SCOPES, FOLDER])?;
    for mut caller in [agent(), mcp()] {
        for (name, args, named) in marked_writes() {
            let asked = asked(&mut host, &mut caller, name, &args)?;
            assert!(
                asked.plan.contains(named),
                "{name} {args}: the plan names {named}: {}",
                asked.plan
            );
            // The person refuses it: the table keeps room for the next.
            let refused = host.run(
                "confirmation.reject",
                &json!({"token": asked.token}).to_string(),
            );
            assert_eq!(refused.error_code(), None, "{refused:?}");
        }
    }
    host.settle();
    let after = states(&mut host, &[SCOPES, FOLDER])?;
    assert_eq!(before, after, "nothing changed");
    assert_eq!(changes.of(&mut host, SCOPES)?, 0);
    assert_eq!(changes.of(&mut host, FOLDER)?, 0);
    Ok(())
}

#[test]
fn a_person_approves_a_marked_write_on_the_moment() -> Outcome {
    let mut host = host();
    let mut changes = Changes::watch(&host)?;
    let mut caller = agent();
    let set = |value: &str| json!({"name": SCOPES, "value": value}).to_string();
    let first = asked(
        &mut host,
        &mut caller,
        SetCommand::NAME,
        &set("[\"admin\"]"),
    )?;
    let second = asked(&mut host, &mut caller, SetCommand::NAME, &set("[\"edit\"]"))?;
    // The person refuses the second: its caller hears `cancelled`, nothing changes.
    let refused = host.run(
        "confirmation.reject",
        &json!({"token": second.token}).to_string(),
    );
    assert_eq!(refused.error_code(), None, "{refused:?}");
    host.lot();
    let cancelled = host.answer(second.invocation);
    assert_eq!(
        cancelled.error_code(),
        Some(codes::CANCELLED),
        "{cancelled:?}"
    );
    assert_eq!(changes.of(&mut host, SCOPES)?, 0);
    // The person approves the first, on the moment: the caller takes it again, it is written.
    let approved = host.run(
        "confirmation.approve",
        &json!({"token": first.token}).to_string(),
    );
    assert_eq!(approved.error_code(), None, "{approved:?}");
    host.service_waits(&mut caller);
    host.settle();
    let written = host.answer(first.invocation);
    assert_eq!(written.status, Status::Done, "{written:?}");
    assert!(value(&mut host, SCOPES)?.contains("admin"));
    assert_eq!(changes.of(&mut host, SCOPES)?, 1);
    Ok(())
}

#[test]
fn no_setting_lifts_the_marked_confirmation() -> Outcome {
    // Every class granted, none left to confirm (an empty list of the classes that wait, and
    // `--grant` of every class): without `admin`, a person is asked all the same.
    let mut host = host();
    let mut caller = agent();
    for effect in Effect::ALL {
        assert!(caller.grants().grants(effect) && !caller.grants().confirms(effect));
    }
    let scopes = json!({"name": SCOPES, "value": "[\"admin\"]"}).to_string();
    for name in [SetCommand::NAME, UserSetCommand::NAME] {
        asked(&mut host, &mut caller, name, &scopes)?;
    }
    Ok(())
}

/// How many of `waiting` were told that no person confirmed them in time.
fn expired(host: &Host, waiting: &[InvocationId]) -> usize {
    host.answers
        .iter()
        .filter(|envelope| waiting.contains(&envelope.invocation))
        .filter(|envelope| envelope.error_code() == Some(codes::CONFIRMATION_EXPIRED))
        .count()
}

#[test]
fn without_a_person_a_marked_write_expires_unchanged() -> Outcome {
    let set = |value: &str| json!({"name": SCOPES, "value": value}).to_string();
    // By the delay: `confirmation.ttl_ms` at its least, before the call; no person answers.
    let least = t3dd_command::settings::bounds::CONFIRMATION_TTL_MS_LEAST;
    let mut host = host();
    let mut changes = Changes::watch(&host)?;
    let mut caller = agent();
    let before = state(&mut host, SCOPES)?;
    host.apply_command_settings(|settings| settings.confirmation_ttl_ms = least)?;
    let waiting = asked(
        &mut host,
        &mut caller,
        SetCommand::NAME,
        &set("[\"admin\"]"),
    )?
    .invocation;
    // The time the call has follows the setting: at most its least, read at once.
    let ttl = core::time::Duration::from_millis(u64::from(least));
    let left = host
        .commands
        .confirmations_time_left()
        .ok_or("a call waits for a person")?;
    assert!(left <= ttl, "{left:?} left, beyond {ttl:?}");
    // The wait the setting bounds, read again until its time passed; no duration written.
    let mut left = left;
    while !left.is_zero() {
        std::thread::sleep(left);
        left = host
            .commands
            .confirmations_time_left()
            .ok_or("the call still waits for a person")?;
    }
    host.commands.expire_confirmations();
    host.lot();
    assert_eq!(expired(&host, &[waiting]), 1, "{:?}", host.answers);
    host.settle();
    assert_eq!(state(&mut host, SCOPES)?, before, "nothing applied");
    assert_eq!(changes.of(&mut host, SCOPES)?, 0);

    // By the table, on another host, at the default delay no wait of the test reaches: two
    // calls wait, the table lowered to fewer; the call let go is told, nothing applied.
    let mut host = self::host();
    let mut changes = Changes::watch(&host)?;
    let mut caller = agent();
    let before = state(&mut host, SCOPES)?;
    let waiting = [
        asked(
            &mut host,
            &mut caller,
            SetCommand::NAME,
            &set("[\"admin\"]"),
        )?
        .invocation,
        asked(&mut host, &mut caller, SetCommand::NAME, &set("[\"edit\"]"))?.invocation,
    ];
    host.apply_command_settings(|settings| {
        settings.confirmation_max_pending =
            t3dd_command::settings::bounds::CONFIRMATION_MAX_PENDING_LEAST;
    })?;
    host.lot();
    assert_eq!(expired(&host, &waiting), 1, "{:?}", host.answers);
    host.settle();
    assert_eq!(state(&mut host, SCOPES)?, before, "nothing applied");
    assert_eq!(changes.of(&mut host, SCOPES)?, 0);
    Ok(())
}

/// The plan of a dry run of `name` from `source`, settled.
fn planned(host: &mut Host, source: &mut CallSource, name: &str, args: &str) -> Outcome<Plan> {
    let ticket = host
        .commands
        .call(source, CallRequest::json(name, args).dry_run());
    let envelope = host.settled(ticket);
    envelope
        .result_as::<Plan>()
        .cloned()
        .ok_or_else(|| format!("{name} {args}: a plan: {envelope:?}").into())
}

/// A call whose dry run names the values before and after: the command, its arguments, the
/// setting marked `admin` it is about, and whether the call changes its value.
type DryRun = (&'static str, String, &'static str, bool);

/// The dry run of each of `calls` by the agent, then the same call made for good with `admin`:
/// the plan names the value of its setting before and after, as `setting.get` reads them, every
/// other setting marked `admin` whose value the call changes too, and every one it names is
/// right.
fn dry_runs_say_the_values(host: &mut Host, calls: Vec<DryRun>) -> Outcome {
    let mut caller = agent();
    // Every setting marked `admin` these calls may cover: those of the tests, and those of the
    // settings whose default reads the same fact.
    let marked = [
        SCOPES,
        FOLDER,
        t3dd_settings::commands::FileSettings::DEV_USER_DIR_NAME,
        t3dd_settings::commands::FileSettings::USER_FILE_NAME,
    ];
    for (name, args, setting, changes) in calls {
        let plan = planned(host, &mut caller, name, &args)?;
        let before = states(host, &marked)?;
        let done = host.run(name, &args);
        assert_eq!(done.error_code(), None, "{name} {args}: {done:?}");
        let after = states(host, &marked)?;
        for ((covered, (before, _)), (after, _)) in marked.into_iter().zip(before).zip(after) {
            if covered == setting {
                assert_eq!(
                    before != after,
                    changes,
                    "{name} {args}: {before} then {after}"
                );
            }
            let line = if before == after {
                format!("{covered}: stays {before}")
            } else {
                format!("{covered}: {before} to {after}")
            };
            // The setting of the call is named, every other the call changes too, and every one
            // the plan names is right.
            let head = format!("{covered}: ");
            let named = plan.changes.iter().any(|change| change.starts_with(&head));
            if covered == setting || named || before != after {
                assert!(
                    plan.changes.contains(&line),
                    "{name} {args}: the plan says {line}: {plan:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn a_marked_dry_run_names_the_values_before_and_after() -> Outcome {
    let set = |setting: &str, value: &str| json!({"name": setting, "value": value}).to_string();
    // By name, in each source: the session, then the player's file and the project while the
    // session holds a value, which masks them; a clear by a prefix that covers it; the value of
    // the session moved to the player's file, which stays the value.
    let mut calls: Vec<DryRun> = vec![
        (SetCommand::NAME, set(SCOPES, "[\"admin\"]"), SCOPES, true),
        (
            UserSetCommand::NAME,
            set(SCOPES, "[\"edit\"]"),
            SCOPES,
            false,
        ),
        (
            ClearCommand::NAME,
            json!({"prefix": "gate."}).to_string(),
            SCOPES,
            true,
        ),
        (SetCommand::NAME, set(SCOPES, "[\"admin\"]"), SCOPES, true),
        (
            SaveCommand::NAME,
            json!({"names": [SCOPES], "to": "user"}).to_string(),
            SCOPES,
            false,
        ),
    ];
    if cfg!(feature = "author-files") {
        calls.push((SetCommand::NAME, set(FOLDER, "\"held\""), FOLDER, true));
        calls.push((
            ProjectSetCommand::NAME,
            set(FOLDER, "\"elsewhere\""),
            FOLDER,
            false,
        ));
    }
    dry_runs_say_the_values(&mut host(), calls)?;
    // A fact the default reads, on a host where no source holds a value of that setting:
    // simulated, then given back to the machine; then the project's file, which no stronger
    // source masks there, gives it its value.
    let fact = || json!([{"name": FOLDER_FACT, "value": "/elsewhere"}]);
    let mut calls: Vec<DryRun> = vec![
        (
            FactSimulateCommand::NAME,
            json!({"facts": fact()}).to_string(),
            FOLDER,
            true,
        ),
        (
            FactClearCommand::NAME,
            json!({"names": [FOLDER_FACT]}).to_string(),
            FOLDER,
            true,
        ),
    ];
    if cfg!(feature = "author-files") {
        calls.push((
            ProjectSetCommand::NAME,
            set(FOLDER, "\"elsewhere\""),
            FOLDER,
            true,
        ));
    }
    dry_runs_say_the_values(&mut host(), calls)
}

#[test]
fn an_ordinary_setting_keeps_the_rules_of_its_class() -> Outcome {
    let mut host = host();
    let count = json!({"name": COUNT, "value": "9"}).to_string();
    let calls = [
        (SetCommand::NAME, count.clone()),
        (
            SaveCommand::NAME,
            json!({"names": [COUNT], "to": "user"}).to_string(),
        ),
        (UserSetCommand::NAME, count.clone()),
        (
            UserClearCommand::NAME,
            json!({"names": [COUNT]}).to_string(),
        ),
        (ClearCommand::NAME, json!({"prefix": "calls."}).to_string()),
        (
            ImportCommand::NAME,
            json!({"values": [{"name": COUNT, "value": "8"}]}).to_string(),
        ),
    ];
    // The agent holds every class: each runs, never asking a person.
    let mut caller = agent();
    for (name, args) in &calls {
        let ticket = host.call_from(&mut caller, name, args);
        let envelope = host.settled(ticket);
        assert_eq!(envelope.error_code(), None, "{name} {args}: {envelope:?}");
    }
    // At the defaults of MCP, the class waits for a person; the plan names no setting marked.
    let mut caller = mcp();
    for (name, args) in &calls {
        let asked = asked(&mut host, &mut caller, name, args)?;
        assert!(!asked.plan.contains("marked admin"), "{}", asked.plan);
    }
    Ok(())
}

#[test]
fn an_admin_caller_writes_a_marked_setting() -> Outcome {
    let mut host = host();
    let mut changes = Changes::watch(&host)?;
    let session = host.run(
        SetCommand::NAME,
        &json!({"name": SCOPES, "value": "[\"admin\"]"}).to_string(),
    );
    assert_eq!(session.status, Status::Done, "{session:?}");
    assert!(value(&mut host, SCOPES)?.contains("admin"));
    let user = host.run(
        UserSetCommand::NAME,
        &json!({"name": SCOPES, "value": "[\"edit\"]"}).to_string(),
    );
    assert_eq!(user.status, Status::Done, "{user:?}");
    // The session masks the player's file: its value cleared, the file's is read back.
    let cleared = host.run(ClearCommand::NAME, &json!({"names": [SCOPES]}).to_string());
    assert_eq!(cleared.error_code(), None, "{cleared:?}");
    host.settle();
    let read = value(&mut host, SCOPES)?;
    assert!(read.contains("edit") && !read.contains("admin"), "{read}");
    // Set in the session, then the file's value come back.
    assert_eq!(changes.of(&mut host, SCOPES)?, 2);
    Ok(())
}

/// The text of a script `t3dd.script.v1` of the calls `calls`, each a command and its
/// arguments: its header is its line 1.
fn script_text(calls: &[(&str, Value)]) -> String {
    let mut text = String::from("{\"format\":\"t3dd.script.v1\",\"seed\":\"00000000000000a1\"}\n");
    for (name, args) in calls {
        text.push_str(&json!({"call": name, "args": args}).to_string());
        text.push('\n');
    }
    text
}

/// The arguments of `script.run` given the script of the calls `calls` whole.
fn script(calls: &[(&str, Value)]) -> String {
    json!({"script": script_text(calls)}).to_string()
}

/// A line of a script that calls `name` with `args` by `command.call`.
fn called(name: &str, args: Value) -> (&'static str, Value) {
    (CALL_BY_NAME, json!({"name": name, "args": args}))
}

/// The value `name` holds in the position `position` (`session`, `user`), as
/// `setting.source.list` reads it back for the common value; `None` when it holds none.
fn held_in(host: &mut Host, name: &str, position: &str) -> Outcome<Option<String>> {
    let envelope = host.run(
        SourceListCommand::NAME,
        &json!({ "name": name }).to_string(),
    );
    let provenance = envelope
        .result_as::<ProvenanceResult>()
        .ok_or_else(|| format!("the provenance of {name}: {envelope:?}"))?;
    let row = provenance.rows.first().ok_or("the common row")?;
    Ok(row
        .candidates
        .iter()
        .find(|candidate| candidate.position == position)
        .map(|candidate| candidate.value.clone()))
}

/// The report of the replay `envelope` answered.
fn report(envelope: &Envelope) -> Outcome<ScriptReport> {
    envelope
        .result_as::<ScriptReport>()
        .cloned()
        .ok_or_else(|| format!("a report: {envelope:?}").into())
}

/// The arguments of `script.run` that name the script of the calls `calls`, written in the
/// files of the project.
fn script_at_path(host: &Host, calls: &[(&str, Value)]) -> Outcome<String> {
    let path = StoragePath::new(StorageRoot::Project, "scripts/replayed.jsonl").ok_or("a path")?;
    host.storage
        .write(&path, script_text(calls).as_bytes())
        .map_err(|error| format!("the script written: {error:?}"))?;
    Ok(json!({ "path": path.to_text() }).to_string())
}

/// `name` with `args` asked of a person by `caller`, approved, taken again and settled: its
/// invocation.
fn approved(
    host: &mut Host,
    caller: &mut CallSource,
    name: &str,
    args: &str,
) -> Outcome<InvocationId> {
    let asked = asked(host, caller, name, args)?;
    let approved = host.run(
        "confirmation.approve",
        &json!({"token": asked.token}).to_string(),
    );
    assert_eq!(approved.error_code(), None, "{approved:?}");
    host.service_waits(caller);
    host.settle();
    Ok(asked.invocation)
}

/// [`approved`] for `script.run` of `run`.
fn approved_run(host: &mut Host, caller: &mut CallSource, run: &str) -> Outcome<InvocationId> {
    approved(host, caller, "script.run", run)
}

/// `script.run` of `run` asked of a person by `caller`, approved, played and settled: its
/// final answer.
fn confirmed_run(host: &mut Host, caller: &mut CallSource, run: &str) -> Outcome<Envelope> {
    let invocation = approved_run(host, caller, run)?;
    Ok(host.answer(invocation))
}

#[test]
fn a_marked_write_called_by_name_in_a_script_is_refused_before_it_runs() -> Outcome {
    let mut host = host();
    let before = state(&mut host, COUNT)?;
    let ordinary = (SetCommand::NAME, json!({"name": COUNT, "value": "9"}));
    let marked = json!({"name": SCOPES, "value": "[\"admin\"]"});
    // The marked write called by name, then within a script that `command.call` names.
    let direct = script(&[
        ordinary.clone(),
        called(UserSetCommand::NAME, marked.clone()),
    ]);
    let nested = script(&[
        ordinary.clone(),
        called(
            "script.run",
            json!({"script": script_text(&[(UserSetCommand::NAME, marked)])}),
        ),
    ]);
    let mut caller = agent();
    for run in [&direct, &nested] {
        let ticket = host.call_from(&mut caller, "script.run", run);
        let refused = host.settled(ticket);
        refused_at_line_3(
            &mut host,
            &refused,
            codes::PERMISSION_DENIED,
            &[UserSetCommand::NAME, "call it alone: a person confirms it"],
            &before,
        )?;
        assert_eq!(
            host.commands.confirmations_time_left(),
            None,
            "no person asked"
        );
    }
    // With `admin`, both play: each round writes the marked value itself, the player's file
    // holding none before it.
    for run in [&direct, &nested] {
        assert_eq!(
            held_in(&mut host, SCOPES, "user")?,
            None,
            "nothing written yet"
        );
        let started = host.run("script.run", run);
        assert_eq!(started.error_code(), None, "{started:?}");
        host.settle();
        let played = host.answer(started.invocation);
        assert_eq!(report(&played)?.status, "done", "{played:?}");
        assert_eq!(value(&mut host, COUNT)?, "9");
        let written = held_in(&mut host, SCOPES, "user")?.unwrap_or_default();
        assert!(
            written.contains("admin"),
            "the marked value written: {written}"
        );
        let cleared = host.run(ClearCommand::NAME, &json!({"names": [COUNT]}).to_string());
        assert_eq!(cleared.error_code(), None, "{cleared:?}");
        let cleared = host.run(
            UserClearCommand::NAME,
            &json!({"names": [SCOPES]}).to_string(),
        );
        assert_eq!(cleared.error_code(), None, "{cleared:?}");
        host.settle();
    }
    // Read from a path by a caller granted `control` with `persist` under confirmation, the
    // reading confirmed: the line that waits refuses the replay before anything plays.
    let mut host = self::host();
    let before = state(&mut host, COUNT)?;
    let run = script_at_path(
        &host,
        &[
            (SetCommand::NAME, json!({"name": COUNT, "value": "9"})),
            called(UserSetCommand::NAME, json!({"name": COUNT, "value": "5"})),
        ],
    )?;
    let mut reader = agent_with(
        22,
        Grants::NONE
            .grant(Effect::Observe)
            .grant(Effect::Control)
            .under_confirmation(Effect::Persist),
    );
    let refused = confirmed_run(&mut host, &mut reader, &run)?;
    refused_at_line_3(
        &mut host,
        &refused,
        codes::PERMISSION_DENIED,
        &[UserSetCommand::NAME],
        &before,
    )?;
    Ok(())
}

#[test]
fn a_dry_run_called_by_name_in_a_script_plays() -> Outcome {
    let mut host = host();
    let before = state(&mut host, SCOPES)?;
    let run = script(&[
        (SetCommand::NAME, json!({"name": COUNT, "value": "9"})),
        (
            CALL_BY_NAME,
            json!({
                "name": UserSetCommand::NAME,
                "args": {"name": SCOPES, "value": "[\"admin\"]"},
                "dry_run": true,
            }),
        ),
    ]);
    let mut caller = agent();
    let ticket = host.call_from(&mut caller, "script.run", &run);
    let started = host.settled(ticket);
    assert_eq!(started.error_code(), None, "{started:?}");
    host.settle();
    let played = host.answer(started.invocation);
    assert_eq!(report(&played)?.status, "done", "{played:?}");
    assert_eq!(value(&mut host, COUNT)?, "9");
    assert_eq!(
        state(&mut host, SCOPES)?,
        before,
        "a dry run writes nothing"
    );
    assert_eq!(
        host.commands.confirmations_time_left(),
        None,
        "no person asked"
    );
    Ok(())
}

#[test]
fn a_script_calling_command_call_by_itself_is_refused_before_it_runs() -> Outcome {
    let mut host = host();
    let before = state(&mut host, COUNT)?;
    let run = script(&[
        (SetCommand::NAME, json!({"name": COUNT, "value": "9"})),
        called(CALL_BY_NAME, json!({"name": COMMAND_LIST, "args": {}})),
    ]);
    let mut caller = agent();
    let ticket = host.call_from(&mut caller, "script.run", &run);
    let refused = host.settled(ticket);
    refused_at_line_3(
        &mut host,
        &refused,
        codes::INVALID_ARGUMENTS,
        &["command.call does not call itself"],
        &before,
    )?;
    Ok(())
}

#[test]
fn a_confirmed_script_grants_the_class_of_a_command_called_by_name() -> Outcome {
    let mut host = host();
    let run = script(&[called(
        UserSetCommand::NAME,
        json!({"name": COUNT, "value": "5"}),
    )]);
    replayed_alone(&mut host, &run)?;
    assert_eq!(held_in(&mut host, COUNT, "user")?.as_deref(), Some("5"));
    Ok(())
}

#[test]
fn a_confirmed_script_grants_the_classes_its_nested_script_asks() -> Outcome {
    let mut host = host();
    let run = script(&[
        (SetCommand::NAME, json!({"name": COUNT, "value": "7"})),
        (
            "script.run",
            json!({"script": script_text(&[(
                UserSetCommand::NAME,
                json!({"name": COUNT, "value": "5"}),
            )])}),
        ),
    ]);
    replayed_alone(&mut host, &run)?;
    assert_eq!(held_in(&mut host, COUNT, "session")?.as_deref(), Some("7"));
    assert_eq!(held_in(&mut host, COUNT, "user")?.as_deref(), Some("5"));
    Ok(())
}

/// `script.run` of `run` asked of a person by a caller at the defaults of MCP, approved and
/// played: it ends done, and no second person was asked.
#[track_caller]
fn replayed_alone(host: &mut Host, run: &str) -> Outcome {
    let mut caller = mcp();
    let replayed = confirmed_run(host, &mut caller, run)?;
    assert_eq!(report(&replayed)?.status, "done", "{replayed:?}");
    assert_eq!(
        host.commands.confirmations_time_left(),
        None,
        "no second person asked"
    );
    Ok(())
}

/// `script.run` of `run` asked of a person by `caller`, approved and settled while its replay
/// pauses on a line that waits for a person: its invocation and its job.
fn paused_run(
    host: &mut Host,
    caller: &mut CallSource,
    run: &str,
) -> Outcome<(InvocationId, String)> {
    let invocation = approved_run(host, caller, run)?;
    let started = host
        .answers
        .iter()
        .filter(|envelope| envelope.invocation == invocation)
        .collect::<Vec<_>>();
    match started[..] {
        [pending] if pending.status == Status::Pending => Ok((
            invocation,
            pending.job.map(|job| job.to_string()).ok_or("a job")?,
        )),
        _ => Err(format!("the replay paused, no final answer: {started:?}").into()),
    }
}

/// The entries `confirmation.list` gives.
fn waiting_requests(host: &mut Host) -> Outcome<Vec<Value>> {
    let list = host.run(CONFIRMATION_LIST, "{}");
    let mut list = json_of(host, &list)?;
    match list["result"]["confirmations"].take() {
        Value::Array(entries) => Ok(entries),
        _ => Err(format!("a list: {list}").into()),
    }
}

/// The request `confirmation.list` gives for a line of the replay of `job`: its token and its
/// entry.
fn request_of(host: &mut Host, job: &str) -> Outcome<(String, Value)> {
    let entry = waiting_requests(host)?
        .into_iter()
        .find(|entry| entry["job"] == job)
        .ok_or_else(|| format!("a request of the job {job}"))?;
    let token = entry["token"].as_str().ok_or("a token")?.to_owned();
    Ok((token, entry))
}

/// The tokens `confirmation.list` gives.
fn requests(host: &mut Host) -> Outcome<Vec<String>> {
    Ok(waiting_requests(host)?
        .iter()
        .filter_map(|entry| entry["token"].as_str().map(str::to_owned))
        .collect())
}

/// `name` of the job `job` (`job.status`, `job.cancel`), as JSON.
fn on_job(host: &mut Host, name: &str, job: &str) -> Outcome<Value> {
    let envelope = host.run(name, &json!({ "id": job }).to_string());
    json_of(host, &envelope)
}

/// The person answers the request `token` by `name` (`confirmation.approve`,
/// `confirmation.reject`): the envelope of that call.
fn decided(host: &mut Host, name: &str, token: &str) -> Envelope {
    host.run(name, &json!({ "token": token }).to_string())
}

/// The request `token` decided by `verdict`, `confirmation.approve` or `confirmation.reject`,
/// then the host settled: the report the replay `invocation` ends with.
#[track_caller]
fn decided_replay(
    host: &mut Host,
    invocation: InvocationId,
    verdict: &str,
    token: &str,
) -> Outcome<ScriptReport> {
    let decision = decided(host, verdict, token);
    assert_eq!(decision.error_code(), None, "{decision:?}");
    host.settle();
    report(&host.answer(invocation))
}

/// The replay of a script that reads [`title_file`] in its middle, asked of a person by
/// `caller`, approved and paused on that reading: its invocation, its job and the token of the
/// request the reading waits on.
fn paused_on_the_reading(
    host: &mut Host,
    caller: &mut CallSource,
) -> Outcome<(InvocationId, String, String)> {
    let run = reading_in_the_middle(title_file(host)?);
    let (invocation, job) = paused_run(host, caller, &run)?;
    let (token, _) = request_of(host, &job)?;
    Ok((invocation, job, token))
}

/// A file of the project that sets the title, and the arguments of `script.run` that read it.
fn title_file(host: &Host) -> Outcome<Value> {
    let file = script_at_path(
        host,
        &[(
            SetCommand::NAME,
            json!({"name": "calls.title", "value": "second"}),
        )],
    )?;
    Ok(serde_json::from_str(&file)?)
}

/// A script that sets the count, reads a file that waits for a person, then sets the free
/// choice `calls.night`.
fn reading_in_the_middle(file: Value) -> String {
    script(&[
        (SetCommand::NAME, json!({"name": COUNT, "value": "7"})),
        ("script.run", file),
        (
            SetCommand::NAME,
            json!({"name": "calls.night", "value": "true"}),
        ),
    ])
}

/// The line of `report` that answered `status`, as JSON.
fn line_of(report: &ScriptReport, status: &str) -> Outcome<Value> {
    report
        .lines
        .iter()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|line| line["status"] == status)
        .ok_or_else(|| format!("a line {status}: {report:?}").into())
}

/// A script that sets `COUNT` to 7 in the session, then runs a file of the project that sets
/// it to 5 for the player: the reading of that file waits for a person.
fn script_running_a_file(host: &Host) -> Outcome<String> {
    let file = script_at_path(
        host,
        &[(UserSetCommand::NAME, json!({"name": COUNT, "value": "5"}))],
    )?;
    Ok(script(&[
        (SetCommand::NAME, json!({"name": COUNT, "value": "7"})),
        ("script.run", serde_json::from_str(&file)?),
    ]))
}

#[test]
fn a_confirmed_script_gives_no_unseen_class_to_a_file_it_runs() -> Outcome {
    let mut host = host();
    let before = held_in(&mut host, COUNT, "user")?;
    let run = script_running_a_file(&host)?;
    let mut caller = mcp();
    // One person confirms the script; its replay plays the first line, then pauses on the
    // reading of the file, which waits for a person: no answer yet.
    let (invocation, job) = paused_run(&mut host, &mut caller, &run)?;
    assert_eq!(held_in(&mut host, COUNT, "session")?.as_deref(), Some("7"));
    // The person confirms the reading too: the replay takes it again and goes on.
    let (token, _) = request_of(&mut host, &job)?;
    let replayed = decided_replay(&mut host, invocation, "confirmation.approve", &token)?;
    // The line of the reading answers with the end of its job (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md,
    // §3.8.3): that job refuses the line of the file, which nobody saw, and
    // the replay stops there.
    assert_eq!(replayed.status, "stopped", "{replayed:?}");
    assert_eq!(
        replayed.stopped,
        codes::PERMISSION_DENIED.as_str(),
        "{replayed:?}"
    );
    let reading = line_of(&replayed, "failed")?;
    let nested = reading["job"].as_str().ok_or("the job of the reading")?;
    let status = on_job(&mut host, "job.status", nested)?;
    assert_eq!(status["result"]["state"], "failed", "{status}");
    assert_eq!(
        status["result"]["error"],
        codes::PERMISSION_DENIED.as_str(),
        "{status}"
    );
    let ended = status["result"]["result"].as_str().unwrap_or_default();
    assert!(
        ended.contains("did not see a script read from a path"),
        "{status}"
    );
    assert_eq!(
        held_in(&mut host, COUNT, "user")?,
        before,
        "nothing written"
    );
    assert!(requests(&mut host)?.is_empty(), "no request waits");
    Ok(())
}

#[test]
fn a_paused_replay_says_what_it_waits_for() -> Outcome {
    let mut host = host();
    let run = script_running_a_file(&host)?;
    let mut caller = mcp();
    let (_, job) = paused_run(&mut host, &mut caller, &run)?;
    // The request names the job of the replay and its line: the second call, line 3 of the
    // text, after its header.
    let (token, entry) = request_of(&mut host, &job)?;
    assert_eq!(entry["command"], "script.run", "{entry}");
    assert_eq!(entry["line"], 3, "{entry}");
    // The job says the token it waits for.
    let status = on_job(&mut host, "job.status", &job)?;
    assert_eq!(status["result"]["state"], "running", "{status}");
    assert_eq!(status["result"]["waits_for_person"], token, "{status}");
    let approved = decided(&mut host, "confirmation.approve", &token);
    assert_eq!(approved.error_code(), None, "{approved:?}");
    host.settle();
    let status = on_job(&mut host, "job.status", &job)?;
    assert_eq!(status["result"]["waits_for_person"], "", "{status}");
    Ok(())
}

#[test]
fn a_replay_waits_for_a_person_then_goes_on() -> Outcome {
    let mut host = host();
    let before = (
        value(&mut host, "calls.title")?,
        value(&mut host, "calls.night")?,
    );
    let run = reading_in_the_middle(title_file(&host)?);
    let mut caller = mcp();
    // One confirmation at the gate, then the reading waits: the line after it does not play.
    let (invocation, job) = paused_run(&mut host, &mut caller, &run)?;
    assert_eq!(value(&mut host, COUNT)?, "7");
    assert_eq!(
        (
            value(&mut host, "calls.title")?,
            value(&mut host, "calls.night")?
        ),
        before,
        "nothing after the reading played"
    );
    let (token, _) = request_of(&mut host, &job)?;
    let replayed = decided_replay(&mut host, invocation, "confirmation.approve", &token)?;
    assert_eq!(replayed.status, "done", "{replayed:?}");
    assert_eq!(value(&mut host, "calls.title")?, "\"second\"");
    assert_eq!(value(&mut host, "calls.night")?, "true");
    Ok(())
}

#[test]
fn a_refused_line_ends_a_paused_replay() -> Outcome {
    // Refused, the replay stopping at the first failure: it stops there.
    let mut host = host();
    let night = value(&mut host, "calls.night")?;
    let mut caller = mcp();
    let (invocation, _, token) = paused_on_the_reading(&mut host, &mut caller)?;
    let replayed = decided_replay(&mut host, invocation, "confirmation.reject", &token)?;
    assert_eq!(replayed.status, "stopped", "{replayed:?}");
    assert_eq!(replayed.stopped, codes::CANCELLED.as_str(), "{replayed:?}");
    assert_eq!(value(&mut host, "calls.night")?, night, "never played");

    // Refused, the replay going on after a failure: the line after it plays.
    let mut host = self::host();
    let mut caller = mcp();
    let mut whole: Value = serde_json::from_str(&reading_in_the_middle(title_file(&host)?))?;
    whole["stop_on_error"] = json!(false);
    let (invocation, job) = paused_run(&mut host, &mut caller, &whole.to_string())?;
    let (token, _) = request_of(&mut host, &job)?;
    let replayed = decided_replay(&mut host, invocation, "confirmation.reject", &token)?;
    assert_eq!(replayed.status, "done", "{replayed:?}");
    let failed = line_of(&replayed, "failed")?;
    assert_eq!(
        failed["error"]["code"],
        codes::CANCELLED.as_str(),
        "{failed}"
    );
    assert_eq!(value(&mut host, "calls.night")?, "true");

    // The table lowered to its least while the replay waits, its request in the second place:
    // no person confirmed it in time.
    let mut host = self::host();
    let mut caller = mcp();
    let night = value(&mut host, "calls.night")?;
    let mut agent = agent();
    let first = asked(
        &mut host,
        &mut agent,
        SetCommand::NAME,
        &json!({"name": SCOPES, "value": "[\"admin\"]"}).to_string(),
    )?;
    let (invocation, _, _) = paused_on_the_reading(&mut host, &mut caller)?;
    host.apply_command_settings(|settings| {
        settings.confirmation_max_pending =
            t3dd_command::settings::bounds::CONFIRMATION_MAX_PENDING_LEAST;
    })?;
    host.settle();
    let replayed = report(&host.answer(invocation))?;
    assert_eq!(replayed.status, "stopped", "{replayed:?}");
    assert_eq!(
        replayed.stopped,
        codes::CONFIRMATION_EXPIRED.as_str(),
        "{replayed:?}"
    );
    assert_eq!(value(&mut host, "calls.night")?, night, "never played");
    assert_eq!(
        requests(&mut host)?,
        [first.token],
        "the first request kept"
    );
    Ok(())
}

/// What reads the events `confirmation.resolved`, subscribed before the calls of a test.
struct Resolutions(Watched);

impl Resolutions {
    /// Subscribed now.
    fn watch(host: &Host) -> Outcome<Self> {
        Watched::on(host, "confirmation.resolved", 71).map(Self)
    }

    /// The outcomes said of the request `token` since the subscription.
    fn of(&mut self, host: &Host, token: &str) -> Outcome<Vec<u64>> {
        let token = u64::from_str_radix(token, 16)?;
        Ok(self
            .0
            .read(host)
            .events
            .iter()
            .filter(|record| record.payload[0] == token)
            .map(|record| record.payload[1])
            .collect())
    }
}

#[test]
fn the_end_of_a_replay_frees_its_places() -> Outcome {
    let mut host = host();
    let mut resolutions = Resolutions::watch(&host)?;
    let mut caller = mcp();
    let (_, job, token) = paused_on_the_reading(&mut host, &mut caller)?;
    // One place in the table, the replay's.
    host.apply_command_settings(|settings| {
        settings.confirmation_max_pending =
            t3dd_command::settings::bounds::CONFIRMATION_MAX_PENDING_LEAST;
    })?;
    host.settle();
    // Its job cancelled while it waits: the request is withdrawn, and said so.
    let cancelled = on_job(&mut host, JOB_CANCEL, &job)?;
    assert_eq!(cancelled["result"]["stopped"], true, "{cancelled}");
    host.settle();
    assert!(requests(&mut host)?.is_empty(), "the request withdrawn");
    assert_eq!(resolutions.of(&host, &token)?, [3], "said withdrawn");
    let late = decided(&mut host, "confirmation.approve", &token);
    assert_eq!(late.error_code(), Some(codes::NOT_FOUND), "{late:?}");
    // Its place is free: a new request gets it.
    let mut agent = agent();
    let next = asked(
        &mut host,
        &mut agent,
        SetCommand::NAME,
        &json!({"name": SCOPES, "value": "[\"admin\"]"}).to_string(),
    )?;
    let rejected = decided(&mut host, "confirmation.reject", &next.token);
    assert_eq!(rejected.error_code(), None, "{rejected:?}");
    host.settle();

    // A replay approved: no endpoint counts its call; cancelled before its next step, the
    // table keeps nothing of it.
    let (_, job, token) = paused_on_the_reading(&mut host, &mut caller)?;
    let approved = decided(&mut host, "confirmation.approve", &token);
    assert_eq!(approved.error_code(), None, "{approved:?}");
    assert_eq!(host.commands.approved_calls_to_take(), 0);
    let cancelled = on_job(&mut host, JOB_CANCEL, &job)?;
    assert_eq!(cancelled["result"]["stopped"], true, "{cancelled}");
    host.settle();
    asked(
        &mut host,
        &mut agent,
        SetCommand::NAME,
        &json!({"name": SCOPES, "value": "[\"admin\"]"}).to_string(),
    )?;
    Ok(())
}

#[test]
fn a_cancelled_replay_refuses_a_late_approval() -> Outcome {
    let mut host = host();
    let mut resolutions = Resolutions::watch(&host)?;
    let night = value(&mut host, "calls.night")?;
    let mut caller = mcp();
    let (_, job, token) = paused_on_the_reading(&mut host, &mut caller)?;
    // Cancelled, before its last step: it waits for no one, and an approval is refused.
    let cancelled = on_job(&mut host, JOB_CANCEL, &job)?;
    assert_eq!(cancelled["result"]["stopped"], true, "{cancelled}");
    assert_eq!(cancelled["result"]["waits_for_person"], "", "{cancelled}");
    assert!(requests(&mut host)?.is_empty(), "no request listed");
    let late = decided(&mut host, "confirmation.approve", &token);
    assert_eq!(late.error_code(), Some(codes::NOT_FOUND), "{late:?}");
    assert_eq!(
        resolutions.of(&host, &token)?,
        [3],
        "withdrawn, never approved"
    );
    // Its last step plays nothing, and says nothing more.
    host.settle();
    assert!(requests(&mut host)?.is_empty(), "the request withdrawn");
    assert_eq!(resolutions.of(&host, &token)?, [3], "said once");
    assert_eq!(value(&mut host, "calls.night")?, night, "never played");
    let status = on_job(&mut host, "job.status", &job)?;
    assert_eq!(status["result"]["state"], "cancelled", "{status}");
    Ok(())
}

#[test]
fn an_approval_serves_its_own_replay_only() -> Outcome {
    let mut host = host();
    let night = value(&mut host, "calls.night")?;
    let file = title_file(&host)?;
    let mut caller = mcp();
    // The first replay reads the file twice, each reading waiting for a person; the second
    // reads it once, then sets `calls.night`.
    let twice = script(&[
        (SetCommand::NAME, json!({"name": COUNT, "value": "7"})),
        ("script.run", file.clone()),
        ("script.run", file.clone()),
    ]);
    let (_, first) = paused_run(&mut host, &mut caller, &twice)?;
    let (second_invocation, second) =
        paused_run(&mut host, &mut caller, &reading_in_the_middle(file))?;
    let (first_token, _) = request_of(&mut host, &first)?;
    let (second_token, _) = request_of(&mut host, &second)?;
    // The first approved: its reading plays, and it pauses on the next; the second still waits.
    let approved = decided(&mut host, "confirmation.approve", &first_token);
    assert_eq!(approved.error_code(), None, "{approved:?}");
    host.settle();
    assert_eq!(value(&mut host, "calls.title")?, "\"second\"");
    let (next_token, entry) = request_of(&mut host, &first)?;
    assert_eq!(entry["line"], 4, "{entry}");
    assert_ne!(next_token, first_token);
    assert_eq!(value(&mut host, "calls.night")?, night, "the second waits");
    assert!(requests(&mut host)?.contains(&second_token));
    // The first cancelled: the request of the second stays.
    let cancelled = on_job(&mut host, JOB_CANCEL, &first)?;
    assert_eq!(cancelled["result"]["stopped"], true, "{cancelled}");
    host.settle();
    assert_eq!(requests(&mut host)?, core::slice::from_ref(&second_token));
    // The second approved goes on to its end.
    let replayed = decided_replay(
        &mut host,
        second_invocation,
        "confirmation.approve",
        &second_token,
    )?;
    assert_eq!(replayed.status, "done", "{replayed:?}");
    assert_eq!(value(&mut host, "calls.night")?, "true");
    Ok(())
}

#[test]
fn a_confirmed_script_still_sets_an_ordinary_setting() -> Outcome {
    let mut host = host();
    let mut caller = mcp();
    let run = script(&[(SetCommand::NAME, json!({"name": COUNT, "value": "7"}))]);
    let asked = asked(&mut host, &mut caller, "script.run", &run)?;
    let approved = host.run(
        "confirmation.approve",
        &json!({"token": asked.token}).to_string(),
    );
    assert_eq!(approved.error_code(), None, "{approved:?}");
    host.service_waits(&mut caller);
    host.settle();
    let replayed = host.answer(asked.invocation);
    assert_eq!(replayed.status, Status::Done, "{replayed:?}");
    assert_eq!(value(&mut host, COUNT)?, "7");
    Ok(())
}

#[test]
fn a_script_holding_a_marked_write_is_refused_before_it_runs() -> Outcome {
    let mut host = host();
    let before = state(&mut host, COUNT)?;
    let run = script(&[
        (SetCommand::NAME, json!({"name": COUNT, "value": "9"})),
        (
            UserSetCommand::NAME,
            json!({"name": SCOPES, "value": "[\"admin\"]"}),
        ),
    ]);
    let mut caller = agent();
    let ticket = host.call_from(&mut caller, "script.run", &run);
    let refused = host.settled(ticket);
    refused_at_line_3(
        &mut host,
        &refused,
        codes::PERMISSION_DENIED,
        &["call it alone: a person confirms it"],
        &before,
    )?;
    // With `admin`, the same script plays.
    let started = host.run("script.run", &run);
    assert_eq!(started.error_code(), None, "{started:?}");
    host.settle();
    let played = host.answer(started.invocation);
    assert_eq!(played.status, Status::Done, "{played:?}");
    assert_eq!(value(&mut host, COUNT)?, "9");
    assert!(value(&mut host, SCOPES)?.contains("admin"));
    Ok(())
}

#[cfg(feature = "author-files")]
#[test]
fn a_marked_setting_takes_no_value_from_a_profile() -> Outcome {
    // A free profile of the project sets the folder marked `admin`.
    let mut host = Host::new(Start {
        marked: true,
        project: Some(
            "format = \"t3dd.settings.v1\"\n\n[profiles.night.night]\n\"gate.folder\" = \"elsewhere\"\n\"calls.count\" = 3\n",
        ),
        ..Start::default()
    });
    let before = state(&mut host, FOLDER)?;
    // The line is refused at the reading of the profiles, kept as refused.
    let check = host.run(ProfileCheckCommand::NAME, "{}");
    let check = check
        .result_as::<t3dd_settings::commands::forms::CheckResult>()
        .ok_or("the findings")?;
    assert!(
        check
            .findings
            .iter()
            .any(|finding| finding.code == t3dd_settings::codes::PROFILE_ADMIN_SETTING.to_string()),
        "{check:?}"
    );
    // Chosen, the profile gives its other values, never that of the marked setting.
    let chosen = host.run(SetCommand::NAME, r#"{"name":"calls.night","value":"true"}"#);
    assert_eq!(chosen.status, Status::Done, "{chosen:?}");
    assert_eq!(value(&mut host, COUNT)?, "3");
    assert_eq!(state(&mut host, FOLDER)?, before);
    // The person, with `admin`, writes the marked setting in a new free profile, then in the
    // free profile that exists: each is refused, in a dry run too, and no file changes.
    let folder = json!([{"name": FOLDER, "value": "\"elsewhere\""}]);
    let writes = [
        (
            ProfileCreateCommand::NAME,
            json!({"selector": "calls.turbo", "profile": "turbo", "values": folder}),
        ),
        (
            ProfileSetCommand::NAME,
            json!({"selector": "calls.night", "profile": "night", "values": folder}),
        ),
    ];
    let files = host.storage.snapshot();
    for (name, args) in &writes {
        let args = args.to_string();
        let dry = host.run_dry(name, &args);
        assert_eq!(
            dry.error_code(),
            Some(t3dd_settings::codes::PROFILE_ADMIN_SETTING),
            "{name}, dry run: {dry:?}"
        );
        let refused = host.run(name, &args);
        assert_eq!(
            refused.error_code(),
            Some(t3dd_settings::codes::PROFILE_ADMIN_SETTING),
            "{name}: {refused:?}"
        );
        assert!(host.storage.snapshot() == files, "{name}: no file written");
    }
    Ok(())
}

#[test]
fn a_marked_setting_of_the_start_is_applied() -> Outcome {
    // The player's file read at the freeze, and a `--set` of the launch: applied as written.
    let mut builder = t3dd_settings::SettingsBuilder::new(
        &[],
        t3dd_base::HostKind::Game,
        t3dd_base::HostProfile::Development,
    );
    t3dd_settings::commands::declare_sets(&mut builder)?;
    builder.add_set(GATE_MODULE, GateSettings::DECL)?;
    let index = builder.decl_index().clone();
    let own = RegistrySettings::default();
    let text = json!({"format": "t3dd.settings.v1", "values": {SCOPES: ["admin"]}}).to_string();
    let (parsed, _) = t3dd_settings::file::parse_player_file(
        &text,
        t3dd_settings::FileOrigin {
            layer: t3dd_settings::FileLayer::User,
            path: Box::from("user:player/settings.json"),
            content: t3dd_collections::ContentHash::of(text.as_bytes()),
        },
        &index,
        &own,
        &t3dd_settings::file::FileLimits::default(),
    );
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    builder.add_source_file(parsed);
    let line =
        t3dd_settings::file::read_command_line(&["--set", "gate.folder=elsewhere"], &index, &own);
    assert!(line.errors.is_empty(), "{:?}", line.errors);
    builder.add_command_line(&line.settings);
    let (registry, _) = builder.freeze()?;
    let value = |name: &str| t3dd_settings::test_support::common_value(&registry, name);
    assert_eq!(
        value(SCOPES),
        Some(SettingValue::List(Box::new([SettingValue::Text(
            Box::from("admin")
        )])))
    );
    assert_eq!(
        value(FOLDER),
        Some(SettingValue::Text(Box::from("elsewhere")))
    );
    Ok(())
}

#[test]
fn describe_and_schema_say_the_admin_mark() -> Outcome {
    let mut host = host();
    for (name, marked) in [(SCOPES, true), (COUNT, false)] {
        let envelope = host.run(DescribeCommand::NAME, &json!({"name": name}).to_string());
        let description = envelope.result_as::<Description>().ok_or("a description")?;
        assert_eq!(description.admin, marked, "{name}");
        let schema: Value = serde_json::from_str(&description.schema)?;
        assert_eq!(
            schema["x-t3dd-admin"].as_bool().unwrap_or(false),
            marked,
            "{name}: {schema}"
        );
    }
    // The page of the manual says it, drawn from the mark.
    let catalog = SettingsCatalog::freeze(host.lent.0.registry());
    let manual = settings_manual(&catalog);
    let line = manual
        .lines()
        .find(|line| line.starts_with(&format!("- `{SCOPES}`")))
        .ok_or("the line of the setting")?;
    assert!(
        line.contains("Writing it needs the scope admin; without it, a person confirms each change at the moment it is asked."),
        "{line}"
    );
    Ok(())
}

#[test]
fn the_check_refuses_without_a_catalogue() -> Outcome {
    // A registry of commands with the commands `setting.*`, and no catalogue published.
    let commands: Registry = t3dd_command::test_support::test_registry(
        &[&t3dd_command::CORE_SET, &SETTING_COMMANDS],
        Vec::new(),
    )?;
    let mut caller = agent();
    for (name, args) in [
        (SetCommand::NAME, json!({"name": COUNT, "value": "9"})),
        (ClearCommand::NAME, json!({"all": true})),
    ] {
        let ticket = commands.call(&mut caller, CallRequest::json(name, &args.to_string()));
        let CallTicket::Ready(refused) = ticket else {
            return Err(format!("{name}: passed the gate").into());
        };
        assert_eq!(
            refused.error_code(),
            Some(codes::UNAVAILABLE),
            "{refused:?}"
        );
    }
    Ok(())
}

#[test]
fn a_former_name_of_a_marked_setting_is_marked() -> Outcome {
    let mut host = host();
    let mut caller = agent();
    for name in ["gate.grants", "gate.scopes@0"] {
        let args = json!({"name": name, "value": "[\"admin\"]"}).to_string();
        let asked = asked(&mut host, &mut caller, SetCommand::NAME, &args)?;
        assert!(asked.plan.contains(name), "{}", asked.plan);
    }
    Ok(())
}

// ----- the files -----------------------------------------------------------------------------

/// The text of a file of the player that gives [`SCOPES`] and [`COUNT`].
fn players_text(scopes: &str, count: u32) -> String {
    json!({"format": "t3dd.settings.v1", "values": {SCOPES: [scopes], COUNT: count}}).to_string()
}

/// The answer of `name` with `args` called by `source`, settled.
fn settled(host: &mut Host, source: &mut CallSource, name: &str, args: &str) -> Envelope {
    let ticket = host.call_from(source, name, args);
    host.settled(ticket)
}

/// A host whose player's file, written by another program, gives [`SCOPES`] `admin`, read again by
/// an agent without `admin`; the agent.
fn held_by_the_file() -> Outcome<(Host, CallSource)> {
    let mut host = host();
    host.put(&player_file()?, &players_text("admin", 7));
    let mut caller = agent();
    let read = settled(&mut host, &mut caller, FileReloadCommand::NAME, "{}");
    assert_eq!(read.error_code(), None, "{read:?}");
    assert_eq!(value(&mut host, COUNT)?, "7", "the other entry applies");
    let said = json_of(&host, &read)?.to_string();
    assert!(
        said.contains(SCOPES) && said.contains(codes::PERMISSION_DENIED.as_str()),
        "{said}"
    );
    Ok((host, caller))
}

/// A person is asked before a write of the class of a marked setting; a file read by a caller
/// without `admin` gives none either, whoever wrote it. Fault posed: the entries of the file posed
/// unsorted.
#[test]
fn a_marked_entry_read_from_a_file_keeps_its_value_without_admin() -> Outcome {
    let before = state(&mut host(), SCOPES)?;
    let (mut host, mut caller) = held_by_the_file()?;
    assert_eq!(state(&mut host, SCOPES)?, before);
    // Read into the session, by its path.
    let path = StoragePath::new(StorageRoot::Project, "exports/in.json").ok_or("a path")?;
    host.put(&path, &players_text("admin", 9));
    let import = json!({"path": path.to_text()}).to_string();
    let read = settled(&mut host, &mut caller, ImportCommand::NAME, &import);
    assert_eq!(read.error_code(), None, "{read:?}");
    assert_eq!(value(&mut host, COUNT)?, "9");
    assert_eq!(state(&mut host, SCOPES)?, before);
    let said = json_of(&host, &read)?["result"]["refused"].to_string();
    assert!(said.contains(SCOPES), "{said}");
    // A person, who holds `admin`, poses both.
    let read = host.run(ImportCommand::NAME, &import);
    assert_eq!(read.error_code(), None, "{read:?}");
    assert!(value(&mut host, SCOPES)?.contains("admin"));
    Ok(())
}

/// The entry refused stays in the file as its author wrote it. Fault posed: the file written from
/// memory alone.
#[test]
fn a_refused_marked_entry_survives_the_next_save() -> Outcome {
    let before = state(&mut host(), SCOPES)?;
    let (mut host, mut caller) = held_by_the_file()?;
    let set = json!({"name": COUNT, "value": "9"}).to_string();
    for (name, args) in [
        (UserSetCommand::NAME, set.as_str()),
        (UserSaveCommand::NAME, "{}"),
    ] {
        let done = settled(&mut host, &mut caller, name, args);
        assert_eq!(done.status, Status::Done, "{done:?}");
    }
    let text: Value =
        serde_json::from_str(&host.file(&player_file()?).ok_or("the player's file")?)?;
    assert_eq!(text["values"][SCOPES], json!(["admin"]), "{text}");
    assert_eq!(text["values"][COUNT], json!(9), "{text}");
    assert_eq!(state(&mut host, SCOPES)?, before);
    Ok(())
}

/// A caller with `admin` reads the file again, or a person confirms a write of the setting: the
/// registry is right, and the file follows it. Fault posed: the entry kept waiting after the write.
#[test]
fn an_admin_reload_or_a_confirmed_write_ends_the_hold_of_the_file() -> Outcome {
    let (mut host, _) = held_by_the_file()?;
    let read = host.run(FileReloadCommand::NAME, "{}");
    assert_eq!(read.error_code(), None, "{read:?}");
    assert!(value(&mut host, SCOPES)?.contains("admin"));

    let (mut host, mut caller) = held_by_the_file()?;
    let set = json!({"name": SCOPES, "value": "[\"edit\"]"}).to_string();
    let call = approved(&mut host, &mut caller, UserSetCommand::NAME, &set)?;
    assert_eq!(host.answer(call).status, Status::Done);
    let saved = settled(&mut host, &mut caller, UserSaveCommand::NAME, "{}");
    assert_eq!(saved.status, Status::Done, "{saved:?}");
    let text = host.file(&player_file()?).ok_or("the player's file")?;
    assert!(text.contains("edit") && !text.contains("admin"), "{text}");
    Ok(())
}

/// A file of the player that holds an entry and can be read no more stays where it is, but for a
/// caller with `admin`. Fault posed: the file set aside by any caller.
#[test]
fn an_unreadable_players_file_keeps_its_held_entries() -> Outcome {
    let (mut host, mut caller) = held_by_the_file()?;
    let damaged = players_text("admin", 7).replace(',', " ");
    host.put(&player_file()?, &damaged);
    let set = json!({"name": COUNT, "value": "9"}).to_string();
    let done = settled(&mut host, &mut caller, UserSetCommand::NAME, &set);
    assert_eq!(done.status, Status::Done, "{done:?}");
    let refused = settled(&mut host, &mut caller, UserSaveCommand::NAME, "{}");
    assert_eq!(refused.error_code(), Some(codes::CONFLICT), "{refused:?}");
    assert_eq!(host.file(&player_file()?), Some(damaged.clone()));
    // A person sets it aside, every byte kept beside the new file.
    let saved = host.run(UserSaveCommand::NAME, "{}");
    assert_eq!(saved.status, Status::Done, "{saved:?}");
    assert_ne!(host.file(&player_file()?), Some(damaged.clone()));
    assert!(
        host.storage
            .snapshot()
            .iter()
            .any(|(_, bytes)| *bytes == damaged.as_bytes()),
        "the bytes set aside"
    );
    Ok(())
}

/// What another program wrote in the file of the player stays until it is read. Fault posed: the
/// hash of the file not looked at.
#[test]
fn the_players_file_changed_on_disk_is_not_written_over() -> Outcome {
    let mut host = host();
    let set = |count: u32| json!({"name": COUNT, "value": count.to_string()}).to_string();
    host.run(UserSetCommand::NAME, &set(3));
    let saved = host.run(UserSaveCommand::NAME, "{}");
    assert_eq!(saved.status, Status::Done, "{saved:?}");
    let other = json!({"format": "t3dd.settings.v1", "values": {COUNT: 8}}).to_string();
    host.put(&player_file()?, &other);
    host.run(UserSetCommand::NAME, &set(4));
    let refused = host.run(UserSaveCommand::NAME, "{}");
    assert_eq!(refused.error_code(), Some(codes::CONFLICT), "{refused:?}");
    assert_eq!(host.file(&player_file()?), Some(other));
    // Read again, then written again.
    let read = host.run(FileReloadCommand::NAME, "{}");
    assert_eq!(read.error_code(), None, "{read:?}");
    assert_eq!(value(&mut host, COUNT)?, "8");
    host.run(UserSetCommand::NAME, &set(5));
    let saved = host.run(UserSaveCommand::NAME, "{}");
    assert_eq!(saved.status, Status::Done, "{saved:?}");
    let text = host.file(&player_file()?).ok_or("the player's file")?;
    assert!(text.contains("\"calls.count\": 5"), "{text}");
    Ok(())
}

/// The write the service makes alone is tried once, then waits for a reading. Fault posed: the
/// write tried again at each delay.
#[test]
fn the_service_waits_for_a_reload_after_a_conflict() -> Outcome {
    let mut host = host();
    let delay =
        t3dd_base::NanoDuration(u64::from(save_delay_ms(&mut host)?) * t3dd_base::NS_PER_MS + 1);
    let set = |count: u32| json!({"name": COUNT, "value": count.to_string()}).to_string();
    let wait = |host: &mut Host| {
        for _ in 0..3 {
            host.now = host.now.saturating_add(delay);
            host.settle();
        }
        host.spawned(UserSaveCommand::NAME)
    };
    host.run(UserSetCommand::NAME, &set(3));
    assert_eq!(wait(&mut host), 1);
    let other = json!({"format": "t3dd.settings.v1", "values": {COUNT: 8}}).to_string();
    host.put(&player_file()?, &other);
    host.run(UserSetCommand::NAME, &set(4));
    assert_eq!(wait(&mut host), 2, "tried once");
    host.run(UserSetCommand::NAME, &set(6));
    assert_eq!(wait(&mut host), 2, "another change does not try again");
    assert_eq!(host.file(&player_file()?), Some(other));
    let read = host.run(FileReloadCommand::NAME, "{}");
    assert_eq!(read.error_code(), None, "{read:?}");
    host.run(UserSetCommand::NAME, &set(5));
    assert_eq!(wait(&mut host), 3);
    let text = host.file(&player_file()?).ok_or("the player's file")?;
    assert!(text.contains("\"calls.count\": 5"), "{text}");
    Ok(())
}

/// The calls that write at the path `path` of their arguments.
fn writes_at(path: &str) -> Vec<(&'static str, String)> {
    let versions = "project:versions/a.toml";
    vec![
        (ExportCommand::NAME, json!({ "path": path }).to_string()),
        (
            FileMigrateCommand::NAME,
            json!({ "path": path }).to_string(),
        ),
        (
            FileMergeCommand::NAME,
            json!({"base": versions, "ours": versions, "theirs": versions, "out": path})
                .to_string(),
        ),
        (
            SchemaGenerateCommand::NAME,
            json!({ "path": path }).to_string(),
        ),
        (
            t3dd_command::BACKUP_RESTORE,
            json!({ "path": path }).to_string(),
        ),
        ("session.export_script", json!({ "path": path }).to_string()),
    ]
}

/// A path of a file of settings waits for a person, whatever the class of its caller; another path
/// keeps the rules of the class. Fault posed: the path not looked at.
#[test]
fn writing_a_kept_file_by_path_waits_for_a_person() -> Outcome {
    let mut host = host();
    for path in [
        "user:player/settings.json",
        "project:settings/project.toml",
        "project:settings/platforms/small.toml",
    ] {
        for (name, args) in writes_at(path) {
            let asked = asked(&mut host, &mut agent(), name, &args)?;
            host.run(
                "confirmation.reject",
                &json!({"token": asked.token}).to_string(),
            );
        }
    }
    // Another file: the agent holds the class, and is asked nothing; at the defaults of MCP, the
    // class waits as for any write.
    for (name, args) in writes_at("project:exports/mine.json") {
        let answer = settled(&mut host, &mut agent(), name, &args);
        assert_ne!(
            answer.error_code(),
            Some(codes::NEEDS_CONFIRMATION),
            "{name} {args}"
        );
    }
    let export = json!({"path": "project:exports/mine.json"}).to_string();
    asked(&mut host, &mut mcp(), ExportCommand::NAME, &export)?;
    // By a script, the line is refused before the first one plays.
    let before = state(&mut host, COUNT)?;
    let run = script(&[
        (SetCommand::NAME, json!({"name": COUNT, "value": "9"})),
        (
            ExportCommand::NAME,
            json!({"path": "user:player/settings.json"}),
        ),
    ]);
    let refused = settled(&mut host, &mut agent(), "script.run", &run);
    refused_at_line_3(
        &mut host,
        &refused,
        codes::PERMISSION_DENIED,
        &["call it alone: a person confirms it"],
        &before,
    )?;
    // A person holds `admin`: asked nothing.
    let export = json!({"path": "user:copies/mine.json"}).to_string();
    let written = host.run(ExportCommand::NAME, &export);
    assert_eq!(written.status, Status::Done, "{written:?}");
    Ok(())
}

/// No other spelling goes round: the case, the dots at the end, the absent root, the way up.
#[test]
fn a_kept_file_reached_by_another_root_or_name_waits_for_a_person() -> Outcome {
    let mut host = host();
    for path in [
        "settings/project.toml",
        "project:Settings/PROJECT.TOML",
        "project:settings/project.toml.",
        "project:settings/PROJEC~1.TOM",
        "user:anything.json",
    ] {
        let args = json!({ "path": path }).to_string();
        for name in [FileMigrateCommand::NAME, t3dd_command::BACKUP_RESTORE] {
            let asked = asked(&mut host, &mut agent(), name, &args)?;
            host.run(
                "confirmation.reject",
                &json!({"token": asked.token}).to_string(),
            );
        }
    }
    let way_up = json!({"path": "project:exports/../settings/project.toml"}).to_string();
    let refused = settled(&mut host, &mut agent(), FileMigrateCommand::NAME, &way_up);
    assert!(refused.error_code().is_some(), "{refused:?}");
    Ok(())
}

/// A copy or a checkpoint is what a person comes back by.
#[test]
fn backup_and_checkpoint_paths_wait_for_a_person() -> Outcome {
    let mut host = host();
    for path in ["backup:mine.json", "checkpoint:mine.json"] {
        for (name, args) in writes_at(path) {
            let asked = asked(&mut host, &mut agent(), name, &args)?;
            host.run(
                "confirmation.reject",
                &json!({"token": asked.token}).to_string(),
            );
        }
    }
    Ok(())
}

/// The record of an interrupted write names files of its own, a file of settings among them.
#[test]
fn pending_resume_waits_for_a_person_without_admin() -> Outcome {
    let mut host = host();
    asked(&mut host, &mut agent(), "persist.pending.resume", "{}")?;
    let resumed = host.run("persist.pending.resume", "{}");
    assert_eq!(resumed.error_code(), None, "{resumed:?}");
    Ok(())
}

/// The file of a platform that gives a setting marked `admin` is not removed without `admin`: what
/// was under it would show. Fault posed: the removal passed.
#[cfg(feature = "author-files")]
#[test]
fn a_platform_file_with_a_marked_value_is_removed_by_admin_only() -> Outcome {
    let mut host = Host::new(Start {
        marked: true,
        user_place: true,
        project: Some("format = \"t3dd.settings.v1\"\n"),
        ..Start::default()
    });
    let wide = json!({"platform": "wide"}).to_string();
    for (name, args) in [
        (
            PlatformCreateCommand::NAME,
            json!({"platform": "wide", "conditions": [{"fact": "os", "equals": "linux"}]})
                .to_string(),
        ),
        (
            PlatformSetCommand::NAME,
            json!({"platform": "wide", "name": "gate.tool", "value": "\"mine\""}).to_string(),
        ),
    ] {
        let done = host.run(name, &args);
        assert_eq!(done.status, Status::Done, "{done:?}");
    }
    let file =
        StoragePath::new(StorageRoot::Project, "settings/platforms/wide.toml").ok_or("a path")?;
    let refused = settled(&mut host, &mut agent(), PlatformRemoveCommand::NAME, &wide);
    assert_eq!(
        refused.error_code(),
        Some(codes::PERMISSION_DENIED),
        "{refused:?}"
    );
    assert!(host.file(&file).is_some());
    let removed = host.run(PlatformRemoveCommand::NAME, &wide);
    assert_eq!(removed.status, Status::Done, "{removed:?}");
    assert!(host.file(&file).is_none());
    Ok(())
}

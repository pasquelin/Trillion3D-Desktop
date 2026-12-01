//! The writes marked `admin` (`docs/design/reglages.md` §3.8, §9; `docs/design/commandes.md`
//! §3.9.2): a command that writes a setting marked `admin` by its name, a former name, a prefix
//! or `all`, or a fact its derived default reads, passes only with the scope `admin` of its
//! caller; without it, the call waits for a person, even when its class is granted, and no
//! setting lifts that wait. Three callers: an agent granted every class, none under
//! confirmation, without `admin`; a caller at the defaults of MCP (`observe` granted, the other
//! classes under confirmation); a person, with `admin` and `approve` (the source of the host).

use serde_json::{Value, json};
use t3dd_base::ModuleName;
use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallSource, CallTicket, CommandSettingsChanged,
    CommandSettingsValues, Effect, Envelope, EventSorter, Grants, InvocationId, Plan, Registry,
    RegistryBuilder, Status, TopicId, codes,
};
use t3dd_reflect::Reflect;
use t3dd_settings::commands::forms::{Description, GetResult};
use t3dd_settings::commands::{
    FileSettings, SETTING_CHANGED, SETTING_COMMANDS, SettingChangedEvent, SettingsCatalog,
    settings_manual,
};
use t3dd_settings::{FactView, Lookup, RegistrySettings, SettingList, SettingValue, Settings};

use crate::host::{Host, Outcome, Start, host_facts};

/// The module of the settings marked `admin` of these tests.
pub const GATE_MODULE: ModuleName = ModuleName("gate");

/// Settings marked `admin`, as a module declares them: a list of scopes the player's file and
/// the session give, under a former name too; and a folder of the project the engine trusts,
/// its default a rule on the folder of configuration of the machine.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gate.settings", version = 1, default)]
#[settings(domain = "gate", group = none)]
pub struct GateSettings {
    /// The scopes a connection of the tests is granted.
    #[reflect(length(0..=8))]
    #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
              sources = "user, session", writer = author, renamed_from = ["gate.grants"],
              admin)]
    pub scopes: SettingList<String>,

    /// A folder the engine of the tests reads back and believes.
    #[reflect(length(0..=256))]
    #[setting(default = derived(trusted_folder, reads = ["os.user_config_dir"]),
              origin = "fact: os.user_config_dir", sources = "project, session",
              writer = author, admin)]
    pub folder: String,
}

/// The folder of the tests under the folder of configuration; none without one.
fn trusted_folder(view: &FactView<'_>) -> SettingValue {
    SettingValue::Text(Box::from(
        view.text("os.user_config_dir").map_or("", |_| "gate"),
    ))
}

/// A setting marked `admin` that the player's file holds.
const SCOPES: &str = "gate.scopes";
/// A setting marked `admin` of the project, its default derived from a fact.
const FOLDER: &str = "gate.folder";
/// The fact the default of [`FOLDER`] reads.
const FOLDER_FACT: &str = "os.user_config_dir";
/// An ordinary setting.
const COUNT: &str = "calls.count";

type Failure = Box<dyn std::error::Error>;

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
fn json_of(host: &Host, envelope: &Envelope) -> Result<Value, Failure> {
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
fn asked(
    host: &mut Host,
    source: &mut CallSource,
    name: &str,
    args: &str,
) -> Result<Asked, Failure> {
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

/// The value and the position of `name`, as `setting.get` reads them back.
fn state(host: &mut Host, name: &str) -> Result<(String, String), Failure> {
    let envelope = host.run("setting.get", &json!({"names": [name]}).to_string());
    let states = envelope.result_as::<GetResult>().ok_or("a state")?;
    let state = states.states.first().ok_or("one state")?;
    Ok((state.value.clone(), state.position.clone()))
}

/// What reads the events `setting.changed`, subscribed before the calls of a test.
struct Changes {
    topic: TopicId,
    sorter: EventSorter,
}

impl Changes {
    /// Subscribed now.
    fn watch(host: &Host) -> Result<Self, Failure> {
        let topic = host
            .commands
            .topic(SETTING_CHANGED.name)
            .ok_or("setting.changed")?;
        let listener = CallSource::interface(70);
        host.commands
            .subscribe(listener.id(), &[topic])
            .ok_or("a subscription")?;
        let sorter = host.commands.event_sorter().ok_or("the sorter")?;
        Ok(Self { topic, sorter })
    }

    /// How many times `name` changed since the subscription.
    fn of(&mut self, host: &mut Host, name: &str) -> Result<usize, Failure> {
        let Lookup::Found { key, .. } = host.lent.service().registry().decl_index().lookup(name)
        else {
            return Err(format!("{name} is a setting").into());
        };
        host.commands.sort_events(&mut self.sorter);
        let read = host.commands.read_events(&[self.topic], 0, 1024);
        Ok(read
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
        ("setting.set", scopes.clone(), SCOPES),
        (
            "setting.clear",
            json!({"names": [SCOPES]}).to_string(),
            SCOPES,
        ),
        (
            "setting.clear",
            json!({"prefix": "gate."}).to_string(),
            SCOPES,
        ),
        ("setting.clear", json!({"all": true}).to_string(), SCOPES),
        ("setting.user.set", scopes.clone(), SCOPES),
        (
            "setting.user.clear",
            json!({"names": [SCOPES]}).to_string(),
            SCOPES,
        ),
        (
            "setting.save",
            json!({"names": [SCOPES], "to": "user"}).to_string(),
            SCOPES,
        ),
        (
            "setting.import",
            json!({"values": [{"name": SCOPES, "value": "[\"admin\"]"}]}).to_string(),
            SCOPES,
        ),
        (
            "setting.project.set",
            json!({"name": FOLDER, "value": "\"elsewhere\""}).to_string(),
            FOLDER,
        ),
        (
            "setting.fact.simulate",
            json!({"facts": [{"name": FOLDER_FACT, "value": "/elsewhere"}]}).to_string(),
            FOLDER,
        ),
        (
            "setting.fact.clear",
            json!({"names": [FOLDER_FACT]}).to_string(),
            FOLDER,
        ),
    ]
}

#[test]
fn a_marked_write_waits_for_a_person_even_when_its_class_is_granted() -> Outcome {
    let mut host = host();
    let mut changes = Changes::watch(&host)?;
    let before = [state(&mut host, SCOPES)?, state(&mut host, FOLDER)?];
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
    let after = [state(&mut host, SCOPES)?, state(&mut host, FOLDER)?];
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
    let first = asked(&mut host, &mut caller, "setting.set", &set("[\"admin\"]"))?;
    let second = asked(&mut host, &mut caller, "setting.set", &set("[\"edit\"]"))?;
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
    let _ = host.commands.service_waits(&mut caller);
    host.settle();
    let written = host.answer(first.invocation);
    assert_eq!(written.status, Status::Done, "{written:?}");
    assert!(state(&mut host, SCOPES)?.0.contains("admin"));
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
    for name in ["setting.set", "setting.user.set"] {
        asked(&mut host, &mut caller, name, &scopes)?;
    }
    Ok(())
}

/// Gives the registry of commands of `host` the settings of the commands of the tests with
/// `change` made: the way a host applies them live.
fn command_settings(host: &Host, change: impl FnOnce(&mut CommandSettingsValues)) {
    let before = CommandSettingsValues::with_rules(None, 1 << 30);
    let mut after = before.clone();
    change(&mut after);
    let _ = host
        .commands
        .apply_settings(&after, &CommandSettingsChanged::between(&before, &after));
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
    command_settings(&host, |settings| settings.confirmation_ttl_ms = least);
    let waiting = asked(&mut host, &mut caller, "setting.set", &set("[\"admin\"]"))?.invocation;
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
        asked(&mut host, &mut caller, "setting.set", &set("[\"admin\"]"))?.invocation,
        asked(&mut host, &mut caller, "setting.set", &set("[\"edit\"]"))?.invocation,
    ];
    command_settings(&host, |settings| {
        settings.confirmation_max_pending =
            t3dd_command::settings::bounds::CONFIRMATION_MAX_PENDING_LEAST;
    });
    host.lot();
    assert_eq!(expired(&host, &waiting), 1, "{:?}", host.answers);
    host.settle();
    assert_eq!(state(&mut host, SCOPES)?, before, "nothing applied");
    assert_eq!(changes.of(&mut host, SCOPES)?, 0);
    Ok(())
}

/// The plan of a dry run of `name` from `source`, settled.
fn planned(
    host: &mut Host,
    source: &mut CallSource,
    name: &str,
    args: &str,
) -> Result<Plan, Failure> {
    let ticket = host
        .commands
        .call(source, CallRequest::json(name, args).dry_run());
    let envelope = match ticket {
        CallTicket::Ready(envelope) => *envelope,
        CallTicket::Queued(invocation) => {
            host.settle();
            host.answer(invocation)
        }
    };
    envelope
        .result_as::<Plan>()
        .cloned()
        .ok_or_else(|| format!("{name} {args}: a plan: {envelope:?}").into())
}

/// A call whose dry run names the values before and after: the command, its arguments, the
/// setting marked `admin` it is about, and whether the call changes its value.
type DryRun = (&'static str, String, &'static str, bool);

/// The dry run of each of `calls` by the agent, then the same call made for good with `admin`:
/// the plan names the value of its setting before and after, as `setting.get` reads them, and
/// every other setting marked `admin` it names is right too.
fn dry_runs_say_the_values(host: &mut Host, calls: Vec<DryRun>) -> Outcome {
    let mut caller = agent();
    // Every setting marked `admin` these calls may cover: those of the tests, and those of the
    // settings whose default reads the same fact.
    let marked = [SCOPES, FOLDER, "setting.dev_user_dir", "setting.user_file"];
    for (name, args, setting, changes) in calls {
        let plan = planned(host, &mut caller, name, &args)?;
        let mut before = Vec::new();
        for covered in marked {
            before.push(state(host, covered)?.0);
        }
        let done = host.run(name, &args);
        assert_eq!(done.error_code(), None, "{name} {args}: {done:?}");
        for (covered, before) in marked.into_iter().zip(before) {
            let after = state(host, covered)?.0;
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
            // The setting of the call is named, and every other the plan names is right.
            let named = plan
                .changes
                .iter()
                .any(|change| change.starts_with(&format!("{covered}: ")));
            if covered == setting || named {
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
        ("setting.set", set(SCOPES, "[\"admin\"]"), SCOPES, true),
        ("setting.user.set", set(SCOPES, "[\"edit\"]"), SCOPES, false),
        (
            "setting.clear",
            json!({"prefix": "gate."}).to_string(),
            SCOPES,
            true,
        ),
        ("setting.set", set(SCOPES, "[\"admin\"]"), SCOPES, true),
        (
            "setting.save",
            json!({"names": [SCOPES], "to": "user"}).to_string(),
            SCOPES,
            false,
        ),
    ];
    if cfg!(feature = "author-files") {
        calls.push(("setting.set", set(FOLDER, "\"held\""), FOLDER, true));
        calls.push((
            "setting.project.set",
            set(FOLDER, "\"elsewhere\""),
            FOLDER,
            false,
        ));
    }
    dry_runs_say_the_values(&mut host(), calls)?;
    // A fact the default reads, on a host where no source holds a value of that setting:
    // simulated, then given back to the machine.
    let fact = || json!([{"name": FOLDER_FACT, "value": "/elsewhere"}]);
    dry_runs_say_the_values(
        &mut host(),
        vec![
            (
                "setting.fact.simulate",
                json!({"facts": fact()}).to_string(),
                FOLDER,
                true,
            ),
            (
                "setting.fact.clear",
                json!({"names": [FOLDER_FACT]}).to_string(),
                FOLDER,
                true,
            ),
        ],
    )
}

#[test]
fn an_ordinary_setting_keeps_the_rules_of_its_class() -> Outcome {
    let mut host = host();
    let count = json!({"name": COUNT, "value": "9"}).to_string();
    let calls = [
        ("setting.set", count.clone()),
        (
            "setting.save",
            json!({"names": [COUNT], "to": "user"}).to_string(),
        ),
        ("setting.user.set", count.clone()),
        ("setting.user.clear", json!({"names": [COUNT]}).to_string()),
        ("setting.clear", json!({"prefix": "calls."}).to_string()),
        (
            "setting.import",
            json!({"values": [{"name": COUNT, "value": "8"}]}).to_string(),
        ),
    ];
    // The agent holds every class: each runs, never asking a person.
    let mut caller = agent();
    for (name, args) in &calls {
        let ticket = host.call_from(&mut caller, name, args);
        let envelope = match ticket {
            CallTicket::Ready(envelope) => *envelope,
            CallTicket::Queued(invocation) => {
                host.settle();
                host.answer(invocation)
            }
        };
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
        "setting.set",
        &json!({"name": SCOPES, "value": "[\"admin\"]"}).to_string(),
    );
    assert_eq!(session.status, Status::Done, "{session:?}");
    assert!(state(&mut host, SCOPES)?.0.contains("admin"));
    let user = host.run(
        "setting.user.set",
        &json!({"name": SCOPES, "value": "[\"edit\"]"}).to_string(),
    );
    assert_eq!(user.status, Status::Done, "{user:?}");
    host.settle();
    assert!(changes.of(&mut host, SCOPES)? >= 1);
    Ok(())
}

/// A script `t3dd.script.v1` of the calls `calls`, each a command and its arguments.
fn script(calls: &[(&str, Value)]) -> String {
    let mut text = String::from("{\"format\":\"t3dd.script.v1\",\"seed\":\"00000000000000a1\"}\n");
    for (name, args) in calls {
        text.push_str(&json!({"call": name, "args": args}).to_string());
        text.push('\n');
    }
    json!({"script": text}).to_string()
}

#[test]
fn a_confirmed_script_still_sets_an_ordinary_setting() -> Outcome {
    let mut host = host();
    let mut caller = mcp();
    let run = script(&[("setting.set", json!({"name": COUNT, "value": "7"}))]);
    let asked = asked(&mut host, &mut caller, "script.run", &run)?;
    let approved = host.run(
        "confirmation.approve",
        &json!({"token": asked.token}).to_string(),
    );
    assert_eq!(approved.error_code(), None, "{approved:?}");
    let _ = host.commands.service_waits(&mut caller);
    host.settle();
    let replayed = host.answer(asked.invocation);
    assert_eq!(replayed.status, Status::Done, "{replayed:?}");
    assert_eq!(state(&mut host, COUNT)?.0, "7");
    Ok(())
}

#[test]
fn a_script_holding_a_marked_write_is_refused_before_it_runs() -> Outcome {
    let mut host = host();
    let before = state(&mut host, COUNT)?;
    let run = script(&[
        ("setting.set", json!({"name": COUNT, "value": "9"})),
        (
            "setting.user.set",
            json!({"name": SCOPES, "value": "[\"admin\"]"}),
        ),
    ]);
    let mut caller = agent();
    let refused = match host.call_from(&mut caller, "script.run", &run) {
        CallTicket::Ready(envelope) => *envelope,
        CallTicket::Queued(invocation) => {
            host.settle();
            host.answer(invocation)
        }
    };
    assert_eq!(
        refused.error_code(),
        Some(codes::PERMISSION_DENIED),
        "{refused:?}"
    );
    let text = json_of(&host, &refused)?.to_string();
    assert!(text.contains("line 3"), "{text}");
    assert!(
        text.contains("call it alone: a person confirms it"),
        "{text}"
    );
    host.settle();
    assert_eq!(
        state(&mut host, COUNT)?,
        before,
        "the first line never played"
    );
    // With `admin`, the same script plays.
    let started = host.run("script.run", &run);
    assert_eq!(started.error_code(), None, "{started:?}");
    host.settle();
    let played = host.answer(started.invocation);
    assert_eq!(played.status, Status::Done, "{played:?}");
    assert_eq!(state(&mut host, COUNT)?.0, "9");
    assert!(state(&mut host, SCOPES)?.0.contains("admin"));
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
    let check = host.run("setting.profile.check", "{}");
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
    let chosen = host.run("setting.set", r#"{"name":"calls.night","value":"true"}"#);
    assert_eq!(chosen.status, Status::Done, "{chosen:?}");
    assert_eq!(state(&mut host, COUNT)?.0, "3");
    assert_eq!(state(&mut host, FOLDER)?, before);
    // The person, with `admin`, writes the marked setting in a new free profile, then in the
    // free profile that exists: each is refused, in a dry run too, and no file changes.
    let folder = json!([{"name": FOLDER, "value": "\"elsewhere\""}]);
    let writes = [
        (
            "setting.profile.create",
            json!({"selector": "calls.turbo", "profile": "turbo", "values": folder}),
        ),
        (
            "setting.profile.set",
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
    let value = |name: &str| match registry.decl_index().lookup(name) {
        Lookup::Found { key, .. } => registry
            .effective(key, t3dd_settings::Address::Common)
            .cloned(),
        _ => None,
    };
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
        let envelope = host.run("setting.describe", &json!({"name": name}).to_string());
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
    let catalog = SettingsCatalog::freeze(host.lent.service().registry());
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
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    let mut builder = RegistryBuilder::new(&[], &settings, host_facts());
    builder.add_set(&t3dd_command::CORE_SET)?;
    builder.add_set(&SETTING_COMMANDS)?;
    let commands: Registry = builder.freeze()?;
    let mut caller = agent();
    for (name, args) in [
        ("setting.set", json!({"name": COUNT, "value": "9"})),
        ("setting.clear", json!({"all": true})),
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
        let asked = asked(&mut host, &mut caller, "setting.set", &args)?;
        assert!(asked.plan.contains(name), "{}", asked.plan);
    }
    Ok(())
}

#[test]
fn the_file_limits_and_the_schema_path_are_marked_admin() {
    for setting in [
        FileSettings::FILE_MAX_BYTES,
        FileSettings::FILE_MAX_DEPTH,
        FileSettings::SCHEMA_PATH,
        RegistrySettings::MAX_TEXT_BYTES,
        RegistrySettings::MAX_LIST_ITEMS,
    ] {
        let decl = setting.decl();
        assert!(
            decl.is_some_and(|decl| decl.admin),
            "{:?} is marked admin",
            decl.map(|decl| decl.name)
        );
    }
}

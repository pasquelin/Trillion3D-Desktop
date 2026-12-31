//! The settings that grant the scopes of a connection, written by a command
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2): `link.grants`, `link.terminal_grants` and
//! `link.confirm_classes` are marked `admin`; an agent of the link that writes them waits for a
//! person, whatever its classes; a write made with `admin` reaches the next greeting, the
//! connections open keeping theirs. The host of the module runs with its settings service, the
//! commands `setting.*` over the catalogue of its settings, and the node S2 that applies the
//! global calls on that service, as a service lot does.

use serde_json::{Value, json};
use t3dd_base::Nanos;
use t3dd_base::test_support::Outcome;
use t3dd_command::test_support::TestServiceLot;
use t3dd_command::{Effect, Grants};
use t3dd_settings::SettingList;
use t3dd_settings::commands::SettingsCatalog;

use super::module::{Hosted, world_reading_link};
use super::*;
use crate::{LinkClass, LinkScope};

/// The service lot of the host of the tests: the boundary of the main track hands node S2 the
/// global calls, which it applies on the settings service of the host; the host then closes the
/// pass and tells the module of its settings changed, as node S3 does.
struct ServiceLot(TestServiceLot);

impl ServiceLot {
    /// The service lot of `registry`: its main track and node S2 opened.
    fn open(registry: &Registry) -> Outcome<Self> {
        Ok(Self(TestServiceLot::open(registry)?))
    }

    /// One service lot of `hosted`: the calls the boundary of the main track and node S2
    /// applied, and the sets of settings the module was told of.
    fn run(&mut self, hosted: &mut Hosted) -> (u32, u32) {
        let registry = Arc::clone(&hosted.commands);
        let service = &mut hosted.settings.0;
        let now = self.0.tick().saturating_mul(self.0.step_ns());
        service.begin_lot(Nanos(now), &registry);
        service.apply_waiting();
        let (boundary, global) = self.0.run(&registry, &mut hosted.settings);
        (boundary + global, hosted.close_pass().settings_told)
    }

    /// Service lots of `hosted` until `calls` more are applied: the sets of settings the module
    /// was told of meanwhile; an error when they never are.
    fn until_applied(&mut self, hosted: &mut Hosted, calls: u32) -> Outcome<u32> {
        let (mut applied, mut told) = (0, 0);
        wait_while(
            || {
                let waiting = applied < calls;
                if waiting {
                    let (now_applied, now_told) = self.run(hosted);
                    applied += now_applied;
                    told += now_told;
                }
                waiting
            },
            "the service lots never applied the calls",
        )?;
        Ok(told)
    }
}

/// A host of the module `link`, switched on, whose registry holds the commands `setting.*` over
/// the catalogue of its settings, and its service lot.
fn scoped_host() -> Outcome<(Hosted, ServiceLot)> {
    let run = new_folder("m");
    let (world, settings) = world_reading_link(run.path())?;
    let (registry, _jobs) =
        probe::registry_of_settings(SettingsCatalog::freeze(settings.registry()))?;
    let lot = ServiceLot::open(&registry)?;
    let mut hosted = Hosted::over(&registry, run, world, settings)?;
    hosted.switch_on()?;
    Ok((hosted, lot))
}

/// A client of the endpoint of `hosted`, of a terminal when `terminal`.
fn attach(hosted: &Hosted, terminal: bool) -> Outcome<LinkClient> {
    hosted.attach(&ClientIdentity {
        terminal,
        ..ClientIdentity::default()
    })
}

/// What an envelope says, as JSON.
fn said(envelope: &[u8]) -> Outcome<Value> {
    Ok(serde_json::from_slice(envelope)?)
}

/// The code of the refusal of an envelope read, empty for a call done.
fn code(envelope: &Value) -> &str {
    envelope["error"]["code"].as_str().unwrap_or_default()
}

/// The arguments of a write of `value` to the setting `name`.
fn write_args(name: &str, value: &str) -> String {
    json!({ "name": name, "value": value }).to_string()
}

/// `call` sent by `client`, whose answer comes once the boundary of the main track or node S2
/// applied it, in the service lots of `hosted` run meanwhile: the answer, and the sets of
/// settings the module was told of.
fn applied_in_a_lot(
    client: &mut LinkClient,
    call: ClientCall<'_>,
    hosted: &mut Hosted,
    lot: &mut ServiceLot,
) -> Outcome<(Value, u32)> {
    let id = client.send(&ClientCall {
        wait_ms: WAITS_FOR_ITS_JOB_MS,
        ..call
    })?;
    let told = lot.until_applied(hosted, 1)?;
    let answer = client.receive()?;
    assert_eq!(answer.id, Some(id));
    Ok((said(&answer.outcome?)?, told))
}

/// The settings that grant the scopes of a connection or lift its confirmations are marked
/// `admin`, and they alone of `link.*`.
#[test]
fn the_scope_settings_of_the_link_are_marked_admin() {
    let marked: Vec<&str> = LinkSettings::DECL
        .settings
        .iter()
        .filter(|setting| setting.admin)
        .map(|setting| setting.name)
        .collect();
    assert_eq!(
        marked,
        [
            LinkSettings::GRANTS_NAME,
            LinkSettings::TERMINAL_GRANTS_NAME,
            LinkSettings::CONFIRM_CLASSES_NAME
        ]
    );
}

/// An agent of the link that raises its scopes — `admin`, `destroy` and `external` granted, or
/// no class left to confirm — in the session or in the player's file waits for a person, each
/// write with its token, and nothing changes: a new connection greets with the scopes of
/// before, `destroy` waiting for a person. A person at a terminal approves the write of
/// `link.grants`: written, it reaches the next greeting.
#[test]
fn an_agent_raising_its_scopes_waits_for_a_person() -> Outcome {
    let (mut hosted, mut lot) = scoped_host()?;
    let mut agent = attach(&hosted, false)?;
    let raised = r#"["observe","control","edit","persist","destroy","external","admin"]"#;
    let writes = [
        ("setting.set", LinkSettings::GRANTS_NAME, raised),
        ("setting.set", LinkSettings::CONFIRM_CLASSES_NAME, "[]"),
        ("setting.user.set", LinkSettings::GRANTS_NAME, raised),
        (
            "setting.user.set",
            LinkSettings::TERMINAL_GRANTS_NAME,
            raised,
        ),
    ];
    let mut tokens = Vec::new();
    for (command, setting, value) in writes {
        let args = write_args(setting, value);
        let answer = said(&agent.call(&ClientCall::new(command, &args))?)?;
        assert_eq!(
            code(&answer),
            "command.needs_confirmation",
            "{command} {setting}: {answer}"
        );
        let token = answer["error"]["details"]["token"]
            .as_str()
            .ok_or_else(|| format!("{command} {setting}: a token: {answer}"))?;
        tokens.push(token.to_owned());
    }
    // Nothing changed: node S2 applies nothing, and the module is told of nothing.
    assert_eq!(lot.run(&mut hosted), (0, 0));
    let mut next = attach(&hosted, false)?;
    // A call of the class `control`, granted: it runs, and finds no such job.
    let control = ClientCall::new("job.pause", r#"{"id":"0v1"}"#);
    let controlled = said(&next.call(&control)?)?;
    assert_eq!(code(&controlled), "command.not_found", "{controlled}");
    let destroy = ClientCall::new("probe.text.remove", r#"{"bytes":1}"#);
    let removed = said(&next.call(&destroy)?)?;
    assert_eq!(code(&removed), "command.needs_confirmation", "{removed}");
    // A person at a terminal approves the write of `link.grants`: the agent's call goes on to
    // node S2, which writes it; the module is told, and the next connection greets with the
    // value written: `destroy` granted, its call applied without a person, and `admin` held, a
    // marked write applied without a token.
    let mut person = attach(&hosted, true)?;
    let approve = json!({ "token": tokens[0] }).to_string();
    let approved = said(&person.call(&ClientCall::new("confirmation.approve", &approve))?)?;
    assert_eq!(approved["status"], "done", "{approved}");
    assert!(
        lot.until_applied(&mut hosted, 1)? > 0,
        "the module was not told"
    );
    let mut after = attach(&hosted, false)?;
    let (granted, _) = applied_in_a_lot(&mut after, destroy, &mut hosted, &mut lot)?;
    assert_eq!(granted["status"], "done", "{granted}");
    let args = write_args(LinkSettings::CONFIRM_CLASSES_NAME, "[]");
    let marked = ClientCall::new("setting.set", &args);
    let (written, _) = applied_in_a_lot(&mut after, marked, &mut hosted, &mut lot)?;
    assert_eq!(written["status"], "done", "{written}");
    drop((agent, next, person, after));
    hosted.end()
}

/// A person at a terminal, who holds `admin`, takes `edit` out of `link.grants` by `setting.set`:
/// written at node S2 and told to the module, the connection open keeps its scopes, and a new
/// one greets without `edit`.
#[test]
fn a_scope_change_written_with_admin_reaches_the_next_greeting() -> Outcome {
    let (mut hosted, mut lot) = scoped_host()?;
    let mut open = attach(&hosted, false)?;
    let mut person = attach(&hosted, true)?;
    let args = write_args(
        LinkSettings::GRANTS_NAME,
        r#"["observe","control","persist"]"#,
    );
    let write = ClientCall::new("setting.set", &args);
    let (written, told) = applied_in_a_lot(&mut person, write, &mut hosted, &mut lot)?;
    assert_eq!(written["status"], "done", "{written}");
    assert!(told > 0, "the module was not told");
    let mut next = attach(&hosted, false)?;
    // A call of the class `edit`: the open connection is granted it, the new one is refused.
    let edit = ClientCall::new("history.undo", r#"{"document":"0v1"}"#);
    let (kept, _) = applied_in_a_lot(&mut open, edit, &mut hosted, &mut lot)?;
    assert_ne!(code(&kept), "command.permission_denied", "{kept}");
    let narrowed = said(&next.call(&edit)?)?;
    assert_eq!(code(&narrowed), "command.permission_denied", "{narrowed}");
    // The scopes the list keeps reach the new connection: a call of the class `control` runs,
    // and finds no such job.
    let control = ClientCall::new("job.pause", r#"{"id":"0v1"}"#);
    let controlled = said(&next.call(&control)?)?;
    assert_eq!(code(&controlled), "command.not_found", "{controlled}");
    drop((open, person, next));
    hosted.end()
}

/// A client that asks to be held to its scopes is judged by them, never wider than those of the
/// host; its call that waits for a person is answered once she answers, when the host shows her
/// the requests, and at once otherwise. Faults seen: the scopes asked taken for those given; the
/// request answered before the person. Faults this test is made to see: the call accepted answered to
/// nobody; the request of a client that gave up kept before the person.
#[test]
fn a_call_waits_for_the_person_in_front_of_the_host() -> Outcome {
    let (mut hosted, mut lot) = scoped_host()?;
    let asked = Grants::NONE
        .grant(Effect::Observe)
        .under_confirmation(Effect::Destroy);
    let agent = ClientIdentity {
        scopes: Some(asked),
        session: Some(t3dd_command::ClientSession { key: "one".into() }),
        ..ClientIdentity::default()
    };
    let remove = ClientCall::new("probe.text.remove", r#"{"bytes":1}"#);
    // Nobody in front of the host: answered at once.
    let mut alone = hosted.attach(&agent)?;
    assert_eq!(alone.person_wait(), None);
    let answered = said(&alone.call(&remove)?)?;
    assert_eq!(code(&answered), "command.needs_confirmation");
    // One that asks for more than the host gives has what the host gives.
    let greedy = ClientIdentity {
        scopes: Some(Grants::NONE.grant(Effect::Destroy)),
        ..ClientIdentity::default()
    };
    let mut greedy = hosted.attach(&greedy)?;
    let answered = said(&greedy.call(&remove)?)?;
    assert_eq!(code(&answered), "command.needs_confirmation");
    let mut person = attach(&hosted, true)?;
    let answer_all = |person: &mut LinkClient, answer: &str| -> Outcome<u32> {
        let listed = said(&person.call(&ClientCall::new(t3dd_command::CONFIRMATION_LIST, "{}"))?)?;
        let waiting = listed["result"]["confirmations"]
            .as_array()
            .ok_or("a list")?;
        let mut given = 0;
        for request in waiting {
            let args = json!({ "token": request["token"] }).to_string();
            let call = ClientCall::new(answer, &args);
            assert_eq!(code(&said(&person.call(&call)?)?), "");
            given += 1;
        }
        Ok(given)
    };
    let refuse = t3dd_command::CONFIRMATION_REJECT;
    assert_eq!(answer_all(&mut person, refuse)?, 2);
    hosted.commands.show_confirmations(Box::new(|| {}));
    let mut held = hosted.attach(&agent)?;
    assert!(held.person_wait().is_some());
    // A class the client did not ask is refused, though the host grants it.
    let edit = said(&held.call(&ClientCall::new("setting.set", "{}"))?)?;
    assert_eq!(code(&edit), "command.permission_denied");
    let id = held.send(&ClientCall {
        client: Some("claude"),
        ..remove
    })?;
    wait_while(
        || !matches!(answer_all(&mut person, refuse), Ok(1)),
        "the request never reached the person",
    )?;
    let answer = held.receive()?;
    assert_eq!(answer.id, Some(id));
    assert_eq!(code(&said(&answer.outcome?)?), "command.cancelled");
    // Accepted, it is played, and its result answers the call that waited.
    let id = held.send(&remove)?;
    let approve = t3dd_command::CONFIRMATION_APPROVE;
    wait_while(
        || !matches!(answer_all(&mut person, approve), Ok(1)),
        "the request never reached the person",
    )?;
    lot.until_applied(&mut hosted, 1)?;
    let answer = held.receive()?;
    assert_eq!(answer.id, Some(id));
    assert_eq!(said(&answer.outcome?)?["status"], "done");
    // Cut while she reads it, as a client that gives its call up does, its request leaves her: she
    // accepts nothing for nobody.
    let mut asked = || -> Outcome<usize> {
        let listed = said(&person.call(&ClientCall::new(t3dd_command::CONFIRMATION_LIST, "{}"))?)?;
        let waiting = listed["result"]["confirmations"].as_array();
        Ok(waiting.ok_or("a list")?.len())
    };
    let cutter = held.cutter()?;
    let _id = held.send(&remove)?;
    wait_while(
        || !matches!(asked(), Ok(1)),
        "the request never reached the person",
    )?;
    cutter.cut();
    wait_while(
        || !matches!(asked(), Ok(0)),
        "the request of a client gone stays before the person",
    )?;
    Ok(())
}

/// The next host allows the agents what both its settings and the limit allow, by the strictest: a
/// scope taken back stays so, one added is not passed on, a class made to wait for a person still waits.
/// Its other settings stand, and its settings say it as a command writes it.
#[test]
fn the_agents_of_the_next_host_are_allowed_what_both_allow() {
    let own = LinkSettings::default();
    let same = own
        .clone()
        .agents_within(LinkSettings::default().grants_of(false));
    assert_eq!(same, own, "nothing taken back, nothing changed");
    let before = LinkSettings {
        grants: SettingList::of(&[LinkScope::Observe, LinkScope::Destroy, LinkScope::Admin]),
        confirm_classes: SettingList::of(&[LinkClass::Edit]),
        ..LinkSettings::default()
    };
    let next = own.clone().agents_within(before.grants_of(false));
    let grants = next.grants_of(false);
    assert_eq!(grants.admits(Effect::Observe), Some(false));
    assert_eq!(grants.admits(Effect::Control), None, "taken back");
    assert_eq!(grants.admits(Effect::Edit), Some(true), "once confirmed");
    assert_eq!(grants.admits(Effect::Destroy), Some(true), "not added");
    assert_eq!(grants.admits(Effect::External), None, "refused before");
    assert!(!grants.admin(), "not added");
    let (terminal, before) = (next.grants_of(true), own.grants_of(true));
    assert_eq!(terminal.words().0, before.words().0, "a terminal's");
    // The classes that wait for a person are those of every connection.
    assert_eq!(terminal.admits(Effect::External), None);
    let said = [
        ("link.grants", r#"["observe"]"#.to_owned()),
        ("link.confirm_classes", r#"["edit", "destroy"]"#.to_owned()),
    ];
    assert_eq!(next.agents_said(), said);
    // Granted to the agents, a class still waits for a person on a terminal.
    let own = LinkSettings {
        grants: SettingList::of(&[LinkScope::Edit, LinkScope::External]),
        ..LinkSettings::default()
    };
    let next = own.agents_within(Grants::NONE.grant(Effect::External));
    let said = [
        ("link.grants", r#"["external"]"#.to_owned()),
        ("link.confirm_classes", r#"["external"]"#.to_owned()),
    ];
    assert_eq!(next.agents_said(), said);
    assert_eq!(next.grants_of(true).admits(Effect::External), Some(true));
}

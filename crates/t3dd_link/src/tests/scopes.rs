//! The settings that grant the scopes of a connection, written by a command
//! (docs/design/commandes.md §3.9.2): `link.grants`, `link.terminal_grants` and
//! `link.confirm_classes` are marked `admin`; an agent of the link that writes them waits for a
//! person, whatever its classes; a write made with `admin` reaches the next greeting, the
//! connections open keeping theirs. The host of the module runs with its settings service, the
//! commands `setting.*` over the catalogue of its settings, and the node S2 that applies the
//! global calls on that service, as a service lot does.

use serde_json::{Value, json};
use t3dd_base::Nanos;
use t3dd_base::test_support::Outcome;
use t3dd_command::test_support::TestServiceLot;
use t3dd_settings::commands::SettingsCatalog;

use super::module::{Hosted, world_reading_link};
use super::*;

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
            crate::LinkSettings::GRANTS_NAME,
            crate::LinkSettings::TERMINAL_GRANTS_NAME,
            crate::LinkSettings::CONFIRM_CLASSES_NAME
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
        ("setting.set", crate::LinkSettings::GRANTS_NAME, raised),
        (
            "setting.set",
            crate::LinkSettings::CONFIRM_CLASSES_NAME,
            "[]",
        ),
        ("setting.user.set", crate::LinkSettings::GRANTS_NAME, raised),
        (
            "setting.user.set",
            crate::LinkSettings::TERMINAL_GRANTS_NAME,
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
    let args = write_args(crate::LinkSettings::CONFIRM_CLASSES_NAME, "[]");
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
    let args = write_args("link.grants", r#"["observe","control","persist"]"#);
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

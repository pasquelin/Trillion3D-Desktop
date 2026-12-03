//! The settings that grant the scopes of a connection, written by a command
//! (docs/design/commandes.md §3.9.2): `link.grants`, `link.terminal_grants` and
//! `link.confirm_classes` are marked `admin`; an agent of the link that writes them waits for a
//! person, whatever its classes; a write made with `admin` reaches the next greeting, the
//! connections open keeping theirs. The host of the module runs with its settings service, the
//! commands `setting.*` over the catalogue of its settings, and the node S2 that applies the
//! global calls on that service, as a service lot does.

use core::any::{Any, TypeId};

use serde_json::{Value, json};
use t3dd_base::{Nanos, TickIndex};
use t3dd_command::{
    BoundaryBudget, BoundaryInput, BoundaryReads, GlobalCommands, HistoryBounds, HistoryStore,
    MAIN_TRACK, PlayLimits, TrackCommands, WorldAccess, WorldRead,
};
use t3dd_settings::commands::SettingsCatalog;

use super::module::{Hosted, run_folder, world_reading_link};
use super::*;

/// What the boundary of the main track of the tests reads: its table of reads.
struct BoundaryWorld {
    reads: BoundaryReads,
}

impl WorldRead for BoundaryWorld {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        if id != TypeId::of::<BoundaryReads>() {
            return false;
        }
        f(&self.reads);
        true
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for BoundaryWorld {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        if id != TypeId::of::<BoundaryReads>() {
            return false;
        }
        f(&mut self.reads);
        true
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Fixed (structure): the nanoseconds of a second, from which the step of the main track is
/// counted.
const NANOS_PER_SECOND: u64 = 1_000_000_000;

/// Fixed (structure): the steps of the history the main track of the tests keeps, and their
/// bytes: far more than the tests record.
const HISTORY: HistoryBounds = HistoryBounds {
    max_steps: 100,
    max_bytes: 1 << 20,
};

/// The service lot of the host of the tests: the boundary of the main track hands node S2 the
/// global calls, which it applies on the settings service of the host; the host then closes the
/// pass and tells the module of its settings changed, as node S3 does.
struct ServiceLot {
    main: TrackCommands,
    boundary: BoundaryWorld,
    history: HistoryStore,
    global: GlobalCommands,
    limits: PlayLimits,
    step_ns: u64,
    tick: u64,
}

impl ServiceLot {
    /// The service lot of `registry`: its main track and node S2 opened.
    fn open(registry: &Registry) -> Result<Self, Box<dyn Error>> {
        let rate = host().steps_per_second;
        let limits = PlayLimits::with_rules(core::num::NonZeroU32::new(rate).ok_or("a rate")?);
        let main = registry.open_track(MAIN_TRACK, &limits)?;
        Ok(Self {
            boundary: BoundaryWorld {
                reads: BoundaryReads::new(&main),
            },
            main,
            history: HistoryStore::new(HISTORY),
            global: registry.open_global().ok_or("the state of node S2 opens")?,
            limits,
            step_ns: NANOS_PER_SECOND / u64::from(rate),
            tick: 0,
        })
    }

    /// One service lot of `hosted`: the calls the boundary of the main track and node S2
    /// applied, and the sets of settings the module was told of.
    fn run(&mut self, hosted: &mut Hosted) -> (u32, u32) {
        let registry = Arc::clone(&hosted.commands);
        let service = &mut hosted.settings.0;
        service.begin_lot(Nanos(self.tick.saturating_mul(self.step_ns)), &registry);
        service.apply_waiting();
        let boundary = t3dd_command::apply_surface_writes(
            &registry,
            BoundaryInput {
                world: &mut self.boundary,
                steps: &mut self.history,
                tick: TickIndex(self.tick),
                opens_step: true,
                track: MAIN_TRACK,
                budget: BoundaryBudget::with_defaults(self.step_ns),
                play_limits: self.limits,
                commands: &mut self.main,
                hook: None,
            },
        );
        let global = t3dd_command::apply_global_writes(
            &registry,
            self.global.input(
                &mut hosted.settings,
                &mut self.history,
                TickIndex(self.tick),
                None,
                None,
            ),
        );
        self.tick += 1;
        (
            boundary.applied + global.applied,
            hosted.close_pass().settings_told,
        )
    }

    /// Service lots of `hosted` until `calls` more are applied: the sets of settings the module
    /// was told of meanwhile; an error when they never are.
    fn until_applied(&mut self, hosted: &mut Hosted, calls: u32) -> Result<u32, Box<dyn Error>> {
        let give_up = Instant::now() + READ_GUARD;
        let (mut applied, mut told) = (0, 0);
        while applied < calls {
            if Instant::now() >= give_up {
                return Err("the service lots never applied the calls".into());
            }
            let (now_applied, now_told) = self.run(hosted);
            applied += now_applied;
            told += now_told;
            std::thread::yield_now();
        }
        Ok(told)
    }
}

/// A host of the module `link`, switched on, whose registry holds the commands `setting.*` over
/// the catalogue of its settings, and its service lot.
fn scoped_host() -> Result<(Hosted, ServiceLot), Box<dyn Error>> {
    let run = run_folder()?;
    let (world, settings) = world_reading_link(&run.0)?;
    let (registry, _jobs) =
        probe::registry_of_settings(SettingsCatalog::freeze(settings.registry()))?;
    let lot = ServiceLot::open(&registry)?;
    let mut hosted = Hosted::over(&registry, run, world, settings)?;
    hosted.switch_on()?;
    Ok((hosted, lot))
}

/// A client of the endpoint of `hosted`, of a terminal when `terminal`.
fn attach(hosted: &Hosted, terminal: bool) -> Result<LinkClient, Box<dyn Error>> {
    let announcement = hosted.announcement()?;
    let token = announcement.read_token()?;
    let identity = ClientIdentity {
        terminal,
        ..ClientIdentity::default()
    };
    Ok(attach_bounded(&announcement, &token, &identity)?)
}

/// What an envelope says, as JSON.
fn said(envelope: &[u8]) -> Result<Value, Box<dyn Error>> {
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
) -> Result<(Value, u32), Box<dyn Error>> {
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
            "link.grants",
            "link.terminal_grants",
            "link.confirm_classes"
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
        ("setting.set", "link.grants", raised),
        ("setting.set", "link.confirm_classes", "[]"),
        ("setting.user.set", "link.grants", raised),
        ("setting.user.set", "link.terminal_grants", raised),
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
    let control = ClientCall::new("event.unsubscribe", r#"{"subscription":1}"#);
    let controlled = said(&next.call(&control)?)?;
    assert_ne!(
        code(&controlled),
        "command.permission_denied",
        "{controlled}"
    );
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
    let args = write_args("link.confirm_classes", "[]");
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
    // The scopes the list keeps reach the new connection: a call of the class `control`.
    let control = ClientCall::new("event.unsubscribe", r#"{"subscription":1}"#);
    let controlled = said(&next.call(&control)?)?;
    assert_ne!(
        code(&controlled),
        "command.permission_denied",
        "{controlled}"
    );
    drop((open, person, next));
    hosted.end()
}

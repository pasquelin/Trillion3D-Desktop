//! A host without a track given the declarations of the modules its program links
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 63): their sets, their sets of keys, `module.*.initial_state`
//! and the channels of their journal inscribed as a host with a conductor inscribes them; nothing
//! of them prepared, served nor called. A program of its own: the channels of the journal are
//! frozen once per process, here with those of the module of the tests. The tests run one at a
//! time, each host on a project of its own (`common::Project`).

#[path = "common/calls.rs"]
mod calls;
#[expect(
    dead_code,
    reason = "the helpers of the tests of the facade, shared whole: this program uses a part of them"
)]
mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use t3dd_base::NO_MODULES;
use t3dd_base::{EngineError, HostKind, HostSet, ModuleName};
use t3dd_command::command_set;
use t3dd_engine::{BootStep, HostLaunch, RunningHost, start, start_declaring};
use t3dd_journal::JournalLevel;
use t3dd_module::{
    InitialChoice, InitialState, ModuleDeclarations, ModuleDefinition, PrepareContext,
    PreparedModule, PresentModule,
};
use t3dd_reflect::Reflect;
use t3dd_settings::{Address, DeclaredKey, KeyedSetting, Lookup, Settings};
use t3dd_tasks::ThreadKind;

use self::calls::{call, json};
use self::common::{Project, alone, started};
use lane_commands::StatusCommand;
use t3dd_module::commands::ModuleListCommand;
use t3dd_settings::commands::commands::ListCommand;

/// The settings of the module of the tests: one setting per key.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "lanes.settings", version = 1, default)]
#[settings(domain = "lanes", group = none)]
pub struct LaneSettings {
    /// The width of each lane.
    #[reflect(range(1..=64), unit = "count(lanes)")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author, keys = "lane_kinds")]
    pub width: KeyedSetting<u32>,
}

/// The commands of the module of the tests: one, which a host that only declares it never serves.
#[command_set(module = "lanes")]
mod lane_commands {
    use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};

    /// Answer nothing.
    #[command(name = "lanes.status", effect = observe, scope = global, example(args = "{}"))]
    pub fn status(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }
}

/// The codes of the module of the tests, which a host that only declares it enters in its table.
mod lane_codes {
    t3dd_base::error_codes! {
        list LIST;
        /// A lane wider than its road: a code of the module of the tests.
        pub TOO_WIDE = "lanes.too_wide";
    }
}

/// The keys of the module of the tests.
const LANE_KINDS: [&str; 2] = ["near", "far"];

/// Setting default (journal.level.lanes): the channel of the module of the tests.
const LANES_CHANNEL_LEVEL: JournalLevel = JournalLevel::Info;

/// Whether the module of the tests was ever prepared.
static PREPARED: AtomicBool = AtomicBool::new(false);

/// The module of the tests: its settings per key, their keys, a channel of the journal and a set
/// of commands; its preparation counted, and refused.
struct Lanes;

impl ModuleDefinition for Lanes {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.settings(LaneSettings::DECL);
        let keys = LANE_KINDS
            .iter()
            .map(|kind| DeclaredKey::plain(t3dd_base::test_support::name_key(kind)))
            .collect::<Vec<_>>();
        declared.setting_keys("lane_kinds", keys);
        declared.journal_channel("lanes", t3dd_module::channel_level!(LANES_CHANNEL_LEVEL));
        declared.commands(&lane_commands::SET);
        declared.error_codes(&lane_codes::LIST);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        PREPARED.store(true, Ordering::Relaxed);
        t3dd_engine::test_support::never_prepared()
    }
}

/// The module of the tests, written by hand (`PresentModule::new`): off at the launch of a
/// host in development, so that its key of `module.*.initial_state` differs from the declared
/// default of the setting.
static LANES: PresentModule = PresentModule {
    initial_state: InitialState {
        development: false,
        shipped: true,
    },
    ..PresentModule::new(
        ModuleName("lanes"),
        &[],
        HostSet::of(&[HostKind::Editor]),
        &Lanes,
    )
};

/// The modules the program of the tests links.
static LINKED: [&PresentModule; 1] = [&LANES];

/// The settings of the module of the tests that names a time of the end of its threads not in
/// milliseconds.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "hasty.settings", version = 1, default)]
#[settings(domain = "hasty", group = none)]
pub struct HastySettings {
    /// The time its threads may take to end, in a unit that is no time.
    #[reflect(range(1..=64), unit = "count(lanes)")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub stop_wait: u32,
}

/// A module of the tests whose `stop_wait` names a setting not in milliseconds: a fault of its
/// manifest.
struct Hasty;

impl ModuleDefinition for Hasty {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.settings(HastySettings::DECL);
        declared.stop_wait("hasty.stop_wait");
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Lanes.prepare(context)
    }
}

/// The module whose time of the end is not in milliseconds, written by hand (`PresentModule::new`).
static HASTY: PresentModule = PresentModule::new(
    ModuleName("hasty"),
    &[],
    HostSet::of(&[HostKind::Editor]),
    &Hasty,
);

/// The modules of a program of the tests with a fault in a manifest; the module of the tests first,
/// so that the channels of the journal are frozen with its own whichever test starts first.
static WITH_A_FAULT: [&PresentModule; 2] = [&LANES, &HASTY];

/// What launches an editor without a track on `project`.
fn launching(project: &Project) -> HostLaunch {
    HostLaunch {
        kind: HostKind::Editor,
        ..project.launching(&[], &[])
    }
}

/// What `host` answers to `name` with `args`, called by a person, as JSON.
fn answer(host: &mut RunningHost, name: &str, args: &str) -> serde_json::Value {
    let envelope = call(host, name, args);
    json(host, &envelope)
}

/// The names `setting.list` gives under `prefix`.
fn listed(host: &mut RunningHost, prefix: &str) -> Vec<String> {
    let page = answer(
        host,
        ListCommand::NAME,
        &format!(r#"{{"prefix":"{prefix}"}}"#),
    );
    page["result"]["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("setting.list gives its rows: {page}"))
        .iter()
        .map(|row| row["name"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// The dedicated threads the scheduler of `host` lists.
fn dedicated_threads(host: &RunningHost) -> usize {
    host.scheduler()
        .thread_list()
        .iter()
        .filter(|thread| matches!(thread.kind, ThreadKind::Dedicated(_)))
        .count()
}

/// An editor without a track given the module of the tests carries its settings: each key of its
/// setting per key has its line in `setting.list`, `module.lanes.initial_state` takes the default
/// of its manifest for the profile, and `journal.level.lanes` is a key of the journal. The steps
/// mark the declaration of the modules, never a birth of their host after the freeze.
#[test]
fn a_host_without_a_track_inscribes_a_keyed_set_of_a_module() {
    let _alone = alone();
    let project = Project::named("declaring", None);
    let mut host = started(start_declaring(launching(&project), &LINKED, NO_MODULES));
    let steps = host.boot_steps().to_vec();
    let at = |step| steps.iter().position(|marked| *marked == step);
    assert_eq!(
        at(BootStep::ModulesDeclared),
        at(BootStep::SetsInscribed).map(|rank| rank + 1),
        "the modules are declared just after the sets of the engine: {steps:?}"
    );
    assert_eq!(at(BootStep::ModuleHostBorn), None, "{steps:?}");
    let widths = listed(&mut host, "lanes.width.");
    let mut keyed: Vec<String> = LANE_KINDS
        .iter()
        .map(|kind| format!("lanes.width.{kind}"))
        .collect();
    keyed.sort();
    assert_eq!(widths, keyed, "each key of the module has its line");
    let initial = listed(&mut host, "module.lanes.initial_state");
    assert_eq!(initial.len(), 1, "{initial:?}");
    let registry = host.settings();
    let Lookup::Found { key, .. } = registry.decl_index().lookup("module.lanes.initial_state")
    else {
        panic!("module.lanes.initial_state is inscribed");
    };
    assert_eq!(
        registry.effective(key, Address::Common),
        Some(&InitialChoice::Off.value()),
        "the key takes the default of the manifest of the module for the profile"
    );
    assert!(
        matches!(
            registry.decl_index().lookup("journal.level.lanes"),
            Lookup::Found { .. }
        ),
        "the channel of the module is a key of the journal"
    );
    // Its codes in the table of the host, as a host that runs it enters them (amendment 110).
    let codes = answer(&mut host, "error.list", "{}");
    let listed = codes["result"]["codes"]
        .as_array()
        .unwrap_or_else(|| panic!("error.list gives its codes: {codes}"));
    assert!(
        listed
            .iter()
            .any(|entry| entry["code"] == lane_codes::TOO_WIDE.as_str()),
        "the code of the declared module is listed: {codes}"
    );
}

/// A module only declared runs nothing: no dedicated thread more than a host without modules,
/// never prepared, and neither the commands of the host of the modules nor its own are served.
/// The host that declares starts first: the first host of the process freezes the channels of the
/// journal, which the other test reads.
#[test]
fn a_declared_module_has_no_thread_and_no_command() {
    let _alone = alone();
    let project = Project::named("declared-only", None);
    let mut declaring = started(start_declaring(launching(&project), &LINKED, NO_MODULES));
    let with_modules = dedicated_threads(&declaring);
    assert!(
        !PREPARED.load(Ordering::Relaxed),
        "a module only declared is never prepared"
    );
    let unknown = t3dd_command::codes::UNKNOWN_COMMAND.as_str();
    for name in [ModuleListCommand::NAME, StatusCommand::NAME] {
        let said = answer(&mut declaring, name, "{}");
        assert_eq!(said["error"]["code"], unknown, "{name}: {said}");
    }
    drop(declaring);
    assert_eq!(
        with_modules,
        dedicated_threads(&started(start(launching(&project)))),
        "no thread is asked for a module only declared"
    );
}

/// A fault of a manifest is said by a host that only declares the module, as by a game: a
/// `stop_wait` not in milliseconds refuses the start, the module and the setting named.
#[test]
fn a_declaring_host_refuses_a_stop_wait_not_in_milliseconds() {
    let _alone = alone();
    let project = Project::named("hasty", None);
    let refused = start_declaring(launching(&project), &WITH_A_FAULT, NO_MODULES)
        .err()
        .unwrap_or_else(|| panic!("a time of the end not in milliseconds is refused"));
    assert_eq!(refused.code, t3dd_module::codes::STOP_WAIT_UNKNOWN);
    let said = t3dd_engine::error_text(&refused);
    for name in ["module hasty ", "hasty.stop_wait"] {
        assert!(said.contains(name), "{said} names {name}");
    }
}

/// A width written by a call, which the follower of the set of the module waits for.
const WRITTEN_WIDTH: u32 = 9;

/// What the server of a host that declares the module of the tests read of it.
#[derive(Debug, PartialEq)]
struct ReadByTheServer {
    /// The widths of `lanes.width.*` as the start resolved them.
    widths: Option<Vec<u32>>,
    /// Whether the module of the tests starts on.
    lanes_on: bool,
    /// Whether a module the program does not declare starts on.
    other_on: bool,
    /// Whether a width written by a call reached the follower of the set.
    followed: bool,
}

/// Serves an editor without a track that declares the module of the tests, on `project` with
/// `more`: its server reads the values of the set of the module and whether it starts on, follows
/// the set, then writes `lanes.width.near` and waits for the follower to see it.
fn read_by_the_server(project: &Project, more: &[&str]) -> ReadByTheServer {
    let launch = HostLaunch {
        kind: HostKind::Editor,
        ..project.launching(more, &[])
    };
    let host = started(start_declaring(launch, &LINKED, NO_MODULES));
    let (tell, told) = std::sync::mpsc::channel();
    let (code, _report) = host.serve_and_report(Box::new(move |served| {
        let widths = served
            .resolved(LaneSettings::DECL)
            .and_then(t3dd_reflect::value_as::<LaneSettings>)
            .map(|lanes| lanes.width.as_slice().to_vec());
        let seen = Arc::new(AtomicBool::new(false));
        let noted = Arc::clone(&seen);
        let follows = served.follow(
            LaneSettings::DECL,
            Box::new(move |values| {
                if t3dd_reflect::value_as::<LaneSettings>(values)
                    .is_some_and(|lanes| lanes.width.as_slice().contains(&WRITTEN_WIDTH))
                {
                    noted.store(true, Ordering::Release);
                }
            }),
        );
        let registry = served.commands();
        let args = format!(r#"{{"name":"lanes.width.near","value":"{WRITTEN_WIDTH}"}}"#);
        let ticket = registry.call(
            &mut t3dd_command::test_support::interface_person(),
            t3dd_command::CallRequest::json("setting.set", &args),
        );
        if let t3dd_command::CallTicket::Queued(invocation) = ticket {
            let mut answers = t3dd_command::test_support::KeptAnswers::default();
            let _answered = common::look_for(|| answers.take_final(&registry, invocation));
        }
        let followed =
            follows && common::look_for(|| seen.load(Ordering::Acquire).then_some(())).is_some();
        let _told = tell.send(ReadByTheServer {
            widths,
            lanes_on: served.module_initially_on(ModuleName("lanes")),
            other_on: served.module_initially_on(ModuleName("no_such_module")),
            followed,
        });
        Ok(())
    }));
    assert_eq!(code, std::process::ExitCode::SUCCESS);
    told.recv()
        .unwrap_or_else(|_| panic!("the server says what it read"))
}

/// The program of a host that only declares a module reads the values of the sets of that module
/// as the start resolved them, follows their changes, and reads whether the module starts on, as
/// `module.<name>.initial_state` resolves (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 110). Fault caught: a
/// program that declares a module and cannot read its settings, nor tell whether it is switched
/// off.
#[test]
fn a_program_reads_and_follows_the_settings_of_a_module_it_declares() {
    let _alone = alone();
    let project = Project::named("declared-read", None);
    let off = read_by_the_server(&project, &[]);
    assert_eq!(
        off,
        ReadByTheServer {
            widths: Some(vec![4, 4]),
            lanes_on: false,
            other_on: false,
            followed: true,
        },
        "off by its manifest, its values read and followed"
    );
    let on = read_by_the_server(&project, &["--set=module.lanes.initial_state=on"]);
    assert!(on.lanes_on, "switched on by the launch: {on:?}");
}

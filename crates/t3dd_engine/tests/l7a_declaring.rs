//! A host without a track given the declarations of the modules its program links
//! (`docs/design/core.md` amendment 63): their sets, their sets of keys, `module.*.initial_state`
//! and the channels of their journal inscribed as a host with a conductor inscribes them; nothing
//! of them prepared, served nor called. A program of its own: the channels of the journal are
//! frozen once per process, here with those of the module of the tests. The tests run one at a
//! time, each host on a project of its own (`common::Project`).

#[expect(
    dead_code,
    reason = "the helpers of the tests of the facade, shared whole: this program uses a part of them"
)]
mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use t3dd_base::{EngineError, HostKind, HostProfile, HostSet, KnownModule, ModuleName};
use t3dd_command::test_support::{envelope_json, interface_person};
use t3dd_command::{CallRequest, CallTicket, Status, command_set};
use t3dd_engine::{BootStep, HostLaunch, RunningHost, start, start_declaring};
use t3dd_journal::JournalLevel;
use t3dd_module::{
    InitialChoice, InitialState, LoadFingerprint, ModuleDeclarations, ModuleDefinition,
    PrepareContext, PreparedModule, PresentModule,
};
use t3dd_reflect::Reflect;
use t3dd_settings::{Address, DeclaredKey, KeyedSetting, Lookup, Settings};
use t3dd_tasks::ThreadKind;

use self::common::{Project, alone, wait_for_value};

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
    fn status(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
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
            .map(|kind| t3dd_base::NameKey::new(kind).map(DeclaredKey::plain))
            .collect::<Result<Vec<_>, _>>()
            .unwrap_or_else(|error| panic!("the keys of the tests are names: {error:?}"));
        declared.setting_keys("lane_kinds", keys);
        declared.journal_channel("lanes", t3dd_module::channel_level!(LANES_CHANNEL_LEVEL));
        declared.commands(&lane_commands::SET);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        PREPARED.store(true, Ordering::Relaxed);
        Err(EngineError::new(
            t3dd_module::codes::STEP_FAILED,
            t3dd_base::message!("a module only declared is never prepared"),
        ))
    }
}

/// The module of the tests, as the generated list of a program names it: off at the launch of a
/// host in development, so that its key of `module.*.initial_state` differs from the declared
/// default of the setting.
static LANES: PresentModule = PresentModule {
    name: ModuleName("lanes"),
    extra_domains: &[],
    requires: &[],
    hosts: HostSet::of(&[HostKind::Editor]),
    switch_needs_admin: false,
    needs: &[],
    initial_state: InitialState {
        development: false,
        shipped: true,
    },
    module: &Lanes,
    reloadable: false,
    fingerprint: LoadFingerprint {
        toolchain: [0; t3dd_module::FINGERPRINT_PART_BYTES],
        build_options: [0; t3dd_module::FINGERPRINT_PART_BYTES],
        api_catalog: [0; t3dd_module::FINGERPRINT_PART_BYTES],
    },
};

/// The modules the program of the tests links.
static LINKED: [&PresentModule; 1] = [&LANES];

/// The directory of the engine of the tests: no module beyond those present.
static DIRECTORY: [KnownModule; 0] = [];

/// What launches an editor without a track on `project`.
fn launching(project: &Project) -> HostLaunch {
    HostLaunch {
        kind: HostKind::Editor,
        profile: HostProfile::Headless,
        arguments: project.arguments(&[]),
        sets: &[],
    }
}

/// The host `started` gives, or the test fails with its refusal.
fn host(started: Result<RunningHost, EngineError>) -> RunningHost {
    started.unwrap_or_else(|error| panic!("the host starts: {}", t3dd_engine::error_text(&error)))
}

/// What `host` answers to `name` with `args`, called by a person, as JSON: lots run until it is
/// answered.
fn call(host: &mut RunningHost, name: &str, args: &str) -> serde_json::Value {
    let commands = Arc::clone(host.commands());
    let envelope = match commands.call(&mut interface_person(), CallRequest::json(name, args)) {
        CallTicket::Ready(envelope) => *envelope,
        CallTicket::Queued(invocation) => wait_for_value(name, || {
            host.service_loop().lot();
            let mut answer = None;
            while let Some(envelope) = commands.take_outbound() {
                if envelope.invocation == invocation && envelope.status != Status::Pending {
                    answer = Some(*envelope);
                }
            }
            answer
        }),
    };
    envelope_json(&commands, &envelope)
}

/// The names and values `setting.list` gives under `prefix`.
fn listed(host: &mut RunningHost, prefix: &str) -> Vec<(String, String)> {
    let page = call(host, "setting.list", &format!(r#"{{"prefix":"{prefix}"}}"#));
    page["result"]["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("setting.list gives its rows: {page}"))
        .iter()
        .map(|row| {
            let text = |field: &str| row[field].as_str().unwrap_or_default().to_owned();
            (text("name"), text("value"))
        })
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
    let mut host = host(start_declaring(launching(&project), &LINKED, &DIRECTORY));
    let steps = host.boot_steps().to_vec();
    let at = |step| steps.iter().position(|marked| *marked == step);
    assert_eq!(
        at(BootStep::ModulesDeclared),
        at(BootStep::SetsInscribed).map(|rank| rank + 1),
        "the modules are declared just after the sets of the engine: {steps:?}"
    );
    assert_eq!(at(BootStep::ModuleHostBorn), None, "{steps:?}");
    let widths: Vec<String> = listed(&mut host, "lanes.width.")
        .into_iter()
        .map(|(name, _)| name)
        .collect();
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
}

/// A module only declared runs nothing: no dedicated thread more than a host without modules,
/// never prepared, and neither the commands of the host of the modules nor its own are served.
/// The host that declares starts first: the first host of the process freezes the channels of the
/// journal, which the other test reads.
#[test]
fn a_declared_module_has_no_thread_and_no_command() {
    let _alone = alone();
    let project = Project::named("declared-only", None);
    let mut declaring = host(start_declaring(launching(&project), &LINKED, &DIRECTORY));
    let with_modules = dedicated_threads(&declaring);
    assert!(
        !PREPARED.load(Ordering::Relaxed),
        "a module only declared is never prepared"
    );
    let unknown = t3dd_command::codes::UNKNOWN_COMMAND.as_str();
    for name in ["module.list", "lanes.status"] {
        let answer = call(&mut declaring, name, "{}");
        assert_eq!(answer["error"]["code"], unknown, "{name}: {answer}");
    }
    drop(declaring);
    assert_eq!(
        with_modules,
        dedicated_threads(&host(start(launching(&project)))),
        "no thread is asked for a module only declared"
    );
}

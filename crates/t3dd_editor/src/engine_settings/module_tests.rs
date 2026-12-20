//! « Reload the module » played on a host that runs, whose modules require one another: the calls
//! of the window, answered by the host itself.

use std::sync::{Arc, Mutex, OnceLock};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EngineError, HostKind, HostProfile, HostSet, ModuleName, NO_MODULES};
use t3dd_command::Registry;
use t3dd_engine::settings::command::HistorySettings;
use t3dd_module::{
    BuildMark, ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule, PresentModule,
    RunningModule, ServiceContext, StartOutput, StopContext,
};
use t3dd_settings::SettingValue;

use super::{EngineSettings, FollowBox, LineNote};
use crate::engine_host::EngineHostLink;
use crate::settings_origin::StateAct;

/// A whole number of 64 bits whose bound is past 2^53, which the host writes as a number or as a text.
#[derive(Debug, Clone, PartialEq, t3dd_settings::Settings, t3dd_reflect::Reflect)]
#[reflect(name = "test.wide_settings", version = 1, default)]
#[settings(domain = "test.wide", group = none)]
struct WideSettings {
    /// The seed of the test.
    #[reflect(range(0..=u64::MAX), unit = "none")]
    #[setting(default = 7, machine = none, origin = "reasoning: any small number",
              sources = "project, session", writer = author, takes_effect = next_boundary)]
    seed: u64,
}

/// What the modules of the test did, in their order: « + » installed, « - » stopped.
static DONE: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The registry of the host, lent to its modules.
static COMMANDS: OnceLock<Arc<Registry>> = OnceLock::new();

/// A module of the test, by its name; `side` refuses to start once it ran.
struct Told(&'static str);

impl ModuleDefinition for Told {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        if self.0 == "base" {
            declared.settings(WideSettings::DECL);
        }
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        COMMANDS.get_or_init(|| context.shared_commands());
        if self.0 == "side" && DONE.locked().iter().any(|done| done == "+side") {
            return Err(EngineError::new(
                t3dd_module::codes::ABSENT,
                t3dd_base::message!("no device"),
            ));
        }
        Ok(Box::new(Self(self.0)))
    }
}

impl PreparedModule for Told {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        DONE.locked().push(format!("+{}", self.0));
        Ok(self)
    }
}

impl RunningModule for Told {
    t3dd_module::trims_nothing!();

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {
        DONE.locked().push(format!("-{}", self.0));
    }
}

/// Fixed (test): the hosts of the modules of the test.
const HOSTS: HostSet = HostSet::of(&[HostKind::Game]);

static BASE: PresentModule = PresentModule::new(ModuleName("base"), &[], HOSTS, &Told("base"));
static SIDE: PresentModule =
    PresentModule::new(ModuleName("side"), &["base"], HOSTS, &Told("side"));
static MIDDLE: PresentModule =
    PresentModule::new(ModuleName("middle"), &["base"], HOSTS, &Told("middle"));
static TOP: PresentModule = PresentModule::new(ModuleName("top"), &["middle"], HOSTS, &Told("top"));
static PRESENT: [&PresentModule; 4] = [&BASE, &SIDE, &MIDDLE, &TOP];

/// Stops the host when dropped, a test that fails included: its run ends.
struct StopOnDrop(Arc<Registry>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        if let Ok(mut link) = EngineHostLink::on(Arc::clone(&self.0)) {
            let _stopped = link.call(t3dd_engine::EngineStopCommand::NAME, "{}");
        }
    }
}

/// The seed is shown, then written whole to the host, which gives it back whole.
fn write_seed(settings: &mut EngineSettings, link: &mut EngineHostLink) {
    let name = WideSettings::SEED_NAME;
    let Some(key) = settings.key(name) else {
        panic!("{name} has a line");
    };
    let mut shows = |settings: &mut EngineSettings, digits: &str| {
        let shown = settings.serve_until(link, |settings| {
            matches!(settings.value(key), Some(SettingValue::Text(now)) if **now == *digits)
        });
        assert!(shown, "{digits}: {:?}", settings.value(key));
    };
    shows(settings, "7");
    for digits in ["18446744073709551615", "9007199254740993", "12"] {
        assert_eq!(settings.set(name, digits), Ok(()));
        shows(settings, digits);
        // Read again from the host: what it holds, never what the window sent.
        settings.lines[key.index()].value = None;
        settings.reread.push(key);
        shows(settings, digits);
    }
}

/// The window writes the seed of `base`, then reloads it, on the host of `commands`.
fn reload(commands: Arc<Registry>) {
    let stop = StopOnDrop(commands);
    let mut link = match EngineHostLink::on(Arc::clone(&stop.0)) {
        Ok(link) => link,
        Err(why) => panic!("the window is linked: {why}"),
    };
    let mut settings = EngineSettings::of_host(FollowBox::new());
    settings.read_schema_now(&mut link);
    write_seed(&mut settings, &mut link);
    let name = HistorySettings::MAX_STEPS_NAME;
    let Some(key) = settings.key(name) else {
        panic!("{name} has a line");
    };
    // The line of a setting of the host, as one of `base` would be.
    settings.lines[key.index()].declared.module = "base".into();
    assert_eq!(settings.switch_module(name, StateAct::ReloadModule), Ok(()));
    assert!(
        settings.serve_until(&mut link, |settings| settings.switching.is_empty()),
        "the reload ends: {:?}",
        settings.switching
    );
    let mut done = DONE.locked().split_off(PRESENT.len());
    assert_eq!(done.len(), 7, "four stopped, three on again: {done:?}");
    assert_eq!(done[3..5], ["-base", "+base"], "{done:?}");
    done.sort();
    assert_eq!(done[..3], ["+base", "+middle", "+top"], "{done:?}");
    let refused: Vec<_> = settings.take_refused().collect();
    assert_eq!(refused.len(), 1, "said once: {refused:?}");
    assert!(refused[0].1.starts_with("side: "), "{refused:?}");
    assert!(matches!(settings.note(key), Some(LineNote::Refused(_))));
}

/// A module three others require, one through another, is reloaded on a host that runs: each stops,
/// then each is on again but the one that refuses to start, which is said by its name. The fault:
/// `module.disable` refused, or the modules turned off with it left off.
#[test]
fn a_module_is_reloaded_on_a_host_with_those_that_require_it() {
    let mut turn = crate::test_kit::host_turn();
    // The journal of a process keeps the channels of its first host: the host the tests share, with
    // the modules of the editor, starts first.
    drop(turn.settings());
    let folder = turn.alone();
    let arguments = crate::engine_host::arguments(&folder.project(), &[], &folder.facts());
    let started = t3dd_engine::EngineBuilder::new(HostKind::Game, HostProfile::Headless)
        .arguments(arguments)
        .modules(&PRESENT, NO_MODULES, BuildMark(""))
        .start();
    let mut engine = match started {
        Ok(engine) => engine,
        Err(error) => panic!("the engine starts: {}", t3dd_engine::error_text(&error)),
    };
    let Some(commands) = COMMANDS.get().cloned() else {
        panic!("a module was prepared");
    };
    let window = std::thread::spawn(move || reload(commands));
    let ran = engine.run();
    let read = window.join();
    engine.stop();
    assert!(read.is_ok(), "the window read the reload to its end");
    assert!(ran.is_ok(), "the host ran");
}

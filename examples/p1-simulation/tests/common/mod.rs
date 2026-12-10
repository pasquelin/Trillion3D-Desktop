//! What the tests of the example share: the engine of the example started on its own project,
//! the three folders of the user given as facts in a folder of the test, removed at its end, so
//! that nothing of the person running the tests is read or written; and a module of the tests,
//! served at each image of the main track, that hands each service to the test and keeps the
//! registry of commands its preparation was lent.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, HostKind, HostProfile, HostSet, KnownModule, ModuleName, Nanos};
use t3dd_command::{CallRequest, CallSource, CallTicket, Grants, Registry};
use t3dd_engine::{Engine, EngineBuilder, error_text};
use t3dd_module::{
    BuildMark, InitialState, LoadFingerprint, ModuleDeclarations, ModuleDefinition, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput, StopContext,
};

/// Fixed (structure): the instant of a due of service already passed, which makes the host serve
/// the module of the tests at each lot of service of the main track.
const PASSED: Nanos = Nanos(0);

/// What the module of the tests does at each of its services: it reads the registry of commands
/// its preparation was lent.
pub type OnService = fn(&Registry);

/// What the module of the tests does at its stop, in the stop in order of the engine.
pub type OnStop = fn();

/// The module of the tests: asks its service at its preparation, then is served at each image;
/// its stop does what its second field says.
pub struct Served(pub OnService, pub OnStop);

/// The stop of a module of the tests that does nothing at its stop.
pub fn nothing_at_stop() {}

/// The registry of commands lent to the last preparation of the module of the tests.
static LENT: Mutex<Option<Arc<Registry>>> = Mutex::new(None);

impl ModuleDefinition for Served {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let commands = context.shared_commands();
        *LENT.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&commands));
        context.opener().request_service();
        Ok(Box::new(Running {
            commands,
            on_service: self.0,
            on_stop: self.1,
        }))
    }
}

/// The module of the tests, installed.
struct Running {
    commands: Arc<Registry>,
    on_service: OnService,
    on_stop: OnStop,
}

impl PreparedModule for Running {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Running {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        (self.on_service)(&self.commands);
    }

    fn service_due(&self) -> Option<Nanos> {
        Some(PASSED)
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {
        (self.on_stop)();
    }
}

/// The entry of the module of the tests in a list of present modules, `module` its definition.
pub const fn present(module: &'static Served) -> PresentModule {
    PresentModule {
        name: ModuleName("served"),
        extra_domains: &[],
        requires: &[],
        hosts: HostSet::of(&[HostKind::Game]),
        switch_needs_admin: false,
        needs: &[],
        initial_state: InitialState {
            development: true,
            shipped: true,
        },
        module,
        reloadable: false,
        fingerprint: LoadFingerprint {
            toolchain: [0; t3dd_module::FINGERPRINT_PART_BYTES],
            build_options: [0; t3dd_module::FINGERPRINT_PART_BYTES],
            api_catalog: [0; t3dd_module::FINGERPRINT_PART_BYTES],
        },
    }
}

/// The directory of the engine of the tests: no module beyond those present.
static DIRECTORY: [KnownModule; 0] = [];

/// Numbers the folders of the tests of a process apart.
static FOLDERS: AtomicU64 = AtomicU64::new(0);

/// The folder of a test, removed at its end, failed or not.
pub struct Folder(PathBuf);

impl Folder {
    /// A folder of its own.
    pub fn new() -> Self {
        Self(std::env::temp_dir().join(format!(
            "t3dd-p1-simulation-{}-{}",
            std::process::id(),
            FOLDERS.fetch_add(1, Ordering::Relaxed)
        )))
    }

    /// The arguments of a launch on the project of the example, the folders of the user in this
    /// folder, then `more`.
    fn arguments(&self, more: &[&str]) -> Vec<String> {
        let mut arguments = vec![
            String::from("--project"),
            env!("CARGO_MANIFEST_DIR").to_owned(),
        ];
        for (fact, name) in [
            ("os.user_config_dir", "config"),
            ("os.user_data_dir", "data"),
            ("os.user_cache_dir", "cache"),
        ] {
            let folder = self.0.join(name);
            if let Err(error) = std::fs::create_dir_all(&folder) {
                panic!("the folder of a test is made: {error}");
            }
            let quoted = serde_json::Value::from(folder.display().to_string());
            arguments.push(format!("--fact={fact}={quoted}"));
        }
        arguments.extend(more.iter().map(|argument| (*argument).to_owned()));
        arguments
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _removed = std::fs::remove_dir_all(&self.0);
    }
}

/// The engine of the example on its project, `present` its modules, the arguments `more`
/// given after those of the folder: started, with the registry of commands lent to the
/// preparation of the module of the tests.
pub fn started(
    folder: &Folder,
    present: &'static [&'static PresentModule],
    more: &[&str],
) -> (Engine, Arc<Registry>) {
    let engine = EngineBuilder::new(HostKind::Game, HostProfile::Headless)
        .arguments(folder.arguments(more))
        .modules(present, &DIRECTORY, BuildMark(""))
        .start()
        .unwrap_or_else(|error| panic!("the engine starts: {}", error_text(&error)));
    let lent = LENT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .unwrap_or_else(|| panic!("the module of the tests was prepared"));
    (engine, lent)
}

/// A source of calls of a person at the interface, granted every class.
pub fn person() -> CallSource {
    let mut source = CallSource::interface(u32::MAX);
    source.set_grants(Grants::interface().grant_all());
    source
}

/// What `registry` answers to `name` with `args`, as JSON; `None` when the call waits for a
/// boundary.
pub fn answer(registry: &Registry, name: &str, args: &str) -> Option<serde_json::Value> {
    let envelope = match registry.call(&mut person(), CallRequest::json(name, args)) {
        CallTicket::Ready(envelope) => envelope,
        CallTicket::Queued(_) => return None,
    };
    let mut bytes = Vec::new();
    if let Err(error) = envelope.write_json(registry, &mut bytes) {
        panic!("the envelope of {name} is written: {error}");
    }
    Some(
        serde_json::from_slice(&bytes)
            .unwrap_or_else(|error| panic!("the envelope of {name} is JSON: {error}")),
    )
}

/// Asks the stop of the engine through `registry`: the conductor returns from its run at its
/// next boundary.
pub fn ask_stop(registry: &Registry) {
    let _waits = answer(registry, "engine.stop", "{}");
}

/// Runs `engine` until a stop is asked, then stops it in order.
pub fn run_to_its_stop(mut engine: Engine) {
    let run = engine
        .run()
        .unwrap_or_else(|error| panic!("the run ends: {}", error_text(&error)));
    assert_eq!(run.cause, t3dd_engine::ExitCause::Asked);
    let _report = engine.stop();
}

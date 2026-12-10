//! The example run without a window, as the CI runs it (`docs/design/presentation.md` §3.19, §14
//! line `exemple-L1`, amendment 25 line 3): the facade starts the game of the example on the
//! reference backend, the module `window` switched off; a module of the test, served at each lot,
//! waits for the test pattern drawn off screen, then drives the example by its commands
//! (`present.status`, `window.status`, `input.event.simulate`) and stops it by `engine.stop`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, HostKind, HostProfile, HostSet, Nanos};
use t3dd_command::{
    CallRequest, CallSource, CallTicket, Envelope, Grants, InvocationId, Registry, Status,
};
use t3dd_engine::{EngineBuilder, ExitCause, error_text};
use t3dd_module::{
    InitialState, ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule,
    PresentModule, RunningModule, ServiceContext, StartOutput, StopContext,
};

use super::{
    DIRECTORY, GPU, INPUT, MARK, NO_FINGERPRINT, PRESENT_OUTPUTS, TEST_PATTERN_ENTRY, WINDOW,
};

/// The bound of the whole run: a machine loaded by other builds may be slow to prepare the modules.
const PATIENCE: Duration = Duration::from_secs(300);

/// An instant of service already passed: the module of the test is served at each lot.
const PASSED: Nanos = Nanos(0);

/// What the module of the test saw, read once the run ended.
#[derive(Debug, Default)]
struct Seen {
    /// The line of the journal that says the test pattern was drawn without a window.
    drawn: Option<String>,
    /// What `present.status` answered.
    present: Option<serde_json::Value>,
    /// What `window.status` answered.
    window: Option<serde_json::Value>,
    /// What `input.event.simulate` answered.
    input: Option<serde_json::Value>,
    /// Whether the stop was asked because the run passed its bound.
    timed_out: bool,
}

/// What the module of the test saw.
static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

/// When the run started, read by the module of the test against `PATIENCE`.
static STARTED: Mutex<Option<Instant>> = Mutex::new(None);

/// The module of the test.
struct Driver;

/// The module of the test, as its entry names it.
static DRIVER: Driver = Driver;

impl ModuleDefinition for Driver {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.opener().request_service();
        let mut source = CallSource::interface(u32::MAX);
        source.set_grants(Grants::interface().grant_all());
        Ok(Box::new(Driving {
            commands: context.shared_commands(),
            source,
            waiting: Vec::new(),
            answers: Vec::new(),
            done: false,
        }))
    }
}

/// The module of the test, running.
struct Driving {
    commands: Arc<Registry>,
    source: CallSource,
    /// The calls posted and not answered yet, by their name.
    waiting: Vec<(InvocationId, &'static str)>,
    /// The answers read, by the name of their call.
    answers: Vec<(&'static str, serde_json::Value)>,
    done: bool,
}

/// Fixed (test): what the journal is asked for, the lines of the module of the example.
const READ_ARGS: &str = r#"{"channel":"test_pattern","level":"info"}"#;

/// Fixed (test): a key pressed, injected.
const KEY_ARGS: &str = r#"{"events":[{"kind":"key","code":4,"value":[1.0,0.0]}]}"#;

impl Driving {
    /// Posts `name` with `args`: its answer is read at a later service, or at once.
    fn post(&mut self, name: &'static str, args: &str) {
        match self
            .commands
            .call(&mut self.source, CallRequest::json(name, args))
        {
            CallTicket::Ready(envelope) => {
                let answer = self.json(&envelope);
                self.answers.push((name, answer));
            }
            CallTicket::Queued(invocation) => self.waiting.push((invocation, name)),
        }
    }

    /// `envelope`, as JSON.
    fn json(&self, envelope: &Envelope) -> serde_json::Value {
        let mut bytes = Vec::new();
        if let Err(error) = envelope.write_json(&self.commands, &mut bytes) {
            panic!("an envelope is written: {error}");
        }
        serde_json::from_slice(&bytes)
            .unwrap_or_else(|error| panic!("an envelope is JSON: {error}"))
    }

    /// The answers come since the last service, kept by the name of their call.
    fn read_answers(&mut self) {
        while let Some(envelope) = self.commands.take_outbound() {
            if envelope.status == Status::Pending {
                continue;
            }
            if let Some(at) = self
                .waiting
                .iter()
                .position(|(invocation, _)| *invocation == envelope.invocation)
            {
                let (_, name) = self.waiting.swap_remove(at);
                let answer = self.json(&envelope);
                self.answers.push((name, answer));
            }
        }
    }

    /// The last answer to `name`, taken.
    fn take(&mut self, name: &str) -> Option<serde_json::Value> {
        let at = self.answers.iter().rposition(|(asked, _)| *asked == name)?;
        Some(self.answers.swap_remove(at).1)
    }
}

impl PreparedModule for Driving {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Driving {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        if self.done {
            return;
        }
        self.read_answers();
        let late = STARTED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some_and(|started| started.elapsed() > PATIENCE);
        // The three calls posted once the test pattern is drawn: their answers end the test.
        if self
            .waiting
            .iter()
            .all(|(_, name)| *name != "present.status")
            && let Some(present) = self.take("present.status")
        {
            let window = self.take("window.status");
            let input = self.take("input.event.simulate");
            let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(seen) = seen.as_mut() {
                seen.present = Some(present);
                seen.window = window;
                seen.input = input;
            }
            drop(seen);
            self.done = true;
            self.post("engine.stop", "{}");
            return;
        }
        if late {
            *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(Seen {
                timed_out: true,
                ..Seen::default()
            });
            self.done = true;
            self.post("engine.stop", "{}");
            return;
        }
        if !self.waiting.is_empty() {
            return;
        }
        let drawn = self.take("journal.read").and_then(|read| {
            read["result"]["lines"].as_array().and_then(|lines| {
                lines
                    .iter()
                    .filter_map(|line| line["text"].as_str())
                    .find(|text| text.contains("drawn without a window"))
                    .map(str::to_owned)
            })
        });
        match drawn {
            Some(drawn) => {
                *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(Seen {
                    drawn: Some(drawn),
                    ..Seen::default()
                });
                self.post("present.status", "{}");
                self.post("window.status", "{}");
                self.post("input.event.simulate", KEY_ARGS);
            }
            None => self.post("journal.read", READ_ARGS),
        }
    }

    fn service_due(&self) -> Option<Nanos> {
        (!self.done).then_some(PASSED)
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// The entry of the module of the test.
static DRIVER_ENTRY: PresentModule = PresentModule {
    name: t3dd_base::ModuleName("driver"),
    extra_domains: &[],
    requires: &[],
    hosts: HostSet::of(&[HostKind::Game]),
    switch_needs_admin: false,
    needs: &[],
    initial_state: InitialState {
        development: true,
        shipped: true,
    },
    module: &DRIVER,
    reloadable: false,
    fingerprint: NO_FINGERPRINT,
};

/// The modules of the example, then the module of the test.
static WITH_DRIVER: [&PresentModule; 6] = [
    &GPU,
    &INPUT,
    &WINDOW,
    &PRESENT_OUTPUTS,
    &TEST_PATTERN_ENTRY,
    &DRIVER_ENTRY,
];

/// Numbers the folders of the tests of a process apart.
static FOLDERS: AtomicU64 = AtomicU64::new(0);

/// The folder of a test, removed at its end, failed or not.
struct Folder(PathBuf);

impl Folder {
    /// A folder of its own.
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!(
            "t3dd-p2-fenetre-{}-{}",
            std::process::id(),
            FOLDERS.fetch_add(1, Ordering::Relaxed)
        )))
    }

    /// The arguments of a launch on a project in this folder, the folders of the user in it,
    /// then `more`: nothing of the person running the test is read or written.
    fn arguments(&self, more: &[&str]) -> Vec<String> {
        let project = self.0.join("project");
        let mut arguments = vec![String::from("--project"), project.display().to_string()];
        for (fact, name) in [
            ("os.user_config_dir", "config"),
            ("os.user_data_dir", "data"),
            ("os.user_cache_dir", "cache"),
        ] {
            let folder = self.0.join(name);
            for made in [&folder, &project] {
                if let Err(error) = std::fs::create_dir_all(made) {
                    panic!("the folder of a test is made: {error}");
                }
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

#[test]
fn the_example_runs_without_a_window_and_answers_its_commands() {
    let folder = Folder::new();
    *STARTED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    let mut engine = EngineBuilder::new(HostKind::Game, HostProfile::Headless)
        .arguments(folder.arguments(&[
            "--set",
            "gpu.backend=reference",
            "--set",
            "module.window.initial_state=off",
        ]))
        .modules(&WITH_DRIVER, DIRECTORY, MARK)
        .start()
        .unwrap_or_else(|error| panic!("the engine starts: {}", error_text(&error)));
    let run = engine
        .run()
        .unwrap_or_else(|error| panic!("the run ends: {}", error_text(&error)));
    let stopped = engine.stop();
    assert_eq!(run.cause, ExitCause::Asked);
    assert_eq!(stopped.cause, ExitCause::Asked);
    let seen = SEEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .unwrap_or_else(|| panic!("the module of the test saw the run"));
    assert!(
        !seen.timed_out,
        "the test pattern drawn within {PATIENCE:?}: {seen:?}"
    );
    let drawn = seen.drawn.unwrap_or_default();
    assert!(
        drawn.contains("256x256"),
        "the size of the settings: {drawn}"
    );
    let present = seen.present.unwrap_or_default();
    assert_eq!(present["result"]["no_window"], true, "{present}");
    assert_eq!(present["result"]["no_device"], false, "{present}");
    // The module `window` is off: its commands answer, and say so.
    let window = seen.window.unwrap_or_default();
    assert!(window["error"].is_object(), "{window}");
    // An injected key takes the path of a real input: accepted.
    let input = seen.input.unwrap_or_default();
    assert_eq!(input["result"]["accepted"], 1, "{input}");
}

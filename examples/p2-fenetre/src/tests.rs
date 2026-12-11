//! The example run by the CI, without a window of the system (`docs/design/presentation.md`
//! §3.19, §14 line `exemple-L1`, amendment 25 lines 1 and 3): the facade starts the game of the
//! example on the reference backend; a module of the test, served at each lot, plays a script —
//! it calls commands, reads their answers, waits for what they say — then stops the game by
//! `engine.stop`.
//!
//! - Without a window (`module.window` off): the test pattern is drawn off screen, at the size of
//!   its settings (the bytes of its account on the device), and the commands
//!   `present.status`, `window.status` and `input.event.simulate` answer.
//! - On the reference loop of the windows (no window of the system): a second window opened by
//!   `window.create` gets an output of its own, which `present` makes anew; the example is told
//!   by `present` and shows the test pattern on it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, HostKind, HostProfile, HostSet, Nanos};
use t3dd_command::{
    CallRequest, CallSource, CallTicket, Envelope, Grants, InvocationId, Registry, Status,
};
use t3dd_ecs::World;
use t3dd_engine::{EngineBuilder, ExitCause, error_text};
use t3dd_gpu::{MemoryGroup, MemoryGrouping};
use t3dd_module::{
    InitialState, ModuleDeclarations, ModuleDefinition, ModuleOpener, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput, StopContext,
};
use t3dd_platform::conformance::{NativeLog, ReferenceBackend, one_display};
use t3dd_platform::{WindowBackend, WindowError, WindowModule};

use super::{
    ALWAYS_ON, DIRECTORY, GPU, INPUT, MARK, NO_FINGERPRINT, PRESENT, TEST_PATTERN_ENTRY, WINDOW,
};

/// The bound of a whole run: a machine loaded by other builds may be slow to prepare the modules.
const PATIENCE: Duration = Duration::from_secs(300);

/// An instant of service already passed.
const PASSED: Nanos = Nanos(0);

/// The account the textures of the test pattern are counted under.
const PATTERN_ACCOUNT: &str = "example.test_pattern";

/// The bytes of the test pattern drawn without a window, at the size the test gives its settings
/// (texels of four bytes): its cleared part given back.
const HEADLESS_BYTES: u64 = HEADLESS_SIZE[0] as u64 * HEADLESS_SIZE[1] as u64 * 4;

/// The size the test without a window gives the test pattern, other than the defaults of its
/// settings (256 × 256), each side apart.
const HEADLESS_SIZE: [u32; 2] = [200, 120];

/// `--set test_pattern.headless_width=…`, written from `HEADLESS_SIZE`.
const HEADLESS_WIDTH: &str = "test_pattern.headless_width=200";

/// `--set test_pattern.headless_height=…`, written from `HEADLESS_SIZE`.
const HEADLESS_HEIGHT: &str = "test_pattern.headless_height=120";

/// A key pressed, injected.
const KEY_ARGS: &str = r#"{"events":[{"kind":"key","code":4,"value":[1.0,0.0]}]}"#;

/// The command that says the outputs and their images.
const STATUS: &str = "present.status";

/// The services of the module of the example, counted at each: what a test reads of how often
/// the host serves it.
pub(crate) static SERVES: AtomicU64 = AtomicU64::new(0);

/// One engine at a time in the process: the journal and its clock are the process's.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// One step of the script of a test.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// Waits until the textures of the test pattern hold `bytes` bytes on the device of the
    /// module `gpu`, read at the point of service of the module of the test.
    Drawn { bytes: u64 },
    /// Waits until `present.status` says `outputs` outputs presented an image of the test
    /// pattern.
    Presented { outputs: usize },
    /// Waits `over_ms` milliseconds, then keeps how many times the module of the example was
    /// served meanwhile.
    Serves { over_ms: u64 },
    /// Calls a command; its answer is kept by its name.
    Call(&'static str, &'static str),
    /// Waits for the answers of the calls posted.
    Answers,
}

/// What the module of the test saw, read once the run ended.
#[derive(Debug, Default)]
struct Seen {
    /// The answers, by the name of their call.
    answers: Vec<(&'static str, serde_json::Value)>,
    /// The bytes the textures of the test pattern held on the device when the script saw them.
    pattern_bytes: u64,
    /// The last answer of `present.status` a wait for the outputs presenting took.
    presented: serde_json::Value,
    /// The services of the module of the example a `Serves` step counted.
    serves: u64,
    /// Whether the stop was asked because the run passed its bound.
    timed_out: bool,
}

impl Seen {
    /// The answer to `name`.
    fn answer(&self, name: &str) -> serde_json::Value {
        self.answers
            .iter()
            .find(|(asked, _)| *asked == name)
            .map(|(_, answer)| answer.clone())
            .unwrap_or_default()
    }
}

/// What the module of the test saw.
static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

/// The script the module of the test plays, set by the test before the start.
static SCRIPT: Mutex<&'static [Step]> = Mutex::new(&[]);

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
            opener: context.opener().clone(),
            commands: context.shared_commands(),
            source,
            script: *SCRIPT.lock().unwrap_or_else(PoisonError::into_inner),
            at: 0,
            counting: None,
            waiting: Vec::new(),
            seen: Seen::default(),
            done: false,
        }))
    }
}

/// The module of the test, running its script.
struct Driving {
    /// What asks its service again at each lot while the script plays: a host at rest serves a
    /// module only when asked.
    opener: ModuleOpener,
    commands: Arc<Registry>,
    source: CallSource,
    script: &'static [Step],
    /// The step played.
    at: usize,
    /// While a `Serves` step counts: when it started, and the services counted then.
    counting: Option<(Instant, u64)>,
    /// The calls posted and not answered yet, by their name.
    waiting: Vec<(InvocationId, &'static str)>,
    seen: Seen,
    done: bool,
}

impl Driving {
    /// Posts `name` with `args`: its answer is read at a later service, or at once.
    fn post(&mut self, name: &'static str, args: &str) {
        match self
            .commands
            .call(&mut self.source, CallRequest::json(name, args))
        {
            CallTicket::Ready(envelope) => {
                let answer = self.json(&envelope);
                self.keep(name, answer);
            }
            CallTicket::Queued(invocation) => self.waiting.push((invocation, name)),
        }
    }

    /// Keeps the answer to `name`.
    fn keep(&mut self, name: &'static str, answer: serde_json::Value) {
        self.seen.answers.push((name, answer));
    }

    /// Takes the last answer to `name`; when none is kept, asks it again unless it waits.
    fn latest(&mut self, name: &'static str, args: &str) -> Option<serde_json::Value> {
        let answer = self
            .seen
            .answers
            .iter()
            .rposition(|(asked, _)| *asked == name)
            .map(|at| self.seen.answers.swap_remove(at).1);
        if answer.is_none() && !self.waiting.iter().any(|(_, asked)| *asked == name) {
            self.post(name, args);
        }
        answer
    }

    /// `envelope`, as JSON.
    fn json(&self, envelope: &Envelope) -> serde_json::Value {
        envelope.json_value(&self.commands)
    }

    /// The answers come since the last service.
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
                self.keep(name, answer);
            }
        }
    }

    /// Plays the script as far as it can: whether it ended.
    fn play(&mut self, world: &World) -> bool {
        while let Some(step) = self.script.get(self.at).copied() {
            match step {
                Step::Drawn { bytes } => {
                    let held = pattern_bytes(world);
                    if held != bytes {
                        return false;
                    }
                    self.seen.pattern_bytes = held;
                }
                // It consumes each answer it takes and keeps the last apart (`seen.presented`): a
                // wait after it asks afresh, never reads an answer of before.
                Step::Presented { outputs } => match self.latest(STATUS, "{}") {
                    Some(status) if presenting(&status) >= outputs => self.seen.presented = status,
                    Some(_) | None => return false,
                },
                Step::Serves { over_ms } => {
                    let now = SERVES.load(Ordering::Relaxed);
                    let (since, at_start) = *self.counting.get_or_insert((Instant::now(), now));
                    if since.elapsed() < Duration::from_millis(over_ms) {
                        return false;
                    }
                    self.seen.serves = now - at_start;
                    self.counting = None;
                }
                Step::Call(name, args) => self.post(name, args),
                Step::Answers => {
                    if !self.waiting.is_empty() {
                        return false;
                    }
                }
            }
            self.at += 1;
        }
        true
    }
}

/// The outputs `present.status` says presented at least one image: one copied from the image
/// it shows, since an output without an image to show presents nothing (counted `empty`).
fn presenting(status: &serde_json::Value) -> usize {
    status["result"]["outputs"].as_array().map_or(0, |outputs| {
        outputs
            .iter()
            .filter(|output| count(&output["presented"]).is_some_and(|presented| presented > 0))
            .count()
    })
}

/// A count of an answer, written as a number or as its text.
fn count(value: &serde_json::Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

/// The bytes the textures of the test pattern hold on the device of the module `gpu` of
/// `world`: the device held for the read alone.
fn pattern_bytes(world: &World) -> u64 {
    let Some(device) = t3dd_gpu::module_device(world).and_then(|weak| weak.upgrade()) else {
        return 0;
    };
    let Ok(account) = t3dd_alloc::declare_account(PATTERN_ACCOUNT) else {
        return 0;
    };
    let mut groups = Vec::new();
    device.memory_by(MemoryGrouping::Account, &mut groups);
    groups
        .iter()
        .filter_map(|group| match group {
            MemoryGroup::Account(held, bytes) if *held == account => Some(*bytes),
            _ => None,
        })
        .sum()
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

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        if self.done {
            return;
        }
        self.read_answers();
        let ended = self.play(ctx.world);
        let late = STARTED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some_and(|started| started.elapsed() > PATIENCE);
        if ended || late {
            self.seen.timed_out = !ended;
            *SEEN.lock().unwrap_or_else(PoisonError::into_inner) =
                Some(core::mem::take(&mut self.seen));
            self.done = true;
            self.post("engine.stop", "{}");
        } else {
            self.opener.request_service();
        }
    }

    /// Due at once while the script plays: a host whose conductor runs on the calling thread
    /// serves it at each lot of its main track.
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
    &PRESENT,
    &TEST_PATTERN_ENTRY,
    &DRIVER_ENTRY,
];

/// The reference loop of the windows, made on the thread that runs it: no window of the system.
fn reference_loop() -> Result<Box<dyn WindowBackend>, WindowError> {
    Ok(Box::new(
        ReferenceBackend::new(NativeLog::default(), vec![one_display()]).0,
    ))
}

/// The module `window` on the reference loop.
static REFERENCE_WINDOWS: WindowModule = WindowModule::new(reference_loop);

/// Its entry, in place of the one on winit.
static REFERENCE_WINDOW: PresentModule = PresentModule {
    name: t3dd_platform::MODULE_NAME,
    extra_domains: &[],
    requires: &["input"],
    hosts: HostSet::of(&[HostKind::Game, HostKind::Editor]),
    switch_needs_admin: false,
    needs: &[],
    initial_state: ALWAYS_ON,
    module: &REFERENCE_WINDOWS,
    reloadable: false,
    fingerprint: NO_FINGERPRINT,
};

/// The modules of the example, the module `window` on the reference loop, then the module of the
/// test.
static ON_REFERENCE_WINDOWS: [&PresentModule; 6] = [
    &GPU,
    &INPUT,
    &REFERENCE_WINDOW,
    &PRESENT,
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

/// Runs the game of `modules` in `profile` with the arguments `more`, the module of the test
/// playing `script`, to its stop: what the module of the test saw.
fn run(
    modules: &'static [&'static PresentModule],
    profile: HostProfile,
    more: &[&str],
    script: &'static [Step],
) -> Seen {
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = Folder::new();
    *SCRIPT.lock().unwrap_or_else(PoisonError::into_inner) = script;
    *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = None;
    *STARTED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    let mut engine = EngineBuilder::new(HostKind::Game, profile)
        .arguments(folder.arguments(more))
        .modules(modules, DIRECTORY, MARK)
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
        "the script played within {PATIENCE:?}: {seen:?}"
    );
    seen
}

/// The script without a window.
static WITHOUT_A_WINDOW: [Step; 5] = [
    Step::Drawn {
        bytes: HEADLESS_BYTES,
    },
    Step::Call(STATUS, "{}"),
    Step::Call("window.status", "{}"),
    Step::Call("input.event.simulate", KEY_ARGS),
    Step::Answers,
];

/// The example of development, its module `window` off, as `cargo run` launches it without a
/// window: the conductor on the calling thread, the device off screen.
#[test]
fn the_example_runs_without_a_window_and_answers_its_commands() {
    let seen = run(
        &WITH_DRIVER,
        HostProfile::Development,
        &[
            "--set",
            "gpu.backend=reference",
            "--set",
            "module.window.initial_state=off",
            "--set",
            HEADLESS_WIDTH,
            "--set",
            HEADLESS_HEIGHT,
        ],
        &WITHOUT_A_WINDOW,
    );
    assert_eq!(
        seen.pattern_bytes, HEADLESS_BYTES,
        "the size of the settings"
    );
    let present = seen.answer(STATUS);
    assert_eq!(present["result"]["no_window"], true, "{present}");
    assert_eq!(present["result"]["no_device"], false, "{present}");
    // The module `window` is off: its commands answer, and say so.
    let window = seen.answer("window.status");
    assert!(window["error"].is_object(), "{window}");
    // An injected key takes the path of a real input: accepted.
    let input = seen.answer("input.event.simulate");
    assert_eq!(input["result"]["accepted"], 1, "{input}");
}

/// The script of a second window.
static A_SECOND_WINDOW: [Step; 4] = [
    Step::Presented { outputs: 1 },
    Step::Call("window.create", "{}"),
    Step::Answers,
    Step::Presented { outputs: 2 },
];

/// An output `present` makes anew after the first — a second window here — is followed: the
/// example is told by `present`, never by a look of its own at each lot, and shows the test
/// pattern on it: `present.status` says both outputs presented an image of it. Fault posed:
/// `present` telling the producer of its first output only, as a subscription output by output
/// did, seen failing (the second output never presents, past the bound).
#[test]
fn an_output_made_anew_gets_the_test_pattern() {
    let seen = run(
        &ON_REFERENCE_WINDOWS,
        HostProfile::Development,
        &[
            "--set",
            "gpu.backend=reference",
            // A region of the upload ring that holds the test pattern of a window of the
            // reference loop whole (1440 × 810 texels of four bytes).
            "--set",
            "gpu.upload.bytes_per_image=8388608",
        ],
        &A_SECOND_WINDOW,
    );
    let status = &seen.presented;
    assert_eq!(presenting(status), 2, "{status}");
}

/// The script of `present` switched on late, then off and on again.
static PRESENT_LATE: [Step; 9] = [
    Step::Call("module.enable", r#"{"name":"present"}"#),
    Step::Answers,
    Step::Presented { outputs: 1 },
    Step::Call("module.disable", r#"{"name":"present"}"#),
    Step::Answers,
    Step::Drawn { bytes: 0 },
    Step::Call("module.enable", r#"{"name":"present"}"#),
    Step::Answers,
    Step::Presented { outputs: 1 },
];

/// `present` switched on after the example started gets the test pattern on its output; switched
/// off, the example gives its test patterns back (`present` tells it as it stops); switched on
/// again — a `PresentShared` of a new life —, the example follows it anew and the new output
/// presents the test pattern. Faults posed, each seen failing: the example never looking again
/// while `present` is absent (never presents); `present` not telling the producer as it stops
/// (the test patterns never given back). The example kept on the `PresentShared` of the life
/// before is not caught here: its look after `test_pattern.wait_ms` reads the outputs of the new
/// life all the same.
#[test]
fn present_switched_on_late_and_again_gets_the_test_pattern() {
    let seen = run(
        &ON_REFERENCE_WINDOWS,
        HostProfile::Development,
        &[
            "--set",
            "gpu.backend=reference",
            "--set",
            "gpu.upload.bytes_per_image=8388608",
            "--set",
            "module.present.initial_state=off",
        ],
        &PRESENT_LATE,
    );
    let status = &seen.presented;
    assert_eq!(presenting(status), 1, "{status}");
}

/// How long the module of the example is watched once it has no window, and the most services it
/// may get meanwhile: one look after each `test_pattern.wait_ms` (5 s by default), and a margin.
const WATCHED_MS: u64 = 16_000;
/// The most services of the module of the example while it is watched.
const MOST_SERVES: u64 = 5;
/// The fewest: it keeps looking for a window and for `present`, once per wait.
const FEWEST_SERVES: u64 = 2;

/// The script of the module `window` switched off under the example, then the list of the
/// modules read once it is watched.
static WINDOW_OFF: [Step; 5] = [
    Step::Call("module.disable", r#"{"name":"window"}"#),
    Step::Answers,
    Step::Serves {
        over_ms: WATCHED_MS,
    },
    Step::Call("module.list", "{}"),
    Step::Answers,
];

/// Without a window — the module `window` switched off while the example runs, `present` off —,
/// the module of the example is served once per `test_pattern.wait_ms`: it keeps looking for a
/// window and for `present`, never at each lot. Fault posed: the next look left as it was when
/// the service leaves early, seen failing (a look due in the past: the host served it once, then
/// never again).
#[test]
fn without_a_window_the_module_is_served_once_per_wait() {
    let seen = run(
        &ON_REFERENCE_WINDOWS,
        HostProfile::Development,
        &[
            "--set",
            "gpu.backend=reference",
            "--set",
            "module.present.initial_state=off",
        ],
        &WINDOW_OFF,
    );
    // The switch-off answers at the end of its request (`core.md` amendment 25 points 48 and
    // 265, amendment 62): asked from the point of service of the module, which cannot wait, it
    // answers `pending` at once and names what reads its outcome; the module is off once watched.
    let disabled = seen.answer("module.disable");
    assert_eq!(disabled["status"], "pending", "{disabled}");
    assert_eq!(
        disabled["hint_command"], "module.get_switch_outcome",
        "{disabled}"
    );
    let listed = seen.answer("module.list");
    let window = listed["result"]["modules"]
        .as_array()
        .and_then(|modules| modules.iter().find(|module| module["name"] == "window"))
        .cloned()
        .unwrap_or_default();
    assert_eq!(window["state"], "off", "{listed}");
    assert!(
        (FEWEST_SERVES..=MOST_SERVES).contains(&seen.serves),
        "served {} times in {WATCHED_MS} ms",
        seen.serves
    );
}

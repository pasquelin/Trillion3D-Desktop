//! What the tests of the facade share: the wait for a fact, bounded by a count of looks, never by a
//! delay; the folder of a test, removed at its end, with its project and the three folders of the
//! user (configuration, data, cache) given as facts, so that nothing of the person running the
//! tests is read or written; one test at a time; the loop of a host served on a thread of its
//! own; the rest of that loop, and a record of the journal written at rest.

use core::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering, fence};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use t3dd_base::{HostKind, HostProfile, RawHandle, TickIndex};
use t3dd_engine::{HostLaunch, HostState, LoopWaker, RunningHost, start};
use t3dd_journal::{JournalFilter, SubjectFilter};
use t3dd_settings::SettingSetDecl;

/// The host a start gives, or the test fails with its refusal.
pub fn started(outcome: Result<RunningHost, t3dd_engine::EngineError>) -> RunningHost {
    outcome.unwrap_or_else(|error| panic!("the host starts: {}", t3dd_engine::error_text(&error)))
}

/// The looks a test gives a fact before it fails: past them, the fact never comes.
const LOOKS: usize = 1 << 26;

/// Waits for `fact`, the thread yielding between two looks; fails past `LOOKS` looks.
pub fn wait_for(what: &str, mut fact: impl FnMut() -> bool) {
    wait_for_value(what, || fact().then_some(()));
}

/// Waits for the value `look` gives, the thread yielding between two looks; fails past
/// `LOOKS` looks.
pub fn wait_for_value<T>(what: &str, look: impl FnMut() -> Option<T>) -> T {
    match look_for(look) {
        Some(value) => value,
        None => panic!("{what} does not come"),
    }
}

/// The value `look` gives, the thread yielding between two looks; `None` past `LOOKS` looks,
/// for a caller that says more of the fact that never came.
pub fn look_for<T>(mut look: impl FnMut() -> Option<T>) -> Option<T> {
    for _ in 0..LOOKS {
        if let Some(value) = look() {
            return Some(value);
        }
        std::thread::yield_now();
    }
    None
}

/// Waits for `line` in the file of the journal `file`, `step` run before each look: what moves
/// the records of the rings to the file (a lot that posts a drain, a drain, or nothing when the
/// loop runs). A record written in the tick of a drain waits for the next one: the line is
/// looked for, never the drain.
pub fn wait_for_line(file: &Path, line: &str, mut step: impl FnMut()) {
    wait_for(&format!("`{line}` in the file of the journal"), || {
        step();
        std::fs::read_to_string(file).is_ok_and(|written| written.contains(line))
    });
}

/// Numbers the folders of the tests of a process apart.
static FOLDERS: AtomicU64 = AtomicU64::new(0);

/// A project of a test, in a folder of its own, removed at the end, failed or not.
pub struct Project {
    /// The folder of the test.
    pub root: PathBuf,
    /// The name of the folder of the project, under the folder of the test.
    name: &'static str,
}

impl Project {
    /// A project whose file of settings holds `project_toml`, when given.
    pub fn new(project_toml: Option<&str>) -> Self {
        Self::named("project", project_toml)
    }

    /// A project whose folder is named `name`, its file of settings holding `project_toml`
    /// when given: the name the registry of commands says.
    pub fn named(name: &'static str, project_toml: Option<&str>) -> Self {
        let project = Self {
            name,
            root: std::env::temp_dir().join(format!(
                "t3dd-engine-{}-{}",
                std::process::id(),
                FOLDERS.fetch_add(1, Ordering::Relaxed)
            )),
        };
        let made = project
            .user_folders()
            .map(|(_, folder)| folder)
            .into_iter()
            .chain([project.folder().join("settings")]);
        for folder in made {
            if let Err(error) = std::fs::create_dir_all(&folder) {
                panic!("the folder of a test is made: {error}");
            }
        }
        if let Some(text) = project_toml
            && let Err(error) = std::fs::write(project.folder().join("settings/project.toml"), text)
        {
            panic!("the file of the project is written: {error}");
        }
        project
    }

    /// The folder of the project.
    pub fn folder(&self) -> PathBuf {
        self.root.join(self.name)
    }

    /// The folder of configuration of the user, given as a fact: the root `user`.
    pub fn user(&self) -> PathBuf {
        self.root.join("user")
    }

    /// The three folders of the user, by the name of their fact, under the folder of the test.
    fn user_folders(&self) -> [(&'static str, PathBuf); 3] {
        [
            ("os.user_config_dir", self.user()),
            ("os.user_data_dir", self.root.join("data")),
            ("os.user_cache_dir", self.root.join("cache")),
        ]
    }

    /// The arguments of a launch on this project, then `more`.
    pub fn arguments(&self, more: &[&str]) -> Vec<String> {
        let mut arguments = vec![
            String::from("--project"),
            self.folder().display().to_string(),
        ];
        arguments.extend(
            self.user_folders()
                .iter()
                .map(|(fact, folder)| format!("--fact={fact}={}", text(folder))),
        );
        arguments.extend(more.iter().map(|argument| (*argument).to_owned()));
        arguments
    }

    /// What launches a host of the kind `tool` on this project with `more`, passing `sets`.
    pub fn launching(&self, more: &[&str], sets: &'static [&'static SettingSetDecl]) -> HostLaunch {
        HostLaunch {
            kind: HostKind::Tool,
            profile: HostProfile::Headless,
            arguments: self.arguments(more),
            sets,
        }
    }

    /// A host started on this project with `more`, passing `sets`.
    pub fn launch(&self, more: &[&str], sets: &'static [&'static SettingSetDecl]) -> RunningHost {
        started(start(self.launching(more, sets)))
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _removed = std::fs::remove_dir_all(&self.root);
    }
}

/// A path as text, quoted as JSON: a value of `--fact` or `--set` read as a text.
pub fn text(path: &Path) -> String {
    serde_json::Value::from(path.display().to_string()).to_string()
}

/// The hosts share the globals of the foundation: one test at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The guard of the test that runs.
pub fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The loop of a host served on a thread of its own, until it ends: stopped and joined when
/// dropped, a test that fails included, so that the host and its hold of the waker of the
/// journal are let go.
pub struct Served {
    /// The state of the host, as its loop counts it.
    pub state: Arc<HostState>,
    /// The waker of its loop.
    pub waker: Arc<LoopWaker>,
    done: Arc<AtomicBool>,
    serving: Option<std::thread::JoinHandle<RunningHost>>,
}

impl Served {
    /// Runs the loop of `host` on a thread of its own.
    pub fn start(mut host: RunningHost) -> Self {
        let state = Arc::clone(host.state());
        let waker = Arc::clone(host.service_loop().waker());
        let done = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&done);
        let serving = std::thread::spawn(move || {
            host.service_loop()
                .run_until(&|_| stop.load(Ordering::Acquire));
            host
        });
        Self {
            state,
            waker,
            done,
            serving: Some(serving),
        }
    }

    /// Ends the loop, once, and joins its thread.
    pub fn stop(&mut self) -> Option<std::thread::Result<RunningHost>> {
        self.done.store(true, Ordering::Release);
        self.waker.wake();
        self.serving.take().map(std::thread::JoinHandle::join)
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ended = self.stop();
    }
}

/// The counts of a loop at rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestCounts {
    /// The lots run.
    pub lots: u64,
    /// The sleeps counted.
    pub sleeps: u64,
    /// The wakes given by the journal.
    pub journal_wakes: u64,
    /// The drains of the journal posted.
    pub drains_posted: u64,
}

/// What one look at a loop and at the journal reads: the four facts of a rest, and the counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestLook {
    /// The loop is parked, or about to be, nothing to do.
    pub asleep: bool,
    /// The wake of the journal is armed: no wake of this rest is on its way.
    pub armed: bool,
    /// A drain of the journal is posted and not ended.
    pub drain_on_its_way: bool,
    /// Something written waits for a drain the loop at rest must be woken for: a ring marked by a
    /// record of a thread that runs, or a request for the file
    /// (`t3dd_journal::test_support::record_waits_for_a_drain`). A ring whose thread ended is
    /// not read (`core.md` amendment 35 point 13): the end of a worker of a host stopped earlier
    /// may land at any rest.
    pub record_waits: bool,
    /// The counts of the loop.
    pub counts: RestCounts,
}

impl RestLook {
    /// Looks at the loop of `state` and at the journal.
    pub fn of(state: &HostState) -> Self {
        let armed = t3dd_journal::idle_wake_armed();
        // The arming read, then the rest: an arming of the loop seen here comes with what the
        // loop did before it.
        fence(Ordering::Acquire);
        Self {
            armed,
            asleep: state.asleep(),
            drain_on_its_way: t3dd_engine::journal_drain_on_its_way(),
            record_waits: t3dd_journal::test_support::record_waits_for_a_drain(),
            counts: RestCounts {
                lots: state.lots(),
                sleeps: state.sleeps(),
                journal_wakes: state.journal_wakes(),
                drains_posted: state.drains_posted(),
            },
        }
    }

    /// Whether the loop rests: asleep and armed, so that no wake of this rest is on its way,
    /// no drain on its way, and nothing written that waits for a drain the loop must be woken
    /// for.
    pub fn at_rest(&self) -> bool {
        self.asleep && self.armed && !self.drain_on_its_way && !self.record_waits
    }
}

/// Waits for the loop of `state` at rest, and reads its counts there: two looks in a row that
/// find it at rest and read the same facts and the same counts, so that no lot, no wake and no
/// drain went on while they were read.
pub fn counts_at_rest(state: &HostState, what: &str) -> RestCounts {
    wait_for_value(what, || {
        let first = RestLook::of(state);
        (first.at_rest() && RestLook::of(state) == first).then_some(first.counts)
    })
}

/// The channel of the records the tests write at rest.
const AT_REST: &str = "test.rest";

/// The text of the records the tests write at rest, as the file of the journal holds it.
pub const RECORD_AT_REST: &str = "a record written while the loop rests";

/// The records written at rest by the tests of the process, each at a step of its own, which
/// names it in the history.
static RECORDS_AT_REST: AtomicU64 = AtomicU64::new(0);

/// A record written at rest, and where to find it in the history.
#[derive(Clone, Copy, Debug)]
pub struct RecordAtRest {
    /// The newest number of the history before it was written.
    after: u64,
    /// Its step, its own.
    tick: TickIndex,
}

impl RecordAtRest {
    /// Writes a record on the channel of the records at rest, at the level of the errors, kept
    /// whatever the level of the channels, at a step of its own.
    pub fn write() -> Self {
        let after = t3dd_journal::newest_sequence();
        let tick = TickIndex(RECORDS_AT_REST.fetch_add(1, Ordering::Relaxed));
        let subject = RawHandle::new(0, NonZeroU32::MIN);
        t3dd_journal::journal!(
            error,
            AT_REST,
            subject = subject,
            tick = tick,
            "{}",
            RECORD_AT_REST
        );
        Self { after, tick }
    }

    /// Whether the record reached the history.
    pub fn in_history(self) -> bool {
        let filter = JournalFilter {
            channel: Some(AT_REST),
            subject: Some(SubjectFilter::Tick(self.tick)),
            ..JournalFilter::ALL
        };
        t3dd_journal::test_support::count_matching(self.after, &filter).0 > 0
    }
}

/// Writes a record while the loop of `state` rests, and waits for the wake of the journal it
/// gives. Fails when the wake does not come, saying whether the rest was taken wrongly (the
/// record is in the history: a drain on its way took it, and no wake was due) or the record is
/// lost (not in the history), with what the loop and the journal show then. Returns the counts
/// of the rest before, and the record.
pub fn a_record_wakes_the_loop_at_rest(
    state: &HostState,
    what: &str,
) -> (RestCounts, RecordAtRest) {
    let before = counts_at_rest(state, what);
    let record = RecordAtRest::write();
    let woken = look_for(|| {
        let woken = state.journal_wakes() > before.journal_wakes;
        woken.then_some(())
    });
    if woken.is_some() {
        return (before, record);
    }
    let look = RestLook::of(state);
    let case = if record.in_history() {
        "a rest taken wrongly: the record is in the history, drained without a wake"
    } else {
        "a loss: the record is not in the history"
    };
    panic!(
        "{what}: the wake of the journal does not come; {case}; then {look:?}, before {before:?}"
    );
}

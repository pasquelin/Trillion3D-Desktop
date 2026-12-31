//! The tests of the one-shot launches
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/023-core-transport-par-processus.md`
//! point 19): the program launched is this test binary in a role (`roles`), as for the transport;
//! the states awaited are conditions (a file written, a lock let go by a process that ended), never
//! durations.

use core::num::NonZeroU32;
#[cfg(unix)]
use core::sync::atomic::AtomicBool;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak, mpsc};
use std::time::{Duration, Instant};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_command::ServiceWaker;

use super::roles::{SEVEN, TRIAL_VARIABLE};
use super::{
    Outcome, TEST_WAIT_LIMIT, TrialDir, TrialWake, WakeOf, holds, looks_held, role_command,
    role_words, wait_until,
};
use crate::{RunDeadline, RunOutputs, ToolLaunch, ToolRunEnd, ToolRunId, ToolRunRefused, ToolRuns};

/// Fixed (test): the capacity of the launches of the tests.
const CAPACITY: NonZeroU32 = match NonZeroU32::new(16) {
    Some(capacity) => capacity,
    None => NonZeroU32::MIN,
};

/// Fixed (test): the launches in flight together of `one_thread_sees_every_end`.
const IN_FLIGHT: usize = 8;

/// Fixed (test): the setting of the deadline the tests name.
const DEADLINE_SETTING: &str = "trial.run_deadline_ms";

/// Fixed (test): the deadline of `stops_its_tree_at_its_deadline`. Under Unix, the test
/// makes it pass itself; under Windows, a real one, long beside the launch of a child and of its
/// grandchild.
const TREE_DEADLINE: Duration = if cfg!(unix) {
    TEST_WAIT_LIMIT
} else {
    Duration::from_secs(5)
};

/// Fixed (test): the deadline of `times_out_by_itself`: the thread of every end must
/// wake for it, with no other end to wake it.
const ALONE_DEADLINE: Duration = Duration::from_millis(500);

/// Fixed (test): how long a test looks whether the thread of every end wakes at rest.
#[cfg(unix)]
const REST_LOOK: Duration = Duration::from_millis(300);

/// Fixed (test): the value of the variable given to the child alone.
const TRIAL_VALUE: &str = "given to the child alone";

/// What the threads of a `ToolRuns` did, counted for the tests; and the lever that makes it wait
/// by a thread per launch.
#[derive(Default)]
pub(crate) struct RunsProbe {
    /// The threads of every end born.
    wait_threads: AtomicU64,
    /// The threads the runtime of `tokio` made (Windows): its pool of blocking threads among them,
    /// where the wait of a whole job would run.
    #[cfg(windows)]
    runtime_threads: AtomicU64,
    /// The threads of a launch born.
    #[cfg(unix)]
    run_threads: AtomicU64,
    /// The threads of a launch asleep.
    #[cfg(unix)]
    run_threads_asleep: AtomicU64,
    /// The returns with nothing to read of the waits of the thread of every end: no byte, no
    /// leader ready.
    #[cfg(unix)]
    quiet_rounds: AtomicU64,
    /// The launches wait by a thread per launch, as when the launcher ignores `SIGCHLD`.
    #[cfg(unix)]
    alone: AtomicBool,
    /// A second handle of the read end of the pair of the grouped wait.
    #[cfg(unix)]
    pair: Mutex<Option<std::os::unix::net::UnixStream>>,
}

impl RunsProbe {
    /// The thread of every end is born.
    pub(crate) fn wait_thread_born(&self) {
        self.wait_threads.fetch_add(1, Ordering::Relaxed);
    }

    /// The runtime of `tokio` made a thread.
    #[cfg(windows)]
    pub(crate) fn runtime_thread_born(&self) {
        self.runtime_threads.fetch_add(1, Ordering::Relaxed);
    }

    /// A thread of a launch is born.
    #[cfg(unix)]
    pub(crate) fn run_thread_born(&self) {
        self.run_threads.fetch_add(1, Ordering::Relaxed);
    }

    /// A thread of a launch falls asleep (`true`) or wakes (`false`).
    #[cfg(unix)]
    pub(crate) fn run_thread_asleep(&self, asleep: bool) {
        if asleep {
            self.run_threads_asleep.fetch_add(1, Ordering::Relaxed);
        } else {
            self.run_threads_asleep.fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// The thread of every end returned from a wait; `quiet` when nothing woke it.
    #[cfg(unix)]
    pub(crate) fn wait_round(&self, quiet: bool) {
        if quiet {
            self.quiet_rounds.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Whether the test asks the launches to wait by a thread per launch.
    #[cfg(unix)]
    pub(crate) fn alone_asked(&self) -> bool {
        self.alone.load(Ordering::Relaxed)
    }

    /// Keeps a second handle of the read end of the pair of `listener`.
    #[cfg(unix)]
    pub(crate) fn keep_pair(&self, listener: &crate::wait::grouped::EndListener) {
        *self.pair.locked() = listener.pair_read().ok();
    }
}

/// A `ToolRuns` of a trial, its wake, its folder.
struct TrialRuns {
    /// The launches, let go first.
    runs: ToolRuns,
    /// The wake of the caller.
    wake: Arc<TrialWake>,
    /// The ends taken so far.
    ended: Vec<(ToolRunId, ToolRunEnd)>,
    /// The folder of the trial, removed last.
    dir: TrialDir,
}

impl TrialRuns {
    /// Launches of capacity `capacity`.
    fn of(capacity: NonZeroU32) -> Outcome<Self> {
        let wake = Arc::new(TrialWake::default());
        Ok(Self {
            runs: ToolRuns::new(capacity, Box::new(WakeOf(Arc::clone(&wake)))),
            wake,
            ended: Vec::new(),
            dir: TrialDir::made()?,
        })
    }

    /// The launch of this test binary in the role `role`, the process named `name`.
    fn launch(&self, role: &str, name: &str) -> ToolLaunch {
        self.launch_in(role, &self.dir.0, name)
    }

    /// The launch of this test binary in the role `role`, the process named `name`, its role
    /// played in `dir`; its folder and its outputs stay in the folder of the trial.
    fn launch_in(&self, role: &str, dir: &std::path::Path, name: &str) -> ToolLaunch {
        ToolLaunch {
            program: std::env::current_exe().unwrap_or_default(),
            folder: self.dir.0.clone(),
            args: role_words(role, dir, name),
            env: Vec::new(),
            outputs: RunOutputs::Files {
                stdout: self.dir.0.join(format!("{name}.out")),
                stderr: self.dir.0.join(format!("{name}.err")),
            },
            deadline: None,
        }
    }

    /// Starts `role` as `name`.
    fn start(&self, role: &str, name: &str) -> Outcome<ToolRunId> {
        Ok(self.runs.start(self.launch(role, name))?)
    }

    /// Starts `role` as `name` in a folder of its own under the folder of the trial, where its
    /// grandchild marks itself: that folder.
    #[cfg(windows)]
    fn start_apart(&self, role: &str, name: &str) -> Outcome<(ToolRunId, std::path::PathBuf)> {
        let apart = self.dir.0.join(name);
        std::fs::create_dir_all(&apart)?;
        Ok((self.runs.start(self.launch_in(role, &apart, name))?, apart))
    }

    /// Waits for the end of `run`, taking the ends after each wake.
    fn end_of(&mut self, run: ToolRunId) -> Outcome<ToolRunEnd> {
        let deadline = Instant::now() + TEST_WAIT_LIMIT;
        loop {
            let seen = self.wake.count();
            self.runs.take_ended(&mut self.ended);
            if let Some(at) = self.ended.iter().position(|(id, _)| *id == run) {
                return Ok(self.ended.swap_remove(at).1);
            }
            if !self.wake.wait_past(seen, deadline) {
                return Err(format!("no end of {run} before the limit of the test").into());
            }
        }
    }

    /// The probe of the launches.
    fn probe(&self) -> &RunsProbe {
        &self.runs.shared.probe
    }
}

/// Whether `end` is a normal end of status `code`.
fn exited_with(end: &ToolRunEnd, code: i32) -> bool {
    matches!(end, ToolRunEnd::Exited { status } if status.code() == Some(code))
}

#[test]
fn tool_runs_start_and_end_without_polling() -> Outcome {
    let mut trial = TrialRuns::of(CAPACITY)?;
    let run = trial.start("hold", "child")?;
    trial.dir.ready("child")?;
    // At rest, a launch in flight without a deadline: the thread of every end sleeps; a wake by
    // another end of the process (a byte of `SIGCHLD`) is no poll, a return with nothing is.
    // Under Windows, the wait is the one of the system, on the handle of the leader.
    // An absence is seen only over a window of time: the one duration this test waits, as the
    // transport's own tests do (`QUIET_LOOK`); every state awaited elsewhere is a condition.
    #[cfg(unix)]
    {
        let quiet = trial.probe().quiet_rounds.load(Ordering::Relaxed);
        std::thread::sleep(REST_LOOK);
        assert_eq!(trial.probe().quiet_rounds.load(Ordering::Relaxed), quiet);
    }
    trial.runs.cancel(run);
    assert_eq!(trial.end_of(run)?, ToolRunEnd::Cancelled);
    trial.dir.ended("child")?;
    let run = trial.start("exit7", "seven")?;
    assert!(exited_with(&trial.end_of(run)?, SEVEN));
    Ok(())
}

#[test]
fn immediately_ending_child_is_seen() -> Outcome {
    let mut trial = TrialRuns::of(CAPACITY)?;
    for index in 0..IN_FLIGHT {
        let run = trial.start("exit7", &format!("seven{index}"))?;
        assert!(exited_with(&trial.end_of(run)?, SEVEN));
    }
    Ok(())
}

/// A tool run of `role` under the deadline `after`.
fn started_due(trial: &TrialRuns, role: &str, after: Duration) -> Outcome<ToolRunId> {
    let mut launch = trial.launch(role, "child");
    launch.deadline = Some(RunDeadline {
        after,
        setting: DEADLINE_SETTING,
    });
    Ok(trial.runs.start(launch)?)
}

/// The deadline passes once the child and its grandchild are there, so that no speed of the machine
/// changes what the test sees: both are stopped, and the end names the setting.
#[track_caller]
fn stops_its_tree_at_its_deadline(trial: &mut TrialRuns) -> Outcome {
    let run = started_due(trial, "hang", TREE_DEADLINE)?;
    trial.dir.ready("child")?;
    trial.dir.ready("grandchild")?;
    #[cfg(unix)]
    trial.runs.pass_deadlines();
    let end = trial.end_of(run)?;
    assert!(
        matches!(end, ToolRunEnd::TimedOut { setting, .. } if setting == DEADLINE_SETTING),
        "{end:?}"
    );
    trial.dir.ended("child")?;
    trial.dir.ended("grandchild")
}

#[test]
fn tool_run_past_its_deadline_stops_its_tree() -> Outcome {
    stops_its_tree_at_its_deadline(&mut TrialRuns::of(CAPACITY)?)
}

/// The clock of the machine: a tool run ends timed out by itself, never before its deadline.
#[track_caller]
fn times_out_by_itself(trial: &mut TrialRuns) -> Outcome {
    let run = started_due(trial, "hold", ALONE_DEADLINE)?;
    let end = trial.end_of(run)?;
    assert!(
        matches!(end, ToolRunEnd::TimedOut { waited_ms, setting }
            if setting == DEADLINE_SETTING && u128::from(waited_ms) >= ALONE_DEADLINE.as_millis()),
        "{end:?}"
    );
    trial.dir.ended("child")
}

#[test]
fn launch_past_its_deadline_times_out() -> Outcome {
    times_out_by_itself(&mut TrialRuns::of(CAPACITY)?)
}

#[test]
fn tool_runs_past_capacity_answer_busy() -> Outcome {
    let mut trial = TrialRuns::of(NonZeroU32::MIN)?;
    let first = trial.start("hold", "child")?;
    assert_eq!(
        trial.runs.start(trial.launch("hold", "second")),
        Err(ToolRunRefused::Busy { in_flight: 1 })
    );
    trial.runs.cancel(first);
    assert_eq!(trial.end_of(first)?, ToolRunEnd::Cancelled);
    let run = trial.start("exit7", "after")?;
    assert!(exited_with(&trial.end_of(run)?, SEVEN));
    Ok(())
}

#[test]
fn tool_run_env_reaches_the_child_only() -> Outcome {
    let mut trial = TrialRuns::of(CAPACITY)?;
    let mut launch = trial.launch("env", "child");
    launch.env = vec![(TRIAL_VARIABLE.into(), TRIAL_VALUE.into())];
    let run = trial.runs.start(launch)?;
    assert!(exited_with(&trial.end_of(run)?, 0));
    assert_eq!(
        std::fs::read_to_string(trial.dir.0.join("child.env"))?,
        TRIAL_VALUE
    );
    assert!(std::env::var_os(TRIAL_VARIABLE).is_none());
    Ok(())
}

#[test]
fn dropping_tool_runs_leaves_no_process() -> Outcome {
    let trial = TrialRuns::of(CAPACITY)?;
    trial.start("hang", "child")?;
    trial.dir.ready("child")?;
    trial.dir.ready("grandchild")?;
    let TrialRuns { runs, dir, .. } = trial;
    drop(runs);
    let lock = |name: &str| dir.0.join(format!("{name}.lock"));
    assert!(
        !holds(&lock("child")),
        "the leader is reaped at the destruction"
    );
    wait_until("the grandchild ended", || !holds(&lock("grandchild")))?;
    Ok(())
}

/// A wake that holds the last handle of the launches it wakes for: it takes a handle, says so,
/// waits until the test has let go of its own, then lets go of the last, and says whether that
/// destruction went to its end.
struct LastHandle {
    /// The launches, once they are made.
    runs: Arc<OnceLock<Weak<ToolRuns>>>,
    /// Told once the wake holds its handle.
    held: mpsc::Sender<()>,
    /// Told once the test let go of its own.
    alone: Mutex<mpsc::Receiver<()>>,
    /// Told whether the destruction returned without a panic, and whether the program in flight
    /// still lived then.
    closed: mpsc::Sender<(bool, bool)>,
    /// The lock the program in flight holds while it lives.
    lock: std::path::PathBuf,
}

impl ServiceWaker for LastHandle {
    fn wake(&self) {
        let Some(runs) = self.runs.get().and_then(Weak::upgrade) else {
            return;
        };
        // A test that gave up listens no more.
        let _told = self.held.send(());
        let _alone = self.alone.locked().recv_timeout(TEST_WAIT_LIMIT);
        let dropped = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| drop(runs)));
        let _told = self.closed.send((dropped.is_ok(), holds(&self.lock)));
    }
}

/// The last handle let go by a wake, on the thread of every end itself: the destruction returns,
/// and the launches in flight are stopped all the same.
#[test]
fn a_wake_may_let_go_of_the_last_handle() -> Outcome {
    let trial = TrialRuns::of(CAPACITY)?;
    let made = Arc::new(OnceLock::new());
    let (held, is_held) = mpsc::channel();
    let (let_go, alone) = mpsc::channel();
    let (closed, is_closed) = mpsc::channel();
    let runs = Arc::new(ToolRuns::new(
        CAPACITY,
        Box::new(LastHandle {
            runs: Arc::clone(&made),
            held,
            alone: Mutex::new(alone),
            closed,
            lock: trial.dir.0.join("child.lock"),
        }),
    ));
    let _first = made.set(Arc::downgrade(&runs));
    runs.start(trial.launch("hold", "child"))?;
    trial.dir.ready("child")?;
    runs.start(trial.launch("exit7", "seven"))?;
    is_held.recv_timeout(TEST_WAIT_LIMIT)?;
    drop(runs);
    let_go.send(())?;
    let (returned, lived) = is_closed.recv_timeout(TEST_WAIT_LIMIT)?;
    assert!(
        returned,
        "the destruction on the thread of every end panicked"
    );
    // Under Windows, the program is asked to stop, and ends once the wake returned.
    assert!(!cfg!(unix) || !lived, "a program outlives the destruction");
    trial.dir.ended("child")
}

#[test]
fn grandchild_left_after_a_normal_end_is_stopped() -> Outcome {
    let mut trial = TrialRuns::of(CAPACITY)?;
    let run = trial.start("leave_grandchild", "child")?;
    assert!(exited_with(&trial.end_of(run)?, 0));
    trial.dir.ended("grandchild")?;
    assert!(!trial.dir.lives("grandchild"));
    Ok(())
}

/// The look at the lock of a process of the trials (`holds`) never reads held a lock no
/// process holds, even when another process keeps a copy of the descriptor of an earlier look:
/// a launch by another thread of the program keeps that copy until its exec, and a look that
/// took the lock alone would leave it held that long. The test makes the copy certain, never a
/// matter of timing: the earlier look stays open, a child keeps its descriptor as its standard
/// input for its whole life, then the next look runs.
#[test]
fn a_free_lock_never_reads_held() -> Outcome {
    let dir = TrialDir::made()?;
    let earlier = std::fs::File::create(dir.0.join("free.lock"))?;
    assert!(!looks_held(&earlier), "no process holds the lock");
    let mut keeper = role_command("hold", &dir.0, "keeper")?
        .stdin(earlier)
        .stderr(std::process::Stdio::null())
        .spawn()?;
    let next = dir.ready("keeper").map(|()| dir.lives("free"));
    let _stopped = keeper.kill();
    let _ended = keeper.wait();
    assert!(
        !next?,
        "a free lock read held while a child keeps the descriptor of an earlier look"
    );
    Ok(())
}

#[test]
fn one_thread_sees_every_end() -> Outcome {
    let mut trial = TrialRuns::of(CAPACITY)?;
    let mut runs = Vec::new();
    for index in 0..IN_FLIGHT {
        let name = format!("child{index}");
        runs.push((trial.start("hold", &name)?, name));
    }
    for (_, name) in &runs {
        trial.dir.ready(name)?;
    }
    assert_eq!(trial.probe().wait_threads.load(Ordering::Relaxed), 1);
    #[cfg(unix)]
    assert_eq!(trial.probe().run_threads.load(Ordering::Relaxed), 0);
    for (run, _) in &runs {
        trial.runs.cancel(*run);
    }
    for (run, name) in &runs {
        assert_eq!(trial.end_of(*run)?, ToolRunEnd::Cancelled);
        trial.dir.ended(name)?;
    }
    assert_eq!(trial.probe().wait_threads.load(Ordering::Relaxed), 1);
    Ok(())
}

#[cfg(unix)]
#[test]
fn ask_stop_reaches_the_whole_group() -> Outcome {
    use std::os::unix::process::ExitStatusExt;
    let mut trial = TrialRuns::of(CAPACITY)?;
    let run = trial.start("hang", "child")?;
    trial.dir.ready("child")?;
    trial.dir.ready("grandchild")?;
    assert!(trial.runs.ask_stop(run, crate::StopAsk::Terminate));
    trial.dir.ended("grandchild")?;
    let end = trial.end_of(run)?;
    assert!(
        matches!(&end, ToolRunEnd::Exited { status }
            if status.signal() == Some(rustix::process::Signal::TERM.as_raw())),
        "{end:?}"
    );
    assert!(
        !trial.runs.ask_stop(run, crate::StopAsk::Terminate),
        "an ended launch is left"
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn ignored_sigchld_falls_back_to_a_thread_per_run() -> Outcome {
    let mut trial = TrialRuns::of(CAPACITY)?;
    trial.probe().alone.store(true, Ordering::Relaxed);
    let first = trial.start("hold", "first")?;
    let second = trial.start("hold", "second")?;
    trial.dir.ready("first")?;
    trial.dir.ready("second")?;
    assert_eq!(trial.probe().run_threads.load(Ordering::Relaxed), 2);
    trial.runs.cancel(first);
    trial.runs.cancel(second);
    assert_eq!(trial.end_of(first)?, ToolRunEnd::Cancelled);
    assert_eq!(trial.end_of(second)?, ToolRunEnd::Cancelled);
    wait_until("both threads of a launch asleep", || {
        trial.probe().run_threads_asleep.load(Ordering::Relaxed) == 2
    })?;
    // A thread asleep takes the next launch: none is born.
    let run = trial.start("exit7", "seven")?;
    assert!(exited_with(&trial.end_of(run)?, SEVEN));
    assert_eq!(trial.probe().run_threads.load(Ordering::Relaxed), 2);
    assert_eq!(trial.probe().wait_threads.load(Ordering::Relaxed), 1);
    Ok(())
}

/// Fixed (test): the variable that makes the test binary the launcher that ignores `SIGCHLD`.
#[cfg(unix)]
const IGNORING_LAUNCHER: &str = "T3DD_TRIAL_IGNORES_SIGCHLD";

/// Fixed (test): the path of `a_launcher_ignoring_sigchld_says_the_end_unread`, as the harness
/// names it.
#[cfg(unix)]
const IGNORING_TEST: &str = "tests::runs::a_launcher_ignoring_sigchld_says_the_end_unread";

/// Fixed (test): the shell that launches the test binary with `SIGCHLD` ignored: `trap ''` makes
/// the signal ignored by the shell and by the program it runs (`bash`, documented so; the `sh` of
/// some systems does not pass `SIGCHLD` ignored on), and `exec` runs the test binary in its place.
#[cfg(unix)]
const IGNORING_SHELL: [&str; 3] = ["bash", "-c", r#"trap '' CHLD; exec "$0" "$@""#];

#[cfg(unix)]
#[test]
fn a_launcher_ignoring_sigchld_says_the_end_unread() -> Outcome {
    if std::env::var_os(IGNORING_LAUNCHER).is_some() {
        return launches_with_sigchld_ignored();
    }
    // The test binary launched again, `SIGCHLD` truly ignored, as a launcher would: no other test
    // of this process sees it.
    let [shell, flag, script] = IGNORING_SHELL;
    let output = std::process::Command::new(shell)
        .args([flag, script])
        .arg(std::env::current_exe()?)
        .args([IGNORING_TEST, "--exact", "--nocapture", "--test-threads=1"])
        .env(IGNORING_LAUNCHER, "1")
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| {
            format!(
                "`{shell}` could not be run ({error}): this test needs it to launch the test \
                 binary with SIGCHLD ignored; install it, or play the case by hand: \
                 {IGNORING_LAUNCHER}=1 {shell} {flag} \"{script}\" <test binary> {IGNORING_TEST} \
                 --exact"
            )
        })?;
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "the launcher that ignores SIGCHLD: {said}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    // The name of the test is written by hand: a renaming would run no test, and pass.
    assert!(
        said.contains("test result: ok. 1 passed"),
        "the launcher that ignores SIGCHLD ran no test named {IGNORING_TEST}: {said}"
    );
    Ok(())
}

/// The side of the launcher that ignores `SIGCHLD`: a launch that ends by itself ends
/// `NotLaunched`, its reason saying the launcher ignores `SIGCHLD`, without blocking; a cancel
/// still stops the whole tree, a deadline too.
#[cfg(unix)]
fn launches_with_sigchld_ignored() -> Outcome {
    if !t3dd_unix_signal_disposition::is_ignored(signal_hook::consts::SIGCHLD)? {
        return Err(format!(
            "`{}` did not pass SIGCHLD ignored to the test binary, so the case is not played: \
             run this test where `{}` passes a signal ignored by `trap ''` on to the program it \
             runs (bash does, as documented)",
            IGNORING_SHELL[0], IGNORING_SHELL[0]
        )
        .into());
    }
    let mut trial = TrialRuns::of(CAPACITY)?;
    let run = trial.start("exit7", "seven")?;
    let end = trial.end_of(run)?;
    // Linux reaps a child of a process that ignores `SIGCHLD` itself, as it ends: its end is
    // never read, and said so. Apple's systems do so only for a process that asked it by a call
    // of its own, not for one that came ignoring it through `exec`, the case of a launcher: the
    // end is read. Another system may do either; neither blocks.
    #[cfg(not(target_vendor = "apple"))]
    let said_unread = matches!(&end, ToolRunEnd::NotLaunched { reason }
            if reason.contains(crate::runs::LAUNCHER_IGNORES_SIGCHLD));
    #[cfg(any(target_os = "linux", target_os = "android"))]
    assert!(said_unread, "{end:?}");
    #[cfg(target_vendor = "apple")]
    assert!(exited_with(&end, SEVEN), "{end:?}");
    #[cfg(not(any(target_os = "linux", target_os = "android", target_vendor = "apple")))]
    assert!(said_unread || exited_with(&end, SEVEN), "{end:?}");
    assert!(trial.probe().run_threads.load(Ordering::Relaxed) >= 1);
    let held = trial.start("hold", "held")?;
    trial.dir.ready("held")?;
    trial.runs.cancel(held);
    assert_eq!(trial.end_of(held)?, ToolRunEnd::Cancelled);
    trial.dir.ended("held")?;
    stops_its_tree_at_its_deadline(&mut trial)
}

#[cfg(unix)]
#[test]
fn alone_launches_never_wait_for_each_other() -> Outcome {
    let mut trial = TrialRuns::of(CAPACITY)?;
    trial.probe().alone.store(true, Ordering::Relaxed);
    let run = trial.start("exit7", "warm")?;
    assert!(exited_with(&trial.end_of(run)?, SEVEN));
    wait_until("the thread of a launch asleep", || {
        trial.probe().run_threads_asleep.load(Ordering::Relaxed) == 1
    })?;
    // Two launches in a row, one thread asleep: the second is not left behind the first.
    let held = trial.start("hold", "held")?;
    trial.dir.ready("held")?;
    let quick = trial.start("exit7", "quick")?;
    assert!(exited_with(&trial.end_of(quick)?, SEVEN));
    assert!(trial.dir.lives("held"));
    trial.runs.cancel(held);
    assert_eq!(trial.end_of(held)?, ToolRunEnd::Cancelled);
    Ok(())
}

#[cfg(unix)]
#[test]
fn alone_launch_past_its_deadline_times_out() -> Outcome {
    let mut trial = TrialRuns::of(CAPACITY)?;
    trial.probe().alone.store(true, Ordering::Relaxed);
    times_out_by_itself(&mut trial)
}

#[cfg(unix)]
#[test]
fn deadline_heap_gives_the_nearest_and_lets_any_go() {
    use crate::runs::Deadlines;
    let start = Instant::now();
    let at = |rank: u64| start + Duration::from_millis(rank);
    let mut deadlines = Deadlines::default();
    // Places 0 to 7, the latest first: place 7 is the nearest.
    for place in 0..8_u32 {
        deadlines.insert(place, at(u64::from(8 - place)));
    }
    assert_eq!(deadlines.nearest(), Some((at(1), 7)));
    deadlines.remove(7);
    assert_eq!(deadlines.nearest(), Some((at(2), 6)));
    // A place deep in the heap leaves it, a place given a new deadline keeps one entry.
    deadlines.remove(3);
    deadlines.insert(6, at(100));
    deadlines.remove(42);
    let mut order = Vec::new();
    while let Some((when, place)) = deadlines.nearest() {
        order.push((when, place));
        deadlines.remove(place);
    }
    assert_eq!(
        order,
        vec![
            (at(3), 5),
            (at(4), 4),
            (at(6), 2),
            (at(7), 1),
            (at(8), 0),
            (at(100), 6),
        ]
    );
}

#[test]
fn refused_launch_removes_its_output_files() -> Outcome {
    let mut trial = TrialRuns::of(CAPACITY)?;
    let mut launch = trial.launch("exit7", "missing");
    launch.program = trial.dir.0.join("no-such-program");
    let run = trial.runs.start(launch)?;
    assert!(matches!(trial.end_of(run)?, ToolRunEnd::NotLaunched { .. }));
    assert!(!trial.dir.0.join("missing.out").exists());
    assert!(!trial.dir.0.join("missing.err").exists());
    // One path for both streams is refused, nothing made.
    let mut launch = trial.launch("exit7", "same");
    let one = trial.dir.0.join("same.both");
    launch.outputs = RunOutputs::Files {
        stdout: one.clone(),
        stderr: one.clone(),
    };
    let run = trial.runs.start(launch)?;
    assert!(matches!(trial.end_of(run)?, ToolRunEnd::NotLaunched { .. }));
    assert!(!one.exists());
    Ok(())
}

#[cfg(all(unix, not(target_os = "linux")))]
#[test]
fn dropping_tool_runs_unregisters_sigchld() -> Outcome {
    use std::io::Read;
    let mut trial = TrialRuns::of(CAPACITY)?;
    let run = trial.start("exit7", "seven")?;
    assert!(exited_with(&trial.end_of(run)?, SEVEN));
    let mut pair = trial
        .probe()
        .pair
        .locked()
        .take()
        .ok_or("the pair of the grouped wait was not kept")?;
    drop(trial);
    // Every write end closed, that of the handler on `SIGCHLD` among them: the pair reads its end.
    let mut byte = [0_u8; 1];
    let mut failed = None;
    let mut reads_its_end = || {
        loop {
            match pair.read(&mut byte) {
                Ok(0) => return true,
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return false,
                Err(error) => {
                    failed = Some(error);
                    return true;
                }
            }
        }
    };
    // On Apple's systems a child that another test launches in the instant the pair is made
    // inherits it (no socket pair is made closed on launch at once there), and holds it until it
    // ends: the end is awaited, at most the limit of the tests. Elsewhere, the pair is made closed
    // on launch: it reads its end at once.
    #[cfg(target_vendor = "apple")]
    let closed = wait_until(
        "the pair of the grouped wait reads its end",
        &mut reads_its_end,
    )
    .is_ok();
    #[cfg(not(target_vendor = "apple"))]
    let closed = reads_its_end();
    if !closed {
        return Err("a write end of the pair is still open: SIGCHLD still holds it".into());
    }
    failed.map_or(Ok(()), |error| Err(error.into()))
}

#[cfg(any(
    target_os = "ios",
    target_os = "tvos",
    target_os = "watchos",
    target_os = "visionos"
))]
#[test]
fn ios_says_no_program_is_launched() -> Outcome {
    let mut trial = TrialRuns::of(CAPACITY)?;
    let run = trial.start("exit7", "seven")?;
    assert_eq!(
        trial.end_of(run)?,
        ToolRunEnd::NotLaunched {
            reason: "platform_launches_no_program".to_owned()
        }
    );
    Ok(())
}

#[cfg(windows)]
#[test]
fn windows_end_waits_the_leader_then_ends_the_job() -> Outcome {
    let mut trial = TrialRuns::of(CAPACITY)?;
    let mut runs = Vec::new();
    for index in 0..IN_FLIGHT {
        runs.push(trial.start_apart("leave_grandchild", &format!("child{index}"))?);
    }
    for (run, _) in &runs {
        assert!(exited_with(&trial.end_of(*run)?, 0));
    }
    // Each grandchild, left by a leader that ended normally, is stopped with its job.
    for (_, apart) in &runs {
        let lock = apart.join("grandchild.lock");
        wait_until("a grandchild ended", || !holds(&lock))?;
    }
    assert_eq!(trial.probe().wait_threads.load(Ordering::Relaxed), 1);
    // No thread was born for the eight ends: the wait of the whole job (`process-wrap` waits for
    // it in the pool of blocking threads of the runtime) is never called, the leader alone is
    // awaited, by the wait of the system.
    assert_eq!(trial.probe().runtime_threads.load(Ordering::Relaxed), 0);
    Ok(())
}

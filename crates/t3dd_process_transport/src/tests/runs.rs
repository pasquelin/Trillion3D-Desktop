//! The tests of the one-shot launches (docs/design/core.md, amendment 90, point 12): the program
//! launched is this test binary in a role (`roles`), as for the transport; the states awaited are
//! conditions (a file written, a lock let go by a process that ended), never durations.

use core::num::NonZeroU32;
#[cfg(unix)]
use core::sync::atomic::AtomicBool;
use core::sync::atomic::{AtomicU64, Ordering};
use std::ffi::OsString;
use std::sync::Arc;
#[cfg(unix)]
use std::sync::Mutex;
use std::time::{Duration, Instant};

use t3dd_command::grammar::{ARGS_OPTION, CALL_ENTRY};

use super::roles::{SEVEN, TRIAL_COMMAND, TRIAL_VARIABLE, args_of, lead};
use super::{Outcome, TEST_WAIT_LIMIT, TrialDir, TrialWake, WakeOf, holds, wait_until};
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

/// Fixed (test): the deadline of `tool_run_past_its_deadline_stops_its_tree`, long beside the
/// launch of a child and of its grandchild.
const SHORT_DEADLINE: Duration = Duration::from_secs(5);

/// Fixed (test): the deadline of `alone_launch_past_its_deadline_times_out`: the thread of every
/// end must wake for it, with no other end to wake it.
#[cfg(unix)]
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
        *super::locked(&self.pair) = listener.pair_read().ok();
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
        let mut args: Vec<OsString> = lead("plain");
        args.extend([CALL_ENTRY, TRIAL_COMMAND, ARGS_OPTION].map(OsString::from));
        args.push(args_of(role, &self.dir.0, name).into());
        ToolLaunch {
            program: std::env::current_exe().unwrap_or_default(),
            folder: self.dir.0.clone(),
            args,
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
        let mut launch = self.launch(role, name);
        if let Some(last) = launch.args.last_mut() {
            *last = args_of(role, &apart, name).into();
        }
        Ok((self.runs.start(launch)?, apart))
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

    /// Waits until the process `name` is ready.
    fn ready(&self, name: &str) -> Outcome {
        let ready = self.dir.0.join(format!("{name}.ready"));
        wait_until(&format!("{name} is ready"), || ready.exists())
    }

    /// Whether the process `name` lives: its lock held.
    fn lives(&self, name: &str) -> bool {
        holds(&self.dir.0.join(format!("{name}.lock")))
    }

    /// Waits until the process `name` ended: its lock let go.
    fn ended(&self, name: &str) -> Outcome {
        let lock = self.dir.0.join(format!("{name}.lock"));
        wait_until(&format!("{name} ended"), || !holds(&lock))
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
    trial.ready("child")?;
    // At rest, a launch in flight without a deadline: the thread of every end sleeps; a wake by
    // another end of the process (a byte of `SIGCHLD`) is no poll, a return with nothing is.
    // Under Windows, the wait is the one of the system, on the handle of the leader.
    #[cfg(unix)]
    {
        let quiet = trial.probe().quiet_rounds.load(Ordering::Relaxed);
        std::thread::sleep(REST_LOOK);
        assert_eq!(trial.probe().quiet_rounds.load(Ordering::Relaxed), quiet);
    }
    trial.runs.cancel(run);
    assert_eq!(trial.end_of(run)?, ToolRunEnd::Cancelled);
    trial.ended("child")?;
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

#[test]
fn tool_run_past_its_deadline_stops_its_tree() -> Outcome {
    let mut trial = TrialRuns::of(CAPACITY)?;
    let mut launch = trial.launch("hang", "child");
    launch.deadline = Some(RunDeadline {
        after: SHORT_DEADLINE,
        setting: DEADLINE_SETTING,
    });
    let run = trial.runs.start(launch)?;
    let end = trial.end_of(run)?;
    assert!(
        matches!(end, ToolRunEnd::TimedOut { waited_ms, setting }
            if setting == DEADLINE_SETTING
                && u128::from(waited_ms) >= SHORT_DEADLINE.as_millis()),
        "{end:?}"
    );
    trial.ended("child")?;
    trial.ended("grandchild")?;
    Ok(())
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
    trial.ready("child")?;
    trial.ready("grandchild")?;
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

#[test]
fn grandchild_left_after_a_normal_end_is_stopped() -> Outcome {
    let mut trial = TrialRuns::of(CAPACITY)?;
    let run = trial.start("leave_grandchild", "child")?;
    assert!(exited_with(&trial.end_of(run)?, 0));
    trial.ended("grandchild")?;
    assert!(!trial.lives("grandchild"));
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
        trial.ready(name)?;
    }
    assert_eq!(trial.probe().wait_threads.load(Ordering::Relaxed), 1);
    #[cfg(unix)]
    assert_eq!(trial.probe().run_threads.load(Ordering::Relaxed), 0);
    for (run, _) in &runs {
        trial.runs.cancel(*run);
    }
    for (run, name) in &runs {
        assert_eq!(trial.end_of(*run)?, ToolRunEnd::Cancelled);
        trial.ended(name)?;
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
    trial.ready("child")?;
    trial.ready("grandchild")?;
    assert!(trial.runs.ask_stop(run, crate::StopAsk::Terminate));
    trial.ended("grandchild")?;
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
    trial.ready("first")?;
    trial.ready("second")?;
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
    trial.ready("held")?;
    let quick = trial.start("exit7", "quick")?;
    assert!(exited_with(&trial.end_of(quick)?, SEVEN));
    assert!(trial.lives("held"));
    trial.runs.cancel(held);
    assert_eq!(trial.end_of(held)?, ToolRunEnd::Cancelled);
    Ok(())
}

#[cfg(unix)]
#[test]
fn alone_launch_past_its_deadline_times_out() -> Outcome {
    let mut trial = TrialRuns::of(CAPACITY)?;
    trial.probe().alone.store(true, Ordering::Relaxed);
    let mut launch = trial.launch("hang", "child");
    launch.deadline = Some(RunDeadline {
        after: ALONE_DEADLINE,
        setting: DEADLINE_SETTING,
    });
    let run = trial.runs.start(launch)?;
    let end = trial.end_of(run)?;
    assert!(
        matches!(end, ToolRunEnd::TimedOut { waited_ms, setting }
            if setting == DEADLINE_SETTING && u128::from(waited_ms) >= ALONE_DEADLINE.as_millis()),
        "{end:?}"
    );
    trial.ended("child")?;
    trial.ended("grandchild")?;
    Ok(())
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
    let mut pair = super::locked(&trial.probe().pair)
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
    Ok(())
}

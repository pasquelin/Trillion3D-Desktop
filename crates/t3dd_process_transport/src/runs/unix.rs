//! The one-shot launches under Unix (docs/design/core.md, amendment 90, point 8): each launch in a
//! group of its own (`TreeHeld`, the tree of the transport), its end seen by the one thread
//! `tool-runs-wait` through the grouped wait (`crate::wait::grouped`), or, when the launcher
//! ignores `SIGCHLD` or Linux gives no descriptor of a process, by a thread per launch
//! (`tool-runs-wait-N`, kept asleep between two launches). The thread of `tool-runs-wait` holds
//! the deadlines, stops the trees, sends the last signal to the group at each end of a leader,
//! reaps it, keeps the end and wakes the caller.

use std::collections::VecDeque;
use std::io;
use std::process::Command;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal};

use super::{
    RunDeadline, Shared, StopAsk, Table, ToolRunEnd, ToolRunId, WAIT_THREAD, launch_refused,
};
use crate::locked;
use crate::tree::TreeHeld;
use crate::wait::grouped::{self, EndListener, EndSignals, EndWay, Watch};

/// Fixed (format): the start of the name of a thread of a launch, followed by its number.
const RUN_THREAD: &str = "tool-runs-wait-";

/// A launch in flight.
pub(crate) struct Run {
    /// Its tree, held until its reaping.
    tree: TreeHeld,
    /// When it started.
    started: Instant,
    /// Its deadline, and when it passes.
    deadline: Option<(Instant, RunDeadline)>,
    /// How it ends once its leader ends, when it was stopped: `TimedOut` or `Cancelled`.
    stopped: Option<ToolRunEnd>,
    /// The watch of the grouped wait; none for a launch watched by a thread of its own.
    watch: Option<Watch>,
    /// What the thread of its own said of the end of its leader.
    alone_end: Option<io::Result<()>>,
}

/// The waiting side under Unix, born at the first launch.
#[derive(Default)]
pub(crate) struct Backend {
    /// The thread and what the callers share with it, once born.
    born: Mutex<Option<Born>>,
}

/// What is born at the first launch.
struct Born {
    /// The nudge, the way and the `epoll` of the grouped wait.
    signals: Arc<EndSignals>,
    /// The threads of a launch, which the thread of every end joins.
    alone: Arc<Alone>,
    /// The thread of every end.
    thread: JoinHandle<()>,
}

/// The threads of a launch: the leaders to wait for, and the threads asleep.
#[derive(Default)]
struct Alone {
    /// The leaders handed and not waited for yet, with their launches.
    state: Mutex<AloneState>,
    /// Woken when a leader is handed, or at the destruction.
    handed: Condvar,
}

/// The state of the threads of a launch.
#[derive(Default)]
struct AloneState {
    /// The leaders to wait for.
    queue: VecDeque<(ToolRunId, Pid)>,
    /// The threads asleep.
    idle: usize,
    /// The threads born, joined at the destruction.
    threads: Vec<JoinHandle<()>>,
    /// The destruction started.
    closing: bool,
}

impl Backend {
    /// Launches `command` for `run`, in a group of its own; the thread of every end born first.
    pub(crate) fn start(
        &self,
        shared: &Arc<Shared>,
        run: ToolRunId,
        command: Command,
        deadline: Option<RunDeadline>,
    ) {
        let program = command.get_program().to_owned();
        let born = {
            let mut born = locked(&self.born);
            match &mut *born {
                Some(born) => Ok((Arc::clone(&born.signals), Arc::clone(&born.alone))),
                None => bear(shared).map(|new| {
                    let new = born.insert(new);
                    (Arc::clone(&new.signals), Arc::clone(&new.alone))
                }),
            }
        };
        let (signals, alone) = match born {
            Ok(born) => born,
            Err(error) => {
                shared.end_now(run, ToolRunEnd::wait_not_made(&error));
                return;
            }
        };
        let tree = match TreeHeld::launch_alone(command) {
            Ok(tree) => tree,
            Err(error) => {
                shared.end_now(
                    run,
                    ToolRunEnd::NotLaunched {
                        reason: launch_refused(&program, &error),
                    },
                );
                return;
            }
        };
        let leader = tree.leader();
        let watch = match signals.way() {
            EndWay::Grouped => match signals.watch(run.raw().index(), leader) {
                Ok(watch) => Some(watch),
                Err(error) => {
                    said_alone_once(&error);
                    None
                }
            },
            EndWay::ThreadPerRun => None,
        };
        let alone_wait = watch.is_none();
        let started = Instant::now();
        locked(&shared.table).hold(
            run,
            Run {
                tree,
                started,
                deadline: deadline.map(|deadline| (started + deadline.after, deadline)),
                stopped: None,
                watch,
                alone_end: None,
            },
        );
        if alone_wait {
            hand_alone(shared, &alone, &signals, run, leader);
        }
        // Written after the launch is in the table: an end that came before is looked at.
        signals.nudge();
    }

    /// Sends `ask` to the whole group of `run`, while its leader is not reaped.
    pub(crate) fn ask_stop(&self, shared: &Shared, run: ToolRunId, ask: StopAsk) -> bool {
        let signal = match ask {
            StopAsk::Interrupt => Signal::INT,
            StopAsk::Terminate => Signal::TERM,
            StopAsk::Hangup => Signal::HUP,
        };
        locked(&shared.table)
            .run_mut(run)
            .is_some_and(|live| live.tree.signal_group(signal))
    }

    /// Stops the whole tree of `run`; its end, `Cancelled`, comes with the end of its leader.
    pub(crate) fn cancel(&self, shared: &Shared, run: ToolRunId) {
        let mut table = locked(&shared.table);
        if let Some(live) = table.run_mut(run) {
            live.tree.stop_whole();
            live.stopped.get_or_insert(ToolRunEnd::Cancelled);
        }
    }

    /// Joins the thread of every end, which stops and reaps every tree, takes back what it put on
    /// `SIGCHLD`, and joins the threads of a launch.
    pub(crate) fn close(&self, _shared: &Shared) {
        let born = locked(&self.born).take();
        if let Some(born) = born {
            born.signals.nudge();
            // A thread that fell has stopped nothing: the trees are stopped by the destruction of
            // the table, with the last handle of what it shares.
            let _joined = born.thread.join();
        }
    }
}

/// Bears the thread of every end, with the grouped wait: the disposition of `SIGCHLD` read first,
/// so that nothing is put on it when the launcher ignores it.
fn bear(shared: &Arc<Shared>) -> io::Result<Born> {
    let sigchld_ignored =
        t3dd_unix_signal_disposition::is_ignored(signal_hook::consts::SIGCHLD).unwrap_or(true);
    #[cfg(test)]
    let sigchld_ignored = sigchld_ignored || shared.probe.alone_asked();
    let (signals, listener) = grouped::open(sigchld_ignored)?;
    #[cfg(test)]
    shared.probe.keep_pair(&listener);
    if signals.way() == EndWay::ThreadPerRun {
        said_alone_once(&io::Error::other("the launcher ignores SIGCHLD"));
    }
    let signals = Arc::new(signals);
    let alone = Arc::new(Alone::default());
    let thread = {
        let (shared, signals, alone) =
            (Arc::clone(shared), Arc::clone(&signals), Arc::clone(&alone));
        thread::Builder::new()
            .name(WAIT_THREAD.to_owned())
            .spawn(move || wait_every_end(&shared, &signals, listener, &alone))?
    };
    #[cfg(test)]
    shared.probe.wait_thread_born();
    Ok(Born {
        signals,
        alone,
        thread,
    })
}

/// Says once in the process that launches fall back to a thread per launch, and why.
fn said_alone_once(why: &io::Error) {
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        let why = why.to_string();
        t3dd_journal::journal!(
            warn,
            "command",
            "the one-shot launches wait for each end by a thread of its own: {}",
            why
        );
    });
}

/// Hands the leader `leader` of `run` to a thread of a launch: one asleep, or one born, at most
/// one per launch in flight.
fn hand_alone(
    shared: &Arc<Shared>,
    alone: &Arc<Alone>,
    signals: &Arc<EndSignals>,
    run: ToolRunId,
    leader: Pid,
) {
    let mut state = locked(&alone.state);
    state.queue.push_back((run, leader));
    if state.idle > 0 {
        drop(state);
        alone.handed.notify_one();
        return;
    }
    let number = state.threads.len();
    let born = {
        let (shared, alone, signals) = (Arc::clone(shared), Arc::clone(alone), Arc::clone(signals));
        thread::Builder::new()
            .name(format!("{RUN_THREAD}{number}"))
            .spawn(move || wait_alone(&shared, &alone, &signals))
    };
    match born {
        Ok(thread) => {
            state.threads.push(thread);
            #[cfg(test)]
            shared.probe.run_thread_born();
        }
        Err(error) => {
            // No thread to wait for it: its end is the refusal, its tree stopped and reaped.
            state.queue.retain(|(queued, _)| *queued != run);
            drop(state);
            let mut table = locked(&shared.table);
            if let Some(live) = table.run_mut(run) {
                live.alone_end = Some(Err(error));
            }
            drop(table);
            signals.nudge();
        }
    }
}

/// The life of a thread of a launch: waits for each leader handed, says its end, then sleeps.
fn wait_alone(shared: &Shared, alone: &Alone, signals: &EndSignals) {
    loop {
        let mut state = locked(&alone.state);
        let (run, leader) = loop {
            if state.closing {
                return;
            }
            if let Some(next) = state.queue.pop_front() {
                break next;
            }
            state.idle += 1;
            state = alone
                .handed
                .wait(state)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state.idle -= 1;
        };
        drop(state);
        let end = grouped::wait_end_blocking(leader);
        if let Some(live) = locked(&shared.table).run_mut(run) {
            live.alone_end = Some(end);
        }
        signals.nudge();
    }
}

/// The life of the thread of every end: waits for an end, a nudge or the nearest deadline; stops
/// the trees past their deadline; ends each leader ended, its reaping made outside the lock of the
/// table. At the destruction, stops and reaps every tree, then joins the threads of a launch.
fn wait_every_end(shared: &Shared, signals: &EndSignals, mut listener: EndListener, alone: &Alone) {
    let mut ready = Vec::new();
    let mut ended = Vec::new();
    let mut finished: Vec<(ToolRunId, Run, io::Result<()>)> = Vec::new();
    let mut outcomes: Vec<(ToolRunId, ToolRunEnd)> = Vec::new();
    let mut timeout = None;
    loop {
        // A refused wait asks every leader again; it never holds a deadline.
        let woken = listener
            .wait(signals, timeout, &mut ready)
            .unwrap_or(grouped::Woken {
                every: true,
                #[cfg(test)]
                quiet: false,
            });
        #[cfg(test)]
        shared.probe.wait_round(woken.quiet);
        let mut table = locked(&shared.table);
        if table.closing {
            for (_, live) in table.runs_mut() {
                live.tree.stop_whole();
            }
            let runs: Vec<ToolRunId> = table.runs_mut().map(|(id, _)| id).collect();
            for run in runs {
                if let Some(live) = table.take_run(run) {
                    finish(signals, live, Ok(()));
                }
            }
            drop(table);
            drop(listener);
            close_alone(alone);
            return;
        }
        let now = Instant::now();
        for (_, live) in table.runs_mut() {
            if live.stopped.is_none()
                && let Some((at, deadline)) = live.deadline
                && at <= now
            {
                live.tree.stop_whole();
                live.stopped = Some(ToolRunEnd::timed_out(
                    now.duration_since(live.started),
                    deadline,
                ));
            }
        }
        ended.clear();
        if woken.every {
            for (id, live) in table.runs_mut() {
                if live.alone_end.is_some() || live.watch.is_some() {
                    ended.push(id);
                }
            }
        } else {
            for &index in &ready {
                if let Some((id, _)) = table.run_at(index) {
                    ended.push(id);
                }
            }
            for (id, live) in table.runs_mut() {
                if live.alone_end.is_some() {
                    ended.push(id);
                }
            }
        }
        for &run in &ended {
            let Some(live) = table.run_mut(run) else {
                continue;
            };
            let end = match live.alone_end.take() {
                Some(end) => end,
                None => match grouped::leader_ended(live.tree.leader()) {
                    Ok(false) => continue,
                    Ok(true) => Ok(()),
                    Err(error) => Err(error),
                },
            };
            // Taken out, its place stays reserved until its end is kept.
            if let Some(live) = table.take_run(run) {
                finished.push((run, live, end));
            }
        }
        let any = !finished.is_empty();
        if any {
            // The last signal and the reaping, outside the lock: the caller is never held by them.
            drop(table);
            for (run, live, end) in finished.drain(..) {
                outcomes.push((run, finish(signals, live, end)));
            }
            table = locked(&shared.table);
            for (run, outcome) in outcomes.drain(..) {
                table.end(run, outcome);
            }
        }
        timeout = nearest_deadline(&mut table);
        drop(table);
        if any {
            shared.wake.wake();
        }
    }
}

/// The delay until the nearest deadline of a launch not stopped yet: none without one.
fn nearest_deadline(table: &mut Table) -> Option<Duration> {
    let now = Instant::now();
    table
        .runs_mut()
        .filter(|(_, live)| live.stopped.is_none())
        .filter_map(|(_, live)| {
            live.deadline
                .map(|(at, _)| at.saturating_duration_since(now))
        })
        .min()
}

/// Ends the launch `live` whose leader ended (`end`, or why its end could not be read): the last
/// signal to its group, even after a normal end, then its reaping; its end.
fn finish(signals: &EndSignals, mut live: Run, end: io::Result<()>) -> ToolRunEnd {
    if let Some(watch) = live.watch.take() {
        signals.unwatch(watch);
    }
    live.tree.last_signal();
    let reaped = live.tree.reap(end);
    match (live.stopped.take(), reaped) {
        (Some(stopped), _) => stopped,
        (None, Ok(status)) => ToolRunEnd::Exited { status },
        (None, Err(error)) => ToolRunEnd::unreadable(&error),
    }
}

/// Wakes the threads of a launch for the destruction, and joins them: each is woken from its wait
/// by the reaping of its leader.
fn close_alone(alone: &Alone) {
    let threads = {
        let mut state = locked(&alone.state);
        state.closing = true;
        std::mem::take(&mut state.threads)
    };
    alone.handed.notify_all();
    for thread in threads {
        let _joined = thread.join();
    }
}

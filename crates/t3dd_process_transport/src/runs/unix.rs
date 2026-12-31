//! The one-shot launches under Unix
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/023-core-transport-par-processus.md`
//! point 17): each launch in a group of its own (`TreeHeld`, the tree of the transport), its end
//! seen by the one thread `tool-runs-wait` through the grouped wait (`crate::wait::grouped`), or,
//! when the launcher ignores `SIGCHLD` or Linux gives no descriptor of a process, by a thread per
//! launch (`tool-runs-wait-N`, kept asleep between two launches). The thread of `tool-runs-wait`
//! holds the deadlines, stops the trees, sends the last signal to the group at each end of a
//! leader, reaps it, keeps the end and wakes the caller.

use std::collections::VecDeque;
use std::io;
use std::process::Command;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use rustix::process::{Pid, Signal};
use t3dd_base::sync::{CondvarThroughPoison, MutexThroughPoison};

use super::{
    LAUNCHER_IGNORES_SIGCHLD, OutputFiles, RunDeadline, SIGCHLD_DISPOSITION_UNKNOWN, Shared,
    StopAsk, Table, ToolRunEnd, ToolRunId, WAIT_THREAD, launch_refused,
};
use crate::tree::{TreeHeld, is_reaped_elsewhere};
use crate::wait::grouped::{self, EndListener, EndSignals, EndWay, Watch};

/// Fixed (format): the start of the name of a thread of a launch, followed by its number.
const RUN_THREAD: &str = "tool-runs-wait-";

t3dd_base::error_code!(
    /// The launcher ignores `SIGCHLD`: the system may reap each program launched as it ends,
    /// before its end is read (Linux and Android do; Apple's systems only for a process that asked
    /// it by a call of its own, not for one that came ignoring it through `exec`). Such a launch
    /// that ends by itself ends `NotLaunched` with that reason, and a grandchild it left behind is
    /// not stopped; a deadline and a cancel still stop the whole tree. Said once in the journal,
    /// at the first launch.
    LAUNCHER_IGNORES_SIGCHLD_CODE = "command.launcher_ignores_sigchld"
);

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
    /// Who watches the end of its leader.
    follow: Follow,
    /// The watch of the grouped wait (Linux: the descriptor of the leader); none for a launch
    /// watched by a thread of its own.
    watch: Option<Watch>,
    /// What the thread of its own said of the end of its leader.
    alone_end: Option<io::Result<()>>,
    /// Its leader, watched by a thread of its own, was seen ended past its deadline: its end comes
    /// from that thread, and its deadline no longer counts.
    end_seen: bool,
}

/// Who watches the end of the leader of a launch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Follow {
    /// The thread of every end: it asks the leader whether it ended.
    EndThread,
    /// A thread of its own, which says the end (`alone_end`): the thread of every end never asks.
    OwnThread,
}

/// Fixed (structure): the children of each node of the heap of the deadlines, a binary heap.
const HEAP_CHILDREN: usize = 2;

/// The deadlines of the launches in flight that have one, by place: a binary heap of their
/// instants, the nearest first, each place knowing where it stands in it. The nearest is read at
/// once, a launch that leaves the table leaves the heap in O(log n), without a walk of the others;
/// one entry per place at most, so that it grows only with the places, never at a round.
#[derive(Default)]
pub(crate) struct Deadlines {
    /// The heap: each instant with the index of its place.
    heap: Vec<(Instant, u32)>,
    /// For each place, where its entry stands in the heap, if it has one.
    at: Vec<Option<usize>>,
}

impl Deadlines {
    /// Puts the deadline `when` of the launch at `place`, in place of the one it had.
    pub(crate) fn insert(&mut self, place: u32, when: Instant) {
        self.remove(place);
        let slot = usize::try_from(place).unwrap_or(usize::MAX);
        if self.at.len() <= slot {
            self.at.resize(slot.saturating_add(1), None);
        }
        self.heap.push((when, place));
        let last = self.heap.len() - 1;
        self.set_at(place, Some(last));
        self.sift_up(last);
    }

    /// Takes out the deadline of the launch at `place`, if it has one.
    pub(crate) fn remove(&mut self, place: u32) {
        let Some(position) = self.position_of(place) else {
            return;
        };
        self.set_at(place, None);
        let Some(last) = self.heap.pop() else {
            return;
        };
        if let Some(slot) = self.heap.get_mut(position) {
            // The last entry takes the place of the one taken out, then finds its rank.
            *slot = last;
            self.set_at(last.1, Some(position));
            self.sift_down(position);
            self.sift_up(position);
        }
    }

    /// The nearest deadline and the index of its place.
    pub(crate) fn nearest(&self) -> Option<(Instant, u32)> {
        self.heap.first().copied()
    }

    /// Where the entry of `place` stands in the heap.
    fn position_of(&self, place: u32) -> Option<usize> {
        let slot = usize::try_from(place).ok()?;
        self.at.get(slot).copied().flatten()
    }

    /// Writes where the entry of `place` stands.
    fn set_at(&mut self, place: u32, position: Option<usize>) {
        if let Some(slot) = usize::try_from(place)
            .ok()
            .and_then(|slot| self.at.get_mut(slot))
        {
            *slot = position;
        }
    }

    /// Swaps the entries at `one` and `other`, and where their places say they stand.
    fn swap(&mut self, one: usize, other: usize) {
        self.heap.swap(one, other);
        for position in [one, other] {
            if let Some(&(_, place)) = self.heap.get(position) {
                self.set_at(place, Some(position));
            }
        }
    }

    /// Raises the entry at `position` while it is nearer than its parent.
    fn sift_up(&mut self, mut position: usize) {
        while position > 0 {
            let parent = (position - 1) / HEAP_CHILDREN;
            if self.heap.get(position) >= self.heap.get(parent) {
                return;
            }
            self.swap(position, parent);
            position = parent;
        }
    }

    /// Lowers the entry at `position` while one of its children is nearer.
    fn sift_down(&mut self, mut position: usize) {
        loop {
            let first = position * HEAP_CHILDREN + 1;
            let nearest = (first..first.saturating_add(HEAP_CHILDREN))
                .filter(|&child| child < self.heap.len())
                .min_by_key(|&child| self.heap.get(child).copied());
            match nearest {
                Some(child) if self.heap.get(child) < self.heap.get(position) => {
                    self.swap(position, child);
                    position = child;
                }
                _ => return,
            }
        }
    }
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
    /// Why the system reaps the leaders itself, when it may.
    reaped_by_the_system: Option<&'static str>,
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
    /// The threads born so far: the number of the next one's name.
    born: usize,
    /// The threads born, joined at the destruction.
    threads: Vec<JoinHandle<()>>,
    /// The destruction started.
    closing: bool,
}

impl Backend {
    /// Launches `command` for `run`, in a group of its own; the thread of every end born first.
    /// A launch refused removes the output files it made (`outputs`).
    pub(crate) fn start(
        &self,
        shared: &Arc<Shared>,
        run: ToolRunId,
        command: Command,
        outputs: OutputFiles,
        deadline: Option<RunDeadline>,
    ) {
        let born = {
            let mut born = self.born.locked();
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
                // The files closed before they are removed.
                drop(command);
                outputs.remove();
                shared.end_now(run, ToolRunEnd::wait_not_made(&error));
                return;
            }
        };
        let program = command.get_program().to_owned();
        let tree = match TreeHeld::launch_alone(command) {
            Ok(tree) => tree,
            Err(error) => {
                outputs.remove();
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
        let started = Instant::now();
        let follow = match signals.way() {
            EndWay::Grouped => Follow::EndThread,
            EndWay::ThreadPerRun => Follow::OwnThread,
        };
        {
            let due_at = deadline.map(|deadline| (started + deadline.after, deadline));
            let mut table = shared.table.locked();
            table.hold(
                run,
                Run {
                    tree,
                    started,
                    deadline: due_at,
                    stopped: None,
                    follow,
                    watch: None,
                    alone_end: None,
                    end_seen: false,
                },
            );
            if let Some((at, _)) = due_at
                && table.run_mut(run).is_some()
            {
                table.deadlines.insert(run.raw().index(), at);
            }
        }
        // Watched once in the table: a descriptor ready at once finds its launch there. Named for
        // the next round once watched: a byte of `SIGCHLD` that came before is not lost.
        let alone_wait = match signals.way() {
            EndWay::Grouped => match signals.watch(run.raw().index(), leader) {
                Ok(watch) => {
                    let mut table = shared.table.locked();
                    match table.run_mut(run) {
                        Some(live) => {
                            live.watch = Some(watch);
                            table.to_check.push(run);
                        }
                        None => signals.unwatch(watch),
                    }
                    false
                }
                Err(error) => {
                    said_alone_once(&error);
                    // Handed to a thread of its own while the thread of every end has not ended
                    // it already (it may have, its leader asked in the meantime).
                    match shared.table.locked().run_mut(run) {
                        Some(live) => {
                            live.follow = Follow::OwnThread;
                            true
                        }
                        None => false,
                    }
                }
            },
            EndWay::ThreadPerRun => true,
        };
        if alone_wait {
            hand_alone(shared, &alone, &signals, run, leader);
        }
        // Written after the launch is named: an end that came before is looked at, and its
        // deadline joins the delay of the thread of every end, for a launch watched by a thread of
        // its own too; such a launch without a deadline gives the thread nothing to look at.
        if !alone_wait || deadline.is_some() {
            signals.nudge();
        }
    }

    /// Sends `ask` to the whole group of `run`, while its leader runs.
    pub(crate) fn ask_stop(&self, shared: &Shared, run: ToolRunId, ask: StopAsk) -> bool {
        let signal = match ask {
            StopAsk::Interrupt => Signal::INT,
            StopAsk::Terminate => Signal::TERM,
            StopAsk::Hangup => Signal::HUP,
        };
        // A leader that ended already, not yet seen, is left: where the system reaps it (a
        // launcher that ignores `SIGCHLD`), its group may be another's.
        shared
            .table
            .locked()
            .run_mut(run)
            .is_some_and(|live| !live.ended_already() && live.tree.signal_group(signal))
    }

    /// Stops the whole tree of `run`; its end, `Cancelled`, comes with the end of its leader. A
    /// leader that ended already, not yet seen, keeps its own end.
    pub(crate) fn cancel(&self, shared: &Shared, run: ToolRunId) {
        let mut table = shared.table.locked();
        if let Some(live) = table.run_mut(run)
            && live.stopped.is_none()
            && !live.ended_already()
        {
            live.tree.stop_whole();
            live.stopped = Some(ToolRunEnd::Cancelled);
        }
    }

    /// Makes the deadline of every launch in flight pass now, and wakes the thread of every end.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(crate) fn pass_deadlines(&self, shared: &Shared) {
        let mut table = shared.table.locked();
        let now = Instant::now();
        let mut places = Vec::new();
        for (run, live) in table.runs_mut() {
            if let Some((at, _)) = &mut live.deadline {
                *at = now;
                places.push(run.raw().index());
            }
        }
        for place in places {
            table.deadlines.insert(place, now);
        }
        drop(table);
        if let Some(born) = &*self.born.locked() {
            born.signals.nudge();
        }
    }

    /// Joins the thread of every end, which stops and reaps every tree, takes back what it put on
    /// `SIGCHLD`, and joins the threads of a launch. On that thread itself (`is_own`), stops and reaps
    /// every tree here: no program outlives the destruction, the rest comes once the wake returns.
    pub(crate) fn close(&self, shared: &Shared) {
        let Some(born) = self.born.locked().take() else {
            return;
        };
        born.signals.nudge();
        if super::is_own(&born.thread) {
            close_alone_begin(&born.alone);
            close_every_run(
                &mut shared.table.locked(),
                &born.signals,
                born.reaped_by_the_system,
            );
        } else {
            // A thread that fell has stopped nothing: the trees are stopped by the destruction of
            // the table, with the last handle of what it shares.
            let _joined = born.thread.join();
        }
    }
}

impl Run {
    /// Whether its deadline still counts: not stopped, no end said by its own thread, no end seen.
    fn counts_its_deadline(&self) -> bool {
        self.stopped.is_none() && self.alone_end.is_none() && !self.end_seen
    }

    /// Whether it is past its deadline at `now`, a deadline that still counts.
    fn is_due(&self, now: Instant) -> bool {
        self.counts_its_deadline() && self.deadline.is_some_and(|(at, _)| at <= now)
    }

    /// Whether its leader ended already, asked without reaping it: said by its own thread, or by
    /// the system.
    fn ended_already(&self) -> bool {
        // A refused question (`ECHILD` among them) counts for an end: nothing is sent to a number
        // that may be another's.
        self.alone_end.is_some() || grouped::leader_end(self.tree.leader()).is_some()
    }
}

/// Bears the thread of every end, with the grouped wait: the disposition of `SIGCHLD` read first,
/// so that nothing is put on it when the launcher ignores it.
fn bear(shared: &Arc<Shared>) -> io::Result<Born> {
    let launcher_ignores = t3dd_unix_signal_disposition::is_ignored(signal_hook::consts::SIGCHLD);
    // An end the system reaps is said by its cause: the launcher ignores `SIGCHLD`, or its
    // disposition is unknown.
    let reaped_by_the_system = match &launcher_ignores {
        Ok(false) => None,
        Ok(true) => Some(LAUNCHER_IGNORES_SIGCHLD),
        Err(_) => Some(SIGCHLD_DISPOSITION_UNKNOWN),
    };
    let ignored = match &launcher_ignores {
        Ok(true) => Some(io::Error::other(LAUNCHER_IGNORES_SIGCHLD)),
        Ok(false) => None,
        Err(error) => Some(io::Error::other(format!(
            "the disposition of SIGCHLD could not be read: {error}"
        ))),
    };
    #[cfg(test)]
    let ignored = ignored.or_else(|| {
        shared
            .probe
            .alone_asked()
            .then(|| io::Error::other("the test asks a thread per launch"))
    });
    let (signals, listener, refused) = grouped::open(ignored.is_some())?;
    #[cfg(test)]
    shared.probe.keep_pair(&listener);
    // A launcher that ignores `SIGCHLD` is said once, under its code, after the birth below.
    if let Some(why) = ignored.or(refused)
        && !matches!(launcher_ignores, Ok(true))
    {
        said_alone_once(&why);
    }
    let signals = Arc::new(signals);
    let alone = Arc::new(Alone::default());
    let thread = {
        let (shared, signals, alone) =
            (Arc::clone(shared), Arc::clone(&signals), Arc::clone(&alone));
        thread::Builder::new()
            .name(WAIT_THREAD.to_owned())
            .spawn(move || {
                wait_every_end(&shared, &signals, listener, &alone, reaped_by_the_system);
            })?
    };
    #[cfg(test)]
    shared.probe.wait_thread_born();
    if matches!(launcher_ignores, Ok(true)) {
        said_ignored_once();
    }
    Ok(Born {
        signals,
        alone,
        thread,
        reaped_by_the_system,
    })
}

/// Says once in the process, under its code, that the launcher ignores `SIGCHLD`, and what the
/// launches lose by it.
fn said_ignored_once() {
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        t3dd_journal::journal!(
            warn,
            t3dd_command::codes::CHANNEL,
            code = LAUNCHER_IGNORES_SIGCHLD_CODE,
            "the system may reap each program launched before its end is read: such a launch that ends by itself ends not launched, and a grandchild it left behind is not stopped"
        );
    });
}

/// Says once in the process that launches fall back to a thread per launch, and why.
fn said_alone_once(why: &io::Error) {
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        let why = why.to_string();
        t3dd_journal::journal!(
            warn,
            t3dd_command::codes::CHANNEL,
            "the one-shot launches wait for each end by a thread of its own: {}",
            why
        );
    });
}

/// Hands the leader `leader` of `run` to a thread of a launch: one asleep when there are more
/// asleep than leaders waiting, else one born, outside the lock; at most one per launch in flight.
fn hand_alone(
    shared: &Arc<Shared>,
    alone: &Arc<Alone>,
    signals: &Arc<EndSignals>,
    run: ToolRunId,
    leader: Pid,
) {
    let number = {
        let mut state = alone.state.locked();
        state.queue.push_back((run, leader));
        if state.queue.len() <= state.idle {
            drop(state);
            alone.handed.notify_one();
            return;
        }
        state.born += 1;
        state.born
    };
    let born = {
        let (shared, alone, signals) = (Arc::clone(shared), Arc::clone(alone), Arc::clone(signals));
        thread::Builder::new()
            .name(format!("{RUN_THREAD}{number}"))
            .spawn(move || wait_alone(&shared, &alone, &signals))
    };
    match born {
        Ok(thread) => {
            alone.state.locked().threads.push(thread);
            #[cfg(test)]
            shared.probe.run_thread_born();
        }
        Err(error) => {
            // No thread to wait for it, unless one asleep took it already: its end is then the
            // refusal, its tree stopped and reaped.
            let still_queued = {
                let mut state = alone.state.locked();
                let before = state.queue.len();
                state.queue.retain(|(queued, _)| *queued != run);
                state.queue.len() != before
            };
            if still_queued {
                said_alone_end(shared, run, Err(error));
                signals.nudge();
            }
        }
    }
}

/// Keeps what a thread of its own said of the end of the leader of `run`, and names it for the
/// next round of the thread of every end.
fn said_alone_end(shared: &Shared, run: ToolRunId, end: io::Result<()>) {
    let mut table = shared.table.locked();
    if let Some(live) = table.run_mut(run) {
        live.alone_end = Some(end);
        table.to_check.push(run);
    }
}

/// The life of a thread of a launch: waits for each leader handed, says its end, then sleeps.
fn wait_alone(shared: &Shared, alone: &Alone, signals: &EndSignals) {
    loop {
        let mut state = alone.state.locked();
        let (run, leader) = loop {
            if state.closing {
                return;
            }
            if let Some(next) = state.queue.pop_front() {
                break next;
            }
            state.idle += 1;
            #[cfg(test)]
            shared.probe.run_thread_asleep(true);
            state = alone.handed.wait_locked(state);
            #[cfg(test)]
            shared.probe.run_thread_asleep(false);
            state.idle -= 1;
        };
        drop(state);
        said_alone_end(shared, run, grouped::wait_end_blocking(leader));
        signals.nudge();
    }
}

/// The buffers of the thread of every end, made once.
struct Rounds {
    /// The events of one wait (Linux).
    events: grouped::EventBuffer,
    /// The places whose leader is ready (Linux).
    ready: Vec<u32>,
    /// The table's list of launches to look at, swapped out of it for one round.
    listed: Vec<ToolRunId>,
    /// The leaders to ask, without the lock of the table.
    asked: Vec<(ToolRunId, Pid)>,
    /// The leaders past their deadline, to ask without the lock: those still running, to stop;
    /// each with whether a thread of its own watches it.
    due: Vec<(ToolRunId, Pid, bool)>,
    /// The launches watched by a thread of their own whose leader was seen ended past its
    /// deadline: their end comes from that thread.
    seen: Vec<ToolRunId>,
    /// The leaders ended, with what is known of their end.
    ended: Vec<(ToolRunId, io::Result<()>)>,
    /// The launches taken out of the table, to finish without its lock.
    finished: Vec<(ToolRunId, Run, io::Result<()>)>,
    /// Their ends, to keep.
    outcomes: Vec<(ToolRunId, ToolRunEnd)>,
}

/// The life of the thread of every end: waits for an end, a nudge or the nearest deadline; stops
/// the trees past their deadline; asks the leaders named (a nudge: those of the table's list; a
/// byte of `SIGCHLD`: every one; Linux: those whose descriptor is ready) whether they ended,
/// without the lock of the table; ends each, its reaping made without the lock too. At the
/// destruction, stops and reaps every tree, then joins the threads of a launch.
fn wait_every_end(
    shared: &Shared,
    signals: &EndSignals,
    mut listener: EndListener,
    alone: &Alone,
    reaped_by_the_system: Option<&'static str>,
) {
    let mut rounds = Rounds {
        events: grouped::event_buffer(),
        ready: Vec::new(),
        listed: Vec::new(),
        asked: Vec::new(),
        due: Vec::new(),
        seen: Vec::new(),
        ended: Vec::new(),
        finished: Vec::new(),
        outcomes: Vec::new(),
    };
    let mut timeout = None;
    let mut next_deadline: Option<Instant> = None;
    loop {
        // A refused wait asks every leader again; it never holds a deadline.
        let woken = listener
            .wait(signals, &mut rounds.events, timeout, &mut rounds.ready)
            .unwrap_or(grouped::Woken {
                every: true,
                #[cfg(test)]
                quiet: false,
            });
        #[cfg(test)]
        shared.probe.wait_round(woken.quiet);
        let mut table = shared.table.locked();
        if table.closing {
            drop(table);
            // The threads of a launch told first: each ends once its leader is reaped.
            close_alone_begin(alone);
            let mut table = shared.table.locked();
            close_every_run(&mut table, signals, reaped_by_the_system);
            drop(table);
            drop(listener);
            close_alone_join(alone);
            return;
        }
        let now = Instant::now();
        rounds.due.clear();
        if next_deadline.is_some_and(|at| at <= now) {
            name_the_due(&mut table, now, &mut rounds.due);
        }
        name_the_asked(&mut table, woken, now, &mut rounds);
        if !rounds.asked.is_empty() || !rounds.due.is_empty() {
            drop(table);
            // The waits without reaping, outside the lock: only this thread reaps, so each number
            // stays its leader's. A leader past its deadline that ended keeps its own end.
            for &(run, leader) in &rounds.asked {
                if let Some(end) = grouped::leader_end(leader) {
                    rounds.ended.push((run, end));
                }
            }
            let Rounds {
                due, seen, ended, ..
            } = &mut rounds;
            due.retain(|&(run, leader, alone)| match grouped::leader_end(leader) {
                None => true,
                // Watched by a thread of its own: its end comes from that thread.
                Some(_) if alone => {
                    seen.push(run);
                    false
                }
                Some(end) => {
                    ended.push((run, end));
                    false
                }
            });
            table = shared.table.locked();
            for run in rounds.seen.drain(..) {
                if let Some(live) = table.run_mut(run) {
                    live.end_seen = true;
                }
            }
            stop_past_deadline(&mut table, now, &rounds.due);
        }
        for (run, end) in rounds.ended.drain(..) {
            // Taken out, its place stays reserved until its end is kept.
            if let Some(live) = table.take_run(run) {
                rounds.finished.push((run, live, end));
            }
        }
        let any = !rounds.finished.is_empty();
        if any {
            // The last signal and the reaping, outside the lock: the caller is never held by them.
            drop(table);
            for (run, live, end) in rounds.finished.drain(..) {
                rounds
                    .outcomes
                    .push((run, finish(signals, live, end, reaped_by_the_system)));
            }
            table = shared.table.locked();
            for (run, outcome) in rounds.outcomes.drain(..) {
                table.end(run, outcome);
            }
        }
        next_deadline = nearest_deadline(&mut table);
        drop(table);
        timeout = next_deadline.map(|at| at.saturating_duration_since(Instant::now()));
        if any {
            shared.wake.wake();
        }
    }
}

/// Names in `rounds` the leaders to ask, and takes the ends a thread of their own said: the
/// launches of the table's list, every launch watched by the thread of every end after a byte of
/// `SIGCHLD`, and under Linux those whose descriptor is ready. A launch past its deadline at `now`
/// is left to [`name_the_due`], which asks it once.
fn name_the_asked(table: &mut Table, woken: grouped::Woken, now: Instant, rounds: &mut Rounds) {
    let Rounds {
        ready,
        listed,
        asked,
        ended,
        ..
    } = rounds;
    asked.clear();
    let mut name = |run: ToolRunId, live: &mut Run| {
        if let Some(end) = live.alone_end.take() {
            ended.push((run, end));
        } else if live.follow == Follow::EndThread && !live.is_due(now) {
            asked.push((run, live.tree.leader()));
        }
    };
    if woken.every {
        // Every launch named: the list is in it already.
        table.to_check.clear();
        for (run, live) in table.runs_mut() {
            name(run, live);
        }
    } else {
        core::mem::swap(&mut table.to_check, listed);
        for &run in listed.iter() {
            if let Some(live) = table.run_mut(run) {
                name(run, live);
            }
        }
        listed.clear();
    }
    for &index in ready.iter() {
        if let Some((run, live)) = table.run_at(index) {
            name(run, live);
        }
    }
}

/// Names in `due` the leaders of the launches past their deadline at `now` whose deadline still
/// counts (`Run::counts_its_deadline`: not stopped, no end said by their own thread, no end seen),
/// to ask without the lock, each with whether a thread of its own watches it (its end then comes
/// from that thread). Each leaves the heap of the deadlines: after this round, it is stopped or
/// ended, and its deadline no longer counts. A launch whose own thread said its end is in the
/// table's list already.
fn name_the_due(table: &mut Table, now: Instant, due: &mut Vec<(ToolRunId, Pid, bool)>) {
    while let Some((at, place)) = table.deadlines.nearest()
        && at <= now
    {
        table.deadlines.remove(place);
        if let Some((run, live)) = table.run_at(place)
            && live.is_due(now)
        {
            due.push((run, live.tree.leader(), live.follow == Follow::OwnThread));
        }
    }
}

/// Stops the tree of each launch of `running`, past its deadline at `now` with its leader still
/// running: its end will be `TimedOut`.
fn stop_past_deadline(table: &mut Table, now: Instant, running: &[(ToolRunId, Pid, bool)]) {
    for &(run, _, _) in running {
        // A leader whose own thread said its end may be reaped by the system (a launcher that
        // ignores `SIGCHLD`): nothing is sent to a number that may be another's. The limit left,
        // with such a launcher: a leader that ends and is reaped by the system in the few
        // microseconds between the question asked without the lock and this signal; without a
        // descriptor of the process (`pidfd`, Linux alone, which this way does not take), no
        // remedy closes that window.
        if let Some(live) = table.run_mut(run)
            && live.stopped.is_none()
            && live.alone_end.is_none()
            && let Some((_, deadline)) = live.deadline
        {
            live.tree.stop_whole();
            live.stopped = Some(ToolRunEnd::timed_out(
                now.duration_since(live.started),
                deadline,
            ));
        }
    }
}

/// At the destruction: stops every tree whose leader still runs, then reaps each through
/// `finish`, with what is known of its end (said by its own thread, or asked now).
fn close_every_run(
    table: &mut Table,
    signals: &EndSignals,
    reaped_by_the_system: Option<&'static str>,
) {
    for (_, live) in table.runs_mut() {
        if live.alone_end.is_none() {
            match grouped::leader_end(live.tree.leader()) {
                None => live.tree.stop_whole(),
                end => live.alone_end = end,
            }
        }
    }
    let runs: Vec<ToolRunId> = table.runs_mut().map(|(id, _)| id).collect();
    for run in runs {
        if let Some(mut live) = table.take_run(run) {
            let end = live.alone_end.take().unwrap_or(Ok(()));
            finish(signals, live, end, reaped_by_the_system);
        }
    }
}

/// When the nearest deadline that still counts passes (`Run::counts_its_deadline`: not stopped,
/// no end said by their own thread, no end seen): none without one. A deadline that no longer
/// counts leaves the heap when it comes first; one deeper waits its turn, the nearest alone read.
fn nearest_deadline(table: &mut Table) -> Option<Instant> {
    while let Some((at, place)) = table.deadlines.nearest() {
        if table
            .run_at(place)
            .is_some_and(|(_, live)| live.counts_its_deadline())
        {
            return Some(at);
        }
        table.deadlines.remove(place);
    }
    None
}

/// Ends the launch `live` whose leader ended (`end`, or why its end could not be read): the last
/// signal to its group, even after a normal end, then its reaping; its end. A leader whose end
/// could not be read is ended by `TreeHeld::reap_unread`; one the system reaped, when the launcher
/// ignores `SIGCHLD` (`reaped_by_the_system`), ends with that reason.
fn finish(
    signals: &EndSignals,
    mut live: Run,
    end: io::Result<()>,
    reaped_by_the_system: Option<&'static str>,
) -> ToolRunEnd {
    if let Some(watch) = live.watch.take() {
        signals.unwatch(watch);
    }
    let reaped = match end {
        Ok(()) => {
            live.tree.last_signal();
            live.tree.reap(Ok(()))
        }
        Err(error) => live.tree.reap_unread(error),
    };
    match (live.stopped.take(), reaped) {
        (Some(stopped), _) => stopped,
        (None, Ok(status)) => ToolRunEnd::Exited { status },
        (None, Err(error))
            if let Some(cause) = reaped_by_the_system
                && is_reaped_elsewhere(&error) =>
        {
            ToolRunEnd::reaped_by_the_system(cause)
        }
        (None, Err(error)) => ToolRunEnd::unreadable(&error),
    }
}

/// Tells the threads of a launch of the destruction, before the trees are reaped: none takes a
/// leader more.
fn close_alone_begin(alone: &Alone) {
    alone.state.locked().closing = true;
    alone.handed.notify_all();
}

/// Joins the threads of a launch: each is woken from its wait by the reaping of its leader.
fn close_alone_join(alone: &Alone) {
    let threads = std::mem::take(&mut alone.state.locked().threads);
    for thread in threads {
        let _joined = thread.join();
    }
}

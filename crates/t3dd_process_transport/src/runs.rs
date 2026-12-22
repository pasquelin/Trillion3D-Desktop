//! The one-shot launches of a program, `ToolRuns` (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`, point 8):
//! a compiler of shaders, the editor launched in the foreground. Each launch returns at once; its
//! whole tree stops at its deadline, at `cancel`, at the end of its leader, and with its owner;
//! its end is seen without polling, by one thread for every end, and handed at a service point
//! (`take_ended`) after a wake of the caller (`ServiceWaker`).
//!
//! The thread, `tool-runs-wait`, born at the first launch:
//!
//! - **Linux**: a descriptor of each leader (`pidfd`), all awaited by one `epoll`;
//! - **the other Unix systems**: `SIGCHLD`, which writes a byte on a pair of sockets, awaited by
//!   `poll`, then a wait without reaping that never blocks for each leader in flight;
//! - **Windows**: a runtime of `tokio` on one thread, the end of each leader awaited by the wait
//!   of the pool of threads of the system, then its job terminated.
//!
//! Under Unix, a launcher that ignores `SIGCHLD`, or a Linux without descriptors of processes,
//! falls back to a thread per launch (`tool-runs-wait-N`, at most the capacity, kept asleep), and
//! the journal says it once. iOS, iPadOS and tvOS launch no program: each launch ends
//! `NotLaunched`.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use core::num::NonZeroU32;
use core::time::Duration;
use std::ffi::OsString;
use std::fs::File;
use std::path::PathBuf;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use t3dd_base::RawHandle;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_command::ServiceWaker;

use crate::bounds::{RUN_DEADLINE_MOST, RUNS_IN_FLIGHT_LEAST, RUNS_IN_FLIGHT_MOST};

#[cfg(all(test, unix))]
pub(crate) use unix::Deadlines;
#[cfg(unix)]
use unix::{Backend, Run};
#[cfg(windows)]
use windows::{Backend, Run};

t3dd_base::define_handle! {
    /// A one-shot launch of a `ToolRuns`, from its start to the end handed by `take_ended`.
    pub struct ToolRunId;
}

/// Fixed (format): what the reason of a launch and the journal say of a launcher that ignores
/// `SIGCHLD`.
#[cfg(unix)]
pub(crate) const LAUNCHER_IGNORES_SIGCHLD: &str = "the launcher ignores SIGCHLD";

/// Fixed (format): what the reason of a launch says when the disposition of `SIGCHLD` could not
/// be read.
#[cfg(unix)]
const SIGCHLD_DISPOSITION_UNKNOWN: &str = "the disposition of SIGCHLD is unknown";

/// Fixed (format): the name of the one thread that waits for every end.
const WAIT_THREAD: &str = "tool-runs-wait";

/// Fixed (format): the reason of a launch on a system that launches no program (iOS, iPadOS,
/// tvOS, and the other systems of Apple's phones, watches and headsets).
const PLATFORM_LAUNCHES_NO_PROGRAM: &str = "platform_launches_no_program";

/// Fixed (standard): whether the system launches no program: iOS, iPadOS, tvOS, watchOS and
/// visionOS give an application no way to start another (DEC-142: blocked and said).
const LAUNCHES_NO_PROGRAM: bool = cfg!(any(
    target_os = "ios",
    target_os = "tvos",
    target_os = "watchos",
    target_os = "visionos"
));

/// Where the standard streams of a launch go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunOutputs {
    /// Two files made new (`File::create_new`), two different files (the same one twice, by
    /// any path, is refused): no pipe, which no one would read, and which a holder outside the tree would keep
    /// open; the input closed. The form of the compilers. A launch refused after they were made
    /// removes them.
    Files {
        /// The file of the standard output.
        stdout: PathBuf,
        /// The file of the standard error.
        stderr: PathBuf,
    },
    /// The three streams of the caller (under Unix, the input closed: a group that is not the one
    /// of the terminal would be stopped by the system if it read the terminal). The form of a
    /// program launched in the foreground.
    Inherited,
}

/// The deadline of a launch, and the name of the setting it comes from, said by its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunDeadline {
    /// How long the launch may last.
    pub after: Duration,
    /// The name of the setting of that deadline.
    pub setting: &'static str,
}

/// The signal `ask_stop` sends to the whole group of a launch (Unix).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopAsk {
    /// `SIGINT`.
    Interrupt,
    /// `SIGTERM`.
    Terminate,
    /// `SIGHUP`.
    Hangup,
}

/// What to launch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolLaunch {
    /// The program launched.
    pub program: PathBuf,
    /// The folder where it is launched.
    pub folder: PathBuf,
    /// Its arguments.
    pub args: Vec<OsString>,
    /// Variables added to the environment of the child alone.
    pub env: Vec<(OsString, OsString)>,
    /// Where its streams go.
    pub outputs: RunOutputs,
    /// Its deadline, if it has one.
    pub deadline: Option<RunDeadline>,
}

/// How a launch ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolRunEnd {
    /// Its leader ended by itself; the rest of its tree was stopped then.
    Exited {
        /// The status of the leader.
        status: ExitStatus,
    },
    /// Its deadline passed: its whole tree was stopped.
    TimedOut {
        /// How long it ran, in milliseconds.
        waited_ms: u64,
        /// The name of the setting of the deadline.
        setting: &'static str,
    },
    /// `cancel` stopped its whole tree.
    Cancelled,
    /// Nothing ran, or the end of its leader could not be read: the reason, in clear.
    NotLaunched {
        /// Why.
        reason: String,
    },
}

/// Why a launch is refused at once, nothing launched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolRunRefused {
    /// The capacity is reached.
    Busy {
        /// The launches in flight.
        in_flight: u32,
    },
}

impl ToolRunEnd {
    /// The end of a launch stopped at its deadline `deadline`, after it ran `waited`.
    fn timed_out(waited: Duration, deadline: RunDeadline) -> Self {
        Self::TimedOut {
            waited_ms: u64::try_from(waited.as_millis()).unwrap_or(u64::MAX),
            setting: deadline.setting,
        }
    }

    /// The end of a launch whose leader's end could not be read.
    fn unreadable(error: &std::io::Error) -> Self {
        Self::NotLaunched {
            reason: format!("the end of the program could not be read: {error}"),
        }
    }

    /// The end of a launch whose leader the system reaped before its end was read, by `cause`:
    /// the launcher ignores `SIGCHLD`, or its disposition is unknown.
    #[cfg(unix)]
    fn reaped_by_the_system(cause: &str) -> Self {
        Self::NotLaunched {
            reason: format!(
                "the end of the program could not be read: {cause}, so the system reaped the \
                 program before its end was read"
            ),
        }
    }

    /// The end of a launch for which the wait of the ends could not be made.
    fn wait_not_made(error: &std::io::Error) -> Self {
        Self::NotLaunched {
            reason: format!("the wait of the ends was not made: {error}"),
        }
    }
}

impl core::fmt::Display for ToolRunRefused {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Busy { in_flight } => write!(
                f,
                "{in_flight} launches are in flight, the capacity: nothing launched"
            ),
        }
    }
}

impl std::error::Error for ToolRunRefused {}

/// The one-shot launches of a program: each returns at once, its end handed by `take_ended`.
/// Its destruction stops the whole tree of each launch alive, reaps it, takes back what it put
/// on `SIGCHLD` and joins its threads. Let go by a wake, on the thread that wakes, it returns first
/// and that thread does the same, then ends.
pub struct ToolRuns {
    /// What the callers and the threads share.
    pub(crate) shared: Arc<Shared>,
    /// The waiting side of the system.
    backend: Backend,
}

/// What the callers and the threads of a `ToolRuns` share.
pub(crate) struct Shared {
    /// The launches, and their ends not taken yet.
    pub(crate) table: Mutex<Table>,
    /// The wake of the service of the caller.
    pub(crate) wake: Box<dyn ServiceWaker>,
    /// The capacity.
    max_in_flight: u32,
    /// What the threads did, for the tests.
    #[cfg(test)]
    pub(crate) probe: crate::tests::runs::RunsProbe,
}

/// The launches of a `ToolRuns`, by place.
pub(crate) struct Table {
    /// The places, each with its generation.
    places: Vec<Place>,
    /// The free places.
    free: Vec<u32>,
    /// The ends not taken yet.
    ended: Vec<(ToolRunId, ToolRunEnd)>,
    /// The launches the thread of every end looks at in its next round, whatever woke it: those
    /// just put in the table, and those whose end a thread of their own said.
    #[cfg(unix)]
    pub(crate) to_check: Vec<ToolRunId>,
    /// The deadlines of the launches in flight, the nearest first.
    #[cfg(unix)]
    pub(crate) deadlines: unix::Deadlines,
    /// The destruction started: the thread stops every tree and ends.
    pub(crate) closing: bool,
}

/// A place of the table.
struct Place {
    /// The generation of the place, raised at each freeing.
    generation: NonZeroU32,
    /// What it holds.
    state: PlaceState,
}

/// What a place holds.
enum PlaceState {
    /// Nothing.
    Free,
    /// A launch being made, outside the lock.
    Reserved,
    /// A launch in flight.
    Live(Run),
}

impl Table {
    /// A place reserved for a launch, its handle: refused past `max_in_flight`.
    fn reserve(&mut self, max_in_flight: u32) -> Result<ToolRunId, ToolRunRefused> {
        // Every place out of the free list is reserved or held by a launch.
        let in_flight = t3dd_base::saturated_u32(self.places.len().saturating_sub(self.free.len()));
        if in_flight >= max_in_flight {
            return Err(ToolRunRefused::Busy { in_flight });
        }
        let index = match self.free.pop() {
            Some(index) => index,
            None => {
                let index = u32::try_from(self.places.len())
                    .map_err(|_| ToolRunRefused::Busy { in_flight })?;
                self.places.push(Place {
                    generation: NonZeroU32::MIN,
                    state: PlaceState::Free,
                });
                index
            }
        };
        let place = self.place_mut(index);
        place.state = PlaceState::Reserved;
        let generation = place.generation;
        Ok(ToolRunId::from_raw(RawHandle::new(index, generation)))
    }

    /// The place of `index`; every index the table gives is one of its places.
    fn place_mut(&mut self, index: u32) -> &mut Place {
        let at = usize::try_from(index).unwrap_or(usize::MAX);
        match self.places.get_mut(at) {
            Some(place) => place,
            None => unreachable!("an index the table gave"),
        }
    }

    /// The place of `run`, while it is the one of this launch.
    fn place_of(&mut self, run: ToolRunId) -> Option<&mut Place> {
        let raw = run.raw();
        let place = self.places.get_mut(usize::try_from(raw.index()).ok()?)?;
        (place.generation == raw.generation()).then_some(place)
    }

    /// The launch `run` holds, while it is in flight.
    pub(crate) fn run_mut(&mut self, run: ToolRunId) -> Option<&mut Run> {
        match &mut self.place_of(run)?.state {
            PlaceState::Live(live) => Some(live),
            PlaceState::Free | PlaceState::Reserved => None,
        }
    }

    /// The launch at `index`, while one is in flight there, with its handle.
    #[cfg(unix)]
    pub(crate) fn run_at(&mut self, index: u32) -> Option<(ToolRunId, &mut Run)> {
        let at = usize::try_from(index).ok()?;
        let place = self.places.get_mut(at)?;
        let id = ToolRunId::from_raw(RawHandle::new(index, place.generation));
        match &mut place.state {
            PlaceState::Live(live) => Some((id, live)),
            PlaceState::Free | PlaceState::Reserved => None,
        }
    }

    /// The launches in flight, with their handles.
    pub(crate) fn runs_mut(&mut self) -> impl Iterator<Item = (ToolRunId, &mut Run)> {
        self.places
            .iter_mut()
            .enumerate()
            .filter_map(|(index, place)| match &mut place.state {
                PlaceState::Live(live) => Some((
                    ToolRunId::from_raw(RawHandle::new(
                        t3dd_base::saturated_u32(index),
                        place.generation,
                    )),
                    live,
                )),
                PlaceState::Free | PlaceState::Reserved => None,
            })
    }

    /// Puts the launch `live` in its reserved place.
    pub(crate) fn hold(&mut self, run: ToolRunId, live: Run) {
        if let Some(place) = self.place_of(run) {
            place.state = PlaceState::Live(live);
        }
    }

    /// Ends the launch `run`: its place freed, its generation raised, its end kept until it is
    /// taken.
    pub(crate) fn end(&mut self, run: ToolRunId, end: ToolRunEnd) {
        if let Some(place) = self.place_of(run) {
            place.state = PlaceState::Free;
            place.generation = place.generation.checked_add(1).unwrap_or(NonZeroU32::MIN);
            self.free.push(run.raw().index());
        }
        self.ended.push((run, end));
    }

    /// Takes the launch `run` out of its place, to end it: `None` when it is no longer in flight.
    #[cfg(unix)]
    pub(crate) fn take_run(&mut self, run: ToolRunId) -> Option<Run> {
        let place = self.place_of(run)?;
        match core::mem::replace(&mut place.state, PlaceState::Reserved) {
            PlaceState::Live(live) => {
                self.deadlines.remove(run.raw().index());
                Some(live)
            }
            other => {
                place.state = other;
                None
            }
        }
    }
}

impl Shared {
    /// Ends the launch `run` with `end`, and wakes the caller.
    pub(crate) fn end_now(&self, run: ToolRunId, end: ToolRunEnd) {
        self.table.locked().end(run, end);
        self.wake.wake();
    }
}

impl ToolRuns {
    /// One-shot launches, at most `max_in_flight` in flight (clamped to
    /// [`RUNS_IN_FLIGHT_LEAST`]..=[`RUNS_IN_FLIGHT_MOST`]), each end waking `wake`. No thread is
    /// born before the first launch.
    pub fn new(max_in_flight: NonZeroU32, wake: Box<dyn ServiceWaker>) -> ToolRuns {
        ToolRuns {
            shared: Arc::new(Shared {
                table: Mutex::new(Table {
                    places: Vec::new(),
                    free: Vec::new(),
                    ended: Vec::new(),
                    #[cfg(unix)]
                    to_check: Vec::new(),
                    #[cfg(unix)]
                    deadlines: unix::Deadlines::default(),
                    closing: false,
                }),
                wake,
                max_in_flight: max_in_flight
                    .get()
                    .clamp(RUNS_IN_FLIGHT_LEAST, RUNS_IN_FLIGHT_MOST),
                #[cfg(test)]
                probe: crate::tests::runs::RunsProbe::default(),
            }),
            backend: Backend::default(),
        }
    }

    /// Launches `launch` and returns at once its handle; past the capacity, `Busy`, nothing
    /// launched. A program missing, a deadline past [`RUN_DEADLINE_MOST`], an output file that
    /// exists, a group or a job not made: an end `NotLaunched`, handed as any end.
    ///
    /// # Errors
    ///
    /// `Busy` when the launches in flight reach the capacity.
    pub fn start(&self, launch: ToolLaunch) -> Result<ToolRunId, ToolRunRefused> {
        let run = self
            .shared
            .table
            .locked()
            .reserve(self.shared.max_in_flight)?;
        if LAUNCHES_NO_PROGRAM {
            self.shared.end_now(
                run,
                ToolRunEnd::NotLaunched {
                    reason: PLATFORM_LAUNCHES_NO_PROGRAM.to_owned(),
                },
            );
            return Ok(run);
        }
        let deadline = launch.deadline;
        match command_of(launch) {
            Ok((command, outputs)) => {
                self.backend
                    .start(&self.shared, run, command, outputs, deadline);
            }
            Err(reason) => self.shared.end_now(run, ToolRunEnd::NotLaunched { reason }),
        }
        Ok(run)
    }

    /// Sends `ask` to the whole group of `run` (Unix), while its leader is not reaped: whether it
    /// was sent. Under Windows, nothing: the console gives the event to the child already
    /// (`false`).
    pub fn ask_stop(&self, run: ToolRunId, ask: StopAsk) -> bool {
        self.backend.ask_stop(&self.shared, run, ask)
    }

    /// Stops the whole tree of `run` by force; its end is `Cancelled`. A launch no longer in
    /// flight is left as it is.
    pub fn cancel(&self, run: ToolRunId) {
        self.backend.cancel(&self.shared, run);
    }

    /// Makes the deadline of every launch in flight pass now: what a test does once its programs
    /// have done what it looks at, so that no speed of the machine changes what it sees.
    #[cfg(all(unix, any(test, all(feature = "test-support", debug_assertions))))]
    pub fn pass_deadlines(&self) {
        self.backend.pass_deadlines(&self.shared);
    }

    /// Hands the ends not taken yet into `into`, at a service point after a wake.
    pub fn take_ended(&self, into: &mut Vec<(ToolRunId, ToolRunEnd)>) {
        into.append(&mut self.shared.table.locked().ended);
    }
}

impl Drop for ToolRuns {
    fn drop(&mut self) {
        self.shared.table.locked().closing = true;
        self.backend.close(&self.shared);
    }
}

/// Waits for the end of `thread`, the one of every end, told to end just before; not when it is
/// the thread that asks. A wake may hold the last handle of a `ToolRuns`: its destruction then
/// runs on that thread, which cannot wait for itself. It stops and reaps the launches in flight
/// once the wake returns, then ends by itself.
fn join_unless_own(thread: JoinHandle<()>) {
    if thread.thread().id() != thread::current().id() {
        // A thread that fell has stopped nothing: the trees are stopped by the destruction of the
        // table, with the last handle of what it shares.
        let _joined = thread.join();
    }
}

/// The output files a launch made, removed when it is refused after they were made.
pub(crate) struct OutputFiles(Option<(PathBuf, PathBuf)>);

impl OutputFiles {
    /// Removes the files made: the launch is refused, nothing ran.
    pub(crate) fn remove(self) {
        if let Some((stdout, stderr)) = self.0 {
            // A file the system will not remove has no one to tell: the end says the refusal.
            let _removed = std::fs::remove_file(stdout);
            let _removed = std::fs::remove_file(stderr);
        }
    }
}

/// The command of `launch`: its program, its arguments, its folder, its variables added, its
/// streams, and the output files it made; or why nothing is launched, the files made removed.
fn command_of(launch: ToolLaunch) -> Result<(Command, OutputFiles), String> {
    if launch
        .deadline
        .is_some_and(|deadline| deadline.after > RUN_DEADLINE_MOST)
    {
        return Err(format!(
            "the deadline is longer than the longest, {} seconds",
            RUN_DEADLINE_MOST.as_secs()
        ));
    }
    let mut command = Command::new(&launch.program);
    command
        .args(launch.args)
        .current_dir(launch.folder)
        .envs(launch.env);
    let outputs = match launch.outputs {
        RunOutputs::Files { stdout, stderr } => {
            // The same file twice, by any path, is refused by the second making: the first
            // removed.
            let made = |path: &PathBuf| {
                File::create_new(path).map_err(|error| {
                    format!("the output file {} was not made: {error}", path.display())
                })
            };
            let out = made(&stdout)?;
            let err = match made(&stderr) {
                Ok(err) => err,
                Err(reason) => {
                    // Closed before it is removed: a file removed while open lives on until its
                    // last handle closes.
                    drop(out);
                    let _removed = std::fs::remove_file(&stdout);
                    return Err(reason);
                }
            };
            command.stdin(Stdio::null()).stdout(out).stderr(err);
            OutputFiles(Some((stdout, stderr)))
        }
        RunOutputs::Inherited => {
            #[cfg(unix)]
            command.stdin(Stdio::null());
            command.stdout(Stdio::inherit()).stderr(Stdio::inherit());
            OutputFiles(None)
        }
    };
    Ok((command, outputs))
}

/// The reason a launch refused by the system gives.
pub(crate) fn launch_refused(program: &std::ffi::OsStr, error: &std::io::Error) -> String {
    format!(
        "{} was not launched: {error}",
        std::path::Path::new(program).display()
    )
}

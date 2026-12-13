//! The transport of a provider by a child process (docs/design/core.md, amendment 74, points 4,
//! 7, 9, 10 and 11): `ChildTransport`, made by `provider_declaration`, implements
//! `ProviderTransport`; its three dedicated threads, born together at the first request and
//! living until `close` or its destruction:
//!
//! - `provider-transport`: the two lanes, the queue, the deadline, the launch, the last signal,
//!   the reaping, the files and the outcome;
//! - `provider-wait`: the wait for the end of the leader (`crate::wait`);
//! - `provider-read`: the error stream (`crate::stream`).
//!
//! At rest, the three sleep on a wait of the system: nothing wakes. None of the functions of
//! `ProviderTransport` waits: each hands its request to the thread of the transport and returns.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use t3dd_command::grammar::{ARGS_OPTION, CALL_ENTRY, CATALOG_ENTRY, DRY_RUN_OPTION};
use t3dd_command::{
    ProviderCall, ProviderCallId, ProviderDecl, ProviderOutcome, ProviderRead, ProviderReply,
    ProviderTransport, ServiceWaker,
};

use crate::bounds::{
    LONGEST_CALL_WAIT, NOT_LAUNCHED, OUTPUT_EXTENSION, OUTPUT_FOLDER, OUTPUT_NAME_TRIES,
    QUEUE_CAPACITY_MOST,
};
use crate::locked;
use crate::stream::{self, CallStream, ReaderControl, SharedStream};
use crate::tree::{Launched, Leader, LeaderEnd, TreeHeld};

/// Where a program that takes the transport says how to launch its provider and how long a call
/// may last: read on the thread of the transport, never on the thread of a caller.
pub trait LaunchSource: Send + Sync {
    /// How to launch the provider: read at each birth of the thread of the transport and at each
    /// reading of the catalogue (so at each `command.provider.enable`). An error is the reason,
    /// in clear, why nothing is launched.
    ///
    /// # Errors
    ///
    /// The reason nothing can be launched (no repository of the engine found, for the editor).
    fn describe(&self) -> Result<LaunchDescription, String>;

    /// The settings of a call: read at each call by the thread of the transport, and, for
    /// `stopped_look`, at each pause by the waiting thread. Reads only values the program holds
    /// already, without input or output.
    fn call_settings(&self) -> CallSettings;
}

/// How to launch the provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchDescription {
    /// The program launched.
    pub program: PathBuf,
    /// The folder where it is launched.
    pub folder: PathBuf,
    /// The words before the entry (`[t3dd_command::grammar::TOOL_ALIAS]` for `cargo xtask`;
    /// empty for a tool called directly).
    pub lead: Vec<OsString>,
    /// The capacity of the queue of the transport: one more call answers `Busy`.
    pub queue_capacity: NonZeroU32,
    /// The longest event line passed.
    pub event_line_bytes: NonZeroU32,
}

/// The settings of one call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallSettings {
    /// The deadline of a call.
    pub call_wait: Duration,
    /// The name of the setting of the deadline, said by `ProviderOutcome::TimedOut`.
    pub call_wait_setting: &'static str,
    /// The length of the end of the error stream kept (0: none).
    pub error_tail_bytes: u32,
    /// The pause before a child frozen from outside is looked at again.
    pub stopped_look: Duration,
}

/// The numbers of the transports of the process, counted from 1: the second word of the names of
/// their files.
static INSTANCES: AtomicU64 = AtomicU64::new(0);

/// The provider `name`, of the domains `domains`, served by a transport by a child process that
/// `launch` describes, its answers waking `wake`: the one way to make one. The list of the
/// domains of the provider has one source, `ProviderDecl::domains`, which the transport reads too
/// to know an event line. Nothing is launched, no thread is born.
pub fn provider_declaration(
    name: &'static str,
    domains: &'static [&'static str],
    launch: Box<dyn LaunchSource>,
    wake: Box<dyn ServiceWaker>,
) -> ProviderDecl {
    ProviderDecl {
        name,
        domains,
        transport: Box::new(ChildTransport::new(domains, launch)),
        wake,
    }
}

/// The transport of a provider by a child process: its lanes, its instance number, its launch
/// source, its threads once born.
pub struct ChildTransport {
    /// What the callers and the threads share.
    common: Arc<Common>,
    /// The lanes of the threads alive, and the thread of the transport of the generation closed
    /// last, not joined yet.
    lanes: Mutex<Lanes>,
}

/// What the callers and the threads of a transport share.
struct Common {
    /// How to launch the provider, and the settings of a call.
    source: Box<dyn LaunchSource>,
    /// The number of this transport in the process.
    instance: u64,
    /// The domains of the provider.
    domains: &'static [&'static str],
    /// The capacity of the queue, from the last description; 0 before the first, which admits as
    /// the greatest capacity does.
    capacity: AtomicU32,
    /// The calls and readings launched so far by every generation, never set back: the third word
    /// of the names of their files.
    calls: AtomicU64,
    /// What the threads did, for the tests.
    #[cfg(test)]
    probe: Arc<crate::tests::probe::Probe>,
}

/// The lanes to the thread of the transport.
#[derive(Default)]
struct Lanes {
    /// The threads alive.
    live: Option<Generation>,
    /// The thread of the transport of the generation closed last, joined by the next one.
    ended: Option<JoinHandle<LeftReader>>,
}

/// The threads born together, and the two lanes to them.
struct Generation {
    /// The lane of the requests.
    requests: Sender<Request>,
    /// The lane of the stops, and of the sign a request arrived.
    stops: Sender<Stop>,
    /// The thread of the transport.
    transport: JoinHandle<LeftReader>,
    /// The calls and readings this generation admitted and did not launch yet: its own count,
    /// which no other generation touches.
    admitted: Arc<AtomicU32>,
}

/// A reading thread left to end alone, under Windows: what a generation gives the next one.
#[cfg(windows)]
type LeftReader = Option<JoinHandle<()>>;

/// Under Unix, a drain bounded by what the pipe holds never leaves a reading thread.
#[cfg(unix)]
type LeftReader = ();

/// A request in the queue of the transport.
enum Request {
    /// A reading of the catalogue.
    Catalog {
        /// What is read at most.
        read: ProviderRead,
        /// Its answer.
        reply: ProviderReply,
    },
    /// A call.
    Call {
        /// The call.
        call: ProviderCall,
        /// Its answer.
        reply: ProviderReply,
    },
}

impl Request {
    /// The call it is, when it is one.
    fn call_id(&self) -> Option<ProviderCallId> {
        match self {
            Self::Call { call, .. } => Some(call.id),
            Self::Catalog { .. } => None,
        }
    }

    /// Its answer.
    fn into_reply(self) -> ProviderReply {
        match self {
            Self::Call { reply, .. } | Self::Catalog { reply, .. } => reply,
        }
    }
}

/// What reaches the thread of the transport on the lane it waits on.
pub(crate) enum Stop {
    /// A request is in the lane of the requests.
    Arrived,
    /// A call is cancelled.
    Cancel(ProviderCallId),
    /// Every call is stopped, then the threads end.
    Close,
    /// The leader of the call in flight ended, as the waiting thread saw it.
    LeaderEnded(LeaderEnd),
    /// The pipe of the error stream ended.
    StreamEnded,
    /// The drain asked is done.
    #[cfg(unix)]
    Drained,
    /// The reading thread of this number ended, whatever stopped it: its drain counts as done, and
    /// the stream of a call in flight as ended, unless its pipe was never taken and is handed to
    /// another.
    ReaderGone(u64),
}

/// Answers `reply` that nothing was launched, for `reason`.
fn not_launched(reply: ProviderReply, reason: String) {
    reply.answer(ProviderOutcome::Failed {
        error_tail: reason,
        exit: NOT_LAUNCHED.to_owned(),
    });
}

impl ChildTransport {
    /// The transport of a provider of `domains` that `source` describes; nothing launched, no
    /// thread born.
    fn new(domains: &'static [&'static str], source: Box<dyn LaunchSource>) -> Self {
        let instance = INSTANCES.fetch_add(1, Ordering::Relaxed) + 1;
        #[cfg(test)]
        let probe = crate::tests::probe::Probe::made();
        Self {
            common: Arc::new(Common {
                source,
                instance,
                domains,
                capacity: AtomicU32::new(0),
                calls: AtomicU64::new(0),
                #[cfg(test)]
                probe,
            }),
            lanes: Mutex::new(Lanes::default()),
        }
    }

    /// The number of this transport in the process, counted from 1: a word of the names of its
    /// files.
    pub fn instance(&self) -> u64 {
        self.common.instance
    }

    /// Hands `request` to the thread of the transport: born at the first, born again when it
    /// fell; `Busy` when the queue is full.
    fn submit(&self, request: Request) {
        let mut lanes = locked(&self.lanes);
        let refused = match self.hand(&mut lanes, request) {
            Ok(()) => return,
            Err(Refused::Dead(request)) => {
                // The thread of the transport fell: it is born again, once.
                let dead = lanes.live.take();
                lanes.ended = dead.map(|generation| generation.transport);
                match self.hand(&mut lanes, request) {
                    Ok(()) => return,
                    Err(refused) => refused,
                }
            }
            Err(refused) => refused,
        };
        drop(lanes);
        match refused {
            Refused::Busy(request) | Refused::Dead(request) => {
                request.into_reply().answer(ProviderOutcome::Busy);
            }
            Refused::Unborn(request, reason) => not_launched(request.into_reply(), reason),
        }
    }

    /// Hands `request` to the threads alive, born first when none is.
    fn hand(&self, lanes: &mut Lanes, request: Request) -> Result<(), Refused> {
        let generation = match lanes.live.take() {
            // A thread fallen is seen before its count, which would refuse for ever.
            Some(generation) if generation.transport.is_finished() => {
                lanes.live = Some(generation);
                return Err(Refused::Dead(request));
            }
            Some(generation) => generation,
            None => match self.birth(&mut lanes.ended) {
                Ok(generation) => generation,
                Err(error) => {
                    return Err(Refused::Unborn(
                        request,
                        format!(
                            "the thread of the transport of the provider could not be born: {error}"
                        ),
                    ));
                }
            },
        };
        let generation = lanes.live.insert(generation);
        if !self.admit(&generation.admitted) {
            return Err(Refused::Busy(request));
        }
        match generation.requests.send(request) {
            Ok(()) => {
                // The thread of the transport fallen since: the request it will never read is
                // let go with its channel, and answers by itself.
                let _told = generation.stops.send(Stop::Arrived);
                Ok(())
            }
            Err(mpsc::SendError(request)) => {
                generation.admitted.fetch_sub(1, Ordering::AcqRel);
                Err(Refused::Dead(request))
            }
        }
    }

    /// Admits one more request in `admitted`, the count of a generation, against the capacity of
    /// the queue (the greatest capacity before the first description: bounded, and nothing refused
    /// wrongly): whether there was room.
    fn admit(&self, admitted: &AtomicU32) -> bool {
        let capacity = match self.common.capacity.load(Ordering::Acquire) {
            0 => QUEUE_CAPACITY_MOST,
            described => described,
        };
        admitted
            .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                (count < capacity).then_some(count + 1)
            })
            .is_ok()
    }

    /// Makes the thread of the transport of a new generation, which joins the thread of the
    /// generation before, taken from `ended` only once the new one is born: a birth refused leaves
    /// it there, to be joined later.
    fn birth(&self, ended: &mut Option<JoinHandle<LeftReader>>) -> io::Result<Generation> {
        let (requests, requests_in) = mpsc::channel();
        let (stops, stops_in) = mpsc::channel();
        let (earlier_out, earlier_in) = mpsc::channel::<Option<JoinHandle<LeftReader>>>();
        let common = Arc::clone(&self.common);
        let admitted = Arc::new(AtomicU32::new(0));
        let counted = Arc::clone(&admitted);
        let helpers_stops = stops.clone();
        let transport = thread::Builder::new()
            .name("provider-transport".to_owned())
            .spawn(move || {
                // The generation before ends first: never two reading threads at work.
                let earlier = earlier_in.recv().ok().flatten();
                let inherited = earlier.and_then(|earlier| earlier.join().ok());
                Transporter::born(
                    common,
                    counted,
                    requests_in,
                    stops_in,
                    helpers_stops,
                    inherited,
                )
                .serve()
            })?;
        // The thread born holds the receiving end until it read it.
        let _given = earlier_out.send(ended.take());
        Ok(Generation {
            requests,
            stops,
            transport,
            admitted,
        })
    }
}

/// Why a request was not handed.
enum Refused {
    /// The queue is full.
    Busy(Request),
    /// The thread of the transport fell.
    Dead(Request),
    /// The thread of the transport could not be born, for the reason.
    Unborn(Request, String),
}

impl ProviderTransport for ChildTransport {
    fn read_catalog(&self, read: ProviderRead, reply: ProviderReply) {
        self.submit(Request::Catalog { read, reply });
    }

    fn call(&self, call: ProviderCall, reply: ProviderReply) {
        self.submit(Request::Call { call, reply });
    }

    fn cancel(&self, call: ProviderCallId) {
        if let Some(generation) = locked(&self.lanes).live.as_ref() {
            // A thread fallen holds no call any more: each answered by itself.
            let _told = generation.stops.send(Stop::Cancel(call));
        }
    }

    fn close(&self) {
        let mut lanes = locked(&self.lanes);
        if let Some(generation) = lanes.live.take() {
            let _told = generation.stops.send(Stop::Close);
            lanes.ended = Some(generation.transport);
        }
    }
}

impl Drop for ChildTransport {
    fn drop(&mut self) {
        let lanes = core::mem::take(&mut *locked(&self.lanes));
        if let Some(generation) = lanes.live {
            let _told = generation.stops.send(Stop::Close);
            // A reading thread left under Windows is not waited for.
            let _left = generation.transport.join();
        }
        if let Some(ended) = lanes.ended {
            let _left = ended.join();
        }
    }
}

/// How a call in flight was stopped before its end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stopped {
    /// Cancelled, or closed with the transport.
    Cancelled,
    /// Past its deadline.
    TimedOut,
}

/// Where a call in flight is.
enum Phase {
    /// Its leader runs.
    Running,
    /// Its leader ended and was reaped; the drain of its stream is asked (Unix), or the end of its
    /// stream is awaited until its deadline, and at least a short while after the end of its
    /// leader (Windows).
    Ending {
        /// The status of the leader, or why its end could not be awaited.
        status: io::Result<ExitStatus>,
        /// When the thread of the transport saw its end.
        #[cfg(windows)]
        at: Instant,
    },
}

/// The call in flight.
struct Flight {
    /// The call, or `None` for a reading of the catalogue.
    id: Option<ProviderCallId>,
    /// Its tree, held until its reaping.
    tree: TreeHeld,
    /// The file of its standard output, removed with the call, whatever its end.
    output: OutputFile,
    /// The most bytes read of its output.
    most_bytes: u64,
    /// When it was launched.
    launched: Instant,
    /// Its deadline.
    deadline: Instant,
    /// Its settings, read at its launch.
    settings: CallSettings,
    /// How it was stopped, when it was.
    stopped: Option<Stopped>,
    /// Where it is.
    phase: Phase,
    /// Its error stream ended.
    stream_ended: bool,
}

impl Flight {
    /// Until when the thread of the transport waits for a stop: the deadline while the leader runs
    /// unstopped; under Windows, while the end of the stream is awaited, the deadline, and at least
    /// `STREAM_END_WAIT` after the end of the leader, so that a call stopped at its deadline or
    /// cancelled leaves no reading thread for the few instants its pipe takes to end; nothing
    /// otherwise.
    fn waits_until(&self) -> Option<Instant> {
        match &self.phase {
            Phase::Running if self.stopped.is_none() => Some(self.deadline),
            #[cfg(windows)]
            Phase::Ending { at, .. } => {
                Some(self.deadline.max(*at + crate::bounds::STREAM_END_WAIT))
            }
            _ => None,
        }
    }
}

/// The file of the standard output of a call: removed with it, at its end, at the fall of the
/// thread of the transport, whatever happens.
struct OutputFile(PathBuf);

impl Drop for OutputFile {
    fn drop(&mut self) {
        // A file gone already, or a folder the system took back: nothing left to remove.
        let _removed = fs::remove_file(&self.0);
    }
}

/// The words after the lead of a launch.
enum Words<'a> {
    /// A reading of the catalogue.
    Catalog,
    /// A call.
    Call(&'a ProviderCall),
}

/// The thread of the transport and what it holds.
struct Transporter {
    /// What it shares with the callers.
    common: Arc<Common>,
    /// The requests this generation admitted and did not launch yet.
    admitted: Arc<AtomicU32>,
    /// The lane of the requests.
    requests: Receiver<Request>,
    /// The lane it waits on.
    stops: Receiver<Stop>,
    /// The queue, in the order of arrival.
    queue: VecDeque<Request>,
    /// The last description of the launch, or why there is none.
    description: Result<LaunchDescription, String>,
    /// The case shared with the reading thread.
    stream: SharedStream,
    /// The reading thread, once born.
    reader: Option<(ReaderControl, JoinHandle<()>)>,
    /// The waiting thread and its lane, once born.
    waiter: Option<(Sender<Leader>, JoinHandle<()>)>,
    /// Why the waiting thread could not be born; the reading thread is born again at each launch.
    unborn: Option<String>,
    /// The number of the last reading thread born: the end of an earlier one is not its end.
    reader_number: u64,
    /// The folder of the files of the calls.
    folder: PathBuf,
    /// The call in flight.
    flight: Option<Flight>,
    /// Every call is stopped, then the threads end.
    closing: bool,
    /// The reading thread is left with the stream of an earlier call held outside its job, or a
    /// reading thread of an earlier generation is: calls are refused until it ends.
    #[cfg(windows)]
    left: bool,
    /// The journal said the reading thread is left.
    #[cfg(windows)]
    left_said: bool,
    /// The reading thread of an earlier generation, left, not ended yet.
    #[cfg(windows)]
    inherited: Option<JoinHandle<()>>,
    /// The lane a reading thread born again tells its ends on.
    helpers_stops: Sender<Stop>,
}

/// The reason a call is refused while a reading thread is left, under Windows.
#[cfg(windows)]
pub(crate) const LEFT_REASON: &str =
    "the error stream of an earlier call is still held outside its job";

impl Transporter {
    /// The thread of the transport at its birth: the old files removed, the launch described, the
    /// reading and waiting threads born.
    fn born(
        common: Arc<Common>,
        admitted: Arc<AtomicU32>,
        requests: Receiver<Request>,
        stops: Receiver<Stop>,
        helpers_stops: Sender<Stop>,
        inherited: Option<LeftReader>,
    ) -> Self {
        let folder = std::env::temp_dir().join(OUTPUT_FOLDER);
        remove_old_outputs(&folder);
        let stream = CallStream::shared(common.domains);
        #[cfg(test)]
        {
            locked(&stream).probe = Some(Arc::clone(&common.probe));
        }
        #[cfg(windows)]
        let inherited = inherited.flatten();
        #[cfg(unix)]
        let () = inherited.unwrap_or_default();
        let mut transporter = Self {
            common,
            admitted,
            requests,
            stops,
            queue: VecDeque::new(),
            description: Err(String::new()),
            stream,
            reader: None,
            waiter: None,
            unborn: None,
            reader_number: 0,
            folder,
            flight: None,
            closing: false,
            #[cfg(windows)]
            left: inherited.is_some(),
            #[cfg(windows)]
            left_said: false,
            #[cfg(windows)]
            inherited,
            helpers_stops,
        };
        transporter.describe();
        transporter.bear_helpers();
        transporter
    }

    /// Bears the waiting thread, whose refusal is kept as the reason every call fails, and, unless
    /// a reading thread of an earlier generation is still left, the reading thread, tried again at
    /// each launch when refused.
    fn bear_helpers(&mut self) {
        #[cfg(windows)]
        if let Some(inherited) = self.inherited.take_if(|left| left.is_finished()) {
            let _ended = inherited.join();
            self.left = false;
        }
        match spawn_waiter(Arc::clone(&self.common), self.helpers_stops.clone()) {
            Ok(waiter) => self.waiter = Some(waiter),
            Err(error) => self.unborn = Some(error.to_string()),
        }
        #[cfg(windows)]
        let reader_free = self.inherited.is_none();
        #[cfg(unix)]
        let reader_free = true;
        if reader_free {
            // Refused, it is tried again at the next launch, which says the reason.
            let _born = self.bear_reader();
        }
        #[cfg(test)]
        self.common.probe.threads_born(
            1 + usize::from(self.waiter.is_some()) + usize::from(self.reader.is_some()),
        );
    }

    /// Reads the description of the launch again: the capacity of the queue and the longest event
    /// line take effect from now.
    fn describe(&mut self) {
        self.description = self.common.source.describe();
        if let Ok(description) = &self.description {
            self.common
                .capacity
                .store(description.queue_capacity.get(), Ordering::Release);
            locked(&self.stream).line_bytes =
                usize::try_from(description.event_line_bytes.get()).unwrap_or(usize::MAX);
        }
    }

    /// Serves the requests and the stops until closed; gives a reading thread left, under Windows.
    fn serve(mut self) -> LeftReader {
        loop {
            let heard = match self.flight.as_ref().and_then(Flight::waits_until) {
                Some(deadline) => match self
                    .stops
                    .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                {
                    Ok(stop) => Some(stop),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => Some(Stop::Close),
                },
                None => Some(self.stops.recv().unwrap_or(Stop::Close)),
            };
            #[cfg(test)]
            self.common.probe.transport_round();
            match heard {
                Some(stop) => self.hear(stop),
                None => self.deadline_passed(),
            }
            if self.flight.is_none() {
                if self.closing {
                    return self.end();
                }
                self.launch_next();
            }
        }
    }

    /// Takes a stop.
    fn hear(&mut self, stop: Stop) {
        match stop {
            Stop::Arrived => self.take_arrivals(),
            Stop::Cancel(id) => self.cancel(id),
            Stop::Close => self.close(),
            Stop::LeaderEnded(end) => self.leader_ended(end),
            Stop::StreamEnded => self.stream_ended(),
            Stop::ReaderGone(number) => self.reader_gone(number),
            #[cfg(unix)]
            Stop::Drained => {
                if self
                    .flight
                    .as_ref()
                    .is_some_and(|flight| matches!(flight.phase, Phase::Ending { .. }))
                {
                    self.finish();
                }
            }
        }
    }

    /// The reading thread `number` is gone (an earlier one, replaced already, is let be): it is
    /// joined. A call in flight whose pipe it never took has the pipe handed to a reading thread
    /// born again, drained when its leader ended already; failing that, the pipe is closed, so that
    /// its writers meet the end of the pipe rather than a pipe full. Otherwise the stream of the
    /// call counts as ended, and its drain as done.
    fn reader_gone(&mut self, number: u64) {
        if number != self.reader_number {
            return;
        }
        self.drop_reader();
        #[cfg(windows)]
        self.left_freed();
        let Some(ending) = self
            .flight
            .as_ref()
            .map(|flight| matches!(flight.phase, Phase::Ending { .. }))
        else {
            return;
        };
        if self.rescue_pipe(ending) {
            return;
        }
        if let Some(flight) = self.flight.as_mut() {
            flight.stream_ended = true;
        }
        if ending {
            self.finish();
        }
    }

    /// Lets the reading thread go: its control first, so that one still alive sees its pair
    /// closed, then the thread joined.
    fn drop_reader(&mut self) {
        if let Some((control, handle)) = self.reader.take() {
            drop(control);
            #[cfg(test)]
            self.common.probe.release_gone();
            let _joined = handle.join();
        }
    }

    /// The pipe of a call in flight still in the case, its reading thread gone without taking it:
    /// handed to a reading thread born again, drained when `ending` (the leader ended), or, failing
    /// that, closed, so that its writers meet the end of the pipe rather than a pipe full.
    /// Whether a reading thread holds it again.
    fn rescue_pipe(&mut self, ending: bool) -> bool {
        if locked(&self.stream).pipe.is_none() {
            return false;
        }
        if self.hand_pipe_again(ending) {
            return true;
        }
        locked(&self.stream).pipe = None;
        false
    }

    /// Bears a reading thread and hands it the pipe in the case, then the drain when `drain`
    /// (Unix): whether it holds the pipe.
    fn hand_pipe_again(&mut self, drain: bool) -> bool {
        if self.bear_reader().is_err() {
            return false;
        }
        let Some((reader, _)) = self.reader.as_ref() else {
            return false;
        };
        if reader.give().is_err() {
            return false;
        }
        #[cfg(unix)]
        if drain && reader.drain().is_err() {
            return false;
        }
        // Under Windows, the end of the pipe follows the job: no drain.
        #[cfg(windows)]
        let _drained_by_its_end = drain;
        true
    }

    /// Hands the pipe in the case to the reading thread; one dead whose end was not heard yet is
    /// joined and replaced first: whether a reading thread holds the pipe.
    fn give_pipe(&mut self) -> bool {
        if self
            .reader
            .as_ref()
            .is_some_and(|(reader, _)| reader.give().is_ok())
        {
            return true;
        }
        self.drop_reader();
        self.hand_pipe_again(false)
    }

    /// Moves the requests arrived to the queue, in their order.
    fn take_arrivals(&mut self) {
        self.queue.extend(self.requests.try_iter());
    }

    /// Cancels `id`: skipped while it waits, its tree stopped in flight; nothing for a call it
    /// does not know.
    fn cancel(&mut self, id: ProviderCallId) {
        #[cfg(test)]
        if self
            .common
            .probe
            .fall_at_cancel
            .swap(false, Ordering::SeqCst)
        {
            panic!("the thread of the transport falls at a cancel, as a test asks");
        }
        self.take_arrivals();
        if let Some(at) = self
            .queue
            .iter()
            .position(|request| request.call_id() == Some(id))
        {
            if let Some(request) = self.queue.remove(at) {
                self.admitted.fetch_sub(1, Ordering::AcqRel);
                request
                    .into_reply()
                    .answer(ProviderOutcome::Cancelled { started: false });
            }
            return;
        }
        if let Some(flight) = self.flight.as_mut()
            && flight.id == Some(id)
        {
            stop_flight(flight, Stopped::Cancelled);
        }
    }

    /// Stops every call: those waiting answered cancelled before they left, the one in flight
    /// stopped; the threads end once it ends.
    fn close(&mut self) {
        self.take_arrivals();
        self.closing = true;
        for request in self.queue.drain(..) {
            self.admitted.fetch_sub(1, Ordering::AcqRel);
            request
                .into_reply()
                .answer(ProviderOutcome::Cancelled { started: false });
        }
        if let Some(flight) = self.flight.as_mut() {
            stop_flight(flight, Stopped::Cancelled);
        }
    }

    /// The deadline passed: the tree of the call in flight stopped; under Windows, while the end
    /// of its stream was awaited, the reading thread left and the call ended with what was read.
    fn deadline_passed(&mut self) {
        let Some(flight) = self.flight.as_mut() else {
            return;
        };
        match flight.phase {
            Phase::Running => stop_flight(flight, Stopped::TimedOut),
            Phase::Ending { .. } => {
                #[cfg(windows)]
                {
                    self.left = true;
                }
                self.finish();
            }
        }
    }

    /// The leader of the call in flight ended: the last signal to its tree, its reaping, then the
    /// drain of its stream (Unix) or the end of its stream awaited (Windows).
    fn leader_ended(&mut self, end: LeaderEnd) {
        let Some(flight) = self.flight.as_mut() else {
            return;
        };
        flight.tree.last_signal();
        flight.phase = Phase::Ending {
            status: flight.tree.reap(end),
            #[cfg(windows)]
            at: Instant::now(),
        };
        // A drain refused: the reading thread is dead, its end maybe not heard yet; a pipe it never
        // took goes to one born again, drained.
        #[cfg(unix)]
        let finished = if self
            .reader
            .as_ref()
            .is_some_and(|(reader, _)| reader.drain().is_ok())
        {
            false
        } else {
            self.drop_reader();
            !self.rescue_pipe(true)
        };
        #[cfg(windows)]
        let finished = flight.stream_ended;
        if finished {
            self.finish();
        }
    }

    /// The pipe of the error stream ended: noted for the call in flight; under Windows, its end
    /// awaited ends the call, and the end of a reading thread left frees the next calls.
    fn stream_ended(&mut self) {
        let Some(flight) = self.flight.as_mut() else {
            #[cfg(windows)]
            self.left_freed();
            return;
        };
        flight.stream_ended = true;
        #[cfg(windows)]
        if matches!(flight.phase, Phase::Ending { .. }) {
            self.finish();
        }
    }

    /// Launches the requests of the queue, in their order, until one is in flight.
    fn launch_next(&mut self) {
        while self.flight.is_none() && !self.closing {
            let Some(request) = self.queue.pop_front() else {
                return;
            };
            self.admitted.fetch_sub(1, Ordering::AcqRel);
            let (launched, id, most_bytes, reply) = match request {
                Request::Catalog { read, reply } => {
                    self.describe();
                    (self.launch(&Words::Catalog), None, read.most_bytes, reply)
                }
                Request::Call { call, reply } => (
                    self.launch(&Words::Call(&call)),
                    Some(call.id),
                    call.most_bytes,
                    reply,
                ),
            };
            match launched {
                Ok(launched) => self.take_flight(launched, id, most_bytes, reply),
                Err(reason) => not_launched(reply, reason),
            }
        }
    }

    /// Launches the provider with `words`: the tree, its file and its settings, or why nothing
    /// was launched.
    fn launch(
        &mut self,
        words: &Words<'_>,
    ) -> Result<(Launched, OutputFile, CallSettings), String> {
        if let Some(reason) = &self.unborn {
            return Err(format!(
                "a thread of the transport of the provider could not be born: {reason}"
            ));
        }
        #[cfg(windows)]
        self.free_left_reader()?;
        self.bear_reader()?;
        let description = self.description.as_ref().map_err(Clone::clone)?;
        let settings = self.common.source.call_settings();
        if settings.call_wait > LONGEST_CALL_WAIT {
            return Err(format!(
                "the deadline of a call, {}, is {} ms, past the longest wait of any call, {} ms",
                settings.call_wait_setting,
                settings.call_wait.as_millis(),
                LONGEST_CALL_WAIT.as_millis()
            ));
        }
        let mut command = Command::new(&description.program);
        command.args(&description.lead);
        match words {
            Words::Catalog => {
                command.arg(CATALOG_ENTRY);
            }
            Words::Call(call) => {
                command
                    .arg(CALL_ENTRY)
                    .arg(&*call.command)
                    .arg(ARGS_OPTION)
                    .arg(&*call.args);
                if call.dry_run {
                    command.arg(DRY_RUN_OPTION);
                }
            }
        }
        command.current_dir(&description.folder);
        let (file, path) = self.new_output()?;
        let output = OutputFile(path);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::from(file))
            .stderr(Stdio::piped());
        match TreeHeld::launch(command) {
            Ok(launched) => {
                #[cfg(test)]
                let launched = {
                    let mut launched = launched;
                    launched.tree.probe = Some(Arc::clone(&self.common.probe));
                    launched
                };
                Ok((launched, output, settings))
            }
            Err(error) => {
                drop(output);
                Err(format!(
                    "the provider could not be launched, {}: {error}",
                    description.program.display()
                ))
            }
        }
    }

    /// Makes the file of the output of the next call, named by the process, the instance and the
    /// number of the call: a name already taken (a file still held, the rest of a process fallen
    /// under the same number) is skipped for the next number, never written over, at most
    /// `OUTPUT_NAME_TRIES` times.
    fn new_output(&self) -> Result<(File, PathBuf), String> {
        let mut taken = None;
        for _ in 0..OUTPUT_NAME_TRIES {
            let number = self.common.calls.fetch_add(1, Ordering::Relaxed) + 1;
            let path = self.folder.join(format!(
                "{}-{}-{number}.{OUTPUT_EXTENSION}",
                std::process::id(),
                self.common.instance,
            ));
            // The folder is made again only when missing: one call to the system per launch
            // otherwise.
            let made = File::create_new(&path).or_else(|error| {
                if error.kind() == io::ErrorKind::NotFound {
                    fs::create_dir_all(&self.folder).and_then(|()| File::create_new(&path))
                } else {
                    Err(error)
                }
            });
            match made {
                Ok(file) => return Ok((file, path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => taken = Some(path),
                Err(error) => {
                    return Err(format!(
                        "the file of the output of the call, {}, could not be made: {error}",
                        path.display()
                    ));
                }
            }
        }
        Err(format!(
            "the file of the output of the call could not be made: {OUTPUT_NAME_TRIES} names taken, the last {}",
            taken.map_or_else(String::new, |path| path.display().to_string())
        ))
    }

    /// Takes the call `launched` in flight: its reply and its pipe in the case, the pipe given to
    /// the reading thread, the leader to the waiting thread.
    fn take_flight(
        &mut self,
        (launched, output, settings): (Launched, OutputFile, CallSettings),
        id: Option<ProviderCallId>,
        most_bytes: u64,
        reply: ProviderReply,
    ) {
        let Launched {
            tree,
            leader,
            stderr,
        } = launched;
        // A test hands the stream of a child it launched outside any job in place of the call's.
        #[cfg(test)]
        let stderr = self.common.probe.foreign_stream().unwrap_or(stderr);
        {
            let mut case = locked(&self.stream);
            case.tail
                .reset(usize::try_from(settings.error_tail_bytes).unwrap_or(usize::MAX));
            case.cut_lines = 0;
            case.pipe = Some(stderr);
            case.reply = Some(reply);
        }
        let waited = self.give_pipe()
            && self
                .waiter
                .as_ref()
                .is_some_and(|(waiter, _)| waiter.send(leader).is_ok());
        let launched_at = Instant::now();
        if !waited {
            // The tree stopped and reaped by its destruction, the file removed, the call failed.
            drop(tree);
            drop(output);
            let reply = {
                let mut case = locked(&self.stream);
                case.pipe = None;
                case.reply.take()
            };
            if let Some(reply) = reply {
                not_launched(
                    reply,
                    "a thread of the transport of the provider is gone".to_owned(),
                );
            }
            return;
        }
        self.flight = Some(Flight {
            id,
            tree,
            output,
            most_bytes,
            launched: launched_at,
            deadline: launched_at + settings.call_wait,
            settings,
            stopped: None,
            phase: Phase::Running,
            stream_ended: false,
        });
        #[cfg(test)]
        if let Some(flight) = &self.flight {
            self.common.probe.output(&flight.output.0);
        }
        #[cfg(test)]
        if self.common.probe.launched() {
            panic!("the thread of the transport falls with a call in flight, as a test asks");
        }
    }

    /// Ends the call in flight: its reply taken from the case, its outcome given, its file
    /// removed.
    fn finish(&mut self) {
        let Some(flight) = self.flight.take() else {
            return;
        };
        let reply = locked(&self.stream).reply.take();
        // The end kept becomes text once, for an outcome `Failed` only.
        let outcome = outcome_of(&flight, || locked(&self.stream).tail.text());
        #[cfg(test)]
        if let ProviderOutcome::Written(written) = &outcome {
            self.common.probe.output_read(written.len());
        }
        drop(flight);
        if let Some(reply) = reply {
            reply.answer(outcome);
        }
        #[cfg(windows)]
        if self.left && !self.left_said {
            self.left_said = true;
            t3dd_journal::journal!(
                warn,
                "command",
                "{}: the next calls of the provider are refused until it ends",
                LEFT_REASON
            );
        }
    }

    /// Under Windows: a reading thread left refuses the call; one of an earlier generation, ended,
    /// is joined and the reading thread born.
    #[cfg(windows)]
    fn free_left_reader(&mut self) -> Result<(), String> {
        if self.inherited.as_ref().is_some_and(JoinHandle::is_finished) {
            if let Some(inherited) = self.inherited.take() {
                let _ended = inherited.join();
            }
            self.left_freed();
        }
        if self.left {
            return Err(LEFT_REASON.to_owned());
        }
        Ok(())
    }

    /// Under Windows: no reading thread is left any more, and the next one left will be said.
    #[cfg(windows)]
    fn left_freed(&mut self) {
        self.left = false;
        self.left_said = false;
    }

    /// Bears the reading thread again when the one before is gone (joined then): never two at
    /// once; a call is refused, with the reason, when the system refuses it.
    fn bear_reader(&mut self) -> Result<(), String> {
        if self.reader.is_none() {
            let number = self.reader_number + 1;
            let reader =
                stream::spawn_reader(Arc::clone(&self.stream), self.helpers_stops.clone(), number)
                    .map_err(|error| {
                        format!("the reading thread of the transport could not be born: {error}")
                    })?;
            self.reader = Some(reader);
            self.reader_number = number;
        }
        Ok(())
    }

    /// Ends the waiting thread: its lane let go, then joined.
    fn end_waiter(&mut self) {
        if let Some((waiter, handle)) = self.waiter.take() {
            drop(waiter);
            let _joined = handle.join();
        }
    }

    /// Ends the threads of this generation: the reading thread told to stop and joined, the
    /// waiting thread let go and joined.
    #[cfg(unix)]
    fn end(mut self) -> LeftReader {
        self.end_waiter();
        if let Some((reader, handle)) = self.reader.take() {
            let _told = reader.close();
            let _joined = handle.join();
        }
    }

    /// Ends the threads of this generation: the waiting thread let go and joined, the reading
    /// thread let go and joined unless it is left: then it is given to the next generation, with
    /// one inherited and not ended yet.
    #[cfg(windows)]
    fn end(mut self) -> LeftReader {
        self.end_waiter();
        if let Some((reader, handle)) = self.reader.take() {
            drop(reader);
            if self.left {
                return Some(handle);
            }
            let _joined = handle.join();
        }
        self.inherited.take()
    }
}

/// Stops the tree of `flight`, still running, for `why`; a call stopped already keeps its first
/// reason.
fn stop_flight(flight: &mut Flight, why: Stopped) {
    if flight.stopped.is_some() || !matches!(flight.phase, Phase::Running) {
        return;
    }
    flight.stopped = Some(why);
    flight.tree.last_signal();
}

/// The outcome of `flight` ended, `tail` the end of its error stream as text.
fn outcome_of(flight: &Flight, tail: impl FnOnce() -> String) -> ProviderOutcome {
    match flight.stopped {
        Some(Stopped::Cancelled) => return ProviderOutcome::Cancelled { started: true },
        Some(Stopped::TimedOut) => {
            return ProviderOutcome::TimedOut {
                waited_ms: u64::try_from(flight.launched.elapsed().as_millis()).unwrap_or(u64::MAX),
                setting: flight.settings.call_wait_setting,
            };
        }
        None => {}
    }
    let status = match &flight.phase {
        Phase::Ending {
            status: Ok(status), ..
        } => *status,
        Phase::Ending {
            status: Err(error), ..
        } => {
            return ProviderOutcome::Failed {
                error_tail: tail(),
                exit: format!("the end of the provider could not be awaited: {error}"),
            };
        }
        Phase::Running => {
            return ProviderOutcome::Failed {
                error_tail: tail(),
                exit: "the provider did not end".to_owned(),
            };
        }
    };
    // One opening: its length read from it, then its bytes.
    let read = File::open(&flight.output.0).and_then(|file| {
        let bytes = file.metadata()?.len();
        if bytes > flight.most_bytes || bytes == 0 {
            return Ok(Err(bytes));
        }
        read_at_most(file, bytes, flight.most_bytes)
    });
    match read {
        Ok(Ok(written)) => ProviderOutcome::Written(written),
        Ok(Err(0)) => ProviderOutcome::Failed {
            error_tail: tail(),
            exit: status.to_string(),
        },
        Ok(Err(bytes)) => ProviderOutcome::TooLarge { bytes },
        Err(error) => ProviderOutcome::Failed {
            error_tail: tail(),
            exit: format!("{status}; its output could not be read: {error}"),
        },
    }
}

/// Reads `file`, `expected` bytes long when its length was read, and never more than `most`
/// and one byte: a holder of it outside the tree may write on after its length was read. Its
/// bytes, or how many it holds at least when they pass `most`.
pub(crate) fn read_at_most(
    file: impl Read,
    expected: u64,
    most: u64,
) -> io::Result<Result<Vec<u8>, u64>> {
    let mut written = Vec::with_capacity(usize::try_from(expected.min(most)).unwrap_or(0));
    file.take(most.saturating_add(1))
        .read_to_end(&mut written)?;
    let bytes = u64::try_from(written.len()).unwrap_or(u64::MAX);
    Ok(if bytes > most {
        Err(bytes)
    } else {
        Ok(written)
    })
}

/// Removes the files of `folder` older than the longest wait of any call: no call of any program
/// lives longer.
fn remove_old_outputs(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .ok()
            .filter(fs::Metadata::is_file)
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|written| now.duration_since(written).ok())
            .is_some_and(|age| age > LONGEST_CALL_WAIT);
        if old {
            let _removed = fs::remove_file(entry.path());
        }
    }
}

/// Makes the waiting thread: it waits for each leader given, and tells its end on `stops`.
fn spawn_waiter(
    common: Arc<Common>,
    stops: Sender<Stop>,
) -> io::Result<(Sender<Leader>, JoinHandle<()>)> {
    let (leaders, leaders_in) = mpsc::channel::<Leader>();
    let handle = thread::Builder::new()
        .name("provider-wait".to_owned())
        .spawn(move || {
            while let Ok(leader) = leaders_in.recv() {
                #[cfg(test)]
                common.probe.waiter_round();
                let end = wait_for(leader, &common);
                // The thread of the transport gone: under Windows, the child let go with the
                // message is killed (`KillOnDrop`).
                if stops.send(Stop::LeaderEnded(end)).is_err() {
                    return;
                }
            }
        })?;
    Ok((leaders, handle))
}

/// Waits for the end of the leader numbered `leader`, without reaping it; the pause before a
/// child frozen from outside is looked at again read at each pause.
#[cfg(unix)]
fn wait_for(leader: Leader, common: &Common) -> LeaderEnd {
    crate::wait::wait_number_unreaped(leader, &|| {
        #[cfg(test)]
        common.probe.looked_again();
        common.source.call_settings().stopped_look
    })
}

/// Waits for the end of the leader of `leader`, on its handle alone.
#[cfg(windows)]
fn wait_for(mut leader: Leader, _common: &Common) -> LeaderEnd {
    let status = crate::wait::wait_leader(&mut leader);
    (leader, status)
}

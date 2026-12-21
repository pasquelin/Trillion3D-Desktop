//! A program that holds the main track of its host (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 68), in the
//! tests that need one: included only by them, next to `common`. Its commands (`test.counter.add`)
//! and its codes, the world of its window (a counter and a table of players), the window itself —
//! a thread of its own that opens the main track, holds it and plays its boundary when woken or
//! when told —, and the serve of a host whose server is the body of a test.

use std::io;
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::thread::{JoinHandle, Thread, ThreadId};

use core::any::{Any, TypeId};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{TEST_WAIT_LIMIT, allocations_of};
use t3dd_base::{HostKind, TickIndex};
use t3dd_command::test_support::interface_person;
use t3dd_command::{
    BoundaryBudget, CallRequest, CallTicket, InvocationId, NoDocuments, PlayLimits, PlayerTable,
    Registry, ServiceWaker, WorldAccess, WorldRead, command_args,
};
use t3dd_engine::{
    HostLaunch, MainTrackHolder, ProgramBoundaryReport, ProgramCommands, ProgramStep,
    ProgramTrackOpener, RunningHost, ServedBy, StopReport,
};

use crate::common::Project;
use counter_commands::AddCommand;

/// What `test.counter.add` adds to the counter of the window.
#[command_args]
#[reflect(name = "test.add_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AddArgs {
    /// What is added.
    #[reflect(range(0..=64))]
    pub by: u32,
}

/// The commands of the program of the tests: one, played at the boundary of the main track.
#[t3dd_command::command_set(module = "test")]
pub mod counter_commands {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, EditCtx, HandlerResult, NoArgs, NoResult, ObserveCtx,
        Plan, PlayCtx, with_resource_mut,
    };

    use super::{AddArgs, Counter};

    /// Add to the counter of the window of the program.
    #[command(name = "test.counter.add", effect = control, example(args = r#"{"by": 1}"#))]
    pub fn add(args: AddArgs, _result: &mut NoResult, ctx: &mut ControlCtx<'_>) -> HandlerResult {
        with_resource_mut::<Counter, _>(ctx.world()?, |counter| {
            counter.total += u64::from(args.by);
            counter.applied_on = Some(std::thread::current().id());
        })?;
        Ok(Applied::Done)
    }

    /// What `test.counter.add` would change.
    #[plan]
    pub fn add_plan(_args: &AddArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Add to the counter of the window one at a time.
    ///
    /// One boundary each: a call run again until it has added all.
    #[command(name = "test.counter.add_in_slices", effect = edit, takes_several_boundaries = true,
              example(args = r#"{"by": 2}"#))]
    pub fn fill(args: AddArgs, _result: &mut NoResult, ctx: &mut EditCtx<'_>) -> HandlerResult {
        let mut again = false;
        with_resource_mut::<Counter, _>(ctx.world(), |counter| {
            // Nothing to add for `by: 0`.
            if counter.slice < args.by {
                counter.total += 1;
                counter.slice += 1;
            }
            again = counter.slice < args.by;
            if !again {
                counter.slice = 0;
            }
        })?;
        if again {
            ctx.again();
        }
        Ok(Applied::Done)
    }

    /// What `test.counter.add_in_slices` would change.
    #[plan]
    pub fn fill_plan(_args: &AddArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Read the counter of the window, at node 2.
    #[command(name = "test.counter.get", effect = observe, example(args = "{}"))]
    pub fn get(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }

    /// Add to the counter of the window, as a game action of the player of its stamp.
    #[command(name = "test.counter.run", play = input, alloc_free, example(args = r#"{"by": 1}"#))]
    pub fn run(args: &AddArgs, ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        with_resource_mut::<Counter, _>(ctx.world(), |counter| {
            counter.total += u64::from(args.by);
        })?;
        Ok(NoResult::default())
    }

    /// What `test.counter.run` would change.
    #[plan]
    pub fn run_plan(_args: &AddArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

t3dd_base::error_codes! {
    /// The counter of the program of the tests is full.
    pub COUNTER_FULL = "test.counter_full";
}

/// The arguments of a `test.counter.add` (or a `test.counter.run`) that adds one.
pub const ADD_ONE: &str = r#"{"by": 1}"#;

/// The program of the tests: its set, its codes, the main track held by it.
pub const PROGRAM: ProgramCommands = ProgramCommands {
    sets: &[&counter_commands::SET],
    codes: &[&LIST],
    main_track: MainTrackHolder::Program,
};

/// What launches an editor without a track on `project` with `more`, given `program`; the reading
/// of the pressure off, so that only what the test does wakes its loop.
pub fn program_launch(project: &Project, more: &[&str], program: ProgramCommands) -> HostLaunch {
    let mut arguments = vec!["--set", "memory.pressure.poll_interval_ms=0"];
    arguments.extend_from_slice(more);
    HostLaunch {
        kind: HostKind::Editor,
        program,
        ..project.launching(&arguments, &[])
    }
}

/// The counter of the window: its total, and the thread that applied the last call.
#[derive(Debug, Default)]
pub struct Counter {
    /// What the calls added.
    pub total: u64,
    /// The thread that applied the last call.
    pub applied_on: Option<ThreadId>,
    /// What the call run again in slices has added so far (`test.counter.add_in_slices`): one such
    /// call at a time in the tests, so one count for the window.
    pub slice: u32,
}

/// The world of the window of the program: its counter and its table of players.
struct CounterWorld {
    counter: Counter,
    players: PlayerTable,
}

impl WorldRead for CounterWorld {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        if id == TypeId::of::<Counter>() {
            f(&self.counter);
        } else if id == TypeId::of::<PlayerTable>() {
            f(&self.players);
        } else {
            return false;
        }
        true
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for CounterWorld {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        if id == TypeId::of::<Counter>() {
            f(&mut self.counter);
        } else if id == TypeId::of::<PlayerTable>() {
            f(&mut self.players);
        } else {
            return false;
        }
        true
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// What the window shows of itself, read from the thread of the test.
#[derive(Default)]
pub struct WindowSeen {
    /// The calls of its own wake.
    pub wakes: AtomicU64,
    /// The total of its counter, after its last boundary.
    pub total: AtomicU64,
}

/// The own wake of the track of the window: counted, and its thread unparked.
struct WindowWaker {
    seen: Arc<WindowSeen>,
    thread: Thread,
}

impl ServiceWaker for WindowWaker {
    fn wake(&self) {
        self.seen.wakes.fetch_add(1, Ordering::SeqCst);
        self.thread.unpark();
    }
}

/// When the window plays its boundary: chosen at its opening, before any wake can come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plays {
    /// At each wake, again while its boundary leaves work.
    OfItself,
    /// Only when the test tells it (`Window::play`): a wake is counted, nothing played.
    WhenTold,
}

/// How the window ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowEnd {
    /// It closes its track (`ProgramTrack::close`).
    Close,
    /// It panics, its track held: the guard closes it as the stack unwinds.
    Panic,
}

/// What the test tells the window.
enum Order {
    /// Play one boundary, and say what it did.
    Play(Sender<ProgramBoundaryReport>),
    /// Play one boundary, and say what it allocated on the thread of the window.
    PlayCounted(Sender<u64>),
    /// Call `test.counter.add` from the thread of the window, and say the ticket.
    Deposit(Sender<Result<InvocationId, String>>),
    /// End.
    End(WindowEnd),
}

/// The window of the program: a thread of its own that holds the main track, opened by the opener
/// with its own wake; it plays its boundary at each wake while it plays of itself, or when told.
pub struct Window {
    thread: Thread,
    orders: Sender<Order>,
    joined: Option<JoinHandle<Thread>>,
    /// What it shows.
    pub seen: Arc<WindowSeen>,
}

impl Window {
    /// Opens the window: its thread opens the main track with the bounds of `boundary` and its own
    /// wake, then plays as `plays` says; the boundary of its track is read with the budget of
    /// `boundary`. The refusal of the opening, said.
    pub fn open(
        registry: Arc<Registry>,
        opener: ProgramTrackOpener,
        boundary: (BoundaryBudget, PlayLimits),
        plays: Plays,
    ) -> Result<Self, String> {
        let seen = Arc::new(WindowSeen::default());
        let shown = Arc::clone(&seen);
        let (orders, read) = channel();
        let (ready, opened) = channel();
        let joined = std::thread::Builder::new()
            .name(String::from("t3dd-test-window"))
            .spawn(move || window_thread(&registry, opener, boundary, plays, &shown, &read, &ready))
            .map_err(|error| format!("the thread of the window starts: {error}"))?;
        let thread = joined.thread().clone();
        match opened.recv_timeout(TEST_WAIT_LIMIT) {
            Ok(Ok(())) => Ok(Self {
                thread,
                orders,
                joined: Some(joined),
                seen,
            }),
            Ok(Err(refused)) => Err(refused),
            Err(_) => Err(String::from("the window does not say whether it opened")),
        }
    }

    /// Tells the window `order`, its thread unparked.
    fn tell(&self, order: Order) -> Result<(), String> {
        self.orders
            .send(order)
            .map_err(|_| String::from("the window ended"))?;
        self.thread.unpark();
        Ok(())
    }

    /// Plays one boundary on the thread of the window: what it allocated there.
    pub fn play_counted(&self) -> Result<u64, String> {
        let (said, counted) = channel();
        self.tell(Order::PlayCounted(said))?;
        counted
            .recv_timeout(TEST_WAIT_LIMIT)
            .map_err(|_| String::from("the window does not play"))
    }

    /// Plays one boundary on the thread of the window: what it did.
    pub fn play(&self) -> Result<ProgramBoundaryReport, String> {
        let (said, report) = channel();
        self.tell(Order::Play(said))?;
        report
            .recv_timeout(TEST_WAIT_LIMIT)
            .map_err(|_| String::from("the window does not play"))
    }

    /// Calls `test.counter.add` from the thread of the window: its invocation.
    pub fn deposit(&self) -> Result<InvocationId, String> {
        let (said, ticket) = channel();
        self.tell(Order::Deposit(said))?;
        ticket
            .recv_timeout(TEST_WAIT_LIMIT)
            .map_err(|_| String::from("the window does not call"))?
    }

    /// Ends the window `how`, and joins its thread: whether it panicked.
    pub fn end(mut self, how: WindowEnd) -> Result<bool, String> {
        self.tell(Order::End(how))?;
        let joined = self.joined.take().ok_or("the window is joined once")?;
        Ok(joined.join().is_err())
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if let Some(joined) = self.joined.take() {
            let _told = self.tell(Order::End(WindowEnd::Close));
            let _ended = joined.join();
        }
    }
}

/// The thread of the window: the track opened, then its orders and its wakes until it ends.
fn window_thread(
    registry: &Registry,
    opener: ProgramTrackOpener,
    (budget, limits): (BoundaryBudget, PlayLimits),
    plays: Plays,
    seen: &Arc<WindowSeen>,
    orders: &Receiver<Order>,
    ready: &Sender<Result<(), String>>,
) -> Thread {
    let waker = Box::new(WindowWaker {
        seen: Arc::clone(seen),
        thread: std::thread::current(),
    });
    let mut track = match opener.open(&limits, waker) {
        Ok(track) => track,
        Err(refused) => {
            let _said = ready.send(Err(t3dd_engine::error_text(&refused.error)));
            return std::thread::current();
        }
    };
    let mut world = match PlayerTable::new(&limits) {
        Ok(mut players) => {
            let _local = players.add(true);
            CounterWorld {
                counter: Counter::default(),
                players,
            }
        }
        Err(refused) => {
            let _said = ready.send(Err(format!("the table of the players: {refused:?}")));
            return std::thread::current();
        }
    };
    let _said = ready.send(Ok(()));
    let mut tick = 0;
    let mut play = |track: &mut t3dd_engine::ProgramTrack| {
        let report = track.play(
            &mut world,
            ProgramStep {
                steps: &mut NoDocuments,
                tick: TickIndex(tick),
                budget,
                limits,
            },
        );
        tick += 1;
        seen.total.store(world.counter.total, Ordering::SeqCst);
        report
    };
    let mut source = interface_person();
    loop {
        loop {
            match orders.try_recv() {
                Ok(Order::Play(said)) => {
                    let _said = said.send(play(&mut track));
                }
                Ok(Order::PlayCounted(said)) => {
                    let counted = allocations_of!(|| {
                        let _report = play(&mut track);
                    });
                    let _said = said.send(counted);
                }
                Ok(Order::Deposit(said)) => {
                    let ticket = match registry
                        .call(&mut source, CallRequest::json(AddCommand::NAME, ADD_ONE))
                    {
                        CallTicket::Queued(invocation) => Ok(invocation),
                        CallTicket::Ready(answer) => Err(format!("answered at once: {answer:?}")),
                    };
                    let _said = said.send(ticket);
                }
                Ok(Order::End(WindowEnd::Close)) | Err(TryRecvError::Disconnected) => {
                    track.close();
                    return std::thread::current();
                }
                Ok(Order::End(WindowEnd::Panic)) => {
                    panic!("the trial panic of the window that holds the main track")
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        // Playing of itself: again while its boundary leaves work, the holder never waking
        // itself.
        while plays == Plays::OfItself && play(&mut track).goes_on {}
        std::thread::park();
    }
}

/// The text a failed body of a test left.
type Said = Arc<Mutex<Option<String>>>;

/// Serves `host` with `body` for its server, on the thread of the server; the loop of the host on
/// this thread, until `body` returns or the host stops. A body that fails or panics fails the
/// test, with its text: a stop the window lets pass as it unwinds never hides it. The code the host
/// ended with, and what its stop did.
#[track_caller]
pub fn serve_program(
    host: RunningHost,
    body: impl FnOnce(ServedBy) -> Result<(), String> + Send + 'static,
) -> (ExitCode, StopReport) {
    let said: Said = Arc::new(Mutex::new(None));
    let kept = Arc::clone(&said);
    let (code, report) = host.serve_and_report(Box::new(move |served| {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| body(served)))
            .unwrap_or_else(|panic| {
                Err(format!(
                    "the body of the test panicked: {}",
                    t3dd_base::panic_text(panic.as_ref())
                ))
            });
        if let Err(why) = &outcome {
            *kept.locked() = Some(why.clone());
        }
        outcome.map_err(io::Error::other)
    }));
    if let Some(why) = said.locked().take() {
        panic!("{why}");
    }
    (code, report)
}

/// A host whose program holds the main track, on `project`, with `more`.
pub fn program_host(project: &Project, more: &[&str]) -> RunningHost {
    crate::common::started(t3dd_engine::start(program_launch(project, more, PROGRAM)))
}

/// The window of the program of `served`, opened with the bounds the host reads for its main
/// track, `boundary` (`ServiceOnlyLoop::boundary`).
pub fn open_window(
    served: &ServedBy,
    boundary: (BoundaryBudget, PlayLimits),
    plays: Plays,
) -> Result<Window, String> {
    let opener = served
        .program_track_opener()
        .map_err(|refused| t3dd_engine::error_text(&refused))?;
    Window::open(served.commands(), opener, boundary, plays)
}

/// Serves `host` with `body` for its server, given the window of its program, opened as `plays`
/// says with the bounds the host reads for its main track: the host ended well.
#[track_caller]
pub fn serve_program_window(
    host: RunningHost,
    plays: Plays,
    body: impl FnOnce(&ServedBy, Window) -> Result<(), String> + Send + 'static,
) {
    serve_program_window_in("the host", host, plays, body);
}

/// [`serve_program_window`], its failure naming `case`: the case of a loop.
#[track_caller]
pub fn serve_program_window_in(
    case: &str,
    mut host: RunningHost,
    plays: Plays,
    body: impl FnOnce(&ServedBy, Window) -> Result<(), String> + Send + 'static,
) {
    let boundary = host.service_loop().boundary();
    let (code, _report) = serve_program(host, move |served| {
        let window = open_window(&served, boundary, plays)?;
        body(&served, window)
    });
    assert_eq!(code, ExitCode::SUCCESS, "{case}");
}

/// Waits for the final answer to `invocation` in the outbound queue of `registry`, the answers to
/// other calls kept in `answers`: its envelope, or what never came.
pub fn answer_of(
    registry: &Registry,
    answers: &mut t3dd_command::test_support::KeptAnswers,
    invocation: InvocationId,
) -> Result<Box<t3dd_command::Envelope>, String> {
    crate::common::look_for(|| answers.take_final(registry, invocation))
        .ok_or_else(|| format!("no answer to the call {invocation:?}"))
}

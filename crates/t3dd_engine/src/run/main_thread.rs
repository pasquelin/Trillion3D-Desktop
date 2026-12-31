//! The main thread given to a loop of the system (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`;
//! `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
//! A13.114). When the module `window` is present and on at the start, in a profile
//! with a window, the facade publishes the door of the main thread with the registry of commands
//! and makes the conductor on a thread of its own: there it is attached, the modules are prepared,
//! it runs, and the host stops in order. The thread that started the engine runs the loop a module
//! gives it through the door, and sleeps on its queue while none came. The stop of the host is done
//! on the thread of the conductor while the loop still runs, so that the module of the window
//! closes what it holds before its loop leaves; then the loop is asked to leave, whatever ended the
//! thread, and the facade waits, asleep, for the end of the thread before it gives the hand back.
//! Without the module, nothing of this is made.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, RecvError, Sender, TryRecvError, channel};
use std::sync::{Arc, OnceLock};

use t3dd_base::{EngineError, HostProfile, message};
use t3dd_frame::conductor::ConductorStop;
use t3dd_module::{
    EngineEnd, LeaveAsker, MAIN_THREAD_MODULE, MainThreadDoor, MainThreadLoop, ModuleHost,
};
use t3dd_settings::SettingsRegistry;
use t3dd_tasks::{CoreOccupancy, DedicatedRole, DedicatedSpec, TaskSettings};

use super::{ExitCause, ExitReport, start};
use crate::boot::{StartParts, error};
use crate::settings::foundation::EngineSettings;
use crate::settings::resolved;
use crate::stop;

/// Fixed (format): the name of the thread of the conductor.
const CONDUCTOR_THREAD: &str = "t3dd-conductor";

/// What wakes the main thread of a program that serves the engine turn by turn, from any thread.
pub type TurnsWake = Box<dyn Fn() + Send + Sync>;

/// The cell of what wakes the main thread, set by an engine served turn by turn
/// ([`AwayEngine::begin`]) and empty for ever otherwise: the main thread then sleeps on its queue.
#[derive(Clone, Default)]
struct WakeCell(Arc<OnceLock<TurnsWake>>);

impl WakeCell {
    /// Wakes the main thread, when it serves the engine turn by turn.
    fn wake(&self) {
        if let Some(wake) = self.0.get() {
            wake();
        }
    }
}

/// Wakes the main thread as it is let go: the last field of the last word, so that a main thread
/// woken by it finds the body of the thread of the conductor ended.
struct WakesAtTheEnd(WakeCell);

impl Drop for WakesAtTheEnd {
    fn drop(&mut self) {
        // Caught, as the request to leave is: nothing unwinds out of the end of the thread.
        let _woken = catch_unwind(AssertUnwindSafe(|| self.0.wake()));
    }
}

/// What the door and the thread of the conductor tell the main thread.
enum ToMain {
    /// A loop a module gave the main thread.
    Loop(Box<dyn MainThreadLoop>),
    /// The conductor started: the request to stop it.
    Started(ConductorStop),
    /// The last word of the thread of the conductor: its start refused, its run and the stop of
    /// the host, the stop alone, or a panic.
    Ended(Box<AwayEnd>),
}

/// What the main thread asks of the thread of the conductor.
enum Order {
    /// Run the conductor, then stop the host.
    Run,
    /// Stop the host without a run.
    Stop,
}

/// What a start whose conductor leaves the main thread keeps until its thread is made: the queue
/// of the main thread, and the request to its loop to leave.
pub(crate) struct MainThreadWait {
    to_main: Sender<ToMain>,
    queue: Receiver<ToMain>,
    leave: LeaveAsker,
    wake: WakeCell,
}

/// Whether a loop of the system takes the main thread: the module `window` present, on at the
/// start as `module.window.initial_state` resolves, in a profile with a window. If so, the door
/// to publish with the registry of commands, and what the start keeps.
pub(crate) fn takes_the_main_thread(
    profile: HostProfile,
    host: &ModuleHost,
    registry: &SettingsRegistry,
) -> Option<(MainThreadDoor, MainThreadWait)> {
    let present = host
        .declarations()
        .any(|(module, _)| module == MAIN_THREAD_MODULE);
    if profile == HostProfile::Headless
        || !present
        || !start::initially_on(registry, MAIN_THREAD_MODULE)
    {
        return None;
    }
    let (to_main, queue) = channel();
    let posting = to_main.clone();
    let wake = WakeCell::default();
    let woken = wake.clone();
    let (door, leave) = MainThreadDoor::new(Box::new(move |run| {
        let taken = posting.send(ToMain::Loop(run)).is_ok();
        woken.wake();
        taken
    }));
    Some((
        door,
        MainThreadWait {
            to_main,
            queue,
            leave,
            wake,
        },
    ))
}

/// The error of a thread of the conductor that ended on a panic.
fn conductor_panicked() -> EngineError {
    EngineError::new(
        error::CONDUCTOR_PANICKED,
        message!("the thread of the conductor ended on a panic: the host stopped as it unwound";
            hint = "read the message of the panic on the standard error, and the journal"),
    )
}

/// What the thread of the conductor runs: the start of the conductor, then the order of the main
/// thread. A panic is caught at the edge of the thread, as it is its last frame: the host is
/// stopped as it unwinds, as when it ran on the main thread.
fn conduct(parts: StartParts, word: &LastWord, orders: &Receiver<Order>) -> AwayEnd {
    catch_unwind(AssertUnwindSafe(|| drive(parts, word, orders)))
        .unwrap_or_else(|_panic| AwayEnd::panicked())
}

/// The start of the conductor, said to the main thread, then the run and the stop, or the stop
/// alone; the last word for the main thread. The file of the journal the host opened is left open
/// by the stop, which writes in `word` whether there is one: the main thread closes it once its
/// loop left, so that what the loop says at its end is written. Once the run ended, a request to
/// stop of the main thread is no longer posed: only a run spends it, and the stop would read it.
fn drive(parts: StartParts, word: &LastWord, orders: &Receiver<Order>) -> AwayEnd {
    let refused = |refusal| AwayEnd {
        run: Some(Err(refusal)),
        report: ExitReport::of_run(ExitCause::Asked),
    };
    let mut engine = match start::with_conductor(parts) {
        Ok(engine) => engine,
        Err(refusal) => return refused(refusal),
    };
    engine.leave_journal_open(Arc::clone(&word.journal_file));
    let Some(stop) = engine.stop_handle() else {
        return refused(error::part(
            "the conductor",
            &"it was given up during the start",
        ));
    };
    // A main thread gone stops the host without a run, as an order to stop would.
    let _told = word.to_main.send(ToMain::Started(stop));
    let run = match orders.recv() {
        Ok(Order::Run) => {
            // Declared after the engine: let go before it, a panic of the run unwinding included.
            let over = RunOver(&word.run_state);
            #[cfg(test)]
            tests::panic_if_asked();
            let run = engine.run();
            drop(over);
            Some(run)
        }
        Ok(Order::Stop) | Err(RecvError) => None,
    };
    AwayEnd {
        run,
        report: engine.stop(),
    }
}

/// The last word of the thread of the conductor, made in its body and sent as it is let go: at
/// the end of the body, or as a panic of the body unwinds, so that the main thread is always told.
/// As it is let go, it asks the loop to leave (a panic of that request caught), then lets go of
/// that request, and only then sends the word; its hold of `alive` goes next, which tells the main
/// thread the body ended, and a main thread that serves turn by turn is woken last. The queue of the orders, a local of the body made after it, is let go
/// before it.
struct LastWord {
    to_main: Sender<ToMain>,
    end: Option<AwayEnd>,
    /// Whether the journal writes a file the main thread closes, written by the stop, the main
    /// thread reading it once this word came.
    journal_file: Arc<AtomicBool>,
    /// Where the run of the conductor is, for the requests of the stop of the main thread.
    run_state: Arc<AtomicU8>,
    leave: Option<LeaveAsker>,
    _alive: Sender<()>,
    _woken: WakesAtTheEnd,
}

/// Fixed (structure): the run of the conductor not ended (or not ordered yet), no request of the
/// main thread under way.
const RUN_ON: u8 = 0;
/// Fixed (structure): the main thread poses its request of the stop, the run not ended.
const RUN_ASKED: u8 = 1;
/// Fixed (structure): the run of the conductor ended; no request is posed any more.
const RUN_OVER: u8 = 2;

/// Raises `RUN_OVER` as it is let go, once a request under way is posed: after the run of the
/// conductor, or as a panic of the run unwinds.
struct RunOver<'a>(&'a AtomicU8);

impl Drop for RunOver<'_> {
    fn drop(&mut self) {
        loop {
            match self.0.compare_exchange_weak(
                RUN_ON,
                RUN_OVER,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) | Err(RUN_OVER) => break,
                // A request of the main thread under way: a store and a wake, a few instructions.
                Err(_) => std::thread::yield_now(),
            }
        }
    }
}

impl LastWord {
    /// Keeps `end`, the word sent as this is let go.
    fn says(&mut self, end: AwayEnd) {
        self.end = Some(end);
    }
}

impl Drop for LastWord {
    fn drop(&mut self) {
        if let Some(leave) = self.leave.take() {
            // The loop never runs on without an engine behind it.
            let _asked = catch_unwind(AssertUnwindSafe(|| leave.ask()));
            drop(leave);
        }
        let end = self.end.take().unwrap_or_else(AwayEnd::panicked);
        let _told = self.to_main.send(ToMain::Ended(Box::new(end)));
        // Counted before `alive` falls: a main thread that saw it fall finds the count.
        #[cfg(test)]
        tests::last_word_sent();
    }
}

/// Starts the conductor on a thread of its own, on the parts of the common start; waits for the
/// end of its start.
///
/// # Errors
///
/// `engine.scheduler_refused` (the thread is not made); a refusal of the start of the conductor;
/// `engine.conductor_panicked`.
pub(super) fn start_away(
    parts: StartParts,
    wait: MainThreadWait,
) -> Result<AwayEngine, EngineError> {
    let MainThreadWait {
        to_main,
        queue,
        leave,
        wake,
    } = wait;
    let registry = parts.service.registry();
    let spec = DedicatedSpec {
        name: CONDUCTOR_THREAD,
        role: DedicatedRole::Service,
        class: Some(
            resolved::<TaskSettings>(registry, TaskSettings::DECL)
                .conductor_class
                .class(),
        ),
        waited: false,
        stack_bytes: Some(stack_bytes(registry)),
        occupancy: CoreOccupancy::Sleeping,
    };
    let scheduler = Arc::clone(&parts.scheduler);
    let (orders, taken) = channel();
    let (alive_held, alive) = channel();
    let run_state = Arc::new(AtomicU8::new(RUN_ON));
    let journal_file = Arc::new(AtomicBool::new(false));
    let (state, file) = (Arc::clone(&run_state), Arc::clone(&journal_file));
    let woken = WakesAtTheEnd(wake.clone());
    let made = scheduler.spawn_dedicated(
        spec,
        Box::new(move |_thread| {
            let mut word = LastWord {
                to_main,
                end: None,
                journal_file: file,
                run_state: state,
                leave: Some(leave),
                _alive: alive_held,
                _woken: woken,
            };
            // Made after the word: let go before it, a panic unwinding included.
            let orders = taken;
            let end = conduct(parts, &word, &orders);
            drop(orders);
            word.says(end);
        }),
    );
    if let Err(refused) = made {
        // The body was never run, so no last word was made: the parts of the start, the queues
        // and the request to leave fell with it, unsent. What the parts started stops here.
        let _stopped = scheduler.stop_here();
        return Err(error::scheduler(&refused));
    }
    drop(scheduler);
    t3dd_journal::journal!(
        info,
        crate::CHANNEL,
        t3dd_base::joined_text!(
            "the conductor runs on its thread {}: the main thread goes to the loop of the module ",
            t3dd_module::MAIN_THREAD_MODULE.0
        ),
        CONDUCTOR_THREAD
    );
    let mut waiting = None;
    loop {
        match queue.recv() {
            Ok(ToMain::Loop(run)) => waiting = Some(run),
            Ok(ToMain::Started(conductor)) => {
                return Ok(AwayEngine {
                    orders,
                    queue,
                    alive,
                    conductor,
                    ran: false,
                    run_state: Arc::clone(&run_state),
                    journal_file: Arc::clone(&journal_file),
                    waiting,
                    loop_fault: RefCell::new(None),
                    end: RefCell::new(None),
                    wake,
                });
            }
            Ok(ToMain::Ended(end)) => {
                wait_for_the_end(&alive);
                if journal_file.swap(false, Ordering::Relaxed) {
                    stop::close_journal_file(core::time::Duration::ZERO);
                }
                return Err(match end.run {
                    Some(Err(refused)) => refused,
                    Some(Ok(_)) | None => conductor_panicked(),
                });
            }
            Err(RecvError) => {
                wait_for_the_end(&alive);
                return Err(conductor_panicked());
            }
        }
    }
}

/// The stack of the thread of the conductor, as the registry resolves
/// `engine.conductor_stack_bytes`.
fn stack_bytes(registry: &SettingsRegistry) -> usize {
    let bytes = resolved::<EngineSettings>(registry, EngineSettings::DECL).conductor_stack_bytes;
    usize::try_from(bytes).unwrap_or(usize::MAX)
}

/// Waits, asleep, for the body of the thread of the conductor to end: its hold of `alive`, the
/// last thing it lets go, falls; nothing is ever sent there. Only the release of its place in the
/// scheduler is left after, which waits for nothing.
fn wait_for_the_end(alive: &Receiver<()>) {
    while alive.recv().is_ok() {}
}

/// What the thread of the conductor said at its end: the outcome of the run, until a run takes
/// it, and the report of the stop.
struct AwayEnd {
    run: Option<Result<ExitReport, EngineError>>,
    report: ExitReport,
}

impl AwayEnd {
    /// The end of a thread of the conductor that ended on a panic.
    fn panicked() -> Self {
        Self {
            run: Some(Err(conductor_panicked())),
            report: ExitReport::of_run(ExitCause::StoppedOnPanic),
        }
    }
}

/// A host whose conductor runs on a thread of its own, held by the thread that started it.
pub(crate) struct AwayEngine {
    orders: Sender<Order>,
    queue: Receiver<ToMain>,
    /// Falls when the body of the thread of the conductor ended.
    alive: Receiver<()>,
    conductor: ConductorStop,
    /// Whether a run was ordered.
    ran: bool,
    /// Where the run of the conductor is: the request of the stop and the end of the run are
    /// each one step on it.
    run_state: Arc<AtomicU8>,
    /// Whether the journal writes a file this thread closes, written by the stop of the thread
    /// of the conductor; lowered once closed.
    journal_file: Arc<AtomicBool>,
    /// A loop given during the start, before the run.
    waiting: Option<Box<dyn MainThreadLoop>>,
    /// The fault the loop left on, until the run gives it.
    loop_fault: RefCell<Option<EngineError>>,
    /// The last word of the thread of the conductor; none while it runs.
    end: RefCell<Option<AwayEnd>>,
    /// What wakes this thread when it serves the engine turn by turn.
    wake: WakeCell,
}

/// The stop of the engine, lent to a loop on the main thread.
pub(super) struct MainEnd<'a>(pub(super) &'a AwayEngine);

impl EngineEnd for MainEnd<'_> {
    fn ask_stop(&self) {
        self.0.ask_conductor_stop();
    }

    /// The stop, then the end of the thread of the conductor and the file of the journal closed:
    /// a loop that never returns calls this in its callback of exit, and nothing runs after it on
    /// the main thread. A second call finds all done and does nothing.
    fn stop_and_wait(&self) {
        self.0.stop_and_wait();
        self.0.after_the_end();
    }
}

impl AwayEngine {
    /// Orders the run, then runs on this thread the loop a module gives it, or sleeps on its
    /// queue until one comes or the thread of the conductor ends; gives the outcome of the run,
    /// or the fault the loop left on when the run of the conductor ended well.
    pub(super) fn run(&mut self) -> Result<ExitReport, EngineError> {
        if self.end.get_mut().is_none() {
            // Refused, the thread has ended: its last word is in the queue.
            let _ordered = self.orders.send(Order::Run);
            self.ran = true;
            let mut next = self.waiting.take();
            while self.end.get_mut().is_none() {
                if let Some(run) = next.take() {
                    // A last word already come — a stop asked before the run, a fault at the first
                    // cycle —: the loop is not launched. One that comes after the look reaches the
                    // loop as a request to leave kept for its start (`LoopLeave`).
                    if !self.ended_meanwhile() {
                        self.run_loop(run);
                    }
                    continue;
                }
                match self.queue.recv() {
                    Ok(ToMain::Loop(run)) => next = Some(run),
                    said => self.take_end(said),
                }
            }
            self.after_the_end();
        }
        self.outcome()
    }

    /// Orders the run and returns: the caller serves the engine turn by turn, from its own loop.
    /// `wake` wakes it when a loop is given ([`Self::take_loop`]) and once the engine is over
    /// ([`Self::over`]); what came before is found by a look right after. A second call does
    /// nothing.
    pub(super) fn begin(&mut self, wake: TurnsWake) {
        if self.ran || self.end.get_mut().is_some() {
            return;
        }
        let _first = self.wake.0.set(wake);
        // Refused, the thread has ended: its last word is in the queue.
        let _ordered = self.orders.send(Order::Run);
        self.ran = true;
    }

    /// The loop a module gave the main thread, when one waits; none once the last word came: the
    /// engine stops, and a loop that comes then is dropped. Waits for nothing.
    pub(super) fn take_loop(&mut self) -> Option<Box<dyn MainThreadLoop>> {
        while self.end.get_mut().is_none() {
            match self.queue.try_recv() {
                Ok(ToMain::Loop(run)) => self.waiting = Some(run),
                Ok(said) => self.take_end(Ok(said)),
                Err(TryRecvError::Empty) => return self.waiting.take(),
                Err(TryRecvError::Disconnected) => self.take_end(Err(RecvError)),
            }
        }
        self.waiting = None;
        None
    }

    /// Whether the engine is over: its last word came, and the thread of the conductor ended.
    /// Waits for nothing.
    pub(super) fn over(&self) -> bool {
        self.ended_meanwhile() && matches!(self.alive.try_recv(), Err(TryRecvError::Disconnected))
    }

    /// The loop taken by [`Self::take_loop`] left, on `ran`: the engine is asked to stop, a fault
    /// said and kept for the outcome, as after a loop run here. Waits for nothing.
    pub(super) fn loop_left(&self, ran: Result<(), EngineError>) {
        if let Err(fault) = ran {
            self.keep_fault(fault);
        }
        self.ask_conductor_stop();
    }

    /// The outcome of an engine served turn by turn, once it is over; waited for otherwise, the
    /// stop asked.
    pub(super) fn finish_run(mut self) -> Result<ExitReport, EngineError> {
        self.finish();
        self.outcome()
    }

    /// The outcome of the run, once the last word came: that of the conductor, or the fault the
    /// loop left on when the run of the conductor ended well.
    fn outcome(&mut self) -> Result<ExitReport, EngineError> {
        let fault = self.loop_fault.get_mut().take();
        self.end
            .get_mut()
            .as_mut()
            .map_or(Ok(ExitReport::of_run(ExitCause::Asked)), |end| {
                match (end.run.take(), fault) {
                    (Some(Ok(_)), Some(fault)) => {
                        // A stop on a panic keeps its cause: the loop fault only replaces `Asked`.
                        if end.report.cause == ExitCause::Asked {
                            end.report.cause = ExitCause::LoopFailed;
                        }
                        Err(fault)
                    }
                    (Some(run), _) => run,
                    (None, _) => Ok(ExitReport::of_run(end.report.cause)),
                }
            })
    }

    /// Whether the last word of the thread of the conductor is in the queue now, read without a
    /// wait; kept when it is.
    fn ended_meanwhile(&self) -> bool {
        while self.end.borrow().is_none() {
            match self.queue.try_recv() {
                Ok(said) => self.take_end(Ok(said)),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.take_end(Err(RecvError)),
            }
        }
        self.end.borrow().is_some()
    }

    /// Runs `run` on this thread until it leaves; then the engine stops, if it was not stopped. A
    /// fault of the loop is said and kept for the run; a panic of the loop stops the engine before
    /// it goes on unwinding, so that no thread of the conductor is left behind it.
    fn run_loop(&self, run: Box<dyn MainThreadLoop>) {
        let ran = catch_unwind(AssertUnwindSafe(|| run.run(&MainEnd(self))));
        match ran {
            Ok(Ok(())) => self.stop_and_wait(),
            Ok(Err(fault)) => {
                self.keep_fault(fault);
                self.stop_and_wait();
            }
            Err(panic) => {
                self.stop_and_wait();
                self.after_the_end();
                resume_unwind(panic);
            }
        }
    }

    /// Says `fault`, on which the loop left, and keeps it for the outcome of the run.
    fn keep_fault(&self, fault: EngineError) {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the loop of the main thread left on a fault, the engine stops: {}",
            fault.to_string()
        );
        *self.loop_fault.borrow_mut() = Some(fault);
    }

    /// Asks the conductor to stop, then waits for its last word; at once once it came.
    fn stop_and_wait(&self) {
        if self.end.borrow().is_none() {
            self.ask_conductor_stop();
            self.await_end();
        }
    }

    /// Asks the run of the conductor to stop, while a run was ordered and has not ended: only a
    /// run spends the request, and a request left after it would end the play of the tasks of the
    /// service the stop leaves to the conductor. The look and the request are one step against
    /// the end of the run: the request is posed under `RUN_ASKED`, which the thread of the
    /// conductor waits out before it raises `RUN_OVER`.
    fn ask_conductor_stop(&self) {
        if self.ran
            && self
                .run_state
                .compare_exchange(RUN_ON, RUN_ASKED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            self.conductor.request();
            self.run_state.store(RUN_ON, Ordering::Release);
            #[cfg(test)]
            tests::stop_requested();
        }
    }

    /// Waits for the last word of the thread of the conductor; a loop that comes meanwhile is
    /// dropped, as the engine stops.
    fn await_end(&self) {
        while self.end.borrow().is_none() {
            let said = self.queue.recv();
            self.take_end(said);
        }
    }

    /// Once the last word came: waits for the end of the thread, then closes the file of the
    /// journal the stop left open, what the loop said at its end written; once.
    fn after_the_end(&self) {
        wait_for_the_end(&self.alive);
        #[cfg(test)]
        tests::end_awaited();
        // The last word came after the stop wrote it, through the queue.
        if self.journal_file.swap(false, Ordering::Relaxed) {
            stop::close_journal_file(core::time::Duration::ZERO);
        }
    }

    /// Keeps the last word of the thread of the conductor, when `said` is one; a queue closed is
    /// a thread ended without a word, as on a panic. A loop that comes now is dropped.
    fn take_end(&self, said: Result<ToMain, RecvError>) {
        let end = match said {
            Ok(ToMain::Ended(end)) => *end,
            Err(RecvError) => AwayEnd::panicked(),
            Ok(ToMain::Loop(_) | ToMain::Started(_)) => return,
        };
        *self.end.borrow_mut() = Some(end);
    }

    /// Stops the host in order, unless its run did: gives the cause of the last run, or `Asked`
    /// without a run, the report of the stop and the last counts of the conductor.
    pub(super) fn stop(mut self) -> ExitReport {
        self.finish();
        self.end
            .get_mut()
            .as_ref()
            .map_or(ExitReport::of_run(ExitCause::Asked), |end| end.report)
    }

    /// Stops the host if its thread runs, waits for its end, and closes the file of the journal.
    /// A loop given and never run is let go first. A run ordered and not ended is asked to stop as
    /// well as ordered: a run left by a panic of the loop reads no order; without a run, the order
    /// alone, so that the stop plays the tasks of the service left.
    fn finish(&mut self) {
        if self.end.get_mut().is_none() {
            drop(self.waiting.take());
            self.ask_conductor_stop();
            // Refused, the thread has ended: its last word is in the queue.
            let _ordered = self.orders.send(Order::Stop);
            self.await_end();
        }
        self.after_the_end();
    }
}

impl Drop for AwayEngine {
    fn drop(&mut self) {
        self.finish();
    }
}

#[cfg(test)]
mod tests;

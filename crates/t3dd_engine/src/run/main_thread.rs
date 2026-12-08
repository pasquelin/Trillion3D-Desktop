//! The main thread given to a loop of the system (`docs/design/core.md` amendment 25 point 24,
//! amendment 46; `frame.md` amendment 13 point 114). When the module `window` is present and on
//! at the start, in a profile with a window, the facade publishes the door of the main thread
//! with the registry of commands and makes the conductor on a thread of its own: there it is
//! attached, the modules are prepared, it runs, and the host stops in order. The thread that
//! started the engine runs the loop a module gives it through the door, and sleeps on its queue
//! while none came. The stop of the host is done on the thread of the conductor while the loop
//! still runs, so that the module of the window closes what it holds before its loop leaves; then
//! the loop is asked to leave, whatever ended the thread, and the facade waits for the end of the
//! thread before it gives the hand back. Without the module, nothing of this is made.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvError, Sender, channel};

use t3dd_base::{EngineError, HostProfile, ModuleName, message};
use t3dd_frame::conductor::ConductorStop;
use t3dd_module::{EngineEnd, LeaveAsker, MainThreadDoor, MainThreadLoop, ModuleHost};
use t3dd_settings::SettingsRegistry;
use t3dd_tasks::{CoreOccupancy, DedicatedRole, DedicatedSpec, TaskSettings, ThreadWatch};

use super::{ExitCause, ExitReport, start};
use crate::boot::{StartParts, error};
use crate::settings::foundation::EngineSettings;
use crate::settings::resolved;

/// Fixed (format): the module whose loop takes the main thread.
const WINDOW_MODULE: ModuleName = ModuleName("window");

/// Fixed (format): the name of the thread of the conductor.
const CONDUCTOR_THREAD: &str = "t3dd-conductor";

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
        .any(|(module, _)| module == WINDOW_MODULE);
    if profile == HostProfile::Headless || !present || !start::initially_on(registry, WINDOW_MODULE)
    {
        return None;
    }
    let (to_main, queue) = channel();
    let posting = to_main.clone();
    let (door, leave) =
        MainThreadDoor::new(Box::new(move |run| posting.send(ToMain::Loop(run)).is_ok()));
    Some((
        door,
        MainThreadWait {
            to_main,
            queue,
            leave,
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
/// stopped as it unwinds, as when it ran on the main thread. Whatever ended it, the loop is asked
/// to leave, then the main thread is told.
fn conduct(parts: StartParts, to_main: &Sender<ToMain>, orders: &Receiver<Order>) -> AwayEnd {
    catch_unwind(AssertUnwindSafe(|| drive(parts, to_main, orders)))
        .unwrap_or_else(|_panic| AwayEnd::panicked())
}

/// The start of the conductor, said to the main thread, then the run and the stop, or the stop
/// alone; the last word for the main thread.
fn drive(parts: StartParts, to_main: &Sender<ToMain>, orders: &Receiver<Order>) -> AwayEnd {
    let refused = |refusal| AwayEnd {
        run: Some(Err(refusal)),
        report: ExitReport {
            cause: ExitCause::Asked,
            stop: None,
            conductor: None,
        },
    };
    let mut engine = match start::with_conductor(parts) {
        Ok(engine) => engine,
        Err(refusal) => return refused(refusal),
    };
    let Some(stop) = engine.stop_handle() else {
        return refused(error::part(
            "the conductor",
            &"it was given up during the start",
        ));
    };
    // A main thread gone stops the host without a run, as an order to stop would.
    let _told = to_main.send(ToMain::Started(stop));
    match orders.recv() {
        Ok(Order::Run) => {
            #[cfg(test)]
            tests::panic_if_asked();
            let run = engine.run();
            AwayEnd {
                run: Some(run),
                report: engine.stop(),
            }
        }
        Ok(Order::Stop) | Err(RecvError) => AwayEnd {
            run: None,
            report: engine.stop(),
        },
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
        stack_bytes: Some(stack_bytes(registry)),
        occupancy: CoreOccupancy::Sleeping,
    };
    let scheduler = Arc::clone(&parts.scheduler);
    let (orders, taken) = channel();
    let thread = scheduler.spawn_dedicated(
        spec,
        Box::new(move |_thread| {
            let last = conduct(parts, &to_main, &taken);
            // The loop never runs on without an engine behind it.
            leave.ask();
            let _told = to_main.send(ToMain::Ended(Box::new(last)));
        }),
    );
    let thread = match thread {
        Ok(thread) => thread,
        Err(refused) => {
            // The parts of the start fell with the body that was not run: what they started stops.
            let _stopped = scheduler.stop_here();
            return Err(error::scheduler(&refused));
        }
    };
    drop(scheduler);
    t3dd_journal::journal!(
        info,
        "engine",
        "the conductor runs on its thread {}: the main thread goes to the loop of the module window",
        CONDUCTOR_THREAD
    );
    let watch = thread.watch();
    let mut waiting = None;
    loop {
        match queue.recv() {
            Ok(ToMain::Loop(run)) => waiting = Some(run),
            Ok(ToMain::Started(conductor)) => {
                return Ok(AwayEngine {
                    orders,
                    queue,
                    watch,
                    conductor,
                    waiting,
                    end: RefCell::new(None),
                });
            }
            Ok(ToMain::Ended(end)) => {
                wait_for_the_end(&watch);
                return Err(match end.run {
                    Some(Err(refused)) => refused,
                    Some(Ok(_)) | None => conductor_panicked(),
                });
            }
            Err(RecvError) => {
                wait_for_the_end(&watch);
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

/// Waits for the thread of the conductor to end, its last word read: only the end of its body
/// is left, a few instructions, so the main thread yields between two looks.
fn wait_for_the_end(watch: &ThreadWatch) {
    while !watch.is_finished() {
        std::thread::yield_now();
    }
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
            report: ExitReport {
                cause: ExitCause::StoppedOnPanic,
                stop: None,
                conductor: None,
            },
        }
    }
}

/// A host whose conductor runs on a thread of its own, held by the thread that started it.
pub(crate) struct AwayEngine {
    orders: Sender<Order>,
    queue: Receiver<ToMain>,
    watch: ThreadWatch,
    conductor: ConductorStop,
    /// A loop given during the start, before the run.
    waiting: Option<Box<dyn MainThreadLoop>>,
    /// The last word of the thread of the conductor; none while it runs.
    end: RefCell<Option<AwayEnd>>,
}

/// The stop of the engine, lent to a loop on the main thread.
struct MainEnd<'a>(&'a AwayEngine);

impl EngineEnd for MainEnd<'_> {
    fn stop_and_wait(&self) {
        self.0.stop_and_wait();
    }
}

impl AwayEngine {
    /// Orders the run, then runs on this thread the loop a module gives it, or sleeps on its
    /// queue until one comes or the thread of the conductor ends; gives the outcome of the run.
    pub(super) fn run(&mut self) -> Result<ExitReport, EngineError> {
        if self.end.get_mut().is_none() {
            // Refused, the thread has ended: its last word is in the queue.
            let _ordered = self.orders.send(Order::Run);
            let mut next = self.waiting.take();
            while self.end.get_mut().is_none() {
                if let Some(run) = next.take() {
                    self.run_loop(run);
                    continue;
                }
                match self.queue.recv() {
                    Ok(ToMain::Loop(run)) => next = Some(run),
                    said => self.take_end(said),
                }
            }
            wait_for_the_end(&self.watch);
        }
        let end = self.end.get_mut();
        let cause = end
            .as_ref()
            .map_or(ExitCause::Asked, |end| end.report.cause);
        end.as_mut()
            .and_then(|end| end.run.take())
            .unwrap_or(Ok(ExitReport {
                cause,
                stop: None,
                conductor: None,
            }))
    }

    /// Runs `run` on this thread until it leaves; then the engine stops, if it was not stopped.
    fn run_loop(&self, run: Box<dyn MainThreadLoop>) {
        if let Err(fault) = run.run(&MainEnd(self)) {
            t3dd_journal::journal!(
                warn,
                "engine",
                "the loop of the main thread left on a fault, the engine stops: {}",
                fault.to_string()
            );
        }
        self.stop_and_wait();
    }

    /// Asks the conductor to stop, then waits for the end of its thread; at once once it ended.
    fn stop_and_wait(&self) {
        if self.end.borrow().is_none() {
            self.conductor.request();
            self.await_end();
        }
    }

    /// Waits for the last word of the thread of the conductor, then for the end of the thread; a
    /// loop that comes meanwhile is dropped, as the engine stops.
    fn await_end(&self) {
        while self.end.borrow().is_none() {
            let said = self.queue.recv();
            self.take_end(said);
        }
        wait_for_the_end(&self.watch);
    }

    /// Keeps the last word of the thread of the conductor, when `said` is one; a queue closed is
    /// a thread ended without a word, as on a panic.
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
        self.end.get_mut().as_ref().map_or(
            ExitReport {
                cause: ExitCause::Asked,
                stop: None,
                conductor: None,
            },
            |end| end.report,
        )
    }

    /// Orders the stop of the host if its thread runs, and waits for its end.
    fn finish(&mut self) {
        if self.end.get_mut().is_none() {
            // Refused, the thread has ended: its last word is in the queue.
            let _ordered = self.orders.send(Order::Stop);
            self.await_end();
        }
    }
}

impl Drop for AwayEngine {
    fn drop(&mut self) {
        self.finish();
    }
}

#[cfg(test)]
mod tests;

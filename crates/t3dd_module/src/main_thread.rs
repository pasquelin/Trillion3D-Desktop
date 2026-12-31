//! The main thread a module takes
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
//! (A13.114),
//! `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
//! when the facade moves the conductor to a thread of its own, it publishes a door with the
//! registry of commands, and the main thread waits behind it. The module that runs the loop of the
//! system's events (`window`) finds the door in its preparation and gives it its loop, with what
//! asks that loop to leave. The facade names no type of the module: the loop comes to it through
//! these traits.

use std::any::Any;
use std::sync::{Arc, OnceLock};

use t3dd_base::{EngineError, ModuleName};

use crate::codes;

/// Fixed (format): the module that runs the loop of the system's events, whose loop takes the
/// main thread: the name its crate declares it under and the one the facade looks for.
pub const MAIN_THREAD_MODULE: ModuleName = ModuleName("window");

/// A loop a module gives the main thread to: the loop of the system's events.
///
/// What the loop owes the engine (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the preparation of the module never touches the
/// main thread, the windows are made inside the loop; while the engine stops in order, the loop
/// keeps serving its events and what is posted to it, until it is asked to leave, which comes
/// once the modules stopped: the stop of the module of the window closes what it holds through
/// the loop.
///
/// A loop says its type ([`Any`]): a program that runs the loop of the system itself — the
/// editor, whose windows outlive an engine — takes the loop given in place of running it, knows
/// it by its type, and serves it turn by turn in its own.
pub trait MainThreadLoop: Any + Send {
    /// Runs on the main thread until the loop leaves. To stop the engine, the loop calls
    /// `end.ask_stop()` and goes on serving until it is asked to leave. A loop that never returns
    /// (iOS, the Web) calls `end.stop_and_wait()` in its callback of exit, once it closed itself
    /// what it holds on the main thread. A loop that returns stops the engine: the facade asks the
    /// stop once the loop returned.
    ///
    /// # Errors
    ///
    /// What made the loop leave on a fault: the facade says it in the journal, stops the engine,
    /// and the run of the engine gives it, with an exit code of failure.
    fn run(self: Box<Self>, end: &dyn EngineEnd) -> Result<(), EngineError>;
}

/// What asks a loop given the main thread to leave, from any thread: the facade asks it once the
/// thread of the conductor has stopped the engine, or ended on a panic, so that the main thread
/// never stays in a loop with no engine behind it. Asked twice, or once the loop left, nothing.
/// **Asked before the loop runs** (a stop asked before the run, a fault at the first cycle), the
/// request is kept: the loop leaves as soon as it starts, without waiting for another.
pub trait LoopLeave: Send + Sync {
    /// Asks the loop to leave.
    fn leave(&self);
}

/// What stops the engine from the main thread, lent to a loop while it runs.
pub trait EngineEnd {
    /// Asks the stop of the engine and returns at once: the loop goes on serving until it is
    /// asked to leave, once the modules stopped.
    fn ask_stop(&self);

    /// Asks the stop of the engine, and returns once it is done: the modules stopped, the
    /// conductor closed, its thread ended. The main thread serves nothing meanwhile: only for a
    /// callback of exit, once the loop closed itself what it holds on the main thread. A second
    /// call returns at once.
    fn stop_and_wait(&self);
}

/// What puts a loop in the queue of the main thread: false when the main thread no longer waits
/// (the engine stops), the loop then dropped by the caller.
pub type MainThreadPost = Box<dyn Fn(Box<dyn MainThreadLoop>) -> bool + Send + Sync>;

/// The cell of what asks the loop given to leave, shared by the door and the facade.
type LeaveCell = Arc<OnceLock<Arc<dyn LoopLeave>>>;

/// The door of the main thread: published with the registry of commands by the facade, only when
/// the conductor runs on a thread of its own. One loop per engine passes it.
pub struct MainThreadDoor {
    post: MainThreadPost,
    /// What asks the loop given to leave: set by the first `give` only, which marks the door
    /// passed.
    leave: LeaveCell,
}

/// What the facade keeps of a door: the request to the loop given to leave.
#[derive(Clone)]
pub struct LeaveAsker(LeaveCell);

impl LeaveAsker {
    /// Asks the loop given to leave; nothing when no loop was given.
    pub fn ask(&self) {
        if let Some(leave) = self.0.get() {
            leave.leave();
        }
    }
}

impl MainThreadDoor {
    /// The door whose loops `post` puts in the queue of the main thread, and what asks the loop
    /// given to leave, which the facade keeps.
    pub fn new(post: MainThreadPost) -> (Self, LeaveAsker) {
        let leave: LeaveCell = Arc::new(OnceLock::new());
        let door = Self {
            post,
            leave: Arc::clone(&leave),
        };
        (door, LeaveAsker(leave))
    }

    /// Gives the main thread to `run`, which `leave` asks to leave: the main thread runs it as
    /// soon as it waits for it. What asks the loop to leave is kept before the loop is posted, so
    /// that a stop that comes meanwhile reaches it.
    ///
    /// # Errors
    ///
    /// `module.main_thread_given` (a loop passed the door already: one per engine);
    /// `module.main_thread_gone` (the main thread no longer waits: the engine stops; `run` is
    /// dropped).
    pub fn give(
        &self,
        run: Box<dyn MainThreadLoop>,
        leave: Arc<dyn LoopLeave>,
    ) -> Result<(), EngineError> {
        // What asks the loop to leave is kept first: the cell, set once, is the mark of the door
        // passed.
        if self.leave.set(leave).is_err() {
            return Err(EngineError::new(
                codes::MAIN_THREAD_GIVEN,
                t3dd_base::message!("a loop was given the main thread already";
                    hint = "give the main thread one loop per engine: the loop of the system's events"),
            ));
        }
        if (self.post)(run) {
            Ok(())
        } else {
            Err(EngineError::new(
                codes::MAIN_THREAD_GONE,
                t3dd_base::message!("the main thread no longer waits for a loop: the engine stops";
                    hint = "start the engine again to open its loop"),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};

    use t3dd_base::EngineError;
    use t3dd_base::sync::MutexThroughPoison;

    use super::{EngineEnd, LoopLeave, MainThreadDoor, MainThreadLoop};

    /// A loop that does nothing.
    struct Idle;

    impl MainThreadLoop for Idle {
        fn run(self: Box<Self>, _end: &dyn EngineEnd) -> Result<(), EngineError> {
            Ok(())
        }
    }

    /// Counts the requests to leave.
    struct Counted(AtomicU32);

    impl LoopLeave for Counted {
        fn leave(&self) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// One loop passes the door: a second is refused, and the request to leave reaches the first;
    /// a door whose main thread no longer waits refuses its loop.
    #[test]
    fn one_loop_passes_the_door_and_leaves_when_asked() {
        let posted: Arc<Mutex<Vec<Box<dyn MainThreadLoop>>>> = Arc::default();
        let queue = Arc::clone(&posted);
        let (door, asker) = MainThreadDoor::new(Box::new(move |run| {
            queue.locked().push(run);
            true
        }));
        // Before any loop, asking to leave reaches nobody.
        asker.ask();
        let leave = Arc::new(Counted(AtomicU32::new(0)));
        assert!(door.give(Box::new(Idle), leave.clone()).is_ok());
        let second = door.give(Box::new(Idle), Arc::new(Counted(AtomicU32::new(0))));
        assert_eq!(
            second.map_err(|refused| refused.code.as_str()),
            Err("module.main_thread_given")
        );
        assert_eq!(posted.locked().len(), 1);
        asker.ask();
        assert_eq!(leave.0.load(Ordering::Relaxed), 1);
        let (closed, _asker) = MainThreadDoor::new(Box::new(|_run| false));
        let refused = closed.give(Box::new(Idle), Arc::new(Counted(AtomicU32::new(0))));
        assert_eq!(
            refused.map_err(|refused| refused.code.as_str()),
            Err("module.main_thread_gone")
        );
    }
}

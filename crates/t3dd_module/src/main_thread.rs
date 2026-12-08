//! The main thread a module takes (`docs/design/core.md` amendment 25 point 24, amendment 46):
//! when the facade moves the conductor to a thread of its own, it publishes a door with the
//! registry of commands, and the main thread waits behind it. The module that runs the loop of the
//! system's events (`window`) finds the door in its preparation and gives it its loop, with what
//! asks that loop to leave. The facade names no type of the module: the loop comes to it through
//! these traits.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use t3dd_base::EngineError;

use crate::codes;

/// A loop a module gives the main thread to: the loop of the system's events.
pub trait MainThreadLoop: Send {
    /// Runs on the main thread until the loop leaves. `end` stops the engine and waits for its
    /// stop: a loop that never returns (iOS, the Web) calls it in its callback of exit; any other
    /// may, and the facade stops the engine anyway once the loop returned.
    ///
    /// # Errors
    ///
    /// What made the loop leave on a fault: the facade says it in the journal and stops the
    /// engine.
    fn run(self: Box<Self>, end: &dyn EngineEnd) -> Result<(), EngineError>;
}

/// What asks a loop given the main thread to leave, from any thread: the facade asks it once the
/// thread of the conductor has stopped the engine, or ended on a panic, so that the main thread
/// never stays in a loop with no engine behind it. Asked twice, or once the loop left, nothing.
pub trait LoopLeave: Send + Sync {
    /// Asks the loop to leave.
    fn leave(&self);
}

/// What stops the engine from the main thread, lent to a loop while it runs.
pub trait EngineEnd {
    /// Asks the stop of the engine, and returns once it is done: the modules stopped, the
    /// conductor closed, its thread ended. A second call returns at once.
    fn stop_and_wait(&self);
}

/// What puts a loop in the queue of the main thread: false when the main thread no longer waits
/// (the engine stops), the loop then dropped by the caller.
pub type MainThreadPost = Box<dyn Fn(Box<dyn MainThreadLoop>) -> bool + Send + Sync>;

/// The cell of what asks the loop given to leave, shared by the door and the facade.
type LeaveCell = Arc<OnceLock<Arc<dyn LoopLeave>>>;

/// The door of the main thread: published with the registry of commands by the facade, only when
/// the conductor runs on a thread of its own. One loop per process passes it.
pub struct MainThreadDoor {
    post: MainThreadPost,
    given: AtomicBool,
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
            given: AtomicBool::new(false),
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
    /// `module.main_thread_given` (a loop passed the door already: one per process);
    /// `module.main_thread_gone` (the main thread no longer waits: the engine stops; `run` is
    /// dropped).
    pub fn give(
        &self,
        run: Box<dyn MainThreadLoop>,
        leave: Arc<dyn LoopLeave>,
    ) -> Result<(), EngineError> {
        if self.given.swap(true, Ordering::AcqRel) {
            return Err(EngineError::new(
                codes::MAIN_THREAD_GIVEN,
                t3dd_base::message!("a loop was given the main thread already";
                    hint = "give the main thread one loop per process: the loop of the system's events"),
            ));
        }
        // The first give: the cell is empty, as only this call writes it.
        let _first = self.leave.set(leave);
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
    use std::sync::{Arc, Mutex, PoisonError};

    use t3dd_base::EngineError;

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
            queue
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(run);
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
        assert_eq!(
            posted.lock().unwrap_or_else(PoisonError::into_inner).len(),
            1
        );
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

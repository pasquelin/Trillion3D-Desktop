//! The tree held where the system gives neither groups of processes nor job objects: the leader
//! alone, waited for.

use std::io;
use std::process::{Child, Command, ExitStatus};

/// A program launched; nothing holds what it starts on this system.
pub struct TreeHeld {
    leader: Child,
}

impl TreeHeld {
    /// Launches `command`.
    ///
    /// # Errors
    ///
    /// The launch refused by the system.
    pub fn launch_held(mut command: Command) -> io::Result<Self> {
        command.spawn().map(|leader| Self { leader })
    }

    /// The number of the leader.
    pub fn id(&self) -> u32 {
        self.leader.id()
    }

    /// Nothing ends a tree from another thread on this system.
    pub fn ender(&self) -> TreeEnder {
        TreeEnder
    }

    /// Waits for the end of the leader.
    ///
    /// # Errors
    ///
    /// The refusal of the system to wait.
    pub fn take_back(&mut self) -> io::Result<ExitStatus> {
        self.leader.wait()
    }
}

/// Ends nothing on this system.
#[derive(Clone, Copy, Debug)]
pub struct TreeEnder;

impl TreeEnder {
    /// Ends nothing: no tool of this system ends a tree from outside. Never sent.
    pub fn end_all(&self) -> bool {
        false
    }
}

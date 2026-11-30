//! The producers of input: who writes the rings, and the contract a realisation fills.
//!
//! Each producer has one ring and is its one writer: the window system's events on the main
//! thread, the handlers of GameController (on the main thread too, a ring of their own), the
//! thread of the gamepads, the thread of the raw input (which also writes what it reads of
//! XInput). The injection by command has several writers and takes the bounded queue.

use t3dd_tasks::DedicatedContext;

use crate::ring::ProducerRing;

/// Fixed (format): a producer of input, and the order of its ring among equal times at the
/// boundary; its number is written in the description of each device.
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum ProducerKind {
    /// The events of the window system, on the main thread.
    Window = 0,
    /// The handlers of GameController, on the main thread.
    GameController = 1,
    /// The thread of the gamepads (gilrs).
    Pads = 2,
    /// The thread of the raw input, and what it reads of XInput.
    Raw = 3,
    /// The injection by command: several writers, the bounded queue.
    Injection = 4,
}

impl ProducerKind {
    /// Fixed (format): the producers, one ring each.
    pub const COUNT: usize = 5;

    /// The producer of its number.
    pub const fn from_number(number: u8) -> Option<Self> {
        match number {
            0 => Some(Self::Window),
            1 => Some(Self::GameController),
            2 => Some(Self::Pads),
            3 => Some(Self::Raw),
            4 => Some(Self::Injection),
            _ => None,
        }
    }

    /// Its place in the tables of the producers.
    pub const fn index(self) -> usize {
        self as usize
    }
}

/// A producer that runs on its own thread (gilrs, the raw input, the kit of a console):
/// started once when the module `input` starts, it writes 64-byte records into its ring and
/// advances the slots of its devices, until the scheduler asks its thread to stop. The events
/// of the window system are written by the loop of the window, through a ring of the same
/// kind, without this trait.
pub trait InputProducer: Send {
    /// Writes into `out` until `stop` says so (`DedicatedContext::should_stop`, the stop
    /// request of its dedicated thread); never waits on the engine, only on the system. It
    /// writes the board only through `out`, and asks it which kinds are served natively
    /// (`ProducerRing::served_natively`). It reads `out.accepts_presses()`: when it sees it
    /// fall, it calls `out.focus_lost(NO_WINDOW, …)` itself, once per loss, as it does not know
    /// which window lost the focus; while it stays false, it writes no press, axis, motion,
    /// wheel, touch nor text, and its releases pass. It never writes the word: only the main
    /// thread does, through the ring of the window.
    fn run(&mut self, out: &mut ProducerRing, stop: &DedicatedContext);
}

//! The producers of input: who writes the rings, and the contract a realisation fills.
//!
//! Each producer has one ring and is its one writer: the window system's events on the main
//! thread, the handlers of GameController (on the main thread too, a ring of their own), the
//! thread of the gamepads, the thread of the raw input (which also writes what it reads of
//! XInput). The injection by command has several writers and takes the bounded queue.

use core::sync::atomic::{AtomicBool, Ordering};

use t3dd_tasks::DedicatedContext;

use crate::board::InputStateBoard;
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

    /// Every producer, in the order of its number.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Window,
        Self::GameController,
        Self::Pads,
        Self::Raw,
        Self::Injection,
    ];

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

/// What a producer reads to know it must return: the stop request of the scheduler to its
/// thread, or, for a realisation tried without a scheduler, a flag.
pub struct StopToken<'a> {
    source: StopSource<'a>,
}

enum StopSource<'a> {
    Thread(&'a DedicatedContext),
    Flag(&'a AtomicBool),
}

impl<'a> StopToken<'a> {
    /// The stop request of the dedicated thread the producer runs on.
    pub fn of_thread(context: &'a DedicatedContext) -> Self {
        Self {
            source: StopSource::Thread(context),
        }
    }

    /// A flag raised by whoever stops the producer.
    pub fn of_flag(flag: &'a AtomicBool) -> Self {
        Self {
            source: StopSource::Flag(flag),
        }
    }

    /// Whether the producer must return.
    #[inline]
    pub fn should_stop(&self) -> bool {
        match self.source {
            StopSource::Thread(context) => context.should_stop(),
            StopSource::Flag(flag) => flag.load(Ordering::Acquire),
        }
    }
}

/// A producer that runs on its own thread (gilrs, the raw input, the kit of a console):
/// started once when the module `input` starts, it writes 64-byte records into its ring and
/// advances the slots of its devices, until its stop token says so. The events of the window
/// system are written by the loop of the window, through a ring of the same kind, without
/// this trait.
pub trait InputProducer: Send {
    /// Writes into `out` until `stop` says so; never waits on the engine, only on the system.
    /// The board is read for the kinds served natively.
    fn run(&mut self, out: &mut ProducerRing, board: &InputStateBoard, stop: &StopToken<'_>);
}

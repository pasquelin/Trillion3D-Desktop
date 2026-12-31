//! The producers of input: who writes the rings, and the contract a realisation fills.
//!
//! Each producer has one ring and is its one writer: the window system's events on the main
//! thread, the handlers of GameController (on the main thread too, a ring of their own), the
//! thread of the gamepads, the thread of the raw input (which also writes what it reads of
//! XInput), and the producers of the kit of a console, each on its thread. The injection by
//! command has several writers and takes the bounded queue.
//!
//! The ring of a producer lives with the module, not with its thread: it is lent to each life
//! of the thread by a place of one, taken when the thread starts and given back when it ends,
//! by a guard that gives it back when the producer panics too. A thread stopped and started
//! again finds its ring, its counts and its table of fingers.

use std::num::NonZeroUsize;
use std::sync::Arc;

use t3dd_collections::BoundedQueue;
use t3dd_tasks::DedicatedContext;

use crate::ring::ProducerRing;

/// Fixed (format): the number of the producer of the window, the first of equal times.
const WINDOW_NUMBER: u8 = 0;
/// Fixed (format): the number of the producer of GameController.
const GAME_CONTROLLER_NUMBER: u8 = 1;
/// Fixed (format): the number of the producer of the gamepads.
const PADS_NUMBER: u8 = 2;
/// Fixed (format): the number of the producer of the raw input.
const RAW_NUMBER: u8 = 3;
/// Fixed (format): the number of the injection, the last producer of the engine.
const INJECTION_NUMBER: u8 = 4;

/// Fixed (format): the producers of the engine, before those of the kit of a console.
pub(crate) const ENGINE_PRODUCERS: usize = INJECTION_NUMBER as usize + 1;

/// Fixed (format): the most producers a kit gives: the number of a producer, `5 + n`, holds
/// in the byte of the producer of the description of a device.
pub(crate) const PLATFORM_PRODUCERS_MOST: usize = u8::MAX as usize + 1 - ENGINE_PRODUCERS;

/// Fixed (format): a producer of input, and the order of its ring among equal times at the
/// boundary; its number is written in the description of each device: `Window` (0) <
/// `GameController` (1) < `Pads` (2) < `Raw` (3) < `Injection` (4) < `Platform(n)` (5 + n).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum ProducerKind {
    /// The events of the window system, on the main thread.
    Window,
    /// The handlers of GameController, on the main thread.
    GameController,
    /// The thread of the gamepads (gilrs).
    Pads,
    /// The thread of the raw input, and what it reads of XInput.
    Raw,
    /// The injection by command: several writers, the bounded queue.
    Injection,
    /// The producer `n` of the kit of a console, on its thread: `n` below the makers the host
    /// gives (`ProducerKind::platform`).
    Platform(u8),
}

impl ProducerKind {
    /// The producer `n` of the kit of a console: `None` past what the byte of a description
    /// numbers (`PLATFORM_PRODUCERS_MOST`).
    pub const fn platform(n: usize) -> Option<Self> {
        if n < PLATFORM_PRODUCERS_MOST {
            // Below the bound, `n` holds in a byte with the producers of the engine.
            Some(Self::Platform(n as u8))
        } else {
            None
        }
    }

    /// The producer of its number: every number past those of the engine is a producer of
    /// the kit of a console, `5 + n` being `Platform(n)`.
    pub(crate) const fn from_number(number: u8) -> Self {
        match number {
            WINDOW_NUMBER => Self::Window,
            GAME_CONTROLLER_NUMBER => Self::GameController,
            PADS_NUMBER => Self::Pads,
            RAW_NUMBER => Self::Raw,
            INJECTION_NUMBER => Self::Injection,
            // Past the five numbers matched above: at least `ENGINE_PRODUCERS`.
            n => Self::Platform(n - ENGINE_PRODUCERS as u8),
        }
    }

    /// Its number: `0` to `4`, then `5 + n`.
    pub(crate) const fn number(self) -> u8 {
        match self {
            Self::Window => WINDOW_NUMBER,
            Self::GameController => GAME_CONTROLLER_NUMBER,
            Self::Pads => PADS_NUMBER,
            Self::Raw => RAW_NUMBER,
            Self::Injection => INJECTION_NUMBER,
            Self::Platform(n) => n.saturating_add(ENGINE_PRODUCERS as u8),
        }
    }

    /// Its place in the tables of the producers: its number.
    pub(crate) const fn index(self) -> usize {
        self.number() as usize
    }
}

/// A producer that runs on its own thread (gilrs, the raw input, the kit of a console):
/// started when the module `input` starts, it writes 64-byte records into its ring and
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
    /// thread does, through the ring of the window. Its ring is lent for this life of its
    /// thread only.
    fn run(&mut self, out: &mut ProducerRing, stop: &DedicatedContext);
}

/// What makes a producer of the kit of a console, given by the host to the module at its
/// construction: called cold, never on the path of an event.
pub trait InputProducerMaker: Send + Sync {
    /// A fresh producer, for one life of its thread.
    fn make(&self) -> Box<dyn InputProducer>;
    /// The name of its path, which `input.status` and `input.device.list` show: read once.
    fn path_name(&self) -> &'static str;
}

/// The ring of a producer, lent to each life of its thread: a place of one, without a lock.
pub(crate) struct LentRing {
    place: Arc<BoundedQueue<ProducerRing>>,
}

impl LentRing {
    /// The place of `ring`, holding it.
    pub(crate) fn new(ring: ProducerRing) -> Self {
        let place = BoundedQueue::new(NonZeroUsize::MIN);
        let placed = place.push(ring).is_ok();
        debug_assert!(placed, "a new place of one takes its one ring");
        Self {
            place: Arc::new(place),
        }
    }

    /// The body of one life of the thread of `producer`: it takes the ring, runs the producer
    /// on it and gives it back, whether the producer returns or panics. A life that finds the
    /// ring still lent to an earlier one returns at once. Two operations of the place per
    /// life; nothing per event.
    pub(crate) fn body(
        &self,
        mut producer: Box<dyn InputProducer>,
    ) -> Box<dyn FnOnce(&DedicatedContext) + Send> {
        let place = Arc::clone(&self.place);
        Box::new(move |context: &DedicatedContext| {
            let Some(ring) = place.pop() else {
                return;
            };
            let mut lent = Borrowed {
                ring: Some(ring),
                place,
            };
            if let Some(ring) = lent.ring.as_mut() {
                producer.run(ring, context);
            }
        })
    }

    /// Whether the ring is home: no life of the thread holds it.
    #[cfg(test)]
    pub(crate) fn is_home(&self) -> bool {
        !self.place.is_empty()
    }
}

/// The ring a life of a thread holds, given back to its place as the life ends, by a return
/// or by the unwinding of a panic.
struct Borrowed {
    ring: Option<ProducerRing>,
    place: Arc<BoundedQueue<ProducerRing>>,
}

impl Drop for Borrowed {
    fn drop(&mut self) {
        if let Some(ring) = self.ring.take() {
            // The place held nothing while the life did: the push never fails.
            let _ = self.place.push(ring);
        }
    }
}

#[cfg(test)]
mod tests;

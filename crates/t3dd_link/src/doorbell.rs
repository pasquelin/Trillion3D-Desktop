//! The doorbell of the link (docs/design/commandes.md §3.2, §5): the loop of `mio` and its
//! waker, made once for the life of the host.
//!
//! The registry takes one waker for its whole life (`Registry::set_waker`), and the waker of a
//! loop of `mio` lives with that loop: so the loop outlives each life of the entry point. The
//! module makes the doorbell at its first switch-on and hands it to the host, which holds it
//! until its own end; each life of the endpoint borrows the loop when it opens and gives it
//! back when its thread ends, under a short lock, never in an image. Switched off after a first
//! switch-on, the module holds the descriptors of the loop (a queue of the kernel, and its
//! counter of wakes under Linux): no thread, no wake, no computing — the waker the registry
//! holds rings only a loop lent to a life.
//!
//! Why no life misses a wake. The mark `lent` changes with the loop, under the lock of its home:
//! set as a life borrows it, cleared as the loop comes back, so that a life that borrows it right
//! after never sees its mark cleared by the one before. An answer for a source of a life is put
//! in the outbound queue after that source greeted, so after the life borrowed the loop and set
//! the mark: the waker that follows reads it set. A wake that finds the loop home is for no
//! life: its envelopes wait in the queue, as they do before the first switch-on, when no waker
//! is installed, until the next life starts and reads the queue once before its first wait.
//! The depositor writes in the queue then reads the mark, the life writes the mark then reads
//! the queue: with a full fence on each side — the waker's between the envelope and the mark,
//! the life's between the mark and the queue —, one of the two sees the other, so an envelope
//! put as a life starts is read by its first pass, or rings it.

use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicBool, Ordering, fence};
use std::sync::{Arc, Mutex, PoisonError};

use mio::{Poll, Token, Waker};
use t3dd_command::{OutboundWaker, Registry};

use crate::error::LinkError;

/// Fixed (structure): the token of the waker in the loop.
pub(crate) const WAKE: Token = Token(1);

/// The loop of the entry point and its waker, for the life of the host.
pub struct LinkDoorbell {
    /// The waker of the loop: the registry rings it when envelopes wait, a handle of the
    /// endpoint when it stops it or changes its settings.
    waker: Arc<Waker>,
    /// The home of the loop, and whether a life holds it.
    home: Arc<Home>,
    /// Whether the registry holds the waker of this doorbell: set once, just after the registry
    /// took it.
    installed: AtomicBool,
}

impl LinkDoorbell {
    /// Makes the loop and its waker: two descriptors of the system, out of any image.
    ///
    /// # Errors
    ///
    /// The system refused the loop or its waker (`command.io_failed`).
    pub fn new() -> Result<Self, LinkError> {
        let poll = Poll::new().map_err(LinkError::io("making the loop of the entry point"))?;
        let waker = Waker::new(poll.registry(), WAKE)
            .map_err(LinkError::io("making the waker of the entry point"))?;
        Ok(Self {
            waker: Arc::new(waker),
            home: Arc::new(Home {
                poll: Mutex::new(Some(poll)),
                lent: AtomicBool::new(false),
            }),
            installed: AtomicBool::new(false),
        })
    }

    /// The waker the frame calls when envelopes wait for the endpoint, which
    /// [`LinkDoorbell::install_in`] installs in the registry: a full fence and the reading of a
    /// mark, then, while a life holds the loop, one call to the system; while the loop is home,
    /// none. No lock, no allocation. Not given out of the crate: installed by any other way, it
    /// would make the doorbell refuse its own waker.
    pub(crate) fn waker(&self) -> Box<dyn OutboundWaker> {
        Box::new(DoorbellWaker {
            waker: Arc::clone(&self.waker),
            home: Arc::clone(&self.home),
        })
    }

    /// Installs the waker of this doorbell in `registry`, once for the life of the host: a
    /// doorbell already installed does nothing; otherwise the registry takes the waker, then
    /// the doorbell is marked, with nothing between that may panic.
    ///
    /// # Errors
    ///
    /// `link.waker_taken`: the registry holds another waker already.
    pub fn install_in(&self, registry: &Registry) -> Result<(), LinkError> {
        if self.installed.load(Ordering::Acquire) {
            return Ok(());
        }
        if !registry.set_waker(self.waker()) {
            return Err(LinkError::WakerTaken);
        }
        self.installed.store(true, Ordering::Release);
        Ok(())
    }

    /// Whether the registry holds the waker of this doorbell.
    pub fn is_installed(&self) -> bool {
        self.installed.load(Ordering::Acquire)
    }

    /// Lends the loop to a life of the endpoint, with a share of the waker: a short lock.
    ///
    /// # Errors
    ///
    /// `module.earlier_thread_alive`: the loop is still lent to a life before.
    pub(crate) fn lend(&self) -> Result<(LentLoop, Arc<Waker>), LinkError> {
        let poll = {
            let mut home = self
                .home
                .poll
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let poll = home.take().ok_or(LinkError::LoopLent)?;
            self.home.lent.store(true, Ordering::Release);
            poll
        };
        Ok((
            LentLoop {
                poll: Some(poll),
                home: Arc::clone(&self.home),
            },
            Arc::clone(&self.waker),
        ))
    }

    /// Whether the loop is at home, lent to no life of the endpoint.
    pub fn is_home(&self) -> bool {
        !self.home.lent.load(Ordering::Acquire)
    }

    /// Holds the home of the loop, for the tests that see what a life does before its loop
    /// comes home: a life that gives it back waits until the guard drops.
    #[cfg(test)]
    pub(crate) fn hold_home(&self) -> std::sync::MutexGuard<'_, Option<Poll>> {
        self.home
            .poll
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl core::fmt::Debug for LinkDoorbell {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LinkDoorbell")
            .field("installed", &self.is_installed())
            .finish_non_exhaustive()
    }
}

/// The home of the loop: the loop itself between two lives, and the mark the waker reads.
struct Home {
    /// The loop, at home between two lives of the endpoint; lent while one serves.
    poll: Mutex<Option<Poll>>,
    /// Whether a life holds the loop: written under the lock of `poll`, as the loop leaves or
    /// comes back; read without it by the waker.
    lent: AtomicBool,
}

/// The waker the registry calls: `mio::Waker::wake`, one call to the system, when a life holds
/// the loop; nothing when the loop is home.
struct DoorbellWaker {
    waker: Arc<Waker>,
    home: Arc<Home>,
}

impl OutboundWaker for DoorbellWaker {
    fn wake(&self) {
        // Between the envelope put before this call and the reading of the mark: paired with
        // the fence of a life that starts, between its mark raised and its pass on the queue.
        fence(Ordering::SeqCst);
        if self.home.lent.load(Ordering::Acquire) {
            ring(&self.waker);
        }
    }
}

/// Rings `waker`; a refusal of the system is said in the journal.
pub(crate) fn ring(waker: &Waker) {
    if let Err(error) = waker.wake() {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the entry point could not be woken: {}",
            error.to_string().as_str()
        );
    }
}

/// The loop lent to one life of the endpoint: given back home when it drops, whatever ends the
/// life — the end of its loop, a failed opening, a thread that never started.
pub(crate) struct LentLoop {
    poll: Option<Poll>,
    home: Arc<Home>,
}

impl Deref for LentLoop {
    type Target = Poll;

    fn deref(&self) -> &Poll {
        match &self.poll {
            Some(poll) => poll,
            None => unreachable!("the loop is given back only when its lender drops"),
        }
    }
}

impl DerefMut for LentLoop {
    fn deref_mut(&mut self) -> &mut Poll {
        match &mut self.poll {
            Some(poll) => poll,
            None => unreachable!("the loop is given back only when its lender drops"),
        }
    }
}

impl Drop for LentLoop {
    fn drop(&mut self) {
        if let Some(poll) = self.poll.take() {
            let mut home = self
                .home
                .poll
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            // Cleared under the lock: a life that borrows the loop next sets it after.
            self.home.lent.store(false, Ordering::Release);
            *home = Some(poll);
        }
    }
}

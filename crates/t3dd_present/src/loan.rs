//! The case of the loan of the surface of one window (`docs/design/presentation.md` §3.6, §3.7):
//! the surface moves from its thread of presentation to the main thread and back, never shared.
//!
//! A word of state, changed only by an atomic exchange (`AcqRel`, read in `Acquire`): `none`,
//! `home` (on the thread of presentation), `lent` (on the main thread, for a creation or a resize
//! of its layer), `returned` (back in the case, not taken yet), `to_destroy` (the main thread
//! destroys it), `orphan` (its thread ended during a loan: the main thread destroys it instead
//! of giving it back). The surface itself lies in a queue of one place, which the word orders. A
//! new thread makes a surface only once the word says `none`, which it takes by an exchange: two
//! surfaces never live on one window. Who gives the case back to `none` wakes the thread that
//! waits on it (`SeqCst` with its look, so that a wake is never lost).

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::thread::Thread;

use t3dd_collections::BoundedQueue;
use t3dd_gpu::GpuSurface;
use t3dd_platform::WindowId;

/// The state of a case of loan.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum LoanState {
    /// No surface on the window.
    None,
    /// The surface is on its thread of presentation.
    Home,
    /// The surface is on the main thread, for what the case asks.
    Lent,
    /// The main thread put the surface back; its thread has not taken it yet.
    Returned,
    /// The surface is in the case for the main thread to destroy.
    ToDestroy,
    /// Its thread ended during a loan: the main thread destroys the surface it holds.
    Orphan,
}

impl LoanState {
    /// Fixed (format): every state, in the order of its number.
    const ALL: [Self; 6] = [
        Self::None,
        Self::Home,
        Self::Lent,
        Self::Returned,
        Self::ToDestroy,
        Self::Orphan,
    ];

    /// The state of number `number`.
    fn of(number: u8) -> Self {
        Self::ALL
            .get(usize::from(number))
            .copied()
            .unwrap_or(Self::None)
    }

    /// Its name, as `present.output.list` says it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Home => "home",
            Self::Lent => "lent",
            Self::Returned => "returned",
            Self::ToDestroy => "to_destroy",
            Self::Orphan => "orphan",
        }
    }
}

/// What a loan asks of the main thread.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum LoanAsk {
    /// Make the surface, the case empty.
    Create,
    /// Set the size of its layer to the size the case holds.
    Resize,
}

/// Fixed (structure): the one place of the surface in its case.
const ONE: NonZeroUsize = NonZeroUsize::MIN;

/// The case of the loan of the surface of one window: shared by its thread of presentation, the
/// main thread and the module.
#[derive(Debug)]
pub struct SurfaceLoan {
    window: WindowId,
    state: AtomicU8,
    ask: AtomicU8,
    /// The size asked by a resize, width high.
    extent: AtomicU64,
    surface: BoundedQueue<GpuSurface>,
    /// The thread that waits for the case to say `none`: a new thread of presentation, or the
    /// main thread closing the window.
    waiter: BoundedQueue<Thread>,
    /// Whether the main thread wants the surface back for good: the window closes, or the system
    /// takes its surface.
    wanted_back: AtomicBool,
    /// Whether the last creation the main thread made failed.
    failed: AtomicBool,
    /// The threads its surfaces ended on, for the tests.
    #[cfg(test)]
    ended_on: std::sync::Mutex<Vec<std::thread::ThreadId>>,
}

impl SurfaceLoan {
    /// The case of `window`, without a surface.
    pub fn new(window: WindowId) -> Self {
        Self {
            window,
            state: AtomicU8::new(LoanState::None as u8),
            ask: AtomicU8::new(LoanAsk::Create as u8),
            extent: AtomicU64::new(0),
            surface: BoundedQueue::new(ONE),
            waiter: BoundedQueue::new(ONE),
            wanted_back: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            #[cfg(test)]
            ended_on: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// Its window.
    pub fn window(&self) -> WindowId {
        self.window
    }

    /// Its state now.
    pub fn state(&self) -> LoanState {
        LoanState::of(self.state.load(Ordering::Acquire))
    }

    /// Changes the state from `from` to `to`: whether it held `from`.
    fn exchange(&self, from: LoanState, to: LoanState) -> Result<(), LoanState> {
        self.state
            .compare_exchange(from as u8, to as u8, Ordering::AcqRel, Ordering::Acquire)
            .map(drop)
            .map_err(LoanState::of)
    }

    /// Writes `to`, the state `none` waking the thread that waits on the case.
    fn set(&self, to: LoanState) {
        self.state.store(to as u8, Ordering::SeqCst);
        if to == LoanState::None
            && let Some(waiter) = self.waiter.pop()
        {
            waiter.unpark();
        }
    }

    // --- the thread of presentation ---

    /// Asks the main thread to make the surface: only on a case that says `none`, which it takes.
    /// Whether it took it.
    pub fn ask_create(&self) -> bool {
        self.failed.store(false, Ordering::Relaxed);
        self.ask.store(LoanAsk::Create as u8, Ordering::Relaxed);
        self.exchange(LoanState::None, LoanState::Lent).is_ok()
    }

    /// Lends `surface` to the main thread for the size `extent` of its layer.
    pub fn lend_for_resize(&self, surface: GpuSurface, extent: [u32; crate::PAIR]) {
        self.ask.store(LoanAsk::Resize as u8, Ordering::Relaxed);
        self.extent.store(
            (u64::from(extent[0]) << u32::BITS) | u64::from(extent[1]),
            Ordering::Relaxed,
        );
        // The case holds no surface while the thread holds it: the push holds.
        let _ = self.surface.push(surface);
        self.set(LoanState::Lent);
    }

    /// Takes the surface the main thread returned; `None` while it is lent, or when the creation
    /// failed (`creation_failed` then says so).
    pub fn take_back(&self) -> Option<GpuSurface> {
        if self.state() != LoanState::Returned {
            return None;
        }
        let surface = self.surface.pop();
        let next = if surface.is_some() {
            LoanState::Home
        } else {
            LoanState::None
        };
        // Only the thread changes `returned`: the exchange holds.
        if self.exchange(LoanState::Returned, next).is_err() {
            return None;
        }
        if next == LoanState::None {
            self.set(LoanState::None);
        }
        surface
    }

    /// Whether the last creation the main thread made failed.
    pub fn creation_failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    /// Whether the main thread wants the surface back for good.
    pub fn wanted_back(&self) -> bool {
        self.wanted_back.load(Ordering::SeqCst)
    }

    /// The thread of presentation ends, whatever the cause: its surface, at home, goes to the
    /// main thread to destroy; lent, the case says `orphan`; returned, `to_destroy`. Whether the
    /// main thread has something to do.
    pub fn give_up(&self, home: Option<GpuSurface>) -> bool {
        let given = self.give_up_inner(home);
        // The main thread may wait on the case to close the window: woken by the deposit.
        if given && let Some(waiter) = self.waiter.pop() {
            waiter.unpark();
        }
        given
    }

    /// `give_up`, without the wake.
    fn give_up_inner(&self, home: Option<GpuSurface>) -> bool {
        if let Some(surface) = home {
            let _ = self.surface.push(surface);
            self.set(LoanState::ToDestroy);
            return true;
        }
        match self.state() {
            LoanState::Lent => self.exchange(LoanState::Lent, LoanState::Orphan).is_ok(),
            LoanState::Returned => {
                if self.surface.is_empty() {
                    self.set(LoanState::None);
                    false
                } else {
                    self.exchange(LoanState::Returned, LoanState::ToDestroy)
                        .is_ok()
                }
            }
            LoanState::Home => {
                // Home without a surface in hand: nothing made yet.
                self.set(LoanState::None);
                false
            }
            LoanState::None | LoanState::ToDestroy | LoanState::Orphan => false,
        }
    }

    /// Waits on `thread` until the case says `none`: writes the thread in the place of the
    /// waiter, then reads the case again (`SeqCst`): either it sees `none`, or whoever writes
    /// `none` sees the thread. Whether the case says `none` now.
    pub fn wait_with(&self, thread: Thread) -> bool {
        let _ = self.waiter.pop();
        let _ = self.waiter.push(thread);
        if self.state.load(Ordering::SeqCst) == LoanState::None as u8 {
            let _ = self.waiter.pop();
            return true;
        }
        false
    }

    // --- the main thread ---

    /// What the case asks of a surface lent.
    pub(crate) fn ask(&self) -> LoanAsk {
        if self.ask.load(Ordering::Relaxed) == LoanAsk::Resize as u8 {
            LoanAsk::Resize
        } else {
            LoanAsk::Create
        }
    }

    /// The size a resize asks.
    pub(crate) fn asked_extent(&self) -> [u32; crate::PAIR] {
        let word = self.extent.load(Ordering::Relaxed);
        [
            u32::try_from(word >> u32::BITS).unwrap_or(u32::MAX),
            u32::try_from(word & u64::from(u32::MAX)).unwrap_or(u32::MAX),
        ]
    }

    /// Takes the surface lent, on the main thread; in the tests, a surface given up too.
    pub(crate) fn take_lent(&self) -> Option<GpuSurface> {
        self.surface.pop()
    }

    /// Gives `surface` back after the call lent, or, `None`, says the creation failed. A case
    /// marked `orphan` meanwhile gets the surface destroyed here instead, and says `none`.
    pub(crate) fn give_back(&self, surface: Option<GpuSurface>) {
        let failed = surface.is_none();
        self.failed.store(failed, Ordering::Relaxed);
        if let Some(surface) = surface {
            let _ = self.surface.push(surface);
        }
        if self.exchange(LoanState::Lent, LoanState::Returned).is_err() {
            // Orphan: its thread ended; the surface goes here, on the main thread.
            self.end(self.surface.pop());
            self.set(LoanState::None);
        }
    }

    /// Destroys a surface the case holds for the main thread (`to_destroy`, `orphan`), on the main
    /// thread: whether one went.
    pub(crate) fn destroy_held(&self) -> bool {
        match self.state() {
            LoanState::ToDestroy => {
                self.end(self.surface.pop());
                self.set(LoanState::None);
                true
            }
            LoanState::Orphan => {
                // Its surface is still in the hands of the main thread's call: `give_back` ends
                // it. A creation that never ran holds none.
                if let Some(surface) = self.surface.pop() {
                    self.end(Some(surface));
                    self.set(LoanState::None);
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    /// Ends `surface`, on the calling thread: the main thread.
    fn end(&self, surface: Option<GpuSurface>) {
        if let Some(surface) = surface {
            #[cfg(test)]
            self.ended_on
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(std::thread::current().id());
            drop(surface);
        }
    }

    /// The threads the surfaces of the case ended on, for the tests.
    #[cfg(test)]
    pub(crate) fn ended_on(&self) -> Vec<std::thread::ThreadId> {
        self.ended_on
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Asks the surface back for good: its thread deposits it at its next turn.
    pub(crate) fn want_back(&self) {
        self.wanted_back.store(true, Ordering::SeqCst);
    }

    /// The system gave the surface of the window back: a surface may be made again.
    pub(crate) fn restore(&self) {
        self.wanted_back.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;

    use t3dd_base::RawHandle;

    use super::*;

    fn case() -> SurfaceLoan {
        SurfaceLoan::new(WindowId::from_raw(RawHandle::new(0, NonZeroU32::MIN)))
    }

    /// A creation asked takes the case once: a second asker finds it taken, and only the case
    /// given back to `none` lets another ask. Fault seen failing: `ask_create` that writes `lent`
    /// without the exchange (two creations on one window).
    #[test]
    fn a_case_is_taken_once_for_a_creation() {
        let loan = case();
        assert!(loan.ask_create());
        assert!(!loan.ask_create(), "the case is taken");
        loan.give_back(None);
        assert_eq!(loan.state(), LoanState::Returned);
        assert!(loan.take_back().is_none());
        assert!(loan.creation_failed());
        assert_eq!(loan.state(), LoanState::None);
        assert!(loan.ask_create(), "a case back to none is taken again");
    }

    /// A thread that ends during a creation leaves the case `orphan`; the main thread, finishing
    /// its call, ends the surface instead of giving it back. Fault seen failing: `give_up` that
    /// leaves a lent case `lent`.
    #[test]
    fn an_orphan_creation_ends_on_the_main_thread() {
        let loan = case();
        assert!(loan.ask_create());
        assert!(loan.give_up(None));
        assert_eq!(loan.state(), LoanState::Orphan);
        loan.give_back(None);
        assert_eq!(loan.state(), LoanState::None);
    }
}

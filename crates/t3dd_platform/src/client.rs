//! What the threads other than the main thread hold of the windows (`docs/design/presentation.md`
//! §3.7, §4): a client that never calls the window system itself. It reserves a slot of the table
//! for a window asked, writes each request into a bounded queue of several writers, and wakes the
//! loop once per batch; it reads the table and the displays without a lock. The main thread
//! applies the requests at its next turn.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use t3dd_base::define_handle;
use t3dd_collections::{BoundedQueue, NameId};

use crate::backend::{LoopWaker, PAIR, WindowError};
use crate::codes;
use crate::cursor::CursorMode;
use crate::display::{DisplayBoard, DisplayKey, DisplayListView};
use crate::settings::ClosePolicy;
use crate::window::{SlotState, WindowBoard};

define_handle! {
    /// A window of the table: its slot and its generation. A handle of a window destroyed is
    /// refused (`window.stale_handle`).
    pub struct WindowId;
}

/// How a window takes the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum WindowMode {
    /// A window of the desktop, with its frame.
    #[default]
    Windowed,
    /// The whole display named, without a frame, the mode of the display kept; the display of
    /// the window when none is named.
    Borderless {
        /// The display; the window's own when absent.
        display: Option<DisplayKey>,
    },
    /// The whole display named, in a video mode of its own: the size of the display at its
    /// highest cadence; the display of the window when none is named.
    Exclusive {
        /// The display; the window's own when absent.
        display: Option<DisplayKey>,
    },
}

/// How a window asks the attention of the player without taking the focus.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AttentionKind {
    /// Once, discreetly.
    Informational,
    /// Until the player looks.
    Critical,
}

/// What a window is created with.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct WindowSpec {
    /// Its title.
    pub title: NameId,
    /// The size of its inner area, in pixels; the system's choice when absent, a part of the
    /// display (`window.initial_size_permille`).
    pub size_px: Option<[u32; PAIR]>,
    /// How it takes the screen.
    pub mode: WindowMode,
    /// Whether the system draws its frame.
    pub decorations: bool,
    /// Whether the method of input of the system is open for it.
    pub ime: bool,
}

/// A change of a window, applied on the main thread at its next turn: the system may adjust or
/// refuse, and `window.get` says what it did.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WindowChange {
    /// Its title.
    Title(NameId),
    /// The size of its inner area, in pixels.
    Size([u32; PAIR]),
    /// The position of its outer frame, in pixels.
    Position([i32; PAIR]),
    /// How it takes the screen.
    Mode(WindowMode),
    /// The cursor over it.
    Cursor(CursorMode),
    /// Whether the method of input is open.
    Ime(bool),
    /// Whether the system draws its frame.
    Decorations(bool),
    /// Shown, or hidden.
    Visible(bool),
    /// Minimised, or given back.
    Minimized(bool),
    /// Maximised, or given back.
    Maximized(bool),
    /// Asks the system to bring it to the front with the focus; the system may refuse.
    Focus,
    /// Asks the attention of the player.
    Attention(AttentionKind),
}

/// What a thread asks of the loop.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Request {
    /// Create the window of the slot reserved.
    Create {
        /// The window, its slot reserved.
        id: WindowId,
        /// What it is created with.
        spec: WindowSpec,
    },
    /// Change a window.
    Change {
        /// The window.
        id: WindowId,
        /// The change.
        change: WindowChange,
    },
    /// Destroy a window.
    Destroy {
        /// The window.
        id: WindowId,
    },
    /// Read the displays again.
    RereadDisplays,
    /// Ask a turn of the loop for a window at a time: the request of a test, in place of the hook
    /// of the main thread, which asks it in the module shipped (`fenetre-systeme`).
    #[cfg(any(test, feature = "conformance"))]
    AskTurn {
        /// The window.
        id: WindowId,
        /// The time, on the clock of the engine.
        at: t3dd_base::Nanos,
    },
}

/// The counts the loop and its clients keep, read by `window.status`.
#[derive(Debug, Default)]
pub(crate) struct PumpCounts {
    /// Requests refused for a full queue.
    pub busy: AtomicU64,
    /// Windows the system refused to create.
    pub refused: AtomicU64,
    /// Keys the system wrote itself when the focus changed, not written.
    pub synthetic_keys: AtomicU64,
    /// Batches of requests applied.
    pub request_turns: AtomicU64,
}

/// What the loop and every client share: the table, the displays, the queue of the requests,
/// the waker of the loop and the request to leave.
pub(crate) struct PumpShared {
    pub(crate) board: WindowBoard,
    pub(crate) displays: DisplayBoard,
    pub(crate) requests: BoundedQueue<Request>,
    /// What wakes the loop: set by the loop as it starts, on the main thread.
    pub(crate) waker: OnceLock<Arc<dyn LoopWaker>>,
    /// Whether a wake is posted that the loop has not served: a batch of requests wakes it once.
    pub(crate) wake_posted: AtomicBool,
    /// Whether the loop is asked to leave.
    pub(crate) leave: AtomicBool,
    /// Whether the loop is asked to close every window: the module `window` stops. A flag, not a
    /// request, so that a full queue never keeps a window open.
    pub(crate) close_all: AtomicBool,
    /// `window.close_policy` is `stop`, as the module last applied it.
    pub(crate) close_stops: AtomicBool,
    /// `window.initial_size_permille`, as the module last applied it.
    pub(crate) size_permille: AtomicU32,
    pub(crate) counts: PumpCounts,
}

impl PumpShared {
    /// The state of `windows` slots, a queue of `requests` places and `displays` slots for the
    /// displays.
    pub(crate) fn new(
        windows: NonZeroUsize,
        requests: NonZeroUsize,
        displays: NonZeroUsize,
    ) -> Self {
        Self {
            board: WindowBoard::new(windows),
            displays: DisplayBoard::new(displays),
            requests: BoundedQueue::new(requests),
            waker: OnceLock::new(),
            wake_posted: AtomicBool::new(false),
            leave: AtomicBool::new(false),
            close_all: AtomicBool::new(false),
            close_stops: AtomicBool::new(true),
            size_permille: AtomicU32::new(0),
            counts: PumpCounts::default(),
        }
    }

    /// Wakes the loop, once per batch: the first request after a turn wakes it, the others find
    /// the wake posted. Before the loop runs, the request waits in its queue, which the loop reads
    /// as it starts.
    pub(crate) fn wake(&self) {
        if !self.wake_posted.swap(true, Ordering::AcqRel) {
            self.wake_now();
        }
    }

    /// Wakes the loop once it set its waker; before, nothing: the loop reads the queue and the
    /// flags as it starts.
    fn wake_now(&self) {
        if let Some(waker) = self.waker.get() {
            waker.wake();
        }
    }

    /// Applies `window.close_policy` and `window.initial_size_permille`, as the module last read
    /// them: by the loop as it is made, by the module when the settings change.
    pub(crate) fn apply_base(&self, close_policy: ClosePolicy, initial_size_permille: u16) {
        self.close_stops
            .store(close_policy == ClosePolicy::Stop, Ordering::Relaxed);
        self.size_permille
            .store(u32::from(initial_size_permille), Ordering::Relaxed);
    }

    /// Asks the loop to leave, from any thread: the flag first, then the wake. A loop that has
    /// not started finds the flag as it starts and leaves at once (`core.md` amendment 46 point 10
    /// (d)): it sets its waker before it reads the flag, so one of the two sides sees the other.
    pub(crate) fn ask_leave(&self) {
        self.leave.store(true, Ordering::SeqCst);
        self.wake_now();
    }

    /// Asks the loop to close every window, from any thread, never waiting: the module stops.
    pub(crate) fn ask_close_all(&self) {
        self.close_all.store(true, Ordering::Release);
        self.wake_posted.store(true, Ordering::Release);
        self.wake_now();
    }

    /// Pushes `request` and wakes the loop.
    pub(crate) fn post(&self, request: Request) -> Result<(), WindowError> {
        if self.requests.push(request).is_err() {
            self.counts.busy.fetch_add(1, Ordering::Relaxed);
            return Err(busy());
        }
        self.wake();
        Ok(())
    }
}

/// The refusal of a full queue of requests.
pub(crate) fn busy() -> WindowError {
    let mut error = WindowError::new(
        codes::BUSY,
        t3dd_base::message!("the queue of the requests to the loop of the windows is full";
            hint = "retry after the next turn of the loop, or raise window.request_capacity"),
    );
    error.0.retryable = true;
    error
}

/// The refusal of a handle of a window destroyed.
pub(crate) fn stale() -> WindowError {
    WindowError::new(
        codes::STALE_HANDLE,
        t3dd_base::message!("this window no longer exists; window.list says which exist";
            hint_command = "window.list"),
    )
}

/// The refusal of a full table.
pub(crate) fn table_full() -> WindowError {
    WindowError::new(
        codes::TABLE_FULL,
        t3dd_base::message!("every slot of the table of the windows is taken";
            hint = "destroy a window, or raise window.max, taken when the module starts again"),
    )
}

/// What a client reads of one window.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct WindowView {
    /// The window.
    pub id: WindowId,
    /// Asked and not yet created, open, or closing.
    pub created: bool,
    /// Its title.
    pub title: Option<NameId>,
    /// The size of its inner area, in pixels.
    pub size_px: [u32; PAIR],
    /// The position of its outer frame, in pixels.
    pub position_px: [i32; PAIR],
    /// Its scale.
    pub scale: f64,
    /// Whether it has the focus.
    pub focused: bool,
    /// Whether it is hidden from sight.
    pub occluded: bool,
    /// Whether it is minimised.
    pub minimized: bool,
    /// Whether it is maximised.
    pub maximized: bool,
    /// Whether it is shown.
    pub visible: bool,
    /// The cursor over it.
    pub cursor: CursorMode,
    /// Whether the method of input is open for it.
    pub ime: bool,
    /// Whether it is in the whole display.
    pub borderless: bool,
    /// The holders of its native window: the main thread, and its surface.
    pub holders: u32,
}

/// What a thread other than the main thread holds of the windows: `Send + Sync`, never calls the
/// window system itself.
#[derive(Clone)]
pub struct WindowClient {
    pub(crate) shared: Arc<PumpShared>,
}

impl core::fmt::Debug for WindowClient {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WindowClient").finish_non_exhaustive()
    }
}

impl WindowClient {
    /// Asks a window: its slot reserved now, the window created by the main thread at its next
    /// turn. A window the system refuses then frees its slot, its handle stale.
    ///
    /// # Errors
    ///
    /// `window.table_full`; `window.busy` (`retryable`).
    pub fn request_create(&self, spec: &WindowSpec) -> Result<WindowId, WindowError> {
        let id = self.shared.board.claim().ok_or_else(table_full)?;
        if let Err(refused) = self.shared.post(Request::Create { id, spec: *spec }) {
            self.shared.board.unclaim(id);
            return Err(refused);
        }
        Ok(id)
    }

    /// Asks a change of a window.
    ///
    /// # Errors
    ///
    /// `window.stale_handle`; `window.busy` (`retryable`).
    pub fn request_change(&self, id: WindowId, change: &WindowChange) -> Result<(), WindowError> {
        self.live(id)?;
        self.shared.post(Request::Change {
            id,
            change: *change,
        })
    }

    /// Asks the destruction of a window: its surface first, then the window, on the main thread.
    ///
    /// # Errors
    ///
    /// `window.stale_handle`; `window.busy` (`retryable`).
    pub fn request_destroy(&self, id: WindowId) -> Result<(), WindowError> {
        self.live(id)?;
        self.shared.post(Request::Destroy { id })
    }

    /// Asks the main thread to read the displays again.
    ///
    /// # Errors
    ///
    /// `window.busy` (`retryable`).
    pub fn request_display_reread(&self) -> Result<(), WindowError> {
        self.shared.post(Request::RereadDisplays)
    }

    /// Asks a turn of the loop for the window `id` at `at`: the request of a test, in place of the
    /// hook of the main thread (16.17 (n) (3)).
    ///
    /// # Errors
    ///
    /// `window.stale_handle`; `window.busy` (`retryable`).
    #[cfg(any(test, feature = "conformance"))]
    pub fn ask_turn_for_tests(
        &self,
        id: WindowId,
        at: t3dd_base::Nanos,
    ) -> Result<(), WindowError> {
        self.live(id)?;
        self.shared.post(Request::AskTurn { id, at })
    }

    /// The displays, read under a sequence number, without a lock.
    pub fn displays(&self) -> DisplayListView<'_> {
        self.shared.displays.view()
    }

    /// One window, read without a lock.
    ///
    /// # Errors
    ///
    /// `window.stale_handle`.
    pub fn window(&self, id: WindowId) -> Result<WindowView, WindowError> {
        self.shared
            .board
            .view(id, self.shared.displays.read_retries())
            .ok_or_else(stale)
    }

    /// Every window of the table, in the order of the slots: written into `out`, which is
    /// cleared first.
    pub fn windows(&self, out: &mut Vec<WindowView>) {
        out.clear();
        for slot in 0..self.shared.board.len() {
            if let Some(view) = self
                .shared
                .board
                .view_slot(slot, self.shared.displays.read_retries())
            {
                out.push(view);
            }
        }
    }

    /// Whether `id` names a window asked or open.
    fn live(&self, id: WindowId) -> Result<(), WindowError> {
        match self.shared.board.state_of(id) {
            Some(SlotState::Asked | SlotState::Open) => Ok(()),
            _ => Err(stale()),
        }
    }
}

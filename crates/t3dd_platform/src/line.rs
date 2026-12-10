//! The line of the main thread a module that shows images registers with the loop
//! (`docs/design/presentation.md` §3.6, §3.7, amendment 22 points 8 to 10 and 21 (c), (e), (g)),
//! the notices of the windows, and the ring a reader takes them from.
//!
//! The loop calls each line registered on the main thread: at each batch of requests
//! (`SurfaceLine::serve`, where the loans of the surfaces are applied), with each notice of a
//! window (`SurfaceLine::notice`), and before it closes a window (`SurfaceLine::release`, which
//! gives the surface of the window back first). The line writes the state of the surface of each
//! window on the board the commands read (`LineWindows::set_surface`). A notice ring
//! (`NoticeRing`) is sized by `window.notice_capacity`, which the loop gives the line: full, the
//! notices of size are merged into one place, the last winning, and counted; the others are
//! counted lost.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use t3dd_collections::BoundedQueue;

use crate::backend::PAIR;
use crate::client::WindowId;
use crate::display::DisplayKey;
use crate::keepalive::WindowKeepAlive;

/// A notice of a window, of a fixed size (§4).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WindowNotice {
    /// The window was created.
    Created {
        /// The window.
        id: WindowId,
    },
    /// Its inner size or its scale changed.
    Resized {
        /// The window.
        id: WindowId,
        /// The inner size, in pixels.
        size_px: [u32; PAIR],
        /// The scale.
        scale: f64,
    },
    /// It moved.
    Moved {
        /// The window.
        id: WindowId,
    },
    /// It took or lost the focus.
    Focus {
        /// The window.
        id: WindowId,
        /// Whether it has the focus.
        focused: bool,
    },
    /// It was hidden from sight, or came back.
    Occluded {
        /// The window.
        id: WindowId,
        /// Whether it is hidden.
        occluded: bool,
    },
    /// The system gives it another display.
    DisplayChanged {
        /// The window.
        id: WindowId,
        /// The display, 0 for none of the list.
        display: DisplayKey,
    },
    /// The system took its surface back (Android in the background).
    SurfaceRevoked {
        /// The window.
        id: WindowId,
    },
    /// The system gave its surface back.
    SurfaceRestored {
        /// The window.
        id: WindowId,
    },
    /// The person asked to close it.
    CloseRequested {
        /// The window.
        id: WindowId,
    },
    /// It was destroyed.
    Destroyed {
        /// The window.
        id: WindowId,
    },
}

impl WindowNotice {
    /// The window it is of.
    pub fn window(&self) -> WindowId {
        match *self {
            Self::Created { id }
            | Self::Resized { id, .. }
            | Self::Moved { id }
            | Self::Focus { id, .. }
            | Self::Occluded { id, .. }
            | Self::DisplayChanged { id, .. }
            | Self::SurfaceRevoked { id }
            | Self::SurfaceRestored { id }
            | Self::CloseRequested { id }
            | Self::Destroyed { id } => id,
        }
    }
}

/// The state of the surface of a window, as `window.list` and `window.get` say it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[repr(u8)]
pub enum SurfaceState {
    /// No surface: no module presents on it.
    #[default]
    None,
    /// A surface is being made for it.
    Creating,
    /// A surface presents on it.
    Presenting,
    /// Its surface goes: an older one not given back or not destroyed yet.
    Releasing,
    /// The system took its surface back.
    Revoked,
}

impl SurfaceState {
    /// Fixed (format): every state, in the order of its number on the board.
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Creating,
        Self::Presenting,
        Self::Releasing,
        Self::Revoked,
    ];

    /// Its name, as the commands say it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Creating => "creating",
            Self::Presenting => "presenting",
            Self::Releasing => "releasing",
            Self::Revoked => "revoked",
        }
    }

    /// Its number on the board.
    pub(crate) const fn number(self) -> u8 {
        self as u8
    }

    /// The state of number `number`; `None` for an unknown one.
    pub(crate) fn of(number: u8) -> Self {
        Self::ALL
            .get(usize::from(number))
            .copied()
            .unwrap_or_default()
    }
}

/// What the loop lends a line on the main thread: the windows, their sizes, and what it says.
pub trait LineWindows {
    /// The hold of the native window of `window`, cloned: `None` when it is not open.
    fn keep_alive(&mut self, window: WindowId) -> Option<WindowKeepAlive>;
    /// Its inner size and its scale, as the table keeps them.
    fn size_of(&self, window: WindowId) -> Option<([u32; PAIR], f64)>;
    /// The display the system gives `window`, by the identifier the system gives the display,
    /// as the table keeps it; `None` when it is on none of the list, or not open.
    fn display_of(&self, window: WindowId) -> Option<DisplayKey>;
    /// Writes the state of the surface of `window` for the commands; a change says
    /// `window.surface_revoked` or `window.surface_restored` when it is one.
    fn set_surface(&mut self, window: WindowId, state: SurfaceState);
    /// Says that the surface of `window` is slow to go: `window.surface_release_slow`, with the
    /// wait so far.
    fn release_slow(&mut self, window: WindowId, waited_ms: u64);
    /// `window.surface_release_warn_ms`: the wait past which a surface slow to go is said.
    fn release_warn_ms(&self) -> u64;
    /// `window.notice_capacity`: the places of a notice ring.
    fn notice_capacity(&self) -> NonZeroUsize;
    /// `window.display.poll_ms`: how often an output that presents asks the displays read again
    /// where no notice of the system says them.
    fn display_poll_ms(&self) -> u64;
}

/// The line of the main thread of a module that shows images on the windows, registered with the
/// loop (`WindowClient::register_line`): called on the main thread only.
pub trait SurfaceLine: Send {
    /// At each batch of requests, before they are applied: the loans of the surfaces.
    fn serve(&mut self, windows: &mut dyn LineWindows);
    /// A notice of a window, as the loop writes it.
    fn notice(&mut self, notice: WindowNotice, windows: &mut dyn LineWindows);
    /// The window `window` is about to close: its surface goes first. Returns once no surface
    /// holds the window; its waits are bounded by the turns of the threads that present, and
    /// said past `window.surface_release_warn_ms`.
    fn release(&mut self, window: WindowId, windows: &mut dyn LineWindows);
    /// Whether the module that registered it ended and the line holds nothing more: the loop
    /// lets it go.
    fn ended(&self) -> bool;
}

/// A ring of notices of one reader: one writer (the main thread), one reader.
#[derive(Debug)]
pub struct NoticeRing {
    notices: BoundedQueue<WindowNotice>,
    /// The size of the last notice of size that found the ring full, packed.
    merged_size: AtomicU64,
    /// Its scale, by its bits.
    merged_scale: AtomicU64,
    /// Its window, by its raw handle.
    merged_window: AtomicU64,
    /// Whether a merged notice of size waits.
    merged: AtomicBool,
    /// The window of a notice of destruction that found the ring full, by its raw handle: kept in
    /// a place of its own, never lost, read last (the destruction is the last notice of a
    /// window).
    destroyed: AtomicU64,
    /// Whether a kept notice of destruction waits.
    destroyed_waits: AtomicBool,
    /// The other notices that found the ring full.
    lost: AtomicU64,
}

impl NoticeRing {
    /// A ring of `capacity` places: off the image.
    pub fn new(capacity: NonZeroUsize) -> Self {
        Self {
            notices: BoundedQueue::new(capacity),
            merged_size: AtomicU64::new(0),
            merged_scale: AtomicU64::new(0),
            merged_window: AtomicU64::new(0),
            merged: AtomicBool::new(false),
            destroyed: AtomicU64::new(0),
            destroyed_waits: AtomicBool::new(false),
            lost: AtomicU64::new(0),
        }
    }

    /// Writes `notice`; full, a notice of size is merged into the one place, the last winning,
    /// and from then on every notice of size goes to that place until the reader takes it, so
    /// that an older size is never read after a newer one; a notice of destruction goes to a place
    /// of its own, never lost; another is counted lost. One writer, the main thread. Never waits,
    /// never allocates.
    pub fn push(&self, notice: WindowNotice) {
        // A merged size waits: a newer size goes to its place, never into the ring before it.
        let merging =
            matches!(notice, WindowNotice::Resized { .. }) && self.merged.load(Ordering::Acquire);
        let notice = if merging {
            notice
        } else {
            let Err(notice) = self.notices.push(notice) else {
                return;
            };
            notice
        };
        match notice {
            WindowNotice::Destroyed { id } => {
                self.destroyed.store(id.raw().to_word(), Ordering::Relaxed);
                self.destroyed_waits.store(true, Ordering::Release);
            }
            WindowNotice::Resized { id, size_px, scale } => {
                // Relaxed: published by the flag below.
                self.merged_size.store(pack(size_px), Ordering::Relaxed);
                self.merged_scale.store(scale.to_bits(), Ordering::Relaxed);
                self.merged_window
                    .store(id.raw().to_word(), Ordering::Relaxed);
                self.merged.store(true, Ordering::Release);
            }
            _ => {
                self.lost.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// The next notice: those of the ring first, then a notice of size merged, then a notice of
    /// destruction kept. Never waits.
    pub fn pop(&self) -> Option<WindowNotice> {
        if let Some(notice) = self.notices.pop() {
            return Some(notice);
        }
        if !self.merged.swap(false, Ordering::Acquire) {
            if self.destroyed_waits.swap(false, Ordering::Acquire) {
                let id = WindowId::from_raw(t3dd_base::RawHandle::from_word(
                    self.destroyed.load(Ordering::Relaxed),
                )?);
                return Some(WindowNotice::Destroyed { id });
            }
            return None;
        }
        let id = WindowId::from_raw(t3dd_base::RawHandle::from_word(
            self.merged_window.load(Ordering::Relaxed),
        )?);
        Some(WindowNotice::Resized {
            id,
            size_px: unpack(self.merged_size.load(Ordering::Relaxed)),
            scale: f64::from_bits(self.merged_scale.load(Ordering::Relaxed)),
        })
    }

    /// The other notices lost because the ring was full.
    pub fn lost(&self) -> u64 {
        self.lost.load(Ordering::Relaxed)
    }
}

/// Two 32-bit numbers in one word, the first high.
fn pack([first, second]: [u32; PAIR]) -> u64 {
    (u64::from(first) << u32::BITS) | u64::from(second)
}

/// The two numbers of a word `pack` wrote.
fn unpack(word: u64) -> [u32; PAIR] {
    let high = u32::try_from(word >> u32::BITS).unwrap_or(u32::MAX);
    let low = u32::try_from(word & u64::from(u32::MAX)).unwrap_or(u32::MAX);
    [high, low]
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;

    use t3dd_base::RawHandle;

    use super::*;

    /// The window of slot `index`.
    fn window(index: u32) -> WindowId {
        WindowId::from_raw(RawHandle::new(index, NonZeroU32::MIN))
    }

    /// A reader that lags far behind a resize with the mouse never makes the ring lose a notice:
    /// the notices of size past its places are merged, the last winning; the notice of the
    /// destruction that follows is kept. Fault seen failing: a notice of size past the places
    /// counted lost like the others (the last size is never read).
    #[test]
    fn notice_ring_never_fills_when_present_thread_lags() {
        let places = 4;
        let ring = NoticeRing::new(NonZeroUsize::new(places).unwrap_or(NonZeroUsize::MIN));
        let id = window(3);
        let sizes = 1_000_u32;
        for width in 0..sizes {
            ring.push(WindowNotice::Resized {
                id,
                size_px: [width, width + 1],
                scale: 2.0,
            });
        }
        let mut read = Vec::new();
        while let Some(notice) = ring.pop() {
            read.push(notice);
        }
        assert_eq!(ring.lost(), 0, "no notice lost");
        assert_eq!(read.len(), places + 1, "the places, then the merged one");
        assert_eq!(
            read.last(),
            Some(&WindowNotice::Resized {
                id,
                size_px: [sizes - 1, sizes],
                scale: 2.0
            }),
            "the last size wins"
        );
        ring.push(WindowNotice::Destroyed { id });
        assert_eq!(ring.pop(), Some(WindowNotice::Destroyed { id }));
    }

    /// A reader that takes notices while the writer goes on: once a size is merged, a newer size
    /// is never read before it, so the last size read is the last written. Fault seen failing: a
    /// newer size pushed into the ring while a merged one waits (the merged, older, read last).
    #[test]
    fn the_last_size_written_is_the_last_read() {
        let places = 2;
        let ring = NoticeRing::new(NonZeroUsize::new(places).unwrap_or(NonZeroUsize::MIN));
        let id = window(5);
        let resized = |width: u32| WindowNotice::Resized {
            id,
            size_px: [width, width],
            scale: 1.0,
        };
        for width in 0..4 {
            ring.push(resized(width));
        }
        // The reader takes one; the writer writes a newer size.
        assert!(ring.pop().is_some());
        ring.push(resized(9));
        let mut last = None;
        while let Some(notice) = ring.pop() {
            last = Some(notice);
        }
        assert_eq!(last, Some(resized(9)), "the newest size read last");
    }

    /// A notice of destruction that finds the ring full is kept, never lost. Fault seen failing:
    /// counted lost like the others (the reader never learns its window went).
    #[test]
    fn a_destruction_is_never_lost() {
        let places = 2;
        let ring = NoticeRing::new(NonZeroUsize::new(places).unwrap_or(NonZeroUsize::MIN));
        let id = window(6);
        for _ in 0..places {
            ring.push(WindowNotice::Moved { id });
        }
        ring.push(WindowNotice::Destroyed { id });
        let mut read = Vec::new();
        while let Some(notice) = ring.pop() {
            read.push(notice);
        }
        assert_eq!(read.last(), Some(&WindowNotice::Destroyed { id }));
        assert_eq!(ring.lost(), 0);
    }
}

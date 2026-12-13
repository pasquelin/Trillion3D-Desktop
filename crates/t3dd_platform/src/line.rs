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
use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_collections::BoundedQueue;
use t3dd_math::PAIR_PARTS;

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
        size_px: [u32; PAIR_PARTS],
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
    fn size_of(&self, window: WindowId) -> Option<([u32; PAIR_PARTS], f64)>;
    /// The display the system gives `window`, by the identifier the system gives the display,
    /// as the table keeps it; `None` when it is on none of the list, or not open.
    fn display_of(&self, window: WindowId) -> Option<DisplayKey>;
    /// Whether `window` is hidden from sight or minimised, as the table keeps it; `None` when it
    /// is not open.
    fn hidden_of(&self, window: WindowId) -> Option<bool>;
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

/// How the loop asks a line to give the surface of a window back before the window closes
/// (`docs/design/presentation.md` §3.7, the state « closing »).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReleaseWait {
    /// The closing begins without a wait: the line asks the surface back and says whether none
    /// holds the window yet; the loop asks again at each of its next batches, the window
    /// « closing » meanwhile, and destroys it once every line says none does. Where the system
    /// lets the thread that presents end its surface itself (all but Apple's), the line never
    /// waits here.
    Begin,
    /// The line returns only once no surface holds the window: the system takes the surfaces
    /// back before its callback returns (Android in the background), or the life of the loop
    /// ends in this turn. Its waits are bounded by the turns of the threads that present, and
    /// said past `window.surface_release_warn_ms`.
    UntilReleased,
}

/// The line of the main thread of a module that shows images on the windows, registered with the
/// loop (`WindowClient::register_line`): called on the main thread only.
pub trait SurfaceLine: Send {
    /// At each batch of requests, before they are applied: the loans of the surfaces.
    fn serve(&mut self, windows: &mut dyn LineWindows);
    /// A notice of a window, as the loop writes it. At its taking by the loop, a line is first
    /// told the state of the windows open (`Created`, then `SurfaceRevoked` for a surface the
    /// system holds back); a `Created` may so come twice for one window, without effect.
    fn notice(&mut self, notice: WindowNotice, windows: &mut dyn LineWindows);
    /// The list of the displays changed: a display added or removed, or one whose place, size,
    /// scale, cadence, range or high range changed (a cadence the person changed, a display that
    /// moves to another mode), its new version written first (`DisplayListView::version`), and
    /// the windows that the system gives another display told before (`DisplayChanged`). Called
    /// once per read of the loop that found a change past the headroom of the high range now; a
    /// change of that headroom alone raises the version without telling the lines (the threads
    /// that present follow the version themselves); never at rest.
    fn displays_changed(&mut self, windows: &mut dyn LineWindows);
    /// The window `window` is about to close, or the system takes its surface: its surface goes
    /// first, as `wait` says. Whether no surface of the line holds the window now; always under
    /// `ReleaseWait::UntilReleased`.
    fn release(
        &mut self,
        window: WindowId,
        windows: &mut dyn LineWindows,
        wait: ReleaseWait,
    ) -> bool;
    /// Whether the module that registered it ended and the line holds nothing more: the loop
    /// lets it go.
    fn ended(&self) -> bool;
}

/// A ring of notices of one reader: one writer (the main thread), one reader.
#[derive(Debug)]
pub struct NoticeRing {
    notices: BoundedQueue<WindowNotice>,
    /// The last notice of size that found the ring full, whole in one place: the reader takes it
    /// whole, never a size of one notice with the scale of another.
    merged: BoundedQueue<WindowNotice>,
    /// The notices of size merged away: an older size replaced in that place before the reader
    /// took it, never read.
    merges: AtomicU64,
    /// The window of the notice of destruction, by its raw handle, 0 when none waits: always in a
    /// place of its own, never in the ring, never lost, read last (the destruction is the last
    /// notice of a window: never read before a size merged).
    destroyed: AtomicU64,
    /// The other notices that found the ring full.
    lost: AtomicU64,
}

/// Fixed (structure): the one place of the merged notice of size.
const ONE: NonZeroUsize = NonZeroUsize::MIN;

impl NoticeRing {
    /// A ring of `capacity` places: off the image.
    pub fn new(capacity: NonZeroUsize) -> Self {
        Self {
            notices: BoundedQueue::new(capacity),
            merged: BoundedQueue::new(ONE),
            merges: AtomicU64::new(0),
            destroyed: AtomicU64::new(0),
            lost: AtomicU64::new(0),
        }
    }

    /// Writes `notice`; full, a notice of size goes to the one place of the merged size, the last
    /// winning, and from then on every notice of size goes to that place until the reader takes
    /// it, so that an older size is never read after a newer one; an older size replaced there is
    /// counted merged; a notice of destruction always goes to a place of its own, read last,
    /// never lost; another is counted lost. One writer, the main thread. Never waits, never
    /// allocates.
    pub fn push(&self, notice: WindowNotice) {
        if let WindowNotice::Destroyed { id } = notice {
            self.destroyed.store(id.raw().to_word(), Ordering::Release);
            return;
        }
        // A merged size waits: a newer size goes to its place, never into the ring before it.
        let merging = matches!(notice, WindowNotice::Resized { .. }) && !self.merged.is_empty();
        let notice = if merging {
            notice
        } else {
            let Err(notice) = self.notices.push(notice) else {
                return;
            };
            notice
        };
        match notice {
            WindowNotice::Resized { .. } => {
                // The older merged size gives its place to the newer one, counted; taken by the
                // reader meanwhile, it was read before it, not counted. The writer alone pushes:
                // the place is free.
                if self.merged.pop().is_some() {
                    self.merges.fetch_add(1, Ordering::Relaxed);
                }
                let _ = self.merged.push(notice);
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
        if let Some(notice) = self.merged.pop() {
            return Some(notice);
        }
        // A word of 0 is no handle (its generation is never 0): nothing waits.
        let word = self.destroyed.swap(0, Ordering::Acquire);
        let raw = t3dd_base::RawHandle::from_word(word)?;
        // A notice written before the destruction, after the looks above, is read first: the
        // destruction put back, read at the next call, always last.
        if let Some(notice) = self.notices.pop().or_else(|| self.merged.pop()) {
            self.destroyed.store(word, Ordering::Release);
            return Some(notice);
        }
        Some(WindowNotice::Destroyed {
            id: WindowId::from_raw(raw),
        })
    }

    /// The other notices lost because the ring was full.
    pub fn lost(&self) -> u64 {
        self.lost.load(Ordering::Relaxed)
    }

    /// The notices of size merged away because the ring was full: older sizes never read.
    pub fn merged(&self) -> u64 {
        self.merges.load(Ordering::Relaxed)
    }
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
        assert_eq!(
            ring.merged(),
            u64::from(sizes) - u64::try_from(places).unwrap_or(u64::MAX) - 1,
            "each size past the places replaced before it was read, counted; the last kept"
        );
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

    /// A notice of destruction is read after a size merged, even when the ring has room again:
    /// it is the last notice of its window. Fault seen failing: the destruction pushed into the
    /// ring when it has room (read before the merged size, which then speaks of a window gone).
    #[test]
    fn a_destruction_is_read_after_a_merged_size() {
        let places = 2;
        let ring = NoticeRing::new(NonZeroUsize::new(places).unwrap_or(NonZeroUsize::MIN));
        let id = window(7);
        let resized = |width: u32| WindowNotice::Resized {
            id,
            size_px: [width, width],
            scale: 1.0,
        };
        for width in 0..3 {
            ring.push(resized(width));
        }
        // The reader takes one: the ring has room again.
        assert!(ring.pop().is_some());
        ring.push(WindowNotice::Destroyed { id });
        let mut read = Vec::new();
        while let Some(notice) = ring.pop() {
            read.push(notice);
        }
        assert_eq!(
            read,
            [resized(1), resized(2), WindowNotice::Destroyed { id }]
        );
        assert_eq!(ring.merged(), 0, "no size replaced before it was read");
    }

    /// Fixed (test): the rounds of the race of a writer and a reader on one ring.
    const RACES: u32 = 200;

    /// A writer pushes sizes then the destruction while the reader takes notices in a loop: the
    /// destruction is always the last notice read. The fault it guards (the destruction read
    /// without the ring and the merged place read again after it) opens a window of a few
    /// instructions: not seen failing in 600 rounds; the order under a real writer is kept.
    #[test]
    fn a_destruction_is_read_last_while_the_writer_runs() {
        let places = 2;
        let id = window(8);
        for _ in 0..RACES {
            let ring = NoticeRing::new(NonZeroUsize::new(places).unwrap_or(NonZeroUsize::MIN));
            let read = std::thread::scope(|scope| {
                let writer = scope.spawn(|| {
                    for width in 0..4 {
                        ring.push(WindowNotice::Resized {
                            id,
                            size_px: [width, width],
                            scale: 1.0,
                        });
                    }
                    ring.push(WindowNotice::Destroyed { id });
                });
                let mut read = Vec::new();
                while read.last() != Some(&WindowNotice::Destroyed { id }) {
                    if let Some(notice) = ring.pop() {
                        read.push(notice);
                    }
                }
                let _ = writer.join();
                read.extend(core::iter::from_fn(|| ring.pop()));
                read
            });
            assert_eq!(
                read.last(),
                Some(&WindowNotice::Destroyed { id }),
                "the destruction last: {read:?}"
            );
            assert_eq!(
                read.iter()
                    .filter(|notice| matches!(notice, WindowNotice::Destroyed { .. }))
                    .count(),
                1
            );
        }
    }
}

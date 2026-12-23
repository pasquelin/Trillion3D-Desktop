//! The line of the events: what an interface of the engine's own (the editor) registers to receive,
//! on the main thread, every event of the windows as the system gives it
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/020-presentation-suite-les-manettes-gilrs-est-le-chem.md`
//! §3.9.1). A game reads the rings of the input instead, which receive the same events whether a line
//! is registered or not.
//!
//! **At a passage of the loop**: `EventLine::event` for each event, once the table of the windows holds
//! it; then `EventLine::serve`, once, before the requests are applied: what the line asks there of a
//! `WindowClient` is applied in the same passage. Another thread that has something for the line keeps
//! it where the line reads it and calls `WindowClient::wake_loop`. **Without a line, an event costs a
//! test. With one, nothing is allocated.**

use t3dd_base::Nanos;
use t3dd_math::PAIR_PARTS;

use crate::backend::PlatformEvent;
use crate::client::{WindowClient, WindowId, WindowPlace};
use crate::line::LineWindows;

/// Where a window is on the desktop, in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WindowFrame {
    /// The top left corner of its inner area: with the position of the pointer, where the pointer is
    /// on the desktop.
    pub inner_px: [i32; PAIR_PARTS],
    /// The top left corner of its outer frame.
    pub outer_px: [i32; PAIR_PARTS],
    /// The size of its outer frame: with the inner size, the height of the bar the system draws.
    pub outer_size_px: [u32; PAIR_PARTS],
}

/// What the loop lends the line of the events, on the main thread.
pub trait EventWindows: LineWindows {
    /// The client of the life of the module `window` the loop serves now. The line outlives a life; a
    /// client it kept from one that ended asks nothing of the loop any more. Nothing allocated.
    fn client(&self) -> WindowClient;
    /// Where `window` is, read of the system: at `EventLine::opened` and `EventLine::serve`, `None` at
    /// an event, where the system does not say it (Wayland), and for a window not open.
    fn frame_of(&mut self, window: WindowId) -> Option<WindowFrame>;
    /// Where `window` is on its display, to open it there again (`WindowPlace::OnDisplay`): read and
    /// absent as `frame_of`, and none while it is minimised, maximised or in full screen, which keep
    /// the place told before. Asked at `EventLine::serve`: as a window opens, X11 may still name the
    /// display of the pointer.
    fn place_of(&mut self, window: WindowId) -> Option<WindowPlace>;
}

/// The line of the events, called on the main thread alone; every call returns without waiting.
pub trait EventLine {
    /// The window `window` opened, or was open as the line took its place.
    fn opened(&mut self, window: WindowId, windows: &mut dyn EventWindows);
    /// The event `event` of `window` (none for one of no window, or of a window the table does not
    /// hold), received at `received` on the clock of the engine. Every one is given, the keys the
    /// system writes itself comprised (`synthetic`), which are no press of the person; but the press
    /// the header of the window takes, and its release (`HeaderPress`), go to no one else. A text comes
    /// after the key that typed it, Control or Command held or not: the line leaves it out then.
    fn event(
        &mut self,
        window: Option<WindowId>,
        event: &PlatformEvent<'_>,
        received: Nanos,
        windows: &mut dyn EventWindows,
    );
    /// The window `window` is closed, or the system refused to open it: its handle is stale.
    fn closed(&mut self, window: WindowId);
    /// The end of a passage, after its events: what the line draws and asks.
    fn serve(&mut self, windows: &mut dyn EventWindows, now: Nanos);
    /// When the line wants its next passage at the latest; none, and the loop sleeps until an event
    /// or a wake. Read after the requests: a line told after its `serve` (`opened`, `closed`) that has
    /// something to draw gives a time here. A time passed makes the loop turn without rest: `serve`
    /// gives a next one, or none.
    fn due(&self) -> Option<Nanos>;
    /// Whether the line ended and is let go, after a `serve`.
    fn ended(&self) -> bool;
}

/// What makes the line, on the main thread: what it holds of the system never changes thread.
pub type EventLineMaker = Box<dyn FnOnce() -> Box<dyn EventLine> + Send>;

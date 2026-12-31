//! The buttons a system draws itself in a header of ours, where it has some: what the line of the drawn
//! buttons asks of it. Without one, the interface draws them.

use t3dd_math::Rect;
use t3dd_platform::{HeaderWindow, WindowId};

/// What the system says of the hand of the person, for every window.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct SystemHabits {
    /// The longest time between the two presses of a double click, in milliseconds.
    pub(crate) double_click_ms: u32,
    /// How far inside a window its edges resize it, in points.
    pub(crate) border_pt: f64,
}

/// The buttons of the system, over the windows of one line; all given back as it drops.
pub(crate) trait SystemCaption {
    /// The system draws its buttons in the header of `window`, `header_px` high: where they are, in
    /// pixels of the window; none when it draws none, which [`Self::leave`] then says to it.
    fn draw(&mut self, id: WindowId, window: &dyn HeaderWindow, header_px: u32) -> Option<Rect>;
    /// The interface draws the buttons of `window`: the one that maximises is at `maximize_px`, over
    /// which the system may offer the places of the screen.
    fn leave(&mut self, id: WindowId, window: &dyn HeaderWindow, maximize_px: Option<Rect>);
    /// What the system says of the hand of the person over `window`; none, and the settings say it.
    fn habits(&self, window: &dyn HeaderWindow) -> Option<SystemHabits>;
    /// The window `id` closes: what is held of it is given back.
    fn forget(&mut self, id: WindowId);
}

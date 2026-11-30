//! The frame every monitor wears, of a picture or of a sound: its surface on the ground of the
//! frame of the window, filling what is left; under it its bar of tools, in its middle; under the
//! bar, one muted line that says which monitor it is (two monitors showing the same thing is what
//! a space of two monitors cannot explain by itself). No padding of its own: two monitors are
//! parted as two panels are, by the gutter and the handle between them.

use super::{Event, Lay, Look, Rect, ToolHost, ToolIntent, ToolItem, Toolbar};
use crate::canvas::Canvas;
use crate::text::{Cut, Text};

/// Where the parts of a monitor lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MonitorParts {
    /// The surface the picture or the sound is drawn on.
    pub(crate) surface: Rect,
    /// Where its bar of tools starts, centered.
    pub(crate) bar: (i64, i64),
    /// The line that says which monitor it is.
    pub(crate) role: Rect,
}

/// The state of a monitor, kept by the caller: its bar of tools.
#[derive(Clone, Debug)]
pub(crate) struct Monitor {
    /// Its bar.
    bar: Toolbar,
}

impl Monitor {
    /// A monitor whose bar holds `tools` items. Off the images.
    pub(crate) fn new(tools: usize) -> Self {
        Self {
            bar: Toolbar::new(tools, ToolHost::Bar, Lay::Row),
        }
    }

    /// Where the parts of the monitor at `rect` with the bar of `tools` lie: the bar and the line
    /// keep their height, the surface takes the rest (none when there is no room).
    pub(crate) fn parts(
        &self,
        (text, look): (&Text, &Look),
        rect: Rect,
        tools: &[ToolItem<'_>],
    ) -> MonitorParts {
        let role = text.line_height(look.menu_style);
        let (length, bar) = self.bar.size((text, look), tools);
        let surface = (rect.h - bar - role - 2 * look.gap).max(0);
        let bar_y = rect.y + surface + look.gap;
        MonitorParts {
            surface: Rect::new(rect.x, rect.y, rect.w, surface),
            bar: (rect.x + (rect.w - length) / 2, bar_y),
            role: Rect::new(rect.x, bar_y + bar + look.gap, rect.w, role),
        }
    }

    /// Takes `event` for the monitor at `rect` with the bar of `tools`; gives the index of the tool
    /// pressed.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
        tools: &[ToolItem<'_>],
    ) -> Option<usize> {
        let parts = self.parts((text, look), rect, tools);
        match self.bar.event(event, (text, look), parts.bar, tools) {
            ToolIntent::Pressed(index) => Some(index),
            _ => None,
        }
    }

    /// Draws the frame of the monitor at `rect`: the ground of its surface, its bar of `tools`, the
    /// line `role` that says which it is; gives where the picture goes.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (tools, role): (&[ToolItem<'_>], &str),
    ) -> Rect {
        let parts = self.parts((text, look), rect, tools);
        let surface = parts.surface;
        canvas.fill(surface.x, surface.y, surface.w, surface.h, look.chassis);
        self.bar.draw(canvas, (text, look), parts.bar, tools);
        let style = look.menu_style;
        let fitted = text.fit_cut(style, role, parts.role.w, Cut::End);
        let x = parts.role.x + (parts.role.w - fitted.width()) / 2;
        text.draw_fitted(canvas, (x, parts.role.y), style, look.muted, fitted);
        surface
    }
}

//! The handle between two panels: the gutter between them, dragged to move the boundary, never
//! leaving either panel smaller than its least size (a setting of the caller); the arrows move it
//! by a step when it has the focus. Clear at rest, under the pointer and dragged; filled with the
//! accent when it has the focus from the keyboard.

use super::{Cursor, Event, Intent, Key, Look, Rect};
use crate::canvas::Canvas;
use crate::numbers::BACKWARD_F64;

/// The direction a handle moves in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SashAxis {
    /// Between two columns: it moves left and right.
    Columns,
    /// Between two rows: it moves up and down.
    Rows,
}

/// What a handle moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SashSpec {
    /// Its direction.
    pub axis: SashAxis,
    /// The start and the end of the two panels together, in pixels along its direction.
    pub span: (i64, i64),
    /// The least size of the panel before it, and of the panel after it.
    pub least: (i64, i64),
}

impl SashSpec {
    /// `boundary` within the room the least sizes leave.
    fn within(&self, boundary: f64) -> f64 {
        let low = (self.span.0 + self.least.0) as f64;
        let high = (self.span.1 - self.least.1) as f64;
        boundary.clamp(low.min(high), high.max(low))
    }
}

/// The state of a handle, kept by the caller with the boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sash {
    /// While dragged: where it was grabbed, from the boundary.
    grab: Option<f32>,
    /// Whether it has the focus from the keyboard.
    pub focused: bool,
}

impl Sash {
    /// Whether the pointer holds it: it drags it until the release.
    pub fn holds(&self) -> bool {
        self.grab.is_some()
    }

    /// What the pointer looks like over it.
    pub fn cursor(spec: &SashSpec) -> Cursor {
        match spec.axis {
            SashAxis::Columns => Cursor::ColumnResize,
            SashAxis::Rows => Cursor::RowResize,
        }
    }

    /// Takes `event` for the handle at `rect` of `spec` at `boundary`; gives
    /// [`Intent::Changed`] with the new boundary while it moves, [`Intent::Committed`] when it is
    /// let go or stepped.
    pub fn event(
        &mut self,
        event: Event<'_>,
        look: &Look,
        (rect, spec): (Rect, &SashSpec),
        boundary: f64,
    ) -> Intent {
        let along = |point: (f32, f32)| match spec.axis {
            SashAxis::Columns => point.0,
            SashAxis::Rows => point.1,
        };
        match event {
            Event::Down(point, _) if rect.contains(point) => {
                self.grab = Some(along(point) - boundary as f32);
                Intent::None
            }
            Event::Move(point, _) => match self.grab {
                Some(grab) => {
                    let moved = spec.within(f64::from(along(point) - grab));
                    if moved == boundary {
                        Intent::None
                    } else {
                        Intent::Changed(moved)
                    }
                }
                None => Intent::None,
            },
            Event::Up(..) | Event::FocusLost if self.grab.take().is_some() => {
                Intent::Committed(boundary)
            }
            Event::Key(key, mods) if self.focused => {
                let sign = match (spec.axis, key) {
                    (SashAxis::Columns, Key::Left) | (SashAxis::Rows, Key::Up) => BACKWARD_F64,
                    (SashAxis::Columns, Key::Right) | (SashAxis::Rows, Key::Down) => 1.0,
                    _ => return Intent::None,
                };
                let factor = if mods.shift { look.shift_factor } else { 1.0 };
                Intent::Committed(spec.within(boundary + sign * factor * look.sash_step as f64))
            }
            _ => Intent::None,
        }
    }

    /// Draws the handle at `rect`: filled with the accent while it has the focus from the
    /// keyboard; nothing under the pointer, pressed or dragged (the zones following say it).
    pub fn draw(&self, canvas: &mut Canvas, look: &Look, rect: Rect) {
        if self.focused {
            canvas.fill(rect.x, rect.y, rect.w, rect.h, look.accent);
        }
    }
}

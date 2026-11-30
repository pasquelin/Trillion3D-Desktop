//! A switch and a box to check: a press and a release on it turn it (Space too, when the caller
//! gives it the key). The caller keeps whether it is on; the control gives the new state.

use super::{Cursor, Event, Intent, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::icons::{self, Icon};

/// What a box to check holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tick {
    /// Clear.
    Off,
    /// Checked.
    On,
    /// Checked for some of what is chosen, clear for the rest.
    Mixed,
}

/// The press of a control that turns: down on it, and whether the pointer is over it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Press {
    /// Whether the main button went down on it and is not up yet.
    down: bool,
    /// Whether the pointer is over it.
    hover: bool,
}

impl Press {
    /// No press, the pointer away.
    const AT_REST: Self = Self {
        down: false,
        hover: false,
    };

    /// Takes `event` over `rect`: whether it turns the control.
    fn turns(&mut self, event: Event<'_>, rect: Rect) -> bool {
        match event {
            Event::Down(point, _) => {
                self.down = rect.contains(point);
                false
            }
            Event::Move(point, _) => {
                self.hover = rect.contains(point);
                false
            }
            Event::Up(point, _) => std::mem::take(&mut self.down) && rect.contains(point),
            Event::Key(Key::Space, _) => true,
            Event::FocusLost => {
                self.down = false;
                false
            }
            _ => false,
        }
    }
}

/// The state of a switch, kept by the caller with whether it is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Toggle {
    /// Its press.
    press: Press,
    /// Whether it cannot be played.
    pub(crate) disabled: bool,
}

impl Toggle {
    /// A switch that can be played, at rest.
    pub(crate) const fn new() -> Self {
        Self {
            press: Press::AT_REST,
            disabled: false,
        }
    }

    /// Takes `event` for the switch at `rect`, on if `on`; gives [`Intent::Toggled`] with its new
    /// state when it turns.
    pub(crate) fn event(&mut self, event: Event<'_>, rect: Rect, on: bool) -> Intent {
        if !self.disabled && self.press.turns(event, rect) {
            Intent::Toggled(!on)
        } else {
            Intent::None
        }
    }

    /// What the pointer looks like over it.
    pub(crate) fn cursor(&self) -> Cursor {
        if self.disabled {
            Cursor::NotAllowed
        } else {
            Cursor::Pointer
        }
    }

    /// The rectangle of a switch set at the end of `row`, centered across it.
    pub(crate) fn at_end(look: &Look, row: Rect, padding: i64) -> Rect {
        let (width, height) = look.toggle;
        Rect::new(
            row.right() - padding - width,
            row.y + (row.h - height) / 2,
            width,
            height,
        )
    }

    /// Draws the switch in `rect`, on if `on`: a rounded track with its edge, its knob at the end
    /// when on (in the color of text), at the start when off (muted).
    pub(crate) fn draw(&self, canvas: &mut Canvas, look: &Look, rect: Rect, on: bool) {
        let disabled = self.disabled;
        let ink = if on { look.text } else { look.muted };
        let ink = look.faded(ink, disabled);
        paint::rounded(
            canvas,
            rect,
            rect.h / 2,
            Some(look.faded(look.panel, disabled)),
            Some((ink, look.edge)),
        );
        let inset = 2 * look.edge;
        let radius = (rect.h - 2 * inset) as f32 / 2.0;
        let center_y = rect.y as f32 + rect.h as f32 / 2.0;
        let center_x = if on {
            rect.right() as f32 - inset as f32 - radius
        } else {
            rect.x as f32 + inset as f32 + radius
        };
        paint::disc(canvas, (center_x, center_y), radius, ink);
    }
}

/// The state of a box to check, kept by the caller with what it holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Checkbox {
    /// Its press.
    press: Press,
    /// Whether it cannot be played.
    pub(crate) disabled: bool,
}

impl Checkbox {
    /// Takes `event` for the box at `rect` holding `tick`; gives [`Intent::Toggled`] with its new
    /// state when it turns (a mixed box turns on).
    pub(crate) fn event(&mut self, event: Event<'_>, rect: Rect, tick: Tick) -> Intent {
        if !self.disabled && self.press.turns(event, rect) {
            Intent::Toggled(tick != Tick::On)
        } else {
            Intent::None
        }
    }

    /// What the pointer looks like over it.
    pub(crate) fn cursor(&self) -> Cursor {
        if self.disabled {
            Cursor::NotAllowed
        } else {
            Cursor::Pointer
        }
    }

    /// Draws the box of side `look.tick` at the top left `x`, `y`.
    pub(crate) fn draw(&self, canvas: &mut Canvas, look: &Look, (x, y): (i64, i64), tick: Tick) {
        let disabled = self.disabled;
        let rect = Rect::new(x, y, look.tick, look.tick);
        let (fill, edge) = match tick {
            Tick::Off => (look.surface, look.border),
            Tick::On | Tick::Mixed => (look.accent, look.accent),
        };
        paint::rounded(
            canvas,
            rect,
            look.radius_small,
            Some(look.faded(fill, disabled)),
            Some((look.faded(edge, disabled), look.edge)),
        );
        let mark = match tick {
            Tick::Off => return,
            Tick::On => Icon::Check,
            Tick::Mixed => Icon::Minus,
        };
        let side = look.glyph_small;
        icons::draw(
            canvas,
            mark,
            x + (look.tick - side) / 2,
            y + (look.tick - side) / 2,
            side,
            look.faded(look.accent_content, disabled),
        );
    }
}

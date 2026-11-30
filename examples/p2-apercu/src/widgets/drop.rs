//! Where a thing dragged can be dropped (a field of a file, the view, a tree): while a drag passes
//! over it, an outline inside its edge says the answer, in the accent for a place that takes it
//! and in danger for one that refuses it, nothing for a neutral one (a place that fills the middle
//! of the window, where the pointer says enough); a zone of a list draws it thicker. A release over
//! a place that takes it drops it; a folded folder rested on for a delay opens. Over a row of a
//! tree, the drop lands before it, into it (a branch) or after it, shown by a rule of insertion
//! at the level aimed at, or by the outline of the row.

use super::{Event, Look, Rect, paint};
use crate::canvas::{Canvas, Pixel};

/// The answer of a place to the thing dragged over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DropTone {
    /// It takes it.
    Takes,
    /// It refuses it.
    Refuses,
    /// It takes it without saying so (the middle of the window).
    Quiet,
}

/// What a place to drop means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DropIntent {
    /// Nothing to do.
    None,
    /// The thing dragged is dropped here.
    Dropped,
    /// It rested here the delay: a folded folder opens.
    Open,
}

/// Where a drop over a row lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Landing {
    /// Before the row, at its level.
    Before,
    /// Into the row (a branch).
    Into,
    /// After the row, at its level.
    After,
}

/// The state of a place to drop, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DropZone {
    /// Whether a drag is over it.
    over: bool,
    /// Since when the drag rests over it, in milliseconds of the caller.
    since: Option<u64>,
    /// Whether the rest already opened it.
    opened: bool,
}

impl DropZone {
    /// Whether a drag is over it.
    pub(crate) fn is_over(&self) -> bool {
        self.over
    }

    /// Takes `event` for the place at `rect` while a drag is held whose answer here is `tone`
    /// (none: no drag); gives [`DropIntent::Dropped`] on a release over it if it takes, and
    /// [`DropIntent::Open`] once when the drag rested on it the delay of the look.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rect: Rect,
        tone: Option<DropTone>,
    ) -> DropIntent {
        let takes = matches!(tone, Some(DropTone::Takes | DropTone::Quiet));
        match event {
            Event::Move(point, _) => {
                let over = tone.is_some() && rect.contains(point);
                if !over {
                    *self = Self::default();
                }
                self.over = over;
                DropIntent::None
            }
            Event::Tick(now) if self.over && takes && !self.opened => {
                let since = *self.since.get_or_insert(now);
                if now.saturating_sub(since) >= look.drop_open_delay {
                    self.opened = true;
                    DropIntent::Open
                } else {
                    DropIntent::None
                }
            }
            Event::Up(point, _) => {
                let dropped = self.over && takes && rect.contains(point);
                *self = Self::default();
                if dropped {
                    DropIntent::Dropped
                } else {
                    DropIntent::None
                }
            }
            Event::FocusLost => {
                *self = Self::default();
                DropIntent::None
            }
            _ => DropIntent::None,
        }
    }

    /// The color of the outline for `tone`, none for a neutral place.
    fn ink(look: &Look, tone: Option<DropTone>) -> Option<Pixel> {
        match tone {
            Some(DropTone::Takes) => Some(look.accent),
            Some(DropTone::Refuses) => Some(look.danger),
            Some(DropTone::Quiet) | None => None,
        }
    }

    /// Draws the outline of the place at `rect` while a drag whose answer is `tone` is over it,
    /// thicker for a zone of a list.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        look: &Look,
        rect: Rect,
        (tone, list): (Option<DropTone>, bool),
    ) {
        if !self.over {
            return;
        }
        if let Some(ink) = Self::ink(look, tone) {
            let edge = if list {
                look.drop_edge.1
            } else {
                look.drop_edge.0
            };
            paint::rounded(canvas, rect, look.radius_small, None, Some((ink, edge)));
        }
    }

    /// Where a drop at `point` over the row at `row` lands: into it on its middle half if it is a
    /// `branch`, else before it on its upper half and after it on its lower.
    pub(crate) fn landing(row: Rect, point: (f32, f32), branch: bool) -> Landing {
        let down = f64::from(point.1) - row.y as f64;
        let share = if row.h > 0 { down / row.h as f64 } else { 0.0 };
        match (branch, share) {
            (true, share) if (0.25..0.75).contains(&share) => Landing::Into,
            (_, share) if share < 0.5 => Landing::Before,
            _ => Landing::After,
        }
    }

    /// Draws where a drop lands over the row at `row` whose level starts at `indent`: the outline
    /// of the row for into, else a rule of insertion at its top or its bottom from the level on.
    pub(crate) fn draw_landing(
        canvas: &mut Canvas,
        look: &Look,
        (row, indent): (Rect, i64),
        landing: Landing,
    ) {
        let rule = look.drop_edge.1;
        let start = indent.min(row.right()).max(row.x);
        let y = match landing {
            Landing::Into => {
                paint::rounded(
                    canvas,
                    row,
                    look.radius_small,
                    None,
                    Some((look.accent, look.drop_edge.0)),
                );
                return;
            }
            Landing::Before => row.y,
            Landing::After => row.bottom() - rule,
        };
        canvas.fill(start, y, row.right() - start, rule, look.accent);
    }
}

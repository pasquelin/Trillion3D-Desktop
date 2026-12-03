//! The flyout a face of the status bar opens (the generations under way, the activity): its lines
//! over the bar, in a surface of its own as wide as the look says and at most as tall as a list
//! that floats, scrolling beyond; a line of a task shows its bar and its share, a line of activity
//! its words. A press on its face opens it, a press on its face again closes it; Escape, a press
//! away or the focus lost close it; a press on a line gives it.

use super::progress::draw_flyout_task;
use super::scroll::{Rows, Scroller};
use super::surface::{Closes, Side, Surface};
use super::{Event, Intent, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::text::{Cut, Style, Text};

/// A line of a flyout of the status bar: its words, and the share done of a task (none for a line
/// of activity).
pub(crate) type StatusLine<'a> = (&'a str, Option<f32>);

/// The state of a flyout of the status bar, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct StatusFlyout {
    /// The face it hangs from, while it is open, in the pixels of the window.
    anchor: Option<Rect>,
    /// Its lines scrolled.
    scroller: Scroller,
    /// The line under the pointer.
    over: Option<usize>,
}

impl StatusFlyout {
    /// What the pointer looks like over a face of the status bar (the drawers at its start, the
    /// flyouts at its end): the arrow, as over the status bar of a native window, though a click
    /// opens it.
    pub(crate) fn cursor() -> super::Cursor {
        super::Cursor::Default
    }

    /// Whether it is open.
    pub(crate) fn is_open(&self) -> bool {
        self.anchor.is_some()
    }

    /// Whether the bar of its lines still shows a moment after a scroll: the host then gives it
    /// the clock when the bars hide.
    pub(crate) fn lingers(&self) -> bool {
        self.scroller.lingers()
    }

    /// Takes `event` of the window for the face at `face`: a press on it opens the flyout, or
    /// closes it when it is open from there. Gives [`Intent::Opened`] or [`Intent::Closed`].
    pub(crate) fn event_face(&mut self, event: Event<'_>, face: Rect) -> Intent {
        let Event::Down(point, _) = event else {
            return Intent::None;
        };
        if !face.contains(point) {
            return Intent::None;
        }
        if self.anchor == Some(face) {
            return self.close();
        }
        *self = Self {
            anchor: Some(face),
            ..Self::default()
        };
        Intent::Opened
    }

    /// Closes it: [`Intent::Closed`] when it was open.
    pub(crate) fn close(&mut self) -> Intent {
        if self.anchor.take().is_some() {
            Intent::Closed
        } else {
            Intent::None
        }
    }

    /// The lines of `count` in a surface `size` large.
    fn rows(&self, look: &Look, size: (i64, i64), count: usize) -> Rows {
        let pad = look.menu_padding;
        Rows {
            view: Rect::new(pad, pad, size.0 - 2 * pad, size.1 - 2 * pad),
            pitch: look.control + look.menu_gap,
            count,
            offset: self.scroller.offset,
        }
    }

    /// What it opens over the content, over its face, when it is open, holding `count` lines.
    pub(crate) fn surface(&self, look: &Look, count: usize) -> Option<Surface> {
        let anchor = self.anchor?;
        let pad = look.menu_padding;
        let one = look.control + 2 * pad;
        let whole = self.rows(look, (0, 0), count).content() + 2 * pad;
        let width = look.flyout_width;
        Some(Surface {
            anchor,
            side: Side::Above,
            align: super::empty::Align::Start,
            gap: look.menu_gap,
            size: (width, whole.min(look.flyout_height).max(one)),
            least: (width, one),
            pointer_through: false,
            closes: Closes::ALL,
        })
    }

    /// Takes `event`, in the pixels of its surface (`size` large), holding `count` lines: the
    /// wheel and its bar scroll, the pointer lights a line, a press on a line gives
    /// [`Intent::Chosen`]; Escape or the focus lost close it.
    pub(crate) fn event_surface(
        &mut self,
        event: Event<'_>,
        look: &Look,
        count: usize,
        size: (i64, i64),
    ) -> Intent {
        if !self.is_open() {
            return Intent::None;
        }
        let rows = self.rows(look, size, count);
        if self.scroller.event(event, look, rows.view, rows.content()) {
            return Intent::None;
        }
        match event {
            Event::Key(Key::Escape, _) | Event::FocusLost => self.close(),
            Event::Move(point, _) => {
                self.over = rows.at(point);
                Intent::None
            }
            Event::Down(point, _) => rows.at(point).map_or(Intent::None, Intent::Chosen),
            _ => Intent::None,
        }
    }

    /// Draws its `count` lines, read in their order from `lines`, at (0, 0) of the canvas of its
    /// surface, `size` large: only those in view are read past the first.
    pub(crate) fn draw_surface<'a>(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (lines, count): (impl Iterator<Item = StatusLine<'a>>, usize),
        size: (i64, i64),
    ) {
        if !self.is_open() {
            return;
        }
        paint::surface_frame(canvas, look, Rect::new(0, 0, size.0, size.1));
        let rows = self.rows(look, size, count);
        let before = paint::clip(canvas, rows.view);
        let seen = rows.seen();
        for (index, line) in seen.clone().zip(lines.skip(seen.start)) {
            let place = rows.place(index);
            let row = Rect::new(place.x, place.y, place.w, look.control);
            if self.over == Some(index) {
                paint::rounded(canvas, row, look.radius_middle, Some(look.elevated), None);
            }
            let inner = Rect::new(
                row.x + look.button_padding,
                row.y,
                (row.w - 2 * look.button_padding).max(0),
                row.h,
            );
            match line {
                (words, Some(done)) => {
                    draw_flyout_task(canvas, (text, look), inner, (words, done));
                }
                (words, None) => {
                    let top = text.centred(Style::Row, inner.y, inner.h);
                    text.draw_within(
                        canvas,
                        (inner.x, top),
                        Style::Row,
                        look.text,
                        words,
                        inner.w,
                        Cut::End,
                    );
                }
            }
        }
        canvas.restore(before);
        self.scroller.draw(canvas, look, rows.view, rows.content());
    }
}

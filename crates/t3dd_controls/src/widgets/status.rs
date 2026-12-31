//! The flyout a face of the status bar opens (the generations under way, the activity): its lines
//! over the bar, in a surface of its own as wide as the look says and at most as tall as a list
//! that floats, scrolling beyond; a line of a task shows its bar and its share, a line of activity
//! its words. A press on its face opens it, a press on its face again closes it; Escape, a press
//! away or the focus lost close it; a press on a line gives it. And an item of that bar, its glyph
//! and its words ([`StatusItem`]).

use super::progress::draw_flyout_task;
use super::scroll::{Rows, Scroller};
use super::surface::{Closes, Side, Surface};
use super::{Event, Glyph, Intent, Key, Look, Rect, Tagged, paint};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::numbers::TWICE;
use crate::text::{Cut, Style, Text};

/// A line of a flyout of the status bar: its words, and the share done of a task (none for a line
/// of activity).
pub type StatusLine<'a> = (&'a str, Option<f32>);

/// An item of the status bar: its glyph, and its words in the small text of the bar, both in one
/// ink. Its button is a control high, centred on the line of the bar, over the gutters above and
/// under it, so that the bar does not grow for it.
#[derive(Clone, Copy, Debug)]
pub struct StatusItem<'a> {
    /// Its glyph.
    pub icon: Icon,
    /// Its words; none, the glyph alone in the middle of a button a control wide.
    pub words: Option<&'a str>,
    /// The ink of both.
    pub ink: Pixel,
    /// The side of the glyph and the space between it and the words, in pixels.
    pub sizes: (i64, i64),
}

impl StatusItem<'_> {
    /// The button of what lies on `line` from `x`, `width` wide.
    pub fn button(look: &Look, line: Rect, (x, width): (i64, i64)) -> Rect {
        Rect {
            x,
            ..line.centred(width, look.control)
        }
    }

    /// Its width.
    fn width(&self, text: &Text, look: &Look) -> i64 {
        let (side, gap) = self.sizes;
        self.words.map_or(look.control, |words| {
            side + gap + text.width(Style::Label, words)
        })
    }

    /// Draws it from `x` on `line`; its button.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        line: Rect,
        x: i64,
    ) -> Rect {
        let width = self.width(text, look);
        let button = Self::button(look, line, (x, width));
        if let Some(words) = self.words {
            let tagged = Tagged {
                glyph: (self.icon, self.ink),
                words: (words, Style::Label, self.ink),
                sizes: self.sizes,
            };
            tagged.write(canvas, text, (x, line.y, line.h), width);
        } else {
            let (side, _) = self.sizes;
            let at = (button.centred_x(side), line.centred_y(side));
            Glyph::put(canvas, text, self.icon, (at, side), self.ink);
        }
        button
    }

    /// Draws it ending at `right` on `line`; its button.
    pub fn draw_ending(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        line: Rect,
        right: i64,
    ) -> Rect {
        let x = right - self.width(text, look);
        self.draw(canvas, (text, look), line, x)
    }
}

/// The state of a flyout of the status bar, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StatusFlyout {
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
    pub fn cursor() -> super::Cursor {
        super::Cursor::Default
    }

    /// Whether it is open.
    pub fn is_open(&self) -> bool {
        self.anchor.is_some()
    }

    /// Whether the bar of its lines still shows a moment after a scroll: the host then gives it
    /// the clock when the bars hide.
    pub fn lingers(&self) -> bool {
        self.scroller.lingers()
    }

    /// Takes `event` of the window for the face at `face`: a press on it opens the flyout, or
    /// closes it when it is open from there. Gives [`Intent::Opened`] or [`Intent::Closed`].
    pub fn event_face(&mut self, event: Event<'_>, face: Rect) -> Intent {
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
    pub fn close(&mut self) -> Intent {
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
            view: Rect::new(0, 0, size.0, size.1).inset(pad),
            pitch: look.control + look.menu_gap,
            count,
            offset: self.scroller.offset,
        }
    }

    /// What it opens over the content, over its face, when it is open, holding `count` lines.
    pub fn surface(&self, look: &Look, count: usize) -> Option<Surface> {
        let anchor = self.anchor?;
        let pad = look.menu_padding;
        let one = look.control + TWICE * pad;
        let whole = self.rows(look, (0, 0), count).content() + TWICE * pad;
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
    pub fn event_surface(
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
    pub fn draw_surface<'a>(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (lines, count): (&mut dyn Iterator<Item = StatusLine<'a>>, usize),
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
            let (row, _) = place.split_top(look.control);
            if self.over == Some(index) {
                paint::rounded(canvas, row, look.radius_middle, Some(look.elevated), None);
            }
            let inner = row.inset_x(look.button_padding);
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

//! A window that floats over the editor (settings, modules, shortcuts, a dialog): the ground of
//! the frame, an edge, large corners, a wide shadow; a bar of title 40 points high with its title
//! and the button that closes it; it moves by its bar and is resized by its lower corner, never
//! smaller than its least size nor out of the editor. Escape closes it. Its place and size live in
//! it; [`FloatingWindow::content`] gives the room of what it holds.

use super::pointer::Pointer;
use super::{ButtonState, Cursor, Event, Intent, Key, Look, Rect, ToolButton, ToolHost, paint};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::text::{Cut, Style, Text};

/// What a floating window means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WindowIntent {
    /// Nothing to do.
    None,
    /// It is to be closed.
    Close,
    /// It moved or changed its size (read [`FloatingWindow::rect`]).
    Moved,
}

/// What is dragged of a window.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    /// Its bar: the point grabbed, from its corner.
    Bar(f32, f32),
    /// Its lower corner: the point grabbed, from that corner.
    Corner(f32, f32),
}

/// The state of a floating window, kept by the caller: its place and size live in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FloatingWindow {
    /// Its place and size.
    rect: Rect,
    /// What is dragged.
    drag: Option<Drag>,
    /// The button that closes it.
    close: ButtonState,
    /// The pointer over its corner.
    corner: Pointer,
    /// The width its bar keeps, before the button that closes it, for the controls of the caller
    /// (a choice of scope); none by default.
    pub(crate) tools: i64,
}

impl FloatingWindow {
    /// A window at `rect`.
    pub(crate) fn new(rect: Rect) -> Self {
        Self {
            rect,
            drag: None,
            close: ButtonState::default(),
            corner: Pointer::AT_REST,
            tools: 0,
        }
    }

    /// Its place and size.
    pub(crate) fn rect(&self) -> Rect {
        self.rect
    }

    /// The room of what it holds: under its bar, inside its edge.
    pub(crate) fn content(&self, look: &Look) -> Rect {
        Rect::new(
            self.rect.x + look.edge,
            self.rect.y + look.title_bar,
            self.rect.w - 2 * look.edge,
            self.rect.h - look.title_bar - look.edge,
        )
    }

    /// Its bar of title.
    fn bar(&self, look: &Look) -> Rect {
        Rect::new(self.rect.x, self.rect.y, self.rect.w, look.title_bar)
    }

    /// The button that closes it.
    fn close_rect(&self, look: &Look) -> Rect {
        let (side, _) = ToolButton::sizes(look, ToolHost::Header);
        ToolButton::rect(
            look,
            ToolHost::Header,
            (
                self.rect.right() - look.gap / 2 - side,
                self.rect.y + (look.title_bar - side) / 2,
            ),
        )
    }

    /// Where the controls of the caller go in its bar: the width it keeps, before the button that
    /// closes it, the height of a control; the title gives way to them, a press on them does not
    /// move the window.
    pub(crate) fn tools_rect(&self, look: &Look) -> Rect {
        let close = self.close_rect(look);
        let width = self
            .tools
            .clamp(0, (close.x - look.gap - self.rect.x).max(0));
        Rect::new(close.x - look.gap / 2 - width, close.y, width, close.h)
    }

    /// The corner that resizes it.
    fn corner_rect(&self, look: &Look) -> Rect {
        let side = look.gap * 2;
        Rect::new(
            self.rect.right() - side,
            self.rect.bottom() - side,
            side,
            side,
        )
    }

    /// What the pointer looks like over it.
    pub(crate) fn cursor(&self) -> Cursor {
        if self.corner.hover() {
            Cursor::ResizeHorizontal
        } else {
            Cursor::Default
        }
    }

    /// Takes `event` for the window within `bounds` (the editor).
    pub(crate) fn event(&mut self, event: Event<'_>, look: &Look, bounds: Rect) -> WindowIntent {
        let close = self.close_rect(look);
        if event.is_pointer() && self.close.event(event, close) == Intent::Pressed {
            return WindowIntent::Close;
        }
        let corner = self.corner_rect(look);
        self.corner.click(event, corner);
        match event {
            Event::Down(point, _) if corner.contains(point) => {
                self.drag = Some(Drag::Corner(
                    self.rect.right() as f32 - point.0,
                    self.rect.bottom() as f32 - point.1,
                ));
                WindowIntent::None
            }
            Event::Down(point, _)
                if self.bar(look).contains(point)
                    && !close.contains(point)
                    && !self.tools_rect(look).contains(point) =>
            {
                self.drag = Some(Drag::Bar(
                    point.0 - self.rect.x as f32,
                    point.1 - self.rect.y as f32,
                ));
                WindowIntent::None
            }
            Event::Move(point, _) => match self.drag {
                Some(Drag::Bar(dx, dy)) => {
                    let x = (point.0 - dx).round() as i64;
                    let y = (point.1 - dy).round() as i64;
                    self.rect.x = x.clamp(bounds.x, (bounds.right() - self.rect.w).max(bounds.x));
                    self.rect.y = y.clamp(bounds.y, (bounds.bottom() - self.rect.h).max(bounds.y));
                    WindowIntent::Moved
                }
                Some(Drag::Corner(dx, dy)) => {
                    let right = ((point.0 + dx).round() as i64).min(bounds.right());
                    let bottom = ((point.1 + dy).round() as i64).min(bounds.bottom());
                    self.rect.w = (right - self.rect.x).max(look.window_min.0);
                    self.rect.h = (bottom - self.rect.y).max(look.window_min.1);
                    WindowIntent::Moved
                }
                None => WindowIntent::None,
            },
            Event::Up(..) | Event::FocusLost => {
                self.drag = None;
                WindowIntent::None
            }
            Event::Key(Key::Escape, _) => WindowIntent::Close,
            _ => WindowIntent::None,
        }
    }

    /// Draws the window and its bar with `title`; what it holds is drawn after, in
    /// [`Self::content`].
    pub(crate) fn draw(&self, canvas: &mut Canvas, text: &Text, look: &Look, title: &str) {
        let (shadow, blur, drop) = look.window_shadow;
        paint::shadow(canvas, self.rect, look.radius_large, blur, drop, shadow);
        paint::rounded(
            canvas,
            self.rect,
            look.radius_large,
            Some(look.chassis),
            Some((look.elevated, look.edge)),
        );
        let bar = self.bar(look);
        let end = self.tools_rect(look);
        let close = self.close_rect(look);
        let left = bar.x + look.field_padding * 2;
        let top = text.centred(Style::Title, bar.y, bar.h);
        text.draw_within(
            canvas,
            (left, top),
            Style::Title,
            look.text,
            title,
            (end.x - look.gap - left).max(0),
            Cut::End,
        );
        ToolButton::draw(
            canvas,
            look,
            (ToolHost::Header, Icon::Close),
            (close.x, close.y),
            &self.close,
            (false, false, None),
        );
    }
}

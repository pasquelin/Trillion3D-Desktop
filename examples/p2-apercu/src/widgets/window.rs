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
        ToolButton::draw_kept(
            canvas,
            (text, look),
            (ToolHost::Header, Icon::Close),
            (close.x, close.y),
            &self.close,
            (false, false, None),
        );
    }
}

/// Whether the system puts the buttons of a window in its head (macOS: at its start, the window
/// made with its bar of title hidden and its content under it); elsewhere the head draws its own,
/// at its end.
pub(crate) const SYSTEM_BUTTONS: bool = cfg!(target_os = "macos");

/// A button of a window that the head draws where the system draws none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WindowButton {
    /// Closes it.
    Close,
    /// Puts it away in the dock or the bar of tasks.
    Minimize,
    /// Makes it as large as the screen allows, or back.
    Zoom,
}

/// The order of the buttons from the end of the head.
const BUTTONS: [(WindowButton, Icon); 3] = [
    (WindowButton::Close, Icon::Close),
    (WindowButton::Zoom, Icon::Square),
    (WindowButton::Minimize, Icon::Minus),
];

/// An edge or a corner of a window, which resizes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Grip {
    /// Its top edge.
    North,
    /// Its bottom edge.
    South,
    /// Its right edge.
    East,
    /// Its left edge.
    West,
    /// Its top right corner.
    NorthEast,
    /// Its top left corner.
    NorthWest,
    /// Its bottom right corner.
    SouthEast,
    /// Its bottom left corner.
    SouthWest,
}

/// What lies under a point of a window of the editor: the host gives it to the system, which
/// moves and resizes the window itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WindowPart {
    /// What the window holds, and the commands of the caller in its head.
    Content,
    /// The head away from its buttons and commands: pulling it moves the window.
    Drag,
    /// A button of the window the head draws.
    Button(WindowButton),
    /// An edge or a corner that resizes it, where the system draws no frame.
    Edge(Grip),
}

/// The head of a window of the editor, the same for the main window and every other: a window of
/// the system whose bar of title the system does not draw, its content the whole window. On the
/// ground of the chassis, its title in its style after the room of the system's buttons (or an
/// inset where the system puts none), the commands of the caller at its end, and the buttons of the
/// window there where the system draws none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WindowHead {
    /// The width it keeps at its end for the commands of the caller (a choice of scope); none by
    /// default.
    pub(crate) tools: i64,
    /// How many of the buttons of [`BUTTONS`] it draws, from the end.
    count: usize,
    /// The buttons of the window it draws, in the order of [`BUTTONS`].
    buttons: [ButtonState; 3],
}

impl WindowHead {
    /// The head of a window: it closes, is put away, is zoomed.
    pub(crate) const WINDOW: Self = Self {
        tools: 0,
        count: BUTTONS.len(),
        buttons: [ButtonState::AT_REST; 3],
    };

    /// The head of a dialog: it only closes.
    pub(crate) const DIALOG: Self = Self {
        count: 1,
        ..Self::WINDOW
    };

    /// Its height.
    pub(crate) fn height(look: &Look) -> i64 {
        look.title_bar
    }

    /// The button `index` of [`BUTTONS`] of a head `width` wide, where the system draws none.
    fn button_rect(&self, look: &Look, width: i64, index: usize) -> Option<Rect> {
        if SYSTEM_BUTTONS || index >= self.count {
            return None;
        }
        let (side, _) = ToolButton::sizes(look, ToolHost::Header);
        let index = i64::try_from(index).ok()?;
        let x = width - look.gap / 2 - (index + 1) * side;
        Some(ToolButton::rect(
            look,
            ToolHost::Header,
            (x, (look.title_bar - side) / 2),
        ))
    }

    /// Where its title starts.
    fn title_start(look: &Look) -> i64 {
        if SYSTEM_BUTTONS {
            look.window_start.0
        } else {
            look.window_start.1
        }
    }

    /// Where the commands of the caller go in a head `width` wide: the width it keeps, at its end
    /// before the buttons it draws, the height of a control; the title gives way to them.
    pub(crate) fn tools_rect(&self, look: &Look, width: i64) -> Rect {
        let (side, _) = ToolButton::sizes(look, ToolHost::Header);
        let end = (self.count.checked_sub(1))
            .and_then(|last| self.button_rect(look, width, last))
            .map_or(width - look.gap / 2, |first| first.x - look.gap / 2);
        let room = self.tools.clamp(0, (end - Self::title_start(look)).max(0));
        Rect::new(end - room, (look.title_bar - side) / 2, room, side)
    }

    /// What lies under `point` of a window `size` large, resizable or not.
    pub(crate) fn part_at(
        &self,
        look: &Look,
        (size, resizable): ((i64, i64), bool),
        point: (f32, f32),
    ) -> WindowPart {
        let (x, y) = (point.0 as i64, point.1 as i64);
        if resizable && !SYSTEM_BUTTONS {
            let grab = look.gap;
            let (west, east) = (x < grab, x >= size.0 - grab);
            let (north, south) = (y < grab, y >= size.1 - grab);
            let grip = match (north, south, west, east) {
                (true, _, true, _) => Some(Grip::NorthWest),
                (true, _, _, true) => Some(Grip::NorthEast),
                (_, true, true, _) => Some(Grip::SouthWest),
                (_, true, _, true) => Some(Grip::SouthEast),
                (true, ..) => Some(Grip::North),
                (_, true, ..) => Some(Grip::South),
                (.., true, _) => Some(Grip::West),
                (.., true) => Some(Grip::East),
                _ => None,
            };
            if let Some(grip) = grip {
                return WindowPart::Edge(grip);
            }
        }
        if y >= look.title_bar {
            return WindowPart::Content;
        }
        let button = (0..BUTTONS.len()).find(|index| {
            self.button_rect(look, size.0, *index)
                .is_some_and(|rect| rect.contains(point))
        });
        if let Some(index) = button {
            return WindowPart::Button(BUTTONS[index].0);
        }
        if self.tools_rect(look, size.0).contains(point) {
            return WindowPart::Content;
        }
        WindowPart::Drag
    }

    /// Takes `event` for a head `width` wide: the button of the window it draws that is pressed.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        look: &Look,
        width: i64,
    ) -> Option<WindowButton> {
        if !event.is_pointer() {
            return None;
        }
        let mut pressed = None;
        for index in 0..BUTTONS.len() {
            if let Some(rect) = self.button_rect(look, width, index)
                && self.buttons[index].event(event, rect) == Intent::Pressed
            {
                pressed = Some(BUTTONS[index].0);
            }
        }
        pressed
    }

    /// Draws the head of a window `width` wide with `title` from the top of `canvas`: its ground,
    /// its title, the buttons it draws; gives where its title ends.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        width: i64,
        title: &str,
    ) -> i64 {
        canvas.fill(0, 0, width, look.title_bar, look.chassis);
        let start = Self::title_start(look);
        let end = self.tools_rect(look, width).x - look.gap;
        let top = text.centred(Style::Title, 0, look.title_bar);
        let title_end = text.draw_within(
            canvas,
            (start, top),
            Style::Title,
            look.text,
            title,
            (end - start).max(0),
            Cut::End,
        );
        for (index, (state, (_, icon))) in self.buttons.iter().zip(BUTTONS).enumerate() {
            if let Some(rect) = self.button_rect(look, width, index) {
                let host = (ToolHost::Header, icon);
                ToolButton::draw_kept(
                    canvas,
                    (text, look),
                    host,
                    (rect.x, rect.y),
                    state,
                    (false, false, None),
                );
            }
        }
        title_end
    }
}

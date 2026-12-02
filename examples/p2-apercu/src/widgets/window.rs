//! The head of every window of the editor, each a window of the system. The main window's bar of
//! title is not drawn by the system: its head is the editor's, the buttons of the system moved onto
//! its line. Any other window is headed by the system's own bar of title, its buttons where the
//! system puts them and its title centred by it, over the ground the head lays under that bar;
//! where the system draws no buttons, the head draws them and the title. Its parts say what lies
//! under a point (what the window holds, the head that moves it, a button, an edge that resizes
//! it), which the host gives to the system. Nothing here moves or resizes a window by hand: the
//! system does.

use super::{ButtonState, Event, Intent, Look, Rect, ToolButton, ToolHost};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::text::{Cut, Style, Text};

/// Whether the system puts the buttons of a window in its head (macOS: at its start, with its own
/// bar of title over every window but the main one); elsewhere the head draws its own, at its end.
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
    /// What the window holds.
    Content,
    /// The head away from its buttons: pulling it moves the window.
    Drag,
    /// A button of the window the head draws.
    Button(WindowButton),
    /// An edge or a corner that resizes it, where the system draws no frame.
    Edge(Grip),
}

/// The head of a window of the editor, one writing for the main window and every other: the
/// ground of its band, and where the system draws no bar of title, the title and the buttons of
/// the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WindowHead {
    /// Whether it heads the main window: its band is the editor's, the system's bar hidden.
    main: bool,
    /// How many of the buttons of [`BUTTONS`] it draws, from the end.
    count: usize,
    /// The buttons of the window it draws, in the order of [`BUTTONS`].
    buttons: [ButtonState; 3],
}

impl WindowHead {
    /// The head of a window other than the main one: it closes, is put away, is zoomed.
    pub(crate) const WINDOW: Self = Self {
        main: false,
        count: BUTTONS.len(),
        buttons: [ButtonState::AT_REST; 3],
    };

    /// The head of a dialog: it only closes.
    pub(crate) const DIALOG: Self = Self {
        count: 1,
        ..Self::WINDOW
    };

    /// The head of the main window: the editor's band, the system's buttons moved onto its line.
    pub(crate) const MAIN: Self = Self {
        main: true,
        ..Self::WINDOW
    };

    /// Whether it draws the title and the buttons of the window: where the system draws no bar of
    /// title over it.
    const fn draws_title(&self) -> bool {
        !SYSTEM_BUTTONS
    }

    /// Its height: the editor's band over the main window, and over any other the bar of title of
    /// the system where it draws one (read from the system), the editor's band elsewhere.
    pub(crate) fn height(&self, look: &Look) -> i64 {
        if self.main || self.draws_title() {
            look.title_bar
        } else {
            look.window_bar
        }
    }

    /// The button `index` of [`BUTTONS`] of a head `width` wide, where the system draws none.
    fn button_rect(&self, look: &Look, width: i64, index: usize) -> Option<Rect> {
        if !self.draws_title() || index >= self.count {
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

    /// What lies under `point` of a window `size` large, resizable or not.
    pub(crate) fn part_at(
        &self,
        look: &Look,
        (size, resizable): ((i64, i64), bool),
        point: (f32, f32),
    ) -> WindowPart {
        let (x, y) = (point.0 as i64, point.1 as i64);
        if resizable && self.draws_title() {
            let grab = look.window_grip;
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
        if y >= self.height(look) {
            return WindowPart::Content;
        }
        let button = (0..BUTTONS.len()).find(|index| {
            self.button_rect(look, size.0, *index)
                .is_some_and(|rect| rect.contains(point))
        });
        match button {
            Some(index) => WindowPart::Button(BUTTONS[index].0),
            None => WindowPart::Drag,
        }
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

    /// Draws the head of a window `width` wide from the top of `canvas`: its ground and, where the
    /// system draws no bar of title, `title` and the buttons of the window.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        width: i64,
        title: &str,
    ) {
        let height = self.height(look);
        canvas.fill(0, 0, width, height, look.chassis);
        if !self.draws_title() {
            return;
        }
        let start = look.window_start;
        let end = (0..self.count)
            .filter_map(|index| self.button_rect(look, width, index))
            .map(|rect| rect.x)
            .min()
            .unwrap_or(width)
            - look.gap;
        let top = text.centred(Style::Title, 0, height);
        text.draw_within(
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
    }
}

//! The head of every window of the editor, each a window of the system. The main window's bar of
//! title is not drawn by the system: its head is the editor's, the buttons of the system moved onto
//! its line. Any other window is headed by the system's own bar of title, its buttons where the
//! system puts them, over the ground the head lays under that bar: the head draws its title,
//! centred on the width and on the line of the buttons, and a fine rule under the bar, one writing
//! for every such window; where the system draws no buttons, the head draws them too. Its parts say what lies
//! under a point (what the window holds, the head that moves it, a button, an edge that resizes
//! it), which the host gives to the system. Nothing here moves or resizes a window by hand: the
//! system does.

use super::{ButtonState, Event, Intent, Look, Rect, ToolButton, ToolHost};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::numbers::{HALVES, TWICE};
use crate::text::{Cut, Style, Text};

/// A button of a window that the head draws where the system draws none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowButton {
    /// Closes it.
    Close,
    /// Puts it away in the dock or the bar of tasks.
    Minimize,
    /// Makes it as large as the screen allows, or back.
    Zoom,
}

/// Fixed (structure): the buttons of a window other than the main one: close, zoom, put away.
const WINDOW_BUTTONS: usize = 3;

/// Fixed (format): the order of the buttons from the end of the head.
const BUTTONS: [WindowButton; WINDOW_BUTTONS] = [
    WindowButton::Close,
    WindowButton::Zoom,
    WindowButton::Minimize,
];

/// How a button of a window is drawn: what the pointer, the focus and the window say of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct WindowButtonLook {
    /// The pointer is over it.
    pub hovered: bool,
    /// It is held down, the pointer over it.
    pub pressed: bool,
    /// The window has not the focus: faded, until the pointer comes over it.
    pub unfocused: bool,
    /// The one that zooms gives the window back instead.
    pub restores: bool,
}

impl WindowButton {
    /// The glyph of the button.
    const fn icon(self, restores: bool) -> Icon {
        match self {
            Self::Close => Icon::Close,
            Self::Minimize => Icon::Minus,
            Self::Zoom if restores => Icon::Copy,
            Self::Zoom => Icon::Square,
        }
    }

    /// The one drawing of a button of a window, its corner at `at`: light or dark by `look`.
    fn draw_at(
        self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        at: (i64, i64),
        state: &ButtonState,
        (pressed, restores): (bool, bool),
    ) {
        ToolButton::draw_kept(
            canvas,
            (text, look),
            (ToolHost::Header, self.icon(restores)),
            at,
            state,
            (false, pressed, None),
        );
    }

    /// Draws the button centred in `within`, where the host placed it.
    pub fn draw(
        self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        within: Rect,
        how: WindowButtonLook,
    ) {
        let (side, _) = ToolButton::sizes(look, ToolHost::Header);
        let state = if how.unfocused && !how.hovered {
            ButtonState::GREYED
        } else {
            ButtonState::hovering(how.hovered)
        };
        self.draw_at(
            canvas,
            (text, look),
            (within.centred_x(side), within.centred_y(side)),
            &state,
            (how.pressed && how.hovered, how.restores),
        );
    }
}

/// An edge or a corner of a window, which resizes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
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
pub enum WindowPart {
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
pub struct WindowHead {
    /// Whether it heads the main window: its band is the editor's, the system's bar hidden.
    main: bool,
    /// How many of the buttons of [`BUTTONS`] it draws, from the end.
    count: usize,
    /// The buttons of the window it draws, in the order of [`BUTTONS`].
    buttons: [ButtonState; WINDOW_BUTTONS],
}

impl WindowHead {
    /// The head of a window other than the main one: it closes, is put away, is zoomed.
    pub const WINDOW: Self = Self {
        main: false,
        count: BUTTONS.len(),
        buttons: [ButtonState::AT_REST; WINDOW_BUTTONS],
    };

    /// The head of a dialog: it only closes.
    pub const DIALOG: Self = Self {
        count: 1,
        ..Self::WINDOW
    };

    /// The head of the main window: the editor's band, the system's buttons moved onto its line.
    pub const MAIN: Self = Self {
        main: true,
        ..Self::WINDOW
    };

    /// Whether it draws the buttons of the window: where the system draws no bar of title over it
    /// ([`Look::system_buttons`]).
    const fn draws_buttons(&self, look: &Look) -> bool {
        !look.system_buttons
    }

    /// Its height: the editor's band over the main window, and over any other the bar of title of
    /// the system where it draws one (read from the system), the editor's band elsewhere.
    pub fn height(&self, look: &Look) -> i64 {
        if self.main || self.draws_buttons(look) {
            look.title_bar
        } else {
            look.window_bar
        }
    }

    /// The button `index` of [`BUTTONS`] of a head `width` wide, where the system draws none.
    fn button_rect(&self, look: &Look, width: i64, index: usize) -> Option<Rect> {
        if !self.draws_buttons(look) || index >= self.count {
            return None;
        }
        let (side, _) = ToolButton::sizes(look, ToolHost::Header);
        let index = i64::try_from(index).ok()?;
        let x = width - look.gap / HALVES - (index + 1) * side;
        Some(ToolButton::rect(
            look,
            ToolHost::Header,
            (x, crate::numbers::centred_in(0, look.title_bar, side)),
        ))
    }

    /// What lies under `point` of a window `size` large, resizable or not.
    pub fn part_at(
        &self,
        look: &Look,
        (size, resizable): ((i64, i64), bool),
        point: (f32, f32),
    ) -> WindowPart {
        let (x, y) = (point.0 as i64, point.1 as i64);
        if resizable && self.draws_buttons(look) {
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
            Some(index) => WindowPart::Button(BUTTONS[index]),
            None => WindowPart::Drag,
        }
    }

    /// Takes `event` for a head `width` wide: the button of the window it draws that is pressed.
    pub fn event(&mut self, event: Event<'_>, look: &Look, width: i64) -> Option<WindowButton> {
        if !event.is_pointer() {
            return None;
        }
        let mut pressed = None;
        for index in 0..BUTTONS.len() {
            if let Some(rect) = self.button_rect(look, width, index)
                && self.buttons[index].event(event, rect) == Intent::Pressed
            {
                pressed = Some(BUTTONS[index]);
            }
        }
        pressed
    }

    /// Draws the head of a window `width` wide from the top of `canvas`: its ground and, over a
    /// window other than the main one, `title` centred on the width and on the line of the buttons,
    /// cut with an ellipsis clear of the buttons at either end, the rule under the bar, and the
    /// buttons of the window where the system draws none.
    pub fn draw(&self, canvas: &mut Canvas, (text, look): (&Text, &Look), width: i64, title: &str) {
        let height = self.height(look);
        canvas.fill(0, 0, width, height, look.chassis);
        if !self.main && height > 0 {
            canvas.fill(0, height - look.edge, width, look.edge, look.border);
            // The room at each end: the buttons of the system, or those the head draws, whichever
            // is wider, so that the title stays centred on the whole width.
            let drawn = (0..self.count)
                .filter_map(|index| self.button_rect(look, width, index))
                .map(|rect| width - rect.x + look.gap)
                .max()
                .unwrap_or_default();
            let room = look.window_title_room.max(drawn);
            let fitted = text.fit_cut(Style::Title, title, (width - TWICE * room).max(0), Cut::End);
            let at = (
                crate::numbers::centred_in(0, width, fitted.width()),
                text.centred(Style::Title, 0, height),
            );
            text.draw_fitted(canvas, at, Style::Title, look.text, fitted);
        }
        for (index, (state, button)) in self.buttons.iter().zip(BUTTONS).enumerate() {
            if let Some(rect) = self.button_rect(look, width, index) {
                let at = (rect.x, rect.y);
                button.draw_at(canvas, (text, look), at, state, (false, false));
            }
        }
    }
}

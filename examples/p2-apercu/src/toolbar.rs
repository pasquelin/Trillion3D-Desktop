//! The bar of tools, across the top of the window: the name, then one button per command an editor
//! plays most (play or pause the world, the tool that chooses or the one that moves, make an
//! entity, remove the one chosen, colour it again, undo, redo, put the camera back, show or hide
//! each column). Every button plays its command of the table
//! (`command.rs`), through the same code as its key; a command that cannot play now (nothing to
//! undo, no entity chosen) is written dim, and refused with its reason in the band if clicked.
//!
//! Its layout is a pure function of the bar and the density; it is painted into the layer the
//! images are copied from, again only when something in it changes.

use crate::canvas::Canvas;
use crate::command::Action;
use crate::panel::Rect;
use crate::press::{Clicks, Look};
use crate::text::{Style, Text};
use crate::theme::{self, px};

/// The name at the left of the bar, and the word after it: what this window is.
const NAME: &str = "Trillion3D Desktop";
const NOTE: &str = "preview";

/// The space after the name, before the first button, in points.
const AFTER_NAME_POINTS: f64 = 24.0;

/// The space between two buttons, in points.
const BUTTON_GAP_POINTS: f64 = 2.0;

/// A button of the bar: its command, its label, and its label while its state holds (the world
/// paused, a column shown).
struct Tool {
    action: Action,
    label: &'static str,
    label_on: Option<&'static str>,
}

/// The buttons of the bar, left to right.
const TOOLS: [Tool; 11] = [
    Tool {
        action: Action::TogglePause,
        label: "Pause",
        label_on: Some("Play"),
    },
    Tool {
        action: Action::ChooseTool,
        label: "Choose",
        label_on: None,
    },
    Tool {
        action: Action::MoveTool,
        label: "Move",
        label_on: None,
    },
    Tool {
        action: Action::CreateEntity,
        label: "New entity",
        label_on: None,
    },
    Tool {
        action: Action::RemoveEntity,
        label: "Delete",
        label_on: None,
    },
    Tool {
        action: Action::RecolourEntity,
        label: "Colour",
        label_on: None,
    },
    Tool {
        action: Action::Undo,
        label: "Undo",
        label_on: None,
    },
    Tool {
        action: Action::Redo,
        label: "Redo",
        label_on: None,
    },
    Tool {
        action: Action::ResetCamera,
        label: "Camera back",
        label_on: None,
    },
    Tool {
        action: Action::ToggleList,
        label: "Entities",
        label_on: None,
    },
    Tool {
        action: Action::TogglePanel,
        label: "Properties",
        label_on: None,
    },
];

/// What the bar shows of the state of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct ToolState {
    /// The world paused.
    pub(crate) paused: bool,
    /// An entity chosen, an edit to undo, an edit to redo.
    pub(crate) chosen: bool,
    pub(crate) undo: bool,
    pub(crate) redo: bool,
    /// The columns shown.
    pub(crate) list: bool,
    pub(crate) right: bool,
    /// The tool of the mouse moves the entity chosen (else it chooses).
    pub(crate) moving: bool,
}

impl ToolState {
    /// Whether the command of `action` can play now.
    fn can(self, action: Action) -> bool {
        match action {
            Action::RemoveEntity | Action::RecolourEntity => self.chosen,
            Action::Undo => self.undo,
            Action::Redo => self.redo,
            _ => true,
        }
    }

    /// Whether the state the button of `action` shows holds: the world paused, a column shown.
    fn on(self, action: Action) -> bool {
        match action {
            Action::TogglePause => self.paused,
            Action::ToggleList => self.list,
            Action::TogglePanel => self.right,
            Action::ChooseTool => !self.moving,
            Action::MoveTool => self.moving,
            _ => false,
        }
    }
}

/// Where the buttons go in the bar `top`, at `scale` pixels to the point, measured by `text`:
/// after the name, each as wide as its longest label; a button past the end of the bar is not
/// placed.
pub(crate) fn layout(top: Rect, scale: f64, text: &Text) -> [Option<Rect>; TOOLS.len()] {
    let margin = px(theme::INSET, scale);
    let padding = px(theme::BUTTON_PADDING, scale);
    let height = px(theme::CONTROL, scale);
    let name =
        text.width(Style::Title, NAME) + px(theme::GAP, scale) + text.width(Style::Body, NOTE);
    let mut x = top.x + margin + name + px(AFTER_NAME_POINTS, scale);
    std::array::from_fn(|index| {
        let tool = &TOOLS[index];
        let label = text.width(Style::Button, tool.label).max(
            tool.label_on
                .map_or(0, |label| text.width(Style::Button, label)),
        );
        let rect = Rect {
            x,
            y: top.y + (top.height - height) / 2,
            width: label + 2 * padding,
            height,
        };
        x = rect.right() + px(BUTTON_GAP_POINTS, scale);
        (height <= top.height && rect.right() <= top.right() - margin).then_some(rect)
    })
}

/// The bar: where its buttons go, the mouse over them, and what it painted.
#[derive(Debug)]
pub(crate) struct Toolbar {
    buttons: [Option<Rect>; TOOLS.len()],
    pointer: Option<(f64, f64)>,
    clicks: Clicks,
    /// The bar and the state it was painted for, if painted; and whether a look changed since.
    painted: Option<(Rect, ToolState)>,
    stale: bool,
}

impl Toolbar {
    /// A bar not placed yet.
    pub(crate) fn new() -> Self {
        Self {
            buttons: [None; TOOLS.len()],
            pointer: None,
            clicks: Clicks::default(),
            painted: None,
            stale: true,
        }
    }

    /// Places the bar at `top`, `scale` pixels to the point, measured by `text`.
    pub(crate) fn place(&mut self, top: Rect, scale: f64, text: &Text) {
        self.buttons = layout(top, scale, text);
        self.follow_pointer();
    }

    /// The mouse moved to `pointer`, in pixels of the image, or left the window.
    pub(crate) fn pointer_moved(&mut self, pointer: Option<(f64, f64)>) {
        self.pointer = pointer;
        self.follow_pointer();
    }

    fn follow_pointer(&mut self) {
        let under = self.pointer.and_then(|(x, y)| {
            self.buttons
                .iter()
                .position(|button| button.is_some_and(|button| button.contains(x, y)))
        });
        self.stale |= self.clicks.hover(under, true);
    }

    /// The button of the mouse went down on the bar.
    pub(crate) fn press(&mut self) {
        self.clicks.press();
        self.stale = true;
    }

    /// The button of the mouse went up: the action of the button held, if still under the mouse.
    pub(crate) fn release(&mut self) -> Option<Action> {
        self.stale |= self.clicks.pressed().is_some();
        self.clicks.release().map(|index| TOOLS[index].action)
    }

    /// The middle of the button of `action`, if placed.
    pub(crate) fn middle_of(&self, action: Action) -> Option<(f64, f64)> {
        let index = TOOLS.iter().position(|tool| tool.action == action)?;
        self.buttons[index].map(|button| button.middle())
    }

    /// The action of the button under the mouse, if any.
    pub(crate) fn hovered(&self) -> Option<Action> {
        self.clicks.hovered().map(|index| TOOLS[index].action)
    }

    /// The action of the button held down, if any.
    pub(crate) fn pressed(&self) -> Option<Action> {
        self.clicks.pressed().map(|index| TOOLS[index].action)
    }

    /// The layer under it was drawn again: it is painted again.
    pub(crate) fn layer_redrawn(&mut self) {
        self.painted = None;
    }

    /// Paints the bar at `top` of `layer`, `scale` pixels to the point, showing `state`, if
    /// something changed since: buttons with no edge, their text muted at rest; under the mouse
    /// or on, a raised background and the text lit; held, the accent. No allocation.
    pub(crate) fn paint(
        &mut self,
        layer: &mut Canvas,
        (top, scale): (Rect, f64),
        text: &Text,
        state: ToolState,
    ) {
        if !self.stale && self.painted == Some((top, state)) {
            return;
        }
        self.stale = false;
        self.painted = Some((top, state));
        layer.fill(top.x, top.y, top.width, top.height, theme::CHASSIS);
        let x = top.x + px(theme::INSET, scale);
        let y = text.centred(Style::Title, top.y, top.height);
        let after = text.draw(layer, (x, y), Style::Title, theme::TEXT, NAME);
        let y = text.centred(Style::Body, top.y, top.height);
        text.draw(
            layer,
            (after + px(theme::GAP, scale), y),
            Style::Body,
            theme::MUTED,
            NOTE,
        );
        let radius = px(theme::RADIUS_MIDDLE, scale);
        for (index, (tool, button)) in TOOLS.iter().zip(self.buttons).enumerate() {
            let Some(button) = button else {
                continue;
            };
            let on = state.on(tool.action);
            let can = state.can(tool.action);
            let (background, ink) = match self.clicks.look(index) {
                Look::Pressed if can => (Some(theme::ACCENT), theme::ACCENT_CONTENT),
                Look::Hovered | Look::Pressed if can => (Some(theme::ELEVATED), theme::TEXT),
                _ if !can => (None, theme::DISABLED),
                _ if on => (Some(theme::ELEVATED), theme::TEXT),
                _ => (None, theme::MUTED),
            };
            if let Some(background) = background {
                let area = (button.x, button.y, button.width, button.height);
                layer.fill_rounded(area, radius, background);
            }
            let label = match tool.label_on {
                Some(label_on) if on => label_on,
                _ => tool.label,
            };
            let label_x = button.x + (button.width - text.width(Style::Button, label)) / 2;
            let label_y = text.centred(Style::Button, button.y, button.height);
            text.draw(layer, (label_x, label_y), Style::Button, ink, label);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Pixel;

    const TOP: Rect = Rect {
        x: 0,
        y: 0,
        width: 3200,
        height: 80,
    };

    fn text() -> Text {
        let mut text = Text::load(std::path::Path::new("/System/Library/Fonts/SFNS.ttf"));
        text.prepare(2.0);
        text
    }

    #[test]
    fn every_button_fits_a_wide_bar_and_none_spills_over_a_narrow_one() {
        let text = text();
        let placed = layout(TOP, 2.0, &text);
        assert!(
            placed.iter().all(Option::is_some),
            "all placed at 1600 points"
        );
        for (index, button) in placed.iter().flatten().enumerate() {
            assert!(button.within(&TOP));
            assert!(
                placed
                    .iter()
                    .flatten()
                    .skip(index + 1)
                    .all(|other| !other.overlaps(button))
            );
        }
        let narrow = Rect { width: 1200, ..TOP };
        let placed = layout(narrow, 2.0, &text);
        assert!(placed.iter().flatten().all(|button| button.within(&narrow)));
        assert!(placed.iter().any(Option::is_none), "the last ones left out");
    }

    #[test]
    fn a_click_on_a_button_plays_its_command_and_one_that_cannot_play_is_dim() {
        let text = text();
        let mut bar = Toolbar::new();
        bar.place(TOP, 2.0, &text);
        let Some(undo) = bar.middle_of(Action::Undo) else {
            panic!("placed");
        };
        bar.pointer_moved(Some(undo));
        assert_eq!(bar.hovered(), Some(Action::Undo));
        bar.press();
        assert_eq!(bar.release(), Some(Action::Undo));
        bar.pointer_moved(None);
        let mut layer = Canvas::with_capacity(3200 * 80);
        layer.resize(3200, 80);
        bar.paint(&mut layer, (TOP, 2.0), &text, ToolState::default());
        let Some(button) = layout(TOP, 2.0, &text)[6] else {
            panic!("placed");
        };
        let row = (button.y..button.bottom())
            .flat_map(|y| (button.x..button.right()).map(move |x| (x, y)));
        let pixels: Vec<Pixel> = row.filter_map(|(x, y)| layer.pixel(x, y)).collect();
        assert!(pixels.contains(&theme::DISABLED), "nothing to undo: dim");
        assert!(!pixels.contains(&theme::TEXT));
    }
}

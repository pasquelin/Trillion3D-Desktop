//! The bar of tools, across the top of the window: the name, then one button per command an editor
//! plays most (play or pause the world, the tool that chooses or the one that moves, make an
//! entity, remove the one chosen, colour it again, undo, redo, put the camera back, show or hide
//! each column). Every button plays its command of the table
//! (`command.rs`), through the same code as its key; a command that cannot play now (nothing to
//! undo, no entity chosen) is written dim, and refused with its reason in the band if clicked.
//!
//! Its layout is a pure function of the bar and the density; it is painted into the layer the
//! images are copied from, again only when something in it changes.

use crate::canvas::{Canvas, Pixel};
use crate::command::Action;
use crate::editor::palette;
use crate::font;
use crate::panel::Rect;
use crate::press::{Clicks, Look};

/// The name at the left of the bar.
const NAME: &str = "TRILLION3D DESKTOP";

/// The word after the name: what this window is.
const NOTE: &str = "PREVIEW";

/// The side of a dot of the font, in points.
const DOT_POINTS: f64 = 1.5;

/// The space between the edge of the bar and what it holds, and between two buttons, in points.
const MARGIN_POINTS: f64 = 4.0;
const GAP_POINTS: f64 = 4.0;

/// The space between the edge of a button and its label, in points.
const INSET_POINTS: f64 = 8.0;

/// The space after the name, before the first button, in points.
const AFTER_NAME_POINTS: f64 = 20.0;

/// The edge of a button, and its thickness in pixels.
const EDGE: Pixel = palette::RULE;
const EDGE_PIXELS: i64 = 1;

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
        label: "PAUSE",
        label_on: Some("PLAY"),
    },
    Tool {
        action: Action::ChooseTool,
        label: "CHOOSE",
        label_on: None,
    },
    Tool {
        action: Action::MoveTool,
        label: "MOVE",
        label_on: None,
    },
    Tool {
        action: Action::CreateEntity,
        label: "NEW ENTITY",
        label_on: None,
    },
    Tool {
        action: Action::RemoveEntity,
        label: "DELETE",
        label_on: None,
    },
    Tool {
        action: Action::RecolourEntity,
        label: "COLOUR",
        label_on: None,
    },
    Tool {
        action: Action::Undo,
        label: "UNDO",
        label_on: None,
    },
    Tool {
        action: Action::Redo,
        label: "REDO",
        label_on: None,
    },
    Tool {
        action: Action::ResetCamera,
        label: "CAMERA BACK",
        label_on: None,
    },
    Tool {
        action: Action::ToggleList,
        label: "LIST",
        label_on: None,
    },
    Tool {
        action: Action::TogglePanel,
        label: "ENTITY",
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

/// Where the buttons go in the bar `top`, at `scale` pixels to the point: after the name, each as
/// wide as its longest label; a button past the end of the bar is not placed.
pub(crate) fn layout(top: Rect, scale: f64) -> [Option<Rect>; TOOLS.len()] {
    let pixels = |points: f64| (points * scale).round().max(1.0) as i64;
    let dot = pixels(DOT_POINTS);
    let margin = pixels(MARGIN_POINTS);
    let inset = pixels(INSET_POINTS);
    let name = (font::width_in_dots(NAME) + font::ADVANCE + font::width_in_dots(NOTE)) * dot;
    let mut x = top.x + margin + name + pixels(AFTER_NAME_POINTS);
    let height = top.height - 2 * margin;
    std::array::from_fn(|index| {
        let tool = &TOOLS[index];
        let label =
            font::width_in_dots(tool.label).max(tool.label_on.map_or(0, font::width_in_dots));
        let width = label * dot + 2 * inset;
        let rect = Rect {
            x,
            y: top.y + margin,
            width,
            height,
        };
        x += width + pixels(GAP_POINTS);
        (height > font::GLYPH_HEIGHT * dot && rect.right() <= top.right() - margin).then_some(rect)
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

    /// Places the bar at `top`, `scale` pixels to the point.
    pub(crate) fn place(&mut self, top: Rect, scale: f64) {
        self.buttons = layout(top, scale);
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
    /// something changed since. No allocation.
    pub(crate) fn paint(&mut self, layer: &mut Canvas, top: Rect, scale: f64, state: ToolState) {
        if !self.stale && self.painted == Some((top, state)) {
            return;
        }
        self.stale = false;
        self.painted = Some((top, state));
        let dot = (DOT_POINTS * scale).round().max(1.0) as i64;
        let margin = (MARGIN_POINTS * scale).round().max(1.0) as i64;
        layer.fill(top.x, top.y, top.width, top.height, palette::BAR);
        let text_y = top.y + (top.height - font::GLYPH_HEIGHT * dot) / 2;
        let x = top.x + margin;
        font::draw(layer, x, text_y, dot, palette::TITLE, NAME);
        let after = (font::width_in_dots(NAME) + font::ADVANCE) * dot;
        font::draw(layer, x + after, text_y, dot, palette::NAME, NOTE);
        for (index, (tool, button)) in TOOLS.iter().zip(self.buttons).enumerate() {
            let Some(button) = button else {
                continue;
            };
            let on = state.on(tool.action);
            let background = match self.clicks.look(index) {
                Look::Resting if on => palette::CHOSEN,
                look => look.color(),
            };
            layer.fill(button.x, button.y, button.width, button.height, background);
            layer.frame(
                button.x,
                button.y,
                button.width,
                button.height,
                EDGE_PIXELS,
                EDGE,
            );
            let label = match tool.label_on {
                Some(label_on) if on => label_on,
                _ => tool.label,
            };
            let ink = if state.can(tool.action) {
                palette::INK
            } else {
                palette::DIM
            };
            let label_x = button.x + (button.width - font::width_in_dots(label) * dot) / 2;
            font::draw(layer, label_x, text_y, dot, ink, label);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOP: Rect = Rect {
        x: 0,
        y: 0,
        width: 3200,
        height: 60,
    };

    #[test]
    fn every_button_fits_a_wide_bar_and_none_spills_over_a_narrow_one() {
        let placed = layout(TOP, 2.0);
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
        let narrow = Rect { width: 900, ..TOP };
        let placed = layout(narrow, 2.0);
        assert!(placed.iter().flatten().all(|button| button.within(&narrow)));
        assert!(placed.iter().any(Option::is_none), "the last ones left out");
    }

    #[test]
    fn a_click_on_a_button_plays_its_command_and_a_dim_one_is_painted_dim() {
        let mut bar = Toolbar::new();
        bar.place(TOP, 2.0);
        let Some(undo) = bar.middle_of(Action::Undo) else {
            panic!("placed");
        };
        bar.pointer_moved(Some(undo));
        assert_eq!(bar.hovered(), Some(Action::Undo));
        bar.press();
        assert_eq!(bar.release(), Some(Action::Undo));
        let mut layer = Canvas::with_capacity(3200 * 60);
        layer.resize(3200, 60);
        bar.paint(&mut layer, TOP, 2.0, ToolState::default());
        let Some(button) = layout(TOP, 2.0)[6] else {
            panic!("placed");
        };
        let row = (button.y..button.bottom())
            .flat_map(|y| (button.x..button.right()).map(move |x| (x, y)));
        let pixels: Vec<Pixel> = row.filter_map(|(x, y)| layer.pixel(x, y)).collect();
        assert!(pixels.contains(&palette::DIM), "nothing to undo: dim");
        assert!(!pixels.contains(&palette::INK));
    }
}

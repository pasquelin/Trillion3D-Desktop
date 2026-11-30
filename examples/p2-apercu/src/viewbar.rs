//! The document in the middle of the editor (`docs/references/trillion3d-interface.md` §4.8,
//! §4.11, §7.2): its band of tabs (the scene open), and over its view the column of tools at its
//! top left and the bar beside it (the mode, the speed of the camera, the field of view, the
//! space, the steps of the grid, of an angle and of a scale, then play and stop). The tools the
//! engine has (choose, move) play their commands; the others are drawn dim and do nothing.

use crate::command::Action;
use crate::icons::Icon;
use crate::labels::Label;
use crate::text::Style;
use crate::theme;
use crate::ui::{Hit, Paint, Rect, Tool};

/// Paints the band of tabs of the document at `document` (§4.8): on the panel, the tab of the
/// scene open, its ground raised, its name and its close; the view under it is the caller's.
pub(crate) fn tabs(paint: &mut Paint<'_>, document: Rect, view: Rect, scene: &str) {
    paint.round(document, theme::RADIUS_LARGE, theme::PANEL);
    paint.fill(view, theme::VIEWPORT);
    let band = Rect::new(document.x, document.y, document.width, view.y - document.y);
    let air = paint.p(6.0);
    let pad = paint.p(4.0) + paint.p(theme::GAP);
    let small = paint.p(theme::ICON_SMALL);
    let close = paint.p(theme::ICON_TINY);
    let width = pad + small + paint.p(4.0) + paint.width(Style::Row, scene) + pad + close + pad;
    let tab = Rect::new(
        band.x + paint.p(theme::GUTTER),
        band.y + air,
        width,
        band.height - 2 * air,
    );
    paint.round(tab, theme::RADIUS_MIDDLE, theme::ELEVATED);
    paint.icon(
        Icon::Scene,
        (tab.x + pad, tab.y + (tab.height - small) / 2),
        theme::ICON_SMALL,
        theme::TEXT,
    );
    let after = paint.write(
        (tab.x + pad + small + paint.p(4.0), tab.y, tab.height),
        Style::Row,
        theme::TEXT,
        scene,
        tab.width,
    );
    let ink = paint.dim(theme::MUTED, tab);
    paint.icon(
        Icon::Close,
        (after + pad, tab.y + (tab.height - close) / 2),
        theme::ICON_TINY,
        ink,
    );
}

/// A tool of the column or a part of the bar.
#[derive(Clone, Copy)]
enum Item<'a> {
    /// A tool: its icon, and the action it plays if the engine has it.
    Tool(Icon, Option<Action>),
    /// A choice of the bar: its icon, its value, and whether it is in the engine.
    Choice(Icon, &'a str),
    /// A rule between two families.
    Separator,
}

/// What the bars show of the editor.
pub(crate) struct BarState<'a> {
    /// Whether the tool that moves is armed.
    pub(crate) moving: bool,
    /// The values of the bar, written: the speed of the camera, the field of view, the step of
    /// the grid, of an angle, of a scale.
    pub(crate) values: [&'a str; 5],
}

/// Paints the column of tools and the bar beside it over `view` (§4.11): `surface`, an edge,
/// rounded, 8 points from the edges of the view.
pub(crate) fn bars<'a>(paint: &mut Paint<'_>, view: Rect, state: &BarState<'a>) {
    let inset = paint.p(theme::INSET);
    let pad = paint.p(theme::MENU_PADDING);
    let button = paint.p(theme::CONTROL);
    let separator = paint.p(9.0);
    let column = [
        Item::Tool(Icon::SelectBox, None),
        Item::Tool(Icon::Bulb, None),
        Item::Tool(Icon::Grid, None),
        Item::Separator,
        Item::Tool(Icon::Select, Some(Action::ToolSelect)),
        Item::Tool(Icon::Cube, None),
        Item::Tool(Icon::Move, Some(Action::ToolMove)),
        Item::Tool(Icon::Rotate, None),
        Item::Tool(Icon::Scale, None),
        Item::Separator,
        Item::Tool(Icon::Magnet, None),
        Item::Tool(Icon::Walk, None),
        Item::Separator,
        Item::Tool(Icon::Sphere, None),
        Item::Tool(Icon::Grid, None),
        Item::Separator,
        Item::Tool(Icon::Search, None),
    ];
    let height: i64 = column
        .iter()
        .map(|item| match item {
            Item::Separator => separator,
            _ => button,
        })
        .sum::<i64>()
        + 2 * pad;
    let frame = Rect::new(
        view.x + inset,
        view.y + inset,
        button + 2 * pad,
        height.min(view.height - 2 * inset),
    );
    if frame.height <= 0 {
        return;
    }
    paint.edged(frame, theme::RADIUS_LARGE, theme::SURFACE, theme::BORDER);
    let mut y = frame.y + pad;
    for item in column {
        if y + button > frame.bottom() {
            break;
        }
        match item {
            Item::Separator => {
                paint.rule(
                    frame.x + button / 5,
                    y + separator / 2,
                    frame.width - 2 * button / 5,
                );
                y += separator;
            }
            Item::Tool(icon, action) => {
                let rect = Rect::new(frame.x + pad, y, button, button);
                let armed = match action {
                    Some(Action::ToolMove) => state.moving,
                    Some(Action::ToolSelect) => !state.moving,
                    _ => false,
                };
                let tool = Tool {
                    accented: armed && action == Some(Action::ToolMove),
                    active: armed,
                    inert: action.is_none(),
                };
                let hit = action.map_or(Hit::Menu(usize::MAX), Hit::Act);
                paint.tool(rect, hit, icon, theme::ICON_BAR, tool);
                y += button;
            }
            Item::Choice(..) => {}
        }
    }
    // The bar beside the column.
    let mode = paint.word(Label::ModeSelect);
    let oriented = paint.word(Label::Oriented);
    let [speed, field, grid, angle, scale] = state.values;
    let bar = [
        Item::Choice(Icon::SelectBox, mode),
        Item::Separator,
        Item::Choice(Icon::Walk, speed),
        Item::Choice(Icon::Aperture, field),
        Item::Separator,
        Item::Choice(Icon::Anchor, oriented),
        Item::Separator,
        Item::Choice(Icon::Grid, grid),
        Item::Choice(Icon::Angle, angle),
        Item::Choice(Icon::Scale, scale),
        Item::Separator,
        Item::Tool(Icon::Play, None),
        Item::Tool(Icon::Stop, None),
    ];
    let small = paint.p(theme::ICON_BAR);
    let tiny = paint.p(theme::ICON_TINY);
    let gap = paint.p(theme::GAP);
    let widths: Vec<i64> = bar
        .iter()
        .map(|item| match item {
            Item::Separator => separator,
            Item::Tool(..) => button,
            Item::Choice(_, words) => {
                pad + small + gap + paint.width(Style::Label, words) + gap + tiny + pad
            }
        })
        .collect();
    let width = widths.iter().sum::<i64>() + 2 * pad;
    let strip = Rect::new(
        frame.right() + inset,
        frame.y,
        width.min(view.right() - frame.right() - 2 * inset),
        button + 2 * pad,
    );
    if strip.width <= 0 {
        return;
    }
    paint.edged(strip, theme::RADIUS_LARGE, theme::SURFACE, theme::BORDER);
    let mut x = strip.x + pad;
    for (item, item_width) in bar.into_iter().zip(widths) {
        if x + item_width > strip.right() {
            break;
        }
        let rect = Rect::new(x, strip.y + pad, item_width, button);
        match item {
            Item::Separator => paint.canvas.fill(
                x + separator / 2,
                rect.y + button / 5,
                theme::EDGE_PIXELS,
                button * 3 / 5,
                theme::BORDER,
            ),
            Item::Tool(icon, _) => {
                let ground = if icon == Icon::Play {
                    theme::SUCCESS
                } else {
                    theme::MUTED
                };
                let ink = paint.dim(ground, rect);
                paint.icon_in(icon, rect, theme::ICON_BAR, ink);
            }
            Item::Choice(icon, words) => {
                let ink = paint.dim(theme::TEXT, rect);
                let muted = paint.dim(theme::MUTED, rect);
                paint.icon(
                    icon,
                    (x + pad, rect.y + (button - small) / 2),
                    theme::ICON_BAR,
                    muted,
                );
                let after = paint.write(
                    (x + pad + small + gap, rect.y, button),
                    Style::Label,
                    ink,
                    words,
                    item_width,
                );
                paint.icon(
                    Icon::ChevronDown,
                    (after + gap, rect.y + (button - tiny) / 2),
                    theme::ICON_TINY,
                    muted,
                );
            }
        }
        x += item_width;
    }
}

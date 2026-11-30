//! A bar of tools, in a row or a column: buttons with a glyph, rules between their groups. The
//! states of its buttons live in it, made once for the count of its items; the item pressed is
//! given by its index.

use super::{ButtonState, Event, Intent, Look, Rect, ToolButton, ToolHost};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;

/// An item of a bar of tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToolItem {
    /// A button: its glyph, whether it is on, whether it cannot be played.
    Tool(Icon, bool, bool),
    /// A rule between two groups.
    Separator,
}

/// How a bar lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lay {
    /// In a row.
    Row,
    /// In a column.
    Column,
}

/// The state of a bar of tools, kept by the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Toolbar {
    /// The state of each item (a rule keeps one unused).
    states: Vec<ButtonState>,
    /// Its host: the size of its buttons.
    host: ToolHost,
    /// How it lies.
    lay: Lay,
}

impl Toolbar {
    /// A bar of `count` items. Off the images: it allocates their states.
    pub(crate) fn new(count: usize, host: ToolHost, lay: Lay) -> Self {
        Self {
            states: vec![ButtonState::default(); count],
            host,
            lay,
        }
    }

    /// The length of a rule along the bar, with its spaces.
    fn rule(look: &Look) -> i64 {
        look.gap + look.edge
    }

    /// The rectangle of each item of `items` of a bar from `at`.
    fn places<'i>(
        look: &'i Look,
        (host, lay): (ToolHost, Lay),
        at: (i64, i64),
        items: &'i [ToolItem],
    ) -> impl Iterator<Item = (usize, Rect)> + 'i {
        let (side, _) = ToolButton::sizes(look, host);
        let mut along = 0;
        items.iter().enumerate().map(move |(index, item)| {
            let length = match item {
                ToolItem::Tool(..) => side,
                ToolItem::Separator => Self::rule(look),
            };
            let corner = match lay {
                Lay::Row => (at.0 + along, at.1),
                Lay::Column => (at.0, at.1 + along),
            };
            along += length;
            let rect = match item {
                ToolItem::Tool(..) => ToolButton::rect(look, host, corner),
                ToolItem::Separator => match lay {
                    Lay::Row => Rect::new(corner.0, corner.1, length, side),
                    Lay::Column => Rect::new(corner.0, corner.1, side, length),
                },
            };
            (index, rect)
        })
    }

    /// The length of the bar of `items`.
    pub(crate) fn length(&self, look: &Look, items: &[ToolItem]) -> i64 {
        Self::places(look, (self.host, self.lay), (0, 0), items)
            .last()
            .map_or(0, |(_, rect)| match self.lay {
                Lay::Row => rect.right(),
                Lay::Column => rect.bottom(),
            })
    }

    /// Takes `event` for the bar of `items` from `at`; gives the index of the button pressed.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        look: &Look,
        at: (i64, i64),
        items: &[ToolItem],
    ) -> Option<usize> {
        if !event.is_pointer() {
            return None;
        }
        for (index, rect) in Self::places(look, (self.host, self.lay), at, items) {
            if let ToolItem::Tool(_, _, disabled) = items[index]
                && let Some(state) = self.states.get_mut(index)
            {
                state.disabled = disabled;
                if state.event(event, rect) == Intent::Pressed {
                    return Some(index);
                }
            }
        }
        None
    }

    /// Draws the bar of `items` from `at`, the glyph of every button tinted `tone` if given.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        look: &Look,
        at: (i64, i64),
        items: &[ToolItem],
        tone: Option<Pixel>,
    ) {
        for (index, rect) in Self::places(look, (self.host, self.lay), at, items) {
            match items[index] {
                ToolItem::Tool(icon, on, disabled) => {
                    let mut state = self.states.get(index).copied().unwrap_or_default();
                    state.disabled = disabled;
                    ToolButton::draw(
                        canvas,
                        look,
                        (self.host, icon),
                        (rect.x, rect.y),
                        &state,
                        (on, false, tone),
                    );
                }
                ToolItem::Separator => match self.lay {
                    Lay::Row => canvas.fill(
                        rect.x + look.gap / 2,
                        rect.y + rect.h / 4,
                        look.edge,
                        rect.h / 2,
                        look.border,
                    ),
                    Lay::Column => canvas.fill(
                        rect.x + rect.w / 4,
                        rect.y + look.gap / 2,
                        rect.w / 2,
                        look.edge,
                        look.border,
                    ),
                },
            }
        }
    }
}

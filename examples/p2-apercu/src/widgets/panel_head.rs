//! The head of a panel: its title at its start (13 points, semibold), the buttons of its tools
//! pushed to its end with a little space between them, then a short rule and the button that
//! closes the panel, always last. Its ground is the panel's; no rule under it. A button is clear
//! and muted at rest, raised in the color of text under the pointer.

use super::toolbar::Tool;
use super::{ButtonState, Cursor, Event, Intent, Look, Rect, ToolButton, ToolHost};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::text::{Cut, Style, Text};

/// What a head of a panel means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanelHeadIntent {
    /// Nothing to do.
    None,
    /// The tool at the index is pressed.
    Tool(usize),
    /// The panel is to be closed.
    Close,
}

/// The state of the head of a panel, kept by the caller.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PanelHead {
    /// The buttons of its tools.
    tools: Vec<ButtonState>,
    /// The button that closes it.
    close: ButtonState,
}

impl PanelHead {
    /// A head with `tools` buttons of tools. Off the images: it allocates their states.
    pub(crate) fn new(tools: usize) -> Self {
        Self {
            tools: vec![ButtonState::default(); tools],
            close: ButtonState::default(),
        }
    }

    /// The height of a head.
    pub(crate) fn height(look: &Look) -> i64 {
        look.title_bar
    }

    /// Where its buttons lie in `rect` for `count` tools: each tool, the rule before the button
    /// that closes (when there are tools), and that button.
    fn places(
        look: &Look,
        rect: Rect,
        count: usize,
    ) -> (impl Iterator<Item = Rect>, Option<Rect>, Rect) {
        let (side, _) = ToolButton::sizes(look, ToolHost::Header);
        let (_, end) = look.panel_head_inset;
        let (rule_height, rule_margin) = look.panel_head_rule;
        let y = rect.y + (rect.h - side) / 2;
        let close = Rect::new(rect.right() - end - side, y, side, side);
        let rule = (count > 0).then(|| {
            Rect::new(
                close.x - rule_margin - look.edge,
                rect.y + (rect.h - rule_height) / 2,
                look.edge,
                rule_height,
            )
        });
        let last = rule.map_or(close.x, |rule| rule.x - rule_margin);
        let step = side + look.panel_head_gap;
        let count = i64::try_from(count).unwrap_or(0);
        let first = last - count * step + look.panel_head_gap;
        let tools = (0..count).map(move |index| Rect::new(first + index * step, y, side, side));
        (tools, rule, close)
    }

    /// The room of the title in `rect` for `count` tools.
    fn title_room(look: &Look, rect: Rect, count: usize) -> Rect {
        let (start, _) = look.panel_head_inset;
        let (mut tools, rule, close) = Self::places(look, rect, count);
        let end = tools.next().or(rule).map_or(close.x, |first| first.x) - look.gap;
        Rect::new(
            rect.x + start,
            rect.y,
            (end - rect.x - start).max(0),
            rect.h,
        )
    }

    /// What the pointer looks like over `point` in the head at `rect` of `tools`: the hand over a
    /// button, not allowed over one that cannot be played, the arrow elsewhere.
    pub(crate) fn cursor_at(
        look: &Look,
        rect: Rect,
        tools: &[Tool<'_>],
        point: (f32, f32),
    ) -> Cursor {
        let (places, _, close) = Self::places(look, rect, tools.len());
        if close.contains(point) {
            return Cursor::Pointer;
        }
        places
            .zip(tools)
            .find(|(place, _)| place.contains(point))
            .map_or(Cursor::Default, |(_, tool)| Cursor::hand(tool.disabled))
    }

    /// Takes `event` for the head at `rect` of `tools`.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rect: Rect,
        tools: &[Tool<'_>],
    ) -> PanelHeadIntent {
        if !event.is_pointer() && event != Event::FocusLost {
            return PanelHeadIntent::None;
        }
        let (places, _, close) = Self::places(look, rect, tools.len());
        let mut meant = PanelHeadIntent::None;
        for (index, ((state, place), tool)) in
            self.tools.iter_mut().zip(places).zip(tools).enumerate()
        {
            state.disabled = tool.disabled;
            if state.event(event, place) == Intent::Pressed {
                meant = PanelHeadIntent::Tool(index);
            }
        }
        if self.close.event(event, close) == Intent::Pressed {
            meant = PanelHeadIntent::Close;
        }
        meant
    }

    /// Draws the head at `rect` titled `title`, with `tools`.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (title, tools): (&str, &[Tool<'_>]),
    ) {
        let room = Self::title_room(look, rect, tools.len());
        let top = text.centred(Style::Title, room.y, room.h);
        text.draw_within(
            canvas,
            (room.x, top),
            Style::Title,
            look.text,
            title,
            room.w,
            Cut::End,
        );
        let (places, rule, close) = Self::places(look, rect, tools.len());
        let rest = ButtonState::default();
        for (index, (place, tool)) in places.zip(tools).enumerate() {
            let mut state = self.tools.get(index).copied().unwrap_or(rest);
            state.disabled = tool.disabled;
            ToolButton::draw_kept(
                canvas,
                (text, look),
                (ToolHost::Header, tool.icon),
                (place.x, place.y),
                &state,
                (tool.on, false, tool.tone),
            );
        }
        if let Some(rule) = rule {
            canvas.fill(rule.x, rule.y, rule.w, rule.h, look.border);
        }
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

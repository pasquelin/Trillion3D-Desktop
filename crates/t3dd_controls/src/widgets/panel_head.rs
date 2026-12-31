//! The head of a panel: its title at its start (13 points, semibold), in the accent when the
//! panel is the one chosen among its kind (a view of several side by side), and after it, muted,
//! a note on what it shows if it has one (in a narrow head, the title keeps at least its least
//! share of the room, `panel_title_least`, and both are cut); the buttons of its tools pushed to its end with a little
//! space between them, then a short rule and the button that closes the panel, always last. Its
//! ground is the panel's; no rule under it. A button is clear and muted at rest, raised in the
//! color of text under the pointer. Its host notes each button as the piece it plays
//! ([`PanelHead::buttons`]) and says which one the pointer is over.

use super::marks::Words;
use super::toolbar::Tool;
use super::{ButtonState, Event, Look, Mods, Rect, ToolButton, ToolHost};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::numbers::PERMILLE;
use crate::text::{Cut, Style, Text};

/// The head of a panel.
pub struct PanelHead;

/// The title of the head of a panel: its words, whether the panel is the one chosen among its
/// kind (its words then in the accent), and a note after them ([`PanelNote::NONE`] for none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelTitle<'a> {
    /// Its words.
    pub words: &'a str,
    /// Whether the panel is the one chosen among its kind.
    pub chosen: bool,
    /// The note after its words, muted.
    pub note: PanelNote<'a>,
}

impl<'a> PanelTitle<'a> {
    /// A title of `words` alone, not chosen, with no note.
    pub const fn plain(words: &'a str) -> Self {
        Self {
            words,
            chosen: false,
            note: PanelNote::NONE,
        }
    }
}

/// The note after the title of a head: its words, and their width, measured once as it is made
/// (its host keeps it until the language or the look changes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelNote<'a> {
    /// Its words; empty for none.
    words: &'a str,
    /// Their width, in the style of a row.
    width: i64,
}

impl<'a> PanelNote<'a> {
    /// No note.
    pub const NONE: Self = Self {
        words: "",
        width: 0,
    };

    /// The note of `words`, measured with `text`.
    pub fn new(text: &Text, words: &'a str) -> Self {
        Self {
            words,
            width: text.width(Style::Row, words),
        }
    }
}

/// Where the buttons of the tools of a head lie, read one by one from the first: squares of one
/// side, a step apart, on one row.
#[derive(Clone, Copy, Debug)]
pub struct ToolPlaces {
    /// The left of the next one.
    x: i64,
    /// Their top.
    y: i64,
    /// From the left of one to the left of the next.
    step: i64,
    /// Their side.
    side: i64,
    /// How many are left.
    left: i64,
}

impl Iterator for ToolPlaces {
    type Item = Rect;

    fn next(&mut self) -> Option<Rect> {
        if self.left <= 0 {
            return None;
        }
        let place = Rect::new(self.x, self.y, self.side, self.side);
        self.x += self.step;
        self.left -= 1;
        Some(place)
    }
}

impl PanelHead {
    /// The height of a head.
    pub fn height(look: &Look) -> i64 {
        look.panel_head
    }

    /// Where its buttons lie in `rect` for `count` tools: each tool, the rule before the button
    /// that closes (when there are tools), and that button.
    fn places(look: &Look, rect: Rect, count: usize) -> (ToolPlaces, Option<Rect>, Rect) {
        let (side, _) = ToolButton::sizes(look, ToolHost::Header);
        let (_, end) = look.panel_head_inset;
        let (rule_height, rule_margin) = look.panel_head_rule;
        let y = rect.centred_y(side);
        let close = Rect::new(rect.right() - end - side, y, side, side);
        let rule = (count > 0).then(|| {
            Rect::new(
                close.x - rule_margin - look.edge,
                rect.centred_y(rule_height),
                look.edge,
                rule_height,
            )
        });
        let last = rule.map_or(close.x, |rule| rule.x - rule_margin);
        let step = side + look.panel_head_gap;
        let count = i64::try_from(count).unwrap_or(0);
        let first = last - count * step + look.panel_head_gap;
        let tools = ToolPlaces {
            x: first,
            y,
            step,
            side,
            left: count,
        };
        (tools, rule, close)
    }

    /// Where the buttons of the head at `rect` with `count` tools lie: each tool, then the button
    /// that closes.
    pub fn buttons(look: &Look, rect: Rect, count: usize) -> (ToolPlaces, Rect) {
        let (tools, _, close) = Self::places(look, rect, count);
        (tools, close)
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

    /// Draws the head at `rect` of what is no panel and closes not (the centre with no document
    /// open): its title alone, as a panel's.
    pub fn draw_title(canvas: &mut Canvas, (text, look): (&Text, &Look), rect: Rect, title: &str) {
        let (start, end) = look.panel_head_inset;
        let top = text.centred(Style::Title, rect.y, rect.h);
        text.draw_within(
            canvas,
            (rect.x + start, top),
            Style::Title,
            look.text,
            title,
            (rect.w - start - end).max(0),
            Cut::End,
        );
    }

    /// Draws the head at `rect` titled `title`, with `tools`: `lit` the button under the pointer,
    /// a tool by its index or, past them, the button that closes. The title is cut at the room of
    /// its tools; its note takes what its words leave.
    pub fn draw(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (title, tools): (PanelTitle<'_>, &[Tool<'_>]),
        lit: Option<usize>,
    ) {
        // A button lit, as its own state reads a pointer over its middle.
        let state = |index: usize, place: Rect| {
            let mut state = ButtonState::default();
            if lit == Some(index) {
                let _ = state.event(Event::Move(place.middle(), Mods::default()), place);
            }
            state
        };
        let room = Self::title_room(look, rect, tools.len());
        let ink = if title.chosen { look.accent } else { look.text };
        // With a note, the title leaves it what the note needs, never less than its least share
        // of the room: in a narrow head both are cut, neither is lost.
        let note = title.note;
        let title_room = if note.words.is_empty() {
            room.w
        } else {
            let least = room.w * look.panel_title_least / PERMILLE;
            (room.w - look.gap - note.width).max(least)
        };
        let end = Words::write(
            canvas,
            text,
            (room.x, room.y, room.h),
            (Style::Title, ink),
            title.words,
            title_room,
        );
        if !note.words.is_empty() {
            let from = end + look.gap;
            Words::write(
                canvas,
                text,
                (from, room.y, room.h),
                (Style::Row, look.muted),
                note.words,
                (room.right() - from).max(0),
            );
        }
        let (places, rule, close) = Self::places(look, rect, tools.len());
        for (index, (place, tool)) in places.zip(tools).enumerate() {
            let mut state = state(index, place);
            state.set_disabled(tool.disabled);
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
            &state(tools.len(), close),
            (false, false, None),
        );
    }
}

//! The floating list, written once for every list that opens: the menu under a button, the
//! submenu, the list of a field that chooses (a select), the list of a file and of a model under
//! their search, the menu of a right click at the pointer. A line may carry the words of its
//! bubble of help, which the host shows once the pointer rests on it ([`Menu::line_at`]).
//!
//! A list of pictures ([`Lines::pictured`], drawn by [`Menu::draw_pictures`] from the picture of
//! each line, [`Pictures`]: the models) lays each line as a line with a tile, its picture and two
//! lines of words, its name over what it is; a line that cannot be chosen is greyed, its second
//! line saying why. A list whose host keeps the clock of its bar ([`Menu::barred`]) shows a bar of
//! scrolling as a view that scrolls does; the press and the release on that bar are the bar's.
//! The lines are cut at the margin of the list, never over its edge.
//!
//! Lines the height of a control, each with, from its start, a column of ticks, a column of
//! glyphs (each column only in a list where a line uses it), its label, its shortcut at the end,
//! an arrow for a submenu (one level only); titles of groups and rules between them. The line
//! under the pointer or the keys is filled with the accent, its ink in the color on the accent; a
//! line that cannot be played is at 40 % and never lit.
//!
//! The list and its submenu are each a surface of their own ([`super::Surface`]): a list opened
//! under a field is at
//! least as wide as the field, at most as tall as the look allows, opens over it when only the room
//! above holds it, and never covers it while the room allows; a submenu opens at the right of its
//! line, at its left when the room is short. A list shorter than its lines scrolls by the wheel and
//! follows the line the keys light. The arrows move, Right opens a submenu and Left closes it,
//! Enter or Space chooses, Escape or Tab closes; a press away, the wheel away or the loss of the
//! focus closes it. Only a press or a move on the list arms a release: the release of the press
//! that opened it never chooses.

use super::empty::Align;
use super::scroll::Scroller;
use super::surface::{Closes, Side, Surface};
use super::tile::draw_picture_line;
use super::{Event, Intent, Key, Look, Rect, TileSpec, paint};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::text::{Cut, Text};

/// A line of a list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MenuItem<'a> {
    /// Its label.
    pub(crate) label: &'a str,
    /// Its shortcut, drawn at its end; empty for none.
    pub(crate) shortcut: &'a str,
    /// Its glyph, and its tint if any.
    pub(crate) icon: Option<(Icon, Option<Pixel>)>,
    /// Its tick, for a line that turns on and off or one of a choice; `None` for none.
    pub(crate) tick: Option<bool>,
    /// Whether it cannot be played.
    pub(crate) disabled: bool,
    /// What its bubble of help says once the pointer rests on it (what it does, or why it cannot
    /// be played); empty for none.
    pub(crate) tip: &'a str,
    /// The words under its label in a list of pictures: what it is, or why it cannot be played.
    pub(crate) sentence: &'a str,
}

impl<'a> MenuItem<'a> {
    /// A line of `label`, playable, with nothing else.
    pub(crate) const fn new(label: &'a str) -> Self {
        Self {
            label,
            shortcut: "",
            icon: None,
            tick: None,
            disabled: false,
            tip: "",
            sentence: "",
        }
    }
}

/// What a list holds, line after line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MenuEntry<'a> {
    /// A line that plays.
    Item(MenuItem<'a>),
    /// A line that opens a submenu.
    Submenu(MenuItem<'a>, &'a [MenuEntry<'a>]),
    /// A rule between two groups.
    Separator,
}

impl MenuEntry<'_> {
    /// Whether it can be lit.
    fn playable(&self) -> bool {
        match self {
            Self::Item(item) | Self::Submenu(item, _) => !item.disabled,
            Self::Separator => false,
        }
    }

    /// Whether choosing it plays it (not a submenu, not a title).
    fn chooses(&self) -> bool {
        matches!(self, Self::Item(item) if !item.disabled)
    }
}

/// The lines of a list, read one by one: a slice of entries, or the choices of a select, with no
/// list built for them.
pub(crate) trait Lines {
    /// The count of lines.
    fn count(&self) -> usize;
    /// The line at `index`.
    fn entry(&self, index: usize) -> MenuEntry<'_>;
    /// Whether every line is a plain item, with neither tick, glyph nor submenu: each then lies
    /// the height of a control, and the list reads only the lines in view.
    fn plain(&self) -> bool {
        false
    }
    /// Whether every line is an item drawn with a picture and two lines of words (its picture
    /// from [`Pictures`], its label, its sentence): each then lies the height of a line with a
    /// tile, with no gap between them, and the list reads only the lines in view.
    fn pictured(&self) -> bool {
        false
    }
}

/// The lines of a list of pictures: each has its picture (the glyph of its kind and its tint).
pub(crate) trait Pictures: Lines {
    /// The line at `index` and its picture, read together; none past the lines.
    fn picture_line(&self, index: usize) -> Option<(MenuItem<'_>, (Icon, Pixel))>;
}

/// Whether every line of `lines` lies at the same height: only the lines in view are read.
fn even<L: Lines + ?Sized>(lines: &L) -> bool {
    lines.plain() || lines.pictured()
}

/// The height of a line of an even list of `lines` and the gap after it.
fn even_pitch<L: Lines + ?Sized>(look: &Look, lines: &L) -> (i64, i64) {
    if lines.pictured() {
        (look.tile_row, 0)
    } else {
        (look.control, look.menu_gap)
    }
}

impl Lines for [MenuEntry<'_>] {
    fn count(&self) -> usize {
        self.len()
    }

    fn entry(&self, index: usize) -> MenuEntry<'_> {
        self[index]
    }
}

impl<const N: usize> Lines for [MenuEntry<'_>; N] {
    fn count(&self) -> usize {
        N
    }

    fn entry(&self, index: usize) -> MenuEntry<'_> {
        self[index]
    }
}

/// The choices of a select: its options, the one chosen ticked.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Choices<'a> {
    /// The options.
    pub(crate) options: &'a [&'a str],
    /// The option chosen.
    pub(crate) chosen: usize,
}

impl Lines for Choices<'_> {
    fn count(&self) -> usize {
        self.options.len()
    }

    fn entry(&self, index: usize) -> MenuEntry<'_> {
        MenuEntry::Item(MenuItem {
            tick: Some(index == self.chosen),
            ..MenuItem::new(self.options[index])
        })
    }
}

/// Where a list opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Anchor {
    /// Under a field (a select): at least as wide, over it when the room below is short.
    Under(Rect),
    /// At the right of a control (a tool of a bar in a column), at its left when the room is
    /// short.
    Beside(Rect),
    /// Under the point of a right click, its top left there; turned to the other side of the
    /// point at an edge of the screen.
    At((i64, i64)),
}

/// Which surface of a menu: its list, or the submenu open from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Level {
    /// The list.
    List,
    /// The submenu open.
    Sub,
}

/// The state of a list, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Menu {
    /// Where it opens, if it is open.
    anchor: Option<Anchor>,
    /// The line lit.
    lit: Option<usize>,
    /// The submenu open (the index of its line) and its line lit.
    sub: Option<(usize, Option<usize>)>,
    /// Whether the keys are in the submenu.
    in_sub: bool,
    /// How far the list is scrolled, in pixels from its top, and its bar.
    scroll: Scroller,
    /// Whether it shows its bar of scrolling: its host gives it the clock that hides the bar.
    barred: bool,
    /// Whether the keys moved the line lit since the list last scrolled: it is kept in view.
    follow: bool,
    /// Whether the pointer went down or moved on the list since it opened: only then does a
    /// release choose.
    armed: bool,
    /// The lines its surface showed at once when it last took an event there: what Page Up and
    /// Page Down move by (0 before: they go to the first or the last line).
    page: usize,
    /// The time that passed, as the caller last gave it (`Tick`), in milliseconds.
    clock: u64,
    /// The submenu the pointer resting on a line asks (the index of its line, or none for a plain
    /// line, which closes the one open), and the instant of the clock it opens at: a sweep down
    /// the list opens nothing on its way, and the pointer cuts across a neighbour on its way into
    /// the submenu open.
    wanted: Option<(Option<usize>, u64)>,
}

/// A list where it lies, how far it is scrolled, and the height of its lines with their margins.
#[derive(Clone, Copy, Debug)]
struct View {
    rect: Rect,
    offset: i64,
    content: i64,
}

impl View {
    /// Where its lines are seen: within its margin down its length. A line scrolled past it is
    /// cut there, neither drawn over the edge of the list nor found under the pointer: the one
    /// bound of the drawing, the press and the move.
    fn shown(&self, look: &Look) -> Rect {
        let pad = look.menu_padding;
        Rect::new(
            self.rect.x,
            self.rect.y + pad,
            self.rect.w,
            (self.rect.h - 2 * pad).max(0),
        )
    }

    /// A list at `rect` that does not scroll (a submenu).
    const fn still(rect: Rect) -> Self {
        Self {
            rect,
            offset: 0,
            content: rect.h,
        }
    }
}

/// Fixed (sign): the mark at the end of a line that opens a submenu, a sign of the type, not a
/// glyph.
const SUBMENU_MARK: &str = "\u{203a}";

/// The height of an entry: a control, or a rule and its margins.
fn entry_height(look: &Look, entry: &MenuEntry<'_>) -> i64 {
    match entry {
        MenuEntry::Separator => 2 * look.menu_padding + look.edge,
        _ => look.control,
    }
}

/// The columns a list shows: of ticks, of glyphs, of arrows.
#[derive(Clone, Copy, Debug)]
struct Columns {
    ticks: bool,
    glyphs: bool,
    arrows: bool,
}

/// The columns the lines of `lines` use: none in an even list, which is not read for them.
fn columns<L: Lines + ?Sized>(lines: &L) -> Columns {
    let mut columns = Columns {
        ticks: false,
        glyphs: false,
        arrows: false,
    };
    if even(lines) {
        return columns;
    }
    for index in 0..lines.count() {
        let entry = lines.entry(index);
        if let MenuEntry::Item(item) | MenuEntry::Submenu(item, _) = entry {
            columns.ticks |= item.tick.is_some();
            columns.glyphs |= item.icon.is_some();
            columns.arrows |= matches!(entry, MenuEntry::Submenu(..));
        }
    }
    columns
}

/// The size of a list of `lines` laid whole: its width and its height.
fn natural<L: Lines + ?Sized>(text: &Text, look: &Look, lines: &L) -> (i64, i64) {
    let columns = columns(lines);
    let style = look.menu_style;
    let mut widest = 0;
    let mut height = 2 * look.menu_padding;
    for index in 0..lines.count() {
        let entry = lines.entry(index);
        let width = match entry {
            MenuEntry::Item(item) | MenuEntry::Submenu(item, _) => {
                let shortcut = if item.shortcut.is_empty() {
                    0
                } else {
                    look.menu_shortcut_gap + text.width(look.menu_shortcut_style, item.shortcut)
                };
                text.width(style, item.label) + shortcut
            }
            MenuEntry::Separator => 0,
        };
        widest = widest.max(width);
        let gap = if index > 0 { look.menu_gap } else { 0 };
        height += entry_height(look, &entry) + gap;
    }
    let column = look.glyph_row + look.gap;
    let shown = i64::from(columns.ticks) + i64::from(columns.glyphs) + i64::from(columns.arrows);
    let width =
        widest + shown * column + 2 * look.field_padding + look.menu_padding + look.scroll_room;
    (width, height)
}

/// The surface of a list `size` large (its width at least the least of a menu), hanging from
/// `anchor` at `side` with `gap`: it keeps the keys in the window that opens it, scrolls down to
/// one line, and closes at everything.
fn list_surface(look: &Look, (anchor, side, gap): (Rect, Side, i64), size: (i64, i64)) -> Surface {
    let width = size.0.max(look.menu_min_width);
    let one_line = look.control + 2 * look.menu_padding;
    Surface {
        anchor,
        side,
        align: Align::Start,
        gap,
        size: (width, size.1),
        least: (width, size.1.min(one_line)),
        pointer_through: false,
        closes: Closes::ALL,
    }
}

/// The entries of a list of `lines` at `menu` scrolled by `offset`, from the top, each with its
/// index and its rectangle: each entry read once.
fn rows<'l, L: Lines + ?Sized>(
    look: &Look,
    lines: &'l L,
    (menu, offset): (Rect, i64),
) -> impl Iterator<Item = (usize, MenuEntry<'l>, Rect)> {
    let (x, w) = line_span(look, menu);
    let (pitch, gap) = even_pitch(look, lines);
    // Every line of an even list is a line of the pitch: none is measured.
    let uniform = even(lines);
    let mut y = menu.y + look.menu_padding - offset;
    (0..lines.count()).map(move |index| {
        let entry = lines.entry(index);
        let height = if uniform {
            pitch
        } else {
            entry_height(look, &entry)
        };
        let row = Rect::new(x, y, w, height);
        y += height + gap;
        (index, entry, row)
    })
}

/// Where the lines of a list at `menu` lie across: their start and their width, the room at its
/// end kept for the bar of scrolling laid over it.
fn line_span(look: &Look, menu: Rect) -> (i64, i64) {
    (
        menu.x + look.menu_padding,
        menu.w - look.menu_padding - look.scroll_room,
    )
}

/// The places of the lines of an even list of `lines` seen at `view`, each its index and its
/// rectangle: no line is read.
fn seen_even<L: Lines + ?Sized>(
    look: &Look,
    lines: &L,
    view: View,
) -> impl Iterator<Item = (usize, Rect)> {
    let (pitch, gap) = even_pitch(look, lines);
    let above = (view.offset - look.menu_padding).max(0) / (pitch + gap).max(1);
    let first = usize::try_from(above).unwrap_or(0).min(lines.count());
    let (x, w) = line_span(look, view.rect);
    let top = view.rect.y - view.offset;
    let shown = view.shown(look);
    (first..lines.count())
        .map(move |index| {
            let y = top + even_top(look, (pitch, gap), index);
            (index, Rect::new(x, y, w, pitch))
        })
        .take_while(move |(_, row)| row.y < shown.bottom())
        .filter(move |(_, row)| row.bottom() > shown.y)
}

/// The top of the line `index` of an even list whose lines are `pitch` high with `gap` after
/// each, from the top of the list, its margin counted.
fn even_top(look: &Look, (pitch, gap): (i64, i64), index: usize) -> i64 {
    look.menu_padding + i64::try_from(index).unwrap_or(i64::MAX) * (pitch + gap)
}

/// The lines of an even list of `lines` a list at `frame` shows at once, one at least.
fn lines_in<L: Lines + ?Sized>(look: &Look, lines: &L, frame: Rect) -> usize {
    let (pitch, gap) = even_pitch(look, lines);
    let room = frame.h - 2 * look.menu_padding + gap;
    usize::try_from(room / (pitch + gap).max(1))
        .unwrap_or(0)
        .max(1)
}

/// The entries of a list of `lines` seen at `view`, each with its index and its rectangle: in an
/// even list, only those in view are read.
fn seen<'l, L: Lines + ?Sized>(
    look: &Look,
    lines: &'l L,
    view: View,
) -> impl Iterator<Item = (usize, MenuEntry<'l>, Rect)> {
    let even = even(lines);
    let placed = even
        .then(|| seen_even(look, lines, view))
        .into_iter()
        .flatten()
        .map(|(index, row)| (index, lines.entry(index), row));
    let shown = view.shown(look);
    let measured = (!even)
        .then(|| {
            rows(look, lines, (view.rect, view.offset))
                .take_while(move |(.., row)| row.y < shown.bottom())
                .filter(move |(.., row)| row.bottom() > shown.y)
        })
        .into_iter()
        .flatten();
    placed.chain(measured)
}

/// The line of an even list of `lines` ([`even`]) seen at `view` under `point`, its index and its
/// rectangle, found from where the point lies: no line is read. None in a gap between two lines.
fn even_line_at<L: Lines + ?Sized>(
    look: &Look,
    lines: &L,
    view: View,
    point: (f32, f32),
) -> Option<(usize, Rect)> {
    let (pitch, gap) = even_pitch(look, lines);
    let top = view.rect.y - view.offset;
    let below = point.1.floor() as i64 - top - look.menu_padding;
    if below < 0 {
        return None;
    }
    let index = usize::try_from(below / (pitch + gap).max(1)).ok()?;
    let (x, w) = line_span(look, view.rect);
    let row = Rect::new(x, top + even_top(look, (pitch, gap), index), w, pitch);
    (index < lines.count() && row.contains(point)).then_some((index, row))
}

/// The entry of a list of `lines` seen at `view` under `point`, its index and its rectangle: only
/// where the lines are seen ([`View::shown`]), never in the margin a line scrolls under. In an
/// even list, only that entry is read.
fn line_at<'l, L: Lines + ?Sized>(
    look: &Look,
    lines: &'l L,
    view: View,
    point: (f32, f32),
) -> Option<(usize, MenuEntry<'l>, Rect)> {
    if !view.shown(look).contains(point) {
        return None;
    }
    if even(lines) {
        return even_line_at(look, lines, view, point)
            .map(|(index, row)| (index, lines.entry(index), row));
    }
    seen(look, lines, view).find(|(.., row)| row.contains(point))
}

/// The entry of a list of `lines` seen at `view` under `point`, and its index ([`line_at`]).
fn entry_at<'l, L: Lines + ?Sized>(
    look: &Look,
    lines: &'l L,
    view: View,
    point: (f32, f32),
) -> Option<(usize, MenuEntry<'l>)> {
    line_at(look, lines, view, point).map(|(index, entry, _)| (index, entry))
}

/// The next playable entry of `lines` after `from` (before it when not `down`), turning round.
fn step<L: Lines + ?Sized>(lines: &L, from: Option<usize>, down: bool) -> Option<usize> {
    let count = lines.count();
    if count == 0 {
        return None;
    }
    let start = from.unwrap_or(if down { count - 1 } else { 0 });
    (1..=count)
        .map(|offset| {
            if down {
                (start + offset) % count
            } else {
                (start + count - offset % count) % count
            }
        })
        .find(|index| lines.entry(*index).playable())
}

/// What the pointer looks like over `entry`: the hand over a line, not allowed over a line that
/// cannot be played, the arrow over a title, a rule or nothing.
fn cursor_of(entry: Option<MenuEntry<'_>>) -> super::Cursor {
    match entry {
        Some(MenuEntry::Item(item) | MenuEntry::Submenu(item, _)) => {
            super::Cursor::hand(item.disabled)
        }
        _ => super::Cursor::Default,
    }
}

impl Menu {
    /// What the pointer looks like at `point` of the surface of `level`, `size` large, for the
    /// list of `lines`: the hand over a line, not allowed over a line greyed.
    pub(crate) fn cursor_at<L: Lines + ?Sized>(
        &self,
        (level, look): (Level, &Look),
        lines: &L,
        (size, point): ((i64, i64), (f32, f32)),
    ) -> super::Cursor {
        let frame = Rect::new(0, 0, size.0, size.1);
        let entry = match level {
            Level::List => {
                entry_at(look, lines, self.view(look, lines, frame), point).map(|(_, entry)| entry)
            }
            Level::Sub => self.sub_items(lines).and_then(|(_, _, items)| {
                entry_at(look, items, View::still(frame), point).map(|(_, entry)| entry)
            }),
        };
        cursor_of(entry)
    }

    /// What the pointer looks like at `point` for the list of `lines` lying at `frame` of a
    /// surface that holds more than it (a search over it), in the pixels of that surface.
    pub(crate) fn cursor_framed<L: Lines + ?Sized>(
        &self,
        look: &Look,
        lines: &L,
        (frame, point): (Rect, (f32, f32)),
    ) -> super::Cursor {
        let view = self.view(look, lines, frame);
        cursor_of(entry_at(look, lines, view, point).map(|(_, entry)| entry))
    }

    /// Its lines changed (a search typed over it): nothing lit, scrolled back to its top.
    pub(crate) fn back_to_top(&mut self) {
        self.lit = None;
        self.follow = false;
        self.sub = None;
        self.wanted = None;
        self.in_sub = false;
        self.scroll.offset = 0;
    }

    /// A list that shows its bar of scrolling: its host gives it the clock that hides the bar a
    /// moment after a scroll ([`Self::lingers`], `Event::Tick`).
    pub(crate) fn barred() -> Self {
        Self {
            barred: true,
            ..Self::default()
        }
    }

    /// Whether its bar still shows a moment after a scroll: its host then gives it the clock.
    pub(crate) fn lingers(&self) -> bool {
        self.barred && self.scroll.lingers()
    }

    /// The same list closed, keeping what outlives an opening: the lines a page moves by, the
    /// clock, whether it shows a bar.
    fn reset(&self) -> Self {
        Self {
            page: self.page,
            clock: self.clock,
            barred: self.barred,
            ..Self::default()
        }
    }

    /// Opens the list under the field at `field`, the line `lit` lit (the choice of a select).
    pub(crate) fn open_under(&mut self, field: Rect, lit: Option<usize>) {
        *self = Self {
            anchor: Some(Anchor::Under(field)),
            lit,
            follow: lit.is_some(),
            ..self.reset()
        };
    }

    /// Opens the list at the right of the control at `control`, nothing lit.
    pub(crate) fn open_beside(&mut self, control: Rect) {
        *self = Self {
            anchor: Some(Anchor::Beside(control)),
            ..self.reset()
        };
    }

    /// Opens the list under `point` (a right click), nothing lit.
    pub(crate) fn open_at(&mut self, point: (i64, i64)) {
        *self = Self {
            anchor: Some(Anchor::At(point)),
            ..self.reset()
        };
    }

    /// The line of the list of `lines` under `point` of its surface, `size` large, and where it
    /// lies there: a greyed line too, whose bubble says why it cannot be played. `None` over a
    /// rule, a margin, or off the list.
    pub(crate) fn line_at<L: Lines + ?Sized>(
        &self,
        look: &Look,
        lines: &L,
        (size, point): ((i64, i64), (f32, f32)),
    ) -> Option<(usize, Rect)> {
        let view = self.view(look, lines, Rect::new(0, 0, size.0, size.1));
        line_at(look, lines, view, point)
            .filter(|(_, entry, _)| !matches!(entry, MenuEntry::Separator))
            .map(|(index, _, row)| (index, row))
    }

    /// Where the line `index` of the list of `lines` lies in its surface, `size` large, if it is
    /// seen there (the self-test points at it).
    pub(crate) fn line_rect<L: Lines + ?Sized>(
        &self,
        look: &Look,
        lines: &L,
        (size, index): ((i64, i64), usize),
    ) -> Option<Rect> {
        self.framed_line_rect(look, lines, (Rect::new(0, 0, size.0, size.1), index))
    }

    /// Where the line `index` of the list of `lines` lying at `frame` of a surface that holds more
    /// than it (a search over it) lies, in the pixels of that surface, if it is seen there.
    pub(crate) fn framed_line_rect<L: Lines + ?Sized>(
        &self,
        look: &Look,
        lines: &L,
        (frame, index): (Rect, usize),
    ) -> Option<Rect> {
        let view = self.view(look, lines, frame);
        seen(look, lines, view)
            .find(|(at, ..)| *at == index)
            .map(|(.., row)| row)
    }

    /// Whether it is open.
    pub(crate) fn is_open(&self) -> bool {
        self.anchor.is_some()
    }

    /// What it hangs from, if it is open, in the pixels of the window that opened it: the field or
    /// the control, or the point of a right click.
    pub(crate) fn anchor_rect(&self) -> Option<Rect> {
        self.anchor.map(|anchor| match anchor {
            Anchor::Under(rect) | Anchor::Beside(rect) => rect,
            Anchor::At((x, y)) => Rect::new(x, y, 0, 0),
        })
    }

    /// What the list of `lines` opens over the content, if it is open: its anchor in the pixels of
    /// the window that opened it.
    pub(crate) fn surface<L: Lines + ?Sized>(
        &self,
        (text, look): (&Text, &Look),
        lines: &L,
    ) -> Option<Surface> {
        let anchor = self.anchor?;
        let (width, height) = natural(text, look, lines);
        Some(match anchor {
            Anchor::Under(field) => list_surface(
                look,
                (field, Side::Below, look.menu_gap),
                (width.max(field.w), height.min(look.menu_most)),
            ),
            Anchor::Beside(control) => list_surface(
                look,
                (control, Side::Right, look.menu_gap),
                (width, height.min(look.menu_most)),
            ),
            Anchor::At((x, y)) => list_surface(
                look,
                (Rect::new(x, y, 0, 0), Side::Below, 0),
                (width, height.min(look.menu_most)),
            ),
        })
    }

    /// What the submenu open opens, the list of `lines` lying at `list` (where its surface was
    /// placed, in the pixels of the window that opened it): at the right of its line.
    pub(crate) fn sub_surface<L: Lines + ?Sized>(
        &self,
        (text, look): (&Text, &Look),
        lines: &L,
        list: Rect,
    ) -> Option<Surface> {
        let (line, _) = self.sub?;
        let view = self.view(look, lines, list);
        let (_, MenuEntry::Submenu(_, items), row) =
            rows(look, lines, (view.rect, view.offset)).nth(line)?
        else {
            return None;
        };
        // As the web editor hangs it: its top at the top of its line, two points past the line's
        // right end, over the margin of the list.
        Some(list_surface(
            look,
            (row, Side::Right, look.menu_gap),
            natural(text, look, items),
        ))
    }

    /// The submenu open: its line, its line lit, its entries.
    fn sub_items<'e, L: Lines + ?Sized>(
        &self,
        lines: &'e L,
    ) -> Option<(usize, Option<usize>, &'e [MenuEntry<'e>])> {
        let (line, lit) = self.sub?;
        if line >= lines.count() {
            return None;
        }
        match lines.entry(line) {
            MenuEntry::Submenu(_, items) => Some((line, lit, items)),
            _ => None,
        }
    }

    /// The list of `lines` at `rect`: how far it is scrolled, kept within its lines, and following
    /// the line lit when the keys moved it.
    fn view<L: Lines + ?Sized>(&self, look: &Look, lines: &L, rect: Rect) -> View {
        let pad = look.menu_padding;
        let mut content = 2 * pad;
        let mut lit_span = None;
        if even(lines) {
            // Each line of the same height: no line is read.
            let pitch = even_pitch(look, lines);
            if let Some(last) = lines.count().checked_sub(1) {
                content = even_top(look, pitch, last) + pitch.0 + pad;
            }
            lit_span = self
                .lit
                .filter(|_| self.follow)
                .map(|lit| even_top(look, pitch, lit))
                .map(|top| (top - pad, top + pitch.0 + pad));
        } else {
            for (index, _, row) in rows(look, lines, (Rect::new(0, 0, 0, 0), 0)) {
                if self.follow && self.lit == Some(index) {
                    lit_span = Some((row.y - pad, row.bottom() + pad));
                }
                content = row.bottom() + pad;
            }
        }
        let most = (content - rect.h).max(0);
        let mut offset = self.scroll.offset.clamp(0, most);
        if let Some((top, bottom)) = lit_span {
            if top < offset {
                offset = top;
            } else if bottom > offset + rect.h {
                offset = bottom - rect.h;
            }
        }
        View {
            rect,
            offset: offset.clamp(0, most),
            content,
        }
    }

    /// Takes the clock or an event of the pointer for the bar of the list seen at `view`: whether
    /// the bar took it (the wheel scrolled the list, its thumb moved or is held, a press went down
    /// on it, or the release of that press). A list without its bar takes the wheel only.
    fn scroll_event(&mut self, event: Event<'_>, look: &Look, view: View) -> bool {
        // From where the list is seen: the keys may have moved it to follow the line lit, and a
        // move that lights a line stops the following, with or without a bar.
        self.scroll.offset = view.offset;
        if !self.barred && !matches!(event, Event::Wheel(..)) {
            return false;
        }
        let taken = self.scroll.event(event, look, view.rect, view.content);
        if taken {
            self.follow = false;
        }
        taken
    }

    /// Takes the event of the pointer `event` for the list seen at `list` and the submenu at
    /// `sub` (where each lies, in the pixels of the event; `None` for what is not there).
    fn pointer<L: Lines + ?Sized>(
        &mut self,
        event: Event<'_>,
        look: &Look,
        lines: &L,
        (list, sub): (Option<View>, Option<(Rect, &[MenuEntry<'_>])>),
    ) -> Intent {
        let sub_view = sub.map(|(rect, items)| (View::still(rect), items));
        let in_list = |point| list.is_some_and(|view| view.rect.contains(point));
        let in_sub = |point| sub.is_some_and(|(rect, _)| rect.contains(point));
        if let Some(view) = list
            && self.scroll_event(event, look, view)
        {
            // The list scrolled under the pointer: no submenu stays open off its line.
            if matches!(event, Event::Wheel(..)) {
                self.sub = None;
                self.wanted = None;
                self.in_sub = false;
            }
            return Intent::None;
        }
        match event {
            Event::Move(point, _) => {
                if let Some((view, items)) = sub_view
                    && view.rect.contains(point)
                {
                    self.armed = true;
                    // Into the submenu open: what waited loses its turn.
                    self.wanted = None;
                    if let Some((line, _)) = self.sub {
                        let lit = entry_at(look, items, view, point)
                            .filter(|(_, entry)| entry.playable())
                            .map(|(index, _)| index);
                        self.sub = Some((line, lit));
                        self.in_sub = true;
                    }
                    return Intent::None;
                }
                if let Some(view) = list
                    && view.rect.contains(point)
                {
                    self.armed = true;
                    if let Some((lit, entry)) =
                        entry_at(look, lines, view, point).filter(|(_, entry)| entry.playable())
                    {
                        self.lit = Some(lit);
                        self.follow = false;
                        self.in_sub = false;
                        let asked = matches!(entry, MenuEntry::Submenu(..)).then_some(lit);
                        self.ask_sub(asked, look);
                    }
                }
                Intent::None
            }
            Event::Down(point, _) | Event::Secondary(point, _) => {
                // A press on a line that opens a submenu opens it at once.
                if let Some((line, MenuEntry::Submenu(..))) = list
                    .and_then(|view| entry_at(look, lines, view, point))
                    .filter(|(_, entry)| entry.playable())
                {
                    self.wanted = None;
                    self.sub = Some((line, None));
                }
                if in_list(point) || in_sub(point) {
                    self.armed = true;
                    Intent::None
                } else {
                    self.close()
                }
            }
            Event::Up(point, _) => {
                if !self.armed {
                    return Intent::None;
                }
                if let Some((view, items)) = sub_view
                    && view.rect.contains(point)
                {
                    let Some((line, _)) = self.sub else {
                        return Intent::None;
                    };
                    return match entry_at(look, items, view, point) {
                        Some((index, entry)) if entry.chooses() => {
                            self.close();
                            Intent::ChosenIn(line, index)
                        }
                        _ => Intent::None,
                    };
                }
                match list.and_then(|view| entry_at(look, lines, view, point)) {
                    Some((index, entry)) if entry.chooses() => {
                        self.close();
                        Intent::Chosen(index)
                    }
                    _ => Intent::None,
                }
            }
            // The wheel on the list at an end of it moves nothing and keeps it open.
            Event::Wheel(point, _) => {
                if in_list(point) || in_sub(point) {
                    Intent::None
                } else {
                    self.close()
                }
            }
            _ => Intent::None,
        }
    }

    /// Takes `event` of the window that opened the list of `lines` (the list lies in a surface of
    /// its own): the keys go to the list; a press or the wheel there, or the loss of the focus,
    /// close it.
    pub(crate) fn event_opener<L: Lines + ?Sized>(
        &mut self,
        event: Event<'_>,
        lines: &L,
    ) -> Intent {
        match event {
            Event::Key(key, _) => self.key(key, lines),
            Event::Down(..) | Event::Secondary(..) | Event::Wheel(..) | Event::FocusLost => {
                self.close()
            }
            _ => Intent::None,
        }
    }

    /// Takes `event`, in the pixels of the surface of `level` (`size` large), for the list of
    /// `lines`.
    pub(crate) fn event_surface<L: Lines + ?Sized>(
        &mut self,
        (level, event): (Level, Event<'_>),
        look: &Look,
        lines: &L,
        size: (i64, i64),
    ) -> Intent {
        let frame = Rect::new(0, 0, size.0, size.1);
        if level == Level::List {
            self.page = lines_in(look, lines, frame);
        }
        match event {
            Event::Key(key, _) => self.key(key, lines),
            Event::FocusLost => self.close(),
            Event::Tick(now) => {
                self.ticked(now);
                Intent::None
            }
            _ if event.is_pointer() => match level {
                Level::List => {
                    let list = self.view(look, lines, frame);
                    self.pointer(event, look, lines, (Some(list), None))
                }
                Level::Sub => {
                    let sub = self.sub_items(lines).map(|(_, _, items)| (frame, items));
                    self.pointer(event, look, lines, (None, sub))
                }
            },
            _ => Intent::None,
        }
    }

    /// Takes the clock or the event of the pointer `event` for the list lying at `frame` of a
    /// surface that holds more than it (a search over it), in the pixels of that surface.
    pub(crate) fn event_framed<L: Lines + ?Sized>(
        &mut self,
        event: Event<'_>,
        look: &Look,
        lines: &L,
        frame: Rect,
    ) -> Intent {
        if let Event::Tick(now) = event {
            self.ticked(now);
            return Intent::None;
        }
        self.fit_page(look, lines, frame);
        let list = self.view(look, lines, frame);
        self.pointer(event, look, lines, (Some(list), None))
    }

    /// Measures the lines of `lines` the list lying at `frame` shows at once, what Page Up and
    /// Page Down move by: before a key, which no pointer measured.
    pub(crate) fn fit_page<L: Lines + ?Sized>(&mut self, look: &Look, lines: &L, frame: Rect) {
        self.page = lines_in(look, lines, frame);
    }

    /// Draws the lines of `lines` in view at `frame` of a surface that holds more than the list.
    /// A list of pictures is drawn by [`Self::draw_pictures`]: here its lines would show their
    /// words without their pictures.
    pub(crate) fn draw_framed<L: Lines + ?Sized>(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        lines: &L,
        frame: Rect,
    ) {
        let view = self.view(look, lines, frame);
        draw_list(canvas, (text, look), lines, view, self.lit);
        self.draw_bar(canvas, look, view);
    }

    /// Draws the lines of the list of pictures `lines` in view at `frame` of a surface that holds
    /// more than the list, each with its picture.
    pub(crate) fn draw_pictures<L: Pictures + ?Sized>(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        lines: &L,
        frame: Rect,
    ) {
        let view = self.view(look, lines, frame);
        let before = paint::clip(canvas, view.shown(look));
        // Each line read once: its words and its picture together.
        for (index, row) in seen_even(look, lines, view) {
            if let Some((item, kind)) = lines.picture_line(index) {
                let lit = self.lit == Some(index);
                draw_pictured(canvas, (text, look), (row, kind, lit), &item);
            }
        }
        canvas.restore(before);
        self.draw_bar(canvas, look, view);
    }

    /// Draws the bar of the list seen at `view`, if it shows one.
    fn draw_bar(&self, canvas: &mut Canvas, look: &Look, view: View) {
        if self.barred {
            let mut bar = self.scroll;
            bar.offset = view.offset;
            bar.draw(canvas, look, view.rect, view.content);
        }
    }

    /// The pointer rests on a line asking the submenu `asked` (none for a plain line): it opens
    /// once the pointer has rested there [`Look::submenu_delay`]; nothing waits for the one
    /// already open, and a line already waited for keeps its instant.
    fn ask_sub(&mut self, asked: Option<usize>, look: &Look) {
        if self.sub.map(|(line, _)| line) == asked {
            self.wanted = None;
        } else if self.wanted.map(|(line, _)| line) != Some(asked) {
            self.wanted = Some((asked, self.clock.saturating_add(look.submenu_delay)));
        }
    }

    /// The time that passed is `now`: the submenu waited for opens when its instant came.
    pub(super) fn ticked(&mut self, now: u64) {
        self.clock = now;
        self.scroll.tick(now);
        if let Some((asked, due)) = self.wanted
            && due <= now
        {
            self.wanted = None;
            self.sub = asked.map(|line| (line, None));
        }
    }

    /// The instant of the clock a submenu waited for opens at, if one waits.
    pub(crate) fn due(&self) -> Option<u64> {
        self.wanted.map(|(_, due)| due)
    }

    /// Takes `key`, in the submenu when the keys are there.
    fn key<L: Lines + ?Sized>(&mut self, key: Key, lines: &L) -> Intent {
        // The keys take over from the pointer: what waited loses its turn.
        self.wanted = None;
        if self.in_sub
            && let Some((line, lit, items)) = self.sub_items(lines)
        {
            return match key {
                Key::Up | Key::Down => {
                    self.sub = Some((line, step(items, lit, key == Key::Down)));
                    Intent::None
                }
                Key::Left | Key::Escape => {
                    self.in_sub = false;
                    self.sub = None;
                    Intent::None
                }
                Key::Tab => self.close(),
                Key::Enter | Key::Space => match lit {
                    Some(index) if items[index].chooses() => {
                        self.close();
                        Intent::ChosenIn(line, index)
                    }
                    _ => Intent::None,
                },
                _ => Intent::None,
            };
        }
        match key {
            Key::Up | Key::Down => {
                self.lit = step(lines, self.lit, key == Key::Down);
                self.follow = true;
                self.sub = None;
                Intent::None
            }
            Key::Home | Key::End | Key::PageUp | Key::PageDown => {
                let last = lines.count().saturating_sub(1);
                let page = if self.page == 0 { last } else { self.page };
                let target = match key {
                    Key::Home => 0,
                    Key::End => last,
                    Key::PageUp => self.lit.map_or(0, |lit| lit.saturating_sub(page)),
                    _ => self.lit.map_or(page, |lit| lit + page).min(last),
                };
                // The playable line at the target, else the nearest one toward where it moved.
                let down = matches!(key, Key::Home | Key::PageDown);
                let from = if down {
                    target.checked_sub(1)
                } else {
                    Some(target + 1).filter(|after| *after <= last)
                };
                self.lit = step(lines, from, down).or(self.lit);
                self.follow = true;
                self.sub = None;
                Intent::None
            }
            Key::Right | Key::Enter | Key::Space => {
                let Some(line) = self.lit.filter(|line| *line < lines.count()) else {
                    return Intent::None;
                };
                match lines.entry(line) {
                    MenuEntry::Submenu(_, items) => {
                        self.sub = Some((line, step(items, None, true)));
                        self.in_sub = true;
                        Intent::None
                    }
                    entry if entry.chooses() && key != Key::Right => {
                        self.close();
                        Intent::Chosen(line)
                    }
                    _ => Intent::None,
                }
            }
            Key::Escape | Key::Tab => self.close(),
            _ => Intent::None,
        }
    }

    /// Closes the list, giving [`Intent::Closed`] if it was open.
    pub(crate) fn close(&mut self) -> Intent {
        let was = self.anchor.is_some();
        *self = self.reset();
        if was { Intent::Closed } else { Intent::None }
    }

    /// Draws the surface of `level`, `size` large, from (0, 0) of its own `canvas`, for the list
    /// of `lines` (not a list of pictures: [`Self::draw_pictures`]).
    pub(crate) fn draw_surface<L: Lines + ?Sized>(
        &self,
        (level, canvas): (Level, &mut Canvas),
        (text, look): (&Text, &Look),
        lines: &L,
        size: (i64, i64),
    ) {
        let frame = Rect::new(0, 0, size.0, size.1);
        paint::surface_frame(canvas, look, frame);
        match level {
            Level::List => {
                let view = self.view(look, lines, frame);
                draw_list(canvas, (text, look), lines, view, self.lit);
                self.draw_bar(canvas, look, view);
            }
            Level::Sub => {
                if let Some((_, lit, items)) = self.sub_items(lines) {
                    draw_list(canvas, (text, look), items, View::still(frame), lit);
                }
            }
        }
    }
}

/// Draws the lines of `lines` seen at `view`, the line `lit` lit: only those in view, cut at its
/// margin ([`View::shown`]).
fn draw_list<L: Lines + ?Sized>(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    lines: &L,
    view: View,
    lit: Option<usize>,
) {
    let columns = columns(lines);
    let before = paint::clip(canvas, view.shown(look));
    for (index, entry, row) in seen(look, lines, view) {
        let line = (row, columns);
        draw_entry(canvas, (text, look), line, entry, lit == Some(index));
    }
    canvas.restore(before);
}

/// Draws the entry `entry` of a list at `row` with the `columns` of its list, `lit` or not: a
/// rule, or a line.
fn draw_entry(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    (row, columns): (Rect, Columns),
    entry: MenuEntry<'_>,
    lit: bool,
) {
    match entry {
        MenuEntry::Separator => {
            let (part, whole) = crate::theme::MENU_RULE_SHARE;
            let width = row.w * part / whole.max(1);
            canvas.fill(
                row.x + (row.w - width) / 2,
                row.y + look.menu_padding,
                width,
                look.edge,
                look.border,
            );
        }
        MenuEntry::Item(item) | MenuEntry::Submenu(item, _) => {
            let is_lit = lit && !item.disabled;
            let opens = matches!(entry, MenuEntry::Submenu(..));
            draw_line(canvas, text, look, (row, columns), &item, (is_lit, opens));
        }
    }
}

/// Draws the line `item` of a list of pictures at `row`, its picture `kind`, `lit` or not: its
/// picture, its label over its sentence, on the soft accent when lit; greyed over the ground of
/// the list when it cannot be played.
fn draw_pictured(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    (row, kind, lit): (Rect, (Icon, Pixel), bool),
    item: &MenuItem<'_>,
) {
    let spec = TileSpec {
        kind,
        title: item.label,
        sentence: item.sentence,
    };
    let is_lit = lit && !item.disabled;
    draw_picture_line(canvas, (text, look), row, &spec, is_lit);
    if item.disabled {
        paint::grey(canvas, look, row, look.surface);
    }
}

/// Draws the line `item` at `row` with the `columns` of its list, lit or not, with the arrow of a
/// submenu or not.
fn draw_line(
    canvas: &mut Canvas,
    text: &Text,
    look: &Look,
    (row, columns): (Rect, Columns),
    item: &MenuItem<'_>,
    (is_lit, opens): (bool, bool),
) {
    let style = look.menu_style;
    let column = look.glyph_row + look.gap;
    if is_lit {
        paint::rounded(canvas, row, look.radius_middle, Some(look.accent), None);
    }
    let ink = if is_lit {
        look.accent_content
    } else {
        look.text
    };
    let ink = look.faded(ink, item.disabled);
    let mut x = row.x + look.field_padding;
    let glyph_top = row.y + (row.h - look.glyph_row) / 2;
    if columns.ticks {
        if item.tick == Some(true) {
            let side = look.glyph_small;
            text.icon(
                canvas,
                Icon::Check,
                x + (look.glyph_row - side) / 2,
                row.y + (row.h - side) / 2,
                side,
                ink,
            );
        }
        x += column;
    }
    if columns.glyphs {
        if let Some((icon, tint)) = item.icon {
            let color = match tint {
                Some(tint) if !is_lit => look.faded(tint, item.disabled),
                _ => ink,
            };
            text.icon(canvas, icon, x, glyph_top, look.glyph_row, color);
        }
        x += column;
    }
    let mut end = row.right() - look.field_padding;
    // The shortcut and the arrow of a submenu in the muted ink, in the ink of the line lit.
    let muted_ink = if is_lit {
        ink
    } else {
        look.faded(look.muted, item.disabled)
    };
    // The mark of a submenu is written as a shortcut is, in its small type, at the end of the line.
    if columns.arrows {
        if opens {
            let small = look.menu_shortcut_style;
            let width = text.width(small, SUBMENU_MARK);
            text.draw(
                canvas,
                (end - width, text.centred(small, row.y, row.h)),
                small,
                muted_ink,
                SUBMENU_MARK,
            );
        }
        end -= column;
    }
    let top = text.centred(style, row.y, row.h);
    if !item.shortcut.is_empty() {
        // Smaller than the words of the line.
        let small = look.menu_shortcut_style;
        let width = text.width(small, item.shortcut);
        text.draw(
            canvas,
            (end - width, text.centred(small, row.y, row.h)),
            small,
            muted_ink,
            item.shortcut,
        );
        end -= width + look.menu_shortcut_gap;
    }
    text.draw_within(
        canvas,
        (x, top),
        style,
        ink,
        item.label,
        (end - x).max(0),
        Cut::End,
    );
}

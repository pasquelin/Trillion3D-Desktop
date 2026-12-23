//! The bar of a view that scrolls, drawn over its content at its end edge as the system of the
//! Mac draws it: a rounded thumb, faint at rest, full under the pointer or dragged; nothing when
//! all the content fits. It shows as the computer is set (the host reads it into the look):
//! always, or only while the view scrolls and a moment after, under the pointer, or dragged. The
//! wheel over the view scrolls it; a press on the thumb drags it; a press on the track beside the
//! thumb moves the view a page toward the press, or, where the computer is set so, brings the
//! thumb there.
//!
//! And the lines of one height in a view that scrolls ([`Rows`]), written once for every list,
//! table, tree and grid: which lines are in view (the only ones read and drawn), which is under a
//! point, where one lies, and where to scroll to bring one into view.

use super::pointer::Pointer;
use super::{Event, Intent, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::numbers::{HALF, HALVES};

/// When the bars of scrolling show: the setting of the computer, read by the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollShown {
    /// Always, while the content does not fit.
    Always,
    /// While the view scrolls and for a moment after, under the pointer, or dragged.
    WhileScrolling,
}

/// The state of a bar of scrolling, kept by the caller with the place of its view. Two states are
/// equal when they draw the same: the clock alone moving, the bar neither hidden nor shown by it,
/// changes nothing, so that time passing redraws nothing (see the `PartialEq` below).
#[derive(Clone, Copy, Debug, Default)]
pub struct ScrollBar {
    /// While the thumb is dragged: where it was grabbed, from its top, in pixels.
    grab: Option<f32>,
    /// The pointer over the track.
    track: Pointer,
    /// The clock of the caller at its last tick, in milliseconds.
    clock: u64,
    /// Until when, on that clock, it shows after a scroll where it shows only while scrolling.
    shown_until: u64,
}

/// Where the thumb is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Thumb {
    /// The track it runs in.
    track: Rect,
    /// Its top.
    top: f32,
    /// Its length.
    length: f32,
}

impl PartialEq for ScrollBar {
    /// Equal when they draw the same: the thumb held at the same place, the track lit alike, and
    /// both still showing after a scroll or both past it, whatever their clocks.
    fn eq(&self, other: &Self) -> bool {
        self.grab == other.grab && self.track == other.track && self.lingers() == other.lingers()
    }
}

impl ScrollBar {
    /// Whether it still shows after its last scroll, its thumb let go or its track pressed, on its
    /// clock: the host then arms the hiding of the bars.
    pub fn lingers(&self) -> bool {
        self.clock < self.shown_until
    }

    /// Time passed, to `now` on the clock of the caller: it hides a moment after a scroll where it
    /// shows only while scrolling. Nothing else is needed for it, no place of its view.
    pub fn tick(&mut self, now: u64) {
        self.clock = now;
    }

    /// Whether its thumb is held: the pointer then belongs to the bar, not to the view.
    pub fn holds(&self) -> bool {
        self.grab.is_some()
    }

    /// The thumb of a view at `view` showing `content` pixels from `offset`; `None` when it all
    /// fits.
    fn thumb(look: &Look, view: Rect, content: f64, offset: f64) -> Option<Thumb> {
        let shown = view.h as f64;
        let (_, width, least) = look.scroll_thumb;
        let track = view
            .inset_y(look.scroll_inset)
            .span_x(view.right() - look.scroll_inset - width, width);
        // A view lower than the spaces at the ends of its track has no room for a thumb.
        if content <= shown || track.h <= 0 {
            return None;
        }
        let length = (track.h as f64 * shown / content)
            .max(least as f64)
            .min(track.h as f64);
        let room = track.h as f64 - length;
        let share = (offset / (content - shown)).clamp(0.0, 1.0);
        Some(Thumb {
            track,
            top: (track.y as f64 + room * share) as f32,
            length: length as f32,
        })
    }

    /// `offset` brought within the content of `content` pixels in a view of `height`.
    fn within(offset: f64, content: f64, height: i64) -> f64 {
        offset.clamp(0.0, (content - height as f64).max(0.0))
    }

    /// The place of the view that puts the top of the thumb at `top`.
    fn offset_at(thumb: &Thumb, top: f32, content: f64, view: Rect) -> f64 {
        let room = (thumb.track.h as f32 - thumb.length).max(1.0);
        let share = f64::from(((top - thumb.track.y as f32) / room).clamp(0.0, 1.0));
        share * (content - view.h as f64)
    }

    /// Whether it is drawn, the content not fitting: always, or, where it shows only while
    /// scrolling, under the pointer, dragged, or until a moment after the last scroll.
    fn seen(&self, look: &Look) -> bool {
        look.scroll_shown == ScrollShown::Always
            || self.track.hover()
            || self.grab.is_some()
            || self.lingers()
    }

    /// Takes `event` for the view at `view` showing `content` pixels from `offset`; gives
    /// [`Intent::Scrolled`] with its new place. Time that passes (`Tick`, the clock of the
    /// caller) hides it a moment after a scroll where it shows only while scrolling.
    pub fn event(
        &mut self,
        event: Event<'_>,
        look: &Look,
        view: Rect,
        (content, offset): (f64, f64),
    ) -> Intent {
        if let Event::Tick(now) = event {
            self.tick(now);
            return Intent::None;
        }
        let intent = self.moved(event, look, view, (content, offset));
        if let Intent::Scrolled(_) = intent {
            self.shown_until = self.clock.saturating_add(look.scroll_linger);
        }
        intent
    }

    /// Takes `event` of the pointer for the view at `view` showing `content` pixels from
    /// `offset`.
    fn moved(
        &mut self,
        event: Event<'_>,
        look: &Look,
        view: Rect,
        (content, offset): (f64, f64),
    ) -> Intent {
        let thumb = Self::thumb(look, view, content, offset);
        let scrolled = |place: f64| {
            let place = Self::within(place, content, view.h);
            if place == offset {
                Intent::None
            } else {
                Intent::Scrolled(place)
            }
        };
        match event {
            Event::Wheel(point, down) if view.contains(point) => scrolled(offset + f64::from(down)),
            Event::Down(point, _) => {
                let Some(thumb) = thumb else {
                    return Intent::None;
                };
                if !thumb.track.contains(point) {
                    return Intent::None;
                }
                let on_thumb = point.1 >= thumb.top && point.1 < thumb.top + thumb.length;
                if on_thumb {
                    self.grab = Some(point.1 - thumb.top);
                    Intent::None
                } else if look.track_pages {
                    // A page toward the press, as the computer is set by default.
                    let page = view.h as f64;
                    let toward = if point.1 < thumb.top { -page } else { page };
                    scrolled(offset + toward)
                } else {
                    // The thumb comes under the pointer, centered on it, and is dragged from there.
                    self.grab = Some(thumb.length * HALF);
                    scrolled(Self::offset_at(
                        &thumb,
                        point.1 - thumb.length * HALF,
                        content,
                        view,
                    ))
                }
            }
            Event::Move(point, _) => {
                let track = thumb.map_or_else(Rect::default, |thumb| thumb.track);
                self.track.click(event, track);
                match (self.grab, thumb) {
                    // The pointer gone from the window leaves the thumb where it was dragged to.
                    (Some(grab), Some(thumb)) if !event.is_pointer_gone() => {
                        scrolled(Self::offset_at(&thumb, point.1 - grab, content, view))
                    }
                    _ => Intent::None,
                }
            }
            Event::Up(..) | Event::FocusLost => {
                // A thumb let go stays a moment, as after a scroll.
                if self.grab.take().is_some() && matches!(event, Event::Up(..)) {
                    self.shown_until = self.clock.saturating_add(look.scroll_linger);
                }
                self.track.click(event, Rect::default());
                Intent::None
            }
            _ => Intent::None,
        }
    }

    /// Draws the bar of the view at `view` showing `content` pixels from `offset`, over it.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        look: &Look,
        view: Rect,
        (content, offset): (f64, f64),
    ) {
        let Some(thumb) = Self::thumb(look, view, content, offset) else {
            return;
        };
        if !self.seen(look) {
            return;
        }
        // Under the pointer or held it widens toward the content, its outer edge kept; its ink
        // stays the same.
        let lit = self.track.hover() || self.grab.is_some();
        let (narrow, wide, _) = look.scroll_thumb;
        let width = if lit { wide } else { narrow };
        let rect = Rect::new(
            thumb.track.right() - width,
            thumb.top.round() as i64,
            width,
            thumb.length.round() as i64,
        );
        paint::rounded(canvas, rect, rect.w / HALVES, Some(look.scroll_ink), None);
    }
}

/// Lines one above the other in a view that scrolls: `count` of them, a line every `pitch`
/// pixels, the view scrolled down by `offset` pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rows {
    /// The view.
    pub view: Rect,
    /// The pixels from the top of a line to the top of the next.
    pub pitch: i64,
    /// The count of lines.
    pub count: usize,
    /// The pixels the view is scrolled down.
    pub offset: i64,
}

impl Rows {
    /// The pitch, never under a pixel.
    fn step(&self) -> i64 {
        self.pitch.max(1)
    }

    /// The top of the line `index` from the top of the first, in pixels.
    fn top(&self, index: usize) -> i64 {
        i64::try_from(index)
            .unwrap_or(i64::MAX)
            .saturating_mul(self.step())
    }

    /// The lines in view, wholly or in part: the only ones to read and draw.
    pub fn seen(&self) -> std::ops::Range<usize> {
        let step = self.step();
        let offset = self.offset.max(0);
        let line = |pixels: i64| usize::try_from(pixels / step).unwrap_or(usize::MAX);
        let first = line(offset).min(self.count);
        let end = line(
            offset
                .saturating_add(self.view.h.max(0))
                .saturating_add(step - 1),
        );
        first..end.clamp(first, self.count)
    }

    /// Where the line `index` lies, its height the pitch.
    pub fn place(&self, index: usize) -> Rect {
        let y = self
            .view
            .y
            .saturating_add(self.top(index))
            .saturating_sub(self.offset);
        Rect::new(self.view.x, y, self.view.w, self.step())
    }

    /// The line under `point`, if the point is in the view and a line is there.
    pub fn at(&self, point: (f32, f32)) -> Option<usize> {
        if !self.view.contains(point) {
            return None;
        }
        let down = f64::from(point.1) - self.view.y as f64 + self.offset as f64;
        let line = (down / self.step() as f64).floor();
        (line >= 0.0 && line < self.count as f64).then_some(line as usize)
    }

    /// The height of all the lines.
    pub fn content(&self) -> i64 {
        self.top(self.count)
    }

    /// The same lines from the line `first`, only those that hold whole in the view shown, the last
    /// one at the foot when `first` is past it: a list scrolled by whole lines (a log, a history).
    pub fn whole_from(mut self, first: usize) -> Self {
        self.view.h = self.view.h.max(0) / self.step() * self.step();
        self.offset = self.top(first.min(self.last_first()));
        self
    }

    /// The first line shown at the end of a list scrolled by whole lines: the lines above it are
    /// those it scrolls.
    pub fn last_first(&self) -> usize {
        let held = usize::try_from(self.view.h.max(0) / self.step()).unwrap_or(usize::MAX);
        self.count.saturating_sub(held)
    }

    /// The most pixels the view scrolls down ([`most`]).
    pub fn most(&self) -> i64 {
        most(self.content(), self.view.h)
    }

    /// The offset brought within the content.
    pub fn within(&self) -> i64 {
        bounded(self.offset, self.content(), self.view.h)
    }

    /// The offset that brings the line `index` wholly into view, moving as little as it can.
    pub fn reveal(&self, index: usize) -> i64 {
        let offset = revealed((self.top(index), self.step()), self.offset, self.view.h);
        Self { offset, ..*self }.within()
    }
}

/// The offset of a view `height` high, scrolled by `offset`, that brings wholly into view what
/// lies from `top` (from the top of the content), `size` high, moving as little as it can: the
/// one rule of every list that brings a line into view.
pub fn revealed((top, size): (i64, i64), offset: i64, height: i64) -> i64 {
    if top < offset {
        top
    } else if top.saturating_add(size) > offset.saturating_add(height) {
        top.saturating_add(size) - height
    } else {
        offset
    }
}

#[cfg(test)]
mod tests {
    use super::{Look, Rect, Rows, ScrollBar, Scroller, revealed};
    use crate::widgets::{Event, Intent, Mods};

    #[test]
    fn the_release_of_a_press_on_the_thumb_or_the_track_is_the_bar_s_and_no_other() {
        let look = crate::widgets::test_kit::look(1.0);
        let view = Rect::new(0, 0, 100, 100);
        let content = 1000;
        let Some(thumb) = ScrollBar::thumb(&look, view, content as f64, 0.0) else {
            panic!("a thumb");
        };
        let across = (thumb.track.x + thumb.track.w / 2) as f32;
        let on_thumb = (across, thumb.top + thumb.length / 2.0);
        let on_track = (across, thumb.top + thumb.length + 10.0);
        let on_a_line = (20.0, 50.0);
        for pressed in [on_thumb, on_track] {
            let mut scroller = Scroller::default();
            let mut play = |event| scroller.event(event, &look, view, content);
            assert!(play(Event::Down(pressed, Mods::NONE)), "{pressed:?}");
            assert!(
                play(Event::Up(on_a_line, Mods::NONE)),
                "{pressed:?}: its release"
            );
            // The next press and release, on a line, are the line's.
            assert!(!play(Event::Down(on_a_line, Mods::NONE)));
            assert!(
                !play(Event::Up(on_a_line, Mods::NONE)),
                "{pressed:?}: then no other"
            );
        }
    }

    #[test]
    fn a_bar_is_lit_under_the_pointer_only_and_put_out_as_it_leaves_or_the_window_does() {
        let look = crate::widgets::test_kit::look(1.0);
        let view = Rect::new(0, 0, 100, 100);
        let place = (1000.0, 0.0);
        let mut bar = ScrollBar::default();
        let on_track = ((view.right() - look.scroll_inset - 2) as f32, 10.0);
        let away = (10.0, 10.0);
        let play = |bar: &mut ScrollBar, event| bar.event(event, &look, view, place);
        play(&mut bar, Event::Move(on_track, Mods::NONE));
        assert!(bar.track.hover(), "lit under the pointer");
        play(&mut bar, Event::Move(away, Mods::NONE));
        assert!(!bar.track.hover(), "put out as the pointer leaves");
        play(&mut bar, Event::Move(on_track, Mods::NONE));
        play(&mut bar, Event::FocusLost);
        assert!(
            !bar.track.hover(),
            "put out as the window is no longer active"
        );
    }

    #[test]
    fn the_thumb_is_7_wide_2_from_the_edge_in_the_text_at_35_percent_and_widens_to_11_under_the_pointer()
     {
        // As the web editor's bar laid over the content: a pill of 7, 2 from the edge, the text
        // at 35 %; under the pointer 11, its outer edge kept, its ink the same.
        let look = crate::widgets::test_kit::look(1.0);
        assert_eq!(look.scroll_thumb, (7, 11, 24));
        assert_eq!(look.scroll_inset, 2);
        let mut ink = crate::canvas::rgb(223, 225, 229);
        ink[3] = 89;
        assert_eq!(look.scroll_ink, ink);
        let view = Rect::new(0, 0, 100, 100);
        let place = (1000.0, 0.0);
        let ground = crate::canvas::rgb(25, 26, 28);
        let columns = |bar: &ScrollBar| {
            let mut canvas = crate::widgets::test_kit::canvas(100, 100);
            canvas.fill(0, 0, 100, 100, ground);
            bar.draw(&mut canvas, &look, view, place);
            (0..100)
                .filter(|&x| canvas.pixel(x, 20) != Some(ground))
                .collect::<Vec<i64>>()
        };
        let mut bar = ScrollBar::default();
        assert_eq!(columns(&bar), (91..98).collect::<Vec<i64>>());
        let _ = bar.event(Event::Move((89.0, 10.0), Mods::NONE), &look, view, place);
        assert!(
            bar.track.hover(),
            "the pointer finds it in its widened room"
        );
        assert_eq!(columns(&bar), (87..98).collect::<Vec<i64>>());
    }

    #[test]
    fn a_thumb_dragged_stays_where_it_is_when_the_pointer_leaves_the_window() {
        let look = crate::widgets::test_kit::look(1.0);
        let view = Rect::new(0, 0, 100, 100);
        let on_thumb = ((view.right() - look.scroll_inset - 2) as f32, 4.0);
        let mut bar = ScrollBar::default();
        let mut offset = 0.0;
        for event in [
            Event::Down(on_thumb, Mods::NONE),
            Event::Move((on_thumb.0, 40.0), Mods::NONE),
        ] {
            if let Intent::Scrolled(place) = bar.event(event, &look, view, (1000.0, offset)) {
                offset = place;
            }
        }
        assert!(offset > 0.0, "dragged down");
        let gone = bar.event(
            crate::widgets::pointer_gone(Mods::NONE),
            &look,
            view,
            (1000.0, offset),
        );
        assert_eq!(gone, Intent::None, "the view does not jump to its top");
        assert!(bar.holds(), "still held until the button is up");
        assert!(!bar.track.hover(), "its track no longer lit");
    }

    #[test]
    fn a_press_on_the_track_moves_a_page_toward_it_or_where_the_computer_says_brings_the_thumb() {
        let mut look = crate::widgets::test_kit::look(1.0);
        let view = Rect::new(0, 0, 100, 100);
        let track_x = (view.right() - look.scroll_inset - 2) as f32;
        let press = |look: &Look, y, offset| {
            ScrollBar::default().event(
                Event::Down((track_x, y), Mods::NONE),
                look,
                view,
                (1000.0, offset),
            )
        };
        // The thumb, 24 long, lies at the top: a press under it moves a page down, one above it
        // a page up.
        assert_eq!(press(&look, 80.0, 0.0), Intent::Scrolled(100.0));
        assert_eq!(press(&look, 10.0, 900.0), Intent::Scrolled(800.0));
        look.track_pages = false;
        let Intent::Scrolled(place) = press(&look, 80.0, 0.0) else {
            panic!("the view moves");
        };
        assert!(place > 600.0, "the thumb under the pointer: {place}");
    }

    #[test]
    fn a_bar_pressed_or_dragged_stays_a_moment_after_the_release_then_hides() {
        let mut look = crate::widgets::test_kit::look(1.0);
        look.scroll_shown = super::ScrollShown::WhileScrolling;
        let view = Rect::new(0, 0, 100, 100);
        let x = (view.right() - look.scroll_inset - 2) as f32;
        let away = Event::Move((10.0, 10.0), Mods::NONE);
        let later = 5000;
        let mut offset = 0.0;
        let mut play = |bar: &mut ScrollBar, event| {
            if let Intent::Scrolled(place) = bar.event(event, &look, view, (1000.0, offset)) {
                offset = place;
            }
        };
        // The thumb dragged, then let go once the host gave the clock.
        let mut dragged = ScrollBar::default();
        for event in [
            Event::Tick(0),
            Event::Down((x, 4.0), Mods::NONE),
            Event::Move((x, 40.0), Mods::NONE),
            Event::Tick(later),
            Event::Up((x, 40.0), Mods::NONE),
            away,
        ] {
            play(&mut dragged, event);
        }
        assert!(dragged.seen(&look), "a moment after the release");
        play(&mut dragged, Event::Tick(later + look.scroll_linger));
        assert!(!dragged.seen(&look), "then hidden");
        // The track pressed: a page, then the same.
        let mut pressed = ScrollBar::default();
        for event in [
            Event::Tick(later),
            Event::Down((x, 80.0), Mods::NONE),
            Event::Up((x, 80.0), Mods::NONE),
            away,
        ] {
            play(&mut pressed, event);
        }
        assert!(pressed.seen(&look), "a moment after the page");
        play(&mut pressed, Event::Tick(later + look.scroll_linger));
        assert!(!pressed.seen(&look), "then hidden");
    }

    #[test]
    fn a_view_lower_than_the_ends_of_its_track_has_no_thumb() {
        let look = crate::widgets::test_kit::look(1.0);
        let low = Rect::new(0, 0, 20, 2 * look.scroll_inset);
        assert_eq!(ScrollBar::thumb(&look, low, 1000.0, 0.0), None);
        let high = Rect::new(0, 0, 20, 2 * look.scroll_inset + 1);
        assert!(ScrollBar::thumb(&look, high, 1000.0, 0.0).is_some());
    }

    /// A view scrolled by steps stops at its top and at its end; past its end (its content shrank)
    /// a step down leaves it there; while its end is not known, it goes on. Fault posed: `before`
    /// not read beside `most` → a step down jumps it up to its end.
    #[test]
    fn a_view_scrolls_no_higher_than_its_top_and_no_lower_than_its_end() {
        let mut scroller = Scroller::default();
        assert!(scroller.by(-30, i64::MAX));
        assert_eq!(scroller.offset, 30);
        assert!(!scroller.by(-30, 30), "at its end");
        assert!(!scroller.by(-30, 10), "past its end, it stays");
        assert_eq!(scroller.offset, 30);
        assert!(scroller.by(-30, 40));
        assert_eq!(scroller.offset, 40, "no lower than its end");
        assert!(scroller.by(100, 40));
        assert_eq!(scroller.offset, 0);
        assert!(!scroller.by(10, 40), "at its top");
    }

    /// Lines scrolled whole: only those that hold whole are shown, and the last lies at the foot.
    /// Fault posed: the view not cut to whole lines → a line drawn under the view.
    #[test]
    fn lines_scrolled_whole_show_none_under_their_view() {
        let rows = Rows {
            view: Rect::new(0, 5, 40, 35),
            pitch: 10,
            count: 8,
            offset: 0,
        };
        assert_eq!(rows.last_first(), 5);
        let top = rows.whole_from(0);
        assert_eq!(top.seen(), 0..3);
        assert_eq!(top.place(2), Rect::new(0, 25, 40, 10));
        let end = rows.whole_from(99);
        assert_eq!(end.seen(), 5..8);
        assert_eq!(end.place(5).y, 5);
        let mut low = rows;
        low.view.h = 9;
        assert!(low.whole_from(3).seen().is_empty(), "no line holds");
    }

    #[test]
    fn bringing_a_line_into_view_moves_the_least() {
        // A view 100 high scrolled by 50 shows 50 to 150.
        assert_eq!(revealed((60, 20), 50, 100), 50, "in view: no move");
        assert_eq!(revealed((10, 20), 50, 100), 10, "above: its top at the top");
        assert_eq!(
            revealed((140, 20), 50, 100),
            60,
            "below: its bottom at the bottom"
        );
    }
}

/// The most pixels `content` pixels shown in a view `height` high scroll down: the end of the
/// content at the foot of the view, naught when it fits. **The one writing** of the end of what
/// scrolls.
pub fn most(content: i64, height: i64) -> i64 {
    content.saturating_sub(height).max(0)
}

/// `offset` brought within `content` pixels shown in a view `height` high.
pub fn bounded(offset: i64, content: i64, height: i64) -> i64 {
    offset.clamp(0, most(content, height))
}

/// A view that keeps its own place: the pixels it is scrolled down and its bar, written once for
/// every list that scrolls by itself (a tree, a panel of things to add, a list that floats).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scroller {
    /// The pixels it is scrolled down.
    pub offset: i64,
    /// The place to the fraction of a pixel the wheel left it at (a slow move of a touchpad adds
    /// less than a pixel at a time); `offset` is it rounded, unless set from outside.
    exact: f64,
    /// Its bar.
    bar: ScrollBar,
    /// Whether the press under way went down on the bar (its thumb, or its track beside it).
    pressed: bool,
}

impl Scroller {
    /// Takes `event` for the view at `view` showing `content` pixels: whether the bar took it (the
    /// wheel scrolled it, its thumb moved or is held, a press went down on it, or the release of
    /// that press), when what lies under it must not.
    pub fn event(&mut self, event: Event<'_>, look: &Look, view: Rect, content: i64) -> bool {
        self.offset = bounded(self.offset, content, view.h);
        // The fraction kept, unless the offset was moved from outside (revealed, set back).
        let exact = if self.exact.round() as i64 == self.offset {
            self.exact
        } else {
            self.offset as f64
        };
        let taken = match self.bar.event(event, look, view, (content as f64, exact)) {
            Intent::Scrolled(place) => {
                self.exact = place;
                self.offset = place.round() as i64;
                true
            }
            _ => self.bar.holds(),
        };
        match event {
            Event::Down(..) => self.pressed = taken,
            // The release of a press on the bar is the bar's, though it lets the thumb go.
            Event::Up(..) => return std::mem::take(&mut self.pressed) || taken,
            _ => {}
        }
        taken
    }

    /// Scrolls by `step` pixels (up when positive), no higher than its top and no further down than
    /// `most` ([`most`]; `i64::MAX` while the end is not known), nor back up when it is past it;
    /// whether it moved.
    pub fn by(&mut self, step: i64, most: i64) -> bool {
        let before = self.offset;
        let to = before.saturating_sub(step);
        self.offset = to.min(most.max(before)).max(0);
        self.offset != before
    }

    /// Time passed, to `now` on the clock of the caller ([`ScrollBar::tick`]).
    pub fn tick(&mut self, now: u64) {
        self.bar.tick(now);
    }

    /// Whether its bar still shows a moment after a scroll ([`ScrollBar::lingers`]).
    pub fn lingers(&self) -> bool {
        self.bar.lingers()
    }

    /// Draws the bar of the view at `view` showing `content` pixels, over it.
    pub fn draw(&self, canvas: &mut Canvas, look: &Look, view: Rect, content: i64) {
        let offset = bounded(self.offset, content, view.h);
        self.bar
            .draw(canvas, look, view, (content as f64, offset as f64));
    }
}

//! A run of segments: one answer out of a few, side by side in a trough (the ways of laying out
//! a tab, the views of one thing). The trough on the panel's ground, edged, its middle corners;
//! the segments touching inside it, the height of a control, small corners, their words of a row
//! with the space of a button at each end, each measured once as it is made; the one chosen on
//! the accent, the others clear and muted, in the color of text under the pointer; one that cannot
//! be played faded, found by neither the pointer nor the keys. It plays as the switch of views of
//! the web editor: a click chooses, the arrows walk round the run, Home and End go to its ends,
//! through the one engine of a choice ([`super::choice`]). Its host notes the run as one piece,
//! and a segment greyed over it as refused, with why.

use super::choice::Choice;
use super::marks::Words;
use super::{Event, Intent, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::numbers::TWICE;
use crate::text::Text;

/// A segment of a run: its words, its bubble (what showing it gives, never its words again), and
/// its width, measured once as it is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment<'a> {
    /// Its words.
    words: &'a str,
    /// Its bubble.
    hint: &'a str,
    /// Its width: its words and the space of a button at each end.
    width: i64,
}

impl<'a> Segment<'a> {
    /// A segment of `words` and of the bubble `hint`, measured with `text` in `look`.
    pub fn new(text: &Text, look: &Look, (words, hint): (&'a str, &'a str)) -> Self {
        Self {
            words,
            hint,
            width: TWICE * look.button_padding + text.width(look.segment_style, words),
        }
    }
}

/// A run of segments, one chosen: what it keeps is the segment under the pointer and the one
/// pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Segmented {
    /// The engine.
    choice: Choice,
}

/// Where the segments of a run lie, read one by one from the first.
#[derive(Clone, Copy)]
pub struct SegmentPlaces<'a> {
    /// The segments still to place.
    left: &'a [Segment<'a>],
    /// The left of the next one.
    x: i64,
    /// Their top.
    y: i64,
    /// Their height.
    height: i64,
    /// The space between two.
    between: i64,
}

impl Iterator for SegmentPlaces<'_> {
    type Item = Rect;

    fn next(&mut self) -> Option<Rect> {
        let (segment, rest) = self.left.split_first()?;
        let place = Rect::new(self.x, self.y, segment.width, self.height);
        self.x += segment.width + self.between;
        self.left = rest;
        Some(place)
    }
}

impl Segmented {
    /// The room between the edge of the trough and a segment.
    fn inset(look: &Look) -> i64 {
        look.edge + look.segment_inset
    }

    /// The height of a run: a control and the trough around it.
    pub fn height(look: &Look) -> i64 {
        look.control + TWICE * Self::inset(look)
    }

    /// The width of the run of `segments`: each segment, the space between two, the trough.
    pub fn width(look: &Look, segments: &[Segment<'_>]) -> i64 {
        let words: i64 = segments.iter().map(|segment| segment.width).sum();
        let between = i64::try_from(segments.len().saturating_sub(1)).unwrap_or(0);
        words + between * look.segment_inset + TWICE * Self::inset(look)
    }

    /// Where the segments of the run at `rect` of `segments` lie, from the first.
    pub fn places<'a>(look: &Look, rect: Rect, segments: &'a [Segment<'a>]) -> SegmentPlaces<'a> {
        let inset = Self::inset(look);
        SegmentPlaces {
            left: segments,
            x: rect.x + inset,
            y: rect.y + inset,
            height: (rect.h - TWICE * inset).max(0),
            between: look.segment_inset,
        }
    }

    /// Takes `event` for the run at `rect` of `segments`, `chosen` chosen: a click on another
    /// segment, an arrow, Home or End gives [`Intent::Chosen`] for the segment.
    pub fn event(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rect: Rect,
        (segments, chosen): (&[Segment<'_>], usize),
    ) -> Intent {
        let under =
            |point| Self::places(look, rect, segments).position(|place| place.contains(point));
        self.choice.event_walking(
            event,
            (segments.len(), under),
            chosen,
            (Key::Right, Key::Left),
        )
    }

    /// The bubble of the segment under the pointer of the run at `rect` of `segments`, and where
    /// that segment lies.
    pub fn tip<'a>(
        &self,
        look: &Look,
        rect: Rect,
        segments: &[Segment<'a>],
    ) -> Option<(Rect, &'a str)> {
        let index = self.choice.hover()?;
        let place = Self::places(look, rect, segments).nth(index)?;
        Some((place, segments.get(index)?.hint))
    }

    /// Draws the run at `rect` of `segments`, `chosen` chosen, another under the pointer lit.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (segments, chosen): (&[Segment<'_>], usize),
    ) {
        paint::rounded(
            canvas,
            rect,
            look.radius_middle,
            Some(look.panel),
            Some((look.border, look.edge)),
        );
        let lit = self.choice.hover();
        for (index, (place, segment)) in
            Self::places(look, rect, segments).zip(segments).enumerate()
        {
            let ink = if index == chosen {
                paint::rounded(canvas, place, look.radius_small, Some(look.accent), None);
                look.accent_content
            } else if lit == Some(index) {
                look.text
            } else {
                look.muted
            };
            Words::write(
                canvas,
                text,
                (place.x + look.button_padding, place.y, place.h),
                (look.segment_style, ink),
                segment.words,
                (place.w - TWICE * look.button_padding).max(0),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_kit::{self, NONE};
    use super::*;

    /// A side of a canvas, from a side in pixels.
    fn side(pixels: i64) -> u32 {
        u32::try_from(pixels).unwrap_or(0)
    }

    /// Five segments, each with its bubble.
    fn run(text: &Text, look: &Look) -> [Segment<'static>; 5] {
        let segment = |words| Segment::new(text, look, (words, "What it shows"));
        [
            segment("One"),
            segment("Two side by side"),
            segment("Two one over the other"),
            segment("Three"),
            segment("Four"),
        ]
    }

    /// The fault: segments that overlap, leave the trough or drift from its measure; a trough
    /// whose width is not the sum of its parts.
    #[test]
    fn a_run_of_segments_lays_them_touching_inside_its_trough() {
        let (look, text) = (test_kit::look(1.0), test_kit::text(1.0));
        let segments = run(&text, &look);
        let width = Segmented::width(&look, &segments);
        let rect = Rect::new(10, 20, width, Segmented::height(&look));
        assert_eq!(rect.h, look.control + 2 * (look.edge + look.segment_inset));
        let inset = look.edge + look.segment_inset;
        let mut left = rect.x + inset;
        let mut count = 0;
        for place in Segmented::places(&look, rect, &segments) {
            assert_eq!(
                (place.x, place.y, place.h),
                (left, rect.y + inset, look.control)
            );
            left = place.right() + look.segment_inset;
            count += 1;
        }
        assert_eq!(count, segments.len());
        assert_eq!(
            left - look.segment_inset + inset,
            rect.right(),
            "the last ends at the trough's edge"
        );
    }

    /// The fault: the one chosen not on the accent, a segment under the pointer not lit, or without
    /// its bubble.
    #[test]
    fn the_chosen_segment_is_on_the_accent_and_the_one_under_the_pointer_is_lit_with_its_bubble() {
        let (look, text) = (test_kit::look(1.0), test_kit::text(1.0));
        let segments = run(&text, &look);
        let rect = Rect::new(
            0,
            0,
            Segmented::width(&look, &segments),
            Segmented::height(&look),
        );
        let blank = || test_kit::filled_canvas(side(rect.w), side(rect.h), look.chassis);
        let mut run_state = Segmented::default();
        let mut canvas = blank();
        run_state.draw(&mut canvas, (&text, &look), rect, (&segments, 0));
        let places: Vec<Rect> = Segmented::places(&look, rect, &segments).collect();
        let x = places[0].x + places[0].w / 2;
        assert_eq!(canvas.pixel(x, places[0].y + 1), Some(look.accent));
        let clear = places[1];
        assert_eq!(
            canvas.pixel(clear.x + 1, clear.y + 1),
            Some(look.panel),
            "clear at rest"
        );
        // The inks of a place.
        let inks = |canvas: &Canvas, place: Rect| {
            (place.x..place.right())
                .flat_map(|x| (place.y..place.bottom()).map(move |y| (x, y)))
                .filter_map(|(x, y)| canvas.pixel(x, y))
                .collect::<Vec<_>>()
        };
        let over = |place: Rect| {
            let (x, y) = place.centre();
            Event::Move((x as f32, y as f32), NONE)
        };
        if text.smooth() {
            assert!(inks(&canvas, places[0]).contains(&look.accent_content));
            assert!(inks(&canvas, places[1]).contains(&look.muted));
            run_state.event(over(places[1]), &look, rect, (&segments, 0));
            let mut lit = blank();
            run_state.draw(&mut lit, (&text, &look), rect, (&segments, 0));
            assert!(
                inks(&lit, places[1]).contains(&look.text),
                "lit under the pointer"
            );
        }
        run_state.event(over(places[2]), &look, rect, (&segments, 0));
        assert_eq!(
            run_state.tip(&look, rect, &segments),
            Some((places[2], "What it shows"))
        );
    }

    /// The fault: a click that chooses nothing, or the one chosen again; the keys stopping at an
    /// end. A click chooses another segment; the arrows walk round, Home and End go to the ends.
    #[test]
    fn a_run_is_played_by_a_click_and_walked_by_the_keys_as_the_web_switch() {
        let (look, text) = (test_kit::look(1.0), test_kit::text(1.0));
        let segments = run(&text, &look);
        let rect = Rect::new(
            0,
            0,
            Segmented::width(&look, &segments),
            Segmented::height(&look),
        );
        let places: Vec<Rect> = Segmented::places(&look, rect, &segments).collect();
        let mut state = Segmented::default();
        let mut click = |place: Rect, chosen| {
            let (x, y) = place.centre();
            let at = (x as f32, y as f32);
            state.event(Event::Down(at, NONE), &look, rect, (&segments, chosen));
            state.event(Event::Up(at, NONE), &look, rect, (&segments, chosen))
        };
        assert_eq!(click(places[2], 0), Intent::Chosen(2));
        assert_eq!(click(places[3], 0), Intent::Chosen(3));
        assert_eq!(click(places[0], 0), Intent::None, "already chosen");
        let mut key =
            |key, chosen| state.event(Event::Key(key, NONE), &look, rect, (&segments, chosen));
        assert_eq!(key(Key::Right, 4), Intent::Chosen(0), "round from the end");
        assert_eq!(key(Key::Left, 0), Intent::Chosen(4));
        assert_eq!(key(Key::End, 0), Intent::Chosen(4));
        assert_eq!(key(Key::Home, 2), Intent::Chosen(0));
    }

    /// The fault: drawing a run allocates at each image.
    #[test]
    fn drawing_a_run_allocates_nothing() {
        let (look, text) = (test_kit::look(1.0), test_kit::text(1.0));
        let segments = run(&text, &look);
        let rect = Rect::new(
            0,
            0,
            Segmented::width(&look, &segments),
            Segmented::height(&look),
        );
        let mut canvas = test_kit::canvas(side(rect.w), side(rect.h));
        let state = Segmented::default();
        // Once, so that the words are laid and kept.
        state.draw(&mut canvas, (&text, &look), rect, (&segments, 1));
        let counted = allocation_counter::measure(|| {
            state.draw(&mut canvas, (&text, &look), rect, (&segments, 1));
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }
}

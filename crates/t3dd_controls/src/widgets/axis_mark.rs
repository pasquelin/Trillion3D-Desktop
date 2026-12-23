//! The mark of the axes over the bottom right of the view, turned as the camera sees the world,
//! and the readout of the camera under it, as the web editor draws them: an arm and a disc for
//! each positive axis, its letter in white in the disc (x red, y green, z blue); a smaller dot,
//! faint and without a letter, for each negative one; the nearest drawn last.

use super::marks::Words;
use super::{Look, Rect, paint};
use crate::canvas::{Canvas, Pixel};
use crate::numbers::{AXES, AXIS_LETTERS, BACKWARD_F32, SPAN_ENDS, centred_in};
use crate::text::{Style, Text};

/// The sizes of the mark, in pixels, and its colors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisMarkLook {
    /// The length of an arm.
    pub arm: f32,
    /// The radius of a disc.
    pub disc: f32,
    /// The radius of a dot.
    pub dot: f32,
    /// The thickness of an arm.
    pub line: f32,
    /// The opacity of a dot, out of 255.
    pub dot_opacity: u8,
    /// Where its middle is from the right and the bottom of the view.
    pub from_end: (i64, i64),
    /// Where the readout of the camera ends from them: its right, the middle of its line.
    pub readout_from_end: (i64, i64),
    /// The colors of the axes x, y and z.
    pub colors: [Pixel; AXES],
    /// The color of their letters.
    pub letter: Pixel,
}

/// The words of a letter of an axis, and of the readout of the camera.
const LETTER: Style = Style::Mini;
const READOUT: Style = Style::Label;

/// The mark of the axes.
pub struct AxisMark;

impl AxisMark {
    /// The middle of the mark over `view`.
    fn middle(mark: &AxisMarkLook, view: Rect) -> (i64, i64) {
        (
            view.right() - mark.from_end.0,
            view.bottom() - mark.from_end.1,
        )
    }

    /// The line of the readout over `view`: its right, its top and its height.
    fn readout_line(text: &Text, mark: &AxisMarkLook, view: Rect) -> (i64, i64, i64) {
        let (end, middle) = mark.readout_from_end;
        let line = text.line_height(READOUT);
        (
            view.right() - end,
            centred_in(view.bottom() - middle, 0, line),
            line,
        )
    }

    /// The rectangles of `view` the mark and `readout` are drawn in, however the camera is turned: that
    /// of the axes, then that of the readout. They may share pixels.
    pub fn areas((text, look): (&Text, &Look), view: Rect, readout: &str) -> [Rect; 2] {
        let mark = look.axis_mark;
        let reach = (mark.arm + mark.disc.max(mark.dot)).ceil() as i64 + 1;
        let middle = Self::middle(&mark, view);
        let (end, top, line) = Self::readout_line(text, &mark, view);
        let inside = |left: i64, high: i64, right: i64, low: i64| {
            let (left, high) = (left.max(view.x), high.max(view.y));
            let (right, low) = (right.min(view.right()), low.min(view.bottom()));
            Rect::new(left, high, (right - left).max(0), (low - high).max(0))
        };
        [
            inside(
                middle.0 - reach,
                middle.1 - reach,
                middle.0 + reach,
                middle.1 + reach,
            ),
            inside(end - text.width(READOUT, readout), top, end, top + line),
        ]
    }

    /// Draws the mark over `view`, `seen` the axes x, y and z in the view of the camera (right,
    /// up, towards the eye), and `readout` under it.
    pub fn draw(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        view: Rect,
        seen: [[f32; AXES]; AXES],
        readout: &str,
    ) {
        let mark = look.axis_mark;
        let (across, down) = Self::middle(&mark, view);
        let middle = (across as f32, down as f32);
        // The six ends, the farthest first: a negative end is the positive one turned round.
        let mut ends = [(0.0_f32, 0_usize, true); AXES * SPAN_ENDS];
        for (axis, direction) in seen.iter().enumerate() {
            ends[SPAN_ENDS * axis] = (direction[2], axis, true);
            ends[SPAN_ENDS * axis + 1] = (-direction[2], axis, false);
        }
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, axis, positive) in ends {
            let direction = seen[axis];
            let sign = if positive { 1.0 } else { BACKWARD_F32 };
            let end = (
                middle.0 + sign * direction[0] * mark.arm,
                middle.1 - sign * direction[1] * mark.arm,
            );
            let color = mark.colors[axis];
            if positive {
                paint::segment(canvas, (middle, end), mark.line, color);
                paint::disc(canvas, end, mark.disc, color);
                let letter = AXIS_LETTERS[axis];
                let at = (
                    centred_in(end.0.round() as i64, 0, text.width(LETTER, letter)),
                    centred_in(end.1.round() as i64, 0, text.line_height(LETTER)),
                );
                Words::write_at(
                    canvas,
                    text,
                    at,
                    (LETTER, mark.letter),
                    letter,
                    (view.w, crate::text::Cut::End),
                );
            } else {
                let mut faint = color;
                faint[3] = mark.dot_opacity;
                paint::disc(canvas, end, mark.dot, faint);
            }
        }
        Words::write_right(
            canvas,
            text,
            Self::readout_line(text, &mark, view),
            (READOUT, look.text),
            readout,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::rgb;
    use crate::widgets::test_kit::canvas as sized_canvas;

    #[test]
    fn a_positive_axis_has_its_disc_at_the_end_of_its_arm_and_a_negative_one_a_faint_dot() {
        let (look, text) = crate::widgets::test_kit::look_and_text();
        let mut canvas = sized_canvas(200, 200);
        let ground = rgb(80, 80, 80);
        canvas.fill(0, 0, 200, 200, ground);
        let view = Rect::new(0, 0, 200, 200);
        // Seen from the front: x to the right, y up, z towards the eye.
        let seen = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        AxisMark::draw(&mut canvas, (&text, &look), view, seen, "");
        let mark = look.axis_mark;
        let middle = (200 - mark.from_end.0, 200 - mark.from_end.1);
        let arm = mark.arm.round() as i64;
        // The disc of x, right of the middle, in its colour (its letter in the middle of it).
        let x = canvas
            .pixel(middle.0 + arm, middle.1 + mark.disc as i64 - 2)
            .unwrap_or_default();
        assert_eq!(x, mark.colors[0], "the disc of x");
        // The dot of -x, left of it: faint, between the ground and the colour of x.
        let back = canvas.pixel(middle.0 - arm, middle.1).unwrap_or_default();
        assert!(back != ground && back != mark.colors[0], "{back:?}");
        // z towards the eye: its disc over the middle, drawn last, over the arm of x beside its
        // letter.
        let z = canvas
            .pixel(middle.0 + mark.disc as i64 - 2, middle.1)
            .unwrap_or_default();
        assert_eq!(z, mark.colors[2], "the disc of z, in front of the arm of x");
    }

    /// Nothing of the mark nor of its readout is out of the rectangles they say, and what lies between
    /// the two is in neither. Fault to see failing: one rectangle around both, which hides the view.
    #[test]
    fn the_mark_and_its_readout_say_a_rectangle_each() {
        let (look, text) = crate::widgets::test_kit::look_and_text();
        let (wide, high) = (600, 200);
        let mut canvas = sized_canvas(600, 200);
        let ground = rgb(80, 80, 80);
        canvas.fill(0, 0, wide, high, ground);
        let view = Rect::new(0, 0, wide, high);
        let seen = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let readout = "X 6,74 · Y 4,95 · Z 8,87 m";
        AxisMark::draw(&mut canvas, (&text, &look), view, seen, readout);
        let areas = AxisMark::areas((&text, &look), view, readout);
        let holds = |area: &Rect, (x, y): (i64, i64)| {
            (area.x..area.right()).contains(&x) && (area.y..area.bottom()).contains(&y)
        };
        for at in (0..high).flat_map(|y| (0..wide).map(move |x| (x, y))) {
            let inside = areas.iter().any(|area| holds(area, at));
            assert!(inside || canvas.pixel(at.0, at.1) == Some(ground), "{at:?}");
        }
        let [axes, words] = areas;
        assert!(words.x < axes.x, "a readout longer than the mark is wide");
        assert!(!areas.iter().any(|area| holds(area, (words.x, axes.y))));
    }
}

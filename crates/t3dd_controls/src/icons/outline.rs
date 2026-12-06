//! Reading the outline of an icon: the path data of SVG (moves, lines, horizontal and vertical
//! lines, cubic and quadratic curves with their smooth forms, elliptical arcs, closes), absolute
//! and relative, as pieces a rasterizer fills: lines, quadratic and cubic curves. An arc becomes
//! cubic curves, a quarter turn at most each. Every outline is closed: a shape that ends without
//! its close is closed by a line back to its start, as filling it does.
//!
//! Nothing is allocated: the path is read in place, each piece handed over as soon as it is read.

use crate::numbers::{BACKWARD_F32, HALVES_F32, TWICE_F32};

/// Fixed (math): the coordinates of a point of the plane, x and y.
const PLANE: usize = 2;

/// Fixed (math): the reach of the controls of a cubic that follows an arc of a circle: four
/// thirds of the tangent of a quarter of its angle, times its radius.
const ARC_REACH: f32 = 4.0 / 3.0;

/// Fixed (math): the quarter of the angle of an arc whose tangent gives the reach of its controls
/// ([`ARC_REACH`]).
const ARC_QUARTERS: f32 = 4.0;

/// A point, in the units of the path.
pub(super) type Point = [f32; PLANE];

/// A piece of an outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Piece {
    /// A line from the first point to the second.
    Line(Point, Point),
    /// A quadratic curve: its start, its control, its end.
    Quad(Point, Point, Point),
    /// A cubic curve: its start, its two controls, its end.
    Cubic(Point, Point, Point, Point),
}

/// Reads the path data `path`, handing each piece of its outline to `put`. Gives how far it read,
/// in bytes: the length of `path` when it read it all, else where what it could not read starts
/// (what came before is handed over all the same, its shape closed).
pub(super) fn read(path: &str, put: impl FnMut(Piece)) -> usize {
    let mut reader = Reader {
        path,
        at: 0,
        pen: Pen {
            put,
            current: [0.0; PLANE],
            start: [0.0; PLANE],
            open: false,
            cubic: None,
            quad: None,
        },
    };
    let mut command = None;
    loop {
        reader.skip();
        let Some(&byte) = path.as_bytes().get(reader.at) else {
            break;
        };
        let begun = reader.at;
        if byte.is_ascii_alphabetic() {
            reader.at += 1;
            if byte.eq_ignore_ascii_case(&b'z') {
                reader.pen.close();
                command = None;
                continue;
            }
            command = Some(byte);
        }
        let Some(letter) = command else {
            reader.at = begun;
            break;
        };
        match reader.segment(letter) {
            Some(next) => command = Some(next),
            None => {
                reader.at = begun;
                break;
            }
        }
    }
    reader.pen.close();
    reader.at
}

/// The path being read and where.
struct Reader<'a, F> {
    /// The path data.
    path: &'a str,
    /// The byte read next.
    at: usize,
    /// What has been drawn so far.
    pen: Pen<F>,
}

/// Where the outline stands, and where its pieces go.
struct Pen<F> {
    /// Where each piece goes.
    put: F,
    /// The point reached.
    current: Point,
    /// The start of the shape drawn.
    start: Point,
    /// Whether a shape is drawn and not closed yet.
    open: bool,
    /// The second control of the last piece, when a cubic curve: what a smooth cubic reflects.
    cubic: Option<Point>,
    /// The control of the last piece, when a quadratic curve: what a smooth quadratic reflects.
    quad: Option<Point>,
}

impl<F: FnMut(Piece)> Pen<F> {
    /// Hands `piece` over, ending at `to`, and remembers the controls a smooth curve reflects.
    fn draw(&mut self, piece: Piece, to: Point, cubic: Option<Point>, quad: Option<Point>) {
        (self.put)(piece);
        self.current = to;
        self.open = true;
        self.cubic = cubic;
        self.quad = quad;
    }

    /// Closes the shape drawn by a line back to its start, and stands there.
    fn close(&mut self) {
        if self.open && self.current != self.start {
            (self.put)(Piece::Line(self.current, self.start));
        }
        self.current = self.start;
        self.open = false;
        self.cubic = None;
        self.quad = None;
    }

    /// Starts a new shape at `to`, the one drawn closed first.
    fn move_to(&mut self, to: Point) {
        self.close();
        self.current = to;
        self.start = to;
    }

    /// A line to `to`.
    fn line(&mut self, to: Point) {
        self.draw(Piece::Line(self.current, to), to, None, None);
    }

    /// The reflection of `control` about the point reached, or that point without one.
    fn reflect(&self, control: Option<Point>) -> Point {
        control.map_or(self.current, |[x, y]| {
            [
                TWICE_F32 * self.current[0] - x,
                TWICE_F32 * self.current[1] - y,
            ]
        })
    }

    /// An elliptical arc to `to`, of radii `radii`, its axes turned by `turn` degrees, the large
    /// one of the two when `large`, turning the way the angles grow when `sweep`: cubic curves.
    fn arc(&mut self, radii: Point, turn: f32, (large, sweep): (bool, bool), to: Point) {
        let from = self.current;
        if from == to {
            return;
        }
        let (mut rx, mut ry) = (radii[0].abs(), radii[1].abs());
        if rx == 0.0 || ry == 0.0 {
            self.line(to);
            return;
        }
        let (sin, cos) = turn.to_radians().sin_cos();
        // The middle of the chord, in the axes of the ellipse.
        let half = [
            (from[0] - to[0]) / HALVES_F32,
            (from[1] - to[1]) / HALVES_F32,
        ];
        let x = cos * half[0] + sin * half[1];
        let y = -sin * half[0] + cos * half[1];
        // Radii too small to join the ends grow until they just do.
        let reach = (x * x) / (rx * rx) + (y * y) / (ry * ry);
        if reach > 1.0 {
            let grow = reach.sqrt();
            rx *= grow;
            ry *= grow;
        }
        let (rx2, ry2) = (rx * rx, ry * ry);
        let spread = rx2 * y * y + ry2 * x * x;
        let side = if large == sweep { BACKWARD_F32 } else { 1.0 };
        let share = side * ((rx2 * ry2 - spread) / spread).max(0.0).sqrt();
        let (cx, cy) = (share * rx * y / ry, -share * ry * x / rx);
        let center = [
            cos * cx - sin * cy + (from[0] + to[0]) / HALVES_F32,
            sin * cx + cos * cy + (from[1] + to[1]) / HALVES_F32,
        ];
        let first = [(x - cx) / rx, (y - cy) / ry];
        let last = [(-x - cx) / rx, (-y - cy) / ry];
        let begin = first[1].atan2(first[0]);
        let mut span = angle(first, last);
        if sweep && span < 0.0 {
            span += std::f32::consts::TAU;
        } else if !sweep && span > 0.0 {
            span -= std::f32::consts::TAU;
        }
        let pieces = (span.abs() / std::f32::consts::FRAC_PI_2).ceil().max(1.0);
        let step = span / pieces;
        // How far along its tangent each control stands from its end, a share of the radius.
        let reach = ARC_REACH * (step / ARC_QUARTERS).tan();
        // A point of the ellipse and its tangent, from the sine and cosine of its angle.
        let on = |(s, c): (f32, f32)| {
            [
                center[0] + cos * rx * c - sin * ry * s,
                center[1] + sin * rx * c + cos * ry * s,
            ]
        };
        let along = |(s, c): (f32, f32)| {
            [
                reach * (-cos * rx * s - sin * ry * c),
                reach * (-sin * rx * s + cos * ry * c),
            ]
        };
        let count = pieces as u32;
        // The end of a piece is the start of the next: its sine and cosine are taken once.
        let mut start = begin.sin_cos();
        for index in 1..=count {
            let end = (begin + step * index as f32).sin_cos();
            let a = self.current;
            let b = if index == count { to } else { on(end) };
            let (out, back) = (along(start), along(end));
            let first = [a[0] + out[0], a[1] + out[1]];
            let second = [b[0] - back[0], b[1] - back[1]];
            self.draw(Piece::Cubic(a, first, second, b), b, None, None);
            start = end;
        }
    }
}

/// The angle turned from `u` to `v`, in radians, between minus and plus a half turn.
fn angle(u: Point, v: Point) -> f32 {
    (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1])
}

impl<F: FnMut(Piece)> Reader<'_, F> {
    /// Steps over spaces and commas.
    fn skip(&mut self) {
        let bytes = self.path.as_bytes();
        while bytes
            .get(self.at)
            .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b',')
        {
            self.at += 1;
        }
    }

    /// Reads a number: a sign, digits with a point, an exponent.
    fn number(&mut self) -> Option<f32> {
        self.skip();
        let bytes = self.path.as_bytes();
        let begun = self.at;
        let mut at = begun;
        let digits = |at: &mut usize| {
            let from = *at;
            while bytes.get(*at).is_some_and(u8::is_ascii_digit) {
                *at += 1;
            }
            *at > from
        };
        if matches!(bytes.get(at), Some(b'+' | b'-')) {
            at += 1;
        }
        let whole = digits(&mut at);
        let fraction = bytes.get(at) == Some(&b'.') && {
            at += 1;
            digits(&mut at)
        };
        if !whole && !fraction {
            return None;
        }
        if matches!(bytes.get(at), Some(b'e' | b'E')) {
            let mut power = at + 1;
            if matches!(bytes.get(power), Some(b'+' | b'-')) {
                power += 1;
            }
            if digits(&mut power) {
                at = power;
            }
        }
        let value = self.path.get(begun..at)?.parse().ok()?;
        self.at = at;
        Some(value)
    }

    /// Reads a flag of an arc: a single 0 or 1, which may touch what follows.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let flag = match self.path.as_bytes().get(self.at)? {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.at += 1;
        Some(flag)
    }

    /// Reads a point, relative to the point reached when `relative`.
    fn point(&mut self, relative: bool) -> Option<Point> {
        let x = self.number()?;
        let y = self.number()?;
        let base = if relative {
            self.pen.current
        } else {
            [0.0; PLANE]
        };
        Some([base[0] + x, base[1] + y])
    }

    /// Reads one segment of the command `letter` and draws it; gives the command a number read
    /// next repeats (after a move, a line).
    fn segment(&mut self, letter: u8) -> Option<u8> {
        let relative = letter.is_ascii_lowercase();
        let current = self.pen.current;
        match letter.to_ascii_uppercase() {
            b'M' => {
                let to = self.point(relative)?;
                self.pen.move_to(to);
                return Some(if relative { b'l' } else { b'L' });
            }
            b'L' => {
                let to = self.point(relative)?;
                self.pen.line(to);
            }
            b'H' => {
                let x = self.number()? + if relative { current[0] } else { 0.0 };
                self.pen.line([x, current[1]]);
            }
            b'V' => {
                let y = self.number()? + if relative { current[1] } else { 0.0 };
                self.pen.line([current[0], y]);
            }
            b'C' => {
                let first = self.point(relative)?;
                let second = self.point(relative)?;
                let to = self.point(relative)?;
                let piece = Piece::Cubic(current, first, second, to);
                self.pen.draw(piece, to, Some(second), None);
            }
            b'S' => {
                let first = self.pen.reflect(self.pen.cubic);
                let second = self.point(relative)?;
                let to = self.point(relative)?;
                let piece = Piece::Cubic(current, first, second, to);
                self.pen.draw(piece, to, Some(second), None);
            }
            b'Q' => {
                let control = self.point(relative)?;
                let to = self.point(relative)?;
                let piece = Piece::Quad(current, control, to);
                self.pen.draw(piece, to, None, Some(control));
            }
            b'T' => {
                let control = self.pen.reflect(self.pen.quad);
                let to = self.point(relative)?;
                let piece = Piece::Quad(current, control, to);
                self.pen.draw(piece, to, None, Some(control));
            }
            b'A' => {
                let radii = [self.number()?, self.number()?];
                let turn = self.number()?;
                let flags = (self.flag()?, self.flag()?);
                let to = self.point(relative)?;
                self.pen.arc(radii, turn, flags, to);
            }
            _ => return None,
        }
        Some(letter)
    }
}

#[cfg(test)]
mod tests {
    use super::{Piece, Point, read};

    /// The pieces of `path`, and how far it was read.
    fn pieces(path: &str) -> (Vec<Piece>, usize) {
        let mut all = Vec::new();
        let read = read(path, |piece| all.push(piece));
        (all, read)
    }

    fn near(a: Point, b: Point) -> bool {
        (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
    }

    #[test]
    fn lines_absolute_and_relative_read_to_their_points_and_close() {
        use Piece::Line;
        let (all, at) = pieces("M2,3L10,3h4v5l-2-1 H2Z");
        assert_eq!(at, 22);
        assert_eq!(
            all,
            [
                Line([2.0, 3.0], [10.0, 3.0]),
                Line([10.0, 3.0], [14.0, 3.0]),
                Line([14.0, 3.0], [14.0, 8.0]),
                Line([14.0, 8.0], [12.0, 7.0]),
                Line([12.0, 7.0], [2.0, 7.0]),
                Line([2.0, 7.0], [2.0, 3.0]),
            ]
        );
    }

    #[test]
    fn numbers_packed_without_spaces_and_moves_followed_by_lines_read_as_svg_reads_them() {
        use Piece::Line;
        // « 1.5.5 » is 1.5 then 0.5; « -1-2 » two numbers; the pairs after a move are lines; a
        // shape left open is closed; a move relative after a close starts from the start.
        let (all, at) = pieces("M1.5.5 3 .5 1e1-2Zm1 1 2 0");
        assert_eq!(at, 26);
        assert_eq!(
            all,
            [
                Line([1.5, 0.5], [3.0, 0.5]),
                Line([3.0, 0.5], [10.0, -2.0]),
                Line([10.0, -2.0], [1.5, 0.5]),
                Line([2.5, 1.5], [4.5, 1.5]),
                Line([4.5, 1.5], [2.5, 1.5]),
            ]
        );
    }

    #[test]
    fn smooth_curves_reflect_the_control_before_them() {
        let (all, _) = pieces("M0 0C1 2 3 2 4 0S7-2 8 0Q9 2 10 0T12 0");
        assert_eq!(
            all[1],
            Piece::Cubic([4.0, 0.0], [5.0, -2.0], [7.0, -2.0], [8.0, 0.0])
        );
        assert_eq!(all[3], Piece::Quad([10.0, 0.0], [11.0, -2.0], [12.0, 0.0]));
        // Relative: from the point reached.
        let (all, _) = pieces("M1 1c1 2 3 2 4 0s3-2 4 0");
        assert_eq!(
            all[1],
            Piece::Cubic([5.0, 1.0], [6.0, -1.0], [8.0, -1.0], [9.0, 1.0])
        );
    }

    #[test]
    fn an_arc_becomes_quarter_turns_on_its_circle() {
        // Half a circle of 12 about the middle of the square, from its left over its top.
        let (all, at) = pieces("M0,12A12,12 0 0,1 24,12");
        assert_eq!(at, 23);
        let reach = 4.0 / 3.0 * (std::f32::consts::FRAC_PI_8).tan() * 12.0;
        let Piece::Cubic(a, b, c, d) = all[0] else {
            panic!("{:?}", all[0]);
        };
        assert!(near(a, [0.0, 12.0]) && near(d, [12.0, 0.0]), "{a:?} {d:?}");
        assert!(
            near(b, [0.0, 12.0 - reach]) && near(c, [12.0 - reach, 0.0]),
            "{b:?} {c:?}"
        );
        let Piece::Cubic(a, _, _, d) = all[1] else {
            panic!("{:?}", all[1]);
        };
        assert!(near(a, [12.0, 0.0]) && d == [24.0, 12.0], "{a:?} {d:?}");
        // Closed back to its start.
        assert_eq!(all[2], Piece::Line([24.0, 12.0], [0.0, 12.0]));
        // The other way round, and the large arc of four quarters: its flags packed.
        let (all, _) = pieces("M0,12a12,12 0 0 0 24,0");
        let Piece::Cubic(_, _, _, d) = all[0] else {
            panic!("{:?}", all[0]);
        };
        assert!(near(d, [12.0, 24.0]), "under: {d:?}");
        let (all, at) = pieces("M12 0A12 12 0 1112 0.01");
        assert_eq!(at, 23);
        assert_eq!(all.len(), 5, "{all:?}");
    }

    #[test]
    fn what_cannot_be_read_stops_the_reading_where_it_starts() {
        let (all, at) = pieces("M0 0L4 0L4 X");
        assert_eq!(at, 8, "stops at the line it could not read");
        assert_eq!(all.len(), 2, "what came before, closed");
        assert_eq!(pieces("5 5").1, 0, "a number before any command");
        assert_eq!(pieces("M0 0B1 1").1, 4, "an unknown command");
    }
}

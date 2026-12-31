//! The shapes the controls are drawn with, smoothed: a box with rounded corners and an edge, a
//! disc, the soft shadow of what floats. Each pixel is covered by the signed distance from its
//! center to the shape; the inside of a box away from its corners is filled row by row.

use super::{Look, Rect};
use crate::canvas::{Canvas, Pixel, mix};
use crate::numbers::{HALF, HALVES, TWICE, TWICE_F32};

/// Fixed (math): three of the four corners of a box, walked round clockwise from the start of its
/// top side.
const THREE_CORNERS: f32 = 3.0;

/// Fixed (structure): a dashed edge lays a dash, then a gap, in turn.
const DASH_AND_GAP: i64 = 2;

/// Fixed (math): the rise of a smooth step, `3t² − 2t³`.
const SMOOTH_STEP_RISE: f32 = 3.0;

/// Fixed (structure): the spans of a row of the shadow of a box, one at each side of the box.
const ROW_SPANS: usize = 2;

/// The signed distance from the point `x`, `y` to the box of half sizes `half` centered at
/// `center`, its corners rounded by `radius` (negative inside).
fn box_distance((x, y): (f32, f32), center: (f32, f32), half: (f32, f32), radius: f32) -> f32 {
    let qx = (x - center.0).abs() - half.0 + radius;
    let qy = (y - center.1).abs() - half.1 + radius;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

/// Lays `color` over the pixel at `x`, `y` by `coverage` (0 to 1) times the alpha of `color`.
#[inline]
fn lay(canvas: &mut Canvas, x: i64, y: i64, color: Pixel, coverage: f32) {
    let amount = (coverage.clamp(0.0, 1.0) * f32::from(color[3])).round() as u8;
    if amount > 0 {
        canvas.blend(x, y, color, amount);
    }
}

/// Fills `rect` with `fill` (if any), its corners rounded by `radius`, with an edge of `edge`
/// pixels in `border` (if any) inside it. Smoothed; what falls outside the canvas is not drawn.
pub fn rounded(
    canvas: &mut Canvas,
    rect: Rect,
    radius: i64,
    fill: Option<Pixel>,
    border: Option<(Pixel, i64)>,
) {
    if rect.w <= 0 || rect.h <= 0 {
        return;
    }
    let radius = radius.clamp(0, rect.w.min(rect.h) / HALVES);
    let edge = border.map_or(0, |(_, edge)| edge.max(0));
    let (center, half) = centre_and_half(rect);
    let rows = rect.y.max(0)..rect.bottom().min(i64::from(canvas.height()));
    let columns = rect.x.max(0)..rect.right().min(i64::from(canvas.width()));
    let band = radius.max(edge);
    for y in rows {
        let in_band = y < rect.y + band || y >= rect.bottom() - band;
        if !in_band {
            // Away from the corners: the edges and the fill, whole pixels.
            if let Some((color, _)) = border {
                let left = (rect.x, edge.min(rect.w));
                let right = (rect.right() - edge, edge.min(rect.w));
                canvas.fill(left.0, y, left.1, 1, color);
                canvas.fill(right.0, y, right.1, 1, color);
            }
            if let Some(color) = fill {
                if color[3] == u8::MAX {
                    canvas.fill(rect.x + edge, y, rect.w - TWICE * edge, 1, color);
                } else {
                    for x in (rect.x + edge).max(0)..(rect.right() - edge).min(columns.end) {
                        lay(canvas, x, y, color, 1.0);
                    }
                }
            }
            continue;
        }
        for x in columns.clone() {
            let point = (x as f32 + HALF, y as f32 + HALF);
            let outer = box_distance(point, center, half, radius as f32);
            let outside = (HALF - outer).clamp(0.0, 1.0);
            if outside <= 0.0 {
                continue;
            }
            match border {
                Some((color, _)) if edge > 0 => {
                    let inner_radius = (radius - edge).max(0) as f32;
                    let inner_half = (half.0 - edge as f32, half.1 - edge as f32);
                    let inner = box_distance(point, center, inner_half, inner_radius);
                    let inside = (HALF - inner).clamp(0.0, 1.0);
                    match fill {
                        // The edge, then the fill over what lies inside it.
                        Some(fill) => {
                            lay(canvas, x, y, color, outside);
                            lay(canvas, x, y, fill, inside);
                        }
                        // An outline alone: only its ring, the inside left as it was.
                        None => lay(canvas, x, y, color, outside - inside),
                    }
                }
                _ => {
                    if let Some(fill) = fill {
                        lay(canvas, x, y, fill, outside);
                    }
                }
            }
        }
    }
}

/// Draws the edge of `rect` in `ink`, `edge` pixels thick inside it, its corners rounded by
/// `radius`, dashed along its length: from the start of its top side, round the corners, `dash`
/// pixels drawn, then `dash` left. Smoothed as [`rounded`]; only the ring of the edge is visited.
pub fn dashed(canvas: &mut Canvas, rect: Rect, radius: i64, (ink, edge, dash): (Pixel, i64, i64)) {
    if rect.w <= 0 || rect.h <= 0 {
        return;
    }
    let radius = radius.clamp(0, rect.w.min(rect.h) / HALVES);
    let edge = edge.clamp(1, rect.w.min(rect.h));
    let dash = dash.max(1) as f32;
    let (center, half) = centre_and_half(rect);
    let inner_half = (half.0 - edge as f32, half.1 - edge as f32);
    let (r, inner_radius) = (radius as f32, (radius - edge).max(0) as f32);
    // The straight lengths between the corners' circles, and a quarter of a circle.
    let (left, top) = (rect.x as f32 + r, rect.y as f32 + r);
    let (right, bottom) = (rect.right() as f32 - r, rect.bottom() as f32 - r);
    let (across, down) = (right - left, bottom - top);
    let quarter = std::f32::consts::FRAC_PI_2 * r;
    let turned = |(x, y): (f32, f32), corner: (f32, f32)| r * (y - corner.1).atan2(x - corner.0);
    // How far along the edge, clockwise from the start of its top side, the point `p` lies.
    let along = |p: (f32, f32)| -> f32 {
        let (x, y) = p;
        let (in_across, in_down) = ((left..=right).contains(&x), (top..=bottom).contains(&y));
        match (in_across, in_down, x < center.0, y < center.1) {
            (true, _, _, true) => x - left,
            (true, _, _, false) => across + TWICE_F32 * quarter + down + (right - x),
            (false, true, false, _) => across + quarter + (y - top),
            (false, true, true, _) => {
                TWICE_F32 * across + THREE_CORNERS * quarter + down + (bottom - y)
            }
            (false, false, false, true) => across + turned(p, (right, top)) + quarter,
            (false, false, false, false) => across + quarter + down + turned(p, (right, bottom)),
            (false, false, true, false) => {
                TWICE_F32 * across + quarter + down + turned(p, (left, bottom))
            }
            (false, false, true, true) => {
                TWICE_F32 * across
                    + THREE_CORNERS * quarter
                    + TWICE_F32 * down
                    + turned(p, (left, top))
                    + TWICE_F32 * quarter
            }
        }
    };
    let visit = |canvas: &mut Canvas, x: i64, y: i64| {
        let point = (x as f32 + HALF, y as f32 + HALF);
        let outside = (HALF - box_distance(point, center, half, r)).clamp(0.0, 1.0);
        let inside = (HALF - box_distance(point, center, inner_half, inner_radius)).clamp(0.0, 1.0);
        if outside - inside > 0.0 && (along(point) / dash) as i64 % DASH_AND_GAP == 0 {
            lay(canvas, x, y, ink, outside - inside);
        }
    };
    let band = radius.max(edge);
    let rows = rect.y.max(0)..rect.bottom().min(i64::from(canvas.height()));
    for y in rows {
        if y < rect.y + band || y >= rect.bottom() - band {
            for x in rect.x..rect.right() {
                visit(canvas, x, y);
            }
        } else {
            for x in (rect.x..rect.x + edge).chain(rect.right() - edge..rect.right()) {
                visit(canvas, x, y);
            }
        }
    }
}

/// The frame of a field at `rect`: the surface, its edge (in `edge` if given, else the color of
/// edges), small corners; faded when it cannot be played. One drawing for every field.
pub fn field_frame(
    canvas: &mut Canvas,
    look: &Look,
    rect: Rect,
    disabled: bool,
    edge: Option<Pixel>,
) {
    rounded(
        canvas,
        rect,
        look.radius_small,
        Some(look.faded(look.surface, disabled)),
        Some((
            look.faded(edge.unwrap_or(look.field_edge), disabled),
            look.edge,
        )),
    );
}

/// The edge of the part of a window the keys are on, around `rect`: the ink a field typed in puts
/// on its edge, clear of the part by a point, so that it shows on a part of any ground.
pub fn keyed_edge(canvas: &mut Canvas, look: &Look, rect: Rect) {
    rounded(
        canvas,
        rect.inset(-TWICE * look.edge),
        look.radius_middle,
        None,
        Some((look.text, look.edge)),
    );
}

/// The frame of a surface of its own (a list, a menu, a submenu, a picker in a window of the
/// system without a frame) at `rect`, its whole canvas: the surface and its one edge, its corners
/// those of a menu, what lies outside them clear ([`super::Floating`]). One drawing for every
/// surface.
pub fn surface_frame(canvas: &mut Canvas, look: &Look, rect: Rect) {
    floating_frame(canvas, look, rect, corners(look, false));
}

/// The frame of a bubble of help in its window of the system at `rect`: as [`surface_frame`], its
/// corners those of a bubble.
pub fn bubble_frame(canvas: &mut Canvas, look: &Look, rect: Rect) {
    floating_frame(canvas, look, rect, corners(look, true));
}

/// The radius of the corners of what floats: a bubble of help's when `bubble`, every other
/// surface's otherwise; its frame and its shadow share it.
const fn corners(look: &Look, bubble: bool) -> i64 {
    if bubble {
        look.radius_middle
    } else {
        look.radius_large
    }
}

/// The frame of what floats, its corners of `radius`.
fn floating_frame(canvas: &mut Canvas, look: &Look, rect: Rect, radius: i64) {
    rounded(
        canvas,
        rect,
        radius,
        Some(look.surface),
        Some((look.border, look.edge)),
    );
}

/// Fixed (math): the shadow of a page fades over twice the radius of its blur, half inside
/// the edge of its box and half outside, the reach [`Shadow::draw`] takes as its blur.
const BLUR_REACH: i64 = 2;

/// Draws a surface that floats into the whole of its window, `canvas`, by `draw` (which draws it at
/// (0, 0) of the canvas it is given, `size` large) and gives its size. The surface is drawn into
/// `content`, cleared first, its corners left clear; then the window is cleared, the shadow of the
/// surface laid by `shadow` in the margins of [`super::Floating::margins`], and the surface laid
/// over it, its clear pixels showing what lies under; every pixel premultiplied by its alpha, as
/// the window, whose layer is not opaque, presents it. The shadow takes the corners of the
/// surface: those of a bubble of help when `bubble`, of every other surface otherwise
/// (`corners`).
///
/// Cost: two clearings and one laying, the shadow over the window. No allocation once `content`
/// holds the largest surface.
pub fn floating(
    (canvas, content, shadow): (&mut Canvas, &mut Canvas, &mut Shadow),
    (look, bubble): (&Look, bool),
    draw: &mut dyn FnMut(&mut Canvas, (i64, i64)),
) -> (i64, i64) {
    let whole = (i64::from(canvas.width()), i64::from(canvas.height()));
    let (left, top, right, bottom) = look.floating.margins();
    let size = (
        (whole.0 - left - right).max(1),
        (whole.1 - top - bottom).max(1),
    );
    content.resize(
        u32::try_from(size.0).unwrap_or(1),
        u32::try_from(size.1).unwrap_or(1),
    );
    content.fill(0, 0, size.0, size.1, CLEAR);
    draw(content, size);
    canvas.fill(0, 0, whole.0, whole.1, CLEAR);
    let surface = Rect::new(left, top, size.0, size.1);
    let (color, blur, drop) = look.floating.shadow;
    shadow.draw(
        canvas,
        surface,
        corners(look, bubble),
        (blur * BLUR_REACH, drop),
        color,
    );
    canvas.lay_over(content, (left, top));
    size
}

/// Fixed (format): a pixel that shows what lies under it.
const CLEAR: Pixel = [0, 0, 0, 0];

/// The ground of a line or a tile chosen at `rect`: the soft accent, its corners of `radius`. One
/// drawing for every row of a tree, line of a table and tile.
pub fn chosen(canvas: &mut Canvas, look: &Look, rect: Rect, radius: i64) {
    rounded(canvas, rect, radius, Some(look.accent_soft), None);
}

/// The centre of `rect` and its half size, in fractions of a pixel: where a shape drawn by its
/// distance is measured from. The centre is the rectangle's ([`Rect::centre`]).
fn centre_and_half(rect: Rect) -> ((f32, f32), (f32, f32)) {
    let (x, y) = rect.centre();
    (
        (x as f32, y as f32),
        (rect.w as f32 * HALF, rect.h as f32 * HALF),
    )
}

/// The ground of a line of a list chosen at `line` (a row of a tree, a line of a table): as
/// [`chosen`], small corners, a point clear of the lines above and under.
pub fn chosen_line(canvas: &mut Canvas, look: &Look, line: Rect) {
    let clear = look.row_clear.min(line.h / HALVES);
    let ground = line.inset_y(clear);
    chosen(canvas, look, ground, look.radius_small);
}

/// Limits what is drawn to `rect` (within the clip already set); gives the clip before, for
/// `Canvas::restore`: a list that scrolls draws its lines cut at its edges.
pub fn clip(canvas: &mut Canvas, rect: Rect) -> crate::canvas::Clip {
    canvas.clip_to((rect.x, rect.y, rect.w, rect.h))
}

/// Greys what is drawn in `rect` over `ground`, as a control that cannot be played is faded: the
/// ground laid over it at the opacity of what cannot be played.
pub fn grey(canvas: &mut Canvas, look: &Look, rect: Rect, ground: Pixel) {
    let coverage = u8::MAX - look.disabled_opacity;
    let (width, height) = (i64::from(canvas.width()), i64::from(canvas.height()));
    for y in rect.y.max(0)..rect.bottom().min(height) {
        for x in rect.x.max(0)..rect.right().min(width) {
            canvas.blend(x, y, ground, coverage);
        }
    }
}

/// A disc of `color` centered at `x`, `y` (in pixels) of `radius`, smoothed.
pub fn disc(canvas: &mut Canvas, (x, y): (f32, f32), radius: f32, color: Pixel) {
    let reach = radius + 1.0;
    let rows = ((y - reach).floor() as i64).max(0)
        ..((y + reach).ceil() as i64).min(i64::from(canvas.height()));
    let columns = ((x - reach).floor() as i64).max(0)
        ..((x + reach).ceil() as i64).min(i64::from(canvas.width()));
    for row in rows {
        for column in columns.clone() {
            let distance = (column as f32 + HALF - x).hypot(row as f32 + HALF - y) - radius;
            lay(canvas, column, row, color, HALF - distance);
        }
    }
}

/// A segment of `color` from `from` to `to` (in pixels), `width` pixels thick, its ends round,
/// smoothed.
pub fn segment(
    canvas: &mut Canvas,
    (from, to): ((f32, f32), (f32, f32)),
    width: f32,
    color: Pixel,
) {
    let half = width * HALF;
    let reach = half + 1.0;
    let rows = ((from.1.min(to.1) - reach).floor() as i64).max(0)
        ..((from.1.max(to.1) + reach).ceil() as i64).min(i64::from(canvas.height()));
    let columns = ((from.0.min(to.0) - reach).floor() as i64).max(0)
        ..((from.0.max(to.0) + reach).ceil() as i64).min(i64::from(canvas.width()));
    let along = (to.0 - from.0, to.1 - from.1);
    let length = along.0 * along.0 + along.1 * along.1;
    for row in rows {
        for column in columns.clone() {
            let point = (column as f32 + HALF - from.0, row as f32 + HALF - from.1);
            let t = if length > 0.0 {
                ((point.0 * along.0 + point.1 * along.1) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let distance = (point.0 - t * along.0).hypot(point.1 - t * along.1) - half;
            lay(canvas, column, row, color, HALF - distance);
        }
    }
}

/// What a shadow is made of: the size of its box, its corners, its blur, its drop and the alpha of
/// its colour. A shadow of the same makings is the same mask wherever it lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ShadowMaking {
    size: (i64, i64),
    radius: i64,
    blur: i64,
    drop: i64,
    alpha: u8,
}

/// The soft shadow of a box, one component for every shadow drawn: its mask (how much of its
/// colour each pixel around the box takes) made once, and kept while the box keeps its size, its
/// corners, its blur, its drop and its alpha; each image only lays the mask where the box lies.
/// Under the box itself the mask is empty, and never walked: each row keeps the two spans where
/// the shadow shows.
#[derive(Debug, Default)]
pub struct Shadow {
    /// What the mask was made for.
    making: Option<ShadowMaking>,
    /// The width of the mask, in pixels: the box and its blur on each side.
    width: i64,
    /// The amount of the colour each pixel takes, rows packed.
    amounts: Vec<u8>,
    /// For each row, the two spans of columns (start, end) where some pixel takes some colour.
    spans: Vec<[(i64, i64); ROW_SPANS]>,
    /// The masks made, for the tests.
    #[cfg(test)]
    made: u64,
}

impl Shadow {
    /// The rectangle of the shadow of `rect`, dropped by `drop` and blurred over `blur` pixels.
    pub fn area(rect: Rect, (blur, drop): (i64, i64)) -> Rect {
        let spread = rect.inset(-blur.max(1));
        Rect {
            y: spread.y + drop,
            ..spread
        }
    }

    /// Lays the soft shadow of `rect` (corners of `radius`), dropped by `drop` and blurred over
    /// `blur` pixels, in `color` (its alpha the darkest it gets), within the clip of `canvas`.
    ///
    /// Cost: one blending per pixel of the shadow outside the box, none under it; the mask made
    /// again only when the makings changed (off the images then: it may allocate past the
    /// largest mask held). No allocation otherwise.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        rect: Rect,
        radius: i64,
        (blur, drop): (i64, i64),
        color: Pixel,
    ) {
        let making = ShadowMaking {
            size: (rect.w, rect.h),
            radius,
            blur: blur.max(1),
            drop,
            alpha: color[3],
        };
        if self.making != Some(making) {
            self.make(making);
        }
        let Rect {
            x: left, y: top, ..
        } = Self::area(rect, (blur, drop));
        let width = self.width as usize;
        for (row, spans) in self.spans.iter().enumerate() {
            let y = top + row as i64;
            let amounts = &self.amounts[row * width..][..width];
            for &(start, end) in spans {
                // The span cut to the clip once, its pixels then laid with no bound to check.
                let Some((from, pixels)) = canvas.span_mut(y, left + start, end - start) else {
                    continue;
                };
                let amounts = &amounts[(from - left) as usize..][..pixels.len()];
                for (pixel, &amount) in pixels.iter_mut().zip(amounts) {
                    if amount > 0 {
                        *pixel = mix(*pixel, color, amount);
                    }
                }
            }
        }
    }

    /// Makes the mask of `making`: each pixel of the box and its blur takes the colour by a
    /// smooth fall from the edge of the box, dropped, to the end of the blur, none under the box
    /// itself (its rounded corners show it).
    fn make(&mut self, making: ShadowMaking) {
        let ShadowMaking {
            size: (w, h),
            radius,
            blur,
            drop,
            alpha,
        } = making;
        let width = (w + TWICE * blur).max(0);
        let height = (h + TWICE * blur).max(0);
        self.width = width;
        self.amounts.clear();
        self.amounts.resize((width * height) as usize, 0);
        self.spans.clear();
        // Every place below is taken from the top left corner of the box, so that a shadow of
        // the same makings is the same wherever it lies.
        let half = (w as f32 * HALF, h as f32 * HALF);
        let center = (half.0, drop as f32 + half.1);
        let resting = (center.0, center.1 - drop as f32);
        let spread = blur as f32;
        for row in 0..height {
            let y = drop - blur + row;
            let line = &mut self.amounts[(row * width) as usize..][..width as usize];
            for column in 0..width {
                let x = column - blur;
                // Under the box itself, hidden by it; under its rounded corners, shown.
                let point = (x as f32 + HALF, y as f32 + HALF);
                if box_distance(point, resting, half, radius as f32) < -HALF {
                    continue;
                }
                let distance = box_distance(point, center, half, radius as f32);
                // A smooth fall from the edge of the box to the end of the blur.
                let t = ((distance + spread * HALF) / spread).clamp(0.0, 1.0);
                let weight = 1.0 - t * t * (SMOOTH_STEP_RISE - TWICE_F32 * t);
                line[column as usize] = (weight.clamp(0.0, 1.0) * f32::from(alpha)).round() as u8;
            }
            self.spans.push(spans_of(line));
        }
        self.making = Some(making);
        #[cfg(test)]
        {
            self.made += 1;
        }
    }
}

/// The two spans of `line` that hold every amount above zero: from its first to its last, the
/// longest run of zeros between them left out (the box under it).
fn spans_of(line: &[u8]) -> [(i64, i64); ROW_SPANS] {
    let Some(first) = line.iter().position(|amount| *amount > 0) else {
        return [(0, 0), (0, 0)];
    };
    let last = line.iter().rposition(|amount| *amount > 0).unwrap_or(first) + 1;
    let (mut gap, mut run_start) = ((last, last), None);
    for (at, amount) in line.iter().enumerate().take(last).skip(first) {
        match (*amount == 0, run_start) {
            (true, None) => run_start = Some(at),
            (false, Some(from)) => {
                if at - from > gap.1 - gap.0 {
                    gap = (from, at);
                }
                run_start = None;
            }
            _ => {}
        }
    }
    let (first, last, gap) = (first as i64, last as i64, (gap.0 as i64, gap.1 as i64));
    if gap.0 >= last {
        [(first, last), (last, last)]
    } else {
        [(first, gap.0), (gap.1, last)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::rgb;
    use crate::widgets::test_kit::filled_canvas;

    #[test]
    fn a_rounded_box_has_its_edge_its_fill_and_soft_corners() {
        let mut canvas = filled_canvas(40, 30, rgb(0, 0, 0));
        let red = rgb(255, 0, 0);
        let blue = rgb(0, 0, 255);
        rounded(
            &mut canvas,
            Rect::new(5, 5, 30, 20),
            6,
            Some(blue),
            Some((red, 1)),
        );
        assert_eq!(canvas.pixel(20, 15), Some(blue), "inside");
        assert_eq!(canvas.pixel(5, 15), Some(red), "the left edge");
        assert_eq!(canvas.pixel(20, 5), Some(red), "the top edge");
        assert_eq!(canvas.pixel(5, 5), Some(rgb(0, 0, 0)), "the corner is cut");
        assert_eq!(canvas.pixel(4, 15), Some(rgb(0, 0, 0)), "nothing outside");
        let corner = canvas.pixel(6, 7).unwrap_or_default();
        assert!(
            corner[2] > 0 && corner[2] < 255,
            "a smoothed corner: {corner:?}"
        );
        // Out of the canvas: nothing fails.
        rounded(
            &mut canvas,
            Rect::new(-50, -50, 300, 300),
            8,
            Some(blue),
            Some((red, 2)),
        );
        rounded(&mut canvas, Rect::new(10, 10, 0, 5), 8, Some(blue), None);
    }

    #[test]
    fn an_outline_alone_leaves_the_inside_of_its_corners_as_it_was() {
        let mut canvas = filled_canvas(60, 40, rgb(0, 0, 0));
        let red = rgb(255, 0, 0);
        rounded(
            &mut canvas,
            Rect::new(5, 5, 50, 30),
            8,
            None,
            Some((red, 1)),
        );
        assert_eq!(canvas.pixel(30, 5), Some(red), "the top edge");
        for y in 6..13 {
            assert_eq!(
                canvas.pixel(30, y),
                Some(rgb(0, 0, 0)),
                "inside, in the rows of the corners, at {y}"
            );
        }
        assert_eq!(canvas.pixel(30, 20), Some(rgb(0, 0, 0)), "inside");
    }

    #[test]
    fn a_disc_and_a_shadow_are_smoothed() {
        let mut round = filled_canvas(40, 40, rgb(0, 0, 0));
        disc(&mut round, (20.0, 20.0), 6.0, rgb(255, 255, 255));
        assert_eq!(round.pixel(20, 20), Some(rgb(255, 255, 255)));
        assert_eq!(round.pixel(20, 30), Some(rgb(0, 0, 0)));
        let mut lit = filled_canvas(60, 60, rgb(0, 0, 0));
        lit.fill(0, 0, 60, 60, rgb(200, 200, 200));
        Shadow::default().draw(
            &mut lit,
            Rect::new(20, 20, 20, 20),
            4,
            (10, 4),
            [0, 0, 0, 140],
        );
        let near = lit.pixel(30, 44).unwrap_or_default();
        let far = lit.pixel(30, 58).unwrap_or_default();
        assert!(near[0] < far[0], "darker near the box: {near:?} {far:?}");
    }

    /// The runs of pixels of `color` along the row `y` of `canvas`, from its left to `end`.
    fn runs_of(canvas: &Canvas, y: i64, end: i64, color: Pixel) -> Vec<i64> {
        let mut runs = Vec::new();
        let mut run = 0;
        for x in 0..end {
            if canvas.pixel(x, y) == Some(color) {
                run += 1;
            } else if run > 0 {
                runs.push(run);
                run = 0;
            }
        }
        if run > 0 {
            runs.push(run);
        }
        runs
    }

    #[test]
    fn a_floating_surface_has_its_four_corners_clear_and_one_edge_and_its_shadow_around() {
        let look = crate::widgets::test_kit::look(2.0);
        let (left, top, right, bottom) = look.floating.margins();
        let size = (240, 160);
        let mut window = filled_canvas(
            u32::try_from(size.0 + left + right).unwrap_or(1),
            u32::try_from(size.1 + top + bottom).unwrap_or(1),
            rgb(0, 0, 0),
        );
        let mut content = filled_canvas(1, 1, rgb(0, 0, 0));
        let mut shadow = Shadow::default();
        let drawn = floating(
            (&mut window, &mut content, &mut shadow),
            (&look, false),
            &mut |canvas, size| {
                surface_frame(canvas, &look, Rect::new(0, 0, size.0, size.1));
            },
        );
        assert_eq!(drawn, size, "the surface inside the margins of its shadow");
        // The surface alone: its four corners clear, its middle the surface.
        for (x, y) in [
            (0, 0),
            (size.0 - 1, 0),
            (0, size.1 - 1),
            (size.0 - 1, size.1 - 1),
        ] {
            assert_eq!(
                content.pixel(x, y).map(|pixel| pixel[3]),
                Some(0),
                "{x}, {y}"
            );
        }
        assert_eq!(content.pixel(size.0 / 2, size.1 / 2), Some(look.surface));
        // In its window: the corners of the window clear, the corners of the surface showing
        // the shadow alone (black, premultiplied), never opaque.
        assert_eq!(window.pixel(0, 0), Some([0, 0, 0, 0]));
        let corner = window.pixel(left, top + size.1 - 1).unwrap_or_default();
        assert!(
            corner[3] < u8::MAX && corner[..3] == [0, 0, 0],
            "{corner:?}"
        );
        let under = window
            .pixel(left + size.0 / 2, top + size.1 + look.floating.shadow.2)
            .unwrap_or_default();
        assert!(under[3] > 0, "a shadow under the surface: {under:?}");
        // One edge, of one width, across the middle row: never a second ring.
        let middle = top + size.1 / 2;
        assert_eq!(
            runs_of(&window, middle, left + size.0 / 2, look.border),
            vec![look.edge]
        );
    }

    #[test]
    fn a_bubble_of_help_casts_the_shadow_of_its_own_corners() {
        let look = crate::widgets::test_kit::look(2.0);
        let (left, top, right, bottom) = look.floating.margins();
        let size = (200, 60);
        let whole = (size.0 + left + right, size.1 + top + bottom);
        let sized = || {
            filled_canvas(
                u32::try_from(whole.0).unwrap_or(1),
                u32::try_from(whole.1).unwrap_or(1),
                rgb(0, 0, 0),
            )
        };
        let mut window = sized();
        let mut content = filled_canvas(1, 1, rgb(0, 0, 0));
        let mut shadow = Shadow::default();
        floating(
            (&mut window, &mut content, &mut shadow),
            (&look, true),
            &mut |canvas, size| {
                bubble_frame(canvas, &look, Rect::new(0, 0, size.0, size.1));
            },
        );
        // The same bubble laid by hand over the shadow of a box of the corners of a bubble.
        let mut expected = sized();
        expected.fill(0, 0, whole.0, whole.1, CLEAR);
        let (color, blur, drop) = look.floating.shadow;
        let surface = Rect::new(left, top, size.0, size.1);
        let reach = blur * BLUR_REACH;
        Shadow::default().draw(
            &mut expected,
            surface,
            look.radius_middle,
            (reach, drop),
            color,
        );
        expected.lay_over(&content, (left, top));
        assert!(window.bytes() == expected.bytes());
    }

    /// The shadow as it was drawn before its mask was kept: each pixel of the box and its blur
    /// worked out at every image. The reference the kept mask must give again, byte for byte.
    fn shadow_by_pixel(
        canvas: &mut Canvas,
        rect: Rect,
        radius: i64,
        (blur, drop): (i64, i64),
        color: Pixel,
    ) {
        let blur = blur.max(1);
        let (centre, half) = centre_and_half(rect);
        let center = (centre.0, centre.1 + drop as f32);
        let rows = (rect.y + drop - blur).max(0)
            ..(rect.bottom() + drop + blur).min(i64::from(canvas.height()));
        let columns = (rect.x - blur).max(0)..(rect.right() + blur).min(i64::from(canvas.width()));
        let spread = blur as f32;
        let resting = (center.0, center.1 - drop as f32);
        for y in rows {
            for x in columns.clone() {
                let point = (x as f32 + HALF, y as f32 + HALF);
                if box_distance(point, resting, half, radius as f32) < -HALF {
                    continue;
                }
                let distance = box_distance(point, center, half, radius as f32);
                let t = ((distance + spread / 2.0) / spread).clamp(0.0, 1.0);
                let weight = 1.0 - t * t * (3.0 - 2.0 * t);
                lay(canvas, x, y, color, weight);
            }
        }
    }

    /// The shadows the editor draws, and some at the edges of the canvas, under a clip, of odd
    /// sizes, of corners larger than the box: the kept mask lays the same bytes as the shadow
    /// worked out pixel by pixel, the same box moved included.
    #[test]
    fn a_kept_shadow_lays_the_same_bytes_as_one_worked_out_pixel_by_pixel() {
        let look = crate::widgets::test_kit::look(2.0);
        let (furniture, blur, drop) = look.furniture_shadow;
        let (floating_colour, floating_blur, floating_drop) = look.floating.shadow;
        let cases = [
            (
                Rect::new(40, 30, 700, 88),
                look.radius_large,
                (blur, drop),
                furniture,
            ),
            (
                Rect::new(-5, 50, 88, 600),
                look.radius_large,
                (blur, drop),
                furniture,
            ),
            (
                Rect::new(200, 120, 480, 300),
                look.radius_middle,
                (floating_blur * BLUR_REACH, floating_drop),
                floating_colour,
            ),
            (Rect::new(790, 590, 61, 33), 40, (7, -3), [10, 20, 30, 200]),
            (Rect::new(10, 10, 5, 3), 0, (0, 0), [0, 0, 0, 255]),
        ];
        let ground = |canvas: &mut Canvas| {
            for y in 0..600 {
                canvas.fill(0, y, 800, 1, crate::canvas::rgb((y % 256) as u8, 90, 160));
            }
        };
        for (rect, radius, blur, color) in cases {
            for clipped in [false, true] {
                let mut kept = filled_canvas(800, 600, rgb(0, 0, 0));
                let mut expected = filled_canvas(800, 600, rgb(0, 0, 0));
                ground(&mut kept);
                ground(&mut expected);
                let clip = Rect::new(100, 60, 500, 400);
                if clipped {
                    let _ = super::clip(&mut kept, clip);
                    let _ = super::clip(&mut expected, clip);
                }
                let mut shadow = Shadow::default();
                shadow.draw(&mut kept, rect, radius, blur, color);
                shadow_by_pixel(&mut expected, rect, radius, blur, color);
                assert!(
                    kept.bytes() == expected.bytes(),
                    "{rect:?}, clipped {clipped}"
                );
                // The same box elsewhere: the mask kept, the same bytes.
                let moved = Rect::new(rect.x + 37, rect.y - 11, rect.w, rect.h);
                shadow.draw(&mut kept, moved, radius, blur, color);
                shadow_by_pixel(&mut expected, moved, radius, blur, color);
                assert!(
                    kept.bytes() == expected.bytes(),
                    "{moved:?}, clipped {clipped}"
                );
            }
        }
    }

    /// The mask is made once while the box keeps its size, its corners, its blur, its drop and
    /// its alpha, wherever it lies and whatever the canvas under it; made again when one of them
    /// changes; and laid with no allocation.
    #[test]
    fn a_shadow_is_not_made_again_while_nothing_it_hangs_on_changes() {
        let mut canvas = filled_canvas(400, 300, rgb(0, 0, 0));
        let mut shadow = Shadow::default();
        let rect = Rect::new(20, 20, 200, 44);
        let color = [0, 0, 0, 64];
        shadow.draw(&mut canvas, rect, 20, (4, 2), color);
        assert_eq!(shadow.made, 1);
        let laid = allocation_counter::measure(|| {
            for step in 0..10 {
                let moved = Rect::new(20 + step, 20 + 2 * step, 200, 44);
                shadow.draw(&mut canvas, moved, 20, (4, 2), [9, 9, 9, 64]);
            }
        });
        assert_eq!(shadow.made, 1, "moved, its colour but alpha changed: kept");
        assert_eq!(laid.count_total, 0, "laid with no allocation");
        shadow.draw(&mut canvas, Rect::new(20, 20, 201, 44), 20, (4, 2), color);
        assert_eq!(shadow.made, 2, "another size");
        shadow.draw(
            &mut canvas,
            Rect::new(20, 20, 201, 44),
            20,
            (4, 2),
            [0, 0, 0, 65],
        );
        assert_eq!(shadow.made, 3, "another alpha");
    }

    /// The time of the shadow of the bars over the view of a window filling a screen of 4112 by
    /// 2580 pixels, and of a list floating in its window, before and after the mask is kept:
    /// printed, not held to a bound.
    #[test]
    #[ignore = "a measure, run by hand"]
    fn the_shadow_of_the_bars_of_a_full_screen_view_timed() {
        let look = crate::widgets::test_kit::look(2.0);
        let (color, blur, drop) = look.furniture_shadow;
        let bars = [Rect::new(32, 140, 88, 900), Rect::new(140, 140, 1400, 88)];
        let mut screen = filled_canvas(4112, 2580, rgb(0, 0, 0));
        let rounds = 1000;
        let began = std::time::Instant::now();
        for _ in 0..rounds {
            for bar in bars {
                shadow_by_pixel(&mut screen, bar, look.radius_large, (blur, drop), color);
            }
        }
        let before = began.elapsed() / rounds;
        let mut shadows = [Shadow::default(), Shadow::default()];
        let began = std::time::Instant::now();
        for _ in 0..rounds {
            for (bar, shadow) in bars.into_iter().zip(&mut shadows) {
                shadow.draw(&mut screen, bar, look.radius_large, (blur, drop), color);
            }
        }
        let after = began.elapsed() / rounds;
        println!("the shadow of the two bars: {before:?} worked out, {after:?} kept");
        // A list floating in its window, 480 by 600 pixels, its shadow in the margins.
        let (color, blur, drop) = look.floating.shadow;
        let (blur, list) = (blur * BLUR_REACH, Rect::new(200, 200, 480, 600));
        let mut window = filled_canvas(880, 1000, rgb(0, 0, 0));
        let began = std::time::Instant::now();
        for _ in 0..rounds {
            shadow_by_pixel(&mut window, list, look.radius_middle, (blur, drop), color);
        }
        let before = began.elapsed() / rounds;
        let mut shadow = Shadow::default();
        let began = std::time::Instant::now();
        for _ in 0..rounds {
            shadow.draw(&mut window, list, look.radius_middle, (blur, drop), color);
        }
        let after = began.elapsed() / rounds;
        println!("the shadow of a floating list: {before:?} worked out, {after:?} kept");
    }

    /// The grounds a person chooses are the ones drawn: the frame between the panes, the panel, and
    /// what floats over it (`controls.look.chassis`, `.panel`, `.surface`). Fault to see failing:
    /// one of the three taken from the colours of the theme.
    #[test]
    fn the_grounds_a_person_chooses_are_the_ones_drawn() {
        use crate::widgets::{ImagePane, PaneLayout, PaneSplit, SystemLook};
        let values = crate::settings::LookValues {
            chassis: 0x10_20_30,
            panel: 0x40_50_60,
            surface: 0x70_80_90,
            ..crate::settings::LookValues::default()
        };
        let look = Look::chart(&values, &SystemLook::default(), 1.0);
        let text = crate::widgets::test_kit::text(1.0);
        let mut canvas = filled_canvas(400, 300, rgb(0, 0, 0));
        let whole = Rect::new(0, 0, 400, 300);
        let mut split = PaneSplit::new(PaneLayout::Four, 0.5);
        split.draw(&mut canvas, &look, whole);
        for (_, gutter) in split.lay(&look, whole).gutters() {
            let (x, y) = gutter.middle_px();
            assert_eq!(canvas.pixel(x, y), Some(rgb(0x10, 0x20, 0x30)));
        }
        let mut pane = ImagePane::new();
        assert_eq!(pane.show((1, 1), &[255; 4]), Ok(()));
        let room = Rect::new(0, 0, 100, 20);
        pane.draw(
            &mut canvas,
            (&text, &look),
            room,
            (crate::icons::Icon::Cube, ""),
        );
        assert_eq!(canvas.pixel(0, 0), Some(rgb(0x40, 0x50, 0x60)));
        surface_frame(&mut canvas, &look, Rect::new(100, 100, 100, 100));
        assert_eq!(canvas.pixel(150, 150), Some(rgb(0x70, 0x80, 0x90)));
    }
}

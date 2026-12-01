//! The shapes the controls are drawn with, smoothed: a box with rounded corners and an edge, a
//! disc, the soft shadow of what floats. Each pixel is covered by the signed distance from its
//! center to the shape; the inside of a box away from its corners is filled row by row.

use super::{Look, Rect};
use crate::canvas::{Canvas, Pixel};

/// Fixed (geometry): half a pixel, the reach of the smoothing on each side of an edge.
const HALF: f32 = 0.5;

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
pub(crate) fn rounded(
    canvas: &mut Canvas,
    rect: Rect,
    radius: i64,
    fill: Option<Pixel>,
    border: Option<(Pixel, i64)>,
) {
    if rect.w <= 0 || rect.h <= 0 {
        return;
    }
    let radius = radius.clamp(0, rect.w.min(rect.h) / 2);
    let edge = border.map_or(0, |(_, edge)| edge.max(0));
    let center = (
        rect.x as f32 + rect.w as f32 / 2.0,
        rect.y as f32 + rect.h as f32 / 2.0,
    );
    let half = (rect.w as f32 / 2.0, rect.h as f32 / 2.0);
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
                    canvas.fill(rect.x + edge, y, rect.w - 2 * edge, 1, color);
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

/// The frame of a field at `rect`: the surface, its edge (in `edge` if given, else the color of
/// edges), small corners; faded when it cannot be played. One drawing for every field.
pub(crate) fn field_frame(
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

/// The frame of a surface of its own (a list, a picker, a tooltip in a window of the system
/// without a frame) at `rect`, its whole canvas: the surface and its edge; its shadow is the
/// system's. One drawing for every surface.
pub(crate) fn surface_frame(canvas: &mut Canvas, look: &Look, rect: Rect) {
    rounded(
        canvas,
        rect,
        0,
        Some(look.surface),
        Some((look.border, look.edge)),
    );
}

/// The ground of a line or a tile chosen at `rect`: the soft accent, its corners of `radius`. One
/// drawing for every row of a tree, line of a table and tile.
pub(crate) fn chosen(canvas: &mut Canvas, look: &Look, rect: Rect, radius: i64) {
    rounded(canvas, rect, radius, Some(look.accent_soft), None);
}

/// Limits what is drawn to `rect` (within the clip already set); gives the clip before, for
/// `Canvas::restore`: a list that scrolls draws its lines cut at its edges.
pub(crate) fn clip(canvas: &mut Canvas, rect: Rect) -> crate::canvas::Clip {
    canvas.clip_to((rect.x, rect.y, rect.w, rect.h))
}

/// Greys what is drawn in `rect` over `ground`, as a control that cannot be played is faded: the
/// ground laid over it at the opacity of what cannot be played.
pub(crate) fn grey(canvas: &mut Canvas, look: &Look, rect: Rect, ground: Pixel) {
    let coverage = u8::MAX - look.disabled_opacity;
    let (width, height) = (i64::from(canvas.width()), i64::from(canvas.height()));
    for y in rect.y.max(0)..rect.bottom().min(height) {
        for x in rect.x.max(0)..rect.right().min(width) {
            canvas.blend(x, y, ground, coverage);
        }
    }
}

/// A disc of `color` centered at `x`, `y` (in pixels) of `radius`, smoothed.
pub(crate) fn disc(canvas: &mut Canvas, (x, y): (f32, f32), radius: f32, color: Pixel) {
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
pub(crate) fn segment(
    canvas: &mut Canvas,
    (from, to): ((f32, f32), (f32, f32)),
    width: f32,
    color: Pixel,
) {
    let half = width / 2.0;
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

/// The soft shadow of `rect` (corners of `radius`), dropped by `drop` and blurred over `blur`
/// pixels, in `color` (its alpha the darkest it gets).
pub(crate) fn shadow(
    canvas: &mut Canvas,
    rect: Rect,
    radius: i64,
    blur: i64,
    drop: i64,
    color: Pixel,
) {
    let blur = blur.max(1);
    let center = (
        rect.x as f32 + rect.w as f32 / 2.0,
        (rect.y + drop) as f32 + rect.h as f32 / 2.0,
    );
    let half = (rect.w as f32 / 2.0, rect.h as f32 / 2.0);
    let rows = (rect.y + drop - blur).max(0)
        ..(rect.bottom() + drop + blur).min(i64::from(canvas.height()));
    let columns = (rect.x - blur).max(0)..(rect.right() + blur).min(i64::from(canvas.width()));
    let spread = blur as f32;
    for y in rows {
        for x in columns.clone() {
            if rect.contains((x as f32 + HALF, y as f32 + HALF)) {
                continue;
            }
            let distance = box_distance(
                (x as f32 + HALF, y as f32 + HALF),
                center,
                half,
                radius as f32,
            );
            // A smooth fall from the edge of the box to the end of the blur.
            let t = ((distance + spread / 2.0) / spread).clamp(0.0, 1.0);
            let weight = 1.0 - t * t * (3.0 - 2.0 * t);
            lay(canvas, x, y, color, weight);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::rgb;

    fn canvas(width: u32, height: u32) -> Canvas {
        let mut canvas = Canvas::with_capacity(width as usize * height as usize);
        canvas.resize(width, height);
        canvas.fill(0, 0, i64::from(width), i64::from(height), rgb(0, 0, 0));
        canvas
    }

    #[test]
    fn a_rounded_box_has_its_edge_its_fill_and_soft_corners() {
        let mut canvas = canvas(40, 30);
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
        let mut canvas = canvas(60, 40);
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
        let mut round = canvas(40, 40);
        disc(&mut round, (20.0, 20.0), 6.0, rgb(255, 255, 255));
        assert_eq!(round.pixel(20, 20), Some(rgb(255, 255, 255)));
        assert_eq!(round.pixel(20, 30), Some(rgb(0, 0, 0)));
        let mut lit = canvas(60, 60);
        lit.fill(0, 0, 60, 60, rgb(200, 200, 200));
        shadow(
            &mut lit,
            Rect::new(20, 20, 20, 20),
            4,
            10,
            4,
            [0, 0, 0, 140],
        );
        let near = lit.pixel(30, 44).unwrap_or_default();
        let far = lit.pixel(30, 58).unwrap_or_default();
        assert!(near[0] < far[0], "darker near the box: {near:?} {far:?}");
    }
}

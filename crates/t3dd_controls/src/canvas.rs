//! An image composed on the processor, in the byte order of the layer it is presented to: blue,
//! green, red, alpha, 8 bits each, rows packed top to bottom.
//!
//! Every drawing is limited to its clip: the whole image, or a rectangle set by
//! [`Canvas::clip_to`] (within the clip before, nested by intersection) until
//! [`Canvas::restore`] gives the one before back. A list that scrolls clips to its frame; its
//! lines drawn past it are cut. The clip is the bounds every drawing checks already: none set,
//! it costs nothing more.

use crate::numbers::{HALF, HALVES, HALVES_U16, TWICE};

/// Fixed (format): the channels of a pixel, blue, green, red and alpha.
pub const CHANNELS: usize = 4;

/// One pixel: blue, green, red, alpha.
pub type Pixel = [u8; CHANNELS];

/// Fixed (format): an opaque alpha.
const OPAQUE: u8 = u8::MAX;

/// An opaque pixel of the color `red`, `green`, `blue`.
pub const fn rgb(red: u8, green: u8, blue: u8) -> Pixel {
    [blue, green, red, OPAQUE]
}

/// An opaque pixel of the colour `word`, written `0xRRGGBB` as the chart writes it.
pub const fn rgb_word(word: u32) -> Pixel {
    rgb((word >> 16) as u8, (word >> 8) as u8, word as u8)
}

/// The pixel `color` with the alpha `alpha`.
pub const fn with_alpha(color: Pixel, alpha: u8) -> Pixel {
    let [blue, green, red, _] = color;
    [blue, green, red, alpha]
}

/// An image of `width` by `height` pixels. Its storage is reserved once for the largest size it
/// will take, so that a change of size within it moves no memory.
#[derive(Debug, Default)]
pub struct Canvas {
    width: u32,
    height: u32,
    /// The pixels, the image's first, rows packed: never fewer than `width × height`. The storage
    /// once written stays written when the image shrinks, so that a larger size again need not
    /// write it before a drawing that covers it whole ([`Self::resize_filled`]).
    pixels: Vec<Pixel>,
    /// Where drawing lands: left, top, right, bottom (past the end), in pixels.
    clip: Clip,
}

/// A clip, kept by whoever set one to give the one before back ([`Canvas::restore`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[must_use = "the clip before is given back by `Canvas::restore`"]
pub struct Clip {
    left: i64,
    top: i64,
    right: i64,
    bottom: i64,
}

impl Canvas {
    /// An empty image whose storage holds `pixels` pixels.
    pub fn with_capacity(pixels: usize) -> Self {
        Self {
            width: 0,
            height: 0,
            pixels: Vec::with_capacity(pixels),
            clip: Clip::default(),
        }
    }

    /// Its width, in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Its height, in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Its bytes, rows packed top to bottom.
    pub fn bytes(&self) -> &[u8] {
        self.pixels().as_flattened()
    }

    /// Its pixels, row by row: those of the image only, not the storage reserved past it.
    pub fn pixels(&self) -> &[Pixel] {
        &self.pixels[..pixel_count(self.width, self.height)]
    }

    /// Sets its size; the pixels it had are left as they were, to be drawn over, those it gains
    /// cleared. Off the image: it allocates only past the storage reserved.
    /// The clip is the whole image again.
    pub fn resize(&mut self, width: u32, height: u32) {
        let had = pixel_count(self.width, self.height);
        // Past the storage written, `resize_kept` clears already: only the storage kept is.
        let written = self.pixels.len().min(pixel_count(width, height));
        self.resize_kept(width, height);
        if written > had {
            self.pixels[had..written].as_flattened_mut().fill(0);
        }
    }

    /// Sets its size and makes every pixel `color`, each written once: a larger size does not
    /// clear first the pixels it gains. For a drawing that grounds the image whole, as the frame of
    /// a window does after a change of its size. The clip is the whole image again.
    pub fn resize_filled(&mut self, width: u32, height: u32, color: Pixel) {
        self.resize_kept(width, height);
        self.pixels[..pixel_count(width, height)].fill(color);
    }

    /// Sets its size, the pixels of the storage left as they are, whatever they hold: the storage
    /// is written only where it never was. The clip is the whole image again.
    pub(crate) fn resize_kept(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
        let has = pixel_count(width, height);
        if has > self.pixels.len() {
            self.pixels.resize(has, Pixel::default());
        }
        self.clip = self.whole();
    }

    /// The whole image, as a clip.
    fn whole(&self) -> Clip {
        Clip {
            left: 0,
            top: 0,
            right: i64::from(self.width),
            bottom: i64::from(self.height),
        }
    }

    /// Limits every drawing to the rectangle of corner `x`, `y` and of size `width` by `height`,
    /// within the clip now; gives the clip now, for [`Self::restore`]. No allocation.
    pub fn clip_to(&mut self, (x, y, width, height): (i64, i64, i64, i64)) -> Clip {
        let before = self.clip;
        let left = x.max(before.left);
        let top = y.max(before.top);
        self.clip = Clip {
            left,
            top,
            right: x.saturating_add(width).min(before.right).max(left),
            bottom: y.saturating_add(height).min(before.bottom).max(top),
        };
        before
    }

    /// Gives back `previous`, the clip [`Self::clip_to`] gave.
    pub fn restore(&mut self, previous: Clip) {
        self.clip = previous;
    }

    /// Takes the size of `other`, and its pixels of the rectangle `area` (corner, width and
    /// height, cut to the image), but those of the rectangle `hole`, left as they are. No
    /// allocation within the storage reserved.
    ///
    /// Cost: one copy of each row of `area` in one or two runs. No allocation within the storage
    /// reserved.
    pub fn copy_around(
        &mut self,
        other: &Self,
        area: (i64, i64, i64, i64),
        hole: Option<(i64, i64, i64, i64)>,
    ) {
        if (self.width, self.height) != (other.width, other.height) {
            self.resize(other.width, other.height);
        }
        let Some((left, top, right, bottom)) = other.cut(area) else {
            return;
        };
        let stride = other.width as usize;
        // The hole cut to the image, in columns; the rows it covers.
        let hole = hole.and_then(|hole| other.cut(hole));
        for row in top..bottom {
            let start = row * stride;
            let (Some(line), Some(source)) = (
                self.pixels.get_mut(start + left..start + right),
                other.pixels.get(start + left..start + right),
            ) else {
                continue;
            };
            match hole {
                Some((hole_left, hole_top, hole_right, hole_bottom))
                    if (hole_top..hole_bottom).contains(&row) =>
                {
                    // The columns of the row before the hole, and those after it.
                    let before = hole_left.clamp(left, right) - left;
                    let after = hole_right.clamp(left, right) - left;
                    line[..before].copy_from_slice(&source[..before]);
                    line[after..].copy_from_slice(&source[after..]);
                }
                _ => line.copy_from_slice(source),
            }
        }
    }

    /// Hands the rows of the rectangle `area` (corner, width and height, cut to the image) to
    /// `row`, top to bottom, each as its bytes in the byte order of the image; the bytes handed,
    /// none when the rectangle holds no pixel. What a rectangle of an image is packed by, row after
    /// row, where the GPU reads it.
    ///
    /// Cost: one call of `row` per row of `area`, which reads the row in place; one call for all of
    /// them when they span the width of the image, its rows then lying one after the other. No
    /// allocation.
    pub fn rows_of(&self, area: (i64, i64, i64, i64), row: &mut dyn FnMut(&[u8])) -> usize {
        let Some((left, top, right, bottom)) = self.cut(area) else {
            return 0;
        };
        let stride = self.width as usize;
        if (left, right) == (0, stride) {
            if let Some(rows) = self.pixels.get(top * stride..bottom * stride) {
                row(rows.as_flattened());
            }
            return stride * CHANNELS * (bottom - top);
        }
        for line in top..bottom {
            let start = line * stride;
            if let Some(source) = self.pixels.get(start + left..start + right) {
                row(source.as_flattened());
            }
        }
        (right - left) * CHANNELS * (bottom - top)
    }

    /// The part of the rectangle `area` (corner, width and height) inside the image: its left, top,
    /// right and bottom (past the end), in pixels; none when it holds no pixel.
    fn cut(
        &self,
        (x, y, width, height): (i64, i64, i64, i64),
    ) -> Option<(usize, usize, usize, usize)> {
        let (image_width, image_height) = (i64::from(self.width), i64::from(self.height));
        let left = x.clamp(0, image_width);
        let top = y.clamp(0, image_height);
        let right = x.saturating_add(width).clamp(0, image_width);
        let bottom = y.saturating_add(height).clamp(0, image_height);
        (left < right && top < bottom).then_some((
            left as usize,
            top as usize,
            right as usize,
            bottom as usize,
        ))
    }

    /// Lays the pixels of `other` with its top left at `at`, their part inside the clip. No
    /// allocation.
    pub fn paste(&mut self, other: &Self, at: (i64, i64)) {
        self.each_clipped_row(other, at, |line, source| line.copy_from_slice(source));
    }

    /// Lays the pixels of `other`, premultiplied by their alpha, over those of this canvas with its
    /// top left at `at`, their part inside the clip: an opaque pixel replaces the one under
    /// it, a clear one leaves it, one between is laid over it. No allocation.
    pub fn lay_over(&mut self, other: &Self, at: (i64, i64)) {
        self.each_clipped_row(other, at, |line, source| {
            for (under, over) in line.iter_mut().zip(source) {
                *under = match over[3] {
                    OPAQUE => *over,
                    0 => *under,
                    alpha => over_premultiplied(*under, *over, alpha),
                };
            }
        });
    }

    /// Walks the rows of `other` laid with its top left at `x`, `y`: for each, gives `op` the
    /// pixels of this canvas inside the clip and the pixels of `other` over them, of one length.
    /// The operation is a type of its own for each caller, laid in line: no call through a
    /// pointer, no allocation.
    #[inline]
    fn each_clipped_row(
        &mut self,
        other: &Self,
        (x, y): (i64, i64),
        mut op: impl FnMut(&mut [Pixel], &[Pixel]),
    ) {
        let width = other.width as usize;
        if width == 0 {
            return;
        }
        for (row, pixels) in (0..).zip(other.pixels().chunks_exact(width)) {
            if let Some((left, line)) = self.span_mut(y + row, x, i64::from(other.width)) {
                let first = usize::try_from(left - x).unwrap_or(0);
                if let Some(source) = pixels.get(first..first + line.len()) {
                    op(line, source);
                }
            }
        }
    }

    /// The place in the storage of the pixel at `x`, `y`, if inside the clip.
    #[inline]
    fn index(&self, x: i64, y: i64) -> Option<usize> {
        let clip = self.clip;
        let inside = (clip.left..clip.right).contains(&x) && (clip.top..clip.bottom).contains(&y);
        inside.then(|| y as usize * self.width as usize + x as usize)
    }

    /// The pixel at `x`, `y`, if inside the image (whatever the clip).
    pub fn pixel(&self, x: i64, y: i64) -> Option<Pixel> {
        let inside =
            (0..i64::from(self.width)).contains(&x) && (0..i64::from(self.height)).contains(&y);
        inside.then(|| self.pixels[y as usize * self.width as usize + x as usize])
    }

    /// The rows the clip lets a drawing land on: its top, and the row past its bottom.
    pub(crate) fn clip_rows(&self) -> (i64, i64) {
        (self.clip.top, self.clip.bottom)
    }

    /// Copies the pixels of the row `from` onto the row `to`, from `x` for `width` pixels, cut to
    /// the clip; nothing when either row is outside it. A row already drawn, drawn again lower or
    /// higher in one copy within the storage. No allocation.
    pub(crate) fn copy_row(&mut self, from: i64, to: i64, x: i64, width: i64) {
        let clip = self.clip;
        let left = x.max(clip.left);
        let right = x.saturating_add(width).min(clip.right);
        let rows = clip.top..clip.bottom;
        if !rows.contains(&from) || !rows.contains(&to) || left >= right {
            return;
        }
        // Inside the clip, within the image: rows, columns and their places are counts a usize
        // holds.
        let row = |y: i64| y as usize * self.width as usize;
        let (left, right) = (left as usize, right as usize);
        self.pixels
            .copy_within(row(from) + left..row(from) + right, row(to) + left);
    }

    /// The pixels of the row `y` from `x` for `width` pixels, cut to the clip: where the part
    /// kept starts, and its pixels; none when nothing of it is inside.
    #[inline]
    pub fn span_mut(&mut self, y: i64, x: i64, width: i64) -> Option<(i64, &mut [Pixel])> {
        let clip = self.clip;
        let left = x.max(clip.left);
        let right = x.saturating_add(width).min(clip.right);
        if !(clip.top..clip.bottom).contains(&y) || left >= right {
            return None;
        }
        let start = y as usize * self.width as usize;
        Some((
            left,
            &mut self.pixels[start + left as usize..start + right as usize],
        ))
    }

    /// The part inside the clip of the rectangle of corner `x`, `y` and of size `width` by
    /// `height`, the same way; none when nothing of it is. For the tests, which draw a view into an
    /// image without the bands.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn clip_of(
        &self,
        (x, y, width, height): (i64, i64, i64, i64),
    ) -> Option<(i64, i64, i64, i64)> {
        let clip = self.clip;
        let (left, top) = (x.max(clip.left), y.max(clip.top));
        let right = x.saturating_add(width).min(clip.right);
        let bottom = y.saturating_add(height).min(clip.bottom);
        (left < right && top < bottom).then_some((left, top, right - left, bottom - top))
    }

    /// The pixels of the rectangle of corner `x`, `y` and of size `width` by `height`, column by
    /// column, `None` for a place outside the image: what a drawing left there, for the tests
    /// that compare two drawings or look for an ink.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn pixels_of(&self, (x, y, width, height): (i64, i64, i64, i64)) -> Vec<Option<Pixel>> {
        (x..x.saturating_add(width))
            .flat_map(|column| (y..y.saturating_add(height)).map(move |row| (column, row)))
            .map(|(column, row)| self.pixel(column, row))
            .collect()
    }

    /// Its pixels, rows packed top to bottom, and the pixels of a row: for a drawing that keeps
    /// within [`Self::clip_of`] itself, one pixel after another with no bound to check again.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn pixels_mut(&mut self) -> (&mut [Pixel], usize) {
        let count = pixel_count(self.width, self.height);
        (&mut self.pixels[..count], self.width as usize)
    }

    /// Fills the rectangle of corner `x`, `y` and of size `width` by `height`, its part inside
    /// the clip.
    pub fn fill(&mut self, x: i64, y: i64, width: i64, height: i64, color: Pixel) {
        let clip = self.clip;
        let left = x.clamp(clip.left, clip.right);
        let right = x.saturating_add(width).clamp(clip.left, clip.right);
        let top = y.clamp(clip.top, clip.bottom);
        let bottom = y.saturating_add(height).clamp(clip.top, clip.bottom);
        if left >= right {
            return;
        }
        let row_length = self.width as usize;
        let (left, right) = (left as usize, right as usize);
        for row in top..bottom {
            let start = row as usize * row_length;
            self.pixels[start + left..start + right].fill(color);
        }
    }

    /// Lays `color` over the pixel at `x`, `y`, if inside the clip, as much as `coverage` says (255: all).
    #[inline]
    pub fn blend(&mut self, x: i64, y: i64, color: Pixel, coverage: u8) {
        if let Some(index) = self.index(x, y) {
            self.pixels[index] = mix(self.pixels[index], color, coverage);
        }
    }

    /// Fills the rectangle of corner `x`, `y` and of size `width` by `height` with its corners
    /// rounded by `radius` pixels, their edge smoothed.
    pub fn fill_rounded(
        &mut self,
        (x, y, width, height): (i64, i64, i64, i64),
        radius: i64,
        color: Pixel,
    ) {
        let radius = radius.min(width / HALVES).min(height / HALVES).max(0);
        self.fill(x, y + radius, width, height - TWICE * radius, color);
        self.fill(x + radius, y, width - TWICE * radius, radius, color);
        self.fill(
            x + radius,
            y + height - radius,
            width - TWICE * radius,
            radius,
            color,
        );
        let r = radius as f32;
        for row in 0..radius {
            for column in 0..radius {
                // The distance of the middle of the pixel from the centre of the corner's circle.
                let (dx, dy) = (r - column as f32 - HALF, r - row as f32 - HALF);
                let inside = (r - (dx * dx + dy * dy).sqrt() + HALF).clamp(0.0, 1.0);
                let coverage = (inside * f32::from(u8::MAX)).round() as u8;
                for (corner_x, corner_y) in [
                    (x + column, y + row),
                    (x + width - 1 - column, y + row),
                    (x + column, y + height - 1 - row),
                    (x + width - 1 - column, y + height - 1 - row),
                ] {
                    self.blend(corner_x, corner_y, color, coverage);
                }
            }
        }
    }
}

/// `over` laid on `under` as much as `coverage` says (255: all of it). The alpha follows as the
/// colours do, `over` taken as opaque: over an opaque pixel the result is opaque; over a clear one
/// (a window that lets what is under it show) it is the colour premultiplied by its coverage, as
/// the window presents it.
pub fn mix(under: Pixel, over: Pixel, coverage: u8) -> Pixel {
    let (coverage, rest) = (u16::from(coverage), u16::from(u8::MAX - coverage));
    let channel = |over: u8, under: u8| {
        ((u16::from(over) * coverage + u16::from(under) * rest + u16::from(u8::MAX) / HALVES_U16)
            / u16::from(u8::MAX)) as u8
    };
    [
        channel(over[0], under[0]),
        channel(over[1], under[1]),
        channel(over[2], under[2]),
        channel(OPAQUE, under[3]),
    ]
}

/// `over`, premultiplied by its alpha `alpha`, laid on `under`, premultiplied too.
fn over_premultiplied(under: Pixel, over: Pixel, alpha: u8) -> Pixel {
    let rest = u16::from(u8::MAX - alpha);
    let channel = |index: usize| {
        let kept =
            (u16::from(under[index]) * rest + u16::from(u8::MAX) / HALVES_U16) / u16::from(u8::MAX);
        (u16::from(over[index]) + kept).min(u16::from(u8::MAX)) as u8
    };
    std::array::from_fn(channel)
}

/// The pixels of an image of `width` by `height`.
pub fn pixel_count(width: u32, height: u32) -> usize {
    width as usize * height as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::test_kit::{canvas as sized_canvas, filled_canvas};

    const RED: Pixel = rgb(255, 0, 0);

    /// A row copied lands on its row within the clip only, the rest of the image as it was, and
    /// allocates nothing.
    #[test]
    fn a_row_copied_lands_within_the_clip_and_allocates_nothing() {
        let mut image = filled_canvas(6, 4, RED);
        if let Some((_, line)) = image.span_mut(1, 0, 6) {
            for (x, pixel) in (0u8..).zip(line.iter_mut()) {
                *pixel = rgb(x, 1, 2);
            }
        }
        let before = image.clip_to((1, 0, 4, 3));
        assert_eq!(image.clip_rows(), (0, 3));
        let counted = allocation_counter::measure(|| {
            image.copy_row(1, 2, 0, 6);
            image.copy_row(1, 3, 0, 6);
        });
        image.restore(before);
        assert_eq!(counted.count_total, 0);
        let row = |y: i64| (0..6).map(|x| image.pixel(x, y)).collect::<Vec<_>>();
        let copied = [
            RED,
            rgb(1, 1, 2),
            rgb(2, 1, 2),
            rgb(3, 1, 2),
            rgb(4, 1, 2),
            RED,
        ];
        assert_eq!(
            row(2),
            copied.map(Some).to_vec(),
            "the columns 1 to 4 alone"
        );
        assert_eq!(row(3), [Some(RED); 6].to_vec(), "a row outside the clip");
    }

    #[test]
    fn rows_taken_around_a_hole_leave_it_and_allocate_nothing() {
        let mut layer = filled_canvas(8, 8, RED);
        let mut image = Canvas::with_capacity(64);
        let room = image.pixels.as_ptr();
        // The whole of it but a hole of four by two at 2, 3: the size taken, the hole left blank.
        image.copy_around(&layer, (0, 0, 8, 8), Some((2, 3, 4, 2)));
        assert_eq!((image.width(), image.height()), (8, 8));
        assert_eq!(image.pixels.as_ptr(), room, "no allocation");
        let hole = |index: usize| (2..6).contains(&(index % 8)) && (3..5).contains(&(index / 8));
        let red = red_places(&image);
        assert_eq!(
            red,
            (0..64).filter(|index| !hole(*index)).collect::<Vec<_>>()
        );
        // Two rows alone: the others are left as they are.
        layer.fill(0, 0, 8, 8, rgb(1, 2, 3));
        image.copy_around(&layer, (0, 1, 8, 2), None);
        assert_eq!(red_places(&image).len(), red.len() - 16);
        assert_eq!(image.pixel(0, 1), Some(rgb(1, 2, 3)));
        assert_eq!(image.pixel(0, 3), Some(RED));
    }

    /// A rectangle taken around a hole takes its own columns and rows alone, cut to the image,
    /// and leaves the hole and everything outside it as they were.
    #[test]
    fn a_rectangle_taken_around_a_hole_takes_its_columns_alone() {
        let layer = filled_canvas(8, 8, RED);
        let mut image = filled_canvas(8, 8, BLUE);
        // Columns 2 to 5 of rows 1 to 4, but the pixel at 3, 2; then a rectangle past the right
        // edge, cut to it.
        image.copy_around(&layer, (2, 1, 4, 4), Some((3, 2, 1, 1)));
        image.copy_around(&layer, (7, 6, 5, 5), None);
        let taken = |index: usize| {
            let (x, y) = (index % 8, index / 8);
            let in_area = (2..6).contains(&x) && (1..5).contains(&y) && (x, y) != (3, 2);
            in_area || (x == 7 && y >= 6)
        };
        assert_eq!(
            red_places(&image),
            (0..64).filter(|index| taken(*index)).collect::<Vec<_>>()
        );
        // A rectangle out of the image takes nothing.
        image.copy_around(&layer, (-4, -4, 2, 2), None);
        assert_eq!(red_places(&image).len(), 4 * 4 - 1 + 2);
    }

    /// The fault this prevents: the whole image was sent to the GPU for any change. The rows of a
    /// rectangle are handed alone, cut to the image, read in place.
    #[test]
    fn the_rows_of_a_rectangle_are_handed_alone_and_allocate_nothing() {
        let mut image = filled_canvas(6, 4, BLUE);
        image.fill(1, 1, 2, 2, RED);
        let mut packed = Vec::with_capacity(64);
        let counted = allocation_counter::measure(|| {
            let bytes = image.rows_of((1, 1, 2, 2), &mut |row| packed.extend_from_slice(row));
            assert_eq!(bytes, 16);
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        assert_eq!(packed, RED.repeat(4));
        // Cut to the image: two columns of the last row, past its right and bottom edges.
        packed.clear();
        assert_eq!(
            image.rows_of((4, 3, 9, 9), &mut |row| packed.extend_from_slice(row)),
            8
        );
        assert_eq!(packed, BLUE.repeat(2));
        // Rows as wide as the image lie one after the other: handed in one call.
        let mut calls = 0;
        assert_eq!(
            image.rows_of((0, 1, 6, 2), &mut |rows| {
                calls += 1;
                assert_eq!(rows.len(), 2 * 6 * CHANNELS);
            }),
            2 * 6 * CHANNELS
        );
        assert_eq!(calls, 1);
        // A rectangle with no pixel hands nothing.
        assert_eq!(image.rows_of((10, 10, 2, 2), &mut |_| panic!("no row")), 0);
    }

    #[test]
    fn pixels_are_in_the_order_of_the_layer() {
        assert_eq!(rgb(1, 2, 3), [3, 2, 1, 255]);
    }

    #[test]
    fn fills_are_clipped_to_the_image() {
        let mut canvas = sized_canvas(4, 4);
        canvas.fill(-2, -2, 4, 4, RED);
        canvas.fill(3, 3, 10, 10, RED);
        assert_eq!(red_places(&canvas), vec![0, 1, 4, 5, 15]);
    }

    #[test]
    fn a_paste_lands_at_its_place_within_the_image() {
        let part = filled_canvas(2, 2, RED);
        let mut canvas = sized_canvas(4, 4);
        canvas.paste(&part, (3, 1));
        assert_eq!(red_places(&canvas), vec![7, 11]);
        canvas.paste(&part, (-1, -1));
        assert_eq!(red_places(&canvas), vec![0, 7, 11]);
    }

    /// The places of the red pixels of `canvas`.
    fn red_places(canvas: &Canvas) -> Vec<usize> {
        canvas
            .pixels()
            .iter()
            .enumerate()
            .filter(|(_, pixel)| **pixel == RED)
            .map(|(index, _)| index)
            .collect()
    }

    #[test]
    fn a_clip_cuts_every_drawing_and_nests_by_intersection() {
        let mut canvas = sized_canvas(4, 4);
        let whole = canvas.clip_to((1, 1, 2, 3));
        // A clip within it: what both hold, the second row and column.
        let outer = canvas.clip_to((0, 0, 2, 2));
        canvas.fill(0, 0, 4, 4, RED);
        assert_eq!(red_places(&canvas), vec![5]);
        canvas.restore(outer);
        canvas.blend(0, 0, RED, u8::MAX);
        canvas.blend(2, 3, RED, u8::MAX);
        assert_eq!(red_places(&canvas), vec![5, 14]);
        assert!(canvas.span_mut(0, 0, 4).is_none() && canvas.span_mut(1, 0, 4).is_some());
        let Some((start, span)) = canvas.span_mut(2, -3, 10) else {
            panic!("the row 2 is inside");
        };
        assert_eq!((start, span.len()), (1, 2));
        span.fill(RED);
        assert_eq!(red_places(&canvas), vec![5, 9, 10, 14]);
        assert!(canvas.span_mut(2, 3, 1).is_none(), "past the clip");
        // Given back: the whole image again; a clip out of it holds nothing.
        canvas.restore(whole);
        canvas.fill(0, 0, 1, 1, RED);
        assert_eq!(red_places(&canvas)[0], 0);
        let none = canvas.clip_to((10, 10, 2, 2));
        canvas.fill(0, 0, 4, 4, Pixel::default());
        assert_eq!(red_places(&canvas)[0], 0);
        canvas.restore(none);
    }

    #[test]
    fn a_new_size_clips_to_the_whole_image() {
        let mut canvas = sized_canvas(2, 2);
        let _ = canvas.clip_to((0, 0, 1, 1));
        canvas.resize(4, 4);
        canvas.fill(0, 0, 4, 4, RED);
        assert_eq!(red_places(&canvas).len(), 16);
    }

    #[test]
    fn a_smaller_size_keeps_the_storage() {
        let mut canvas = sized_canvas(8, 8);
        let before = canvas.pixels.as_ptr();
        canvas.resize(4, 2);
        canvas.resize(8, 8);
        assert_eq!(canvas.pixels.as_ptr(), before);
        assert_eq!(canvas.bytes().len(), 8 * 8 * 4);
    }

    /// Fixed (structure): a colour no drawing of the tests gives, to see what the storage held.
    const BLUE: Pixel = rgb(0, 0, 255);

    /// An image of 8 by 8 pixels, all red, shrunk to 2 by 2: its storage still holds the red.
    fn shrunk_red() -> Canvas {
        let mut canvas = Canvas::with_capacity(64);
        canvas.resize(8, 8);
        canvas.fill(0, 0, 8, 8, RED);
        canvas.resize(2, 2);
        canvas
    }

    /// A larger size gains cleared pixels, whatever the storage held: the pixels kept are those
    /// it had.
    #[test]
    fn a_larger_size_gains_cleared_pixels() {
        let mut canvas = shrunk_red();
        canvas.resize(8, 8);
        assert_eq!(red_places(&canvas), vec![0, 1, 2, 3]);
        assert_eq!(canvas.bytes().len(), 8 * 8 * 4);
    }

    /// A larger size filled shows its colour alone: no pixel the storage held is ever shown, and
    /// the storage is not taken again.
    #[test]
    fn a_larger_size_filled_shows_no_pixel_of_before() {
        let mut canvas = shrunk_red();
        let before = canvas.pixels.as_ptr();
        canvas.resize_filled(8, 8, BLUE);
        assert!(canvas.pixels().iter().all(|pixel| *pixel == BLUE));
        assert_eq!(canvas.pixels().len(), 64);
        assert_eq!(canvas.pixels.as_ptr(), before);
        // Past the storage written, the same.
        canvas.resize_filled(8, 9, BLUE);
        assert!(canvas.pixels().iter().all(|pixel| *pixel == BLUE));
    }
}

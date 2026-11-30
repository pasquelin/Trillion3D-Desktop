//! An image composed on the processor, in the byte order of the layer it is presented to: blue,
//! green, red, alpha, 8 bits each, rows packed top to bottom.

/// One pixel: blue, green, red, alpha.
pub(crate) type Pixel = [u8; 4];

/// Fixed (format): an opaque alpha.
const OPAQUE: u8 = u8::MAX;

/// An opaque pixel of the color `red`, `green`, `blue`.
pub(crate) const fn rgb(red: u8, green: u8, blue: u8) -> Pixel {
    [blue, green, red, OPAQUE]
}

/// An image of `width` by `height` pixels. Its storage is reserved once for the largest size it
/// will take, so that a change of size within it moves no memory.
#[derive(Debug, Default)]
pub(crate) struct Canvas {
    width: u32,
    height: u32,
    pixels: Vec<Pixel>,
}

impl Canvas {
    /// An empty image whose storage holds `pixels` pixels.
    pub(crate) fn with_capacity(pixels: usize) -> Self {
        Self {
            width: 0,
            height: 0,
            pixels: Vec::with_capacity(pixels),
        }
    }

    /// Its width, in pixels.
    pub(crate) fn width(&self) -> u32 {
        self.width
    }

    /// Its height, in pixels.
    pub(crate) fn height(&self) -> u32 {
        self.height
    }

    /// Its bytes, rows packed top to bottom.
    pub(crate) fn bytes(&self) -> &[u8] {
        self.pixels.as_flattened()
    }

    /// Sets its size; the pixels are left as they were, to be drawn over. Off the image: it
    /// allocates only past the storage reserved.
    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
        self.pixels
            .resize(pixel_count(width, height), Pixel::default());
    }

    /// Takes the size and the pixels of `other`. No allocation within the storage reserved.
    pub(crate) fn copy_from(&mut self, other: &Self) {
        self.resize(other.width, other.height);
        self.pixels.copy_from_slice(&other.pixels);
    }

    /// The place in the storage of the pixel at `x`, `y`, if inside.
    #[inline]
    fn index(&self, x: i64, y: i64) -> Option<usize> {
        let inside =
            (0..i64::from(self.width)).contains(&x) && (0..i64::from(self.height)).contains(&y);
        inside.then(|| y as usize * self.width as usize + x as usize)
    }

    /// The pixel at `x`, `y`, if inside.
    pub(crate) fn pixel(&self, x: i64, y: i64) -> Option<Pixel> {
        self.index(x, y).map(|index| self.pixels[index])
    }

    /// The pixels of the row `y`, if inside.
    #[inline]
    pub(crate) fn row_mut(&mut self, y: i64) -> Option<&mut [Pixel]> {
        let width = self.width as usize;
        (0..i64::from(self.height))
            .contains(&y)
            .then(|| &mut self.pixels[y as usize * width..(y as usize + 1) * width])
    }

    /// Fills the rectangle of corner `x`, `y` and of size `width` by `height`, its part inside.
    pub(crate) fn fill(&mut self, x: i64, y: i64, width: i64, height: i64, color: Pixel) {
        let left = x.clamp(0, i64::from(self.width));
        let right = x.saturating_add(width).clamp(0, i64::from(self.width));
        let top = y.clamp(0, i64::from(self.height));
        let bottom = y.saturating_add(height).clamp(0, i64::from(self.height));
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

    /// Lays `color` over the pixel at `x`, `y`, if inside, as much as `coverage` says (255: all).
    #[inline]
    pub(crate) fn blend(&mut self, x: i64, y: i64, color: Pixel, coverage: u8) {
        if let Some(index) = self.index(x, y) {
            self.pixels[index] = mix(self.pixels[index], color, coverage);
        }
    }

    /// Fills the rectangle of corner `x`, `y` and of size `width` by `height` with its corners
    /// rounded by `radius` pixels, their edge smoothed.
    pub(crate) fn fill_rounded(
        &mut self,
        (x, y, width, height): (i64, i64, i64, i64),
        radius: i64,
        color: Pixel,
    ) {
        let radius = radius.min(width / 2).min(height / 2).max(0);
        self.fill(x, y + radius, width, height - 2 * radius, color);
        self.fill(x + radius, y, width - 2 * radius, radius, color);
        self.fill(
            x + radius,
            y + height - radius,
            width - 2 * radius,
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

/// Fixed (geometry): half a pixel.
const HALF: f32 = 0.5;

/// `over` laid on `under` as much as `coverage` says (255: all of it), opaque.
pub(crate) fn mix(under: Pixel, over: Pixel, coverage: u8) -> Pixel {
    let (coverage, rest) = (u16::from(coverage), u16::from(u8::MAX - coverage));
    let channel = |index: usize| {
        ((u16::from(over[index]) * coverage
            + u16::from(under[index]) * rest
            + u16::from(u8::MAX) / 2)
            / u16::from(u8::MAX)) as u8
    };
    [channel(0), channel(1), channel(2), OPAQUE]
}

/// The pixels of an image of `width` by `height`.
pub(crate) fn pixel_count(width: u32, height: u32) -> usize {
    width as usize * height as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Pixel = rgb(255, 0, 0);

    #[test]
    fn pixels_are_in_the_order_of_the_layer() {
        assert_eq!(rgb(1, 2, 3), [3, 2, 1, 255]);
    }

    #[test]
    fn fills_are_clipped_to_the_image() {
        let mut canvas = Canvas::with_capacity(16);
        canvas.resize(4, 4);
        canvas.fill(-2, -2, 4, 4, RED);
        canvas.fill(3, 3, 10, 10, RED);
        let red: Vec<usize> = canvas
            .bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, pixel)| **pixel == RED)
            .map(|(index, _)| index)
            .collect();
        assert_eq!(red, vec![0, 1, 4, 5, 15]);
    }

    #[test]
    fn a_smaller_size_keeps_the_storage() {
        let mut canvas = Canvas::with_capacity(64);
        canvas.resize(8, 8);
        let before = canvas.pixels.as_ptr();
        canvas.resize(4, 2);
        canvas.resize(8, 8);
        assert_eq!(canvas.pixels.as_ptr(), before);
        assert_eq!(canvas.bytes().len(), 8 * 8 * 4);
    }
}

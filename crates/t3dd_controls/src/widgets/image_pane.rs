//! The pane that shows an image received: an image of red, green, blue and alpha the caller gives
//! (an image of the engine, the frame of a test scene), shown whole in the pane at the largest
//! size that keeps its proportions, centred, the room left on its two sides the ground of the
//! panel; with no image, the empty state of a panel ([`EmptyState`]). (docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md,
//! `009-editeur` A1, A1.2 H and A1.12; docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, amendment 15.)
//!
//! A « pane » here is a part of a tab of a document, inside the window, with no window of its
//! own: not one of the windows of the system the editor opens for its settings, its dialogs or a
//! panel taken out (the editor's `panes.rs`).
//!
//! The image is scaled once, when it or the size it is shown at changes, never at each image of
//! the window; drawn again, its pixels are only copied, and nothing is allocated. A host that
//! receives its images off the loop of its window scales them there ([`ImagePane::prepare`]).
//! Shown at its own size, its pixels are copied as they are. Scaled smaller, each pixel shown is
//! the mean of the light of those it covers: the image is read in linear light of sixteen bits
//! (its channels are sRGB), premultiplied by its alpha, averaged with whole weights of a triangle
//! as wide as the step between two pixels shown, by two passes (across, then down), and written
//! back in sRGB, so that a fine pattern keeps its brightness. Scaled larger, each pixel stays a
//! sharp square (`controls.look.image_pixels_kept`, on by default) or is smoothed between its
//! neighbours.

use std::sync::OnceLock;

use t3dd_math::color::{TransferCurve, TransferMath};

use super::{EmptyState, Look, Rect};
use crate::canvas::{Canvas, Pixel, mix, rgb};
use crate::icons::Icon;
// The middle of a pixel lies half a pixel from its start.
use crate::numbers::{HALF_WIDE, HALVES_U16, TWICE, TWICE_USIZE};
use crate::text::Text;

/// Fixed (format): the bytes of a pixel of an image received: red, green, blue, alpha.
const IMAGE_CHANNELS: usize = 4;

/// Fixed (format): the values of a channel of eight bits.
const CHANNEL_VALUES: usize = 256;

/// Fixed (format): how far a channel of eight bits stretches to sixteen: 65 535 / 255.
const EIGHT_TO_SIXTEEN: u32 = 257;

/// Fixed (structure): the bits of the fraction of a weight: the weights of a pixel shown sum to
/// 2¹⁴, so that a value of sixteen bits times its weights, summed, holds in thirty-two bits.
const WEIGHT_BITS: u32 = 14;

/// The whole of the weights of a pixel shown, [`WEIGHT_BITS`] bits of fraction.
const WEIGHT_WHOLE: u32 = 1 << WEIGHT_BITS;

/// Fixed (structure): the bits of the table that writes a linear light of sixteen bits back in
/// eight bits of sRGB: fine enough that two neighbouring steps never fall two codes apart, even in
/// the darks where the curve is steepest (its slope at black is 12.92: 255 × 12.92 / 16 383 < 1).
const ENCODE_BITS: u32 = 14;

/// The steps of that table.
const ENCODE_STEPS: usize = 1 << ENCODE_BITS;

/// The bits of a linear light of sixteen bits the table does not read.
const ENCODE_SHIFT: u32 = u16::BITS - ENCODE_BITS;

/// Fixed (structure): the reach of the triangle of the weights, reaching one step on each side of
/// a pixel shown (in steps between two pixels shown). A choice of the filter, fixed with it rather
/// than a setting: the triangle is the filter of the second order with no lobe below zero, which
/// rings on none of the sharp edges a test image is made of, and its reach of one step is what
/// makes it that filter (a wider one blurs, a narrower one leaves pixels of the image out); the
/// filters with lobes were turned down for the ringing (`009-editeur`,
/// point 5).
const TENT_REACH: f64 = 1.0;

/// Why an image is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageRefused {
    /// A side is none.
    Empty,
    /// Its sides hold more bytes than the memory can count.
    TooLarge,
    /// The bytes are not four by pixel.
    Length {
        /// The bytes its sides ask.
        asked: usize,
        /// The bytes given.
        given: usize,
    },
}

impl std::fmt::Display for ImageRefused {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => formatter.write_str("an image with no pixel is not shown"),
            Self::TooLarge => {
                formatter.write_str("an image of these sides is too large to be held")
            }
            Self::Length { asked, given } => write!(
                formatter,
                "an image of these sides holds {asked} bytes of red, green, blue and alpha; {given} were given"
            ),
        }
    }
}

impl std::error::Error for ImageRefused {}

/// The tables between the eight bits of sRGB and linear light of sixteen bits, made once for every
/// pane.
struct Tables {
    /// The linear light of each value of a channel.
    to_linear: [u16; CHANNEL_VALUES],
    /// The value of a channel of each step of linear light, from black to white.
    to_srgb: [u8; ENCODE_STEPS],
}

impl Tables {
    /// A pixel of the image, in linear light of sixteen bits premultiplied by its alpha.
    fn premultiplied(
        &self,
        [red, green, blue, alpha]: [u8; IMAGE_CHANNELS],
    ) -> [u16; IMAGE_CHANNELS] {
        let light = |channel: u8| {
            let linear = self.to_linear[usize::from(channel)];
            // An opaque pixel, the most common, needs no division.
            if alpha == u8::MAX {
                linear
            } else {
                // A light of sixteen bits times an alpha below its most, over that most: at most
                // the light, within sixteen bits.
                (u32::from(linear) * u32::from(alpha) / u32::from(u8::MAX)) as u16
            }
        };
        [
            light(red),
            light(green),
            light(blue),
            // Eight bits times the factor that widens them to sixteen: at most `u16::MAX`.
            (u32::from(alpha) * EIGHT_TO_SIXTEEN) as u16,
        ]
    }
}

/// The tables, made the first time an image is scaled.
fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let (most, channel_most) = (f32::from(u16::MAX), f32::from(u8::MAX));
        let mut to_linear = [0; CHANNEL_VALUES];
        for (value, linear) in (0u8..=u8::MAX).zip(to_linear.iter_mut()) {
            let light = TransferCurve::Srgb.decode(f32::from(value) / channel_most);
            // A share in [0, 1] of `u16::MAX`, rounded: within sixteen bits.
            *linear = (light.clamp(0.0, 1.0) * most).round() as u16;
        }
        // 2¹⁴ steps and less: exact in an f32, whose mantissa holds twenty-four bits.
        let last = (ENCODE_STEPS - 1) as f32;
        let mut to_srgb = [0; ENCODE_STEPS];
        for (step, value) in to_srgb.iter_mut().enumerate() {
            // A step below 2¹⁴: exact in an f32.
            let encoded = TransferCurve::Srgb.encode(step as f32 / last);
            // A share in [0, 1] of `u8::MAX`, rounded: within eight bits.
            *value = (encoded.clamp(0.0, 1.0) * channel_most).round() as u8;
        }
        Tables { to_linear, to_srgb }
    })
}

/// The pixel under the centre of the pixel `at` of a side of `to` pixels shown, from a side of
/// `from` pixels: `⌊(2·at + 1)·from / (2·to)⌋`, and the rest of that division over its base,
/// `2·to`. The one writing of the rule, for the scaling kept sharp ([`TapTable::lay`]) and the
/// copy while the size moves ([`Centres`]): both always take the same pixel. None for a side of
/// nothing, or a rest no usize holds.
fn under_centre(at: usize, (from, to): (usize, usize)) -> Option<(usize, usize)> {
    let wide = |count: usize| u128::try_from(count).ok();
    let base = wide(to)?.checked_mul(u128::from(HALVES_U16))?;
    if base == 0 {
        return None;
    }
    // A usize and its double plus one, times a usize, hold in 128 bits.
    let place = (wide(at)? * u128::from(HALVES_U16) + 1) * wide(from)?;
    Some((
        usize::try_from(place / base).ok()?,
        usize::try_from(place % base).ok()?,
    ))
}

/// The pixels under the centres of the pixels shown along a side, from a pixel shown on, each the
/// one [`under_centre`] gives, with no division by pixel: from one pixel shown to the next, the
/// place steps by `2·from` over the base `2·to`, its whole and its rest (an integer differential
/// analyser). Endless: the caller takes as many as it shows.
#[derive(Clone, Copy, Debug)]
struct Centres {
    /// The pixel under the centre of the pixel shown next.
    pixel: usize,
    /// The rest of its place over the base, below the base.
    rest: usize,
    /// The whole of a step, `from / to`.
    whole: usize,
    /// The rest of a step over the base, `2·(from mod to)`, below the base.
    part: usize,
    /// The base, `2·to`.
    base: usize,
}

impl Centres {
    /// The pixels under the centres from the pixel `first` shown of a side of `to` shown, from a
    /// side of `from`; none for a side of nothing, or a base no usize holds.
    fn from(first: usize, (from, to): (usize, usize)) -> Option<Self> {
        let (pixel, rest) = under_centre(first, (from, to))?;
        Some(Self {
            pixel,
            rest,
            whole: from / to,
            part: (from % to).checked_mul(TWICE_USIZE)?,
            base: to.checked_mul(TWICE_USIZE)?,
        })
    }
}

impl Iterator for Centres {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        let pixel = self.pixel;
        // `rest` and `part` are below the base: neither the sum nor the test overflows; a pixel
        // and a step of the side lie below twice the side, which saturates rather than wraps.
        if self.rest >= self.base - self.part {
            self.rest -= self.base - self.part;
            self.pixel = self.pixel.saturating_add(self.whole).saturating_add(1);
        } else {
            self.rest += self.part;
            self.pixel = self.pixel.saturating_add(self.whole);
        }
        Some(pixel)
    }
}

/// The pixels of the image a pixel shown takes, along one side: the first, and their weights.
#[derive(Clone, Copy, Debug, Default)]
struct Taps {
    /// The first pixel of the image it takes.
    first: usize,
    /// Where its weights start.
    at: usize,
    /// How many pixels it takes.
    count: usize,
}

/// The pixels of the image each pixel shown along one side takes, and their weights.
#[derive(Debug, Default)]
struct TapTable {
    /// The taps of each pixel shown, in order.
    taps: Vec<Taps>,
    /// Their weights, one after another.
    weights: Vec<u32>,
    /// The most pixels of the image a pixel shown takes. Only the table of the rows reads it (the
    /// height of the ring of rows scaled across); the table of the columns carries it too because
    /// both sides are laid by the one writing of [`TapTable::lay`], where it costs one comparison
    /// a pixel shown beside the weights it lays.
    most: usize,
}

impl TapTable {
    /// Lays the pixels of a side of `source` pixels each of `target` pixels shown takes: the
    /// nearest when the side keeps its length, or is not shrunk and `sharp`; else the weights of a
    /// triangle as wide as the step between two pixels shown (never narrower than a pixel of the
    /// image), summing to [`WEIGHT_WHOLE`] exactly. Gives whether each takes only the nearest. No
    /// allocation once its storage holds a side as long.
    fn lay(&mut self, (source, target): (usize, usize), sharp: bool) -> bool {
        self.taps.clear();
        self.weights.clear();
        self.most = 1;
        // Sides of an image and of a pane, counts far below 2⁵³: exact in an f64, as each pixel
        // shown below.
        let step = source as f64 / target as f64;
        let last = source.saturating_sub(1);
        let nearest = (sharp && step <= 1.0) || source == target;
        for shown in 0..target {
            // A pixel shown, a count far below 2⁵³: exact in an f64.
            let centre = (shown as f64 + HALF_WIDE) * step;
            if nearest {
                self.taps.push(Taps {
                    // The pixel under the centre of the pixel shown, by the one writing of the
                    // rule; below the side of the image, kept there in any case.
                    first: under_centre(shown, (source, target))
                        .map_or(last, |(pixel, _)| pixel.min(last)),
                    at: self.weights.len(),
                    count: 1,
                });
                self.weights.push(WEIGHT_WHOLE);
                continue;
            }
            let width = step.max(1.0);
            let reach = TENT_REACH * width;
            // At least zero after `max`, and kept to the last pixel: within a usize.
            let first = ((centre - reach).floor().max(0.0) as usize).min(last);
            // The centre and the reach are positive and finite, at most the side of the image and
            // a step on each side: within a usize; the end is kept within the image.
            let end = ((centre + reach).ceil() as usize).clamp(first + 1, source);
            let tent = |pixel: usize| {
                // A pixel of the image, a count far below 2⁵³: exact in an f64.
                let distance = ((pixel as f64 + HALF_WIDE - centre) / width).abs();
                (TENT_REACH - distance).max(0.0)
            };
            let total: f64 = (first..end).map(tent).sum();
            let at = self.weights.len();
            // Each weight is the rounding of the sum of the shares up to it, less that of the sum
            // before it: they sum to the whole exactly, the last sum being the whole.
            let whole = f64::from(WEIGHT_WHOLE);
            let (mut summed, mut given) = (0.0, 0);
            for pixel in first..end {
                summed += if total > 0.0 {
                    tent(pixel) / total
                } else {
                    0.0
                };
                let reached = if pixel + 1 == end {
                    WEIGHT_WHOLE
                } else {
                    // A sum of shares of a whole lies in [0, 1]: its fourteen bits fit a u32.
                    ((summed * whole).round() as u32).min(WEIGHT_WHOLE)
                };
                self.weights.push(reached - given);
                given = reached;
            }
            self.most = self.most.max(end - first);
            self.taps.push(Taps {
                first,
                at,
                count: end - first,
            });
        }
        nearest
    }

    /// The weights of `taps`.
    fn weights(&self, taps: &Taps) -> &[u32] {
        &self.weights[taps.at..taps.at + taps.count]
    }
}

/// What the image was last scaled to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Scaled {
    /// Its size shown.
    size: (u32, u32),
    /// The image it was scaled from, by the count of the images shown.
    image: u64,
    /// Whether a pixel enlarged was kept sharp.
    sharp: bool,
    /// The ground a pixel not opaque was laid over.
    ground: Pixel,
}

/// What a pane was last drawn as: drawn again only when one of them changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Drawn {
    rect: Rect,
    /// The count of the images shown, none with no image.
    image: Option<u64>,
    /// Whether a pixel enlarged was kept sharp.
    sharp: bool,
    /// The ground of the panel around the image.
    ground: Pixel,
    /// Whether the image was drawn scaled at its size; not while the size moves, when the image
    /// scaled before is copied to the new size, to be scaled once the size rests.
    settled: bool,
}

/// The state of a pane that shows an image received, kept by the caller with its pane, made once.
/// Its storage grows to the largest image it is given and the largest size it shows one at, and
/// is given back when it is dropped.
#[derive(Debug, Default)]
pub struct ImagePane {
    /// The pixels of the image, red, green, blue, alpha, rows packed top to bottom.
    image: Vec<u8>,
    /// Its width and its height, none with no image.
    size: Option<(usize, usize)>,
    /// The images shown so far: each one a new image to scale.
    shown: u64,
    /// The image scaled, at the size it is shown at.
    scaled: Canvas,
    /// What [`ImagePane::scaled`] holds.
    scaled_as: Option<Scaled>,
    /// The pixels of the image each column shown takes.
    across: TapTable,
    /// The pixels of the image each row shown takes.
    down: TapTable,
    /// A row shown, each pixel the nearest of the image: computed once for the rows shown that
    /// repeat one row of the image.
    row_shown: Vec<Pixel>,
    /// A row of the image in linear light of sixteen bits premultiplied by its alpha, each pixel
    /// read once however many columns shown take it.
    row_light: Vec<[u16; IMAGE_CHANNELS]>,
    /// The rows of the image scaled across only that the row shown now takes, in linear light of
    /// sixteen bits premultiplied by its alpha: a ring of as many rows as a row shown takes at
    /// most (about twice the step between two rows shown, and two), never the whole image.
    middle: Vec<[u16; IMAGE_CHANNELS]>,
    /// The sums of a row shown, as its rows of the middle are added.
    row_sum: Vec<[u32; IMAGE_CHANNELS]>,
    /// The size the image was last drawn at, in pixels: another one at the next drawing means the
    /// size is moving.
    asked: Option<(i64, i64)>,
    /// The scalings done, for the tests that count them.
    #[cfg(test)]
    scalings: u32,
    /// What it was last drawn as.
    drawn: Option<Drawn>,
}

impl ImagePane {
    /// A pane with no image: it shows its empty state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Shows the image of `width` by `height` pixels whose bytes are `rgba` (red, green, blue,
    /// alpha, rows packed top to bottom), in place of the one before. Its bytes are copied into
    /// the pane's storage, which grows only for a larger image than any before.
    pub fn show(&mut self, (width, height): (u32, u32), rgba: &[u8]) -> Result<(), ImageRefused> {
        // Thirty-two bits widened to a usize, at least as wide on every platform the engine
        // builds for (`Canvas` counts its pixels the same way).
        let (width, height) = (width as usize, height as usize);
        if width == 0 || height == 0 {
            return Err(ImageRefused::Empty);
        }
        let Some(asked) = width
            .checked_mul(height)
            .and_then(|pixels| pixels.checked_mul(IMAGE_CHANNELS))
        else {
            return Err(ImageRefused::TooLarge);
        };
        if rgba.len() != asked {
            return Err(ImageRefused::Length {
                asked,
                given: rgba.len(),
            });
        }
        self.image.clear();
        self.image.extend_from_slice(rgba);
        self.size = Some((width, height));
        self.shown = self.shown.wrapping_add(1);
        Ok(())
    }

    /// Shows no image any more: the pane shows its empty state. Its storage is kept for the next.
    pub fn clear(&mut self) {
        self.size = None;
    }

    /// Where the image lies in a pane at `rect`: the largest rectangle of its proportions within
    /// it, centred; none with no image.
    fn image_rect(&self, rect: Rect) -> Option<Rect> {
        self.size.map(|size| fitted(size, rect))
    }

    /// Whether it must be drawn again at `rect` with `look`: an image shown or cleared, another
    /// rectangle, the pixels of an enlarged image kept or smoothed, or another ground, since it
    /// was last drawn. The rest of the look (the text, the scale, the colours and measures of the
    /// empty state) and the words of its empty state are the caller's to know: a change of them
    /// repaints the whole window (`009-editeur`), this pane with
    /// it.
    pub fn stale(&self, look: &Look, rect: Rect) -> bool {
        self.drawn != Some(self.key(look, rect))
    }

    /// What it would be drawn as at `rect` with `look`.
    fn key(&self, look: &Look, rect: Rect) -> Drawn {
        Drawn {
            rect,
            image: self.size.map(|_| self.shown),
            sharp: look.image_pixels_kept,
            ground: look.panel,
            settled: true,
        }
    }

    /// Draws the pane at `rect`: its image, scaled to fit if it changed or was shown at another
    /// size, over the ground of the panel; with no image, the empty state, `empty` its glyph and
    /// its sentence. **While the size moves** (another size than at the drawing before, as when the
    /// edge of a window is dragged), nothing heavy is done: the image already scaled is copied to
    /// the new size, each pixel the nearest, and the pane stays stale; drawn again at a size that
    /// rests, the image is scaled once (or by [`ImagePane::prepare`], off the loop).
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (icon, sentence): (Icon, &str),
    ) {
        self.drawn = Some(self.key(look, rect));
        let Some(shown) = self.image_rect(rect) else {
            canvas.fill(rect.x, rect.y, rect.w, rect.h, look.panel);
            EmptyState::draw(canvas, text, look, rect, (icon, sentence, None));
            return;
        };
        fill_around(canvas, rect, shown, look.panel);
        let size = (shown.w, shown.h);
        let moving = self.asked.replace(size) != Some(size);
        let ready = self.scaled_as.is_some_and(|scaled| {
            scaled.image == self.shown
                && scaled.sharp == look.image_pixels_kept
                && scaled.ground == look.panel
        });
        let scaled_size = (
            i64::from(self.scaled.width()),
            i64::from(self.scaled.height()),
        );
        if moving && ready && scaled_size != size {
            self.copy_nearest(canvas, shown);
            if let Some(drawn) = self.drawn.as_mut() {
                drawn.settled = false;
            }
        } else if self.scale(look, shown) {
            canvas.paste(&self.scaled, (shown.x, shown.y));
        }
    }

    /// Copies the image scaled before to `shown`, each pixel the one under its centre, as a
    /// scaling kept sharp takes it ([`TapTable::lay`]): the column of the pixel `x` of `width`
    /// pixels shown, from an image `from` wide, is `⌊(2x + 1)·from / (2·width)⌋`, and the row the
    /// same way. A copy only, while the size moves. No allocation, and no division by pixel: along
    /// a row, the column steps by the whole and the rest of `2·from` over `2·width` (an integer
    /// differential analyser), the same column as the division gives; a row of the same width as
    /// the image is copied whole; a row of the image repeated down is copied from the row drawn
    /// just above it; the rows the clip hides are not computed. A place too large to count skips
    /// its row.
    fn copy_nearest(&self, canvas: &mut Canvas, shown: Rect) {
        let (Ok(from_w), Ok(from_h), Ok(to_w), Ok(to_h)) = (
            usize::try_from(self.scaled.width()),
            usize::try_from(self.scaled.height()),
            usize::try_from(shown.w),
            usize::try_from(shown.h),
        ) else {
            return;
        };
        if from_w == 0 || from_h == 0 || to_w == 0 || to_h == 0 {
            return;
        }
        // The rows the clip shows, and no other.
        let (top, bottom) = canvas.clip_rows();
        let first = usize::try_from(top.saturating_sub(shown.y)).unwrap_or(0);
        let past = usize::try_from(bottom.saturating_sub(shown.y))
            .unwrap_or(0)
            .min(to_h);
        let pixels = self.scaled.pixels();
        // The row of the image the row drawn last took, and where it was drawn.
        let mut drawn: Option<(usize, i64)> = None;
        let Some(rows) = Centres::from(first, (from_h, to_h)) else {
            return;
        };
        // The first row computed lies at the top of the clip, or of the image shown if lower.
        for (row, at_y) in rows
            .take(past.saturating_sub(first))
            .zip(shown.y.max(top)..)
        {
            if let Some((_, above)) = drawn.filter(|(taken, _)| *taken == row) {
                canvas.copy_row(above, at_y, shown.x, shown.w);
                drawn = Some((row, at_y));
                continue;
            }
            let Some(start) = row.checked_mul(from_w) else {
                continue;
            };
            let Some(source) = pixels.get(start..start + from_w) else {
                continue;
            };
            let Some((left, line)) = canvas.span_mut(at_y, shown.x, shown.w) else {
                continue;
            };
            // The clip keeps `left` at or after `shown.x`: the pixels of the row it skips.
            let skipped = usize::try_from(left - shown.x).unwrap_or(0);
            if from_w == to_w {
                // The same width, only the height moves: the row is a plain copy.
                if let Some(kept) = source.get(skipped..skipped + line.len()) {
                    line.copy_from_slice(kept);
                }
            } else {
                let Some(columns) = Centres::from(skipped, (from_w, to_w)) else {
                    continue;
                };
                for (pixel, column) in line.iter_mut().zip(columns) {
                    if let Some(kept) = source.get(column) {
                        *pixel = *kept;
                    }
                }
            }
            drawn = Some((row, at_y));
        }
    }

    /// Scales the image now for a pane at `rect`, as [`ImagePane::draw`] would: a host that
    /// receives its images off the loop of its window scales them there, and `draw` then only
    /// copies. Nothing to do with no image, or when it is scaled to that size already.
    pub fn prepare(&mut self, look: &Look, rect: Rect) {
        if let Some(shown) = self.image_rect(rect) {
            self.scale(look, shown);
        }
    }

    /// Scales the image to the size of `shown` into [`ImagePane::scaled`], unless it holds it
    /// already. False with no image, or no pixel to show.
    fn scale(&mut self, look: &Look, shown: Rect) -> bool {
        let (Some((width, height)), Ok(shown_w), Ok(shown_h)) =
            (self.size, u32::try_from(shown.w), u32::try_from(shown.h))
        else {
            return false;
        };
        if shown_w == 0 || shown_h == 0 {
            return false;
        }
        let (sharp, ground) = (look.image_pixels_kept, look.panel);
        let wanted = Scaled {
            size: (shown_w, shown_h),
            image: self.shown,
            sharp,
            ground,
        };
        if self.scaled_as == Some(wanted) {
            return true;
        }
        self.scaled_as = Some(wanted);
        #[cfg(test)]
        {
            self.scalings += 1;
        }
        // Every pixel is written below: the storage is not cleared first.
        self.scaled.resize_kept(shown_w, shown_h);
        let row_width = i64::from(shown_w);
        // Thirty-two bits widened to a usize, as in `show`.
        let (shown_w, shown_h) = (shown_w as usize, shown_h as usize);
        let nearest_across = self.across.lay((width, shown_w), sharp);
        let nearest_down = self.down.lay((height, shown_h), sharp);
        let (pixels, _) = self.image.as_chunks::<IMAGE_CHANNELS>();
        if nearest_across && nearest_down {
            // Each pixel shown is the one of the image under its middle, copied with no light to
            // average; a row of the image repeated down is converted once.
            let mut converted = None;
            for (y, taps) in (0..).zip(&self.down.taps) {
                if converted != Some(taps.first) {
                    converted = Some(taps.first);
                    let row = &pixels[taps.first * width..(taps.first + 1) * width];
                    self.row_shown.clear();
                    self.row_shown.extend(self.across.taps.iter().map(|across| {
                        let [red, green, blue, alpha] = row[across.first];
                        let color = rgb(red, green, blue);
                        if alpha == u8::MAX {
                            color
                        } else {
                            mix(ground, color, alpha)
                        }
                    }));
                }
                if let Some((_, line)) = self.scaled.span_mut(y, 0, row_width) {
                    line.copy_from_slice(&self.row_shown);
                }
            }
            return true;
        }
        let tables = tables();
        // Down, row shown by row shown: the rows of the image it takes are scaled across (each
        // pixel read once in linear light of sixteen bits premultiplied by its alpha, then
        // weighted in whole numbers: the weights summing to 2¹⁴, every sum holds in thirty-two
        // bits) into a ring as tall as a row shown takes rows at most, each row of the image
        // scaled once, as the rows shown move down it.
        let ring_rows = self.down.most;
        self.middle.resize(ring_rows * shown_w, [0; IMAGE_CHANNELS]);
        let halves = u32::from(HALVES_U16);
        let round = WEIGHT_WHOLE / halves;
        let most = u32::from(u16::MAX);
        let mut next_row = 0;
        // Each row shown: the rows of the ring it takes added row by row, then written back in
        // sRGB over the ground.
        self.row_sum.resize(shown_w, [0; IMAGE_CHANNELS]);
        // At most sixteen bits shifted down to fourteen: an index of the table, within a usize.
        let encode = |linear: u32| tables.to_srgb[(linear.min(most) >> ENCODE_SHIFT) as usize];
        for (y, taps) in (0..).zip(&self.down.taps) {
            // The rows of the image it takes, not yet scaled across, scaled into the ring.
            next_row = next_row.max(taps.first);
            while next_row < taps.first + taps.count {
                let row = &pixels[next_row * width..(next_row + 1) * width];
                let slot = next_row % ring_rows;
                let out = &mut self.middle[slot * shown_w..(slot + 1) * shown_w];
                self.row_light.clear();
                self.row_light
                    .extend(row.iter().map(|pixel| tables.premultiplied(*pixel)));
                for (across, value) in self.across.taps.iter().zip(out.iter_mut()) {
                    let mut sum = [round; IMAGE_CHANNELS];
                    let lights = &self.row_light[across.first..];
                    for (weight, light) in self.across.weights(across).iter().zip(lights) {
                        for (part, channel) in sum.iter_mut().zip(light) {
                            *part += weight * u32::from(*channel);
                        }
                    }
                    // The weights sum to the whole: a sum never passes sixteen bits.
                    *value = sum.map(|part| (part >> WEIGHT_BITS) as u16);
                }
                next_row += 1;
            }
            self.row_sum.fill([round; IMAGE_CHANNELS]);
            let rows = (taps.first..taps.first + taps.count).map(|row| {
                let slot = row % ring_rows;
                &self.middle[slot * shown_w..(slot + 1) * shown_w]
            });
            for (weight, row) in self.down.weights(taps).iter().zip(rows) {
                for (total, value) in self.row_sum.iter_mut().zip(row) {
                    for (part, add) in total.iter_mut().zip(value) {
                        *part += weight * u32::from(*add);
                    }
                }
            }
            let Some((_, out)) = self.scaled.span_mut(y, 0, row_width) else {
                continue;
            };
            for (pixel, sum) in out.iter_mut().zip(&self.row_sum) {
                let [red, green, blue, alpha] = sum.map(|part| part >> WEIGHT_BITS);
                *pixel = if alpha == 0 {
                    ground
                } else if alpha == most {
                    // Opaque: premultiplied is plain, no division.
                    rgb(encode(red), encode(green), encode(blue))
                } else {
                    // Back from premultiplied, rounded to the nearest.
                    let plain = |part: u32| (part * most + alpha / halves) / alpha;
                    let color = rgb(
                        encode(plain(red)),
                        encode(plain(green)),
                        encode(plain(blue)),
                    );
                    // An alpha of sixteen bits over the factor that widened it: within eight bits.
                    let coverage = ((alpha + EIGHT_TO_SIXTEEN / halves) / EIGHT_TO_SIXTEEN) as u8;
                    if coverage == u8::MAX {
                        color
                    } else {
                        mix(ground, color, coverage)
                    }
                };
            }
        }
        true
    }
}

/// The largest rectangle of the proportions of an image of `size` within `rect`, centred on the
/// grid of the pixels; at least a pixel on each side where `rect` holds one.
fn fitted((width, height): (usize, usize), rect: Rect) -> Rect {
    if rect.w <= 0 || rect.h <= 0 || width == 0 || height == 0 {
        return Rect::new(rect.x, rect.y, 0, 0);
    }
    // Sides of an image, usizes of at most sixty-four bits: within an i128.
    let (iw, ih) = (width as i128, height as i128);
    let (rw, rh) = (i128::from(rect.w), i128::from(rect.h));
    // The image is as wide as the pane when it is wider in proportion; as high otherwise. The
    // other side, rounded to the nearest pixel (half the divisor added before the division).
    let twice = i128::from(TWICE);
    let (w, h) = if iw * rh >= ih * rw {
        (rw, (ih * rw * twice + iw) / (iw * twice))
    } else {
        ((iw * rh * twice + ih) / (ih * twice), rh)
    };
    let side = |value: i128, most: i64| i64::try_from(value).unwrap_or(most).clamp(1, most);
    rect.centred(side(w, rect.w), side(h, rect.h))
}

/// Fills with `ground` the room of `rect` around `inner`, which lies within it: up to four bands,
/// none under the image.
fn fill_around(canvas: &mut Canvas, rect: Rect, inner: Rect, ground: Pixel) {
    canvas.fill(rect.x, rect.y, rect.w, inner.y - rect.y, ground);
    canvas.fill(
        rect.x,
        inner.bottom(),
        rect.w,
        rect.bottom() - inner.bottom(),
        ground,
    );
    canvas.fill(rect.x, inner.y, inner.x - rect.x, inner.h, ground);
    canvas.fill(
        inner.right(),
        inner.y,
        rect.right() - inner.right(),
        inner.h,
        ground,
    );
}

#[cfg(test)]
// Every `as` of these tests converts a small count, size, place or test value (pixels, places,
// channels below a few thousands, shares of a thousand): within the type it goes to, and exact in
// a float.
mod tests {
    use super::{Centres, IMAGE_CHANNELS, ImagePane, ImageRefused, TapTable, fitted};
    use crate::canvas::{Pixel, rgb};
    use crate::icons::Icon;
    use crate::widgets::test_kit::{count_of, filled_canvas, look, look_and_text, text};
    use crate::widgets::{Look, Rect};

    /// An image of `width` by `height`, each pixel `color` (red, green, blue, alpha).
    fn plain(width: usize, height: usize, color: [u8; IMAGE_CHANNELS]) -> Vec<u8> {
        color.repeat(width * height)
    }

    /// `color`, red, green, blue, as the canvas holds it, opaque.
    fn held([red, green, blue, _]: [u8; IMAGE_CHANNELS]) -> Pixel {
        rgb(red, green, blue)
    }

    /// The look of the chart, an image enlarged kept sharp or smoothed.
    fn look_with(sharp: bool) -> Look {
        Look {
            image_pixels_kept: sharp,
            ..look(1.0)
        }
    }

    /// An image keeps its proportions in a pane of any size, as wide or as high as the pane,
    /// centred, within it.
    #[test]
    fn the_image_keeps_its_proportions_in_a_pane_of_any_size() {
        for (width, height) in [(200, 100), (100, 200), (64, 64), (1920, 1080), (3, 1000)] {
            for (rw, rh) in [
                (300, 300),
                (301, 97),
                (97, 301),
                (1, 1),
                (2560, 1440),
                (5, 7),
            ] {
                let rect = Rect::new(11, 23, rw, rh);
                let shown = fitted((width, height), rect);
                assert!(shown.within(&rect), "{shown:?} in {rect:?}");
                assert!(
                    shown.w == rect.w || shown.h == rect.h,
                    "touches two sides: {shown:?} in {rect:?}"
                );
                // Its proportion, within the rounding of its shorter side to the pixel.
                let wanted = width as f64 / height as f64;
                let low = (shown.w as f64 - 0.5).max(0.5) / (shown.h as f64 + 0.5);
                let high = (shown.w as f64 + 0.5) / (shown.h as f64 - 0.5).max(0.5);
                let thin = shown.w == 1 || shown.h == 1;
                assert!(
                    thin || (low..=high).contains(&wanted),
                    "{width}x{height} in {rect:?}: {shown:?}"
                );
                let (left, right) = (shown.x - rect.x, rect.right() - shown.right());
                let (top, bottom) = (shown.y - rect.y, rect.bottom() - shown.bottom());
                assert!(
                    left.abs_diff(right) <= 1 && top.abs_diff(bottom) <= 1,
                    "centred"
                );
            }
        }
    }

    /// An image shown at its own size lands pixel for pixel, red, green and blue in their places,
    /// the room around it the ground of the panel.
    #[test]
    fn an_image_at_its_own_size_lands_pixel_for_pixel() {
        let (look, text) = look_and_text();
        let image: Vec<u8> = (0..8 * 4)
            .flat_map(|at: u8| [at * 7, 255 - at * 5, at * 3 + 9, 255])
            .collect();
        let mut pane = ImagePane::new();
        assert_eq!(pane.show((8, 4), &image), Ok(()));
        let mut canvas = filled_canvas(40, 20, rgb(9, 9, 9));
        let rect = Rect::new(2, 3, 20, 4);
        pane.draw(&mut canvas, (&text, &look), rect, (Icon::Cube, ""));
        let at = pane.image_rect(rect).unwrap_or_default();
        assert_eq!(at, Rect::new(8, 3, 8, 4));
        for (index, pixel) in image.as_chunks::<IMAGE_CHANNELS>().0.iter().enumerate() {
            let (x, y) = (at.x + (index % 8) as i64, at.y + (index / 8) as i64);
            let want = held(*pixel);
            assert_eq!(canvas.pixel(x, y), Some(want), "({x}, {y})");
        }
        assert_eq!(canvas.pixel(2, 3), Some(look.panel), "the room around");
        assert_eq!(
            canvas.pixel(0, 0),
            Some(rgb(9, 9, 9)),
            "nothing past the pane"
        );
    }

    /// Shrunk, a pattern of black and white keeps its brightness: the mean of the light, not of
    /// the numbers (which would give 128, a darker grey).
    #[test]
    fn an_image_shrunk_keeps_the_mean_of_its_light() {
        let (look, text) = look_and_text();
        let image: Vec<u8> = (0..16 * 16)
            .flat_map(|at: usize| {
                let lit = (at % 16 + at / 16).is_multiple_of(2);
                let value = if lit { 255 } else { 0 };
                [value, value, value, 255]
            })
            .collect();
        let mut pane = ImagePane::new();
        assert_eq!(pane.show((16, 16), &image), Ok(()));
        let mut canvas = filled_canvas(4, 4, rgb(0, 0, 0));
        pane.draw(
            &mut canvas,
            (&text, &look),
            Rect::new(0, 0, 4, 4),
            (Icon::Cube, ""),
        );
        // Half the light: 0.5 in linear light is 188 in sRGB.
        for pixel in canvas.pixels() {
            assert!((187..=189).contains(&pixel[0]), "{pixel:?}");
        }
    }

    /// An image prepared off the loop for a pane is only copied when the pane is drawn: the first
    /// drawing at that size allocates nothing.
    #[test]
    fn an_image_prepared_is_only_copied_when_drawn() {
        let (look, text) = look_and_text();
        let rect = Rect::new(0, 0, 160, 90);
        let mut pane = ImagePane::new();
        assert_eq!(
            pane.show((320, 180), &plain(320, 180, [9, 99, 199, 255])),
            Ok(())
        );
        pane.prepare(&look, rect);
        let mut canvas = filled_canvas(160, 90, rgb(0, 0, 0));
        let counted = allocation_counter::measure(|| {
            pane.draw(&mut canvas, (&text, &look), rect, (Icon::Cube, ""));
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        assert_eq!(canvas.pixel(80, 45), Some(rgb(9, 99, 199)));
    }

    /// The scaling kept sharp and the copy while the size moves take the same pixel under each
    /// centre, the one `⌊(2x + 1)·from / (2·to)⌋` gives, at every pair of sides up to 400 pixels
    /// and from any pixel shown on: the image never jumps when the copy gives way to the scaling.
    #[test]
    fn the_sharp_scaling_and_the_copy_take_the_same_pixel_at_every_size() {
        let most = 400usize;
        let mut table = TapTable::default();
        for from in 1..=most {
            for to in 1..=most {
                let under = |x: usize| (2 * x + 1) * from / (2 * to);
                let Some(centres) = Centres::from(0, (from, to)) else {
                    panic!("{from} on {to}: no centres");
                };
                for (x, pixel) in centres.take(to).enumerate() {
                    assert_eq!(pixel, under(x), "{from} on {to}, pixel {x}");
                }
                let first = to / 3;
                if let Some(centres) = Centres::from(first, (from, to)) {
                    for (x, pixel) in (first..to).zip(centres) {
                        assert_eq!(pixel, under(x), "{from} on {to} from {first}, pixel {x}");
                    }
                }
                if from <= to {
                    assert!(table.lay((from, to), true), "{from} on {to}: the nearest");
                    for (x, taps) in table.taps.iter().enumerate() {
                        assert_eq!(taps.first, under(x), "{from} shown on {to}, pixel {x}");
                    }
                }
            }
        }
    }

    /// The copy made while the size moves takes, for each pixel, the pixel of the image scaled
    /// before under its centre, as the division `⌊(2x + 1)·from / (2·to)⌋` gives it across and
    /// down: rows of the same width as the image, rows repeated down, and the image cut by a clip
    /// on its left, on its right, on its top and its bottom, or not cut; nothing outside the
    /// clip. The stepping along a row never drifts from the division.
    #[test]
    fn a_copy_while_the_size_moves_takes_the_pixel_under_the_centre_of_each() {
        let (width, height) = (37i64, 23i64);
        let image: Vec<u8> = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| [(x * 7) as u8, (y * 11) as u8, 3, 255])
            .collect();
        let mut pane = ImagePane::new();
        assert_eq!(pane.show((width as u32, height as u32), &image), Ok(()));
        pane.prepare(&look(1.0), Rect::new(0, 0, width, height));
        let scaled = pane.scaled.pixels().to_vec();
        let nearest = |at: i64, from: i64, to: i64| (2 * at + 1) * from / (2 * to);
        for (to_w, to_h) in [
            (100, 60),
            (20, 9),
            (37, 23),
            (37, 50),
            (37, 10),
            (74, 5),
            (1, 1),
            (150, 3),
        ] {
            let shown = Rect::new(5, 4, to_w, to_h);
            let clips = [
                (0, 0, 160, 90),
                (13, 0, 160, 90),
                (0, 0, shown.x + to_w / 2, 90),
                (0, shown.y + to_h / 3, 160, to_h / 3 + 1),
            ];
            for clip in clips {
                let mut canvas = filled_canvas(160, 90, rgb(0, 0, 0));
                let before = canvas.clip_to(clip);
                pane.copy_nearest(&mut canvas, shown);
                canvas.restore(before);
                let inside = |x: i64, y: i64| {
                    (clip.0..clip.0 + clip.2).contains(&x) && (clip.1..clip.1 + clip.3).contains(&y)
                };
                for y in 0..to_h {
                    for x in 0..to_w {
                        let (at_x, at_y) = (shown.x + x, shown.y + y);
                        let wanted = if inside(at_x, at_y) {
                            let (column, row) = (nearest(x, width, to_w), nearest(y, height, to_h));
                            scaled[usize::try_from(row * width + column).unwrap_or(0)]
                        } else {
                            rgb(0, 0, 0)
                        };
                        assert_eq!(
                            canvas.pixel(at_x, at_y),
                            Some(wanted),
                            "{to_w}×{to_h} in {clip:?} at {x}, {y}"
                        );
                    }
                }
            }
        }
    }

    /// While the size moves, a drawing that copies the image scaled before allocates nothing.
    #[test]
    fn a_copy_while_the_size_moves_allocates_nothing() {
        let (look, text) = look_and_text();
        let mut pane = ImagePane::new();
        assert_eq!(
            pane.show((64, 48), &plain(64, 48, [30, 60, 90, 255])),
            Ok(())
        );
        let mut canvas = filled_canvas(200, 150, rgb(0, 0, 0));
        pane.prepare(&look, Rect::new(0, 0, 64, 48));
        pane.draw(
            &mut canvas,
            (&text, &look),
            Rect::new(0, 0, 64, 48),
            (Icon::Cube, ""),
        );
        let moved = Rect::new(0, 0, 150, 120);
        let counted = allocation_counter::measure(|| {
            pane.draw(&mut canvas, (&text, &look), moved, (Icon::Cube, ""));
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        assert!(pane.stale(&look, moved), "a copy, to be drawn again");
        assert_eq!(pane.scalings, 1, "no scaling while the size moves");
    }

    /// While the size of the pane moves, the image is only copied from its scaling before, never
    /// scaled again, and the pane stays stale; at a size that rests, it is scaled once.
    #[test]
    fn while_the_size_moves_the_image_is_copied_and_scaled_once_at_rest() {
        let (look, text) = look_and_text();
        let mut pane = ImagePane::new();
        assert_eq!(
            pane.show((640, 360), &plain(640, 360, [30, 60, 90, 255])),
            Ok(())
        );
        let mut canvas = filled_canvas(400, 300, rgb(0, 0, 0));
        let first = Rect::new(0, 0, 320, 180);
        pane.draw(&mut canvas, (&text, &look), first, (Icon::Cube, ""));
        assert_eq!(pane.scalings, 1);
        for width in [330, 341, 352, 368, 380] {
            let rect = Rect::new(0, 0, width, 250);
            pane.draw(&mut canvas, (&text, &look), rect, (Icon::Cube, ""));
            assert!(
                pane.stale(&look, rect),
                "{width}: a copy, to be drawn again"
            );
            let middle = pane.image_rect(rect).unwrap_or_default().middle_px();
            assert_eq!(canvas.pixel(middle.0, middle.1), Some(rgb(30, 60, 90)));
        }
        assert_eq!(pane.scalings, 1, "no scaling while the size moves");
        let rest = Rect::new(0, 0, 380, 250);
        pane.draw(&mut canvas, (&text, &look), rest, (Icon::Cube, ""));
        assert_eq!(pane.scalings, 2, "one at rest");
        assert!(!pane.stale(&look, rest));
    }

    /// Shrunk, the image keeps in memory only the rows of its scaling across that a row shown
    /// takes, about twice the step between two rows shown and two, never the whole image.
    #[test]
    fn an_image_shrunk_keeps_only_a_ring_of_rows() {
        let (look, text) = look_and_text();
        let mut pane = ImagePane::new();
        assert_eq!(
            pane.show((1920, 1080), &plain(1920, 1080, [40, 80, 120, 255])),
            Ok(())
        );
        let rect = Rect::new(0, 0, 192, 108);
        let mut canvas = filled_canvas(192, 108, rgb(0, 0, 0));
        pane.draw(&mut canvas, (&text, &look), rect, (Icon::Cube, ""));
        // A step of ten rows: a row shown takes at most twenty-two.
        let bound = 22 * 192;
        assert!(
            pane.middle.capacity() <= bound,
            "{} kept for {bound}",
            pane.middle.capacity()
        );
        assert_eq!(count_of(&canvas, rgb(40, 80, 120)), 192 * 108);
    }

    /// Shrunk past thousands of pixels to a few, a white image stays white: the weights of a
    /// pixel shown sum to the whole however many they are.
    #[test]
    fn an_image_shrunk_to_a_few_pixels_keeps_its_white() {
        let (look, text) = look_and_text();
        let white = [255, 255, 255, 255];
        let mut pane = ImagePane::new();
        assert_eq!(pane.show((18_331, 1), &plain(18_331, 1, white)), Ok(()));
        let rect = Rect::new(0, 0, 3, 1);
        let mut canvas = filled_canvas(3, 1, rgb(0, 0, 0));
        pane.draw(&mut canvas, (&text, &look), rect, (Icon::Cube, ""));
        assert_eq!(count_of(&canvas, held(white)), 3);
    }

    /// Sides whose bytes the memory cannot count are refused, not wrapped.
    #[test]
    fn an_image_too_large_to_count_is_refused() {
        let mut pane = ImagePane::new();
        assert_eq!(
            pane.show((u32::MAX, u32::MAX), &[]),
            Err(ImageRefused::TooLarge)
        );
    }

    /// Shrunk, an image of one colour keeps it, red, green and blue in their places; half clear,
    /// it lies over the ground by half.
    #[test]
    fn an_image_shrunk_keeps_its_colour() {
        let (look, text) = look_and_text();
        let colour = [200, 30, 90, 255];
        let mut pane = ImagePane::new();
        assert_eq!(pane.show((12, 12), &plain(12, 12, colour)), Ok(()));
        let rect = Rect::new(0, 0, 3, 3);
        let mut canvas = filled_canvas(3, 3, rgb(0, 0, 0));
        pane.draw(&mut canvas, (&text, &look), rect, (Icon::Cube, ""));
        assert_eq!(count_of(&canvas, held(colour)), 9);
        assert_eq!(
            pane.show((12, 12), &plain(12, 12, [200, 30, 90, 128])),
            Ok(())
        );
        pane.draw(&mut canvas, (&text, &look), rect, (Icon::Cube, ""));
        let half = crate::canvas::mix(look.panel, held(colour), 128);
        assert_eq!(count_of(&canvas, half), 9);
    }

    /// Enlarged, a pixel stays a sharp square by default; smoothed when the setting says so.
    #[test]
    fn an_image_enlarged_keeps_its_pixels_square_unless_smoothed() {
        let text = text(1.0);
        let (black, white) = ([0, 0, 0, 255], [255, 255, 255, 255]);
        let image = [black, white, white, black].concat();
        let rect = Rect::new(0, 0, 8, 8);
        let mut canvas = filled_canvas(8, 8, rgb(1, 2, 3));
        let mut pane = ImagePane::new();
        assert_eq!(pane.show((2, 2), &image), Ok(()));
        pane.draw(
            &mut canvas,
            (&text, &look_with(true)),
            rect,
            (Icon::Cube, ""),
        );
        assert_eq!(count_of(&canvas, held(black)), 32);
        assert_eq!(count_of(&canvas, held(white)), 32);
        pane.draw(
            &mut canvas,
            (&text, &look_with(false)),
            rect,
            (Icon::Cube, ""),
        );
        let between = canvas
            .pixels()
            .iter()
            .filter(|pixel| pixel[0] != 0 && pixel[0] != u8::MAX)
            .count();
        assert!(between > 0, "smoothed, greys between the squares");
    }

    /// With no image, the pane shows the empty state: its glyph, in the middle of the ground.
    #[test]
    fn a_pane_with_no_image_shows_the_empty_state() {
        let (look, text) = look_and_text();
        let mut canvas = filled_canvas(300, 200, rgb(9, 9, 9));
        let mut pane = ImagePane::new();
        let rect = Rect::new(0, 0, 300, 200);
        pane.draw(
            &mut canvas,
            (&text, &look),
            rect,
            (Icon::Cube, "No image yet"),
        );
        assert_eq!(count_of(&canvas, rgb(9, 9, 9)), 0, "the ground everywhere");
        let ground = count_of(&canvas, look.panel);
        assert!(ground < 300 * 200, "a glyph and a sentence drawn");
        assert_eq!(pane.image_rect(rect), None);
        assert_eq!(pane.show((1, 1), &[0, 0, 0, 255]), Ok(()));
        pane.clear();
        assert_eq!(pane.size, None);
    }

    /// An image whose bytes do not match its sides is refused, the one before kept.
    #[test]
    fn an_image_of_the_wrong_length_is_refused() {
        let mut pane = ImagePane::new();
        assert_eq!(pane.show((0, 3), &[]), Err(ImageRefused::Empty));
        assert_eq!(pane.show((2, 2), &plain(2, 2, [1, 2, 3, 255])), Ok(()));
        assert_eq!(
            pane.show((2, 3), &plain(2, 2, [1, 2, 3, 255])),
            Err(ImageRefused::Length {
                asked: 24,
                given: 16
            })
        );
        assert_eq!(pane.size, Some((2, 2)));
    }

    /// A pane drawn is not stale until an image is shown, cleared, or another rectangle asked; a
    /// new image of the same sides, and the pane drawn again, allocate nothing.
    #[test]
    fn a_pane_unchanged_is_not_drawn_again_and_a_new_image_allocates_nothing() {
        let (text, look) = (text(2.0), look(2.0));
        let rect = Rect::new(0, 0, 300, 200);
        let mut canvas = filled_canvas(300, 200, rgb(0, 0, 0));
        let (first, second) = (
            plain(640, 360, [200, 10, 10, 255]),
            plain(640, 360, [10, 200, 10, 255]),
        );
        let mut pane = ImagePane::new();
        assert!(pane.stale(&look, rect), "never drawn");
        pane.draw(&mut canvas, (&text, &look), rect, (Icon::Cube, ""));
        assert!(!pane.stale(&look, rect), "the empty state drawn");
        assert_eq!(pane.show((640, 360), &first), Ok(()));
        assert!(pane.stale(&look, rect), "an image shown");
        pane.draw(&mut canvas, (&text, &look), rect, (Icon::Cube, ""));
        assert!(!pane.stale(&look, rect));
        assert!(pane.stale(&look, Rect::new(0, 0, 301, 200)), "another size");
        let smoothed = Look {
            image_pixels_kept: !look.image_pixels_kept,
            ..look
        };
        assert!(pane.stale(&smoothed, rect), "pixels kept or smoothed");
        let other_ground = Look {
            panel: rgb(1, 2, 3),
            ..look
        };
        assert!(pane.stale(&other_ground, rect), "another ground");
        assert_eq!(pane.show((640, 360), &first), Ok(()));
        assert!(pane.stale(&look, rect), "a new image of the same sides");
        pane.draw(&mut canvas, (&text, &look), rect, (Icon::Cube, ""));
        let counted = allocation_counter::measure(|| {
            assert_eq!(pane.show((640, 360), &second), Ok(()));
            pane.draw(&mut canvas, (&text, &look), rect, (Icon::Cube, ""));
            pane.draw(&mut canvas, (&text, &look), rect, (Icon::Cube, ""));
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        let middle = pane.image_rect(rect).unwrap_or_default().middle_px();
        assert_eq!(canvas.pixel(middle.0, middle.1), Some(rgb(10, 200, 10)));
        pane.clear();
        assert!(pane.stale(&look, rect), "cleared");
    }

    /// The time an image of 1920 by 1080 pixels, and one of 3840 by 2160, take to be scaled into
    /// a pane of a quarter of a screen of 4112 by 2658 pixels and into a pane of the whole screen,
    /// their pixels kept or smoothed when enlarged; then drawn again, only copied: printed, not
    /// held to a bound.
    #[test]
    #[ignore = "a measure, run by hand"]
    fn an_image_scaled_into_a_pane_timed() {
        let text = text(2.0);
        let mut canvas = filled_canvas(4112, 2658, rgb(0, 0, 0));
        for (width, height) in [(1920u32, 1080u32), (3840, 2160)] {
            let image: Vec<u8> = (0..width as usize * height as usize)
                .flat_map(|at| [(at % 251) as u8, (at % 241) as u8, (at % 239) as u8, 255])
                .collect();
            for rect in [Rect::new(0, 0, 2050, 1320), Rect::new(0, 0, 4112, 2658)] {
                for sharp in [true, false] {
                    let look = Look {
                        image_pixels_kept: sharp,
                        ..look(2.0)
                    };
                    let mut pane = ImagePane::new();
                    let rounds = 10;
                    let began = std::time::Instant::now();
                    for _ in 0..rounds {
                        assert_eq!(pane.show((width, height), &image), Ok(()));
                        pane.draw(&mut canvas, (&text, &look), rect, (Icon::Cube, ""));
                    }
                    let scaled = began.elapsed() / rounds;
                    let began = std::time::Instant::now();
                    for _ in 0..rounds {
                        pane.draw(&mut canvas, (&text, &look), rect, (Icon::Cube, ""));
                    }
                    let copied = began.elapsed() / rounds;
                    println!(
                        "{width}x{height} into {}x{}, kept {sharp}: shown and scaled {scaled:?}, drawn again {copied:?}",
                        rect.w, rect.h
                    );
                }
            }
        }
    }
}

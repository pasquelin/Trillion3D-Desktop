//! The glyphs drawn: each glyph of a font, at a size, a place in its variation space and a quarter
//! of a pixel across, rasterized once by coverage (8 bits a pixel) and kept.
//!
//! The outline comes from Skrifa, hinted for smooth rendering with a light touch: the vertical
//! extents of stems and the heights of letters land on the grid of pixels, while the spacing laid
//! out stays as it was. The storage is reserved once,
//! at its bounds; when a new glyph does not fit, the cache empties whole and fills again (its
//! storage kept). A glyph already seen is found with no allocation.

use std::collections::HashMap;

use ab_glyph_rasterizer::{Point, Rasterizer, point};
use parley::fontique::Blob;
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::{
    DrawSettings, HintingInstance, HintingOptions, OutlineGlyphCollection, OutlinePen, SmoothMode,
    Target,
};
use skrifa::{FontRef, GlyphId, MetadataProvider};

/// Fixed (quality): the positions within a pixel a glyph is rasterized at, across. Four steps of a
/// quarter of a pixel: the spacing laid out stays, to a quarter of a pixel.
pub(super) const SUBPIXEL_STEPS: usize = 4;

/// Fixed (format): the coordinates of variation of a font read at most.
pub(super) const MAX_COORDS: usize = 16;

/// A glyph to draw: its font, glyph, size, variation and quarter of a pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct GlyphKey {
    /// The identity of the data of its font.
    pub(super) font: u64,
    /// The index of the font in its data.
    pub(super) index: u32,
    /// The glyph.
    pub(super) glyph: u32,
    /// Its size in pixels, as the bits of a float.
    pub(super) size: u32,
    /// A digest of its coordinates of variation.
    pub(super) coords: u64,
    /// The quarter of a pixel it starts at.
    pub(super) step: u8,
}

/// The coverage of a glyph rasterized.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Bitmap {
    /// Its left edge, in pixels from the origin of the glyph.
    pub(super) left: i32,
    /// Its top edge, in pixels from the baseline (negative above it).
    pub(super) top: i32,
    /// Its width, in pixels.
    pub(super) width: u32,
    /// Its height, in pixels.
    pub(super) height: u32,
    /// Where its coverage starts in the block, rows packed top to bottom.
    pub(super) start: usize,
}

/// What a hinting instance hints: a font, its index, a size and a place in its variation space.
type HinterKey = (u64, u32, u32, u64);

/// The hinting of one font at one size and place in its variation space.
struct Hinter {
    /// What it hints.
    key: HinterKey,
    /// The instance.
    instance: HintingInstance,
}

/// The hinting instances made, a few, the oldest replaced when full.
struct Hinters {
    /// The instances.
    kept: Vec<Hinter>,
    /// The instances kept at most.
    limit: usize,
    /// The next replaced when full.
    next: usize,
}

impl Hinters {
    /// The instance of `key`, made on first use; `None` when the font cannot be hinted.
    fn get(
        &mut self,
        key: HinterKey,
        outlines: &OutlineGlyphCollection<'_>,
        size: Size,
        location: LocationRef<'_>,
    ) -> Option<&HintingInstance> {
        if let Some(found) = self.kept.iter().position(|hinter| hinter.key == key) {
            return Some(&self.kept[found].instance);
        }
        let target = Target::Smooth {
            mode: SmoothMode::Light,
            symmetric_rendering: true,
            preserve_linear_metrics: true,
        };
        let options = HintingOptions {
            target,
            ..HintingOptions::default()
        };
        let instance = HintingInstance::new(outlines, size, location, options).ok()?;
        let hinter = Hinter { key, instance };
        let place = if self.kept.len() < self.limit {
            self.kept.push(hinter);
            self.kept.len() - 1
        } else {
            let place = self.next % self.limit;
            self.kept[place] = hinter;
            self.next = place + 1;
            place
        };
        Some(&self.kept[place].instance)
    }
}

/// The glyphs drawn: see the head of the module.
pub(super) struct Glyphs {
    /// The glyphs it holds at most.
    limit: usize,
    /// The bitmaps, by glyph.
    index: HashMap<GlyphKey, Bitmap>,
    /// The coverage of every bitmap, one byte a pixel.
    coverage: Vec<u8>,
    /// The hinting instances.
    hinters: Hinters,
    /// The rasterizer, reused.
    raster: Rasterizer,
}

impl Glyphs {
    /// An empty cache of up to `limit` glyphs, `coverage_bytes` bytes of coverage and
    /// `hinters` hinting instances. Off the images: it allocates its bounds.
    pub(super) fn new(limit: usize, coverage_bytes: usize, hinters: usize) -> Self {
        let (limit, hinters) = (limit.max(1), hinters.max(1));
        Self {
            limit,
            index: HashMap::with_capacity(limit),
            coverage: Vec::with_capacity(coverage_bytes),
            hinters: Hinters {
                kept: Vec::with_capacity(hinters),
                limit: hinters,
                next: 0,
            },
            raster: Rasterizer::new(0, 0),
        }
    }

    /// Empties the cache; its storage stays.
    pub(super) fn clear(&mut self) {
        self.index.clear();
        self.coverage.clear();
    }

    /// The bitmap of `key` and its coverage, rasterized from `font` (the data of the font, its
    /// index) at the coordinates of variation `coords` (their bits) on first use; `None` for a
    /// glyph that cannot be drawn.
    pub(super) fn get(
        &mut self,
        key: GlyphKey,
        font: (&Blob<u8>, u32),
        coords: impl Iterator<Item = i16>,
    ) -> Option<(Bitmap, &[u8])> {
        let bitmap = match self.index.get(&key) {
            Some(bitmap) => *bitmap,
            None => self.rasterize(key, font, coords)?,
        };
        let bytes = bitmap.width as usize * bitmap.height as usize;
        Some((bitmap, &self.coverage[bitmap.start..bitmap.start + bytes]))
    }

    /// Rasterizes the glyph of `key` and keeps it. Off the images: once per glyph.
    fn rasterize(
        &mut self,
        key: GlyphKey,
        (data, index): (&Blob<u8>, u32),
        coords: impl Iterator<Item = i16>,
    ) -> Option<Bitmap> {
        let font = FontRef::from_index(data.data(), index).ok()?;
        let outlines = font.outline_glyphs();
        let outline = outlines.get(GlyphId::new(key.glyph))?;
        let mut location = [NormalizedCoord::ZERO; MAX_COORDS];
        let mut count = 0;
        for (into, bits) in location.iter_mut().zip(coords) {
            *into = NormalizedCoord::from_bits(bits);
            count += 1;
        }
        let location = LocationRef::new(&location[..count]);
        let size = Size::new(f32::from_bits(key.size));
        let Self {
            limit,
            index: kept,
            coverage,
            hinters,
            raster,
        } = self;
        let hinter = hinters.get(
            (key.font, key.index, key.size, key.coords),
            &outlines,
            size,
            location,
        );
        let settings = || match hinter {
            Some(instance) => DrawSettings::hinted(instance, false),
            None => DrawSettings::unhinted(size, location),
        };
        // First the bounds, then the coverage, moved by the quarter of a pixel.
        let shift = f32::from(key.step) / SUBPIXEL_STEPS as f32;
        let mut bounds = Bounds::default();
        outline.draw(settings(), &mut bounds).ok()?;
        if bounds.empty() {
            let bitmap = Bitmap::default();
            kept.insert(key, bitmap);
            return Some(bitmap);
        }
        let left = (bounds.x_min + shift).floor();
        let right = (bounds.x_max + shift).ceil();
        let top = (-bounds.y_max).floor();
        let bottom = (-bounds.y_min).ceil();
        let width = (right - left).max(0.0) as usize;
        let height = (bottom - top).max(0.0) as usize;
        let bytes = width * height;
        if kept.len() >= *limit || coverage.capacity() - coverage.len() < bytes {
            // Full: the cache empties whole, its storage kept.
            kept.clear();
            coverage.clear();
            if coverage.capacity() < bytes {
                return None;
            }
        }
        raster.reset(width, height);
        let mut pen = RasterPen {
            raster,
            origin: (shift - left, -top),
            start: point(0.0, 0.0),
            last: point(0.0, 0.0),
        };
        outline.draw(settings(), &mut pen).ok()?;
        let start = coverage.len();
        coverage.resize(start + bytes, 0);
        let block = &mut coverage[start..];
        raster.for_each_pixel(|at, value| {
            if let Some(byte) = block.get_mut(at) {
                *byte = (value.clamp(0.0, 1.0) * f32::from(u8::MAX)).round() as u8;
            }
        });
        let bitmap = Bitmap {
            left: left as i32,
            top: top as i32,
            width: width as u32,
            height: height as u32,
            start,
        };
        kept.insert(key, bitmap);
        Some(bitmap)
    }

    /// Where its storage is and how much it holds: the same as long as nothing is added.
    #[cfg(test)]
    pub(super) fn storage(&self) -> [usize; 4] {
        [
            self.index.len(),
            self.coverage.as_ptr() as usize,
            self.coverage.len(),
            self.index.capacity(),
        ]
    }
}

/// A digest of the bits of coordinates of variation, for the key of a glyph: FNV-1a.
pub(super) fn digest_coords(coords: impl Iterator<Item = i16>) -> u64 {
    fnv(super::FNV_OFFSET, coords.flat_map(i16::to_le_bytes))
}

/// The digest FNV-1a `hash` carried on over `bytes`.
pub(super) fn fnv(hash: u64, bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(hash, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(super::FNV_PRIME)
    })
}

/// The bounds of an outline, in pixels of the font with y up.
#[derive(Clone, Copy, Debug)]
struct Bounds {
    x_min: f32,
    y_min: f32,
    x_max: f32,
    y_max: f32,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            x_min: f32::INFINITY,
            y_min: f32::INFINITY,
            x_max: f32::NEG_INFINITY,
            y_max: f32::NEG_INFINITY,
        }
    }
}

impl Bounds {
    /// Whether nothing was drawn.
    fn empty(&self) -> bool {
        self.x_min > self.x_max || self.y_min > self.y_max
    }

    /// Takes in the point `x`, `y`.
    fn add(&mut self, x: f32, y: f32) {
        self.x_min = self.x_min.min(x);
        self.y_min = self.y_min.min(y);
        self.x_max = self.x_max.max(x);
        self.y_max = self.y_max.max(y);
    }
}

impl OutlinePen for Bounds {
    fn move_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.add(cx0, cy0);
        self.add(x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.add(cx0, cy0);
        self.add(cx1, cy1);
        self.add(x, y);
    }

    fn close(&mut self) {}
}

/// A pen that rasterizes an outline: pixels of the font with y up, moved by `origin` and turned
/// y down.
struct RasterPen<'a> {
    /// The rasterizer.
    raster: &'a mut Rasterizer,
    /// Where the origin of the glyph lies in the rasterizer.
    origin: (f32, f32),
    /// The start of the contour.
    start: Point,
    /// The last point drawn.
    last: Point,
}

impl RasterPen<'_> {
    /// The point of the rasterizer for `x`, `y`.
    fn at(&self, x: f32, y: f32) -> Point {
        point(x + self.origin.0, self.origin.1 - y)
    }
}

impl OutlinePen for RasterPen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.start = self.at(x, y);
        self.last = self.start;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let to = self.at(x, y);
        self.raster.draw_line(self.last, to);
        self.last = to;
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let (control, to) = (self.at(cx0, cy0), self.at(x, y));
        self.raster.draw_quad(self.last, control, to);
        self.last = to;
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let (first, second, to) = (self.at(cx0, cy0), self.at(cx1, cy1), self.at(x, y));
        self.raster.draw_cubic(self.last, first, second, to);
        self.last = to;
    }

    fn close(&mut self) {
        if self.last != self.start {
            self.raster.draw_line(self.last, self.start);
        }
        self.last = self.start;
    }
}

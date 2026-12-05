//! The glyphs drawn: each glyph of a font, at a size, a place in its variation space and a quarter
//! of a pixel across, rasterized once by coverage (8 bits a pixel) and kept.
//!
//! The outline comes from Skrifa, hinted for smooth rendering with a light touch: the vertical
//! extents of stems and the heights of letters land on the grid of pixels, while the spacing laid
//! out stays as it was.
//!
//! Two generations, each within the bounds, their storage reserved once: new glyphs go into the
//! current one; when it is full, it becomes the previous one and the one before is forgotten. A
//! glyph found in the previous one is copied into the current one, never rasterized again: what a
//! screen shows stays kept, however many images it is drawn, as long as it fits one generation;
//! past that, its glyphs are copied from one generation to the other, still not rasterized. A
//! glyph already seen is found with no allocation.

use std::collections::HashMap;

use crate::numbers::TWICE_USIZE;
use ab_glyph_rasterizer::{Point, Rasterizer, point};
use parley::fontique::Blob;
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::{
    DrawSettings, HintingInstance, HintingOptions, OutlineGlyphCollection, OutlinePen, SmoothMode,
    Target,
};
use skrifa::{FontRef, GlyphId, MetadataProvider};

/// Setting default (controls.text.subpixel_steps): the positions within a pixel a glyph is
/// rasterized at, across. Four steps of a quarter of a pixel: the spacing laid out stays, to a
/// quarter of a pixel.
pub const SUBPIXEL_STEPS: u32 = 4;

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

/// A generation of glyphs: their bitmaps and their coverage.
struct Generation {
    /// The bitmaps, by glyph.
    index: HashMap<GlyphKey, Bitmap>,
    /// The coverage of every bitmap, one byte a pixel.
    coverage: Vec<u8>,
}

impl Generation {
    /// An empty generation, its room for `limit` glyphs and `coverage_bytes` bytes reserved.
    fn new(limit: usize, coverage_bytes: usize) -> Self {
        Self {
            index: HashMap::with_capacity(limit),
            coverage: Vec::with_capacity(coverage_bytes),
        }
    }

    /// Empties it; its storage stays.
    fn clear(&mut self) {
        self.index.clear();
        self.coverage.clear();
    }

    /// Whether a glyph of `bytes` more fits it, within `bound` (glyphs, bytes).
    fn fits(&self, bound: (usize, usize), bytes: usize) -> bool {
        self.index.len() < bound.0 && self.coverage.len() + bytes <= bound.1
    }
}

/// Setting default (controls.text.cache_regrets_share): a generation where more than one glyph in
/// this many was forgotten just before it began does not hold what is drawn: the cache grows.
/// Scrolling through new text forgets nothing it draws again; drawing more than a generation
/// holds, again and again, forgets what it draws next.
pub const REGRETS_SHARE: u32 = 8;

/// The two generations of glyphs, and their bounds.
struct Generations {
    /// The generation new glyphs go into.
    current: Generation,
    /// The generation before it, whose glyphs are copied into the current one when drawn.
    previous: Generation,
    /// The glyphs of the generation forgotten last, by key alone: a glyph rasterized again soon
    /// after it was forgotten is a regret.
    forgotten: HashMap<GlyphKey, Bitmap>,
    /// The glyphs and the bytes of coverage a generation holds at most now.
    bound: (usize, usize),
    /// The bound it starts at, and goes back to when emptied.
    base: (usize, usize),
    /// The largest the bound grows to.
    most: (usize, usize),
    /// The glyphs rasterized again since the current generation began, that the generation
    /// forgotten last held.
    regrets: usize,
    /// The share of regrets past which the cache grows: one glyph in this many.
    regrets_share: usize,
}

impl Generations {
    /// Notes that the glyph of `key`, not in the two generations, is rasterized: a regret if the
    /// generation forgotten last held it.
    fn note_missed(&mut self, key: &GlyphKey) {
        if self.forgotten.contains_key(key) {
            self.regrets += 1;
        }
    }

    /// Makes room in the current generation for a glyph of `bytes`: when it is full, it becomes
    /// the previous one and the one before is forgotten. A generation filled for more than a
    /// share by glyphs forgotten just before means that what is drawn does not fit: the bound then
    /// doubles, up to its most, said on the output of errors at each step (the storage grows
    /// then, once).
    fn make_room(&mut self, bytes: usize) {
        if self.current.fits(self.bound, bytes) {
            return;
        }
        if self.regrets_share * self.regrets > self.bound.0 && self.bound != self.most {
            self.bound = (
                (TWICE_USIZE * self.bound.0).min(self.most.0),
                (TWICE_USIZE * self.bound.1).min(self.most.1),
            );
            eprintln!(
                "t3dd_controls: the glyphs drawn do not fit the cache: it grows to {} glyphs",
                self.bound.0
            );
        }
        // The previous generation is forgotten (its keys kept to know a regret), the current one
        // becomes the previous one, and the storage of the forgotten one starts anew.
        std::mem::swap(&mut self.forgotten, &mut self.previous.index);
        std::mem::swap(&mut self.current, &mut self.previous);
        self.current.clear();
        self.regrets = 0;
        let (glyphs, bytes) = self.bound;
        self.current.index.reserve(glyphs);
        self.current.coverage.reserve_exact(bytes);
    }
}

/// The glyphs drawn: see the head of the module.
pub(super) struct Glyphs {
    /// The two generations.
    generations: Generations,
    /// The hinting instances.
    hinters: Hinters,
    /// The rasterizer, reused.
    raster: Rasterizer,
    /// The positions within a pixel a glyph is rasterized at, across.
    steps: usize,
    /// The glyphs rasterized so far.
    #[cfg(test)]
    rasterized: usize,
}

impl Glyphs {
    /// An empty cache of two generations of up to `bound` glyphs and bytes of coverage each,
    /// growing to `most` when what is drawn does not fit (when more than one glyph in
    /// `regrets_share` was forgotten just before), and of `hinters` hinting instances, each glyph
    /// rasterized at one of `steps` positions within a pixel. Off the images: it allocates its
    /// bounds.
    pub(super) fn new(
        (bound, most): ((usize, usize), (usize, usize)),
        hinters: usize,
        (steps, regrets_share): (usize, usize),
    ) -> Self {
        let (bound, hinters) = ((bound.0.max(1), bound.1), hinters.max(1));
        Self {
            generations: Generations {
                current: Generation::new(bound.0, bound.1),
                previous: Generation::new(bound.0, bound.1),
                forgotten: HashMap::with_capacity(bound.0),
                bound,
                base: bound,
                most: (most.0.max(bound.0), most.1.max(bound.1)),
                regrets: 0,
                regrets_share: regrets_share.max(1),
            },
            hinters: Hinters {
                kept: Vec::with_capacity(hinters),
                limit: hinters,
                next: 0,
            },
            raster: Rasterizer::new(0, 0),
            steps: steps.max(1),
            #[cfg(test)]
            rasterized: 0,
        }
    }

    /// The positions within a pixel a glyph is rasterized at, across.
    pub(super) fn steps(&self) -> usize {
        self.steps
    }

    /// Empties the cache and brings it back to its first bounds: the storage it reserved for
    /// them stays, what it grew past them is given back (what made it grow was drawn with the
    /// values left behind).
    pub(super) fn clear(&mut self) {
        let generations = &mut self.generations;
        let (glyphs, bytes) = generations.base;
        generations.bound = generations.base;
        for generation in [&mut generations.current, &mut generations.previous] {
            generation.clear();
            generation.index.shrink_to(glyphs);
            generation.coverage.shrink_to(bytes);
        }
        generations.forgotten.clear();
        generations.forgotten.shrink_to(glyphs);
        generations.regrets = 0;
    }

    /// The bitmap of `key` and its coverage, rasterized from `font` (the data of the font, its
    /// index) at the coordinates of variation `coords` (their bits) on first use, copied from the
    /// previous generation when found there; `None` for a glyph that cannot be drawn.
    pub(super) fn get(
        &mut self,
        key: GlyphKey,
        font: (&Blob<u8>, u32),
        coords: impl Iterator<Item = i16>,
    ) -> Option<(Bitmap, &[u8])> {
        let bitmap = match self.generations.current.index.get(&key) {
            Some(bitmap) => *bitmap,
            None => match self.copied(key) {
                Some(bitmap) => bitmap,
                None => self.rasterize(key, font, coords)?,
            },
        };
        let bytes = bitmap.width as usize * bitmap.height as usize;
        let coverage = &self.generations.current.coverage;
        Some((bitmap, &coverage[bitmap.start..bitmap.start + bytes]))
    }

    /// The glyph of `key` copied from the previous generation into the current one, if it is
    /// there and fits.
    fn copied(&mut self, key: GlyphKey) -> Option<Bitmap> {
        let generations = &mut self.generations;
        let found = *generations.previous.index.get(&key)?;
        let bytes = found.width as usize * found.height as usize;
        if !generations.current.fits(generations.bound, bytes) {
            return None;
        }
        let current = &mut generations.current;
        let start = current.coverage.len();
        let from = &generations.previous.coverage[found.start..found.start + bytes];
        current.coverage.extend_from_slice(from);
        let bitmap = Bitmap { start, ..found };
        current.index.insert(key, bitmap);
        Some(bitmap)
    }

    /// The glyphs rasterized so far.
    #[cfg(test)]
    pub(super) fn rasterized(&self) -> usize {
        self.rasterized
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
        #[cfg(test)]
        {
            self.rasterized += 1;
        }
        self.generations.note_missed(&key);
        let Self {
            generations,
            hinters,
            raster,
            steps,
            ..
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
        let shift = f32::from(key.step) / *steps as f32;
        let mut bounds = Bounds::default();
        outline.draw(settings(), &mut bounds).ok()?;
        if bounds.empty() {
            let bitmap = Bitmap::default();
            generations.make_room(0);
            generations.current.index.insert(key, bitmap);
            return Some(bitmap);
        }
        let left = (bounds.x_min + shift).floor();
        let right = (bounds.x_max + shift).ceil();
        let top = (-bounds.y_max).floor();
        let bottom = (-bounds.y_min).ceil();
        let width = (right - left).max(0.0) as usize;
        let height = (bottom - top).max(0.0) as usize;
        let bytes = width * height;
        if bytes > generations.bound.1 {
            // Larger than a whole generation: never kept, and nothing forgotten for it.
            return None;
        }
        generations.make_room(bytes);
        let current = &mut generations.current;
        let (kept, coverage) = (&mut current.index, &mut current.coverage);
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

    /// The bound of a generation now, and the room of the coverage of each.
    #[cfg(test)]
    pub(super) fn room(&self) -> ((usize, usize), [usize; 2]) {
        let generations = &self.generations;
        (
            generations.bound,
            [
                generations.current.coverage.capacity(),
                generations.previous.coverage.capacity(),
            ],
        )
    }

    /// Where its current storage is and how much it holds: the same as long as nothing is added.
    #[cfg(test)]
    pub(super) fn storage(&self) -> [usize; 4] {
        let current = &self.generations.current;
        [
            current.index.len(),
            current.coverage.as_ptr().addr(),
            current.coverage.len(),
            current.index.capacity(),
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

//! The text of the window: smoothed, in the sizes and weights of the style of the editor
//! (`theme.rs`, and `docs/references/trillion3d-interface.md` §2.6), drawn from the vector fonts
//! of the system: the sans-serif for the text (its path is an argument, `--font`), the monospace
//! for the values. A font that cannot be read leaves the small font of dots (`font.rs`) in its
//! place, said once on the error output.
//!
//! - Every character a font carries is drawn: the letters of every language it covers, signs,
//!   arrows. A character the face of its style lacks is taken from the other face; one neither has
//!   is drawn as the box the font keeps for a missing glyph. A control character draws nothing.
//! - Each weight of a variable font is its own named instance (`Regular`, `Medium`, `Semibold`),
//!   and its optical size follows the size of the text.
//! - Glyphs are rasterized on first use, at a quarter of a pixel, and kept in a cache reserved at
//!   its bounds: past the first image, a text already seen is measured and drawn with no
//!   allocation. The signs of the interface are rasterized when a density is prepared.
//! - A line is placed by its top (`draw`, `centred`); [`Text::ascent`] gives its baseline.
//! - The digits of a readout that changes have one width; the title of a section is drawn in
//!   capitals; a text too wide is cut with an ellipsis, at its end or, for a path, at its start
//!   ([`Cut`]).
//!
//! Kerning and ligatures are not applied: the fonts of the system keep them in a table of shaping
//! this rasterizer does not read.

mod cache;
mod face;

use std::cell::RefCell;
use std::fmt;
use std::path::{Path, PathBuf};

use ab_glyph::{Font, Glyph as Outline, GlyphId, PxScale, point};

use crate::canvas::{Canvas, Pixel};
use crate::font;
use cache::{Bitmap, Entry, GlyphCache, SUBPIXEL_STEPS};
use face::Face;

/// A style of text: its size in points and its weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    /// 10 points: readings over the view, axes; digits at one width.
    Mini,
    /// 11 points: the name of a field, the status bar, a line of help.
    Label,
    /// 11 points, medium, in capitals: the title of a section.
    Section,
    /// 12 points: a row of a list, the value of a field.
    Row,
    /// 12 points, medium: a button.
    Button,
    /// 13 points: the body.
    Body,
    /// 13 points, semibold: the title of a panel.
    Title,
    /// 12 points, monospace, digits at one width: the value of a field.
    Value,
    /// 10 points, monospace, digits at one width: a readout of the view or of a corner, a
    /// hexadecimal color.
    Readout,
    /// 11 points, digits at one width: a count that changes in the status bar or a header (images
    /// a second, memory).
    Figures,
    /// 11 points, in capitals spaced wide: the label of a group of panels.
    Group,
    /// 10 points, semibold, in capitals spaced wider: the title of a block of the welcome.
    Block,
}

/// The weights of the chart; none beyond semibold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Weight {
    /// 400: the default.
    Regular,
    /// 500: titles of section, names of field, buttons.
    Medium,
    /// 600: the title of a panel, the titles of the blocks of the welcome.
    Semibold,
}

impl Weight {
    /// The count of weights.
    const COUNT: usize = 3;

    /// Every weight, in order.
    const ALL: [Self; Self::COUNT] = [Self::Regular, Self::Medium, Self::Semibold];

    /// Fixed (format): the name of its instance in a variable font.
    const fn instance_name(self) -> &'static str {
        match self {
            Self::Regular => "Regular",
            Self::Medium => "Medium",
            Self::Semibold => "Semibold",
        }
    }

    /// Fixed (format): its number on the scale of weights of a font (400, 500, 600).
    const fn css_number(self) -> f32 {
        match self {
            Self::Regular => 400.0,
            Self::Medium => 500.0,
            Self::Semibold => 600.0,
        }
    }
}

/// The face of a style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// The sans-serif of the system.
    Sans,
    /// The monospace of the system.
    Mono,
}

/// How a text is cased.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    /// As written.
    AsWritten,
    /// In capitals.
    Capitals,
}

/// Fixed (style): the space between two letters in capitals spaced wide, in ems.
const TRACKING_WIDE: f32 = 0.025;

/// Fixed (style): the space between two letters in capitals spaced wider, in ems.
const TRACKING_WIDER: f32 = 0.05;

/// How a style is drawn.
#[derive(Clone, Copy, Debug)]
struct Look {
    /// The style.
    style: Style,
    /// Its size, in points of the layout.
    points: f32,
    /// Its weight.
    weight: Weight,
    /// Its face.
    family: Family,
    /// Whether its digits have one width.
    tabular: bool,
    /// Its case.
    case: Case,
    /// The space between two of its letters, in ems.
    tracking: f32,
}

/// A look of `points` and `weight` in the sans-serif, digits proportional, as written.
const fn look(style: Style, points: f32, weight: Weight) -> Look {
    Look {
        style,
        points,
        weight,
        family: Family::Sans,
        tabular: false,
        case: Case::AsWritten,
        tracking: 0.0,
    }
}

/// The looks of the styles, in the order of their places.
const STYLES: [Look; 12] = [
    Look {
        tabular: true,
        ..look(Style::Mini, 10.0, Weight::Regular)
    },
    look(Style::Label, 11.0, Weight::Regular),
    Look {
        case: Case::Capitals,
        tracking: TRACKING_WIDE,
        ..look(Style::Section, 11.0, Weight::Medium)
    },
    look(Style::Row, 12.0, Weight::Regular),
    look(Style::Button, 12.0, Weight::Medium),
    look(Style::Body, 13.0, Weight::Regular),
    look(Style::Title, 13.0, Weight::Semibold),
    Look {
        family: Family::Mono,
        tabular: true,
        ..look(Style::Value, 12.0, Weight::Regular)
    },
    Look {
        family: Family::Mono,
        tabular: true,
        ..look(Style::Readout, 10.0, Weight::Regular)
    },
    Look {
        tabular: true,
        ..look(Style::Figures, 11.0, Weight::Regular)
    },
    Look {
        case: Case::Capitals,
        tracking: TRACKING_WIDE,
        ..look(Style::Group, 11.0, Weight::Regular)
    },
    Look {
        case: Case::Capitals,
        tracking: TRACKING_WIDER,
        ..look(Style::Block, 10.0, Weight::Semibold)
    },
];

/// Default (setting): the monospace fonts tried in order: the monospace of the system, then the
/// older one every macOS carries.
pub(crate) const DEFAULT_MONO_FONTS: [&str; 2] = [
    "/System/Library/Fonts/SFNSMono.ttf",
    "/System/Library/Fonts/Menlo.ttc",
];

/// Default (setting): the scale of the text, from [`TEXT_SCALE_MIN`] to [`TEXT_SCALE_MAX`] by
/// [`TEXT_SCALE_STEP`]; the sizes of controls do not follow it.
pub(crate) const DEFAULT_TEXT_SCALE: f32 = 1.0;
/// Bound (setting): the smallest scale of the text.
pub(crate) const TEXT_SCALE_MIN: f32 = 0.85;
/// Bound (setting): the largest scale of the text.
pub(crate) const TEXT_SCALE_MAX: f32 = 1.4;
/// Step (setting): the scale of the text moves by this step.
pub(crate) const TEXT_SCALE_STEP: f32 = 0.05;

/// Default (setting): the characters the cache holds, every style counted apart.
pub(crate) const CACHE_GLYPHS: usize = 4096;

/// Default (setting): the bytes of coverage the cache holds (4 MiB).
pub(crate) const CACHE_COVERAGE_BYTES: usize = 4 << 20;

/// Default (setting): the gamma that thickens a text lighter than what is under it. Mixed by its
/// coverage alone, a light text on a dark ground reads thinner than the same text dark on light;
/// the coverage of its edges is raised by this power (1 leaves it as it is).
pub(crate) const LIGHT_TEXT_GAMMA: f32 = 1.4;

/// The signs rasterized for every style when a density is prepared, so that the first images do
/// not: the printable ASCII and the signs and letters of the interface in French.
const WARM_SIGNS: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`\
    abcdefghijklmnopqrstuvwxyz{|}~×…·°–—‹›«»’éèêëàâçôîïùûüÿæÉÈÊËÀÂÇÔÎÏÙÛŒœÆ";

/// Fixed (Unicode): the ellipsis.
const ELLIPSIS: &str = "\u{2026}";

/// Fixed (format): the ellipsis of the font of dots, which has no sign for it.
const DOTS_ELLIPSIS: &str = "...";

/// The dots of the font of dots, in pixels, per point of a size: at 11 points and two pixels to
/// the point, a dot of two pixels.
const DOT_PER_POINT: f64 = 1.0 / 9.0;

/// Fixed (format): the levels of a coverage of 8 bits.
const COVERAGE_LEVELS: usize = 256;

/// A font that could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TextError {
    /// The file.
    pub(crate) path: PathBuf,
    /// Why it was not read.
    pub(crate) reason: String,
}

impl fmt::Display for TextError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "the font {}: {}",
            self.path.display(),
            self.reason
        )
    }
}

impl std::error::Error for TextError {}

/// Where a text too wide is cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cut {
    /// At its end: the default.
    End,
    /// At its start: for a path, so that the name of the file stays.
    Start,
}

/// A text cut to fit a width (see [`Text::fit_cut`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fitted<'t> {
    /// The pieces drawn one after the other: the text kept and the ellipsis, the ellipsis and the
    /// text kept, or the whole text and nothing.
    pieces: [&'t str; 2],
    /// The piece that is the text kept.
    kept: usize,
    /// Whether the text was cut.
    cut: bool,
    /// Its width, in pixels.
    width: f32,
}

impl<'t> Fitted<'t> {
    /// The part of the text kept.
    pub(crate) fn kept(&self) -> &'t str {
        self.pieces[self.kept]
    }

    /// Whether the text was cut.
    pub(crate) fn is_cut(&self) -> bool {
        self.cut
    }

    /// Its width, in whole pixels.
    pub(crate) fn width(&self) -> i64 {
        self.width.ceil() as i64
    }
}

/// The fonts and the glyphs drawn.
struct Smooth {
    /// The sans-serif.
    sans: Face,
    /// The monospace, if read; the sans-serif stands in for it otherwise.
    mono: Option<Face>,
    /// The glyphs drawn.
    cache: GlyphCache,
    /// The width of a digit at one width, by style, once known.
    cells: [Option<f32>; STYLES.len()],
    /// The coverage of a text lighter than what is under it, by its coverage as rasterized.
    light: [u8; COVERAGE_LEVELS],
}

/// The text: its fonts, the density and the scale it draws at, and its glyphs.
pub(crate) struct Text {
    /// The fonts and the cache of the glyphs, if the sans-serif was read; else the font of dots
    /// draws. In a cell: measuring and drawing take the text shared and fill the cache.
    smooth: Option<RefCell<Smooth>>,
    /// The pixels to the point the glyphs are made for.
    scale: f64,
    /// The scale of the text.
    text_scale: f32,
    /// Per style: the height of the line and the distance from its top to the line of base.
    lines: [(i64, i64); STYLES.len()],
}

impl Text {
    /// The text of the sans-serif at `path` and of the monospace of the system, read now (at the
    /// opening, off the images); the font of dots if the sans-serif cannot be read, the
    /// sans-serif for the values if the monospace cannot.
    pub(crate) fn load(path: &Path) -> Self {
        let mono = DEFAULT_MONO_FONTS.map(Path::new);
        match Self::try_load(path, &mono) {
            Ok(text) => {
                if !text.has_mono() {
                    eprintln!("p2-apercu: no monospace font read; the sans-serif instead");
                }
                text
            }
            Err(error) => {
                eprintln!("p2-apercu: {error}; the font of dots instead");
                Self::dots()
            }
        }
    }

    /// The text of the sans-serif at `sans` and of the first monospace of `mono` that reads, or
    /// the error of the sans-serif. Off the images.
    pub(crate) fn try_load(sans: &Path, mono: &[&Path]) -> Result<Self, TextError> {
        let sans = Face::load(sans, 0)?;
        let mono = mono.iter().find_map(|path| Face::load(path, 0).ok());
        Ok(Self {
            smooth: Some(RefCell::new(Smooth {
                sans,
                mono,
                cache: GlyphCache::new(CACHE_GLYPHS, CACHE_COVERAGE_BYTES),
                cells: [None; STYLES.len()],
                light: coverage_curve(LIGHT_TEXT_GAMMA),
            })),
            ..Self::dots()
        })
    }

    /// The text of the font of dots alone.
    fn dots() -> Self {
        Self {
            smooth: None,
            scale: 0.0,
            text_scale: DEFAULT_TEXT_SCALE,
            lines: [(0, 0); STYLES.len()],
        }
    }

    /// Whether the font was read (else the font of dots draws).
    #[cfg(test)]
    pub(crate) fn smooth(&self) -> bool {
        self.smooth.is_some()
    }

    /// Whether a monospace font was read (else the sans-serif draws the values, digits at one
    /// width).
    pub(crate) fn has_mono(&self) -> bool {
        self.smooth
            .as_ref()
            .is_some_and(|smooth| smooth.borrow().mono.is_some())
    }

    /// Whether each weight of the sans-serif is drawn in its own design (false for a static font,
    /// which draws them all in its one weight).
    pub(crate) fn exact_weights(&self) -> bool {
        self.smooth
            .as_ref()
            .is_some_and(|smooth| smooth.borrow().sans.exact_weights())
    }

    /// Makes the text ready for `scale` pixels to the point, unless ready for it already: once
    /// per density, never at every image. The signs of the interface are rasterized now.
    pub(crate) fn prepare(&mut self, scale: f64) {
        if self.scale == scale {
            return;
        }
        self.scale = scale;
        self.reset();
    }

    /// The scale of the text.
    pub(crate) fn text_scale(&self) -> f32 {
        self.text_scale
    }

    /// Sets the scale of the text, brought within its bounds and to its step; the glyphs are made
    /// again when it changes. Off the images.
    pub(crate) fn set_text_scale(&mut self, text_scale: f32) {
        let text_scale = if text_scale.is_finite() {
            ((text_scale.clamp(TEXT_SCALE_MIN, TEXT_SCALE_MAX) / TEXT_SCALE_STEP).round()
                * TEXT_SCALE_STEP)
                .clamp(TEXT_SCALE_MIN, TEXT_SCALE_MAX)
        } else {
            DEFAULT_TEXT_SCALE
        };
        if text_scale != self.text_scale {
            self.text_scale = text_scale;
            self.reset();
        }
    }

    /// Empties the cache, measures the lines and rasterizes the signs of the interface again.
    fn reset(&mut self) {
        for (index, look) in STYLES.iter().enumerate() {
            self.lines[index] = match &self.smooth {
                Some(smooth) => {
                    let smooth = smooth.borrow();
                    let face = smooth.face(look.family);
                    let font = face.font();
                    let per_unit = self.pixels(look) / face.units_per_em();
                    let ascent = (font.ascent_unscaled() * per_unit).ceil() as i64;
                    let height = ((font.ascent_unscaled() - font.descent_unscaled()) * per_unit)
                        .ceil() as i64;
                    (height, ascent)
                }
                None => {
                    let dot = self.dot(look.style);
                    (font::GLYPH_HEIGHT * dot + 2 * dot, dot)
                }
            };
        }
        if let Some(smooth) = &self.smooth {
            {
                let mut smooth = smooth.borrow_mut();
                smooth.cache.clear();
                smooth.cells = [None; STYLES.len()];
            }
            // The signs of the interface, at the position of a line that starts on a pixel, drawn
            // on an empty canvas: rasterized, and nothing painted.
            let mut warm = Canvas::default();
            for look in STYLES {
                self.lay(
                    look.style,
                    [WARM_SIGNS, ""],
                    0.0,
                    Some((&mut warm, 0, [0; 4])),
                );
            }
        }
    }

    /// The height of a line of `style`, in pixels.
    pub(crate) fn line_height(&self, style: Style) -> i64 {
        self.lines[place(style)].0
    }

    /// The distance from the top of a line of `style` to its baseline, in pixels.
    pub(crate) fn ascent(&self, style: Style) -> i64 {
        self.lines[place(style)].1
    }

    /// The width of `text` in `style`, in pixels.
    pub(crate) fn width(&self, style: Style, text: &str) -> i64 {
        self.lay(style, [text, ""], 0.0, None).ceil() as i64
    }

    /// The longest start of `text` whose width in `style` is within `room` pixels (no ellipsis:
    /// see [`Self::fit_cut`]).
    pub(crate) fn fit<'a>(&self, style: Style, text: &'a str, room: i64) -> &'a str {
        if self.width(style, text) <= room {
            return text;
        }
        let (kept, _) = self.keep(style, text, room as f32, Cut::End);
        &text[..kept]
    }

    /// `text` in `style`, cut at `cut` with an ellipsis if it is wider than `room` pixels. When
    /// even the ellipsis is wider, nothing stays.
    pub(crate) fn fit_cut<'t>(
        &self,
        style: Style,
        text: &'t str,
        room: i64,
        cut: Cut,
    ) -> Fitted<'t> {
        let room = room as f32;
        let whole = self.lay(style, [text, ""], 0.0, None);
        if whole <= room {
            return Fitted {
                pieces: [text, ""],
                kept: 0,
                cut: false,
                width: whole,
            };
        }
        let ellipsis = self.ellipsis();
        let ellipsis_width = self.lay(style, [ellipsis, ""], 0.0, None);
        if ellipsis_width > room {
            return Fitted {
                pieces: ["", ""],
                kept: 0,
                cut: true,
                width: 0.0,
            };
        }
        let (kept, used) = self.keep(style, text, room - ellipsis_width, cut);
        let (pieces, kept) = match cut {
            Cut::End => ([&text[..kept], ellipsis], 0),
            Cut::Start => ([ellipsis, &text[kept..]], 1),
        };
        Fitted {
            pieces,
            kept,
            cut: true,
            width: used + ellipsis_width,
        }
    }

    /// Draws `fitted` (see [`Self::fit_cut`]) in `style` and `color` from `x`, its line's top at
    /// `y`; where it ends.
    pub(crate) fn draw_fitted(
        &self,
        canvas: &mut Canvas,
        (x, y): (i64, i64),
        style: Style,
        color: Pixel,
        fitted: Fitted<'_>,
    ) -> i64 {
        let baseline = y + self.ascent(style);
        x + self
            .lay(
                style,
                fitted.pieces,
                x as f32,
                Some((canvas, baseline, color)),
            )
            .ceil() as i64
    }

    /// Draws `text` in `style` and `color` from `x`, its line's top at `y`, cut at `cut` with an
    /// ellipsis to fit `room` pixels; where it ends.
    #[expect(
        clippy::too_many_arguments,
        reason = "the arguments of a draw and of a cut, each one value of its own"
    )]
    pub(crate) fn draw_within(
        &self,
        canvas: &mut Canvas,
        at: (i64, i64),
        style: Style,
        color: Pixel,
        text: &str,
        room: i64,
        cut: Cut,
    ) -> i64 {
        let fitted = self.fit_cut(style, text, room, cut);
        self.draw_fitted(canvas, at, style, color, fitted)
    }

    /// Draws `text` in `style` and `color` from `x`, its line's top at `y`, in pixels; where it
    /// ends. No allocation past the first time it is drawn.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        (x, y): (i64, i64),
        style: Style,
        color: Pixel,
        text: &str,
    ) -> i64 {
        let baseline = y + self.ascent(style);
        x + self
            .lay(style, [text, ""], x as f32, Some((canvas, baseline, color)))
            .ceil() as i64
    }

    /// Draws `text` in `style` and `color`, ending at `right`, its line's top at `y`.
    pub(crate) fn draw_right(
        &self,
        canvas: &mut Canvas,
        (right, y): (i64, i64),
        style: Style,
        color: Pixel,
        text: &str,
    ) {
        let x = right - self.width(style, text);
        self.draw(canvas, (x, y), style, color, text);
    }

    /// The top of a line of `style` set in the middle of a box from `top`, `height` pixels high.
    pub(crate) fn centred(&self, style: Style, top: i64, height: i64) -> i64 {
        top + (height - self.line_height(style)) / 2
    }

    /// The ellipsis drawn.
    fn ellipsis(&self) -> &'static str {
        if self.smooth.is_some() {
            ELLIPSIS
        } else {
            DOTS_ELLIPSIS
        }
    }

    /// The pixels of a size of `look`.
    fn pixels(&self, look: &Look) -> f32 {
        (f64::from(look.points * self.text_scale) * self.scale) as f32
    }

    /// The dot of the font of dots for `style`.
    fn dot(&self, style: Style) -> i64 {
        let points = f64::from(STYLES[place(style)].points * self.text_scale);
        (points * self.scale * DOT_PER_POINT).round().max(1.0) as i64
    }

    /// How much of `text`, from the side `cut` keeps, fits `room` pixels in `style`: where the
    /// part kept ends (or starts, cut at its start) in bytes, and its width with the space after
    /// each character.
    fn keep(&self, style: Style, text: &str, room: f32, cut: Cut) -> (usize, f32) {
        let tracking = self.tracking(style);
        let mut used = 0.0;
        let mut fits = |character: char| {
            let mut one = [0; 4];
            let cost = self.lay(style, [character.encode_utf8(&mut one), ""], 0.0, None) + tracking;
            let fit = used + cost <= room;
            if fit {
                used += cost;
            }
            fit
        };
        match cut {
            Cut::End => {
                let mut kept = 0;
                for (index, character) in text.char_indices() {
                    if !fits(character) {
                        break;
                    }
                    kept = index + character.len_utf8();
                }
                (kept, used)
            }
            Cut::Start => {
                let mut kept = text.len();
                for (index, character) in text.char_indices().rev() {
                    if !fits(character) {
                        break;
                    }
                    kept = index;
                }
                (kept, used)
            }
        }
    }

    /// The space between two letters of `style`, in pixels.
    fn tracking(&self, style: Style) -> f32 {
        match &self.smooth {
            Some(_) => {
                let look = &STYLES[place(style)];
                look.tracking * self.pixels(look)
            }
            None => 0.0,
        }
    }

    /// Lays out the `pieces` one after the other in `style` from `x`, drawing them on the canvas
    /// with their baseline at the line and in the color given with it, and gives their width in
    /// pixels.
    fn lay(
        &self,
        style: Style,
        pieces: [&str; 2],
        x: f32,
        target: Option<(&mut Canvas, i64, Pixel)>,
    ) -> f32 {
        let Some(smooth) = &self.smooth else {
            let dot = self.dot(style);
            let start = x as i64;
            let mut left = start;
            let mut target = target;
            for piece in pieces {
                if let Some((canvas, baseline, color)) = target.as_mut() {
                    font::draw(canvas, left, *baseline, dot, *color, piece);
                }
                left += font::width_in_dots(piece) * dot;
            }
            return (left - start) as f32;
        };
        let look = STYLES[place(style)];
        let pixels = self.pixels(&look);
        let points = look.points * self.text_scale;
        smooth
            .borrow_mut()
            .lay(&look, (pixels, points), pieces, x, target)
    }
}

impl Smooth {
    /// The face of `family`: the sans-serif stands in for the monospace when that was not read.
    fn face(&self, family: Family) -> &Face {
        match (family, &self.mono) {
            (Family::Mono, Some(mono)) => mono,
            _ => &self.sans,
        }
    }

    /// The face at `index`: 0 the sans-serif, 1 the monospace (or the sans-serif in its place).
    fn face_mut(&mut self, index: usize) -> &mut Face {
        match (index, &mut self.mono) {
            (1, Some(mono)) => mono,
            _ => &mut self.sans,
        }
    }

    /// See [`Text::lay`]; `size` is the size in pixels and in points of the layout.
    fn lay(
        &mut self,
        look: &Look,
        size: (f32, f32),
        pieces: [&str; 2],
        x: f32,
        mut target: Option<(&mut Canvas, i64, Pixel)>,
    ) -> f32 {
        let tracking = look.tracking * size.0;
        let mut pen = x;
        let mut first = true;
        for piece in pieces {
            for character in piece.chars() {
                for_each_cased(look.case, character, |shown| {
                    if !first {
                        pen += tracking;
                    }
                    first = false;
                    let (place, advance, inset) = self.place(look, size, shown);
                    if let Some((canvas, baseline, color)) = target.as_mut() {
                        let origin = (pen + inset, *baseline);
                        self.paint(look, size, place, origin, *color, canvas);
                    }
                    pen += advance;
                });
            }
        }
        pen - x
    }

    /// The entry of `character` in `look`, its advance (a digit at one width takes the width of
    /// the widest digit) and the inset of its glyph within that advance.
    fn place(&mut self, look: &Look, size: (f32, f32), character: char) -> (u32, f32, f32) {
        let place = self.entry(look, size, character);
        let advance = self.cache.entry(place).advance;
        if look.tabular && character.is_ascii_digit() {
            let cell = self.digit_cell(look, size);
            // The cache may have emptied while the widest digit was looked for: the place of the
            // digit is found again.
            let place = self.entry(look, size, character);
            (place, cell, (cell - advance) / 2.0)
        } else {
            (place, advance, 0.0)
        }
    }

    /// The width of the widest digit of `look`.
    fn digit_cell(&mut self, look: &Look, size: (f32, f32)) -> f32 {
        let slot = place(look.style);
        if let Some(cell) = self.cells[slot] {
            return cell;
        }
        let cell = ('0'..='9')
            .map(|digit| {
                let place = self.entry(look, size, digit);
                self.cache.entry(place).advance
            })
            .fold(0.0, f32::max);
        self.cells[slot] = Some(cell);
        cell
    }

    /// The place in the cache of `character` in `look`, cached on first use: from the face of the
    /// look, else from the other face, else the box of a missing glyph of the face of the look.
    fn entry(&mut self, look: &Look, (pixels, points): (f32, f32), character: char) -> u32 {
        let key = cache::key(place(look.style), character);
        if let Some(place) = self.cache.find(key) {
            return place;
        }
        let own = usize::from(look.family == Family::Mono && self.mono.is_some());
        let (face, glyph) = if character.is_control() {
            (own, None)
        } else {
            let found = [own, 1 - own].into_iter().find_map(|index| {
                let glyph = self.face_mut(index).font().glyph_id(character);
                (glyph.0 != 0).then_some((index, glyph))
            });
            let (face, glyph) = found.unwrap_or((own, GlyphId(0)));
            (face, Some(glyph))
        };
        let advance = glyph.map_or(0.0, |glyph| {
            let face = self.face_mut(face);
            let per_unit = pixels / face.units_per_em();
            face.font_at(look.weight, points).h_advance_unscaled(glyph) * per_unit
        });
        self.cache.insert(Entry {
            key,
            face,
            glyph: glyph.map_or(0, |glyph| glyph.0),
            advance,
            // A control character has nothing to draw: its bitmaps are empty from the start.
            bitmaps: [glyph.map_or(Some(Bitmap::default()), |_| None); SUBPIXEL_STEPS],
        })
    }

    /// Draws the glyph of the entry at `place` with its origin at `origin` (its left, its
    /// baseline).
    fn paint(
        &mut self,
        look: &Look,
        size: (f32, f32),
        place: u32,
        (origin, baseline): (f32, i64),
        color: Pixel,
        canvas: &mut Canvas,
    ) {
        let left = origin.floor();
        // The quarter of a pixel the glyph starts at.
        let step = (((origin - left) * SUBPIXEL_STEPS as f32) as usize).min(SUBPIXEL_STEPS - 1);
        let bitmap = match self.cache.entry(place).bitmaps[step] {
            Some(bitmap) => bitmap,
            None => match self.rasterize(look, size, place, step) {
                Some(bitmap) => bitmap,
                None => return,
            },
        };
        if bitmap.width == 0 {
            return;
        }
        blend(
            canvas,
            (
                left as i64 + i64::from(bitmap.left),
                baseline + i64::from(bitmap.top),
            ),
            bitmap.width as usize,
            self.cache.coverage(&bitmap),
            color,
            &self.light,
        );
    }

    /// Rasterizes the glyph of the entry at `place` at the position `step` within a pixel, keeps
    /// it in the cache and gives it; an empty bitmap for a glyph with nothing to draw (a space),
    /// `None` for one larger than the whole cache. Off the images: once per glyph and position.
    fn rasterize(
        &mut self,
        look: &Look,
        (pixels, points): (f32, f32),
        place: u32,
        step: usize,
    ) -> Option<Bitmap> {
        let entry = *self.cache.entry(place);
        let face = self.face_mut(entry.face);
        let units_per_em = face.units_per_em();
        let font = face.font_at(look.weight, points);
        // The scale of the rasterizer counts the height from the ascent to the descent of the
        // font; the chart counts the em.
        let scale = PxScale::from(pixels * font.height_unscaled() / units_per_em);
        let Some(outlined) = font.outline_glyph(Outline {
            id: GlyphId(entry.glyph),
            scale,
            position: point(step as f32 / SUBPIXEL_STEPS as f32, 0.0),
        }) else {
            self.cache.set_bitmap(place, step, Bitmap::default());
            return Some(Bitmap::default());
        };
        let bounds = outlined.px_bounds();
        let width = bounds.width() as u32;
        let height = bounds.height() as u32;
        let bytes = width as usize * height as usize;
        let mut place = place;
        if !self.cache.has_room(bytes) {
            // Full: the cache empties whole and the entry comes back at a new place.
            self.cache.clear();
            if !self.cache.has_room(bytes) {
                return None;
            }
            place = self.cache.insert(Entry {
                bitmaps: [None; SUBPIXEL_STEPS],
                ..entry
            });
        }
        let (start, coverage) = self.cache.reserve_coverage(bytes);
        outlined.draw(|column, row, value| {
            let at = row as usize * width as usize + column as usize;
            if let Some(byte) = coverage.get_mut(at) {
                *byte = (value.clamp(0.0, 1.0) * f32::from(u8::MAX)).round() as u8;
            }
        });
        let bitmap = Bitmap {
            left: bounds.min.x as i32,
            top: bounds.min.y as i32,
            width,
            height,
            start,
        };
        self.cache.set_bitmap(place, step, bitmap);
        Some(bitmap)
    }
}

/// The place of `style` in [`STYLES`].
fn place(style: Style) -> usize {
    STYLES
        .iter()
        .position(|look| look.style == style)
        .unwrap_or_default()
}

/// Calls `shown` with each character `character` is drawn as in the case `case`: itself, or its
/// capitals (one or more). No allocation.
#[inline]
fn for_each_cased(case: Case, character: char, mut shown: impl FnMut(char)) {
    match case {
        Case::AsWritten => shown(character),
        Case::Capitals => character.to_uppercase().for_each(shown),
    }
}

/// The coverage raised by `gamma` (below 1 or not a number: left as it is), by coverage.
fn coverage_curve(gamma: f32) -> [u8; COVERAGE_LEVELS] {
    let gamma = if gamma.is_finite() {
        gamma.max(1.0)
    } else {
        1.0
    };
    let full = f32::from(u8::MAX);
    std::array::from_fn(|level| {
        let coverage = level as f32 / full;
        (coverage.powf(1.0 / gamma) * full).round() as u8
    })
}

/// The lightness of `pixel`, 0 to 255, by the weights of the channels to the eye.
#[inline]
fn lightness(pixel: Pixel) -> u32 {
    // Blue, green and red in 256ths: 19, 183 and 54.
    (u32::from(pixel[0]) * 19 + u32::from(pixel[1]) * 183 + u32::from(pixel[2]) * 54) >> 8
}

/// Mixes `color` into `canvas` by the `coverage` of a glyph `width` pixels wide whose top left is
/// at `x`, `y`; `light` replaces the coverage where the pixel under is darker than `color`. What
/// falls outside is not drawn.
fn blend(
    canvas: &mut Canvas,
    (x, y): (i64, i64),
    width: usize,
    coverage: &[u8],
    color: Pixel,
    light: &[u8; COVERAGE_LEVELS],
) {
    let wide = width as i64;
    let canvas_width = i64::from(canvas.width());
    // The columns of the glyph inside the canvas.
    let first = (-x).clamp(0, wide);
    let last = (canvas_width - x).clamp(0, wide);
    if first >= last {
        return;
    }
    let (first_pixel, last_pixel) = ((x + first) as usize, (x + last) as usize);
    let (first, last) = (first as usize, last as usize);
    let color_lightness = lightness(color);
    for (row, line) in (0..).zip(coverage.chunks_exact(width)) {
        let Some(pixels) = canvas.row_mut(y + row) else {
            continue;
        };
        for (pixel, cover) in pixels[first_pixel..last_pixel]
            .iter_mut()
            .zip(&line[first..last])
        {
            if *cover == 0 {
                continue;
            }
            let cover = if lightness(*pixel) < color_lightness {
                light[usize::from(*cover)]
            } else {
                *cover
            };
            *pixel = crate::canvas::mix(*pixel, color, cover);
        }
    }
}

#[cfg(test)]
mod tests;

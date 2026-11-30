//! The text of the window: smoothed, in the sizes and weights of the style of the editor
//! (`theme.rs`), drawn from a TrueType font of the system read once at the opening (its path is
//! an argument, `--font`). Each glyph of each style is rasterized once per density of the screen,
//! into a store reserved then; drawing a text lays the coverage of its glyphs over the image, with
//! no allocation. A font that cannot be read leaves the small font of dots (`font.rs`) in its
//! place, said once on the error output.

use std::path::Path;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, VariableFont};

use crate::canvas::{Canvas, Pixel};
use crate::font;

/// A style of text: its size in points and its weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    /// 10 points: readings over the view, axes.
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
}

/// The styles, in the order of their stores: size in points, and weight.
const STYLES: [(Style, f32, f32); 7] = [
    (Style::Mini, 10.0, REGULAR),
    (Style::Label, 11.0, REGULAR),
    (Style::Section, 11.0, MEDIUM),
    (Style::Row, 12.0, REGULAR),
    (Style::Button, 12.0, MEDIUM),
    (Style::Body, 13.0, REGULAR),
    (Style::Title, 13.0, SEMIBOLD),
];

/// Fixed (type): the weights of a variable font, regular, medium and semibold.
const REGULAR: f32 = 400.0;
const MEDIUM: f32 = 500.0;
const SEMIBOLD: f32 = 600.0;

/// Fixed (type): the tag of the axis of weight of a variable font.
const WEIGHT_AXIS: &[u8; 4] = b"wght";

/// The signs drawn: the printable ASCII, then a few more; any other is drawn as `?`.
const FIRST_SIGN: char = ' ';
const LAST_SIGN: char = '~';
const MORE_SIGNS: [char; 3] = ['×', '…', '·'];
const SIGNS: usize = (LAST_SIGN as usize - FIRST_SIGN as usize + 1) + MORE_SIGNS.len();
const UNKNOWN: char = '?';

/// The dots of the font of dots, in pixels, per point of a size: at 11 points and two pixels to
/// the point, a dot of two pixels.
const DOT_PER_POINT: f64 = 1.0 / 9.0;

/// A glyph rasterized: its advance, where its box lies from the pen on the line of base, its size,
/// and where its coverage starts in the store.
#[derive(Debug, Clone, Copy, Default)]
struct Glyph {
    advance: f32,
    left: i64,
    top: i64,
    width: i64,
    height: i64,
    start: usize,
}

/// The font, by weight, and the glyphs of every style at the density they were made for.
pub(crate) struct Text {
    /// The font at each weight of [`STYLES`], if read.
    faces: Option<Vec<FontVec>>,
    /// The pixels to the point the glyphs were made for.
    scale: f64,
    /// The glyphs, [`SIGNS`] per style, and their coverage.
    glyphs: Vec<Glyph>,
    coverage: Vec<u8>,
    /// Per style: the height of the line and the distance from its top to the line of base.
    lines: [(i64, i64); STYLES.len()],
}

impl Text {
    /// The text of the font at `path`, read now (at the opening, off the images), at its three
    /// weights; the font of dots if it cannot be read.
    pub(crate) fn load(path: &Path) -> Self {
        let faces = std::fs::read(path)
            .map_err(|error| error.to_string())
            .and_then(|bytes| {
                STYLES
                    .iter()
                    .map(|(_, _, weight)| {
                        let mut face = FontVec::try_from_vec(bytes.clone())
                            .map_err(|error| error.to_string())?;
                        face.set_variation(WEIGHT_AXIS, *weight);
                        Ok(face)
                    })
                    .collect::<Result<Vec<_>, String>>()
            });
        let faces = match faces {
            Ok(faces) => Some(faces),
            Err(error) => {
                eprintln!(
                    "p2-apercu: the font {}: {error}; the font of dots instead",
                    path.display()
                );
                None
            }
        };
        Self {
            faces,
            scale: 0.0,
            glyphs: Vec::new(),
            coverage: Vec::new(),
            lines: [(0, 0); STYLES.len()],
        }
    }

    /// Whether the font was read (else the font of dots draws).
    #[cfg(test)]
    pub(crate) fn smooth(&self) -> bool {
        self.faces.is_some()
    }

    /// Makes the glyphs of every style for `scale` pixels to the point, unless made for it
    /// already: once per density, never at every image.
    pub(crate) fn prepare(&mut self, scale: f64) {
        if self.scale == scale {
            return;
        }
        self.scale = scale;
        self.glyphs.clear();
        self.coverage.clear();
        for (index, (_, points, _)) in STYLES.iter().enumerate() {
            let size = (f64::from(*points) * scale) as f32;
            let Some(faces) = &self.faces else {
                let dot = dot_of(f64::from(*points), scale);
                self.lines[index] = (font::GLYPH_HEIGHT * dot + 2 * dot, dot);
                continue;
            };
            let face = faces[index].as_scaled(PxScale::from(size));
            let ascent = face.ascent().ceil() as i64;
            let height = (face.ascent() - face.descent()).ceil() as i64;
            self.lines[index] = (height, ascent);
            for sign in signs() {
                let id = face.glyph_id(sign);
                let mut glyph = Glyph {
                    advance: face.h_advance(id),
                    start: self.coverage.len(),
                    ..Glyph::default()
                };
                if let Some(outline) = face.outline_glyph(id.with_scale(size)) {
                    let bounds = outline.px_bounds();
                    glyph.left = bounds.min.x as i64;
                    glyph.top = bounds.min.y as i64;
                    glyph.width = bounds.width() as i64;
                    glyph.height = bounds.height() as i64;
                    let area = usize::try_from(glyph.width * glyph.height).unwrap_or(0);
                    self.coverage.resize(glyph.start + area, 0);
                    let row = usize::try_from(glyph.width).unwrap_or(0);
                    let store = &mut self.coverage[glyph.start..];
                    outline.draw(|x, y, amount| {
                        if let Some(cell) = store.get_mut(y as usize * row + x as usize) {
                            *cell = (amount.clamp(0.0, 1.0) * f32::from(u8::MAX)).round() as u8;
                        }
                    });
                }
                self.glyphs.push(glyph);
            }
        }
    }

    /// The height of a line of `style`, in pixels.
    pub(crate) fn line_height(&self, style: Style) -> i64 {
        self.lines[place(style)].0
    }

    /// The width of `text` in `style`, in pixels.
    pub(crate) fn width(&self, style: Style, text: &str) -> i64 {
        if self.faces.is_none() {
            return font::width_in_dots(text) * self.dot(style);
        }
        let base = place(style) * SIGNS;
        let advance: f32 = text
            .chars()
            .map(|sign| {
                self.glyphs
                    .get(base + sign_place(sign))
                    .map_or(0.0, |glyph| glyph.advance)
            })
            .sum();
        advance.ceil() as i64
    }

    /// The longest start of `text` whose width in `style` is within `room` pixels.
    pub(crate) fn fit<'a>(&self, style: Style, text: &'a str, room: i64) -> &'a str {
        if self.width(style, text) <= room {
            return text;
        }
        let mut end = 0;
        for (index, sign) in text.char_indices() {
            let next = index + sign.len_utf8();
            if self.width(style, &text[..next]) > room {
                break;
            }
            end = next;
        }
        &text[..end]
    }

    /// Draws `text` in `style` and `color` from `x`, its line's top at `y`, in pixels; where it
    /// ends. No allocation.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        (x, y): (i64, i64),
        style: Style,
        color: Pixel,
        text: &str,
    ) -> i64 {
        let Some(_) = &self.faces else {
            let dot = self.dot(style);
            font::draw(canvas, x, y + dot, dot, color, text);
            return x + self.width(style, text);
        };
        let index = place(style);
        let base_line = y + self.lines[index].1;
        let mut pen = x as f32;
        for sign in text.chars() {
            let Some(glyph) = self.glyphs.get(index * SIGNS + sign_place(sign)) else {
                continue;
            };
            let left = pen.round() as i64 + glyph.left;
            let top = base_line + glyph.top;
            let row = usize::try_from(glyph.width).unwrap_or(0);
            for line in 0..glyph.height {
                let start = glyph.start + line as usize * row;
                for (column, amount) in (0..).zip(&self.coverage[start..start + row]) {
                    if *amount > 0 {
                        canvas.blend(left + column, top + line, color, *amount);
                    }
                }
            }
            pen += glyph.advance;
        }
        pen.ceil() as i64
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

    /// The dot of the font of dots for `style`.
    fn dot(&self, style: Style) -> i64 {
        dot_of(f64::from(STYLES[place(style)].1), self.scale)
    }
}

/// The dot of the font of dots for a size of `points` at `scale`.
fn dot_of(points: f64, scale: f64) -> i64 {
    (points * scale * DOT_PER_POINT).round().max(1.0) as i64
}

/// The place of `style` in [`STYLES`].
fn place(style: Style) -> usize {
    STYLES
        .iter()
        .position(|(entry, _, _)| *entry == style)
        .unwrap_or_default()
}

/// The signs drawn, in the order of their stores.
fn signs() -> impl Iterator<Item = char> {
    (FIRST_SIGN..=LAST_SIGN).chain(MORE_SIGNS)
}

/// The place of `sign` among the signs drawn; that of `?` for any other.
fn sign_place(sign: char) -> usize {
    if (FIRST_SIGN..=LAST_SIGN).contains(&sign) {
        return sign as usize - FIRST_SIGN as usize;
    }
    MORE_SIGNS
        .iter()
        .position(|more| *more == sign)
        .map_or(UNKNOWN as usize - FIRST_SIGN as usize, |more| {
            LAST_SIGN as usize - FIRST_SIGN as usize + 1 + more
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::rgb;

    /// The font of the system the preview reads by default.
    const SYSTEM_FONT: &str = "/System/Library/Fonts/SFNS.ttf";

    #[test]
    fn a_text_is_measured_cut_and_drawn_smoothed() {
        let mut text = Text::load(Path::new(SYSTEM_FONT));
        text.prepare(2.0);
        let wide = text.width(Style::Body, "Entity 12");
        assert!(wide > text.width(Style::Body, "Entity"));
        assert!(text.width(Style::Title, "Entity") >= text.width(Style::Body, "Entity"));
        assert_eq!(text.fit(Style::Body, "Entity 12", wide), "Entity 12");
        assert!(text.fit(Style::Body, "Entity 12", wide / 2).len() < "Entity 12".len());
        let mut canvas = Canvas::with_capacity(200 * 60);
        canvas.resize(200, 60);
        let end = text.draw(&mut canvas, (4, 4), Style::Body, rgb(255, 255, 255), "Ag");
        assert!(end > 4);
        let pixels = canvas.bytes().as_chunks::<4>().0;
        assert!(pixels.contains(&rgb(255, 255, 255)), "full coverage inside");
        if text.smooth() {
            assert!(
                pixels
                    .iter()
                    .any(|pixel| pixel[0] > 0 && pixel[0] < u8::MAX),
                "smoothed edges"
            );
        }
        let capacity = text.coverage.capacity();
        text.prepare(2.0);
        assert_eq!(text.coverage.capacity(), capacity, "made once per density");
    }

    #[test]
    fn a_font_that_cannot_be_read_leaves_the_dots() {
        let mut text = Text::load(Path::new("/no/such/font.ttf"));
        text.prepare(2.0);
        assert!(!text.smooth());
        assert!(text.width(Style::Label, "OK") > 0);
        assert_eq!(sign_place('×'), 95);
        assert_eq!(sign_place('\u{1F600}'), sign_place('?'));
    }
}

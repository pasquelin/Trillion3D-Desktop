//! The text of the window: smoothed, in the sizes and weights of the style of the editor
//! (`theme.rs`), drawn from the vector fonts of the system: the sans-serif for the text (the
//! sans-serif of the interface of the system, asked by its generic family, or a file the host
//! gives), the monospace for the values (the family `controls.text.mono_family` names, else the
//! monospace of the system). No path of a font is written: the fonts of the system are found on
//! every system (Core Text, DirectWrite, Fontconfig). A font that cannot be read leaves the
//! small font of dots (`font.rs`) in its place, said once on the error output.
//!
//! The pile of text: Fontique finds the fonts of the system and
//! falls back, script by script, to those that carry the letters the two fonts read lack
//! (Japanese, Korean, Chinese, Arabic, Devanagari…); Parley lays a line out, HarfRust shapes it
//! (kerning, ligatures, joined Arabic, the signs of Devanagari) and the line runs in its direction;
//! Skrifa gives the outlines, hinted so that the text of the interface sits on the grid of pixels,
//! rasterized here by coverage.
//!
//! - Each weight is asked of the font by its number (400, 500, 600) on its axis of weight, and its
//!   optical size follows the size of the text.
//! - A line, once laid out, is kept in a bounded cache, and each glyph, once rasterized at a
//!   quarter of a pixel, in another: past the first image, a text already seen is measured and
//!   drawn with no allocation. The signs of the interface are laid out when a density is
//!   prepared.
//! - A letter the fonts of the system lack is drawn by a font the program ships, when its host gives
//!   some ([`FontSources::shipped`], the module `ranking`); the ideographs take the forms of the
//!   language ([`Text::set_language`]).
//! - A letter none of the fonts asked has is drawn as a box; the text says once, for each writing,
//!   that a font is lacking (the module `lacking`), and its host reads it ([`Text::lacking`]).
//! - A line is placed by its top (`draw`, `centred`); [`Text::ascent`] gives its baseline.
//! - The digits of a readout that changes have one width (the feature `tnum` of the font); the
//!   title of a section is drawn in capitals, spaced by the style; a text too wide is cut between
//!   clusters of characters with an ellipsis, at its end or, for a path, at its start ([`Cut`]).

mod direct;
mod glyphs;
mod lacking;
mod layouts;
mod ranking;

use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::fmt;
use std::path::{Path, PathBuf};

use parley::fontique::Blob;
use parley::{
    Cluster, FontContext, FontFamily, FontFamilyName, FontFeature, FontFeatures, FontVariation,
    FontVariations, FontWeight, GenericFamily, Layout, LayoutContext, PositionedLayoutItem,
    StyleProperty, setting::Tag,
};

use crate::canvas::{CHANNELS, Canvas, Pixel};
use crate::font;
use crate::icons::{Icon, IconCache};
use crate::numbers::{HALF, TWICE};
use crate::settings::TextValues;
use direct::{CharGlyph, Chars, is_direct};
use glyphs::{GlyphKey, Glyphs, MAX_COORDS, digest_coords};
pub use glyphs::{REGRETS_SHARE, SUBPIXEL_STEPS};
use lacking::Lacking;
use layouts::Layouts;
use ranking::Ranking;
pub use ranking::{ShippedFont, ShippedFonts};

/// A style of text: its size in points and its weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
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
    /// 11 points, digits at one width: a count that changes, in the status bar, a progress, a
    /// table, the value of a property.
    Figures,
    /// 11 points, in capitals spaced wide: the label of a group of panels.
    Group,
    /// 10 points, digits proportional: the sentence under the title of a line.
    Caption,
    /// 11 points, monospace, semibold: the keys on the button of a shortcut.
    Shortcut,
    /// 13 points, digits at one width: the readout of the engine in the header (images a second,
    /// memory), which changes at every image.
    Gauge,
    /// 16 points, semibold: the title of a page of a window (« Nouvelle matière »).
    PageTitle,
    /// 12 points, semibold: the button that makes a project.
    Strong,
    /// 11 points, medium: the title of the column a list is ordered by.
    LabelStrong,
}

t3dd_base::define_choice_table!(pub(crate) Style {
    Mini,
    Label,
    Section,
    Row,
    Button,
    Body,
    Title,
    Value,
    Readout,
    Figures,
    Group,
    Caption,
    Shortcut,
    Gauge,
    PageTitle,
    Strong,
    LabelStrong
});

/// The weights of the chart; none beyond semibold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    /// 400: the default.
    Regular,
    /// 500: titles of section, names of field, buttons.
    Medium,
    /// 600: the title of a panel, the titles of the blocks of the welcome.
    Semibold,
}

impl Weight {
    /// Its number on the scale of weights of a font (400, 500, 600).
    const fn css_number(self) -> f32 {
        match self {
            Self::Regular => WEIGHT_REGULAR,
            Self::Medium => WEIGHT_MEDIUM,
            Self::Semibold => WEIGHT_SEMIBOLD,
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

/// Fixed (standard): the weights of a font on the scale of OpenType and of the web: regular,
/// medium, semibold.
const WEIGHT_REGULAR: f32 = 400.0;
/// Fixed (standard): the medium weight ([`WEIGHT_REGULAR`]).
const WEIGHT_MEDIUM: f32 = 500.0;
/// Fixed (standard): the semibold weight ([`WEIGHT_REGULAR`]).
const WEIGHT_SEMIBOLD: f32 = 600.0;

/// Setting default (controls.text.wide_tracking): the space between two letters in capitals
/// spaced wide, as a share of the size of the text (in ems).
pub const TRACKING_WIDE: f32 = 0.025;

/// Fixed (structure): the styles of the chart, one per [`Style`].
const STYLE_COUNT: usize = Style::ALL.len();

/// Fixed (structure): the pieces of a text cut to fit: the text kept and the ellipsis, in their
/// order.
const PIECES: usize = 2;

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
    /// Whether it draws a readout that changes at every image: glyph by glyph, with no layout,
    /// when all its characters allow it (see the module `direct`).
    direct: bool,
}

impl Look {
    /// Whether `pieces` in this look are drawn on the direct line: a look of a readout, every
    /// character of them direct.
    fn draws_direct(&self, pieces: &[&str]) -> bool {
        self.direct && pieces.iter().all(|piece| piece.chars().all(is_direct))
    }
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
        direct: false,
    }
}

/// Setting default (controls.text.size_mini): the size of the style mini, in points: readings over
/// the view, the letters of the axes.
pub const SIZE_MINI: f32 = 10.0;

/// Setting default (controls.text.size_label): the size of the style label, in points: the name of
/// a field, the status bar, a line of help.
pub const SIZE_LABEL: f32 = 11.0;

/// Setting default (controls.text.size_section): the size of the style section, in points: the
/// title of a section, in capitals.
pub const SIZE_SECTION: f32 = 11.0;

/// Setting default (controls.text.size_row): the size of the style row, in points: a row of a list,
/// the value of a field.
pub const SIZE_ROW: f32 = 12.0;

/// Setting default (controls.text.size_button): the size of the style button, in points: a button.
pub const SIZE_BUTTON: f32 = 12.0;

/// Setting default (controls.text.size_body): the size of the style body, in points: the body.
pub const SIZE_BODY: f32 = 13.0;

/// Setting default (controls.text.size_title): the size of the style title, in points: the title of
/// a panel.
pub const SIZE_TITLE: f32 = 13.0;

/// Setting default (controls.text.size_value): the size of the style value, in points: the value of
/// a field, in the monospace.
pub const SIZE_VALUE: f32 = 12.0;

/// Setting default (controls.text.size_readout): the size of the style readout, in points: a
/// readout of the view or of a corner, a hexadecimal color, in the monospace.
pub const SIZE_READOUT: f32 = 10.0;

/// Setting default (controls.text.size_figures): the size of the style figures, in points: a count
/// that changes: in the status bar, a progress, a table, the value of a property.
pub const SIZE_FIGURES: f32 = 11.0;

/// Setting default (controls.text.size_group): the size of the style group, in points: the label of
/// a group of panels, in capitals spaced wide.
pub const SIZE_GROUP: f32 = 11.0;

/// Setting default (controls.text.size_caption): the size of the style caption, in points: the
/// sentence under the title of a line.
pub const SIZE_CAPTION: f32 = 10.0;

/// Setting default (controls.text.size_shortcut): the size of the style shortcut, in points: the
/// keys on the button of a shortcut, in the monospace.
pub const SIZE_SHORTCUT: f32 = 11.0;

/// Setting default (controls.text.size_gauge): the size of the style gauge, in points: the readout
/// of the engine in the header, which changes at every image.
pub const SIZE_GAUGE: f32 = 13.0;

/// Setting default (controls.text.size_page_title): the size of the style page title, in points:
/// the title of a page of a window.
pub const SIZE_PAGE_TITLE: f32 = 16.0;

/// Setting default (controls.text.size_strong): the size of the style strong, in points: the button
/// that makes a project.
pub const SIZE_STRONG: f32 = 12.0;

/// Setting default (controls.text.size_label_strong): the size of the style strong label, in
/// points: the title of the column a list is ordered by.
pub const SIZE_LABEL_STRONG: f32 = 11.0;

/// The looks of the styles, in the order of their places.
const STYLES: [Look; STYLE_COUNT] = [
    Look {
        tabular: true,
        direct: true,
        ..look(Style::Mini, SIZE_MINI, Weight::Regular)
    },
    look(Style::Label, SIZE_LABEL, Weight::Regular),
    Look {
        case: Case::Capitals,
        tracking: TRACKING_WIDE,
        ..look(Style::Section, SIZE_SECTION, Weight::Medium)
    },
    look(Style::Row, SIZE_ROW, Weight::Regular),
    look(Style::Button, SIZE_BUTTON, Weight::Medium),
    look(Style::Body, SIZE_BODY, Weight::Regular),
    look(Style::Title, SIZE_TITLE, Weight::Semibold),
    Look {
        family: Family::Mono,
        tabular: true,
        direct: true,
        ..look(Style::Value, SIZE_VALUE, Weight::Regular)
    },
    Look {
        family: Family::Mono,
        tabular: true,
        direct: true,
        ..look(Style::Readout, SIZE_READOUT, Weight::Regular)
    },
    Look {
        tabular: true,
        direct: true,
        ..look(Style::Figures, SIZE_FIGURES, Weight::Regular)
    },
    Look {
        case: Case::Capitals,
        tracking: TRACKING_WIDE,
        ..look(Style::Group, SIZE_GROUP, Weight::Regular)
    },
    look(Style::Caption, SIZE_CAPTION, Weight::Regular),
    Look {
        family: Family::Mono,
        ..look(Style::Shortcut, SIZE_SHORTCUT, Weight::Semibold)
    },
    Look {
        tabular: true,
        direct: true,
        ..look(Style::Gauge, SIZE_GAUGE, Weight::Regular)
    },
    look(Style::PageTitle, SIZE_PAGE_TITLE, Weight::Semibold),
    look(Style::Strong, SIZE_STRONG, Weight::Semibold),
    look(Style::LabelStrong, SIZE_LABEL_STRONG, Weight::Medium),
];

/// The looks of the styles at the sizes and the spacing of `values`, in the order of their places.
fn styles_of(values: &TextValues) -> [Look; STYLE_COUNT] {
    STYLES.map(|look| Look {
        points: size_of(values, look.style),
        tracking: if look.case == Case::Capitals && look.tracking > 0.0 {
            values.wide_tracking
        } else {
            look.tracking
        },
        ..look
    })
}

/// The size of `style` in `values`, in points.
fn size_of(values: &TextValues, style: Style) -> f32 {
    match style {
        Style::Mini => values.size_mini,
        Style::Label => values.size_label,
        Style::Section => values.size_section,
        Style::Row => values.size_row,
        Style::Button => values.size_button,
        Style::Body => values.size_body,
        Style::Title => values.size_title,
        Style::Value => values.size_value,
        Style::Readout => values.size_readout,
        Style::Figures => values.size_figures,
        Style::Group => values.size_group,
        Style::Caption => values.size_caption,
        Style::Shortcut => values.size_shortcut,
        Style::Gauge => values.size_gauge,
        Style::PageTitle => values.size_page_title,
        Style::Strong => values.size_strong,
        Style::LabelStrong => values.size_label_strong,
    }
}

/// Setting default (controls.text.mono_fallbacks): the monospace families of the interface the
/// systems carry, tried in this order where the fonts of the system name none for the generic
/// monospace of the interface (as on macOS): the system's own, then the older ones. Names of
/// families, never paths: a system lacking one passes it.
pub const MONO_FALLBACKS: [&str; 6] = [
    ".SF NS Mono",
    "Menlo",
    "Cascadia Mono",
    "Consolas",
    "DejaVu Sans Mono",
    "Noto Sans Mono",
];

/// Setting bound (controls.text.mono_fallbacks): the most families it names, each tried in turn
/// when the text is read; past a few, none adds a monospace a system carries.
pub const MONO_FALLBACKS_MOST: u32 = 32;

/// Setting default (controls.text.scale): the scale of the text, from [`TEXT_SCALE_MIN`] to
/// [`TEXT_SCALE_MAX`] by [`TEXT_SCALE_STEP`]; the sizes of controls do not follow it.
pub const DEFAULT_TEXT_SCALE: f32 = 1.0;
/// Setting bound (controls.text.scale): the smallest scale of the text.
pub const TEXT_SCALE_MIN: f32 = 0.85;
/// Setting bound (controls.text.scale): the largest scale of the text.
pub const TEXT_SCALE_MAX: f32 = 1.4;
/// Setting default (controls.text.scale_step): the scale of the text moves by this step.
pub const TEXT_SCALE_STEP: f32 = 0.05;
/// Setting bound (controls.text.scale_step): the smallest step the scale of the text moves by.
pub const TEXT_SCALE_STEP_LEAST: f32 = 0.01;
/// Setting bound (controls.text.scale_step): the largest step the scale of the text moves by.
pub const TEXT_SCALE_STEP_MOST: f32 = 0.5;

/// Setting default (controls.text.cache_glyphs): the glyphs each of the two generations of the
/// cache holds (each font, size and quarter of a pixel apart).
pub const CACHE_GLYPHS: u32 = 4096;

/// Setting default (controls.text.cache_coverage_bytes): the bytes of coverage each of the two
/// generations of the cache holds (4 MiB, 8 for the two).
pub const CACHE_COVERAGE_BYTES: u32 = 4 << 20;

/// Setting default (controls.text.cache_growth): how many times its first bounds a generation of
/// glyphs grows to at most, when what a screen draws does not fit one (an interface in ideographs
/// at a large scale of the text on a dense screen).
pub const CACHE_GLYPHS_GROWTH: u32 = 4;

/// Setting default (controls.text.light_gamma): the gamma that thickens a text lighter than what
/// is under it. Mixed by its coverage alone, a light text on a dark ground reads thinner than the
/// same text dark on light; the coverage of its edges is raised by this power (1 leaves it as it
/// is).
pub const LIGHT_TEXT_GAMMA: f32 = 1.4;

/// The signs rasterized for every style when a density is prepared, so that the first images do
/// not: the printable ASCII, the letters of the interface in French and its punctuation in the
/// languages of the Latin letters.
const WARM_SIGNS: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`\
    abcdefghijklmnopqrstuvwxyz{|}~×÷…·°–—‹›«»’éèêëàâçôîïùûüÿæÉÈÊËÀÂÇÔÎÏÙÛŒœÆ©“”‘„\u{A0}";

/// The signs of the interface that are no letter, which a system can lack one by one: the arrows, the
/// keys, the marks. Laid out when a density is prepared, so that no image reads the fonts of signs.
/// A test of the editor holds the signs of its keys and of its labels to this list.
pub const WARM_SHAPES: &str = "←↑→↓↖↘↩⇞⇟⇥⇧⌃⌘⌥⌦⌫⎋␣○☐✓✕";

/// Fixed (Unicode): the signs of the keys Enter, Tab, Page Up and Page Down no shipped font has,
/// each with the other sign of the same key one of them has. The two of a pair take as many bytes:
/// a place in the line stays the same.
const KEY_TWINS: &[(char, char)] = &[('↩', '⮐'), ('⇥', '⭾'), ('⇞', '⎗'), ('⇟', '⎘')];

/// Fixed (Unicode): the ellipsis.
const ELLIPSIS: &str = "\u{2026}";

/// Fixed (format): the ellipsis of the font of dots, which has no sign for it.
const DOTS_ELLIPSIS: &str = "...";

/// Fixed (format): the dots of the font of dots, in pixels, per point of a size (its seven rows
/// and the air around them stand for nine points): at 11 points and two pixels to
/// the point, a dot of two pixels.
const DOT_PER_POINT: f64 = 1.0 / 9.0;

/// Fixed (format): the levels of a coverage of 8 bits.
const COVERAGE_LEVELS: usize = 256;

/// A font that could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextError {
    /// The file; none for the sans-serif of the system, asked by its generic family.
    pub path: Option<PathBuf>,
    /// Why it was not read.
    pub reason: String,
}

impl fmt::Display for TextError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.path {
            Some(path) => write!(formatter, "the font {}: {}", path.display(), self.reason),
            None => write!(formatter, "the sans-serif of the system: {}", self.reason),
        }
    }
}

impl std::error::Error for TextError {}

/// Where a text too wide is cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// At its end: the default.
    End,
    /// At its start: for a path, so that the name of the file stays.
    Start,
}

/// A text cut to fit a width (see [`Text::fit_cut`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fitted<'t> {
    /// The pieces drawn one after the other: the text kept and the ellipsis, the ellipsis and the
    /// text kept, or the whole text and nothing.
    pieces: [&'t str; PIECES],
    /// The piece that is the text kept.
    kept: usize,
    /// Whether the text was cut.
    cut: bool,
    /// Its width, in pixels.
    width: f32,
}

impl<'t> Fitted<'t> {
    /// The part of the text kept: the tests read it.
    #[cfg(test)]
    pub fn kept(&self) -> &'t str {
        self.pieces[self.kept]
    }

    /// Whether the text was cut: the tests read it.
    #[cfg(test)]
    pub fn is_cut(&self) -> bool {
        self.cut
    }

    /// Its width, in whole pixels.
    pub fn width(&self) -> i64 {
        self.width.ceil() as i64
    }
}

/// Setting default (controls.text.cache_layouts): the lines laid out the cache holds, every style
/// counted apart.
pub const CACHE_LAYOUTS: u32 = 2048;

/// Setting default (controls.text.cache_direct): the characters of the direct styles kept (every
/// style counted apart).
pub const CACHE_DIRECT: u32 = 1024;

/// Setting default (controls.text.cache_hinters): the hinting instances kept (a font at a size and
/// a weight each).
pub const CACHE_HINTERS: u32 = 64;

/// Setting default (controls.text.han_fallbacks): the families asked first, in this order, for the
/// ideographs and the kana, before the fallbacks of the system; one a system lacks is passed. A text
/// in Japanese or in Korean asks its own list instead. The first fallback a system gives can be a
/// heavier face that calls itself regular (on macOS, Heiti SC Medium, weight 400 in its table, drawn
/// as a medium): these hold a regular face and a bold one apart.
pub const HAN_FALLBACKS: [&str; 4] = [
    "Hiragino Sans GB",
    "Noto Sans CJK SC",
    "Source Han Sans SC",
    "Microsoft YaHei",
];

/// Setting default (controls.text.japanese_fallbacks): the same for a text in Japanese, whose
/// ideographs have forms of their own.
pub const JAPANESE_FALLBACKS: [&str; 6] = [
    "Hiragino Sans",
    "Yu Gothic UI",
    "Noto Sans CJK JP",
    "Noto Sans JP",
    "Source Han Sans",
    "Meiryo",
];

/// Setting default (controls.text.korean_fallbacks): the same for a text in Korean.
pub const KOREAN_FALLBACKS: [&str; 5] = [
    "Apple SD Gothic Neo",
    "Malgun Gothic",
    "Noto Sans CJK KR",
    "Noto Sans KR",
    "Source Han Sans K",
];

/// Setting bound (controls.text.han_fallbacks): the most families it names, each asked in turn for
/// every script of the ideographs when the text is read or the list changes; the same for
/// `japanese_fallbacks` and `korean_fallbacks`.
pub const HAN_FALLBACKS_MOST: u32 = 32;

/// Fixed (format): the letters of the code of a script (ISO 15924).
const SCRIPT_LETTERS: usize = 4;

/// The code of a script.
type ScriptCode = [u8; SCRIPT_LETTERS];

/// Fixed (format): the script of the ideographs.
const IDEOGRAPHS: ScriptCode = *b"Hani";

/// Fixed (format): the scripts of the ideographs, the kana and the zhuyin.
const HAN_SCRIPTS: [ScriptCode; 4] = [IDEOGRAPHS, *b"Hira", *b"Kana", *b"Bopo"];

/// Fixed (format): the tag of the axis of optical size.
const OPTICAL_SIZE: Tag = Tag::new(b"opsz");

/// Fixed (format): the feature of digits at one width.
const TABULAR: [FontFeature; 1] = [FontFeature::new(Tag::new(b"tnum"), 1)];

/// The fonts and the lines and glyphs drawn.
struct Smooth {
    /// The collection of the fonts of the system, with the two read and their fallbacks.
    fonts: FontContext,
    /// The families asked for the letters the two lack, in their order.
    ranking: Ranking,
    /// The scratch of the layout.
    shaper: LayoutContext<()>,
    /// The family of the sans-serif read.
    sans: String,
    /// The sans-serif drawn when the shipped fonts do not come first: that of the file given, or of
    /// the system; none when the system names none.
    own_sans: Option<String>,
    /// Whether it is that of the file given, which nothing comes before.
    given: bool,
    /// The family of the monospace read, if any.
    mono: Option<String>,
    /// The writings none of the fonts asked has, said already, by this text or another of the
    /// same fonts.
    lacking: Lacking,
    /// The lines laid out.
    layouts: Layouts,
    /// The glyphs drawn.
    glyphs: Glyphs,
    /// The characters of the direct styles.
    chars: Chars,
    /// A text put in capitals before it is laid out.
    capitals: String,
    /// The coverage of a text lighter than what is under it, by its coverage as rasterized.
    light: [u8; COVERAGE_LEVELS],
    /// The bytes of the texts laid out so far.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    shaped: usize,
    /// The texts measured or drawn so far, found in the caches or not.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    laid: usize,
}

/// Where the fonts of a text come from.
#[derive(Clone, Copy, Default)]
pub struct FontSources<'a> {
    /// The file of the sans-serif; none, that of the system.
    pub path: Option<&'a Path>,
    /// The fonts the program ships, asked as `controls.text.shipped_fonts` says.
    pub shipped: &'static [ShippedFont],
    /// The language of the text, by its code (`ja`): the forms of its ideographs.
    pub language: &'a str,
}

/// The text: its fonts, the density and the scale it draws at, and its glyphs.
pub struct Text {
    /// The fonts and the caches, if the sans-serif was read; else the font of dots draws. In a
    /// cell: measuring and drawing take the text shared and fill the caches.
    smooth: Option<RefCell<Smooth>>,
    /// The pixels to the point the glyphs are made for.
    scale: f64,
    /// The scale of the text.
    text_scale: f32,
    /// Per style: the height of the line and the distance from its top to the line of base.
    lines: [(i64, i64); STYLES.len()],
    /// The icons drawn, kept by icon and side next to the glyphs, forgotten with them when the
    /// density changes. In a cell: drawing takes the text shared and fills it.
    icons: RefCell<IconCache>,
    /// The looks of the styles, in the order of their places: the chart's, at the sizes and the
    /// spacing of the values.
    styles: [Look; STYLE_COUNT],
    /// The values it was made with (the settings `controls.text.*`).
    values: TextValues,
    /// The words of other languages the interface shows, made ready with it
    /// ([`Self::prepare_words`]).
    words: String,
}

impl Text {
    /// The text of the sans-serif at `path` (the sans-serif of the system, asked of the fonts of
    /// the system by its generic family, without one), with no font shipped: see
    /// [`Self::load_from`].
    pub fn load(path: Option<&Path>, values: &TextValues) -> Self {
        Self::load_from(
            &FontSources {
                path,
                ..FontSources::default()
            },
            values,
        )
    }

    /// The text of the fonts of `sources` and of the monospace of `values`, read now (at the
    /// opening, off the images), made with `values`; the font of dots if the sans-serif cannot be
    /// read, the sans-serif for the values if no monospace is found.
    pub fn load_from(sources: &FontSources<'_>, values: &TextValues) -> Self {
        match Self::try_load(sources, values) {
            Ok(text) => {
                if !text.has_mono() {
                    t3dd_base::say_error!(
                        "t3dd_controls: no monospace font read; the sans-serif instead"
                    );
                }
                text
            }
            Err(error) => {
                t3dd_base::say_error!("t3dd_controls: {error}; the font of dots instead");
                Self::dots(values)
            }
        }
    }

    /// The text of the sans-serif of `sources` (its file, else the sans-serif of the system, else a
    /// font shipped) and of the monospace of `values` ([`TextValues::mono_family`]; the monospace of
    /// the system when it is empty), or the error of the sans-serif, made with `values`. The fonts
    /// of the system are found now, for the letters the two lack. Off the images.
    pub fn try_load(sources: &FontSources<'_>, values: &TextValues) -> Result<Self, TextError> {
        let mut fonts = FontContext::new();
        let sans = match sources.path {
            Some(path) => Some(register(&mut fonts, path)?),
            None => system_family(&mut fonts, GenericFamily::SystemUi),
        };
        Self::of_fonts(fonts, sans, sources, values).ok_or_else(|| TextError {
            path: None,
            reason: String::from("the system names no sans-serif of its interface"),
        })
    }

    /// The text of the fonts `fonts` and of those shipped of `sources`, its own sans-serif the
    /// family `own_sans`, the monospace of `values` found among them, made with `values`; none
    /// without any sans-serif. Off the images.
    fn of_fonts(
        mut fonts: FontContext,
        own_sans: Option<String>,
        sources: &FontSources<'_>,
        values: &TextValues,
    ) -> Option<Self> {
        let shipped = (sources.shipped, sources.language);
        let mut ranking = Ranking::new(&mut fonts, shipped, values);
        let given = sources.path.is_some();
        let sans = sans_of((&mut fonts, &mut ranking), own_sans.as_deref(), given)?;
        let mono = monospace(&mut fonts, values);
        Some(Self {
            smooth: Some(RefCell::new(Smooth::new(
                (fonts, ranking),
                (sans, own_sans, given),
                mono,
                values,
            ))),
            ..Self::dots(values)
        })
    }

    /// A text of the same fonts (shared, not read again), at the same scale of the text and with a
    /// cache of icons of the same bounds, made ready for `scale` pixels to the point; its caches
    /// its own. The text of a window on a screen of another density. Off the images.
    pub fn at_density(&self, scale: f64) -> Self {
        let mut text = Self {
            smooth: self.smooth.as_ref().map(|smooth| {
                let smooth = smooth.borrow();
                let fonts = (smooth.fonts.clone(), smooth.ranking.clone());
                RefCell::new(Smooth {
                    lacking: smooth.lacking.clone(),
                    ..Smooth::new(
                        fonts,
                        (smooth.sans.clone(), smooth.own_sans.clone(), smooth.given),
                        smooth.mono.clone(),
                        &self.values,
                    )
                })
            }),
            text_scale: self.text_scale,
            icons: RefCell::new(self.icons.borrow().emptied()),
            ..Self::dots(&self.values)
        };
        text.prepare(scale);
        text
    }

    /// The text of the font of dots alone, made with `values`.
    fn dots(values: &TextValues) -> Self {
        Self {
            smooth: None,
            scale: 0.0,
            text_scale: values.scale,
            lines: [(0, 0); STYLES.len()],
            icons: RefCell::new(IconCache::new(
                values.cache_icons as usize,
                values.cache_icon_bytes as usize,
            )),
            styles: styles_of(values),
            values: values.clone(),
            words: String::new(),
        }
    }

    /// Draws `icon` in `color`, its square of `size` pixels at `x`, `y`: rasterized the first
    /// time at that side, then only mixed. No allocation.
    pub fn icon(&self, canvas: &mut Canvas, icon: Icon, x: i64, y: i64, size: i64, color: Pixel) {
        self.icons
            .borrow_mut()
            .draw(canvas, icon, (x, y), size, color);
    }

    /// The icons its cache holds (each icon and side apart).
    #[cfg(test)]
    pub fn icons_kept(&self) -> usize {
        self.icons.borrow().len()
    }

    /// The bytes of the texts laid out so far (none with the font of dots).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn shaped(&self) -> usize {
        self.smooth
            .as_ref()
            .map_or(0, |smooth| smooth.borrow().shaped)
    }

    /// The texts measured or drawn so far, found in the caches or not (none with the font of
    /// dots): the work of a layout that walks its lines again shows here, where the caches hide
    /// it from [`Self::shaped`].
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn laid(&self) -> usize {
        self.smooth
            .as_ref()
            .map_or(0, |smooth| smooth.borrow().laid)
    }

    /// Whether the font was read (else the font of dots draws).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn smooth(&self) -> bool {
        self.smooth.is_some()
    }

    /// Whether the system has the family `name`.
    #[cfg(test)]
    pub fn has_family(&self, name: &str) -> bool {
        self.smooth.as_ref().is_some_and(|smooth| {
            smooth
                .borrow_mut()
                .fonts
                .collection
                .family_id(name)
                .is_some()
        })
    }

    /// The family and the weight in its table of each face that draws `text` in `style`.
    #[cfg(test)]
    pub fn faces(&self, style: Style, text: &str) -> Vec<(String, f32)> {
        use skrifa::MetadataProvider as _;
        let Some(smooth) = &self.smooth else {
            return Vec::new();
        };
        let mut smooth = smooth.borrow_mut();
        let Smooth {
            fonts,
            shaper,
            sans,
            ..
        } = &mut *smooth;
        let look = self.styles[place(style)];
        let families = [
            FontFamilyName::named(sans.as_str()),
            FontFamilyName::Generic(GenericFamily::SystemUi),
        ];
        let mut builder = shaper.ranged_builder(fonts, text, 1.0, false);
        builder.push_default(StyleProperty::FontFamily(FontFamily::List(Cow::Borrowed(
            &families,
        ))));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(
            look.weight.css_number(),
        )));
        let mut layout = builder.build(text);
        layout.break_all_lines(None);
        let mut faces = Vec::new();
        for line in layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                let font = run.run().font();
                let Ok(face) = skrifa::FontRef::from_index(font.data.data(), font.index) else {
                    continue;
                };
                let family = face
                    .localized_strings(skrifa::string::StringId::FAMILY_NAME)
                    .english_or_first()
                    .map(|name| name.to_string())
                    .unwrap_or_default();
                faces.push((family, face.attributes().weight.value()));
            }
        }
        faces
    }

    /// Whether a monospace font was read (else the sans-serif draws the values, digits at one
    /// width).
    pub fn has_mono(&self) -> bool {
        self.smooth
            .as_ref()
            .is_some_and(|smooth| smooth.borrow().mono.is_some())
    }

    /// Makes the text ready for `scale` pixels to the point, unless ready for it already: once
    /// per density, never at every image. The signs of the interface are laid out and rasterized
    /// now.
    pub fn prepare(&mut self, scale: f64) {
        if self.scale == scale {
            return;
        }
        self.scale = scale;
        self.reset();
    }

    /// Makes the text ready for `scale` pixels to the point at the scale of the text of `like`,
    /// unless ready for both already: made again once, whichever changed.
    pub fn prepare_like(&mut self, scale: f64, like: &Self) {
        if self.scale == scale && self.text_scale == like.text_scale {
            return;
        }
        self.scale = scale;
        self.text_scale = like.text_scale;
        self.reset();
    }

    /// The pixels to the point the glyphs are made for.
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// The scale of the text: what is laid with it is laid again when it changes.
    pub fn text_scale(&self) -> f32 {
        self.text_scale
    }

    /// Sets the scale of the text, brought within its bounds and to its step; the lines and the
    /// glyphs are made again when it changes, and it says so. Off the images.
    pub fn set_text_scale(&mut self, text_scale: f32) -> bool {
        let text_scale = self.snapped(text_scale);
        if text_scale == self.text_scale {
            return false;
        }
        self.text_scale = text_scale;
        self.reset();
        true
    }

    /// `text_scale` brought within its bounds and to the step of the values; the scale of the
    /// values when it is not a number.
    fn snapped(&self, text_scale: f32) -> f32 {
        if !text_scale.is_finite() {
            return self.values.scale;
        }
        let step = self.values.scale_step.max(TEXT_SCALE_STEP_LEAST);
        ((text_scale.clamp(TEXT_SCALE_MIN, TEXT_SCALE_MAX) / step).round() * step)
            .clamp(TEXT_SCALE_MIN, TEXT_SCALE_MAX)
    }

    /// Takes the values `values` (the settings `controls.text.*` changed): the sizes and the
    /// spacing of the styles are made again; the families asked first, the monospace, the caches
    /// whose bounds changed and the weight of a light text only when theirs changed, the fonts
    /// kept (not read again); the scale of the text follows the values when theirs or its step
    /// changed. Unless the weight of a light text or the bounds of the icons alone changed, which
    /// touch no line and no glyph, the caches are emptied, and the lines and the glyphs made
    /// again if the text was made ready for a density. Says whether anything changed: what was
    /// laid with the text is laid again. Off the images.
    pub fn apply(&mut self, values: &TextValues) -> bool {
        if *values == self.values {
            return false;
        }
        if let Some(smooth) = &mut self.smooth {
            smooth.get_mut().apply(&self.values, values);
        }
        if (values.cache_icons, values.cache_icon_bytes)
            != (self.values.cache_icons, self.values.cache_icon_bytes)
        {
            *self.icons.get_mut() = IconCache::new(
                values.cache_icons as usize,
                values.cache_icon_bytes as usize,
            );
        }
        let scale_changed = values.scale != self.values.scale;
        let step_changed = values.scale_step != self.values.scale_step;
        // The old values given the weight of a light text and the bounds of the icons of the new
        // ones: still apart, something a line or a glyph depends on changed.
        self.values.light_gamma = values.light_gamma;
        self.values.cache_icons = values.cache_icons;
        self.values.cache_icon_bytes = values.cache_icon_bytes;
        let laid_again = self.values != *values;
        self.styles = styles_of(values);
        self.values.clone_from(values);
        if scale_changed || step_changed {
            self.text_scale = self.snapped(if scale_changed {
                values.scale
            } else {
                self.text_scale
            });
        }
        if !laid_again {
            return true;
        }
        self.made_again();
        true
    }

    /// Takes the language `language`, by its code (`ja`): the ideographs take its forms, and what
    /// was laid with the text is laid again when they change, which it says. The shipped font its
    /// letters need is read now. Off the images.
    pub fn set_language(&mut self, language: &str) -> bool {
        let Some(smooth) = &mut self.smooth else {
            return false;
        };
        let smooth = smooth.get_mut();
        let Smooth { fonts, ranking, .. } = smooth;
        if !ranking.speak(fonts, language, &self.values) {
            if self.scale > 0.0 {
                self.warm_language();
            }
            return false;
        }
        smooth.lacking.forget();
        self.made_again();
        true
    }

    /// Reads now the shipped fonts `words` need, and again each time the text is made ready: words of
    /// other languages the interface is about to show, as the names of the languages. Nothing when
    /// they are ready already. Off the images.
    pub fn prepare_words(&mut self, words: &str) {
        if self.words == words {
            return;
        }
        words.clone_into(&mut self.words);
        if self.scale > 0.0 {
            self.warm_language();
        }
    }

    /// The writings of which a letter lacked in every font asked, a bit each: a box was drawn. None
    /// with the font of dots.
    pub fn lacking(&self) -> u32 {
        (self.smooth.as_ref()).map_or(0, |smooth| smooth.borrow().lacking.writings())
    }

    /// Writes after `out` those writings, by their names in Unicode, the first letter that lacked of
    /// each: « Thai (U+0E01), Hebrew (U+05D0) ».
    pub fn write_lacking(&self, out: &mut String) {
        if let Some(smooth) = &self.smooth {
            smooth.borrow().lacking.write(out);
        }
    }

    /// Whether the fonts have every letter of `text` in `style`: it is laid out as it is drawn.
    pub fn has_letters(&self, style: Style, text: &str) -> bool {
        let Some(smooth) = &self.smooth else {
            return true;
        };
        let look = self.styles[place(style)];
        let mut smooth = smooth.borrow_mut();
        let place = smooth.place(&look, self.sizes(&look), text);
        clusters_lacking(smooth.layouts.get(place)).next().is_none()
    }

    /// The lines and the glyphs made again if the text was made ready for a density, else
    /// forgotten.
    fn made_again(&mut self) {
        if self.scale > 0.0 {
            self.reset();
        } else if let Some(smooth) = &mut self.smooth {
            smooth.get_mut().forget();
        }
    }

    /// Empties the caches, measures the lines and lays out and rasterizes the signs of the
    /// interface again.
    fn reset(&mut self) {
        self.icons.get_mut().clear();
        let styles = self.styles;
        let Some(smooth) = &self.smooth else {
            for (index, look) in styles.iter().enumerate() {
                let dot = self.dot(look.style);
                self.lines[index] = (font::GLYPH_HEIGHT * dot + TWICE * dot, dot);
            }
            return;
        };
        smooth.borrow_mut().forget();
        for (index, look) in styles.iter().enumerate() {
            let mut smooth = smooth.borrow_mut();
            let place = smooth.place(look, self.sizes(look), LINE_SAMPLE);
            let metrics = smooth
                .layouts
                .get(place)
                .lines()
                .next()
                .map(|line| *line.metrics());
            self.lines[index] = metrics.map_or((0, 0), |metrics| {
                let ascent = metrics.baseline - metrics.content_block_min_coord;
                let descent = metrics.content_block_max_coord - metrics.baseline;
                ((ascent + descent).ceil() as i64, ascent.ceil() as i64)
            });
        }
        self.warm(WARM_SIGNS);
        self.warm_language();
    }

    /// Lays out the signs of the interface, the letters of the language and the words asked, so that the shipped
    /// fonts they need are read now, never during an image.
    fn warm_language(&self) {
        let Some(smooth) = &self.smooth else {
            return;
        };
        let signs: String = {
            let ranking = &smooth.borrow().ranking;
            let signs = [ranking.letters(), WARM_SHAPES, &self.words];
            let signs = signs.into_iter().flat_map(str::chars);
            let ready = |sign: &char| ranking.ships(*sign) || twin(ranking, *sign).is_some();
            signs.filter(ready).collect()
        };
        if !signs.is_empty() {
            self.warm(&signs);
        }
    }

    /// Draws `signs` in every style on an empty canvas: laid out and rasterized, and nothing
    /// painted.
    fn warm(&self, signs: &str) {
        let mut canvas = Canvas::default();
        for look in self.styles {
            let ink = (&mut canvas, 0, [0; CHANNELS]);
            self.lay(look.style, [signs, ""], 0.0, Some(ink));
        }
    }

    /// The height of a line of `style`, in pixels.
    pub fn line_height(&self, style: Style) -> i64 {
        self.lines[place(style)].0
    }

    /// The distance from the top of a line of `style` to its baseline, in pixels.
    pub fn ascent(&self, style: Style) -> i64 {
        self.lines[place(style)].1
    }

    /// The width of `text` in `style`, in pixels.
    pub fn width(&self, style: Style, text: &str) -> i64 {
        self.lay(style, [text, ""], 0.0, None).ceil() as i64
    }

    /// The longest start of `text` whose width in `style` is within `room` pixels, cut between
    /// clusters of characters (no ellipsis: see [`Self::fit_cut`]).
    pub fn fit<'a>(&self, style: Style, text: &'a str, room: i64) -> &'a str {
        if self.width(style, text) <= room {
            return text;
        }
        let (kept, _) = self.keep(style, text, room as f32, Cut::End);
        &text[..kept]
    }

    /// The byte of `text` in `style` between two clusters of characters nearest the point `x`
    /// pixels from its start: the line laid out once (as it is drawn), its clusters walked in the
    /// order of the text until `x`. No allocation once the text was drawn.
    pub fn nearest(&self, style: Style, text: &str, x: f32) -> usize {
        if text.is_empty() {
            return 0;
        }
        let Some(smooth) = &self.smooth else {
            let advance = (font::ADVANCE * self.dot(style)) as f32;
            let signs = (x / advance).round().max(0.0) as usize;
            return text
                .char_indices()
                .nth(signs)
                .map_or(text.len(), |(at, _)| at);
        };
        let look = self.styles[place(style)];
        let sizes = self.sizes(&look);
        let mut smooth = smooth.borrow_mut();
        if look.draws_direct(&[text]) {
            return smooth.nearest_direct(&look, sizes, text, x);
        }
        let place = smooth.place(&look, sizes, text);
        let shown = nearest_cluster(smooth.layouts.get(place), x);
        source_index(text, shown, (look.case, Cut::End))
    }

    /// `text` in `style`, cut between clusters of characters at `cut` with an ellipsis if it is
    /// wider than `room` pixels. When even the ellipsis is wider, nothing stays.
    pub fn fit_cut<'t>(&self, style: Style, text: &'t str, room: i64, cut: Cut) -> Fitted<'t> {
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
        // The pieces lie from left to right: a text from right to left has its end at its left.
        let ends_left = (cut == Cut::End) == self.runs_right_to_left(style, text);
        let piece = match cut {
            Cut::End => &text[..kept],
            Cut::Start => &text[kept..],
        };
        let (pieces, kept) = if ends_left {
            ([ellipsis, piece], 1)
        } else {
            ([piece, ellipsis], 0)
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
    pub fn draw_fitted(
        &self,
        canvas: &mut Canvas,
        (x, y): (i64, i64),
        style: Style,
        color: Pixel,
        fitted: Fitted<'_>,
    ) -> i64 {
        self.draw_pieces(canvas, (x, y), style, color, fitted.pieces)
    }

    /// Draws `text` in `style` and `color` from `x`, its line's top at `y`, cut at `cut` with an
    /// ellipsis to fit `room` pixels; where it ends.
    #[expect(
        clippy::too_many_arguments,
        reason = "the arguments of a draw and of a cut, each one value of its own"
    )]
    pub fn draw_within(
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
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        (x, y): (i64, i64),
        style: Style,
        color: Pixel,
        text: &str,
    ) -> i64 {
        self.draw_pieces(canvas, (x, y), style, color, [text, ""])
    }

    /// Draws the `pieces` one after the other in `style` and `color` from `x`, their line's top at
    /// `y`; where they end.
    fn draw_pieces(
        &self,
        canvas: &mut Canvas,
        (x, y): (i64, i64),
        style: Style,
        color: Pixel,
        pieces: [&str; PIECES],
    ) -> i64 {
        let baseline = y + self.ascent(style);
        x + self
            .lay(style, pieces, x as f32, Some((canvas, baseline, color)))
            .ceil() as i64
    }

    /// Draws `text` in `style` and `color`, ending at `right`, its line's top at `y`.
    pub fn draw_right(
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
    pub fn centred(&self, style: Style, top: i64, height: i64) -> i64 {
        crate::numbers::centred_in(top, height, self.line_height(style))
    }

    /// The ellipsis drawn: the one sign of a text cut or of what gives way, whatever the font.
    pub fn ellipsis(&self) -> &'static str {
        if self.smooth.is_some() {
            ELLIPSIS
        } else {
            DOTS_ELLIPSIS
        }
    }

    /// The sizes of `look`: in pixels of the screen, and in points of the layout (the scale of the
    /// text counted).
    fn sizes(&self, look: &Look) -> Sizes {
        Sizes {
            points: look.points * self.text_scale,
            scale: self.scale as f32,
        }
    }

    /// The dot of the font of dots for `style`.
    fn dot(&self, style: Style) -> i64 {
        let points = f64::from(self.styles[place(style)].points * self.text_scale);
        (points * self.scale * DOT_PER_POINT).round().max(1.0) as i64
    }

    /// How much of `text`, from the side `cut` keeps, fits `room` pixels in `style`, cut between
    /// clusters of characters: where the part kept ends (or starts, cut at its start) in bytes,
    /// and its width.
    fn keep(&self, style: Style, text: &str, room: f32, cut: Cut) -> (usize, f32) {
        let Some(smooth) = &self.smooth else {
            let dot = self.dot(style) as f32;
            let advance = font::ADVANCE as f32 * dot;
            let signs = (room / advance).floor().max(0.0) as usize;
            let count = text.chars().count();
            let kept = signs.min(count);
            let at = match cut {
                Cut::End => text
                    .char_indices()
                    .nth(kept)
                    .map_or(text.len(), |(at, _)| at),
                Cut::Start => text
                    .char_indices()
                    .nth(count - kept)
                    .map_or(text.len(), |(at, _)| at),
            };
            return (at, kept as f32 * advance);
        };
        let look = self.styles[place(style)];
        let sizes = self.sizes(&look);
        let mut smooth = smooth.borrow_mut();
        if look.draws_direct(&[text]) {
            return smooth.keep_direct(&look, sizes, text, room, cut);
        }
        let place = smooth.place(&look, sizes, text);
        let layout = smooth.layouts.get(place);
        let (shown_at, used) = keep_clusters(layout, room, cut);
        (source_index(text, shown_at, (look.case, cut)), used)
    }

    /// Whether `text` in `style` runs from right to left (its ellipsis then lies at its left
    /// when its end is cut). Laid out once, as it is drawn.
    fn runs_right_to_left(&self, style: Style, text: &str) -> bool {
        let Some(smooth) = &self.smooth else {
            return false;
        };
        let look = self.styles[place(style)];
        if look.draws_direct(&[text]) {
            return false;
        }
        let sizes = self.sizes(&look);
        let mut smooth = smooth.borrow_mut();
        let place = smooth.place(&look, sizes, text);
        smooth.layouts.get(place).is_rtl()
    }

    /// Lays out the `pieces` one after the other in `style` from `x`, drawing them on the canvas
    /// with their baseline at the line and in the color given with it, and gives their width in
    /// pixels.
    fn lay(
        &self,
        style: Style,
        pieces: [&str; PIECES],
        x: f32,
        mut target: Option<(&mut Canvas, i64, Pixel)>,
    ) -> f32 {
        let Some(smooth) = &self.smooth else {
            let dot = self.dot(style);
            let start = x as i64;
            let mut left = start;
            for piece in pieces {
                if let Some((canvas, baseline, color)) = target.as_mut() {
                    font::draw(canvas, left, *baseline, dot, *color, piece);
                }
                left += font::width_in_dots(piece) * dot;
            }
            return (left - start) as f32;
        };
        let look = self.styles[place(style)];
        let sizes = self.sizes(&look);
        let mut smooth = smooth.borrow_mut();
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        {
            smooth.laid += 1;
        }
        if look.draws_direct(&pieces) {
            return smooth.lay_direct(&look, sizes, pieces, x, target);
        }
        let mut pen = x;
        for piece in pieces {
            if piece.is_empty() {
                continue;
            }
            let place = smooth.place(&look, sizes, piece);
            let Smooth {
                layouts,
                glyphs,
                light,
                ..
            } = &mut *smooth;
            let layout = layouts.get(place);
            if let Some((canvas, baseline, color)) = target.as_mut() {
                paint(canvas, (layout, glyphs, light), (pen, *baseline), *color);
            }
            pen += layout.full_width();
        }
        pen - x
    }
}

/// The sample laid out to measure the line of a style: a capital, a letter that goes below.
const LINE_SAMPLE: &str = "Ag";

/// The sizes of a style at a density and a scale of the text.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sizes {
    /// Its size, in points of the layout.
    points: f32,
    /// The pixels of the screen to the point.
    scale: f32,
}

impl Smooth {
    /// The fonts `fonts` with their ranking, of the sans-serif `sans` (the one drawn, the text's own,
    /// whether a file gave it) and the monospace `mono` if one was read, with their caches empty, at
    /// the bounds of `values`. Off the images: the caches allocate their bounds.
    fn new(
        (fonts, ranking): (FontContext, Ranking),
        (sans, own_sans, given): (String, Option<String>, bool),
        mono: Option<String>,
        values: &TextValues,
    ) -> Self {
        Self {
            fonts,
            ranking,
            shaper: LayoutContext::new(),
            sans,
            own_sans,
            given,
            mono,
            lacking: Lacking::default(),
            layouts: Layouts::new(values.cache_layouts as usize),
            glyphs: glyphs_of(values),
            chars: Chars::new(values.cache_direct as usize),
            capitals: String::new(),
            light: coverage_curve(values.light_gamma),
            #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
            shaped: 0,
            #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
            laid: 0,
        }
    }

    /// Takes `values` in place of `old`: the families asked for the letters that lack, the shipped
    /// fonts among them, and the monospace when theirs changed; a cache made again only
    /// when its bounds changed, the weight of a light text when its gamma did. Off the images.
    fn apply(&mut self, old: &TextValues, values: &TextValues) {
        let asked = |values: &TextValues| {
            (
                values.han_fallbacks.clone(),
                values.japanese_fallbacks.clone(),
                values.korean_fallbacks.clone(),
                values.shipped_fonts,
            )
        };
        if asked(values) != asked(old) {
            self.ranking.apply(&mut self.fonts, values);
            let fonts = (&mut self.fonts, &mut self.ranking);
            // Without any sans-serif left, the one drawn stays.
            if let Some(sans) = sans_of(fonts, self.own_sans.as_deref(), self.given) {
                self.sans = sans;
            }
            self.lacking.forget();
        }
        if (&values.mono_family, &values.mono_fallbacks) != (&old.mono_family, &old.mono_fallbacks)
        {
            self.mono = monospace(&mut self.fonts, values);
        }
        if values.cache_layouts != old.cache_layouts {
            self.layouts = Layouts::new(values.cache_layouts as usize);
        }
        if glyph_bounds(values) != glyph_bounds(old) {
            self.glyphs = glyphs_of(values);
        }
        if values.cache_direct != old.cache_direct {
            self.chars = Chars::new(values.cache_direct as usize);
        }
        if values.light_gamma != old.light_gamma {
            self.light = coverage_curve(values.light_gamma);
        }
    }

    /// Empties the caches of the lines, the glyphs and the characters; their storage stays, but
    /// for what the glyphs grew past their first bounds, given back.
    fn forget(&mut self) {
        self.layouts.clear();
        self.glyphs.clear();
        self.chars.clear();
    }

    /// Makes sure the character `character` of `look` is in the table of the direct line, laid
    /// out alone by Parley the first time (its glyph, its font, its advance).
    fn hold(&mut self, look: &Look, sizes: Sizes, character: char) {
        let style = place(look.style);
        if self.chars.holds(style, character) {
            return;
        }
        let mut alone = [0; char::MAX_LEN_UTF8];
        let at = self.place(look, sizes, character.encode_utf8(&mut alone));
        let layout = self.layouts.get(at);
        let mut held = CharGlyph {
            font: None,
            glyph: 0,
            advance: layout.full_width(),
            size: 0,
            coords: [0; MAX_COORDS],
            count: 0,
            digest: 0,
        };
        let first = layout.lines().next().and_then(|line| {
            line.items().find_map(|item| match item {
                PositionedLayoutItem::GlyphRun(run) => Some(run),
                PositionedLayoutItem::InlineBox(_) => None,
            })
        });
        if let Some(run) = first
            && let Some(glyph) = run.positioned_glyphs().next()
        {
            let shaped = run.run();
            let font = shaped.font();
            held.font = Some((font.data.clone(), font.index));
            held.glyph = glyph.id;
            held.size = shaped.font_size().to_bits();
            for (into, coord) in held.coords.iter_mut().zip(shaped.normalized_coords()) {
                *into = coord.to_bits();
                held.count += 1;
            }
            held.digest = digest_coords(held.coords[..held.count].iter().copied());
        }
        self.chars.keep(style, character, held);
    }

    /// See [`Text::lay`], for a text of `look` whose characters are all direct: glyph by glyph
    /// from the table, with no layout. No allocation once its characters are held.
    fn lay_direct(
        &mut self,
        look: &Look,
        sizes: Sizes,
        pieces: [&str; PIECES],
        x: f32,
        mut target: Option<(&mut Canvas, i64, Pixel)>,
    ) -> f32 {
        let style = place(look.style);
        let mut pen = x;
        for character in pieces.iter().flat_map(|piece| piece.chars()) {
            self.hold(look, sizes, character);
            let Self {
                chars,
                glyphs,
                light,
                ..
            } = self;
            let Some(held) = chars.get(style, character) else {
                continue;
            };
            if let Some((canvas, baseline, color)) = target.as_mut()
                && let Some((data, index)) = &held.font
            {
                paint_glyph(
                    canvas,
                    (glyphs, light),
                    ((data, *index), held.glyph, held.size, held.digest),
                    held.coords[..held.count].iter().copied(),
                    (pen, *baseline),
                    *color,
                );
            }
            pen += held.advance;
        }
        pen - x
    }

    /// See [`Text::keep`], for a text of `look` whose characters are all direct: character by
    /// character from the table.
    fn keep_direct(
        &mut self,
        look: &Look,
        sizes: Sizes,
        text: &str,
        room: f32,
        cut: Cut,
    ) -> (usize, f32) {
        let style = place(look.style);
        let mut used = 0.0;
        let mut kept = match cut {
            Cut::End => 0,
            Cut::Start => text.len(),
        };
        let mut take = |smooth: &mut Self, at: usize, character: char| {
            smooth.hold(look, sizes, character);
            let advance = smooth
                .chars
                .get(style, character)
                .map_or(0.0, |held| held.advance);
            if used + advance > room {
                return false;
            }
            used += advance;
            kept = match cut {
                Cut::End => at + character.len_utf8(),
                Cut::Start => at,
            };
            true
        };
        match cut {
            Cut::End => {
                for (at, character) in text.char_indices() {
                    if !take(self, at, character) {
                        break;
                    }
                }
            }
            Cut::Start => {
                for (at, character) in text.char_indices().rev() {
                    if !take(self, at, character) {
                        break;
                    }
                }
            }
        }
        (kept, used)
    }

    /// See [`Text::nearest`], for a text of `look` whose characters are all direct: character by
    /// character from the table.
    fn nearest_direct(&mut self, look: &Look, sizes: Sizes, text: &str, x: f32) -> usize {
        let style = place(look.style);
        let mut reach = 0.0;
        for (at, character) in text.char_indices() {
            self.hold(look, sizes, character);
            let advance = self
                .chars
                .get(style, character)
                .map_or(0.0, |held| held.advance);
            // Past the middle of the character, the boundary after it is the nearer.
            if reach + advance * HALF > x {
                return at;
            }
            reach += advance;
        }
        text.len()
    }

    /// The place of the line of `text` in `look` at `sizes`, laid out on first use. Off the
    /// images when new: the shaping and the layout allocate.
    fn place(&mut self, look: &Look, sizes: Sizes, text: &str) -> usize {
        let style = place(look.style);
        if let Some(place) = self.layouts.find(style, text) {
            return place;
        }
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        {
            self.shaped += text.len();
        }
        let Self {
            fonts,
            ranking,
            shaper,
            sans,
            mono,
            lacking,
            layouts,
            capitals,
            ..
        } = self;
        // A control character or a separator of lines takes no room: it is left out of the line,
        // as are the small letters of a style in capitals, put in capitals first.
        let rewritten = look.case == Case::Capitals || text.chars().any(left_out);
        let mut shown: &str = if rewritten {
            capitals.clear();
            for character in text.chars().filter(|character| !left_out(*character)) {
                match look.case {
                    Case::AsWritten => capitals.push(character),
                    Case::Capitals => capitals.extend(character.to_uppercase()),
                }
            }
            capitals
        } else {
            text
        };
        let named = match (look.family, mono) {
            (Family::Mono, Some(mono)) => mono.as_str(),
            _ => sans.as_str(),
        };
        let generic = match look.family {
            Family::Sans => GenericFamily::SystemUi,
            Family::Mono => GenericFamily::UiMonospace,
        };
        let families = [
            FontFamilyName::named(named),
            FontFamilyName::Generic(generic),
            FontFamilyName::Generic(GenericFamily::SansSerif),
        ];
        // Before the fonts of the system, the shipped ones: the system's then stand last in the
        // ranking.
        let families = if ranking.before_system() {
            &families[..1]
        } else {
            &families[..]
        };
        let optical = [FontVariation::new(OPTICAL_SIZE, sizes.points)];
        let (place, layout) = layouts.make_room(style, text);
        let twinned = OnceCell::new();
        // Laid again as long as a shipped font has a letter that lacks: once for each writing, the
        // first time it is met; then once with the twins of the signs that still lack.
        loop {
            let mut builder = shaper.ranged_builder(fonts, shown, sizes.scale, false);
            builder.push_default(StyleProperty::FontFamily(FontFamily::List(Cow::Borrowed(
                families,
            ))));
            builder.push_default(StyleProperty::FontSize(sizes.points));
            builder.push_default(StyleProperty::FontWeight(FontWeight::new(
                look.weight.css_number(),
            )));
            builder.push_default(StyleProperty::FontVariations(FontVariations::List(
                Cow::Borrowed(&optical),
            )));
            if look.tabular {
                builder.push_default(StyleProperty::FontFeatures(FontFeatures::List(
                    Cow::Borrowed(&TABULAR),
                )));
            }
            if look.tracking != 0.0 {
                builder.push_default(StyleProperty::LetterSpacing(look.tracking * sizes.points));
            }
            builder.build_into(layout, shown);
            layout.break_all_lines(None);
            let shown_lacking = |character| ranking.find(fonts, character);
            if letters_lacking(layout, shown).any(shown_lacking) {
                continue;
            }
            // Those that lack alone: a sign the system has stays its own.
            let lacks = letters_lacking(layout, shown);
            let twins: Vec<(char, char)> = lacks
                .filter_map(|sign| Some((sign, twin(ranking, sign)?)))
                .collect();
            if twinned.get().is_some() || twins.is_empty() {
                break;
            }
            let other = |sign| twins.iter().find(|(lacking, _)| *lacking == sign);
            let signs = shown.chars();
            let signs = signs.map(|sign| other(sign).map_or(sign, |(_, twin)| *twin));
            shown = twinned.get_or_init(|| signs.collect::<String>());
        }
        for character in letters_lacking(layout, shown) {
            lacking.say(character);
        }
        place
    }
}

/// The other sign of the key `character` names ([`KEY_TWINS`]), when a shipped font has it.
fn twin(ranking: &Ranking, character: char) -> Option<char> {
    let (_, other) = KEY_TWINS.iter().find(|(sign, _)| *sign == character)?;
    ranking.ships(*other).then_some(*other)
}

/// Fixed (format): the glyph every font keeps for a letter it does not have, drawn as a box.
const GLYPH_OF_NONE: u32 = 0;

/// The clusters of `layout` drawn as a box.
fn clusters_lacking(layout: &Layout<()>) -> impl Iterator<Item = Cluster<'_, ()>> {
    layout
        .lines()
        .flat_map(|line| line.runs())
        .flat_map(|run| run.clusters())
        .filter(|cluster| cluster.glyphs().any(|glyph| glyph.id == GLYPH_OF_NONE))
}

/// The character lacking in each cluster of `layout`, laid out from `shown`, drawn as a box.
fn letters_lacking(layout: &Layout<()>, shown: &str) -> impl Iterator<Item = char> {
    clusters_lacking(layout).filter_map(|cluster| {
        let run = cluster.run();
        let font = run.font();
        letter_lacking(
            shown.get(cluster.text_range())?,
            (font.data.data(), font.index),
        )
    })
}

/// The first character of `cluster` the font `index` of the file `data` lacks, those that draw
/// nothing apart: a letter may be there and its mark lack. The first of all when none is found.
fn letter_lacking(cluster: &str, (data, index): (&[u8], u32)) -> Option<char> {
    use skrifa::MetadataProvider as _;
    let first = cluster.chars().next()?;
    if cluster.len() == first.len_utf8() {
        return Some(first);
    }
    let Ok(face) = skrifa::FontRef::from_index(data, index) else {
        return Some(first);
    };
    let letters = face.charmap();
    cluster
        .chars()
        .find(|character| !draws_nothing(*character) && letters.map(*character).is_none())
        .or(Some(first))
}

/// Whether `character` only tells how its neighbours are drawn (joiners, marks of direction,
/// selectors of variant): a font may lack it, and no box is drawn for it.
fn draws_nothing(character: char) -> bool {
    matches!(
        character,
        '\u{200B}'..='\u{200F}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

/// The bounds of the cache of the glyphs in `values`: what makes it again when they change.
fn glyph_bounds(values: &TextValues) -> ((u32, u32, u32), (u32, u32, u32)) {
    (
        (
            values.cache_glyphs,
            values.cache_coverage_bytes,
            values.cache_growth,
        ),
        (
            values.cache_hinters,
            values.subpixel_steps,
            values.cache_regrets_share,
        ),
    )
}

/// An empty cache of the glyphs at the bounds of `values`. Off the images: it allocates them.
fn glyphs_of(values: &TextValues) -> Glyphs {
    let (glyphs, coverage) = (
        values.cache_glyphs as usize,
        values.cache_coverage_bytes as usize,
    );
    let growth = values.cache_growth as usize;
    Glyphs::new(
        (
            (glyphs, coverage),
            (
                glyphs.saturating_mul(growth),
                coverage.saturating_mul(growth),
            ),
        ),
        values.cache_hinters as usize,
        (
            values.subpixel_steps as usize,
            values.cache_regrets_share as usize,
        ),
    )
}

/// The family of the sans-serif drawn: `own` when a file gave it; else a shipped one when they come
/// before the system or when the system has none; else `own`.
fn sans_of(
    (fonts, ranking): (&mut FontContext, &mut Ranking),
    own: Option<&str>,
    given: bool,
) -> Option<String> {
    let before = ranking.before_system() && !given;
    match own {
        Some(own) if !before => Some(own.to_owned()),
        _ => ranking.sans(fonts).or_else(|| own.map(str::to_owned)),
    }
}

/// The first family the fonts of the system give for the generic family `generic`, if any.
fn system_family(fonts: &mut FontContext, generic: GenericFamily) -> Option<String> {
    let first = fonts.collection.generic_families(generic).next()?;
    fonts.collection.family_name(first).map(str::to_owned)
}

/// The monospace family the text takes: [`TextValues::mono_family`] when the system has it; else
/// the generic monospace of the interface of the system; else the first of
/// [`TextValues::mono_fallbacks`] the system has. None when the system has none of them.
fn monospace(fonts: &mut FontContext, values: &TextValues) -> Option<String> {
    let named = values.mono_family.as_str();
    if !named.is_empty() && fonts.collection.family_id(named).is_some() {
        return Some(named.to_owned());
    }
    system_family(fonts, GenericFamily::UiMonospace).or_else(|| {
        values
            .mono_families()
            .into_iter()
            .find(|family| fonts.collection.family_id(family).is_some())
            .map(str::to_owned)
    })
}

/// Reads the font at `path` into `fonts`: its family.
fn register(fonts: &mut FontContext, path: &Path) -> Result<String, TextError> {
    let failed = |reason: String| TextError {
        path: Some(path.to_owned()),
        reason,
    };
    let bytes = std::fs::read(path).map_err(|error| failed(error.to_string()))?;
    register_bytes(fonts, bytes).map_err(failed)
}

/// Reads the font whose file holds `bytes` into `fonts`: its family, or why it is not read.
fn register_bytes(fonts: &mut FontContext, bytes: Vec<u8>) -> Result<String, String> {
    skrifa::FontRef::from_index(&bytes, 0).map_err(|error| error.to_string())?;
    let families = fonts.collection.register_fonts(Blob::from(bytes), None);
    families
        .first()
        .and_then(|(id, _)| fonts.collection.family_name(*id))
        .map(str::to_owned)
        .ok_or_else(|| "no family of fonts in it".to_owned())
}

/// Paints the glyphs of `layout` from `x`, its first baseline on the line `baseline`, in `color`,
/// rasterized through `glyphs` and mixed by `light`.
fn paint(
    canvas: &mut Canvas,
    (layout, glyphs, light): (&Layout<()>, &mut Glyphs, &[u8; COVERAGE_LEVELS]),
    (x, baseline): (f32, i64),
    color: Pixel,
) {
    let first = layout
        .lines()
        .next()
        .map_or(0.0, |line| line.metrics().baseline);
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(run) = item else {
                continue;
            };
            let shaped = run.run();
            let font = shaped.font();
            let size = shaped.font_size().to_bits();
            let coords = shaped.normalized_coords();
            let digest = digest_coords(coords.iter().map(|coord| coord.to_bits()));
            for glyph in run.positioned_glyphs() {
                paint_glyph(
                    canvas,
                    (glyphs, light),
                    ((&font.data, font.index), glyph.id, size, digest),
                    coords.iter().map(|coord| coord.to_bits()),
                    (x + glyph.x, baseline + (glyph.y - first).round() as i64),
                    color,
                );
            }
        }
    }
}

/// Paints the glyph `glyph` of `font` (its data and its index), at the size whose bits are `size`
/// and the coordinates of variation `coords` (their bits, `digest` their digest), its origin at
/// `origin` across on the line `line`, in `color`: rasterized through `glyphs` on first use and
/// mixed by `light`.
fn paint_glyph(
    canvas: &mut Canvas,
    (glyphs, light): (&mut Glyphs, &[u8; COVERAGE_LEVELS]),
    (font, glyph, size, digest): ((&Blob<u8>, u32), u32, u32, u64),
    coords: impl Iterator<Item = i16>,
    (origin, line): (f32, i64),
    color: Pixel,
) {
    let left = origin.floor();
    // The quarter of a pixel the glyph starts at; its line on the grid of pixels.
    let steps = glyphs.steps();
    let step = (((origin - left) * steps as f32) as usize).min(steps - 1);
    let key = GlyphKey {
        font: font.0.id(),
        index: font.1,
        glyph,
        size,
        coords: digest,
        step: step as u8,
    };
    let Some((bitmap, coverage)) = glyphs.get(key, font, coords) else {
        return;
    };
    if bitmap.width == 0 {
        return;
    }
    blend(
        canvas,
        (
            left as i64 + i64::from(bitmap.left),
            line + i64::from(bitmap.top),
        ),
        bitmap.width as usize,
        coverage,
        color,
        light,
    );
}

/// How much of the text of `layout`, from the side `cut` keeps, fits `room` pixels, cluster by
/// cluster in the order of the text: where the part kept ends (or starts) in bytes, and its width.
fn keep_clusters(layout: &Layout<()>, room: f32, cut: Cut) -> (usize, f32) {
    let length = layout.text_len();
    let mut used = 0.0;
    match cut {
        Cut::End => {
            let mut kept = 0;
            let mut cluster = Cluster::from_byte_index(layout, 0);
            while let Some(current) = cluster {
                let advance = current.advance();
                if used + advance > room {
                    break;
                }
                used += advance;
                kept = current.text_range().end;
                cluster = current.next_logical();
            }
            (kept, used)
        }
        Cut::Start => {
            let mut kept = length;
            let last = length.saturating_sub(1);
            let mut cluster = Cluster::from_byte_index(layout, last);
            while let Some(current) = cluster {
                let advance = current.advance();
                if used + advance > room {
                    break;
                }
                used += advance;
                kept = current.text_range().start;
                cluster = current.previous_logical();
            }
            (kept, used)
        }
    }
}

/// The byte of the text of `layout` between two clusters nearest the point `x` pixels from its
/// start, the clusters walked in the order of the text.
fn nearest_cluster(layout: &Layout<()>, x: f32) -> usize {
    let mut reach = 0.0;
    let mut cluster = Cluster::from_byte_index(layout, 0);
    while let Some(current) = cluster {
        let advance = current.advance();
        // Past the middle of the cluster, the boundary after it is the nearer.
        if reach + advance * HALF > x {
            return current.text_range().start;
        }
        reach += advance;
        cluster = current.next_logical();
    }
    layout.text_len()
}

/// The byte of `text` whose line, laid out in `case` without the characters it leaves out, starts
/// at the byte `shown` of that line. A byte inside the capitals of one character (« ß » made
/// « SS ») gives that character when the end is cut (never a letter more than measured) and the
/// next when the start is.
fn source_index(text: &str, shown: usize, (case, cut): (Case, Cut)) -> usize {
    let mut reached = 0;
    for (at, character) in text.char_indices() {
        if reached >= shown {
            return at;
        }
        reached += match (left_out(character), case) {
            (true, _) => 0,
            (false, Case::AsWritten) => character.len_utf8(),
            (false, Case::Capitals) => character.to_uppercase().map(char::len_utf8).sum(),
        };
        if reached > shown && cut == Cut::End {
            return at;
        }
    }
    text.len()
}

/// Whether `character` is left out of a line: a control character, or a separator of lines or
/// of paragraphs, which would break the one line.
fn left_out(character: char) -> bool {
    character.is_control() || matches!(character, '\u{2028}' | '\u{2029}')
}

/// The place of `style` in [`STYLES`], which holds the styles in the order they are declared:
/// its rank.
const fn place(style: Style) -> usize {
    style.rank()
}

// Each look of [`STYLES`] is at the place of its style, checked when the program is built.
const _: () = {
    let mut at = 0;
    while at < STYLES.len() {
        assert!(
            STYLES[at].style.rank() == at,
            "STYLES lists the styles in the order they are declared"
        );
        at += 1;
    }
};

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

/// Fixed (format): the weights of blue, green and red to the eye, in 256ths (their sum).
const LIGHTNESS_WEIGHTS: [u32; 3] = [19, 183, 54];

/// Fixed (format): the shift that divides by the sum of [`LIGHTNESS_WEIGHTS`], 256.
const LIGHTNESS_SHIFT: u32 = 8;

/// The lightness of `pixel`, 0 to 255, by the weights of the channels to the eye.
#[inline]
fn lightness(pixel: Pixel) -> u32 {
    let [blue, green, red] = LIGHTNESS_WEIGHTS;
    (u32::from(pixel[0]) * blue + u32::from(pixel[1]) * green + u32::from(pixel[2]) * red)
        >> LIGHTNESS_SHIFT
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
    let color_lightness = lightness(color);
    for (row, line) in (0..).zip(coverage.chunks_exact(width)) {
        // The part of the row of the glyph inside the clip of the canvas.
        let Some((left, pixels)) = canvas.span_mut(y + row, x, wide) else {
            continue;
        };
        let first = usize::try_from(left - x).unwrap_or(0);
        for (pixel, cover) in pixels.iter_mut().zip(line.get(first..).unwrap_or_default()) {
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
mod test_font;
#[cfg(test)]
mod tests;

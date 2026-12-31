//! Declarable labels: a short name kept in place, the color space of a color and the unit
//! of a quantity of light. Labels only: no conversion is computed here.

use core::fmt;

use crate::error::BaseError;
use crate::text::display_written;

/// Fixed (structure): the most bytes of a `NameKey`, which keeps its text in place with a
/// byte of length: 32 bytes in all.
pub const NAME_KEY_MAX_BYTES: usize = 31;
// The length of a key is kept in a byte: the most bytes fit one.
const _: () = assert!(NAME_KEY_MAX_BYTES <= u8::MAX as usize);

/// Fixed (format): the prefix of the text of a color space a project declares,
/// `named:<key>`.
const NAMED_PREFIX: &str = "named:";

/// Fixed (format): the longest text of a color space, the prefix and the longest key.
pub const COLOR_SPACE_TEXT_BYTES: usize = NAMED_PREFIX.len() + NAME_KEY_MAX_BYTES;

/// Fixed (format): the form named by `base.text_invalid` when a color space cannot be read.
const COLOR_SPACE_TEXT_FORM: &str = "a color space: `srgb`, `linear_srgb`, `display_p3`, `linear_display_p3`, `rec2020_linear`, `rec2100_pq`, `rec2100_hlg`, `acescg`, `aces2065_1`, `cie_xyz_d65`, or `named:<name>`";
/// Fixed (format): the form named when a unit of light cannot be read.
const PHOTOMETRIC_UNIT_TEXT_FORM: &str = "a unit of light: `lm`, `cd`, `lx`, `nit` or `ev100`";

/// A short name kept in place, 32 bytes, copiable, without allocation: one segment of a
/// name of the engine, `[a-z][a-z0-9_]*`, from 1 to 31 bytes. Its text form is the text
/// itself. A longer name, or one outside the grammar, is refused (`base.name_key_invalid`),
/// never truncated.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct NameKey {
    len: u8,
    bytes: [u8; NAME_KEY_MAX_BYTES],
}

impl NameKey {
    /// The key of `text`, checked against the grammar. Usable in a constant: a key known
    /// when compiling is checked then, and needs no fallback.
    pub const fn new(text: &str) -> Result<Self, BaseError> {
        let source = text.as_bytes();
        // The length first: a text too long is refused without being scanned.
        if source.len() > NAME_KEY_MAX_BYTES {
            return Err(BaseError::NameKeyInvalid);
        }
        if !is_name_segment_bytes(source) {
            return Err(BaseError::NameKeyInvalid);
        }
        let mut bytes = [0u8; NAME_KEY_MAX_BYTES];
        let mut at = 0;
        while at < source.len() {
            bytes[at] = source[at];
            at += 1;
        }
        // At most `NAME_KEY_MAX_BYTES`, checked above: the length fits a byte (checked when
        // compiling, by the constant).
        let len = source.len() as u8;
        Ok(Self { len, bytes })
    }

    /// The text of the key. Constant: the fingerprint of a shape reads it at compile time.
    pub const fn as_str(&self) -> &str {
        // At most 31 by `new`: the split holds. Widening cast: exact.
        let (used, _) = self.bytes.as_slice().split_at(self.len as usize);
        // Always ASCII, checked by `new`: the empty fallback is never taken.
        match core::str::from_utf8(used) {
            Ok(text) => text,
            Err(_) => "",
        }
    }

    /// The `NAME_KEY_MAX_BYTES` bytes of the key in place, zeros after its text: two keys are
    /// equal exactly when their bytes are, a name never holding a zero byte.
    pub const fn padded_bytes(&self) -> [u8; NAME_KEY_MAX_BYTES] {
        self.bytes
    }
}

/// Fixed (format): the longest name of the engine made of segments joined by dots (a
/// setting, a command, `domain.path`), in bytes: the grammar of the commands
/// (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3).
pub const NAME_MAX_BYTES: usize = 64;

/// Whether `text` is one segment of a name of the engine, `[a-z][a-z0-9_]*`: the one place
/// of that rule, for the keys of names, the error codes and the names of the reflection.
pub const fn is_name_segment(text: &str) -> bool {
    is_name_segment_bytes(text.as_bytes())
}

/// Fixed (format): why the name of a module is refused, the rule `is_name_segment` holds it to:
/// the one text of that refusal, for the registry of the world and the macros that declare a
/// module.
pub const MODULE_NAME_RULE: &str = "the name of a module is one segment `[a-z][a-z0-9_]*`";

/// Whether two texts are the same, byte for byte, in a constant: the one constant comparison
/// of texts of the engine (the labels here, the units of the reflection).
pub const fn same_text(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut at = 0;
    while at < a.len() {
        if a[at] != b[at] {
            return false;
        }
        at += 1;
    }
    true
}

/// Fixed (math): how far back a swap of two neighbours reaches, in bytes.
const SWAP_REACH: usize = 2;

/// Fixed (math): the rows `name_distance` keeps: the one two bytes back (the reach of a swap),
/// the one before, the one written.
const DISTANCE_ROWS: usize = SWAP_REACH + 1;

/// The edits of one byte that turn the name `typed` into the name `known` (insertion,
/// removal, replacement, swap of two neighbours, each 1, a byte edited once), when at most
/// `limit`; `None` past it. The one distance between two names of the engine, for the
/// suggestions of the commands and of the settings. Three rows on the stack, along `known`:
/// a known name is `NAME_MAX_BYTES` at most, and a longer one is never near; `typed` may be
/// of any length. The names of the engine are ASCII: a byte that is not counts as its bytes.
pub fn name_distance(typed: &[u8], known: &[u8], limit: usize) -> Option<usize> {
    const ROW: usize = NAME_MAX_BYTES + 1;
    if known.len() >= ROW || typed.len().abs_diff(known.len()) > limit {
        return None;
    }
    let mut rows = [[0_usize; ROW]; DISTANCE_ROWS];
    let [first, second, third] = &mut rows;
    // The rows are reached through references, which turn without moving a cell.
    let (mut before, mut previous, mut current) = (first, second, third);
    for (at, cell) in previous.iter_mut().enumerate().take(known.len() + 1) {
        *cell = at;
    }
    for i in 1..=typed.len() {
        current[0] = i;
        let mut row_best = current[0];
        for j in 1..=known.len() {
            let cost = usize::from(typed[i - 1] != known[j - 1]);
            let mut cell = (previous[j] + 1)
                .min(current[j - 1] + 1)
                .min(previous[j - 1] + cost);
            if i >= SWAP_REACH
                && j >= SWAP_REACH
                && typed[i - 1] == known[j - SWAP_REACH]
                && typed[i - SWAP_REACH] == known[j - 1]
            {
                cell = cell.min(before[j - SWAP_REACH] + 1);
            }
            current[j] = cell;
            row_best = row_best.min(cell);
        }
        if row_best > limit {
            return None;
        }
        // The rows turn, their references only. The row that was two back becomes the next
        // one, every cell of which the next byte writes before reading it.
        core::mem::swap(&mut before, &mut previous);
        core::mem::swap(&mut previous, &mut current);
    }
    let distance = previous[known.len()];
    (distance <= limit).then_some(distance)
}

/// Fixed (format): the fewest segments of a name of the engine joined by dots, its domain
/// and one more (`memory.pool_full`, `scene.diff.window`).
pub const DOTTED_NAME_MIN_SEGMENTS: usize = 2;

/// Whether `text` is a name of the engine made of segments joined by single dots, each
/// `[a-z][a-z0-9_]*`, at least `DOTTED_NAME_MIN_SEGMENTS` of them: the grammar of an error
/// code and of the key of a build setting, in one place. The length is not checked here:
/// the key of a build setting adds `NAME_MAX_BYTES` on its own, and an error code has no
/// bound on its length.
pub const fn is_dotted_name(text: &str) -> bool {
    let mut rest = text.as_bytes();
    let mut segments = 0;
    loop {
        // The next segment: up to the next dot, or to the end.
        let mut end = 0;
        while end < rest.len() && rest[end] != b'.' {
            end += 1;
        }
        let (segment, after) = rest.split_at(end);
        if !is_name_segment_bytes(segment) {
            return false;
        }
        segments += 1;
        match after {
            [] => return segments >= DOTTED_NAME_MIN_SEGMENTS,
            [_dot, next @ ..] => rest = next,
        }
    }
}

/// `is_name_segment`, on bytes.
pub(crate) const fn is_name_segment_bytes(bytes: &[u8]) -> bool {
    let [first, rest @ ..] = bytes else {
        return false;
    };
    if !first.is_ascii_lowercase() {
        return false;
    }
    let mut at = 0;
    while at < rest.len() {
        let byte = rest[at];
        if !(byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_') {
            return false;
        }
        at += 1;
    }
    true
}

impl fmt::Display for NameKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for NameKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NameKey({})", self.as_str())
    }
}

/// A color space: a label, without computation. A color without its space is ambiguous;
/// a field of a component declares it, the document writes it, the editor shows it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ColorSpace {
    /// sRGB primaries and white, sRGB transfer curve.
    Srgb,
    /// sRGB primaries and white, linear.
    LinearSrgb,
    /// Display P3: P3 primaries, D65 white, sRGB transfer curve.
    DisplayP3,
    /// Display P3 primaries and white, linear.
    LinearDisplayP3,
    /// Rec. 2020 primaries, D65 white, linear.
    Rec2020Linear,
    /// Rec. 2100 with the perceptual quantizer curve.
    Rec2100Pq,
    /// Rec. 2100 with the hybrid log-gamma curve.
    Rec2100Hlg,
    /// ACEScg: AP1 primaries, ACES white, linear.
    AcesCg,
    /// ACES 2065-1: AP0 primaries, ACES white, linear.
    Aces20651,
    /// CIE XYZ, D65 white.
    CieXyzD65,
    /// A space a project declares (a color management configuration).
    Named(NameKey),
}

/// A point of the CIE 1931 chromaticity diagram.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Chromaticity {
    /// `x`.
    pub x: f64,
    /// `y`.
    pub y: f64,
}

/// A transfer curve, named: the only name of the curves in the engine, the label a
/// `ColorSpace` carries. The curves themselves are computed by the maths of the engine,
/// which re-export this type and give it its computations (`TransferMath` in their
/// module of colors); none of them is computed here.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TransferCurve {
    /// Linear light.
    Linear,
    /// The sRGB curve.
    Srgb,
    /// The perceptual quantizer (SMPTE ST 2084).
    Pq,
    /// Hybrid log-gamma (ARIB STD-B67).
    Hlg,
}

/// What a known color space carries as data: its primaries, its white and its transfer
/// curve, from the published standards.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ColorSpaceData {
    /// The red primary.
    pub red: Chromaticity,
    /// The green primary.
    pub green: Chromaticity,
    /// The blue primary.
    pub blue: Chromaticity,
    /// The white point.
    pub white: Chromaticity,
    /// The transfer curve.
    pub transfer: TransferCurve,
}

/// A chromaticity, briefly.
const fn xy(x: f64, y: f64) -> Chromaticity {
    Chromaticity { x, y }
}

/// Fixed (standard): the white of daylight at 6504 K, D65 of the CIE (ITU-R BT.709,
/// BT.2020).
const WHITE_D65: Chromaticity = xy(0.3127, 0.3290);
/// Fixed (standard): the white of ACES (SMPTE ST 2065-1).
const WHITE_ACES: Chromaticity = xy(0.32168, 0.33767);
/// Fixed (standard): the primaries of ITU-R BT.709, which sRGB shares.
const PRIMARIES_BT709: [Chromaticity; 3] = [xy(0.640, 0.330), xy(0.300, 0.600), xy(0.150, 0.060)];
/// Fixed (standard): the primaries of P3 (SMPTE EG 432-1).
const PRIMARIES_P3: [Chromaticity; 3] = [xy(0.680, 0.320), xy(0.265, 0.690), xy(0.150, 0.060)];
/// Fixed (standard): the primaries of ITU-R BT.2020, which BT.2100 shares.
const PRIMARIES_BT2020: [Chromaticity; 3] = [xy(0.708, 0.292), xy(0.170, 0.797), xy(0.131, 0.046)];
/// Fixed (standard): the AP1 primaries of ACEScg, the working space of the Academy for
/// rendering and compositing (Academy S-2014-004).
const PRIMARIES_AP1: [Chromaticity; 3] = [xy(0.713, 0.293), xy(0.165, 0.830), xy(0.128, 0.044)];
/// Fixed (standard): the AP0 primaries of ACES 2065-1 (SMPTE ST 2065-1).
const PRIMARIES_AP0: [Chromaticity; 3] = [xy(0.7347, 0.2653), xy(0.0, 1.0), xy(0.0001, -0.0770)];
/// Fixed (standard): the axes of CIE XYZ, as chromaticities.
const PRIMARIES_XYZ: [Chromaticity; 3] = [xy(1.0, 0.0), xy(0.0, 1.0), xy(0.0, 0.0)];

impl ColorSpace {
    /// Fixed (structure): every known space, in the order of their text forms.
    pub const KNOWN: [ColorSpace; 10] = [
        Self::Srgb,
        Self::LinearSrgb,
        Self::DisplayP3,
        Self::LinearDisplayP3,
        Self::Rec2020Linear,
        Self::Rec2100Pq,
        Self::Rec2100Hlg,
        Self::AcesCg,
        Self::Aces20651,
        Self::CieXyzD65,
    ];

    /// The text form of a known space; `None` for a named one, whose text is
    /// `named:<key>`.
    pub const fn known_text(self) -> Option<&'static str> {
        Some(match self {
            Self::Srgb => "srgb",
            Self::LinearSrgb => "linear_srgb",
            Self::DisplayP3 => "display_p3",
            Self::LinearDisplayP3 => "linear_display_p3",
            Self::Rec2020Linear => "rec2020_linear",
            Self::Rec2100Pq => "rec2100_pq",
            Self::Rec2100Hlg => "rec2100_hlg",
            Self::AcesCg => "acescg",
            Self::Aces20651 => "aces2065_1",
            Self::CieXyzD65 => "cie_xyz_d65",
            Self::Named(_) => return None,
        })
    }

    /// The primaries, white and transfer curve of a known space; `None` for a named one,
    /// which its configuration describes.
    pub const fn data(self) -> Option<ColorSpaceData> {
        let (primaries, white, transfer) = match self {
            Self::Srgb => (PRIMARIES_BT709, WHITE_D65, TransferCurve::Srgb),
            Self::LinearSrgb => (PRIMARIES_BT709, WHITE_D65, TransferCurve::Linear),
            Self::DisplayP3 => (PRIMARIES_P3, WHITE_D65, TransferCurve::Srgb),
            Self::LinearDisplayP3 => (PRIMARIES_P3, WHITE_D65, TransferCurve::Linear),
            Self::Rec2020Linear => (PRIMARIES_BT2020, WHITE_D65, TransferCurve::Linear),
            Self::Rec2100Pq => (PRIMARIES_BT2020, WHITE_D65, TransferCurve::Pq),
            Self::Rec2100Hlg => (PRIMARIES_BT2020, WHITE_D65, TransferCurve::Hlg),
            Self::AcesCg => (PRIMARIES_AP1, WHITE_ACES, TransferCurve::Linear),
            Self::Aces20651 => (PRIMARIES_AP0, WHITE_ACES, TransferCurve::Linear),
            Self::CieXyzD65 => (PRIMARIES_XYZ, WHITE_D65, TransferCurve::Linear),
            Self::Named(_) => return None,
        };
        let [red, green, blue] = primaries;
        Some(ColorSpaceData {
            red,
            green,
            blue,
            white,
            transfer,
        })
    }

    /// Writes the text form at the start of `out`; returns its length in bytes.
    pub fn write_text(self, out: &mut [u8; COLOR_SPACE_TEXT_BYTES]) -> usize {
        let (prefix, text) = match &self {
            Self::Named(key) => (NAMED_PREFIX, key.as_str()),
            // Every other space has a known text.
            known => ("", known.known_text().unwrap_or_default()),
        };
        let end = prefix.len() + text.len();
        out[..prefix.len()].copy_from_slice(prefix.as_bytes());
        out[prefix.len()..end].copy_from_slice(text.as_bytes());
        end
    }

    /// Reads the text form; an unknown form is refused. Constant: the derivation of the
    /// reflection reads the space of a field at compile time.
    pub const fn parse(text: &str) -> Result<Self, BaseError> {
        let invalid = BaseError::TextInvalid {
            expected: COLOR_SPACE_TEXT_FORM,
        };
        let bytes = text.as_bytes();
        if bytes.len() >= NAMED_PREFIX.len() {
            let (prefix, key) = bytes.split_at(NAMED_PREFIX.len());
            if same_text(prefix, NAMED_PREFIX.as_bytes()) {
                return match core::str::from_utf8(key) {
                    Ok(key) => match NameKey::new(key) {
                        Ok(key) => Ok(Self::Named(key)),
                        Err(_) => Err(invalid),
                    },
                    Err(_) => Err(invalid),
                };
            }
        }
        let mut at = 0;
        while at < Self::KNOWN.len() {
            let space = Self::KNOWN[at];
            if let Some(known) = space.known_text()
                && same_text(known.as_bytes(), bytes)
            {
                return Ok(space);
            }
            at += 1;
        }
        Err(invalid)
    }
}

impl fmt::Display for ColorSpace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        display_written(f, |out| self.write_text(out))
    }
}

/// The unit of a quantity of light: a label. Nothing is converted in silence: a field in
/// `lm` that receives `cd` is refused with both units.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PhotometricUnit {
    /// Luminous flux, in lumens: `lm`.
    LuminousFlux,
    /// Luminous intensity, in candelas: `cd`.
    LuminousIntensity,
    /// Illuminance, in lux: `lx`.
    Illuminance,
    /// Luminance, in candelas per square metre: `nit`.
    Luminance,
    /// Exposure value at ISO 100: `ev100`.
    Exposure,
}

crate::define_choice_table!(PhotometricUnit {
    LuminousFlux,
    LuminousIntensity,
    Illuminance,
    Luminance,
    Exposure
} read);

impl PhotometricUnit {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LuminousFlux => "lm",
            Self::LuminousIntensity => "cd",
            Self::Illuminance => "lx",
            Self::Luminance => "nit",
            Self::Exposure => "ev100",
        }
    }

    /// Reads the text form; an unknown unit is refused. Constant: the derivation of the
    /// reflection reads the unit of a field at compile time.
    pub const fn parse(text: &str) -> Result<Self, BaseError> {
        let mut at = 0;
        while at < Self::ALL.len() {
            if same_text(Self::ALL[at].as_str().as_bytes(), text.as_bytes()) {
                return Ok(Self::ALL[at]);
            }
            at += 1;
        }
        Err(BaseError::TextInvalid {
            expected: PHOTOMETRIC_UNIT_TEXT_FORM,
        })
    }
}

impl fmt::Display for PhotometricUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HasErrorCode;
    use crate::error::codes;
    use crate::test_support::Outcome;
    use crate::test_support::check_keyword_list;

    #[test]
    fn name_distance_counts_a_swap_once() {
        assert_eq!(name_distance(b"shadow", b"shadow", 2), Some(0));
        assert_eq!(name_distance(b"shadwo", b"shadow", 2), Some(1));
        assert_eq!(name_distance(b"shado", b"shadow", 2), Some(1));
        assert_eq!(name_distance(b"shxdwo", b"shadow", 2), Some(2));
        assert_eq!(name_distance(b"light", b"shadow", 2), None);
        assert_eq!(name_distance(b"", b"ab", 2), Some(2));
        // A byte is edited once: `ca` is not `ac` swapped then a `b` put between them.
        assert_eq!(name_distance(b"abc", b"ca", usize::MAX), Some(3));
        // A known name past the longest name is never near; a typed one may be long.
        let long = [b'a'; NAME_MAX_BYTES + 1];
        assert_eq!(name_distance(b"a", &long, usize::MAX), None);
        assert_eq!(
            name_distance(&long, &long[..NAME_MAX_BYTES], usize::MAX),
            Some(1)
        );
    }

    #[test]
    fn name_key_grammar_and_bounds() -> Outcome {
        let longest = "a".repeat(NAME_KEY_MAX_BYTES);
        for good in ["a", "a_1", "studio_log", "x9", longest.as_str()] {
            let key = NameKey::new(good)?;
            assert_eq!(key.as_str(), good);
            assert_eq!(key.to_string(), good);
        }
        let too_long = "a".repeat(NAME_KEY_MAX_BYTES + 1);
        for bad in [
            "",
            "Abc",
            "aBc",
            "a.b",
            "1ab",
            "_a",
            "a-b",
            "a b",
            "é",
            too_long.as_str(),
        ] {
            assert_eq!(NameKey::new(bad), Err(BaseError::NameKeyInvalid), "{bad}");
            assert_eq!(
                NameKey::new(bad).map_err(|error| error.code()),
                Err(codes::NAME_KEY_INVALID)
            );
        }
        assert_eq!(size_of::<NameKey>(), 32);
        // The rule alone, and the text of a key in a constant.
        for segment in ["a", "a_1", "x9"] {
            assert!(is_name_segment(segment), "{segment}");
        }
        for refused in ["", "A", "1a", "_a", "a.b", "a-b", "é"] {
            assert!(!is_name_segment(refused), "{refused}");
        }
        // Compiles only while `as_str` is constant.
        const fn text_len(key: &NameKey) -> usize {
            key.as_str().len()
        }
        assert_eq!(text_len(&NameKey::new("studio_log")?), "studio_log".len());
        Ok(())
    }

    #[test]
    fn name_keys_are_equal_exactly_when_their_bytes_are() -> Outcome {
        // The same text, a prefix of it, another text of the same length, the longest key.
        let longest = "a".repeat(NAME_KEY_MAX_BYTES);
        let texts = ["studio", "studio_log", "stud", "studia", longest.as_str()];
        for left in texts {
            for right in texts {
                let (left, right) = (NameKey::new(left)?, NameKey::new(right)?);
                assert_eq!(left == right, left.padded_bytes() == right.padded_bytes());
            }
        }
        Ok(())
    }

    #[test]
    fn color_space_and_units_text_stable() -> Outcome {
        let texts: Vec<String> = ColorSpace::KNOWN.iter().map(ToString::to_string).collect();
        assert_eq!(
            texts,
            [
                "srgb",
                "linear_srgb",
                "display_p3",
                "linear_display_p3",
                "rec2020_linear",
                "rec2100_pq",
                "rec2100_hlg",
                "acescg",
                "aces2065_1",
                "cie_xyz_d65"
            ]
        );
        for space in ColorSpace::KNOWN {
            assert_eq!(ColorSpace::parse(&space.to_string()), Ok(space));
            assert!(space.data().is_some(), "{space}");
        }
        let named = ColorSpace::Named(NameKey::new("studio_log")?);
        assert_eq!(named.to_string(), "named:studio_log");
        assert_eq!(ColorSpace::parse("named:studio_log"), Ok(named));
        assert_eq!(named.data(), None);
        let longest = ColorSpace::Named(NameKey::new(&"z".repeat(NAME_KEY_MAX_BYTES))?);
        assert_eq!(ColorSpace::parse(&longest.to_string()), Ok(longest));
        // A declared name never shadows a known space.
        let shadow = ColorSpace::Named(NameKey::new("srgb")?);
        assert_eq!(ColorSpace::parse(&shadow.to_string()), Ok(shadow));
        for bad in [
            "",
            "SRGB",
            "srgb2",
            "named:",
            "named:Bad",
            "named",
            "linear-srgb",
        ] {
            assert_eq!(
                ColorSpace::parse(bad).map_err(|error| error.code()),
                Err(codes::TEXT_INVALID),
                "{bad}"
            );
        }
        let srgb = ColorSpace::Srgb.data().ok_or("sRGB has its data")?;
        assert_eq!(
            (srgb.white, srgb.transfer),
            (WHITE_D65, TransferCurve::Srgb)
        );

        let units: Vec<&str> = PhotometricUnit::ALL
            .iter()
            .map(|unit| unit.as_str())
            .collect();
        assert_eq!(units, ["lm", "cd", "lx", "nit", "ev100"]);
        for unit in PhotometricUnit::ALL {
            assert_eq!(PhotometricUnit::parse(unit.as_str()), Ok(unit));
        }
        for bad in ["", "lumen", "LM", "ev"] {
            assert_eq!(
                PhotometricUnit::parse(bad).map_err(|error| error.code()),
                Err(codes::TEXT_INVALID),
                "{bad}"
            );
        }
        Ok(())
    }

    #[test]
    fn label_lists_are_whole() -> Outcome {
        check_keyword_list(
            ColorSpace::Srgb,
            &ColorSpace::KNOWN,
            |space| match space {
                ColorSpace::Srgb => Some(ColorSpace::LinearSrgb),
                ColorSpace::LinearSrgb => Some(ColorSpace::DisplayP3),
                ColorSpace::DisplayP3 => Some(ColorSpace::LinearDisplayP3),
                ColorSpace::LinearDisplayP3 => Some(ColorSpace::Rec2020Linear),
                ColorSpace::Rec2020Linear => Some(ColorSpace::Rec2100Pq),
                ColorSpace::Rec2100Pq => Some(ColorSpace::Rec2100Hlg),
                ColorSpace::Rec2100Hlg => Some(ColorSpace::AcesCg),
                ColorSpace::AcesCg => Some(ColorSpace::Aces20651),
                ColorSpace::Aces20651 => Some(ColorSpace::CieXyzD65),
                ColorSpace::CieXyzD65 => None,
                // Not in the list of known spaces: never in the chain.
                ColorSpace::Named(_) => None,
            },
            |space| space.known_text().unwrap_or_default(),
            ColorSpace::parse("unknown_space"),
        )?;
        check_keyword_list(
            PhotometricUnit::LuminousFlux,
            &PhotometricUnit::ALL,
            |unit| match unit {
                PhotometricUnit::LuminousFlux => Some(PhotometricUnit::LuminousIntensity),
                PhotometricUnit::LuminousIntensity => Some(PhotometricUnit::Illuminance),
                PhotometricUnit::Illuminance => Some(PhotometricUnit::Luminance),
                PhotometricUnit::Luminance => Some(PhotometricUnit::Exposure),
                PhotometricUnit::Exposure => None,
            },
            PhotometricUnit::as_str,
            PhotometricUnit::parse("lumen"),
        )
    }
}

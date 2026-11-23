//! The closed list of units a field declares (`#[reflect(unit = "…")]`): a label read by the
//! schemas, the settings, the editor and the shape check. Nothing is converted here.

use core::fmt;

use t3dd_base::{PhotometricUnit, is_name_segment};

/// The unit of a quantity. The list is closed: the derivation refuses any other text. A
/// count of named things is `Count`, written `count(<noun>)` (`count(workers)`), its noun in
/// `[a-z][a-z0-9_]*` (`Unit::count` checks it, and a descriptor refuses another text at
/// compile time): a word alone that is not a unit of the list (`metre`) is refused, never
/// taken for a count. A quantity without unit says so with `None` (text `none`), so that a
/// forgotten unit and a unitless one are told apart.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Unit {
    /// No unit, declared: `none`.
    None,
    /// `m`.
    Meter,
    /// `mm`.
    Millimeter,
    /// `cm`.
    Centimeter,
    /// `km`.
    Kilometer,
    /// `m2`.
    SquareMeter,
    /// `m3`.
    CubicMeter,
    /// `s`.
    Second,
    /// `ms`.
    Millisecond,
    /// `us`.
    Microsecond,
    /// `ns`.
    Nanosecond,
    /// `Hz`.
    Hertz,
    /// `rad`.
    Radian,
    /// `deg`.
    Degree,
    /// `m/s`.
    MeterPerSecond,
    /// `m/s2`.
    MeterPerSecondSquared,
    /// `rad/s`.
    RadianPerSecond,
    /// `deg/s`.
    DegreePerSecond,
    /// `kg`.
    Kilogram,
    /// `kg/m3`.
    KilogramPerCubicMeter,
    /// `N`.
    Newton,
    /// `N.m`.
    NewtonMeter,
    /// `Pa`.
    Pascal,
    /// `K`, a temperature, also that of a color.
    Kelvin,
    /// `px`.
    Pixel,
    /// `bytes`.
    Byte,
    /// `ratio`: a part of a whole, 1 being the whole.
    Ratio,
    /// `percent`.
    Percent,
    /// `ticks`: steps of the simulation.
    Tick,
    /// `frames`: images.
    Frame,
    /// A unit of light, the label of `t3dd_base`: `lm`, `cd`, `lx`, `nit`, `ev100`.
    Light(PhotometricUnit),
    /// `dB`.
    Decibel,
    /// `dBTP`: decibels of true peak.
    DecibelTruePeak,
    /// `LKFS`: loudness.
    Lkfs,
    /// `samples`: audio samples.
    Sample,
    /// A count of named things: its text, `count(<noun>)`, the noun in `[a-z][a-z0-9_]*`.
    Count(&'static str),
}

impl Unit {
    /// Every unit but the counts and the units of light, in a fixed order; the units of
    /// light follow from `PhotometricUnit::ALL`.
    pub const FIXED: [Unit; 34] = [
        Self::None,
        Self::Meter,
        Self::Millimeter,
        Self::Centimeter,
        Self::Kilometer,
        Self::SquareMeter,
        Self::CubicMeter,
        Self::Second,
        Self::Millisecond,
        Self::Microsecond,
        Self::Nanosecond,
        Self::Hertz,
        Self::Radian,
        Self::Degree,
        Self::MeterPerSecond,
        Self::MeterPerSecondSquared,
        Self::RadianPerSecond,
        Self::DegreePerSecond,
        Self::Kilogram,
        Self::KilogramPerCubicMeter,
        Self::Newton,
        Self::NewtonMeter,
        Self::Pascal,
        Self::Kelvin,
        Self::Pixel,
        Self::Byte,
        Self::Ratio,
        Self::Percent,
        Self::Tick,
        Self::Frame,
        Self::Decibel,
        Self::DecibelTruePeak,
        Self::Lkfs,
        Self::Sample,
    ];

    /// The text form, the one `#[reflect(unit = "…")]` takes.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Meter => "m",
            Self::Millimeter => "mm",
            Self::Centimeter => "cm",
            Self::Kilometer => "km",
            Self::SquareMeter => "m2",
            Self::CubicMeter => "m3",
            Self::Second => "s",
            Self::Millisecond => "ms",
            Self::Microsecond => "us",
            Self::Nanosecond => "ns",
            Self::Hertz => "Hz",
            Self::Radian => "rad",
            Self::Degree => "deg",
            Self::MeterPerSecond => "m/s",
            Self::MeterPerSecondSquared => "m/s2",
            Self::RadianPerSecond => "rad/s",
            Self::DegreePerSecond => "deg/s",
            Self::Kilogram => "kg",
            Self::KilogramPerCubicMeter => "kg/m3",
            Self::Newton => "N",
            Self::NewtonMeter => "N.m",
            Self::Pascal => "Pa",
            Self::Kelvin => "K",
            Self::Pixel => "px",
            Self::Byte => "bytes",
            Self::Ratio => "ratio",
            Self::Percent => "percent",
            Self::Tick => "ticks",
            Self::Frame => "frames",
            Self::Light(unit) => unit.as_str(),
            Self::Decibel => "dB",
            Self::DecibelTruePeak => "dBTP",
            Self::Lkfs => "LKFS",
            Self::Sample => "samples",
            Self::Count(text) => text,
        }
    }

    /// Reads a unit from its text: a unit of the list, a unit of light, or a count,
    /// `count(<noun>)`. `None` for any other text: a word alone is not a count. Takes a
    /// `'static` text, since a count keeps it. Constant: the derivation reads the unit of a
    /// field at compile time, and refuses there a text outside the list.
    pub const fn from_text(text: &'static str) -> Option<Unit> {
        let wanted = text.as_bytes();
        let mut at = 0;
        while at < Self::FIXED.len() {
            if same_bytes(Self::FIXED[at].as_str().as_bytes(), wanted) {
                return Some(Self::FIXED[at]);
            }
            at += 1;
        }
        let mut at = 0;
        while at < PhotometricUnit::ALL.len() {
            if same_bytes(PhotometricUnit::ALL[at].as_str().as_bytes(), wanted) {
                return Some(Self::Light(PhotometricUnit::ALL[at]));
            }
            at += 1;
        }
        Self::count(text)
    }

    /// The count of the text `count(<noun>)`; `None` for any other text, or a noun outside
    /// `[a-z][a-z0-9_]*`.
    pub const fn count(text: &'static str) -> Option<Unit> {
        let bytes = text.as_bytes();
        // The opening, one byte of noun at least, the closing.
        if bytes.len() < COUNT_OPEN.len() + 2 {
            return None;
        }
        let (open, rest) = bytes.split_at(COUNT_OPEN.len());
        let (noun, close) = rest.split_at(rest.len() - 1);
        if !same_bytes(open, COUNT_OPEN) || close[0] != COUNT_CLOSE {
            return None;
        }
        match core::str::from_utf8(noun) {
            Ok(noun) if is_name_segment(noun) => Some(Self::Count(text)),
            _ => None,
        }
    }

    /// The noun of a count (`workers` for `count(workers)`); `None` for any other unit.
    pub fn noun(self) -> Option<&'static str> {
        match self {
            Self::Count(text) => text
                .strip_prefix("count(")
                .and_then(|rest| rest.strip_suffix(')')),
            _ => None,
        }
    }

    /// Whether the unit reads back as itself from its text: always, but for a count whose
    /// text is not `count(<noun>)`.
    pub const fn is_valid(self) -> bool {
        match self {
            Self::Count(text) => Self::count(text).is_some(),
            _ => true,
        }
    }
}

/// What opens the text of a count: `count(`.
const COUNT_OPEN: &[u8] = b"count(";
/// What closes it.
const COUNT_CLOSE: u8 = b')';

/// Whether two texts are the same, at compile time.
pub(crate) const fn same_bytes(a: &[u8], b: &[u8]) -> bool {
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

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_texts_round_trip() {
        for unit in Unit::FIXED {
            assert_eq!(Unit::from_text(unit.as_str()), Some(unit), "{unit}");
        }
        for light in PhotometricUnit::ALL {
            assert_eq!(
                Unit::from_text(light.as_str()),
                Some(Unit::Light(light)),
                "{light}"
            );
        }
        // No two units share a text.
        let mut texts: Vec<&str> = Unit::FIXED.iter().map(|unit| unit.as_str()).collect();
        texts.extend(PhotometricUnit::ALL.iter().map(|unit| unit.as_str()));
        let count = texts.len();
        texts.sort_unstable();
        texts.dedup();
        assert_eq!(texts.len(), count);

        // A count is written `count(<noun>)`, and reads back as itself.
        let workers = Unit::from_text("count(workers)");
        assert_eq!(workers, Some(Unit::Count("count(workers)")));
        assert_eq!(workers.map(Unit::as_str), Some("count(workers)"));
        assert_eq!(workers.and_then(Unit::noun), Some("workers"));
        assert_eq!(
            Unit::count("count(cascades)"),
            Some(Unit::Count("count(cascades)"))
        );
        // A word alone that is not a unit is refused, never a count: `metre` is a mistake.
        for refused in [
            "",
            "metre",
            "workers",
            "Workers",
            "m/h",
            "1x",
            "count()",
            "count(Workers)",
            "count(m/s)",
            "count(workers",
            "counts(workers)",
            "light years",
        ] {
            assert_eq!(Unit::from_text(refused), None, "{refused}");
            assert!(!Unit::Count(refused).is_valid(), "{refused}");
        }
        // The count of a unit's own word is a count, and never that unit.
        assert_eq!(Unit::from_text("count(m)"), Some(Unit::Count("count(m)")));
        assert_eq!(Unit::Meter.noun(), None);
        assert!(Unit::Meter.is_valid() && Unit::Count("count(cascades)").is_valid());
    }
}

//! The closed list of units a field declares (`#[reflect(unit = "…")]`): a label read by the
//! schemas, the settings, the editor and the shape check. Nothing is converted here.

use core::fmt;

use t3dd_base::{PhotometricUnit, is_name_segment};

/// The unit of a quantity. The list is closed: the derivation refuses any other text. A
/// count of named things (`workers`, `cascades`) is `Count`, its noun in
/// `[a-z][a-z0-9_]*` and not the text of another unit (`Unit::count` checks it, and a
/// descriptor refuses it at compile time); a quantity without unit says so with `None`
/// (text `none`), so that a forgotten unit and a unitless one are told apart.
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
    /// A count of named things: the noun, in `[a-z][a-z0-9_]*`.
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
            Self::Count(noun) => noun,
        }
    }

    /// Reads a unit from its text: a unit of the list, a unit of light, or else a count of
    /// the noun. `None` when the text is neither: empty, or outside `[a-z][a-z0-9_]*`.
    /// Takes a `'static` text, since a count keeps its noun.
    pub fn from_text(text: &'static str) -> Option<Unit> {
        if let Some(unit) = Self::FIXED.iter().find(|unit| unit.as_str() == text) {
            return Some(*unit);
        }
        if let Ok(light) = PhotometricUnit::parse(text) {
            return Some(Self::Light(light));
        }
        is_name_segment(text).then_some(Self::Count(text))
    }

    /// A count of `noun`; `None` when the noun is outside `[a-z][a-z0-9_]*`, or is the text
    /// of another unit (`m`, `lm`, `none`…), which would be read back as that unit.
    pub const fn count(noun: &'static str) -> Option<Unit> {
        if !is_name_segment(noun) || names_another_unit(noun) {
            return None;
        }
        Some(Self::Count(noun))
    }

    /// Whether the unit reads back as itself from its text: always, but for a count whose
    /// noun is not a name or is the text of another unit.
    pub const fn is_valid(self) -> bool {
        match self {
            Self::Count(noun) => Self::count(noun).is_some(),
            _ => true,
        }
    }
}

/// Whether `text` is the text of a unit of the list or of light.
const fn names_another_unit(text: &str) -> bool {
    let mut at = 0;
    while at < Unit::FIXED.len() {
        if same_text(Unit::FIXED[at].as_str(), text) {
            return true;
        }
        at += 1;
    }
    let mut at = 0;
    while at < PhotometricUnit::ALL.len() {
        if same_text(PhotometricUnit::ALL[at].as_str(), text) {
            return true;
        }
        at += 1;
    }
    false
}

/// Whether two texts are the same, at compile time.
const fn same_text(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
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

        assert_eq!(Unit::from_text("workers"), Some(Unit::Count("workers")));
        assert_eq!(Unit::from_text("cascades"), Some(Unit::Count("cascades")));
        for refused in ["", "Workers", "m/h", "1x", "_a", "light years"] {
            assert_eq!(Unit::from_text(refused), None, "{refused}");
        }
        // A count never takes the text of another unit: it would read back as that unit.
        assert_eq!(Unit::count("workers"), Some(Unit::Count("workers")));
        for taken in ["m", "lm", "none", "samples", "ticks", "Workers", ""] {
            assert_eq!(Unit::count(taken), None, "{taken}");
            assert!(!Unit::Count(taken).is_valid(), "{taken}");
        }
        assert!(Unit::Meter.is_valid() && Unit::Count("cascades").is_valid());
    }
}

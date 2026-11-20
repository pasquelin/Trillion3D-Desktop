//! The closed list of units a field declares (`#[reflect(unit = "…")]`): a label read by the
//! schemas, the settings, the editor and the shape check. Nothing is converted here.

use core::fmt;

use t3dd_base::PhotometricUnit;

/// The unit of a quantity. The list is closed: the derivation refuses any other text. A
/// count of named things (`workers`, `cascades`) is `Count`, its noun in
/// `[a-z][a-z0-9_]*`; a quantity without unit says so with `None` (text `none`), so that a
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
        is_count_noun(text).then_some(Self::Count(text))
    }
}

/// Whether `text` is a noun of a count: `[a-z][a-z0-9_]*`.
fn is_count_noun(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes.next().is_some_and(|first| first.is_ascii_lowercase())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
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
    }
}

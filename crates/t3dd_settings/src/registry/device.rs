//! The limits of the device: what the platform files that apply and the facts of the machine
//! narrow the bounds of a setting to, each side with where it comes from
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md`
//! §3.6, `001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md` point 13).

use core::cmp::Ordering;

use t3dd_reflect::NumericRange;

use crate::fact::FactValue;
use crate::registry::kind::ScalarKind;
use crate::source::FilePosition;
use crate::value::SettingValue;

/// Where one side of a limit of the device comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum LimitOrigin {
    /// A line `[limits]` of a platform file that applies.
    Platform {
        /// The rank of the platform in the order of the project.
        platform: u16,
        /// The line of the limit.
        at: FilePosition,
    },
    /// A fact of the machine the declaration of the setting names.
    Fact {
        /// The fact.
        name: &'static str,
        /// Its value as read, before it is rounded to the kind of the setting.
        value: SettingValue,
    },
}

impl LimitOrigin {
    /// Whether both name one source of a limit: the platform, whatever its line, or the fact.
    fn same_source(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Platform { platform, .. }, Self::Platform { platform: held, .. }) => {
                platform == held
            }
            (Self::Fact { name, .. }, Self::Fact { name: held, .. }) => name == held,
            _ => false,
        }
    }
}

/// One side of a limit: its value, and where it comes from.
pub type LimitSide = Option<(SettingValue, LimitOrigin)>;

/// The limit of the device on one setting, merged over the platforms that apply and the facts
/// its declaration names: the tightest of each side holds.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DeviceLimit {
    /// The least value.
    pub min: LimitSide,
    /// The greatest value.
    pub max: LimitSide,
}

/// Whether `value` is past the side `bound` (`beyond_it`: below a least value, above a greatest
/// one).
fn past(value: &SettingValue, bound: &LimitSide, beyond_it: Ordering) -> bool {
    bound
        .as_ref()
        .and_then(|(bound, _)| value.compare_number(bound))
        == Some(beyond_it)
}

/// Whether two sides hold one value from one source: the line of a file aside.
fn same_side(a: &LimitSide, b: &LimitSide) -> bool {
    match (a, b) {
        (Some((value, origin)), Some((held, from))) => value == held && origin.same_source(from),
        (None, None) => true,
        _ => false,
    }
}

impl DeviceLimit {
    /// The side `value` is past, when it is past one: its bound, and where it comes from.
    pub(crate) fn crossed(&self, value: &SettingValue) -> Option<&(SettingValue, LimitOrigin)> {
        if past(value, &self.min, Ordering::Less) {
            return self.min.as_ref();
        }
        self.max
            .as_ref()
            .filter(|_| past(value, &self.max, Ordering::Greater))
    }

    /// `value` brought within the limit; whether it had to be.
    pub(crate) fn clamp(&self, value: SettingValue) -> (SettingValue, bool) {
        match self.crossed(&value) {
            Some((bound, _)) => (bound.clone(), true),
            None => (value, false),
        }
    }

    /// Whether both bound a value the same way, from the same sources: two limits that differ
    /// by the line of their file alone resolve nothing again.
    pub(crate) fn same_bounds(&self, other: &Self) -> bool {
        same_side(&self.min, &other.min) && same_side(&self.max, &other.max)
    }

    /// Narrows the limit by `other`, side by side: the greater of the least values, the smaller
    /// of the greatest, each with its own origin. The sides never cross.
    pub(crate) fn narrow(&mut self, other: Self) {
        for (held, new, tighter) in [
            (&mut self.min, other.min, Ordering::Greater),
            (&mut self.max, other.max, Ordering::Less),
        ] {
            if let Some((value, _)) = &new
                && (held.is_none() || past(value, held, tighter))
            {
                *held = new;
            }
        }
        // Two sources that leave no value between them: a fact of the machine holds over a file,
        // and a greatest value over a least one. Nothing goes past what the machine has.
        if let (Some((least, from)), Some((most, held))) = (&self.min, &self.max)
            && least.compare_number(most) == Some(Ordering::Greater)
        {
            let fact = |origin: &LimitOrigin| matches!(origin, LimitOrigin::Fact { .. });
            if fact(from) && !fact(held) {
                self.max = self.min.clone();
            } else {
                self.min = self.max.clone();
            }
        }
    }
}

/// A side of a limit, as a fact gives it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    /// The least value.
    Min,
    /// The greatest value.
    Max,
}

/// Fixed (standard): the width of a float of simple precision (IEEE 754 binary32).
const SINGLE_BITS: u8 = 32;

/// The float of simple precision nearest to `number` that is not past it.
fn inward_single(number: f64, side: Side) -> f32 {
    let single = number as f32;
    match side {
        Side::Max if f64::from(single) > number => single.next_down(),
        Side::Min if f64::from(single) < number => single.next_up(),
        _ => single,
    }
}

/// The side `side` the fact `name`, of value `fact`, gives to a setting of `kind` declared in
/// `range`: rounded inward, then brought within the declared range, which it never widens nor
/// empties. None for an absent fact or one that is not a number, and for a fact past the
/// declared bound, which then bounds the setting alone.
pub(crate) fn fact_side(
    (name, fact): (&'static str, &FactValue),
    kind: ScalarKind,
    range: Option<NumericRange>,
    side: Side,
) -> LimitSide {
    let number = fact.as_number().filter(|number| !number.is_nan())?;
    let read = match *fact {
        FactValue::Unsigned(count) => SettingValue::Unsigned(count),
        _ => SettingValue::Float(number),
    };
    let bound = match kind {
        ScalarKind::Int { signed, .. } => {
            // A count is taken exactly; a real keeps its whole part on the inner side. The cast
            // saturates: what is past every integer is past the declared range too.
            let whole = match (fact, side) {
                (FactValue::Unsigned(count), _) => i128::from(*count),
                (_, Side::Max) => number.floor() as i128,
                (_, Side::Min) => number.ceil() as i128,
            };
            if signed {
                let whole = whole.clamp(i128::from(i64::MIN), i128::from(i64::MAX));
                SettingValue::Signed(i64::try_from(whole).ok()?)
            } else {
                let whole = whole.clamp(0, i128::from(u64::MAX));
                SettingValue::Unsigned(u64::try_from(whole).ok()?)
            }
        }
        ScalarKind::Float { bits } if bits == SINGLE_BITS => {
            SettingValue::Float(f64::from(inward_single(number, side)))
        }
        ScalarKind::Float { .. } => SettingValue::Float(number),
        _ => return None,
    };
    let bound = match range {
        Some(range) => {
            let (held, _) = crate::registry::clamp_to_range(bound.clone(), range);
            let wider = match side {
                Side::Min => Ordering::Less,
                Side::Max => Ordering::Greater,
            };
            if bound.compare_number(&held) == Some(wider) {
                return None;
            }
            held
        }
        None => bound,
    };
    Some((bound, LimitOrigin::Fact { name, value: read }))
}

//! The kind of a setting, read once from the descriptor of its field: what a value must be
//! to be written, without conversion (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8, step 4).

use t3dd_base::{ColorSpace, NameKey};
use t3dd_math::{Vec3, Vec4};
use t3dd_reflect::{FieldDesc, NumericRange, Reflected, TypeDesc, TypeKind, ValueKind};

use crate::value::SettingValue;

/// The lanes of the vector of three, as `t3dd_math` publishes its dimensions, in the width of a
/// kind: narrowed exactly at compile time.
const VEC3_LANES: u8 = t3dd_base::exact_u8_of_usize(t3dd_math::AXES);

/// The lanes of the vector of four, likewise.
const VEC4_LANES: u8 = t3dd_base::exact_u8_of_usize(t3dd_math::VEC4_AXES);

/// The kind of one value of a setting.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScalarKind {
    /// A boolean.
    Bool,
    /// An integer of `bits`, signed or not.
    Int {
        /// The width.
        bits: u8,
        /// Whether negative values exist.
        signed: bool,
    },
    /// A float of `bits`.
    Float {
        /// The width.
        bits: u8,
    },
    /// A closed choice among `count` variants.
    Choice {
        /// The count of variants.
        count: u16,
    },
    /// A color space.
    ColorSpace,
    /// A rational rate.
    Rate,
    /// The name of a profile.
    Name,
    /// A name key of the foundation (`NameKey`), written as a text.
    NameKey,
    /// A small vector of the maths, of `lanes` lanes.
    Vector {
        /// The count of lanes used.
        lanes: u8,
    },
    /// A text.
    Text,
}

/// The shape of a setting: one value, an optional one, or a list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    /// One value.
    One,
    /// A value or the empty value.
    Optional,
    /// A list of values.
    List,
}

/// What a setting holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SettingKind {
    /// The kind of each value.
    pub scalar: ScalarKind,
    /// One, optional, or a list.
    pub shape: Shape,
}

/// Why a value is not of the kind of its setting.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum KindRefusal {
    /// Another kind: `setting.wrong_type`.
    WrongType,
    /// A choice past the variants: `setting.not_in_choices`.
    NotInChoices,
    /// An integer past the width of the field: `setting.out_of_range`.
    OutOfWidth(NumericRange),
}

impl SettingKind {
    /// The kind of the field `field`, when it is an admitted type.
    pub(crate) fn of_field(field: &FieldDesc) -> Option<Self> {
        let desc = field.type_desc();
        match desc.value_kind {
            ValueKind::Optional => Some(Self {
                scalar: scalar_of(desc.item()?.type_desc())?,
                shape: Shape::Optional,
            }),
            ValueKind::List { fixed: None } => Some(Self {
                scalar: scalar_of(desc.item()?.type_desc())?,
                shape: Shape::List,
            }),
            _ => Some(Self {
                scalar: scalar_of(desc)?,
                shape: Shape::One,
            }),
        }
    }

    /// Checks that `value` is of this kind: never a conversion.
    pub(crate) fn check(self, value: &SettingValue) -> Result<(), KindRefusal> {
        match (self.shape, value) {
            (Shape::Optional, SettingValue::Empty) => Ok(()),
            (Shape::List, SettingValue::List(items)) => items
                .iter()
                .try_for_each(|item| check_scalar(self.scalar, item)),
            (Shape::List, _) | (_, SettingValue::List(_)) => Err(KindRefusal::WrongType),
            (_, item) => check_scalar(self.scalar, item),
        }
    }

    /// Brings a value this kind admits to the canonical form its field gives back: an integer
    /// of a float as a float, rounded to 32 bits for an `f32`; `Signed` and `Unsigned` to the
    /// sign of the field; a whole number of a rate as a rate. In place, each item of a list,
    /// without an allocation; a value the kind refuses is left as it is.
    pub(crate) fn canonicalize(self, value: &mut SettingValue) {
        match value {
            SettingValue::List(items) => {
                for item in items.iter_mut() {
                    canonical_scalar(self.scalar, item);
                }
            }
            item => canonical_scalar(self.scalar, item),
        }
    }
}

/// One scalar in the canonical form of `kind`: the conversion of the type of the field, read
/// back as its value.
fn canonical_scalar(kind: ScalarKind, value: &mut SettingValue) {
    use crate::value::SettingType;
    let canonical = match kind {
        ScalarKind::Int { signed: true, .. } => i64::from_value(value).map(|n| n.to_value()),
        ScalarKind::Int { signed: false, .. } => u64::from_value(value).map(|n| n.to_value()),
        ScalarKind::Float { bits: 32 } => f32::from_value(value).map(|n| n.to_value()),
        ScalarKind::Float { .. } => f64::from_value(value).map(|n| n.to_value()),
        ScalarKind::Rate => t3dd_base::Rate::from_value(value).map(|rate| rate.to_value()),
        _ => return,
    };
    if let Ok(canonical) = canonical {
        *value = canonical;
    }
}

/// The kind of a value of the type `desc`, when it is admitted.
fn scalar_of(desc: &TypeDesc) -> Option<ScalarKind> {
    if desc.same_type(<ColorSpace as Reflected>::TYPE_DESC) {
        return Some(ScalarKind::ColorSpace);
    }
    // A text by its kind of value: told apart by its type.
    if desc.same_type(<NameKey as Reflected>::TYPE_DESC) {
        return Some(ScalarKind::NameKey);
    }
    if desc.same_type(<Vec3 as Reflected>::TYPE_DESC) {
        return Some(ScalarKind::Vector { lanes: VEC3_LANES });
    }
    if desc.same_type(<Vec4 as Reflected>::TYPE_DESC) {
        return Some(ScalarKind::Vector { lanes: VEC4_LANES });
    }
    Some(match desc.value_kind {
        ValueKind::Bool => ScalarKind::Bool,
        ValueKind::Int { bits, signed } => ScalarKind::Int { bits, signed },
        ValueKind::Float { bits } => ScalarKind::Float { bits },
        ValueKind::Rate => ScalarKind::Rate,
        ValueKind::Name => ScalarKind::Name,
        ValueKind::Text => ScalarKind::Text,
        ValueKind::Composite
            if matches!(desc.kind, TypeKind::Enum)
                && desc
                    .variants
                    .iter()
                    .all(|variant| variant.fields.is_empty()) =>
        {
            ScalarKind::Choice {
                count: u16::try_from(desc.variants.len()).ok()?,
            }
        }
        _ => return None,
    })
}

/// Checks one value against a scalar kind.
fn check_scalar(kind: ScalarKind, value: &SettingValue) -> Result<(), KindRefusal> {
    let fits = match (kind, value) {
        (ScalarKind::Bool, SettingValue::Bool(_))
        | (ScalarKind::Rate, SettingValue::Rate(_))
        | (ScalarKind::Name, SettingValue::Name(_))
        | (ScalarKind::Text, SettingValue::Text(_))
        | (ScalarKind::ColorSpace, SettingValue::Key(_))
        | (ScalarKind::NameKey, SettingValue::NameKey(_)) => true,
        (ScalarKind::Int { bits, signed }, SettingValue::Signed(_) | SettingValue::Unsigned(_)) => {
            let width = NumericRange::of_int(bits, signed);
            let inside = match *value {
                SettingValue::Signed(number) => width.contains_signed(number),
                SettingValue::Unsigned(number) => width.contains_unsigned(number),
                _ => false,
            };
            return if inside {
                Ok(())
            } else {
                Err(KindRefusal::OutOfWidth(width))
            };
        }
        (ScalarKind::Float { .. }, SettingValue::Float(number)) => number.is_finite(),
        (ScalarKind::Vector { lanes }, SettingValue::Vector(values)) => {
            let (used, unused) = values.split_at(usize::from(lanes).min(values.len()));
            used.iter().all(|lane| lane.is_finite()) && unused.iter().all(|lane| *lane == 0.0)
        }
        (ScalarKind::Float { .. }, SettingValue::Signed(_) | SettingValue::Unsigned(_)) => {
            value.as_float().is_some()
        }
        (ScalarKind::Rate, SettingValue::Unsigned(_) | SettingValue::Signed(_)) => value
            .as_unsigned()
            .is_some_and(|hz| hz > 0 && u32::try_from(hz).is_ok()),
        (ScalarKind::Choice { count }, SettingValue::Choice(rank)) => {
            return if *rank < count {
                Ok(())
            } else {
                Err(KindRefusal::NotInChoices)
            };
        }
        (ScalarKind::ColorSpace, SettingValue::Choice(rank)) => {
            return if usize::from(*rank) < ColorSpace::KNOWN.len() {
                Ok(())
            } else {
                Err(KindRefusal::NotInChoices)
            };
        }
        _ => false,
    };
    if fits {
        Ok(())
    } else {
        Err(KindRefusal::WrongType)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_base::Rate;

    fn kind_of<T: Reflected>() -> Option<SettingKind> {
        SettingKind::of_field(&FieldDesc::of::<T>("field"))
    }

    #[test]
    fn admitted_types_have_a_kind() {
        let one = |scalar| {
            Some(SettingKind {
                scalar,
                shape: Shape::One,
            })
        };
        assert_eq!(kind_of::<bool>(), one(ScalarKind::Bool));
        assert_eq!(
            kind_of::<u8>(),
            one(ScalarKind::Int {
                bits: 8,
                signed: false
            })
        );
        assert_eq!(kind_of::<f32>(), one(ScalarKind::Float { bits: 32 }));
        assert_eq!(kind_of::<Rate>(), one(ScalarKind::Rate));
        assert_eq!(kind_of::<ColorSpace>(), one(ScalarKind::ColorSpace));
        assert_eq!(kind_of::<NameKey>(), one(ScalarKind::NameKey));
        assert_eq!(kind_of::<String>(), one(ScalarKind::Text));
        assert_eq!(
            kind_of::<Option<Rate>>(),
            Some(SettingKind {
                scalar: ScalarKind::Rate,
                shape: Shape::Optional
            })
        );
        assert_eq!(
            kind_of::<crate::SettingList<u32>>().map(|kind| kind.shape),
            Some(Shape::List)
        );
        assert_eq!(kind_of::<Vec3>(), one(ScalarKind::Vector { lanes: 3 }));
        assert_eq!(kind_of::<Vec4>(), one(ScalarKind::Vector { lanes: 4 }));
        assert_eq!(kind_of::<t3dd_base::StableId>(), None);
    }

    #[test]
    fn values_are_checked_without_conversion() {
        let Some(byte) = kind_of::<u8>() else {
            panic!("u8 is admitted");
        };
        assert_eq!(byte.check(&SettingValue::Unsigned(3)), Ok(()));
        assert_eq!(
            byte.check(&SettingValue::Float(3.0)),
            Err(KindRefusal::WrongType)
        );
        assert_eq!(
            byte.check(&SettingValue::Text("3".into())),
            Err(KindRefusal::WrongType)
        );
        assert!(matches!(
            byte.check(&SettingValue::Unsigned(300)),
            Err(KindRefusal::OutOfWidth(_))
        ));
        assert_eq!(
            byte.check(&SettingValue::Empty),
            Err(KindRefusal::WrongType)
        );
        let Some(optional) = kind_of::<Option<Rate>>() else {
            panic!("Option<Rate> is admitted");
        };
        assert_eq!(optional.check(&SettingValue::Empty), Ok(()));
        assert_eq!(optional.check(&SettingValue::Unsigned(120)), Ok(()));
        assert_eq!(
            optional.check(&SettingValue::Float(120.0)),
            Err(KindRefusal::WrongType)
        );
        let Some(space) = kind_of::<ColorSpace>() else {
            panic!("ColorSpace is admitted");
        };
        assert_eq!(space.check(&SettingValue::Choice(9)), Ok(()));
        let Some(vector) = kind_of::<Vec3>() else {
            panic!("Vec3 is admitted");
        };
        assert_eq!(
            vector.check(&SettingValue::Vector([1.0, 2.0, 3.0, 0.0])),
            Ok(())
        );
        assert_eq!(
            vector.check(&SettingValue::Vector([1.0, 2.0, 3.0, 4.0])),
            Err(KindRefusal::WrongType)
        );
        assert_eq!(
            vector.check(&SettingValue::Vector([f32::NAN, 0.0, 0.0, 0.0])),
            Err(KindRefusal::WrongType)
        );
        assert_eq!(
            space.check(&SettingValue::Choice(10)),
            Err(KindRefusal::NotInChoices)
        );
    }
}

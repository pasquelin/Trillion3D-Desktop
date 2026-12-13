//! The types of the foundation: names, identities, handles, rates, time codes, the time of
//! the engine, the keys of names, color spaces and units of light; and the coordinates of a
//! cell.

use t3dd_base::{
    AssetId, ColorSpace, NameKey, NanoDuration, Nanos, PhotometricUnit, Rate, RawHandle, StableId,
    TickIndex, Timecode, TimecodeFormat,
};
use t3dd_collections::NameId;

use super::{ChosenVariant, reflect_scalar};
use crate::cell::CellCoords;
use crate::desc::{
    FieldDesc, PROVIDED_TYPE_VERSION, TimecodeFormatSource, TypeDesc, ValueKind, VariantDesc,
};
use crate::error::ReflectError;
use crate::reflect::{Reflect, Reflected, boxed_default, value_as, visit_composite};
use crate::visit::ValueVisitor;

reflect_scalar!(
    /// An interned name has no starting value: an empty name would be a name.
    NameId,
    "base.name",
    ValueKind::Name,
    None,
    |value, visitor| visitor.name(value.text())
);

reflect_scalar!(
    /// A stable identity has no starting value that means anything.
    StableId,
    "base.stable_id",
    ValueKind::StableId,
    None,
    |value, visitor| visitor.stable_id(*value)
);

reflect_scalar!(
    /// The handle of an entity has no starting value: its generation is never zero.
    RawHandle,
    "base.entity_ref",
    ValueKind::EntityHandle,
    None,
    |value, visitor| visitor.entity(*value)
);

reflect_scalar!(
    /// The identity of an asset has no starting value that names an asset.
    AssetId,
    "base.asset_id",
    ValueKind::AssetRef,
    None,
    |value, visitor| visitor.asset_ref(*value)
);

reflect_scalar!(
    /// A rate has no starting value that would be right for every use.
    Rate,
    "base.rate",
    ValueKind::Rate,
    None,
    |value, visitor| visitor.rate(*value)
);

/// The starting time code: zero, valid at any format.
const TIMECODE_ZERO: Timecode = Timecode {
    hours: 0,
    minutes: 0,
    seconds: 0,
    frames: 0,
};

reflect_scalar!(
    /// A time code alone: the field that holds it says where its format comes from.
    Timecode,
    "base.timecode",
    ValueKind::Timecode {
        format: TimecodeFormatSource::Unset,
    },
    Some(TIMECODE_ZERO),
    |value, visitor| visitor.timecode(*value, None)
);

reflect_scalar!(
    CellCoords,
    "base.cell_key",
    ValueKind::CellKey,
    Some(CellCoords::default()),
    |value, visitor| visitor.cell_key(*value)
);

/// Implements the reflection of a wrapper of one `u64` of the foundation: a tuple of one
/// field, read and written as that number.
macro_rules! reflect_u64_wrapper {
    ($ty:ident, $name:literal, $fields:ident) => {
        /// The one field, by rank.
        const $fields: &[FieldDesc] = &[FieldDesc::of::<u64>("0")];

        impl Reflected for $ty {
            const VALUE_KIND: ValueKind = ValueKind::Composite;
            const TYPE_DESC: &'static TypeDesc = &TypeDesc::tuple(
                core::any::TypeId::of::<Self>(),
                $name,
                PROVIDED_TYPE_VERSION,
                $fields,
                Some(boxed_default::<$ty>),
            );

            fn starting() -> Option<Self> {
                Some(<$ty>::default())
            }

            fn from_reflected(value: &dyn Reflect) -> Option<Self> {
                value_as::<Self>(value).copied()
            }
        }

        impl Reflect for $ty {
            fn type_desc(&self) -> &'static TypeDesc {
                Self::TYPE_DESC
            }

            fn field(&self, index: usize) -> Option<&dyn Reflect> {
                match index {
                    0 => Some(&self.0),
                    _ => None,
                }
            }

            fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
                match index {
                    0 => Some(&mut self.0),
                    _ => None,
                }
            }

            fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
                *self = *value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
                Ok(())
            }

            fn visit(&self, visitor: &mut dyn ValueVisitor) {
                visit_composite(self, visitor);
            }
        }
    };
}

reflect_u64_wrapper!(Nanos, "base.nanos", NANOS_FIELDS);
reflect_u64_wrapper!(NanoDuration, "base.nano_duration", NANO_DURATION_FIELDS);
reflect_u64_wrapper!(TickIndex, "base.tick_index", TICK_INDEX_FIELDS);

/// The fields of `TimecodeFormat`: its rate and the drop-frame rule.
const TIMECODE_FORMAT_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<Rate>("rate"),
    FieldDesc::of::<bool>("drop_frame"),
];

/// Fixed (format): the starting format of a time code, 24 whole images per second and no
/// dropped numbers: what a list or an optional value makes an item with before its value is
/// read, so what a format written without its rate reads (the reader takes an absent field as
/// its starting value). Changing it would change the meaning of documents already written.
const STARTING_TIMECODE_FORMAT: TimecodeFormat = TimecodeFormat {
    rate: Rate::new_const(24, 1),
    drop_frame: false,
};

/// The starting format of a time code, boxed.
fn boxed_timecode_format() -> Box<dyn Reflect> {
    Box::new(STARTING_TIMECODE_FORMAT)
}

impl Reflected for TimecodeFormat {
    const VALUE_KIND: ValueKind = ValueKind::TimecodeFormat;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "base.timecode_format",
        PROVIDED_TYPE_VERSION,
        TIMECODE_FORMAT_FIELDS,
        Some(boxed_timecode_format),
    )
    .with_value_kind(ValueKind::TimecodeFormat);

    fn starting() -> Option<Self> {
        Some(STARTING_TIMECODE_FORMAT)
    }

    fn from_reflected(value: &dyn Reflect) -> Option<Self> {
        value_as::<Self>(value).copied()
    }
}

impl Reflect for TimecodeFormat {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        match index {
            0 => Some(&self.rate),
            1 => Some(&self.drop_frame),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        match index {
            0 => Some(&mut self.rate),
            1 => Some(&mut self.drop_frame),
            _ => None,
        }
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        *self = *value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
        Ok(())
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
}

/// The key of a name (`[a-z][a-z0-9_]*`, at most 31 bytes): a text, which a text that is
/// not a key refuses. It has no starting value: an empty key is not a key.
impl Reflected for NameKey {
    const VALUE_KIND: ValueKind = ValueKind::Text;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::opaque(
        core::any::TypeId::of::<Self>(),
        "base.name_key",
        ValueKind::Text,
        None,
    );

    fn from_reflected(value: &dyn Reflect) -> Option<Self> {
        name_key_of(value).ok()
    }
}

/// A key of name from a key, or from the text that carries the kind `text`.
fn name_key_of(value: &dyn Reflect) -> Result<NameKey, ReflectError> {
    if let Some(key) = value_as::<NameKey>(value) {
        return Ok(*key);
    }
    let text = value_as::<String>(value).ok_or(ReflectError::TypeMismatch)?;
    NameKey::new(text).map_err(|_| ReflectError::TextInvalid)
}

impl Reflect for NameKey {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, _index: usize) -> Option<&dyn Reflect> {
        None
    }

    fn field_mut(&mut self, _index: usize) -> Option<&mut dyn Reflect> {
        None
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        *self = name_key_of(other)?;
        Ok(())
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visitor.text(self.as_str());
    }
}

/// Fixed (structure): the variants of `PhotometricUnit`, named by the text of each unit, at its
/// rank in `PhotometricUnit::ALL`.
const PHOTOMETRIC_UNIT_VARIANTS: &[VariantDesc] = &[
    VariantDesc::unit(PhotometricUnit::ALL[0].as_str()),
    VariantDesc::unit(PhotometricUnit::ALL[1].as_str()),
    VariantDesc::unit(PhotometricUnit::ALL[2].as_str()),
    VariantDesc::unit(PhotometricUnit::ALL[3].as_str()),
    VariantDesc::unit(PhotometricUnit::ALL[4].as_str()),
];

// One variant per unit of light: a unit added to the foundation stops the compilation here.
const _: () = assert!(PHOTOMETRIC_UNIT_VARIANTS.len() == PhotometricUnit::ALL.len());

/// The starting unit of light: the first of the list, only what an item is made with
/// before its value is read.
fn photometric_unit_first() -> Box<dyn Reflect> {
    Box::new(PhotometricUnit::ALL[0])
}

/// A value of a foundation enumeration made from `value`: the variant of `table` at the rank a
/// `ChosenVariant` gives, or a copy of `value` when it is one.
pub(super) fn chosen_or_copied<T: Reflect + Copy>(value: &dyn Reflect, table: &[T]) -> Option<T> {
    match value_as::<ChosenVariant>(value) {
        Some(chosen) => table.get(chosen.rank).copied(),
        None => value_as::<T>(value).copied(),
    }
}

/// A unit of light: an enumeration of its units, written by their texts (`lm`, `cd`…).
impl Reflected for PhotometricUnit {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::enumeration(
        core::any::TypeId::of::<Self>(),
        "base.photometric_unit",
        PROVIDED_TYPE_VERSION,
        PHOTOMETRIC_UNIT_VARIANTS,
        Some(photometric_unit_first),
    );

    fn starting() -> Option<Self> {
        Some(PhotometricUnit::ALL[0])
    }

    /// From a unit, or from the rank of one chosen by its text.
    fn from_reflected(value: &dyn Reflect) -> Option<Self> {
        chosen_or_copied(value, &PhotometricUnit::ALL)
    }
}

impl Reflect for PhotometricUnit {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, _index: usize) -> Option<&dyn Reflect> {
        None
    }

    fn field_mut(&mut self, _index: usize) -> Option<&mut dyn Reflect> {
        None
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        *self = *value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
        Ok(())
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }

    fn variant_rank(&self) -> Option<usize> {
        PhotometricUnit::ALL.iter().position(|unit| unit == self)
    }

    fn select_variant(&mut self, rank: usize) -> Result<(), ReflectError> {
        *self = *PhotometricUnit::ALL
            .get(rank)
            .ok_or(ReflectError::NoSuchField)?;
        Ok(())
    }
}

/// The field of the variant `named` of a color space: the key the project names it by.
const COLOR_SPACE_NAMED_FIELDS: &[FieldDesc] = &[FieldDesc::of::<NameKey>("0")];

/// The rank of the variant `named`, after the known spaces.
const COLOR_SPACE_NAMED: usize = ColorSpace::KNOWN.len();

/// Fixed (structure): the variants of `ColorSpace`: each known space, named by its text, at
/// its rank in `ColorSpace::KNOWN`; then `named`, a space a project declares, by its key.
const COLOR_SPACE_VARIANTS: &[VariantDesc] = &[
    known_space(ColorSpace::KNOWN[0]),
    known_space(ColorSpace::KNOWN[1]),
    known_space(ColorSpace::KNOWN[2]),
    known_space(ColorSpace::KNOWN[3]),
    known_space(ColorSpace::KNOWN[4]),
    known_space(ColorSpace::KNOWN[5]),
    known_space(ColorSpace::KNOWN[6]),
    known_space(ColorSpace::KNOWN[7]),
    known_space(ColorSpace::KNOWN[8]),
    known_space(ColorSpace::KNOWN[9]),
    VariantDesc::with_ranked("named", COLOR_SPACE_NAMED_FIELDS),
];

// One variant per known space, then `named`: a space added to the foundation stops the
// compilation here.
const _: () = assert!(COLOR_SPACE_VARIANTS.len() == COLOR_SPACE_NAMED + 1);

/// The variant of the known space `space`.
const fn known_space(space: ColorSpace) -> VariantDesc {
    match space.known_text() {
        Some(text) => VariantDesc::unit(text),
        None => panic!("every space of `ColorSpace::KNOWN` has a text"),
    }
}

/// The starting color space: the first known one, only what an item is made with before
/// its value is read.
fn color_space_first() -> Box<dyn Reflect> {
    Box::new(ColorSpace::KNOWN[0])
}

/// A color space: an enumeration of the known spaces, written by their texts (`srgb`,
/// `acescg`…), and of `named`, a space a project declares (`{ named = "studio_log" }`).
impl Reflected for ColorSpace {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::enumeration(
        core::any::TypeId::of::<Self>(),
        "base.color_space",
        PROVIDED_TYPE_VERSION,
        COLOR_SPACE_VARIANTS,
        Some(color_space_first),
    );

    fn starting() -> Option<Self> {
        Some(ColorSpace::KNOWN[0])
    }

    /// From a space, or from the rank of a known one chosen by its text; `named` has a field,
    /// and is never chosen so.
    fn from_reflected(value: &dyn Reflect) -> Option<Self> {
        chosen_or_copied(value, &ColorSpace::KNOWN)
    }
}

impl Reflect for ColorSpace {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        match (self, index) {
            (Self::Named(key), 0) => Some(key),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        match (self, index) {
            (Self::Named(key), 0) => Some(key),
            _ => None,
        }
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        *self = *value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
        Ok(())
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }

    fn variant_rank(&self) -> Option<usize> {
        match self {
            Self::Named(_) => Some(COLOR_SPACE_NAMED),
            known => ColorSpace::KNOWN.iter().position(|space| space == known),
        }
    }

    /// A known space; `named` only when it already is (a key has no starting value).
    fn select_variant(&mut self, rank: usize) -> Result<(), ReflectError> {
        match ColorSpace::KNOWN.get(rank) {
            Some(known) => *self = *known,
            None if rank == COLOR_SPACE_NAMED => {
                if !matches!(self, Self::Named(_)) {
                    return Err(ReflectError::NoDefault);
                }
            }
            None => return Err(ReflectError::NoSuchField),
        }
        Ok(())
    }

    fn select_variant_with(
        &mut self,
        rank: usize,
        value: &dyn Reflect,
    ) -> Result<(), ReflectError> {
        if rank != COLOR_SPACE_NAMED {
            return Err(ReflectError::TypeMismatch);
        }
        *self = Self::Named(name_key_of(value)?);
        Ok(())
    }
}

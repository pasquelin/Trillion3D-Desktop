//! The types of the foundation: names, identities, handles, rates, time codes, the time of
//! the engine; and the coordinates of a cell.

use t3dd_base::{AssetId, Nanos, Rate, RawHandle, StableId, Timecode, TimecodeFormat};
use t3dd_collections::NameId;

use super::reflect_scalar;
use crate::cell::CellCoords;
use crate::desc::{FieldDesc, TimecodeFormatSource, TypeDesc, ValueKind};
use crate::error::ReflectError;
use crate::reflect::{Reflect, Reflected, boxed_default, copy_value, value_as, visit_composite};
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
fn timecode_zero() -> Box<dyn Reflect> {
    Box::new(Timecode {
        hours: 0,
        minutes: 0,
        seconds: 0,
        frames: 0,
    })
}

reflect_scalar!(
    /// A time code alone: the field that holds it says where its format comes from.
    Timecode,
    "base.timecode",
    ValueKind::Timecode {
        format: TimecodeFormatSource::Unset,
    },
    Some(timecode_zero),
    |value, visitor| visitor.timecode(*value, None)
);

reflect_scalar!(
    CellCoords,
    "base.cell_key",
    ValueKind::CellKey,
    Some(boxed_default::<CellCoords>),
    |value, visitor| visitor.cell_key(*value)
);

/// Assigns `other` to `target`: whole when of its type, field by field otherwise.
fn assign_or_copy<T: Reflect + Copy>(
    target: &mut T,
    other: &dyn Reflect,
) -> Result<(), ReflectError> {
    match value_as::<T>(other) {
        Some(other) => {
            *target = *other;
            Ok(())
        }
        None => copy_value(target, other),
    }
}

/// The fields of `Nanos`: one, by rank.
const NANOS_FIELDS: &[FieldDesc] = &[FieldDesc::of::<u64>("0")];

impl Reflected for Nanos {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc =
        &TypeDesc::tuple("base.nanos", 1, NANOS_FIELDS, Some(boxed_default::<Nanos>));
}

impl Reflect for Nanos {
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
        assign_or_copy(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
}

/// The fields of `TimecodeFormat`: its rate and the drop-frame rule.
const TIMECODE_FORMAT_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<Rate>("rate"),
    FieldDesc::of::<bool>("drop_frame"),
];

impl Reflected for TimecodeFormat {
    const VALUE_KIND: ValueKind = ValueKind::TimecodeFormat;
    const TYPE_DESC: &'static TypeDesc =
        &TypeDesc::structure("base.timecode_format", 1, TIMECODE_FORMAT_FIELDS, None)
            .with_value_kind(ValueKind::TimecodeFormat);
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
        assign_or_copy(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
}

//! The reflection of the types of the socle, written by hand: the handles of entities and
//! assets, the keys of cells, the identities and the data of the replication. A descriptor
//! written by hand is worth a derived one (docs/design/ecs.md §3.14).

use t3dd_base::{AssetId, RawHandle, StableId};
use t3dd_collections::NameId;
use t3dd_reflect::{
    CellCoords, FieldDesc, Reflect, ReflectError, Reflected, TypeDesc, ValueKind, ValueVisitor,
    boxed_default, value_as, visit_composite,
};

use crate::entity::EntityHandle;
use crate::identity::cell_key::{CellKey64, CellKey128};
use crate::identity::{
    AssetHandle, AssetRef, Authority, MachineId, Name, ObjectLink, Predicted, ReplicationGroup,
    StableIdentity,
};

/// Fixed (format): the version of the shape of the types of the socle written here, which
/// has not changed since it was first given.
const SOCLE_TYPE_VERSION: u32 = 1;

/// Implements the reflection of a tuple of one field, read and written as that field (a
/// wrapper): `set_from` takes the wrapper or the type of its field.
macro_rules! reflect_wrapper {
    ($ty:ident, $inner:ty, $name:literal, $fields:ident, $default:expr) => {
        /// The one field, by rank.
        const $fields: &[FieldDesc] = &[FieldDesc::of::<$inner>("0")];

        impl Reflected for $ty {
            const VALUE_KIND: ValueKind = ValueKind::Composite;
            const TYPE_DESC: &'static TypeDesc = &TypeDesc::tuple(
                core::any::TypeId::of::<Self>(),
                $name,
                SOCLE_TYPE_VERSION,
                $fields,
                $default,
            );

            fn from_reflected(value: &dyn Reflect) -> Option<Self> {
                value_as::<Self>(value)
                    .copied()
                    .or_else(|| value_as::<$inner>(value).copied().map($ty))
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
                *self =
                    <Self as Reflected>::from_reflected(other).ok_or(ReflectError::TypeMismatch)?;
                Ok(())
            }

            fn visit(&self, visitor: &mut dyn ValueVisitor) {
                visit_composite(self, visitor);
            }
        }
    };
}

reflect_wrapper!(
    StableIdentity,
    StableId,
    "identity.stable_identity",
    STABLE_IDENTITY_FIELDS,
    None
);
reflect_wrapper!(Name, NameId, "identity.name", NAME_FIELDS, None);
reflect_wrapper!(
    MachineId,
    u32,
    "identity.machine_id",
    MACHINE_ID_FIELDS,
    Some(boxed_default::<MachineId>)
);
reflect_wrapper!(
    ReplicationGroup,
    u32,
    "identity.replication_group",
    REPLICATION_GROUP_FIELDS,
    Some(boxed_default::<ReplicationGroup>)
);
reflect_wrapper!(
    AssetRef,
    AssetId,
    "identity.asset_ref",
    ASSET_REF_FIELDS,
    None
);

/// The one field of `Authority`.
const AUTHORITY_FIELDS: &[FieldDesc] = &[FieldDesc::of::<MachineId>("owner")];

impl Reflected for Authority {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "identity.authority",
        SOCLE_TYPE_VERSION,
        AUTHORITY_FIELDS,
        Some(boxed_default::<Authority>),
    );

    fn starting() -> Option<Self> {
        Some(Self::default())
    }
}

impl Reflect for Authority {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        match index {
            0 => Some(&self.owner),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        match index {
            0 => Some(&mut self.owner),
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

/// The two fields of `ObjectLink`.
const OBJECT_LINK_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<StableId>("document"),
    FieldDesc::of::<StableId>("object"),
];

impl Reflected for ObjectLink {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "identity.object_link",
        SOCLE_TYPE_VERSION,
        OBJECT_LINK_FIELDS,
        None,
    );

    fn starting() -> Option<Self> {
        None
    }

    fn from_reflected(value: &dyn Reflect) -> Option<Self> {
        value_as::<Self>(value).copied()
    }
}

impl Reflect for ObjectLink {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        match index {
            0 => Some(&self.document),
            1 => Some(&self.object),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        match index {
            0 => Some(&mut self.document),
            1 => Some(&mut self.object),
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

impl Reflected for Predicted {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "identity.predicted",
        SOCLE_TYPE_VERSION,
        &[],
        Some(boxed_default::<Predicted>),
    );

    fn starting() -> Option<Self> {
        Some(Self)
    }

    fn from_reflected(value: &dyn Reflect) -> Option<Self> {
        value_as::<Self>(value).copied()
    }
}

impl Reflect for Predicted {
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
        value_as::<Self>(other)
            .map(drop)
            .ok_or(ReflectError::TypeMismatch)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
}

/// Fixed (format): the bits of the word an asset handle is walked as, a `u64`: its index low,
/// its generation high; the bits of a `u64` fit a `u8`, checked when the crate compiles.
const ASSET_HANDLE_BITS: u8 = {
    let bits = u64::BITS;
    assert!(bits <= u8::MAX as u32);
    bits as u8
};

impl Reflected for AssetHandle {
    const VALUE_KIND: ValueKind = ValueKind::Int {
        bits: ASSET_HANDLE_BITS,
        signed: false,
    };
    // A handle of the session, read and written whole: never written in a document nor sent
    // over the network (the identity of the asset, `AssetRef`, is); a component of role
    // `runtime` holds it.
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::opaque(
        core::any::TypeId::of::<Self>(),
        "identity.asset_handle",
        Self::VALUE_KIND,
        None,
    );

    fn starting() -> Option<Self> {
        None
    }

    fn from_reflected(value: &dyn Reflect) -> Option<Self> {
        value_as::<Self>(value).copied()
    }
}

impl Reflect for AssetHandle {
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
        let raw = self.raw();
        let word = raw.to_word();
        visitor.unsigned(word, ASSET_HANDLE_BITS);
    }
}

impl Reflected for EntityHandle {
    const VALUE_KIND: ValueKind = ValueKind::EntityHandle;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::opaque(
        core::any::TypeId::of::<Self>(),
        "identity.entity_ref",
        ValueKind::EntityHandle,
        None,
    );

    fn starting() -> Option<Self> {
        None
    }

    fn from_reflected(value: &dyn Reflect) -> Option<Self> {
        value_as::<Self>(value)
            .copied()
            .or_else(|| value_as::<RawHandle>(value).copied().map(Self::from_raw))
    }
}

impl Reflect for EntityHandle {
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
        *self = <Self as Reflected>::from_reflected(other).ok_or(ReflectError::TypeMismatch)?;
        Ok(())
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visitor.entity(self.raw());
    }
}

/// Implements the reflection of a width of the key of a cell: a scalar of kind `cell_key`,
/// whose carrier is `CellCoords`, checked against the bits of the width.
macro_rules! reflect_cell_key {
    ($ty:ident, $name:literal) => {
        impl Reflected for $ty {
            const VALUE_KIND: ValueKind = ValueKind::CellKey;
            const TYPE_DESC: &'static TypeDesc = &TypeDesc::opaque(
                core::any::TypeId::of::<Self>(),
                $name,
                ValueKind::CellKey,
                Some(boxed_default::<$ty>),
            );

            fn starting() -> Option<Self> {
                Some(Self::default())
            }

            fn from_reflected(value: &dyn Reflect) -> Option<Self> {
                value_as::<Self>(value).copied().or_else(|| {
                    value_as::<CellCoords>(value).and_then(|coords| Self::from_coords(*coords).ok())
                })
            }
        }

        impl Reflect for $ty {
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
                if let Some(same) = value_as::<Self>(other) {
                    *self = *same;
                    return Ok(());
                }
                let coords = value_as::<CellCoords>(other).ok_or(ReflectError::TypeMismatch)?;
                *self = Self::from_coords(*coords).map_err(|_| ReflectError::OutOfRange)?;
                Ok(())
            }

            fn visit(&self, visitor: &mut dyn ValueVisitor) {
                visitor.cell_key(self.to_coords());
            }
        }

        impl Default for $ty {
            /// The cell of level zero at the origin.
            fn default() -> Self {
                // Level zero and the origin fit every width: the fallback is never taken.
                Self::from_coords(CellCoords::default()).unwrap_or(Self(0))
            }
        }
    };
}

reflect_cell_key!(CellKey64, "identity.cell_key_64");
reflect_cell_key!(CellKey128, "identity.cell_key_128");

//! The reflection of the types of the socle, written by hand: the handles of entities and
//! assets, the keys of cells, the identities and the data of the replication. A descriptor
//! written by hand is worth a derived one (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md §3.14).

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

// The wrappers of one field, read and written as that field: `set_from` takes the wrapper or
// the type of its field.
t3dd_reflect::reflect_wrapper!(
    StableIdentity(StableId),
    name = "identity.stable_identity",
    version = SOCLE_TYPE_VERSION,
    starting = none,
    reads = itself_or_field,
);
t3dd_reflect::reflect_wrapper!(
    Name(NameId),
    name = "identity.name",
    version = SOCLE_TYPE_VERSION,
    starting = none,
    reads = itself_or_field,
);
t3dd_reflect::reflect_wrapper!(
    MachineId(u32),
    name = "identity.machine_id",
    version = SOCLE_TYPE_VERSION,
    starting = default,
    reads = itself_or_field,
);
t3dd_reflect::reflect_wrapper!(
    ReplicationGroup(u32),
    name = "identity.replication_group",
    version = SOCLE_TYPE_VERSION,
    starting = default,
    reads = itself_or_field,
);
t3dd_reflect::reflect_wrapper!(
    AssetRef(AssetId),
    name = "identity.asset_ref",
    version = SOCLE_TYPE_VERSION,
    starting = none,
    reads = itself_or_field,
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
const ASSET_HANDLE_BITS: u8 = t3dd_base::exact_u8_of_u32(u64::BITS);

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
        asset_handle_of(value).ok()
    }

    fn refusal_of(value: &dyn Reflect) -> Option<ReflectError> {
        asset_handle_of(value).err()
    }
}

/// An asset handle from a handle, or from the word `visit` gives, as a reader writes a value of
/// its kind: what a field, an item of a list and the inside of an option all take.
fn asset_handle_of(value: &dyn Reflect) -> Result<AssetHandle, ReflectError> {
    if let Some(handle) = value_as::<AssetHandle>(value) {
        return Ok(*handle);
    }
    let word = *value_as::<u64>(value).ok_or(ReflectError::TypeMismatch)?;
    RawHandle::from_word(word)
        .map(AssetHandle::from_raw)
        .ok_or(ReflectError::OutOfRange)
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
        *self = asset_handle_of(other)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The handle of an asset takes back the word it is visited as, whole; a word of no
    /// generation is out of the range of the handles, a value of another kind is not one.
    #[test]
    fn an_asset_handle_takes_back_the_word_it_gives() {
        let handle = AssetHandle::from_raw(t3dd_base::test_support::handle_at(4));
        let mut read = AssetHandle::from_raw(t3dd_base::test_support::handle_at(9));
        assert_eq!(read.set_from(&handle.raw().to_word()), Ok(()));
        assert_eq!(read, handle);
        assert_eq!(read.set_from(&4_u64), Err(ReflectError::OutOfRange));
        assert_eq!(read.set_from(&true), Err(ReflectError::TypeMismatch));
        assert_eq!(read, handle);
    }

    /// An item of a list or the inside of an empty option takes the word of an asset handle
    /// as a field of its type does, and answers the code that field would: a word of no
    /// generation out of range, a value of another kind a mismatch of types; what was there
    /// stays. Fault seen failing (request 69): a list and an empty option that refused the word.
    #[test]
    fn an_asset_handle_takes_its_word_in_a_container() {
        let handle = AssetHandle::from_raw(t3dd_base::test_support::handle_at(4));
        let word = handle.raw().to_word();

        let mut list: Vec<AssetHandle> = Vec::new();
        assert_eq!(list.push_item(&word), Ok(()));
        assert_eq!(list.push_item(&4_u64), Err(ReflectError::OutOfRange));
        assert_eq!(list.push_item(&true), Err(ReflectError::TypeMismatch));
        assert_eq!(list, vec![handle]);

        let mut empty: Option<AssetHandle> = None;
        assert_eq!(empty.set_from(&4_u64), Err(ReflectError::OutOfRange));
        assert_eq!(empty.set_from(&true), Err(ReflectError::TypeMismatch));
        assert_eq!(empty, None);
        assert_eq!(empty.set_from(&word), Ok(()));
        assert_eq!(empty, Some(handle));

        assert_eq!(
            t3dd_reflect::derive_support::made_from::<AssetHandle>(&4_u64),
            Err(ReflectError::OutOfRange)
        );
    }
}

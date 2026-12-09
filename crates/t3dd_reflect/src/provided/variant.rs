//! The carrier of a variant without fields chosen by its name: what the reader makes an
//! enumeration from when a text names it, in a list or an empty optional value.

use super::BITS_64;
use crate::desc::{TypeDesc, ValueKind};
use crate::error::ReflectError;
use crate::reflect::{Reflect, value_as};
use crate::visit::ValueVisitor;

/// A variant without fields chosen by its name, carried by its rank: what the reader gives
/// `Reflected::from_reflected` of an enumeration (through `push_item` or the `set_from` of an
/// empty optional value), once it found the name, or a former name, among the variants.
/// Never read from a text nor written into one: it lives for one call. Its descriptor enters
/// no registry nor catalog.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ChosenVariant {
    /// The rank of the variant, in the descriptor of its enumeration.
    pub rank: usize,
}

impl ChosenVariant {
    /// Its descriptor: an unsigned integer, the rank, under a name of its own; no starting
    /// value, since a rank chosen from nothing would name a variant by chance.
    pub const TYPE_DESC: &'static TypeDesc = &TypeDesc::opaque(
        core::any::TypeId::of::<Self>(),
        "reflect.chosen_variant",
        ValueKind::Int {
            bits: BITS_64,
            signed: false,
        },
        None,
    );
}

impl Reflect for ChosenVariant {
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

    /// Gives its rank.
    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visitor.unsigned(u64::try_from(self.rank).unwrap_or(u64::MAX), BITS_64);
    }
}

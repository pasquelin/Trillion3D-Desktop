//! The provided types: integers, floats, booleans, texts, optional values, lists, arrays;
//! the identities, names, rates and time codes of the foundation; the vectors, matrices and
//! world positions of the maths; the unit of light, and the closed choices of the journal, the
//! memory and the placement of the workers that a setting holds. Each is reflected here, the one crate that
//! may: neither the foundation nor the maths depend on the reflection.

mod base;
mod choice;
mod container;
mod math;
mod primitive;
mod variant;

pub use variant::ChosenVariant;

use crate::error::ReflectError;

// Bits of each integer and float width, as the kinds and the walks carry them: the one
// place of these widths in the crate, each read from its type.

/// Fixed (math): the width of an integer of 8 bits.
const BITS_8: u8 = u8::BITS as u8;
/// Fixed (math): the width of an integer of 16 bits.
const BITS_16: u8 = u16::BITS as u8;
/// Fixed (math): the width of an integer of 32 bits; also of a float of 32 bits, which a
/// field keeps narrowed.
pub(crate) const BITS_32: u8 = u32::BITS as u8;
/// Fixed (math): the width of an integer of 64 bits; also of a float of 64 bits, and of an
/// integer the commands may carry as a decimal text.
pub(crate) const BITS_64: u8 = u64::BITS as u8;

/// Implements the reflection of a scalar type: read and written whole, its `set_from`
/// taking a value of its own type, its walk calling one method of the visitor. Its starting
/// value, `Some(value)` or `None`, is written once: the descriptor boxes the same.
macro_rules! reflect_scalar {
    (
        $(#[$doc:meta])*
        $ty:ty, $name:literal, $kind:expr, Some($starting:expr),
        |$value:ident, $visitor:ident| $visit:expr
    ) => {
        $crate::provided::reflect_scalar!(
            @impl $(#[$doc])* $ty, $name, $kind,
            Some({
                fn boxed() -> Box<dyn $crate::reflect::Reflect> {
                    let value: $ty = $starting;
                    Box::new(value)
                }
                boxed
            }),
            Some($starting),
            |$value, $visitor| $visit
        );
    };
    (
        $(#[$doc:meta])*
        $ty:ty, $name:literal, $kind:expr, None,
        |$value:ident, $visitor:ident| $visit:expr
    ) => {
        $crate::provided::reflect_scalar!(
            @impl $(#[$doc])* $ty, $name, $kind, None, None, |$value, $visitor| $visit
        );
    };
    (
        @impl $(#[$doc:meta])*
        $ty:ty, $name:literal, $kind:expr, $default:expr, $starting:expr,
        |$value:ident, $visitor:ident| $visit:expr
    ) => {
        $(#[$doc])*
        impl $crate::reflect::Reflected for $ty {
            const VALUE_KIND: $crate::desc::ValueKind = $kind;
            const TYPE_DESC: &'static $crate::desc::TypeDesc =
                &$crate::desc::TypeDesc::opaque(
                    core::any::TypeId::of::<Self>(),
                    $name,
                    Self::VALUE_KIND,
                    $default,
                );

            fn starting() -> Option<Self> {
                $starting
            }

            fn from_reflected(value: &dyn $crate::reflect::Reflect) -> Option<Self> {
                $crate::reflect::value_as::<Self>(value).cloned()
            }
        }

        impl $crate::reflect::Reflect for $ty {
            fn type_desc(&self) -> &'static $crate::desc::TypeDesc {
                <Self as $crate::reflect::Reflected>::TYPE_DESC
            }

            fn field(&self, _index: usize) -> Option<&dyn $crate::reflect::Reflect> {
                None
            }

            fn field_mut(&mut self, _index: usize) -> Option<&mut dyn $crate::reflect::Reflect> {
                None
            }

            fn set_from(
                &mut self,
                other: &dyn $crate::reflect::Reflect,
            ) -> Result<(), $crate::error::ReflectError> {
                let other = $crate::reflect::value_as::<Self>(other)
                    .ok_or($crate::error::ReflectError::TypeMismatch)?;
                self.clone_from(other);
                Ok(())
            }

            fn visit(&self, $visitor: &mut dyn $crate::visit::ValueVisitor) {
                let $value = self;
                $visit
            }
        }
    };
}

pub(crate) use reflect_scalar;

/// The count of an array, as the descriptor holds it: saturated at `u32::MAX`, a count no
/// array of the engine reaches.
const fn array_count(count: usize) -> u32 {
    if count > u32::MAX as usize {
        u32::MAX
    } else {
        count as u32
    }
}

/// The resize of a list of `fixed` items: only to its own count.
fn resize_fixed(count: usize, fixed: usize) -> Result<(), ReflectError> {
    match count.cmp(&fixed) {
        core::cmp::Ordering::Equal => Ok(()),
        core::cmp::Ordering::Less => Err(ReflectError::TooShort),
        core::cmp::Ordering::Greater => Err(ReflectError::TooLong),
    }
}

//! The provided types: integers, floats, booleans, texts, optional values, lists, arrays;
//! the identities, names, rates and time codes of the foundation; the vectors, matrices and
//! world positions of the maths. Each is reflected here, the one crate that may: neither the
//! foundation nor the maths depend on the reflection.

mod base;
mod container;
mod math;
mod primitive;

/// Implements the reflection of a scalar type: read and written whole, its `set_from`
/// taking a value of its own type, its walk calling one method of the visitor.
macro_rules! reflect_scalar {
    (
        $(#[$doc:meta])*
        $ty:ty, $name:literal, $kind:expr, $default:expr,
        |$value:ident, $visitor:ident| $visit:expr
    ) => {
        $(#[$doc])*
        impl $crate::reflect::Reflected for $ty {
            const VALUE_KIND: $crate::desc::ValueKind = $kind;
            const TYPE_DESC: &'static $crate::desc::TypeDesc =
                &$crate::desc::TypeDesc::opaque($name, $kind, $default);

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

use reflect_scalar;

/// The count of an array, as the descriptor holds it: saturated at `u32::MAX`, a count no
/// array of the engine reaches.
const fn array_count(count: usize) -> u32 {
    if count > u32::MAX as usize {
        u32::MAX
    } else {
        count as u32
    }
}

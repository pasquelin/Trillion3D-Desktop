//! The comparison of the tracked writes (docs/design/ecs.md §3.6, amendment 24 point 6): two
//! values are the same when every field has the same bits. Every field is compared, joined by
//! `&`, never `&&`: the comparison of a row has no branch, and the tracked slice that marks
//! only the rows whose value changed vectorises. The floats are compared by their bits: a NaN
//! written back with its own bits marks nothing, and `-0.0` and `+0.0` differ, so they mark.
//!
//! `#[derive(Component)]` implements it (unless `no_same_bits`), `#[derive(SameBits)]` for the
//! types nested in a component; the types the reflection provides have it here.

use core::mem;
use core::num::NonZeroU32;

use t3dd_base::{
    AssetId, ColorSpace, NameKey, NanoDuration, Nanos, PhotometricUnit, Rate, RawHandle, StableId,
    TickIndex, Timecode, TimecodeFormat,
};
use t3dd_collections::NameId;
use t3dd_math::{Mat3, Mat4, Quat, Vec3, Vec4, WorldPosition};
use t3dd_reflect::CellCoords;

use crate::entity::EntityHandle;
use crate::identity::{AssetHandle, AssetRef, MachineId, ObjectLink};

/// Two values with the same bits, every field compared without short-circuit: what the tracked
/// writes compare (`ChunkWrite::write_tracked`, `write_tracked_with`,
/// `TrackedMut::set_if_changed`). Not a condition of `Component`: a type that never goes
/// through these three methods needs none.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be compared bit by bit",
    note = "derive `SameBits` on it, or mark the component `no_same_bits`"
)]
pub trait SameBits {
    /// Whether `self` and `other` have the same bits, field by field.
    fn same_bits(&self, other: &Self) -> bool;
}

/// The types of one value whose equality is the equality of their bits: integers, booleans,
/// characters and texts, compared by the language, never by a derived equality.
macro_rules! same_bits_by_equality {
    ($($ty:ty),* $(,)?) => {
        $(
            impl $crate::query::SameBits for $ty {
                #[inline]
                fn same_bits(&self, other: &Self) -> bool {
                    self == other
                }
            }
        )*
    };
}

same_bits_by_equality!(
    bool,
    char,
    u8,
    u16,
    u32,
    u64,
    u128,
    usize,
    i8,
    i16,
    i32,
    i64,
    i128,
    isize,
    NonZeroU32,
    str,
    String,
    Box<str>,
);

/// The types of the socle compared by their parts, every part compared and joined by `&`,
/// never `&&`: `wrapping` for the types of one unnamed field, `fields` by their public
/// fields, `accessors` by the methods that read their parts. Used too by the components of
/// the socle written by hand (`identity`).
macro_rules! same_bits_by_parts {
    (wrapping $($ty:ty),+ $(,)?) => {
        $(
            impl $crate::query::SameBits for $ty {
                #[inline]
                fn same_bits(&self, other: &Self) -> bool {
                    $crate::query::SameBits::same_bits(&self.0, &other.0)
                }
            }
        )+
    };
    (fields $ty:ty { $first:ident $(, $field:ident)* $(,)? }) => {
        impl $crate::query::SameBits for $ty {
            #[inline]
            fn same_bits(&self, other: &Self) -> bool {
                $crate::query::SameBits::same_bits(&self.$first, &other.$first)
                    $(& $crate::query::SameBits::same_bits(&self.$field, &other.$field))*
            }
        }
    };
    (accessors $ty:ty { $first:ident $(, $method:ident)* $(,)? }) => {
        impl $crate::query::SameBits for $ty {
            #[inline]
            fn same_bits(&self, other: &Self) -> bool {
                self.$first().same_bits(&other.$first())
                    $(& self.$method().same_bits(&other.$method()))*
            }
        }
    };
}

pub(crate) use same_bits_by_parts;

same_bits_by_parts!(wrapping Nanos, NanoDuration, TickIndex, MachineId, AssetRef);
same_bits_by_parts!(accessors StableId { to_bits });
same_bits_by_parts!(accessors AssetId { to_bits });
same_bits_by_parts!(accessors NameId { raw });
same_bits_by_parts!(accessors NameKey { as_str });
same_bits_by_parts!(accessors RawHandle { index, generation });
same_bits_by_parts!(accessors EntityHandle { raw });
same_bits_by_parts!(accessors AssetHandle { raw });
same_bits_by_parts!(accessors Rate { num, den });
same_bits_by_parts!(fields Timecode { hours, minutes, seconds, frames });
same_bits_by_parts!(fields TimecodeFormat { rate, drop_frame });
same_bits_by_parts!(fields CellCoords { level, x, y, z });
// The types of the socle a component may hold (amendment 24 point 13).
same_bits_by_parts!(fields ObjectLink { document, object });

/// The labels of one case each, and the case that names a space: the same case, then the same
/// name, both compared.
impl SameBits for ColorSpace {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        let names = match (self, other) {
            (ColorSpace::Named(left), ColorSpace::Named(right)) => left.same_bits(right),
            _ => true,
        };
        (mem::discriminant(self) == mem::discriminant(other)) & names
    }
}

/// A label of one case: the same case.
impl SameBits for PhotometricUnit {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        mem::discriminant(self) == mem::discriminant(other)
    }
}

impl SameBits for f32 {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}

impl SameBits for f64 {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}

impl<T: SameBits, const N: usize> SameBits for [T; N] {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        // A fold, not `all`: every element compared, the loop without a branch.
        self.iter()
            .zip(other)
            .fold(true, |same, (left, right)| same & left.same_bits(right))
    }
}

impl<T: SameBits> SameBits for Option<T> {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        match (self, other) {
            (Some(left), Some(right)) => left.same_bits(right),
            (None, None) => true,
            _ => false,
        }
    }
}

impl<T: SameBits> SameBits for Vec<T> {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        self.as_slice().same_bits_slice(other.as_slice())
    }
}

impl<T: SameBits> SameBits for Box<[T]> {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        (**self).same_bits_slice(other)
    }
}

/// The comparison of two slices, element by element, their lengths first.
trait SliceSameBits<T> {
    /// Whether the two slices have the same length and the same bits.
    fn same_bits_slice(&self, other: &[T]) -> bool;
}

impl<T: SameBits> SliceSameBits<T> for [T] {
    fn same_bits_slice(&self, other: &[T]) -> bool {
        self.len() == other.len()
            && self
                .iter()
                .zip(other)
                .fold(true, |same, (left, right)| same & left.same_bits(right))
    }
}

/// The tuples, from the longest down to one element: every element, without short-circuit.
/// Each element is named twice, in `self` and in `other`; the longest tuple listed is the
/// longest that has the comparison.
macro_rules! same_bits_tuples {
    () => {};
    (
        $head:ident $head_left:ident $head_right:ident
        $(, $element:ident $left:ident $right:ident)*
    ) => {
        impl<$head: SameBits $(, $element: SameBits)*> SameBits for ($head, $($element,)*) {
            #[inline]
            fn same_bits(&self, other: &Self) -> bool {
                let ($head_left, $($left,)*) = self;
                let ($head_right, $($right,)*) = other;
                $head_left.same_bits($head_right) $(& $left.same_bits($right))*
            }
        }
        same_bits_tuples!($($element $left $right),*);
    };
}

same_bits_tuples!(
    A a_left a_right,
    B b_left b_right,
    C c_left c_right,
    D d_left d_right,
    E e_left e_right,
    F f_left f_right,
    G g_left g_right,
    H h_left h_right
);

impl SameBits for Vec3 {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        self.x.same_bits(&other.x) & self.y.same_bits(&other.y) & self.z.same_bits(&other.z)
    }
}

impl SameBits for Vec4 {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        self.x.same_bits(&other.x)
            & self.y.same_bits(&other.y)
            & self.z.same_bits(&other.z)
            & self.w.same_bits(&other.w)
    }
}

impl SameBits for Quat {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        self.x.same_bits(&other.x)
            & self.y.same_bits(&other.y)
            & self.z.same_bits(&other.z)
            & self.w.same_bits(&other.w)
    }
}

impl SameBits for Mat3 {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        self.x_axis.same_bits(&other.x_axis)
            & self.y_axis.same_bits(&other.y_axis)
            & self.z_axis.same_bits(&other.z_axis)
    }
}

impl SameBits for Mat4 {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        self.x_axis.same_bits(&other.x_axis)
            & self.y_axis.same_bits(&other.y_axis)
            & self.z_axis.same_bits(&other.z_axis)
            & self.w_axis.same_bits(&other.w_axis)
    }
}

impl SameBits for WorldPosition {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        self.to_array().same_bits(&other.to_array())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_compare_by_their_bits() {
        let nan = f32::from_bits(0x7FC0_0001);
        assert!(nan.same_bits(&f32::from_bits(0x7FC0_0001)));
        assert!(!nan.same_bits(&f32::from_bits(0x7FC0_0002)));
        assert!(!0.0_f64.same_bits(&-0.0));
        assert!(1.5_f64.same_bits(&1.5));
        let a = Vec3::new(1.0, nan, -0.0);
        assert!(a.same_bits(&a));
        assert!(!a.same_bits(&Vec3::new(1.0, nan, 0.0)));
        assert!(vec![1_u8, 2].same_bits(&vec![1, 2]));
        assert!(!vec![1_u8, 2].same_bits(&vec![1]));
        assert!((1_u8, 2.0_f32).same_bits(&(1, 2.0)));
        assert!(Some(-0.0_f32).same_bits(&Some(-0.0)));
        assert!(!Some(-0.0_f32).same_bits(&None));
    }

    #[test]
    fn every_part_of_a_type_of_the_socle_is_compared() -> Result<(), t3dd_base::BaseError> {
        // Each type, then the same with one part changed: the last part as much as the first.
        let one = NonZeroU32::MIN;
        let two = one.saturating_add(1);
        let handle = RawHandle::new(3, one);
        assert!(handle.same_bits(&RawHandle::new(3, one)));
        assert!(!handle.same_bits(&RawHandle::new(4, one)));
        assert!(!handle.same_bits(&RawHandle::new(3, two)));
        let rate = Rate::new(30_000, 1001)?;
        assert!(rate.same_bits(&Rate::new(30_000, 1001)?));
        assert!(!rate.same_bits(&Rate::new(30_000, 1003)?));
        let code = Timecode {
            hours: 1,
            minutes: 2,
            seconds: 3,
            frames: 4,
        };
        assert!(code.same_bits(&code));
        assert!(!code.same_bits(&Timecode { frames: 5, ..code }));
        let format = TimecodeFormat {
            rate,
            drop_frame: false,
        };
        assert!(!format.same_bits(&TimecodeFormat {
            drop_frame: true,
            ..format
        }));
        let cell = CellCoords {
            level: 1,
            x: 2,
            y: 3,
            z: 4,
        };
        assert!(!cell.same_bits(&CellCoords { z: 5, ..cell }));
        let link = ObjectLink {
            document: StableId::from_bits(1),
            object: StableId::from_bits(2),
        };
        assert!(link.same_bits(&link));
        assert!(!link.same_bits(&ObjectLink {
            object: StableId::from_bits(3),
            ..link
        }));
        let named = ColorSpace::Named(NameKey::new("studio")?);
        assert!(named.same_bits(&ColorSpace::Named(NameKey::new("studio")?)));
        assert!(!named.same_bits(&ColorSpace::Named(NameKey::new("stage")?)));
        assert!(!named.same_bits(&ColorSpace::Srgb));
        assert!(ColorSpace::Srgb.same_bits(&ColorSpace::Srgb));
        assert!(!ColorSpace::Srgb.same_bits(&ColorSpace::LinearSrgb));
        assert!(!PhotometricUnit::Luminance.same_bits(&PhotometricUnit::Exposure));
        Ok(())
    }

    #[test]
    fn every_element_of_a_tuple_is_compared() {
        let one = (1_u8,);
        assert!(one.same_bits(&(1,)));
        assert!(!one.same_bits(&(2,)));
        let eight = (1_u8, 2_u8, 3_u8, 4_u8, 5_u8, 6_u8, 7_u8, 8_u8);
        assert!(eight.same_bits(&eight));
        assert!(!eight.same_bits(&(0, 2, 3, 4, 5, 6, 7, 8)));
        assert!(!eight.same_bits(&(1, 2, 3, 4, 5, 6, 7, 0)));
    }
}

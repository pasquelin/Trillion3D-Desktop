//! The comparison of the tracked writes (docs/design/ecs.md §3.6, amendment 24 point 6): two
//! values are the same when every field has the same bits. Every field is compared, joined by
//! `&`, never `&&`: the comparison of a row has no branch, and the tracked slice that marks
//! only the rows whose value changed vectorises. The floats are compared by their bits: a NaN
//! written back with its own bits marks nothing, and `-0.0` and `+0.0` differ, so they mark.
//!
//! `#[derive(Component)]` implements it (unless `no_same_bits`), `#[derive(SameBits)]` for the
//! types nested in a component; the types the reflection provides have it here.

use t3dd_base::{
    AssetId, ColorSpace, NameKey, NanoDuration, Nanos, PhotometricUnit, Rate, RawHandle, StableId,
    TickIndex, Timecode, TimecodeFormat,
};
use t3dd_collections::NameId;
use t3dd_math::{Mat3, Mat4, Quat, Vec3, Vec4, WorldPosition};
use t3dd_reflect::CellCoords;

use crate::entity::EntityHandle;
use crate::identity::{AssetHandle, AssetRef, CellKey64, CellKey128, MachineId, ObjectLink};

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

/// The types whose equality is the equality of their bits: integers, booleans, characters,
/// texts, and the foundation types made of them (no float inside). Used too by the components
/// of the socle written by hand (`identity`).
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

pub(crate) use same_bits_by_equality;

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
    String,
    Box<str>,
    NameId,
    NameKey,
    StableId,
    RawHandle,
    AssetId,
    Rate,
    Timecode,
    TimecodeFormat,
    CellCoords,
    Nanos,
    NanoDuration,
    TickIndex,
    ColorSpace,
    PhotometricUnit,
    EntityHandle,
    // The types of the socle a component may hold (amendment 24 point 13).
    ObjectLink,
    MachineId,
    AssetRef,
    AssetHandle,
    CellKey64,
    CellKey128,
);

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

/// The tuples up to eight: every element, without short-circuit.
macro_rules! same_bits_tuple {
    ($(($element:ident, $at:tt)),+) => {
        impl<$($element: SameBits),+> SameBits for ($($element,)+) {
            #[inline]
            fn same_bits(&self, other: &Self) -> bool {
                true $(& self.$at.same_bits(&other.$at))+
            }
        }
    };
}

same_bits_tuple!((A, 0));
same_bits_tuple!((A, 0), (B, 1));
same_bits_tuple!((A, 0), (B, 1), (C, 2));
same_bits_tuple!((A, 0), (B, 1), (C, 2), (D, 3));
same_bits_tuple!((A, 0), (B, 1), (C, 2), (D, 3), (E, 4));
same_bits_tuple!((A, 0), (B, 1), (C, 2), (D, 3), (E, 4), (F, 5));
same_bits_tuple!((A, 0), (B, 1), (C, 2), (D, 3), (E, 4), (F, 5), (G, 6));
same_bits_tuple!(
    (A, 0),
    (B, 1),
    (C, 2),
    (D, 3),
    (E, 4),
    (F, 5),
    (G, 6),
    (H, 7)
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
}

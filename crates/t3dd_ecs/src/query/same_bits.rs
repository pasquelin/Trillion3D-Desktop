//! The comparison of the tracked writes (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6, `011-api-publique.md` precision 24 point 6): two
//! values are the same when every field has the same bits. Every field is compared, joined by
//! `&`, never `&&`: the comparison of a row has no branch, and the tracked slice that marks
//! only the rows whose value changed vectorises. The floats are compared by their bits: a NaN
//! written back with its own bits marks nothing, and `-0.0` and `+0.0` differ, so they mark.
//!
//! `#[derive(Component)]` implements it (unless `no_same_bits`), `#[derive(SameBits)]` for the
//! types nested in a component; the types the reflection provides have it here.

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
/// characters and owned texts (`String`, `Box<str>`), compared by the language, never by a
/// derived equality.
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
    String,
    Box<str>,
);

/// The types of the socle compared by their parts, every part compared and joined by `&`,
/// never `&&`: `wrapping` for the types of one unnamed field, `fields` by their public
/// fields, `accessors` by the methods that read their parts, each giving its part by value.
/// Each part is compared by the path of the trait, never as a method: a module that calls the
/// macro needs no import. Used too by the components of the socle written by hand
/// (`identity`).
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
                // Opened whole: a field added to the type and not listed does not compile.
                let Self { $first, $($field),* } = self;
                $crate::query::SameBits::same_bits($first, &other.$first)
                    $(& $crate::query::SameBits::same_bits($field, &other.$field))*
            }
        }
    };
    (accessors $ty:ty { $first:ident $(, $method:ident)* $(,)? }) => {
        impl $crate::query::SameBits for $ty {
            #[inline]
            fn same_bits(&self, other: &Self) -> bool {
                $crate::query::SameBits::same_bits(&self.$first(), &other.$first())
                    $(& $crate::query::SameBits::same_bits(&self.$method(), &other.$method()))*
            }
        }
    };
}

pub(crate) use same_bits_by_parts;

same_bits_by_parts!(wrapping Nanos, NanoDuration, TickIndex, MachineId, AssetRef);
same_bits_by_parts!(accessors StableId { to_bits });
same_bits_by_parts!(accessors AssetId { to_bits });
same_bits_by_parts!(accessors NameId { raw });
same_bits_by_parts!(accessors RawHandle { index, generation });
same_bits_by_parts!(accessors EntityHandle { raw });
same_bits_by_parts!(accessors AssetHandle { raw });
same_bits_by_parts!(accessors Rate { num, den });
same_bits_by_parts!(fields Timecode { hours, minutes, seconds, frames });
same_bits_by_parts!(fields TimecodeFormat { rate, drop_frame });
same_bits_by_parts!(fields CellCoords { level, x, y, z });
// The types of the socle a component may hold (`011-api-publique.md` precision 24 point 13).
same_bits_by_parts!(fields ObjectLink { document, object });

// A key is a block of bytes, not fields: one comparison of its memory, no float in it.
impl SameBits for NameKey {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        self.padded_bytes() == other.padded_bytes()
    }
}

/// The labels of one case each: the same case. The case that names a space: the same name.
/// One arm per case of `self`, without a wildcard: a case added, or one that would carry a
/// value, does not compile until it has its own comparison. The named case compares the names
/// only when both are named: the one branch here, kept because without it every comparison
/// would copy the 31 bytes of a name.
impl SameBits for ColorSpace {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        use ColorSpace::{
            Aces20651, AcesCg, CieXyzD65, DisplayP3, LinearDisplayP3, LinearSrgb, Named,
            Rec2020Linear, Rec2100Hlg, Rec2100Pq, Srgb,
        };
        match self {
            Srgb => matches!(other, Srgb),
            LinearSrgb => matches!(other, LinearSrgb),
            DisplayP3 => matches!(other, DisplayP3),
            LinearDisplayP3 => matches!(other, LinearDisplayP3),
            Rec2020Linear => matches!(other, Rec2020Linear),
            Rec2100Pq => matches!(other, Rec2100Pq),
            Rec2100Hlg => matches!(other, Rec2100Hlg),
            AcesCg => matches!(other, AcesCg),
            Aces20651 => matches!(other, Aces20651),
            CieXyzD65 => matches!(other, CieXyzD65),
            Named(left) => matches!(other, Named(right) if left.same_bits(right)),
        }
    }
}

/// A label of one case: the same case. One arm per case of `self`, without a wildcard: a case
/// added, or one that would carry a value, does not compile until it has its own comparison.
impl SameBits for PhotometricUnit {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        use PhotometricUnit::{Exposure, Illuminance, Luminance, LuminousFlux, LuminousIntensity};
        match self {
            LuminousFlux => matches!(other, LuminousFlux),
            LuminousIntensity => matches!(other, LuminousIntensity),
            Illuminance => matches!(other, Illuminance),
            Luminance => matches!(other, Luminance),
            Exposure => matches!(other, Exposure),
        }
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

/// Fixed (structure): the bytes of a list compared together without a branch, four vectors of
/// 128 bits, what the standard library searches a slice by. A list has any length, where a row
/// has a few fields: the comparison stops after the first run that differs, and each run still
/// vectorises. In bytes, so that what is compared past a difference is bounded whatever the type.
const BYTES_PER_RUN: usize = 64;

/// The elements of a run of a list of `T`: one at least.
const fn elements_per_run<T>() -> usize {
    match BYTES_PER_RUN.checked_div(size_of::<T>()) {
        None | Some(0) => 1,
        Some(elements) => elements,
    }
}

impl<T: SameBits> SliceSameBits<T> for [T] {
    fn same_bits_slice(&self, other: &[T]) -> bool {
        let run = const { elements_per_run::<T>() };
        self.len() == other.len()
            && self
                .chunks(run)
                .zip(other.chunks(run))
                .all(|(left, right)| {
                    left.iter()
                        .zip(right)
                        .fold(true, |same, (left, right)| same & left.same_bits(right))
                })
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

same_bits_by_parts!(fields Vec3 { x, y, z });
same_bits_by_parts!(fields Vec4 { x, y, z, w });
same_bits_by_parts!(fields Quat { x, y, z, w });
same_bits_by_parts!(fields Mat3 { x_axis, y_axis, z_axis });
same_bits_by_parts!(fields Mat4 { x_axis, y_axis, z_axis, w_axis });

impl SameBits for WorldPosition {
    #[inline]
    fn same_bits(&self, other: &Self) -> bool {
        self.to_array().same_bits(&other.to_array())
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::NAME_KEY_MAX_BYTES;
    use t3dd_base::test_support::{Outcome, handle_at, handle_at_generation};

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
        let handle = handle_at(3);
        assert!(handle.same_bits(&handle_at(3)));
        assert!(!handle.same_bits(&handle_at(4)));
        assert!(!handle.same_bits(&handle_at_generation(3, 2)));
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
        Ok(())
    }

    #[test]
    fn labels_are_the_same_only_for_the_same_case() -> Result<(), t3dd_base::BaseError> {
        let spaces = [
            ColorSpace::Srgb,
            ColorSpace::LinearSrgb,
            ColorSpace::DisplayP3,
            ColorSpace::LinearDisplayP3,
            ColorSpace::Rec2020Linear,
            ColorSpace::Rec2100Pq,
            ColorSpace::Rec2100Hlg,
            ColorSpace::AcesCg,
            ColorSpace::Aces20651,
            ColorSpace::CieXyzD65,
            ColorSpace::Named(NameKey::new("studio")?),
        ];
        same_only_to_itself(&spaces);
        same_only_to_itself(&PhotometricUnit::ALL);
        Ok(())
    }

    /// Each value of `values` is the same as itself and differs from every other.
    fn same_only_to_itself<T: SameBits + core::fmt::Debug>(values: &[T]) {
        for (i, left) in values.iter().enumerate() {
            for (j, right) in values.iter().enumerate() {
                assert_eq!(left.same_bits(right), i == j, "{left:?} and {right:?}");
            }
        }
    }

    #[test]
    fn values_of_one_part_compare_their_value() {
        differs(true, false);
        differs('a', 'b');
        differs(u128::MAX, u128::MAX - 1);
        differs(i128::MIN, i128::MIN + 1);
        differs(String::from("studio"), String::from("stage"));
        differs(String::from("studio"), String::from("studi"));
        differs(Box::<str>::from("studio"), Box::<str>::from("stage"));
        differs(Box::<str>::from("studio"), Box::<str>::from("studio_log"));
    }

    #[test]
    fn sequences_compare_their_length_and_every_element() {
        let boxed = Box::<[f32]>::from([1.0, -0.0]);
        assert!(boxed.same_bits(&Box::from([1.0, -0.0])));
        differs(boxed.clone(), Box::from([1.0, 0.0]));
        differs(boxed, Box::from([1.0]));
        let empty_boxed = Box::<[u8]>::from([]);
        assert!(empty_boxed.same_bits(&Box::from([])));
        assert!(!empty_boxed.same_bits(&Box::from([0])));
        let empty: Vec<u8> = Vec::new();
        assert!(empty.same_bits(&Vec::new()));
        assert!(!empty.same_bits(&vec![0]));
        assert!(!vec![0_u8].same_bits(&empty));
        let none: [f32; 0] = [];
        assert!(none.same_bits(&[]));
        differs([1.0_f32, 2.0], [1.0, -2.0]);
    }

    #[test]
    fn signalling_and_quiet_nans_differ() {
        // The same payload, the quiet bit alone apart: two NaNs, not the same bits.
        let signalling = f32::from_bits(0x7F80_0001);
        let quiet = f32::from_bits(0x7FC0_0001);
        assert!(signalling.is_nan() && quiet.is_nan());
        differs(signalling, quiet);
        let signalling = f64::from_bits(0x7FF0_0000_0000_0001);
        let quiet = f64::from_bits(0x7FF8_0000_0000_0001);
        assert!(signalling.is_nan() && quiet.is_nan());
        differs(signalling, quiet);
    }

    /// `one` is the same as itself and differs from `other`.
    fn differs<T: SameBits>(one: T, other: T) {
        assert!(one.same_bits(&one));
        assert!(!one.same_bits(&other));
    }

    #[test]
    fn every_type_of_one_part_compares_its_part() -> Outcome {
        use crate::identity::{
            Authority, CellKey64, CellKey128, Name, Predicted, ReplicationGroup, StableIdentity,
        };
        differs(Nanos(1), Nanos(2));
        differs(NanoDuration(1), NanoDuration(2));
        differs(TickIndex(1), TickIndex(2));
        differs(MachineId(1), MachineId(2));
        differs(
            AssetRef(AssetId::from_bits(1)),
            AssetRef(AssetId::from_bits(2)),
        );
        differs(StableId::from_bits(1), StableId::from_bits(2));
        differs(AssetId::from_bits(1), AssetId::from_bits(2));
        let (first, second) = (
            t3dd_collections::intern("first")?,
            t3dd_collections::intern("second")?,
        );
        differs(first, second);
        differs(
            EntityHandle::from_raw(handle_at(1)),
            EntityHandle::from_raw(handle_at(2)),
        );
        differs(
            AssetHandle::from_raw(handle_at(1)),
            AssetHandle::from_raw(handle_at(2)),
        );
        differs(CellKey64::new(1, 2, 3, 4)?, CellKey64::new(1, 2, 3, 5)?);
        differs(CellKey128::new(1, 2, 3, 4)?, CellKey128::new(1, 2, 3, 5)?);
        differs(
            StableIdentity(StableId::from_bits(1)),
            StableIdentity(StableId::from_bits(2)),
        );
        differs(Name(first), Name(second));
        differs(ReplicationGroup(1), ReplicationGroup(2));
        differs(
            Authority {
                owner: MachineId(1),
            },
            Authority {
                owner: MachineId(2),
            },
        );
        assert!(Predicted.same_bits(&Predicted));
        Ok(())
    }

    #[test]
    fn name_keys_compare_their_whole_text() -> Result<(), t3dd_base::BaseError> {
        let key = NameKey::new("studio")?;
        assert!(key.same_bits(&NameKey::new("studio")?));
        // Another text of the same length, and the same prefix at other lengths.
        for other in ["stadio", "studi", "studio_log"] {
            differs(key, NameKey::new(other)?);
            differs(
                ColorSpace::Named(key),
                ColorSpace::Named(NameKey::new(other)?),
            );
        }
        // The longest keys, apart by their last byte alone: the whole block is compared.
        let longest = "a".repeat(NAME_KEY_MAX_BYTES);
        let last_apart = "a".repeat(NAME_KEY_MAX_BYTES - 1) + "b";
        differs(NameKey::new(&longest)?, NameKey::new(&last_apart)?);
        differs(
            ColorSpace::Named(NameKey::new(&longest)?),
            ColorSpace::Named(NameKey::new(&last_apart)?),
        );
        Ok(())
    }

    #[test]
    fn every_part_of_a_vector_a_rotation_and_a_matrix_is_compared() {
        let vector = Vec4 {
            x: 1.0,
            y: 2.0,
            z: 3.0,
            w: 4.0,
        };
        for other in [
            Vec4 { x: 0.0, ..vector },
            Vec4 { y: 0.0, ..vector },
            Vec4 { z: 0.0, ..vector },
            Vec4 { w: 0.0, ..vector },
        ] {
            differs(vector, other);
        }
        let rotation = Quat {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            w: 1.0,
        };
        for other in [
            Quat { x: 1.0, ..rotation },
            Quat { y: 1.0, ..rotation },
            Quat { z: 1.0, ..rotation },
            Quat { w: 0.0, ..rotation },
        ] {
            differs(rotation, other);
        }
        let axis = Vec3::new(1.0, 2.0, 3.0);
        let apart = Vec3::new(1.0, 2.0, -3.0);
        let three = Mat3 {
            x_axis: axis,
            y_axis: axis,
            z_axis: axis,
        };
        for other in [
            Mat3 {
                x_axis: apart,
                ..three
            },
            Mat3 {
                y_axis: apart,
                ..three
            },
            Mat3 {
                z_axis: apart,
                ..three
            },
        ] {
            differs(three, other);
        }
        let four = Mat4 {
            x_axis: vector,
            y_axis: vector,
            z_axis: vector,
            w_axis: vector,
        };
        let far = Vec4 { w: -4.0, ..vector };
        for other in [
            Mat4 {
                x_axis: far,
                ..four
            },
            Mat4 {
                y_axis: far,
                ..four
            },
            Mat4 {
                z_axis: far,
                ..four
            },
            Mat4 {
                w_axis: far,
                ..four
            },
        ] {
            differs(four, other);
        }
    }

    /// Checks the tuple of the elements `$at`: the same as itself, and different as soon as
    /// any one of its elements is.
    macro_rules! each_element_compared {
        ($($at:tt)+) => {{
            let base = ($({
                let _ = $at;
                0_u8
            },)+);
            assert!(base.same_bits(&base));
            $(
                let mut changed = base;
                changed.$at = 1;
                assert!(!base.same_bits(&changed), "element {} of {:?}", $at, base);
            )+
        }};
    }

    #[test]
    fn every_element_of_a_tuple_is_compared() {
        each_element_compared!(0);
        each_element_compared!(0 1);
        each_element_compared!(0 1 2);
        each_element_compared!(0 1 2 3);
        each_element_compared!(0 1 2 3 4);
        each_element_compared!(0 1 2 3 4 5);
        each_element_compared!(0 1 2 3 4 5 6);
        each_element_compared!(0 1 2 3 4 5 6 7);
    }

    /// A number that counts the comparisons of its kind made on the thread.
    struct Counted(u32);

    std::thread_local! {
        static COMPARED: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
    }

    impl SameBits for Counted {
        fn same_bits(&self, other: &Self) -> bool {
            COMPARED.set(COMPARED.get() + 1);
            self.0 == other.0
        }
    }

    /// Two long lists that differ are told apart without reading past the run that differs;
    /// whole when they are the same, and wherever the difference is.
    #[test]
    fn a_long_list_is_compared_up_to_the_run_that_differs() {
        let run = elements_per_run::<Counted>();
        assert_eq!(run * size_of::<Counted>(), BYTES_PER_RUN);
        assert_eq!(elements_per_run::<[Counted; 100]>(), 1);
        let length = run * 100 + 3;
        let list = |changed: Option<usize>| -> Vec<Counted> {
            (0..length)
                .map(|at| Counted(u32::from(Some(at) == changed)))
                .collect()
        };
        let base = list(None);
        COMPARED.set(0);
        assert!(!base.same_bits(&list(Some(0))));
        assert_eq!(COMPARED.take(), run);
        assert!(base.same_bits(&list(None)));
        assert_eq!(COMPARED.take(), length);
        for changed in [run - 1, run, length - 1] {
            assert!(!base.same_bits(&list(Some(changed))), "element {changed}");
        }
        assert!(!base.same_bits(&Vec::new()));
    }
}

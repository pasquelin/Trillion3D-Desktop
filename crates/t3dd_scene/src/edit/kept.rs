//! A value a step keeps: the old value of a field, read through the reflection. A value of
//! the common kinds a gesture writes (a number, a flag, an identity, a vector or a rotation
//! of the maths, a position in the world, a small array of floats) is kept by value inside
//! the step, without an allocation of its own; any other value is copied whole, through its
//! starting value and the reflection (one allocation, and those of its texts and lists).

use t3dd_base::{AssetId, StableId};
use t3dd_math::{Quat, Vec3, Vec4, WorldPosition};
use t3dd_reflect::{Reflect, ReflectError, copy_value, value_as};

/// A value kept by a step.
pub(crate) enum KeptValue {
    /// A value of a common kind, by value.
    Plain(Plain),
    /// Any other value, copied.
    Copied(Box<dyn Reflect>),
}

/// Declares `Plain`, its reading from a reflected value, and its writing back.
macro_rules! plain_values {
    ($($variant:ident($ty:ty)),+ $(,)?) => {
        /// A value of a common kind, held by value.
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub(crate) enum Plain {
            $(
                #[doc = concat!("A `", stringify!($ty), "`.")]
                $variant($ty),
            )+
        }

        impl Plain {
            /// `value` when it is of one of the kinds held by value.
            fn of(value: &dyn Reflect) -> Option<Self> {
                $(
                    if let Some(found) = value_as::<$ty>(value) {
                        return Some(Self::$variant(*found));
                    }
                )+
                None
            }

            /// Writes the value into `target`, a value of the same type.
            fn put(&self, target: &mut dyn Reflect) -> Result<(), ReflectError> {
                match self {
                    $(Self::$variant(value) => target.set_from(value),)+
                }
            }
        }
    };
}

plain_values!(
    Bool(bool),
    I8(i8),
    I16(i16),
    I32(i32),
    I64(i64),
    U8(u8),
    U16(u16),
    U32(u32),
    U64(u64),
    F32(f32),
    F64(f64),
    Id(StableId),
    Asset(AssetId),
    Vec3(Vec3),
    Vec4(Vec4),
    Quat(Quat),
    Position(WorldPosition),
    F32x2([f32; 2]),
    F32x3([f32; 3]),
    F32x4([f32; 4]),
    F64x3([f64; 3]),
);

impl KeptValue {
    /// A copy of `value`. A value of another kind than the common ones needs a starting value
    /// to be copied (`NoDefault` otherwise).
    pub(crate) fn of(value: &dyn Reflect) -> Result<Self, ReflectError> {
        match Plain::of(value) {
            Some(plain) => Ok(Self::Plain(plain)),
            None => Self::copied(value),
        }
    }

    /// `value` held by value, when it is of one of the common kinds.
    pub(crate) fn plain(value: &dyn Reflect) -> Option<Plain> {
        Plain::of(value)
    }

    /// A copy of `value`, whole, whatever its kind: what a component kept is (`reflect` reads
    /// it). `NoDefault` for a type without a starting value.
    pub(crate) fn copied(value: &dyn Reflect) -> Result<Self, ReflectError> {
        let make = value
            .type_desc()
            .default_value
            .ok_or(ReflectError::NoDefault)?;
        let mut copy = make();
        copy_value(&mut *copy, value)?;
        Ok(Self::Copied(copy))
    }

    /// The value copied whole; `None` for a value held by value.
    pub(crate) fn reflect(&self) -> Option<&dyn Reflect> {
        match self {
            Self::Plain(_) => None,
            Self::Copied(copy) => Some(&**copy),
        }
    }

    /// Writes the value kept into `target`, a value of the same type.
    pub(crate) fn put(&self, target: &mut dyn Reflect) -> Result<(), ReflectError> {
        match self {
            Self::Plain(plain) => plain.put(target),
            Self::Copied(copy) => copy_value(target, &**copy),
        }
    }

    /// Whether the value is held by value, without an allocation of its own.
    #[cfg(test)]
    pub(crate) fn is_plain(&self) -> bool {
        matches!(self, Self::Plain(_))
    }

    /// The bytes the value costs, beyond the step that holds it: what the history counts.
    pub(crate) fn bytes(&self) -> usize {
        match self {
            Self::Plain(_) => 0,
            // The size of the copy itself; its texts and lists are not walked.
            Self::Copied(copy) => size_of_val(&**copy),
        }
    }

    /// A copy of this value.
    pub(crate) fn duplicate(&self) -> Result<Self, ReflectError> {
        match self {
            Self::Plain(plain) => Ok(Self::Plain(*plain)),
            Self::Copied(copy) => Self::copied(&**copy),
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;

    use super::*;

    #[test]
    fn a_common_value_is_kept_by_value_and_written_back() -> Outcome {
        let kept = KeptValue::of(&Vec3::new(1.0, 2.0, 3.0))?;
        assert!(kept.is_plain());
        let mut target = Vec3::new(0.0, 0.0, 0.0);
        kept.put(&mut target)?;
        assert_eq!(target, Vec3::new(1.0, 2.0, 3.0));
        Ok(())
    }

    #[test]
    fn another_value_is_copied_whole() -> Outcome {
        let kept = KeptValue::of(&String::from("crate"))?;
        assert!(!kept.is_plain());
        let mut target = String::new();
        kept.duplicate()?.put(&mut target)?;
        assert_eq!(target, "crate");
        Ok(())
    }
}

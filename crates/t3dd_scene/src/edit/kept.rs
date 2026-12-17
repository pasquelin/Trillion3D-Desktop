//! A value a step keeps: the old value of a field, read through the reflection. A value of
//! the common kinds a gesture writes (a number, a flag, an identity, a vector or a rotation
//! of the maths, a position in the world, a small array of floats) is kept by value inside
//! the step, without an allocation of its own; any other value is copied whole, through its
//! starting value and the reflection (one allocation, and those of its texts and lists).

use t3dd_base::{AssetId, Rate, RawHandle, StableId, Timecode, TimecodeFormat};
use t3dd_math::{Quat, Vec3, Vec4, WorldPosition};
use t3dd_reflect::{
    CellCoords, FieldDesc, Reflect, ReflectError, TypeDesc, ValueVisitor, VariantDesc, copy_value,
    value_as,
};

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

            /// The value, reflected.
            fn value(&self) -> &dyn Reflect {
                match self {
                    $(Self::$variant(value) => value,)+
                }
            }

            /// `value` converted to the type of this value, as a write would convert it;
            /// `None` when that type does not take it.
            fn converted(&self, value: &dyn Reflect) -> Option<Self> {
                match self {
                    $(Self::$variant(current) => {
                        let mut copy = *current;
                        copy.set_from(value).ok()?;
                        Some(Self::$variant(copy))
                    })+
                }
            }

            /// Whether `other` holds the same bits: a NaN equals itself, `-0.0` is not `0.0`.
            fn same_bits(&self, other: &Self) -> bool {
                match (self, other) {
                    $((Self::$variant(a), Self::$variant(b)) => a.same_bits(b),)+
                    _ => false,
                }
            }
        }
    };
}

/// Equality bit for bit: what tells a write that changes nothing.
trait SameBits {
    fn same_bits(&self, other: &Self) -> bool;
}

/// Equality bit for bit of types whose `==` already is.
macro_rules! same_bits_by_eq {
    ($($ty:ty),+) => {
        $(impl SameBits for $ty {
            fn same_bits(&self, other: &Self) -> bool {
                self == other
            }
        })+
    };
}

same_bits_by_eq!(
    bool, i8, i16, i32, i64, u8, u16, u32, u64, StableId, AssetId
);

impl SameBits for f32 {
    fn same_bits(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}

impl SameBits for f64 {
    fn same_bits(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}

impl<T: SameBits, const N: usize> SameBits for [T; N] {
    fn same_bits(&self, other: &Self) -> bool {
        self.iter().zip(other).all(|(a, b)| a.same_bits(b))
    }
}

/// Equality bit for bit of the types of the maths, by their arrays.
macro_rules! same_bits_by_array {
    ($($ty:ty),+) => {
        $(impl SameBits for $ty {
            fn same_bits(&self, other: &Self) -> bool {
                self.to_array().same_bits(&other.to_array())
            }
        })+
    };
}

same_bits_by_array!(Vec3, Vec4, Quat, WorldPosition);

/// Fixed (format): the lanes of a plain array of two floats, a value of the reflection kept as
/// it is.
const PAIR_LANES: usize = 2;
/// Fixed (format): the lanes of a plain array of three floats, likewise.
const TRIPLE_LANES: usize = 3;
/// Fixed (format): the lanes of a plain array of four floats, likewise.
const QUAD_LANES: usize = 4;
/// Fixed (math): the bits of a byte, by which the width in bits of a number gives its bytes.
const BYTE_BITS: u8 = 8;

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
    F32x2([f32; PAIR_LANES]),
    F32x3([f32; TRIPLE_LANES]),
    F32x4([f32; QUAD_LANES]),
    F64x3([f64; TRIPLE_LANES]),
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

    /// Whether `value` can be kept: of a common kind, or of a type with a starting value.
    pub(crate) fn keepable(value: &dyn Reflect) -> bool {
        Plain::of(value).is_some() || value.type_desc().default_value.is_some()
    }

    /// Whether writing `value` into `place` would leave it as it is: for a value of a common
    /// kind, `value` converted to its type holds its bits. A value of another kind is always
    /// written.
    pub(crate) fn unchanged_by(place: &dyn Reflect, value: &dyn Reflect) -> bool {
        Plain::of(place).is_some_and(|current| {
            current
                .converted(value)
                .is_some_and(|new| current.same_bits(&new))
        })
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

    /// The value kept, reflected.
    pub(crate) fn value(&self) -> &dyn Reflect {
        match self {
            Self::Plain(plain) => plain.value(),
            Self::Copied(copy) => &**copy,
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
            // The copy, and what its texts and lists hold.
            Self::Copied(copy) => size_of_val(&**copy) + held_bytes(&**copy),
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

/// The bytes `value` holds beyond its own size: its texts, and the items of its lists.
pub(crate) fn held_bytes(value: &dyn Reflect) -> usize {
    let mut held = HeldBytes::default();
    value.visit(&mut held);
    held.bytes
}

/// What a value holds beyond its own size: its texts, and the items of its lists.
#[derive(Default)]
struct HeldBytes {
    bytes: usize,
    /// How many lists the walk is inside: an item of a list is held apart.
    lists: u32,
}

impl HeldBytes {
    /// Counts `bytes` when they lie in a list.
    fn item(&mut self, bytes: usize) {
        if self.lists > 0 {
            self.bytes += bytes;
        }
    }
}

impl ValueVisitor for HeldBytes {
    fn begin_composite(&mut self, _desc: &'static TypeDesc) {}
    fn variant(&mut self, _variant: &'static VariantDesc, _rank: usize) {}
    fn field(&mut self, _field: &'static FieldDesc, _rank: usize) {}
    fn end_composite(&mut self) {}
    fn begin_list(&mut self, _count: usize) {
        self.lists += 1;
    }
    fn end_list(&mut self) {
        self.lists = self.lists.saturating_sub(1);
    }
    fn none(&mut self) {}
    fn bool(&mut self, _value: bool) {
        self.item(size_of::<bool>());
    }
    fn signed(&mut self, _value: i64, bits: u8) {
        self.item(usize::from(bits / BYTE_BITS));
    }
    fn unsigned(&mut self, _value: u64, bits: u8) {
        self.item(usize::from(bits / BYTE_BITS));
    }
    fn float(&mut self, _value: f64, bits: u8) {
        self.item(usize::from(bits / BYTE_BITS));
    }
    fn text(&mut self, value: &str) {
        self.bytes += value.len();
        self.item(size_of::<String>());
    }
    fn name(&mut self, value: &str) {
        self.bytes += value.len();
        self.item(size_of::<String>());
    }
    fn stable_id(&mut self, _value: StableId) {
        self.item(size_of::<StableId>());
    }
    fn entity(&mut self, _value: RawHandle) {
        self.item(size_of::<RawHandle>());
    }
    fn world_position(&mut self, _value: [f64; t3dd_math::AXES]) {
        self.item(size_of::<WorldPosition>());
    }
    fn asset_ref(&mut self, _value: AssetId) {
        self.item(size_of::<AssetId>());
    }
    fn rate(&mut self, _value: Rate) {
        self.item(size_of::<Rate>());
    }
    fn timecode(&mut self, _value: Timecode, _format: Option<TimecodeFormat>) {
        self.item(size_of::<Timecode>());
    }
    fn cell_key(&mut self, _value: CellCoords) {
        self.item(size_of::<CellCoords>());
    }
    fn text_key(&mut self, value: &str) {
        self.bytes += value.len();
        self.item(size_of::<String>());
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
        target.set_from(kept.value())?;
        assert_eq!(target, Vec3::new(1.0, 2.0, 3.0));
        Ok(())
    }

    #[test]
    fn another_value_is_copied_whole() -> Outcome {
        let kept = KeptValue::of(&String::from("crate"))?;
        assert!(!kept.is_plain());
        let mut target = String::new();
        target.set_from(kept.duplicate()?.value())?;
        assert_eq!(target, "crate");
        Ok(())
    }
}

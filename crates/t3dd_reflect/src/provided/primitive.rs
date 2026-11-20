//! Booleans, integers, floats and texts.

use super::reflect_scalar;
use crate::desc::ValueKind;
use crate::reflect::boxed_default;

/// Bits of each integer and float width, as the kinds carry them.
const BITS_8: u8 = 8;
const BITS_16: u8 = 16;
const BITS_32: u8 = 32;
const BITS_64: u8 = 64;

reflect_scalar!(
    bool,
    "std.bool",
    ValueKind::Bool,
    Some(boxed_default::<bool>),
    |value, visitor| { visitor.bool(*value) }
);

/// Reflects signed integers, widened exactly to `i64` when walked.
macro_rules! reflect_signed {
    ($($ty:ty, $name:literal, $bits:expr;)*) => {$(
        reflect_scalar!(
            $ty,
            $name,
            ValueKind::Int { bits: $bits, signed: true },
            Some(boxed_default::<$ty>),
            |value, visitor| visitor.signed(i64::from(*value), $bits)
        );
    )*};
}

/// Reflects unsigned integers, widened exactly to `u64` when walked.
macro_rules! reflect_unsigned {
    ($($ty:ty, $name:literal, $bits:expr;)*) => {$(
        reflect_scalar!(
            $ty,
            $name,
            ValueKind::Int { bits: $bits, signed: false },
            Some(boxed_default::<$ty>),
            |value, visitor| visitor.unsigned(u64::from(*value), $bits)
        );
    )*};
}

reflect_signed! {
    i8, "std.i8", BITS_8;
    i16, "std.i16", BITS_16;
    i32, "std.i32", BITS_32;
    i64, "std.i64", BITS_64;
}

reflect_unsigned! {
    u8, "std.u8", BITS_8;
    u16, "std.u16", BITS_16;
    u32, "std.u32", BITS_32;
    u64, "std.u64", BITS_64;
}

reflect_scalar!(
    f32,
    "std.f32",
    ValueKind::Float { bits: BITS_32 },
    Some(boxed_default::<f32>),
    |value, visitor| visitor.float(f64::from(*value), BITS_32)
);

reflect_scalar!(
    f64,
    "std.f64",
    ValueKind::Float { bits: BITS_64 },
    Some(boxed_default::<f64>),
    |value, visitor| visitor.float(*value, BITS_64)
);

reflect_scalar!(
    String,
    "std.text",
    ValueKind::Text,
    Some(boxed_default::<String>),
    |value, visitor| { visitor.text(value) }
);

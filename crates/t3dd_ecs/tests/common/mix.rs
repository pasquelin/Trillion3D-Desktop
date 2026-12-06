//! A mix of 32 bits, the same on every machine, written once.

/// A mix of 32 bits of `value`, the same on every machine: what the scripts decide by.
pub fn mix(value: u64) -> u32 {
    let mut x = value.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    u32::try_from(x & u64::from(u32::MAX)).unwrap_or(0)
}

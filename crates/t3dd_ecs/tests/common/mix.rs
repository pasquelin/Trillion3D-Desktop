//! A mix of 32 bits, the same on every machine: the high half of the one mixer of the
//! foundation (`t3dd_base::mix`, SplitMix64), never a mixer of its own.

/// A mix of 32 bits of `value`, the same on every machine: what the scripts decide by.
pub fn mix(value: u64) -> u32 {
    u32::try_from(t3dd_base::mix::split_mix(value) >> u32::BITS).unwrap_or(0)
}

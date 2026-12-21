//! What the crate shares with its shader sources (`shaders/`): what is generated from them, and the
//! bits of the flags, which `shaders/final_pass.slang` writes under the same names.

pub(crate) mod generated;

/// Fixed (format): the bit of the neutral curve; without it, no curve.
pub(crate) const FLAG_NEUTRAL_CURVE: u32 = 1;
/// Fixed (format): the bit of the exact read: one texel of the source per pixel.
pub(crate) const FLAG_EXACT_READ: u32 = 1 << 1;
/// Fixed (format): the bit of the dither.
pub(crate) const FLAG_DITHER: u32 = 1 << 2;

//! One round of the arithmetic a load thread runs to occupy a core: written once for every
//! bench that loads the machine.

/// Fixed (format): the multiplier of the linear congruential step (Knuth's MMIX), the one of
/// every bench that runs such a step.
pub const MMIX_MULTIPLIER: u64 = 6_364_136_223_846_793_005;
/// Fixed (format): the increment of the linear congruential step (Knuth's MMIX), the one of
/// every bench that runs such a step.
pub const MMIX_INCREMENT: u64 = 1_442_695_040_888_963_407;
/// Fixed (format): the shift of the mix after the step.
const MIX_SHIFT: u32 = 29;

/// One round of arithmetic: a linear congruential step and a shift mix (Knuth's MMIX
/// constants), so that the compiler can neither fold nor vectorise the chain.
#[inline]
pub fn busy_round(x: u64) -> u64 {
    let x = x.wrapping_mul(MMIX_MULTIPLIER).wrapping_add(MMIX_INCREMENT);
    x ^ (x >> MIX_SHIFT)
}

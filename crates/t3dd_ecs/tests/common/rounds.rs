//! The rounds of the tests that measure a steady state of a world, written once.

/// Fixed (test): the rounds played before a measure, for the keeper, the free handles, the lists
/// of the world and of a batch, and the rings of its structure log to make their room.
pub const WARM: u32 = 32_768;

/// Fixed (test): the rounds measured.
pub const MEASURED: u32 = 256;

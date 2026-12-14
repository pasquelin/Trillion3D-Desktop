//! The bounds of the settings of the layer a boundary also holds as its structure, written once.

/// Setting bound (gpu.push_data_bytes): `standard:` the largest root signature of Direct3D 12
/// (64 words of 32 bits), which a larger block could not hold in root constants. The boundary of
/// Metal bounds every block of push data by it, what any shader may read past its binding (P19).
pub const PUSH_DATA_HIGHEST: u64 = 256;

/// [`PUSH_DATA_HIGHEST`] as the count of 32 bits a boundary holds a block of push data in: the one
/// narrowing, checked when it compiles.
pub const PUSH_DATA_HIGHEST_U32: u32 = {
    assert!(PUSH_DATA_HIGHEST <= u32::MAX as u64);
    PUSH_DATA_HIGHEST as u32
};

/// Setting bound (gpu.table.sampler_slots): the fewest cases of the sampler table. The boundary of
/// Metal binds as many cases of zeros until the table of the samplers exists, so that a shader
/// that reads within the smallest table reads within that block.
pub const SAMPLER_SLOTS_LOWEST: u32 = 16;

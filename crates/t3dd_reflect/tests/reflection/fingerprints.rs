//! The fingerprints of the shapes of the provided types, frozen when `ecs-L1` was merged
//! (docs/design/ecs.md, amendment 4, point 4): a change of the fingerprint changes this
//! test, on purpose, since every document and every save compares against it.

use t3dd_base::{
    AssetId, ColorSpace, NameKey, NanoDuration, Nanos, PhotometricUnit, Rate, RawHandle, StableId,
    TickIndex, Timecode, TimecodeFormat,
};
use t3dd_collections::NameId;
use t3dd_math::{Mat3, Mat4, Quat, Vec3, Vec4, WorldPosition};
use t3dd_reflect::{CellCoords, Reflected, TypeDesc};

/// Every provided type, and the fingerprint of its shape.
const FROZEN: &[(&TypeDesc, u64)] = &[
    (<bool>::TYPE_DESC, 0x0824_ef07_b4df_e196),
    (<i8>::TYPE_DESC, 0xbc02_ff5e_3b3e_3bf0),
    (<i16>::TYPE_DESC, 0xbc1e_2f5e_3b55_5538),
    (<i32>::TYPE_DESC, 0xbb7b_0f5e_3aca_bd88),
    (<i64>::TYPE_DESC, 0xbb0e_4f5e_3a6e_5868),
    (<u8>::TYPE_DESC, 0xbc03_005e_3b3e_3da3),
    (<u16>::TYPE_DESC, 0xbc1e_305e_3b55_56eb),
    (<u32>::TYPE_DESC, 0xbb7b_105e_3aca_bf3b),
    (<u64>::TYPE_DESC, 0xbb0e_505e_3a6e_5a1b),
    (<f32>::TYPE_DESC, 0xb69c_d418_5866_5530),
    (<f64>::TYPE_DESC, 0xb69d_3418_5866_f850),
    (String::TYPE_DESC, 0x0824_f407_b4df_ea15),
    (<Option<u32>>::TYPE_DESC, 0xa71f_668f_9119_94ab),
    (<Vec<u32>>::TYPE_DESC, 0x20db_e460_b064_d032),
    (<[u32; 3]>::TYPE_DESC, 0x671f_07d2_db4a_496e),
    (NameId::TYPE_DESC, 0x0824_f307_b4df_e862),
    (StableId::TYPE_DESC, 0x0824_f207_b4df_e6af),
    (Nanos::TYPE_DESC, 0x5b6a_ef1f_ca6c_c4a3),
    (NanoDuration::TYPE_DESC, 0x5b6a_ef1f_ca6c_c4a3),
    (TickIndex::TYPE_DESC, 0x5b6a_ef1f_ca6c_c4a3),
    (NameKey::TYPE_DESC, 0x0824_f407_b4df_ea15),
    (ColorSpace::TYPE_DESC, 0xc129_3a5b_1eeb_6259),
    (PhotometricUnit::TYPE_DESC, 0x7a66_f6a0_7595_41cd),
    (RawHandle::TYPE_DESC, 0x0824_f107_b4df_e4fc),
    (AssetId::TYPE_DESC, 0x0824_fb07_b4df_f5fa),
    (Rate::TYPE_DESC, 0x0824_fa07_b4df_f447),
    (Timecode::TYPE_DESC, 0xb6c5_9518_5888_ef37),
    (TimecodeFormat::TYPE_DESC, 0x8d01_d3d6_24db_bd59),
    (CellCoords::TYPE_DESC, 0x0824_df07_b4df_c666),
    (Vec3::TYPE_DESC, 0x79fb_d889_7900_9ac8),
    (Vec4::TYPE_DESC, 0x9235_6345_2f77_92f1),
    (Quat::TYPE_DESC, 0x9235_6345_2f77_92f1),
    (Mat3::TYPE_DESC, 0xbfc6_27cc_3881_1f82),
    (Mat4::TYPE_DESC, 0xca89_1f96_bf7f_5ac5),
    (WorldPosition::TYPE_DESC, 0x0824_f807_b4df_f0e1),
];

#[test]
fn the_fingerprints_of_the_provided_types_are_frozen() {
    let changed: Vec<String> = FROZEN
        .iter()
        .filter(|(desc, frozen)| desc.shape_hash != *frozen)
        .map(|(desc, _)| format!("{}: {:#018x}", desc.stable_name, desc.shape_hash))
        .collect();
    assert!(changed.is_empty(), "{changed:#?}");
}

//! The twelve public dimensions of the crate, and the words of a block of its generator, keep
//! their values: another crate writes the type of an array with them, so a change here is a
//! change of every such type.

use t3dd_math::{
    AFFINE_COLUMNS, AFFINE_TERMS, AXES, Affine, FRUSTUM_PLANES, Frustum, MAT3_TERMS, MAT4_TERMS,
    Mat3, Mat4, PAIR_PARTS, PLANE_TERMS, Plane, QUAT_PARTS, Quat, RECT_PARTS, Rect, SPHERE_TERMS,
    VEC4_AXES, Vec3, Vec4, WorldAffine, WorldPosition, draw,
};

#[test]
fn dimensions_keep_their_values() {
    assert_eq!(AXES, 3);
    assert_eq!(VEC4_AXES, 4);
    assert_eq!(QUAT_PARTS, 4);
    assert_eq!(MAT3_TERMS, 9);
    assert_eq!(MAT4_TERMS, 16);
    assert_eq!(AFFINE_COLUMNS, 4);
    assert_eq!(AFFINE_TERMS, 12);
    assert_eq!(PLANE_TERMS, 4);
    assert_eq!(SPHERE_TERMS, 4);
    assert_eq!(FRUSTUM_PLANES, 6);
    assert_eq!(RECT_PARTS, 4);
    assert_eq!(PAIR_PARTS, 2);
}

/// The public signatures carry the dimensions: each binding stops the build if a signature
/// no longer takes or gives an array of the constant's length.
#[test]
fn public_signatures_carry_the_dimensions() {
    let _: [f32; AXES] = Vec3::ZERO.to_array();
    let _: [f32; VEC4_AXES] = Vec4::ZERO.to_array();
    let _: [f32; QUAT_PARTS] = Quat::IDENTITY.to_array();
    let _: [f32; MAT3_TERMS] = Mat3::IDENTITY.to_cols_array();
    let _: [f32; MAT4_TERMS] = Mat4::IDENTITY.to_cols_array();
    let _: [f32; AFFINE_TERMS] = Affine::IDENTITY.to_cols_array();
    let _: [f64; AXES] = WorldPosition::ORIGIN.to_array();
    let _: [f64; MAT3_TERMS] = WorldAffine::default().linear();
    let _: [Plane; FRUSTUM_PLANES] = Frustum::default().planes;
    let _: [u32; draw::BLOCK_WORDS] = draw::block(0, 0);
    let rect = Rect::of([0.0; RECT_PARTS]);
    let _: [f64; RECT_PARTS] = rect.parts();
    let _: [f64; PAIR_PARTS] = rect.centre();
}

#[test]
fn a_block_of_the_generator_keeps_its_words() {
    assert_eq!(draw::BLOCK_WORDS, 4);
}

//! The ten public dimensions of the crate, and the words of a block of its generator, keep
//! their values: another crate writes the type of an array with them, so a change here is a
//! change of every such type.

use t3dd_math::{
    AFFINE_COLUMNS, AFFINE_TERMS, AXES, FRUSTUM_PLANES, MAT3_TERMS, MAT4_TERMS, PLANE_TERMS,
    QUAT_PARTS, SPHERE_TERMS, VEC4_AXES,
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
}

#[test]
fn dimensions_are_the_lengths_of_the_public_arrays() {
    assert_eq!(t3dd_math::Vec3::ZERO.to_array().len(), AXES);
    assert_eq!(t3dd_math::Vec4::ZERO.to_array().len(), VEC4_AXES);
    assert_eq!(t3dd_math::Quat::IDENTITY.to_array().len(), QUAT_PARTS);
    assert_eq!(t3dd_math::Mat3::IDENTITY.to_cols_array().len(), MAT3_TERMS);
    assert_eq!(t3dd_math::Mat4::IDENTITY.to_cols_array().len(), MAT4_TERMS);
    assert_eq!(
        t3dd_math::Affine::IDENTITY.to_cols_array().len(),
        AFFINE_TERMS
    );
    assert_eq!(t3dd_math::WorldPosition::ORIGIN.to_array().len(), AXES);
    assert_eq!(t3dd_math::Frustum::default().planes.len(), FRUSTUM_PLANES);
}

#[test]
fn a_block_of_the_generator_keeps_its_words() {
    assert_eq!(t3dd_math::draw::BLOCK_WORDS, 4);
    assert_eq!(
        t3dd_math::draw::block(0, 0).len(),
        t3dd_math::draw::BLOCK_WORDS
    );
}

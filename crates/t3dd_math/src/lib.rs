//! Common maths for every crate: vectors, matrices, quaternions, 64-bit world positions,
//! bounding volumes, rays, colour curves and seeded sequences.
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/007-core-t3dd-math-ce-dont-le-moteur-a-b.md`, §3.11, §3.12 and §3.16.
//!
//! # Two forms of each value
//!
//! - **Stored forms** ([`Vec3`], [`Vec4`], [`Quat`], [`Mat3`], [`Mat4`], [`Aabb`],
//!   [`Sphere`], [`Plane`]): plain `#[repr(C)]` structures with public fields, no SIMD
//!   alignment imposed. Components, documents and formats hold these.
//! - **Operation forms** ([`Vec3A`], [`Affine`]): aligned wrappers whose inside is private.
//!   Turning a stored form into an operation form is an inlined method.
//!
//! No public signature of this crate names the library underneath: changing it touches this
//! crate only.
//!
//! # Dimensions
//!
//! The dimensions of the crate's types are constants of the crate. [`AXES`], [`VEC4_AXES`],
//! [`QUAT_PARTS`], [`MAT3_TERMS`], [`MAT4_TERMS`], [`AFFINE_TERMS`], [`FRUSTUM_PLANES`],
//! [`RECT_PARTS`] and [`PAIR_PARTS`] are the lengths of the arrays its public signatures take or
//! give; [`AFFINE_COLUMNS`], [`PLANE_TERMS`] and [`SPHERE_TERMS`] are the columns of an affine
//! transform and the terms of a plane and of a sphere, for a crate that writes these forms as
//! arrays; and, in [`draw`],
//! [`draw::BLOCK_WORDS`] is the length of the block [`draw::block`] gives. Another crate that
//! writes such an array reads them, never the number.
//!
//! # Rectangles of the plane
//!
//! [`Rect`] is the one rectangle in `f64` of the engine, from a top-left corner, `top` going
//! down: the frames of a window the boundary with the system reads and writes, and the plans
//! that place them, in points. Its parts, as an array, are `[f64; RECT_PARTS]`.
//!
//! # Positions of the world
//!
//! Positions stay absolute, in `f64` ([`WorldPosition`]); transforms on the processor side
//! are in double too ([`WorldAffine`]). The only way out to `f32` is relative to a camera:
//! [`WorldPosition::relative_to`] for a point, with its series
//! [`lanes::relative_to_camera`], and [`camera_relative`] for a transform.
//!
//! # Series
//!
//! [`lanes`] holds one entry per hot loop family. Each reads and writes slices of the
//! stored forms; the packed layout stays inside. Series never allocate, and an element
//! gives the same bits wherever it sits in its slice.
//!
//! # The `deterministic` feature
//!
//! Off by default. When on, everything that goes through this crate gives the same bits
//! on every architecture:
//!
//! - the transcendental functions of [`transcendental`], and those glam calls, come from
//!   the `libm` crate, a portable implementation, never the system's;
//! - no fused multiply-add is used anywhere: a product is rounded, then the sum;
//! - the quaternion product, the spherical interpolation, the cross product of [`Vec3A`] and
//!   the inverse of [`Affine`] are computed by the crate's scalar code, in a fixed order: the
//!   library fuses a product into a sum there on some machines and not on others;
//! - the widths of the series are fixed when the crate is compiled, the same on every
//!   target; the series that work lane by lane do not depend on them, and the sums of
//!   [`lanes`] add in a fixed order.
//!
//! It does not fix the order of a reduction written by a caller, nor what a third-party
//! library or the graphics card computes.
//!
//! # The counter-based generator
//!
//! [`draw`] is the one random generator of the engine: Philox 4×32 with ten rounds, a pure
//! function of a key and a counter, on integers only, so the same bits everywhere.
//!
//! # Floats of 16 bits
//!
//! [`half`] is the one conversion of the engine between a float of 32 bits and the bits of a float
//! of 16 bits, rounded as a graphics card rounds: on integers only, so the same bits everywhere.
//!
//! # Colours
//!
//! [`color`] holds the transfer curves, [`color_space`] the matrix between two colour spaces, on
//! linear light, white kept white.
//!
//! # Whole numbers
//!
//! [`integer`] holds the arithmetic of whole numbers the crates share: the least common multiple
//! of two sizes, on which an alignment that suits both is built, checked or of two 32-bit steps.
//!
//! # Directions, triangles and double precision
//!
//! [`octahedral`] is the one code of a unit direction on two whole numbers (normals, tangents,
//! the axis of a cone); [`triangle`] gives the normal and the area of a triangle; [`double`] holds
//! the operations on points and directions of three floats of 64 bits, as arrays.

mod aligned;
pub mod color;
pub mod color_space;
pub mod double;
pub mod draw;
mod fixed;
pub mod half;
pub mod integer;
pub mod lanes;
pub mod octahedral;
mod packed;
pub mod projection;
mod rect;
mod stored;
#[cfg(test)]
mod test_values;
pub mod transcendental;
pub mod triangle;
mod volume;
mod world;

pub use aligned::{Affine, Vec3A};
pub use fixed::{
    AFFINE_COLUMNS, AFFINE_TERMS, AXES, FRUSTUM_PLANES, HALF, HALF_WIDE, MAT3_TERMS, MAT4_TERMS,
    PAIR_PARTS, PLANE_TERMS, QUAT_PARTS, RECT_PARTS, SPHERE_TERMS, TRIANGLE_CORNERS, VEC4_AXES,
};
pub use lanes::SeriesLengthError;
pub use rect::Rect;
pub use stored::{Mat3, Mat4, Quat, ScaleRotation, Vec3, Vec4};
pub use volume::{Aabb, Frustum, Plane, Ray, Sphere};
pub use world::{WorldAffine, WorldPosition, camera_relative};

/// Whether this build has the option `deterministic`: the build setting `math.deterministic`.
pub const DETERMINISTIC_BUILT: bool = cfg!(feature = "deterministic");

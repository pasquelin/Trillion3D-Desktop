//! Series: one entry per hot loop family, on slices of the stored forms.
//!
//! Inside, the values go by packs: four `f32`, two `f64`, or four `f64` for the two
//! families where that width was measured fastest (normalising `f64` vectors, positions
//! relative to a camera). The width is fixed when the crate is compiled, the same on every
//! target, never "the widest available". Every series but the sums works lane by lane, so
//! its bits do not depend on the width; the sums add in an order written down, the same
//! everywhere. The elements left over after the last full pack go through the same kernel one
//! by one: an element gives the same bits wherever it sits in its slice.
//!
//! No series allocates. Each checks the lengths of its slices first, and writes nothing if
//! they do not match.

use core::fmt;

use wide::{f32x4, f64x2, f64x4};

use crate::aligned::Affine;
use crate::fixed::{AXES, FRUSTUM_PLANES, QUAT_PARTS, SPHERE_TERMS};
use crate::packed::{self, Columns, PlaneRow};
use crate::stored::{Quat, Vec3};
use crate::volume::{Aabb, Frustum, Ray, Sphere};
use crate::world::{WorldAffine, WorldPosition};

/// The slices of a series do not have matching lengths; nothing was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeriesLengthError {
    /// The length the series expected: that of its first slice.
    pub expected: usize,
    /// The length of the slice that differs.
    pub found: usize,
}

impl fmt::Display for SeriesLengthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a slice of the series has {} elements where {} were expected",
            self.found, self.expected
        )
    }
}

impl std::error::Error for SeriesLengthError {}

/// Every length in `others` must equal `expected`.
#[inline]
fn same_lengths(expected: usize, others: &[usize]) -> Result<(), SeriesLengthError> {
    match others.iter().find(|&&found| found != expected) {
        Some(&found) => Err(SeriesLengthError { expected, found }),
        None => Ok(()),
    }
}

/// Fixed (structure): the number of `f32` in a pack, an `f32x4`.
const F32_LANES: usize = size_of::<f32x4>() / size_of::<f32>();
/// Fixed (structure): the number of `f64` in a pack of most `f64` series, an `f64x2`.
const F64_LANES: usize = size_of::<f64x2>() / size_of::<f64>();

/// The pack of the `f64` series measured fastest at four: normalising `f64` vectors and
/// positions relative to a camera. Both work lane by lane, so their bits do not depend on the
/// width: they keep four under `deterministic` too, where only results that depend on the
/// width (the sums) need a width fixed for every target.
type WideF64 = f64x4;
/// Fixed (structure): the number of `f64` in a [`WideF64`].
const WIDE_F64_LANES: usize = size_of::<WideF64>() / size_of::<f64>();

/// Four vectors as three packs, one per axis.
#[inline(always)]
fn load_vec3(v: &[Vec3; F32_LANES]) -> [f32x4; AXES] {
    [
        f32x4::new([v[0].x, v[1].x, v[2].x, v[3].x]),
        f32x4::new([v[0].y, v[1].y, v[2].y, v[3].y]),
        f32x4::new([v[0].z, v[1].z, v[2].z, v[3].z]),
    ]
}

/// Three packs, one per axis, back to four vectors.
#[inline(always)]
fn store_vec3(packs: [f32x4; AXES], out: &mut [Vec3; F32_LANES]) {
    let (x, y, z) = (
        packs[0].to_array(),
        packs[1].to_array(),
        packs[2].to_array(),
    );
    for (i, v) in out.iter_mut().enumerate() {
        *v = Vec3::new(x[i], y[i], z[i]);
    }
}

/// Four quaternions as four packs, one per part.
#[inline(always)]
fn load_quat(q: &[Quat; F32_LANES]) -> [f32x4; QUAT_PARTS] {
    [
        f32x4::new([q[0].x, q[1].x, q[2].x, q[3].x]),
        f32x4::new([q[0].y, q[1].y, q[2].y, q[3].y]),
        f32x4::new([q[0].z, q[1].z, q[2].z, q[3].z]),
        f32x4::new([q[0].w, q[1].w, q[2].w, q[3].w]),
    ]
}

/// Two positions as three packs, one per axis.
#[inline(always)]
fn load_world(p: &[WorldPosition; F64_LANES]) -> [f64x2; AXES] {
    let (a, b) = (p[0].to_array(), p[1].to_array());
    core::array::from_fn(|i| f64x2::new([a[i], b[i]]))
}

/// Three packs, one per axis, back to two positions.
#[inline(always)]
fn store_world(packs: [f64x2; AXES], out: &mut [WorldPosition; F64_LANES]) {
    let (x, y, z) = (
        packs[0].to_array(),
        packs[1].to_array(),
        packs[2].to_array(),
    );
    for (i, p) in out.iter_mut().enumerate() {
        *p = WorldPosition::from_array([x[i], y[i], z[i]]);
    }
}

/// The lanes of a comparison mask, as booleans.
#[inline(always)]
fn store_mask(bits: u32, out: &mut [bool; F32_LANES]) {
    for (i, b) in out.iter_mut().enumerate() {
        *b = ((bits >> i) & 1) == 1;
    }
}

/// Every point of `points` through `transform`, into `out` (M1, `f32`).
///
/// # Errors
///
/// [`SeriesLengthError`] when `out` is not as long as `points`.
pub fn transform_points(
    transform: &Affine,
    points: &[Vec3],
    out: &mut [Vec3],
) -> Result<(), SeriesLengthError> {
    same_lengths(points.len(), &[out.len()])?;
    let packed_columns = transform.columns(f32x4::splat);
    let (packs, tail) = points.as_chunks::<F32_LANES>();
    let (out_packs, out_tail) = out.as_chunks_mut::<F32_LANES>();
    for (p, o) in packs.iter().zip(out_packs) {
        store_vec3(packed::affine_point(&packed_columns, load_vec3(p)), o);
    }
    let columns = transform.columns(|v| v);
    for (p, o) in tail.iter().zip(out_tail) {
        *o = Vec3::from_array(packed::affine_point(&columns, p.to_array()));
    }
    Ok(())
}

/// Every position of `points` through `transform`, into `out`, in `f64` (M1, `f64`): each
/// point is read in the space the transform maps from, as [`WorldAffine::transform_point`]
/// does, which gives the same bits.
///
/// # Errors
///
/// [`SeriesLengthError`] when `out` is not as long as `points`.
pub fn transform_world_points(
    transform: &WorldAffine,
    points: &[WorldPosition],
    out: &mut [WorldPosition],
) -> Result<(), SeriesLengthError> {
    same_lengths(points.len(), &[out.len()])?;
    let packed_columns = transform.columns(f64x2::splat);
    let (packs, tail) = points.as_chunks::<F64_LANES>();
    let (out_packs, out_tail) = out.as_chunks_mut::<F64_LANES>();
    for (p, o) in packs.iter().zip(out_packs) {
        store_world(packed::affine_point(&packed_columns, load_world(p)), o);
    }
    let columns = transform.columns(|v| v);
    for (p, o) in tail.iter().zip(out_tail) {
        *o = WorldPosition::from_array(packed::affine_point(&columns, p.to_array()));
    }
    Ok(())
}

/// Every vector of `vectors` turned by the unit quaternion of the same rank, into `out`
/// (M4, `f32`): the method of [`Quat::rotate`], which gives the same bits.
///
/// # Errors
///
/// [`SeriesLengthError`] when the three slices are not of the same length.
pub fn rotate_vectors(
    rotations: &[Quat],
    vectors: &[Vec3],
    out: &mut [Vec3],
) -> Result<(), SeriesLengthError> {
    same_lengths(rotations.len(), &[vectors.len(), out.len()])?;
    let (quat_packs, quat_tail) = rotations.as_chunks::<F32_LANES>();
    let (packs, tail) = vectors.as_chunks::<F32_LANES>();
    let (out_packs, out_tail) = out.as_chunks_mut::<F32_LANES>();
    for ((q, v), o) in quat_packs.iter().zip(packs).zip(out_packs) {
        store_vec3(packed::rotate(load_quat(q), load_vec3(v)), o);
    }
    for ((q, v), o) in quat_tail.iter().zip(tail).zip(out_tail) {
        *o = q.rotate(*v);
    }
    Ok(())
}

/// Every position of `positions` moved by the local offset of the same rank turned by the
/// rotation of the same rank, in `f64`, into `out` (M4, `f64`): the method of
/// [`WorldPosition::offset_rotated`], which gives the same bits.
///
/// # Errors
///
/// [`SeriesLengthError`] when the four slices are not of the same length.
pub fn offset_rotated(
    positions: &[WorldPosition],
    rotations: &[Quat],
    locals: &[Vec3],
    out: &mut [WorldPosition],
) -> Result<(), SeriesLengthError> {
    same_lengths(positions.len(), &[rotations.len(), locals.len(), out.len()])?;
    let (position_packs, position_tail) = positions.as_chunks::<F64_LANES>();
    let (quat_packs, quat_tail) = rotations.as_chunks::<F64_LANES>();
    let (local_packs, local_tail) = locals.as_chunks::<F64_LANES>();
    let (out_packs, out_tail) = out.as_chunks_mut::<F64_LANES>();
    for (((p, q), l), o) in position_packs
        .iter()
        .zip(quat_packs)
        .zip(local_packs)
        .zip(out_packs)
    {
        let (qa, qb) = (q[0].to_array(), q[1].to_array());
        let (la, lb) = (l[0].to_array(), l[1].to_array());
        let quaternion: [f64x2; QUAT_PARTS] =
            core::array::from_fn(|i| f64x2::new([f64::from(qa[i]), f64::from(qb[i])]));
        let local: [f64x2; AXES] =
            core::array::from_fn(|i| f64x2::new([f64::from(la[i]), f64::from(lb[i])]));
        store_world(
            packed::sum(load_world(p), packed::rotate(quaternion, local)),
            o,
        );
    }
    for (((p, q), l), o) in position_tail
        .iter()
        .zip(quat_tail)
        .zip(local_tail)
        .zip(out_tail)
    {
        *o = p.offset_rotated(*q, *l);
    }
    Ok(())
}

/// Every box of `boxes` through the transform of the same rank, into `out` (M5, `f32`): a box
/// aligned on the axes computed from the corners, which holds every moved corner as computed,
/// an empty box staying as it is; [`Aabb::transformed`] computes it the same way, with the
/// same bits.
///
/// # Errors
///
/// [`SeriesLengthError`] when the three slices are not of the same length.
pub fn transform_boxes(
    transforms: &[Affine],
    boxes: &[Aabb],
    out: &mut [Aabb],
) -> Result<(), SeriesLengthError> {
    same_lengths(transforms.len(), &[boxes.len(), out.len()])?;
    let (transform_packs, transform_tail) = transforms.as_chunks::<F32_LANES>();
    let (packs, tail) = boxes.as_chunks::<F32_LANES>();
    let (out_packs, out_tail) = out.as_chunks_mut::<F32_LANES>();
    for ((t, b), o) in transform_packs.iter().zip(packs).zip(out_packs) {
        let each = t.each_ref().map(|m| m.columns(|v| v));
        let columns: Columns<f32x4> = core::array::from_fn(|c| {
            core::array::from_fn(|r| {
                f32x4::new([each[0][c][r], each[1][c][r], each[2][c][r], each[3][c][r]])
            })
        });
        let low = load_vec3(&b.each_ref().map(|a| a.min));
        let high = load_vec3(&b.each_ref().map(|a| a.max));
        // The boxes with a low bound above the high one on some axis: empty, kept as they are.
        let empty = low[0].simd_gt(high[0]) | low[1].simd_gt(high[1]) | low[2].simd_gt(high[2]);
        let (new_low, new_high) = packed::box_through(&columns, low, high);
        let kept = |moved: [f32x4; AXES], given: [f32x4; AXES]| {
            core::array::from_fn(|a| empty.select(given[a], moved[a]))
        };
        let mut mins = [Vec3::ZERO; F32_LANES];
        let mut maxes = [Vec3::ZERO; F32_LANES];
        store_vec3(kept(new_low, low), &mut mins);
        store_vec3(kept(new_high, high), &mut maxes);
        for ((slot, min), max) in o.iter_mut().zip(mins).zip(maxes) {
            *slot = Aabb::new(min, max);
        }
    }
    for ((t, b), o) in transform_tail.iter().zip(tail).zip(out_tail) {
        *o = b.transformed(t);
    }
    Ok(())
}

/// Whether `ray` meets each box of `boxes`, into `hits` (M6, `f32`): four boxes at a time,
/// by the slab method of [`Ray::hits_aabb`], which takes the same decisions.
///
/// # Errors
///
/// [`SeriesLengthError`] when `hits` is not as long as `boxes`.
pub fn ray_hits_boxes(
    ray: &Ray,
    boxes: &[Aabb],
    hits: &mut [bool],
) -> Result<(), SeriesLengthError> {
    same_lengths(boxes.len(), &[hits.len()])?;
    /// What an axis of the ray asks of each pack, prepared once for the whole series.
    #[derive(Clone, Copy)]
    enum Slab {
        /// The ray crosses the slabs of this axis: its origin and the inverse of its direction.
        Crossed { start: f32x4, inverse: f32x4 },
        /// The ray runs parallel to this axis: only its origin counts.
        Parallel { start: f32x4 },
    }
    let origin = ray.origin().to_array();
    let inverse = ray.inverse_direction().to_array();
    let slabs: [Slab; AXES] = core::array::from_fn(|axis| {
        let start = f32x4::splat(origin[axis]);
        if inverse[axis].is_infinite() {
            Slab::Parallel { start }
        } else {
            Slab::Crossed {
                start,
                inverse: f32x4::splat(inverse[axis]),
            }
        }
    });
    let length = f32x4::splat(ray.length());
    let (packs, tail) = boxes.as_chunks::<F32_LANES>();
    let (out_packs, out_tail) = hits.as_chunks_mut::<F32_LANES>();
    for (b, out_pack) in packs.iter().zip(out_packs) {
        let low = load_vec3(&b.each_ref().map(|a| a.min));
        let high = load_vec3(&b.each_ref().map(|a| a.max));
        let mut t_enter = f32x4::splat(0.0);
        let mut t_leave = length;
        let mut outside = 0_u32;
        for ((slab, lo), hi) in slabs.into_iter().zip(low).zip(high) {
            match slab {
                Slab::Parallel { start } => {
                    // Outside unless within the box's extent, as `(low..=high).contains` reads it.
                    outside |= !(lo.simd_le(start).to_bitmask() & hi.simd_ge(start).to_bitmask());
                }
                Slab::Crossed { start, inverse } => {
                    let t_low_face = (lo - start) * inverse;
                    let t_high_face = (hi - start) * inverse;
                    t_enter = t_enter.max(t_low_face.min(t_high_face));
                    t_leave = t_leave.min(t_low_face.max(t_high_face));
                }
            }
        }
        store_mask(t_enter.simd_le(t_leave).to_bitmask() & !outside, out_pack);
    }
    for (b, o) in tail.iter().zip(out_tail) {
        *o = ray.hits_aabb(b);
    }
    Ok(())
}

/// Whether each sphere of `spheres` reaches the inside of `frustum`, into `visible` (M7,
/// `f32`): the margin of [`Frustum::sphere_margin`], four spheres at a time, which gives the
/// same bits.
///
/// # Errors
///
/// [`SeriesLengthError`] when `visible` is not as long as `spheres`.
pub fn spheres_in_frustum(
    frustum: &Frustum,
    spheres: &[Sphere],
    visible: &mut [bool],
) -> Result<(), SeriesLengthError> {
    same_lengths(spheres.len(), &[visible.len()])?;
    let rows = frustum.rows();
    let packed_rows: [PlaneRow<f32x4>; FRUSTUM_PLANES] = rows.map(|row| row.map(f32x4::splat));
    let zero = f32x4::splat(0.0);
    let (packs, tail) = spheres.as_chunks::<F32_LANES>();
    let (out_packs, out_tail) = visible.as_chunks_mut::<F32_LANES>();
    for (s, o) in packs.iter().zip(out_packs) {
        let each = s.each_ref().map(Sphere::row);
        let sphere: [f32x4; SPHERE_TERMS] =
            core::array::from_fn(|i| f32x4::new([each[0][i], each[1][i], each[2][i], each[3][i]]));
        let margin = packed::sphere_margin(&packed_rows, sphere);
        store_mask(margin.simd_ge(zero).to_bitmask(), o);
    }
    for (s, o) in tail.iter().zip(out_tail) {
        *o = packed::sphere_margin(&rows, s.row()) >= 0.0;
    }
    Ok(())
}

/// Every vector of `vectors` at unit length, into `out` (M8, `f32`): each axis times the
/// reciprocal of the length. A zero vector gives non-finite axes.
///
/// The isolated [`Vec3::normalize`] divides each axis by the length instead (the form
/// measured fastest alone): the two may differ in the last bit.
///
/// # Errors
///
/// [`SeriesLengthError`] when `out` is not as long as `vectors`.
pub fn normalize(vectors: &[Vec3], out: &mut [Vec3]) -> Result<(), SeriesLengthError> {
    same_lengths(vectors.len(), &[out.len()])?;
    let (packs, tail) = vectors.as_chunks::<F32_LANES>();
    let (out_packs, out_tail) = out.as_chunks_mut::<F32_LANES>();
    for (v, o) in packs.iter().zip(out_packs) {
        store_vec3(packed::unit_by_reciprocal(load_vec3(v)), o);
    }
    for (v, o) in tail.iter().zip(out_tail) {
        *o = Vec3::from_array(packed::unit_by_reciprocal(v.to_array()));
    }
    Ok(())
}

/// Every `f64` vector of `vectors` at unit length, into `out` (M8, `f64`): each axis times
/// the reciprocal of the length. A zero vector gives non-finite axes.
///
/// # Errors
///
/// [`SeriesLengthError`] when `out` is not as long as `vectors`.
pub fn normalize_f64(
    vectors: &[[f64; AXES]],
    out: &mut [[f64; AXES]],
) -> Result<(), SeriesLengthError> {
    same_lengths(vectors.len(), &[out.len()])?;
    let (packs, tail) = vectors.as_chunks::<WIDE_F64_LANES>();
    let (out_packs, out_tail) = out.as_chunks_mut::<WIDE_F64_LANES>();
    for (v, o) in packs.iter().zip(out_packs) {
        let axis = |a: usize| WideF64::new(core::array::from_fn(|i| v[i][a]));
        let unit = packed::unit_by_reciprocal(core::array::from_fn(axis));
        let (x, y, z) = (unit[0].to_array(), unit[1].to_array(), unit[2].to_array());
        for (i, slot) in o.iter_mut().enumerate() {
            *slot = [x[i], y[i], z[i]];
        }
    }
    for (v, o) in tail.iter().zip(out_tail) {
        *o = packed::unit_by_reciprocal(*v);
    }
    Ok(())
}

/// Every position of `positions` relative to `camera`, in `f32`, into `out` (M9): the
/// difference in `f64`, then each axis rounded once, as [`WorldPosition::relative_to`]
/// does, which gives the same bits.
///
/// # Errors
///
/// [`SeriesLengthError`] when `out` is not as long as `positions`.
pub fn relative_to_camera(
    camera: WorldPosition,
    positions: &[WorldPosition],
    out: &mut [Vec3],
) -> Result<(), SeriesLengthError> {
    same_lengths(positions.len(), &[out.len()])?;
    let eye = camera.to_array();
    let packed_eye = eye.map(WideF64::splat);
    let (packs, tail) = positions.as_chunks::<WIDE_F64_LANES>();
    let (out_packs, out_tail) = out.as_chunks_mut::<WIDE_F64_LANES>();
    for (p, o) in packs.iter().zip(out_packs) {
        let each = p.each_ref().map(|w| w.to_array());
        let axis = |a: usize| WideF64::new(core::array::from_fn(|i| each[i][a]));
        let d = packed::difference(core::array::from_fn(axis), packed_eye);
        let (x, y, z) = (d[0].to_array(), d[1].to_array(), d[2].to_array());
        for (i, slot) in o.iter_mut().enumerate() {
            // The one rounding to `f32` of a position relative to the camera.
            *slot = Vec3::new(x[i] as f32, y[i] as f32, z[i] as f32);
        }
    }
    for (p, o) in tail.iter().zip(out_tail) {
        *o = p.relative_to(camera);
    }
    Ok(())
}

/// Fixed (structure): the packs of `f32` a sum keeps apart before adding them together. The
/// order of the sum, which gives its bits on every machine, is written for four: the packs
/// are added two by two below.
const F32_SUM_PACKS: usize = 4;
/// Fixed (structure): the `f32` a sum takes at each step: four packs of four.
const F32_SUM_STEP: usize = F32_SUM_PACKS * F32_LANES;
/// Fixed (structure): the packs of `f64` a sum keeps apart before adding them together. The
/// order of the sum, which gives its bits on every machine, is written for four: the packs
/// are added two by two below.
const F64_SUM_PACKS: usize = 4;
/// Fixed (structure): the `f64` a sum takes at each step: four packs of two.
const F64_SUM_STEP: usize = F64_SUM_PACKS * F64_LANES;
/// Fixed (structure): the running packs the reduction of a sum adds, as it is written below:
/// `(s₀ + s₁) + (s₂ + s₃)`.
const REDUCED_PACKS: usize = 4;
// The reductions below are written for `REDUCED_PACKS` running packs: a number of packs that
// differs stops the build instead of giving a wrong sum.
const _: () = assert!(F32_SUM_PACKS == REDUCED_PACKS);
const _: () = assert!(F64_SUM_PACKS == REDUCED_PACKS);

/// The sum of `values`, in a fixed order whatever the machine: sixteen running sums, value
/// `i` of each step of sixteen going to sum `i`; the sixteen sums added pack by pack, then
/// lane by lane, `((s₀ + s₁) + (s₂ + s₃))`; then the values left after the last full step,
/// one after the other. The empty sum is zero.
#[must_use]
pub fn sum_f32(values: &[f32]) -> f32 {
    let (steps, tail) = values.as_chunks::<F32_SUM_STEP>();
    let mut running = [f32x4::splat(0.0); F32_SUM_PACKS];
    for step in steps {
        let (packs, _) = step.as_chunks::<F32_LANES>();
        for (sum, pack) in running.iter_mut().zip(packs) {
            *sum += f32x4::new(*pack);
        }
    }
    let packed_total = (running[0] + running[1]) + (running[2] + running[3]);
    let lanes = packed_total.to_array();
    let mut total = (lanes[0] + lanes[1]) + (lanes[2] + lanes[3]);
    for v in tail {
        total += v;
    }
    total
}

/// The sum of `values`, in a fixed order whatever the machine: eight running sums, value
/// `i` of each step of eight going to sum `i`; the eight sums added pack by pack, then lane
/// by lane, `(s₀ + s₁)`; then the values left after the last full step, one after the other.
/// The empty sum is zero.
#[must_use]
pub fn sum_f64(values: &[f64]) -> f64 {
    let (steps, tail) = values.as_chunks::<F64_SUM_STEP>();
    let mut running = [f64x2::splat(0.0); F64_SUM_PACKS];
    for step in steps {
        let (packs, _) = step.as_chunks::<F64_LANES>();
        for (sum, pack) in running.iter_mut().zip(packs) {
            *sum += f64x2::new(*pack);
        }
    }
    let packed_total = (running[0] + running[1]) + (running[2] + running[3]);
    let lanes = packed_total.to_array();
    let mut total = lanes[0] + lanes[1];
    for v in tail {
        total += v;
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stored::Mat3;
    use crate::test_values::{TestValues, near};
    use crate::volume::Plane;

    /// Lengths that leave every possible tail after the last full pack.
    const LENGTHS: core::ops::RangeInclusive<usize> = 0..=11;

    fn world_positions(values: &mut TestValues, count: usize, reach: f64) -> Vec<WorldPosition> {
        (0..count)
            .map(|_| {
                WorldPosition::from_array([
                    values.f64_in(-reach, reach),
                    values.f64_in(-reach, reach),
                    values.f64_in(-reach, reach),
                ])
            })
            .collect()
    }

    fn affine(values: &mut TestValues) -> Affine {
        Affine::from_scale_rotation_translation(
            values.vec3_in(0.5, 2.0),
            values.rotation(),
            values.vec3_in(-50.0, 50.0),
        )
    }

    #[test]
    fn points_through_a_transform() {
        let mut values = TestValues::new(30);
        let m = affine(&mut values);
        for n in LENGTHS {
            let points: Vec<Vec3> = (0..n).map(|_| values.vec3_in(-10.0, 10.0)).collect();
            let mut out = vec![Vec3::ZERO; n];
            assert_eq!(transform_points(&m, &points, &mut out), Ok(()));
            for (p, o) in points.iter().zip(&out) {
                assert!(near(*o, m.transform_point(p.to_aligned()).store(), 1.0e-4));
            }
        }
    }

    #[test]
    fn world_points_through_a_transform_give_the_same_bits() {
        let mut values = TestValues::new(31);
        let linear = Mat3::from_scale_rotation(values.vec3_in(0.5, 2.0), values.rotation());
        let m = WorldAffine::from_parts(
            linear.to_cols_array().map(f64::from),
            WorldPosition::from_array([1.0e6, -2.0e5, 3.0e4]),
        );
        for n in LENGTHS {
            let points = world_positions(&mut values, n, 100.0);
            let mut out = vec![WorldPosition::ORIGIN; n];
            assert_eq!(transform_world_points(&m, &points, &mut out), Ok(()));
            for (p, o) in points.iter().zip(&out) {
                assert_eq!(*o, m.transform_point(*p));
            }
        }
    }

    #[test]
    fn rotations_give_the_same_bits_as_one_by_one() {
        let mut values = TestValues::new(32);
        for n in LENGTHS {
            let rotations: Vec<Quat> = (0..n).map(|_| values.rotation()).collect();
            let vectors: Vec<Vec3> = (0..n).map(|_| values.vec3_in(-10.0, 10.0)).collect();
            let mut out = vec![Vec3::ZERO; n];
            assert_eq!(rotate_vectors(&rotations, &vectors, &mut out), Ok(()));
            for ((q, v), o) in rotations.iter().zip(&vectors).zip(&out) {
                assert_eq!(*o, q.rotate(*v));
            }
            let starts = world_positions(&mut values, n, 1.0e7);
            let mut moved = vec![WorldPosition::ORIGIN; n];
            assert_eq!(
                offset_rotated(&starts, &rotations, &vectors, &mut moved),
                Ok(())
            );
            for (((s, q), v), m) in starts.iter().zip(&rotations).zip(&vectors).zip(&moved) {
                assert_eq!(*m, s.offset_rotated(*q, *v));
            }
        }
    }

    #[test]
    fn boxes_through_their_transforms() {
        let mut values = TestValues::new(33);
        for n in LENGTHS {
            let transforms: Vec<Affine> = (0..n).map(|_| affine(&mut values)).collect();
            let boxes: Vec<Aabb> = (0..n)
                .map(|_| {
                    let centre = values.vec3_in(-5.0, 5.0);
                    Aabb::from_center_half_extent(centre, values.vec3_in(0.1, 2.0))
                })
                .collect();
            let mut out = vec![Aabb::default(); n];
            assert_eq!(transform_boxes(&transforms, &boxes, &mut out), Ok(()));
            for ((t, b), o) in transforms.iter().zip(&boxes).zip(&out) {
                assert_eq!(*o, b.transformed(t));
            }
            // Every other box empty: kept as it is, by the series as by the box alone.
            let mixed: Vec<Aabb> = boxes
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    if i % 2 == 0 {
                        Aabb::new(b.max, b.min)
                    } else {
                        *b
                    }
                })
                .collect();
            assert_eq!(transform_boxes(&transforms, &mixed, &mut out), Ok(()));
            for ((t, b), o) in transforms.iter().zip(&mixed).zip(&out) {
                assert_eq!(*o, b.transformed(t));
                assert_eq!(o.is_empty(), b.is_empty());
            }
        }
    }

    #[test]
    fn ray_decisions_are_those_of_one_box_at_a_time() {
        let mut values = TestValues::new(34);
        let rays = [
            Ray::new(
                Vec3::new(-20.0, 0.5, 0.25),
                Vec3::new(1.0, 0.05, -0.02),
                60.0,
            ),
            Ray::new(Vec3::new(0.0, -20.0, 1.0), Vec3::Y, f32::INFINITY),
            Ray::new(Vec3::new(1.0, 1.0, -20.0), Vec3::new(0.0, -0.0, 1.0), 25.0),
        ];
        for ray in &rays {
            for n in LENGTHS {
                let boxes: Vec<Aabb> = (0..n)
                    .map(|_| {
                        let centre = values.vec3_in(-3.0, 3.0);
                        Aabb::from_center_half_extent(centre, values.vec3_in(0.5, 3.0))
                    })
                    .collect();
                let mut hits = vec![false; n];
                assert_eq!(ray_hits_boxes(ray, &boxes, &mut hits), Ok(()));
                for (b, h) in boxes.iter().zip(&hits) {
                    assert_eq!(*h, ray.hits_aabb(b));
                }
            }
        }
    }

    #[test]
    fn sphere_decisions_are_those_of_one_sphere_at_a_time() {
        let mut values = TestValues::new(35);
        let frustum = Frustum::from_planes([
            Plane::new(Vec3::new(0.6, 0.0, 0.8), 2.0),
            Plane::new(Vec3::new(-0.6, 0.0, 0.8), 2.0),
            Plane::new(Vec3::new(0.0, 0.6, 0.8), 2.0),
            Plane::new(Vec3::new(0.0, -0.6, 0.8), 2.0),
            Plane::new(Vec3::Z, -0.1),
            Plane::new(-Vec3::Z, 100.0),
        ]);
        for n in LENGTHS {
            let spheres: Vec<Sphere> = (0..n)
                .map(|_| Sphere::new(values.vec3_in(-30.0, 30.0), values.f32_in(0.0, 5.0)))
                .collect();
            let mut visible = vec![false; n];
            assert_eq!(spheres_in_frustum(&frustum, &spheres, &mut visible), Ok(()));
            for (s, v) in spheres.iter().zip(&visible) {
                assert_eq!(*v, frustum.contains_sphere(s));
            }
        }
    }

    #[test]
    fn normalised_series() {
        let mut values = TestValues::new(36);
        for n in LENGTHS {
            let vectors: Vec<Vec3> = (0..n).map(|_| values.vec3_in(-100.0, 100.0)).collect();
            let mut out = vec![Vec3::ZERO; n];
            assert_eq!(normalize(&vectors, &mut out), Ok(()));
            for (v, o) in vectors.iter().zip(&out) {
                assert!(near(*o, v.normalize(), 1.0e-6));
                let mut alone = [Vec3::ZERO];
                assert_eq!(normalize(&[*v], &mut alone), Ok(()));
                assert_eq!(alone[0], *o);
            }
            let doubles: Vec<[f64; 3]> = vectors
                .iter()
                .map(|v| v.to_array().map(f64::from))
                .collect();
            let mut unit = vec![[0.0; 3]; n];
            assert_eq!(normalize_f64(&doubles, &mut unit), Ok(()));
            for (d, u) in doubles.iter().zip(&unit) {
                let length = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
                assert!((length - 1.0).abs() < 1.0e-15);
                // The same element computed alone, outside any pack: the same bits.
                let mut alone = [[0.0; 3]];
                assert_eq!(normalize_f64(&[*d], &mut alone), Ok(()));
                assert_eq!(alone[0].map(f64::to_bits), u.map(f64::to_bits));
            }
        }
    }

    #[test]
    fn positions_relative_to_a_camera_give_the_same_bits() {
        let mut values = TestValues::new(37);
        let camera = WorldPosition::from_array([6.4e6, 1.0e5, -2.0e3]);
        for n in LENGTHS {
            let positions = world_positions(&mut values, n, 7.0e6);
            let mut out = vec![Vec3::ZERO; n];
            assert_eq!(relative_to_camera(camera, &positions, &mut out), Ok(()));
            for (p, o) in positions.iter().zip(&out) {
                assert_eq!(*o, p.relative_to(camera));
            }
        }
    }

    #[test]
    fn sums_follow_their_written_order() {
        let mut values = TestValues::new(38);
        for n in [0, 1, 7, 15, 16, 17, 33, 1_000] {
            let singles: Vec<f32> = (0..n).map(|_| values.f32_in(-1.0, 1.0)).collect();
            let mut running = [0.0_f32; F32_SUM_STEP];
            let full = n - n % F32_SUM_STEP;
            for (i, v) in singles[..full].iter().enumerate() {
                running[i % F32_SUM_STEP] += v;
            }
            let packs: [f32; F32_LANES] = core::array::from_fn(|l| {
                (running[l] + running[4 + l]) + (running[8 + l] + running[12 + l])
            });
            let mut want = (packs[0] + packs[1]) + (packs[2] + packs[3]);
            for v in &singles[full..] {
                want += v;
            }
            assert_eq!(sum_f32(&singles).to_bits(), want.to_bits());

            let doubles: Vec<f64> = (0..n).map(|_| values.f64_in(-1.0, 1.0)).collect();
            let mut running = [0.0_f64; F64_SUM_STEP];
            let full = n - n % F64_SUM_STEP;
            for (i, v) in doubles[..full].iter().enumerate() {
                running[i % F64_SUM_STEP] += v;
            }
            let packs: [f64; F64_LANES] = core::array::from_fn(|l| {
                (running[l] + running[2 + l]) + (running[4 + l] + running[6 + l])
            });
            let mut want = packs[0] + packs[1];
            for v in &doubles[full..] {
                want += v;
            }
            assert_eq!(sum_f64(&doubles).to_bits(), want.to_bits());
        }
        assert_eq!(sum_f32(&[]), 0.0);
    }

    #[test]
    fn mismatched_lengths_write_nothing() {
        let points = [Vec3::ONE; 5];
        let mut out = [Vec3::ZERO; 4];
        assert_eq!(
            transform_points(&Affine::IDENTITY, &points, &mut out),
            Err(SeriesLengthError {
                expected: 5,
                found: 4
            })
        );
        assert_eq!(out, [Vec3::ZERO; 4]);
        let error = rotate_vectors(&[Quat::IDENTITY; 3], &points, &mut out);
        assert_eq!(
            error,
            Err(SeriesLengthError {
                expected: 3,
                found: 5
            })
        );
        assert_eq!(
            SeriesLengthError {
                expected: 3,
                found: 5
            }
            .to_string(),
            "a slice of the series has 5 elements where 3 were expected"
        );
    }
}

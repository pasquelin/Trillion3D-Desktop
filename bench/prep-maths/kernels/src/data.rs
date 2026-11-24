//! The inputs, generated once per loop and per size from a fixed seed, before any timing, and
//! the same for every candidate. Every input is a number an `f32` holds exactly, but the world
//! positions of M9 (double precision by purpose). The quaternions are drawn so that their `f32`
//! rounding is unit to 1e-9 ([`Rng::unit_quaternion`]): the forms of both precisions read the
//! same quaternion to that tolerance (the double-precision forms of M4-rotate read it
//! renormalised, [`unit64`]). The draws of a loop are made element after element, so the
//! inputs of a size are the first ones of a larger size.

use crate::kernel::Packed;
use glam::{DAffine3, DMat4, DQuat, DVec3};

// --- Protocol: the bounds of the draws, the ones the bench's README documents ---------------

/// Points, vectors, translations, box centres, ray origins and sphere centres (x, y) are drawn
/// in `[-POINT_HALF, POINT_HALF]` on each axis.
pub const POINT_HALF: f64 = 100.0;
/// Scales are drawn in this range on each axis.
pub const SCALE: (f64, f64) = (0.5, 2.0);
/// Half sides of a box.
pub const BOX_HALF_SIDE: (f64, f64) = (0.1, 10.0);
/// A quaternion is drawn in the cube `[-1, 1]⁴` and kept when its squared length lies in this
/// range, then normalised: uniform on the sphere, and far from zero, before the filter of
/// [`QUATERNION_UNIT_TOLERANCE`], which keeps only some of them.
pub const QUATERNION_KEPT_SQUARED_LENGTH: (f64, f64) = (0.01, 1.0);
/// A quaternion is kept only when the sum of the squares of its `f32` rounding, in `f64`, is
/// within this of 1.
pub const QUATERNION_UNIT_TOLERANCE: f64 = 1e-9;
/// The most draws for one quaternion before the generator gives up.
pub const QUATERNION_MOST_DRAWS: u32 = 100_000;
/// The least squared length of a vector to normalise (M8).
pub const VECTOR_LEAST_SQUARED_LENGTH: f64 = 1e-6;
/// A ray's direction is drawn in the cube `[-1, 1]³` and kept when at least this long...
pub const RAY_DIRECTION_LEAST_LENGTH: f64 = 0.1;
/// ...and when no component of the unit direction is under this, so that its reciprocal is
/// finite for every candidate.
pub const RAY_COMPONENT_FLOOR: f64 = 0.05;
/// How far along the ray a box is placed.
pub const RAY_BOX_DISTANCE: (f64, f64) = (1.0, 50.0);
/// The chance that a box is placed across the ray (a hit) rather than beside it (a miss).
pub const RAY_HIT_CHANCE: f64 = 0.5;
/// A box across the ray has its centre moved off the ray by at most this share of each half
/// side: the ray still crosses it.
pub const RAY_HIT_OFFSET: f64 = 0.5;
/// A box beside the ray is moved across it by twice its half diagonal plus this.
pub const RAY_MISS_MARGIN: f64 = 1.0;
/// The length of a ray: a box farther than this is missed.
pub const RAY_LIMIT: f64 = 1000.0;
/// The near and far planes of the frustum of M7.
pub const FRUSTUM_DEPTH: (f64, f64) = (1.0, 150.0);
/// Sphere centres (z) of M7.
pub const SPHERE_Z: (f64, f64) = (-160.0, 10.0);
/// Sphere radii of M7.
pub const SPHERE_RADIUS: (f64, f64) = (0.5, 5.0);
/// The camera of M9 is drawn in `[-WORLD_HALF, WORLD_HALF]` on each axis (metres): up to about
/// 17 300 km from the origin.
pub const WORLD_HALF: f64 = 1.0e7;
/// The positions of M9 lie within this of the camera on each axis (metres).
pub const WORLD_SPAN: f64 = 5000.0;
/// Interpolation weights.
pub const WEIGHT: (f64, f64) = (0.0, 1.0);

/// The bounds above, as the result writes them (`protocol`). They define the workload: fixed by
/// the commit and by the test of the draws, they are not settings.
pub fn protocol() -> serde_json::Value {
    serde_json::json!({
        "point_half": POINT_HALF,
        "scale": SCALE,
        "box_half_side": BOX_HALF_SIDE,
        "quaternion_kept_squared_length": QUATERNION_KEPT_SQUARED_LENGTH,
        "quaternion_unit_tolerance": QUATERNION_UNIT_TOLERANCE,
        "quaternion_most_draws": QUATERNION_MOST_DRAWS,
        "vector_least_squared_length": VECTOR_LEAST_SQUARED_LENGTH,
        "ray_direction_least_length": RAY_DIRECTION_LEAST_LENGTH,
        "ray_component_floor": RAY_COMPONENT_FLOOR,
        "ray_box_distance": RAY_BOX_DISTANCE,
        "ray_hit_chance": RAY_HIT_CHANCE,
        "ray_hit_offset": RAY_HIT_OFFSET,
        "ray_miss_margin": RAY_MISS_MARGIN,
        "ray_limit": RAY_LIMIT,
        "frustum_depth": FRUSTUM_DEPTH,
        "sphere_z": SPHERE_Z,
        "sphere_radius": SPHERE_RADIUS,
        "world_half": WORLD_HALF,
        "world_span": WORLD_SPAN,
        "weight": WEIGHT,
    })
}

// --- The generator ----------------------------------------------------------------------------

/// FNV-1a, which mixes a loop's name into the seed.
const FNV_OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01B3;
/// SplitMix64's step and mixing constants.
const SPLITMIX_STEP: u64 = 0x9E37_79B9_7F4A_7C15;
const SPLITMIX_MIX: (u64, u64) = (0xBF58_476D_1CE4_E5B9, 0x94D0_49BB_1331_11EB);
/// Bits of an `f64` mantissa: a draw in `[0, 1)` keeps this many high bits.
const UNIT_BITS: u32 = 53;

/// `state` with `bytes` mixed in, one FNV-1a step per byte.
fn fnv1a(state: u64, bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(state, |h, byte| {
        (h ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
    })
}

/// SplitMix64: the generator of the inputs and of the order of the samples, nothing else.
pub struct Rng(u64);

impl Rng {
    /// The stream `stream`: the seed mixed with its name (FNV-1a).
    pub fn new(seed: u64, stream: &str) -> Self {
        Rng(fnv1a(seed ^ FNV_OFFSET_BASIS, stream.bytes()))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(SPLITMIX_STEP);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(SPLITMIX_MIX.0);
        z = (z ^ (z >> 27)).wrapping_mul(SPLITMIX_MIX.1);
        z ^ (z >> 31)
    }

    /// Uniform in `[0, 1)`, 53 bits.
    fn unit(&mut self) -> f64 {
        (self.next() >> (64 - UNIT_BITS)) as f64 / (1u64 << UNIT_BITS) as f64
    }

    /// Uniform in `0..count`, for `count` small against 2⁵³.
    pub fn below(&mut self, count: usize) -> usize {
        ((self.unit() * count as f64) as usize).min(count.saturating_sub(1))
    }

    /// Uniform in `[low, high)`, at full double precision.
    pub fn range_f64(&mut self, (low, high): (f64, f64)) -> f64 {
        low + (high - low) * self.unit()
    }

    /// Uniform in `[low, high]`, rounded to a number an `f32` holds.
    pub fn range(&mut self, bounds: (f64, f64)) -> f64 {
        single(self.range_f64(bounds))
    }

    /// A point of the cube of [`POINT_HALF`].
    pub fn point(&mut self) -> [f64; 3] {
        [0; 3].map(|_| self.range((-POINT_HALF, POINT_HALF)))
    }

    /// A unit quaternion `(x, y, z, w)`: drawn uniform on the sphere, rounded to `f32`, and kept
    /// only when its rounding is unit to [`QUATERNION_UNIT_TOLERANCE`], measured in `f64`. The
    /// distribution is therefore the uniform one filtered by that test, no longer exactly
    /// uniform. Every form reads the same values to that tolerance, and none of them a
    /// quaternion further from unit (the double-precision forms of M4-rotate read it
    /// renormalised: [`unit64`]). See [`Rng::unit_quaternion_drawn`] for the rate; after
    /// [`QUATERNION_MOST_DRAWS`] draws the generator stops, saying so, rather than loop.
    pub fn unit_quaternion(&mut self) -> [f64; 4] {
        self.unit_quaternion_drawn().0
    }

    /// [`Rng::unit_quaternion`], and the number of points of the cube it drew for it. Measured
    /// by a test on 10 000 quaternions: 0.66 % of the points drawn give a quaternion kept (a
    /// point of the cube falls in the kept shell 31 % of the times, then its rounding is unit
    /// to the tolerance about 2 % of the times), so about 151 points per quaternion. Its cost,
    /// about 1.5 µs a quaternion in a release build, is an estimate, not a measure: one reading
    /// on a busy machine, by a test not kept in the repository.
    fn unit_quaternion_drawn(&mut self) -> ([f64; 4], u32) {
        let (least, most) = QUATERNION_KEPT_SQUARED_LENGTH;
        for draw in 1..=QUATERNION_MOST_DRAWS {
            let q = [0; 4].map(|_| self.range_f64((-1.0, 1.0)));
            let squared: f64 = q.iter().map(|v| v * v).sum();
            if !(least..=most).contains(&squared) {
                continue;
            }
            let length = squared.sqrt();
            let rounded = q.map(|v| single(v / length));
            let unit: f64 = rounded.iter().map(|v| v * v).sum();
            if (unit - 1.0).abs() <= QUATERNION_UNIT_TOLERANCE {
                return (rounded, draw);
            }
        }
        panic!(
            "no quaternion whose f32 rounding is unit to {QUATERNION_UNIT_TOLERANCE} in \
             {QUATERNION_MOST_DRAWS} draws: the protocol of the inputs cannot be met"
        )
    }

    /// A translation, rotation and scale.
    pub fn trs(&mut self) -> Trs {
        Trs {
            t: self.point(),
            r: self.unit_quaternion(),
            s: [0; 3].map(|_| self.range(SCALE)),
        }
    }

    /// A well-conditioned affine transform: the composition of [`Rng::trs`], rounded to `f32`.
    pub fn affine(&mut self) -> Affine {
        let Trs { t, r, s } = self.trs();
        let m = DAffine3::from_scale_rotation_translation(
            DVec3::from_array(s),
            DQuat::from_array(r),
            DVec3::from_array(t),
        );
        Affine(m.to_cols_array().map(single))
    }

    /// A box: centre in the cube of [`POINT_HALF`], half sides in [`BOX_HALF_SIDE`].
    pub fn aabb(&mut self) -> [[f64; 3]; 2] {
        let centre = self.point();
        let half = [0; 3].map(|_| self.range(BOX_HALF_SIDE));
        [
            core::array::from_fn(|a| single(centre[a] - half[a])),
            core::array::from_fn(|a| single(centre[a] + half[a])),
        ]
    }

    /// A ray and its four boxes (see the protocol constants of the ray).
    pub fn ray_boxes(&mut self) -> RayBoxes {
        let origin = self.point();
        let direction = loop {
            let d = DVec3::from_array([0; 3].map(|_| self.range_f64((-1.0, 1.0))));
            let length = d.length();
            let unit = d / length;
            if length >= RAY_DIRECTION_LEAST_LENGTH
                && unit
                    .to_array()
                    .iter()
                    .all(|v| v.abs() >= RAY_COMPONENT_FLOOR)
            {
                break unit;
            }
        };
        let across = direction.any_orthonormal_vector();
        let boxes = [0; 4].map(|_| {
            let half = DVec3::from_array([0; 3].map(|_| self.range(BOX_HALF_SIDE)));
            let along = self.range_f64(RAY_BOX_DISTANCE);
            let hit = self.unit() < RAY_HIT_CHANCE;
            let beside = if hit {
                let offset = (-RAY_HIT_OFFSET, RAY_HIT_OFFSET);
                DVec3::from_array([0; 3].map(|_| self.range_f64(offset))) * half
            } else {
                across * (2.0 * half.length() + RAY_MISS_MARGIN)
            };
            let centre = DVec3::from_array(origin) + direction * along + beside;
            [
                (centre - half).to_array().map(single),
                (centre + half).to_array().map(single),
            ]
        });
        RayBoxes {
            origin,
            inverse: direction.to_array().map(|d| single(1.0 / single(d))),
            boxes,
        }
    }

    /// A sphere around the frustum: `(x, y, z, r)`.
    pub fn sphere(&mut self) -> [f64; 4] {
        [
            self.range((-POINT_HALF, POINT_HALF)),
            self.range((-POINT_HALF, POINT_HALF)),
            self.range(SPHERE_Z),
            self.range(SPHERE_RADIUS),
        ]
    }

    /// The camera of M9.
    pub fn camera(&mut self) -> [f64; 3] {
        [0; 3].map(|_| self.range_f64((-WORLD_HALF, WORLD_HALF)))
    }

    /// A position of a large world within [`WORLD_SPAN`] of `camera`: double precision, not
    /// rounded.
    pub fn world_position(&mut self, camera: [f64; 3]) -> [f64; 3] {
        camera.map(|c| c + self.range_f64((-WORLD_SPAN, WORLD_SPAN)))
    }

    /// A vector of the cube of [`POINT_HALF`], long enough to normalise.
    pub fn vector(&mut self) -> [f64; 3] {
        loop {
            let v = self.point();
            if v.iter().map(|x| x * x).sum::<f64>() >= VECTOR_LEAST_SQUARED_LENGTH {
                return v;
            }
        }
    }

    /// An interpolation weight.
    pub fn weight(&mut self) -> f64 {
        self.range(WEIGHT)
    }
}

/// A quaternion drawn by [`Rng::unit_quaternion`] renormalised in `f64`: what the
/// double-precision forms of M4-rotate read. Drawn, it is unit to 1e-9, millions of ULP of an
/// `f64`; glam (`DQuat * DVec3`) assumes a unit quaternion, `quaternion::rotate` does not, and
/// the two differ by (|q|² − 1)·v: the exactness in `f64` would measure that gap, not the
/// arithmetic. The other loops are left as drawn: there, both libraries treat the gap alike.
pub fn unit64(q: [f64; 4]) -> [f64; 4] {
    let length = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    q.map(|v| v / length)
}

/// A number rounded to the nearest `f32`, widened back.
pub fn single(value: f64) -> f64 {
    f64::from(value as f32)
}

/// The twelve numbers of an affine transform, column by column: three columns of the linear
/// part, then the translation.
#[derive(Clone, Copy)]
pub struct Affine(pub [f64; 12]);

impl Affine {
    /// Its columns.
    pub fn columns(&self) -> [[f64; 3]; 4] {
        core::array::from_fn(|c| [self.0[3 * c], self.0[3 * c + 1], self.0[3 * c + 2]])
    }

    /// The column-major 4×4 matrix, last row `0, 0, 0, 1` (a copy of the numbers, no arithmetic).
    pub fn matrix16(&self) -> [f64; 16] {
        DMat4::from(DAffine3::from_cols_array(&self.0)).to_cols_array()
    }
}

/// A translation, a unit quaternion `(x, y, z, w)` rounded to `f32`, and a scale.
#[derive(Clone, Copy)]
pub struct Trs {
    pub t: [f64; 3],
    pub r: [f64; 4],
    pub s: [f64; 3],
}

impl Packed for Trs {
    const BYTES: usize = <[f64; 3]>::BYTES * 2 + <[f64; 4]>::BYTES;
}

/// A ray and the four boxes it is tested against: origin, reciprocal of the direction, boxes.
#[derive(Clone, Copy)]
pub struct RayBoxes {
    pub origin: [f64; 3],
    pub inverse: [f64; 3],
    pub boxes: [[[f64; 3]; 2]; 4],
}

impl Packed for RayBoxes {
    const BYTES: usize = <[f64; 3]>::BYTES * 2 + <[[[f64; 3]; 2]; 4]>::BYTES;
}

/// The six planes of a perspective frustum looking down `-z` from the origin, a right angle
/// wide and high, between the depths of [`FRUSTUM_DEPTH`]: `(n, d)`, a point `p` inside when
/// `n · p + d ≥ 0`, each `n` of unit length, rounded to `f32`.
pub fn frustum() -> [[f64; 4]; 6] {
    let k = std::f64::consts::FRAC_1_SQRT_2;
    let (near, far) = FRUSTUM_DEPTH;
    [
        [k, 0.0, -k, 0.0],
        [-k, 0.0, -k, 0.0],
        [0.0, k, -k, 0.0],
        [0.0, -k, -k, 0.0],
        [0.0, 0.0, -1.0, -near],
        [0.0, 0.0, 1.0, far],
    ]
    .map(|plane| plane.map(single))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The digest of the draws of this protocol. When the bounds became named constants it
    /// was that of the generator before them (`0x929d_655a_1313_dc17`, commit `b3aa68b`): the
    /// names changed nothing. The quaternions drawn by rejection (second review) changed it on
    /// purpose, to this; a change of protocol changes it again, and says so here.
    const DIGEST_OF_DRAWS: u64 = 0x25dd_17d6_252c_c497;

    /// FNV-1a over the bits of every number drawn by every generator, 64 draws each.
    fn draws_digest() -> u64 {
        let mut hash = FNV_OFFSET_BASIS;
        let mut eat = |values: &[f64]| {
            for v in values {
                hash = fnv1a(hash, v.to_bits().to_le_bytes());
            }
        };
        let mut rng = Rng::new(20_261_117, "digest");
        for _ in 0..64 {
            eat(&rng.point());
            eat(&rng.unit_quaternion());
            let t = rng.trs();
            eat(&t.t);
            eat(&t.r);
            eat(&t.s);
            eat(&rng.affine().0);
            eat(&rng.aabb().concat());
            let r = rng.ray_boxes();
            eat(&r.origin);
            eat(&r.inverse);
            for b in r.boxes {
                eat(&b.concat());
            }
            eat(&rng.sphere());
            let camera = rng.camera();
            eat(&rng.world_position(camera));
            eat(&rng.vector());
            eat(&[rng.weight()]);
        }
        for plane in frustum() {
            eat(&plane);
        }
        hash
    }

    #[test]
    fn the_draws_are_those_of_the_protocol() {
        let digest = draws_digest();
        assert_eq!(digest, DIGEST_OF_DRAWS, "digest {digest:#018x}");
    }

    #[test]
    fn a_drawn_quaternion_is_unit_in_f32_to_the_tolerance() {
        let mut rng = Rng::new(1, "unit");
        for _ in 0..1000 {
            let q = rng.unit_quaternion();
            assert!(q.iter().all(|v| *v == single(*v)), "an f32 number");
            let squared: f64 = q.iter().map(|v| v * v).sum();
            assert!((squared - 1.0).abs() <= QUATERNION_UNIT_TOLERANCE);
        }
    }

    /// The rate [`Rng::unit_quaternion_drawn`] documents: 10 000 quaternions, the bench's default
    /// seed. Measured 2026-11-17: 151.2 points per quaternion kept, 0.66 %.
    #[test]
    fn the_keep_rate_of_quaternions_is_the_documented_one() {
        let mut rng = Rng::new(20_261_117, "rate");
        let count = 10_000u32;
        let draws: u32 = (0..count).map(|_| rng.unit_quaternion_drawn().1).sum();
        let per_quaternion = f64::from(draws) / f64::from(count);
        assert!((140.0..160.0).contains(&per_quaternion), "{per_quaternion}");
    }

    #[test]
    fn below_stays_below() {
        let mut rng = Rng::new(2, "below");
        assert!((0..10_000).all(|_| rng.below(7) < 7));
    }
}

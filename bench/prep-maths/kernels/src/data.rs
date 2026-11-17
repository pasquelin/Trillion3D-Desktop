//! The inputs, generated once per loop and per size from a fixed seed, before any timing, and
//! the same for every candidate. Every input but the world positions of M9 is a number an
//! `f32` holds exactly: the single- and double-precision forms of a loop read the same values,
//! and an error measured between them comes from the arithmetic alone. The draws of a loop are
//! made element after element, so the inputs of a size are the first ones of a larger size.

use glam::{DAffine3, DQuat, DVec3};

/// SplitMix64: the generator of the inputs, nothing else.
pub struct Rng(u64);

impl Rng {
    /// The stream of a loop: the seed mixed with the loop's name (FNV-1a).
    pub fn new(seed: u64, stream: &str) -> Self {
        let mut state = seed ^ 0xCBF2_9CE4_8422_2325;
        for byte in stream.bytes() {
            state = (state ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3);
        }
        Rng(state)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `[0, 1)`, 53 bits.
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Uniform in `[low, high)`, at full double precision.
    pub fn range_f64(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }

    /// Uniform in `[low, high]`, rounded to a number an `f32` holds.
    pub fn range(&mut self, low: f64, high: f64) -> f64 {
        single(self.range_f64(low, high))
    }

    /// A point in the cube `[-half, half]³`.
    pub fn point(&mut self, half: f64) -> [f64; 3] {
        [0; 3].map(|_| self.range(-half, half))
    }

    /// A unit quaternion `(x, y, z, w)`, uniform on the sphere, rounded to `f32`: unit to the
    /// precision of an `f32`.
    pub fn unit_quaternion(&mut self) -> [f64; 4] {
        loop {
            let q = [0; 4].map(|_| self.range_f64(-1.0, 1.0));
            let squared: f64 = q.iter().map(|v| v * v).sum();
            if (0.01..=1.0).contains(&squared) {
                let length = squared.sqrt();
                return q.map(|v| single(v / length));
            }
        }
    }

    /// A translation, rotation and scale: translation in `[-100, 100]³`, scale in `[0.5, 2]³`.
    pub fn trs(&mut self) -> Trs {
        Trs {
            t: self.point(100.0),
            r: self.unit_quaternion(),
            s: [0; 3].map(|_| self.range(0.5, 2.0)),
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
        let cells = m.to_cols_array().map(single);
        Affine(cells)
    }

    /// A box: centre in `[-100, 100]³`, half sides in `[0.1, 10]`.
    pub fn aabb(&mut self) -> [[f64; 3]; 2] {
        let centre = self.point(100.0);
        let half = [0; 3].map(|_| self.range(0.1, 10.0));
        [0, 1].map(|side| {
            core::array::from_fn(|a| {
                single(if side == 0 {
                    centre[a] - half[a]
                } else {
                    centre[a] + half[a]
                })
            })
        })
    }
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

    /// The column-major 4×4 matrix, last row `0, 0, 0, 1`.
    pub fn matrix16(&self) -> [f64; 16] {
        let c = self.columns();
        let mut m = [0.0; 16];
        for (k, column) in c.iter().enumerate() {
            m[4 * k..4 * k + 3].copy_from_slice(column);
        }
        m[15] = 1.0;
        m
    }
}

/// A translation, a unit quaternion `(x, y, z, w)` and a scale.
#[derive(Clone, Copy)]
pub struct Trs {
    pub t: [f64; 3],
    pub r: [f64; 4],
    pub s: [f64; 3],
}

/// The length of a ray: a box farther than this is missed.
pub const RAY_LIMIT: f64 = 1000.0;

/// A ray and the four boxes it is tested against: origin, reciprocal of the direction, boxes.
/// Each box is placed across the ray (a hit) or beside it (a miss), one chance in two.
pub struct RayBoxes {
    pub origin: [f64; 3],
    pub inverse: [f64; 3],
    pub boxes: [[[f64; 3]; 2]; 4],
}

impl Rng {
    /// A ray from `[-100, 100]³` in a direction none of whose components is under `0.05` in
    /// magnitude (so its reciprocal is finite for every candidate), and its four boxes.
    pub fn ray_boxes(&mut self) -> RayBoxes {
        let origin = self.point(100.0);
        let direction = loop {
            let d = DVec3::from_array([0; 3].map(|_| self.range_f64(-1.0, 1.0)));
            if d.length() >= 0.1 && (d / d.length()).to_array().iter().all(|v| v.abs() >= 0.05) {
                break d / d.length();
            }
        };
        let across = direction.any_orthonormal_vector();
        let boxes = [0; 4].map(|_| {
            let half = DVec3::from_array([0; 3].map(|_| self.range(0.1, 10.0)));
            let along = self.range_f64(1.0, 50.0);
            let hit = self.unit() < 0.5;
            let beside = if hit {
                DVec3::from_array([0; 3].map(|_| self.range_f64(-0.5, 0.5))) * half
            } else {
                across * (2.0 * half.length() + 1.0)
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
}

/// The six planes of a perspective frustum looking down `-z` from the origin, a right angle
/// wide and high, from 1 to 150 away: `(n, d)`, a point `p` inside when `n · p + d ≥ 0`, each
/// `n` of unit length, rounded to `f32`.
pub fn frustum() -> [[f64; 4]; 6] {
    let k = std::f64::consts::FRAC_1_SQRT_2;
    [
        [k, 0.0, -k, 0.0],
        [-k, 0.0, -k, 0.0],
        [0.0, k, -k, 0.0],
        [0.0, -k, -k, 0.0],
        [0.0, 0.0, -1.0, -1.0],
        [0.0, 0.0, 1.0, 150.0],
    ]
    .map(|plane| plane.map(single))
}

impl Rng {
    /// A sphere around the frustum: centre in `[-100, 100]² × [-160, 10]`, radius in `[0.5, 5]`.
    pub fn sphere(&mut self) -> [f64; 4] {
        [
            self.range(-100.0, 100.0),
            self.range(-100.0, 100.0),
            self.range(-160.0, 10.0),
            self.range(0.5, 5.0),
        ]
    }

    /// A position of a large world, about ten thousand kilometres from its origin, within five
    /// kilometres of `camera`: double precision, not rounded.
    pub fn world_position(&mut self, camera: [f64; 3]) -> [f64; 3] {
        camera.map(|c| c + self.range_f64(-5000.0, 5000.0))
    }

    /// A vector of `[-100, 100]³` at least `0.001` long.
    pub fn vector(&mut self) -> [f64; 3] {
        loop {
            let v = self.point(100.0);
            if v.iter().map(|x| x * x).sum::<f64>() >= 1e-6 {
                return v;
            }
        }
    }
}

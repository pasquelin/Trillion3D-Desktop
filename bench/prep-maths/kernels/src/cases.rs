//! The loops M1 to M11 of the demand, one description per loop and per candidate.
//!
//! Where a candidate offers the operation, the loop calls it. Where it does not, the bench
//! writes the shortest loop with the candidate's own operations (`reference_*` and the SoA
//! closures), the same for every candidate, and says how many lines it takes (`Provided`).
//! No maths of the bench's own fills a missing operation: the cell is left out, and
//! [`absent_reason`] says why.

use crate::data::{Affine, RAY_LIMIT, RayBoxes, Rng, Trs, frustum};
use crate::kernel::{Affine16, Kernel, Lanes, Mask, Soa, affine_view, batch, map, plain_view};
use glam::{Affine3A, DAffine3, DMat4, DQuat, DVec3, Mat4, Quat, Vec3, Vec3A, Vec4};
use std::ops::{Add, Mul};
use trillion3d_math::geometry::{box_transform, ray_box};
use trillion3d_math::{matrix, quaternion, vector::vec3, vector::vecn};
use wide::{f32x4, f32x8, f64x2, f64x4};
use wide_for_ultraviolet::CmpGe;

pub const GLAM: &str = "glam";
pub const T3D: &str = "trillion3d-math";
pub const WIDE: &str = "wide";
pub const UV: &str = "ultraviolet";
pub const CANDIDATES: [&str; 4] = [GLAM, T3D, WIDE, UV];

/// How the candidate gives the loop's operation.
#[derive(Clone, Copy)]
pub enum Provided {
    /// One call of the library per element.
    Offered,
    /// A loop written by the bench with the library's operations: the lines of its body per
    /// element (helper functions included), as rustfmt writes them.
    Reference(u32),
}

/// One loop of one candidate.
pub struct Case {
    pub op: &'static str,
    pub precision: &'static str,
    pub candidate: &'static str,
    pub form: &'static str,
    pub provided: Provided,
    /// Computed once, untimed, to serve as the reference of an exactness measure.
    pub reference_only: bool,
    pub kernel: Box<dyn Kernel>,
}

impl Case {
    pub fn id(&self) -> String {
        format!(
            "{}/{}/{}/{}",
            self.op, self.precision, self.candidate, self.form
        )
    }

    /// Whether the elements are laid out by structure of arrays.
    pub fn soa(&self) -> bool {
        self.candidate == WIDE || self.candidate == UV
    }
}

fn case(
    (op, precision): (&'static str, &'static str),
    candidate: &'static str,
    form: &'static str,
    provided: Provided,
    kernel: Box<dyn Kernel>,
) -> Case {
    Case {
        op,
        precision,
        candidate,
        form,
        provided,
        reference_only: false,
        kernel,
    }
}

/// A loop builder: the cases of one loop for `n` elements, inputs drawn from `seed`.
pub type Builder = fn(usize, u64) -> Vec<Case>;

/// The loops, in the order of the demand.
pub const LOOPS: [(&str, Builder); 12] = [
    ("M1", m1),
    ("M2", m2),
    ("M3", m3),
    ("M4-rotate", m4_rotate),
    ("M4-slerp", m4_slerp),
    ("M5", m5),
    ("M6", m6),
    ("M7", m7),
    ("M8", m8),
    ("M9", m9),
    ("M10", m10),
    ("M11", m11),
];

/// Numbers of one element's output, in the canonical order.
pub fn item_len(op: &str) -> usize {
    match op {
        "M1" | "M4-rotate" | "M8" | "M9" => 3,
        "M4-slerp" => 4,
        "M5" => 6,
        "M6" | "M7" => 1,
        _ => 12,
    }
}

/// Whether the outputs of `op` are decisions (1 or 0), not numbers.
pub fn decides(op: &str) -> bool {
    op == "M6" || op == "M7"
}

/// The precisions a loop is measured in.
pub fn precisions(op: &str) -> &'static [&'static str] {
    match op {
        "M7" => &["f32"],
        "M9" => &["f64-to-f32"],
        _ => &["f32", "f64"],
    }
}

/// Why a cell of the coverage table has no case.
pub fn absent_reason(op: &str, precision: &str, candidate: &str) -> &'static str {
    match (op, precision, candidate) {
        ("M11", _, T3D) => {
            "no inverse: matrix::linear offers determinants, the cofactor and decompose_trs, not an inverse"
        }
        ("M8", "f32", T3D) => {
            "offers vec3::normalize_finite_f32 (an Option), not requested by the demand"
        }
        (_, "f32", T3D) => "offered in f64 only",
        ("M1", "f64", UV) => "not requested by the demand (ultraviolet has DVec3x2 and DVec3x4)",
        (_, _, WIDE) => {
            "not requested by the demand; wide offers lanes only (no vector, matrix or quaternion type): \
             a reference loop would have to be written"
        }
        (_, _, UV) => "not requested by the demand; whether ultraviolet offers it was not checked",
        _ => "not requested by the demand",
    }
}

// --- Conversions, outside the timed region ------------------------------------------------

fn f32s<const K: usize>(a: [f64; K]) -> [f32; K] {
    a.map(|v| v as f32)
}
fn v3a(p: &[f64; 3]) -> Vec3A {
    Vec3A::from_array(f32s(*p))
}
fn v3(p: &[f64; 3]) -> Vec3 {
    Vec3::from_array(f32s(*p))
}
fn dv3(p: &[f64; 3]) -> DVec3 {
    DVec3::from_array(*p)
}
fn q32(q: &[f64; 4]) -> Quat {
    Quat::from_array(f32s(*q))
}
fn q64(q: &[f64; 4]) -> DQuat {
    DQuat::from_array(*q)
}
fn a32(a: &Affine) -> Affine3A {
    Affine3A::from_cols_array(&f32s(a.0))
}
fn a64(a: &Affine) -> DAffine3 {
    DAffine3::from_cols_array(&a.0)
}
fn all<T, U>(items: &[T], f: impl Fn(&T) -> U) -> Vec<U> {
    items.iter().map(f).collect()
}

/// Groups of `L` elements of `K` numbers, laid out by structure of arrays.
fn soa<V, const L: usize, const K: usize>(
    items: &[[f64; K]],
    lane: impl Fn([f64; L]) -> V,
) -> Vec<[V; K]> {
    items
        .as_chunks::<L>()
        .0
        .iter()
        .map(|group| core::array::from_fn(|k| lane(core::array::from_fn(|l| group[l][k]))))
        .collect()
}
fn x4(a: [f64; 4]) -> f32x4 {
    f32x4::from(f32s(a))
}
fn x8(a: [f64; 8]) -> f32x8 {
    f32x8::from(f32s(a))
}
fn d2(a: [f64; 2]) -> f64x2 {
    f64x2::from(a)
}
fn d4(a: [f64; 4]) -> f64x4 {
    f64x4::from(a)
}
fn u8x(a: [f64; 8]) -> ultraviolet::f32x8 {
    ultraviolet::f32x8::from(f32s(a))
}
fn uv3(p: [ultraviolet::f32x8; 3]) -> ultraviolet::Vec3x8 {
    ultraviolet::Vec3x8::new(p[0], p[1], p[2])
}

// --- M1: N points by one affine transform --------------------------------------------------

/// The affine transform by structure of arrays: `((c₀·x + c₁·y) + c₂·z) + t`, row by row.
fn affine_soa<V>(points: Vec<[V; 3]>, c: [[V; 3]; 4]) -> Box<dyn Kernel>
where
    V: Copy + Add<Output = V> + Mul<Output = V> + Lanes + 'static,
{
    map(points, move |p: &[V; 3]| {
        Soa::<V, 3>(core::array::from_fn(|r| {
            p[0] * c[0][r] + p[1] * c[1][r] + p[2] * c[2][r] + c[3][r]
        }))
    })
}

fn m1(n: usize, seed: u64) -> Vec<Case> {
    let mut rng = Rng::new(seed, "M1");
    let m = rng.affine();
    let points: Vec<[f64; 3]> = (0..n).map(|_| rng.point(100.0)).collect();
    let (g32, g64, m16, cols) = (a32(&m), a64(&m), m.matrix16(), m.columns());
    let g4 = Mat4::from(g32);
    let single = cols.map(|c| c.map(|v| v as f32));
    let uv = |c: [f32; 3]| ultraviolet::Vec3x8::splat(ultraviolet::Vec3::new(c[0], c[1], c[2]));
    let (uv_linear, uv_t) = (
        ultraviolet::Mat3x8::new(uv(single[0]), uv(single[1]), uv(single[2])),
        uv(single[3]),
    );
    let (f32_, f64_) = (("M1", "f32"), ("M1", "f64"));
    use Provided::{Offered, Reference};
    vec![
        case(
            f32_,
            GLAM,
            "Affine3A::transform_point3a",
            Offered,
            map(all(&points, v3a), move |p| g32.transform_point3a(*p)),
        ),
        case(
            f32_,
            GLAM,
            "Mat4::transform_point3",
            Offered,
            map(all(&points, v3), move |p| g4.transform_point3(*p)),
        ),
        case(
            f32_,
            T3D,
            "matrix::transform_point_f32",
            Offered,
            map(all(&points, |p| f32s(*p)), move |p| {
                matrix::transform_point_f32(&m16, *p)
            }),
        ),
        case(
            f32_,
            WIDE,
            "f32x4 SoA",
            Reference(3),
            affine_soa(soa(&points, x4), single.map(|c| c.map(f32x4::splat))),
        ),
        case(
            f32_,
            WIDE,
            "f32x8 SoA",
            Reference(3),
            affine_soa(soa(&points, x8), single.map(|c| c.map(f32x8::splat))),
        ),
        case(
            f32_,
            UV,
            "Mat3x8 * Vec3x8 + Vec3x8",
            Reference(2),
            map(soa(&points, u8x), move |p| {
                let q = uv_linear * uv3(*p) + uv_t;
                Soa([q.x, q.y, q.z])
            }),
        ),
        case(
            f64_,
            GLAM,
            "DAffine3::transform_point3",
            Offered,
            map(all(&points, dv3), move |p| g64.transform_point3(*p)),
        ),
        case(
            f64_,
            T3D,
            "matrix::transform_point",
            Offered,
            map(points.clone(), move |p| matrix::transform_point(&m16, *p)),
        ),
        case(
            f64_,
            WIDE,
            "f64x2 SoA",
            Reference(3),
            affine_soa(soa(&points, d2), cols.map(|c| c.map(f64x2::splat))),
        ),
        case(
            f64_,
            WIDE,
            "f64x4 SoA",
            Reference(3),
            affine_soa(soa(&points, d4), cols.map(|c| c.map(f64x4::splat))),
        ),
    ]
}

// --- M2: N products parent × local ---------------------------------------------------------

fn m2(n: usize, seed: u64) -> Vec<Case> {
    let mut rng = Rng::new(seed, "M2");
    let pairs: Vec<(Affine, Affine)> = (0..n).map(|_| (rng.affine(), rng.affine())).collect();
    let flat = |pick: fn(&(Affine, Affine)) -> &Affine| -> Vec<f64> {
        pairs
            .iter()
            .flat_map(|pair| pick(pair).matrix16())
            .collect()
    };
    let (a, b) = (flat(|p| &p.0), flat(|p| &p.1));
    let (f32_, f64_) = (("M2", "f32"), ("M2", "f64"));
    use Provided::Offered;
    vec![
        case(
            f32_,
            GLAM,
            "Mat4 * Mat4",
            Offered,
            map(
                all(&pairs, |(a, b)| (Mat4::from(a32(a)), Mat4::from(a32(b)))),
                |(a, b)| *a * *b,
            ),
        ),
        case(
            f32_,
            GLAM,
            "Affine3A * Affine3A",
            Offered,
            map(all(&pairs, |(a, b)| (a32(a), a32(b))), |(a, b)| *a * *b),
        ),
        case(
            f32_,
            T3D,
            "matrix::multiply_matrix4::<f32>",
            Offered,
            map(
                all(&pairs, |(a, b)| (f32s(a.matrix16()), f32s(b.matrix16()))),
                |(a, b)| Affine16(matrix::multiply_matrix4(a, b)),
            ),
        ),
        case(
            f64_,
            GLAM,
            "DMat4 * DMat4",
            Offered,
            map(
                all(&pairs, |(a, b)| (DMat4::from(a64(a)), DMat4::from(a64(b)))),
                |(a, b)| *a * *b,
            ),
        ),
        case(
            f64_,
            T3D,
            "matrix::multiply_matrix4_batch",
            Offered,
            batch(
                (a, b),
                16 * n,
                |(a, b): &(Vec<f64>, Vec<f64>), out: &mut [f64]| {
                    matrix::multiply_matrix4_batch(out, a, b, a.len() / 16);
                },
                affine_view,
            ),
        ),
    ]
}

// --- M3: N matrices from translation, rotation, scale ---------------------------------------

fn m3(n: usize, seed: u64) -> Vec<Case> {
    let mut rng = Rng::new(seed, "M3");
    let trs: Vec<Trs> = (0..n).map(|_| rng.trs()).collect();
    use Provided::Offered;
    vec![
        case(
            ("M3", "f32"),
            GLAM,
            "Affine3A::from_scale_rotation_translation",
            Offered,
            map(
                all(&trs, |x| (v3(&x.s), q32(&x.r), v3(&x.t))),
                |(s, r, t)| Affine3A::from_scale_rotation_translation(*s, *r, *t),
            ),
        ),
        case(
            ("M3", "f64"),
            GLAM,
            "DAffine3::from_scale_rotation_translation",
            Offered,
            map(
                all(&trs, |x| (dv3(&x.s), q64(&x.r), dv3(&x.t))),
                |(s, r, t)| DAffine3::from_scale_rotation_translation(*s, *r, *t),
            ),
        ),
        case(
            ("M3", "f64"),
            T3D,
            "matrix::compose_trs",
            Offered,
            map(trs, |x| Affine16(matrix::compose_trs(x.t, x.r, x.s))),
        ),
    ]
}

// --- M4: N rotations of N vectors; N slerps --------------------------------------------------

fn m4_rotate(n: usize, seed: u64) -> Vec<Case> {
    let mut rng = Rng::new(seed, "M4-rotate");
    let pairs: Vec<([f64; 4], [f64; 3])> = (0..n)
        .map(|_| (rng.unit_quaternion(), rng.point(100.0)))
        .collect();
    let quats: Vec<[f64; 4]> = all(&pairs, |p| p.0);
    let vectors: Vec<[f64; 3]> = all(&pairs, |p| p.1);
    let rotors = soa(&quats, u8x)
        .into_iter()
        .map(ultraviolet::Rotor3x8::from_quaternion_array);
    let uv_input: Vec<_> = rotors
        .zip(soa(&vectors, u8x))
        .map(|(r, v)| (r, uv3(v)))
        .collect();
    use Provided::Offered;
    vec![
        case(
            ("M4-rotate", "f32"),
            GLAM,
            "Quat * Vec3A",
            Offered,
            map(all(&pairs, |(q, v)| (q32(q), v3a(v))), |(q, v)| *q * *v),
        ),
        case(
            ("M4-rotate", "f32"),
            UV,
            "Rotor3x8 * Vec3x8",
            Offered,
            map(uv_input, |(r, v)| {
                let q = *r * *v;
                Soa([q.x, q.y, q.z])
            }),
        ),
        case(
            ("M4-rotate", "f64"),
            GLAM,
            "DQuat * DVec3",
            Offered,
            map(all(&pairs, |(q, v)| (q64(q), dv3(v))), |(q, v)| *q * *v),
        ),
        case(
            ("M4-rotate", "f64"),
            T3D,
            "quaternion::rotate",
            Offered,
            map(pairs, |(q, v)| quaternion::rotate(*q, *v)),
        ),
    ]
}

/// The slerp of the library's animation sampler: the arc, its weights, the weighted sum, then
/// the normalisation of the web engine's `normalizeQuaternion`.
fn reference_slerp_t3d(a: [f64; 4], b: [f64; 4], w: f64) -> [f64; 4] {
    let mut q = vecn::weighted_sum(
        [a, b],
        quaternion::slerp_weights(w, quaternion::slerp_arc(a, b)),
    );
    quaternion::normalize(&mut q);
    q
}

fn m4_slerp(n: usize, seed: u64) -> Vec<Case> {
    let mut rng = Rng::new(seed, "M4-slerp");
    let input: Vec<([f64; 4], [f64; 4], f64)> = (0..n)
        .map(|_| {
            (
                rng.unit_quaternion(),
                rng.unit_quaternion(),
                rng.range(0.0, 1.0),
            )
        })
        .collect();
    use Provided::{Offered, Reference};
    vec![
        case(
            ("M4-slerp", "f32"),
            GLAM,
            "Quat::slerp",
            Offered,
            map(
                all(&input, |(a, b, w)| (q32(a), q32(b), *w as f32)),
                |(a, b, w)| a.slerp(*b, *w),
            ),
        ),
        case(
            ("M4-slerp", "f64"),
            GLAM,
            "DQuat::slerp",
            Offered,
            map(
                all(&input, |(a, b, w)| (q64(a), q64(b), *w)),
                |(a, b, w)| a.slerp(*b, *w),
            ),
        ),
        case(
            ("M4-slerp", "f64"),
            T3D,
            "slerp_arc + slerp_weights + weighted_sum + normalize",
            Reference(6),
            map(input, |(a, b, w)| reference_slerp_t3d(*a, *b, *w)),
        ),
    ]
}

// --- M5: N boxes by N affine transforms ------------------------------------------------------

/// A box moved by an affine transform, by its centre and its half extent: the centre
/// transformed, the extent by the absolute values of the linear part.
fn reference_box_f32((lo, hi, m): &(Vec3A, Vec3A, Affine3A)) -> (Vec3A, Vec3A) {
    let centre = (*lo + *hi) * 0.5;
    let extent = (*hi - *lo) * 0.5;
    let c = m.transform_point3a(centre);
    let e = m.matrix3.abs() * extent;
    (c - e, c + e)
}

/// [`reference_box_f32`] in double precision.
fn reference_box_f64((lo, hi, m): &(DVec3, DVec3, DAffine3)) -> (DVec3, DVec3) {
    let centre = (*lo + *hi) * 0.5;
    let extent = (*hi - *lo) * 0.5;
    let c = m.transform_point3(centre);
    let e = m.matrix3.abs() * extent;
    (c - e, c + e)
}

/// Four boxes and their four transforms, by structure of arrays: the same method.
type BoxesSoa = ([f32x4; 3], [f32x4; 3], [[f32x4; 3]; 4]);

fn reference_box_soa((lo, hi, c): &BoxesSoa) -> Soa<f32x4, 6> {
    let half = f32x4::splat(0.5);
    let centre: [f32x4; 3] = core::array::from_fn(|a| (lo[a] + hi[a]) * half);
    let extent: [f32x4; 3] = core::array::from_fn(|a| (hi[a] - lo[a]) * half);
    let mid: [f32x4; 3] = core::array::from_fn(|r| {
        centre[0] * c[0][r] + centre[1] * c[1][r] + centre[2] * c[2][r] + c[3][r]
    });
    let e: [f32x4; 3] = core::array::from_fn(|r| {
        extent[0] * c[0][r].abs() + extent[1] * c[1][r].abs() + extent[2] * c[2][r].abs()
    });
    let low: [f32x4; 3] = core::array::from_fn(|r| mid[r] - e[r]);
    let high: [f32x4; 3] = core::array::from_fn(|r| mid[r] + e[r]);
    Soa([low[0], low[1], low[2], high[0], high[1], high[2]])
}

fn m5(n: usize, seed: u64) -> Vec<Case> {
    let mut rng = Rng::new(seed, "M5");
    let input: Vec<([[f64; 3]; 2], Affine)> = (0..n).map(|_| (rng.aabb(), rng.affine())).collect();
    let boxes: Vec<f64> = input.iter().flat_map(|(b, _)| b.concat()).collect();
    let mats: Vec<f64> = input.iter().flat_map(|(_, m)| m.matrix16()).collect();
    let soa_input: Vec<BoxesSoa> = input
        .as_chunks::<4>()
        .0
        .iter()
        .map(|g| {
            let lane = |f: &dyn Fn(usize) -> f64| x4(core::array::from_fn(f));
            let side = |s: usize| core::array::from_fn(|a| lane(&|l| g[l].0[s][a]));
            (
                side(0),
                side(1),
                core::array::from_fn(|k| {
                    core::array::from_fn(|r| lane(&|l| g[l].1.columns()[k][r]))
                }),
            )
        })
        .collect();
    use Provided::{Offered, Reference};
    vec![
        case(
            ("M5", "f32"),
            GLAM,
            "reference_box_f32 (Vec3A, Mat3A::abs)",
            Reference(5),
            map(
                all(&input, |(b, m)| (v3a(&b[0]), v3a(&b[1]), a32(m))),
                reference_box_f32,
            ),
        ),
        case(
            ("M5", "f32"),
            WIDE,
            "f32x4 SoA, 4 boxes",
            Reference(12),
            map(soa_input, reference_box_soa),
        ),
        case(
            ("M5", "f64"),
            GLAM,
            "reference_box_f64 (DVec3, DMat3::abs)",
            Reference(5),
            map(
                all(&input, |(b, m)| (dv3(&b[0]), dv3(&b[1]), a64(m))),
                reference_box_f64,
            ),
        ),
        case(
            ("M5", "f64"),
            T3D,
            "box_transform::box_transform_batch",
            Offered,
            batch(
                (boxes, mats),
                6 * n,
                |(b, m): &(Vec<f64>, Vec<f64>), out: &mut [f64]| {
                    box_transform::box_transform_batch(out, b, m, b.len() / 6);
                },
                plain_view,
            ),
        ),
    ]
}

// --- M6: N ray-box tests, four boxes per ray -------------------------------------------------

/// The slab test: the entry is the largest near distance (at least 0), the exit the smallest
/// far distance (at most the ray's length); a hit when the entry is not past the exit.
fn reference_slab_f32(o: Vec3A, inv: Vec3A, (lo, hi): (Vec3A, Vec3A)) -> bool {
    let (near, far) = ((lo - o) * inv, (hi - o) * inv);
    let entry = near.min(far).max_element().max(0.0);
    let exit = near.max(far).min_element().min(RAY_LIMIT as f32);
    entry <= exit
}

/// [`reference_slab_f32`] in double precision.
fn reference_slab_f64(o: DVec3, inv: DVec3, (lo, hi): (DVec3, DVec3)) -> bool {
    let (near, far) = ((lo - o) * inv, (hi - o) * inv);
    let entry = near.min(far).max_element().max(0.0);
    let exit = near.max(far).min_element().min(RAY_LIMIT);
    entry <= exit
}

/// One ray, its four boxes by structure of arrays.
type RaySoa = ([f32; 3], [f32; 3], [f32x4; 3], [f32x4; 3]);

fn reference_slab_soa((o, inv, lo, hi): &RaySoa) -> Mask<4> {
    let (mut entry, mut exit) = (f32x4::splat(0.0), f32x4::splat(RAY_LIMIT as f32));
    for a in 0..3 {
        let (origin, inverse) = (f32x4::splat(o[a]), f32x4::splat(inv[a]));
        let (near, far) = ((lo[a] - origin) * inverse, (hi[a] - origin) * inverse);
        entry = entry.max(near.min(far));
        exit = exit.min(near.max(far));
    }
    Mask(entry.simd_le(exit).to_bitmask())
}

fn m6(n: usize, seed: u64) -> Vec<Case> {
    let mut rng = Rng::new(seed, "M6");
    let rays: Vec<RayBoxes> = (0..n / 4).map(|_| rng.ray_boxes()).collect();
    let glam32 = |r: &RayBoxes| {
        (
            v3a(&r.origin),
            v3a(&r.inverse),
            r.boxes.map(|b| (v3a(&b[0]), v3a(&b[1]))),
        )
    };
    let glam64 = |r: &RayBoxes| {
        (
            dv3(&r.origin),
            dv3(&r.inverse),
            r.boxes.map(|b| (dv3(&b[0]), dv3(&b[1]))),
        )
    };
    let side = |r: &RayBoxes, s: usize| {
        core::array::from_fn(|a| x4(core::array::from_fn(|k| r.boxes[k][s][a])))
    };
    let wide_input = all(&rays, |r| {
        (f32s(r.origin), f32s(r.inverse), side(r, 0), side(r, 1))
    });
    use Provided::{Offered, Reference};
    vec![
        case(
            ("M6", "f32"),
            GLAM,
            "reference_slab_f32 (Vec3A)",
            Reference(5),
            map(all(&rays, glam32), |(o, inv, boxes)| {
                boxes.map(|b| reference_slab_f32(*o, *inv, b))
            }),
        ),
        case(
            ("M6", "f32"),
            WIDE,
            "f32x4 SoA, 4 boxes per ray",
            Reference(8),
            map(wide_input, reference_slab_soa),
        ),
        case(
            ("M6", "f64"),
            GLAM,
            "reference_slab_f64 (DVec3)",
            Reference(5),
            map(all(&rays, glam64), |(o, inv, boxes)| {
                boxes.map(|b| reference_slab_f64(*o, *inv, b))
            }),
        ),
        case(
            ("M6", "f64"),
            T3D,
            "ray_box::ray_aabb",
            Offered,
            map(rays, |r| {
                r.boxes
                    .map(|b| ray_box::ray_aabb(b[0], b[1], r.origin, r.inverse, RAY_LIMIT))
            }),
        ),
    ]
}

// --- M7: N spheres against the six planes of a frustum ---------------------------------------

/// The cull by structure of arrays: the smallest of `n · c + d + r` over the planes, visible
/// when it is not negative.
fn cull_soa<V, const L: usize>(
    spheres: Vec<[V; 4]>,
    planes: [[V; 4]; 6],
    least: fn(V, V) -> V,
    visible: fn(V) -> u32,
) -> Box<dyn Kernel>
where
    V: Copy + Add<Output = V> + Mul<Output = V> + 'static,
{
    map(spheres, move |s: &[V; 4]| {
        let margin = |p: &[V; 4]| p[0] * s[0] + p[1] * s[1] + p[2] * s[2] + p[3] + s[3];
        Mask::<L>(visible(
            planes[1..]
                .iter()
                .fold(margin(&planes[0]), |m, p| least(m, margin(p))),
        ))
    })
}

fn m7(n: usize, seed: u64) -> Vec<Case> {
    let mut rng = Rng::new(seed, "M7");
    let spheres: Vec<[f64; 4]> = (0..n).map(|_| rng.sphere()).collect();
    let planes = frustum();
    let g_planes = planes.map(|p| Vec4::from_array(f32s(p)));
    let t32 = planes.map(f32s);
    let uv_planes = planes.map(|p| {
        (
            uv3(f32s([p[0], p[1], p[2]]).map(ultraviolet::f32x8::splat)),
            ultraviolet::f32x8::splat(p[3] as f32),
        )
    });
    let uv_input: Vec<_> = soa(&spheres, u8x)
        .into_iter()
        .map(|s| (uv3([s[0], s[1], s[2]]), s[3]))
        .collect();
    let with_w = |s: &[f64; 4]| [s[0], s[1], s[2], 1.0];
    use Provided::Reference;
    let mut f64_reference = case(
        ("M7", "f64"),
        T3D,
        "vecn::dot, fold of the least margin",
        Reference(4),
        map(spheres.clone(), move |s| {
            planes
                .iter()
                .fold(f64::INFINITY, |m, p| m.min(vecn::dot(*p, with_w(s)) + s[3]))
                >= 0.0
        }),
    );
    f64_reference.reference_only = true;
    vec![
        case(
            ("M7", "f32"),
            GLAM,
            "Vec4::dot, fold of the least margin",
            Reference(4),
            map(
                all(&spheres, |s| {
                    (Vec4::from_array(f32s(with_w(s))), s[3] as f32)
                }),
                move |(c, r)| {
                    g_planes
                        .iter()
                        .fold(f32::INFINITY, |m, p| m.min(p.dot(*c) + r))
                        >= 0.0
                },
            ),
        ),
        case(
            ("M7", "f32"),
            T3D,
            "vecn::dot, fold of the least margin",
            Reference(3),
            map(all(&spheres, |s| f32s(*s)), move |s| {
                t32.iter().fold(f32::INFINITY, |m, p| {
                    m.min(vecn::dot(*p, [s[0], s[1], s[2], 1.0]) + s[3])
                }) >= 0.0
            }),
        ),
        case(
            ("M7", "f32"),
            WIDE,
            "f32x4 SoA",
            Reference(6),
            cull_soa::<_, 4>(
                soa(&spheres, x4),
                planes.map(|p| p.map(|v| f32x4::splat(v as f32))),
                f32x4::min,
                |m| m.simd_ge(f32x4::ZERO).to_bitmask(),
            ),
        ),
        case(
            ("M7", "f32"),
            WIDE,
            "f32x8 SoA",
            Reference(6),
            cull_soa::<_, 8>(
                soa(&spheres, x8),
                planes.map(|p| p.map(|v| f32x8::splat(v as f32))),
                f32x8::min,
                |m| m.simd_ge(f32x8::ZERO).to_bitmask(),
            ),
        ),
        case(
            ("M7", "f32"),
            UV,
            "Vec3x8::dot SoA",
            Reference(6),
            map(uv_input, move |(c, r)| {
                let margin =
                    |(n, d): &(ultraviolet::Vec3x8, ultraviolet::f32x8)| c.dot(*n) + *d + *r;
                let least = uv_planes[1..]
                    .iter()
                    .fold(margin(&uv_planes[0]), |m, p| m.min(margin(p)));
                Mask::<8>(least.cmp_ge(ultraviolet::f32x8::ZERO).move_mask() as u32)
            }),
        ),
        f64_reference,
    ]
}

// --- M8: N normalisations --------------------------------------------------------------------

fn m8(n: usize, seed: u64) -> Vec<Case> {
    let mut rng = Rng::new(seed, "M8");
    let vectors: Vec<[f64; 3]> = (0..n).map(|_| rng.vector()).collect();
    use Provided::{Offered, Reference};
    vec![
        case(
            ("M8", "f32"),
            GLAM,
            "Vec3A::normalize",
            Offered,
            map(all(&vectors, v3a), |v| v.normalize()),
        ),
        case(
            ("M8", "f32"),
            WIDE,
            "f32x4 SoA",
            Reference(2),
            map(soa(&vectors, x4), |[x, y, z]| {
                let inverse = f32x4::ONE / (*x * *x + *y * *y + *z * *z).sqrt();
                Soa([*x * inverse, *y * inverse, *z * inverse])
            }),
        ),
        case(
            ("M8", "f64"),
            GLAM,
            "DVec3::normalize",
            Offered,
            map(all(&vectors, dv3), |v| v.normalize()),
        ),
        case(
            ("M8", "f64"),
            T3D,
            "vec3::normalize",
            Offered,
            map(vectors.clone(), |v| vec3::normalize(*v)),
        ),
        case(
            ("M8", "f64"),
            WIDE,
            "f64x2 SoA",
            Reference(2),
            map(soa(&vectors, d2), |[x, y, z]| {
                let inverse = f64x2::ONE / (*x * *x + *y * *y + *z * *z).sqrt();
                Soa([*x * inverse, *y * inverse, *z * inverse])
            }),
        ),
    ]
}

// --- M9: N world positions brought to single precision around the camera --------------------

fn m9(n: usize, seed: u64) -> Vec<Case> {
    let mut rng = Rng::new(seed, "M9");
    let camera = [0; 3].map(|_| rng.range_f64(-1.0e7, 1.0e7));
    let positions: Vec<[f64; 3]> = (0..n).map(|_| rng.world_position(camera)).collect();
    let (g_camera, w_camera) = (DVec3::from_array(camera), camera.map(f64x4::splat));
    let p = ("M9", "f64-to-f32");
    use Provided::{Offered, Reference};
    vec![
        case(
            p,
            GLAM,
            "(DVec3 - DVec3).as_vec3()",
            Offered,
            map(all(&positions, dv3), move |v| (*v - g_camera).as_vec3()),
        ),
        case(
            p,
            T3D,
            "vecn::sub, then each axis as f32",
            Reference(1),
            map(positions.clone(), move |v| {
                vecn::sub(*v, camera).map(|x| x as f32)
            }),
        ),
        case(
            p,
            WIDE,
            "f64x4 SoA, then each lane as f32",
            Reference(3),
            map(soa(&positions, d4), move |v: &[f64x4; 3]| {
                let narrow =
                    |a: usize| f32x4::from((v[a] - w_camera[a]).to_array().map(|x| x as f32));
                Soa([narrow(0), narrow(1), narrow(2)])
            }),
        ),
    ]
}

// --- M10: N transforms interpolated, then composed -------------------------------------------

fn m10(n: usize, seed: u64) -> Vec<Case> {
    let mut rng = Rng::new(seed, "M10");
    let input: Vec<(Trs, Trs, f64)> = (0..n)
        .map(|_| (rng.trs(), rng.trs(), rng.range(0.0, 1.0)))
        .collect();
    let g32 = |x: &Trs| (v3a(&x.t), q32(&x.r), v3a(&x.s));
    let g64 = |x: &Trs| (dv3(&x.t), q64(&x.r), dv3(&x.s));
    use Provided::Reference;
    vec![
        case(
            ("M10", "f32"),
            GLAM,
            "Vec3A::lerp, Quat::slerp, Affine3A::from_scale_rotation_translation",
            Reference(5),
            map(
                all(&input, |(a, b, w)| (g32(a), g32(b), *w as f32)),
                |((ta, ra, sa), (tb, rb, sb), w)| {
                    Affine3A::from_scale_rotation_translation(
                        Vec3::from(sa.lerp(*sb, *w)),
                        ra.slerp(*rb, *w),
                        Vec3::from(ta.lerp(*tb, *w)),
                    )
                },
            ),
        ),
        case(
            ("M10", "f64"),
            GLAM,
            "DVec3::lerp, DQuat::slerp, DAffine3::from_scale_rotation_translation",
            Reference(5),
            map(
                all(&input, |(a, b, w)| (g64(a), g64(b), *w)),
                |((ta, ra, sa), (tb, rb, sb), w)| {
                    DAffine3::from_scale_rotation_translation(
                        sa.lerp(*sb, *w),
                        ra.slerp(*rb, *w),
                        ta.lerp(*tb, *w),
                    )
                },
            ),
        ),
        case(
            ("M10", "f64"),
            T3D,
            "vecn::lerp, slerp as in M4, matrix::compose_trs",
            Reference(12),
            map(input, |(a, b, w)| {
                let r = reference_slerp_t3d(a.r, b.r, *w);
                Affine16(matrix::compose_trs(
                    vecn::lerp(a.t, b.t, *w),
                    r,
                    vecn::lerp(a.s, b.s, *w),
                ))
            }),
        ),
    ]
}

// --- M11: N inverses of affine transforms ----------------------------------------------------

fn m11(n: usize, seed: u64) -> Vec<Case> {
    let mut rng = Rng::new(seed, "M11");
    let mats: Vec<Affine> = (0..n).map(|_| rng.affine()).collect();
    use Provided::Offered;
    vec![
        case(
            ("M11", "f32"),
            GLAM,
            "Affine3A::inverse",
            Offered,
            map(all(&mats, a32), |m| m.inverse()),
        ),
        case(
            ("M11", "f64"),
            GLAM,
            "DAffine3::inverse",
            Offered,
            map(all(&mats, a64), |m| m.inverse()),
        ),
    ]
}

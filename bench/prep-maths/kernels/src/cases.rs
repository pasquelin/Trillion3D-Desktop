//! The loops M1 to M11 of the demand, one description per loop and per candidate.
//!
//! Where a candidate offers the operation, the loop calls it. Where it does not, the bench
//! writes the shortest loop with the candidate's own operations (`reference_*` and the
//! closures), and says in how many lines (`Provided::Reference`). For trillion3d-math, one rule
//! decides a cell (README.md, coverage section): it is written when the library offers, in the
//! cell's precision, the operations the loop is made of (its generic vector and matrix
//! functions; plain arithmetic, `abs`, `min` and `max` of the standard library fill in where it
//! has no scalar helper of its own). It is absent when filling it would take maths written by
//! the bench (M11: no inverse), or putting the platform's function in place of the library's
//! own (the `f32` slerp: fdlibm's arc cosine and sine are `f64` only). For wide and
//! ultraviolet, the cells are those the demand asks for. The loop's `absent` table says why a
//! cell is empty.
//!
//! Every candidate of a loop reads the same values: the inputs are laid out before any timing,
//! in the candidate's types, with no padding added by a tuple of the bench (`Packed`; two
//! arrays where a tuple would pad); the constants of a structure-of-arrays loop are built
//! before it. A case is built only when the launch wants it (`Want`).

use crate::data::{Affine, RAY_LIMIT, RayBoxes, Rng, Trs, frustum, unit64};
use crate::fields;
use crate::kernel::{
    Affine16, Kernel, Lanes, Mask, Packed, Soa, Wrong, affine_view, batch, map, map2, plain_view,
};
use crate::model::{Candidate, Case, Layout, Loop, Precision, Provided, Want};
use Candidate::{Glam, Trillion3d, Ultraviolet, Wide};
use Layout::{OneByOne, Soa as SoaLayout};
use Precision::{F32, F64, F64ToF32};
use Provided::{Offered, OfferedBatch, Reference};
use glam::{Affine3A, DAffine3, DMat4, DQuat, DVec3, Mat4, Quat, Vec3, Vec3A, Vec4};
use std::ops::{Add, Div, Mul, Sub};
use trillion3d_math::geometry::{box_transform, ray_box};
use trillion3d_math::matrix::rotation;
use trillion3d_math::{matrix, quaternion, vector::vec3, vector::vecn};
use wide::{f32x4, f32x8, f64x2, f64x4};
use wide_for_ultraviolet::CmpGe;

/// What M7 reads of the dot product of the maths library, at its least margin: its F32 case and its F64 reference.
const DOT_LEAST_MARGIN: &str = "vecn::dot, the least margin";

const BOTH: &[Precision] = &[F32, F64];
const NOT_ASKED_WIDE: &str = "not requested by the demand; wide offers lanes only (no vector, \
     matrix or quaternion type): a reference loop would have to be written";
const NOT_ASKED_UV: &str = "not requested by the demand; not checked whether ultraviolet offers it";
const T3D_SLERP_FDLIBM: &str = "no f32 slerp: its parts (slerp_arc, slerp_weights) are f64 \
     only, on fdlibm's arc cosine and sine; built in f32, the platform's functions would take \
     their place";
const T3D_NO_INVERSE: &str = "no inverse in any precision: matrix::linear offers determinants, \
     the cofactor and decompose_trs, not an inverse";

/// The loops, in the order of the demand, with every fact the bench uses about each.
/// The loops, each named by its place in [`fields::LOOP_NAMES`], the one list of their names.
pub const LOOPS: [Loop; fields::LOOP_NAMES.len()] = [
    Loop {
        name: fields::LOOP_NAMES[0],
        item_len: 3,
        decides: false,
        precisions: BOTH,
        build: m1,
        absent: &[(
            F64,
            Ultraviolet,
            "not requested by the demand (ultraviolet has DVec3x2 and DVec3x4)",
        )],
    },
    Loop {
        name: fields::LOOP_NAMES[1],
        item_len: 12,
        decides: false,
        precisions: BOTH,
        build: m2,
        absent: &[
            (F32, Wide, NOT_ASKED_WIDE),
            (F32, Ultraviolet, NOT_ASKED_UV),
            (F64, Wide, NOT_ASKED_WIDE),
            (F64, Ultraviolet, NOT_ASKED_UV),
        ],
    },
    Loop {
        name: fields::LOOP_NAMES[2],
        item_len: 12,
        decides: false,
        precisions: BOTH,
        build: m3,
        absent: &[
            (F32, Wide, NOT_ASKED_WIDE),
            (F32, Ultraviolet, NOT_ASKED_UV),
            (F64, Wide, NOT_ASKED_WIDE),
            (F64, Ultraviolet, NOT_ASKED_UV),
        ],
    },
    Loop {
        name: fields::LOOP_NAMES[3],
        item_len: 3,
        decides: false,
        precisions: BOTH,
        build: m4_rotate,
        absent: &[(F64, Ultraviolet, NOT_ASKED_UV)],
    },
    Loop {
        name: fields::LOOP_NAMES[4],
        item_len: 4,
        decides: false,
        precisions: BOTH,
        build: m4_slerp,
        absent: &[
            (F32, Trillion3d, T3D_SLERP_FDLIBM),
            (F32, Wide, NOT_ASKED_WIDE),
            (
                F32,
                Ultraviolet,
                "offered (the Slerp trait for Rotor3x8), not measured: not requested by the demand",
            ),
            (F64, Wide, NOT_ASKED_WIDE),
            (F64, Ultraviolet, NOT_ASKED_UV),
        ],
    },
    Loop {
        name: fields::LOOP_NAMES[5],
        item_len: 6,
        decides: false,
        precisions: BOTH,
        build: m5,
        absent: &[
            (F32, Ultraviolet, NOT_ASKED_UV),
            (F64, Wide, NOT_ASKED_WIDE),
            (F64, Ultraviolet, NOT_ASKED_UV),
        ],
    },
    Loop {
        name: fields::LOOP_NAMES[6],
        item_len: 1,
        decides: true,
        precisions: BOTH,
        build: m6,
        absent: &[
            (F32, Ultraviolet, NOT_ASKED_UV),
            (F64, Wide, NOT_ASKED_WIDE),
            (F64, Ultraviolet, NOT_ASKED_UV),
        ],
    },
    Loop {
        name: fields::LOOP_NAMES[7],
        item_len: 1,
        decides: true,
        precisions: &[F32],
        build: m7,
        absent: &[],
    },
    Loop {
        name: fields::LOOP_NAMES[8],
        item_len: 3,
        decides: false,
        precisions: BOTH,
        build: m8,
        absent: &[
            (
                F32,
                Ultraviolet,
                "offered (Vec3x8::normalized), not measured: not requested by the demand",
            ),
            (F64, Ultraviolet, NOT_ASKED_UV),
        ],
    },
    Loop {
        name: fields::LOOP_NAMES[9],
        item_len: 3,
        decides: false,
        precisions: &[F64ToF32],
        build: m9,
        absent: &[(F64ToF32, Ultraviolet, NOT_ASKED_UV)],
    },
    Loop {
        name: fields::LOOP_NAMES[10],
        item_len: 12,
        decides: false,
        precisions: BOTH,
        build: m10,
        absent: &[
            (F32, Trillion3d, T3D_SLERP_FDLIBM),
            (F32, Wide, NOT_ASKED_WIDE),
            (F32, Ultraviolet, NOT_ASKED_UV),
            (F64, Wide, NOT_ASKED_WIDE),
            (F64, Ultraviolet, NOT_ASKED_UV),
        ],
    },
    Loop {
        name: fields::LOOP_NAMES[11],
        item_len: 12,
        decides: false,
        precisions: BOTH,
        build: m11,
        absent: &[
            (F32, Trillion3d, T3D_NO_INVERSE),
            (F64, Trillion3d, T3D_NO_INVERSE),
            (F32, Wide, NOT_ASKED_WIDE),
            (
                F32,
                Ultraviolet,
                "offered (Mat4x8::inversed, a general 4x4 inverse), not measured: not \
                 requested by the demand",
            ),
            (F64, Wide, NOT_ASKED_WIDE),
            (F64, Ultraviolet, NOT_ASKED_UV),
        ],
    },
];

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
fn f32x4_of(a: [f64; 4]) -> f32x4 {
    f32x4::from(f32s(a))
}
fn f32x8_of(a: [f64; 8]) -> f32x8 {
    f32x8::from(f32s(a))
}
fn f64x2_of(a: [f64; 2]) -> f64x2 {
    f64x2::from(a)
}
fn f64x4_of(a: [f64; 4]) -> f64x4 {
    f64x4::from(a)
}
fn uv_f32x8_of(a: [f64; 8]) -> ultraviolet::f32x8 {
    ultraviolet::f32x8::from(f32s(a))
}
fn uv_vec3x8(p: [ultraviolet::f32x8; 3]) -> ultraviolet::Vec3x8 {
    ultraviolet::Vec3x8::new(p[0], p[1], p[2])
}

// --- M1: N points by one affine transform --------------------------------------------------

/// The affine transform by structure of arrays: `((c₀·x + c₁·y) + c₂·z) + t`, row by row.
fn reference_affine_soa<V>(points: Vec<[V; 3]>, c: [[V; 3]; 4]) -> Box<dyn Kernel>
where
    V: Copy + Add<Output = V> + Mul<Output = V> + Lanes + Wrong + Packed + 'static,
{
    map(points, move |p: &[V; 3]| {
        Soa::<V, 3>(core::array::from_fn(|r| {
            p[0] * c[0][r] + p[1] * c[1][r] + p[2] * c[2][r] + c[3][r]
        }))
    })
}

fn m1(n: usize, seed: u64, want: &Want) -> Vec<Case> {
    let mut rng = Rng::new(seed, fields::M1);
    let m = rng.affine();
    let points: Vec<[f64; 3]> = (0..n).map(|_| rng.point()).collect();
    let (g32, g64, m16, cols) = (a32(&m), a64(&m), m.matrix16(), m.columns());
    let g4 = Mat4::from(g32);
    let single = cols.map(f32s);
    let (f32_, f64_) = ((fields::M1, F32), (fields::M1, F64));
    vec![
        want.case(
            f32_,
            Glam,
            OneByOne,
            "Affine3A::transform_point3a",
            Offered,
            || map(all(&points, v3a), move |p| g32.transform_point3a(*p)),
        ),
        want.case(
            f32_,
            Glam,
            OneByOne,
            "Mat4::transform_point3",
            Offered,
            || map(all(&points, v3), move |p| g4.transform_point3(*p)),
        ),
        want.case(
            f32_,
            Trillion3d,
            OneByOne,
            "matrix::transform_point_f32",
            Offered,
            || {
                map(all(&points, |p| f32s(*p)), move |p| {
                    matrix::transform_point_f32(&m16, *p)
                })
            },
        ),
        want.case(f32_, Wide, SoaLayout, "f32x4 SoA", Reference(3), || {
            reference_affine_soa(soa(&points, f32x4_of), single.map(|c| c.map(f32x4::splat)))
        }),
        want.case(f32_, Wide, SoaLayout, "f32x8 SoA", Reference(3), || {
            reference_affine_soa(soa(&points, f32x8_of), single.map(|c| c.map(f32x8::splat)))
        }),
        want.case(
            f32_,
            Ultraviolet,
            SoaLayout,
            "Mat3x8 * Vec3x8 + Vec3x8",
            Reference(2),
            || {
                let uv = |c: [f32; 3]| {
                    ultraviolet::Vec3x8::splat(ultraviolet::Vec3::new(c[0], c[1], c[2]))
                };
                let linear = ultraviolet::Mat3x8::new(uv(single[0]), uv(single[1]), uv(single[2]));
                let t = uv(single[3]);
                map(soa(&points, uv_f32x8_of), move |p| {
                    let q = linear * uv_vec3x8(*p) + t;
                    Soa([q.x, q.y, q.z])
                })
            },
        ),
        want.case(
            f64_,
            Glam,
            OneByOne,
            "DAffine3::transform_point3",
            Offered,
            || map(all(&points, dv3), move |p| g64.transform_point3(*p)),
        ),
        want.case(
            f64_,
            Trillion3d,
            OneByOne,
            "matrix::transform_point",
            Offered,
            || map(points.clone(), move |p| matrix::transform_point(&m16, *p)),
        ),
        want.case(f64_, Wide, SoaLayout, "f64x2 SoA", Reference(3), || {
            reference_affine_soa(soa(&points, f64x2_of), cols.map(|c| c.map(f64x2::splat)))
        }),
        want.case(f64_, Wide, SoaLayout, "f64x4 SoA", Reference(3), || {
            reference_affine_soa(soa(&points, f64x4_of), cols.map(|c| c.map(f64x4::splat)))
        }),
    ]
}

// --- M2: N products parent × local ---------------------------------------------------------

fn m2(n: usize, seed: u64, want: &Want) -> Vec<Case> {
    let mut rng = Rng::new(seed, fields::M2);
    let pairs: Vec<(Affine, Affine)> = (0..n).map(|_| (rng.affine(), rng.affine())).collect();
    let (f32_, f64_) = ((fields::M2, F32), (fields::M2, F64));
    vec![
        want.case(f32_, Glam, OneByOne, "Mat4 * Mat4", Offered, || {
            map(
                all(&pairs, |(a, b)| (Mat4::from(a32(a)), Mat4::from(a32(b)))),
                |(a, b)| *a * *b,
            )
        }),
        want.case(f32_, Glam, OneByOne, "Affine3A * Affine3A", Offered, || {
            map(all(&pairs, |(a, b)| (a32(a), a32(b))), |(a, b)| *a * *b)
        }),
        want.case(
            f32_,
            Trillion3d,
            OneByOne,
            "matrix::multiply_matrix4::<f32>",
            Offered,
            || {
                map(
                    all(&pairs, |(a, b)| (f32s(a.matrix16()), f32s(b.matrix16()))),
                    |(a, b)| Affine16(matrix::multiply_matrix4(a, b)),
                )
            },
        ),
        want.case(f64_, Glam, OneByOne, "DMat4 * DMat4", Offered, || {
            map(
                all(&pairs, |(a, b)| (DMat4::from(a64(a)), DMat4::from(a64(b)))),
                |(a, b)| *a * *b,
            )
        }),
        want.case(
            f64_,
            Trillion3d,
            OneByOne,
            "matrix::multiply_matrix4::<f64>",
            Offered,
            || {
                map(
                    all(&pairs, |(a, b)| (a.matrix16(), b.matrix16())),
                    |(a, b)| Affine16(matrix::multiply_matrix4(a, b)),
                )
            },
        ),
        want.case(
            f64_,
            Trillion3d,
            OneByOne,
            "matrix::multiply_matrix4_batch",
            OfferedBatch,
            || {
                let flat = |pick: fn(&(Affine, Affine)) -> &Affine| -> Vec<f64> {
                    pairs
                        .iter()
                        .flat_map(|pair| pick(pair).matrix16())
                        .collect()
                };
                batch(
                    (flat(|p| &p.0), flat(|p| &p.1)),
                    16 * n,
                    |(a, b): &(Vec<f64>, Vec<f64>), out: &mut [f64]| {
                        matrix::multiply_matrix4_batch(out, a, b, a.len() / 16);
                    },
                    affine_view,
                )
            },
        ),
    ]
}

// --- M3: N matrices from translation, rotation, scale ---------------------------------------

/// `compose_trs` built in `f32` from the library's generic `rotation_matrix`: each of its
/// columns times its scale, then the translation written in.
#[inline(always)]
fn reference_compose_t3d_f32((t, r, s): &([f32; 3], [f32; 4], [f32; 3])) -> Affine16<f32> {
    let mut m = rotation::rotation_matrix(*r);
    for (column, scale) in s.iter().enumerate() {
        m[column * 4..column * 4 + 3]
            .iter_mut()
            .for_each(|v| *v *= scale);
    }
    m[12..15].copy_from_slice(t);
    Affine16(m)
}

fn m3(n: usize, seed: u64, want: &Want) -> Vec<Case> {
    let mut rng = Rng::new(seed, fields::M3);
    let trs: Vec<Trs> = (0..n).map(|_| rng.trs()).collect();
    vec![
        want.case(
            (fields::M3, F32),
            Glam,
            OneByOne,
            "Affine3A::from_scale_rotation_translation",
            Offered,
            || {
                map2(
                    all(&trs, |x| q32(&x.r)),
                    all(&trs, |x| (v3(&x.s), v3(&x.t))),
                    |r, (s, t)| Affine3A::from_scale_rotation_translation(*s, *r, *t),
                )
            },
        ),
        want.case(
            (fields::M3, F32),
            Trillion3d,
            OneByOne,
            "rotation::rotation_matrix, columns scaled, translation written",
            Reference(8),
            || {
                map(
                    all(&trs, |x| (f32s(x.t), f32s(x.r), f32s(x.s))),
                    reference_compose_t3d_f32,
                )
            },
        ),
        want.case(
            (fields::M3, F64),
            Glam,
            OneByOne,
            "DAffine3::from_scale_rotation_translation",
            Offered,
            || {
                map(
                    all(&trs, |x| (dv3(&x.s), q64(&x.r), dv3(&x.t))),
                    |(s, r, t)| DAffine3::from_scale_rotation_translation(*s, *r, *t),
                )
            },
        ),
        want.case(
            (fields::M3, F64),
            Trillion3d,
            OneByOne,
            "matrix::compose_trs",
            Offered,
            move || map(trs, |x| Affine16(matrix::compose_trs(x.t, x.r, x.s))),
        ),
    ]
}

// --- M4: N rotations of N vectors; N slerps --------------------------------------------------

/// `quaternion::rotate` written in `f32` with the library's generic operations: `v + w t +
/// u × t`, `u` the vector part of `q`, `t = 2 u × v`.
#[inline(always)]
fn reference_rotate_t3d_f32((q, v): &([f32; 4], [f32; 3])) -> [f32; 3] {
    let u = [q[0], q[1], q[2]];
    let t = vecn::scale(vec3::cross(u, *v), 2.0);
    vecn::add(vecn::add(*v, vecn::scale(t, q[3])), vec3::cross(u, t))
}

/// The same method by structure of arrays (DEC-123), each operation in the same order as
/// `quaternion::rotate`: `t = (u × v)·2`, then `(v + t·w) + u × t`. The quaternions and the
/// vectors are read from two arrays; `two` is built before the loop.
fn reference_rotate_soa<V>(quats: Vec<[V; 4]>, vectors: Vec<[V; 3]>, two: V) -> Box<dyn Kernel>
where
    V: Copy
        + Add<Output = V>
        + Sub<Output = V>
        + Mul<Output = V>
        + Lanes
        + Wrong
        + Packed
        + 'static,
{
    map2(quats, vectors, move |[x, y, z, w]: &[V; 4], v: &[V; 3]| {
        let cross = |a: [V; 3], b: [V; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let u = [*x, *y, *z];
        let t = cross(u, *v).map(|c| c * two);
        let ut = cross(u, t);
        Soa::<V, 3>(core::array::from_fn(|a| v[a] + t[a] * *w + ut[a]))
    })
}

fn m4_rotate(n: usize, seed: u64, want: &Want) -> Vec<Case> {
    let mut rng = Rng::new(seed, fields::M4_ROTATE);
    let pairs: Vec<([f64; 4], [f64; 3])> = (0..n)
        .map(|_| (rng.unit_quaternion(), rng.point()))
        .collect();
    let (f32_, f64_) = ((fields::M4_ROTATE, F32), (fields::M4_ROTATE, F64));
    vec![
        want.case(f32_, Glam, OneByOne, "Quat * Vec3A", Offered, || {
            map(all(&pairs, |(q, v)| (q32(q), v3a(v))), |(q, v)| *q * *v)
        }),
        want.case(
            f32_,
            Trillion3d,
            OneByOne,
            "vec3::cross, vecn::scale, vecn::add (rotate's formula)",
            Reference(3),
            || {
                map(
                    all(&pairs, |(q, v)| (f32s(*q), f32s(*v))),
                    reference_rotate_t3d_f32,
                )
            },
        ),
        want.case(
            f32_,
            Ultraviolet,
            SoaLayout,
            "Rotor3x8 * Vec3x8",
            Offered,
            || {
                let (quats, vectors) = split_pairs(&pairs, |q| q);
                let rotors = soa(&quats, uv_f32x8_of)
                    .into_iter()
                    .map(ultraviolet::Rotor3x8::from_quaternion_array);
                let input: Vec<_> = rotors
                    .zip(soa(&vectors, uv_f32x8_of))
                    .map(|(r, v)| (r, uv_vec3x8(v)))
                    .collect();
                map(input, |(r, v)| {
                    let q = *r * *v;
                    Soa([q.x, q.y, q.z])
                })
            },
        ),
        want.case(f32_, Wide, SoaLayout, "f32x4 SoA", Reference(11), || {
            let (quats, vectors) = split_pairs(&pairs, |q| q);
            reference_rotate_soa(
                soa(&quats, f32x4_of),
                soa(&vectors, f32x4_of),
                f32x4::splat(2.0),
            )
        }),
        want.case(f32_, Wide, SoaLayout, "f32x8 SoA", Reference(11), || {
            let (quats, vectors) = split_pairs(&pairs, |q| q);
            reference_rotate_soa(
                soa(&quats, f32x8_of),
                soa(&vectors, f32x8_of),
                f32x8::splat(2.0),
            )
        }),
        // In double precision, every form reads the quaternion renormalised (`unit64`).
        want.case(f64_, Glam, OneByOne, "DQuat * DVec3", Offered, || {
            map(
                all(&pairs, |(q, v)| (q64(&unit64(*q)), dv3(v))),
                |(q, v)| *q * *v,
            )
        }),
        want.case(
            f64_,
            Trillion3d,
            OneByOne,
            "quaternion::rotate",
            Offered,
            || {
                map(all(&pairs, |(q, v)| (unit64(*q), *v)), |(q, v)| {
                    quaternion::rotate(*q, *v)
                })
            },
        ),
        want.case(f64_, Wide, SoaLayout, "f64x2 SoA", Reference(11), || {
            let (quats, vectors) = split_pairs(&pairs, unit64);
            reference_rotate_soa(
                soa(&quats, f64x2_of),
                soa(&vectors, f64x2_of),
                f64x2::splat(2.0),
            )
        }),
        want.case(f64_, Wide, SoaLayout, "f64x4 SoA", Reference(11), || {
            let (quats, vectors) = split_pairs(&pairs, unit64);
            reference_rotate_soa(
                soa(&quats, f64x4_of),
                soa(&vectors, f64x4_of),
                f64x4::splat(2.0),
            )
        }),
    ]
}

/// The quaternions of the pairs of M4-rotate, each passed through `quat` (as drawn, or
/// renormalised by `unit64`), and their vectors, collected into two arrays from the borrowed
/// pairs, which are not cloned.
fn split_pairs(
    pairs: &[([f64; 4], [f64; 3])],
    quat: impl Fn([f64; 4]) -> [f64; 4],
) -> (Vec<[f64; 4]>, Vec<[f64; 3]>) {
    (all(pairs, |p| quat(p.0)), all(pairs, |p| p.1))
}

/// The slerp of the library, as the animation sampler of the web engine calls it, without the
/// normalisation that follows it there (glam's slerp does not normalise either): the arc, its
/// weights, the weighted sum.
#[inline(always)]
fn reference_slerp_t3d((a, b): &([f64; 4], [f64; 4]), w: &f64) -> [f64; 4] {
    let weights = quaternion::slerp_weights(*w, quaternion::slerp_arc(*a, *b));
    vecn::weighted_sum([*a, *b], weights)
}

fn m4_slerp(n: usize, seed: u64, want: &Want) -> Vec<Case> {
    let mut rng = Rng::new(seed, fields::M4_SLERP);
    let input: Vec<([f64; 4], [f64; 4], f64)> = (0..n)
        .map(|_| (rng.unit_quaternion(), rng.unit_quaternion(), rng.weight()))
        .collect();
    let weights: Vec<f64> = all(&input, |x| x.2);
    vec![
        want.case(
            (fields::M4_SLERP, F32),
            Glam,
            OneByOne,
            "Quat::slerp",
            Offered,
            || {
                map2(
                    all(&input, |(a, b, _)| (q32(a), q32(b))),
                    all(&weights, |w| *w as f32),
                    |(a, b), w| a.slerp(*b, *w),
                )
            },
        ),
        want.case(
            (fields::M4_SLERP, F64),
            Glam,
            OneByOne,
            "DQuat::slerp",
            Offered,
            || {
                map2(
                    all(&input, |(a, b, _)| (q64(a), q64(b))),
                    weights.clone(),
                    |(a, b), w| a.slerp(*b, *w),
                )
            },
        ),
        want.case(
            (fields::M4_SLERP, F64),
            Trillion3d,
            OneByOne,
            "slerp_arc + slerp_weights + weighted_sum",
            Reference(2),
            move || {
                map2(
                    all(&input, |(a, b, _)| (*a, *b)),
                    weights,
                    reference_slerp_t3d,
                )
            },
        ),
    ]
}

// --- M5: N boxes by N affine transforms ------------------------------------------------------

/// A box moved by an affine transform, by its centre and its half extent: the centre
/// transformed, the extent by the absolute values of the linear part.
#[inline(always)]
fn reference_box_f32((lo, hi, m): &(Vec3A, Vec3A, Affine3A)) -> (Vec3A, Vec3A) {
    let centre = (*lo + *hi) * 0.5;
    let extent = (*hi - *lo) * 0.5;
    let c = m.transform_point3a(centre);
    let e = m.matrix3.abs() * extent;
    (c - e, c + e)
}

/// [`reference_box_f32`] in double precision.
#[inline(always)]
fn reference_box_f64((lo, hi, m): &(DVec3, DVec3, DAffine3)) -> (DVec3, DVec3) {
    let centre = (*lo + *hi) * 0.5;
    let extent = (*hi - *lo) * 0.5;
    let c = m.transform_point3(centre);
    let e = m.matrix3.abs() * extent;
    (c - e, c + e)
}

/// The same method with trillion3d-math in `f32`: the box as its two corners, the transform as
/// its four columns; the centre through `vecn::weighted_sum` of the columns, the extent through
/// that of their absolute values.
#[inline(always)]
fn reference_box_t3d_f32((b, c): &([[f32; 3]; 2], [[f32; 3]; 4])) -> [[f32; 3]; 2] {
    let centre = vecn::scale(vecn::add(b[0], b[1]), 0.5);
    let extent = vecn::scale(vecn::sub(b[1], b[0]), 0.5);
    let mid = vecn::add(vecn::weighted_sum([c[0], c[1], c[2]], centre), c[3]);
    let e = vecn::weighted_sum([c[0], c[1], c[2]].map(|v| v.map(f32::abs)), extent);
    [vecn::sub(mid, e), vecn::add(mid, e)]
}

/// Four boxes and their four transforms, by structure of arrays: the same method.
type BoxesSoa = ([f32x4; 3], [f32x4; 3], [[f32x4; 3]; 4]);

/// One half in every lane, built once: a vector made in the loop would be built at each pass.
const HALF_X4: f32x4 = f32x4::splat(0.5);

#[inline(always)]
fn reference_box_soa((lo, hi, c): &BoxesSoa) -> Soa<f32x4, 6> {
    let centre: [f32x4; 3] = core::array::from_fn(|a| (lo[a] + hi[a]) * HALF_X4);
    let extent: [f32x4; 3] = core::array::from_fn(|a| (hi[a] - lo[a]) * HALF_X4);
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

fn m5(n: usize, seed: u64, want: &Want) -> Vec<Case> {
    let mut rng = Rng::new(seed, fields::M5);
    let input: Vec<([[f64; 3]; 2], Affine)> = (0..n).map(|_| (rng.aabb(), rng.affine())).collect();
    vec![
        want.case(
            (fields::M5, F32),
            Glam,
            OneByOne,
            "reference_box_f32 (Vec3A, Mat3A::abs)",
            Reference(5),
            || {
                map(
                    all(&input, |(b, m)| (v3a(&b[0]), v3a(&b[1]), a32(m))),
                    reference_box_f32,
                )
            },
        ),
        want.case(
            (fields::M5, F32),
            Trillion3d,
            OneByOne,
            "vecn::weighted_sum of the columns and of their abs",
            Reference(5),
            || {
                map(
                    all(&input, |(b, m)| (b.map(f32s), m.columns().map(f32s))),
                    reference_box_t3d_f32,
                )
            },
        ),
        want.case(
            (fields::M5, F32),
            Wide,
            SoaLayout,
            "f32x4 SoA, 4 boxes",
            Reference(11),
            || {
                let soa_input: Vec<BoxesSoa> = input
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|g| {
                        let cols = g.each_ref().map(|(_, m)| m.columns());
                        let lane = |f: &dyn Fn(usize) -> f64| f32x4_of(core::array::from_fn(f));
                        let side = |s: usize| core::array::from_fn(|a| lane(&|l| g[l].0[s][a]));
                        (
                            side(0),
                            side(1),
                            core::array::from_fn(|k| {
                                core::array::from_fn(|r| lane(&|l| cols[l][k][r]))
                            }),
                        )
                    })
                    .collect();
                map(soa_input, reference_box_soa)
            },
        ),
        want.case(
            (fields::M5, F64),
            Glam,
            OneByOne,
            "reference_box_f64 (DVec3, DMat3::abs)",
            Reference(5),
            || {
                map(
                    all(&input, |(b, m)| (dv3(&b[0]), dv3(&b[1]), a64(m))),
                    reference_box_f64,
                )
            },
        ),
        want.case(
            (fields::M5, F64),
            Trillion3d,
            OneByOne,
            "box_transform::box_transform_batch",
            OfferedBatch,
            || {
                let boxes: Vec<f64> = input
                    .iter()
                    .flat_map(|(b, _)| b.iter().flatten().copied())
                    .collect();
                let mats: Vec<f64> = input.iter().flat_map(|(_, m)| m.matrix16()).collect();
                batch(
                    (boxes, mats),
                    6 * n,
                    |(b, m): &(Vec<f64>, Vec<f64>), out: &mut [f64]| {
                        box_transform::box_transform_batch(out, b, m, b.len() / 6);
                    },
                    plain_view,
                )
            },
        ),
    ]
}

// --- M6: N ray-box tests, four boxes per ray -------------------------------------------------

/// The slab test: the entry is the largest near distance (at least 0), the exit the smallest
/// far distance (at most the ray's length); a hit when the entry is not past the exit.
#[inline(always)]
fn reference_slab_f32(o: Vec3A, inv: Vec3A, (lo, hi): (Vec3A, Vec3A)) -> bool {
    let (near, far) = ((lo - o) * inv, (hi - o) * inv);
    let entry = near.min(far).max_element().max(0.0);
    let exit = near.max(far).min_element().min(RAY_LIMIT as f32);
    entry <= exit
}

/// [`reference_slab_f32`] in double precision.
#[inline(always)]
fn reference_slab_f64(o: DVec3, inv: DVec3, (lo, hi): (DVec3, DVec3)) -> bool {
    let (near, far) = ((lo - o) * inv, (hi - o) * inv);
    let entry = near.min(far).max_element().max(0.0);
    let exit = near.max(far).min_element().min(RAY_LIMIT);
    entry <= exit
}

/// The slab test with trillion3d-math in `f32`: the differences through `vecn::sub`, the
/// products, `min` and `max` of the standard library (the library has no `f32` helper for
/// them), the axes taken in order as `ray_span` does. `ray_span` also has a branch for an
/// infinite inverse (a direction parallel to an axis); it is left out here because the
/// protocol never reaches it: no component of a drawn direction is under
/// `RAY_COMPONENT_FLOOR` (0.05), so every inverse is finite.
#[inline(always)]
fn reference_slab_t3d_f32(o: [f32; 3], inv: [f32; 3], [lo, hi]: [[f32; 3]; 2]) -> bool {
    let (near, far) = (vecn::sub(lo, o), vecn::sub(hi, o));
    let (mut entry, mut exit) = (0.0f32, RAY_LIMIT as f32);
    for a in 0..3 {
        let (n, f) = (near[a] * inv[a], far[a] * inv[a]);
        (entry, exit) = (entry.max(n.min(f)), exit.min(n.max(f)));
    }
    entry <= exit
}

/// One ray, then its four boxes by structure of arrays, in two arrays: a tuple of the four
/// would pad each element by 8 bytes (`f32x4` is aligned on 16).
type RaySoa = ([f32; 3], [f32; 3]);
type BoxesOfRaySoa = ([f32x4; 3], [f32x4; 3]);

/// The bounds of a ray's span in every lane, built once.
const ZERO_X4: f32x4 = f32x4::splat(0.0);
const RAY_LIMIT_X4: f32x4 = f32x4::splat(RAY_LIMIT as f32);

#[inline(always)]
fn reference_slab_soa((o, inv): &RaySoa, (lo, hi): &BoxesOfRaySoa) -> Mask<4> {
    let (mut entry, mut exit) = (ZERO_X4, RAY_LIMIT_X4);
    for a in 0..3 {
        let (origin, inverse) = (f32x4::splat(o[a]), f32x4::splat(inv[a]));
        let (near, far) = ((lo[a] - origin) * inverse, (hi[a] - origin) * inverse);
        entry = entry.max(near.min(far));
        exit = exit.min(near.max(far));
    }
    Mask(entry.simd_le(exit).to_bitmask())
}

/// A ray and its four boxes, in glam's types.
type RayGlam<V> = (V, V, [(V, V); 4]);

/// One ray against its four boxes, for each form. The functions of the bench are marked to be
/// inlined into their caller; whether the per-element function itself is inlined into the loop
/// is the compiler's choice (in the `f64` forms of M6 and M10 it is not, for glam and
/// trillion3d-math alike: README.md, generated-code section).
#[inline(always)]
fn reference_ray_glam_f32((o, inv, boxes): &RayGlam<Vec3A>) -> [bool; 4] {
    boxes.map(|b| reference_slab_f32(*o, *inv, b))
}

#[inline(always)]
fn reference_ray_glam_f64((o, inv, boxes): &RayGlam<DVec3>) -> [bool; 4] {
    boxes.map(|b| reference_slab_f64(*o, *inv, b))
}

/// A ray and its four boxes, as trillion3d-math reads them in `f32`.
type RayT3d32 = ([f32; 3], [f32; 3], [[[f32; 3]; 2]; 4]);

#[inline(always)]
fn reference_ray_t3d_f32((o, inv, boxes): &RayT3d32) -> [bool; 4] {
    boxes.map(|b| reference_slab_t3d_f32(*o, *inv, b))
}

/// Not a reference loop, hence its name: the library's own test, `ray_box::ray_aabb`, called
/// once for each of the four boxes of an element.
#[inline(always)]
fn ray_t3d(r: &RayBoxes) -> [bool; 4] {
    r.boxes
        .map(|b| ray_box::ray_aabb(b[0], b[1], r.origin, r.inverse, RAY_LIMIT))
}

fn m6(n: usize, seed: u64, want: &Want) -> Vec<Case> {
    let mut rng = Rng::new(seed, fields::M6);
    let rays: Vec<RayBoxes> = (0..n / 4).map(|_| rng.ray_boxes()).collect();
    vec![
        want.case(
            (fields::M6, F32),
            Glam,
            OneByOne,
            "reference_slab_f32 (Vec3A)",
            Reference(5),
            || {
                let glam32 = |r: &RayBoxes| {
                    let boxes = r.boxes.map(|b| (v3a(&b[0]), v3a(&b[1])));
                    (v3a(&r.origin), v3a(&r.inverse), boxes)
                };
                map(all(&rays, glam32), reference_ray_glam_f32)
            },
        ),
        want.case(
            (fields::M6, F32),
            Trillion3d,
            OneByOne,
            "vecn::sub, the standard library's min and max",
            Reference(8),
            || {
                let t32 = |r: &RayBoxes| {
                    (
                        f32s(r.origin),
                        f32s(r.inverse),
                        r.boxes.map(|b| b.map(f32s)),
                    )
                };
                map(all(&rays, t32), reference_ray_t3d_f32)
            },
        ),
        want.case(
            (fields::M6, F32),
            Wide,
            SoaLayout,
            "f32x4 SoA, 4 boxes per ray",
            Reference(8),
            || {
                let side = |r: &RayBoxes, s: usize| {
                    core::array::from_fn(|a| f32x4_of(core::array::from_fn(|k| r.boxes[k][s][a])))
                };
                map2(
                    all(&rays, |r| (f32s(r.origin), f32s(r.inverse))),
                    all(&rays, |r| (side(r, 0), side(r, 1))),
                    reference_slab_soa,
                )
            },
        ),
        want.case(
            (fields::M6, F64),
            Glam,
            OneByOne,
            "reference_slab_f64 (DVec3)",
            Reference(5),
            || {
                let glam64 = |r: &RayBoxes| {
                    let boxes = r.boxes.map(|b| (dv3(&b[0]), dv3(&b[1])));
                    (dv3(&r.origin), dv3(&r.inverse), boxes)
                };
                map(all(&rays, glam64), reference_ray_glam_f64)
            },
        ),
        want.case(
            (fields::M6, F64),
            Trillion3d,
            OneByOne,
            "ray_box::ray_aabb",
            Offered,
            move || map(rays, ray_t3d),
        ),
    ]
}

// --- M7: N spheres against the six planes of a frustum ---------------------------------------
//
// Every form reads a sphere as four numbers `(x, y, z, r)` (16 bytes in single precision) and
// a plane as its normal `n`, completed by a fourth number 1 where the form reads four numbers,
// and its distance `d`; the least margin over the planes starts from the first plane and takes
// the five others (five `min`), with no early exit; visible when it is not negative. Each form
// sums as its library does best, so the order of the sums differs, and with it the last bits of
// a margin near zero (the share of decisions agreeing with the reference measures that too):
//
// - glam, `Vec4::dot` of `(nx, ny, nz, 1)` and `(x, y, z, r)`, then `+ d`: with NEON, the four
//   products are summed by pairs, `(nx·x + ny·y) + (nz·z + 1·r)`; without (`scalar-math`), in
//   order, `((nx·x + ny·y) + nz·z) + 1·r`;
// - trillion3d-math, `vecn::dot` of the same: in order from `-0`, `((nx·x + ny·y) + nz·z) +
//   1·r`, then `+ d`;
// - wide: `((nx·x + ny·y) + nz·z) + r + d`, `r` not multiplied;
// - ultraviolet, `Vec3x8::dot` of the normal and the centre, `((nx·x + ny·y) + nz·z)`, then
//   `+ r + d`.

/// The cull by structure of arrays.
fn reference_cull_soa<V, const L: usize>(
    spheres: Vec<[V; 4]>,
    planes: [([V; 4], V); 6],
    least: impl Fn(V, V) -> V + 'static,
    visible: impl Fn(V) -> u32 + 'static,
) -> Box<dyn Kernel>
where
    V: Copy + Add<Output = V> + Mul<Output = V> + Packed + 'static,
{
    map(spheres, move |s: &[V; 4]| {
        let margin = |(n, d): &([V; 4], V)| n[0] * s[0] + n[1] * s[1] + n[2] * s[2] + s[3] + *d;
        let first = margin(&planes[0]);
        Mask::<L>(visible(
            planes[1..].iter().fold(first, |m, p| least(m, margin(p))),
        ))
    })
}

fn m7(n: usize, seed: u64, want: &Want) -> Vec<Case> {
    let mut rng = Rng::new(seed, fields::M7);
    let spheres: Vec<[f64; 4]> = (0..n).map(|_| rng.sphere()).collect();
    let planes = frustum().map(|p| ([p[0], p[1], p[2], 1.0], p[3]));
    vec![
        want.case(
            (fields::M7, F32),
            Glam,
            OneByOne,
            "Vec4::dot, the least margin",
            Reference(3),
            || {
                let g_planes = planes.map(|(n, d)| (Vec4::from_array(f32s(n)), d as f32));
                map(all(&spheres, |s| Vec4::from_array(f32s(*s))), move |s| {
                    let margin = |(n, d): &(Vec4, f32)| n.dot(*s) + d;
                    let first = margin(&g_planes[0]);
                    g_planes[1..].iter().fold(first, |m, p| m.min(margin(p))) >= 0.0
                })
            },
        ),
        want.case(
            (fields::M7, F32),
            Trillion3d,
            OneByOne,
            DOT_LEAST_MARGIN,
            Reference(3),
            || {
                let t32 = planes.map(|(n, d)| (f32s(n), d as f32));
                map(all(&spheres, |s| f32s(*s)), move |s| {
                    let margin = |(n, d): &([f32; 4], f32)| vecn::dot(*n, *s) + d;
                    let first = margin(&t32[0]);
                    t32[1..].iter().fold(first, |m, p| m.min(margin(p))) >= 0.0
                })
            },
        ),
        want.case(
            (fields::M7, F32),
            Wide,
            SoaLayout,
            "f32x4 SoA",
            Reference(6),
            || {
                let x4_planes =
                    planes.map(|(n, d)| (f32s(n).map(f32x4::splat), f32x4::splat(d as f32)));
                reference_cull_soa::<_, 4>(soa(&spheres, f32x4_of), x4_planes, f32x4::min, |m| {
                    m.simd_ge(f32x4::ZERO).to_bitmask()
                })
            },
        ),
        want.case(
            (fields::M7, F32),
            Wide,
            SoaLayout,
            "f32x8 SoA",
            Reference(6),
            || {
                let x8_planes =
                    planes.map(|(n, d)| (f32s(n).map(f32x8::splat), f32x8::splat(d as f32)));
                reference_cull_soa::<_, 8>(soa(&spheres, f32x8_of), x8_planes, f32x8::min, |m| {
                    m.simd_ge(f32x8::ZERO).to_bitmask()
                })
            },
        ),
        want.case(
            (fields::M7, F32),
            Ultraviolet,
            SoaLayout,
            "Vec3x8::dot SoA",
            Reference(5),
            || {
                let uv_planes = planes.map(|(n, d)| {
                    (
                        uv_vec3x8(f32s([n[0], n[1], n[2]]).map(ultraviolet::f32x8::splat)),
                        ultraviolet::f32x8::splat(d as f32),
                    )
                });
                let input: Vec<_> = soa(&spheres, uv_f32x8_of)
                    .into_iter()
                    .map(|s| (uv_vec3x8([s[0], s[1], s[2]]), s[3]))
                    .collect();
                map(input, move |(c, r)| {
                    let margin =
                        |(n, d): &(ultraviolet::Vec3x8, ultraviolet::f32x8)| c.dot(*n) + *r + *d;
                    let first = margin(&uv_planes[0]);
                    let least = uv_planes[1..].iter().fold(first, |m, p| m.min(margin(p)));
                    Mask::<8>(least.cmp_ge(ultraviolet::f32x8::ZERO).move_mask() as u32)
                })
            },
        ),
        want.reference(
            (fields::M7, F64),
            Trillion3d,
            DOT_LEAST_MARGIN,
            Reference(3),
            move || {
                map(spheres, move |s| {
                    let margin = |(n, d): &([f64; 4], f64)| vecn::dot(*n, *s) + d;
                    let first = margin(&planes[0]);
                    planes[1..].iter().fold(first, |m, p| m.min(margin(p))) >= 0.0
                })
            },
        ),
    ]
}

// --- M8: N normalisations --------------------------------------------------------------------

/// The normalisation by structure of arrays, as glam does it: each axis times the reciprocal of
/// the length.
fn reference_normalize_soa<V>(
    vectors: Vec<[V; 3]>,
    one: V,
    root: impl Fn(V) -> V + 'static,
) -> Box<dyn Kernel>
where
    V: Copy
        + Add<Output = V>
        + Mul<Output = V>
        + Div<Output = V>
        + Lanes
        + Wrong
        + Packed
        + 'static,
{
    map(vectors, move |[x, y, z]: &[V; 3]| {
        let inverse = one / root(*x * *x + *y * *y + *z * *z);
        Soa([*x * inverse, *y * inverse, *z * inverse])
    })
}

fn m8(n: usize, seed: u64, want: &Want) -> Vec<Case> {
    let mut rng = Rng::new(seed, fields::M8);
    let vectors: Vec<[f64; 3]> = (0..n).map(|_| rng.vector()).collect();
    let (f32_, f64_) = ((fields::M8, F32), (fields::M8, F64));
    vec![
        want.case(f32_, Glam, OneByOne, "Vec3A::normalize", Offered, || {
            map(all(&vectors, v3a), |v| v.normalize())
        }),
        want.case(
            f32_,
            Trillion3d,
            OneByOne,
            "vec3::divide by vecn::length",
            Reference(1),
            || {
                map(all(&vectors, |v| f32s(*v)), |v| {
                    vec3::divide(*v, vecn::length(*v))
                })
            },
        ),
        want.case(f32_, Wide, SoaLayout, "f32x4 SoA", Reference(2), || {
            reference_normalize_soa(soa(&vectors, f32x4_of), f32x4::ONE, f32x4::sqrt)
        }),
        want.case(f32_, Wide, SoaLayout, "f32x8 SoA", Reference(2), || {
            reference_normalize_soa(soa(&vectors, f32x8_of), f32x8::ONE, f32x8::sqrt)
        }),
        want.case(f64_, Glam, OneByOne, "DVec3::normalize", Offered, || {
            map(all(&vectors, dv3), |v| v.normalize())
        }),
        want.case(
            f64_,
            Trillion3d,
            OneByOne,
            "vec3::normalize",
            Offered,
            || map(vectors.clone(), |v| vec3::normalize(*v)),
        ),
        want.case(f64_, Wide, SoaLayout, "f64x2 SoA", Reference(2), || {
            reference_normalize_soa(soa(&vectors, f64x2_of), f64x2::ONE, f64x2::sqrt)
        }),
        want.case(f64_, Wide, SoaLayout, "f64x4 SoA", Reference(2), || {
            reference_normalize_soa(soa(&vectors, f64x4_of), f64x4::ONE, f64x4::sqrt)
        }),
    ]
}

// --- M9: N world positions brought to single precision around the camera --------------------

fn m9(n: usize, seed: u64, want: &Want) -> Vec<Case> {
    let mut rng = Rng::new(seed, fields::M9);
    let camera = rng.camera();
    let positions: Vec<[f64; 3]> = (0..n).map(|_| rng.world_position(camera)).collect();
    let at = (fields::M9, F64ToF32);
    vec![
        want.case(
            at,
            Glam,
            OneByOne,
            "(DVec3 - DVec3).as_vec3()",
            Offered,
            || {
                let g_camera = dv3(&camera);
                map(all(&positions, dv3), move |v| (*v - g_camera).as_vec3())
            },
        ),
        want.case(
            at,
            Trillion3d,
            OneByOne,
            "vecn::sub, then each axis as f32",
            Reference(1),
            || {
                map(positions.clone(), move |v| {
                    vecn::sub(*v, camera).map(|x| x as f32)
                })
            },
        ),
        want.case(
            at,
            Wide,
            SoaLayout,
            "f64x4 SoA, then each lane as f32",
            Reference(3),
            || {
                let w_camera = camera.map(f64x4::splat);
                map(soa(&positions, f64x4_of), move |v: &[f64x4; 3]| {
                    let to_single =
                        |a: usize| f32x4::from((v[a] - w_camera[a]).to_array().map(|x| x as f32));
                    Soa([to_single(0), to_single(1), to_single(2)])
                })
            },
        ),
    ]
}

// --- M10: N transforms interpolated, then composed -------------------------------------------
//
// The rotations of a pair in one array, the translations, scales and weight in another: no
// tuple of the bench pads an element.

/// The translations and scales of a pair (`[ta, sa, tb, sb]`), and the weight.
type Rest<V, W> = ([V; 4], W);

#[inline(always)]
fn reference_interpolate_glam_f32(
    (ra, rb): &(Quat, Quat),
    ([ta, sa, tb, sb], w): &Rest<Vec3, f32>,
) -> Affine3A {
    Affine3A::from_scale_rotation_translation(sa.lerp(*sb, *w), ra.slerp(*rb, *w), ta.lerp(*tb, *w))
}

#[inline(always)]
fn reference_interpolate_glam_f64(
    (ra, rb): &(DQuat, DQuat),
    ([ta, sa, tb, sb], w): &Rest<DVec3, f64>,
) -> DAffine3 {
    DAffine3::from_scale_rotation_translation(sa.lerp(*sb, *w), ra.slerp(*rb, *w), ta.lerp(*tb, *w))
}

#[inline(always)]
fn reference_interpolate_t3d(
    rotations: &([f64; 4], [f64; 4]),
    ([ta, sa, tb, sb], w): &Rest<[f64; 3], f64>,
) -> Affine16<f64> {
    let r = reference_slerp_t3d(rotations, w);
    let (t, s) = (vecn::lerp(*ta, *tb, *w), vecn::lerp(*sa, *sb, *w));
    Affine16(matrix::compose_trs(t, r, s))
}

fn m10(n: usize, seed: u64, want: &Want) -> Vec<Case> {
    let mut rng = Rng::new(seed, fields::M10);
    let input: Vec<(Trs, Trs, f64)> = (0..n)
        .map(|_| (rng.trs(), rng.trs(), rng.weight()))
        .collect();
    let rest = |(a, b, w): &(Trs, Trs, f64)| ([a.t, a.s, b.t, b.s], *w);
    vec![
        want.case(
            (fields::M10, F32),
            Glam,
            OneByOne,
            "Vec3::lerp, Quat::slerp, Affine3A::from_scale_rotation_translation",
            Reference(1),
            || {
                map2(
                    all(&input, |(a, b, _)| (q32(&a.r), q32(&b.r))),
                    all(&input, |x| {
                        let (v, w) = rest(x);
                        (v.map(|p| v3(&p)), w as f32)
                    }),
                    reference_interpolate_glam_f32,
                )
            },
        ),
        want.case(
            (fields::M10, F64),
            Glam,
            OneByOne,
            "DVec3::lerp, DQuat::slerp, DAffine3::from_scale_rotation_translation",
            Reference(1),
            || {
                map2(
                    all(&input, |(a, b, _)| (q64(&a.r), q64(&b.r))),
                    all(&input, |x| {
                        let (v, w) = rest(x);
                        (v.map(|p| dv3(&p)), w)
                    }),
                    reference_interpolate_glam_f64,
                )
            },
        ),
        want.case(
            (fields::M10, F64),
            Trillion3d,
            OneByOne,
            "vecn::lerp, the slerp of M4-slerp, matrix::compose_trs",
            Reference(5),
            || {
                map2(
                    all(&input, |(a, b, _)| (a.r, b.r)),
                    all(&input, rest),
                    reference_interpolate_t3d,
                )
            },
        ),
    ]
}

// --- M11: N inverses of affine transforms ----------------------------------------------------

fn m11(n: usize, seed: u64, want: &Want) -> Vec<Case> {
    let mut rng = Rng::new(seed, fields::M11);
    let mats: Vec<Affine> = (0..n).map(|_| rng.affine()).collect();
    vec![
        want.case(
            (fields::M11, F32),
            Glam,
            OneByOne,
            "Affine3A::inverse",
            Offered,
            || map(all(&mats, a32), |m| m.inverse()),
        ),
        want.case(
            (fields::M11, F64),
            Glam,
            OneByOne,
            "DAffine3::inverse",
            Offered,
            || map(all(&mats, a64), |m| m.inverse()),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_loop_is_named_in_the_order_of_the_one_list_of_names() {
        let names: Vec<&str> = LOOPS.iter().map(|lp| lp.name).collect();
        assert_eq!(names, fields::LOOP_NAMES);
    }
    use crate::model::Timed;

    const EVERYTHING: Want = Want {
        timed: Timed::All,
        everything: true,
    };

    /// Every cell of the coverage table has a case or a reason, never both; every case belongs
    /// to its loop and to one of its precisions.
    #[test]
    fn every_cell_is_covered_once() {
        for lp in &LOOPS {
            let cases = (lp.build)(16, 1, &EVERYTHING);
            for case in &cases {
                assert_eq!(case.op, lp.name);
                assert!(case.reference_only || lp.precisions.contains(&case.precision));
            }
            for &precision in lp.precisions {
                for candidate in Candidate::ALL {
                    let has_case = cases.iter().any(|c| {
                        !c.reference_only && c.precision == precision && c.candidate == candidate
                    });
                    let has_reason = lp.absent_reason(precision, candidate).is_some();
                    assert!(
                        has_case != has_reason,
                        "{} {} {}: case {has_case}, reason {has_reason}",
                        lp.name,
                        precision.name(),
                        candidate.name()
                    );
                }
            }
        }
    }

    #[test]
    fn every_case_starts_wrong_and_is_right_after_a_pass() {
        for lp in &LOOPS {
            for case in (lp.build)(16, 1, &EVERYTHING) {
                let id = case.id();
                let Some(mut kernel) = case.kernel else {
                    panic!("{id} not built")
                };
                assert!(!kernel.check(), "{id} starts right");
                kernel.run(1);
                assert!(kernel.check(), "{id} is wrong after a pass");
            }
        }
    }

    /// The promise of the module: no tuple of the bench adds padding to an element.
    #[test]
    fn no_input_carries_padding() {
        for lp in &LOOPS {
            for case in (lp.build)(16, 1, &EVERYTHING) {
                let padding = case.kernel.as_ref().map_or(0, |k| k.padding());
                assert_eq!(padding, 0, "{} reads {padding} bytes of padding", case.id());
            }
        }
    }

    /// A launch that times only some cases builds only those.
    #[test]
    fn only_the_wanted_cases_are_built() {
        let want = Want {
            timed: Timed::Glam,
            everything: false,
        };
        for lp in &LOOPS {
            for case in (lp.build)(16, 1, &want) {
                let wanted = case.candidate == Glam && !case.reference_only;
                assert_eq!(case.kernel.is_some(), wanted, "{}", case.id());
            }
        }
        // Single precision only: no case of M9 (from f64 to f32), no reference.
        let single = Want {
            timed: Timed::F32,
            everything: false,
        };
        for lp in &LOOPS {
            for case in (lp.build)(16, 1, &single) {
                let wanted = case.precision == F32 && !case.reference_only;
                assert_eq!(case.kernel.is_some(), wanted, "{}", case.id());
            }
        }
        assert!(
            (m9(16, 1, &single))
                .iter()
                .all(|case| case.kernel.is_none())
        );
        // Everything: the case of M7 that serves only as a reference is built too.
        let m7_cases = m7(16, 1, &EVERYTHING);
        let reference = m7_cases.iter().find(|case| case.reference_only);
        assert!(reference.is_some_and(|case| case.kernel.is_some()));
        assert!(m7_cases.iter().all(|case| case.kernel.is_some()));
    }

    /// The forms of M4-rotate by structure of arrays (DEC-123) do the work of the method of
    /// trillion3d-math, operation for operation: their outputs are, bit for bit, those of the
    /// same method element by element (written in `f32`, offered in `f64`).
    #[test]
    fn the_wide_rotations_are_the_method_of_trillion3d_bit_for_bit() {
        let n = 1024;
        let mut cases = m4_rotate(n, 1, &EVERYTHING);
        for case in &mut cases {
            if let Some(kernel) = case.kernel.as_deref_mut() {
                kernel.run(1);
            }
        }
        let output = |precision, candidate, form: Option<&str>| {
            let case = cases.iter().find(|c| {
                c.precision == precision
                    && c.candidate == candidate
                    && form.is_none_or(|f| c.form == f)
            });
            case.and_then(|c| c.kernel.as_deref())
                .map(|k| crate::kernel::values(k, 3 * n))
                .unwrap_or_default()
        };
        for (precision, forms) in [
            (F32, ["f32x4 SoA", "f32x8 SoA"]),
            (F64, ["f64x2 SoA", "f64x4 SoA"]),
        ] {
            let method = output(precision, Trillion3d, None);
            assert_eq!(method.len(), 3 * n);
            for form in forms {
                let found = output(precision, Wide, Some(form));
                assert!(crate::kernel::same_bits(&found, &method), "{form}");
            }
        }
    }

    /// In double precision, glam and `quaternion::rotate` read the quaternion renormalised and
    /// agree to the last bits: what the exactness of M4-rotate in `f64` measures is the
    /// arithmetic, not the distance of a drawn quaternion to unit.
    #[test]
    fn m4_rotate_in_double_precision_agrees_on_a_unit_quaternion() {
        let n = 1024;
        let mut cases = m4_rotate(n, 1, &EVERYTHING);
        let outputs: Vec<Vec<f64>> = cases
            .iter_mut()
            .filter(|case| case.precision == F64 && case.layout == OneByOne)
            .filter_map(|case| case.kernel.as_deref_mut())
            .map(|kernel| {
                kernel.run(1);
                crate::kernel::values(kernel, 3 * n)
            })
            .collect();
        assert_eq!(outputs.len(), 2);
        for (g, t) in outputs[0].chunks(3).zip(outputs[1].chunks(3)) {
            let scale = t.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let gap = g
                .iter()
                .zip(t)
                .fold(0.0f64, |m, (a, b)| m.max((a - b).abs()));
            assert!(gap <= 1e-14 * scale, "{g:?} {t:?}");
        }
    }
}

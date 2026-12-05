//! Under the `deterministic` feature, the results of the crate are the same bits on every
//! architecture, so that a game recorded on one machine replays on another and peers agree
//! without a referee: the values computed here are compared, bit for bit, with
//! the values kept in `fixtures/deterministic_values.txt`. The continuous integration runs
//! this test on aarch64 and on x86-64.
//!
//! The fixture is written once, on one architecture, by the ignored test
//! `write_deterministic_fixture`:
//!
//! ```text
//! cargo test -p t3dd_math --features deterministic --test deterministic_values -- --ignored
//! ```
//!
//! then committed; it changes only when a result of the crate is meant to change.
//!
//! The precision of the transcendental functions under the feature is published here too,
//! function by function (`deterministic_transcendentals_error_published`).
#![cfg(feature = "deterministic")]

use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

use t3dd_math::color::{TransferCurve, TransferMath};
use t3dd_math::{
    Aabb, Affine, Frustum, Mat3, Plane, Quat, Ray, Sphere, Vec3, WorldAffine, WorldPosition,
    camera_relative, draw, lanes, projection, transcendental,
};

type TestResult = Result<(), Box<dyn Error>>;

/// A label and the bits of a value; `None` for a NaN.
type Labelled = (String, Option<u64>);
/// A named function of one `f64`.
type NamedF64 = (&'static str, fn(f64) -> f64);
/// A named function of one `f32`.
type NamedF32 = (&'static str, fn(f32) -> f32);

/// Where the fixture lives, from the crate's folder.
const FIXTURE: &str = "tests/fixtures/deterministic_values.txt";

/// The key of the drawn inputs.
const INPUT_KEY: u64 = 0xDE7E_A11D;

/// The results, in the order they are computed: a label, then the bits (`None` for a NaN,
/// whose bits differ from one architecture to the next and carry no meaning).
#[derive(Default)]
struct Results {
    values: Vec<Labelled>,
    drawn: u64,
}

impl Results {
    fn f64(&mut self, label: &str, v: f64) {
        let bits = if v.is_nan() { None } else { Some(v.to_bits()) };
        self.values.push((label.to_owned(), bits));
    }

    fn f32(&mut self, label: &str, v: f32) {
        let bits = if v.is_nan() {
            None
        } else {
            Some(u64::from(v.to_bits()))
        };
        self.values.push((label.to_owned(), bits));
    }

    fn vec3(&mut self, label: &str, v: Vec3) {
        for x in v.to_array() {
            self.f32(label, x);
        }
    }

    fn quat(&mut self, label: &str, q: Quat) {
        for x in q.to_array() {
            self.f32(label, x);
        }
    }

    fn world(&mut self, label: &str, p: WorldPosition) {
        for x in p.to_array() {
            self.f64(label, x);
        }
    }

    fn flag(&mut self, label: &str, b: bool) {
        self.values.push((label.to_owned(), Some(u64::from(b))));
    }

    /// A drawn value in `[low, high]` (the rounding can reach `high`).
    fn draw_f64(&mut self, low: f64, high: f64) -> f64 {
        self.drawn += 1;
        low + (high - low) * draw::unit_f64(draw::word(INPUT_KEY, 0, self.drawn))
    }

    fn draw_f32(&mut self, low: f32, high: f32) -> f32 {
        self.drawn += 1;
        let bits = draw::block(INPUT_KEY, u128::from(self.drawn))[0];
        low + (high - low) * draw::unit_f32(bits)
    }

    fn draw_vec3(&mut self, low: f32, high: f32) -> Vec3 {
        Vec3::new(
            self.draw_f32(low, high),
            self.draw_f32(low, high),
            self.draw_f32(low, high),
        )
    }

    fn draw_rotation(&mut self) -> Quat {
        let axis = self.draw_vec3(-1.0, 1.0).try_normalize().unwrap_or(Vec3::Z);
        let angle = self.draw_f32(-3.0, 3.0);
        Quat::from_axis_angle(axis, angle)
    }

    fn draw_affine(&mut self) -> Affine {
        let scale = self.draw_vec3(0.5, 2.0);
        let rotation = self.draw_rotation();
        Affine::from_scale_rotation_translation(scale, rotation, self.draw_vec3(-50.0, 50.0))
    }
}

/// Bounds, subnormals, infinities, NaN and large trigonometric arguments.
fn special_f64() -> Vec<f64> {
    vec![
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.5,
        -0.5,
        2.0,
        0.999_999_999,
        1.0e-300,
        f64::MIN_POSITIVE,
        f64::from_bits(1),
        f64::from_bits(0x000F_FFFF_FFFF_FFFF),
        f64::MAX,
        -f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        core::f64::consts::PI,
        core::f64::consts::FRAC_PI_2,
        core::f64::consts::FRAC_PI_4,
        1.0e6,
        1.0e10,
        1.0e15,
        4_503_599_627_370_496.0,
        1.152_921_504_606_847e18,
        1.0e300,
        709.7,
        -745.0,
        710.5,
        -746.5,
    ]
}

fn special_f32() -> Vec<f32> {
    vec![
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.5,
        f32::MIN_POSITIVE,
        f32::from_bits(1),
        f32::MAX,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
        core::f32::consts::PI,
        1.0e6,
        1.0e10,
        88.7,
        -103.9,
    ]
}

fn transcendental_results(r: &mut Results) {
    let mut inputs = special_f64();
    inputs.extend((0..64).map(|_| r.draw_f64(-10.0, 10.0)));
    inputs.extend((0..32).map(|_| r.draw_f64(-1.0e5, 1.0e5)));
    let one_argument: [NamedF64; 8] = [
        ("sin", transcendental::sin),
        ("cos", transcendental::cos),
        ("tan", transcendental::tan),
        ("asin", transcendental::asin),
        ("acos", transcendental::acos),
        ("atan", transcendental::atan),
        ("exp", transcendental::exp),
        ("ln", transcendental::ln),
    ];
    for (label, f) in one_argument {
        for x in &inputs {
            r.f64(label, f(*x));
        }
    }
    let specials = special_f64();
    for y in &specials {
        for x in &specials {
            r.f64("atan2", transcendental::atan2(*y, *x));
            r.f64("pow", transcendental::pow(*x, *y));
        }
    }
    for _ in 0..64 {
        let (x, y) = (r.draw_f64(0.0, 8.0), r.draw_f64(-20.0, 20.0));
        r.f64("pow", transcendental::pow(x, y));
        r.f64("atan2", transcendental::atan2(y, x - 4.0));
    }

    let mut singles = special_f32();
    singles.extend((0..64).map(|_| r.draw_f32(-10.0, 10.0)));
    let single_argument: [NamedF32; 8] = [
        ("sin_f32", transcendental::sin_f32),
        ("cos_f32", transcendental::cos_f32),
        ("tan_f32", transcendental::tan_f32),
        ("asin_f32", transcendental::asin_f32),
        ("acos_f32", transcendental::acos_f32),
        ("atan_f32", transcendental::atan_f32),
        ("exp_f32", transcendental::exp_f32),
        ("ln_f32", transcendental::ln_f32),
    ];
    for (label, f) in single_argument {
        for x in &singles {
            r.f32(label, f(*x));
        }
    }
    for x in &singles {
        r.f32("pow_f32", transcendental::pow_f32(x.abs(), 2.4));
        r.f32("atan2_f32", transcendental::atan2_f32(*x, 1.5));
    }
}

fn single_operation_results(r: &mut Results) {
    for _ in 0..32 {
        let (a, b) = (r.draw_rotation(), r.draw_rotation());
        let t = r.draw_f32(0.0, 1.0);
        let v = r.draw_vec3(-100.0, 100.0);
        r.quat("slerp", a.slerp(b, t));
        r.quat("nlerp", a.nlerp(b, t));
        r.quat("mul_quat", a.mul_quat(b));
        r.vec3("rotate", a.rotate(v));
        r.vec3("normalize", v.normalize());
        r.f32("length", v.length());

        let scale = r.draw_vec3(0.5, 2.0);
        let m = Mat3::from_scale_rotation(scale, a);
        for x in m.mul_mat3(Mat3::from_quat(b)).to_cols_array() {
            r.f32("mul_mat3", x);
        }
        r.vec3("mul_vec3", m.mul_vec3(v));

        let (f, g) = (r.draw_affine(), r.draw_affine());
        r.vec3("transform_point", f.transform_point(v.to_aligned()).store());
        for x in f.mul_affine(&g).to_cols_array() {
            r.f32("mul_affine", x);
        }
        for x in f.inverse().to_cols_array() {
            r.f32("inverse", x);
        }
        for x in f.to_mat4().mul_mat4(g.to_mat4()).to_cols_array() {
            r.f32("mul_mat4", x);
        }
        let b = Aabb::from_center_half_extent(r.draw_vec3(-5.0, 5.0), r.draw_vec3(0.1, 3.0));
        let moved = b.transformed(&f);
        r.vec3("transformed_min", moved.min);
        r.vec3("transformed_max", moved.max);

        let start = WorldPosition::from_array([
            r.draw_f64(-1.0e7, 1.0e7),
            r.draw_f64(-1.0e7, 1.0e7),
            r.draw_f64(-1.0e7, 1.0e7),
        ]);
        r.world("offset_rotated", start.offset_rotated(a, v));
        r.world("offset_linear", start.offset_linear(m, v));
        let camera = WorldPosition::from_array([start.to_array()[0] + 3.5, 1.0e5, -2.0e4]);
        r.vec3("relative_to", start.relative_to(camera));
        let child = WorldAffine::from_parts(
            m.to_cols_array().map(f64::from),
            WorldPosition::from_array([1.0, 2.0, 3.0]),
        );
        let parent_rotation = r.draw_rotation();
        let parent = WorldAffine::from_parts(
            Mat3::from_quat(parent_rotation)
                .to_cols_array()
                .map(f64::from),
            start,
        );
        let composed = child.then(&parent);
        for x in composed.linear() {
            r.f64("then_linear", x);
        }
        r.world("then_origin", composed.origin());
        for x in camera_relative(&composed, camera).to_cols_array() {
            r.f32("camera_relative", x);
        }
    }
    let frustum = test_frustum();
    let ray = Ray::new(
        Vec3::new(-20.0, 0.5, 0.25),
        Vec3::new(1.0, 0.05, -0.02),
        60.0,
    );
    for _ in 0..32 {
        let s = Sphere::new(r.draw_vec3(-30.0, 30.0), r.draw_f32(0.0, 5.0));
        r.f32("sphere_margin", frustum.sphere_margin(&s));
        let b = Aabb::from_center_half_extent(r.draw_vec3(-3.0, 3.0), r.draw_vec3(0.5, 3.0));
        r.flag("hits_aabb", ray.hits_aabb(&b));
    }
    for x in projection::perspective_infinite_reverse(1.2, 16.0 / 9.0, 0.05).to_cols_array() {
        r.f32("perspective", x);
    }
    let curves = [
        TransferCurve::Srgb,
        TransferCurve::Pq,
        TransferCurve::Hlg,
        TransferCurve::Linear,
    ];
    for curve in curves {
        for _ in 0..16 {
            let x = r.draw_f32(0.0, 1.0);
            r.f32("encode", curve.encode(x));
            r.f32("decode", curve.decode(x));
        }
    }
}

fn test_frustum() -> Frustum {
    Frustum::from_planes([
        Plane::new(Vec3::new(0.6, 0.0, 0.8), 2.0),
        Plane::new(Vec3::new(-0.6, 0.0, 0.8), 2.0),
        Plane::new(Vec3::new(0.0, 0.6, 0.8), 2.0),
        Plane::new(Vec3::new(0.0, -0.6, 0.8), 2.0),
        Plane::new(Vec3::Z, -0.1),
        Plane::new(-Vec3::Z, 100.0),
    ])
}

fn series_results(r: &mut Results) -> TestResult {
    for n in [0_usize, 1, 5, 15, 16, 17, 100, 1_000] {
        let singles: Vec<f32> = (0..n).map(|_| r.draw_f32(-1.0e3, 1.0e3)).collect();
        r.f32("sum_f32", lanes::sum_f32(&singles));
        let doubles: Vec<f64> = (0..n).map(|_| r.draw_f64(-1.0e6, 1.0e6)).collect();
        r.f64("sum_f64", lanes::sum_f64(&doubles));
    }
    let n = 11;
    let affine = r.draw_affine();
    let vectors: Vec<Vec3> = (0..n).map(|_| r.draw_vec3(-10.0, 10.0)).collect();
    let rotations: Vec<Quat> = (0..n).map(|_| r.draw_rotation()).collect();
    let transforms: Vec<Affine> = (0..n).map(|_| r.draw_affine()).collect();
    let positions: Vec<WorldPosition> = (0..n)
        .map(|_| {
            WorldPosition::from_array([
                r.draw_f64(-7.0e6, 7.0e6),
                r.draw_f64(-7.0e6, 7.0e6),
                r.draw_f64(-7.0e6, 7.0e6),
            ])
        })
        .collect();
    let boxes: Vec<Aabb> = (0..n)
        .map(|_| Aabb::from_center_half_extent(r.draw_vec3(-3.0, 3.0), r.draw_vec3(0.5, 3.0)))
        .collect();
    let spheres: Vec<Sphere> = (0..n)
        .map(|_| Sphere::new(r.draw_vec3(-30.0, 30.0), r.draw_f32(0.0, 5.0)))
        .collect();

    let mut out = vec![Vec3::ZERO; n];
    lanes::transform_points(&affine, &vectors, &mut out)?;
    out.iter()
        .for_each(|v| r.vec3("lanes::transform_points", *v));
    lanes::rotate_vectors(&rotations, &vectors, &mut out)?;
    out.iter().for_each(|v| r.vec3("lanes::rotate_vectors", *v));
    lanes::normalize(&vectors, &mut out)?;
    out.iter().for_each(|v| r.vec3("lanes::normalize", *v));
    let camera = WorldPosition::from_array([6.4e6, 1.0e5, -2.0e3]);
    lanes::relative_to_camera(camera, &positions, &mut out)?;
    out.iter()
        .for_each(|v| r.vec3("lanes::relative_to_camera", *v));

    let doubles: Vec<[f64; 3]> = vectors
        .iter()
        .map(|v| v.to_array().map(f64::from))
        .collect();
    let mut unit = vec![[0.0; 3]; n];
    lanes::normalize_f64(&doubles, &mut unit)?;
    unit.iter()
        .flatten()
        .for_each(|x| r.f64("lanes::normalize_f64", *x));

    let mut moved = vec![WorldPosition::ORIGIN; n];
    lanes::offset_rotated(&positions, &rotations, &vectors, &mut moved)?;
    moved
        .iter()
        .for_each(|p| r.world("lanes::offset_rotated", *p));
    let world = WorldAffine::from_parts(
        Mat3::from_quat(rotations[0]).to_cols_array().map(f64::from),
        positions[0],
    );
    lanes::transform_world_points(&world, &positions, &mut moved)?;
    moved
        .iter()
        .for_each(|p| r.world("lanes::transform_world_points", *p));

    let mut moved_boxes = vec![Aabb::default(); n];
    lanes::transform_boxes(&transforms, &boxes, &mut moved_boxes)?;
    moved_boxes.iter().for_each(|b| {
        r.vec3("lanes::transform_boxes", b.min);
        r.vec3("lanes::transform_boxes", b.max);
    });

    let mut flags = vec![false; n];
    let ray = Ray::new(
        Vec3::new(-20.0, 0.5, 0.25),
        Vec3::new(1.0, 0.05, -0.02),
        60.0,
    );
    lanes::ray_hits_boxes(&ray, &boxes, &mut flags)?;
    flags
        .iter()
        .for_each(|f| r.flag("lanes::ray_hits_boxes", *f));
    lanes::spheres_in_frustum(&test_frustum(), &spheres, &mut flags)?;
    flags
        .iter()
        .for_each(|f| r.flag("lanes::spheres_in_frustum", *f));
    Ok(())
}

fn all_results() -> Result<Vec<Labelled>, Box<dyn Error>> {
    let mut r = Results::default();
    transcendental_results(&mut r);
    single_operation_results(&mut r);
    series_results(&mut r)?;
    zero_sign_results(&mut r)?;
    cross_results(&mut r);
    Ok(r.values)
}

/// Cross products of the aligned form, which the library fuses on some machines; last, so that
/// the values before keep their indices.
fn cross_results(r: &mut Results) {
    for _ in 0..32 {
        let (a, b) = (r.draw_vec3(-100.0, 100.0), r.draw_vec3(-100.0, 100.0));
        r.vec3("cross", a.to_aligned().cross(b.to_aligned()).store());
    }
}

/// Zeros from `min`, `max` and the sum of a dot product, which the option brings to +0: a box
/// that passes through 0, moved by the identity (coefficients of zero meet bounds of both
/// signs), alone and as a series, and minima, maxima and dot products of zeros of both signs.
fn zero_sign_results(r: &mut Results) -> TestResult {
    let through_zero = Aabb::new(Vec3::new(-0.0, -2.0, 0.0), Vec3::new(0.0, 0.0, 3.0));
    let moved = through_zero.transformed(&Affine::IDENTITY);
    r.vec3("zero_box_min", moved.min);
    r.vec3("zero_box_max", moved.max);
    let boxes = [through_zero; 5];
    let mut out = [Aabb::default(); 5];
    lanes::transform_boxes(&[Affine::IDENTITY; 5], &boxes, &mut out)?;
    out.iter().for_each(|b| {
        r.vec3("lanes::zero_box", b.min);
        r.vec3("lanes::zero_box", b.max);
    });
    let (plus, minus) = (Vec3::new(0.0, -0.0, 0.0), Vec3::new(-0.0, 0.0, -0.0));
    r.vec3("zero_min", plus.min(minus));
    r.vec3("zero_max", plus.max(minus));
    r.vec3(
        "zero_min_aligned",
        plus.to_aligned().min(minus.to_aligned()).store(),
    );
    r.vec3(
        "zero_max_aligned",
        plus.to_aligned().max(minus.to_aligned()).store(),
    );
    let negative = Vec3::splat(-0.0).to_aligned();
    r.f32("zero_dot", negative.dot(Vec3::ONE.to_aligned()));
    Ok(())
}

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FIXTURE)
}

fn line_of(index: usize, label: &str, bits: Option<u64>) -> String {
    match bits {
        Some(b) => format!("{index} {label} {b:016x}"),
        None => format!("{index} {label} nan"),
    }
}

#[test]
fn deterministic_values_match_fixture() -> TestResult {
    let kept = std::fs::read_to_string(fixture_path())?;
    let kept: Vec<&str> = kept.lines().filter(|l| !l.starts_with('#')).collect();
    let computed = all_results()?;
    assert_eq!(
        kept.len(),
        computed.len(),
        "the fixture and the code count different values"
    );
    for (index, ((label, bits), line)) in computed.iter().zip(&kept).enumerate() {
        assert_eq!(
            &line_of(index, label, *bits),
            line,
            "value {index} ({label}) differs"
        );
    }
    Ok(())
}

#[test]
#[ignore = "writes the fixture: run once on one architecture, then commit the file"]
fn write_deterministic_fixture() -> TestResult {
    let mut text = String::from(
        "# Results of t3dd_math under the `deterministic` feature: index, label, bits in\n\
         # hexadecimal (`nan` for any NaN). Written by `write_deterministic_fixture`.\n",
    );
    for (index, (label, bits)) in all_results()?.iter().enumerate() {
        writeln!(text, "{}", line_of(index, label, *bits))?;
    }
    std::fs::write(fixture_path(), text)?;
    Ok(())
}

/// The number of points of the regular sweep of each domain.
const SWEEP_POINTS: u32 = 20_001;
/// The number of points of each axis of the swept grids of the two-argument functions.
const GRID_POINTS: u32 = 201;
/// The error allowed to the `f32` functions under `deterministic`, in units in the last
/// place against a reference computed in `f64` then rounded: the precision the option
/// promises for its `f32` functions.
const F32_ERROR_LIMIT: u32 = 1;

/// How many `f32` lie between `a` and `b`; 0 when both are NaN, the most when one is.
fn ulps_apart(a: f32, b: f32) -> u32 {
    match (a.is_nan(), b.is_nan()) {
        (true, true) => 0,
        (true, false) | (false, true) => u32::MAX,
        (false, false) => {
            let ordered = |v: f32| {
                let bits = v.to_bits().cast_signed();
                if bits < 0 { i32::MIN - bits } else { bits }
            };
            ordered(a).abs_diff(ordered(b))
        }
    }
}

/// `count` points evenly spread over `[low, high]`.
fn sweep(low: f32, high: f32, count: u32) -> impl Iterator<Item = f32> {
    let step = (f64::from(high) - f64::from(low)) / f64::from(count - 1);
    (0..count).map(move |i| (f64::from(low) + step * f64::from(i)) as f32)
}

/// Positive finite `f32` at a regular step of their bits: every binade alike.
fn sweep_positive(count: u32) -> impl Iterator<Item = f32> {
    let step = f32::MAX.to_bits() / count;
    (1..=count).map(move |i| f32::from_bits(i * step))
}

/// The largest error of one function and the input where it was found.
struct Worst {
    name: &'static str,
    ulps: u32,
    at: (f32, f32),
}

impl Worst {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            ulps: 0,
            at: (0.0, 0.0),
        }
    }

    fn see(&mut self, got: f32, reference: f64, at: (f32, f32)) {
        let apart = ulps_apart(got, reference as f32);
        if apart > self.ulps {
            self.ulps = apart;
            self.at = at;
        }
    }
}

/// A function in `f32`, the same in `f64` for its reference, and the domain swept.
type OneArgument = (&'static str, fn(f32) -> f32, fn(f64) -> f64, f32, f32);

#[test]
fn deterministic_transcendentals_error_published() {
    let mut fixed = special_f32();
    let mut r = Results::default();
    fixed.extend((0..256).map(|_| r.draw_f32(-10.0, 10.0)));

    let one_argument: [OneArgument; 8] = [
        (
            "sin_f32",
            transcendental::sin_f32,
            transcendental::sin,
            -100.0,
            100.0,
        ),
        (
            "cos_f32",
            transcendental::cos_f32,
            transcendental::cos,
            -100.0,
            100.0,
        ),
        (
            "tan_f32",
            transcendental::tan_f32,
            transcendental::tan,
            -100.0,
            100.0,
        ),
        (
            "asin_f32",
            transcendental::asin_f32,
            transcendental::asin,
            -1.0,
            1.0,
        ),
        (
            "acos_f32",
            transcendental::acos_f32,
            transcendental::acos,
            -1.0,
            1.0,
        ),
        (
            "atan_f32",
            transcendental::atan_f32,
            transcendental::atan,
            -1.0e3,
            1.0e3,
        ),
        (
            "exp_f32",
            transcendental::exp_f32,
            transcendental::exp,
            -103.0,
            88.0,
        ),
        (
            "ln_f32",
            transcendental::ln_f32,
            transcendental::ln,
            0.0,
            1.0e3,
        ),
    ];
    let mut table = Vec::new();
    for (name, single, double, low, high) in one_argument {
        let mut worst = Worst::new(name);
        let inputs = fixed
            .iter()
            .copied()
            .chain(sweep(low, high, SWEEP_POINTS))
            .chain(sweep_positive(SWEEP_POINTS));
        for x in inputs {
            worst.see(single(x), double(f64::from(x)), (x, 0.0));
        }
        table.push(worst);
    }

    let mut sine_cosine = Worst::new("sin_cos_f32");
    for x in fixed
        .iter()
        .copied()
        .chain(sweep(-100.0, 100.0, SWEEP_POINTS))
    {
        let (s, c) = transcendental::sin_cos_f32(x);
        let (reference_s, reference_c) = transcendental::sin_cos(f64::from(x));
        sine_cosine.see(s, reference_s, (x, 0.0));
        sine_cosine.see(c, reference_c, (x, 0.0));
    }
    table.push(sine_cosine);

    let mut angle = Worst::new("atan2_f32");
    for y in sweep(-10.0, 10.0, GRID_POINTS) {
        for x in sweep(-10.0, 10.0, GRID_POINTS) {
            let reference = transcendental::atan2(f64::from(y), f64::from(x));
            angle.see(transcendental::atan2_f32(y, x), reference, (y, x));
        }
    }
    table.push(angle);

    let mut power = Worst::new("pow_f32");
    for base in sweep(0.0, 8.0, GRID_POINTS) {
        for exponent in sweep(-8.0, 8.0, GRID_POINTS) {
            let reference = transcendental::pow(f64::from(base), f64::from(exponent));
            power.see(
                transcendental::pow_f32(base, exponent),
                reference,
                (base, exponent),
            );
        }
    }
    table.push(power);

    // Published in the test's output (`-- --nocapture`), then held to the limit.
    for worst in &table {
        println!(
            "{}: at most {} ulp against the rounded f64 reference (at {:?})",
            worst.name, worst.ulps, worst.at
        );
    }
    for worst in &table {
        assert!(
            worst.ulps <= F32_ERROR_LIMIT,
            "{}: {} ulp at {:?}, over the published limit",
            worst.name,
            worst.ulps,
            worst.at
        );
    }
}

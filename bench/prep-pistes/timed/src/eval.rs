//! The evaluator of the bench, written here with no code of the engine (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20): for
//! each curve, find the keys around the instant of the image, then the value between them, by
//! the curve's kind. Only the time differs from one form to another: the search compares whole
//! ticks or floats, and the parameter between two keys comes from ticks or from seconds; the
//! value between the keys is the same `f32` computation for every form.

use crate::curves::{IN, Kind, OUT, Rate, TickForm, rescale_floor};
use crate::fields;
use std::ops::{Div, Sub};

/// How the keys around an instant are found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reading {
    /// A cursor per curve, moved forward from the last image's keys: a play.
    Sequential,
    /// A binary search among the curve's keys: a jump of the play head by hand.
    Random,
}

pub const READINGS: [Reading; 2] = [Reading::Sequential, Reading::Random];

impl Reading {
    pub fn name(self) -> &'static str {
        match self {
            Reading::Sequential => fields::SEQUENTIAL,
            Reading::Random => fields::RANDOM,
        }
    }
}

/// What every form shares: the keys of each curve, their values, slopes and handles.
pub struct Common<'a> {
    pub keys: usize,
    pub kinds: &'a [Kind],
    pub values: &'a [f32],
    pub handles: &'a [[[f32; 2]; 2]],
    /// The Newton steps of the parameter of a Bézier curve.
    pub bezier_steps: u32,
}

/// The index of the first of the two keys around `t` among `times` (two at least, in order, the
/// first at or before `t`): a binary search. Past the last key, the last two.
#[inline(always)]
pub fn search<T: Copy + PartialOrd>(times: &[T], t: T) -> usize {
    times
        .partition_point(|x| *x <= t)
        .saturating_sub(1)
        .min(times.len() - 2)
}

/// The same, from the keys of the last image (`cursor`), moved forward; back to the first keys
/// when the instant goes back (the play loops).
#[inline(always)]
pub fn cursor_step<T: Copy + PartialOrd>(times: &[T], t: T, cursor: &mut u32) -> usize {
    let last = times.len() - 2;
    let mut i = (*cursor as usize).min(last);
    if t < times[i] {
        i = 0;
    }
    while i < last && times[i + 1] <= t {
        i += 1;
    }
    // At most the keys of a curve, set as a u32 by the command.
    *cursor = i as u32;
    i
}

/// A cubic Bézier of control values `p` at `s`.
#[inline(always)]
fn cubic(p: [f32; 4], s: f32) -> f32 {
    let r = 1.0 - s;
    r * r * r * p[0] + 3.0 * r * r * s * p[1] + 3.0 * r * s * s * p[2] + s * s * s * p[3]
}

/// Its slope at `s`.
#[inline(always)]
fn cubic_slope(p: [f32; 4], s: f32) -> f32 {
    let r = 1.0 - s;
    3.0 * (r * r * (p[1] - p[0]) + 2.0 * r * s * (p[2] - p[1]) + s * s * (p[3] - p[2]))
}

/// The parameter `s` of a Bézier span whose time goes from 0 to 1 through the handles `x1` and
/// `x2`, at the share `u` of the span: `steps` steps of Newton's method from `u`, kept in
/// `[0, 1]`.
#[inline(always)]
pub fn bezier_parameter(u: f32, x1: f32, x2: f32, steps: u32) -> f32 {
    let x = [0.0, x1, x2, 1.0];
    let mut s = u;
    for _ in 0..steps {
        let slope = cubic_slope(x, s);
        if slope > 0.0 {
            s = (s - (cubic(x, s) - u) / slope).clamp(0.0, 1.0);
        }
    }
    s
}

/// How far the time of a Bézier span at `s` is from `u`: what the steps left.
pub fn bezier_residual(u: f32, x1: f32, x2: f32, s: f32) -> f32 {
    (cubic([0.0, x1, x2, 1.0], s) - u).abs()
}

/// Where an instant falls in a curve: the first of the two keys around it (an index among the
/// curve's keys), the share of their span it is at, and the span, in ticks or seconds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    pub key: usize,
    pub share: f32,
    pub span: f32,
}

/// The place of frame `frame` of `frame_rate` among `keys`, whole ticks of `rate`, form (a): the
/// frame's instant rescaled to whole ticks of the curve's rate, exactly, then searched by
/// comparing whole numbers; the share from the ticks and what is left of a tick.
#[inline(always)]
pub fn ticks_place<const SEQUENTIAL: bool>(
    keys: &[i64],
    rate: Rate,
    frame: i64,
    frame_rate: Rate,
    cursor: &mut u32,
) -> Place {
    let (tick, rem, den) = rescale_floor(frame, frame_rate, rate);
    let i = if SEQUENTIAL {
        cursor_step(keys, tick, cursor)
    } else {
        search(keys, tick)
    };
    let (t0, t1) = (keys[i], keys[i + 1]);
    let span = (t1 - t0) as f32;
    Place {
        key: i,
        share: ((tick - t0) as f32 + rem as f32 / den as f32) / span,
        span,
    }
}

/// The place of the instant `t` among `keys`, forms (b) and (c): seconds searched among the keys'
/// seconds; the share computed in the type of the seconds.
#[inline(always)]
pub fn seconds_place<T: Seconds, const SEQUENTIAL: bool>(
    keys: &[T],
    t: T,
    cursor: &mut u32,
) -> Place {
    let i = if SEQUENTIAL {
        cursor_step(keys, t, cursor)
    } else {
        search(keys, t)
    };
    let (t0, t1) = (keys[i], keys[i + 1]);
    let span = t1 - t0;
    Place {
        key: i,
        share: ((t - t0) / span).as_f32(),
        span: span.as_f32(),
    }
}

/// The value of the span from key `at` to the next at the share `u` of the span (held at the
/// ends), `span` long in the unit of `slopes` (ticks or seconds).
#[inline(always)]
pub fn value(c: &Common, kind: Kind, slopes: &[[f32; 2]], at: usize, u: f32, span: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let (v0, v1) = (c.values[at], c.values[at + 1]);
    match kind {
        Kind::Step => {
            if u >= 1.0 {
                v1
            } else {
                v0
            }
        }
        Kind::Linear => v0 + (v1 - v0) * u,
        Kind::Hermite => {
            let (m0, m1) = (slopes[at][OUT] * span, slopes[at + 1][IN] * span);
            let (u2, u3) = (u * u, u * u * u);
            (2.0 * u3 - 3.0 * u2 + 1.0) * v0
                + (u3 - 2.0 * u2 + u) * m0
                + (-2.0 * u3 + 3.0 * u2) * v1
                + (u3 - u2) * m1
        }
        Kind::Bezier => {
            let [x1, y1] = c.handles[at][OUT];
            let [x2, y2] = c.handles[at + 1][IN];
            let s = bezier_parameter(u, x1, 1.0 - x2, c.bezier_steps);
            cubic([v0, v0 + y1, v1 - y2, v1], s)
        }
    }
}

/// One image, form (a): frame `frame` of `frame_rate`, each curve's instant rescaled to whole
/// ticks of its own rate ([`ticks_place`]). One value per curve in `out`; `cursors`, one per curve,
/// read only by the sequential reading.
pub fn ticks_pass<const SEQUENTIAL: bool>(
    c: &Common,
    form: &TickForm,
    frame: i64,
    frame_rate: Rate,
    cursors: &mut [u32],
    out: &mut [f32],
) {
    let k = c.keys;
    let mut unused = 0;
    for (curve, slot) in out.iter_mut().enumerate() {
        let base = curve * k;
        let keys = &form.times[base..base + k];
        let cursor = if SEQUENTIAL {
            &mut cursors[curve]
        } else {
            &mut unused
        };
        let place = ticks_place::<SEQUENTIAL>(keys, form.rates[curve], frame, frame_rate, cursor);
        *slot = value(
            c,
            c.kinds[curve],
            &form.slopes,
            base + place.key,
            place.share,
            place.span,
        );
    }
}

/// A time in seconds, `f32` or `f64`.
pub trait Seconds: Copy + PartialOrd + Sub<Output = Self> + Div<Output = Self> {
    fn as_f32(self) -> f32;
    /// The instant of tick `tick` of `rate` in this type ([`Rate::seconds_f64`]).
    fn of_tick(tick: i64, rate: Rate) -> Self;
}

impl Seconds for f32 {
    #[inline(always)]
    fn as_f32(self) -> f32 {
        self
    }

    fn of_tick(tick: i64, rate: Rate) -> f32 {
        rate.seconds_f32(tick)
    }
}

impl Seconds for f64 {
    #[inline(always)]
    fn as_f32(self) -> f32 {
        self as f32
    }

    fn of_tick(tick: i64, rate: Rate) -> f64 {
        rate.seconds_f64(tick)
    }
}

/// One image, forms (b) and (c): the instant `t` of the image in seconds ([`seconds_place`]).
/// One value per curve in `out`; `cursors`, one per curve, read only by the sequential reading.
pub fn seconds_pass<T: Seconds, const SEQUENTIAL: bool>(
    c: &Common,
    times: &[T],
    slopes: &[[f32; 2]],
    t: T,
    cursors: &mut [u32],
    out: &mut [f32],
) {
    let k = c.keys;
    let mut unused = 0;
    for (curve, slot) in out.iter_mut().enumerate() {
        let base = curve * k;
        let cursor = if SEQUENTIAL {
            &mut cursors[curve]
        } else {
            &mut unused
        };
        let place = seconds_place::<T, SEQUENTIAL>(&times[base..base + k], t, cursor);
        *slot = value(
            c,
            c.kinds[curve],
            slopes,
            base + place.key,
            place.share,
            place.span,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curves::{CaseKind, DrawF32, Shape, TickForm, seconds_f32, seconds_f64};
    use bench_runner::SplitMix64;

    #[test]
    fn a_search_finds_the_keys_around_an_instant() {
        let times = [0i64, 10, 20, 30];
        assert_eq!(search(&times, 0), 0);
        assert_eq!(search(&times, 9), 0);
        assert_eq!(search(&times, 10), 1);
        assert_eq!(search(&times, 29), 2);
        assert_eq!(search(&times, 30), 2);
        assert_eq!(search(&times, 99), 2);
        let mut cursor = 0;
        for (t, i) in [(0, 0), (15, 1), (15, 1), (30, 2), (40, 2), (5, 0), (25, 2)] {
            assert_eq!(cursor_step(&times, t, &mut cursor), i, "{t}");
            assert_eq!(search(&times, t), i, "{t}");
        }
    }

    #[test]
    fn the_kinds_give_their_values_at_the_ends_and_between() {
        let kinds = [Kind::Step];
        let values = [1.0, 3.0];
        let handles = [[[0.3, 0.5], [0.3, 0.5]]; 2];
        let mut c = Common {
            keys: 2,
            kinds: &kinds,
            values: &values,
            handles: &handles,
            bezier_steps: 8,
        };
        let slopes = [[0.0, 0.0]; 2];
        for kind in crate::curves::KINDS {
            assert_eq!(value(&c, kind, &slopes, 0, 0.0, 1.0), 1.0, "{kind:?}");
            assert_eq!(value(&c, kind, &slopes, 0, 1.0, 1.0), 3.0, "{kind:?}");
            assert_eq!(value(&c, kind, &slopes, 0, 7.0, 1.0), 3.0, "{kind:?}");
        }
        assert_eq!(value(&c, Kind::Step, &slopes, 0, 0.5, 1.0), 1.0);
        assert_eq!(value(&c, Kind::Linear, &slopes, 0, 0.25, 1.0), 1.5);
        // Flat slopes: half way, half way.
        assert_eq!(value(&c, Kind::Hermite, &slopes, 0, 0.5, 1.0), 2.0);
        // Symmetric handles: half way in time is half way in value.
        let mid = value(&c, Kind::Bezier, &slopes, 0, 0.5, 1.0);
        assert!((mid - 2.0).abs() < 1e-6, "{mid}");
        c.bezier_steps = 0;
        assert!((value(&c, Kind::Bezier, &slopes, 0, 0.5, 1.0) - 2.0).abs() < 1e-6);
    }

    #[test]
    fn four_newton_steps_find_the_bezier_parameter_on_the_drawn_handles() {
        let (low, high) = crate::curves::HANDLE_SHARE_RANGE;
        let mut rng = SplitMix64::labelled(5, "newton");
        let mut worst = 0.0f32;
        for _ in 0..100_000 {
            let (x1, x2, u) = (
                rng.within((low, high)),
                1.0 - rng.within((low, high)),
                rng.within((0.0, 1.0)),
            );
            let s = bezier_parameter(u, x1, x2, 4);
            worst = worst.max(bezier_residual(u, x1, x2, s));
        }
        assert!(worst < 1e-5, "{worst}");
    }

    /// The three forms evaluate the same curves: the same keys around every image but where a
    /// float lands on the other side of a key, and nearly the same values.
    #[test]
    fn the_forms_agree_and_both_readings_give_the_same_bits() {
        let rate = Rate::parse("24000/1001").unwrap_or(Rate { num: 1, den: 1 });
        let frame_rate = Rate::parse("120").unwrap_or(Rate { num: 1, den: 1 });
        let shape = Shape::draw(500, 10, CaseKind::Mixed, rate, 60, 11);
        let Ok(shape) = shape else { return };
        let ticks = TickForm::of(&shape);
        let (s32, s64) = (seconds_f32(&shape), seconds_f64(&shape));
        let c = Common {
            keys: 10,
            kinds: &shape.kinds,
            values: &shape.values,
            handles: &shape.handles,
            bezier_steps: 4,
        };
        let n = shape.curves();
        let (mut a, mut b, mut d, mut seq) =
            (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]);
        let mut cursors = vec![0u32; n];
        let mut seq_cursors = vec![0u32; n];
        let (mut worst, mut worst32) = (0.0f32, 0.0f32);
        for frame in 0..=7200i64 {
            ticks_pass::<false>(&c, &ticks, frame, frame_rate, &mut cursors, &mut a);
            ticks_pass::<true>(&c, &ticks, frame, frame_rate, &mut seq_cursors, &mut seq);
            assert!(
                a.iter().zip(&seq).all(|(x, y)| x.to_bits() == y.to_bits()),
                "{frame}"
            );
            let t = frame_rate.seconds_f64(frame);
            seconds_pass::<f64, false>(&c, &s64, &shape.slopes, t, &mut cursors, &mut d);
            seconds_pass::<f32, false>(&c, &s32, &shape.slopes, t as f32, &mut cursors, &mut b);
            for curve in 0..n {
                if shape.kinds[curve] != Kind::Step {
                    worst = worst.max((a[curve] - d[curve]).abs());
                    worst32 = worst32.max((a[curve] - b[curve]).abs());
                }
            }
        }
        assert!(worst < 1e-3, "{worst}");
        // The f32 seconds hold the instant to some 4 µs at a minute: a wider bound.
        assert!(worst32 < 1e-2, "{worst32}");
    }
}

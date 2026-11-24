//! The curves of the bench: a rational rate and the exact change of rate of an instant, the data
//! set drawn from a seed, and the three forms of its time: whole ticks of the curve's rate,
//! `f32` seconds and `f64` seconds (README.md, « Jeu de données »).

/// A rate, `num / den` frames per second, reduced; both at least 1. The text form is the one of
/// a document (`scene.md` §3.20): `24000/1001`, or `120` when `den` is 1.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rate {
    pub num: u32,
    pub den: u32,
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Rate {
    /// `num/den` or `num`, both whole numbers of one at least, reduced.
    pub fn parse(text: &str) -> Result<Rate, String> {
        let (num, den) = text.split_once('/').unwrap_or((text, "1"));
        let read = |part: &str| match part.trim().parse::<u32>() {
            Ok(n) if n >= 1 => Ok(n),
            _ => Err(format!(
                "a rate is 'num/den' or 'num', whole numbers of one at least, not '{text}'"
            )),
        };
        let (num, den) = (read(num)?, read(den)?);
        let common = gcd(num, den);
        Ok(Rate {
            num: num / common,
            den: den / common,
        })
    }

    pub fn text(self) -> String {
        if self.den == 1 {
            self.num.to_string()
        } else {
            format!("{}/{}", self.num, self.den)
        }
    }

    /// The last whole tick of a sequence of `seconds`: `floor(seconds × num / den)`; `None` past
    /// an `i64`.
    pub fn last_tick(self, seconds: u64) -> Option<i64> {
        let ticks = u128::from(seconds) * u128::from(self.num) / u128::from(self.den);
        i64::try_from(ticks).ok()
    }

    /// The instant of tick `value` in seconds, the nearest `f64`: `value × den` is exact below
    /// 2^53 (every instant of the bench's settings), then one rounding by the division.
    pub fn seconds_f64(self, value: i64) -> f64 {
        (value as f64 * f64::from(self.den)) / f64::from(self.num)
    }

    /// The same, as an `f32`: the nearest `f32` to that `f64`.
    pub fn seconds_f32(self, value: i64) -> f32 {
        self.seconds_f64(value) as f32
    }
}

/// The instant of tick `value` of `from` in whole ticks of `to`, rounded down, and what is left of
/// a tick: `(ticks, rem, den)`, the instant being `ticks + rem / den` ticks of `to`, with
/// `0 <= rem < den`. Exact: the products in 128 bits, as a rational time is compared and rescaled
/// across rates (`core.md` §3.13, `RationalTime`); `den` is a product of two `u32`, so it and `rem`
/// fit a `u64`. A tick past an `i64` is held at its end.
#[inline(always)]
pub fn rescale_floor(value: i64, from: Rate, to: Rate) -> (i64, u64, u64) {
    let n = i128::from(value) * i128::from(from.den) * i128::from(to.num);
    let d = i128::from(from.num) * i128::from(to.den);
    let mut q = n / d;
    let mut r = n - q * d;
    if r < 0 {
        q -= 1;
        r += d;
    }
    let ticks = i64::try_from(q).unwrap_or(if q < 0 { i64::MIN } else { i64::MAX });
    // 0 <= r < d < 2^64: the conversions drop nothing.
    (ticks, r as u64, d as u64)
}

// The format of an `f64` (IEEE 754 binary64), read by `frame_of_seconds`: part of what an `f64`
// is, not settings.

/// The bits of the fraction.
const F64_FRACTION_BITS: u32 = 52;
/// The mask of the biased exponent, once shifted down.
const F64_EXPONENT_MASK: u64 = 0x7ff;
/// The power of two of the last bit of the fraction: of a subnormal (`2^-1074`), and of a normal
/// number, its biased exponent less this (the bias, 1023, plus the fraction's 52 bits).
const F64_SUBNORMAL_POWER: i32 = -1074;
const F64_NORMAL_POWER_OFFSET: i32 = 1075;
/// The largest left shift of the scaled mantissa (under 2^53 × 2^32 = 2^85) that stays under
/// 2^127; a larger power is a frame past an `i64`.
const LARGEST_LEFT_SHIFT: i32 = 41;
/// The largest right shift of a denominator (under 2^32) that stays under 2^127; past it, the
/// value is under one frame.
const LARGEST_RIGHT_SHIFT: i32 = 94;

/// The frame of `rate` whose span holds `seconds` exactly: `floor(seconds × num / den)`, the
/// float read as the binary fraction it is, without rounding. `None` for a negative, infinite or
/// NaN value, or a frame past an `i64`.
pub fn frame_of_seconds(seconds: f64, rate: Rate) -> Option<i64> {
    if !seconds.is_finite() || seconds < 0.0 {
        return None;
    }
    if seconds == 0.0 {
        return Some(0);
    }
    let bits = seconds.to_bits();
    let exponent = ((bits >> F64_FRACTION_BITS) & F64_EXPONENT_MASK) as i32;
    let fraction = bits & ((1 << F64_FRACTION_BITS) - 1);
    // seconds = mantissa × 2^power, exactly.
    let (mantissa, power) = if exponent == 0 {
        (fraction, F64_SUBNORMAL_POWER)
    } else {
        (
            fraction | (1 << F64_FRACTION_BITS),
            exponent - F64_NORMAL_POWER_OFFSET,
        )
    };
    let scaled = i128::from(mantissa) * i128::from(rate.num);
    let den = i128::from(rate.den);
    let frame = if power >= 0 {
        if power > LARGEST_LEFT_SHIFT {
            return None;
        }
        (scaled << power) / den
    } else {
        let shift = -power;
        if shift > LARGEST_RIGHT_SHIFT {
            0
        } else {
            scaled / (den << shift)
        }
    };
    i64::try_from(frame).ok()
}

// The constants of the generator, named once: those of SplitMix64 (Steele, Lea and Flood, 2014:
// its step, the golden ratio's 64 bits, and the multipliers and shifts of its mixing), and the
// prime of FNV-1a (64 bits) that folds a label into the seed. Part of the generator, not
// settings.

/// SplitMix64's step, also the mask of a seed.
const SPLITMIX_STEP: u64 = 0x9E37_79B9_7F4A_7C15;
/// SplitMix64's mixing: shift, multiply, shift, multiply, shift.
const SPLITMIX_MIX: [(u32, u64); 2] = [(30, 0xBF58_476D_1CE4_E5B9), (27, 0x94D0_49BB_1331_11EB)];
const SPLITMIX_LAST_SHIFT: u32 = 31;
/// The 64-bit prime of FNV-1a.
const FNV_PRIME: u64 = 0x0100_0000_01B3;

/// A small, fast generator (SplitMix64), seeded from a seed and a label so that each use draws
/// its own sequence.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64, label: &str) -> Self {
        let mut state = seed ^ SPLITMIX_STEP;
        for byte in label.bytes() {
            state = (state ^ u64::from(byte)).wrapping_mul(FNV_PRIME);
        }
        Rng(state)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(SPLITMIX_STEP);
        let mut z = self.0;
        for (shift, multiplier) in SPLITMIX_MIX {
            z = (z ^ (z >> shift)).wrapping_mul(multiplier);
        }
        z ^ (z >> SPLITMIX_LAST_SHIFT)
    }

    /// A whole number in `0..n`, `n` at least 1 (the small bias of a remainder does not matter
    /// to a data set).
    pub fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n
    }

    /// A number in `[low, high)`, from the [`F32_SIGNIFICANT_BITS`] top bits: every `f32` step of
    /// `[0, 1)` is as likely.
    pub fn within(&mut self, (low, high): (f32, f32)) -> f32 {
        let top = self.next_u64() >> (u64::BITS - F32_SIGNIFICANT_BITS);
        let unit = top as f32 / (1u32 << F32_SIGNIFICANT_BITS) as f32;
        low + (high - low) * unit
    }
}

/// The significant bits of an `f32` (IEEE 754 binary32, its 23 bits of fraction and the hidden
/// one): a whole number below 2 to this power is exact in an `f32`. Part of the format.
const F32_SIGNIFICANT_BITS: u32 = 24;

/// The kinds of curve P1 knows and evaluates (`scene.md` §3.20); `event` has no value between
/// its keys and is not evaluated here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Step,
    Linear,
    Hermite,
    Bezier,
}

pub const KINDS: [Kind; 4] = [Kind::Step, Kind::Linear, Kind::Hermite, Kind::Bezier];

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Step => "step",
            Kind::Linear => "linear",
            Kind::Hermite => "hermite",
            Kind::Bezier => "bezier",
        }
    }
}

/// The kind of every curve of a case: one, or each curve's drawn among the four (`mixed`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaseKind {
    One(Kind),
    Mixed,
}

/// The name of the mixed case.
pub const MIXED: &str = "mixed";

impl CaseKind {
    pub fn parse(name: &str) -> Result<CaseKind, String> {
        if name == MIXED {
            return Ok(CaseKind::Mixed);
        }
        KINDS
            .iter()
            .find(|k| k.name() == name)
            .map(|k| CaseKind::One(*k))
            .ok_or_else(|| format!("unknown kind '{name}'"))
    }

    pub fn name(self) -> &'static str {
        match self {
            CaseKind::One(kind) => kind.name(),
            CaseKind::Mixed => MIXED,
        }
    }
}

// The ranges of the drawn numbers, which describe the data set (README.md, « Jeu de données »):
// none changes what the forms of the time compare, which is where a key falls and the share of
// its span. The values and the slopes set the scale of the values evaluated, hence of the
// published `largest_difference_on_the_same_keys`: the result writes them (`data_ranges`), so
// that it is read against them.

/// The value of a key.
const VALUE_RANGE: (f32, f32) = (-1.0, 1.0);
/// The slope of a Hermite key, in value per second.
const SLOPE_RANGE: (f32, f32) = (-2.0, 2.0);
/// The time of a Bézier handle, as a share of the span of its keys: inside the span, so that the
/// time of the curve only grows (and the parameter of an instant is one), and away from its ends,
/// so that the solve of that parameter never meets a flat slope.
pub const HANDLE_SHARE_RANGE: (f32, f32) = (0.1, 0.5);
/// The value of a Bézier handle, from the value of its key.
const HANDLE_VALUE_RANGE: (f32, f32) = (-0.5, 0.5);

/// The ranges of the data set, as a result writes them: the scale of the values the evaluation
/// gives, which `largest_difference_on_the_same_keys` is read against.
pub fn data_ranges() -> serde_json::Value {
    // Each bound by its shortest text, as the README writes it (`0.1`, not the f64 of the f32,
    // 0.10000000149011612).
    let shown = |(low, high): (f32, f32)| {
        let text = |v: f32| v.to_string().parse::<f64>().unwrap_or(f64::from(v));
        [text(low), text(high)]
    };
    serde_json::json!({
        "value": shown(VALUE_RANGE),
        "slope_per_second": shown(SLOPE_RANGE),
        "handle_share": shown(HANDLE_SHARE_RANGE),
        "handle_value": shown(HANDLE_VALUE_RANGE),
    })
}

/// Of the two slopes and the two handles of a key, the one before the key and the one after.
pub const IN: usize = 0;
pub const OUT: usize = 1;

/// The curves of a case, as every form shares them; key `i` of curve `c` is at `c × keys + i`.
pub struct Shape {
    pub keys: usize,
    pub rate: Rate,
    pub kinds: Vec<Kind>,
    /// The time of each key in whole ticks of `rate`: the first at 0, the last at the end of the
    /// sequence, the others drawn between, all different, in order.
    pub ticks: Vec<i64>,
    pub values: Vec<f32>,
    /// The slopes of each key, in and out, in value per second.
    pub slopes: Vec<[f32; 2]>,
    /// The handles of each key, in and out: the share of the span (time), then the value from
    /// the key's.
    pub handles: Vec<[[f32; 2]; 2]>,
}

impl Shape {
    /// `curves` curves of `keys` keys at `rate` over `seconds`, drawn from `seed`.
    pub fn draw(
        curves: usize,
        keys: usize,
        kind: CaseKind,
        rate: Rate,
        seconds: u64,
        seed: u64,
    ) -> Result<Shape, String> {
        if keys < 2 {
            return Err(format!("a curve needs two keys at least, not {keys}"));
        }
        let last = rate
            .last_tick(seconds)
            .ok_or_else(|| format!("{seconds} s at {} pass an i64 of ticks", rate.text()))?;
        // The keys between the first and the last are drawn among the ticks between.
        let between = keys - 2;
        let room = u64::try_from(last - 1).unwrap_or(0);
        if (between as u64) > room {
            return Err(format!(
                "{keys} different ticks do not fit {seconds} s at {} (last tick {last})",
                rate.text()
            ));
        }
        let label = format!("shape {} {} {seconds}", kind.name(), rate.text());
        let mut rng = Rng::new(seed, &label);
        let total = curves * keys;
        let mut shape = Shape {
            keys,
            rate,
            kinds: Vec::with_capacity(curves),
            ticks: Vec::with_capacity(total),
            values: Vec::with_capacity(total),
            slopes: Vec::with_capacity(total),
            handles: Vec::with_capacity(total),
        };
        let mut drawn: Vec<u64> = Vec::with_capacity(between);
        for _ in 0..curves {
            shape.kinds.push(match kind {
                CaseKind::One(k) => k,
                CaseKind::Mixed => KINDS[rng.below(KINDS.len() as u64) as usize],
            });
            // Floyd's draw of `between` different numbers of `0..room`, each set as likely.
            drawn.clear();
            for j in (room - between as u64)..room {
                let t = rng.below(j + 1);
                drawn.push(if drawn.contains(&t) { j } else { t });
            }
            drawn.sort_unstable();
            shape.ticks.push(0);
            // Ticks 1 to last - 1: below an i64.
            shape.ticks.extend(drawn.iter().map(|t| *t as i64 + 1));
            shape.ticks.push(last);
            for _ in 0..keys {
                shape.values.push(rng.within(VALUE_RANGE));
                shape
                    .slopes
                    .push([rng.within(SLOPE_RANGE), rng.within(SLOPE_RANGE)]);
                shape.handles.push([
                    [
                        rng.within(HANDLE_SHARE_RANGE),
                        rng.within(HANDLE_VALUE_RANGE),
                    ],
                    [
                        rng.within(HANDLE_SHARE_RANGE),
                        rng.within(HANDLE_VALUE_RANGE),
                    ],
                ]);
            }
        }
        Ok(shape)
    }

    pub fn curves(&self) -> usize {
        self.kinds.len()
    }

    /// The last tick of the sequence: the time of every curve's last key.
    pub fn last_tick(&self) -> i64 {
        self.ticks.get(self.keys - 1).copied().unwrap_or(0)
    }
}

/// Form (a): the time of each key in whole ticks of its curve's rate, written beside each curve
/// as a document writes it; the slopes of Hermite keys in value per tick.
pub struct TickForm {
    pub rates: Vec<Rate>,
    pub times: Vec<i64>,
    pub slopes: Vec<[f32; 2]>,
}

impl TickForm {
    pub fn of(shape: &Shape) -> TickForm {
        let per_tick = f64::from(shape.rate.den) / f64::from(shape.rate.num);
        TickForm {
            rates: vec![shape.rate; shape.curves()],
            times: shape.ticks.clone(),
            slopes: shape
                .slopes
                .iter()
                .map(|s| s.map(|v| (f64::from(v) * per_tick) as f32))
                .collect(),
        }
    }
}

/// Forms (b) and (c): the time of each key in seconds, the nearest `f32` or `f64`; the slopes of
/// Hermite keys stay in value per second ([`Shape::slopes`]).
pub fn seconds_f32(shape: &Shape) -> Vec<f32> {
    shape
        .ticks
        .iter()
        .map(|t| shape.rate.seconds_f32(*t))
        .collect()
}

pub fn seconds_f64(shape: &Shape) -> Vec<f64> {
    shape
        .ticks
        .iter()
        .map(|t| shape.rate.seconds_f64(*t))
        .collect()
}

/// The curves of a case in the three forms of their time, as both parts evaluate, write and
/// check them.
pub struct Forms {
    pub shape: Shape,
    pub ticks: TickForm,
    pub s32: Vec<f32>,
    pub s64: Vec<f64>,
}

impl Forms {
    pub fn of(shape: Shape) -> Forms {
        Forms {
            ticks: TickForm::of(&shape),
            s32: seconds_f32(&shape),
            s64: seconds_f64(&shape),
            shape,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rate(text: &str) -> Rate {
        Rate::parse(text).unwrap_or(Rate { num: 1, den: 1 })
    }

    #[test]
    fn the_ranges_are_written_as_the_readme_writes_them() {
        let ranges = data_ranges();
        assert_eq!(ranges["handle_share"], serde_json::json!([0.1, 0.5]));
        assert_eq!(ranges["value"], serde_json::json!([-1.0, 1.0]));
    }

    #[test]
    fn rates_are_read_reduced_and_written_back() {
        assert_eq!(
            rate("24000/1001"),
            Rate {
                num: 24000,
                den: 1001
            }
        );
        assert_eq!(rate("120"), Rate { num: 120, den: 1 });
        assert_eq!(rate("240/2"), Rate { num: 120, den: 1 });
        assert_eq!(rate("24000/1001").text(), "24000/1001");
        assert_eq!(rate("120/1").text(), "120");
        assert!(Rate::parse("0").is_err());
        assert!(Rate::parse("23.976").is_err());
        assert!(Rate::parse("24/0").is_err());
    }

    #[test]
    fn a_rescale_is_exact_and_rounds_down() {
        let (film, game) = (rate("24000/1001"), rate("120"));
        // Frame 120 at 120 is one second: 2 880 000 / 120 120 ticks of 24000/1001, 23 and
        // 117 240 / 120 120.
        assert_eq!(rescale_floor(120, game, film), (23, 117_240, 120_120));
        // 24 000 ticks of the film are 1001 s: 120 120 frames at 120, exactly.
        assert_eq!(rescale_floor(24_000, film, game), (120_120, 0, 24_000));
        assert_eq!(rescale_floor(7, game, game), (7, 0, 120));
        // Below zero, down still.
        assert_eq!(rescale_floor(-1, game, rate("60")), (-1, 60, 120));
        let (t, rem, den) = rescale_floor(-1, game, rate("60"));
        assert!(rem < den && t < 0);
    }

    #[test]
    fn the_frame_of_a_float_is_read_exactly() {
        let game = rate("120");
        assert_eq!(frame_of_seconds(0.0, game), Some(0));
        assert_eq!(frame_of_seconds(1.0, game), Some(120));
        // The nearest f64 to 1/120 lies below it: frame 0, not 1.
        let near = 1.0f64 / 120.0;
        let exact_frame = frame_of_seconds(near, game);
        assert_eq!(exact_frame, Some(0));
        assert_eq!(frame_of_seconds(0.5, game), Some(60));
        assert_eq!(frame_of_seconds(f64::MIN_POSITIVE / 4.0, game), Some(0));
        assert_eq!(frame_of_seconds(-1.0, game), None);
        assert_eq!(frame_of_seconds(f64::NAN, game), None);
        assert_eq!(frame_of_seconds(1e30, game), None);
        // Against a slow exact count: frames of a float drawn below a day.
        let mut rng = Rng::new(1, "frames");
        for _ in 0..1000 {
            let s = f64::from(rng.within((0.0, 86_400.0)));
            let film = rate("24000/1001");
            let frame = frame_of_seconds(s, film).unwrap_or(-1);
            // frame ≤ s × num / den < frame + 1, checked in f64 with a margin far under one frame.
            let at = s * 24_000.0 / 1001.0;
            assert!((at - frame as f64) >= -1e-6 && (at - frame as f64) < 1.0 + 1e-6);
        }
    }

    #[test]
    fn a_shape_has_its_keys_in_order_from_zero_to_the_end() {
        let film = rate("24000/1001");
        let shape = Shape::draw(50, 10, CaseKind::Mixed, film, 60, 7);
        assert!(shape.is_ok());
        let Ok(shape) = shape else { return };
        assert_eq!(shape.last_tick(), 1438);
        for curve in shape.ticks.chunks(10) {
            assert_eq!(curve[0], 0);
            assert_eq!(curve[9], 1438);
            assert!(curve.windows(2).all(|w| w[0] < w[1]), "{curve:?}");
        }
        assert!(shape.kinds.iter().any(|k| *k != shape.kinds[0]));
        // As many keys as ticks: the draw fills a sequence with no tick to spare.
        let full = Shape::draw(3, 4, CaseKind::One(Kind::Linear), rate("3"), 1, 1);
        assert!(full.is_ok_and(|s| s.ticks == [0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3]));
        assert!(Shape::draw(1, 5, CaseKind::Mixed, rate("3"), 1, 1).is_err());
    }

    #[test]
    fn the_forms_hold_the_same_instants() {
        let shape = Shape::draw(20, 10, CaseKind::Mixed, rate("24000/1001"), 3600, 3);
        let Ok(shape) = shape else { return };
        let ticks = TickForm::of(&shape);
        let (s32, s64) = (seconds_f32(&shape), seconds_f64(&shape));
        for k in 0..shape.ticks.len() {
            let exact = shape.ticks[k] as f64 * 1001.0 / 24_000.0;
            assert!((s64[k] - exact).abs() <= exact * f64::EPSILON);
            assert_eq!(s32[k], s64[k] as f32);
            let per_tick = shape.slopes[k][OUT] * 1001.0 / 24_000.0;
            assert!((ticks.slopes[k][OUT] - per_tick).abs() <= per_tick.abs() * 1e-6);
        }
    }
}

//! The formulas the bench times and checks, written from the sentences of the design
//! (`core.md` §3.13) and of the demand (`docs/plan/P1-bancs-preparatoires/core.md`, « Banc neuf
//! — `bench/prep-temps-rationnel/` »): the instant of the image or step `k`, and the image that
//! holds an instant, for a rate of `num / den` images per second. The shortest reference loops
//! (`reference_*`), the same for every part; never the code of an engine crate.
//!
//! The 64-bit forms wrap past `u64::MAX` in the release build (no overflow checks): the parts
//! that call them check, before anything is timed or counted, that their indices keep every
//! product under it (`cost.rs`).

/// Nanoseconds in a second: the one conversion of seconds to nanoseconds of the timed program.
pub const NS_PER_SECOND: u64 = 1_000_000_000;

/// A rate of `num / den` images or steps per second, reduced (the command reduces it), `num`
/// and `den` at least 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate {
    /// Images in `den` seconds.
    pub num: u32,
    /// Seconds in which `num` images pass.
    pub den: u32,
}

impl Rate {
    /// The written form of the design: `120` when `den = 1`, `24000/1001` otherwise.
    pub fn text(self) -> String {
        if self.den == 1 {
            self.num.to_string()
        } else {
            format!("{}/{}", self.num, self.den)
        }
    }
}

/// The index of the first image of the day after `day_seconds`: the least `k` whose instant is
/// `day_seconds` or later, `⌈day_seconds × num / den⌉`. Where the parts end a day (T1, T2).
pub fn first_of_next_day(day_seconds: u64, rate: Rate) -> u128 {
    (u128::from(day_seconds) * u128::from(rate.num)).div_ceil(u128::from(rate.den))
}

/// `⌊k × 10⁹ / rate⌋` in 64 bits: the formula the designs had before DEC-181, for a whole rate
/// (`den = 1`; `num` is the rate).
pub fn reference_integer(k: u64, rate: Rate) -> u64 {
    k * NS_PER_SECOND / u64::from(rate.num)
}

/// `⌊k × 10⁹ × den / num⌋` in 128 bits: the rational rate of the design (`core.md` §3.13). Under
/// 2¹²⁶ for every `k` under 2⁶⁴: no overflow; the quotient fits in 64 bits as long as the
/// instant is under 2⁶⁴ ns, which the parts check for their indices.
pub fn reference_rational(k: u64, rate: Rate) -> u64 {
    (u128::from(k) * u128::from(NS_PER_SECOND) * u128::from(rate.den) / u128::from(rate.num)) as u64
}

/// [`reference_rational`], with a branch that takes [`reference_integer`] when `den = 1`: the
/// path the design keeps as its fallback (`core.md` §12).
pub fn reference_rational_den1(k: u64, rate: Rate) -> u64 {
    if rate.den == 1 {
        reference_integer(k, rate)
    } else {
        reference_rational(k, rate)
    }
}

/// `⌊ns × rate / 10⁹⌋` in 64 bits: the image that holds the instant `ns` at a whole rate, the
/// inverse of [`reference_integer`].
pub fn reference_integer_inverse(ns: u64, rate: Rate) -> u64 {
    ns * u64::from(rate.num) / NS_PER_SECOND
}

/// `⌊ns × num / (10⁹ × den)⌋` in 128 bits: the image that holds the instant `ns`, the inverse
/// the design writes (`core.md` §3.13).
pub fn reference_rational_inverse(ns: u64, rate: Rate) -> u64 {
    (u128::from(ns) * u128::from(rate.num) / (u128::from(NS_PER_SECOND) * u128::from(rate.den)))
        as u64
}

/// [`reference_rational_inverse`], with the branch of [`reference_rational_den1`].
pub fn reference_rational_den1_inverse(ns: u64, rate: Rate) -> u64 {
    if rate.den == 1 {
        reference_integer_inverse(ns, rate)
    } else {
        reference_rational_inverse(ns, rate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NTSC: Rate = Rate {
        num: 30000,
        den: 1001,
    };
    const GAME: Rate = Rate { num: 120, den: 1 };

    #[test]
    fn the_forms_agree_where_both_are_defined() {
        for k in [0, 1, 2, 119, 120, 121, 10_368_000] {
            assert_eq!(reference_integer(k, GAME), reference_rational(k, GAME));
            assert_eq!(
                reference_rational_den1(k, GAME),
                reference_rational(k, GAME)
            );
            assert_eq!(
                reference_rational_den1(k, NTSC),
                reference_rational(k, NTSC)
            );
        }
        for ns in [0, 1, 8_333_333, 8_333_334, 86_400 * NS_PER_SECOND] {
            assert_eq!(
                reference_integer_inverse(ns, GAME),
                reference_rational_inverse(ns, GAME)
            );
            assert_eq!(
                reference_rational_den1_inverse(ns, NTSC),
                reference_rational_inverse(ns, NTSC)
            );
        }
    }

    #[test]
    fn the_rational_instant_is_the_floor_of_the_fraction() {
        // 1001/30000 s = 33 366 666.67 ns.
        assert_eq!(reference_rational(1, NTSC), 33_366_666);
        assert_eq!(reference_rational(3, NTSC), 100_100_000);
        // One hour of images at 30000/1001 lasts 3603.6 s.
        assert_eq!(reference_rational(108_000, NTSC), 3_603_600_000_000);
        assert_eq!(reference_rational_inverse(3_603_600_000_000, NTSC), 108_000);
        assert_eq!(Rate { num: 120, den: 1 }.text(), "120");
        assert_eq!(NTSC.text(), "30000/1001");
    }
}

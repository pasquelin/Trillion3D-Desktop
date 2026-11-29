//! The rational rate of film and video, and instants counted in images of a rate.

use core::cmp::Ordering;
use core::fmt;
use core::num::NonZeroU32;
use core::sync::atomic::{AtomicU64, Ordering as Order};

use crate::error::BaseError;
use crate::text::{
    DECIMAL_BASE, LeadingZeros, decimal_digits, parse_digits_wide, read_number, write_ascii,
    write_unsigned_decimal,
};
use crate::time::NS_PER_SECOND_SIGNED;
use crate::units::NS_PER_SECOND;

/// Fixed (format): the longest text of a rate, `4294967295/4294967295`: two terms of 32
/// bits and their slash.
pub const RATE_TEXT_BYTES: usize = 2 * decimal_digits(u32::MAX as u64) + 1;

/// Fixed (format): the form named by `base.text_invalid` when a rate cannot be read.
const RATE_TEXT_FORM: &str =
    "a rate: a whole number (`120`) or a fraction (`24000/1001`), in canonical decimal";

/// Fixed (standard): the numerator factor of the video rates that run a thousandth slower
/// than a whole rate, `whole × 1000 / 1001` (`30000/1001` for 29.97). A decimal rate is
/// turned into its exact fraction by it for a hint, and a time code counts `whole` images
/// per second at such a rate.
pub(crate) const VIDEO_RATE_FACTOR: u32 = 1000;

/// Fixed (standard): the denominator of the same family of video rates.
pub(crate) const VIDEO_RATE_DENOMINATOR: u32 = 1001;

/// A rational rate: `num / den` images or steps per second (`24000/1001`, `120/1`).
/// Always stored reduced, so two equal rates have the same form. Its period is at least
/// one nanosecond: two images never share an instant.
///
/// Text form: `120` when `den = 1`, otherwise `24000/1001`. A decimal (`29.97`) is
/// refused with `base.rate_decimal` and the exact fraction as a hint: guessing the
/// fraction would be a silent correction.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Rate {
    num: u32,
    den: NonZeroU32,
}

/// The greatest common divisor, written once and made for each width: `u32` for
/// `Rate::new`, whose terms are 32 bits, and `u128` for the long decimals of a hint only.
macro_rules! greatest_common_divisor {
    ($name:ident, $ty:ty) => {
        /// The greatest common divisor of two numbers, not both zero.
        const fn $name(mut a: $ty, mut b: $ty) -> $ty {
            while b != 0 {
                let rest = a % b;
                a = b;
                b = rest;
            }
            a
        }
    };
}

greatest_common_divisor!(greatest_common_divisor, u32);
greatest_common_divisor!(greatest_common_divisor_wide, u128);

/// `num / den` reduced by their greatest common divisor; `num` and `den` not both zero,
/// since `den` is not.
const fn reduced(num: u32, den: NonZeroU32) -> (u32, NonZeroU32) {
    let divisor = greatest_common_divisor(num, den.get());
    // `divisor` is at least one and divides `den`, so `den / divisor` equals
    // `(den − 1) / divisor + 1`: at least one, without a test that could fail.
    (
        num / divisor,
        NonZeroU32::MIN.saturating_add((den.get() - 1) / divisor),
    )
}

/// `num / den` reduced by their greatest common divisor; `num` and `den` not both zero.
/// `None` when a reduced term passes 32 bits, or `den` is zero.
fn reduced_wide(num: u128, den: u128) -> Option<(u32, NonZeroU32)> {
    let divisor = greatest_common_divisor_wide(num, den);
    Some((
        u32::try_from(num / divisor).ok()?,
        NonZeroU32::new(u32::try_from(den / divisor).ok()?)?,
    ))
}

impl Rate {
    /// Fixed (structure): the most images per second of a whole rate, one per nanosecond,
    /// so that two images never share an instant. 10⁹ fits 32 bits: the assertion makes the
    /// cast exact, at compile time.
    pub const WHOLE_MAX: u32 = {
        assert!(NS_PER_SECOND <= u32::MAX as u64);
        NS_PER_SECOND as u32
    };

    /// The rate `num / den`, reduced. Zero (`num` or `den`) is refused with
    /// `base.rate_zero`; a period under one nanosecond (`num > 10⁹ × den`) with
    /// `base.rate_period_under_ns`. Constant: a description of a type writes a rate.
    pub const fn new(num: u32, den: u32) -> Result<Self, BaseError> {
        let Some(den) = NonZeroU32::new(den) else {
            return Err(BaseError::RateZero);
        };
        if num == 0 {
            return Err(BaseError::RateZero);
        }
        let (num, den) = reduced(num, den);
        // Widening casts: exact.
        if num as u64 > NS_PER_SECOND * den.get() as u64 {
            return Err(BaseError::RatePeriodUnderNs);
        }
        Ok(Self { num, den })
    }

    /// The rate `num / den`, reduced, in a constant: a fixed format of a time code
    /// (`24000/1001`) in a description of a type.
    ///
    /// # Panics
    ///
    /// When `Rate::new` refuses the rate. In a constant, that panic is a compile error.
    pub const fn new_const(num: u32, den: u32) -> Self {
        match Self::new(num, den) {
            Ok(rate) => rate,
            Err(_) => panic!("a rate is above zero, with a period of one nanosecond or more"),
        }
    }

    /// A whole rate, `hz` per second: the integer path, at the cost of a whole rate.
    ///
    /// # Panics
    ///
    /// When `hz` is zero or above `WHOLE_MAX`, 10⁹ (a period under one nanosecond). In a
    /// constant, that panic is a compile error.
    pub const fn whole(hz: u32) -> Self {
        assert!(hz != 0, "a rate is at least one image per second");
        assert!(
            hz <= Self::WHOLE_MAX,
            "a rate above `Rate::WHOLE_MAX` per second has a period under one nanosecond"
        );
        Self {
            num: hz,
            den: NonZeroU32::MIN,
        }
    }

    /// The numerator, reduced.
    #[inline]
    pub const fn num(self) -> u32 {
        self.num
    }

    /// The denominator, reduced.
    #[inline]
    pub const fn den(self) -> u32 {
        self.den.get()
    }

    /// The rate in one word: its numerator in the high half, its denominator in the low; never
    /// `NO_RATE_BITS`, since neither term is zero. What `AtomicRate` keeps of a rate.
    #[inline]
    fn to_bits(self) -> u64 {
        (u64::from(self.num) << u32::BITS) | u64::from(self.den.get())
    }

    /// The rate of a word `to_bits` gave, read back as it is: neither reduced nor checked again,
    /// since the rate that gave it was. `None` for a word with a zero term, which no rate gives.
    #[inline]
    fn from_bits(bits: u64) -> Option<Self> {
        let num = u32::try_from(bits >> u32::BITS).ok()?;
        let den = NonZeroU32::new(u32::try_from(bits & u64::from(u32::MAX)).ok()?)?;
        (num != 0).then_some(Self { num, den })
    }

    /// Whether the rate is a whole number per second.
    #[inline]
    pub const fn is_whole(self) -> bool {
        self.den.get() == 1
    }

    /// The instant of image or step `index`, in nanoseconds: `⌊index × 10⁹ × den / num⌋`,
    /// exact, computed from `index` and never by a sum, so it never drifts. Below 2¹²⁶,
    /// since `index < 2⁶⁴`, `10⁹ < 2³⁰` and `den < 2³²`.
    #[inline]
    pub fn instant_ns(self, index: u64) -> u128 {
        let num = u64::from(self.num);
        // A whole rate whose product fits 64 bits divides in 64 bits: one instruction,
        // where a 128-bit division is a call to a library routine.
        if self.den.get() == 1
            && let Some(product) = index.checked_mul(NS_PER_SECOND)
        {
            return u128::from(product / num);
        }
        // Below 2⁶²: 10⁹ × (2³² − 1).
        let scale = NS_PER_SECOND * u64::from(self.den.get());
        u128::from(index) * u128::from(scale) / u128::from(num)
    }

    /// The image or step that contains instant `ns`: the last one that starts at or
    /// before it, `⌊((ns + 1) × num − 1) / (10⁹ × den)⌋`, exact. For every image `k`,
    /// `index_at_ns(instant_ns(k)) = k` and `index_at_ns(instant_ns(k + 1) − 1) = k`:
    /// none is lost or doubled.
    ///
    /// Why: with `D = 10⁹ × den`, `⌊k × D / num⌋ ≤ ns` ⟺ `k × D / num < ns + 1` ⟺
    /// `k × D ≤ (ns + 1) × num − 1` (whole numbers) ⟺ `k ≤ ⌊((ns + 1) × num − 1) / D⌋`.
    #[inline]
    pub fn index_at_ns(self, ns: u64) -> u64 {
        let num = u64::from(self.num);
        // The whole-rate path in 64 bits, as for `instant_ns`. The product
        // is at least 1, since `ns + 1 ≥ 1` and `num ≥ 1`.
        if self.den.get() == 1
            && let Some(product) = ns.checked_add(1).and_then(|next| next.checked_mul(num))
        {
            return (product - 1) / NS_PER_SECOND;
        }
        // Below 2⁹⁶: `ns + 1 ≤ 2⁶⁴` and `num < 2³²`.
        let scale = u128::from(NS_PER_SECOND * u64::from(self.den.get()));
        let index = (u128::from(ns) + 1) * u128::from(num) - 1;
        // The index is at most `ns`, since the period is at least one nanosecond
        // (`num ≤ D`): it always fits 64 bits, and the bound below is never reached.
        u64::try_from(index / scale).unwrap_or(u64::MAX)
    }

    /// Writes the text form at the start of `out`; returns its length in bytes.
    pub fn write_text(self, out: &mut [u8; RATE_TEXT_BYTES]) -> usize {
        let mut len = write_unsigned_decimal(u64::from(self.num), out);
        if self.den.get() != 1 {
            out[len] = b'/';
            len += 1;
            len += write_unsigned_decimal(u64::from(self.den.get()), &mut out[len..]);
        }
        len
    }

    /// Reads the text form: `120` or `24000/1001`, in canonical decimal; a fraction that
    /// is not reduced (`48/2`) reads as its reduced form (`24`). A decimal (digits, a point,
    /// digits, either side possibly empty) is refused with `base.rate_decimal`, and the
    /// exact fraction as a hint when there is one; any other text with a point is
    /// unreadable.
    pub fn parse(text: &str) -> Result<Self, BaseError> {
        let invalid = BaseError::TextInvalid {
            expected: RATE_TEXT_FORM,
        };
        if let Some((whole, fraction)) = text.split_once('.') {
            let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
            if !digits(whole) || !digits(fraction) || whole.len() + fraction.len() == 0 {
                return Err(invalid);
            }
            return Err(BaseError::RateDecimal {
                hint: decimal_hint(whole, fraction),
            });
        }
        let read = |part: &str| read_number::<u32>(part.as_bytes(), LeadingZeros::Refused);
        let (num, den) = match text.split_once('/') {
            Some((num, den)) => (read(num).ok_or(invalid)?, read(den).ok_or(invalid)?),
            None => (read(text).ok_or(invalid)?, 1),
        };
        Self::new(num, den)
    }
}

/// Fixed (structure): the word of an `AtomicRate` that holds no rate, a word with no term,
/// which no rate gives.
const NO_RATE_BITS: u64 = 0;

/// A rate in one atomic word, written by one thread and read by others without a lock. Only a
/// rate enters it, reduced and of a period of one nanosecond at least, so that it is read back
/// as it is, neither reduced nor checked again. It holds no rate until one is stored.
#[derive(Debug)]
pub struct AtomicRate {
    bits: AtomicU64,
}

impl AtomicRate {
    /// A word that holds no rate.
    pub const fn empty() -> Self {
        Self {
            bits: AtomicU64::new(NO_RATE_BITS),
        }
    }

    /// It holds `rate` now.
    #[inline]
    pub fn store(&self, rate: Rate) {
        self.bits.store(rate.to_bits(), Order::Release);
    }

    /// It holds no rate now.
    #[inline]
    pub fn clear(&self) {
        self.bits.store(NO_RATE_BITS, Order::Release);
    }

    /// The rate it holds, if it holds one: one read.
    #[inline]
    pub fn load(&self) -> Option<Rate> {
        Rate::from_bits(self.bits.load(Order::Acquire))
    }

    /// Whether it holds `rate`: one plain read compared with the word of `rate`, for the
    /// thread that writes it (it orders no other read).
    #[inline]
    pub fn holds(&self, rate: Rate) -> bool {
        self.bits.load(Order::Relaxed) == rate.to_bits()
    }

    /// Whether it holds no rate: one plain read, for the thread that writes it (it orders no
    /// other read).
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.bits.load(Order::Relaxed) == NO_RATE_BITS
    }
}

impl fmt::Display for Rate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = [0u8; RATE_TEXT_BYTES];
        let len = self.write_text(&mut out);
        write_ascii(&out[..len], f)
    }
}

/// `⌊a / b + 1/2⌋`, for `b > 0`: the quotient, plus one when the rest `r` is at least half
/// of `b`, `r ≥ b − r`. Never past 128 bits: for `b = 1` the rest is zero, and for `b ≥ 2`
/// the quotient is at most half of `u128::MAX`.
fn rounded_quotient(a: u128, b: u128) -> u128 {
    let (quotient, rest) = (a / b, a % b);
    quotient + u128::from(rest >= b - rest)
}

/// The exact rate to write instead of the decimal `whole.fraction`, given as a hint (an
/// empty side reads as 0): the whole rate when the decimal is whole (`30.0`); the video
/// rate `whole × 1000 / 1001` that the decimal writes rounded at its own precision
/// (`29.97`, `23.976`, `29.97002997002997`); otherwise the exact fraction of the decimal,
/// reduced (`12.5` gives `25/2`). `None` when the decimal is zero, when no valid rate fits,
/// or when it is too long for the computation. Every operation is checked: one that would
/// pass 128 bits fails only its own try, so a video rate past 128 bits leaves the exact
/// fraction its chance, while a decimal too long to read gives no hint.
fn decimal_hint(whole: &str, fraction: &str) -> Option<Rate> {
    let read = |part: &str| {
        if part.is_empty() {
            Some(0)
        } else {
            parse_digits_wide(part.as_bytes())
        }
    };
    let scale = u128::from(DECIMAL_BASE).checked_pow(u32::try_from(fraction.len()).ok()?)?;
    // The decimal is `scaled / scale`.
    let scaled = read(whole)?
        .checked_mul(scale)?
        .checked_add(read(fraction)?)?;
    if scaled == 0 {
        return None;
    }
    if scaled.is_multiple_of(scale) {
        return Rate::new(u32::try_from(scaled / scale).ok()?, 1).ok();
    }
    if let Some(rate) = video_hint(scaled, scale) {
        return Some(rate);
    }
    let (num, den) = reduced_wide(scaled, scale)?;
    Rate::new(num, den.get()).ok()
}

/// The video rate `whole × 1000 / 1001` that the decimal `scaled / scale` writes rounded at
/// its own precision; `None` when there is none, or when the check passes 128 bits.
fn video_hint(scaled: u128, scale: u128) -> Option<Rate> {
    let (factor, denominator) = (
        u128::from(VIDEO_RATE_FACTOR),
        u128::from(VIDEO_RATE_DENOMINATOR),
    );
    let video_whole =
        rounded_quotient(scaled.checked_mul(denominator)?, factor.checked_mul(scale)?);
    let video_num = video_whole.checked_mul(factor)?;
    if video_whole == 0 || rounded_quotient(video_num.checked_mul(scale)?, denominator) != scaled {
        return None;
    }
    Rate::new(u32::try_from(video_num).ok()?, VIDEO_RATE_DENOMINATOR).ok()
}

/// How a change of rate rounds: never hidden.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Rounding {
    /// Toward minus infinity.
    Floor,
    /// To the nearest, a half toward plus infinity: `⌊x + 1/2⌋`, the same rule all along
    /// the time line.
    Nearest,
    /// Toward plus infinity.
    Ceil,
}

/// An instant or a duration counted in images of a rate. Two values of different rates
/// compare exactly, by a cross product in 128 bits: equality means the same instant
/// (`1` at 24 equals `5` at 120). There is no hash, since equal values may differ in
/// form.
#[derive(Clone, Copy, Debug)]
pub struct RationalTime {
    /// The count of images, signed.
    pub value: i64,
    /// The rate of the images.
    pub rate: Rate,
}

impl RationalTime {
    /// `value` images of `rate`.
    #[inline]
    pub const fn new(value: i64, rate: Rate) -> Self {
        Self { value, rate }
    }

    /// The same instant counted at `to`, rounded as asked. The exact quotient is computed
    /// in 64 bits when its terms fit there, in 128 bits otherwise; a result beyond 64 bits
    /// (counting a far instant at a much higher rate) is held at `i64::MIN` or `i64::MAX`.
    pub fn rescale(self, to: Rate, rounding: Rounding) -> RationalTime {
        // The same rate: the same count, without a division.
        if to == self.rate {
            return self;
        }
        // The floor of the quotient and its rest, in `0..denominator`.
        let narrow = self
            .value
            .checked_mul(i64::from(self.rate.den()))
            .and_then(|scaled| scaled.checked_mul(i64::from(to.num())))
            .zip(i64::try_from(u64::from(self.rate.num()) * u64::from(to.den())).ok());
        let (floor, rest, denominator) = if let Some((numerator, denominator)) = narrow {
            // Two 64-bit divisions: `floor × denominator` may pass 64 bits near `i64::MIN`.
            (
                i128::from(numerator.div_euclid(denominator)),
                i128::from(numerator.rem_euclid(denominator)),
                i128::from(denominator),
            )
        } else {
            // At most 2¹²⁷ − 2⁹⁶ + 2⁶³ in magnitude: |value| ≤ 2⁶³ and
            // den × num ≤ (2³² − 1)² = 2⁶⁴ − 2³³ + 1.
            let numerator =
                i128::from(self.value) * i128::from(self.rate.den()) * i128::from(to.num());
            // Positive, below 2⁶⁴.
            let denominator = i128::from(self.rate.num()) * i128::from(to.den());
            // One 128-bit division: the rest from the floor, `numerator − floor ×
            // denominator`, lies within `denominator` of `numerator`, so it fits as the
            // numerator does.
            let floor = numerator.div_euclid(denominator);
            (floor, numerator - floor * denominator, denominator)
        };
        let quotient = match rounding {
            Rounding::Floor => floor,
            Rounding::Ceil if rest != 0 => floor + 1,
            Rounding::Ceil => floor,
            // The rest is at least half of the denominator: `rest ≥ denominator − rest`,
            // with `0 ≤ rest < denominator`.
            Rounding::Nearest if rest >= denominator - rest => floor + 1,
            Rounding::Nearest => floor,
        };
        let value =
            i64::try_from(quotient).unwrap_or(if quotient < 0 { i64::MIN } else { i64::MAX });
        RationalTime { value, rate: to }
    }

    /// The instant in nanoseconds, rounded toward minus infinity: `⌊value × 10⁹ × den /
    /// num⌋`, below 2¹²⁵ in magnitude. At any rate, a count whose product fits 64 bits
    /// divides in 64 bits (`10⁹ × den` is below 2⁶²); only a far count takes 128 bits.
    pub fn to_ns_floor(self) -> i128 {
        let scale = NS_PER_SECOND_SIGNED * i64::from(self.rate.den());
        if let Some(scaled) = self.value.checked_mul(scale) {
            return i128::from(scaled.div_euclid(i64::from(self.rate.num())));
        }
        (i128::from(self.value) * i128::from(scale)).div_euclid(i128::from(self.rate.num()))
    }

    /// The two sides of the comparison of `self` and `other`, at one common scale.
    fn cross(self, other: Self) -> (i128, i128) {
        // Each below 2¹²⁷ in magnitude: |value| ≤ 2⁶³ and den × num < 2⁶⁴.
        (
            i128::from(self.value) * i128::from(self.rate.den()) * i128::from(other.rate.num()),
            i128::from(other.value) * i128::from(other.rate.den()) * i128::from(self.rate.num()),
        )
    }
}

impl PartialEq for RationalTime {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for RationalTime {}

impl PartialOrd for RationalTime {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for RationalTime {
    fn cmp(&self, other: &Self) -> Ordering {
        // The same rate, the common case: the counts compare, without the cross product.
        if self.rate == other.rate {
            return self.value.cmp(&other.value);
        }
        let (left, right) = self.cross(*other);
        left.cmp(&right)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HasErrorCode;
    use crate::error::codes;
    use crate::test_support::{Outcome, refused};
    use crate::time::SECONDS_PER_DAY;

    /// Images checked past the first whose product passes 64 bits.
    const IMAGES_PAST_64_BITS: u64 = 1_000_000;

    /// The instant of image `k` by another way, `k = q × num + r`: `q × D + ⌊r × D / num⌋`.
    fn reference_instant(rate: Rate, k: u64) -> u128 {
        let num = u64::from(rate.num());
        let scale = u128::from(NS_PER_SECOND * u64::from(rate.den()));
        let (whole_cycles, rest) = (k / num, k % num);
        u128::from(whole_cycles) * scale + u128::from(rest) * scale / u128::from(num)
    }

    /// Image `k` starts where the reference says, and the inverse finds it at its first
    /// and at its last nanosecond.
    fn check_image(rate: Rate, k: u64) -> Outcome {
        let start = rate.instant_ns(k);
        assert_eq!(
            start,
            reference_instant(rate, k),
            "instant of image {k} at {rate}"
        );
        let next = rate.instant_ns(k + 1);
        assert!(next > start, "image {k} at {rate} is empty");
        let start = u64::try_from(start)?;
        let next = u64::try_from(next)?;
        assert_eq!(
            rate.index_at_ns(start),
            k,
            "first nanosecond of image {k} at {rate}"
        );
        assert_eq!(
            rate.index_at_ns(next - 1),
            k,
            "last nanosecond of image {k} at {rate}"
        );
        Ok(())
    }

    /// A rate read back from its word is the same rate, its terms not reduced again, and the
    /// word holds it and no other.
    #[test]
    fn a_rate_read_back_from_its_word_is_the_same() {
        let word = AtomicRate::empty();
        for rate in [
            Rate::whole(1),
            Rate::whole(120),
            Rate::new_const(24_000, 1_001),
            Rate::whole(Rate::WHOLE_MAX),
        ] {
            word.store(rate);
            assert_eq!(word.load(), Some(rate));
            assert!(word.holds(rate));
            assert!(!word.is_empty());
        }
        assert!(!word.holds(Rate::whole(120)));
    }

    /// No rate of zero comes out of a word: neither a word of no term, nor one whose numerator
    /// or denominator alone is zero, nor a word emptied.
    #[test]
    fn a_rate_of_zero_never_comes_out_of_its_word() {
        assert_eq!(Rate::from_bits(NO_RATE_BITS), None);
        // 0/1 and 1/0.
        assert_eq!(Rate::from_bits(1), None);
        assert_eq!(Rate::from_bits(1 << u32::BITS), None);
        let word = AtomicRate::empty();
        assert!(word.is_empty());
        assert_eq!(word.load(), None);
        word.store(Rate::whole(120));
        word.clear();
        assert!(word.is_empty());
        assert_eq!(word.load(), None);
    }

    #[test]
    fn rate_instants_exact_over_a_day() -> Outcome {
        let video = [
            Rate::new(24000, 1001)?,
            Rate::new(30000, 1001)?,
            Rate::new(60000, 1001)?,
        ];
        for rate in video.into_iter().chain([Rate::whole(120)]) {
            // Every image that starts within the day, and the first of the next day.
            let images_in_day =
                (SECONDS_PER_DAY * u64::from(rate.num())).div_ceil(u64::from(rate.den()));
            for k in 0..=images_in_day {
                check_image(rate, k)?;
            }
            assert!(rate.instant_ns(images_in_day) >= u128::from(SECONDS_PER_DAY * NS_PER_SECOND));
            // Past 64 bits: from the first image whose product `k × 10⁹ × den` does not
            // fit, both paths of a whole rate included.
            let first_past = u64::MAX / (NS_PER_SECOND * u64::from(rate.den())) + 1;
            for k in first_past - 2..first_past + IMAGES_PAST_64_BITS {
                check_image(rate, k)?;
            }
        }
        // The case that found the defect of the earlier inverse.
        let at_120 = Rate::whole(120);
        assert_eq!(at_120.instant_ns(1), 8_333_333);
        assert_eq!(at_120.index_at_ns(8_333_333), 1);
        assert_eq!(at_120.index_at_ns(8_333_332), 0);
        // The far end of the time line.
        for rate in video
            .into_iter()
            .chain([at_120, Rate::whole(1_000_000_000)])
        {
            let expected = ((u128::from(u64::MAX) + 1) * u128::from(rate.num()) - 1)
                / u128::from(NS_PER_SECOND * u64::from(rate.den()));
            assert_eq!(u128::from(rate.index_at_ns(u64::MAX)), expected, "{rate}");
        }
        assert_eq!(Rate::whole(1_000_000_000).index_at_ns(12_345), 12_345);
        Ok(())
    }

    #[test]
    fn rate_text_roundtrip() -> Outcome {
        for (text, num, den, written) in [
            ("120", 120, 1, "120"),
            ("24000/1001", 24000, 1001, "24000/1001"),
            ("48/2", 24, 1, "24"),
            ("1/4294967295", 1, 4_294_967_295, "1/4294967295"),
            ("1000000000", 1_000_000_000, 1, "1000000000"),
        ] {
            let read = Rate::parse(text)?;
            assert_eq!((read.num(), read.den()), (num, den), "{text}");
            let mut out = [0u8; RATE_TEXT_BYTES];
            let len = read.write_text(&mut out);
            assert_eq!(&out[..len], written.as_bytes());
            assert_eq!(read.to_string(), written);
        }
        assert_eq!(Rate::parse("48/2"), Ok(Rate::whole(24)));
        assert!(Rate::whole(24).is_whole() && !Rate::new(24000, 1001)?.is_whole());
        for text in ["0/1", "0", "1/0", "0/0"] {
            assert_eq!(Rate::parse(text), Err(BaseError::RateZero), "{text}");
        }
        assert_eq!(Rate::new(0, 1), Err(BaseError::RateZero));
        assert_eq!(Rate::new(1, 0), Err(BaseError::RateZero));
        // Reduced at the extremes of 32 bits.
        assert_eq!(Rate::new(u32::MAX, u32::MAX), Ok(Rate::whole(1)));
        let (num, den) = (Rate::new(6, u32::MAX - 1)?, Rate::new(u32::MAX - 1, 6)?);
        assert_eq!((num.num(), num.den()), (3, u32::MAX / 2));
        assert_eq!((den.num(), den.den()), (u32::MAX / 2, 3));
        for text in [
            "",
            "/",
            "24/",
            "/24",
            "024",
            "24/01",
            "+24",
            "24 ",
            " 24",
            "24/1/1",
            "abc",
            "4294967296",
            "1/4294967296",
        ] {
            assert_eq!(
                Rate::parse(text).map_err(|error| error.code()),
                Err(codes::TEXT_INVALID),
                "{text}"
            );
        }
        Ok(())
    }

    #[test]
    fn rate_decimal_refused_with_hint() -> Outcome {
        for (text, hint) in [
            ("29.97", Some(Rate::new(30000, 1001)?)),
            ("23.976", Some(Rate::new(24000, 1001)?)),
            ("23.98", Some(Rate::new(24000, 1001)?)),
            ("59.94", Some(Rate::new(60000, 1001)?)),
            ("12.5", Some(Rate::new(25, 2)?)),
            ("0.5", Some(Rate::new(1, 2)?)),
            ("30.0", Some(Rate::whole(30))),
            ("29.9", Some(Rate::new(299, 10)?)),
            // An empty side reads as 0.
            ("30.", Some(Rate::whole(30))),
            (".5", Some(Rate::new(1, 2)?)),
            // Past nine digits, the video rate is still recognized.
            ("29.97002997002997", Some(Rate::new(30000, 1001)?)),
            // More digits than the video rate writes: the exact fraction.
            ("29.9700000000", Some(Rate::new(2997, 100)?)),
            // Reduced in 128 bits before narrowing to 32: 2³² / 1000 = 536870912 / 125.
            ("4294967.296", Some(Rate::new(536_870_912, 125)?)),
            ("0.0", None),
            // Thirty digits of fraction: the video rate, within what 128 bits compute.
            (
                "29.970029970029970029970029970030",
                Some(Rate::new(30000, 1001)?),
            ),
            // Forty digits: past what 128 bits compute, no hint.
            ("29.9700299700299700299700299700299700299700", None),
            ("0.0000000000000000000000000000000000000001", None),
            // The check of a video rate passes 128 bits; the exact fraction still fits.
            (
                "12.500000000000000000000000000000000000",
                Some(Rate::new(25, 2)?),
            ),
        ] {
            let error = refused(Rate::parse(text))?;
            assert_eq!(error, BaseError::RateDecimal { hint }, "{text}");
            assert_eq!(error.code(), codes::RATE_DECIMAL);
        }
        // A point that is not in a plain decimal makes the text unreadable.
        for text in ["1.2.3", ".", "29.97/1", "+29.97", "29.97 ", "a.5", "1/2.5"] {
            assert_eq!(
                Rate::parse(text).map_err(|error| error.code()),
                Err(codes::TEXT_INVALID),
                "{text}"
            );
        }
        assert!(
            BaseError::RateDecimal {
                hint: Some(Rate::new(30000, 1001)?)
            }
            .to_string()
            .contains("30000/1001")
        );
        Ok(())
    }

    /// `⌊n / d⌋`, `⌈n / d⌉` and `⌊n / d + 1/2⌋` in 128 bits, for `d > 0`: the reference.
    fn reference_quotient(numerator: i128, denominator: i128, rounding: Rounding) -> i128 {
        let floor = numerator.div_euclid(denominator);
        let rest = numerator.rem_euclid(denominator);
        match rounding {
            Rounding::Floor => floor,
            Rounding::Ceil => floor + i128::from(rest != 0),
            Rounding::Nearest => floor + i128::from(2 * rest >= denominator),
        }
    }

    #[test]
    fn rational_time_fast_paths_match_wide() -> Outcome {
        let rates = [
            Rate::whole(24),
            Rate::whole(120),
            Rate::whole(48_000),
            Rate::whole(1_000_000_000),
            Rate::new(24000, 1001)?,
            Rate::new(30000, 1001)?,
            Rate::new(60000, 1001)?,
            Rate::new(1, u32::MAX)?,
        ];
        // Small counts take the 64-bit paths; the extremes, the 128-bit ones; and, at each
        // rate, the counts on either side of where `value × 10⁹ × den` leaves 64 bits.
        let edges = rates.map(|rate| i64::MAX / (NS_PER_SECOND_SIGNED * i64::from(rate.den())));
        let around_edges = edges
            .into_iter()
            .flat_map(|edge| [edge, edge + 1, -edge, -edge - 1]);
        let values = [
            0,
            1,
            -1,
            7,
            -7,
            1_000_003,
            -1_000_003,
            i64::from(i32::MAX),
            i64::from(i32::MIN),
            i64::MAX / 2,
            i64::MIN / 2,
            i64::MAX,
            i64::MIN,
        ];
        let all_values: Vec<i64> = values.into_iter().chain(around_edges).collect();
        for from in rates {
            for &value in &all_values {
                let time = RationalTime::new(value, from);
                let ns = i128::from(value) * i128::from(NS_PER_SECOND) * i128::from(from.den());
                assert_eq!(
                    time.to_ns_floor(),
                    ns.div_euclid(i128::from(from.num())),
                    "{value} at {from}"
                );
                for to in rates {
                    for rounding in [Rounding::Floor, Rounding::Nearest, Rounding::Ceil] {
                        let numerator =
                            i128::from(value) * i128::from(from.den()) * i128::from(to.num());
                        let denominator = i128::from(from.num()) * i128::from(to.den());
                        let expected = reference_quotient(numerator, denominator, rounding)
                            .clamp(i128::from(i64::MIN), i128::from(i64::MAX));
                        assert_eq!(
                            i128::from(time.rescale(to, rounding).value),
                            expected,
                            "{value} at {from} to {to}, {rounding:?}"
                        );
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn rate_period_under_ns_refused() {
        assert_eq!(
            Rate::new(1_000_000_001, 1),
            Err(BaseError::RatePeriodUnderNs)
        );
        assert_eq!(
            Rate::new(2_000_000_001, 2),
            Err(BaseError::RatePeriodUnderNs)
        );
        assert_eq!(Rate::parse("1000000001"), Err(BaseError::RatePeriodUnderNs));
        assert_eq!(
            Rate::parse("1000000001").map_err(|error| error.code()),
            Err(codes::RATE_PERIOD_UNDER_NS)
        );
        // A period of exactly one nanosecond is the limit, and stays valid.
        assert_eq!(Rate::new(1_000_000_000, 1), Ok(Rate::whole(1_000_000_000)));
        assert_eq!(Rate::new(2_000_000_000, 2), Ok(Rate::whole(1_000_000_000)));
        assert_eq!(Rate::WHOLE_MAX, 1_000_000_000);
        assert_eq!(
            Rate::new(Rate::WHOLE_MAX, 1),
            Ok(Rate::whole(Rate::WHOLE_MAX))
        );
        assert_eq!(
            Rate::new(Rate::WHOLE_MAX + 1, 1),
            Err(BaseError::RatePeriodUnderNs)
        );
    }

    /// The quotient rounded to the nearest, a half up, is `⌊(2a + b) / 2b⌋`, on every small
    /// pair, ties both ways; and it holds where `2a` would pass 128 bits.
    #[test]
    fn rounded_quotient_rounds_half_up() {
        for a in 0..200_u128 {
            for b in 1..40_u128 {
                assert_eq!(rounded_quotient(a, b), (2 * a + b) / (2 * b), "{a} / {b}");
            }
        }
        assert_eq!(rounded_quotient(u128::MAX, 2), u128::MAX / 2 + 1);
        assert_eq!(rounded_quotient(u128::MAX, 1), u128::MAX);
    }

    #[test]
    fn rate_in_a_constant() -> Outcome {
        const FILM: Rate = Rate::new_const(48_000, 2002);
        const CHECKED: Result<Rate, BaseError> = Rate::new(24_000, 1001);
        assert_eq!(FILM, Rate::new(24_000, 1001)?);
        assert_eq!((FILM.num(), FILM.den()), (24_000, 1001));
        assert_eq!(CHECKED, Ok(FILM));
        assert_eq!(Rate::new(0, 1), Err(BaseError::RateZero));
        assert_eq!(Rate::new(1, 0), Err(BaseError::RateZero));
        Ok(())
    }

    #[test]
    fn rational_time_compares_across_rates() -> Outcome {
        let at_24 = |value| RationalTime::new(value, Rate::whole(24));
        let at_120 = |value| RationalTime::new(value, Rate::whole(120));
        assert_eq!(at_24(1), at_120(5));
        assert!(at_24(1) < at_120(6));
        assert!(at_24(-1) < at_120(-4));
        // One rate: the counts compare, and a change to the same rate keeps the count.
        assert!(at_120(-3) < at_120(2) && at_120(7) == at_120(7));
        for rounding in [Rounding::Floor, Rounding::Nearest, Rounding::Ceil] {
            assert_eq!(at_120(-7).rescale(Rate::whole(120), rounding).value, -7);
        }
        // A sound dated in samples at 48000/1 against a step at 120.
        let sample = |value| RationalTime::new(value, Rate::whole(48_000));
        assert_eq!(sample(400), at_120(1));
        assert!(sample(401) > at_120(1));
        // Video against film.
        assert_eq!(
            RationalTime::new(1000, Rate::new(24000, 1001)?),
            RationalTime::new(1, Rate::new(24, 1001)?)
        );
        // The bounds of 64 bits, at the extreme rates: no overflow.
        let slowest = Rate::new(1, u32::MAX)?;
        let fastest = Rate::whole(1_000_000_000);
        for (value, rate) in [
            (i64::MAX, slowest),
            (i64::MIN, slowest),
            (i64::MAX, fastest),
            (i64::MIN, fastest),
        ] {
            let time = RationalTime::new(value, rate);
            assert_eq!(time.cmp(&time), Ordering::Equal);
            let _ = time.to_ns_floor();
            for rounding in [Rounding::Floor, Rounding::Nearest, Rounding::Ceil] {
                for to in [slowest, fastest, Rate::whole(24)] {
                    let _ = time.rescale(to, rounding);
                }
            }
        }
        // About 9.2 × 10⁹ s against 1.3 × 10¹⁰ s.
        assert!(RationalTime::new(i64::MAX, fastest) < RationalTime::new(3, slowest));
        assert!(RationalTime::new(i64::MAX, fastest) > RationalTime::new(2, slowest));
        assert!(RationalTime::new(i64::MIN, slowest) < RationalTime::new(i64::MIN, fastest));
        assert_eq!(
            RationalTime::new(i64::MAX, slowest)
                .rescale(fastest, Rounding::Floor)
                .value,
            i64::MAX
        );
        assert_eq!(
            RationalTime::new(i64::MIN, slowest)
                .rescale(fastest, Rounding::Floor)
                .value,
            i64::MIN
        );
        // The three roundings.
        for (value, floor, nearest, ceil) in [
            (1, 0, 0, 1),
            (3, 0, 1, 1),
            (-1, -1, 0, 0),
            (-3, -1, -1, 0),
            (5, 1, 1, 1),
        ] {
            let time = at_120(value);
            let to_24 = |rounding| time.rescale(Rate::whole(24), rounding).value;
            assert_eq!(
                (
                    to_24(Rounding::Floor),
                    to_24(Rounding::Nearest),
                    to_24(Rounding::Ceil)
                ),
                (floor, nearest, ceil),
                "{value}"
            );
        }
        // A half rounds toward plus infinity.
        let at_48 = |value| RationalTime::new(value, Rate::whole(48));
        assert_eq!(
            at_48(1).rescale(Rate::whole(24), Rounding::Nearest).value,
            1
        );
        assert_eq!(
            at_48(-1).rescale(Rate::whole(24), Rounding::Nearest).value,
            0
        );
        // Nanoseconds.
        assert_eq!(at_120(1).to_ns_floor(), 8_333_333);
        assert_eq!(at_120(-1).to_ns_floor(), -8_333_334);
        assert_eq!(
            RationalTime::new(1, Rate::new(24000, 1001)?).to_ns_floor(),
            41_708_333
        );
        Ok(())
    }
}

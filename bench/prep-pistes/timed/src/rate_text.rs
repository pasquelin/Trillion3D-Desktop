//! The reading of a rate written `num/den` or `num`, both whole numbers of one at least, and its
//! reduction: written once, read by the measured program and by its command (`#[path]`).

/// The numerator and the denominator of `text`, `num/den` or `num`; `None` when either is not a
/// whole number of one at least.
pub fn rate_parts(text: &str) -> Option<(u32, u32)> {
    let (num, den) = text.split_once('/').unwrap_or((text, "1"));
    let read = |part: &str| part.trim().parse::<u32>().ok().filter(|n| *n >= 1);
    Some((read(num)?, read(den)?))
}

/// The greatest common divisor of `a` and `b`, by which a rate is reduced.
pub fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

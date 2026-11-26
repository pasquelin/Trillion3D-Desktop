//! A sample for `dev.hardcoded.check`, never compiled: every case the rule of the hard-coded
//! values admits (docs/design/reglages.md §3.15). The check finds nothing in this file.

/// Fixed (math): the degrees of a half turn.
const HALF_TURN_DEGREES: f64 = 180.0;

/// Fixed (format): the version of the format of a file, written in its first bytes.
pub static FORMAT_VERSION: u32 = 3;

/// Fixed (structure): the widths of the fields of a packed word, on which the code relies; the
/// length of the table in its type is justified with it.
const FIELD_WIDTHS: [u8; 4] = [8, 16, 32, 64];

/// Fixed (standard): the bytes of a line of the cache that the interface of the
/// hardware gives, the reason going on over two lines.
const LINE_BYTES: usize = 64;

/// A set of settings: its attributes are declarations, never read.
pub struct Declared {
    /// The cascades, bounded and declared.
    #[reflect(range(1..=8), unit = "count(cascades)")]
    #[setting(default = 4, machine = none, origin = "reasoning: a choice")]
    pub cascades: u8,
}

struct Packed;

impl Packed {
    /// Fixed (structure): the bits of the index in a packed handle.
    const INDEX_BITS: u32 = 24;
}

trait Sized {
    /// Fixed (standard): the alignment the interface asks.
    const ALIGN: usize = 16;
}

/// The literals of the list admitted, `0` and `1`, in any form.
fn counted(items: &[u32]) -> usize {
    let mut count = 0;
    for _ in items {
        count += 1;
    }
    let first = items.first().copied().unwrap_or(0u32);
    let ratio = 1.0_f32;
    let none = 0.0;
    let _ = (first, ratio, none, -0);
    count
}

/// A literal written in bits, operand of an operation on bits.
fn masked(value: u32) -> u32 {
    let high = value & 0xFF00;
    let shifted = value << 0b100;
    let mut flags = !0x0F;
    flags |= 0x10;
    (high | shifted | (value >> 0x8) | (value ^ (0x3 as u32))) & flags
}

/// A literal in a pattern is not in the position of an expression.
fn classed(value: u32) -> u32 {
    match value {
        3 => 0,
        10..=20 => 1,
        _ if matches!(value, 40 | 41) => 1,
        _ => 0,
    }
}

/// A macro that does not read as expressions is not read.
macro_rules! doubled {
    ($value:expr) => {
        $value * 2
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn sample() {
        assert_eq!(2 + 2, 4);
    }
}

#[test]
fn a_test_alone() {
    assert_eq!(super::LINE_BYTES, 64);
}

#[cfg(all(test, unix))]
fn only_in_the_tests_of_one_system() -> u32 {
    17
}

#[cfg(any(test, test))]
fn only_in_tests_twice() -> u32 {
    18
}

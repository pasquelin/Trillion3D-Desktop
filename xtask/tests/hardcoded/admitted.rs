//! A sample for `dev.hardcoded.check`, never compiled: every case the rule of the hard-coded
//! values admits (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md §3.15). The check finds nothing in this file.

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
        _ if matches!(value, 40 | 41 if value != 0) => 1,
        _ => 0,
    }
}

/// The body of a macro is read: a shift by a width, an index, a base, all of them structure.
macro_rules! high_byte {
    ($value:expr, $($rest:expr),*) => {
        ($value >> 56) as u8 + [$($rest),*][3] + u32::from_str_radix("7f", 16).unwrap_or(0) as u8
    };
}

/// What is only structure, even written in decimal: an index of an array or of a tuple; the
/// shift or the width of an operation on bits; the base of a conversion of a number.
fn structure(bytes: &[u8; LINE_BYTES], pair: (u32, u32), value: u64, text: &str) -> u64 {
    let third = bytes[2];
    let middle = &bytes[1..];
    let second = pair.1;
    let high = value >> 32;
    let mut low = value << 8;
    low >>= 4;
    let digit = 'z'.to_digit(36).unwrap_or(0);
    let parsed = u64::from_str_radix(text, 16).unwrap_or(0);
    let shown = char::from_digit(digit, 10);
    let _ = (third, middle, second, digit, shown);
    high | low | parsed
}

/// Setting default (memory.budget_bytes): the default of a setting of a crate that the
/// registry cannot reach, read by the declaration of the setting.
pub const BUDGET_BYTES_DEFAULT: u64 = 256 << 20;

/// Setting bound (memory.budget_bytes): the greatest budget the setting admits.
pub const BUDGET_BYTES_MOST: u64 = 1 << 40;

pub struct Budget;

impl Budget {
    /// Setting default (memory.pool_count): the pools of a budget.
    pub const POOLS: u32 = 4;
}

/// A constant of a trait is named by its trait.
pub trait Bounds {
    /// Setting bound (memory.trait_most): the bound a trait gives, which an implementation may
    /// replace.
    const MOST: u64 = 8;
}

impl Bounds for Budget {
    /// Setting bound (memory.impl_most): the constant of an implementation of a trait is as
    /// public as the trait, the language refusing `pub` there.
    const MOST: u64 = 9;
}

/// Fixed (structure): the most graphs a reference of a task holds, the limit a setting reads in
/// its attributes.
pub const MOST_GRAPHS: u32 = 1 << 14;

/// A setting bounded and defaulted by the limit of the structure, named in its attributes.
pub struct Graphs {
    /// The graphs a host keeps.
    #[reflect(range(2..=MOST_GRAPHS), unit = "count(graphs)")]
    #[setting(default = MOST_GRAPHS, machine = none, origin = "reasoning: the structure")]
    pub limit: u32,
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

// The aids of the tests a crate shares with other crates: two barriers, in either order.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
fn an_aid_of_the_tests_of_other_crates() -> u32 {
    19
}

#[cfg(any(test, all(debug_assertions, feature = "test-support")))]
fn an_aid_with_its_barriers_the_other_way() -> u32 {
    20
}

// The form of the exceptions the rule names, one barrier.
#[cfg(any(test, feature = "test-support"))]
fn an_aid_of_a_named_exception() -> u32 {
    21
}

/// Fixed (format): the kinds of a value, numbered as the format writes them; a variant inserted
/// never moves the others
/// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
/// point 31).
#[repr(u8)]
pub enum ValueKind {
    Unsigned = 1,
    Signed = 2,
    Text = 7,
}

/// What is no constant of one literal: a counter at zero, a value built, an expression.
static STARTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

const ORIGIN: (u32, u32) = (0, 1);

const NEXT_LINE: usize = LINE_BYTES + 1;

/// Between `::<…>` after a method, a name is read as any name.
fn generic_named(values: &[u8]) -> usize {
    values.as_chunks::<LINE_BYTES>().0.len()
}

/// Token by token, a minus after an operand subtracts, a name or one followed by `?`: `1` stays
/// the `1` of the list.
macro_rules! lowered {
    ($($name:ident)+) => {
        $( $name - 1 ; $name? - 1 ; )+ => =>
    };
}

/// Setting bound (memory.crate_most): a bound a check of its crate reads, seen in its crate
/// only.
pub(crate) const CRATE_MOST: u64 = 1 << 30;

mod private_module {
    /// Setting bound (memory.private_least): `pub` in a private module, seen in the crate.
    pub const PRIVATE_LEAST: u64 = 1 << 10;
}

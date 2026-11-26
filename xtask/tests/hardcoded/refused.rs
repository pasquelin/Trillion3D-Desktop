//! A sample for `dev.hardcoded.check`, never compiled: every case the rule of the hard-coded
//! values refuses (docs/design/reglages.md §3.15). Each line that holds a refused literal ends
//! with a comment that names the reason of each, in their order on the line; the test of the
//! check reads these comments.

fn behaviour(value: u32) -> u32 {
    let budget = 16; // refused: literal-in-expression
    value * 2 + budget // refused: literal-in-expression
}

const UNJUSTIFIED: u32 = 64; // refused: fixed-constant-without-kind

/// The size of a block: a documentation that does not say why it is a constant.
static UNSAID: u32 = 128; // refused: fixed-constant-without-kind

/// Fixed (taste): a kind that is not one of the four.
const WRONG_KIND: u32 = 5; // refused: fixed-constant-without-kind

/// Fixed (math):
const WITHOUT_REASON: u32 = 7; // refused: fixed-constant-without-kind

/// A justification that does not start the documentation.
///
/// Fixed (math): too late.
const LATE: u32 = 9; // refused: fixed-constant-without-kind

struct Buffer {
    bytes: [u8; 32], // refused: literal-array-length
}

fn filled() -> [u8; 8] { // refused: literal-array-length
    [0; 16] // refused: literal-array-length
}

fn shifted(value: u32) -> u32 {
    value >> 3 // refused: literal-in-expression
}

fn negative() -> i32 {
    -1 // refused: literal-in-expression
}

fn in_macros(value: u32) -> Vec<u32> {
    assert!(value < 100, "too many"); // refused: literal-in-expression
    vec![5, 6] // refused: literal-in-expression, literal-in-expression
}

fn repeated() -> Vec<u8> {
    vec![7; 12] // refused: literal-in-expression, literal-in-expression
}

fn fraction() -> f32 {
    0.5 // refused: literal-in-expression
}

fn first_argument(value: u32) -> bool {
    matches!(value + 2, 3) // refused: literal-in-expression
}

enum Code {
    First = 7, // refused: literal-in-expression
}

#[cfg(not(test))]
fn outside_the_tests() -> u32 {
    9 // refused: literal-in-expression
}

#[cfg(any(test, feature = "shown"))]
fn also_outside_the_tests() -> u32 {
    10 // refused: literal-in-expression
}

mod inline {
    pub fn deep() -> u64 {
        1_000 // refused: literal-in-expression
    }
}

struct Sized;

impl Sized {
    const SIZE: usize = 4; // refused: fixed-constant-without-kind
}

fn generic<const N: usize = 3>() {} // refused: literal-in-expression

fn hexadecimal_without_bits(value: u32) -> u32 {
    value + 0xFF // refused: literal-in-expression
}

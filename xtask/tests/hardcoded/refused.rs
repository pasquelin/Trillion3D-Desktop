//! A sample for `dev.hardcoded.check`, never compiled: every case the rule of the hard-coded
//! values refuses (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md §3.15). Each line that holds a refused literal ends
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
    // A width written in decimal is structure
    // (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    // point 1); the value shifted is not.
    (value >> 3) + (5 << value) // refused: literal-in-expression
}

fn negative() -> i32 {
    -1 // refused: literal-in-expression
}

fn in_macros(value: u32) -> Vec<u32> {
    assert!(value < 100, "too many"); // refused: literal-in-expression
    vec![5, 6] // refused: literal-in-expression, literal-in-expression
}

fn repeated() -> Vec<u8> {
    vec![7; 12] // refused: literal-in-expression, literal-array-length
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

/// Fixed (taste): the numbers of an enumeration whose kind is not one of the four.
enum Flavour {
    Sweet = 3, // refused: literal-in-expression
}

#[cfg(not(test))]
fn outside_the_tests() -> u32 {
    9 // refused: literal-in-expression
}

#[cfg(any(test, feature = "shown"))]
fn also_outside_the_tests() -> u32 {
    10 // refused: literal-in-expression
}

#[cfg(feature = "test-support")]
fn an_aid_without_the_tests() -> u32 {
    11 // refused: literal-in-expression
}

#[cfg(all(feature = "test-support", debug_assertions))]
fn an_aid_with_its_barriers_without_the_tests() -> u32 {
    12 // refused: literal-in-expression
}

#[cfg(any(test, feature = "test-supports"))]
fn an_aid_of_a_neighbouring_name() -> u32 {
    13 // refused: literal-in-expression
}

#[cfg(any(test, all(feature = "test-support", unix)))]
fn an_aid_behind_another_barrier() -> u32 {
    14 // refused: literal-in-expression
}

#[cfg(any(test, all(feature = "test-support", debug_assertions, unix)))]
fn an_aid_behind_three_barriers() -> u32 {
    15 // refused: literal-in-expression
}

#[cfg(any(feature = "test-support", all(feature = "test-support", debug_assertions)))]
fn an_aid_whose_any_forgets_the_tests() -> u32 {
    16 // refused: literal-in-expression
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

/// The body of a macro is read: a limit written in a macro is a number like another.
macro_rules! doubled {
    ($value:expr) => {
        $value * 2 // refused: literal-in-expression
    };
}

/// A body that does not read as Rust is read token by token: every number in it is refused.
macro_rules! odd {
    ($($name:ident)+) => {
        $( $name = 40 ; )+ => => // refused: literal-in-expression
    };
}

fn not_only_structure(bytes: &[u8], value: u32, step: usize) -> u32 {
    let strided = bytes[step * 3]; // refused: literal-in-expression
    let masked = value & 255; // refused: literal-in-expression
    let shifted = 3 << value; // refused: literal-in-expression
    let digit = 'a'.to_digit(16 + 1); // refused: literal-in-expression
    u32::from(strided) + masked + shifted + digit.unwrap_or(0)
}

/// Setting default (memory.private): a constant of a default that no other crate can read.
const PRIVATE_DEFAULT: u32 = 12; // refused: setting-constant-not-public

/// Setting default (): a constant of a default that names no setting.
pub const NAMELESS_DEFAULT: u32 = 13; // refused: fixed-constant-without-kind

/// A bound of a range in an index is a length, not an index: refused.
fn truncated(text: &str, bytes: &[u8]) -> (&str, &[u8]) {
    (&text[..100], &bytes[4..12]) // refused: literal-in-expression, literal-in-expression, literal-in-expression
}

/// A call of a macro whose contents do not read as expressions is read token by token.
fn schema() -> serde_json::Value {
    serde_json::json!({ "minItems": 3 }) // refused: literal-in-expression
}

thread_local! {
    static SPARE: std::cell::Cell<u32> = const { std::cell::Cell::new(5) }; // refused: literal-in-expression
}

/// The guard of a pattern in `matches!` is an expression.
fn guarded(value: u32) -> bool {
    matches!(value, 3 if value > 6) // refused: literal-in-expression
}

/// A constant of one literal says what it is, even of a literal the list admits.
const RETRIES: u32 = 1; // refused: constant-without-phrase

static FIRST: usize = 0; // refused: constant-without-phrase

const BACKWARD: i64 = -1; // refused: fixed-constant-without-kind

/// What is written between `::<…>` after a method is read: a constant argument, and the
/// length of an array in a type there.
fn generic_arguments(values: &[u32]) -> usize {
    let pairs = values.as_chunks::<4096>().0.len(); // refused: literal-in-expression
    let kept = values.iter().copied().collect::<Vec<[u32; 16]>>(); // refused: literal-array-length
    pairs + kept.len()
}

/// Setting default (memory.private_count): a default the list admits, in a constant no other
/// crate can read: the constant itself is refused.
const PRIVATE_COUNT: u32 = 0; // refused: setting-constant-not-public

/// Setting bound (memory.private_most): a bound without a literal, in a constant no other
/// crate can read.
const PRIVATE_MOST: u64 = u64::MAX; // refused: setting-constant-not-public

/// Token by token, a minus before a literal is its sign: `-1` is not the `1` of the list.
fn signed() -> serde_json::Value {
    serde_json::json!({ "least": -1 }) // refused: literal-in-expression
}

/// Token by token, a keyword after which an expression starts is no operand: the minus after
/// it is the sign of the literal.
macro_rules! given_back {
    ($($name:ident)+) => {
        $( return -1 ; )+ => => // refused: literal-in-expression
    };
}

/// Setting default (memory.crate_default): a default seen in its crate only, which the
/// declaration in another crate cannot read.
pub(crate) const CRATE_DEFAULT: u32 = 14; // refused: setting-constant-not-public

/// Setting bound (memory.parent_most): a bound seen by the module above only.
pub(super) const PARENT_MOST: u32 = 15; // refused: setting-constant-not-public

/// A call of `quote!`, whose `#` makes no expression, is read token by token: a number in it is
/// refused.
fn quoted(name: &proc_macro2::Ident) -> proc_macro2::TokenStream {
    quote::quote! { let limit = #name + 64; } // refused: literal-in-expression
}

/// A message of a syntax of its own, its hint after a `;`, is read token by token.
fn said() -> t3dd_base::Message {
    t3dd_base::message!("{count} left", count = 3; hint = "wait") // refused: literal-in-expression
}

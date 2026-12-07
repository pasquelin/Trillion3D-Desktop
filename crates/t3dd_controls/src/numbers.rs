//! The few numbers the geometry of the controls writes, each named once with what it is (rule
//! 10, docs/design/editeur.md §9): a length halved, to centre a thing in another or find the
//! middle of a span; a length taken twice, for the two sides of a thing; the sign that turns a
//! way back.

/// Fixed (math): the two halves of a length: half the room left centres a thing in another, half
/// a span is its middle.
pub const HALVES: i64 = 2;

/// Fixed (math): the two halves of a length in fractions of a pixel ([`HALVES`]).
pub const HALVES_F32: f32 = 2.0;

/// Fixed (math): the two halves of a length in fractions of a pixel, in double precision
/// ([`HALVES`]).
pub const HALVES_F64: f64 = 2.0;

/// Fixed (math): a length taken twice: a thing has two sides along a line, its start and its end,
/// and a padding or an edge is given at both.
pub const TWICE: i64 = 2;

/// Fixed (math): a length taken twice, in fractions of a pixel ([`TWICE`]).
pub const TWICE_F32: f32 = 2.0;

/// Fixed (math): the two halves of a channel of 8 bits widened to 16, added before a division
/// so that it rounds to the nearest ([`HALVES`]).
pub const HALVES_U16: u16 = 2;

/// Fixed (math): the two halves of a span of places, whose middle a search by halves reads
/// ([`HALVES`]).
pub const HALVES_USIZE: usize = 2;

/// The thousandths of a whole: a share kept in thousandths is a whole number. The foundation's
/// (`t3dd_base::PERMILLE`), as a signed length of pixels: the conversion is checked when the crate
/// is built.
pub(crate) const PERMILLE: i64 = {
    assert!(t3dd_base::PERMILLE <= i64::MAX.cast_unsigned());
    t3dd_base::PERMILLE.cast_signed()
};

/// The thousandths of a whole, in double precision ([`PERMILLE`]).
pub(crate) const PERMILLE_F64: f64 = PERMILLE as f64;

/// Fixed (math): the hundredths of a whole, a share written as a percentage.
pub const PERCENT_F32: f32 = 100.0;

/// Fixed (math): the base of the decimals of a number.
pub const DECIMAL_BASE_F64: f64 = 10.0;

/// The axes of space, x, y and z: the foundation's.
pub(crate) use t3dd_math::AXES;

/// The letter of each axis, written once for every component that names them.
pub(crate) const AXIS_LETTERS: [&str; AXES] = ["X", "Y", "Z"];

/// Fixed (math): one half, in fractions of a pixel: half a pixel from its corner to its middle,
/// half a size, a value rounded to the nearest whole. (`t3dd_math` keeps its own half inside it.)
pub const HALF: f32 = 0.5;

/// Fixed (structure): the ends of a span, its start and its end.
pub const SPAN_ENDS: usize = 2;

/// Fixed (format): the channels of a colour a person reads and types, and that a drawing mixes:
/// red, green, blue.
pub const RGB_CHANNELS: usize = 3;

/// Fixed (math): the ends of an axis, its positive one and its negative one.
pub const AXIS_ENDS: usize = 2;

/// Fixed (math): a count or a room taken twice: a store grows to twice its room, as a vector
/// does, so that its growths cost a constant share of what it holds ([`TWICE`]).
pub const TWICE_USIZE: usize = 2;

/// Fixed (math): the sign that turns a way back: a step down, a move to the left.
pub const BACKWARD_F32: f32 = -1.0;

/// Fixed (math): the sign that turns a way back, in double precision ([`BACKWARD_F32`]).
pub const BACKWARD_F64: f64 = -1.0;

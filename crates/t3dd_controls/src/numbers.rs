//! The few numbers the geometry of the controls writes, each named once with what it is (rule
//! 10, docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/011-editeur-surface-de-commande.md §9): a length halved, to centre a thing in another or find the
//! middle of a span; a length taken twice, for the two sides of a thing; the sign that turns a
//! way back.

/// Fixed (math): the two halves of a length: half the room left centres a thing in another, half
/// a span is its middle.
pub const HALVES: i64 = 2;

/// The start of a thing `size` long centred in the span of `length` from `start`, on the pixel
/// grid (half the room left, truncated): the one writing of a centring, which a rectangle, a line
/// of text and a surface take. Around a point, the span has no length: `centred_in(at, 0, size)`.
#[inline]
#[must_use]
pub const fn centred_in(start: i64, length: i64, size: i64) -> i64 {
    start + (length - size) / HALVES
}

/// Fixed (math): a length taken twice: a thing has two sides along a line, its start and its end,
/// and a padding or an edge is given at both.
pub const TWICE: i64 = 2;

/// [`TWICE`], in fractions of a pixel: the same number, written once.
pub const TWICE_F32: f32 = TWICE as f32;

// Checked when the crate is built: the conversion keeps the number whole.
const _: () = assert!(TWICE_F32 as i64 == TWICE);

/// [`HALVES`], for a channel of 8 bits widened to 16 (half of it added before a division rounds
/// to the nearest): the same number, written once.
pub(crate) const HALVES_U16: u16 = HALVES as u16;

// Checked when the crate is built: the conversion keeps the number whole.
const _: () = assert!(HALVES_U16 as i64 == HALVES);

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

/// The base of the decimals of a number, the foundation's (`t3dd_base::DECIMAL_BASE`), as a float.
pub const DECIMAL_BASE_F64: f64 = t3dd_base::DECIMAL_BASE as f64;

/// The axes of space, x, y and z: the foundation's.
pub(crate) use t3dd_math::AXES;

/// The letter of each axis, written once for every component that names them.
pub(crate) const AXIS_LETTERS: [&str; AXES] = ["X", "Y", "Z"];

/// One half, in fractions of a pixel: half a pixel from its corner to its middle, half a size, a
/// value rounded to the nearest whole; a length halved is multiplied by it. The foundation's.
pub(crate) use t3dd_math::HALF;

/// One half, in double precision: half a length of pixels written as a fraction (the centre of a
/// rectangle, half a thumb). The foundation's.
pub(crate) use t3dd_math::HALF_WIDE;

/// Fixed (structure): the ends of a span, its start and its end; an axis has two, its positive one
/// and its negative one.
pub const SPAN_ENDS: usize = 2;

/// Fixed (format): the channels of a colour a person reads and types, and that a drawing mixes:
/// red, green, blue.
pub const RGB_CHANNELS: usize = 3;

/// [`TWICE`], for a count or a room: a store grows to twice its room, as a vector does, so that its
/// growths cost a constant share of what it holds. The same number, written once.
pub const TWICE_USIZE: usize = TWICE as usize;

// Checked when the crate is built: the conversion keeps the number whole.
const _: () = assert!(TWICE_USIZE as i64 == TWICE);

/// Fixed (math): the sign that turns a way back: a step down, a move to the left.
pub const BACKWARD_F32: f32 = -1.0;

/// Fixed (math): the sign that turns a way back, in double precision ([`BACKWARD_F32`]).
pub const BACKWARD_F64: f64 = -1.0;

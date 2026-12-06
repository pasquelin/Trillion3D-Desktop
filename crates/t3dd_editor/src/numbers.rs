//! The few numbers the geometry and the clocks of the editor write, each named once with what it
//! is (rule 10, docs/design/editeur.md §9): a length halved to centre a thing in another or find
//! the middle of a span, a length taken twice for the two sides of a thing, the axes of space.
//! The thousand of the clocks is [`crate::readout::MILLI`].

/// Fixed (math): the two halves of a length: half the room left centres a thing in another, half
/// a span is its middle.
pub(crate) const HALVES: i64 = 2;

/// Fixed (math): the two halves of a length, in whole pixels of a window ([`HALVES`]).
pub(crate) const HALVES_I32: i32 = 2;

/// Fixed (math): a length taken twice: a thing has two sides along a line, and a padding or an
/// edge is given at both.
pub(crate) const TWICE: i64 = 2;

/// Fixed (math): a count taken twice ([`TWICE`]).
pub(crate) const TWICE_USIZE: usize = 2;

/// Fixed (math): the axes of space, x, y and z.
pub(crate) const AXES: usize = 3;

/// Fixed (math): the quarters of a length: a quarter of a span is the most a padding takes of it.
pub(crate) const QUARTERS: i64 = 4;

/// Fixed (math): a length taken four times: twice at each side of a thing.
pub(crate) const QUADRUPLE: i64 = 4;

/// Fixed (math): the two halves of a length, in double precision ([`HALVES`]).
pub(crate) const HALVES_F64: f64 = 2.0;

/// Fixed (math): a length taken twice, in double precision ([`TWICE`]).
pub(crate) const TWICE_F64: f64 = 2.0;

/// Fixed (math): a length taken twice, in fractions of a pixel ([`TWICE`]).
pub(crate) const TWICE_F32: f32 = 2.0;

/// Fixed (math): a half, in single precision: half a size, or a draw of a generator split even.
pub(crate) const HALF_F32: f32 = 0.5;

/// Fixed (math): the way back along an axis.
pub(crate) const BACK: f32 = -1.0;

/// Fixed (math): the two ends of a span, its start and its end.
pub(crate) const ENDS: usize = 2;

/// Fixed (format): the channels of a colour, red, green and blue (or blue, green and red).
pub(crate) const COLOUR_CHANNELS: usize = 3;

/// Fixed (math): nanoseconds in a second.
pub(crate) const NANOS_PER_SECOND: u64 = 1_000_000_000;

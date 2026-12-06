//! The few numbers the geometry of the editor writes that neither the foundation nor the controls
//! name, each named once with what it is (rule 10, docs/design/editeur.md §9); those they name
//! are read from them (the axes of space from `t3dd_math`, the halves and the doubles from
//! `t3dd_controls::numbers`, the units of time from `t3dd_base::units`).

pub(crate) use t3dd_controls::numbers::{
    BACKWARD_F32 as BACK, HALVES, HALVES_F64, TWICE, TWICE_F32, TWICE_USIZE,
};
pub(crate) use t3dd_math::AXES;

/// Fixed (math): the two halves of a length, in whole pixels of a window ([`HALVES`], the controls').
pub(crate) const HALVES_I32: i32 = 2;

/// Fixed (math): the quarters of a length: a quarter of a span is the most a padding takes of it.
pub(crate) const QUARTERS: i64 = 4;

/// Fixed (math): a length taken four times: twice at each side of a thing.
pub(crate) const QUADRUPLE: i64 = 4;

/// Fixed (math): a length taken twice, in double precision ([`TWICE`], the controls').
pub(crate) const TWICE_F64: f64 = 2.0;

/// Fixed (math): a half, in single precision: half a size, or a draw of a generator split even.
pub(crate) const HALF_F32: f32 = 0.5;

/// Fixed (math): the two ends of a span, its start and its end.
pub(crate) const ENDS: usize = 2;

/// Fixed (format): the channels of a colour, red, green and blue (or blue, green and red).
pub(crate) const COLOUR_CHANNELS: usize = 3;

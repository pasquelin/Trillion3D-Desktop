//! The few numbers the geometry of the editor writes that neither the foundation nor the controls
//! name, each named once with what it is (rule 10, docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/011-editeur-surface-de-commande.md §9); those they name
//! are read from them (the axes of space and the half, single and double, from `t3dd_math`; the
//! halves, the doubles, the ends of a span and the channels of a colour from
//! `t3dd_controls::numbers`; the units of time from `t3dd_base::units`).

pub(crate) use t3dd_controls::numbers::{
    BACKWARD_F32 as BACK, HALVES, RGB_CHANNELS, SPAN_ENDS, TWICE, TWICE_F32, TWICE_USIZE,
};
pub(crate) use t3dd_math::{AXES, HALF};
// Half a length in double precision: the self-test drags an axis by it.
#[cfg(feature = "self-test")]
pub(crate) use t3dd_math::HALF_WIDE;

/// Fixed (math): the quarters of a length: a quarter of a span is the most a padding takes of it.
pub(crate) const QUARTERS: i64 = 4;

/// Fixed (math): a length taken four times: twice at each side of a thing.
pub(crate) const QUADRUPLE: i64 = 4;

/// [`TWICE`] (the controls'), in double precision: the same number, written once.
pub(crate) const TWICE_F64: f64 = TWICE as f64;

// Checked when the crate is built: the conversion keeps the number whole.
const _: () = assert!(TWICE_F64 as i64 == TWICE);

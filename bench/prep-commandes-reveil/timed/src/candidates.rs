//! The candidates of the bench, by the names of the demand: written once, read by the measured
//! program and by its command (`#[path]`).

use crate::fields;

/// The candidates, by the names of the demand.
pub const CANDIDATES: [&str; 6] = [
    fields::A1,
    fields::B1,
    fields::C1,
    fields::C2,
    fields::C3,
    fields::T_WORD,
];

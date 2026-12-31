//! The scene of the card, one per device: what the extraction writes of each step, how the intake
//! turns it into slots and records, and what is sent for it
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md` §3.4,
//! §3.5, R2.1 to R2.20).

pub mod array;
pub mod card;
pub mod delta;
pub mod entering;
pub mod extract;
pub mod intake;
pub mod lent;
pub mod lot;
pub mod meshes;
pub mod model;
pub mod named;
pub mod passes;
pub mod retry;
pub mod slots;
pub(crate) mod squeeze;
pub mod step_records;
pub mod table;

/// The rank in a list of the processor of a place of 32 bits: a widening, exact.
#[inline]
pub(crate) const fn at(place: u32) -> usize {
    place as usize
}

/// The margin of `permille` thousandths kept over `needed`.
pub(crate) fn headroom(needed: u64, permille: u32) -> u64 {
    needed * u64::from(permille) / t3dd_base::PERMILLE
}

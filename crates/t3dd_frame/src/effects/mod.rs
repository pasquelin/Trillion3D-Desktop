//! The effects of a track that plays steps again, under the option `rollback`
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md` §3.15 and A11.48): a
//! sound, a particle or a vibration a step sends out is played once, however many times the step is
//! simulated.
//!
//! An effect is an event of presentation of the world. Its key is the one the world gives it
//! (`t3dd_ecs::PresentationKey`: the source, the type, the step, the rank); `effect_key` is
//! its digest. The ledger keeps the keys of each step of the window, and says of each effect
//! whether it goes out:
//!
//! | The step is | The key is | Verdict |
//! |---|---|---|
//! | played for the first time | new | `Emit` |
//! | played again | known | `Skip` |
//! | played again | new, its step recent | `EmitLate` |
//! | played again | new, its step too old | `Drop` |
//! | any | past the bound of the step | `Drop` |
//!
//! A key a step sent out and no longer sends when it is played again is cancelled, once: what
//! plays it fades it out.
//!
//! Without the option nothing of it is compiled: the world keeps no key either.

#[cfg(feature = "rollback")]
mod ledger;

#[cfg(feature = "rollback")]
pub use ledger::{EffectCounts, EffectLedger, EffectVerdict, LedgerSpec, effect_key};

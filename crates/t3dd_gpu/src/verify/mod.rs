//! The checks of the declared accesses of the passes (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md` §3.9): what a
//! refusal of a missing cut names, and the declaration of a pass the encoding tests each
//! resource a command names directly against (`state`).

#[cfg(any(test, feature = "reference-backend"))]
pub(crate) mod state;

pub(crate) mod birth;

pub(crate) mod entry;

pub(crate) mod replay;

pub use t3dd_gpu_words::LastAccess;

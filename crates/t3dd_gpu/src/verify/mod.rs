//! The checks of the declared accesses of the passes (`docs/design/gpu.md` §3.9): what a
//! refusal of a missing cut names, and the declaration of a pass the encoding tests each
//! resource a command names directly against (`state`).

#[cfg(any(test, feature = "reference-backend"))]
pub(crate) mod state;

pub(crate) mod birth;

pub(crate) mod entry;

pub(crate) mod replay;

pub use t3dd_gpu_words::LastAccess;

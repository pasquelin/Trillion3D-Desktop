//! D: schemars alone (derive, std, preserve_order).
//!
//! A leaf of `prep-commandes-compilation`: it compiles its dependencies and nothing more.

// The leaf is only there to compile its dependencies: it names it, so that Cargo sees
// every declared dependency used (lint `unused_dependencies`).
// The compiler now reads these dependencies at each build of the leaf, as for a crate that
// uses them; no package and no code are added.
use schemars as _;

/// The line the bench edits for an incremental build.
pub const REVISION: u32 = 0;

//! D: rmcp alone, with the options of the t3dd tool.
//!
//! A leaf of `prep-commandes-compilation`: it compiles its dependencies and nothing more.

// The leaf is only there to compile its dependencies: it names it, so that Cargo sees
// every declared dependency used (lint `unused_dependencies`). What it compiles is unchanged.
use rmcp as _;

/// The line the bench edits for an incremental build.
pub const REVISION: u32 = 0;

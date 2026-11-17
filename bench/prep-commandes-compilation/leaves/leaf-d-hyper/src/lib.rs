//! D: hyper with hyper-util.
//!
//! A leaf of `prep-commandes-compilation`: it compiles its dependencies and nothing more.

// The leaf is only there to compile its dependencies: it names them, so that Cargo sees
// every declared dependency used (lint `unused_dependencies`). What it compiles is unchanged.
use hyper as _;
use hyper_util as _;

/// The line the bench edits for an incremental build.
pub const REVISION: u32 = 0;

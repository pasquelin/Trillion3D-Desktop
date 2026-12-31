//! C: the stack of the t3dd tool, tokio, rmcp, hyper, hyper-util, clap.
//!
//! A leaf of `prep-commandes-compilation`: it compiles its dependencies and nothing more.

// The leaf is only there to compile its dependencies: it names them, so that Cargo sees
// every declared dependency used (lint `unused_dependencies`).
// The compiler now reads these dependencies at each build of the leaf, as for a crate that
// uses them; no package and no code are added.
use clap as _;
use hyper as _;
use hyper_util as _;
use rmcp as _;
use tokio as _;

/// The line the bench edits for an incremental build.
pub const REVISION: u32 = 0;

//! What the tests of this crate and of the crates that read its settings share, and nothing the
//! crate ships (docs/regles/07-conventions-rust.md, the section on the test aids shared between
//! crates): the list of patterns of git a test gives to `project.vcs.*`, written once, where the
//! defaults of the set are written with it.

pub use crate::vcs::pattern_list;

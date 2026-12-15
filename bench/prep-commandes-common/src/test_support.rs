//! What the tests of the benches of commands share, behind two barriers: the option
//! `test-support` (a bench asks it in its `[dev-dependencies]`: no build of a bench carries it)
//! and the debug assertions, which no build of a measure has.

use crate::Ground;
use serde_json::Map;
use std::path::PathBuf;

impl Ground {
    /// A ground for the tests of the benches of commands: the folder `/tmp`, read nowhere, and no
    /// environment recorded.
    pub fn for_tests() -> Self {
        Self {
            temporary: PathBuf::from("/tmp"),
            recorded: Map::new(),
        }
    }
}

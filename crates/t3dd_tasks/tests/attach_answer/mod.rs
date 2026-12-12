//! What an attach asked of a scheduler answered, kept for the test that reads it: written once
//! for the programs of tests that ask an attach from a task or a sink.

use std::sync::{Arc, Mutex};

use t3dd_tasks::TaskError;

/// What an attach asked of a scheduler answered: `None` until it was asked.
pub type AttachAnswer = Arc<Mutex<Option<Result<(), TaskError>>>>;

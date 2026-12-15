//! The servers the bench can play: written once, read by the measured program and by its command
//! (`#[path]`).

use crate::fields;

/// The servers of the bench, by the names of its settings: `rmcp` first, then the witnesses.
pub const SERVERS: [&str; 3] = [fields::RMCP, fields::BYTES, fields::SERIALIZE];

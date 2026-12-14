//! The ids of the series, which the measured program gives them and the command looks them up
//! by (`#[path]`): written once.

use std::fmt::Display;

/// The series of the requests of `kind` over `transport` in `mode`, with `tools` tools listed.
pub fn series_id(
    transport: impl Display,
    mode: impl Display,
    tools: impl Display,
    kind: impl Display,
) -> String {
    format!("{transport}/{mode}/{tools}/{kind}")
}

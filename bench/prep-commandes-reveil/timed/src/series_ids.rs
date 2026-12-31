//! The ids of the series, which the measured program gives them and the command looks them up
//! by (`#[path]`): written once.

use std::fmt::Display;

/// A paced series: the waker at `rate` Hz under `load`, waking `candidate`.
pub fn paced(load: impl Display, candidate: impl Display, rate: impl Display) -> String {
    format!("{load}/{candidate}/{rate}hz")
}

/// A contention series of `candidate`, on `threads` threads.
pub fn contention(candidate: impl Display, threads: impl Display) -> String {
    format!("contention/{candidate}/{threads}threads")
}

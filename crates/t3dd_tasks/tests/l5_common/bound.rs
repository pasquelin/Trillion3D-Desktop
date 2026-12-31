//! The run of every test of lot L5 under the bound of a test, apart from the rest of `l5_common` so
//! that a test program that needs only the run takes only it. The run under a bound is the one of
//! `tests/bound`, written once.

#[path = "../bound/mod.rs"]
mod shared;

pub use shared::within;

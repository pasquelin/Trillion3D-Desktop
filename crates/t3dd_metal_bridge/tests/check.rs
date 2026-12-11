//! The check of a fact of a test of the two programs without the harness, written once: included
//! as a module by each (`autotests = false` keeps it from being a program of its own).

/// A failure of a test, with `what`, unless `holds`.
pub(crate) fn check(holds: bool, what: &str) -> Result<(), String> {
    if holds { Ok(()) } else { Err(what.to_owned()) }
}

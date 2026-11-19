//! What the tests of this crate share: a test returns its failure instead of unwrapping.

use core::fmt::Debug;
use std::error::Error;

/// The outcome of a test: a failure says what went wrong.
pub(crate) type Outcome = Result<(), Box<dyn Error>>;

/// The error of `result`, or a failure when it was accepted.
pub(crate) fn refused<T: Debug, E>(result: Result<T, E>) -> Result<E, Box<dyn Error>> {
    match result {
        Ok(value) => Err(format!("accepted, should be refused: {value:?}").into()),
        Err(error) => Ok(error),
    }
}

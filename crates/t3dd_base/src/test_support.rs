//! What the tests of this crate share: a test returns its failure instead of unwrapping.

use core::fmt::Debug;
use std::error::Error;

/// The outcome of a test: a failure says what went wrong.
pub(crate) type Outcome = Result<(), Box<dyn Error>>;

/// Checks a list of values kept by hand next to the `match` of their texts.
///
/// What it holds: each value of `all` sits at the rank `rank_of` gives it; `all` holds
/// `variants` values; and the form named by a refused text quotes each value of `all`.
/// `rank_of` is a `match` without a wildcard, so a variant added to the type does not
/// compile until the test gives it a rank: that is the reminder to add it to the list.
///
/// What it does not hold: `variants` is typed by hand, beside the `match` but not tied to
/// it. A variant given a rank in the `match` and forgotten both in `all` and in
/// `variants` still passes: the test never meets that variant. Stable Rust cannot list a
/// type's variants by itself; only a macro declaring the type and its list together
/// would tie them, at the cost of declaring each public type of the interface through it.
pub(crate) fn check_keyword_list<T: Copy + Debug>(
    all: &[T],
    variants: usize,
    rank_of: fn(T) -> usize,
    text_of: fn(T) -> &'static str,
    refusal: Result<T, crate::BaseError>,
) -> Outcome {
    assert_eq!(all.len(), variants, "the list misses a value");
    for (at, value) in all.iter().enumerate() {
        assert_eq!(rank_of(*value), at, "{value:?} out of its place");
    }
    let expected = match refused(refusal)? {
        crate::BaseError::TextInvalid { expected } => expected,
        other => return Err(format!("refused, but not as unreadable text: {other:?}").into()),
    };
    for value in all {
        let quoted = format!("`{}`", text_of(*value));
        assert!(
            expected.contains(&quoted),
            "{quoted} missing from: {expected}"
        );
    }
    Ok(())
}

/// The error of `result`, or a failure when it was accepted.
pub(crate) fn refused<T: Debug, E>(result: Result<T, E>) -> Result<E, Box<dyn Error>> {
    match result {
        Ok(value) => Err(format!("accepted, should be refused: {value:?}").into()),
        Err(error) => Ok(error),
    }
}

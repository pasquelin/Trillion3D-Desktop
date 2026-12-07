//! What the tests share, and nothing the crate ships (docs/regles/07-conventions-rust.md, the
//! section on the test aids shared between crates; docs/design/core.md amendment 39 point 5):
//! for the tests of this crate, a test returns its failure instead of unwrapping; for the tests
//! of every crate, a generator of scattered numbers, the same on every machine, and the one wait
//! for a fact.

#[cfg(test)]
use core::fmt::Debug;
#[cfg(test)]
use std::error::Error;

/// The outcome of a test: a failure says what went wrong.
#[cfg(test)]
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
#[cfg(test)]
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
#[cfg(test)]
pub(crate) fn refused<T: Debug, E>(result: Result<T, E>) -> Result<E, Box<dyn Error>> {
    match result {
        Ok(value) => Err(format!("accepted, should be refused: {value:?}").into()),
        Err(error) => Ok(error),
    }
}

/// The next number of the generator of the kind xorshift held in `state`: enough to scatter the
/// cases of a test, the same on every machine (its shifts are its definition). `state` is never
/// 0: from 0 it stays 0.
pub fn scattered(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

/// Waits until `done` says true, `pause` between two looks, at most `limit`: whether it came. The
/// one wait for a fact of the tests of every crate: each gives its bound, past which a fault is
/// said (never a time the test measures), and its pause.
pub fn until_within(
    limit: core::time::Duration,
    pause: core::time::Duration,
    done: &mut dyn FnMut() -> bool,
) -> bool {
    let started = std::time::Instant::now();
    while !done() {
        if started.elapsed() > limit {
            return false;
        }
        std::thread::sleep(pause);
    }
    true
}

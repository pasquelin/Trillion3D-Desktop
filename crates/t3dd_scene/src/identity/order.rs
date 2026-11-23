//! The order of siblings (docs/design/scene.md §3.8): one key per child, a text compared byte
//! by byte over the digits `0-9A-Za-z`. Inserting between two siblings picks a key between
//! theirs, without renumbering anyone (fractional indexing, written here, without a
//! dependency). Two keys may be equal (two insertions at the same place, on two machines):
//! the identity of the objects then decides, and the order stays total and the same
//! everywhere.

use t3dd_base::BaseError;

/// The digits of an order key, in increasing order. The order of their bytes is the order of
/// the digits, so that a key compares as its text: a format constant, the same in every
/// version of the engine.
const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// The count of digits: the base of the keys.
const BASE: u32 = 62;

/// The form named by `base.text_invalid` when a key cannot be used.
const ORDER_KEY_FORM: &str =
    "an order key: digits `0-9A-Za-z`, the key before lower than the key after";

/// Where a new key lies.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OrderPlacement {
    /// Strictly between the two keys given.
    Between,
    /// No key lies strictly between (a key written by hand, `a` before `a0`): the new key is
    /// the key after, and the identities of the two siblings order them.
    Tied,
}

/// Whether `text` is an order key: digits of `0-9A-Za-z` only; the empty key (an absent
/// `order`) is the lowest.
pub fn is_order_key(text: &str) -> bool {
    text.bytes().all(|byte| digit(byte).is_some())
}

/// The value of a digit.
fn digit(byte: u8) -> Option<u32> {
    match byte {
        b'0'..=b'9' => Some(u32::from(byte - b'0')),
        b'A'..=b'Z' => Some(u32::from(byte - b'A') + 10),
        b'a'..=b'z' => Some(u32::from(byte - b'a') + 36),
        _ => None,
    }
}

/// The digit of a value under `BASE`.
fn digit_byte(value: u32) -> u8 {
    usize::try_from(value)
        .ok()
        .and_then(|at| DIGITS.get(at))
        .copied()
        .unwrap_or(b'0')
}

/// Writes into `out` (emptied first) a key that sorts after `before` and before `after`
/// (`None`: after every key). The key never ends with the lowest digit, so that a key always
/// fits before it, and it is as short as the room allows. Refused, `out` empty, when a key is
/// not an order key or `before` is not lower than `after`.
pub fn order_key_between(
    before: &str,
    after: Option<&str>,
    out: &mut String,
) -> Result<OrderPlacement, BaseError> {
    out.clear();
    let invalid = BaseError::TextInvalid {
        expected: ORDER_KEY_FORM,
    };
    let ordered = after.is_none_or(|after| before < after);
    if !is_order_key(before) || !after.is_none_or(is_order_key) || !ordered {
        return Err(invalid);
    }
    let low = before.as_bytes();
    let mut high = after.map(str::as_bytes);
    let mut at = 0;
    // The digits both keys share, the key before read with lowest digits past its end.
    if let Some(bound) = high {
        loop {
            let Some(&shared) = bound.get(at) else {
                // The key after is the key before followed by lowest digits only: nothing
                // lies between.
                out.clear();
                out.push_str(after.unwrap_or_default());
                return Ok(OrderPlacement::Tied);
            };
            if low.get(at).copied().unwrap_or(b'0') != shared {
                break;
            }
            out.push(char::from(shared));
            at += 1;
        }
    }
    loop {
        let low_digit = low.get(at).copied().and_then(digit).unwrap_or(0);
        let high_digit = high
            .and_then(|bound| bound.get(at))
            .copied()
            .and_then(digit)
            .unwrap_or(BASE);
        if high_digit.saturating_sub(low_digit) > 1 {
            out.push(char::from(digit_byte((low_digit + high_digit) / 2)));
            return Ok(OrderPlacement::Between);
        }
        // Adjacent digits: the shorter key after, when it is longer than this digit, or the
        // digit before and a key past it, now without a bound above.
        if let Some(bound) = high
            && bound.len() > at + 1
        {
            out.push(char::from(digit_byte(high_digit)));
            return Ok(OrderPlacement::Between);
        }
        out.push(char::from(digit_byte(low_digit)));
        high = None;
        at += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn between(before: &str, after: Option<&str>) -> Result<String, BaseError> {
        let mut out = String::new();
        order_key_between(before, after, &mut out)?;
        Ok(out)
    }

    #[test]
    fn keys_fall_between_their_neighbours() -> Result<(), BaseError> {
        assert_eq!(between("", None)?, "V");
        assert_eq!(between("V", None)?, "k");
        assert_eq!(between("", Some("V"))?, "F");
        assert_eq!(between("a", Some("b"))?, "aV");
        assert_eq!(between("a0V", Some("a1"))?, "a0k");
        assert_eq!(between("z", None)?, "zV");
        for (before, after) in [("a", "b"), ("", "1"), ("a0V", "a0W"), ("zz", "zzz1")] {
            let key = between(before, Some(after))?;
            assert!(
                before < key.as_str() && key.as_str() < after,
                "{before} {key} {after}"
            );
            assert!(!key.ends_with('0'));
        }
        Ok(())
    }

    #[test]
    fn no_room_gives_a_tie_and_wrong_keys_are_refused() {
        let mut out = String::new();
        assert_eq!(
            order_key_between("a", Some("a0"), &mut out),
            Ok(OrderPlacement::Tied)
        );
        assert_eq!(out, "a0");
        assert!(order_key_between("b", Some("a"), &mut out).is_err());
        assert!(order_key_between("a-b", None, &mut out).is_err());
        assert!(out.is_empty());
        assert!(is_order_key("") && is_order_key("a0V") && !is_order_key("a b"));
    }
}

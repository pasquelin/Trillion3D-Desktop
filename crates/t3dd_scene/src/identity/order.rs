//! The order of siblings (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md §3.8, §8): one key per child, a text compared
//! byte by byte over the digits `0-9A-Za-z`. Inserting between two siblings picks a key
//! between theirs, without renumbering anyone (fractional indexing, written here, without a
//! dependency).
//!
//! A key is an **integer head of variable length**, then a fraction: the first digit of the
//! head gives its length (`a` to `z`: two to twenty-seven digits, the positive integers; `Z`
//! to `A`: the negative ones), so that adding always at the end, or always at the start,
//! moves to the next integer and lengthens the key as a logarithm, never one digit per key.
//! Between two keys of the same integer, the fraction takes a digit between theirs.
//!
//! A key written by hand may follow no such form, or hold other bytes: it is kept, and a key
//! next to it is still found, by its bytes alone. Two keys may be equal, or no key may lie
//! between two (`a` before `a0`): the placement says so (`Tied`), the identities of the
//! siblings order them, and the edition that inserts gives the tied siblings new keys.

/// Fixed (format): the digits of an order key, in increasing order. The order of their bytes is
/// the order of the digits, so that a key compares as its text: the same in every version of
/// the engine.
const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// The count of digits: the base of the keys.
const BASE: usize = DIGITS.len();

/// The value of the digit `A`, after the decimal digits.
const UPPER_START: usize = (b'9' - b'0') as usize + 1;

/// The value of the digit `a`, after the decimal digits and the capital letters.
const LOWER_START: usize = UPPER_START + (b'Z' - b'A') as usize + 1;

/// Fixed (format): the length of the shortest integer, its head and one digit (`a0`).
const SHORTEST_INTEGER: usize = 2;

/// The lowest digit: a fraction never ends with it, so that a key always fits before.
const ZERO: u8 = b'0';

/// The middle digit: what a fraction takes when nothing bounds it above.
const MIDDLE: u8 = b'V';

/// The key of the integer zero: the first key of an empty list of siblings.
const INTEGER_ZERO: &str = "a0";

/// The head of the lowest integer: `A`, then twenty-six lowest digits. No key is below it.
const LOWEST_HEAD: u8 = b'A';

/// The length of the lowest integer, its head included: the longest of the heads `A` to `Z`.
const LOWEST_LENGTH: usize = (b'Z' - LOWEST_HEAD) as usize + SHORTEST_INTEGER;

/// Where a new key lies.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OrderPlacement {
    /// Strictly between the two keys given.
    Between,
    /// No key lies strictly between (two equal keys, or `a` before `a0`): the new key is the
    /// key after, and the identities of the siblings order them.
    Tied,
    /// The keys of the siblings around that place were renewed, in the order they had — the
    /// siblings tied there, and every group above taken in until the keys fit — and the new
    /// key lies among them; `Document::renewed_order_keys` gives every key renewed.
    Renewed,
}

/// Whether `text` is an order key: digits of `0-9A-Za-z` only; the empty key (an absent
/// `order`) is the lowest.
pub fn is_order_key(text: &str) -> bool {
    text.bytes().all(|byte| digit(byte).is_some())
}

/// The value of a digit.
fn digit(byte: u8) -> Option<usize> {
    match byte {
        b'0'..=b'9' => Some(usize::from(byte - b'0')),
        b'A'..=b'Z' => Some(usize::from(byte - b'A') + UPPER_START),
        b'a'..=b'z' => Some(usize::from(byte - b'a') + LOWER_START),
        _ => None,
    }
}

/// The digit of a value under `BASE`.
fn digit_byte(value: usize) -> u8 {
    DIGITS.get(value).copied().unwrap_or(ZERO)
}

/// Writes into `out` (emptied first) a key that sorts after `before` (empty: no key before)
/// and before `after` (`None`: after every key). Two keys of the form of this module give a
/// key of that form, as short as the room allows; any other key is used by its bytes alone.
/// The key made is always of the digits `0-9A-Za-z`. `Tied` when no such key lies strictly
/// between: `out` is then the key after.
pub fn order_key_between(before: &str, after: Option<&str>, out: &mut String) -> OrderPlacement {
    out.clear();
    if let Some(after) = after
        && before >= after
    {
        out.push_str(after);
        return OrderPlacement::Tied;
    }
    let low = (!before.is_empty()).then_some(before);
    if low.is_none_or(is_shaped) && after.is_none_or(is_shaped) && shaped_between(low, after, out) {
        return OrderPlacement::Between;
    }
    out.clear();
    bytes_between(before, after, out)
}

// ---- keys of the form: an integer head, then a fraction ----

/// The length of the integer whose head is `head`.
fn integer_length(head: u8) -> Option<usize> {
    match head {
        b'a'..=b'z' => Some(usize::from(head - b'a') + SHORTEST_INTEGER),
        b'A'..=b'Z' => Some(usize::from(b'Z' - head) + SHORTEST_INTEGER),
        _ => None,
    }
}

/// The integer head of `key`, when it has one whole.
fn integer_part(key: &str) -> Option<&str> {
    let length = integer_length(*key.as_bytes().first()?)?;
    key.get(..length)
}

/// Whether `key` has the form of this module: digits only, an integer head of its length, a
/// fraction that does not end with the lowest digit, above the lowest integer.
fn is_shaped(key: &str) -> bool {
    let Some(integer) = integer_part(key) else {
        return false;
    };
    let fraction = key.get(integer.len()..).unwrap_or_default();
    is_order_key(key) && !fraction.ends_with(char::from(ZERO)) && !is_lowest(integer)
}

/// Whether `integer` is the lowest integer.
fn is_lowest(integer: &str) -> bool {
    let bytes = integer.as_bytes();
    bytes.len() == LOWEST_LENGTH
        && bytes.first() == Some(&LOWEST_HEAD)
        && bytes.iter().skip(1).all(|&byte| byte == ZERO)
}

/// Writes the key between `low` and `high` (both of the form, `low` < `high`); `false` when
/// the integers run out (past `z` and twenty-six highest digits, or below the lowest).
fn shaped_between(low: Option<&str>, high: Option<&str>, out: &mut String) -> bool {
    match (low, high) {
        (None, None) => {
            out.push_str(INTEGER_ZERO);
            true
        }
        (None, Some(high)) => {
            // A key of the form is never of the lowest integer: there is always one below.
            let Some(integer) = integer_part(high) else {
                return false;
            };
            if high.len() > integer.len() {
                // The integer alone sorts before the key with its fraction.
                out.push_str(integer);
                true
            } else {
                step_integer(integer, false, out)
            }
        }
        (Some(low), None) => {
            let Some(integer) = integer_part(low) else {
                return false;
            };
            if step_integer(integer, true, out) {
                return true;
            }
            out.clear();
            out.push_str(integer);
            fraction_between(low.get(integer.len()..).unwrap_or_default(), None, out)
        }
        (Some(low), Some(high)) => {
            let (Some(low_integer), Some(high_integer)) = (integer_part(low), integer_part(high))
            else {
                return false;
            };
            let low_fraction = low.get(low_integer.len()..).unwrap_or_default();
            if low_integer == high_integer {
                out.push_str(low_integer);
                let high_fraction = high.get(high_integer.len()..).unwrap_or_default();
                return fraction_between(low_fraction, Some(high_fraction), out);
            }
            if step_integer(low_integer, true, out) && out.as_str() < high {
                return true;
            }
            out.clear();
            out.push_str(low_integer);
            fraction_between(low_fraction, None, out)
        }
    }
}

/// Writes into `out` the integer after (`up`) or before `integer`; `false` past the ends.
fn step_integer(integer: &str, up: bool, out: &mut String) -> bool {
    let Some((&head, digits)) = integer.as_bytes().split_first() else {
        return false;
    };
    let mut buffer = [0_u8; LOWEST_LENGTH];
    let Some(stepped) = buffer.get_mut(..digits.len()) else {
        return false;
    };
    stepped.copy_from_slice(digits);
    let mut carry = true;
    for byte in stepped.iter_mut().rev() {
        let value = digit(*byte).unwrap_or(0);
        if up && value + 1 < BASE {
            *byte = digit_byte(value + 1);
            carry = false;
            break;
        }
        if !up && value > 0 {
            *byte = digit_byte(value - 1);
            carry = false;
            break;
        }
        *byte = if up { ZERO } else { digit_byte(BASE - 1) };
    }
    let stepped = core::str::from_utf8(stepped).unwrap_or_default();
    if !carry {
        out.push(char::from(head));
        out.push_str(stepped);
        return true;
    }
    // The digits overflowed: the next head, one digit more or less.
    let shorter = stepped
        .get(..stepped.len().saturating_sub(1))
        .unwrap_or_default();
    match (up, head) {
        (true, b'Z') => out.push_str(INTEGER_ZERO),
        (true, b'z') | (false, LOWEST_HEAD) => return false,
        (false, b'a') => out.push_str("Zz"),
        (true, _) => {
            let next = head + 1;
            out.push(char::from(next));
            if next > b'a' {
                out.push_str(stepped);
                out.push(char::from(ZERO));
            } else {
                out.push_str(shorter);
            }
        }
        (false, _) => {
            let next = head - 1;
            out.push(char::from(next));
            if next < b'Z' {
                out.push_str(stepped);
                out.push(char::from(digit_byte(BASE - 1)));
            } else {
                out.push_str(shorter);
            }
        }
    }
    true
}

/// Appends to `out` a fraction between `low` and `high` (`None`: no bound above), both
/// fractions of the form (no trailing lowest digit, `low` < `high`); `false` when no fraction
/// lies between.
fn fraction_between(low: &str, high: Option<&str>, out: &mut String) -> bool {
    let low = low.as_bytes();
    let mut high = high.map(str::as_bytes);
    let mut at = 0;
    if let Some(bound) = high {
        // The digits both share, the fraction below read with lowest digits past its end.
        loop {
            let Some(&shared) = bound.get(at) else {
                return false;
            };
            if low.get(at).copied().unwrap_or(ZERO) != shared {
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
            out.push(char::from(digit_byte(low_digit.midpoint(high_digit))));
            return true;
        }
        // Adjacent digits: the bound above, cut after this digit, when what follows it there
        // holds a digit other than the lowest; otherwise the digit below and, from there, no
        // bound above.
        if let Some(bound) = high
            && bound
                .get(at + 1..)
                .is_some_and(|rest| rest.iter().any(|&byte| byte != ZERO))
        {
            out.push(char::from(digit_byte(high_digit)));
            return true;
        }
        out.push(char::from(digit_byte(low_digit)));
        high = None;
        at += 1;
    }
}

// ---- any other key: by its bytes alone ----

/// Writes into `out` a key between `low` and `high` by their bytes: `Tied` (and `high`) when
/// none lies between.
fn bytes_between(low: &str, high: Option<&str>, out: &mut String) -> OrderPlacement {
    // A key made stays of the digits: a key before that holds another byte is cut there, the
    // byte replaced by the lowest digit above it (`a_1`: `aa`), which sorts after it.
    if let Some(at) = low.bytes().position(|byte| digit(byte).is_none()) {
        let above = low
            .as_bytes()
            .get(at)
            .and_then(|&byte| DIGITS.iter().find(|&&digit| digit > byte));
        if let (Some(&above), Some(kept)) = (above, low.get(..at)) {
            out.push_str(kept);
            out.push(char::from(above));
            if high.is_none_or(|high| out.as_str() < high) {
                return OrderPlacement::Between;
            }
        }
        out.clear();
        out.push_str(high.unwrap_or(low));
        return OrderPlacement::Tied;
    }
    let Some(high) = high else {
        // Any key that starts with the key before, and goes on, sorts after it.
        out.push_str(low);
        out.push(char::from(MIDDLE));
        return OrderPlacement::Between;
    };
    let Some(rest) = high.strip_prefix(low) else {
        // The two differ inside the key before, which is lower there: it may go on.
        out.push_str(low);
        out.push(char::from(MIDDLE));
        return OrderPlacement::Between;
    };
    // The key before is the start of the key after: the room lies under the rest.
    out.push_str(low);
    for &byte in rest.as_bytes() {
        let under = DIGITS.iter().filter(|&&digit| digit < byte).count();
        if under > 1 {
            out.push(char::from(digit_byte(0_usize.midpoint(under))));
            return OrderPlacement::Between;
        }
        if byte > ZERO {
            // Only the lowest digit lies under: it, then anything after it.
            out.push(char::from(ZERO));
            out.push(char::from(MIDDLE));
            return OrderPlacement::Between;
        }
        if byte < ZERO {
            break;
        }
        out.push(char::from(ZERO));
    }
    out.clear();
    // Only lowest digits under the rest: the key after without its last character, when it
    // is longer by two or more, still lies above the key before (`a`, `a00`: `a0`).
    if high.chars().count() > low.chars().count() + 1
        && let Some((last, _)) = high.char_indices().next_back()
        && let Some(cut) = high.get(..last)
        && cut > low
    {
        out.push_str(cut);
        return OrderPlacement::Between;
    }
    out.push_str(high);
    OrderPlacement::Tied
}

#[cfg(test)]
mod tests {
    use super::*;

    fn between(before: &str, after: Option<&str>) -> (OrderPlacement, String) {
        let mut out = String::new();
        let placement = order_key_between(before, after, &mut out);
        (placement, out)
    }

    fn key(before: &str, after: Option<&str>) -> String {
        between(before, after).1
    }

    #[test]
    fn keys_of_the_form_step_their_integer_then_their_fraction() {
        assert_eq!(key("", None), "a0");
        assert_eq!(key("a0", None), "a1");
        assert_eq!(key("az", None), "b00");
        assert_eq!(key("", Some("a0")), "Zz");
        assert_eq!(key("a0", Some("a1")), "a0V");
        assert_eq!(key("a0", Some("a0V")), "a0F");
        assert_eq!(key("a0", Some("b00")), "a1");
        assert_eq!(key("a1", Some("b00")), "a2");
        assert_eq!(key("az", Some("b00")), "azV");
        // `b0` has no whole integer (`b` heads three digits): used by its bytes.
        assert_eq!(key("a0", Some("b0")), "a0V");
        for (before, after) in [("a0", "a1"), ("a0V", "a0W"), ("Zz", "a0"), ("a0", "a01")] {
            let found = key(before, Some(after));
            assert!(
                before < found.as_str() && found.as_str() < after,
                "{before} {found} {after}"
            );
            assert!(is_shaped(&found), "{found}");
        }
    }

    #[test]
    fn adding_at_an_end_lengthens_the_key_as_a_logarithm() {
        let mut last = String::new();
        let mut first = String::new();
        for _ in 0..1000 {
            last = key(&last, None);
            first = key("", (!first.is_empty()).then_some(first.as_str()));
        }
        assert!(last.len() <= 3, "{last}");
        assert!(first.len() <= 3, "{first}");
    }

    #[test]
    fn other_keys_are_used_by_their_bytes() {
        // The key after without its last character.
        assert_eq!(
            between("a", Some("a00")),
            (OrderPlacement::Between, "a0".to_owned())
        );
        // A key outside the digits, before and after.
        assert_eq!(
            between("a_1", None),
            (OrderPlacement::Between, "aa".to_owned())
        );
        let (placement, found) = between("a_1", Some("b"));
        assert_eq!(placement, OrderPlacement::Between);
        assert!("a_1" < found.as_str() && found.as_str() < "b");
        assert!(is_order_key(&found), "{found}");
        // Above the lowest digit over `_`, no key of the digits lies under the key after.
        assert_eq!(
            between("a_1", Some("a5")),
            (OrderPlacement::Tied, "a5".to_owned())
        );
        let (placement, found) = between("x", Some("x5"));
        assert_eq!(placement, OrderPlacement::Between);
        assert!("x" < found.as_str() && found.as_str() < "x5");
        // No room, equal keys: tied, the key after given.
        assert_eq!(
            between("a", Some("a0")),
            (OrderPlacement::Tied, "a0".to_owned())
        );
        assert_eq!(
            between("a0", Some("a0")),
            (OrderPlacement::Tied, "a0".to_owned())
        );
        assert!(is_order_key("") && is_order_key("a0V") && !is_order_key("a b"));
    }
}

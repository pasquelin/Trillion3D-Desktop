//! The characters an instruction of a pattern reads, as a set of intervals of scalar values,
//! and the sequences of bytes that write exactly those characters in UTF-8: an automaton over
//! the bytes of a text then reads whole characters only, and a search that starts in the middle
//! of a character finds nothing.

use super::PatternError;
use super::syntax::{Inst, Shorthand};

/// A set of characters: intervals of scalar values, sorted, apart from one another.
pub(crate) type CharSet = Vec<(u32, u32)>;

/// One sequence of UTF-8: for each byte of a character, the interval of its values.
pub(crate) type ByteSequence = Vec<(u8, u8)>;

/// Fixed (standard): the characters `.` does not match, and that end a line in the syntax of
/// the pattern (ECMAScript, which JSON Schema takes): line feed, carriage return, line
/// separator, paragraph separator.
const LINE_TERMINATORS: [char; 4] = ['\n', '\r', '\u{2028}', '\u{2029}'];

/// Fixed (standard): the white space of `\s`, as the syntax of the pattern defines it: tab,
/// line feed, line tabulation, form feed, carriage return, space, no-break space, ogham space,
/// the spaces U+2000 to U+200A, line and paragraph separators, narrow no-break space, medium
/// mathematical space, ideographic space and the byte order mark.
const PATTERN_SPACES: [(char, char); 10] = [
    ('\t', '\r'),
    (' ', ' '),
    ('\u{A0}', '\u{A0}'),
    ('\u{1680}', '\u{1680}'),
    ('\u{2000}', '\u{200A}'),
    ('\u{2028}', '\u{2029}'),
    ('\u{202F}', '\u{202F}'),
    ('\u{205F}', '\u{205F}'),
    ('\u{3000}', '\u{3000}'),
    ('\u{FEFF}', '\u{FEFF}'),
];

/// Fixed (standard): the digits of `\d`.
const PATTERN_DIGITS: [(char, char); 1] = [('0', '9')];

/// Fixed (standard): the characters of a word, `\w`: ASCII letters, digits and `_`.
const PATTERN_WORD: [(char, char); 4] = [('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')];

/// Fixed (standard): the surrogates, scalar values no text holds.
const SURROGATES: (u32, u32) = (0xD800, 0xDFFF);

/// Fixed (standard): the greatest scalar value UTF-8 writes on one, two and three bytes.
const LONGEST_OF_EACH_LENGTH: [u32; 3] = [0x7F, 0x7FF, 0xFFFF];

/// Fixed (standard): the bits of a character each continuation byte of UTF-8 carries.
const CONTINUATION_BITS: u32 = 6;

/// Fixed (standard): the most bytes UTF-8 writes a character on.
const UTF8_MOST: usize = 4;

/// The intervals of `ranges` as a set: sorted, those that touch or overlap made one.
fn normalized(mut ranges: CharSet) -> CharSet {
    ranges.sort_unstable();
    let mut set: CharSet = Vec::with_capacity(ranges.len());
    for (low, high) in ranges {
        match set.last_mut() {
            Some(last) if low <= last.1.saturating_add(1) => last.1 = last.1.max(high),
            _ => set.push((low, high)),
        }
    }
    set
}

/// Every scalar value up to `char::MAX` that `set` leaves out.
fn complement(set: &[(u32, u32)]) -> CharSet {
    let mut out = Vec::with_capacity(set.len() + 1);
    let mut next = 0;
    for &(low, high) in set {
        if low > next {
            out.push((next, low - 1));
        }
        next = high + 1;
    }
    let last = u32::from(char::MAX);
    if next <= last {
        out.push((next, last));
    }
    out
}

/// `set` without the surrogates, which no character is.
fn without_surrogates(set: CharSet) -> CharSet {
    let (first, last) = SURROGATES;
    let mut out = Vec::with_capacity(set.len() + 1);
    for (low, high) in set {
        if high < first || low > last {
            out.push((low, high));
            continue;
        }
        if low < first {
            out.push((low, first - 1));
        }
        if high > last {
            out.push((last + 1, high));
        }
    }
    out
}

/// The intervals of `ranges` as scalar values.
fn scalars(ranges: &[(char, char)]) -> impl Iterator<Item = (u32, u32)> + '_ {
    ranges
        .iter()
        .map(|&(low, high)| (u32::from(low), u32::from(high)))
}

/// The characters of `class`.
fn shorthand_set(class: Shorthand) -> CharSet {
    let ranges: &[(char, char)] = match class {
        Shorthand::Digit => &PATTERN_DIGITS,
        Shorthand::Word => &PATTERN_WORD,
        Shorthand::Space => &PATTERN_SPACES,
    };
    normalized(scalars(ranges).collect())
}

/// The characters of `class`, or those it leaves out when `negated`.
fn shorthand_or_negation(class: Shorthand, negated: bool) -> CharSet {
    let set = shorthand_set(class);
    if negated { complement(&set) } else { set }
}

/// The characters `inst` reads, the intervals of its classes in `intervals`; `None` for an
/// instruction that reads none. A class whose intervals are not all in `intervals` is refused as
/// classes too big rather than read as empty: the program writes each class from intervals it
/// holds, so this never happens, and should it, no verdict would be wrong.
pub(crate) fn char_set(
    inst: Inst,
    intervals: &[(char, char)],
) -> Result<Option<CharSet>, PatternError> {
    let set = match inst {
        Inst::Char(c) => vec![(u32::from(c), u32::from(c))],
        Inst::Any => {
            let terminators = LINE_TERMINATORS.map(|c| (u32::from(c), u32::from(c)));
            complement(&normalized(terminators.to_vec()))
        }
        Inst::Shorthand { class, negated } => shorthand_or_negation(class, negated),
        Inst::Class {
            first,
            count,
            shorthands,
            negated_shorthands,
            negated,
        } => {
            let first = usize::from(first);
            let own = intervals
                .get(first..first + usize::from(count))
                .ok_or(PatternError::Intervals)?;
            let mut ranges: CharSet = scalars(own).collect();
            for class in Shorthand::ALL {
                if shorthands & class.bit() != 0 {
                    ranges.extend(shorthand_or_negation(class, false));
                }
                if negated_shorthands & class.bit() != 0 {
                    ranges.extend(shorthand_or_negation(class, true));
                }
            }
            let set = normalized(ranges);
            if negated { complement(&set) } else { set }
        }
        Inst::Split(..) | Inst::Jump(_) | Inst::Start | Inst::End | Inst::Match => return Ok(None),
    };
    Ok(Some(without_surrogates(set)))
}

/// The bytes of `c` in UTF-8, and how many.
fn encoded(c: char) -> ([u8; UTF8_MOST], usize) {
    let mut bytes = [0; UTF8_MOST];
    let length = c.encode_utf8(&mut bytes).len();
    (bytes, length)
}

/// Where the interval `(low, high)` of characters of one length in UTF-8 splits, so that each
/// part is written by one sequence of intervals of bytes: `None` when it is already.
fn split_point(low: u32, high: u32, length: usize) -> Option<u32> {
    let continuations = u32::try_from(length).ok()?.checked_sub(1)?;
    (1..=continuations).find_map(|rank| {
        let tail = (1 << (CONTINUATION_BITS * rank)) - 1;
        if low & !tail == high & !tail {
            None
        } else if low & tail != 0 {
            Some(low | tail)
        } else if high & tail != tail {
            Some((high & !tail) - 1)
        } else {
            None
        }
    })
}

/// The sequences of intervals of bytes that write exactly the characters of `set` in UTF-8.
pub(crate) fn sequences(set: &[(u32, u32)]) -> Vec<ByteSequence> {
    let mut out = Vec::new();
    // The intervals still to write, the first on top.
    let mut pending: CharSet = set.iter().rev().copied().collect();
    while let Some((low, high)) = pending.pop() {
        if let Some(&longest) = LONGEST_OF_EACH_LENGTH
            .iter()
            .find(|&&longest| low <= longest && longest < high)
        {
            pending.push((longest + 1, high));
            pending.push((low, longest));
            continue;
        }
        // The set holds no surrogate, and an interval splits within its bounds: both are
        // characters.
        let (Some(low_char), Some(high_char)) = (char::from_u32(low), char::from_u32(high)) else {
            continue;
        };
        let (low_bytes, length) = encoded(low_char);
        if let Some(at) = split_point(low, high, length) {
            pending.push((at + 1, high));
            pending.push((low, at));
            continue;
        }
        let (high_bytes, _) = encoded(high_char);
        out.push(
            low_bytes
                .iter()
                .zip(&high_bytes)
                .take(length)
                .map(|(&low, &high)| (low, high))
                .collect(),
        );
    }
    out
}

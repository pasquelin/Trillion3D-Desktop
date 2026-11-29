//! The patterns of texts (`#[reflect(pattern = "…")]`, `text_pattern!`), checked while a value
//! is read.
//!
//! A pattern is written in the syntax of the regular expressions of JSON Schema, in their
//! strict (unicode) mode, which the schemas of the commands carry as is, and has their
//! meaning: it is **searched** in the text, anchored only by `^` and `$`. The reflection
//! checks the subset below, the one the fields of the engine need; any other pattern stops the
//! compilation of the crate that writes it:
//!
//! - characters, `.` (any but a line terminator), classes `[a-z_]`, `[^…]`, the
//!   shorthands `\d`, `\w`, `\s` and their negations, inside or outside a class;
//! - escapes of a character of the syntax (`\.`, `\(`, `\/`…; `\-` too, in a class only)
//!   and `\n`, `\r`, `\t`, `\f`, `\v`;
//! - groups `(…)` and `(?:…)`, alternatives `|`, anchors `^` and `$`;
//! - repetitions `*`, `+`, `?`, `{n}`, `{n,}`, `{n,m}`, greedy or lazy (the same verdict).
//!
//! Left out: back references, look-around, word boundaries, classes of properties,
//! escapes by code. As in the strict mode, a `]` or a `}` alone is refused, as is the
//! escape of a letter or a sign that has no meaning.
//!
//! A pattern is compiled when the crate that writes it compiles (`t3dd_reflect_macros`), into
//! a deterministic automaton over the bytes of a text, minimal, placed in a `static`: a
//! `TextPattern`. Checking a text reads one row of its table per byte: its time is linear in
//! the length of the text whatever the pattern, it compiles nothing, keeps nothing from one
//! text to the next, allocates nothing and holds nothing on the stack beyond its own frame.
//! The form of the tables is that of `pattern_tables.rs`.

use core::fmt;

use crate::pattern_tables::{
    BYTE_VALUES, DEAD_ROW, END_COLUMNS, FOUND_ROW, PATTERN_TABLE_ENTRIES_MOST,
};

/// A pattern of texts, compiled when the crate that writes it compiles: its text as written,
/// and the tables of its automaton. Made by `text_pattern!` or by `#[reflect(pattern = "…")]`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TextPattern {
    /// The pattern, as written.
    text: &'static str,
    /// The class of each value of a byte.
    classes: &'static [u8; BYTE_VALUES],
    /// The next states: a row per state, a column per class, then the end of the text; each
    /// state its row times `stride`.
    next: &'static [u16],
    /// The starting state.
    start: u16,
    /// The width of a row.
    stride: u16,
}

impl TextPattern {
    /// The pattern, as written: what the catalog, the schema of a command and a refusal show.
    pub const fn text(&self) -> &'static str {
        self.text
    }

    /// Whether the pattern is found in `text`. Per byte, a read of its class, a read of the
    /// next state and one comparison; at the end of the text, a read of the column of the end.
    /// Nothing allocated, nothing prepared, nothing kept.
    pub fn matches(&self, text: &str) -> bool {
        let stride = usize::from(self.stride);
        // The dead and the found states are the two smallest: one comparison tells both.
        let found = FOUND_ROW * stride;
        let mut state = usize::from(self.start);
        for &byte in text.as_bytes() {
            let class = usize::from(self.classes[usize::from(byte)]);
            state = usize::from(self.next[state + class]);
            if state <= found {
                return state == found;
            }
        }
        usize::from(self.next[state + stride - END_COLUMNS]) == found
    }

    /// The pattern `text` from the tables of its automaton, as the derivation writes them;
    /// `None` when they do not have their form: a table of next states not empty, a whole
    /// number of rows of `stride`, at most `PATTERN_TABLE_ENTRIES_MOST` entries, the dead and the
    /// found rows first, each looping on itself; every state and the start a row of the table;
    /// every class before the column of the end. Not to be called by hand: `text_pattern!`
    /// writes the call.
    #[doc(hidden)]
    pub const fn from_tables(
        text: &'static str,
        classes: &'static [u8; BYTE_VALUES],
        next: &'static [u16],
        start: u16,
        stride: u16,
    ) -> Option<Self> {
        // Widening casts: exact.
        let width = stride as usize;
        if width <= END_COLUMNS
            || next.len() < (FOUND_ROW + 1) * width
            || !next.len().is_multiple_of(width)
            || next.len() > PATTERN_TABLE_ENTRIES_MOST
            || !is_state(start, width, next.len())
        {
            return None;
        }
        let end_column = width - END_COLUMNS;
        let mut byte = 0;
        while byte < BYTE_VALUES {
            if classes[byte] as usize >= end_column {
                return None;
            }
            byte += 1;
        }
        let mut at = 0;
        while at < next.len() {
            if !is_state(next[at], width, next.len()) {
                return None;
            }
            at += 1;
        }
        let (dead, found) = (DEAD_ROW * width, FOUND_ROW * width);
        let mut column = 0;
        while column < width {
            if next[dead + column] as usize != dead || next[found + column] as usize != found {
                return None;
            }
            column += 1;
        }
        Some(Self {
            text,
            classes,
            next,
            start,
            stride,
        })
    }
}

/// Whether `state` is a row of a table of `entries` rows of `width`.
const fn is_state(state: u16, width: usize, entries: usize) -> bool {
    // Widening cast: exact.
    let state = state as usize;
    state.is_multiple_of(width) && state < entries
}

impl fmt::Debug for TextPattern {
    /// The text of the pattern alone.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("TextPattern").field(&self.text).finish()
    }
}

/// The pattern `text`, compiled when the crate that writes it compiles: a `&'static
/// TextPattern`, usable in a constant, as a descriptor written by hand takes it
/// (`FieldDesc::with_pattern`). A pattern outside the subset, or too big, stops the
/// compilation, at its text.
///
/// ```
/// use t3dd_reflect::{FieldDesc, TextPattern, text_pattern};
///
/// const NAME: &TextPattern = text_pattern!("^[a-z]+$");
/// const FIELD: FieldDesc = FieldDesc::of::<String>("name").with_pattern(NAME);
///
/// assert!(NAME.matches("menu") && !NAME.matches("Menu"));
/// assert_eq!(FIELD.pattern.map(TextPattern::text), Some("^[a-z]+$"));
/// ```
#[macro_export]
macro_rules! text_pattern {
    ($text:literal) => {
        $crate::derive_support::compiled_text_pattern!($crate, $text)
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_search_like_json_schema() {
        assert!(text_pattern!("a").matches("cat"));
        assert!(!text_pattern!("^a").matches("cat"));
        assert!(text_pattern!("^c").matches("cat"));
        assert!(text_pattern!("t$").matches("cat"));
        assert!(!text_pattern!("^ca$").matches("cat"));
        assert!(text_pattern!("").matches("anything"));
        assert!(text_pattern!("^$").matches(""));
        assert!(!text_pattern!("^$").matches("x"));
    }

    #[test]
    fn classes_and_repetitions() {
        let name = text_pattern!("^[a-z][a-z0-9_]*(\\.[a-z][a-z0-9_]*)*$");
        for good in ["menu", "menu.start", "a1.b_2.c"] {
            assert!(name.matches(good), "{good}");
        }
        for bad in ["", "Menu", "menu.", ".menu", "menu..a", "a-b"] {
            assert!(!name.matches(bad), "{bad}");
        }
        // Short enough for the least program capacity the build setting admits.
        let decimal = text_pattern!("^-?[0-9]{1,3}$");
        assert!(decimal.matches("-123"));
        assert!(!decimal.matches("1234"));
        let digits = text_pattern!("^\\d{2,}$");
        assert!(digits.matches("42") && !digits.matches("4"));
        let three = text_pattern!("^a{3}$");
        assert!(three.matches("aaa") && !three.matches("aa"));
        let pairs = text_pattern!("^(a|cd)+$");
        assert!(pairs.matches("acda") && !pairs.matches("acdc"));
        let group = text_pattern!("^(?:x|y)?z$");
        assert!(group.matches("z") && group.matches("yz"));
        let no_digit = text_pattern!("^[^0-9]+$");
        assert!(no_digit.matches("abc") && !no_digit.matches("a1"));
        assert!(text_pattern!("^\\w+\\s\\w+$").matches("hello world"));
        let word = text_pattern!("^[\\w-]+$");
        assert!(word.matches("a-b_c") && !word.matches("a b"));
        let not_digit = text_pattern!("^[\\D]+$");
        assert!(not_digit.matches("ab") && !not_digit.matches("a1"));
        let any = text_pattern!("^.$");
        assert!(any.matches("é") && !any.matches("\n"));
        assert!(text_pattern!("^a+?$").matches("aaa"));
        assert!(text_pattern!("^[a-]$").matches("-") && text_pattern!("^[-a]$").matches("-"));
        let dash = text_pattern!("^[a\\-z]$");
        assert!(dash.matches("-") && !dash.matches("b"));
        let dot = text_pattern!("^a\\.b$");
        assert!(dot.matches("a.b") && !dot.matches("axb"));
        assert!(text_pattern!("^\\/\\{\\}\\]$").matches("/{}]"));
        assert!(text_pattern!("^[}{[]+$").matches("}{["));
    }

    #[test]
    fn no_exponential_search() {
        // A pattern that makes a search by trial and error take exponential time.
        let text = "a".repeat(10_000);
        assert!(!text_pattern!("^(a*)*b$").matches(&text));
        assert!(text_pattern!("^(a|aa)+$").matches(&text));
    }

    /// Every byte in the first class.
    static ONE_CLASS: [u8; BYTE_VALUES] = [0; BYTE_VALUES];

    /// One byte in the column of the end.
    static PAST_THE_CLASSES: [u8; BYTE_VALUES] = {
        let mut classes = [0; BYTE_VALUES];
        // Widening cast: exact.
        classes[b'x' as usize] = 1;
        classes
    };

    /// A table of more entries than a table holds, its dead and found rows in place.
    static TOO_LONG: [u16; PATTERN_TABLE_ENTRIES_MOST + 2] = {
        let mut next = [0; PATTERN_TABLE_ENTRIES_MOST + 2];
        next[2] = 2;
        next[3] = 2;
        next
    };

    /// Tables refused: the classes, the next states, the start, the width of a row, and why.
    type Refused = (
        &'static [u8; BYTE_VALUES],
        &'static [u16],
        u16,
        u16,
        &'static str,
    );

    #[test]
    fn tables_out_of_their_bounds_are_refused() {
        // Rows of two: one class, then the end. A byte, any, is found; nothing is not.
        let any_byte = TextPattern::from_tables("", &ONE_CLASS, &[0, 0, 2, 2, 2, 0], 4, 2);
        assert!(any_byte.is_some_and(|pattern| pattern.matches("x") && !pattern.matches("")));
        // The longest table there may be.
        let longest = TOO_LONG.split_at(PATTERN_TABLE_ENTRIES_MOST).0;
        assert!(TextPattern::from_tables("", &ONE_CLASS, longest, 0, 2).is_some());
        let refused: [Refused; 13] = [
            (&ONE_CLASS, &[], 0, 2, "an empty table"),
            (&ONE_CLASS, &[0, 0, 2, 2], 0, 0, "rows of no width"),
            (&ONE_CLASS, &[0, 2], 0, 1, "rows without a class"),
            (&ONE_CLASS, &[0, 0], 0, 2, "no found row"),
            (&ONE_CLASS, &[0, 0, 2, 2, 2], 0, 2, "a row cut short"),
            (
                &ONE_CLASS,
                &TOO_LONG,
                0,
                2,
                "more entries than a table holds",
            ),
            (
                &ONE_CLASS,
                &[0, 0, 2, 2, 3, 0],
                4,
                2,
                "a state inside a row",
            ),
            (
                &ONE_CLASS,
                &[0, 0, 2, 2, 6, 0],
                4,
                2,
                "a state past the table",
            ),
            (
                &ONE_CLASS,
                &[0, 0, 2, 2, 2, 0],
                3,
                2,
                "a start inside a row",
            ),
            (
                &ONE_CLASS,
                &[0, 0, 2, 2, 2, 0],
                6,
                2,
                "a start past the table",
            ),
            (
                &PAST_THE_CLASSES,
                &[0, 0, 2, 2, 2, 0],
                4,
                2,
                "a class in the column of the end",
            ),
            (
                &ONE_CLASS,
                &[2, 0, 2, 2, 2, 0],
                4,
                2,
                "a dead row that does not loop",
            ),
            (
                &ONE_CLASS,
                &[0, 0, 0, 2, 2, 0],
                4,
                2,
                "a found row that does not loop",
            ),
        ];
        for (classes, next, start, stride, why) in refused {
            assert_eq!(
                TextPattern::from_tables("", classes, next, start, stride),
                None,
                "{why}"
            );
        }
    }

    #[test]
    fn its_text_is_all_it_shows() {
        assert_eq!(
            format!("{:?}", text_pattern!("^[a-z]+$")),
            "TextPattern(\"^[a-z]+$\")"
        );
    }
}

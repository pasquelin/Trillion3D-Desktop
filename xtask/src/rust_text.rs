//! What the tools read in the text of a Rust source without parsing it, written once: the
//! mark of a line comment and of an inner attribute, and the follower of the strings of a text
//! read character by character.

/// What opens a comment to the end of its line, outside a string: the check's.
pub use conformity_check::layout::LINE_COMMENT;

/// What starts an inner attribute, spaces left out: an attribute of the module it starts.
pub const INNER_ATTRIBUTE: &str = "#![";

/// What opens and closes a string, and what escapes a character in it.
const QUOTE: char = '"';
const ESCAPE: char = '\\';

/// Follows the strings of a text, read character by character.
#[derive(Default)]
pub struct Strings {
    /// Whether the last character read is inside a string, before its closing quote.
    open: bool,
    /// Whether the last character read, inside a string, escapes the next.
    escaped: bool,
}

impl Strings {
    /// Whether `character`, the next of the text, belongs to a string, quotes included.
    pub fn holds(&mut self, character: char) -> bool {
        if self.open {
            if self.escaped {
                self.escaped = false;
            } else if character == ESCAPE {
                self.escaped = true;
            } else if character == QUOTE {
                self.open = false;
            }
            true
        } else {
            self.open = character == QUOTE;
            self.open
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_string_holds_its_quotes_and_an_escaped_quote() {
        let text = r#"a"b\"c"d"#;
        let mut strings = Strings::default();
        let held: String = text
            .chars()
            .map(|character| if strings.holds(character) { 's' } else { '.' })
            .collect();
        assert_eq!(held, ".ssssss.");
    }
}

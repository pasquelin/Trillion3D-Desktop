//! The words of a line, as the vocabulary check compares them: a word is a run of letters and
//! digits; it is cut around each run of digits and at each change of case (`fooBar` is `foo` and
//! `bar`, `GPUDevice` is `gpu` and `device`, `XObject` is `x` and `object`). Each word is kept in
//! lower case. Words next to each other may make one name: glued, or cut by one `_` or one `-`,
//! they are joined (`foo_bar`, `foo-bar` and `FooBar` are `foobar`); cut by one space, they keep it
//! (`Foo Bar` is `foo bar`).
//!
//! The words of a line live in one [`Words`], filled again for each line: its text and its bounds
//! are buffers that keep their room, so that reading the lines of a file allocates nothing once
//! they are large enough.

use crate::vocabulary_patterns::LONGEST_JOIN;

/// Whether `character` may stand in an identifier.
pub fn is_identifier_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_' || character == '-'
}

/// Where one word lies.
#[derive(Clone, Copy, Debug)]
struct Bounds {
    /// Where it starts and ends in the joined text.
    start: usize,
    end: usize,
    /// Its first character in the line, from 1.
    column: usize,
    /// Whether it may make one name with the word before it.
    near: bool,
}

/// The words of one line: joined, in lower case, with nothing between them but the space alone that
/// cuts two of them, and where each lies. Words that follow each other are a slice of that one
/// text.
#[derive(Debug, Default)]
pub struct Words {
    text: String,
    words: Vec<Bounds>,
}

impl Words {
    /// Cuts `line` into its words, in place of the words held: the buffers keep their room.
    pub fn fill(&mut self, line: &str) {
        self.text.clear();
        self.words.clear();
        // The last character read of the line, and the one before it.
        let (mut farther, mut before): (Option<char>, Option<char>) = (None, None);
        let mut characters = line.chars().enumerate().peekable();
        while let Some((at, character)) = characters.next() {
            let after = characters.peek().map(|(_, after)| *after);
            if character.is_alphanumeric() {
                let glued = before.is_some_and(char::is_alphanumeric);
                if !glued || before.is_some_and(|before| cut_between(before, character, after)) {
                    // One separator alone, right after a word, leaves the two words near.
                    let near = glued
                        || (farther.is_some_and(char::is_alphanumeric)
                            && before.is_some_and(|before| matches!(before, '_' | '-' | ' ')));
                    if near && before == Some(' ') {
                        self.text.push(' ');
                    }
                    self.words.push(Bounds {
                        start: self.text.len(),
                        end: self.text.len(),
                        column: at + 1,
                        near,
                    });
                }
                self.text.extend(character.to_lowercase());
                if let Some(word) = self.words.last_mut() {
                    word.end = self.text.len();
                }
            }
            farther = before;
            before = Some(character);
        }
    }

    /// The first word that is a name, alone or joined with the words after it, as `is_name` says:
    /// its place in the line, in characters from 1.
    pub fn column_of(&self, is_name: impl Fn(&str) -> bool) -> Option<usize> {
        let first = (0..self.words.len()).find(|at| self.runs(*at).any(&is_name))?;
        self.words.get(first).map(|word| word.column)
    }

    /// The word at `at`, then that word joined with the one, then the two after it, as long as
    /// they are near.
    fn runs(&self, at: usize) -> impl Iterator<Item = &str> {
        (0..LONGEST_JOIN).map_while(move |more| {
            let start = self.words.get(at)?.start;
            let last = self.words.get(at + more)?;
            if more > 0 && !last.near {
                return None;
            }
            self.text.get(start..last.end)
        })
    }
}

/// Whether a word ends between `before` and `character`, which `after` follows.
fn cut_between(before: char, character: char, after: Option<char>) -> bool {
    let digits_change = before.is_ascii_digit() != character.is_ascii_digit();
    // `fooBar`: a capital after a small letter.
    let lower_to_upper = before.is_ascii_lowercase() && character.is_ascii_uppercase();
    // `GPUDevice`: the last capital of a run starts the next word, when a small letter follows it.
    let run_ends = before.is_ascii_uppercase()
        && character.is_ascii_uppercase()
        && after.is_some_and(|after| after.is_ascii_lowercase());
    digits_change || lower_to_upper || run_ends
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words of `line`, each with the words joined to it.
    fn runs(words: &mut Words, line: &str) -> Vec<Vec<String>> {
        words.fill(line);
        (0..words.words.len())
            .map(|at| words.runs(at).map(str::to_owned).collect())
            .collect()
    }

    /// The words of `line`, alone.
    fn texts(line: &str) -> Vec<String> {
        runs(&mut Words::default(), line)
            .into_iter()
            .filter_map(|runs| runs.into_iter().next())
            .collect()
    }

    #[test]
    fn a_line_is_cut_at_its_separators_digits_and_cases() {
        assert_eq!(texts("fooBar"), ["foo", "bar"]);
        assert_eq!(texts("GPUDevice"), ["gpu", "device"]);
        assert_eq!(texts("XObject"), ["x", "object"]);
        assert_eq!(texts("t3dd_parts-gi"), ["t", "3", "dd", "parts", "gi"]);
        assert_eq!(texts("XE5, l'Été"), ["xe", "5", "l", "été"]);
        assert!(texts(" -- ").is_empty());
    }

    #[test]
    fn near_words_are_joined_three_at_most() {
        let mut words = Words::default();
        assert_eq!(
            runs(&mut words, "a_b c-D  e.f"),
            [
                vec!["a", "ab", "ab c"],
                vec!["b", "b c", "b cd"],
                vec!["c", "cd"],
                vec!["d"],
                vec!["e"],
                vec!["f"],
            ]
        );
    }

    #[test]
    fn a_name_is_placed_by_its_first_word() {
        let mut words = Words::default();
        words.fill("é, xFoo_bar");
        assert_eq!(words.column_of(|name| name == "foobar"), Some(5));
        assert_eq!(words.column_of(|name| name == "oobar"), None);
    }

    /// The same buffers, filled again, give the words of the new line alone: a long one, then a
    /// short one, then the long one again (fifth review of LT4, F1).
    #[test]
    fn words_filled_again_hold_the_new_line_alone() {
        let long = "aLongLine_withMany-wordsInIt";
        let mut words = Words::default();
        let first = runs(&mut words, long);
        let room = (words.text.capacity(), words.words.capacity());
        assert_eq!(runs(&mut words, "xY"), [vec!["x", "xy"], vec!["y"]]);
        // The text holds the new line alone, and the buffers keep their room.
        assert_eq!(words.text, "xy");
        assert_eq!((words.text.capacity(), words.words.capacity()), room);
        assert_eq!(runs(&mut words, long), first);
        assert!(runs(&mut words, "").is_empty());
    }
}

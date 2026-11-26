//! The words of an identifier, as the vocabulary check compares them: an identifier is a run of
//! letters, digits, `_` and `-`; it is cut at each `_` and `-`, around each run of digits, and
//! at each change of case (`fooBar` is `foo` and `bar`, `GPUDevice` is `gpu` and `device`,
//! `XObject` is `x` and `object`). Each word is kept in lower case.
//!
//! The words of an identifier live in one [`Words`], filled again for each identifier: its text
//! and its bounds are buffers that keep their room, so that reading the identifiers of a file
//! allocates nothing once they are large enough.

/// Whether `character` may stand in an identifier.
pub fn is_identifier_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_' || character == '-'
}

/// The identifiers of `text`, each with its byte offset.
pub fn identifiers(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut rest = text;
    let mut offset = 0;
    std::iter::from_fn(move || {
        let start = rest.find(is_identifier_char)?;
        let after = rest.get(start..)?;
        let length = after
            .find(|character: char| !is_identifier_char(character))
            .unwrap_or(after.len());
        let found = after.get(..length)?;
        let at = offset + start;
        rest = after.get(length..)?;
        offset = at + length;
        Some((at, found))
    })
}

/// Where one word lies in the joined text of its identifier.
#[derive(Clone, Copy, Debug)]
struct Bounds {
    /// Where it starts and ends.
    start: usize,
    end: usize,
    /// Where the words glued to it by a change of case end.
    glued_end: usize,
    /// Whether it follows the word before it by a change of case, with nothing between them
    /// (`Bar` in `FooBar`); false for the first word of a part.
    joined_by_case: bool,
}

/// The words of one identifier: its words joined, in lower case and without their
/// separators, and where each lies. What follows a word, or what is glued to it, is a slice of
/// that one text.
#[derive(Debug, Default)]
pub struct Words {
    text: String,
    words: Vec<Bounds>,
}

impl Words {
    /// Cuts `identifier` into its words, in place of the words held: the buffers keep their
    /// room.
    pub fn fill(&mut self, identifier: &str) {
        self.text.clear();
        self.words.clear();
        for part in identifier.split(['_', '-']) {
            // Read by bytes: every cut lies next to an ASCII byte, so on a character boundary.
            let bytes = part.as_bytes();
            let mut start = 0;
            let mut joined = false;
            for at in 1..=bytes.len() {
                let cut = match (bytes.get(at - 1), bytes.get(at)) {
                    (Some(before), Some(after)) => {
                        let digits_change = before.is_ascii_digit() != after.is_ascii_digit();
                        // `fooBar`: a capital after a small letter.
                        let lower_to_upper =
                            before.is_ascii_lowercase() && after.is_ascii_uppercase();
                        // `GPUDevice`: the last capital of a run starts the next word, when a
                        // small letter follows it.
                        let run_ends = before.is_ascii_uppercase()
                            && after.is_ascii_uppercase()
                            && bytes.get(at + 1).is_some_and(u8::is_ascii_lowercase);
                        if digits_change {
                            Some(false)
                        } else if lower_to_upper || run_ends {
                            Some(true)
                        } else {
                            None
                        }
                    }
                    (Some(_), None) => Some(false),
                    _ => None,
                };
                if let Some(by_case) = cut {
                    let word_start = self.text.len();
                    self.text.push_str(part.get(start..at).unwrap_or_default());
                    if let Some(word) = self.text.get_mut(word_start..) {
                        word.make_ascii_lowercase();
                    }
                    self.words.push(Bounds {
                        start: word_start,
                        end: self.text.len(),
                        glued_end: 0,
                        joined_by_case: joined,
                    });
                    start = at;
                    joined = by_case;
                }
            }
        }
        // From the last word back: a word's glued words end where the next word starts, unless
        // that word is glued to it too.
        let mut end = self.text.len();
        for word in self.words.iter_mut().rev() {
            word.glued_end = end;
            if !word.joined_by_case {
                end = word.start;
            }
        }
    }

    /// How many words the identifier has.
    pub fn count(&self) -> usize {
        self.words.len()
    }

    /// The word at `at`, in lower case; empty past the last one.
    pub fn word(&self, at: usize) -> &str {
        self.slice(at, |word| (word.start, word.end))
    }

    /// The words from the word at `at`, joined; empty past the last one.
    pub fn after_word(&self, at: usize) -> &str {
        self.slice(at, |word| (word.start, self.text.len()))
    }

    /// The word at `at` and the words glued to it by a change of case that follow it (`G` and
    /// `Bar` in `GBar_x`), joined.
    pub fn glued(&self, at: usize) -> &str {
        self.slice(at, |word| (word.start, word.glued_end))
    }

    /// Whether the word at `at` follows the word before it by a change of case.
    pub fn joined_by_case(&self, at: usize) -> bool {
        self.words.get(at).is_some_and(|word| word.joined_by_case)
    }

    /// The text between the two bounds `range` gives for the word at `at`.
    fn slice(&self, at: usize, range: impl Fn(&Bounds) -> (usize, usize)) -> &str {
        self.words
            .get(at)
            .map(range)
            .and_then(|(start, end)| self.text.get(start..end))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(identifier: &str) -> Vec<String> {
        let mut words = Words::default();
        words.fill(identifier);
        (0..words.count())
            .map(|at| words.word(at).to_owned())
            .collect()
    }

    #[test]
    fn an_identifier_is_cut_at_its_separators_digits_and_cases() {
        assert_eq!(texts("fooBar"), ["foo", "bar"]);
        assert_eq!(texts("GPUDevice"), ["gpu", "device"]);
        assert_eq!(texts("XObject"), ["x", "object"]);
        assert_eq!(texts("t3dd_parts-gi"), ["t", "3", "dd", "parts", "gi"]);
        assert_eq!(texts("XE5"), ["xe", "5"]);
        assert_eq!(texts("AGpu"), ["a", "gpu"]);
        let mut words = Words::default();
        words.fill("FooBar_x");
        let joined: Vec<bool> = (0..words.count())
            .map(|at| words.joined_by_case(at))
            .collect();
        assert_eq!(joined, [false, true, false]);
        words.fill("xFooBar_bazQux");
        assert_eq!(words.glued(0), "xfoobar");
        assert_eq!(words.glued(2), "bar");
        assert_eq!(words.glued(3), "bazqux");
        assert_eq!(words.after_word(2), "barbazqux");
        assert_eq!(words.after_word(5), "");
    }

    /// The same buffers, filled again, give the words of the new identifier alone: a long one,
    /// then a short one, then the long one again (fifth review of LT4, F1).
    #[test]
    fn words_filled_again_hold_the_new_identifier_alone() {
        let mut words = Words::default();
        words.fill("aLongIdentifier_withMany-wordsInIt");
        let long: Vec<String> = (0..words.count())
            .map(|at| words.glued(at).to_owned())
            .collect();
        let room = (words.text.capacity(), words.words.capacity());
        words.fill("xY");
        // The text holds the new identifier alone, and the buffers keep their room.
        assert_eq!(words.text, "xy");
        assert_eq!((words.text.capacity(), words.words.capacity()), room);
        assert_eq!(words.count(), 2);
        assert_eq!((words.word(0), words.word(1)), ("x", "y"));
        assert_eq!(words.after_word(0), "xy");
        assert_eq!(words.glued(0), "xy");
        words.fill("aLongIdentifier_withMany-wordsInIt");
        let again: Vec<String> = (0..words.count())
            .map(|at| words.glued(at).to_owned())
            .collect();
        assert_eq!(long, again);
        words.fill("");
        assert_eq!(words.count(), 0);
    }

    #[test]
    fn identifiers_are_runs_of_their_characters() {
        let found: Vec<(usize, &str)> = identifiers("a.b_c (d-e) é f").collect();
        assert_eq!(found, [(0, "a"), (2, "b_c"), (7, "d-e"), (15, "f")]);
    }
}

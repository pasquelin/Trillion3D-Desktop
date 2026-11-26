//! The words of an identifier, as the vocabulary check compares them: an identifier is a run of
//! letters, digits, `_` and `-`; it is cut at each `_` and `-`, around each run of digits, and
//! at each change of case (`fooBar` is `foo` and `bar`, `GPUDevice` is `gpu` and `device`,
//! `XObject` is `x` and `object`). Each word is kept in lower case.

/// One word of an identifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    /// The word, in lower case.
    pub text: String,
    /// Whether it follows the word before it by a change of case, with nothing between them
    /// (`Bar` in `FooBar`); false for the first word of a part.
    pub joined_by_case: bool,
}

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

/// The words of `identifier`.
pub fn words(identifier: &str) -> Vec<Word> {
    let mut found = Vec::new();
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
                    let lower_to_upper = before.is_ascii_lowercase() && after.is_ascii_uppercase();
                    // `GPUDevice`: the last capital of a run starts the next word, when a small
                    // letter follows it.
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
                found.push(Word {
                    text: part.get(start..at).unwrap_or_default().to_ascii_lowercase(),
                    joined_by_case: joined,
                });
                start = at;
                joined = by_case;
            }
        }
    }
    found
}

/// The words of an identifier joined once, with where each starts in the joined text: what
/// follows a word, or what is glued to it, is a slice of that one text, never a text of its own.
pub struct Joined {
    /// The words, joined.
    text: String,
    /// Where each word starts in `text`, and where the words glued to it by a change of case
    /// end.
    bounds: Vec<(usize, usize)>,
}

impl Joined {
    /// The words `words`, joined.
    pub fn of(words: &[Word]) -> Self {
        let mut text = String::with_capacity(words.iter().map(|word| word.text.len()).sum());
        let mut bounds = Vec::with_capacity(words.len());
        for word in words {
            bounds.push((text.len(), 0));
            text.push_str(&word.text);
        }
        // From the last word back: a word's glued words end where the next word starts, unless
        // that word is glued to it too.
        let mut end = text.len();
        for (at, word) in words.iter().enumerate().rev() {
            if let Some((start, glued_end)) = bounds.get_mut(at) {
                *glued_end = end;
                if !word.joined_by_case {
                    end = *start;
                }
            }
        }
        Self { text, bounds }
    }

    /// The words from the word at `at`, joined; empty past the last one.
    pub fn from(&self, at: usize) -> &str {
        self.bounds
            .get(at)
            .and_then(|(start, _)| self.text.get(*start..))
            .unwrap_or_default()
    }

    /// The word at `at` and the words glued to it by a change of case that follow it (`G` and
    /// `Bar` in `GBar_x`), joined.
    pub fn glued(&self, at: usize) -> &str {
        self.bounds
            .get(at)
            .and_then(|(start, end)| self.text.get(*start..*end))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(identifier: &str) -> Vec<String> {
        words(identifier)
            .into_iter()
            .map(|word| word.text)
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
        let joined: Vec<bool> = words("FooBar_x")
            .into_iter()
            .map(|word| word.joined_by_case)
            .collect();
        assert_eq!(joined, [false, true, false]);
        let joined = Joined::of(&words("xFooBar_bazQux"));
        assert_eq!(joined.glued(0), "xfoobar");
        assert_eq!(joined.glued(2), "bar");
        assert_eq!(joined.glued(3), "bazqux");
        assert_eq!(joined.from(2), "barbazqux");
        assert_eq!(joined.from(5), "");
    }

    #[test]
    fn identifiers_are_runs_of_their_characters() {
        let found: Vec<(usize, &str)> = identifiers("a.b_c (d-e) é f").collect();
        assert_eq!(found, [(0, "a"), (2, "b_c"), (7, "d-e"), (15, "f")]);
    }
}

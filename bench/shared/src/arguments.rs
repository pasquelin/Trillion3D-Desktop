//! The command line of a timed program of the benches, read one way for every program: a mode
//! (the part to run), then `--name value` pairs, each name once; a value read as text, a number,
//! a flag or a list; and a setting given and never read refused ([`Args::finish`]).

use crate::list_items;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::str::FromStr;

/// What a word of a command line is to the reader of that line ([`read_words`]).
pub(crate) enum WordKind {
    /// It takes the word that follows it as its value.
    Valued,
    /// It stands alone, without a value.
    Flag,
}

/// The words of a command line `words`, each with its value (empty for a flag), in the order
/// given: `kind` says what each word is, or why it is refused; a valued word with no word after
/// it, and a word given twice, are refused. The one rule of a command line of the timed
/// programs, for [`Args`] and for `TimedLaunch`.
pub(crate) fn read_words(
    words: impl IntoIterator<Item = String>,
    kind: &dyn Fn(&str) -> Result<WordKind, String>,
) -> Result<Vec<(String, String)>, String> {
    let mut words = words.into_iter();
    let mut given: Vec<(String, String)> = Vec::new();
    while let Some(word) = words.next() {
        let value = match kind(&word)? {
            WordKind::Flag => String::new(),
            WordKind::Valued => words
                .next()
                .ok_or_else(|| format!("{word} needs a value"))?,
        };
        if given.iter().any(|(seen, _)| *seen == word) {
            return Err(format!("{word} given twice"));
        }
        given.push((word, value));
    }
    Ok(given)
}

/// The refusal of a launch that lacks the word `word` (`--params`), which it needs: one message
/// for every timed program.
pub(crate) fn needed(word: &str) -> String {
    format!("{word} is needed")
}

/// The pairs `--name value` of `words`, each name once: refused, said by a text, when a word is
/// not a `--name`, when a name has no value, or when a name is given twice ([`read_words`]).
fn named_values(
    words: impl IntoIterator<Item = String>,
) -> Result<HashMap<String, String>, String> {
    let pairs = read_words(words, &|word| {
        if word.starts_with("--") {
            Ok(WordKind::Valued)
        } else {
            Err(format!("expected --<name>, read '{word}'"))
        }
    })?;
    Ok(pairs
        .into_iter()
        .map(|(word, value)| {
            let name = word.strip_prefix("--").unwrap_or(&word).to_owned();
            (name, value)
        })
        .collect())
}

/// `text`, the value of `--name`, read as a `T`, the spaces around it left out: the one reading of
/// a value of a command line of the timed programs, refused with the same message everywhere.
pub fn read_value<T: FromStr>(name: &str, text: &str) -> Result<T, String> {
    read_word_value(&format!("--{name}"), text)
}

/// `text`, the value of the word `word` written whole (`--name`), read as a `T`: [`read_value`],
/// for `TimedLaunch`, which keeps its words with their dashes.
pub(crate) fn read_word_value<T: FromStr>(word: &str, text: &str) -> Result<T, String> {
    text.trim()
        .parse()
        .map_err(|_| format!("{word}: cannot read '{text}'"))
}

/// What a list holds when it holds nothing: the empty text, or this one, which a shell keeps.
pub const EMPTY_LIST: &str = "-";

/// The items of a list given on a command line ([`list_items`]): none when `text` is empty or
/// [`EMPTY_LIST`], which only a command line admits.
pub(crate) fn word_list(text: &str) -> impl Iterator<Item = &str> {
    let trimmed = text.trim();
    let empty = trimmed.is_empty() || trimmed == EMPTY_LIST;
    list_items(text).filter(move |_| !empty)
}

/// The command line of a timed program: its mode, then its settings by name. Each setting read
/// is marked: [`Args::finish`] refuses one given and never read, a setting the result would say
/// it used and did not.
pub struct Args {
    mode: String,
    given: HashMap<String, String>,
    read: RefCell<BTreeSet<String>>,
}

impl Args {
    /// Reads `words` (the program's name left out): the mode first, never a `--name`, then the
    /// pairs.
    pub fn parse(words: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut words = words.into_iter();
        let mode = words
            .next()
            .filter(|word| !word.starts_with("--"))
            .ok_or("a mode is needed before the settings")?;
        let given = named_values(words)?;
        Ok(Self {
            mode,
            given,
            read: RefCell::new(BTreeSet::new()),
        })
    }

    /// The mode.
    pub fn mode(&self) -> &str {
        &self.mode
    }

    /// The value of `--name`, or `None` when it is not given.
    pub fn optional(&self, name: &str) -> Option<&str> {
        let value = self.given.get(name)?;
        self.read.borrow_mut().insert(name.to_owned());
        Some(value)
    }

    /// The value of `--name`.
    pub fn text(&self, name: &str) -> Result<&str, String> {
        self.optional(name)
            .ok_or_else(|| needed(&format!("--{name}")))
    }

    /// The value of `--name`, read as a `T`.
    pub fn value<T: FromStr>(&self, name: &str) -> Result<T, String> {
        read_value(name, self.text(name)?)
    }

    /// The value of `--name`, `yes` or `no`.
    pub fn flag(&self, name: &str) -> Result<bool, String> {
        match self.text(name)? {
            "yes" => Ok(true),
            "no" => Ok(false),
            other => Err(format!("--{name} must be yes or no, not '{other}'")),
        }
    }

    /// The value of `--name`, a list separated by commas, each item trimmed; empty when the value
    /// is empty or [`EMPTY_LIST`].
    pub fn list(&self, name: &str) -> Result<Vec<String>, String> {
        Ok(word_list(self.text(name)?).map(str::to_owned).collect())
    }

    /// The value of `--name`, a list separated by commas ([`Args::list`]), each item read as a
    /// `T`.
    pub fn values<T: FromStr>(&self, name: &str) -> Result<Vec<T>, String> {
        let text = self.text(name)?;
        word_list(text).map(|item| read_value(name, item)).collect()
    }

    /// [`Args::values`], or `None` when `--name` is not given.
    pub fn optional_values<T: FromStr>(&self, name: &str) -> Result<Option<Vec<T>>, String> {
        self.optional(name)
            .map(|text| word_list(text).map(|item| read_value(name, item)).collect())
            .transpose()
    }

    /// Fails when a setting was given and never read.
    pub fn finish(&self) -> Result<(), String> {
        let read = self.read.borrow();
        let mut left: Vec<&str> = self
            .given
            .keys()
            .filter(|name| !read.contains(*name))
            .map(String::as_str)
            .collect();
        if left.is_empty() {
            return Ok(());
        }
        left.sort_unstable();
        Err(format!("settings given and not read: {}", left.join(", ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &[&str]) -> Vec<String> {
        line.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn pairs_are_read_once_each_and_values_as_numbers() {
        let values = named_values(words(&["--a", "1", "--b", " 2 "]));
        assert_eq!(values.as_ref().map(HashMap::len), Ok(2));
        let b = values
            .ok()
            .and_then(|v| v.get("b").cloned())
            .unwrap_or_default();
        assert_eq!(read_value::<u32>("b", &b), Ok(2));
        assert!(read_value::<u32>("b", "two").is_err());
        assert!(named_values(words(&["--a"])).is_err());
        assert!(named_values(words(&["a", "1"])).is_err());
        assert_eq!(
            named_values(words(&["--a", "1", "--a", "2"])),
            Err("--a given twice".to_owned())
        );
        assert_eq!(
            named_values(words(&["--a"])),
            Err("--a needs a value".to_owned())
        );
        // One pair of dashes taken off, never more: `----a` stays its own name.
        let kept = named_values(words(&["--a", "1", "----a", "2"]));
        assert!(kept.is_ok_and(|v| v.contains_key("a") && v.contains_key("--a")));
    }

    #[test]
    fn settings_are_read_as_asked_and_all() {
        let parsed = Args::parse(words(&["wake", "--a", "1,2", "--b", "yes", "--c", "-"]));
        let Ok(args) = parsed else {
            panic!("{parsed:?}", parsed = parsed.err());
        };
        assert_eq!(args.mode(), "wake");
        assert_eq!(args.values::<u64>("a"), Ok(vec![1, 2]));
        assert_eq!(args.flag("b"), Ok(true));
        assert!(args.finish().is_err(), "--c is not read");
        assert_eq!(args.list("c"), Ok(Vec::new()));
        assert_eq!(args.optional_values::<u64>("d"), Ok(None));
        assert!(args.text("d").is_err());
        assert!(args.finish().is_ok());
    }

    #[test]
    fn a_mode_comes_before_the_settings() {
        assert!(Args::parse(words(&["--a", "1"])).is_err());
        assert!(Args::parse(Vec::new()).is_err());
        assert!(Args::parse(words(&["wake", "--a"])).is_err());
    }
}

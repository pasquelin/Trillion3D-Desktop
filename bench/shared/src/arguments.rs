//! The command line of a timed program of the benches: `--name value` pairs, each name once, and
//! a value read as a number, written once. What a program does with its pairs (a mode or a part
//! before them, a value taken once or read again, its lists) stays its own.

use std::collections::HashMap;
use std::str::FromStr;

/// The pairs `--name value` of `words`, each name once: refused, said by a text, when a word is
/// not a `--name`, when a name has no value, or when a name is given twice.
pub fn named_values(
    words: impl IntoIterator<Item = String>,
) -> Result<HashMap<String, String>, String> {
    let mut words = words.into_iter();
    let mut values = HashMap::new();
    while let Some(word) = words.next() {
        let name = word
            .strip_prefix("--")
            .ok_or_else(|| format!("expected --<name>, read '{word}'"))?;
        let value = words
            .next()
            .ok_or_else(|| format!("--{name} needs a value"))?;
        if values.insert(name.to_owned(), value).is_some() {
            return Err(format!("--{name} given twice"));
        }
    }
    Ok(values)
}

/// `text`, the value of `--name`, read as a `T`, the spaces around it left out.
pub fn read_value<T: FromStr>(name: &str, text: &str) -> Result<T, String> {
    text.trim()
        .parse()
        .map_err(|_| format!("--{name}: cannot read '{text}'"))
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
        assert!(named_values(words(&["--a", "1", "--a", "2"])).is_err());
    }
}

//! The command line of the probe: a part, then `--name value` pairs, each read once.

use std::collections::HashMap;
use std::str::FromStr;

/// The settings given to a part. Each is taken by the part that reads it; one left over
/// is an error ([`Args::finish`]): a setting given and never read would be a setting the
/// result says it used and did not.
pub struct Args {
    given: HashMap<String, String>,
}

impl Args {
    /// The part and its settings.
    pub fn parse(words: &[String]) -> Result<(String, Args), String> {
        let mut words = words.iter();
        let part = words
            .next()
            .filter(|w| !w.starts_with("--"))
            .ok_or("usage: prep-ordonnanceur-probe <part> --output <file> [--<name> <value>]...")?
            .clone();
        let mut given = HashMap::new();
        while let Some(word) = words.next() {
            let name = word
                .strip_prefix("--")
                .ok_or_else(|| format!("expected --<name>, read '{word}'"))?;
            let value = words
                .next()
                .ok_or_else(|| format!("--{name} needs a value"))?;
            if given.insert(name.to_owned(), value.clone()).is_some() {
                return Err(format!("--{name} given twice"));
            }
        }
        Ok((part, Args { given }))
    }

    /// The setting `name`, as text.
    pub fn text(&mut self, name: &str) -> Result<String, String> {
        self.given
            .remove(name)
            .ok_or_else(|| format!("--{name} is missing"))
    }

    /// The setting `name`, as text, or `None` when not given.
    pub fn optional(&mut self, name: &str) -> Option<String> {
        self.given.remove(name)
    }

    /// The setting `name`, read as a `T`.
    pub fn value<T: FromStr>(&mut self, name: &str) -> Result<T, String> {
        let text = self.text(name)?;
        text.parse()
            .map_err(|_| format!("--{name}: cannot read '{text}'"))
    }

    /// The setting `name`, a list separated by commas, each item read as a `T`.
    pub fn list<T: FromStr>(&mut self, name: &str) -> Result<Vec<T>, String> {
        let text = self.text(name)?;
        split_list(name, &text)
    }

    /// The setting `name` as [`Args::list`] reads it, or `None` when not given.
    pub fn optional_list<T: FromStr>(&mut self, name: &str) -> Result<Option<Vec<T>>, String> {
        self.optional(name)
            .map(|text| split_list(name, &text))
            .transpose()
    }

    /// The setting `name`, `yes` or `no`.
    pub fn flag(&mut self, name: &str) -> Result<bool, String> {
        match self.text(name)?.as_str() {
            "yes" => Ok(true),
            "no" => Ok(false),
            other => Err(format!("--{name} must be yes or no, not '{other}'")),
        }
    }

    /// Fails when a setting was given and not read.
    pub fn finish(self) -> Result<(), String> {
        if self.given.is_empty() {
            return Ok(());
        }
        let mut left: Vec<String> = self.given.into_keys().collect();
        left.sort();
        Err(format!("settings given and not read: {}", left.join(", ")))
    }
}

/// `text`, the value of `--name`, split at its commas, each item read as a `T`; empty, no item.
fn split_list<T: FromStr>(name: &str, text: &str) -> Result<Vec<T>, String> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    text.split(',')
        .map(|item| {
            item.trim()
                .parse()
                .map_err(|_| format!("--{name}: cannot read '{item}'"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|w| (*w).to_owned()).collect()
    }

    #[test]
    fn settings_are_read_once_and_all() {
        let parsed = Args::parse(&words(&["wake", "--a", "1,2", "--b", "yes"]));
        assert!(parsed.is_ok());
        let Ok((part, mut args)) = parsed else {
            return;
        };
        assert_eq!(part, "wake");
        assert_eq!(args.list::<u64>("a"), Ok(vec![1, 2]));
        assert!(args.list::<u64>("a").is_err());
        assert_eq!(args.flag("b"), Ok(true));
        assert!(args.finish().is_ok());
    }

    #[test]
    fn a_setting_left_over_is_an_error() {
        let parsed = Args::parse(&words(&["wake", "--a", "1"]));
        assert!(parsed.is_ok_and(|(_, args)| args.finish().is_err()));
        assert!(Args::parse(&words(&["wake", "--a"])).is_err());
        assert!(Args::parse(&words(&["wake", "--a", "1", "--a", "2"])).is_err());
        assert!(Args::parse(&words(&["--a", "1"])).is_err());
    }
}

//! The settings of a part, as the command gives them (one JSON object, `--params`): the command
//! owns every setting and its default; this program only reads what it is given, and a missing
//! or malformed field is an error, never a default of its own.

use crate::forms::Rate;
use serde_json::Value;

/// The settings of a part.
pub struct Reader<'a>(pub &'a Value);

impl<'a> Reader<'a> {
    /// The field `key`, read by `read`; `kind` names what it must be, for the error.
    fn one<T>(
        &self,
        key: &str,
        kind: &str,
        read: impl FnOnce(&'a Value) -> Option<T>,
    ) -> Result<T, String> {
        let field = self
            .0
            .get(key)
            .ok_or_else(|| format!("--params lacks '{key}'"))?;
        read(field).ok_or_else(|| format!("--params: '{key}' is not {kind}"))
    }

    /// The list `key`, each value read by `read`; `kind` names what each must be.
    fn list<T>(
        &self,
        key: &str,
        kind: &str,
        read: impl Fn(&'a Value) -> Option<T>,
    ) -> Result<Vec<T>, String> {
        self.one(key, "a list", Value::as_array)?
            .iter()
            .map(|v| {
                read(v).ok_or_else(|| format!("--params: '{key}' holds a value that is not {kind}"))
            })
            .collect()
    }

    /// A whole number.
    pub fn whole(&self, key: &str) -> Result<u64, String> {
        self.one(key, "a whole number", Value::as_u64)
    }

    /// A list of whole numbers.
    pub fn wholes(&self, key: &str) -> Result<Vec<u64>, String> {
        self.list(key, "whole", Value::as_u64)
    }

    /// A list of texts.
    pub fn texts(&self, key: &str) -> Result<Vec<String>, String> {
        self.list(key, "text", |v| v.as_str().map(str::to_owned))
    }

    /// A list of rates, each `{ "num": …, "den": … }`, both at least 1.
    pub fn rates(&self, key: &str) -> Result<Vec<Rate>, String> {
        self.list(key, "a rate", rate)
    }

    /// One rate.
    pub fn rate(&self, key: &str) -> Result<Rate, String> {
        self.one(key, "a rate", rate)
    }

    /// A list of objects, each read by `read`.
    pub fn objects<T>(
        &self,
        key: &str,
        kind: &str,
        read: impl Fn(&'a Value) -> Option<T>,
    ) -> Result<Vec<T>, String> {
        self.list(key, kind, read)
    }
}

/// A rate `{ "num": …, "den": … }`, both whole and at least 1, each under 2³².
pub fn rate(v: &Value) -> Option<Rate> {
    let part = |key: &str| {
        v.get(key)
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n >= 1)
    };
    Some(Rate {
        num: part("num")?,
        den: part("den")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_missing_or_malformed_field_is_an_error() {
        let params = json!({ "n": 3, "rates": [{ "num": 24000, "den": 1001 }], "bad": [{ "num": 0, "den": 1 }] });
        let r = Reader(&params);
        assert_eq!(r.whole("n"), Ok(3));
        assert!(r.whole("missing").is_err());
        assert_eq!(
            r.rates("rates"),
            Ok(vec![Rate {
                num: 24000,
                den: 1001
            }])
        );
        assert!(r.rates("bad").is_err());
        assert!(r.texts("n").is_err());
    }
}

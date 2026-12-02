//! The settings of a launch, as the command gives them (one JSON object, `--params`): the command
//! owns every setting and its default; this program only reads what it is given, and a missing
//! or malformed field is an error, never a default of its own.

use serde_json::Value;

/// The settings of a launch.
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

    /// A whole number.
    pub fn whole(&self, key: &str) -> Result<u64, String> {
        self.one(key, "a whole number", Value::as_u64)
    }

    /// A list of texts.
    pub fn texts(&self, key: &str) -> Result<Vec<String>, String> {
        self.one(key, "a list", Value::as_array)?
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("--params: '{key}' holds a value that is not text"))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_missing_or_malformed_field_is_an_error() {
        let params = json!({ "n": 3, "names": ["a", "b"], "bad": ["a", 2] });
        let r = Reader(&params);
        assert_eq!(r.whole("n"), Ok(3));
        assert!(r.whole("missing").is_err());
        assert!(r.whole("names").is_err());
        assert_eq!(r.texts("names"), Ok(vec!["a".to_owned(), "b".to_owned()]));
        assert!(r.texts("bad").is_err());
        assert!(r.texts("n").is_err());
    }
}

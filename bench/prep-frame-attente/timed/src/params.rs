//! The settings of a part, as the command gives them (one JSON object, `--params`): the
//! command owns every setting and its default; this program only reads what it is given, and
//! a missing or malformed field is an error, never a default of its own.

use serde_json::Value;

pub struct Reader<'a>(pub &'a Value);

fn owned_text(v: &Value) -> Option<String> {
    v.as_str().map(str::to_owned)
}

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
        read: impl Fn(&Value) -> Option<T>,
    ) -> Result<Vec<T>, String> {
        self.one(key, "a list", Value::as_array)?
            .iter()
            .map(|v| {
                read(v).ok_or_else(|| format!("--params: '{key}' holds a value that is not {kind}"))
            })
            .collect()
    }

    pub fn whole(&self, key: &str) -> Result<u64, String> {
        self.one(key, "a whole number", Value::as_u64)
    }

    pub fn wholes(&self, key: &str) -> Result<Vec<u64>, String> {
        self.list(key, "whole", Value::as_u64)
    }

    pub fn text(&self, key: &str) -> Result<String, String> {
        self.one(key, "text", owned_text)
    }

    pub fn texts(&self, key: &str) -> Result<Vec<String>, String> {
        self.list(key, "text", owned_text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_missing_or_wrong_field_is_an_error() {
        let v = json!({ "n": 3, "list": [1, 2], "name": "x", "names": ["a"], "bad": [-1] });
        let r = Reader(&v);
        assert_eq!(r.whole("n"), Ok(3));
        assert_eq!(r.wholes("list"), Ok(vec![1, 2]));
        assert_eq!(r.text("name"), Ok("x".to_owned()));
        assert_eq!(r.texts("names"), Ok(vec!["a".to_owned()]));
        assert!(r.whole("missing").is_err());
        assert!(r.whole("name").is_err());
        assert!(r.wholes("bad").is_err());
        assert!(r.texts("list").is_err());
    }
}

//! The settings of a part, as the command gives them (one JSON object, `--params`): the
//! command owns every setting and its default; this program only reads what it is given, and
//! a missing or malformed field is an error, never a default of its own.

use serde_json::Value;

pub struct Reader<'a>(pub &'a Value);

impl Reader<'_> {
    fn field(&self, key: &str) -> Result<&Value, String> {
        self.0
            .get(key)
            .ok_or_else(|| format!("--params lacks '{key}'"))
    }

    pub fn whole(&self, key: &str) -> Result<u64, String> {
        self.field(key)?
            .as_u64()
            .ok_or_else(|| format!("--params: '{key}' is not a whole number"))
    }

    pub fn wholes(&self, key: &str) -> Result<Vec<u64>, String> {
        self.field(key)?
            .as_array()
            .ok_or_else(|| format!("--params: '{key}' is not a list"))?
            .iter()
            .map(|v| {
                v.as_u64()
                    .ok_or_else(|| format!("--params: '{key}' holds a value that is not whole"))
            })
            .collect()
    }

    pub fn text(&self, key: &str) -> Result<String, String> {
        self.field(key)?
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("--params: '{key}' is not text"))
    }

    pub fn texts(&self, key: &str) -> Result<Vec<String>, String> {
        self.field(key)?
            .as_array()
            .ok_or_else(|| format!("--params: '{key}' is not a list"))?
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

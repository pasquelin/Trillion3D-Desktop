//! The settings of one launch of a measured program, read one way for every bench: a missing or
//! malformed field is an error that names the field and where the settings came from, never a
//! default of the program's own.

use serde_json::Value;
use std::time::Duration;

/// Fixed (math): the nanoseconds of a millisecond, the one writing of that ratio for the benches.
pub const NANOS_PER_MILLI: u64 = 1_000_000;
/// Fixed (math): the nanoseconds of a second, the one writing of that ratio for the benches.
pub const NANOS_PER_SECOND: u64 = 1_000_000_000;
/// Fixed (math): the nanoseconds of a microsecond, the one writing of that ratio for the benches.
pub const NANOS_PER_MICRO: u64 = 1_000;
/// Fixed (math): the milliseconds of a second, the one writing of that ratio for the benches.
pub const MILLIS_PER_SECOND: u64 = 1_000;

/// `ms` milliseconds in nanoseconds, the largest number held when past 64 bits: the one
/// conversion of milliseconds to nanoseconds of the benches.
pub fn millis_to_nanos(ms: u64) -> u64 {
    ms.saturating_mul(NANOS_PER_MILLI)
}

/// Where the settings of a launch come from when its command line gives them as text, or a file
/// holding them: the one writing of that word, for the commands and their measured programs.
pub const PARAMS: &str = "--params";

/// The settings of one launch of a measured program, as its bench's command gives them (one
/// JSON object, `--params` or a file): the command owns every setting and its default; the
/// program only reads what it is given, and a missing or malformed field is an error, never a
/// default of its own. A part of the settings that is an object of its own is read the same
/// way ([`ParamsReader::section`], [`ParamsReader::sections`]); an error names its field by its
/// whole path (`chunk.min_rows`, `chunks[1].label`).
pub struct ParamsReader<'a> {
    /// The object read.
    params: &'a Value,
    /// Where the settings came from, as an error says it: `--params`, or a file.
    source: &'a str,
    /// The path of `params` within the settings: empty for the whole of them.
    path: String,
}

impl<'a> ParamsReader<'a> {
    /// The settings `params`, given on the command line (`--params`).
    pub fn new(params: &'a Value) -> Self {
        Self::from_source(params, PARAMS)
    }

    /// The settings `params`, read from `source` (a file), which an error names.
    pub fn from_source(params: &'a Value, source: &'a str) -> Self {
        Self {
            params,
            source,
            path: String::new(),
        }
    }

    /// The settings read, as they were given: what a result writes back.
    pub fn value(&self) -> &'a Value {
        self.params
    }

    /// The name of the field `key` in an error: its whole path.
    fn named(&self, key: &str) -> String {
        if self.path.is_empty() {
            key.to_owned()
        } else {
            format!("{}.{key}", self.path)
        }
    }

    /// The field `key`, read by `read`; `kind` names what it must be, for the error. A reading
    /// of a type of the program's own goes through it.
    pub fn field<T>(
        &self,
        key: &str,
        kind: &str,
        read: impl FnOnce(&'a Value) -> Option<T>,
    ) -> Result<T, String> {
        let field = self
            .params
            .get(key)
            .ok_or_else(|| format!("{} lacks '{}'", self.source, self.named(key)))?;
        read(field).ok_or_else(|| format!("{}: '{}' is not {kind}", self.source, self.named(key)))
    }

    /// The list `key`, each value read by `read`; `kind` names what each must be, for the error,
    /// which names the value by its path and its rank (`sizes[2]`).
    pub fn list<T>(
        &self,
        key: &str,
        kind: &str,
        read: impl Fn(&'a Value) -> Option<T>,
    ) -> Result<Vec<T>, String> {
        self.field(key, "a list", Value::as_array)?
            .iter()
            .enumerate()
            .map(|(rank, v)| {
                read(v).ok_or_else(|| {
                    format!(
                        "{}: '{}[{rank}]' is not {kind}",
                        self.source,
                        self.named(key)
                    )
                })
            })
            .collect()
    }

    /// The object `key`, read as the settings are, its fields named under its path.
    pub fn section(&self, key: &str) -> Result<Self, String> {
        let section = self.field(key, "an object", object)?;
        Ok(self.within(section, self.named(key)))
    }

    /// The list of objects `key`, each read as the settings are, its fields named under its path
    /// and its rank.
    pub fn sections(&self, key: &str) -> Result<Vec<Self>, String> {
        let name = self.named(key);
        Ok(self
            .list(key, "an object", object)?
            .into_iter()
            .enumerate()
            .map(|(rank, section)| self.within(section, format!("{name}[{rank}]")))
            .collect())
    }

    /// `params`, a part of these settings at `path`.
    fn within(&self, params: &'a Value, path: String) -> Self {
        Self {
            params,
            source: self.source,
            path,
        }
    }

    /// A whole number.
    pub fn whole(&self, key: &str) -> Result<u64, String> {
        self.field(key, "a whole number", Value::as_u64)
    }

    /// A whole number within 32 bits.
    pub fn whole_u32(&self, key: &str) -> Result<u32, String> {
        u32::try_from(self.whole(key)?)
            .map_err(|_| format!("{}: '{}' is past 32 bits", self.source, self.named(key)))
    }

    /// A whole number used as a count or a size in memory.
    pub fn count(&self, key: &str) -> Result<usize, String> {
        usize::try_from(self.whole(key)?)
            .map_err(|_| format!("{}: '{}' is too large", self.source, self.named(key)))
    }

    /// A count ([`ParamsReader::count`]), or `None` when the field is `null`: a field that says
    /// there is none. The field itself must be there.
    pub fn count_or_null(&self, key: &str) -> Result<Option<usize>, String> {
        if self.field(key, "a whole number or null", Some)?.is_null() {
            return Ok(None);
        }
        self.count(key).map(Some)
    }

    /// A list of whole numbers.
    pub fn wholes(&self, key: &str) -> Result<Vec<u64>, String> {
        self.list(key, "whole", Value::as_u64)
    }

    /// A list of counts ([`ParamsReader::count`]).
    pub fn counts(&self, key: &str) -> Result<Vec<usize>, String> {
        self.list(key, "a whole number in memory", |v| {
            v.as_u64().and_then(|n| usize::try_from(n).ok())
        })
    }

    /// A number, whole or not.
    pub fn number(&self, key: &str) -> Result<f64, String> {
        self.field(key, "a number", Value::as_f64)
    }

    /// A list of numbers, whole or not.
    pub fn numbers(&self, key: &str) -> Result<Vec<f64>, String> {
        self.list(key, "a number", Value::as_f64)
    }

    /// A yes or no (`true` or `false`).
    pub fn flag(&self, key: &str) -> Result<bool, String> {
        self.field(key, "true or false", Value::as_bool)
    }

    /// A duration, in whole milliseconds.
    pub fn millis(&self, key: &str) -> Result<Duration, String> {
        self.whole(key).map(Duration::from_millis)
    }

    /// A duration given in whole milliseconds, in nanoseconds: a clock of the program's own counts
    /// them; past what 64 bits hold, the most they hold.
    pub fn millis_as_nanos(&self, key: &str) -> Result<u64, String> {
        self.whole(key).map(millis_to_nanos)
    }

    /// A duration, in whole microseconds.
    pub fn micros(&self, key: &str) -> Result<Duration, String> {
        self.whole(key).map(Duration::from_micros)
    }

    /// A text.
    pub fn text(&self, key: &str) -> Result<&'a str, String> {
        self.field(key, "text", Value::as_str)
    }

    /// A list of texts.
    pub fn texts(&self, key: &str) -> Result<Vec<String>, String> {
        self.list(key, "text", |v| v.as_str().map(str::to_owned))
    }
}

/// The value, when it is an object.
fn object(value: &Value) -> Option<&Value> {
    value.is_object().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_missing_or_malformed_param_is_an_error() {
        let v = json!({ "n": 3, "list": [1, 2], "name": "x", "names": ["a"], "bad": [-1] });
        let r = ParamsReader::new(&v);
        assert_eq!(r.whole("n"), Ok(3));
        assert_eq!(r.count("n"), Ok(3));
        assert_eq!(r.wholes("list"), Ok(vec![1, 2]));
        assert_eq!(r.counts("list"), Ok(vec![1, 2]));
        assert_eq!(r.numbers("list"), Ok(vec![1.0, 2.0]));
        assert_eq!(r.text("name"), Ok("x"));
        assert_eq!(r.texts("names"), Ok(vec!["a".to_owned()]));
        assert_eq!(r.millis("n"), Ok(Duration::from_millis(3)));
        assert_eq!(r.millis_as_nanos("n"), Ok(3_000_000));
        assert_eq!(r.micros("n"), Ok(Duration::from_micros(3)));
        let past = json!({ "ms": u64::MAX });
        assert_eq!(ParamsReader::new(&past).millis_as_nanos("ms"), Ok(u64::MAX));
        assert_eq!(
            r.whole("missing"),
            Err("--params lacks 'missing'".to_owned())
        );
        assert_eq!(
            r.whole("name"),
            Err("--params: 'name' is not a whole number".to_owned())
        );
        assert_eq!(
            r.wholes("bad"),
            Err("--params: 'bad[0]' is not whole".to_owned())
        );
        assert_eq!(
            r.texts("list"),
            Err("--params: 'list[0]' is not text".to_owned())
        );
        assert_eq!(r.texts("n"), Err("--params: 'n' is not a list".to_owned()));
        assert_eq!(r.text("n"), Err("--params: 'n' is not text".to_owned()));
        assert_eq!(
            r.flag("n"),
            Err("--params: 'n' is not true or false".to_owned())
        );
    }

    #[test]
    fn a_section_is_read_as_the_settings_and_named_by_its_path() {
        let v = json!({
            "chunk": { "rows": 8, "target": null },
            "chunks": [{ "label": "x" }, { "label": 2 }],
            "flat": 1,
        });
        let r = ParamsReader::from_source(&v, "p.json");
        let chunk = r.section("chunk");
        assert!(chunk.as_ref().is_ok_and(|c| c.count("rows") == Ok(8)));
        assert!(
            chunk
                .as_ref()
                .is_ok_and(|c| c.count_or_null("target") == Ok(None))
        );
        assert!(
            chunk
                .as_ref()
                .is_ok_and(|c| c.count_or_null("rows") == Ok(Some(8)))
        );
        assert!(chunk.is_ok_and(|c| {
            c.count("label") == Err("p.json lacks 'chunk.label'".to_owned())
                && c.count_or_null("label") == Err("p.json lacks 'chunk.label'".to_owned())
        }));
        let chunks = r.sections("chunks");
        assert!(chunks.is_ok_and(|c| {
            c.len() == 2
                && c[0].text("label") == Ok("x")
                && c[1].text("label") == Err("p.json: 'chunks[1].label' is not text".to_owned())
        }));
        assert!(
            r.section("flat")
                .is_err_and(|e| e == "p.json: 'flat' is not an object")
        );
        assert!(
            r.sections("chunk")
                .is_err_and(|e| e == "p.json: 'chunk' is not a list")
        );
        assert_eq!(r.value(), &v);
        // A value of a list that is not what it must be is named by its rank, under its path.
        let sizes = json!({ "chunk": { "sizes": [64, "x"] } });
        let r = ParamsReader::from_source(&sizes, "p.json");
        assert!(r.section("chunk").is_ok_and(|c| {
            c.wholes("sizes") == Err("p.json: 'chunk.sizes[1]' is not whole".to_owned())
        }));
    }
}

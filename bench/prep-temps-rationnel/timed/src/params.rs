//! The rates among the settings of a part (`--params`), read by the reader every measured
//! program shares (`bench_runner::ParamsReader`): a missing or malformed field is an error,
//! never a default of its own.

use crate::fields;
use crate::forms::Rate;
use bench_runner::ParamsReader;
use serde_json::Value;

/// The rates of a part, read as the other settings are (`bench_runner::ParamsReader`).
pub trait RateParams {
    /// A list of rates, each `{ "num": …, "den": … }`, both at least 1.
    fn rates(&self, key: &str) -> Result<Vec<Rate>, String>;

    /// One rate.
    fn rate(&self, key: &str) -> Result<Rate, String>;
}

impl RateParams for ParamsReader<'_> {
    fn rates(&self, key: &str) -> Result<Vec<Rate>, String> {
        self.list(key, "a rate", rate)
    }

    fn rate(&self, key: &str) -> Result<Rate, String> {
        self.field(key, "a rate", rate)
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
        num: part(fields::NUM)?,
        den: part(fields::DEN)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_rate_is_read_whole_and_at_least_one() {
        let params = json!({ "n": 3, "rates": [{ "num": 24000, "den": 1001 }], "bad": [{ "num": 0, "den": 1 }] });
        let r = ParamsReader::new(&params);
        assert_eq!(
            r.rates("rates"),
            Ok(vec![Rate {
                num: 24000,
                den: 1001
            }])
        );
        assert!(r.rates("bad").is_err());
        assert!(r.rate("n").is_err());
    }
}

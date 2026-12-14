//! What a part reads among its parameters beside the common ones: its rates, its kinds of curves,
//! its readings and its protocol, read by the reader every measured program shares
//! (`bench_runner::ParamsReader`): the command owns the settings and their defaults, this
//! program only reads what it is given.

use crate::curves::{CaseKind, Rate};
use crate::eval::{READINGS, Reading};
use crate::fields;
use bench_runner::ParamsReader;
use bench_runner::timing::Protocol;
use serde_json::Value;

/// The parameters of the parts of this program, read as the common ones are.
pub trait TrackParams {
    /// One rate, as text.
    fn rate(&self, key: &str) -> Result<Rate, String>;

    /// A list of rates, as texts.
    fn rates(&self, key: &str) -> Result<Vec<Rate>, String>;

    /// A list of kinds of curves, by name.
    fn kinds(&self, key: &str) -> Result<Vec<CaseKind>, String>;

    /// A list of readings, by name.
    fn readings(&self, key: &str) -> Result<Vec<Reading>, String>;

    /// The protocol of a timed part: its samples, their length, the warm-up and the seed of the
    /// order.
    fn protocol(&self) -> Result<Protocol, String>;
}

/// The list of texts `key`, borrowed from the settings.
fn names<'a>(p: &ParamsReader<'a>, key: &str) -> Result<Vec<&'a str>, String> {
    p.list(key, "text", Value::as_str)
}

impl TrackParams for ParamsReader<'_> {
    fn rate(&self, key: &str) -> Result<Rate, String> {
        Rate::parse(self.text(key)?)
    }

    fn rates(&self, key: &str) -> Result<Vec<Rate>, String> {
        names(self, key)?.into_iter().map(Rate::parse).collect()
    }

    fn kinds(&self, key: &str) -> Result<Vec<CaseKind>, String> {
        names(self, key)?.into_iter().map(CaseKind::parse).collect()
    }

    fn readings(&self, key: &str) -> Result<Vec<Reading>, String> {
        names(self, key)?
            .into_iter()
            .map(|name| {
                READINGS
                    .into_iter()
                    .find(|r| r.name() == name)
                    .ok_or_else(|| bench_runner::unknown(fields::READING, name))
            })
            .collect()
    }

    fn protocol(&self) -> Result<Protocol, String> {
        Ok(Protocol {
            samples: self.count(fields::SAMPLES)?,
            sample: self.millis(fields::SAMPLE_MS)?,
            warmup: self.millis(fields::WARMUP_MS)?,
            order_seed: self.whole(fields::SEED)?,
        })
    }
}

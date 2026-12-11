//! What a part reads among its parameters beside the common ones: its rates, its kinds of curves,
//! its readings and its protocol, read by the reader every measured program shares
//! (`bench_runner::ParamsReader`): the command owns the settings and their defaults, this
//! program only reads what it is given.

use crate::curves::{CaseKind, Rate};
use crate::eval::{READINGS, Reading};
use bench_runner::ParamsReader;
use bench_runner::timing::Protocol;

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

impl TrackParams for ParamsReader<'_> {
    fn rate(&self, key: &str) -> Result<Rate, String> {
        Rate::parse(self.text(key)?)
    }

    fn rates(&self, key: &str) -> Result<Vec<Rate>, String> {
        self.texts(key)?.iter().map(|r| Rate::parse(r)).collect()
    }

    fn kinds(&self, key: &str) -> Result<Vec<CaseKind>, String> {
        self.texts(key)?
            .iter()
            .map(|k| CaseKind::parse(k))
            .collect()
    }

    fn readings(&self, key: &str) -> Result<Vec<Reading>, String> {
        self.texts(key)?
            .iter()
            .map(|name| {
                READINGS
                    .into_iter()
                    .find(|r| r.name() == name.as_str())
                    .ok_or_else(|| format!("unknown reading '{name}'"))
            })
            .collect()
    }

    fn protocol(&self) -> Result<Protocol, String> {
        Ok(Protocol {
            samples: self.count("samples")?,
            sample: self.millis("sample_ms")?,
            warmup: self.millis("warmup_ms")?,
            order_seed: self.whole("seed")?,
        })
    }
}

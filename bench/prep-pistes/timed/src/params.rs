//! The parameters a part is given by the bench's command, as one JSON object: the command owns
//! the settings and their defaults, this program only reads what it is given.

use crate::curves::{CaseKind, Rate};
use crate::eval::{READINGS, Reading};
use bench_runner::timing::Protocol;
use serde_json::Value;
use std::time::Duration;

pub struct Params<'a>(pub &'a Value);

impl Params<'_> {
    pub fn whole(&self, key: &str) -> Result<u64, String> {
        self.0[key]
            .as_u64()
            .ok_or_else(|| format!("the parameter {key} is not a whole number"))
    }

    pub fn count(&self, key: &str) -> Result<usize, String> {
        usize::try_from(self.whole(key)?).map_err(|_| format!("the parameter {key} is too large"))
    }

    fn texts(&self, key: &str) -> Result<Vec<&str>, String> {
        self.0[key]
            .as_array()
            .ok_or_else(|| format!("the parameter {key} is not a list"))?
            .iter()
            .map(|v| {
                v.as_str()
                    .ok_or_else(|| format!("the parameter {key} holds a value that is not text"))
            })
            .collect()
    }

    pub fn rate(&self, key: &str) -> Result<Rate, String> {
        Rate::parse(
            self.0[key]
                .as_str()
                .ok_or_else(|| format!("the parameter {key} is not text"))?,
        )
    }

    pub fn rates(&self, key: &str) -> Result<Vec<Rate>, String> {
        self.texts(key)?.into_iter().map(Rate::parse).collect()
    }

    pub fn wholes(&self, key: &str) -> Result<Vec<u64>, String> {
        self.0[key]
            .as_array()
            .ok_or_else(|| format!("the parameter {key} is not a list"))?
            .iter()
            .map(|v| {
                v.as_u64()
                    .ok_or_else(|| format!("the parameter {key} holds a value that is not whole"))
            })
            .collect()
    }

    pub fn kinds(&self, key: &str) -> Result<Vec<CaseKind>, String> {
        self.texts(key)?.into_iter().map(CaseKind::parse).collect()
    }

    pub fn readings(&self, key: &str) -> Result<Vec<Reading>, String> {
        self.texts(key)?
            .into_iter()
            .map(|name| {
                READINGS
                    .into_iter()
                    .find(|r| r.name() == name)
                    .ok_or_else(|| format!("unknown reading '{name}'"))
            })
            .collect()
    }

    pub fn protocol(&self) -> Result<Protocol, String> {
        Ok(Protocol {
            samples: self.count("samples")?,
            sample: Duration::from_millis(self.whole("sample_ms")?),
            warmup: Duration::from_millis(self.whole("warmup_ms")?),
            order_seed: self.whole("seed")?,
        })
    }
}

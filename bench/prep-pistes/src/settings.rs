//! The settings of the bench: each one a variable with a default, read and checked before the
//! lock and the build (README.md, « Réglages »). The machine side's own settings are
//! `bench-runner`'s. A trial has smaller defaults, given second in the table of README.md.

use bench_runner::{Stop, setting_text, whole_setting};
use serde_json::{Value, json};

/// The parts, in the order they run.
pub const PARTS: [&str; 3] = ["evaluate", "roundtrip", "wasm"];
/// The kinds of curve P1 evaluates (`scene.md` §3.20), and `mixed`: each curve's kind drawn among
/// the four, as a sequence holds them.
pub const KINDS: [&str; 5] = ["step", "linear", "hermite", "bezier", "mixed"];
pub const READINGS: [&str; 2] = ["sequential", "random"];

/// The study's load (`etude-usages-hors-jeu.md` §12, B4): 10⁵ curves of 10 keys.
const DEFAULT_CURVES: u64 = 100_000;
const TRIAL_CURVES: u64 = 1000;
const DEFAULT_KEYS: u64 = 10;
/// The rates of the curves of the demand: the film's and a whole one.
const DEFAULT_CURVE_RATES: &str = "24000/1001,120";
/// The rate of the images played: the steps per second of a new game (DEC-116).
const DEFAULT_FRAME_RATE: &str = "120";
/// The length of the sequence the evaluation plays, in seconds: a minute.
const DEFAULT_SECONDS: u64 = 60;
/// The lengths of the round trip: a minute, an hour, a day (the day of `prep-temps-rationnel`).
const DEFAULT_ROUNDTRIP_SECONDS: &str = "60,3600,86400";
const DEFAULT_SAMPLES: u64 = 15;
const TRIAL_SAMPLES: u64 = 2;
/// The least samples of a measure (the demand: at least ten), and of a trial.
const LEAST_SAMPLES: u64 = 10;
const LEAST_TRIAL_SAMPLES: u64 = 1;
const DEFAULT_SAMPLE_MS: u64 = 200;
const DEFAULT_WARMUP_MS: u64 = 500;
const TRIAL_MS: u64 = 1;
const DEFAULT_SEED: u64 = 20_261_119;
/// Newton steps of the parameter of a Bézier span: four leave under 10⁻⁵ of the span on the
/// handles of the data set (test `four_newton_steps_find_the_bezier_parameter_on_the_drawn_handles`
/// of the timed program); the result publishes the largest left.
const DEFAULT_BEZIER_STEPS: u64 = 4;
/// Images of the untimed check of the forms against each other.
const DEFAULT_CHECK_IMAGES: u64 = 64;
const TRIAL_CHECK_IMAGES: u64 = 4;
/// The WebAssembly target and its runner (P8b): the part is blocked, and says why, when either
/// is missing.
const DEFAULT_WASM_TARGET: &str = "wasm32-wasip1";
const DEFAULT_WASM_RUNNER: &str = "wasmtime run";

/// A rate as `num/den` or `num`, both whole numbers of one at least, as the timed program reads
/// it; `(num, den)`.
pub fn rate(text: &str) -> Option<(u64, u64)> {
    let (num, den) = text.split_once('/').unwrap_or((text, "1"));
    let read = |part: &str| part.trim().parse::<u32>().ok().filter(|n| *n >= 1);
    Some((u64::from(read(num)?), u64::from(read(den)?)))
}

/// The settings, as read.
pub struct Settings {
    pub parts: Vec<String>,
    pub curves: u64,
    pub keys: u64,
    pub kinds: Vec<String>,
    pub readings: Vec<String>,
    pub curve_rates: Vec<String>,
    pub frame_rate: String,
    pub seconds: u64,
    pub roundtrip_curves: u64,
    pub roundtrip_seconds: Vec<u64>,
    pub samples: u64,
    pub sample_ms: u64,
    pub warmup_ms: u64,
    pub seed: u64,
    pub bezier_steps: u64,
    pub check_images: u64,
    pub wasm_target: String,
    pub wasm_runner: Vec<String>,
}

/// The names of a list setting, each one of `known`, none twice, in the order of `known`.
fn names(name: &str, known: &[&str]) -> Result<Vec<String>, Stop> {
    let text = setting_text(name)?.unwrap_or_else(|| known.join(","));
    let given: Vec<&str> = text.split(',').map(str::trim).collect();
    if let Some(unknown) = given.iter().find(|g| !known.contains(g)) {
        return Err(Stop::Usage(format!(
            "{name}: unknown '{unknown}'; known: {}",
            known.join(", ")
        )));
    }
    Ok(known
        .iter()
        .filter(|k| given.contains(k))
        .map(|k| (*k).to_owned())
        .collect())
}

/// The rates of a list setting, none twice, in the order given.
fn rates(name: &str, default: &str) -> Result<Vec<String>, Stop> {
    let text = setting_text(name)?.unwrap_or_else(|| default.to_owned());
    let mut out: Vec<String> = Vec::new();
    let mut seen: Vec<(u64, u64)> = Vec::new();
    for item in text.split(',').map(str::trim) {
        let (num, den) = rate(item).ok_or_else(|| {
            Stop::Usage(format!(
                "{name}: a rate is 'num/den' or 'num', whole numbers of one at least, not '{item}'"
            ))
        })?;
        // The same rate written twice (`120`, `240/2`) is one case.
        if !seen.iter().any(|(n, d)| n * den == num * d) {
            seen.push((num, den));
            out.push(item.to_owned());
        }
    }
    Ok(out)
}

/// The whole numbers of a list setting, each at least `least`, none twice, in the order given.
fn wholes(name: &str, default: &str, least: u64) -> Result<Vec<u64>, Stop> {
    let text = setting_text(name)?.unwrap_or_else(|| default.to_owned());
    let mut out: Vec<u64> = Vec::new();
    for item in text.split(',').map(str::trim) {
        let value: u64 = item
            .parse()
            .map_err(|_| Stop::Usage(format!("{name}: cannot read '{item}' in '{text}'")))?;
        if value < least {
            return Err(Stop::Usage(format!("{name}: {value} is below {least}")));
        }
        if !out.contains(&value) {
            out.push(value);
        }
    }
    Ok(out)
}

/// Whether `keys` different whole ticks, from 0 to the last tick of `seconds` at each of `rates`,
/// fit: the last tick is at least `keys - 1`, and below an `i64`.
fn keys_fit(keys: u64, rates: &[String], seconds: u64, what: &str) -> Result<(), Stop> {
    for text in rates {
        let (num, den) = rate(text).unwrap_or((1, 1));
        let last = u128::from(seconds) * u128::from(num) / u128::from(den);
        if last < u128::from(keys - 1) || i64::try_from(last).is_err() {
            return Err(Stop::Usage(format!(
                "{what}: {keys} keys of different ticks do not fit {seconds} s at {text} (last \
                 tick {last}), or pass an i64"
            )));
        }
    }
    Ok(())
}

pub fn read(trial: bool) -> Result<Settings, Stop> {
    let pick = |measure: u64, in_trial: u64| if trial { in_trial } else { measure };
    let parts = names("T3DD_PREP_PISTES_PARTS", &PARTS)?;
    let keys = whole_setting("T3DD_PREP_PISTES_KEYS", DEFAULT_KEYS, 2)?;
    if u32::try_from(keys).is_err() {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_PISTES_KEYS: {keys} is past a u32"
        )));
    }
    let curve_rates = rates("T3DD_PREP_PISTES_CURVE_RATES", DEFAULT_CURVE_RATES)?;
    let frame_rate =
        setting_text("T3DD_PREP_PISTES_FRAME_RATE")?.unwrap_or_else(|| DEFAULT_FRAME_RATE.into());
    if rate(&frame_rate).is_none() {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_PISTES_FRAME_RATE: a rate is 'num/den' or 'num', not '{frame_rate}'"
        )));
    }
    let seconds = whole_setting("T3DD_PREP_PISTES_SECONDS", DEFAULT_SECONDS, 1)?;
    keys_fit(keys, &curve_rates, seconds, "T3DD_PREP_PISTES_SECONDS")?;
    // The images of the sequence: one at least, at most an i64.
    keys_fit(
        1,
        std::slice::from_ref(&frame_rate),
        seconds,
        "T3DD_PREP_PISTES_SECONDS",
    )?;
    let roundtrip_seconds = wholes(
        "T3DD_PREP_PISTES_ROUNDTRIP_SECONDS",
        DEFAULT_ROUNDTRIP_SECONDS,
        1,
    )?;
    for &s in &roundtrip_seconds {
        keys_fit(keys, &curve_rates, s, "T3DD_PREP_PISTES_ROUNDTRIP_SECONDS")?;
    }
    let least_samples = if trial {
        LEAST_TRIAL_SAMPLES
    } else {
        LEAST_SAMPLES
    };
    let bezier_steps = whole_setting("T3DD_PREP_PISTES_BEZIER_STEPS", DEFAULT_BEZIER_STEPS, 0)?;
    if u32::try_from(bezier_steps).is_err() {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_PISTES_BEZIER_STEPS: {bezier_steps} is past a u32"
        )));
    }
    let wasm_runner: Vec<String> = setting_text("T3DD_PREP_PISTES_WASM_RUNNER")?
        .unwrap_or_else(|| DEFAULT_WASM_RUNNER.into())
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    if wasm_runner.is_empty() {
        return Err(Stop::Usage(
            "T3DD_PREP_PISTES_WASM_RUNNER: a program, perhaps with its arguments".into(),
        ));
    }
    Ok(Settings {
        parts,
        curves: whole_setting(
            "T3DD_PREP_PISTES_CURVES",
            pick(DEFAULT_CURVES, TRIAL_CURVES),
            1,
        )?,
        keys,
        kinds: names("T3DD_PREP_PISTES_KINDS", &KINDS)?,
        readings: names("T3DD_PREP_PISTES_READINGS", &READINGS)?,
        curve_rates,
        frame_rate,
        seconds,
        roundtrip_curves: whole_setting(
            "T3DD_PREP_PISTES_ROUNDTRIP_CURVES",
            pick(DEFAULT_CURVES, TRIAL_CURVES),
            1,
        )?,
        roundtrip_seconds,
        samples: whole_setting(
            "T3DD_PREP_PISTES_SAMPLES",
            pick(DEFAULT_SAMPLES, TRIAL_SAMPLES),
            least_samples,
        )?,
        sample_ms: whole_setting(
            "T3DD_PREP_PISTES_SAMPLE_MS",
            pick(DEFAULT_SAMPLE_MS, TRIAL_MS),
            1,
        )?,
        warmup_ms: whole_setting(
            "T3DD_PREP_PISTES_WARMUP_MS",
            pick(DEFAULT_WARMUP_MS, TRIAL_MS),
            1,
        )?,
        seed: whole_setting("T3DD_PREP_PISTES_SEED", DEFAULT_SEED, 0)?,
        bezier_steps,
        check_images: whole_setting(
            "T3DD_PREP_PISTES_CHECK_IMAGES",
            pick(DEFAULT_CHECK_IMAGES, TRIAL_CHECK_IMAGES),
            1,
        )?,
        wasm_target: setting_text("T3DD_PREP_PISTES_WASM_TARGET")?
            .unwrap_or_else(|| DEFAULT_WASM_TARGET.into()),
        wasm_runner,
    })
}

impl Settings {
    /// The parameters of the part `evaluate`, as the timed program reads them.
    pub fn evaluate(&self) -> Value {
        json!({
            "curves": self.curves,
            "keys": self.keys,
            "kinds": self.kinds,
            "readings": self.readings,
            "curve_rates": self.curve_rates,
            "frame_rate": self.frame_rate,
            "seconds": self.seconds,
            "samples": self.samples,
            "sample_ms": self.sample_ms,
            "warmup_ms": self.warmup_ms,
            "seed": self.seed,
            "bezier_steps": self.bezier_steps,
            "check_frames": self.check_images,
        })
    }

    /// The parameters of the part `roundtrip`.
    pub fn roundtrip(&self) -> Value {
        json!({
            "curves": self.roundtrip_curves,
            "keys": self.keys,
            "curve_rates": self.curve_rates,
            "frame_rate": self.frame_rate,
            "durations": self.roundtrip_seconds,
            "seed": self.seed,
        })
    }

    /// What the result file adds to the published name, so that a variant never takes the name
    /// of the published result: the parts run, when not all; then the kinds, the readings and
    /// the curve rates, each when it is not its default (a rate's `/` written `_`, a file name
    /// having no `/`).
    pub fn variant_parts(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.parts != PARTS {
            out.push(self.parts.join("-"));
        }
        if self.kinds != KINDS {
            out.push(self.kinds.join("-"));
        }
        if self.readings != READINGS {
            out.push(self.readings.join("-"));
        }
        let defaults: Vec<&str> = DEFAULT_CURVE_RATES.split(',').collect();
        if self.curve_rates != defaults {
            let rates: Vec<String> = self
                .curve_rates
                .iter()
                .map(|r| r.replace('/', "_"))
                .collect();
            out.push(rates.join("-"));
        }
        out
    }

    pub fn runs(&self, part: &str) -> bool {
        self.parts.iter().any(|p| p == part)
    }

    /// The settings as the result writes them.
    pub fn written(&self) -> Value {
        json!({
            "parts": self.parts,
            "evaluate": self.evaluate(),
            "roundtrip": self.roundtrip(),
            "wasm_target": self.wasm_target,
            "wasm_runner": self.wasm_runner,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_are_read_as_the_timed_program_reads_them() {
        assert_eq!(rate("24000/1001"), Some((24000, 1001)));
        assert_eq!(rate("120"), Some((120, 1)));
        assert_eq!(rate("0"), None);
        assert_eq!(rate("29.97"), None);
        assert_eq!(rate("1/0"), None);
    }

    #[test]
    fn keys_fit_a_sequence_or_are_refused() {
        let film = vec!["24000/1001".to_owned()];
        assert!(keys_fit(10, &film, 60, "x").is_ok());
        // One second of the film holds 23 whole ticks after zero: 24 keys at most.
        assert!(keys_fit(24, &film, 1, "x").is_ok());
        assert!(keys_fit(25, &film, 1, "x").is_err());
    }

    #[test]
    fn the_default_parts_keep_the_published_name() {
        let s = read(true);
        assert!(s.is_ok());
        let Ok(mut s) = s else { return };
        assert!(s.variant_parts().is_empty());
        s.parts = vec!["evaluate".into()];
        assert_eq!(s.variant_parts(), vec!["evaluate".to_owned()]);
        s.kinds = vec!["linear".into(), "mixed".into()];
        s.readings = vec!["random".into()];
        s.curve_rates = vec!["24000/1001".into()];
        assert_eq!(
            s.variant_parts(),
            ["evaluate", "linear-mixed", "random", "24000_1001"].map(str::to_owned)
        );
    }
}

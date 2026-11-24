//! The settings of the bench: each one a variable with a default, read and checked before the
//! lock and the build (README.md, « Réglages »). The machine side's own settings are
//! `bench-runner`'s. A trial has smaller defaults, given second in the table of README.md.

use bench_runner::{Stop, setting_text};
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

/// The rate `text` reduced, as a name writes it: `num`, or `num_den` when `den` is not 1 (a file
/// name has no `/`). Two rates have the same name exactly when they are equal (`240/2` is
/// `120`). The one reduction of a rate, for the rate of the images and those of the curves; a
/// text that is no rate (refused by `read` before) is named as written.
fn rate_name(text: &str) -> String {
    let Some((num, den)) = rate(text) else {
        return text.replace('/', "_");
    };
    let (mut a, mut b) = (num, den);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    match (num / a, den / a) {
        (num, 1) => num.to_string(),
        (num, den) => format!("{num}_{den}"),
    }
}

/// The name of a run whose defaults could not be read: never the published one.
const UNREAD_DEFAULTS: &str = "unread-defaults";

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

/// Where the settings are read: the text of a variable, `None` when it is unset. The
/// environment for a run (`setting_text`); nothing for a test, which then reads every default
/// from the one place a run does.
type Lookup<'a> = &'a dyn Fn(&str) -> Result<Option<String>, Stop>;

/// A whole-number setting, at least `least`; `default` when unset.
fn whole(lookup: Lookup, name: &str, default: u64, least: u64) -> Result<u64, Stop> {
    let value = match lookup(name)? {
        None => default,
        Some(text) => text
            .parse()
            .map_err(|_| Stop::Usage(format!("{name} must be a whole number, not '{text}'")))?,
    };
    if value < least {
        return Err(Stop::Usage(format!(
            "{name} must be at least {least}, not {value}"
        )));
    }
    Ok(value)
}

/// The names of a list setting, each one of `known`, none twice, in the order of `known`.
fn names(lookup: Lookup, name: &str, known: &[&str]) -> Result<Vec<String>, Stop> {
    let text = lookup(name)?.unwrap_or_else(|| known.join(","));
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
fn rates(lookup: Lookup, name: &str, default: &str) -> Result<Vec<String>, Stop> {
    let text = lookup(name)?.unwrap_or_else(|| default.to_owned());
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
fn wholes(lookup: Lookup, name: &str, default: &str, least: u64) -> Result<Vec<u64>, Stop> {
    let text = lookup(name)?.unwrap_or_else(|| default.to_owned());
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

/// A whole-number setting at least `least` that the timed program reads as a `u32`.
fn u32_setting(lookup: Lookup, name: &str, default: u64, least: u64) -> Result<u64, Stop> {
    let value = whole(lookup, name, default, least)?;
    if u32::try_from(value).is_err() {
        return Err(Stop::Usage(format!("{name}: {value} is past a u32")));
    }
    Ok(value)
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

/// The settings of a run, read from the environment.
pub fn read(trial: bool) -> Result<Settings, Stop> {
    read_in(&setting_text, trial)
}

/// The settings, read from `lookup`: the one place every default is given.
fn read_in(lookup: Lookup, trial: bool) -> Result<Settings, Stop> {
    let pick = |measure: u64, in_trial: u64| if trial { in_trial } else { measure };
    let whole = |name: &str, default: u64, least: u64| whole(lookup, name, default, least);
    let parts = names(lookup, "T3DD_PREP_PISTES_PARTS", &PARTS)?;
    let keys = u32_setting(lookup, "T3DD_PREP_PISTES_KEYS", DEFAULT_KEYS, 2)?;
    let curve_rates = rates(lookup, "T3DD_PREP_PISTES_CURVE_RATES", DEFAULT_CURVE_RATES)?;
    let frame_rate =
        lookup("T3DD_PREP_PISTES_FRAME_RATE")?.unwrap_or_else(|| DEFAULT_FRAME_RATE.into());
    if rate(&frame_rate).is_none() {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_PISTES_FRAME_RATE: a rate is 'num/den' or 'num', not '{frame_rate}'"
        )));
    }
    let seconds = whole("T3DD_PREP_PISTES_SECONDS", DEFAULT_SECONDS, 1)?;
    keys_fit(keys, &curve_rates, seconds, "T3DD_PREP_PISTES_SECONDS")?;
    // The images of the sequence: one at least, at most an i64.
    keys_fit(
        1,
        std::slice::from_ref(&frame_rate),
        seconds,
        "T3DD_PREP_PISTES_SECONDS",
    )?;
    let roundtrip_seconds = wholes(
        lookup,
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
    let wasm_runner: Vec<String> = lookup("T3DD_PREP_PISTES_WASM_RUNNER")?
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
        curves: whole(
            "T3DD_PREP_PISTES_CURVES",
            pick(DEFAULT_CURVES, TRIAL_CURVES),
            1,
        )?,
        keys,
        kinds: names(lookup, "T3DD_PREP_PISTES_KINDS", &KINDS)?,
        readings: names(lookup, "T3DD_PREP_PISTES_READINGS", &READINGS)?,
        curve_rates,
        frame_rate,
        seconds,
        roundtrip_curves: whole(
            "T3DD_PREP_PISTES_ROUNDTRIP_CURVES",
            pick(DEFAULT_CURVES, TRIAL_CURVES),
            1,
        )?,
        roundtrip_seconds,
        samples: whole(
            "T3DD_PREP_PISTES_SAMPLES",
            pick(DEFAULT_SAMPLES, TRIAL_SAMPLES),
            least_samples,
        )?,
        sample_ms: whole(
            "T3DD_PREP_PISTES_SAMPLE_MS",
            pick(DEFAULT_SAMPLE_MS, TRIAL_MS),
            1,
        )?,
        warmup_ms: whole(
            "T3DD_PREP_PISTES_WARMUP_MS",
            pick(DEFAULT_WARMUP_MS, TRIAL_MS),
            1,
        )?,
        seed: whole("T3DD_PREP_PISTES_SEED", DEFAULT_SEED, 0)?,
        bezier_steps: u32_setting(
            lookup,
            "T3DD_PREP_PISTES_BEZIER_STEPS",
            DEFAULT_BEZIER_STEPS,
            0,
        )?,
        check_images: whole(
            "T3DD_PREP_PISTES_CHECK_IMAGES",
            pick(DEFAULT_CHECK_IMAGES, TRIAL_CHECK_IMAGES),
            1,
        )?,
        wasm_target: lookup("T3DD_PREP_PISTES_WASM_TARGET")?
            .unwrap_or_else(|| DEFAULT_WASM_TARGET.into()),
        wasm_runner,
    })
}

/// The settings of a measure with every default: read from nothing, by the same reading as a
/// run, so that no default can be written twice. The defaults the name of a variant is told
/// from (a trial never writes under the name, bench-runner).
fn measure_defaults() -> Result<Settings, Stop> {
    read_in(&|_| Ok(None), false)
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
    /// of the published result: the parts run, when not all; then each setting that changes the
    /// figures of a part that runs, when it is not its default (that of a measure: a trial never
    /// writes under the name, `bench-runner`): the kinds and the readings (parts `evaluate`,
    /// `wasm`), the curve rates; then, named, always the rate of the images (`frame`, reduced,
    /// compared as a number), the keys and the seed; with `evaluate` or `wasm`, the curves, the
    /// length of the sequence (`seconds`), the Newton steps (`bezier`) and the images checked
    /// (`check`); with `roundtrip`, its curves and lengths (`rtcurves`, `rtseconds`); with `wasm`,
    /// its target and runner (`target`, `runner`, its words joined by `_`). A `/` is written `_`,
    /// a file name having no `/`. The settings of the precision (samples, their length, the
    /// warm-up) keep the name, as in the other benches.
    pub fn variant_parts(&self) -> Vec<String> {
        // The defaults, read as a run reads them; unreadable (a default written wrong, which the
        // test `the_defaults_are_read_as_a_run_reads_them` refuses), every run is a variant.
        let Ok(d) = measure_defaults() else {
            return vec![UNREAD_DEFAULTS.to_owned()];
        };
        let evaluated = self.runs("evaluate") || self.runs("wasm");
        let round_trip = self.runs("roundtrip");
        let mut out = Vec::new();
        if self.parts != d.parts {
            out.push(self.parts.join("-"));
        }
        if evaluated && self.kinds != d.kinds {
            out.push(self.kinds.join("-"));
        }
        if evaluated && self.readings != d.readings {
            out.push(self.readings.join("-"));
        }
        // The curve rates reduced and sorted: the same set, written otherwise or in another
        // order, keeps the published name.
        let curve_rates = |texts: &[String]| -> Vec<String> {
            let mut names: Vec<String> = texts.iter().map(|t| rate_name(t)).collect();
            names.sort();
            names
        };
        let read = curve_rates(&self.curve_rates);
        if read != curve_rates(&d.curve_rates) {
            out.push(read.join("-"));
        }
        let mut named = |asked: bool, name: &str, value: String, default: String| {
            if asked && value != default {
                out.push(format!("{name}{}", value.replace('/', "_")));
            }
        };
        let text = |n: u64| n.to_string();
        let joined = |list: &[u64]| {
            list.iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join("_")
        };
        named(
            true,
            "frame",
            rate_name(&self.frame_rate),
            rate_name(&d.frame_rate),
        );
        named(true, "keys", text(self.keys), text(d.keys));
        named(true, "seed", text(self.seed), text(d.seed));
        named(evaluated, "curves", text(self.curves), text(d.curves));
        named(evaluated, "seconds", text(self.seconds), text(d.seconds));
        named(
            evaluated,
            "bezier",
            text(self.bezier_steps),
            text(d.bezier_steps),
        );
        named(
            evaluated,
            "check",
            text(self.check_images),
            text(d.check_images),
        );
        named(
            round_trip,
            "rtcurves",
            text(self.roundtrip_curves),
            text(d.roundtrip_curves),
        );
        named(
            round_trip,
            "rtseconds",
            joined(&self.roundtrip_seconds),
            joined(&d.roundtrip_seconds),
        );
        let wasm = self.runs("wasm");
        named(
            wasm,
            "target",
            self.wasm_target.clone(),
            d.wasm_target.clone(),
        );
        named(
            wasm,
            "runner",
            self.wasm_runner.join("_"),
            d.wasm_runner.join("_"),
        );
        out
    }

    /// Whether the runner of the part `wasm` is the default one (`wasmtime`), whose installer
    /// the result can name.
    pub fn wasm_runner_is_default(&self) -> bool {
        measure_defaults().is_ok_and(|d| d.wasm_runner == self.wasm_runner)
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

    /// The settings of a measure with every default: those `variant_parts` compares with, read
    /// from nothing by the same reading as a run (`measure_defaults`), without the environment
    /// of the test.
    fn defaults() -> Settings {
        let read = measure_defaults();
        assert!(
            read.is_ok(),
            "the defaults are not read as a run reads them"
        );
        read.unwrap_or_else(|_| panic!("the defaults are not read"))
    }

    /// The defaults read from nothing are the run's: a default changed is changed in both, and a
    /// default a run would refuse fails here.
    #[test]
    fn the_defaults_are_read_as_a_run_reads_them() {
        let d = defaults();
        assert_eq!(d.parts, PARTS);
        assert_eq!(d.curves, DEFAULT_CURVES);
        assert_eq!(d.samples, DEFAULT_SAMPLES);
        assert!(d.wasm_runner_is_default());
        // A trial read from nothing has its own, smaller defaults.
        let trial = read_in(&|_| Ok(None), true);
        assert!(trial.is_ok_and(|t| t.curves == TRIAL_CURVES));
        // A setting given is read, and a wrong one refused.
        let given = |name: &str| Ok((name == "T3DD_PREP_PISTES_KEYS").then(|| "4".to_owned()));
        assert!(read_in(&given, false).is_ok_and(|s| s.keys == 4));
        let wrong = |name: &str| Ok((name == "T3DD_PREP_PISTES_SEED").then(|| "x".to_owned()));
        assert!(read_in(&wrong, false).is_err());
        let mut other = defaults();
        other.wasm_runner = vec!["wasmer".into()];
        assert!(!other.wasm_runner_is_default());
    }

    #[test]
    fn the_default_parts_keep_the_published_name() {
        let mut s = defaults();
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
        // Every setting that changes the figures of a part that runs, named; the round trip's
        // only when it runs.
        s.frame_rate = "60000/1001".into();
        s.curves = 5;
        s.keys = 4;
        s.seconds = 30;
        s.seed = 7;
        s.bezier_steps = 8;
        s.check_images = 9;
        s.roundtrip_curves = 6;
        s.roundtrip_seconds = vec![60, 3600];
        let named = s.variant_parts();
        assert_eq!(
            named[4..],
            [
                "frame60000_1001",
                "keys4",
                "seed7",
                "curves5",
                "seconds30",
                "bezier8",
                "check9"
            ]
            .map(str::to_owned)
        );
        // The wasm part: its target and runner, when not theirs by default.
        s.parts = vec!["wasm".into()];
        s.wasm_target = "wasm32-wasip2".into();
        s.wasm_runner = vec!["/opt/wasmtime".into(), "run".into(), "-W".into()];
        assert_eq!(
            s.variant_parts()[s.variant_parts().len() - 2..],
            ["targetwasm32-wasip2", "runner_opt_wasmtime_run_-W"].map(str::to_owned)
        );
        s.parts = vec!["evaluate".into()];
        assert!(!s.variant_parts().iter().any(|p| p.starts_with("target")));
        // The round trip alone: its own settings named, the kinds and readings not.
        s.parts = vec!["roundtrip".into()];
        assert_eq!(
            s.variant_parts(),
            [
                "roundtrip",
                "24000_1001",
                "frame60000_1001",
                "keys4",
                "seed7",
                "rtcurves6",
                "rtseconds60_3600"
            ]
            .map(str::to_owned)
        );
        // The precision keeps the name; the rates are numbers, not texts.
        let mut precise = defaults();
        (precise.samples, precise.sample_ms, precise.warmup_ms) = (40, 900, 900);
        precise.frame_rate = "240/2".into();
        precise.curve_rates = vec!["48000/2002".into(), "120/1".into()];
        assert!(precise.variant_parts().is_empty());
        // The same set in another order keeps the name; a set that differs is named sorted.
        precise.curve_rates = vec!["120".into(), "24000/1001".into()];
        assert!(precise.variant_parts().is_empty());
        precise.curve_rates = vec!["120".into(), "60".into()];
        assert_eq!(precise.variant_parts(), ["120-60".to_owned()]);
        precise.frame_rate = "120000/2002".into();
        precise.curve_rates = vec!["48000/2002".into()];
        assert_eq!(
            precise.variant_parts(),
            ["24000_1001", "frame60000_1001"].map(str::to_owned)
        );
    }
}

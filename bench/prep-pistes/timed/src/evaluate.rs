//! The part `evaluate`: the time of one image for every curve, per form of the time and per
//! reading, curve rate by curve rate and kind by kind (README.md, « Ce que le banc mesure »). The six
//! cases of a rate and a kind (three forms, two readings) are timed in the same rounds, in an order
//! drawn again at every round; then an untimed check says that the three forms evaluate the same
//! curves.

use crate::curves::{Forms, IN, Kind, OUT, Rate, Shape, TickForm};
use crate::eval::{
    self, Common, Reading, Seconds, bezier_parameter, bezier_residual, seconds_place, ticks_place,
};
use crate::fields;
use crate::params::TrackParams;
use bench_runner::ParamsReader;
use bench_runner::SplitMix64;
use bench_runner::timing::{self, Call, Timed};
use serde_json::{Value, json};
use std::hint::black_box;

/// The forms of the time (the demand's (a), (b) and (c)).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    Ticks,
    F32,
    F64,
}

pub const FORMS: [Form; 3] = [Form::Ticks, Form::F32, Form::F64];

impl Form {
    pub fn name(self) -> &'static str {
        match self {
            Form::Ticks => fields::TICKS,
            Form::F32 => fields::F32_SECONDS,
            Form::F64 => fields::F64_SECONDS,
        }
    }
}

/// The state of a play: the next image, the keys each curve was at, the values of the last image.
struct Play {
    reading: Reading,
    /// The images of the sequence: `0..frames`.
    frames: i64,
    next: i64,
    /// The seed and the label of the draws: the same for the three forms of a rate, a kind and
    /// a reading.
    seed: u64,
    draws: String,
    rng: SplitMix64,
    /// The image the last pass evaluated.
    last: i64,
    cursors: Vec<u32>,
    out: Vec<f32>,
}

impl Play {
    fn new(reading: Reading, frames: i64, curves: usize, seed: u64, draws: String) -> Play {
        Play {
            reading,
            frames,
            next: 0,
            rng: SplitMix64::labelled(seed, &draws),
            seed,
            draws,
            last: 0,
            cursors: vec![0; curves],
            out: vec![0.0; curves],
        }
    }

    /// Sample `k` starts, out of the time: the draws start again from a seed of their own,
    /// `<draws> <k>`, so that sample `k` of every form plays the same images from its start, and
    /// the same from one launch to the next. The random reading draws its jumps from it; the
    /// sequential one, the image it starts at.
    fn sample(&mut self, k: usize) {
        self.rng = SplitMix64::labelled(self.seed, &format!("{} {k}", self.draws));
        if self.reading == Reading::Sequential {
            // `frames` is at least one and below an i64: the draw is too.
            self.next = self.rng.below(self.frames as u64) as i64;
        }
    }

    /// The image of the next pass: the one after the last, back to the first at the end of the
    /// sequence; or one drawn anywhere in it.
    fn frame(&mut self) -> i64 {
        let frame = match self.reading {
            Reading::Sequential => {
                let f = self.next;
                self.next = if f + 1 >= self.frames { 0 } else { f + 1 };
                f
            }
            // `frames` is at least one and below an i64: the draw is too.
            Reading::Random => self.rng.below(self.frames as u64) as i64,
        };
        self.last = frame;
        frame
    }
}

/// A case of form (a): a pass is one image of every curve; a new sample, [`Play::sample`].
fn ticks_case<'a, const SEQUENTIAL: bool>(
    c: &'a Common<'a>,
    form: &'a TickForm,
    frame_rate: Rate,
    play: &'a mut Play,
) -> Box<dyn FnMut(Call) -> Result<(), String> + 'a> {
    Box::new(move |call| match call {
        Call::Sample(k) => {
            play.sample(k);
            Ok(())
        }
        Call::Pass => {
            let frame = black_box(play.frame());
            let rate = black_box(frame_rate);
            eval::ticks_pass::<SEQUENTIAL>(c, form, frame, rate, &mut play.cursors, &mut play.out);
            black_box(play.out.as_slice());
            Ok(())
        }
    })
}

/// A case of forms (b) and (c): a pass is the instant of the image in seconds
/// ([`Seconds::of_tick`], once per image), then one image of every curve; a new sample,
/// [`Play::sample`].
fn seconds_case<'a, T: Seconds + 'a, const SEQUENTIAL: bool>(
    c: &'a Common<'a>,
    times: &'a [T],
    slopes: &'a [[f32; 2]],
    frame_rate: Rate,
    play: &'a mut Play,
) -> Box<dyn FnMut(Call) -> Result<(), String> + 'a> {
    Box::new(move |call| match call {
        Call::Sample(k) => {
            play.sample(k);
            Ok(())
        }
        Call::Pass => {
            let frame = black_box(play.frame());
            let t = T::of_tick(frame, black_box(frame_rate));
            let (cursors, out) = (&mut play.cursors, &mut play.out);
            eval::seconds_pass::<T, SEQUENTIAL>(c, times, slopes, t, cursors, out);
            black_box(play.out.as_slice());
            Ok(())
        }
    })
}

impl Forms {
    fn common(&self, bezier_steps: u32) -> Common<'_> {
        Common {
            keys: self.shape.keys,
            kinds: &self.shape.kinds,
            values: &self.shape.values,
            handles: &self.shape.handles,
            bezier_steps,
        }
    }

    /// One image of `form`, read at random, into `out`.
    fn image(&self, c: &Common, form: Form, frame: i64, frame_rate: Rate, out: &mut [f32]) {
        let none = &mut [];
        match form {
            Form::Ticks => eval::ticks_pass::<false>(c, &self.ticks, frame, frame_rate, none, out),
            Form::F32 => {
                let t = frame_rate.seconds_f32(frame);
                eval::seconds_pass::<f32, false>(c, &self.s32, &self.shape.slopes, t, none, out);
            }
            Form::F64 => {
                let t = frame_rate.seconds_f64(frame);
                eval::seconds_pass::<f64, false>(c, &self.s64, &self.shape.slopes, t, none, out);
            }
        }
    }
}

/// What the untimed check counts for one float form against the ticks.
#[derive(Default)]
struct Agreement {
    /// Values whose keys around the instant are not those of the ticks: the float lands on the
    /// other side of a key.
    other_keys: u64,
    /// Of the others, the largest difference with the value from the ticks.
    largest_difference: f32,
}

impl Agreement {
    fn add(&mut self, same_keys: bool, difference: f32) {
        if same_keys {
            self.largest_difference = self.largest_difference.max(difference);
        } else {
            self.other_keys += 1;
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "values_on_other_keys": self.other_keys,
            "largest_difference_on_the_same_keys": self.largest_difference,
        })
    }
}

/// The check: at `frames` images drawn from `seed`, each float form against the ticks; and the
/// largest residual of the Bézier parameter.
fn agreement(
    data: &Forms,
    c: &Common,
    frame_rate: Rate,
    images: i64,
    frames: u64,
    seed: u64,
) -> Value {
    let (shape, k) = (&data.shape, data.shape.keys);
    let mut rng = SplitMix64::labelled(seed, fields::AGREEMENT);
    let (mut f32s, mut f64s) = (Agreement::default(), Agreement::default());
    let mut residual = 0.0f32;
    let mut cursor = 0;
    for _ in 0..frames {
        // At least one image, below an i64: the draw is too.
        let frame = rng.below(images as u64) as i64;
        let (t32, t64) = (frame_rate.seconds_f32(frame), frame_rate.seconds_f64(frame));
        for curve in 0..shape.curves() {
            let base = curve * k;
            let kind = shape.kinds[curve];
            let rate = data.ticks.rates[curve];
            let at = |place: eval::Place, slopes: &[[f32; 2]]| {
                eval::value(c, kind, slopes, base + place.key, place.share, place.span)
            };
            let times = &data.ticks.times[base..base + k];
            let a = ticks_place::<false>(times, rate, frame, frame_rate, &mut cursor);
            let b = seconds_place::<f32, false>(&data.s32[base..base + k], t32, &mut cursor);
            let d = seconds_place::<f64, false>(&data.s64[base..base + k], t64, &mut cursor);
            let va = at(a, &data.ticks.slopes);
            f32s.add(b.key == a.key, (at(b, &shape.slopes) - va).abs());
            f64s.add(d.key == a.key, (at(d, &shape.slopes) - va).abs());
            if kind == Kind::Bezier {
                let x1 = shape.handles[base + a.key][OUT][0];
                let x2 = 1.0 - shape.handles[base + a.key + 1][IN][0];
                let u = a.share.clamp(0.0, 1.0);
                let s = bezier_parameter(u, x1, x2, c.bezier_steps);
                residual = residual.max(bezier_residual(u, x1, x2, s));
            }
        }
    }
    json!({
        "images_checked": frames,
        "values_checked_per_form": frames * shape.curves() as u64,
        fields::F32_SECONDS: f32s.to_json(),
        fields::F64_SECONDS: f64s.to_json(),
        "bezier_largest_residual": if shape.kinds.contains(&Kind::Bezier) { json!(residual) } else { Value::Null },
    })
}

pub fn run(p: &ParamsReader) -> Result<Value, String> {
    let curves = p.count(fields::CURVES)?;
    let keys = p.count(fields::KEYS)?;
    let kinds = p.kinds(fields::KINDS)?;
    let readings = p.readings(fields::READINGS)?;
    let curve_rates = p.rates(fields::CURVE_RATES)?;
    let frame_rate = p.rate(fields::FRAME_RATE)?;
    let seconds = p.whole(fields::SECONDS)?;
    let bezier_steps = p.whole_u32(fields::BEZIER_STEPS)?;
    let check_frames = p.whole(fields::CHECK_FRAMES)?;
    let seed = p.whole(fields::SEED)?;
    let protocol = p.protocol()?;
    if u32::try_from(keys).is_err() {
        return Err(format!("{keys} keys: a cursor is a u32"));
    }
    let images = frame_rate
        .last_tick(seconds)
        .and_then(|last| last.checked_add(1))
        .ok_or_else(|| format!("{seconds} s at {} pass an i64", frame_rate.text()))?;
    // Read in this process, out of what is timed: the noise rule of the command reads it.
    let changes = bench_runner::clock_step_changes()?;
    let clock_step_ns = bench_runner::clock_step_ns(changes);

    let layout: Vec<(Form, Reading)> = FORMS
        .iter()
        .flat_map(|f| readings.iter().map(move |r| (*f, *r)))
        .collect();
    let mut groups = Vec::new();
    for &rate in &curve_rates {
        for &kind in &kinds {
            let data = Forms::of(Shape::draw(curves, keys, kind, rate, seconds, seed)?);
            let c = data.common(bezier_steps);
            let label = format!("{} {}", rate.text(), kind.name());
            let mut plays: Vec<Play> = layout
                .iter()
                .map(|(_, reading)| {
                    // The same draws for the three forms, started again at each sample
                    // (`Play::sample`): sample k of each form plays the same images.
                    let draws = format!("{label} {}", reading.name());
                    Play::new(*reading, images, curves, seed, draws)
                })
                .collect();
            let mut cases: Vec<Timed> = Vec::with_capacity(layout.len());
            for (play, &(form, reading)) in plays.iter_mut().zip(&layout) {
                let sequential = reading == Reading::Sequential;
                let (c, d) = (&c, &data);
                let slopes = &d.shape.slopes;
                let pass = match (form, sequential) {
                    (Form::Ticks, true) => ticks_case::<true>(c, &d.ticks, frame_rate, play),
                    (Form::Ticks, false) => ticks_case::<false>(c, &d.ticks, frame_rate, play),
                    (Form::F32, true) => {
                        seconds_case::<f32, true>(c, &d.s32, slopes, frame_rate, play)
                    }
                    (Form::F32, false) => {
                        seconds_case::<f32, false>(c, &d.s32, slopes, frame_rate, play)
                    }
                    (Form::F64, true) => {
                        seconds_case::<f64, true>(c, &d.s64, slopes, frame_rate, play)
                    }
                    (Form::F64, false) => {
                        seconds_case::<f64, false>(c, &d.s64, slopes, frame_rate, play)
                    }
                };
                cases.push(Timed {
                    id: format!("{}/{}", form.name(), reading.name()),
                    pass,
                });
            }
            let timed = timing::measure(env!("CARGO_PKG_NAME"), &mut cases, protocol, &label)?;
            drop(cases);

            // The sequential reading against the random one at its last image: the same bits.
            let mut sequential_equals_random = serde_json::Map::new();
            let mut random = vec![0.0f32; curves];
            for (play, (form, _)) in plays.iter().zip(&layout) {
                // Out of the timing: the random reading is redone here, whichever readings are
                // timed.
                if play.reading == Reading::Sequential {
                    data.image(&c, *form, play.last, frame_rate, &mut random);
                    let differing = play
                        .out
                        .iter()
                        .zip(&random)
                        .filter(|(s, r)| s.to_bits() != r.to_bits())
                        .count();
                    sequential_equals_random.insert(
                        form.name().into(),
                        json!({ "image": play.last, fields::VALUES_DIFFERING: differing }),
                    );
                }
            }
            let cases: Vec<Value> = layout
                .iter()
                .zip(timed)
                .map(|((form, reading), mut entry)| {
                    entry[fields::FORM] = json!(form.name());
                    entry[fields::READING] = json!(reading.name());
                    entry
                })
                .collect();
            groups.push(json!({
                fields::CURVE_RATE: rate.text(),
                fields::KIND: kind.name(),
                fields::LAST_TICK: data.shape.last_tick(),
                fields::CASES: cases,
                fields::AGREEMENT: agreement(&data, &c, frame_rate, images, check_frames, seed),
                fields::SEQUENTIAL_EQUALS_RANDOM: sequential_equals_random,
            }));
        }
    }
    Ok(json!({
        fields::CLOCK_STEP_NS: clock_step_ns,
        fields::CLOCK_STEP_CHANGES: changes,
        fields::CURVES: curves,
        fields::KEYS: keys,
        fields::FRAME_RATE: frame_rate.text(),
        fields::SECONDS: seconds,
        "images": images,
        fields::BEZIER_STEPS: bezier_steps,
        fields::DATA_RANGES: crate::curves::data_ranges(),
        fields::GROUPS: groups,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The images a play passes through in sample `k`.
    fn images_of(play: &mut Play, k: usize, passes: usize) -> Vec<i64> {
        play.sample(k);
        (0..passes).map(|_| play.frame()).collect()
    }

    /// Sample k of any form starts on the same images, whatever its play did before, and the
    /// same from one launch to the next.
    #[test]
    fn every_form_starts_a_sample_on_the_same_images() {
        for reading in [Reading::Random, Reading::Sequential] {
            let draws = || format!("120 linear {}", reading.name());
            let mut ticks = Play::new(reading, 7201, 1, 3, draws());
            let mut f32s = Play::new(reading, 7201, 1, 3, draws());
            // One form ran more passes than the other before.
            for _ in 0..57 {
                ticks.frame();
            }
            let a = images_of(&mut ticks, 4, 20);
            let b = images_of(&mut f32s, 4, 30);
            assert_eq!(a[..], b[..20], "{reading:?}");
            assert_ne!(a, images_of(&mut ticks, 5, 20), "{reading:?}");
        }
        // Sequential: from the image drawn, one after the other.
        let mut play = Play::new(Reading::Sequential, 7201, 1, 3, "x".into());
        let images = images_of(&mut play, 0, 3);
        assert_eq!(images[1], (images[0] + 1) % 7201);
    }
}

//! The part `evaluate`: the time of one image for every curve, per form of the time and per
//! reading, curve rate by curve rate and kind by kind (README.md, « Ce qui est mesuré »). The six
//! cases of a rate and a kind (three forms, two readings) are timed in the same rounds, in an order
//! drawn again at every round; then an untimed check says that the three forms evaluate the same
//! curves.

use crate::curves::{IN, Kind, OUT, Rate, Rng, Shape, TickForm, seconds_f32, seconds_f64};
use crate::eval::{
    self, Common, Reading, Seconds, bezier_parameter, bezier_residual, seconds_place, ticks_place,
};
use crate::params::Params;
use crate::timing::{self, Timed};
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
            Form::Ticks => "ticks",
            Form::F32 => "f32-seconds",
            Form::F64 => "f64-seconds",
        }
    }
}

/// The state of a play: the next image, the keys each curve was at, the values of the last image.
struct Play {
    reading: Reading,
    /// The images of the sequence: `0..frames`.
    frames: i64,
    next: i64,
    rng: Rng,
    /// The image the last pass evaluated.
    last: i64,
    cursors: Vec<u32>,
    out: Vec<f32>,
}

impl Play {
    fn new(reading: Reading, frames: i64, curves: usize, rng: Rng) -> Play {
        Play {
            reading,
            frames,
            next: 0,
            rng,
            last: 0,
            cursors: vec![0; curves],
            out: vec![0.0; curves],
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

/// A pass of form (a): one image of every curve.
fn ticks_case<'a, const SEQUENTIAL: bool>(
    c: &'a Common<'a>,
    form: &'a TickForm,
    frame_rate: Rate,
    play: &'a mut Play,
) -> Box<dyn FnMut() + 'a> {
    Box::new(move || {
        let frame = black_box(play.frame());
        let rate = black_box(frame_rate);
        eval::ticks_pass::<SEQUENTIAL>(c, form, frame, rate, &mut play.cursors, &mut play.out);
        black_box(play.out.as_slice());
    })
}

/// A pass of forms (b) and (c): the instant of the image in seconds (`at`, once per image), then
/// one image of every curve.
fn seconds_case<'a, T: Seconds + 'a, const SEQUENTIAL: bool>(
    c: &'a Common<'a>,
    times: &'a [T],
    slopes: &'a [[f32; 2]],
    at: impl Fn(i64, Rate) -> T + 'a,
    frame_rate: Rate,
    play: &'a mut Play,
) -> Box<dyn FnMut() + 'a> {
    Box::new(move || {
        let frame = black_box(play.frame());
        let t = at(frame, black_box(frame_rate));
        eval::seconds_pass::<T, SEQUENTIAL>(c, times, slopes, t, &mut play.cursors, &mut play.out);
        black_box(play.out.as_slice());
    })
}

/// The data of one rate and one kind, in the three forms.
struct Forms {
    shape: Shape,
    ticks: TickForm,
    s32: Vec<f32>,
    s64: Vec<f64>,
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
    let mut rng = Rng::new(seed, "agreement");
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
        "f32-seconds": f32s.to_json(),
        "f64-seconds": f64s.to_json(),
        "bezier_largest_residual": if shape.kinds.contains(&Kind::Bezier) { json!(residual) } else { Value::Null },
    })
}

pub fn run(p: &Params) -> Result<Value, String> {
    let curves = p.count("curves")?;
    let keys = p.count("keys")?;
    let kinds = p.kinds("kinds")?;
    let readings = p.readings("readings")?;
    let curve_rates = p.rates("curve_rates")?;
    let frame_rate = p.rate("frame_rate")?;
    let seconds = p.whole("seconds")?;
    let bezier_steps = u32::try_from(p.whole("bezier_steps")?)
        .map_err(|_| "the parameter bezier_steps is too large".to_owned())?;
    let check_frames = p.whole("check_frames")?;
    let seed = p.whole("seed")?;
    let protocol = p.protocol()?;
    if u32::try_from(keys).is_err() {
        return Err(format!("{keys} keys: a cursor is a u32"));
    }
    let images = frame_rate
        .last_tick(seconds)
        .and_then(|last| last.checked_add(1))
        .ok_or_else(|| format!("{seconds} s at {} pass an i64", frame_rate.text()))?;
    // Read in this process, out of what is timed: the noise rule of the command reads it.
    let changes = bench_runner::DEFAULT_CLOCK_STEP_CHANGES;
    let clock_step_ns = bench_runner::clock_step_ns(changes);

    let mut groups = Vec::new();
    for &rate in &curve_rates {
        for &kind in &kinds {
            let shape = Shape::draw(curves, keys, kind, rate, seconds, seed)?;
            let data = Forms {
                ticks: TickForm::of(&shape),
                s32: seconds_f32(&shape),
                s64: seconds_f64(&shape),
                shape,
            };
            let c = data.common(bezier_steps);
            let layout: Vec<(Form, Reading)> = FORMS
                .iter()
                .flat_map(|f| readings.iter().map(move |r| (*f, *r)))
                .collect();
            let label = format!("{} {}", rate.text(), kind.name());
            let mut plays: Vec<Play> = layout
                .iter()
                .map(|(form, reading)| {
                    let draws = format!("{label} {} {}", form.name(), reading.name());
                    Play::new(*reading, images, curves, Rng::new(seed, &draws))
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
                        seconds_case::<f32, true>(c, &d.s32, slopes, at32, frame_rate, play)
                    }
                    (Form::F32, false) => {
                        seconds_case::<f32, false>(c, &d.s32, slopes, at32, frame_rate, play)
                    }
                    (Form::F64, true) => {
                        seconds_case::<f64, true>(c, &d.s64, slopes, at64, frame_rate, play)
                    }
                    (Form::F64, false) => {
                        seconds_case::<f64, false>(c, &d.s64, slopes, at64, frame_rate, play)
                    }
                };
                cases.push(Timed {
                    id: format!("{}/{}", form.name(), reading.name()),
                    pass,
                });
            }
            let timed = timing::measure(&mut cases, protocol, &label);
            drop(cases);

            // The sequential reading against the random one at its last image: the same bits.
            let mut sequential_equals_random = serde_json::Map::new();
            let mut random = vec![0.0f32; curves];
            for (play, (form, _)) in plays.iter().zip(&layout) {
                if play.reading == Reading::Sequential && readings.contains(&Reading::Random) {
                    data.image(&c, *form, play.last, frame_rate, &mut random);
                    let differing = play
                        .out
                        .iter()
                        .zip(&random)
                        .filter(|(s, r)| s.to_bits() != r.to_bits())
                        .count();
                    sequential_equals_random.insert(
                        form.name().into(),
                        json!({ "image": play.last, "values_differing": differing }),
                    );
                }
            }
            let cases: Vec<Value> = layout
                .iter()
                .zip(timed)
                .map(|((form, reading), mut entry)| {
                    entry["form"] = json!(form.name());
                    entry["reading"] = json!(reading.name());
                    entry
                })
                .collect();
            groups.push(json!({
                "curve_rate": rate.text(),
                "kind": kind.name(),
                "last_tick": data.shape.last_tick(),
                "cases": cases,
                "agreement": agreement(&data, &c, frame_rate, images, check_frames, seed),
                "sequential_equals_random": sequential_equals_random,
            }));
        }
    }
    Ok(json!({
        "clock_step_ns": clock_step_ns,
        "clock_step_changes": changes,
        "curves": curves,
        "keys": keys,
        "frame_rate": frame_rate.text(),
        "seconds": seconds,
        "images": images,
        "bezier_steps": bezier_steps,
        "groups": groups,
    }))
}

/// The instant of image `frame` of `rate` in seconds, the nearest `f32` and `f64`
/// ([`Rate::seconds_f32`]).
fn at32(frame: i64, rate: Rate) -> f32 {
    rate.seconds_f32(frame)
}

fn at64(frame: i64, rate: Rate) -> f64 {
    rate.seconds_f64(frame)
}

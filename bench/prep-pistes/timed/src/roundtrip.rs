//! The part `roundtrip`: curves written in the form of a document (`scene.md` §3.20, one track per
//! object, each key `{ t = <time>, v = <value>, … }`), the floats by the writers the design retains
//! (DEC-221: `ryu` for an `f32`, `zmij` for an `f64`), then read back by `toml_parser`, the
//! design's reader, block by block; each key compared with the one written, bit for bit, and the image each key's
//! time falls on compared with the image of its exact instant (README.md, « Aller-retour »).

use crate::curves::{
    CaseKind, IN, Kind, OUT, Rate, Shape, TickForm, frame_of_seconds, rescale_floor, seconds_f32,
    seconds_f64,
};
use crate::evaluate::{FORMS, Form};
use crate::params::Params;
use serde_json::{Value, json};
use std::borrow::Cow;
use std::fmt::Write as _;
use toml_parser::decoder::{IntegerRadix, ScalarKind};
use toml_parser::parser::{Event, EventKind, parse_document};
use toml_parser::{ErrorSink, ParseError, Source};

/// The head of a document, and the fixed parts of each track: the format of `scene.md` §3.4;
/// a component and a field of the bench's own.
const HEAD: &str = "format = \"t3dd.scene.v1\"\n";
const TRACK: &str = "[[object.track]]\ncomponent = \"bench.curve@1\"\nfield = \"value\"\n\n";
/// The header of a curve's table, as its words.
const CURVE_TABLE: [&str; 3] = ["object", "track", "curve"];
/// The ends of a curve: held (`scene.md` §3.20, `before`, `after`).
const ENDS: &str = "before = \"hold\"\nafter = \"hold\"\n";
/// The session part of the identities of the objects (`scene.md` §3.8): any fixed value.
const SESSION: u64 = 0x1f2c_4a1b_7e3d_5f60;

/// The curves of a case, in every form, as the document is written and checked.
struct Written {
    shape: Shape,
    ticks: TickForm,
    s32: Vec<f32>,
    s64: Vec<f64>,
}

impl Written {
    /// The bits of the time of key `at` in `form`.
    fn time_bits(&self, form: Form, at: usize) -> u64 {
        match form {
            // The bits of the i64, as they are.
            Form::Ticks => self.ticks.times[at] as u64,
            Form::F32 => u64::from(self.s32[at].to_bits()),
            Form::F64 => self.s64[at].to_bits(),
        }
    }

    /// The slopes of key `at` as `form` writes them: per tick for the ticks, per second otherwise.
    fn slopes(&self, form: Form, at: usize) -> [f32; 2] {
        match form {
            Form::Ticks => self.ticks.slopes[at],
            Form::F32 | Form::F64 => self.shape.slopes[at],
        }
    }
}

/// The document of `w` in `form`.
fn write(w: &Written, form: Form) -> String {
    let (shape, k) = (&w.shape, w.shape.keys);
    let mut out = String::with_capacity(shape.ticks.len() * 64);
    let mut f32_text = ryu::Buffer::new();
    let mut f64_text = zmij::Buffer::new();
    out.push_str(HEAD);
    for curve in 0..shape.curves() {
        let kind = shape.kinds[curve];
        let _ = write!(
            out,
            "\n[[object]]\nid = \"{SESSION:016x}-{:016x}\"\n\n{TRACK}[object.track.curve]\nkind = \"{}\"\n",
            curve + 1,
            kind.name()
        );
        if form == Form::Ticks {
            let _ = writeln!(out, "rate = \"{}\"", shape.rate.text());
        }
        out.push_str(ENDS);
        out.push_str("keys = [\n");
        for at in curve * k..(curve + 1) * k {
            out.push_str("  { t = ");
            match form {
                Form::Ticks => {
                    let _ = write!(out, "{}", w.ticks.times[at]);
                }
                Form::F32 => out.push_str(f32_text.format(w.s32[at])),
                Form::F64 => out.push_str(f64_text.format(w.s64[at])),
            }
            out.push_str(", v = ");
            out.push_str(f32_text.format(shape.values[at]));
            match kind {
                Kind::Hermite => {
                    let slopes = w.slopes(form, at);
                    out.push_str(", slope_in = ");
                    out.push_str(f32_text.format(slopes[IN]));
                    out.push_str(", slope_out = ");
                    out.push_str(f32_text.format(slopes[OUT]));
                }
                Kind::Bezier => {
                    for (name, side) in [("handle_in", IN), ("handle_out", OUT)] {
                        let [share, value] = shape.handles[at][side];
                        let _ = write!(out, ", {name} = [");
                        out.push_str(f32_text.format(share));
                        out.push_str(", ");
                        out.push_str(f32_text.format(value));
                        out.push(']');
                    }
                }
                Kind::Step | Kind::Linear => {}
            }
            out.push_str(" },\n");
        }
        out.push_str("]\n");
    }
    out
}

/// Counts the errors of the parser and of the decoder.
#[derive(Default)]
struct Errors(u64);

impl ErrorSink for Errors {
    fn report_error(&mut self, _error: ParseError) {
        self.0 += 1;
    }
}

/// A key as read: the bits of each field.
#[derive(Default)]
struct ReadKey {
    t: Option<u64>,
    v: Option<u32>,
    slopes: [Option<u32>; 2],
    handles: [Vec<u32>; 2],
}

/// What the reading counts, each key compared with the one written as it is read.
#[derive(Default)]
struct Counts {
    curves_read: u64,
    keys_read: u64,
    /// Curves whose kind or rate is not the one written, or that do not hold their keys.
    curves_differing: u64,
    /// Keys one of whose fields is not the one written, bit for bit, or missing, or more.
    keys_differing: u64,
    /// Keys whose exact instant is the start of an image: those a float can push to the image
    /// before.
    keys_at_an_image_start: u64,
    /// Keys whose time read falls on another image than its exact instant: the image of the time
    /// read as the exact binary fraction it is.
    keys_on_another_image_exact: u64,
    /// The same, the image computed in the type of the time (`floor(t × rate)` in `f32` or `f64`),
    /// as an evaluator in float seconds would.
    keys_on_another_image_in_float: u64,
    /// Scalars or keys out of place, and values of the wrong type.
    misplaced: u64,
}

/// The reader: `toml_parser`'s events, each key checked against `w` as soon as it closes.
struct Reader<'s, 'w> {
    /// The block being read: the spans of the events are its.
    source: Source<'s>,
    w: &'w Written,
    form: Form,
    frame_rate: Rate,
    decoder: Errors,
    /// The words of a table header being read.
    head: Option<Vec<Cow<'s, str>>>,
    /// The key of the curve's table being read (`kind`, `keys`…), and the key inside an inline
    /// table (`t`, `v`…).
    outer: Cow<'s, str>,
    inner: Cow<'s, str>,
    inline: u32,
    /// The curve being read (from 1), and its keys read.
    curve: usize,
    keys_of_curve: usize,
    key: ReadKey,
    counts: Counts,
}

impl<'s, 'w> Reader<'s, 'w> {
    /// A reader of `text`; given each block of it in turn (`source`).
    fn new(text: &'s str, w: &'w Written, form: Form, frame_rate: Rate) -> Self {
        Reader {
            source: Source::new(text),
            w,
            form,
            frame_rate,
            decoder: Errors::default(),
            head: None,
            outer: Cow::Borrowed(""),
            inner: Cow::Borrowed(""),
            inline: 0,
            curve: 0,
            keys_of_curve: 0,
            key: ReadKey::default(),
            counts: Counts::default(),
        }
    }

    fn key_text(&mut self, event: &Event) -> Cow<'s, str> {
        let mut key = Cow::Borrowed("");
        if let Some(raw) = self.source.get(event) {
            raw.decode_key(&mut key, &mut self.decoder);
        }
        key
    }

    /// A curve is over: it held all its keys, or it differs.
    fn close_curve(&mut self) {
        if self.curve > 0 && self.keys_of_curve != self.w.shape.keys {
            self.counts.curves_differing += 1;
        }
    }

    fn on(&mut self, event: Event) {
        match event.kind() {
            EventKind::StdTableOpen | EventKind::ArrayTableOpen => self.head = Some(Vec::new()),
            EventKind::StdTableClose => {
                if self.head.take().is_some_and(|words| words == CURVE_TABLE) {
                    self.close_curve();
                    self.curve += 1;
                    self.keys_of_curve = 0;
                    self.counts.curves_read += 1;
                }
                self.outer = Cow::Borrowed("");
            }
            EventKind::ArrayTableClose => {
                self.head = None;
                self.outer = Cow::Borrowed("");
            }
            EventKind::SimpleKey => {
                let key = self.key_text(&event);
                match &mut self.head {
                    Some(words) => words.push(key),
                    None if self.inline == 0 => self.outer = key,
                    None => self.inner = key,
                }
            }
            EventKind::InlineTableOpen => {
                self.inline += 1;
                if self.inline == 1 {
                    self.key = ReadKey::default();
                }
            }
            EventKind::InlineTableClose => {
                self.inline = self.inline.saturating_sub(1);
                if self.inline == 0 {
                    if self.outer == "keys" && self.curve > 0 {
                        let key = std::mem::take(&mut self.key);
                        self.check_key(&key);
                    } else {
                        self.counts.misplaced += 1;
                    }
                }
            }
            EventKind::Scalar => self.scalar(&event),
            EventKind::Error => self.counts.misplaced += 1,
            _ => {}
        }
    }

    fn scalar(&mut self, event: &Event) {
        let Some(raw) = self.source.get(event) else {
            self.counts.misplaced += 1;
            return;
        };
        let mut text: Cow<'s, str> = Cow::Borrowed("");
        let kind = raw.decode_scalar(&mut text, &mut self.decoder);
        let float32 = |text: &str| text.parse::<f32>().ok().map(f32::to_bits);
        let ok = if self.inline > 0 && self.outer == "keys" {
            match (&*self.inner, kind) {
                ("t", ScalarKind::Integer(IntegerRadix::Dec)) if self.form == Form::Ticks => {
                    // The bits of the i64, as they are.
                    self.key.t = text.parse::<i64>().ok().map(|t| t as u64);
                    self.key.t.is_some()
                }
                ("t", ScalarKind::Float) if self.form == Form::F32 => {
                    self.key.t = float32(&text).map(u64::from);
                    self.key.t.is_some()
                }
                ("t", ScalarKind::Float) if self.form == Form::F64 => {
                    self.key.t = text.parse::<f64>().ok().map(f64::to_bits);
                    self.key.t.is_some()
                }
                ("v", ScalarKind::Float) => {
                    self.key.v = float32(&text);
                    self.key.v.is_some()
                }
                ("slope_in", ScalarKind::Float) => {
                    self.key.slopes[IN] = float32(&text);
                    self.key.slopes[IN].is_some()
                }
                ("slope_out", ScalarKind::Float) => {
                    self.key.slopes[OUT] = float32(&text);
                    self.key.slopes[OUT].is_some()
                }
                ("handle_in", ScalarKind::Float) => float32(&text)
                    .map(|bits| self.key.handles[IN].push(bits))
                    .is_some(),
                ("handle_out", ScalarKind::Float) => float32(&text)
                    .map(|bits| self.key.handles[OUT].push(bits))
                    .is_some(),
                _ => false,
            }
        } else if self.inline == 0 && self.curve > 0 && ScalarKind::String == kind {
            let curve = self.curve - 1;
            match &*self.outer {
                "kind" => {
                    if text != self.w.shape.kinds[curve].name() {
                        self.counts.curves_differing += 1;
                    }
                    true
                }
                "rate" => {
                    if self.form != Form::Ticks || text != self.w.shape.rate.text() {
                        self.counts.curves_differing += 1;
                    }
                    true
                }
                "before" | "after" | "component" | "field" | "id" | "format" => true,
                _ => false,
            }
        } else {
            // The head of the document and of the objects: text, before the first curve.
            self.inline == 0 && ScalarKind::String == kind
        };
        if !ok {
            self.counts.misplaced += 1;
        }
    }

    /// Key `keys_of_curve` of curve `curve`, against the one written.
    fn check_key(&mut self, read: &ReadKey) {
        let (w, k) = (self.w, self.w.shape.keys);
        let curve = self.curve - 1;
        let index = self.keys_of_curve;
        self.keys_of_curve += 1;
        self.counts.keys_read += 1;
        if index >= k {
            self.counts.keys_differing += 1;
            return;
        }
        let at = curve * k + index;
        let kind = w.shape.kinds[curve];
        let bits = |v: f32| Some(v.to_bits());
        let slopes = w.slopes(self.form, at);
        let handles = |side: usize| -> Vec<u32> {
            w.shape.handles[at][side]
                .iter()
                .map(|v| v.to_bits())
                .collect()
        };
        let (want_slopes, want_handles) = match kind {
            Kind::Hermite => (
                [bits(slopes[IN]), bits(slopes[OUT])],
                [Vec::new(), Vec::new()],
            ),
            Kind::Bezier => ([None, None], [handles(IN), handles(OUT)]),
            Kind::Step | Kind::Linear => ([None, None], [Vec::new(), Vec::new()]),
        };
        let same = read.t == Some(w.time_bits(self.form, at))
            && read.v == bits(w.shape.values[at])
            && read.slopes == want_slopes
            && read.handles == want_handles;
        if !same {
            self.counts.keys_differing += 1;
        }
        // The image of the exact instant, and the images of the time read.
        let tick = w.shape.ticks[at];
        let (frame, rem, _) = rescale_floor(tick, w.shape.rate, self.frame_rate);
        if rem == 0 {
            self.counts.keys_at_an_image_start += 1;
        }
        let (exact, in_float) = match (self.form, read.t) {
            (_, None) => (None, None),
            (Form::Ticks, Some(t)) => {
                // The bits of the i64 back.
                let read_frame = rescale_floor(t as i64, w.shape.rate, self.frame_rate).0;
                (Some(read_frame), Some(read_frame))
            }
            (Form::F32, Some(t)) => {
                // The bits of an f32: below 2^32.
                let s = f32::from_bits(t as u32);
                let per_second = self.frame_rate.num as f32 / self.frame_rate.den as f32;
                (
                    frame_of_seconds(f64::from(s), self.frame_rate),
                    Some((s * per_second).floor() as i64),
                )
            }
            (Form::F64, Some(t)) => {
                let s = f64::from_bits(t);
                let per_second = f64::from(self.frame_rate.num) / f64::from(self.frame_rate.den);
                (
                    frame_of_seconds(s, self.frame_rate),
                    Some((s * per_second).floor() as i64),
                )
            }
        };
        if exact != Some(frame) {
            self.counts.keys_on_another_image_exact += 1;
        }
        if in_float != Some(frame) {
            self.counts.keys_on_another_image_in_float += 1;
        }
    }

    fn finish(mut self) -> Counts {
        self.close_curve();
        self.counts.misplaced += self.decoder.0;
        self.counts
    }
}

/// The line that opens an object's block: each block, from it to the next, is a TOML document
/// alone (`scene.md` §3.4), which the design reads one at a time.
const BLOCK_START: &str = "\n[[object]]";

/// The blocks of `text`: the head, then one per object.
fn blocks(text: &str) -> impl Iterator<Item = &str> {
    let starts = text.match_indices(BLOCK_START).map(|(at, _)| at + 1);
    let ends = starts.clone().chain(std::iter::once(text.len()));
    std::iter::once(0)
        .chain(starts)
        .zip(ends)
        .map(|(a, b)| &text[a..b])
}

/// Reads `text` in `form` block by block, as the design reads a scene, checking it against `w`;
/// adds the parser's errors.
fn read(text: &str, w: &Written, form: Form, frame_rate: Rate) -> Counts {
    let mut tokens = Vec::new();
    let mut parser = Errors::default();
    let mut reader = Reader::new(text, w, form, frame_rate);
    for block in blocks(text) {
        let source = Source::new(block);
        tokens.clear();
        tokens.extend(source.lex());
        reader.source = source;
        let mut receiver = |event: Event| reader.on(event);
        parse_document(&tokens, &mut receiver, &mut parser);
    }
    let mut counts = reader.finish();
    counts.misplaced += parser.0;
    counts
}

/// One case: its document in each form, written, read back and checked.
fn case(w: &Written, frame_rate: Rate, seconds: u64) -> Vec<Value> {
    let curves = w.shape.curves() as u64;
    let keys = w.shape.ticks.len() as u64;
    FORMS
        .iter()
        .map(|&form| {
            let text = write(w, form);
            let c = read(&text, w, form, frame_rate);
            json!({
                "curve_rate": w.shape.rate.text(),
                "seconds": seconds,
                "form": form.name(),
                "bytes": text.len(),
                "curves_written": curves,
                "keys_written": keys,
                "curves_read": c.curves_read,
                "keys_read": c.keys_read,
                "curves_differing": c.curves_differing + curves.abs_diff(c.curves_read),
                "keys_differing": c.keys_differing + keys.saturating_sub(c.keys_read),
                "keys_at_an_image_start": c.keys_at_an_image_start,
                "keys_on_another_image_exact": c.keys_on_another_image_exact,
                "keys_on_another_image_in_float": c.keys_on_another_image_in_float,
                "misplaced": c.misplaced,
            })
        })
        .collect()
}

pub fn run(p: &Params) -> Result<Value, String> {
    let curves = p.count("curves")?;
    let keys = p.count("keys")?;
    let curve_rates = p.rates("curve_rates")?;
    let frame_rate = p.rate("frame_rate")?;
    let durations = p.wholes("durations")?;
    let seed = p.whole("seed")?;
    let mut cases = Vec::new();
    for &rate in &curve_rates {
        for &seconds in &durations {
            eprintln!(
                "prep-pistes-timed: round trip at {} over {seconds} s",
                rate.text()
            );
            // Every kind, so that every field of a key is written and read.
            let shape = Shape::draw(curves, keys, CaseKind::Mixed, rate, seconds, seed)?;
            let w = Written {
                ticks: TickForm::of(&shape),
                s32: seconds_f32(&shape),
                s64: seconds_f64(&shape),
                shape,
            };
            cases.extend(case(&w, frame_rate, seconds));
        }
    }
    Ok(json!({
        "curves": curves,
        "keys": keys,
        "frame_rate": frame_rate.text(),
        "float_writers": { "f32": "ryu", "f64": "zmij" },
        "reader": "toml_parser (events), with its simd option",
        "cases": cases,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(rate: &str, seconds: u64) -> Option<Written> {
        let rate = Rate::parse(rate).ok()?;
        let shape = Shape::draw(200, 10, CaseKind::Mixed, rate, seconds, 9).ok()?;
        Some(Written {
            ticks: TickForm::of(&shape),
            s32: seconds_f32(&shape),
            s64: seconds_f64(&shape),
            shape,
        })
    }

    #[test]
    fn a_document_is_cut_into_its_head_and_one_block_per_object() {
        let text = "format = 1\n\n[[object]]\nid = 1\n\n[[object]]\nid = 2\n";
        let cut: Vec<&str> = blocks(text).collect();
        assert_eq!(
            cut,
            [
                "format = 1\n\n",
                "[[object]]\nid = 1\n\n",
                "[[object]]\nid = 2\n"
            ]
        );
        assert_eq!(blocks("x = 1\n").collect::<Vec<_>>(), ["x = 1\n"]);
    }

    #[test]
    fn every_form_comes_back_bit_for_bit() {
        let Some(w) = written("24000/1001", 3600) else {
            panic!("no data set");
        };
        let frame_rate = Rate { num: 120, den: 1 };
        for form in FORMS {
            let text = write(&w, form);
            let c = read(&text, &w, form, frame_rate);
            assert_eq!(c.misplaced, 0, "{form:?}");
            assert_eq!(c.curves_read, 200, "{form:?}");
            assert_eq!(c.keys_read, 2000, "{form:?}");
            assert_eq!(c.curves_differing, 0, "{form:?}");
            assert_eq!(c.keys_differing, 0, "{form:?}");
            if form == Form::Ticks {
                assert_eq!(c.keys_on_another_image_exact, 0);
                assert_eq!(c.keys_on_another_image_in_float, 0);
            }
        }
    }

    #[test]
    fn a_changed_or_missing_key_is_counted() {
        let Some(w) = written("120", 60) else {
            panic!("no data set");
        };
        let frame_rate = Rate { num: 120, den: 1 };
        let text = write(&w, Form::Ticks);
        // The first key's time moved by one tick; a key line removed from the second curve.
        let moved = text.replacen("{ t = 0,", "{ t = 1,", 1);
        assert_eq!(read(&moved, &w, Form::Ticks, frame_rate).keys_differing, 1);
        let second = text.find("{ t = 0,").and_then(|first| {
            let after = first + 1;
            text[after..].find("{ t = 0,").map(|n| after + n)
        });
        let Some(second) = second else {
            panic!("no second curve");
        };
        let end = second + text[second..].find('\n').unwrap_or(0) + 1;
        let cut = format!("{}{}", &text[..second], &text[end..]);
        let c = read(&cut, &w, Form::Ticks, frame_rate);
        assert_eq!(c.curves_differing, 1);
        assert!(c.keys_differing >= 1);
        // A float where ticks are written is refused.
        let float = text.replacen("{ t = 0,", "{ t = 0.0,", 1);
        assert!(read(&float, &w, Form::Ticks, frame_rate).misplaced >= 1);
    }

    #[test]
    fn keys_on_image_starts_are_counted_and_seconds_may_leave_them() {
        // At the rate of the images, every key starts an image.
        let Some(w) = written("120", 86_400) else {
            panic!("no data set");
        };
        let frame_rate = Rate { num: 120, den: 1 };
        for form in FORMS {
            let c = read(&write(&w, form), &w, form, frame_rate);
            assert_eq!(c.keys_at_an_image_start, 2000, "{form:?}");
            assert_eq!(c.keys_differing, 0, "{form:?}");
        }
        // Over a day, an f32 second holds a few thousandths: keys leave their image.
        let c = read(&write(&w, Form::F32), &w, Form::F32, frame_rate);
        assert!(c.keys_on_another_image_exact > 0);
    }
}

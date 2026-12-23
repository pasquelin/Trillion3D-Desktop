//! The part `roundtrip`: curves written in the form of a document (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20, one track per
//! object, each key `{ t = <time>, v = <value>, … }`), the floats by the writers the design retains
//! (DEC-221: `ryu` for an `f32`, `zmij` for an `f64`), then read back by `toml_parser`, the
//! design's reader, block by block: each block is written into one buffer and read at once. Each
//! key is compared with the one written, bit for bit, and the image its time falls on with the
//! image of its exact instant (README.md, « Aller-retour »).

use crate::curves::{CaseKind, Forms, IN, Kind, OUT, Rate, Shape, frame_of_seconds, rescale_floor};
use crate::evaluate::{FORMS, Form};
use crate::fields;
use crate::params::TrackParams;
use bench_runner::ParamsReader;
use serde_json::{Value, json};
use std::borrow::Cow;
use std::fmt::Write as _;
use toml_parser::decoder::{IntegerRadix, ScalarKind};
use toml_parser::lexer::Token;
use toml_parser::parser::{Event, EventKind, parse_document};
use toml_parser::{ErrorSink, ParseError, Source};

/// The head of a document, and the fixed parts of each track: the format of `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.4;
/// a component and a field of the bench's own.
const HEAD: &str = "format = \"t3dd.scene.v1\"\n";
const TRACK: &str = "[[object.track]]\ncomponent = \"bench.curve@1\"\nfield = \"value\"\n\n";
/// The header of a curve's table, as its words.
const CURVE_TABLE: [&str; 3] = ["object", "track", "curve"];
/// The ends of a curve: held (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20, `before`, `after`).
const ENDS: &str = "before = \"hold\"\nafter = \"hold\"\n";
/// The session part of the identities of the objects (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.8): any fixed value.
const SESSION: u64 = 0x1f2c_4a1b_7e3d_5f60;
/// The line that opens an object's block, with the newline before it: each block, from it to the
/// next, is a TOML document alone (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.4), which the design reads one at a time.
const BLOCK_START: &str = "\n[[object]]";
/// The values of a handle: its share of the span, and its value.
const HANDLE_VALUES: usize = 2;

impl Forms {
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

/// The float writers of a document (DEC-221): `ryu` for an `f32`, `zmij` for an `f64`.
#[derive(Default)]
struct Writer {
    f32_text: ryu::Buffer,
    f64_text: zmij::Buffer,
}

impl Writer {
    /// The block of curve `curve` of `w` in `form`, after `out`: the line that opens it with the
    /// newline before it, as the block follows the one before it in the document.
    fn object(&mut self, w: &Forms, form: Form, curve: usize, out: &mut String) {
        let (shape, k) = (&w.shape, w.shape.keys);
        let kind = shape.kinds[curve];
        let _ = write!(
            out,
            "{BLOCK_START}\nid = \"{SESSION:016x}-{:016x}\"\n\n{TRACK}[object.track.curve]\nkind = \"{}\"\n",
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
                Form::F32 => out.push_str(self.f32_text.format(w.s32[at])),
                Form::F64 => out.push_str(self.f64_text.format(w.s64[at])),
            }
            out.push_str(", v = ");
            out.push_str(self.f32_text.format(shape.values[at]));
            match kind {
                Kind::Hermite => {
                    let slopes = w.slopes(form, at);
                    out.push_str(", slope_in = ");
                    out.push_str(self.f32_text.format(slopes[IN]));
                    out.push_str(", slope_out = ");
                    out.push_str(self.f32_text.format(slopes[OUT]));
                }
                Kind::Bezier => {
                    for (name, side) in [("handle_in", IN), ("handle_out", OUT)] {
                        let [share, value] = shape.handles[at][side];
                        let _ = write!(out, ", {name} = [");
                        out.push_str(self.f32_text.format(share));
                        out.push_str(", ");
                        out.push_str(self.f32_text.format(value));
                        out.push(']');
                    }
                }
                Kind::Step | Kind::Linear => {}
            }
            out.push_str(" },\n");
        }
        out.push_str("]\n");
    }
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
    /// The first values of each handle, and how many it holds: a value too many is counted, and
    /// the key differs.
    handles: [[u32; HANDLE_VALUES]; 2],
    handle_values: [usize; 2],
}

impl ReadKey {
    fn handle(&mut self, side: usize, bits: u32) {
        if let Some(slot) = self.handles[side].get_mut(self.handle_values[side]) {
            *slot = bits;
        }
        self.handle_values[side] += 1;
    }
}

/// A key name of the document, as the reader tells them apart: it keeps no text of a block.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Name {
    T,
    V,
    Slope(usize),
    Handle(usize),
    Kind,
    Rate,
    Keys,
    /// The text keys of the head of the document, of an object, of a track and of a curve.
    Text,
    Other,
}

impl Name {
    fn of(key: &str) -> Name {
        match key {
            "t" => Name::T,
            "v" => Name::V,
            "slope_in" => Name::Slope(IN),
            "slope_out" => Name::Slope(OUT),
            "handle_in" => Name::Handle(IN),
            "handle_out" => Name::Handle(OUT),
            fields::KIND => Name::Kind,
            "rate" => Name::Rate,
            fields::KEYS => Name::Keys,
            "before" | "after" | "component" | "field" | "id" | "format" => Name::Text,
            _ => Name::Other,
        }
    }
}

/// What the reading counts, each key compared with the one written as it is read.
#[derive(Default, PartialEq, Debug)]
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

/// The reader: `toml_parser`'s events, block by block, each key checked against `w` as soon as
/// it closes. It keeps nothing of a block's text: the buffer of a block is written again for the
/// next.
struct Reader<'w> {
    w: &'w Forms,
    form: Form,
    frame_rate: Rate,
    decoder: Errors,
    /// In a table header: its words so far, and whether they are those of a curve's table.
    head: Option<(usize, bool)>,
    /// The key of the curve's table being read (`kind`, `keys`…), and the key inside an inline
    /// table (`t`, `v`…).
    outer: Name,
    inner: Name,
    inline: u32,
    /// The curve being read (from 1), and its keys read.
    curve: usize,
    keys_of_curve: usize,
    key: ReadKey,
    counts: Counts,
}

impl<'w> Reader<'w> {
    fn new(w: &'w Forms, form: Form, frame_rate: Rate) -> Self {
        Reader {
            w,
            form,
            frame_rate,
            decoder: Errors::default(),
            head: None,
            outer: Name::Other,
            inner: Name::Other,
            inline: 0,
            curve: 0,
            keys_of_curve: 0,
            key: ReadKey::default(),
            counts: Counts::default(),
        }
    }

    /// A curve is over: it held all its keys, or it differs.
    fn close_curve(&mut self) {
        if self.curve > 0 && self.keys_of_curve != self.w.shape.keys {
            self.counts.curves_differing += 1;
        }
    }

    /// An event of the block `source`.
    fn on(&mut self, event: Event, source: &Source<'_>) {
        match event.kind() {
            EventKind::StdTableOpen | EventKind::ArrayTableOpen => self.head = Some((0, true)),
            EventKind::StdTableClose => {
                if self
                    .head
                    .take()
                    .is_some_and(|(words, curve)| curve && words == CURVE_TABLE.len())
                {
                    self.close_curve();
                    self.curve += 1;
                    self.keys_of_curve = 0;
                    self.counts.curves_read += 1;
                }
                self.outer = Name::Other;
            }
            EventKind::ArrayTableClose => {
                self.head = None;
                self.outer = Name::Other;
            }
            EventKind::SimpleKey => {
                let mut key = Cow::Borrowed("");
                if let Some(raw) = source.get(event) {
                    raw.decode_key(&mut key, &mut self.decoder);
                }
                match &mut self.head {
                    Some((words, curve)) => {
                        *curve = *curve && CURVE_TABLE.get(*words) == Some(&&*key);
                        *words += 1;
                    }
                    None if self.inline == 0 => self.outer = Name::of(&key),
                    None => self.inner = Name::of(&key),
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
                    if self.outer == Name::Keys && self.curve > 0 {
                        let key = std::mem::take(&mut self.key);
                        self.check_key(&key);
                    } else {
                        self.counts.misplaced += 1;
                    }
                }
            }
            EventKind::Scalar => self.scalar(&event, source),
            EventKind::Error => self.counts.misplaced += 1,
            _ => {}
        }
    }

    fn scalar(&mut self, event: &Event, source: &Source<'_>) {
        let Some(raw) = source.get(event) else {
            self.counts.misplaced += 1;
            return;
        };
        let mut text = Cow::Borrowed("");
        let kind = raw.decode_scalar(&mut text, &mut self.decoder);
        let float32 = |text: &str| text.parse::<f32>().ok().map(f32::to_bits);
        let float = matches!(kind, ScalarKind::Float);
        let ok = if self.inline > 0 && self.outer == Name::Keys {
            match self.inner {
                Name::T => {
                    self.key.t = match (self.form, kind) {
                        // The bits of the i64, as they are.
                        (Form::Ticks, ScalarKind::Integer(IntegerRadix::Dec)) => {
                            text.parse::<i64>().ok().map(|t| t as u64)
                        }
                        (Form::F32, ScalarKind::Float) => float32(&text).map(u64::from),
                        (Form::F64, ScalarKind::Float) => {
                            text.parse::<f64>().ok().map(f64::to_bits)
                        }
                        _ => None,
                    };
                    self.key.t.is_some()
                }
                Name::V if float => {
                    self.key.v = float32(&text);
                    self.key.v.is_some()
                }
                Name::Slope(side) if float => {
                    self.key.slopes[side] = float32(&text);
                    self.key.slopes[side].is_some()
                }
                Name::Handle(side) if float => float32(&text)
                    .map(|bits| self.key.handle(side, bits))
                    .is_some(),
                _ => false,
            }
        } else if self.inline == 0 && matches!(kind, ScalarKind::String) {
            match (self.outer, self.curve.checked_sub(1)) {
                (Name::Kind, Some(curve)) => {
                    if text != self.w.shape.kinds[curve].name() {
                        self.counts.curves_differing += 1;
                    }
                    true
                }
                (Name::Rate, Some(_)) => {
                    if self.form != Form::Ticks || text != self.w.shape.rate.text() {
                        self.counts.curves_differing += 1;
                    }
                    true
                }
                // The head of the document and of the objects, the fixed parts of a curve.
                (Name::Text, _) => true,
                _ => false,
            }
        } else {
            false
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
        let want_slopes = if kind == Kind::Hermite {
            let slopes = w.slopes(self.form, at);
            [bits(slopes[IN]), bits(slopes[OUT])]
        } else {
            [None, None]
        };
        // A Bézier key holds its two handles, two values each, bit for bit; any other key, none.
        let same_handles = |side: usize| {
            if kind == Kind::Bezier {
                read.handle_values[side] == HANDLE_VALUES
                    && read.handles[side] == w.shape.handles[at][side].map(f32::to_bits)
            } else {
                read.handle_values[side] == 0
            }
        };
        let same = read.t == Some(w.time_bits(self.form, at))
            && read.v == bits(w.shape.values[at])
            && read.slopes == want_slopes
            && same_handles(IN)
            && same_handles(OUT);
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

    /// The counts, the parser's errors added.
    fn finish(mut self, parser: &Errors) -> Counts {
        self.close_curve();
        self.counts.misplaced += self.decoder.0 + parser.0;
        self.counts
    }
}

/// Reads `block` and gives its events to `reader`.
fn read_block(reader: &mut Reader, block: &str, tokens: &mut Vec<Token>, parser: &mut Errors) {
    let source = Source::new(block);
    tokens.clear();
    tokens.extend(source.lex());
    let mut receiver = |event: Event| reader.on(event, &source);
    parse_document(tokens, &mut receiver, parser);
}

/// The document of `w` in `form`, written one block at a time into one buffer and each block read
/// back at once, as the design reads a scene: the counts, and the bytes of the whole document.
fn round_trip(w: &Forms, form: Form, frame_rate: Rate) -> (Counts, usize) {
    let mut block = String::from(HEAD);
    let mut tokens = Vec::new();
    let mut parser = Errors::default();
    let mut writer = Writer::default();
    let mut reader = Reader::new(w, form, frame_rate);
    read_block(&mut reader, &block, &mut tokens, &mut parser);
    let mut bytes = block.len();
    for curve in 0..w.shape.curves() {
        block.clear();
        writer.object(w, form, curve, &mut block);
        read_block(&mut reader, &block, &mut tokens, &mut parser);
        bytes += block.len();
    }
    (reader.finish(&parser), bytes)
}

/// One case: its document in each form, written, read back and checked.
fn case(w: &Forms, frame_rate: Rate, seconds: u64) -> Vec<Value> {
    let curves = w.shape.curves() as u64;
    let keys = w.shape.ticks.len() as u64;
    FORMS
        .iter()
        .map(|&form| {
            let (c, bytes) = round_trip(w, form, frame_rate);
            json!({
                fields::CURVE_RATE: w.shape.rate.text(),
                fields::SECONDS: seconds,
                fields::FORM: form.name(),
                "bytes": bytes,
                "curves_written": curves,
                "keys_written": keys,
                "curves_read": c.curves_read,
                "keys_read": c.keys_read,
                fields::CURVES_DIFFERING: c.curves_differing + curves.abs_diff(c.curves_read),
                fields::KEYS_DIFFERING: c.keys_differing + keys.saturating_sub(c.keys_read),
                "keys_at_an_image_start": c.keys_at_an_image_start,
                fields::KEYS_ON_ANOTHER_IMAGE_EXACT: c.keys_on_another_image_exact,
                "keys_on_another_image_in_float": c.keys_on_another_image_in_float,
                fields::MISPLACED: c.misplaced,
            })
        })
        .collect()
}

pub fn run(p: &ParamsReader) -> Result<Value, String> {
    let curves = p.count(fields::CURVES)?;
    let keys = p.count(fields::KEYS)?;
    let curve_rates = p.rates(fields::CURVE_RATES)?;
    let frame_rate = p.rate(fields::FRAME_RATE)?;
    let durations = p.wholes(fields::DURATIONS)?;
    let seed = p.whole(fields::SEED)?;
    let mut cases = Vec::new();
    for &rate in &curve_rates {
        for &seconds in &durations {
            bench_runner::say!("round trip at {} over {seconds} s", rate.text());
            // Every kind, so that every field of a key is written and read.
            let shape = Shape::draw(curves, keys, CaseKind::Mixed, rate, seconds, seed)?;
            let w = Forms::of(shape);
            cases.extend(case(&w, frame_rate, seconds));
        }
    }
    Ok(json!({
        fields::CURVES: curves,
        fields::KEYS: keys,
        fields::FRAME_RATE: frame_rate.text(),
        "float_writers": { "f32": fields::RYU, "f64": fields::ZMIJ },
        "reader": "toml_parser (events), with its simd option, block by block",
        fields::CASES: cases,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(rate: &str, seconds: u64) -> Option<Forms> {
        let rate = Rate::parse(rate).ok()?;
        let shape = Shape::draw(200, 10, CaseKind::Mixed, rate, seconds, 9).ok()?;
        Some(Forms::of(shape))
    }

    const FRAME_RATE: Rate = Rate { num: 120, den: 1 };

    /// The whole document, for a test that changes its text.
    fn document(w: &Forms, form: Form) -> String {
        let mut text = String::from(HEAD);
        let mut writer = Writer::default();
        for curve in 0..w.shape.curves() {
            writer.object(w, form, curve, &mut text);
        }
        text
    }

    /// The blocks of `text`: the head, then one per object, each from the newline that opens it;
    /// the text searched once.
    fn blocks(text: &str) -> Vec<&str> {
        let mut out = Vec::new();
        let mut from = 0;
        while let Some(found) = text[from + 1..].find(BLOCK_START) {
            let next = from + 1 + found;
            out.push(&text[from..next]);
            from = next;
        }
        out.push(&text[from..]);
        out
    }

    /// `text` read block by block, as `round_trip` reads what it writes.
    fn read_document(text: &str, w: &Forms, form: Form) -> Counts {
        let (mut tokens, mut parser) = (Vec::new(), Errors::default());
        let mut reader = Reader::new(w, form, FRAME_RATE);
        for block in blocks(text) {
            read_block(&mut reader, block, &mut tokens, &mut parser);
        }
        reader.finish(&parser)
    }

    #[test]
    fn a_document_is_cut_into_its_head_and_one_block_per_object() {
        let text = "format = 1\n\n[[object]]\nid = 1\n\n[[object]]\nid = 2\n";
        assert_eq!(
            blocks(text),
            [
                "format = 1\n",
                "\n[[object]]\nid = 1\n",
                "\n[[object]]\nid = 2\n"
            ]
        );
        assert_eq!(blocks("x = 1\n"), ["x = 1\n"]);
    }

    #[test]
    fn every_form_comes_back_bit_for_bit_and_in_one_buffer_as_in_the_whole_document() {
        let Some(w) = written("24000/1001", 3600) else {
            panic!("no data set");
        };
        for form in FORMS {
            let (c, bytes) = round_trip(&w, form, FRAME_RATE);
            assert_eq!(c.misplaced, 0, "{form:?}");
            assert_eq!(c.curves_read, 200, "{form:?}");
            assert_eq!(c.keys_read, 2000, "{form:?}");
            assert_eq!(c.curves_differing, 0, "{form:?}");
            assert_eq!(c.keys_differing, 0, "{form:?}");
            if form == Form::Ticks {
                assert_eq!(c.keys_on_another_image_exact, 0);
                assert_eq!(c.keys_on_another_image_in_float, 0);
            }
            // The same counts and bytes as the whole document cut into its blocks.
            let text = document(&w, form);
            assert_eq!(bytes, text.len(), "{form:?}");
            assert_eq!(read_document(&text, &w, form), c, "{form:?}");
        }
    }

    #[test]
    fn a_changed_missing_or_extra_value_is_counted() {
        let Some(w) = written("120", 60) else {
            panic!("no data set");
        };
        let text = document(&w, Form::Ticks);
        // The first key's time moved by one tick; a key line removed from the second curve.
        let moved = text.replacen("{ t = 0,", "{ t = 1,", 1);
        assert_eq!(read_document(&moved, &w, Form::Ticks).keys_differing, 1);
        let second = text.find("{ t = 0,").and_then(|first| {
            let after = first + 1;
            text[after..].find("{ t = 0,").map(|n| after + n)
        });
        let Some(second) = second else {
            panic!("no second curve");
        };
        let end = second + text[second..].find('\n').unwrap_or(0) + 1;
        let cut = format!("{}{}", &text[..second], &text[end..]);
        let c = read_document(&cut, &w, Form::Ticks);
        assert_eq!(c.curves_differing, 1);
        assert!(c.keys_differing >= 1);
        // A float where ticks are written is refused.
        let float = text.replacen("{ t = 0,", "{ t = 0.0,", 1);
        assert!(read_document(&float, &w, Form::Ticks).misplaced >= 1);
        // A third value in a handle: the key differs.
        let Some(at) = text.find("handle_in = [") else {
            panic!("no Bézier key");
        };
        let close = at + text[at..].find(']').unwrap_or(0);
        let extra = format!("{}, 0.5{}", &text[..close], &text[close..]);
        let c = read_document(&extra, &w, Form::Ticks);
        assert_eq!((c.keys_differing, c.misplaced), (1, 0));
    }

    #[test]
    fn keys_on_image_starts_are_counted_and_seconds_may_leave_them() {
        // At the rate of the images, every key starts an image.
        let Some(w) = written("120", 86_400) else {
            panic!("no data set");
        };
        for form in FORMS {
            let (c, _) = round_trip(&w, form, FRAME_RATE);
            assert_eq!(c.keys_at_an_image_start, 2000, "{form:?}");
            assert_eq!(c.keys_differing, 0, "{form:?}");
        }
        // Over a day, an f32 second holds a few thousandths: keys leave their image.
        let (c, _) = round_trip(&w, Form::F32, FRAME_RATE);
        assert!(c.keys_on_another_image_exact > 0);
    }
}

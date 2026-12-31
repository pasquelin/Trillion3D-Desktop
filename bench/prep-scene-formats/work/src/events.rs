//! toml_parser, the analyser by events: the direct reading (the reference receiver in the
//! receiver of the crate) and the reading by value events (a translation layer that pushes
//! value events, one indirect call each, to a reader behind `&mut dyn`), over the whole
//! document or block by block; and the cutting of a file into blocks (Q-SC2).

use crate::checksum::{Checksum, KeyClass};
use crate::fields;
use memchr::memmem;
use std::borrow::Cow;
use toml_parser::decoder::{IntegerRadix, ScalarKind};
use toml_parser::lexer::Token;
use toml_parser::parser::{Event, EventKind, parse_document};
use toml_parser::{ErrorSink, ParseError, Source, Span};

/// The line that opens a block, and what the vectorised search looks for.
const BLOCK_LINE: &[u8] = b"[[object]]";
const BLOCK_SEARCH: &[u8] = b"\n[[object]]";

/// The two forms of the demand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    /// The reference receiver is toml_parser's receiver.
    Direct,
    /// A translation layer pushes value events to a reader behind `&mut dyn`.
    ValueEvents,
}

/// Counts the errors of the parser and of the decoder.
#[derive(Default)]
struct Errors(u64);

impl ErrorSink for Errors {
    fn report_error(&mut self, _error: ParseError) {
        self.0 += 1;
    }
}

/// A scalar decoded by toml_parser's decoder, in the kind it says.
enum Decoded<'s> {
    Float(f64),
    Int(i64),
    Text(Cow<'s, str>),
    Bool,
    Other,
}

/// The text of the source behind the events. Both forms take the parser's events through the
/// crate's closure receiver (`FnMut(Event)`): each event carries its span and, for a key or a
/// scalar, its encoding, and `Source::get(&event)` gives the `Raw` that holds both, so that a
/// quoted text decodes by its own encoding with nothing more to look up.
struct Text<'s> {
    source: Source<'s>,
    /// The errors of the decoder.
    errors: Errors,
}

impl<'s> Text<'s> {
    fn new(source: Source<'s>) -> Self {
        Text {
            source,
            errors: Errors::default(),
        }
    }

    fn scalar(&mut self, event: &Event) -> Decoded<'s> {
        let Some(raw) = self.source.get(event) else {
            return Decoded::Other;
        };
        let mut text: Cow<'s, str> = Cow::Borrowed("");
        match raw.decode_scalar(&mut text, &mut self.errors) {
            ScalarKind::String => Decoded::Text(text),
            ScalarKind::Float => text.parse().map_or(Decoded::Other, Decoded::Float),
            ScalarKind::Integer(IntegerRadix::Dec) => {
                text.parse().map_or(Decoded::Other, Decoded::Int)
            }
            ScalarKind::Boolean(_) => Decoded::Bool,
            _ => Decoded::Other,
        }
    }

    fn key(&mut self, event: &Event) -> Cow<'s, str> {
        let mut key: Cow<'s, str> = Cow::Borrowed("");
        if let Some(raw) = self.source.get(event) {
            raw.decode_key(&mut key, &mut self.errors);
        }
        key
    }
}

/// The state of a table head being read (`[[object]]`, `[object."<type>@<version>"]`).
#[derive(Default)]
struct Head {
    open: bool,
    keys: u8,
    /// Whether the first key of the head is `object`.
    object: bool,
}

impl Head {
    /// A head just opened, none of its keys read yet.
    fn opened() -> Self {
        Head {
            open: true,
            ..Head::default()
        }
    }
}

/// The direct form: the reference receiver inside toml_parser's receiver.
struct Direct<'s> {
    text: Text<'s>,
    head: Head,
    class: KeyClass,
    sum: Checksum,
}

impl<'s> Direct<'s> {
    fn new(source: Source<'s>) -> Self {
        Direct {
            text: Text::new(source),
            head: Head::default(),
            class: KeyClass::Other,
            sum: Checksum::default(),
        }
    }

    fn on(&mut self, event: Event) {
        match event.kind() {
            EventKind::StdTableOpen | EventKind::ArrayTableOpen => self.head = Head::opened(),
            EventKind::StdTableClose => {
                self.head.open = false;
                if self.head.object && self.head.keys == 2 {
                    self.sum.blocks += 1;
                } else {
                    self.sum.errors += 1;
                }
            }
            EventKind::ArrayTableClose => {
                self.head.open = false;
                if self.head.object && self.head.keys == 1 {
                    self.sum.objects += 1;
                } else {
                    self.sum.errors += 1;
                }
            }
            EventKind::SimpleKey => {
                let key = self.text.key(&event);
                if self.head.open {
                    self.head.keys += 1;
                    if self.head.keys == 1 {
                        self.head.object = key == "object";
                    }
                } else {
                    self.class = KeyClass::of(&key);
                }
            }
            EventKind::Scalar => match self.text.scalar(&event) {
                Decoded::Float(v) => self.sum.float(self.class, v),
                Decoded::Int(v) => self.sum.int(self.class, v),
                Decoded::Text(t) => self.sum.text(&t),
                Decoded::Bool | Decoded::Other => self.sum.errors += 1,
            },
            EventKind::Error => self.sum.errors += 1,
            EventKind::InlineTableOpen
            | EventKind::InlineTableClose
            | EventKind::ArrayOpen
            | EventKind::ArrayClose
            | EventKind::KeySep
            | EventKind::KeyValSep
            | EventKind::ValueSep
            | EventKind::Whitespace
            | EventKind::Comment
            | EventKind::Newline => {}
        }
    }

    /// The sum, the errors of the decoder in it.
    fn finish(mut self) -> Checksum {
        self.sum.errors += self.text.errors.0;
        self.sum
    }
}

/// A scalar of a value event, with its kind.
pub enum Scalar<'a> {
    Float(f64),
    Int(i64),
    Text(&'a str),
}

/// The value events of the demand: begin and end of a table (named for a block, empty for an
/// inline table), key, begin and end of a list, typed scalar; each pushed with its span.
pub enum ValueEvent<'a> {
    TableBegin(&'a str),
    TableEnd,
    Key(&'a str),
    ListBegin,
    ListEnd,
    Scalar(Scalar<'a>),
}

/// The reader the events are pushed to, behind `&mut dyn`: one method.
pub trait ValueReader {
    fn push(&mut self, event: ValueEvent<'_>, span: Span);
}

/// The reader of this bench: the reference receiver's checksum.
#[derive(Default)]
pub struct ChecksumReader {
    class: KeyClass,
    pub sum: Checksum,
}

impl ValueReader for ChecksumReader {
    fn push(&mut self, event: ValueEvent<'_>, _span: Span) {
        match event {
            ValueEvent::TableBegin("object") => self.sum.objects += 1,
            ValueEvent::TableBegin("") => {}
            ValueEvent::TableBegin(_) => self.sum.blocks += 1,
            ValueEvent::Key(key) => self.class = KeyClass::of(key),
            ValueEvent::Scalar(Scalar::Float(v)) => self.sum.float(self.class, v),
            ValueEvent::Scalar(Scalar::Int(v)) => self.sum.int(self.class, v),
            ValueEvent::Scalar(Scalar::Text(t)) => self.sum.text(t),
            ValueEvent::TableEnd | ValueEvent::ListBegin | ValueEvent::ListEnd => {}
        }
    }
}

/// The translation layer: toml_parser's events in, value events out.
struct Translate<'s, 'r> {
    text: Text<'s>,
    reader: &'r mut dyn ValueReader,
    head: Head,
    /// The second key of a block head (`[object."<name>"]`): the block's name.
    block_name: Cow<'s, str>,
    /// Tables open: 0, 1 (an object) or 2 (a block of an object).
    open: u8,
    errors: u64,
}

impl<'s, 'r> Translate<'s, 'r> {
    fn new(source: Source<'s>, reader: &'r mut dyn ValueReader) -> Self {
        Translate {
            text: Text::new(source),
            reader,
            head: Head::default(),
            block_name: Cow::Borrowed(""),
            open: 0,
            errors: 0,
        }
    }

    fn close_to(&mut self, depth: u8, span: Span) {
        while self.open > depth {
            self.reader.push(ValueEvent::TableEnd, span);
            self.open -= 1;
        }
    }

    fn on(&mut self, event: Event) {
        let span = event.span();
        match event.kind() {
            EventKind::StdTableOpen | EventKind::ArrayTableOpen => self.head = Head::opened(),
            EventKind::StdTableClose => {
                self.head.open = false;
                if !(self.head.object && self.head.keys == 2 && self.open >= 1) {
                    self.errors += 1;
                    return;
                }
                self.close_to(1, span);
                let name = std::mem::take(&mut self.block_name);
                self.reader.push(ValueEvent::TableBegin(&name), span);
                self.open = 2;
            }
            EventKind::ArrayTableClose => {
                self.head.open = false;
                if !(self.head.object && self.head.keys == 1) {
                    self.errors += 1;
                    return;
                }
                self.close_to(0, span);
                self.reader.push(ValueEvent::TableBegin("object"), span);
                self.open = 1;
            }
            EventKind::InlineTableOpen => self.reader.push(ValueEvent::TableBegin(""), span),
            EventKind::InlineTableClose => self.reader.push(ValueEvent::TableEnd, span),
            EventKind::ArrayOpen => self.reader.push(ValueEvent::ListBegin, span),
            EventKind::ArrayClose => self.reader.push(ValueEvent::ListEnd, span),
            EventKind::SimpleKey => {
                let key = self.text.key(&event);
                if self.head.open {
                    self.head.keys += 1;
                    match self.head.keys {
                        1 => self.head.object = key == "object",
                        2 => self.block_name = key,
                        _ => {}
                    }
                } else {
                    self.reader.push(ValueEvent::Key(&key), span);
                }
            }
            EventKind::Scalar => match self.text.scalar(&event) {
                Decoded::Float(v) => self.reader.push(ValueEvent::Scalar(Scalar::Float(v)), span),
                Decoded::Int(v) => self.reader.push(ValueEvent::Scalar(Scalar::Int(v)), span),
                Decoded::Text(t) => self.reader.push(ValueEvent::Scalar(Scalar::Text(&t)), span),
                Decoded::Bool | Decoded::Other => self.errors += 1,
            },
            EventKind::Error => self.errors += 1,
            EventKind::KeySep
            | EventKind::KeyValSep
            | EventKind::ValueSep
            | EventKind::Whitespace
            | EventKind::Comment
            | EventKind::Newline => {}
        }
    }

    /// Closes the tables left open at the end of the text (their end has no span of its own);
    /// the errors of the layer and of the decoder.
    fn finish(mut self, end: Span) -> u64 {
        self.close_to(0, end);
        self.errors + self.text.errors.0
    }
}

/// Analyses `text` in `form`, from `tokens`, its tokens already lexed; adds to `sum`.
fn analyse(text: &str, form: Form, tokens: &[Token], sum: &mut Checksum) {
    let source = Source::new(text);
    let mut errors = Errors::default();
    match form {
        Form::Direct => {
            let mut direct = Direct::new(source);
            let mut receiver = |event: Event| direct.on(event);
            parse_document(tokens, &mut receiver, &mut errors);
            sum.add(&direct.finish());
        }
        Form::ValueEvents => {
            let mut reader = ChecksumReader::default();
            // Through `black_box`, the compiler cannot see which reader it is: every push stays
            // an indirect call, as with the engine's reader of values.
            let dynamic = std::hint::black_box(&mut reader as &mut dyn ValueReader);
            let mut translate = Translate::new(source, dynamic);
            let mut receiver = |event: Event| translate.on(event);
            parse_document(tokens, &mut receiver, &mut errors);
            sum.errors += translate.finish(Span::default());
            sum.add(&reader.sum);
        }
    }
    sum.errors += errors.0;
}

/// Reads `text` in `form`, its tokens lexed into `tokens` (cleared first, its capacity kept);
/// adds to `sum`.
pub fn read_into(text: &str, form: Form, tokens: &mut Vec<Token>, sum: &mut Checksum) {
    tokens.clear();
    tokens.extend(Source::new(text).lex());
    analyse(text, form, tokens, sum);
}

/// The whole document at once, as the crate reads it: every token of the file in one list,
/// allocated by this pass (the crate's own reservation), lexed once.
pub fn read_whole(text: &str, form: Form) -> Checksum {
    let tokens = Source::new(text).lex().into_vec();
    let mut sum = Checksum::default();
    analyse(text, form, &tokens, &mut sum);
    sum
}

/// How a file is cut into blocks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cut {
    /// A loop over the lines.
    Lines,
    /// `memchr::memmem` searching `\n[[object]]`.
    Memmem,
}

impl Cut {
    pub fn name(self) -> &'static str {
        match self {
            Cut::Lines => fields::LINES,
            Cut::Memmem => fields::MEMMEM,
        }
    }
}

/// The start of the block whose `[[object]]` line starts at `at`: the comment lines right
/// before it belong to it.
fn with_comments(text: &[u8], at: usize) -> usize {
    let mut start = at;
    while start > 0 {
        let line_end = start - 1;
        let line_start = memchr::memrchr(b'\n', &text[..line_end]).map_or(0, |p| p + 1);
        if text.get(line_start) == Some(&b'#') {
            start = line_start;
        } else {
            break;
        }
    }
    start
}

/// The starts of the blocks of `text`, in order, into `starts` (cleared first).
pub fn cut(text: &[u8], how: Cut, finder: &memmem::Finder, starts: &mut Vec<usize>) {
    starts.clear();
    match how {
        Cut::Lines => {
            let mut at = 0;
            while at < text.len() {
                if text[at..].starts_with(BLOCK_LINE) {
                    starts.push(with_comments(text, at));
                }
                while at < text.len() && text[at] != b'\n' {
                    at += 1;
                }
                at += 1;
            }
        }
        Cut::Memmem => {
            if text.starts_with(BLOCK_LINE) {
                starts.push(0);
            }
            for found in finder.find_iter(text) {
                starts.push(with_comments(text, found + 1));
            }
        }
    }
}

pub fn finder() -> memmem::Finder<'static> {
    memmem::Finder::new(BLOCK_SEARCH)
}

/// Groups the blocks into slices of at least `chunk` bytes (a slice ends at a block start), the
/// head before the first block apart: `(head end, slices)`.
pub fn slices(len: usize, starts: &[usize], chunk: usize, out: &mut Vec<(usize, usize)>) -> usize {
    out.clear();
    let head_end = starts.first().copied().unwrap_or(len);
    let mut from = head_end;
    for &start in starts.iter().skip(1) {
        if start - from >= chunk {
            out.push((from, start));
            from = start;
        }
    }
    if from < len {
        out.push((from, len));
    }
    head_end
}

/// The slices of `cut` then `slices`, found by probing instead of cutting the whole text: from a
/// slice's start, the search for `\n[[object]]` begins `chunk` bytes further, and the slice ends
/// at the first block (its comments with it) that starts there or after. `(head end, slices)`.
pub fn probe_slices(
    text: &[u8],
    chunk: usize,
    finder: &memmem::Finder,
    out: &mut Vec<(usize, usize)>,
) -> usize {
    out.clear();
    let len = text.len();
    let head_end = if text.starts_with(BLOCK_LINE) {
        0
    } else {
        finder
            .find(text)
            .map_or(len, |found| with_comments(text, found + 1))
    };
    let mut from = head_end;
    while from < len {
        // At least one byte further: `slices` ends a slice at a later block, never its own.
        let probe = from.saturating_add(chunk.max(1)).min(len);
        // A match at `found` in the searched text puts its `[[object]]` line at `probe + found`.
        let end = finder
            .find_iter(&text[probe - 1..])
            .map(|found| with_comments(text, probe + found))
            .find(|&start| start >= probe)
            .unwrap_or(len);
        out.push((from, end));
        from = end;
    }
    head_end
}

/// A reader that keeps its buffers from one reading to the next.
#[derive(Default)]
pub struct Blocks {
    pub starts: Vec<usize>,
    pub slices: Vec<(usize, usize)>,
    pub tokens: Vec<Token>,
}

impl Blocks {
    /// Block by block on one thread: cut, then each slice of `chunk` bytes read on its own.
    pub fn read(
        &mut self,
        text: &str,
        form: Form,
        chunk: usize,
        finder: &memmem::Finder,
    ) -> Checksum {
        cut(text.as_bytes(), Cut::Memmem, finder, &mut self.starts);
        let head_end = slices(text.len(), &self.starts, chunk, &mut self.slices);
        let mut sum = Checksum::default();
        read_into(&text[..head_end], form, &mut self.tokens, &mut sum);
        for &(from, to) in &self.slices {
            read_into(&text[from..to], form, &mut self.tokens, &mut sum);
        }
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data;
    use crate::floats::StdDebug;

    fn file(n: usize) -> (String, Checksum) {
        let scene = data::generate(n, 3);
        let mut text = String::new();
        data::write_toml(&scene, &scene.by_id(), None, &mut StdDebug, &mut text);
        (text, scene.checksum())
    }

    #[test]
    fn every_reading_gives_the_expected_checksum() {
        let (text, expected) = file(400);
        for form in [Form::Direct, Form::ValueEvents] {
            assert_eq!(read_whole(&text, form), expected, "{form:?}");
            let mut blocks = Blocks::default();
            assert_eq!(
                blocks.read(&text, form, 2048, &finder()),
                expected,
                "{form:?}"
            );
            let mut workers = vec![Vec::new(); 3];
            let head = slices(text.len(), &blocks.starts, 4096, &mut blocks.slices);
            let mut sum = Checksum::default();
            read_into(&text[..head], form, &mut blocks.tokens, &mut sum);
            let read = |tokens: &mut Vec<Token>, from: usize, to: usize, sum: &mut Checksum| {
                read_into(&text[from..to], form, tokens, sum);
            };
            sum.add(&crate::parallel::over_threads(
                &blocks.slices,
                &mut workers,
                &read,
            ));
            assert_eq!(sum, expected);
        }
    }

    #[test]
    fn both_cuts_find_the_same_blocks_with_their_comments() {
        let (text, expected) = file(1000);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        cut(text.as_bytes(), Cut::Lines, &finder(), &mut a);
        cut(text.as_bytes(), Cut::Memmem, &finder(), &mut b);
        assert_eq!(a, b);
        assert_eq!(a.len() as u64, expected.objects);
        assert!(a.iter().any(|&s| text.as_bytes()[s] == b'#'));
        // Every block alone is a valid TOML document, the last one too.
        let mut bounds = a.clone();
        bounds.push(text.len());
        for w in bounds.windows(2) {
            let alone = read_whole(&text[w[0]..w[1]], Form::Direct);
            assert_eq!((alone.errors, alone.objects), (0, 1));
        }
    }

    /// Probing `text` by `chunk` gives the head and the slices of the whole cut.
    fn probe_as_cut(text: &[u8], chunk: usize) {
        let finder = finder();
        let mut starts = Vec::new();
        cut(text, Cut::Memmem, &finder, &mut starts);
        let (mut cut_slices, mut probed) = (Vec::new(), Vec::new());
        let head = slices(text.len(), &starts, chunk, &mut cut_slices);
        assert_eq!(
            probe_slices(text, chunk, &finder, &mut probed),
            head,
            "chunk {chunk}"
        );
        assert_eq!(probed, cut_slices, "chunk {chunk}");
    }

    #[test]
    fn probing_gives_the_slices_of_the_whole_cut() {
        let (text, _) = file(1000);
        let text = text.as_bytes();
        let mut starts = Vec::new();
        cut(text, Cut::Memmem, &finder(), &mut starts);
        // The first block after the first that starts with its comment: a slice of this many
        // bytes probes one byte into that comment.
        let commented = starts[1..]
            .iter()
            .find(|&&s| text[s] == b'#')
            .map(|&s| s + 1 - starts[0]);
        assert!(commented.is_some());
        // From every block on its own to a single slice, sizes that fall inside comments too.
        for chunk in [
            0,
            1,
            50,
            333,
            2048,
            4096,
            65_536,
            text.len(),
            text.len() + 1,
            usize::MAX,
        ]
        .into_iter()
        .chain(commented)
        {
            probe_as_cut(text, chunk);
        }
        // A text that starts with a block (no head), an empty text, a head without a block.
        let first_bare = starts
            .iter()
            .copied()
            .find(|&s| text[s..].starts_with(BLOCK_LINE));
        assert!(first_bare.is_some_and(|s| s > 0) && starts[0] > 0);
        let others: [&[u8]; 3] = [&text[first_bare.unwrap_or(0)..], b"", &text[..starts[0]]];
        for other in others {
            for chunk in [0, 1, 333, 4096, other.len() + 1] {
                probe_as_cut(other, chunk);
            }
        }
    }

    #[test]
    fn quoted_texts_are_decoded_by_their_encoding() {
        let text =
            "[[object]]\nname = 'abc'\norder = \"a\\u0041\"\n\n[object.\"x@1\"]\nmass = -1.5e3\n";
        for form in [Form::Direct, Form::ValueEvents] {
            let read = read_whole(text, form);
            assert_eq!(
                (read.errors, read.texts, read.text_bytes),
                (0, 2, 5),
                "{form:?}"
            );
            assert_eq!(
                (read.objects, read.blocks, read.numbers),
                (1, 1, 1),
                "{form:?}"
            );
            assert_eq!(read.number_bits, u64::from((-1500.0f32).to_bits()));
        }
    }

    #[test]
    fn a_wrong_file_is_seen() {
        let read = read_whole("[[object]]\nmass = 1\nlives = 1.5\n", Form::Direct);
        assert!(read.errors >= 2);
        let read = read_whole("[[object]]\nname = \n", Form::ValueEvents);
        assert!(read.errors >= 1);
    }
}

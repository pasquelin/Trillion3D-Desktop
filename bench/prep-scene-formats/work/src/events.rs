//! toml_parser, the analyser by events: the direct reading (the reference receiver in the
//! receiver of the crate) and the reading by value events (a translation layer that pushes
//! value events, one indirect call each, to a reader behind `&mut dyn`), over the whole
//! document or block by block; and the cutting of a file into blocks (Q-SC2).

use crate::checksum::{Checksum, KeyClass};
use memchr::memmem;
use std::borrow::Cow;
use toml_parser::decoder::{IntegerRadix, ScalarKind};
use toml_parser::lexer::Token;
use toml_parser::parser::{EventReceiver, parse_document};
use toml_parser::{ErrorSink, ParseError, Raw, Source, Span};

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

/// Counts the errors of the parser.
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

/// The text of the source behind the spans of the events. An event says whether its text is
/// quoted, but a `Raw` that knows it is built only from the token of that span (or by a
/// constructor the conformity check refuses by its name): the quoted texts are matched to the
/// tokens the parser reads, by a cursor that moves forward with the events (they come in the
/// order of the tokens), with a search over the list when an event comes before it. An
/// unquoted text is read from its span alone.
struct Text<'s, 't> {
    source: Source<'s>,
    tokens: &'t [Token],
    at: usize,
}

impl<'s> Text<'s, '_> {
    fn raw(&mut self, span: Span, quoted: bool) -> Option<Raw<'s>> {
        if !quoted {
            return self.source.get(span);
        }
        while self
            .tokens
            .get(self.at)
            .is_some_and(|t| t.span().start() < span.start())
        {
            self.at += 1;
        }
        if self
            .tokens
            .get(self.at)
            .is_some_and(|t| t.span().start() > span.start())
            && let Ok(k) = self
                .tokens
                .binary_search_by_key(&span.start(), |t| t.span().start())
        {
            self.at = k;
        }
        match self.tokens.get(self.at) {
            Some(token) if token.span() == span => self.source.get(token),
            _ => None,
        }
    }

    fn scalar(&mut self, span: Span, quoted: bool, error: &mut dyn ErrorSink) -> Decoded<'s> {
        let Some(raw) = self.raw(span, quoted) else {
            return Decoded::Other;
        };
        let mut text: Cow<'s, str> = Cow::Borrowed("");
        match raw.decode_scalar(&mut text, error) {
            ScalarKind::String => Decoded::Text(text),
            ScalarKind::Float => text.parse().map_or(Decoded::Other, Decoded::Float),
            ScalarKind::Integer(IntegerRadix::Dec) => {
                text.parse().map_or(Decoded::Other, Decoded::Int)
            }
            ScalarKind::Boolean(_) => Decoded::Bool,
            _ => Decoded::Other,
        }
    }

    fn key(&mut self, span: Span, quoted: bool, error: &mut dyn ErrorSink) -> Cow<'s, str> {
        let mut key: Cow<'s, str> = Cow::Borrowed("");
        if let Some(raw) = self.raw(span, quoted) {
            raw.decode_key(&mut key, error);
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

/// The direct form: the reference receiver inside toml_parser's receiver.
struct Direct<'s, 't> {
    text: Text<'s, 't>,
    head: Head,
    class: KeyClass,
    sum: Checksum,
}

impl<'s, 't> Direct<'s, 't> {
    fn new(source: Source<'s>, tokens: &'t [Token]) -> Self {
        Direct {
            text: Text {
                source,
                tokens,
                at: 0,
            },
            head: Head::default(),
            class: KeyClass::Other,
            sum: Checksum::default(),
        }
    }
}

impl EventReceiver for Direct<'_, '_> {
    fn std_table_open(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.head = Head {
            open: true,
            keys: 0,
            object: false,
        };
    }
    fn std_table_close(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.head.open = false;
        if self.head.object && self.head.keys == 2 {
            self.sum.blocks += 1;
        } else {
            self.sum.errors += 1;
        }
    }
    fn array_table_open(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.head = Head {
            open: true,
            keys: 0,
            object: false,
        };
    }
    fn array_table_close(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.head.open = false;
        if self.head.object && self.head.keys == 1 {
            self.sum.objects += 1;
        } else {
            self.sum.errors += 1;
        }
    }
    fn simple_key(
        &mut self,
        span: Span,
        kind: Option<toml_parser::decoder::Encoding>,
        error: &mut dyn ErrorSink,
    ) {
        let key = self.text.key(span, kind.is_some(), error);
        if self.head.open {
            self.head.keys += 1;
            if self.head.keys == 1 {
                self.head.object = key == "object";
            }
        } else {
            self.class = KeyClass::of(&key);
        }
    }
    fn scalar(
        &mut self,
        span: Span,
        kind: Option<toml_parser::decoder::Encoding>,
        error: &mut dyn ErrorSink,
    ) {
        match self.text.scalar(span, kind.is_some(), error) {
            Decoded::Float(v) => self.sum.float(self.class, v),
            Decoded::Int(v) => self.sum.int(self.class, v),
            Decoded::Text(t) => self.sum.text(&t),
            Decoded::Bool | Decoded::Other => self.sum.errors += 1,
        }
    }
    fn error(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.sum.errors += 1;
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
struct Translate<'s, 't, 'r> {
    text: Text<'s, 't>,
    reader: &'r mut dyn ValueReader,
    head: Head,
    /// The two keys of a block head: `object` and the block's name.
    head_keys: [Cow<'s, str>; 2],
    /// Tables open: 0, 1 (an object) or 2 (a block of an object).
    open: u8,
    errors: u64,
}

impl<'s, 't, 'r> Translate<'s, 't, 'r> {
    fn new(source: Source<'s>, tokens: &'t [Token], reader: &'r mut dyn ValueReader) -> Self {
        Translate {
            text: Text {
                source,
                tokens,
                at: 0,
            },
            reader,
            head: Head::default(),
            head_keys: [Cow::Borrowed(""), Cow::Borrowed("")],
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

    /// Closes the tables left open at the end of the text (their end has no span of its own).
    fn finish(mut self, end: Span) -> u64 {
        self.close_to(0, end);
        self.errors
    }
}

impl EventReceiver for Translate<'_, '_, '_> {
    fn std_table_open(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.head = Head {
            open: true,
            keys: 0,
            object: false,
        };
    }
    fn std_table_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.head.open = false;
        if !(self.head.object && self.head.keys == 2 && self.open >= 1) {
            self.errors += 1;
            return;
        }
        self.close_to(1, span);
        let name = std::mem::take(&mut self.head_keys[1]);
        self.reader.push(ValueEvent::TableBegin(&name), span);
        self.open = 2;
    }
    fn array_table_open(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.head = Head {
            open: true,
            keys: 0,
            object: false,
        };
    }
    fn array_table_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.head.open = false;
        if !(self.head.object && self.head.keys == 1) {
            self.errors += 1;
            return;
        }
        self.close_to(0, span);
        self.reader.push(ValueEvent::TableBegin("object"), span);
        self.open = 1;
    }
    fn inline_table_open(&mut self, span: Span, _error: &mut dyn ErrorSink) -> bool {
        self.reader.push(ValueEvent::TableBegin(""), span);
        true
    }
    fn inline_table_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.reader.push(ValueEvent::TableEnd, span);
    }
    fn array_open(&mut self, span: Span, _error: &mut dyn ErrorSink) -> bool {
        self.reader.push(ValueEvent::ListBegin, span);
        true
    }
    fn array_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.reader.push(ValueEvent::ListEnd, span);
    }
    fn simple_key(
        &mut self,
        span: Span,
        kind: Option<toml_parser::decoder::Encoding>,
        error: &mut dyn ErrorSink,
    ) {
        let key = self.text.key(span, kind.is_some(), error);
        if self.head.open {
            self.head.keys += 1;
            match self.head.keys {
                1 => self.head.object = key == "object",
                2 => self.head_keys[1] = key,
                _ => {}
            }
        } else {
            self.reader.push(ValueEvent::Key(&key), span);
        }
    }
    fn scalar(
        &mut self,
        span: Span,
        kind: Option<toml_parser::decoder::Encoding>,
        error: &mut dyn ErrorSink,
    ) {
        let event = match self.text.scalar(span, kind.is_some(), error) {
            Decoded::Float(v) => Scalar::Float(v),
            Decoded::Int(v) => Scalar::Int(v),
            Decoded::Text(t) => {
                self.reader.push(ValueEvent::Scalar(Scalar::Text(&t)), span);
                return;
            }
            Decoded::Bool | Decoded::Other => {
                self.errors += 1;
                return;
            }
        };
        self.reader.push(ValueEvent::Scalar(event), span);
    }
    fn error(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.errors += 1;
    }
}

/// Reads `text` in `form`, its tokens lexed into `tokens` (cleared first, its capacity kept);
/// adds to `sum`.
pub fn read_into(text: &str, form: Form, tokens: &mut Vec<Token>, sum: &mut Checksum) {
    let source = Source::new(text);
    tokens.clear();
    tokens.extend(source.lex());
    let mut errors = Errors::default();
    match form {
        Form::Direct => {
            let mut receiver = Direct::new(source, tokens);
            parse_document(tokens, &mut receiver, &mut errors);
            sum.add(&receiver.sum);
        }
        Form::ValueEvents => {
            let mut reader = ChecksumReader::default();
            // Through `black_box`, the compiler cannot see which reader it is: every push stays
            // an indirect call, as with the engine's reader of values.
            let dynamic: &mut dyn ValueReader = std::hint::black_box(&mut reader);
            let mut translate = Translate::new(source, tokens, dynamic);
            parse_document(tokens, &mut translate, &mut errors);
            sum.errors += translate.finish(Span::default());
            sum.add(&reader.sum);
        }
    }
    sum.errors += errors.0;
}

/// The whole document at once, as the crate reads it: every token of the file in one list,
/// allocated by this pass.
pub fn read_whole(text: &str, form: Form) -> Checksum {
    let source = Source::new(text);
    let mut tokens = source.lex().into_vec();
    let mut sum = Checksum::default();
    read_into(text, form, &mut tokens, &mut sum);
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
            Cut::Lines => "lines",
            Cut::Memmem => "memmem",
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
        // Every block alone is a valid TOML document.
        for w in a.windows(2) {
            let alone = read_whole(&text[w[0]..w[1]], Form::Direct);
            assert_eq!((alone.errors, alone.objects), (0, 1));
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

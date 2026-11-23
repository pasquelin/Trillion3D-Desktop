//! The bottom of the reader: the events of `toml_parser`, each with its span, turned into
//! the pieces of a scene file (a table header, the key of an entry, the events of its value,
//! a comment), keys and scalars decoded. One block at a time, never a whole document: the
//! lexer takes the whole of what it is given before the parser starts, so a block bounds
//! the memory (docs/design/scene.md §3.4, Q-SC3).
//!
//! A text is decoded where it lies when it needs no escape, into a buffer kept from block to
//! block otherwise: a warm driver allocates nothing.

use toml_parser::decoder::{IntegerRadix, ScalarKind};
use toml_parser::lexer::Token;
use toml_parser::parser::{Event, EventKind, parse_document};
use toml_parser::{ErrorSink, ParseError, Source, Span};

use crate::format::syntax::value::to_u32;

/// One event of a value: a mark of structure, or a decoded scalar.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SyntaxEvent<'a> {
    /// An inline table begins.
    TableStart,
    /// A table a dotted key inside an inline table opens, or opens again (`{ a.x = 1, a.y = 2 }`):
    /// the key came just before; a `TableEnd` closes it once the value is given.
    DottedTable,
    /// The table ends.
    TableEnd,
    /// The key of the next value of the table.
    Key(&'a str),
    /// A list begins.
    ListStart,
    /// The list ends.
    ListEnd,
    /// An integer.
    Int(i64),
    /// A float.
    Float(f64),
    /// A boolean.
    Bool(bool),
    /// A text.
    Text(&'a str),
    /// A date, a time, or both, as written.
    DateTime(&'a str),
}

/// The dotted keys of a table header or of an entry, decoded.
#[derive(Clone, Copy, Debug)]
pub(crate) struct KeyPath<'a> {
    text: &'a str,
    parts: &'a [(u32, u32)],
}

impl<'a> KeyPath<'a> {
    /// The path whose keys are the `parts` of `text`.
    #[cfg(feature = "engine")]
    pub(crate) fn new(text: &'a str, parts: &'a [(u32, u32)]) -> Self {
        Self { text, parts }
    }

    /// The count of keys.
    pub(crate) fn len(&self) -> usize {
        self.parts.len()
    }

    /// The key at `index`; empty past the end.
    pub(crate) fn get(&self, index: usize) -> &'a str {
        self.parts
            .get(index)
            .and_then(|&(start, end)| self.text.get(start as usize..end as usize))
            .unwrap_or_default()
    }
}

/// A piece of a block, in the order of the text. Offsets are in the text the caller gave,
/// the base of the block added.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Piece<'a> {
    /// A table header, `[a.b]` or `[[a.b]]`, from its first byte to past its last.
    Header {
        path: KeyPath<'a>,
        array: bool,
        start: usize,
        end: usize,
    },
    /// The key of an entry of the current table, dotted or not; its value follows.
    Entry { path: KeyPath<'a>, start: usize },
    /// An event of the value of the current entry.
    Value {
        event: SyntaxEvent<'a>,
        start: usize,
        end: usize,
    },
    /// The value of the current entry is complete; `end` is past its last byte.
    EntryEnd { end: usize },
    /// A comment, `#` included; `own_line` when nothing precedes it on its line.
    Comment {
        text: &'a str,
        start: usize,
        own_line: bool,
    },
}

/// Who receives the pieces.
pub(crate) trait PieceSink {
    /// The next piece.
    fn piece(&mut self, piece: Piece<'_>);
}

/// What the driver decodes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DriveMode {
    /// Everything.
    Full,
    /// The table headers and the keys of the entries of a table section: no value, no key
    /// inside a value, no comment.
    HeadersOnly,
}

/// The nesting of a value being read.
#[derive(Clone, Copy, Debug)]
enum Frame {
    /// A list.
    List,
    /// An inline table; `implicit`, the tables the dotted key of its current entry opened.
    Inline { implicit: u32 },
}

/// The driver: the buffers kept from block to block.
#[derive(Debug, Default)]
pub(crate) struct Driver {
    tokens: Vec<Token>,
    keys: String,
    parts: Vec<(u32, u32)>,
    decoded: String,
    frames: Vec<Frame>,
    /// The blocks read whole (`DriveMode::Full`), for the tests of their cost.
    #[cfg(test)]
    pub(crate) full_runs: usize,
}

impl Driver {
    /// A driver with empty buffers.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Reads `text`, whose first byte lies at `base` in the caller's text, and gives its
    /// pieces to `sink`. Returns the offset of the first error of syntax, if any; the pieces
    /// after an error are still given, as the parser recovers.
    pub(crate) fn run(
        &mut self,
        text: &str,
        base: usize,
        mode: DriveMode,
        sink: &mut dyn PieceSink,
    ) -> Option<usize> {
        #[cfg(test)]
        {
            self.full_runs += usize::from(mode == DriveMode::Full);
        }
        let source = Source::new(text);
        self.tokens.clear();
        self.tokens.extend(source.lex());
        self.keys.clear();
        self.parts.clear();
        self.frames.clear();
        let mut receiver = Receiver {
            source,
            base,
            mode,
            sink,
            keys: &mut self.keys,
            parts: &mut self.parts,
            decoded: &mut self.decoded,
            frames: &mut self.frames,
            header: None,
            key_start: None,
            line_has_content: false,
            errors: Errors::default(),
        };
        let mut errors = Errors::default();
        // Each event comes with its span and the encoding of its key or scalar: what
        // `Source::get` needs to decode it.
        parse_document(
            &self.tokens,
            &mut |event: Event| receiver.on(event),
            &mut errors,
        );
        let first = [receiver.errors.first, errors.first]
            .into_iter()
            .flatten()
            .min();
        // An error without a place is said at the start of the block, only when none has one.
        let unplaced = (receiver.errors.unplaced || errors.unplaced).then_some(0);
        first.or(unplaced).map(|at| at + base)
    }
}

/// Where the first error lies.
#[derive(Default)]
struct Errors {
    first: Option<usize>,
    /// Whether an error came without a place.
    unplaced: bool,
}

impl Errors {
    fn at(&mut self, offset: usize) {
        self.first = Some(self.first.map_or(offset, |first| first.min(offset)));
    }
}

impl ErrorSink for Errors {
    fn report_error(&mut self, error: ParseError) {
        match error.unexpected().or(error.context()) {
            Some(span) => self.at(span.start()),
            None => self.unplaced = true,
        }
    }
}

/// Whether a decoding reported an error: the first attempt, in place, fails when the text
/// needs a copy.
#[derive(Default)]
struct Flag(bool);

impl ErrorSink for Flag {
    fn report_error(&mut self, _error: ParseError) {
        self.0 = true;
    }
}

/// The receiver of the events of `toml_parser`.
struct Receiver<'s, 'b> {
    source: Source<'s>,
    base: usize,
    mode: DriveMode,
    sink: &'b mut dyn PieceSink,
    keys: &'b mut String,
    parts: &'b mut Vec<(u32, u32)>,
    decoded: &'b mut String,
    frames: &'b mut Vec<Frame>,
    /// The header being read: whether it is an array of tables, and where it starts.
    header: Option<(bool, usize)>,
    /// Where the key of the entry being read starts.
    key_start: Option<usize>,
    line_has_content: bool,
    errors: Errors,
}

/// What a scalar decodes to, borrowed from the text or from the buffer of the driver.
enum Decoded<'s> {
    InPlace(&'s str, ScalarKind),
    Copied(ScalarKind),
}

impl<'s> Receiver<'s, '_> {
    /// Decodes a key into the buffer of keys.
    fn push_key(&mut self, event: &Event) {
        let span = event.span();
        let Some(raw) = self.source.get(event) else {
            self.errors.at(span.start());
            return;
        };
        let start = to_u32(self.keys.len());
        let mut in_place: &'s str = "";
        let mut flag = Flag::default();
        raw.decode_key(&mut in_place, &mut flag);
        if flag.0 {
            self.decoded.clear();
            raw.decode_key(&mut *self.decoded, &mut self.errors);
            self.keys.push_str(self.decoded);
        } else {
            self.keys.push_str(in_place);
        }
        self.parts.push((start, to_u32(self.keys.len())));
    }

    /// Decodes a scalar, in place when it can.
    fn decode_scalar(&mut self, event: &Event) -> Option<Decoded<'s>> {
        let span = event.span();
        let Some(raw) = self.source.get(event) else {
            self.errors.at(span.start());
            return None;
        };
        let mut in_place: &'s str = "";
        let mut flag = Flag::default();
        let kind = raw.decode_scalar(&mut in_place, &mut flag);
        if !flag.0 {
            return Some(Decoded::InPlace(in_place, kind));
        }
        self.decoded.clear();
        let mut errors = Flag::default();
        let kind = raw.decode_scalar(&mut *self.decoded, &mut errors);
        if errors.0 {
            self.errors.at(span.start());
            return None;
        }
        Some(Decoded::Copied(kind))
    }

    fn give(&mut self, event: SyntaxEvent<'_>, span: Span) {
        let (start, end) = (self.base + span.start(), self.base + span.end());
        self.sink.piece(Piece::Value { event, start, end });
    }

    /// A value is complete: its entry ends, or the tables a dotted key of an inline table
    /// opened close.
    fn value_done(&mut self, end: usize) {
        match self.frames.last_mut() {
            None => {
                let end = self.base + end;
                self.sink.piece(Piece::EntryEnd { end });
            }
            Some(Frame::List) => {}
            Some(Frame::Inline { implicit }) => {
                let count = *implicit;
                *implicit = 0;
                let at = self.base + end;
                for _ in 0..count {
                    self.sink.piece(Piece::Value {
                        event: SyntaxEvent::TableEnd,
                        start: at,
                        end: at,
                    });
                }
            }
        }
    }

    fn full(&self) -> bool {
        self.mode == DriveMode::Full
    }
}

impl Receiver<'_, '_> {
    /// One event of the parser.
    fn on(&mut self, event: Event) {
        let span = event.span();
        match event.kind() {
            EventKind::StdTableOpen => self.table_open(span, false),
            EventKind::StdTableClose | EventKind::ArrayTableClose => self.close_header(span),
            EventKind::ArrayTableOpen => self.table_open(span, true),
            EventKind::InlineTableOpen => self.inline_table_open(span),
            EventKind::InlineTableClose => self.inline_table_close(span),
            EventKind::ArrayOpen => self.array_open(span),
            EventKind::ArrayClose => self.array_close(span),
            EventKind::SimpleKey => self.simple_key(&event),
            EventKind::KeySep | EventKind::ValueSep => self.line_has_content = true,
            EventKind::KeyValSep => self.key_val_sep(span),
            EventKind::Scalar => self.scalar(&event),
            EventKind::Whitespace => {}
            EventKind::Comment => self.comment(span),
            EventKind::Newline => self.line_has_content = false,
            EventKind::Error => self.errors.at(span.start()),
        }
    }

    /// A table header opens: `[` (`array` false) or `[[`.
    fn table_open(&mut self, span: Span, array: bool) {
        self.line_has_content = true;
        self.header = Some((array, span.start()));
        self.keys.clear();
        self.parts.clear();
    }

    /// An inline table opens. The frames of the values are followed in both modes: a key
    /// inside a value is no key of an entry.
    fn inline_table_open(&mut self, span: Span) {
        self.line_has_content = true;
        self.frames.push(Frame::Inline { implicit: 0 });
        if self.full() {
            self.give(SyntaxEvent::TableStart, span);
        }
    }

    fn inline_table_close(&mut self, span: Span) {
        self.line_has_content = true;
        self.frames.pop();
        if self.full() {
            self.give(SyntaxEvent::TableEnd, span);
            self.value_done(span.end());
        }
    }

    fn array_open(&mut self, span: Span) {
        self.line_has_content = true;
        self.frames.push(Frame::List);
        if self.full() {
            self.give(SyntaxEvent::ListStart, span);
        }
    }

    fn array_close(&mut self, span: Span) {
        self.line_has_content = true;
        self.frames.pop();
        if self.full() {
            self.give(SyntaxEvent::ListEnd, span);
            self.value_done(span.end());
        }
    }

    fn simple_key(&mut self, event: &Event) {
        self.line_has_content = true;
        if self.header.is_none() && !self.full() && !self.frames.is_empty() {
            return;
        }
        if self.header.is_none() && self.parts.is_empty() {
            self.key_start = Some(event.span().start());
        }
        self.push_key(event);
    }

    fn key_val_sep(&mut self, span: Span) {
        self.line_has_content = true;
        let start = self.base + self.key_start.unwrap_or(span.start());
        if self.frames.is_empty() {
            let path = KeyPath {
                text: self.keys.as_str(),
                parts: self.parts.as_slice(),
            };
            self.sink.piece(Piece::Entry { path, start });
        } else if self.full() {
            let count = self.parts.len();
            for index in 0..count {
                if index > 0 {
                    self.sink.piece(Piece::Value {
                        event: SyntaxEvent::DottedTable,
                        start,
                        end: start,
                    });
                }
                let key = KeyPath {
                    text: self.keys.as_str(),
                    parts: self.parts.as_slice(),
                }
                .get(index);
                self.sink.piece(Piece::Value {
                    event: SyntaxEvent::Key(key),
                    start,
                    end: start,
                });
            }
            if let Some(Frame::Inline { implicit }) = self.frames.last_mut() {
                *implicit = u32::try_from(count.saturating_sub(1)).unwrap_or(u32::MAX);
            }
        }
        self.keys.clear();
        self.parts.clear();
        self.key_start = None;
    }

    fn scalar(&mut self, event: &Event) {
        let span = event.span();
        self.line_has_content = true;
        if !self.full() {
            return;
        }
        match self.decode_scalar(event) {
            Some(Decoded::InPlace(text, kind)) => {
                let event = scalar_event(text, kind);
                self.emit_scalar(event, span);
            }
            Some(Decoded::Copied(kind)) => {
                let decoded = core::mem::take(self.decoded);
                let event = scalar_event(&decoded, kind);
                self.emit_scalar(event, span);
                *self.decoded = decoded;
            }
            None => {}
        }
        self.value_done(span.end());
    }

    fn comment(&mut self, span: Span) {
        if self.full() {
            let text = self
                .source
                .input()
                .get(span.start()..span.end())
                .unwrap_or_default();
            let start = self.base + span.start();
            let own_line = !self.line_has_content;
            self.sink.piece(Piece::Comment {
                text,
                start,
                own_line,
            });
        }
        self.line_has_content = true;
    }
}

impl Receiver<'_, '_> {
    fn close_header(&mut self, span: Span) {
        if let Some((array, start)) = self.header.take() {
            let (start, end) = (self.base + start, self.base + span.end());
            let path = KeyPath {
                text: self.keys.as_str(),
                parts: self.parts.as_slice(),
            };
            self.sink.piece(Piece::Header {
                path,
                array,
                start,
                end,
            });
        }
        self.keys.clear();
        self.parts.clear();
    }

    fn emit_scalar(&mut self, event: Option<SyntaxEvent<'_>>, span: Span) {
        match event {
            Some(event) => self.give(event, span),
            None => self.errors.at(span.start()),
        }
    }
}

/// The event of a decoded scalar; `None` for a number TOML admits that does not fit
/// (decoding already reported the others).
fn scalar_event(text: &str, kind: ScalarKind) -> Option<SyntaxEvent<'_>> {
    match kind {
        ScalarKind::String => Some(SyntaxEvent::Text(text)),
        ScalarKind::Boolean(value) => Some(SyntaxEvent::Bool(value)),
        ScalarKind::DateTime => Some(SyntaxEvent::DateTime(text)),
        ScalarKind::Float => text.parse().ok().map(SyntaxEvent::Float),
        ScalarKind::Integer(IntegerRadix::Dec) => text.parse().ok().map(SyntaxEvent::Int),
        ScalarKind::Integer(radix) => i64::from_str_radix(text, radix.value())
            .ok()
            .map(SyntaxEvent::Int),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_without_a_place_never_hides_one_with_one() -> Result<(), &'static str> {
        let source = Source::new("a = = 1");
        let tokens: Vec<Token> = source.lex().collect();
        // The second `=`, after `a`, a blank, `=` and a blank.
        let span = tokens.get(4).map(Token::span).ok_or("the second sign")?;
        let mut errors = Errors::default();
        errors.report_error(ParseError::new("somewhere"));
        errors.report_error(ParseError::new("here").with_unexpected(span));
        assert_eq!(errors.first, Some(span.start()));
        assert!(errors.unplaced);
        Ok(())
    }
}

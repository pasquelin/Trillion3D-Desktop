//! A TOML document read by `toml_parser`, the reader the scene and the settings stand on: every
//! form of a key is the same key (`[lints] workspace = true`, `lints.workspace = true`,
//! `lints = { workspace = true }`, `'lints'.workspace = true`), what lies in a text is never a
//! header, and a byte order mark is seen.
//!
//! The document is flat: each value is kept with the full path of its keys, those of the header
//! it is under first, then those of its entry, then those of the inline tables it is inside. An
//! array of tables adds the number of its table, from 0, as a key: `[[bin]] name = "a"` is
//! `bin.0.name`. Every table the document opens, by a header, a dotted key or an inline table,
//! is kept too, with its path.

use toml_parser::decoder::{IntegerRadix, ScalarKind};
use toml_parser::parser::{Event, EventKind, parse_document};
use toml_parser::{ParseError, Source, Span};

/// The byte order mark of UTF-8, as the first character of a text.
pub const BYTE_ORDER_MARK: char = '\u{feff}';

/// A value of a document.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// A text.
    Text(String),
    /// A boolean.
    Boolean(bool),
    /// An integer.
    Integer(i64),
    /// A float, a date or a time, as written.
    Other(String),
    /// An array.
    List(Vec<Value>),
    /// An inline table inside an array: its entries, their paths relative to it.
    Table(Vec<Entry>),
}

impl Value {
    /// The text, when the value is one.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    /// Every text the value holds: itself, or those of its array and of its tables, in order.
    pub fn texts(&self) -> Vec<&str> {
        let mut texts = Vec::new();
        self.push_texts(&mut texts);
        texts
    }

    fn push_texts<'v>(&'v self, texts: &mut Vec<&'v str>) {
        match self {
            Self::Text(text) => texts.push(text),
            Self::List(items) => items.iter().for_each(|item| item.push_texts(texts)),
            Self::Table(entries) => entries
                .iter()
                .for_each(|entry| entry.value.push_texts(texts)),
            Self::Boolean(_) | Self::Integer(_) | Self::Other(_) => {}
        }
    }
}

/// One value of a document, with the full path of its keys and the line it starts on, from 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The keys, decoded.
    pub path: Vec<String>,
    /// The value.
    pub value: Value,
    /// The line of the value, from 1.
    pub line: u32,
}

/// A TOML document read whole.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    /// Every value, in the order of the text.
    pub entries: Vec<Entry>,
    /// Every table the document opens, with its path, in the order of the text; a table opened
    /// twice is kept twice.
    pub tables: Vec<Vec<String>>,
    /// Whether the text starts with a byte order mark.
    pub byte_order_mark: bool,
}

/// Why a text is not a TOML document: the first error, with its line from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadError {
    /// The line of the error, from 1.
    pub line: u32,
    /// What is wrong.
    pub message: String,
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "line {}: {}", self.line, self.message)
    }
}

impl Document {
    /// Reads `text` as a TOML document; a byte order mark in front is read and said.
    pub fn read(text: &str) -> Result<Self, ReadError> {
        let (text, byte_order_mark) = match text.strip_prefix(BYTE_ORDER_MARK) {
            Some(rest) => (rest, true),
            None => (text, false),
        };
        let lines = LineStarts::of(text);
        let source = Source::new(text);
        let tokens: Vec<_> = source.lex().collect();
        let mut builder = Builder {
            source,
            lines: &lines,
            document: Document {
                byte_order_mark,
                ..Document::default()
            },
            header: None,
            current: Vec::new(),
            array_tables: Vec::new(),
            keys: Vec::new(),
            frames: Vec::new(),
            error: None,
        };
        let mut errors: Option<ParseError> = None;
        parse_document(&tokens, &mut |event: Event| builder.on(event), &mut errors);
        if let Some(error) = errors {
            let at = error
                .unexpected()
                .or(error.context())
                .map_or(0, |span| span.start());
            return Err(ReadError {
                line: lines.line_of(at),
                message: error.description().to_owned(),
            });
        }
        if let Some(error) = builder.error {
            return Err(error);
        }
        Ok(builder.document)
    }

    /// The first value whose path is `path`.
    pub fn value(&self, path: &[&str]) -> Option<&Value> {
        self.entry(path).map(|entry| &entry.value)
    }

    /// The first entry whose path is `path`.
    pub fn entry(&self, path: &[&str]) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|entry| same_path(&entry.path, path))
    }

    /// The entries whose path starts with `prefix`, the prefix itself included.
    pub fn entries_under<'d>(&'d self, prefix: &'d [&'d str]) -> impl Iterator<Item = &'d Entry> {
        self.entries
            .iter()
            .filter(move |entry| starts_with(&entry.path, prefix))
    }

    /// Whether the document has anything under `prefix`: a table or a value whose path starts
    /// with it.
    pub fn holds(&self, prefix: &[&str]) -> bool {
        self.tables.iter().any(|table| starts_with(table, prefix))
            || self.entries_under(prefix).next().is_some()
    }
}

/// Whether `path` is `wanted`.
fn same_path(path: &[String], wanted: &[&str]) -> bool {
    path.len() == wanted.len() && starts_with(path, wanted)
}

/// Whether `path` starts with `prefix`.
fn starts_with(path: &[String], prefix: &[&str]) -> bool {
    path.len() >= prefix.len() && path.iter().zip(prefix).all(|(key, wanted)| key == wanted)
}

/// Where each line of a text starts, to give the line of an offset.
pub struct LineStarts(Vec<usize>);

impl LineStarts {
    /// The starts of the lines of `text`.
    pub fn of(text: &str) -> Self {
        let mut starts = vec![0];
        starts.extend(
            text.bytes()
                .enumerate()
                .filter(|(_, byte)| *byte == b'\n')
                .map(|(at, _)| at + 1),
        );
        Self(starts)
    }

    /// The line, from 1, of the byte `offset`.
    pub fn line_of(&self, offset: usize) -> u32 {
        let line = self.0.partition_point(|start| *start <= offset);
        u32::try_from(line.max(1)).unwrap_or(u32::MAX)
    }
}

/// A value being read: an array, or an inline table, each with the keys of its next entry.
enum Frame {
    /// An array, its items so far.
    List { items: Vec<Value>, line: u32 },
    /// An inline table: its path in the document when it is the value of a key (its entries are
    /// then flat, under that path), and its own entries when it is an item of an array.
    Inline {
        path: Option<Vec<String>>,
        entries: Vec<Entry>,
        keys: Vec<String>,
        line: u32,
    },
}

/// Builds a document from the events of `toml_parser`.
struct Builder<'s, 'l> {
    source: Source<'s>,
    lines: &'l LineStarts,
    document: Document,
    /// The keys of the header being read, and whether it opens an array of tables.
    header: Option<(Vec<String>, bool)>,
    /// The path of the table the entries go to.
    current: Vec<String>,
    /// For each array of tables, its path and how many tables it holds.
    array_tables: Vec<(Vec<String>, usize)>,
    /// The keys of the entry being read, at the top of the document.
    keys: Vec<String>,
    /// The arrays and inline tables being read.
    frames: Vec<Frame>,
    error: Option<ReadError>,
}

impl Builder<'_, '_> {
    fn on(&mut self, event: Event) {
        let span = event.span();
        match event.kind() {
            EventKind::StdTableOpen => self.header = Some((Vec::new(), false)),
            EventKind::ArrayTableOpen => self.header = Some((Vec::new(), true)),
            EventKind::StdTableClose | EventKind::ArrayTableClose => self.close_header(),
            EventKind::SimpleKey => self.key(&event),
            EventKind::KeyValSep => self.before_value(),
            EventKind::Scalar => self.scalar(&event),
            EventKind::ArrayOpen => self.frames.push(Frame::List {
                items: Vec::new(),
                line: self.lines.line_of(span.start()),
            }),
            EventKind::ArrayClose => self.close_list(),
            EventKind::InlineTableOpen => self.open_inline(span),
            EventKind::InlineTableClose => self.close_inline(),
            EventKind::Error => self.fail(span, "a TOML syntax error"),
            EventKind::KeySep
            | EventKind::ValueSep
            | EventKind::Whitespace
            | EventKind::Comment
            | EventKind::Newline => {}
        }
    }

    /// Keeps the first error.
    fn fail(&mut self, span: Span, message: &str) {
        if self.error.is_none() {
            self.error = Some(ReadError {
                line: self.lines.line_of(span.start()),
                message: message.to_owned(),
            });
        }
    }

    /// A key: of the header being read, of an inline table being read, or of an entry.
    fn key(&mut self, event: &Event) {
        let Some(raw) = self.source.get(event) else {
            self.fail(event.span(), "a key that does not read");
            return;
        };
        let mut key = String::new();
        let mut error: Option<ParseError> = None;
        raw.decode_key(&mut key, &mut error);
        if error.is_some() {
            self.fail(event.span(), "a key that does not decode");
        }
        if let Some((keys, _)) = self.header.as_mut() {
            keys.push(key);
        } else if let Some(Frame::Inline { keys, .. }) = self.frames.last_mut() {
            keys.push(key);
        } else {
            self.keys.push(key);
        }
    }

    /// A header closes: the entries that follow go to its table.
    fn close_header(&mut self) {
        let Some((keys, array)) = self.header.take() else {
            return;
        };
        if array {
            let number = match self.array_tables.iter_mut().find(|(path, _)| *path == keys) {
                Some((_, count)) => {
                    *count += 1;
                    *count - 1
                }
                None => {
                    self.array_tables.push((keys.clone(), 1));
                    0
                }
            };
            let mut path = keys;
            self.document.tables.push(path.clone());
            path.push(number.to_string());
            self.current = path;
        } else {
            self.current = keys;
        }
        self.document.tables.push(self.current.clone());
    }

    /// The `=` of an entry: the tables its dotted keys open are kept.
    fn before_value(&mut self) {
        let (base, keys) = match self.frames.last() {
            Some(Frame::Inline {
                path: Some(path),
                keys,
                ..
            }) => (path.clone(), keys.clone()),
            Some(Frame::Inline { path: None, .. } | Frame::List { .. }) => return,
            None => (self.current.clone(), self.keys.clone()),
        };
        let mut table = base;
        for key in keys.iter().take(keys.len().saturating_sub(1)) {
            table.push(key.clone());
            self.document.tables.push(table.clone());
        }
    }

    /// The full path of the value about to be read at the top of the document or in an inline
    /// table that is the value of a key; its keys are taken.
    fn take_path(&mut self) -> Option<Vec<String>> {
        match self.frames.last_mut() {
            None => {
                let mut path = self.current.clone();
                path.append(&mut self.keys);
                Some(path)
            }
            Some(Frame::Inline {
                path: Some(base),
                keys,
                ..
            }) => {
                let mut path = base.clone();
                path.append(keys);
                Some(path)
            }
            Some(Frame::Inline { path: None, .. } | Frame::List { .. }) => None,
        }
    }

    /// Puts a value where it belongs: the item of an array, an entry of an inline table that
    /// is an item, or an entry of the document.
    fn place(&mut self, value: Value, line: u32) {
        match self.frames.last_mut() {
            Some(Frame::List { items, .. }) => items.push(value),
            Some(Frame::Inline {
                path: None,
                entries,
                keys,
                ..
            }) => entries.push(Entry {
                path: std::mem::take(keys),
                value,
                line,
            }),
            Some(Frame::Inline { path: Some(_), .. }) | None => {
                if let Some(path) = self.take_path() {
                    self.document.entries.push(Entry { path, value, line });
                }
            }
        }
    }

    fn scalar(&mut self, event: &Event) {
        let span = event.span();
        let Some(raw) = self.source.get(event) else {
            self.fail(span, "a value that does not read");
            return;
        };
        let mut decoded = String::new();
        let mut error: Option<ParseError> = None;
        let kind = raw.decode_scalar(&mut decoded, &mut error);
        if error.is_some() {
            self.fail(span, "a value that does not decode");
            return;
        }
        let value = match kind {
            ScalarKind::String => Value::Text(decoded),
            ScalarKind::Boolean(value) => Value::Boolean(value),
            ScalarKind::Integer(IntegerRadix::Dec) => match decoded.parse() {
                Ok(value) => Value::Integer(value),
                Err(_) => Value::Other(decoded),
            },
            ScalarKind::Integer(radix) => match i64::from_str_radix(&decoded, radix.value()) {
                Ok(value) => Value::Integer(value),
                Err(_) => Value::Other(decoded),
            },
            ScalarKind::Float | ScalarKind::DateTime => Value::Other(decoded),
        };
        let line = self.lines.line_of(span.start());
        self.place(value, line);
    }

    fn close_list(&mut self) {
        if let Some(Frame::List { items, line }) = self.frames.pop() {
            self.place(Value::List(items), line);
        }
    }

    /// An inline table opens: as the value of a key its entries are flat, under the path of the
    /// key; as an item of an array it is a value of its own.
    fn open_inline(&mut self, span: Span) {
        let line = self.lines.line_of(span.start());
        let path = self.take_path();
        if let Some(path) = &path {
            self.document.tables.push(path.clone());
        }
        self.frames.push(Frame::Inline {
            path,
            entries: Vec::new(),
            keys: Vec::new(),
            line,
        });
    }

    fn close_inline(&mut self) {
        if let Some(Frame::Inline {
            path: None,
            entries,
            line,
            ..
        }) = self.frames.pop()
        {
            self.place(Value::Table(entries), line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Document {
        Document::read(text).unwrap_or_else(|error| Document {
            entries: vec![Entry {
                path: vec!["error".to_owned()],
                value: Value::Text(error.to_string()),
                line: 0,
            }],
            ..Document::default()
        })
    }

    #[test]
    fn every_form_of_a_key_is_the_same_key() {
        for text in [
            "[lints]\nworkspace = true\n",
            "lints.workspace = true\n",
            "lints = { workspace = true }\n",
            "'lints'.\"workspace\" = true\n",
            "[\"lints\"]\nworkspace = true\n",
        ] {
            let document = read(text);
            assert_eq!(
                document.value(&["lints", "workspace"]),
                Some(&Value::Boolean(true)),
                "{text}"
            );
            assert!(document.holds(&["lints"]), "{text}");
        }
    }

    #[test]
    fn a_header_inside_a_text_is_no_header() {
        let document = read("[package]\ndescription = \"\"\"\n[workspace]\n\"\"\"\n");
        assert!(!document.holds(&["workspace"]));
        assert_eq!(
            document.value(&["package", "description"]),
            Some(&Value::Text("[workspace]\n".to_owned()))
        );
    }

    #[test]
    fn arrays_of_tables_and_lists_keep_their_items() {
        let document =
            read("[[bin]]\nname = \"a\"\n[[bin]]\nname = \"b\"\n[w]\nm = [\"x\", { k = 1 }]\n");
        assert_eq!(
            document.value(&["bin", "1", "name"]),
            Some(&Value::Text("b".to_owned()))
        );
        let Some(Value::List(items)) = document.value(&["w", "m"]) else {
            panic!("a list");
        };
        assert_eq!(items.len(), 2);
        assert_eq!(document.entry(&["w", "m"]).map(|entry| entry.line), Some(6));
    }

    #[test]
    fn a_byte_order_mark_is_read_and_said() {
        let document = read("\u{feff}[package]\nname = \"a\"\n");
        assert!(document.byte_order_mark);
        assert_eq!(
            document.value(&["package", "name"]),
            Some(&Value::Text("a".to_owned()))
        );
    }

    #[test]
    fn a_text_that_is_not_toml_says_its_line() {
        let error = Document::read("a = 1\nb = = 2\n").err();
        assert_eq!(error.map(|error| error.line), Some(2));
    }
}

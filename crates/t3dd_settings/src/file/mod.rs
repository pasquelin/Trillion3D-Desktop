//! The files of settings (`docs/design/reglages.md` §3.11, §3.12; lot L3): their syntax, their
//! meaning, their writing, their place on the storage.
//!
//! - **The files of the author** (`settings/project.toml`, `settings/platforms/*.toml`,
//!   `settings/profiles/*.toml`, a `--settings-file` in TOML), behind the option
//!   `author-files`: the syntax by `toml_edit`, which keeps the position of each value and,
//!   when a file is edited, its comments and its order. A file the engine writes is TOML 1.0,
//!   begins with the directive of its schema, and has one key per line. Three versions of a
//!   file merge by name of setting (`merge3`).
//! - **The file of the player** (`settings.json`, one per user profile under `users/`), in
//!   every build: our JSON reader, which keeps the position of each value, refuses a key
//!   written twice and never nests deeper than a setting can; our writer, one key per line,
//!   floats by `zmij`, which copies back as it was every entry it did not apply.
//! - **The meaning** of a value, in both: the reader of the reflection (`ReflectReader`), on
//!   the declaration of the setting; never a conversion, one error per wrong entry, each with
//!   its line and column, the file read to its end.
//! - **The command line** (`--set`, `name@track`, `--fact`, `--settings-file` by its
//!   extension) and **the storage**: every file is read and written through
//!   `StorageBackend`, written by the one way of `t3dd_command::persist`, with its kept copy.
//!
//! Nothing here runs on a frame: a background task reads, parses and prepares; the settings
//! task only swaps what comes out (§3.10).

#[cfg(feature = "author-files")]
mod author;
mod command_line;
mod json;
mod meaning;
#[cfg(feature = "author-files")]
mod merge;
mod migrate;
mod player;
mod storage;
mod text;
#[cfg(feature = "author-files")]
mod toml_text;

use core::fmt;

use t3dd_base::ErrorCode;
use t3dd_command::StorageError;
use t3dd_reflect::TextSpan;

use crate::codes;
use crate::index::DeclIndex;
use crate::own::RegistrySettings;
use crate::source::{FileError, FilePosition};

#[cfg(feature = "author-files")]
pub use author::{
    FileEdit, FileSection, edit_settings_file, merge_conflicts, migrate_settings_file,
    new_settings_file, parse_settings_file, schema_directive,
};
pub use command_line::{
    ArgumentError, CommandLineRead, SettingsFileArgument, SettingsFileFormat, read_command_line,
    settings_file_format,
};
#[cfg(feature = "author-files")]
pub use merge::{MergeConflict, MergeOutcome, merge3};
pub use migrate::{DroppedEntry, MigrationReport, RenamedEntry, migrate_player_file};
pub use player::{
    KeptEntries, KeptPlayerEntry, KeptReason, PlayerSection, parse_player_file, write_player_file,
};
pub use storage::{
    PLAYER_FILE_NAME, SettingsText, USER_PROFILES_FOLDER, UserFilePlace, check_unchanged,
    origin_of, read_settings_text, set_aside_unreadable,
};

/// The identifier of the format of every file of settings, in its first key `format`.
pub const FORMAT: &str = "t3dd.settings.v1";

/// The greatest integer a float of 64 bits holds exactly, 2⁵³: an integer past it is refused
/// where a float would hold it.
const EXACT_FLOAT_INTEGER: u64 = 1 << f64::MANTISSA_DIGITS;

/// The prefix of the identifier, before the number of its version.
const FORMAT_PREFIX: &str = "t3dd.settings.v";

/// The version of the format this engine reads and writes: the number in `FORMAT`.
const FORMAT_VERSION: u32 = 1;

/// What the `format` of a file says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FormatCheck {
    /// A version this engine reads.
    Readable,
    /// A version newer than this engine: the file is neither read nor written.
    TooNew,
    /// Not an identifier of this format.
    Foreign,
}

/// Reads the identifier `text` of the key `format`.
fn check_format(text: &str) -> FormatCheck {
    match text
        .strip_prefix(FORMAT_PREFIX)
        .and_then(|version| version.parse::<u32>().ok())
    {
        Some(version) if version > FORMAT_VERSION => FormatCheck::TooNew,
        Some(version) if version >= 1 => FormatCheck::Readable,
        _ => FormatCheck::Foreign,
    }
}

/// Why a file of settings cannot be read, edited or written.
#[derive(Clone, PartialEq, Debug)]
pub enum SettingsFileError {
    /// The text is not a file of settings: its syntax, with the place.
    Invalid(FileError),
    /// The file was written by a newer engine: it is never written by this one.
    VersionTooNew,
    /// The file changed on the storage since it was read: the write would lose that change.
    /// Read it again (`setting.file.reload`), then write.
    Conflict {
        /// The file.
        path: Box<str>,
    },
    /// A value that its setting does not hold, or a setting the registry does not know.
    Value {
        /// The setting, by its name.
        name: Box<str>,
    },
    /// The storage failed.
    Storage(StorageError),
}

impl SettingsFileError {
    /// The stable code.
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::Invalid(error) => error.code,
            Self::VersionTooNew => codes::FILE_VERSION_TOO_NEW,
            Self::Conflict { .. } => t3dd_command::codes::CONFLICT,
            Self::Value { .. } => codes::WRONG_TYPE,
            Self::Storage(_) => t3dd_command::codes::IO_FAILED,
        }
    }
}

impl fmt::Display for SettingsFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(error) => write!(
                f,
                "{}: line {}, column {}: {}",
                error.code, error.at.line, error.at.column, error.message
            ),
            Self::VersionTooNew => f.write_str(
                "the file was written by a newer engine: this one neither reads nor writes it",
            ),
            Self::Conflict { path } => write!(
                f,
                "{path} changed on the storage since it was read: read it again (setting.file.reload), then write"
            ),
            Self::Value { name } => write!(f, "{name}: a value its setting does not hold"),
            Self::Storage(error) => write!(f, "{}: {}", error.path, error.cause),
        }
    }
}

impl std::error::Error for SettingsFileError {}

/// The limits of a file of settings read as text (amendment 14, point 9): what a reader
/// accepts before it reads a value, whatever the text. Their values are the settings
/// `setting.file_max_depth` and `setting.file_max_bytes`, which the commands declare; these
/// defaults are theirs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileLimits {
    /// The most objects and lists nested in a file. The depth of each value is the
    /// reflection's to check, against its setting.
    pub max_depth: usize,
    /// The most bytes of a file. Checked once the file is read, before its hash, its UTF-8 and
    /// its parse: what it spares is the parse, its tokens and the index of its lines. The
    /// storage reads a file whole, so a file past it still costs its size in memory, once.
    pub max_bytes: usize,
}

impl Default for FileLimits {
    /// `max_depth`: standard, the depth `serde_json` accepts by default, 128, which the
    /// commands read their arguments with; `max_bytes`: reasoning, a file of the player holds
    /// some hundreds of settings, tens of kibibytes; 16 MiB is past any file of settings, and
    /// keeps a background task from parsing a file without end.
    fn default() -> Self {
        Self {
            max_depth: 128,
            max_bytes: 16 << 20,
        }
    }
}

impl FileLimits {
    /// The error of a text of `length` bytes when it is past `max_bytes`, at its start: given
    /// before its lines are counted, so that a text past the limit costs only a scan for its
    /// format (`check_size`).
    fn too_big(&self, length: usize) -> Option<FileError> {
        (length > self.max_bytes).then(|| FileError {
            code: codes::FILE_INVALID,
            at: FilePosition { line: 1, column: 1 },
            message: format!(
                "{} bytes: past the size of a file of settings, {} bytes (setting.file_max_bytes)",
                length, self.max_bytes
            )
            .into_boxed_str(),
        })
    }

    /// Refuses `text` when it is past `max_bytes`, counted without a byte-order mark, the same
    /// on every path (the storage, the file of the player, the migration); a text of a newer
    /// engine stays known as such, whatever its size, so that it is never written over.
    fn check_size(&self, text: &[u8]) -> Result<(), Oversize> {
        let counted = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
        match self.too_big(counted.len()) {
            None => Ok(()),
            Some(_) if newer_format_in(text) => Err(Oversize::TooNew),
            Some(error) => Err(Oversize::TooBig(error)),
        }
    }
}

/// Why a text is refused by its size.
enum Oversize {
    /// Past `max_bytes`, and written by a newer engine.
    TooNew,
    /// Past `max_bytes`: the error, at its start.
    TooBig(FileError),
}

impl From<Oversize> for SettingsFileError {
    fn from(refusal: Oversize) -> Self {
        match refusal {
            Oversize::TooNew => Self::VersionTooNew,
            Oversize::TooBig(error) => Self::Invalid(error),
        }
    }
}

/// The byte-order mark, in UTF-8.
const BYTE_ORDER_MARK: &[u8] = "\u{feff}".as_bytes();

/// `text` without its byte-order mark: positions count from after it, as an editor shows
/// them.
fn without_byte_order_mark(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// Whether `text` says, by the key `format` of its root, that a newer engine wrote it. Read
/// only when the text cannot be read (past its size, not UTF-8, its syntax wrong), so that
/// such a file is never written over; by its bytes, without parsing it.
fn newer_format_in(text: &[u8]) -> bool {
    root_format(text).is_some_and(|format| check_format(format) == FormatCheck::TooNew)
}

/// The text of the key `format` at the root of `text`, a JSON object or a TOML file: the
/// first one written there.
fn root_format(text: &[u8]) -> Option<&str> {
    let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    if text.trim_ascii_start().starts_with(b"{") {
        json_root_format(text)
    } else {
        toml_root_format(text)
    }
}

/// The text of a string that begins `rest`, after its spaces, up to its closing quote: `"…"`,
/// or `'…'` as TOML writes a literal string.
fn quoted_at(rest: &[u8]) -> Option<&str> {
    let (quote, rest) = rest.trim_ascii_start().split_first()?;
    if !matches!(quote, b'"' | b'\'') {
        return None;
    }
    let end = rest.iter().position(|byte| byte == quote)?;
    core::str::from_utf8(rest.get(..end)?).ok()
}

/// The value of the key `format` of the outer object of a JSON text: its strings and depth
/// followed byte by byte, up to the end of that object.
fn json_root_format(text: &[u8]) -> Option<&str> {
    let mut depth = 0usize;
    let mut string_start = None;
    let mut escaped = false;
    for (at, byte) in text.iter().enumerate() {
        if let Some(start) = string_start {
            if escaped {
                escaped = false;
            } else if *byte == b'\\' {
                escaped = true;
            } else if *byte == b'"' {
                string_start = None;
                if depth == 1 && text.get(start..at) == Some(b"format".as_slice()) {
                    let rest = text.get(at + 1..)?.trim_ascii_start();
                    if let Some(rest) = rest.strip_prefix(b":") {
                        return quoted_at(rest);
                    }
                }
            }
            continue;
        }
        match byte {
            b'"' => string_start = Some(at + 1),
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return None;
                }
            }
            _ => {}
        }
    }
    None
}

/// The value of a line `format = "…"` before the first table of a TOML text.
fn toml_root_format(text: &[u8]) -> Option<&str> {
    for line in text.split(|byte| *byte == b'\n') {
        let line = line.trim_ascii_start();
        if line.starts_with(b"[") {
            return None;
        }
        let rest = line
            .strip_prefix(b"format")
            .or_else(|| line.strip_prefix(b"\"format\""))
            .or_else(|| line.strip_prefix(b"'format'"));
        if let Some(rest) = rest.map(<[u8]>::trim_ascii_start)
            && let Some(rest) = rest.strip_prefix(b"=")
        {
            return quoted_at(rest);
        }
    }
    None
}

/// The message of an unknown name: the name, and the names near it (`setting.suggestions`
/// of them at most, within `setting.suggestion_max_distance` edits).
fn unknown_name_message(index: &DeclIndex, own: &RegistrySettings, name: &str) -> String {
    let count = usize::try_from(own.suggestions).unwrap_or(usize::MAX);
    let distance = usize::try_from(own.suggestion_max_distance).unwrap_or(usize::MAX);
    let near = index.suggest(name, count, distance);
    let mut message = format!("`{name}`: no setting of this name");
    for (at, key) in near.iter().enumerate() {
        message.push_str(if at == 0 { "; near: " } else { ", " });
        message.push_str(index.name(key));
    }
    message
}

/// The starts of the lines of a text: a byte offset becomes a line and a column, from 1. The
/// column counts characters, as an editor shows them.
struct LineIndex<'t> {
    text: &'t str,
    starts: Vec<usize>,
}

impl<'t> LineIndex<'t> {
    fn new(text: &'t str) -> Self {
        let starts = core::iter::once(0)
            .chain(
                text.bytes()
                    .enumerate()
                    .filter(|(_, byte)| *byte == b'\n')
                    .map(|(at, _)| at + 1),
            )
            .collect();
        Self { text, starts }
    }

    /// The place of the byte `offset`.
    fn position(&self, offset: usize) -> FilePosition {
        let offset = offset.min(self.text.len());
        let line = self.starts.partition_point(|start| *start <= offset).max(1);
        let start = self.starts.get(line - 1).copied().unwrap_or(0);
        let column = self
            .text
            .get(start..offset)
            .map_or(offset - start, |before| before.chars().count());
        FilePosition {
            line: u32::try_from(line).unwrap_or(u32::MAX),
            column: u32::try_from(column + 1).unwrap_or(u32::MAX),
        }
    }

    /// The place of the start of `span`.
    fn at(&self, span: TextSpan) -> FilePosition {
        self.position(span.start)
    }

    /// The text of `span`.
    fn slice(&self, span: TextSpan) -> &'t str {
        self.text.get(span.start..span.end).unwrap_or("")
    }

    /// An error of `code` at the start of `span`.
    fn error(&self, code: ErrorCode, span: TextSpan, message: impl Into<Box<str>>) -> FileError {
        FileError {
            code,
            at: self.at(span),
            message: message.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_are_read_by_their_version() {
        assert_eq!(check_format(FORMAT), FormatCheck::Readable);
        assert_eq!(check_format("t3dd.settings.v2"), FormatCheck::TooNew);
        assert_eq!(check_format("t3dd.settings.v0"), FormatCheck::Foreign);
        assert_eq!(check_format("t3dd.scene.v1"), FormatCheck::Foreign);
        assert_eq!(check_format(""), FormatCheck::Foreign);
    }

    #[test]
    fn places_count_lines_and_characters_from_one() {
        let lines = LineIndex::new("ab\né = 1\n\nz");
        assert_eq!(lines.position(0), FilePosition { line: 1, column: 1 });
        assert_eq!(lines.position(3), FilePosition { line: 2, column: 1 });
        // `é` takes two bytes and one column.
        assert_eq!(lines.position(5), FilePosition { line: 2, column: 2 });
        assert_eq!(lines.position(10), FilePosition { line: 3, column: 1 });
        assert_eq!(lines.position(11), FilePosition { line: 4, column: 1 });
        assert_eq!(lines.position(99), FilePosition { line: 4, column: 2 });
    }

    #[test]
    fn the_format_of_an_unreadable_text_is_read_at_its_root() {
        for (text, format) in [
            (r#"{"format": "a", "x": {,}}"#, Some("a")),
            (r#"{"x": {"format": "b"}, "format": "a"}"#, Some("a")),
            (r#"{"x": "\"format\": \"b\"", "format" : "a""#, Some("a")),
            (r#"{"x": ["format", "b"]}"#, None),
            (r#"{"format": 1, "format": "a"}"#, None),
            ("\u{feff}# a file\nformat = \"a\"\n[values]\n", Some("a")),
            ("\"format\"= \"a\"", Some("a")),
            ("[values]\nformat = \"b\"\n", None),
            ("'format' = 'a'\n", Some("a")),
            (r#"{"x": {}} {"format": "b"}"#, None),
        ] {
            assert_eq!(root_format(text.as_bytes()), format, "{text}");
        }
        assert!(newer_format_in(b"{\"format\": \"t3dd.settings.v9\", \xff"));
        assert!(!newer_format_in(FORMAT.as_bytes()));
    }
}

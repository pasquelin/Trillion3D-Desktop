//! The files of settings (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.11, §3.12; lot L3): their syntax, their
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

use core::cell::{Cell, OnceCell};
use core::fmt;
use std::borrow::Cow;

use t3dd_base::ErrorCode;
use t3dd_command::{StorageError, StoragePath, StorageRoot};
use t3dd_reflect::TextSpan;

use crate::codes;
use crate::commands::FileSettings;
use crate::fact::FactValue;
use crate::index::DeclIndex;
use crate::own::RegistrySettings;
use crate::source::{FileError, FilePosition};
use crate::value::EXACT_FLOAT_INTEGER;

#[cfg(feature = "author-files")]
pub use author::{
    AuthorValue, FileEdit, FileSection, NewAuthorFile, author_values_text, edit_settings_file,
    merge_conflicts, migrate_settings_file, new_settings_file, parse_settings_file,
    schema_directive,
};
#[cfg(feature = "author-files")]
pub(crate) use author::{author_source_text, new_profile_table_key, written_inline};
pub use command_line::{
    ArgumentError, CommandLineRead, FACT_FLAG, FILE_FLAG, SET_FLAG, SettingsFileArgument,
    SettingsFileFormat, flag_value, read_command_line, settings_file_format,
};
#[cfg(feature = "author-files")]
pub use merge::{MergeConflict, MergeOutcome, merge3};
pub use migrate::{DroppedEntry, MigrationReport, RenamedEntry, migrate_player_file};
pub use player::{
    KeptEntries, KeptPlayerEntry, KeptReason, PlayerSection, parse_player_file, write_player_file,
};
pub(crate) use player::{parse_player_file_keeping, source_of};
pub use storage::{
    PLAYER_FILE_NAME, SettingsText, USER_PROFILES_FOLDER, UserFilePlace, check_unchanged,
    origin_of, read_settings_text, set_aside_unreadable, stamp_of_today, unread_file,
};
pub(crate) use storage::{aside_name, aside_or_conflict};

// The one writer of the values of the settings, for the commands (lot L4b): a value answered
// is written as the player's file writes it, the same text a command, a file and the command
// line read.
#[cfg(any(test, feature = "author-files"))]
pub(crate) use command_line::{ASSIGN, read_fact};
// The writer of a fact, next to its reader, for `setting.fact.list` in every build.
pub(crate) use command_line::fact_text;
pub(crate) use meaning::{ListCapText, ValueReader};
pub(crate) use text::json_value;
// The one writer of a text quoted in JSON, which a window of settings that writes a value as the
// command line gives it reads too (`009-editeur`).
pub use text::json_string;

/// The identifier of the format of every file of settings, in its first key `format`.
pub const FORMAT: &str = "t3dd.settings.v1";

/// Fixed (format): the extension of a file of the author, as a path gives it, without its dot.
pub const AUTHOR_EXTENSION_NAME: &str = "toml";
/// Fixed (format): the extension of a file of the author, its dot written: the end of its name.
pub const AUTHOR_EXTENSION: &str = t3dd_base::joined_text!(".", AUTHOR_EXTENSION_NAME);

/// The section of a file of settings that gives values, the author's and the player's: a word
/// of the format.
pub(crate) const VALUES: &str = "values";

/// The section of a file of settings that chooses profiles: a word of the format.
pub(crate) const SELECT: &str = "select";

/// The text an entry gives for the rule of a derived default (§3.3, `machine`): a word of the
/// format.
pub(crate) const AUTO: &str = "auto";

/// A fact written as an integer, from `--fact` as from `[match]` (`001-socle-du-moteur-et-reglages/190-reglages-decision-015-validation.md`, point 6):
/// within ±2⁵³, which a float holds exactly, so that it compares without loss; a count as
/// such, a negative one as a real. `None` past.
fn exact_fact_integer(value: i128) -> Option<FactValue> {
    let bound = i128::from(EXACT_FLOAT_INTEGER);
    if !(-bound..=bound).contains(&value) {
        return None;
    }
    Some(match u64::try_from(value) {
        Ok(count) => FactValue::Unsigned(count),
        // Within 2⁵³ the conversion is exact.
        Err(_) => FactValue::Float(value as f64),
    })
}

/// The prefix of the identifier, before the number of its version.
const FORMAT_PREFIX: &str = "t3dd.settings.v";

/// Fixed (format): the version of the format this engine reads and writes, the number in
/// `FORMAT`, written in `format_version` of the file of the player.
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
    /// The file does not exist (`command.not_found`): nothing was read, so no place is said.
    NotFound {
        /// The file.
        path: Box<str>,
    },
    /// The file named is refused before its text is read (its path, or a build without the
    /// files of the author): its code, and what is wrong, with no place in a text.
    Refused {
        /// The code.
        code: ErrorCode,
        /// What is wrong.
        message: Box<str>,
    },
}

impl SettingsFileError {
    /// The refusal of a path a call gives that names no file of the project: an argument refused
    /// (`command.invalid_arguments`), before anything is read.
    pub(crate) fn not_in_project(path: &str) -> Self {
        Self::Refused {
            code: t3dd_command::codes::INVALID_ARGUMENTS,
            message: format!("{path}: not a path in the project").into_boxed_str(),
        }
    }

    /// The path `relative` in the project, if it names one: the one reading of a path a call
    /// gives for a file of the project, refused as [`SettingsFileError::not_in_project`].
    pub(crate) fn project_path(relative: &str) -> Result<StoragePath, Self> {
        StoragePath::new(StorageRoot::Project, relative)
            .ok_or_else(|| Self::not_in_project(relative))
    }

    /// The error of the file `path`, which does not exist: a reference not found
    /// (`command.not_found`), as for any object a command names; `setting.file_invalid` is kept
    /// for a text that is there. Public: the one writing of its text, which the start of the
    /// engine says too when a file it is given is not there.
    pub fn not_found(path: &StoragePath) -> Self {
        Self::NotFound {
            path: path.to_text().into_boxed_str(),
        }
    }

    /// The refusal of a file whose path does not name a file of settings.
    pub(crate) fn of_argument(error: ArgumentError) -> Self {
        Self::Refused {
            code: error.code,
            message: error.message,
        }
    }

    /// The refusal of a build without the files of the author (`setting.author_files = false`), as
    /// the command line writes it ([`ArgumentError::author_files_absent`]); a command answers it.
    pub(crate) fn author_files_absent() -> Self {
        Self::of_argument(ArgumentError::author_files_absent(0))
    }

    /// Whether it is an operation of storage that answers later: the step runs again.
    pub(crate) fn is_waiting(&self) -> bool {
        matches!(self, Self::Storage(storage) if storage.waiting)
    }

    /// The stable code.
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::Invalid(error) => error.code,
            Self::VersionTooNew => codes::FILE_VERSION_TOO_NEW,
            Self::Conflict { .. } => t3dd_command::codes::CONFLICT,
            Self::Value { .. } => codes::WRONG_TYPE,
            Self::Storage(_) => t3dd_command::codes::IO_FAILED,
            Self::NotFound { .. } => t3dd_command::codes::NOT_FOUND,
            Self::Refused { code, .. } => *code,
        }
    }
}

impl fmt::Display for SettingsFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(error) => {
                t3dd_base::write_code_head(f, error.code)?;
                write!(
                    f,
                    "line {}, column {}: {}",
                    error.at.line, error.at.column, error.message
                )
            }
            Self::VersionTooNew => f.write_str(
                "the file was written by a newer engine: this one neither reads nor writes it",
            ),
            Self::Conflict { path } => write!(
                f,
                "{path} changed on the storage since it was read: read it again (setting.file.reload), then write"
            ),
            Self::Value { name } => write!(f, "{name}: a value its setting does not hold"),
            Self::Storage(error) => write!(f, "{}: {}", error.path, error.cause),
            Self::NotFound { path } => write!(f, "{path}: no such file"),
            Self::Refused { message, .. } => f.write_str(message),
        }
    }
}

impl std::error::Error for SettingsFileError {}

/// The limits of a file of settings read as text (`001-socle-du-moteur-et-reglages/189-reglages-decision-014-validation.md`, point 9): what a reader
/// accepts before it reads a value, whatever the text. Their values are the settings
/// `setting.file_max_depth` and `setting.file_max_bytes`, which the commands declare; these
/// defaults are theirs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileLimits {
    /// The most objects and lists nested in a file. The depth of each value is the
    /// reflection's to check, against its setting.
    pub max_depth: usize,
    /// The most bytes of a file. Checked before its hash, its UTF-8 and its parse; the storage
    /// reads at most this many bytes and a few more (`read_settings_text`), so a file past it
    /// costs neither its size in memory nor its parse.
    pub max_bytes: usize,
}

impl Default for FileLimits {
    /// The defaults of `setting.file_max_depth` and `setting.file_max_bytes`, as their
    /// declaration writes them, once (`FileSettings`).
    fn default() -> Self {
        Self::of(
            FileSettings::FILE_MAX_DEPTH_DEFAULT,
            FileSettings::FILE_MAX_BYTES_DEFAULT,
        )
    }
}

impl FileLimits {
    /// The limits of a depth and a size the settings give in 32 bits: the one conversion of
    /// them, a size past what the machine addresses read as all it addresses.
    pub fn of(max_depth: u32, max_bytes: u32) -> Self {
        Self {
            max_depth: usize::try_from(max_depth).unwrap_or(usize::MAX),
            max_bytes: usize::try_from(max_bytes).unwrap_or(usize::MAX),
        }
    }

    /// The error of a text of `length` bytes when it is past `max_bytes`, at its start: given
    /// before its lines are counted, so that a text past the limit costs only a scan for its
    /// format (`check_size`).
    fn too_big(&self, length: usize) -> Option<FileError> {
        (length > self.max_bytes).then(|| {
            FileError::at_start(
                codes::FILE_INVALID,
                format!(
                    "{} bytes: past the size of a file of settings, {} bytes ({setting})",
                    length,
                    self.max_bytes,
                    setting = FileSettings::FILE_MAX_BYTES_NAME,
                ),
            )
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

/// Fixed (standard): the byte-order mark (U+FEFF), as text.
const BYTE_ORDER_MARK_TEXT: &str = "\u{feff}";

/// The byte-order mark, in UTF-8: the bytes of [`BYTE_ORDER_MARK_TEXT`].
const BYTE_ORDER_MARK: &[u8] = BYTE_ORDER_MARK_TEXT.as_bytes();

/// The byte the first line of `text` starts at: past a byte-order mark that begins it.
fn first_line_start(text: &str) -> usize {
    text.len() - without_byte_order_mark(text).len()
}

/// `text` without its byte-order mark: positions count from after it, as an editor shows
/// them.
fn without_byte_order_mark(text: &str) -> &str {
    text.strip_prefix(BYTE_ORDER_MARK_TEXT).unwrap_or(text)
}

/// Whether `text` says, by the key `format` of its root, that a newer engine wrote it. Read
/// only when the text cannot be read (past its size, not UTF-8, its syntax wrong), so that
/// such a file is never written over; by its bytes, without parsing it.
fn newer_format_in(text: &[u8]) -> bool {
    root_format(text).is_some_and(|format| check_format(&format) == FormatCheck::TooNew)
}

/// The text of the key `format` at the root of `text`, a JSON object or a TOML file: the
/// first one written there.
fn root_format(text: &[u8]) -> Option<Cow<'_, str>> {
    let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    if text.trim_ascii_start().starts_with(b"{") {
        json_root_format(text)
    } else {
        toml_root_format(text).map(Cow::Borrowed)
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

/// The text of the JSON string whose bytes between its quotes are `raw`, its escapes read
/// (`\u0066` is `f`); `None` for an escape that is no character. Borrowed when it has none.
fn json_unescaped(raw: &[u8]) -> Option<Cow<'_, str>> {
    let text = core::str::from_utf8(raw).ok()?;
    if !text.contains('\\') {
        return Some(Cow::Borrowed(text));
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        let decoded = match chars.next()? {
            'u' => {
                let first = hex_unit(&mut chars)?;
                match char::decode_utf16([first]).next()? {
                    Ok(decoded) => decoded,
                    // A surrogate: its pair follows, as a second escape.
                    Err(_) => {
                        if chars.next()? != '\\' || chars.next()? != 'u' {
                            return None;
                        }
                        let second = hex_unit(&mut chars)?;
                        char::decode_utf16([first, second]).next()?.ok()?
                    }
                }
            }
            'b' => '\u{8}',
            'f' => '\u{c}',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            other => other,
        };
        out.push(decoded);
    }
    Some(Cow::Owned(out))
}

/// The unit of UTF-16 the next hexadecimal digits of an escape `\uXXXX` write.
fn hex_unit(chars: &mut core::str::Chars<'_>) -> Option<u16> {
    let rest = chars.as_str();
    let digits = rest.get(..JSON_ESCAPE_HEX_DIGITS)?;
    *chars = rest.get(JSON_ESCAPE_HEX_DIGITS..)?.chars();
    u16::from_str_radix(digits, 16).ok()
}

/// Fixed (format): the hexadecimal digits of an escape `\uXXXX` of JSON.
const JSON_ESCAPE_HEX_DIGITS: usize = 4;

/// The value of the key `format` of the outer object of a JSON text: its strings and depth
/// followed byte by byte, up to the end of that object. A key or a value written with escapes
/// is read as its text.
fn json_root_format(text: &[u8]) -> Option<Cow<'_, str>> {
    let mut depth = 0usize;
    let mut string_start = None;
    let mut escaped = false;
    // The key just closed at the depth of the root is `format`: its value comes next.
    let mut after_format_key = false;
    for (at, byte) in text.iter().enumerate() {
        if let Some(start) = string_start {
            if escaped {
                escaped = false;
            } else if *byte == b'\\' {
                escaped = true;
            } else if *byte == b'"' {
                string_start = None;
                let raw = text.get(start..at)?;
                if after_format_key {
                    return json_unescaped(raw);
                }
                if depth == 1
                    && json_unescaped(raw).is_some_and(|key| key == "format")
                    && text.get(at + 1..)?.trim_ascii_start().starts_with(b":")
                {
                    after_format_key = true;
                }
            }
            continue;
        }
        match byte {
            b'"' => string_start = Some(at + 1),
            b':' | b' ' | b'\t' | b'\n' | b'\r' => {}
            // A value of `format` that is no string: not a format.
            _ if after_format_key => return None,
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

/// The value of a line `format = "…"` before the first table of a TOML text. A line inside an
/// array, an inline table or a text written on several lines is neither a table nor a key: the
/// brackets are counted outside strings and comments.
fn toml_root_format(text: &[u8]) -> Option<&str> {
    let mut open = TomlOpen::default();
    for line in text.split(|byte| *byte == b'\n') {
        let line = line.trim_ascii_start();
        if open.depth == 0 && open.text.is_none() {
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
        open.pass(line);
    }
    None
}

/// What the lines of a TOML text read so far leave open.
#[derive(Default)]
struct TomlOpen {
    /// The brackets and braces.
    depth: usize,
    /// The quote of a text written on several lines (`"""` or `'''`).
    text: Option<u8>,
}

impl TomlOpen {
    /// Passes over `line`: strings (`"…"` with escapes, `'…'`) and a comment (`#` to the end)
    /// hold no bracket.
    fn pass(&mut self, line: &[u8]) {
        let mut rest = line;
        // The quote of a string of one line, which its line ends.
        let mut string = None;
        while let Some((&byte, after)) = rest.split_first() {
            rest = after;
            if let Some(quote) = self.text.or(string) {
                if byte == b'\\' && quote == b'"' {
                    rest = rest.get(1..).unwrap_or_default();
                } else if byte == quote {
                    if self.text.is_none() {
                        string = None;
                    } else if let Some(after) = rest.strip_prefix(&[quote, quote]) {
                        self.text = None;
                        // The text may end by one or two quotes of its own, right before the
                        // three that close it.
                        rest = after.strip_prefix(&[quote]).unwrap_or(after);
                        rest = rest.strip_prefix(&[quote]).unwrap_or(rest);
                    }
                }
                continue;
            }
            match byte {
                b'"' | b'\'' => match rest.strip_prefix(&[byte, byte]) {
                    Some(after) => {
                        self.text = Some(byte);
                        rest = after;
                    }
                    None => string = Some(byte),
                },
                b'#' => return,
                b'[' | b'{' => self.depth += 1,
                b']' | b'}' => self.depth = self.depth.saturating_sub(1),
                _ => {}
            }
        }
    }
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
/// column counts characters, as an editor shows them; a byte-order mark that begins the text
/// is no column. The readers ask the places in the order of the text: a cursor takes the count
/// up where the last place left it, so that a text written on one line is read in a time
/// linear in its size (`001-socle-du-moteur-et-reglages/190-reglages-decision-015-validation.md`, point 1).
pub(crate) struct LineIndex<'t> {
    text: &'t str,
    starts: OnceCell<Vec<usize>>,
    /// The last place given: its byte, its line (the rank of its start) and its column.
    cursor: Cell<LineCursor>,
    /// The characters counted, all places together: what the tests read the cost by.
    #[cfg(test)]
    counted: Cell<usize>,
}

/// A place in a text: the byte offset, the rank of its line in the starts, the characters
/// before it on its line.
#[derive(Clone, Copy, Default)]
struct LineCursor {
    offset: usize,
    line: usize,
    column: usize,
}

impl<'t> LineIndex<'t> {
    fn new(text: &'t str) -> Self {
        Self {
            text,
            starts: OnceCell::new(),
            cursor: Cell::new(LineCursor {
                offset: first_line_start(text),
                ..LineCursor::default()
            }),
            #[cfg(test)]
            counted: Cell::new(0),
        }
    }

    /// The starts of the lines, found at the first place asked: a reading that places nothing
    /// (a value of the command line without a fault) neither scans its text nor allocates.
    fn starts(&self) -> &[usize] {
        self.starts.get_or_init(|| {
            core::iter::once(first_line_start(self.text))
                .chain(
                    self.text
                        .bytes()
                        .enumerate()
                        .filter(|(_, byte)| *byte == b'\n')
                        .map(|(at, _)| at + 1),
                )
                .collect()
        })
    }

    /// The place of the byte `offset`. From the last place given when it is on the same line
    /// and not before it; from the start of its line otherwise.
    fn position(&self, offset: usize) -> FilePosition {
        let offset = offset.min(self.text.len());
        let starts = self.starts();
        let line = starts
            .partition_point(|start| *start <= offset)
            .saturating_sub(1);
        let start = starts.get(line).copied().unwrap_or(0);
        // Within the byte-order mark: the start of the first line.
        let offset = offset.max(start);
        let last = self.cursor.get();
        let (from, before) = if last.line == line && last.offset <= offset {
            (last.offset, last.column)
        } else {
            (start, 0)
        };
        let column = match self.text.get(from..offset) {
            Some(between) => {
                let count = between.chars().count();
                #[cfg(test)]
                self.counted.set(self.counted.get() + count);
                let column = before + count;
                self.cursor.set(LineCursor {
                    offset,
                    line,
                    column,
                });
                column
            }
            // Within a character: its bytes, from the start of the line.
            None => offset.saturating_sub(start),
        };
        FilePosition {
            line: t3dd_base::saturated_u32(line + 1),
            column: t3dd_base::saturated_u32(column + 1),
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
        FileError::of_entry(code, self.at(span), message.into(), None)
    }

    /// An error of the entry of `key`, of `code` at the start of `span`.
    fn entry_error(
        &self,
        key: crate::index::SettingKey,
        code: ErrorCode,
        span: TextSpan,
        message: impl Into<Box<str>>,
    ) -> FileError {
        FileError::of_entry(code, self.at(span), message.into(), Some(key))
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
        // A place asked before the last one is counted again from its line.
        assert_eq!(lines.position(5), FilePosition { line: 2, column: 2 });
        // A byte-order mark is no column, and a place within it is the start of the text.
        let marked = LineIndex::new("\u{feff}é = 1");
        assert_eq!(marked.position(0), FilePosition { line: 1, column: 1 });
        assert_eq!(marked.position(3), FilePosition { line: 1, column: 1 });
        assert_eq!(marked.position(6), FilePosition { line: 1, column: 3 });
    }

    #[test]
    fn a_text_on_one_line_is_placed_in_linear_time() {
        // Some thousands of entries on one line, each place asked in the order of the text.
        let entries = 5_000;
        let mut text = String::from("{");
        let mut places = Vec::with_capacity(entries);
        let mut characters = 1;
        for at in 0..entries {
            places.push((text.len(), characters + 1));
            let entry = format!("\"é{at}\": {at}, ");
            characters += entry.chars().count();
            text.push_str(&entry);
        }
        text.push('}');
        let lines = LineIndex::new(&text);
        for (offset, column) in places {
            let place = lines.position(offset);
            assert_eq!(place.line, 1);
            assert_eq!(usize::try_from(place.column).ok(), Some(column));
        }
        // Each character counted once, never once per place.
        assert!(
            lines.counted.get() <= text.chars().count(),
            "{} characters counted for a text of {}",
            lines.counted.get(),
            text.chars().count()
        );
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
            (r#"{"\u0066ormat": "a", "x": {,}}"#, Some("a")),
            (
                r#"{"format": "t3dd.settings.v\u0039"}"#,
                Some("t3dd.settings.v9"),
            ),
            ("x = [\n[1, 2],\n]\nformat = \"a\"\n", Some("a")),
            ("x = \"[\"\n[values]\nformat = \"b\"\n", None),
            (
                "x = \"\"\"\nsee [here \\\"\"\"\"\nformat = \"a\"\n",
                Some("a"),
            ),
            (
                "x = '''\nformat = \"b\"\n[y]'''\nformat = \"a\"\n",
                Some("a"),
            ),
            ("x = \"\"\nformat = \"a\"\n", Some("a")),
            ("x = [\"\"\"a\"\"\"\"]\nformat = \"a\"\n", Some("a")),
            ("x = [\"\"\"a\"\"\"\"\"]\nformat = \"a\"\n", Some("a")),
            ("x = ['''a'''']\nformat = \"a\"\n", Some("a")),
            ("x = ['''a''''']\nformat = \"a\"\n", Some("a")),
            ("x = [\"\"\"\"\"\"]\nformat = \"a\"\n", Some("a")),
        ] {
            assert_eq!(root_format(text.as_bytes()).as_deref(), format, "{text}");
        }
        assert!(newer_format_in(b"{\"format\": \"t3dd.settings.v9\", \xff"));
        assert!(!newer_format_in(FORMAT.as_bytes()));
    }
}

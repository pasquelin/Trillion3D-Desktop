//! The file of the player, in JSON (`docs/design/reglages.md` §3.11, « Le fichier du joueur »):
//! read by our reader, its values by the reader of the reflection; written whole by our
//! writer, one key per line in the order of the registry, and every entry the last reading
//! did not apply as written copied back as it was.

use t3dd_base::ErrorCode;

use crate::codes;
use crate::decl::{SettingDecl, Source, TakesEffect};
use crate::file::json::{self, JsonDocument, JsonKind};
use crate::file::meaning::{EventSink, ValueReader, ValueSyntax};
use crate::file::text::{Plain, json_string, json_value};
use crate::file::{
    AUTO, FORMAT, FORMAT_VERSION, FileLimits, FormatCheck, LineIndex, Oversize, SELECT,
    SettingsFileError, VALUES, check_format, newer_format_in, unknown_name_message,
    without_byte_order_mark,
};
use crate::index::{DeclIndex, Lookup, SettingKey};
use crate::own::RegistrySettings;
use crate::source::{
    FileEntry, FileError, FileLayer, FileOrigin, FilePosition, KeptEntry, ParsedSettingsFile,
    SourceSnapshot,
};
use t3dd_reflect::TextSpan;

/// The member of `meta` that holds the version of the format.
const META_FORMAT_VERSION: &str = "format_version";

/// The member of `meta` that holds the version of the game that wrote the file.
const META_GAME_VERSION: &str = "game_version";

/// Whether every float of `value` is finite: JSON has no form for the others.
fn all_floats_finite(value: &Plain) -> bool {
    let mut stack = vec![value];
    while let Some(value) = stack.pop() {
        match value {
            Plain::Float(number, _) if !number.is_finite() => return false,
            Plain::List(items) => stack.extend(items.iter()),
            Plain::Table(fields) => stack.extend(fields.iter().map(|(_, item)| item)),
            _ => {}
        }
    }
    true
}

/// The message of a file of a newer engine.
pub(crate) const TOO_NEW: &str = "written by a newer engine: neither read nor written";

/// The object of the file an entry is in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlayerSection {
    /// `values`.
    Values,
    /// `select`: the choices of profiles.
    Select,
}

impl PlayerSection {
    /// The key of the object.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Values => VALUES,
            Self::Select => SELECT,
        }
    }
}

/// Why an entry of the file was not applied as written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeptReason {
    /// No setting of this name: a typing error, or a setting the engine removed.
    Unknown,
    /// A setting of a module the project does not take.
    ModuleAbsent,
    /// A value its setting refuses, with the code of the refusal.
    Refused(ErrorCode),
}

/// An entry of the last file read, not applied as written: copied back as it was.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeptPlayerEntry {
    /// Its object.
    pub section: PlayerSection,
    /// Its name, as written.
    pub name: Box<str>,
    /// The text of its value, as written.
    pub text: Box<str>,
    /// Why it was not applied.
    pub reason: KeptReason,
    /// The setting, for a value refused: a value the player chooses for it replaces the
    /// entry.
    pub key: Option<SettingKey>,
    /// Where it was.
    pub at: FilePosition,
}

/// What the writer copies back from the last file read: the entries not applied, the former
/// names under which entries were applied, the members of the object `meta`, the objects it
/// does not know.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct KeptEntries {
    entries: Vec<KeptPlayerEntry>,
    renamed: Vec<(SettingKey, Box<str>)>,
    meta: Vec<(Box<str>, Box<str>)>,
    others: Vec<(Box<str>, Box<str>)>,
    too_new: bool,
}

impl KeptEntries {
    /// The entries not applied, in the order they were read.
    pub fn entries(&self) -> &[KeptPlayerEntry] {
        &self.entries
    }

    /// The former name under which the entry of `key` was applied.
    pub fn former_name(&self, key: SettingKey) -> Option<&str> {
        self.renamed
            .iter()
            .find(|(held, _)| *held == key)
            .map(|(_, name)| &**name)
    }

    /// The members of the object `meta` read, each with the text of its value as written:
    /// the writer keeps them, the versions it writes itself put aside.
    pub fn meta(&self) -> &[(Box<str>, Box<str>)] {
        &self.meta
    }

    /// Whether the file was written by a newer engine: it is then never written.
    pub fn is_too_new(&self) -> bool {
        self.too_new
    }
}

/// The source a file of `layer` feeds, for the check of its entries.
pub(crate) fn source_of(layer: FileLayer) -> Source {
    match layer {
        FileLayer::Project | FileLayer::EngineProfiles | FileLayer::ProjectProfiles => {
            Source::Project
        }
        FileLayer::Platform(_) => Source::Platform,
        FileLayer::User | FileLayer::UserProfile(_) => Source::User,
        FileLayer::Scene(_) => Source::Scene,
        FileLayer::Session => Source::Session,
    }
}

/// Reads the file of the player `text`. Never panics. A text that is not JSON, or past the
/// limits of a file (`limits`), gives one error, at its place, and nothing else; a file of a
/// newer engine is known as such even then. Any other fault refuses its entry alone, with one
/// error at its place, the file read to its end: a value its setting refuses, a number past
/// what a setting holds, a key written twice. The entries not applied come back in
/// `KeptEntries`, for the writer, which copies them back as they were.
pub fn parse_player_file(
    text: &str,
    origin: FileOrigin,
    index: &DeclIndex,
    own: &RegistrySettings,
    limits: &FileLimits,
) -> (ParsedSettingsFile, KeptEntries) {
    parse_player_file_keeping(text, origin, index, own, limits, &[])
}

/// Reads the file of the player `text` as `parse_player_file` does, and keeps as not applied,
/// refused under `setting.list_too_long` and as written, every entry of a setting of
/// `refused_lists`: the lists of this file the registry refused for the cap of every list since
/// it last loaded it, whatever the cap now. The reading of a write of the file, which copies
/// them back.
pub(crate) fn parse_player_file_keeping(
    text: &str,
    origin: FileOrigin,
    index: &DeclIndex,
    own: &RegistrySettings,
    limits: &FileLimits,
    refused_lists: &[SettingKey],
) -> (ParsedSettingsFile, KeptEntries) {
    let source = source_of(origin.layer);
    let mut parsed = ParsedSettingsFile::new(origin);
    let mut kept = KeptEntries::default();
    // Positions count from after a byte-order mark, as an editor shows them.
    let text = without_byte_order_mark(text);
    match limits.check_size(text.as_bytes()) {
        Ok(()) => {}
        // A file of a newer engine stays known as such, whatever its size.
        Err(Oversize::TooNew) => {
            parsed.errors.push(FileError {
                code: codes::FILE_VERSION_TOO_NEW,
                at: FilePosition { line: 1, column: 1 },
                message: Box::from(TOO_NEW),
                key: None,
                element: None,
                further: Vec::new(),
            });
            kept.too_new = true;
            return (parsed, kept);
        }
        Err(Oversize::TooBig(error)) => {
            parsed.errors.push(error);
            return (parsed, kept);
        }
    }
    let lines = LineIndex::new(text);
    let mut values = ValueReader::new(index);
    let document = match json::parse(text, limits.max_depth) {
        Ok(document) => document,
        Err(error) => {
            let span = TextSpan {
                start: error.at,
                end: error.at,
            };
            // A file of a newer engine stays known as such, whatever this engine reads of it.
            if newer_format_in(text.as_bytes()) {
                parsed
                    .errors
                    .push(lines.error(codes::FILE_VERSION_TOO_NEW, span, TOO_NEW));
                kept.too_new = true;
            } else {
                parsed
                    .errors
                    .push(lines.error(codes::FILE_INVALID, span, error.message));
            }
            return (parsed, kept);
        }
    };
    let Some(root) = document
        .tokens
        .first()
        .filter(|root| root.kind == JsonKind::Object)
    else {
        let span = document
            .tokens
            .first()
            .map_or(TextSpan::NONE, |root| root.span);
        parsed.errors.push(lines.error(
            codes::FILE_INVALID,
            span,
            "a file of settings is an object",
        ));
        return (parsed, kept);
    };
    // The format first, wherever it is: a file of a newer engine is not read.
    let format = document.members(0).find(|key| {
        !document.tokens[*key].duplicate && document.text(&document.tokens[*key]) == "format"
    });
    match format.and_then(|key| document.tokens.get(key + 1)) {
        Some(value) if value.kind == JsonKind::Text => match check_format(document.text(value)) {
            FormatCheck::Readable => {}
            FormatCheck::TooNew => {
                parsed
                    .errors
                    .push(lines.error(codes::FILE_VERSION_TOO_NEW, value.span, TOO_NEW));
                kept.too_new = true;
                return (parsed, kept);
            }
            FormatCheck::Foreign => parsed.errors.push(lines.error(
                codes::FILE_INVALID,
                value.span,
                "not the identifier of this format",
            )),
        },
        Some(value) => {
            parsed
                .errors
                .push(lines.error(codes::FILE_INVALID, value.span, "the format is a text"))
        }
        None => parsed.errors.push(lines.error(
            codes::FILE_INVALID,
            root.span,
            "the key `format` is missing",
        )),
    }
    for key in document.members(0) {
        let key_token = document.tokens[key];
        let Some(value) = document.tokens.get(key + 1) else {
            continue;
        };
        let name = document.text(&key_token);
        if key_token.duplicate {
            // Kept as written, after the first: said, never lost.
            parsed.errors.push(lines.error(
                codes::FILE_INVALID,
                key_token.span,
                written_twice(name),
            ));
            kept.others
                .push((Box::from(name), Box::from(lines.slice(value.span))));
            continue;
        }
        let section = match name {
            "format" => continue,
            "meta" if value.kind == JsonKind::Object => {
                for member in document.members(key + 1) {
                    if let Some(member_value) = document.tokens.get(member + 1) {
                        kept.meta.push((
                            Box::from(document.text(&document.tokens[member])),
                            Box::from(lines.slice(member_value.span)),
                        ));
                    }
                }
                continue;
            }
            "meta" => {
                parsed.errors.push(lines.error(
                    codes::FILE_INVALID,
                    value.span,
                    "`meta` is an object",
                ));
                kept.others
                    .push((Box::from(name), Box::from(lines.slice(value.span))));
                continue;
            }
            VALUES => PlayerSection::Values,
            SELECT => PlayerSection::Select,
            other => {
                parsed.errors.push(lines.error(
                    codes::FILE_INVALID,
                    key_token.span,
                    format!("`{other}` is no object of a file of settings"),
                ));
                kept.others
                    .push((Box::from(other), Box::from(lines.slice(value.span))));
                continue;
            }
        };
        if value.kind != JsonKind::Object {
            // Said, and kept as written: written back after the object the writer makes.
            parsed.errors.push(lines.error(
                codes::FILE_INVALID,
                value.span,
                format!("`{name}` is an object"),
            ));
            kept.others
                .push((Box::from(name), Box::from(lines.slice(value.span))));
            continue;
        }
        let mut reading = Reading {
            document: &document,
            lines: &lines,
            values: &mut values,
            own,
            source,
            section,
            refused_lists,
        };
        for entry in document.members(key + 1) {
            reading.entry(entry, &mut parsed, &mut kept);
        }
    }
    (parsed, kept)
}

/// The reading of one object of entries.
struct Reading<'r, 'i> {
    document: &'r JsonDocument,
    lines: &'r LineIndex<'r>,
    values: &'r mut ValueReader<'i>,
    own: &'r RegistrySettings,
    source: Source,
    section: PlayerSection,
    /// The settings whose entry is kept as a list refused for the cap, unread.
    refused_lists: &'r [SettingKey],
}

impl Reading<'_, '_> {
    /// Reads the member whose key is at `key`.
    fn entry(&mut self, key: usize, parsed: &mut ParsedSettingsFile, kept: &mut KeptEntries) {
        let document = self.document;
        let key_token = document.tokens[key];
        let Some(value) = document.tokens.get(key + 1).copied() else {
            return;
        };
        let name = document.text(&key_token);
        let at = self.lines.at(key_token.span);
        let mut keep = |reason, key: Option<SettingKey>| {
            kept.entries.push(KeptPlayerEntry {
                section: self.section,
                name: Box::from(name),
                text: Box::from(self.lines.slice(value.span)),
                reason,
                key,
                at,
            });
        };
        let index = self.values.index();
        let looked = index.lookup(name);
        if key_token.duplicate {
            // Kept as written, after the first: said, never lost; the error names the setting
            // when it is one.
            let message = written_twice(name);
            let error = match looked {
                Lookup::Found { key, .. } => {
                    self.lines
                        .entry_error(key, codes::FILE_INVALID, key_token.span, message)
                }
                _ => self
                    .lines
                    .error(codes::FILE_INVALID, key_token.span, message),
            };
            parsed.errors.push(error);
            keep(KeptReason::Refused(codes::FILE_INVALID), None);
            return;
        }
        let (setting, renamed) = match looked {
            Lookup::Found { key, renamed } => (key, renamed),
            Lookup::ModuleAbsent(_) => {
                parsed.kept.push(KeptEntry {
                    name: Box::from(name),
                    at,
                });
                keep(KeptReason::ModuleAbsent, None);
                return;
            }
            Lookup::Unknown => {
                parsed.errors.push(self.lines.error(
                    codes::UNKNOWN,
                    key_token.span,
                    unknown_name_message(index, self.own, name),
                ));
                keep(KeptReason::Unknown, None);
                return;
            }
        };
        if let Some(decl) = index.decl(setting)
            && let Some((code, message)) = source_refusal(name, decl, self.source)
        {
            parsed.errors.push(
                self.lines
                    .entry_error(setting, code, key_token.span, message),
            );
            keep(KeptReason::Refused(code), Some(setting));
            return;
        }
        // A list the registry refused for the cap since it loaded this file stays as written,
        // whatever the cap now: under a cap that rose since, it would read without a refusal,
        // and be written no more.
        if self.refused_lists.contains(&setting) {
            parsed.errors.push(self.lines.entry_error(
                setting,
                codes::LIST_TOO_LONG,
                value.span,
                index.name(setting),
            ));
            keep(KeptReason::Refused(codes::LIST_TOO_LONG), Some(setting));
            return;
        }
        // A number past what a setting holds refuses its entry alone.
        if let Some(span) = document.out_of_range(key + 1) {
            parsed.errors.push(self.lines.entry_error(
                setting,
                codes::OUT_OF_RANGE,
                span,
                format!(
                    "`{name}`: {} is past the integers of 64 bits and the range of the floats",
                    self.lines.slice(span)
                ),
            ));
            keep(KeptReason::Refused(codes::OUT_OF_RANGE), Some(setting));
            return;
        }
        let emit = |out: &mut EventSink<'_>| {
            document.emit(key + 1, out);
        };
        let syntax = ValueSyntax {
            span: value.span,
            is_auto: value.kind == JsonKind::Text && document.text(&value) == AUTO,
            is_empty_table: false,
            emit: &emit,
        };
        let before = parsed.errors.len();
        match self.values.read(
            setting,
            &syntax,
            (&mut parsed.errors, self.lines),
            self.own.max_list_items,
        ) {
            Some(entry) => {
                parsed.values.push(FileEntry {
                    key: setting,
                    value: entry,
                    at,
                });
                if renamed {
                    kept.renamed.push((setting, Box::from(name)));
                }
            }
            None => {
                let code = parsed
                    .errors
                    .get(before)
                    .map_or(codes::WRONG_TYPE, |error| error.code);
                keep(KeptReason::Refused(code), Some(setting));
            }
        }
    }
}

/// The message of a key written twice in one object.
fn written_twice(name: &str) -> String {
    format!("`{name}` is written twice: the first is read, the second kept as written")
}

/// Why the setting `decl` takes no value from `source`, if it does not: the code, and a message
/// that says why and from where it may come (amendment 14, point 12).
pub(crate) fn source_refusal(
    name: &str,
    decl: &SettingDecl,
    source: Source,
) -> Option<(ErrorCode, String)> {
    if let TakesEffect::Build { reason } = decl.takes_effect {
        return Some((
            codes::BUILD_TIME,
            format!(
                "`{name}` is fixed by the build ({reason}): it changes through the configuration of the build, never in a file"
            ),
        ));
    }
    if decl.sources.contains(source) {
        return None;
    }
    let mut from = String::new();
    for admitted in Source::ALL
        .iter()
        .copied()
        .filter(|admitted| *admitted != Source::Declared && decl.sources.contains(*admitted))
    {
        if !from.is_empty() {
            from.push_str(", ");
        }
        from.push_str(admitted.as_str());
    }
    Some((
        codes::SOURCE_NOT_ALLOWED,
        format!(
            "`{name}` takes no value from the {}: it comes from {from}",
            source.as_str()
        ),
    ))
}

/// Writes the file of the player for the content `source`: the format; the object `meta`,
/// the version of the format and `game_version` first, then the other members of the `meta`
/// read (amendment 15, point 4); then `values` and `select`, one key per line in the order of
/// the registry, each followed by the entries of the last file read that were not applied,
/// as they were written. An entry applied under a former name keeps that name. Refused for a
/// file of a newer engine, and for a float that is not finite, which JSON does not write.
pub fn write_player_file(
    index: &DeclIndex,
    source: &SourceSnapshot,
    kept: &KeptEntries,
    game_version: &str,
    out: &mut String,
) -> Result<(), SettingsFileError> {
    if kept.too_new {
        return Err(SettingsFileError::VersionTooNew);
    }
    let mut values = ValueReader::new(index);
    out.push_str("{\n  \"format\": ");
    json_string(FORMAT, out);
    out.push_str(",\n  \"meta\": {\n    ");
    json_string(META_FORMAT_VERSION, out);
    out.push_str(": ");
    out.push_str(&FORMAT_VERSION.to_string());
    out.push_str(",\n    ");
    json_string(META_GAME_VERSION, out);
    out.push_str(": ");
    json_string(game_version, out);
    for (name, text) in &kept.meta {
        if matches!(&**name, META_FORMAT_VERSION | META_GAME_VERSION) {
            continue;
        }
        out.push_str(",\n    ");
        json_string(name, out);
        out.push_str(": ");
        out.push_str(text);
    }
    out.push_str("\n  }");
    for section in [PlayerSection::Values, PlayerSection::Select] {
        out.push_str(",\n  ");
        json_string(section.as_str(), out);
        out.push_str(": {");
        let mut first = true;
        let mut line = |out: &mut String| {
            out.push_str(if first { "\n    " } else { ",\n    " });
            first = false;
        };
        for (key, entry) in &source.values {
            let selector = values.is_selector(*key);
            if selector != (section == PlayerSection::Select) {
                continue;
            }
            let name = kept.former_name(*key).unwrap_or_else(|| index.name(*key));
            let Some(plain) = values
                .plain_entry(*key, &entry.value)
                .filter(all_floats_finite)
            else {
                return Err(SettingsFileError::Value {
                    name: Box::from(name),
                });
            };
            line(out);
            json_string(name, out);
            out.push_str(": ");
            json_value(&plain, out);
        }
        for entry in kept.entries.iter().filter(|entry| entry.section == section) {
            // A value the player chose since replaces the refused one; a name kept unknown,
            // or of an absent module, that names now a setting the source holds is written
            // once, by the source. A key written twice stays twice: said at the reading.
            let held = |key: SettingKey| source.get(key).is_some();
            let replaced = match (entry.key, entry.reason) {
                (Some(key), _) => held(key),
                (None, KeptReason::Unknown | KeptReason::ModuleAbsent) => {
                    matches!(index.lookup(&entry.name), Lookup::Found { key, .. } if held(key))
                }
                (None, KeptReason::Refused(_)) => false,
            };
            if replaced {
                continue;
            }
            line(out);
            json_string(&entry.name, out);
            out.push_str(": ");
            out.push_str(&entry.text);
        }
        out.push_str(if first { "}" } else { "\n  }" });
    }
    for (name, text) in &kept.others {
        out.push_str(",\n  ");
        json_string(name, out);
        out.push_str(": ");
        out.push_str(text);
    }
    out.push_str("\n}\n");
    Ok(())
}

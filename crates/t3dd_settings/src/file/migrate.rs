//! The migration of a file (`setting.file.migrate`, `docs/design/reglages.md` §3.11, §9): a
//! file rewritten in the current format, each entry under a former name renamed, each entry
//! of a setting the engine no longer knows dropped, and a report that says what was kept,
//! renamed and dropped, with the value of each line dropped (EX-23).

use t3dd_reflect::TextSpan;

use crate::codes;
use crate::file::json::{self, JsonKind};
use crate::file::text::json_string;
use crate::file::{
    FORMAT, FileLimits, FormatCheck, LineIndex, SettingsFileError, check_format, newer_format_in,
    without_byte_order_mark,
};
use crate::index::{DeclIndex, Lookup};

/// An entry renamed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RenamedEntry {
    /// The former name, as written.
    pub from: Box<str>,
    /// The current name.
    pub to: Box<str>,
}

/// An entry dropped, with the text of its value: the report keeps what the file loses.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DroppedEntry {
    /// Its name, as written.
    pub name: Box<str>,
    /// The text of its value, as written.
    pub value: Box<str>,
}

/// What a migration did.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct MigrationReport {
    /// The entries kept under their name: settings known, settings of a module the project
    /// does not take.
    pub kept: Vec<Box<str>>,
    /// The entries renamed.
    pub renamed: Vec<RenamedEntry>,
    /// The entries dropped: no setting of this name, or a second entry of a setting.
    pub dropped: Vec<DroppedEntry>,
    /// The tables left under their former name: the current name holds another already, in
    /// the file or renamed before. Both read; the author joins them by hand.
    pub left_unrenamed: Vec<RenamedEntry>,
}

impl MigrationReport {
    /// Records the entry `name`, written as `value`, as dropped.
    pub(crate) fn drop_entry(&mut self, name: &str, value: &str) {
        self.dropped.push(DroppedEntry {
            name: Box::from(name),
            value: Box::from(value),
        });
    }

    /// Records the entry `name` under the current names of `index`; gives the name it keeps,
    /// or `None` when it is to be dropped: the caller then records it, with the text of its
    /// value, made only on that path (`drop_entry`). `seen` holds the names already kept in
    /// the same table.
    pub(crate) fn record(
        &mut self,
        index: &DeclIndex,
        name: &str,
        seen: &mut Vec<Box<str>>,
    ) -> Option<Box<str>> {
        let kept: Box<str> = match index.lookup(name) {
            Lookup::Found { key, renamed } => {
                Box::from(if renamed { index.name(key) } else { name })
            }
            Lookup::ModuleAbsent(_) => Box::from(name),
            Lookup::Unknown => return None,
        };
        if seen.contains(&kept) {
            return None;
        }
        if &*kept == name {
            self.kept.push(kept.clone());
        } else {
            self.renamed.push(RenamedEntry {
                from: Box::from(name),
                to: kept.clone(),
            });
        }
        seen.push(kept.clone());
        Some(kept)
    }
}

/// Migrates the file of the player `text`: the same layout as the writer's, the values as
/// they were written. A file of a newer engine is refused, a text that is not JSON or past the
/// limits of a file too. What a second object `values` or `select` held is dropped, with each
/// of its entries in the report; any other object written twice is dropped whole, reported.
pub fn migrate_player_file(
    text: &str,
    index: &DeclIndex,
    limits: &FileLimits,
) -> Result<(String, MigrationReport), SettingsFileError> {
    let text = without_byte_order_mark(text);
    // The lines are counted only for an error; a value is copied by its bytes.
    let invalid = |span: TextSpan, message: &'static str| {
        SettingsFileError::Invalid(LineIndex::new(text).error(codes::FILE_INVALID, span, message))
    };
    let slice = |span: TextSpan| text.get(span.start..span.end).unwrap_or("");
    // A text that cannot be read may still say a newer engine wrote it: then it is never
    // migrated. Looked for only there; a text read gives its format by its root.
    if let Some(error) = limits.too_big(text.len()) {
        return Err(if newer_format_in(text.as_bytes()) {
            SettingsFileError::VersionTooNew
        } else {
            SettingsFileError::Invalid(error)
        });
    }
    let document = json::parse(text, limits.max_depth).map_err(|error| {
        if newer_format_in(text.as_bytes()) {
            return SettingsFileError::VersionTooNew;
        }
        let span = TextSpan {
            start: error.at,
            end: error.at,
        };
        invalid(span, error.message)
    })?;
    if document
        .tokens
        .first()
        .is_none_or(|root| root.kind != JsonKind::Object)
    {
        return Err(invalid(TextSpan::NONE, "a file of settings is an object"));
    }
    let mut report = MigrationReport::default();
    let mut out = String::from("{\n  \"format\": ");
    json_string(FORMAT, &mut out);
    for key in document.members(0) {
        let key_token = document.tokens[key];
        let Some(value) = document.tokens.get(key + 1) else {
            continue;
        };
        let name = document.text(&key_token);
        if key_token.duplicate {
            // Written twice: what it holds is reported, never lost in silence.
            if matches!(name, "values" | "select") && value.kind == JsonKind::Object {
                for entry in document.members(key + 1) {
                    if let Some(entry_value) = document.tokens.get(entry + 1) {
                        report.drop_entry(
                            document.text(&document.tokens[entry]),
                            slice(entry_value.span),
                        );
                    }
                }
            } else {
                report.drop_entry(name, slice(value.span));
            }
            continue;
        }
        if name == "format" {
            if value.kind == JsonKind::Text
                && check_format(document.text(value)) == FormatCheck::TooNew
            {
                return Err(SettingsFileError::VersionTooNew);
            }
            continue;
        }
        out.push_str(",\n  ");
        json_string(name, &mut out);
        out.push_str(": ");
        if !matches!(name, "values" | "select") || value.kind != JsonKind::Object {
            out.push_str(slice(value.span));
            continue;
        }
        out.push('{');
        let mut seen = Vec::new();
        let mut first = true;
        for entry in document.members(key + 1) {
            let entry_token = document.tokens[entry];
            let Some(entry_value) = document.tokens.get(entry + 1) else {
                continue;
            };
            let written = slice(entry_value.span);
            let entry_name = document.text(&entry_token);
            let kept = if entry_token.duplicate {
                None
            } else {
                report.record(index, entry_name, &mut seen)
            };
            let Some(kept) = kept else {
                report.drop_entry(entry_name, written);
                continue;
            };
            out.push_str(if first { "\n    " } else { ",\n    " });
            first = false;
            json_string(&kept, &mut out);
            out.push_str(": ");
            out.push_str(written);
        }
        out.push_str(if first { "}" } else { "\n  }" });
    }
    out.push_str("\n}\n");
    Ok((out, report))
}

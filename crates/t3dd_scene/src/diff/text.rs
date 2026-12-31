//! The text form of a comparison (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.19, §9 `scene.diff {format:
//! "text"}`): one line per entry, for a terminal or the comment of a merge request in a
//! continuous integration. The same entries give the same bytes.
//!
//! A line reads, each part present only when the entry has it:
//!
//! ```text
//! <kind> <path> [variant <variant>] <component> <target> <field> (<key>): <before> -> <after>
//! ```
//!
//! The path is the readable path of the object; for an object moved or renamed, the paths
//! before and after, `<path before> -> <path after>`. A value a side does not hold reads
//! `(none)`. A line break or a carriage return inside a part is written `\n` or `\r`: one
//! entry is one line.

use crate::diff::entries::DiffEntry;

/// What stands for a value one side does not hold.
const NONE_TEXT: &str = "(none)";

/// What separates the value before from the value after.
const ARROW: &str = " -> ";

/// Writes the line of `entry` into `out`, its line break included.
pub fn write_entry_line(entry: &DiffEntry<'_>, out: &mut String) {
    out.push_str(entry.kind.name());
    match (entry.path_a, entry.path_b) {
        (Some(a), Some(b)) if a != b => {
            part(a, out);
            out.push_str(ARROW);
            escaped(b, out);
        }
        (Some(path), _) | (None, Some(path)) => part(path, out),
        (None, None) => {}
    }
    if let Some(variant) = entry.variant {
        out.push_str(" variant");
        part(variant, out);
    }
    for text in [entry.component, entry.target, entry.field]
        .into_iter()
        .flatten()
    {
        part(text, out);
    }
    if let Some(key) = entry.key {
        out.push_str(" (");
        escaped(key, out);
        out.push(')');
    }
    if entry.before.is_some() || entry.after.is_some() {
        out.push_str(": ");
        escaped(entry.before.unwrap_or(NONE_TEXT), out);
        out.push_str(ARROW);
        escaped(entry.after.unwrap_or(NONE_TEXT), out);
    }
    out.push('\n');
}

/// Writes ` <text>`, escaped.
fn part(text: &str, out: &mut String) {
    out.push(' ');
    escaped(text, out);
}

/// Writes `text` with its line breaks and carriage returns as `\n` and `\r`.
fn escaped(text: &str, out: &mut String) {
    let mut start = 0;
    for (at, byte) in text.bytes().enumerate() {
        let mark = match byte {
            b'\n' => "\\n",
            b'\r' => "\\r",
            _ => continue,
        };
        // Both are ASCII: a byte equal to one is that character, never inside another.
        out.push_str(text.get(start..at).unwrap_or_default());
        out.push_str(mark);
        start = at + 1;
    }
    out.push_str(text.get(start..).unwrap_or_default());
}

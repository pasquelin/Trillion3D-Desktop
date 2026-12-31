//! The types a scene file names, read from the headers of its blocks and the keys directly
//! under `[[object]]` (a block written inline, `"<type>@<version>" = { … }`, or by a dotted
//! key), without decoding any value: what `project.module.suggest` crosses with what each
//! module provides
//! (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md §3.10). It takes the bytes, never a path: the file is read by who
//! asks.

use core::ops::Range;

use t3dd_collections::SeededMap;

use crate::format::error::{ParseProblem, SceneError};
use crate::format::syntax::cut::{Blocks, cut_blocks};
use crate::format::syntax::events::{DriveMode, Driver, Piece, PieceSink, SyntaxEvent};
use crate::format::syntax::position::{LineCursor, spot_at};
use crate::format::syntax::read::{COMPONENT_PATH_KEYS, component_key, parse_failure};
use crate::format::syntax::tree::Span32;
use crate::format::syntax::value::{check_text_length, to_u32};

/// The component types a file names: each stable name once, with the oldest and the most
/// recent version its blocks carry, sorted by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TypesUsed {
    names: String,
    types: Vec<(Span32, u32, u32)>,
}

impl TypesUsed {
    /// The types: stable name, oldest version, most recent version.
    pub fn iter(&self) -> impl Iterator<Item = (&str, u32, u32)> {
        self.types
            .iter()
            .map(|&(span, oldest, newest)| (name_in(&self.names, span), oldest, newest))
    }

    /// Whether the file names the type `name`: a search in the sorted names.
    pub fn contains(&self, name: &str) -> bool {
        self.types
            .binary_search_by(|&(span, _, _)| name_in(&self.names, span).cmp(name))
            .is_ok()
    }

    /// The count of types.
    pub fn len(&self) -> usize {
        self.types.len()
    }

    /// Whether the file names none.
    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }
}

/// Collects the headers of component blocks, each name once, however many blocks carry it.
struct Headers<'t> {
    found: &'t mut TypesUsed,
    /// Each name met, with its place in `found.types`. Names read from a file: a seeded
    /// table.
    seen: &'t mut SeededMap<Box<str>, usize>,
    /// Whether the entries read now are keys of an object, under `[[object]]`.
    in_object: bool,
    /// Whether no table header came yet: the keys are those of the root of the block.
    at_root: bool,
    /// Inside the value of a key `object` of the root (objects written inline): how deep.
    inline: Option<u32>,
    /// Whether the root of the block has a key `object`.
    inline_seen: bool,
}

impl PieceSink for Headers<'_> {
    fn piece(&mut self, piece: Piece<'_>) {
        let block = match piece {
            Piece::Header { path, array, .. } => {
                self.at_root = false;
                self.in_object = array && path.len() == 1 && path.get(0) == "object";
                (path.len() >= COMPONENT_PATH_KEYS && path.get(0) == "object").then(|| path.get(1))
            }
            Piece::Entry { path, .. } if self.in_object => Some(path.get(0)),
            Piece::Entry { path, .. } => {
                let objects = self.at_root && path.len() == 1 && path.get(0) == "object";
                self.inline_seen |= objects;
                self.inline = objects.then_some(0);
                None
            }
            Piece::Value { event, .. } => self.inline_key(event),
            Piece::EntryEnd { .. } => {
                self.inline = None;
                None
            }
            Piece::Comment { .. } => None,
        };
        if let Some(key) = block {
            self.add(key);
        }
    }
}

impl Headers<'_> {
    /// A key of an object written inline (`object = [{ "<type>@<version>" = { … } }]`): the
    /// keys at the depth of the tables of the list, given only as the value is followed.
    fn inline_key<'e>(&mut self, event: SyntaxEvent<'e>) -> Option<&'e str> {
        let depth = self.inline.as_mut()?;
        match event {
            SyntaxEvent::ListStart | SyntaxEvent::TableStart | SyntaxEvent::DottedTable => {
                *depth += 1;
                None
            }
            SyntaxEvent::ListEnd | SyntaxEvent::TableEnd => {
                *depth = depth.saturating_sub(1);
                None
            }
            SyntaxEvent::Key(key) if *depth == INLINE_OBJECT_DEPTH => Some(key),
            _ => None,
        }
    }

    /// The key of a block, `<type>@<version>`: its type counted; any other key ignored.
    fn add(&mut self, key: &str) {
        if let Some((name, version)) = component_key(key) {
            if let Some(&index) = self.seen.get(name) {
                if let Some(range) = self.found.types.get_mut(index) {
                    range.1 = range.1.min(version);
                    range.2 = range.2.max(version);
                }
                return;
            }
            self.seen.insert(Box::from(name), self.found.types.len());
            let start = to_u32(self.found.names.len());
            self.found.names.push_str(name);
            let span = Span32 {
                start,
                end: to_u32(self.found.names.len()),
            };
            self.found.types.push((span, version, version));
        }
    }
}

/// The types the scene file `file` names, from the headers of its blocks.
pub fn scan_types(file: &[u8]) -> Result<TypesUsed, SceneError> {
    scan_with(file, &mut Driver::new())
}

/// The same, with `driver`.
fn scan_with(file: &[u8], driver: &mut Driver) -> Result<TypesUsed, SceneError> {
    check_text_length(file.len())?;
    let text = match core::str::from_utf8(file) {
        Ok(text) => text,
        Err(error) => {
            let valid = file.get(..error.valid_up_to()).unwrap_or_default();
            let text = core::str::from_utf8(valid).unwrap_or_default();
            return Err(SceneError::ParseFailed(
                spot_at(text, text.len(), None),
                ParseProblem::Syntax,
            ));
        }
    };
    let mut blocks = Blocks::new();
    cut_blocks(text, &mut blocks);
    let mut found = TypesUsed::default();
    let mut seen = SeededMap::default();
    let mut scan = |block: &Range<usize>, mode: DriveMode| {
        let piece = text.get(block.clone()).unwrap_or_default();
        let mut headers = Headers {
            found: &mut found,
            seen: &mut seen,
            in_object: false,
            at_root: true,
            inline: None,
            inline_seen: false,
        };
        match driver.run(piece, block.start, mode, &mut headers) {
            Some(at) => Err(parse_failure(text, block, at, &mut LineCursor::new())),
            None => Ok(headers.inline_seen),
        }
    };
    // The headers and keys only; the values of the header followed only when its root has a
    // key `object` (objects written inline), which is rare: the header is decoded once.
    if scan(&blocks.header, DriveMode::HeadersOnly)? {
        scan(&blocks.header, DriveMode::Full)?;
    }
    for block in &blocks.objects {
        scan(block, DriveMode::HeadersOnly)?;
    }
    sort_types(&mut found);
    Ok(found)
}

/// Fixed (format): the depth of the keys of an object written inline: inside the list, inside
/// its table.
const INLINE_OBJECT_DEPTH: u32 = 2;

/// Sorts the types, each named once, by name.
fn sort_types(found: &mut TypesUsed) {
    let TypesUsed { names, types } = found;
    types.sort_unstable_by(|a, b| name_in(names, a.0).cmp(name_in(names, b.0)));
}

/// The name `span` of `names`.
fn name_in(names: &str, span: Span32) -> &str {
    names
        .get(span.start as usize..span.end as usize)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_is_decoded_only_when_it_writes_objects() -> Result<(), SceneError> {
        let block = "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\n\n[object.\"test.a@1\"]\nx = 1\n";
        let plain =
            format!("format = \"t3dd.scene.v1\"\nsettings = {{ values = {{ a = 1 }} }}\n{block}");
        let mut driver = Driver::new();
        let found = scan_with(plain.as_bytes(), &mut driver)?;
        assert_eq!(found.len(), 1);
        assert_eq!(driver.full_runs, 0, "headers and keys only");
        let inline = format!(
            "format = \"t3dd.scene.v1\"\nobject = [{{ id = \"1f2c4a1b7e3d5f60-000000000000002b\", \"test.b@2\" = {{ y = 1 }} }}]\n{block}"
        );
        let mut driver = Driver::new();
        let found = scan_with(inline.as_bytes(), &mut driver)?;
        assert_eq!(found.len(), 2);
        assert_eq!(driver.full_runs, 1, "the header once more, whole");
        Ok(())
    }
}

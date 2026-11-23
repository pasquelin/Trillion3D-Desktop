//! The types a scene file names, read from the headers of its blocks only, without decoding
//! any value: what `project.module.suggest` crosses with what each module provides
//! (docs/design/core.md §3.10). It takes the bytes, never a path: the file is read by who
//! asks.

use crate::format::error::{ParseProblem, SceneError};
use crate::format::syntax::cut::{Blocks, cut_blocks};
use crate::format::syntax::events::{DriveMode, Driver, Piece, PieceSink};
use crate::format::syntax::position::{LineCursor, spot_at};
use crate::format::syntax::read::{component_key, parse_failure};
use crate::format::syntax::tree::Span32;
use crate::format::syntax::value::to_u32;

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
        self.types.iter().map(|&(span, oldest, newest)| {
            let name = self
                .names
                .get(span.start as usize..span.end as usize)
                .unwrap_or_default();
            (name, oldest, newest)
        })
    }

    /// Whether the file names the type `name`.
    pub fn contains(&self, name: &str) -> bool {
        self.iter().any(|(found, _, _)| found == name)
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

/// Collects the headers of component blocks.
struct Headers<'t> {
    found: &'t mut TypesUsed,
}

impl PieceSink for Headers<'_> {
    fn piece(&mut self, piece: Piece<'_>) {
        if let Piece::Header { path, .. } = piece
            && path.len() >= 2
            && path.get(0) == "object"
            && let Some((name, version)) = component_key(path.get(1))
        {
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
    let mut driver = Driver::new();
    let mut found = TypesUsed::default();
    let ranges = core::iter::once(blocks.header.clone()).chain(blocks.objects.iter().cloned());
    for block in ranges {
        let piece = text.get(block.clone()).unwrap_or_default();
        let mut headers = Headers { found: &mut found };
        if let Some(at) = driver.run(piece, block.start, DriveMode::HeadersOnly, &mut headers) {
            return Err(parse_failure(text, &block, at, &mut LineCursor::new()));
        }
    }
    merge_types(&mut found);
    Ok(found)
}

/// Sorts the types by name and keeps each once, with its range of versions.
fn merge_types(found: &mut TypesUsed) {
    let TypesUsed { names, types } = found;
    let name = |span: &Span32| {
        names
            .get(span.start as usize..span.end as usize)
            .unwrap_or_default()
    };
    types.sort_unstable_by(|a, b| name(&a.0).cmp(name(&b.0)).then(a.1.cmp(&b.1)));
    let mut kept = 0;
    for index in 0..types.len() {
        let current = types[index];
        if kept > 0 && name(&types[kept - 1].0) == name(&current.0) {
            let previous = &mut types[kept - 1];
            previous.1 = previous.1.min(current.1);
            previous.2 = previous.2.max(current.2);
        } else {
            types[kept] = current;
            kept += 1;
        }
    }
    types.truncate(kept);
}

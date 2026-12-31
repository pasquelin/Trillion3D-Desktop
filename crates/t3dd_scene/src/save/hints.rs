//! The path hints of the links of a document, brought up to date by a save (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md
//! §3.10, §3.13, `004-identites-compositions-et-documents.md` A21.10): a link whose path hint no longer names the file the
//! index of the documents finds for its identity is written with the path found, its other keys
//! (variant, time offset, time scale) as they are. Done on the owned copy a save writes, so a
//! clean document still writes nothing. A hint is no edit: the revision of the object stays, so
//! that `scene.save.migrate = touched` still writes its migrated blocks as their file had them;
//! the save says the objects whose hint changed, which makes their shards dirty, and the open
//! document takes the same hints at the boundary (`SavedState::record`), as the job wrote them:
//! the value of each link is read by the reader of TOML once, in the job.

use std::borrow::Cow;

use t3dd_base::StableId;
use t3dd_collections::FastSet;

use crate::document::{Document, DocumentKey, ObjectSlot};
use crate::format::syntax::events::{DriveMode, Driver};
use crate::format::syntax::scalars::write_text;
use crate::format::syntax::tree::Span32;
use crate::format::syntax::value::{ROOT, ValueTree, to_u32};
use crate::index::{DocumentIndex, DocumentResolver, composed};

/// Fixed (format): the key of the instance link of an object, and the key of its path hint.
const INSTANCE_KEY: &str = "instance_of";
const INSTANCE_PATH_KEY: &str = "path";

/// Fixed (format): what a path hint added to a link writes before the path.
const PATH_KEY_ADDED: &str = ", path = ";

/// Fixed (format): the key an inline table is read under, alone, by `PathHint::of`, and the start
/// of the text it is read in.
const LINK_KEY: &str = "link";
const READ_KEY: &str = "link = ";

/// Fixed (structure): the times the text of a hint holds the link and the path: the link as read
/// then as rewritten, the path quoted in the link then alone (`PathHint::of`).
const HINT_COPIES: usize = 2;

/// Fixed (format): the quotes around a basic string of TOML, one at each end.
const STRING_QUOTES: usize = 2;

/// A path hint a save brought up to date: written in the copy the save writes, and taken by the
/// open document at the boundary while its link is the same.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct PathHint {
    /// The object.
    pub(crate) id: StableId,
    /// The document its link names: the open document takes the hint only while its link still
    /// names it.
    document: DocumentKey,
    /// One text for the whole hint: `link = ` and the value of the link as the copy had it
    /// (`old`), the value written (`new`), then the path (from `path` on).
    text: String,
    old: (u32, u32),
    new: (u32, u32),
    /// The path, quoted, in the value written.
    quoted: (u32, u32),
    path: u32,
}

impl PathHint {
    /// The hint of the object `id`, whose link to `document` has the value `link`, with `path`
    /// as its key `path`: that key's value replaced, or the key added after the last; its other
    /// keys (the document, a time offset, a time scale, a key the code does not know) as they
    /// are, read by the reader of TOML, never searched as text. `None` for a value the reader
    /// does not read as an inline table.
    fn of(id: StableId, document: DocumentKey, link: &str, path: &str) -> Option<Self> {
        let mut text = String::with_capacity(
            READ_KEY.len()
                + HINT_COPIES * (link.len() + path.len())
                + PATH_KEY_ADDED.len()
                + STRING_QUOTES,
        );
        text.push_str(READ_KEY);
        text.push_str(link);
        let old = (READ_KEY.len(), text.len());
        let mut values = ValueTree::default();
        if Driver::default()
            .run(&text, 0, DriveMode::Full, &mut values)
            .is_some()
        {
            return None;
        }
        let table = values.find(ROOT, LINK_KEY)?;
        let (from, to, before) = match values.find(table, INSTANCE_PATH_KEY) {
            Some(found) => {
                let node = values.node(found)?;
                (node.value_start as usize, node.value_end as usize, "")
            }
            None => {
                let last = values.children(table).last()?;
                let end = values.node(last)?.value_end as usize;
                (end, end, PATH_KEY_ADDED)
            }
        };
        // Both pieces kept lie in the text, on characters.
        text.get(old.0..from)?;
        text.get(to..old.1)?;
        let start = text.len();
        text.extend_from_within(old.0..from);
        text.push_str(before);
        let quoted_start = text.len() - start;
        write_text(path, false, &mut text);
        let quoted = (to_u32(quoted_start), to_u32(text.len() - start));
        text.extend_from_within(to..old.1);
        let new = (to_u32(start), to_u32(text.len()));
        let path_at = to_u32(text.len());
        text.push_str(path);
        Some(Self {
            id,
            document,
            text,
            old: (to_u32(old.0), to_u32(old.1)),
            new,
            quoted,
            path: path_at,
        })
    }

    fn part(&self, (start, end): (u32, u32)) -> &str {
        self.text
            .get(start as usize..end as usize)
            .unwrap_or_default()
    }

    fn path(&self) -> &str {
        self.text.get(self.path as usize..).unwrap_or_default()
    }
}

/// Where the instance link of `slot` lies in the syntax of `document`: its object there, and its
/// entry; `None` without such a link.
fn link_entry(document: &Document, slot: ObjectSlot) -> Option<(usize, usize)> {
    let record = document.record(slot)?;
    let node = document.aux_of(record)?.syntax as usize;
    let syntax = &document.syntax;
    let object = syntax
        .objects()
        .get(node)
        .filter(|object| object.instance_of().is_some())?;
    let keys = syntax.tables(object).first()?;
    let at = (keys.entries.0..keys.entries.1).find(|&at| {
        syntax
            .entries
            .get(at as usize)
            .is_some_and(|entry| syntax.key(entry) == INSTANCE_KEY)
    })?;
    Some((node, at as usize))
}

/// Writes the value of `hint` as the value of the instance link at `(node, at)` of `document`,
/// without changing the revision of the object: a hint is no edit. The old value is dead room of
/// the text of the syntax, counted in bytes, and given back by its compaction.
fn write_link(document: &mut Document, (node, at): (usize, usize), hint: &PathHint) {
    let syntax = &mut document.syntax;
    let start = to_u32(syntax.text.len());
    syntax.text.push_str(hint.part(hint.new));
    let value = Span32 {
        start,
        end: to_u32(syntax.text.len()),
    };
    let quoted = Span32 {
        start: start + hint.quoted.0,
        end: start + hint.quoted.1,
    };
    let path = syntax.decoded_of(quoted, hint.path());
    if let Some(entry) = syntax.entries.get_mut(at) {
        let old = core::mem::replace(&mut entry.value, value);
        document.waste.syntax_text += old.end.saturating_sub(old.start) as usize;
    }
    if let Some(object) = syntax.objects.get_mut(node) {
        object.instance_path = path;
    }
}

/// Writes, in `document`, the path `index` finds for each instance link whose hint names
/// another file, or none (two forms of one accented name are one file); a link to a document the
/// index does not hold keeps its hint, and a read-only object (a duplicate of an identity) is
/// left as read. Each hint written goes to `refreshed` (emptied first): only those written. The
/// count of links brought up to date.
pub(crate) fn refresh_path_hints(
    document: &mut Document,
    index: &DocumentIndex,
    refreshed: &mut Vec<PathHint>,
) -> u32 {
    refreshed.clear();
    // The place of each hint in `document`, beside it: found once, by the object.
    let mut places = Vec::new();
    // Each file and its identity, built only when a hint names another file than the first of
    // its identity (a duplicate of the same identity is current too, and so is another form of
    // the same accented name).
    let mut files: Option<FastSet<(StableId, Cow<'_, str>)>> = None;
    for slot in document.slots() {
        if document.is_read_only(slot) {
            continue;
        }
        let (Some(link), Some(id)) = (document.instance_of(slot), document.id(slot)) else {
            continue;
        };
        let Some(found) = index.path_of(link.document) else {
            continue;
        };
        let current = link.hint.is_some_and(|hint| {
            hint == found
                || files
                    .get_or_insert_with(|| {
                        index
                            .entries()
                            .map(|(key, path)| (key.0, composed(path)))
                            .collect()
                    })
                    .contains(&(link.document.0, composed(hint)))
        });
        if current {
            continue;
        }
        let Some(place) = link_entry(document, slot) else {
            continue;
        };
        let (node, at) = place;
        let syntax = &document.syntax;
        let Some(hint) = syntax
            .entries
            .get(at)
            .and_then(|entry| PathHint::of(id, link.document, syntax.value(entry), found))
        else {
            continue;
        };
        refreshed.push(hint);
        places.push((node, at));
    }
    for (hint, &place) in refreshed.iter().zip(&places) {
        write_link(document, place, hint);
    }
    u32::try_from(refreshed.len()).unwrap_or(u32::MAX)
}

/// Writes in `document`, the open one, the path hints `refreshed` gives, by identity, as the job
/// wrote them: an object gone, without an instance link any more, linked to another document,
/// or whose link changed since the copy, is passed over. The dead room the old values leave is
/// given back once it passes the factor of compaction.
pub(crate) fn apply_path_hints(document: &mut Document, refreshed: &[PathHint]) {
    let mut written = false;
    for hint in refreshed {
        let Some(slot) = document.find(hint.id) else {
            continue;
        };
        let same_link = document
            .instance_of(slot)
            .is_some_and(|link| link.document == hint.document);
        let Some(place) = link_entry(document, slot).filter(|&(_, at)| {
            same_link
                && document
                    .syntax
                    .entries
                    .get(at)
                    .is_some_and(|entry| document.syntax.value(entry) == hint.part(hint.old))
        }) else {
            continue;
        };
        write_link(document, place, hint);
        written = true;
    }
    if written {
        document.compact_if_wasteful();
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;

    use super::*;
    use crate::document::things;
    use crate::document::{DocumentLimits, DocumentRead};
    use crate::format::{ReadReport, RecordReader};
    use crate::migrate::MigrationRegistry;

    /// An object linked to another document by its path.
    const LINKED: &str = "format = \"t3dd.scene.v1\"\nid = \"0aa0aa0aa0aa0aa0-0000000000000002\"\n\n\
        [[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\
        instance_of = { document = \"0bb0bb0bb0bb0bb0-0000000000000001\", path = \
        \"scenes/m000/b.scene.toml\" }\n";

    fn opened(text: &str) -> Outcome<Document> {
        let types = things()?;
        let migrations = MigrationRegistry::new();
        let context = DocumentRead {
            types: &types,
            migrations: &migrations,
            limits: DocumentLimits::default(),
        };
        let mut document = Document::new();
        document.read(
            text,
            &context,
            &mut RecordReader::new(),
            &mut ReadReport::new(),
        )?;
        Ok(document)
    }

    /// A hint whose accents have another form than the name of the file still names it: a save
    /// on another system rewrites nothing.
    #[test]
    fn a_hint_of_another_form_of_its_accents_stays() -> Outcome {
        let key = DocumentKey(StableId::parse("0bb0bb0bb0bb0bb0-0000000000000001")?);
        let mut document = opened(LINKED)?;
        let (mut index, mut hints) = (DocumentIndex::new(), Vec::new());
        index.add("caf\u{e9}.scene.toml", key);
        assert_eq!(refresh_path_hints(&mut document, &index, &mut hints), 1);
        index.clear();
        index.add("cafe\u{301}.scene.toml", key);
        assert_eq!(refresh_path_hints(&mut document, &index, &mut hints), 0);
        Ok(())
    }

    /// The document a link names moved again and again: the open document takes each new path,
    /// and the text of its syntax stays bounded, the old values given back by its compaction.
    #[test]
    fn repeated_moves_keep_the_text_of_the_syntax_bounded() -> Outcome {
        let mut document = opened(LINKED)?;
        let mut copy = opened(LINKED)?;
        let first = document.syntax.text.len();
        let key = DocumentKey(StableId::parse("0bb0bb0bb0bb0bb0-0000000000000001")?);
        let mut hints = Vec::new();
        for rank in 1..=64 {
            let mut index = DocumentIndex::new();
            index.add(&format!("scenes/m{rank:03}/b.scene.toml"), key);
            assert_eq!(refresh_path_hints(&mut copy, &index, &mut hints), 1);
            apply_path_hints(&mut document, &hints);
        }
        let link = document.instance_of(document.slots().next().ok_or("the object")?);
        assert_eq!(
            link.and_then(|link| link.hint),
            Some("scenes/m064/b.scene.toml")
        );
        let bound = first.saturating_mul(document.compact_dead_factor as usize);
        assert!(
            document.syntax.text.len() <= bound,
            "{} bytes for {first} at first",
            document.syntax.text.len()
        );
        Ok(())
    }
}

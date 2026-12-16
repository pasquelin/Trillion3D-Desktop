//! The path hints of the links of a document, brought up to date by a save (docs/design/scene.md
//! §3.10, §3.13, amendment 21 point 10): a link whose path hint no longer names the file the
//! index of the documents finds for its identity is written with the path found, its other keys
//! (variant, time offset, time scale) as they are. Done on the owned copy a save writes, so a
//! clean document still writes nothing. A hint is no edit: the revision of the object stays, so
//! that `scene.save.migrate = touched` still writes its migrated blocks as their file had them;
//! the save says the objects whose hint changed, which makes their shards dirty, and the open
//! document takes the same hints at the boundary (`SavedState::record`).

use t3dd_base::StableId;
use t3dd_collections::FastMap;

use crate::document::Document;
use crate::index::{DocumentIndex, DocumentResolver};

/// Writes, in `document`, the path `index` finds for each instance link whose hint names
/// another file, or none; a link to a document the index does not hold keeps its hint, and a
/// read-only object (a duplicate of an identity) is left as read. Each object brought up to
/// date and its new hint go to `refreshed` (emptied first). The count of links brought up to
/// date.
pub(crate) fn refresh_path_hints(
    document: &mut Document,
    index: &DocumentIndex,
    refreshed: &mut Vec<(StableId, Box<str>)>,
) -> u32 {
    refreshed.clear();
    // The identity of each path, built only when a hint names another file than the first of
    // its identity (a duplicate of the same identity is current too).
    let mut key_of_path: Option<FastMap<&str, StableId>> = None;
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
                || key_of_path
                    .get_or_insert_with(|| {
                        index.entries().map(|(key, path)| (path, key.0)).collect()
                    })
                    .get(hint)
                    == Some(&link.document.0)
        });
        if !current {
            refreshed.push((id, found.into()));
        }
    }
    apply_path_hints(document, refreshed);
    u32::try_from(refreshed.len()).unwrap_or(u32::MAX)
}

/// Writes in `document` the path hints `refreshed` gives, by identity: an object gone, or
/// without an instance link any more, is passed over.
pub(crate) fn apply_path_hints(document: &mut Document, refreshed: &[(StableId, Box<str>)]) {
    for (id, path) in refreshed {
        if let Some(slot) = document.find(*id) {
            document.set_instance_path(slot, path);
        }
    }
}

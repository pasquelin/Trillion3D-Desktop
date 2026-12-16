//! The path hints of the links of a document, brought up to date by a save (docs/design/scene.md
//! §3.10, §3.13, amendment 21 point 10): a link whose path hint no longer names the file the
//! index of the documents finds for its identity is written with the path found. Done on the
//! owned copy a save writes, so a clean document still writes nothing; the object so changed
//! carries the revision of the copy, which makes its shard dirty.

use t3dd_base::StableId;
use t3dd_collections::FastMap;

use crate::document::{
    Document, DocumentError, DocumentKey, InstanceLink, KeysReplaced, ObjectSlot,
};
use crate::index::DocumentIndex;

/// A link to bring up to date: its object, the document it names, its variant, the path found.
type StaleLink = (ObjectSlot, DocumentKey, Option<String>, String);

/// Writes, in `document`, the path `index` finds for each instance link whose hint names
/// another file, or none; a link to a document the index does not hold keeps its hint. The
/// count of links brought up to date.
pub fn refresh_path_hints(
    document: &mut Document,
    index: &DocumentIndex,
) -> Result<u32, DocumentError> {
    let mut first_path: FastMap<StableId, &str> = FastMap::default();
    let mut key_of_path: FastMap<&str, StableId> = FastMap::default();
    for (key, path) in index.entries() {
        first_path.entry(key.0).or_insert(path);
        key_of_path.insert(path, key.0);
    }
    let stale: Vec<StaleLink> = document
        .slots()
        .filter_map(|slot| {
            let link = document.instance_of(slot)?;
            let found = *first_path.get(&link.document.0)?;
            let current = link
                .hint
                .is_some_and(|hint| key_of_path.get(hint) == Some(&link.document.0));
            (!current).then(|| {
                (
                    slot,
                    link.document,
                    document.variant(slot).map(str::to_owned),
                    found.to_owned(),
                )
            })
        })
        .collect();
    let mut replaced = KeysReplaced::default();
    for (slot, key, variant, path) in &stale {
        let link = InstanceLink {
            document: *key,
            hint: Some(path),
        };
        document.set_instance(*slot, Some(link), variant.as_deref(), &mut replaced)?;
    }
    Ok(u32::try_from(stale.len()).unwrap_or(u32::MAX))
}

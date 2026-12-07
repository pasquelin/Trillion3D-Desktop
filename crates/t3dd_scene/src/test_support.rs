//! What the tests of this crate share, and nothing the crate ships
//! (docs/regles/07-conventions-rust.md, the section on the test aids): a text read into a tree
//! by syntax and, with the engine, the documents a composition reads, the rule of the final
//! identity, and the files of a project in memory as the index of the documents reads them.

#[cfg(feature = "engine")]
use crate::compose::CompositionSources;
#[cfg(feature = "engine")]
use crate::document::{Document, DocumentKey};
use crate::format::SceneError;
use crate::format::syntax::{SourceTree, read_source_tree};
#[cfg(feature = "engine")]
use crate::index::DocumentFiles;
#[cfg(feature = "engine")]
use t3dd_base::StableId;

/// Reads `text` into a tree, by syntax.
pub fn tree_of(text: &str) -> Result<SourceTree, SceneError> {
    let mut tree = SourceTree::new();
    read_source_tree(text, &mut tree)?;
    Ok(tree)
}

/// The documents of a test, open, as a composition reads them.
#[cfg(feature = "engine")]
pub struct Shelf(pub Vec<Document>);

#[cfg(feature = "engine")]
impl CompositionSources for Shelf {
    fn document(&self, key: DocumentKey) -> Option<&Document> {
        self.0.iter().find(|document| document.key() == Some(key))
    }
}

/// The final identity of the object `id` seen through `chain`: the rule of the composition,
/// for the tests that check it from outside the crate.
#[cfg(feature = "engine")]
pub fn final_id(chain: &[StableId], id: StableId) -> StableId {
    crate::compose::final_id(chain, id)
}

/// The files of a project, in memory: a path and its text.
#[cfg(feature = "engine")]
pub struct MemoryFiles(Vec<(String, String)>);

#[cfg(feature = "engine")]
impl MemoryFiles {
    /// The files `files`: each a path and its text.
    pub fn new(files: &[(&str, &str)]) -> Self {
        Self(
            files
                .iter()
                .map(|&(path, text)| (path.to_owned(), text.to_owned()))
                .collect(),
        )
    }

    /// The text of the file `path`.
    pub fn text(&self, path: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(name, _)| name == path)
            .map(|(_, text)| text.as_str())
    }
}

#[cfg(feature = "engine")]
impl DocumentFiles for MemoryFiles {
    fn list(&mut self, root: &str, found: &mut dyn FnMut(&str)) {
        for (path, _) in &self.0 {
            if path
                .strip_prefix(root)
                .is_some_and(|rest| rest.starts_with('/'))
            {
                found(path);
            }
        }
    }

    fn read_head(&mut self, path: &str, out: &mut String) -> bool {
        out.clear();
        match self.text(path) {
            Some(text) => {
                out.push_str(text);
                true
            }
            None => false,
        }
    }
}

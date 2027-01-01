//! What the tests of this crate share, and nothing the crate ships
//! (docs/regles/07-conventions-rust.md, the section on the test aids): a text read into a tree
//! by syntax and, with the engine, a document read within the bounds of the declared defaults,
//! the documents a composition reads and the files of a project in memory as the index of the
//! documents reads them.

#[cfg(feature = "engine")]
use t3dd_ecs::FrozenTypes;

#[cfg(feature = "engine")]
use crate::compose::CompositionSources;
#[cfg(feature = "engine")]
use crate::document::{Document, DocumentKey, DocumentLimits, DocumentRead};
use crate::format::SceneError;
#[cfg(feature = "engine")]
use crate::format::syntax::{DocumentFormat, SceneText};
use crate::format::syntax::{SourceTree, read_source_tree};
#[cfg(feature = "engine")]
use crate::format::{ReadReport, RecordReader};
#[cfg(feature = "engine")]
use crate::index::{DocumentFiles, DocumentTexts};
#[cfg(feature = "engine")]
use crate::migrate::MigrationRegistry;

/// Reads `text` into a tree, by syntax.
pub fn tree_of(text: &str) -> Result<SourceTree, SceneError> {
    let mut tree = SourceTree::new();
    read_source_tree(text, &mut tree)?;
    Ok(tree)
}

/// What a document of `types` is read with: the steps of `migrations`, the bounds of the
/// declared defaults.
#[cfg(feature = "engine")]
pub fn read_context<'c>(
    types: &'c FrozenTypes,
    migrations: &'c MigrationRegistry,
) -> DocumentRead<'c> {
    DocumentRead {
        types,
        migrations,
        limits: DocumentLimits::default(),
    }
}

/// Reads `text` into `document` (emptied first) with `types` and the steps of `migrations`;
/// what the reading met goes to `report`.
#[cfg(feature = "engine")]
pub fn read_document(
    document: &mut Document,
    text: &str,
    types: &FrozenTypes,
    migrations: &MigrationRegistry,
    report: &mut ReadReport,
) -> Result<DocumentFormat, SceneError> {
    let context = read_context(types, migrations);
    document.read(text, &context, &mut RecordReader::new(), report)
}

/// Opens `text` as a document of its own, with `types` and the steps of `migrations`: the
/// document and what its reading met.
#[cfg(feature = "engine")]
pub fn open_document(
    text: &str,
    types: &FrozenTypes,
    migrations: &MigrationRegistry,
) -> Result<(Document, ReadReport), SceneError> {
    let mut document = Document::new();
    let mut report = ReadReport::new();
    read_document(&mut document, text, types, migrations, &mut report)?;
    Ok((document, report))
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

#[cfg(feature = "engine")]
impl DocumentTexts for MemoryFiles {
    fn read_text(&mut self, path: &str, out: &mut SceneText) -> bool {
        *out = SceneText::from(self.text(path).unwrap_or_default().to_owned());
        self.text(path).is_some()
    }
}

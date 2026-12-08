//! The documents a projection reads, owned: the document projected first, then the sources of
//! its compositions and the documents it includes, each once. They travel with the projection
//! from the background to the track, never shared: a job owns its inputs (§3.12).

use t3dd_base::StableId;
use t3dd_collections::FastMap;

use crate::compose::CompositionSources;
use crate::document::{Document, DocumentKey};

/// The documents of one projection, found by their identity without a walk.
#[derive(Default)]
pub struct ProjectionSources {
    documents: Vec<Document>,
    by_key: FastMap<StableId, usize>,
}

impl ProjectionSources {
    /// The documents of a projection of `main`, without a source yet.
    pub fn new(main: Document) -> Self {
        let mut sources = Self::default();
        sources.push(main);
        sources
    }

    /// Adds `document`, a source or an inclusion; a document of an identity already held
    /// replaces nothing and is dropped.
    pub fn push(&mut self, document: Document) {
        let rank = self.documents.len();
        if let Some(key) = document.key()
            && self.by_key.contains_key(&key.0)
        {
            return;
        }
        if let Some(key) = document.key() {
            self.by_key.insert(key.0, rank);
        }
        self.documents.push(document);
    }

    /// The document projected.
    pub fn main(&self) -> Option<&Document> {
        self.documents.first()
    }

    /// The document projected, to change.
    pub fn main_mut(&mut self) -> Option<&mut Document> {
        self.documents.first_mut()
    }

    /// The count of documents.
    pub fn len(&self) -> usize {
        self.documents.len()
    }

    /// Whether it holds no document.
    pub fn is_empty(&self) -> bool {
        self.documents.is_empty()
    }
}

impl CompositionSources for ProjectionSources {
    fn document(&self, key: DocumentKey) -> Option<&Document> {
        self.by_key
            .get(&key.0)
            .and_then(|&rank| self.documents.get(rank))
    }
}

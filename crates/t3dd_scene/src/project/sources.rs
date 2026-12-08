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
        // An identity already held keeps its rank, below the one offered.
        if let Some(key) = document.key()
            && *self.by_key.entry(key.0).or_insert(rank) != rank
        {
            return;
        }
        self.documents.push(document);
    }

    /// Its documents, the one projected first.
    pub(crate) fn documents(&self) -> &[Document] {
        &self.documents
    }

    /// The document projected.
    pub fn main(&self) -> Option<&Document> {
        self.documents.first()
    }
}

impl CompositionSources for ProjectionSources {
    fn document(&self, key: DocumentKey) -> Option<&Document> {
        self.by_key
            .get(&key.0)
            .and_then(|&rank| self.documents.get(rank))
    }
}

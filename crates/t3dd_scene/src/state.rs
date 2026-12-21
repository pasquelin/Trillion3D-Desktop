//! The two states of the module: `SceneCatalog`, global, outside any world (the catalog of
//! open documents, the index of the project's documents, the running jobs), and
//! `EditedDocuments`, the private resource of each world (the documents edited there, their
//! histories and outboxes, the projection maps and the inbox of the track).
//!
//! Created empty by the lot scene-L0. The first lot that uses a state declares it here, and
//! each lot adds the fields whose type it writes (DEC-234).

use crate::compose::{CatalogLimits, DocumentCatalog};
use crate::settings::SettingOutOfRange;

/// The global state of the module, outside any world: lent to the node S2 of the service
/// batch of the main track only (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/006-editions-annulation-et-reglages-de-scene.md §3.15, §4): one writer, no other
/// reader. Its room is reserved when the module is switched on.
pub struct SceneCatalog {
    /// The open documents, the sources of the compositions included (lot scene-L3).
    pub documents: DocumentCatalog,
}

impl SceneCatalog {
    /// The state of a module switched on: its catalog of documents with the room `limits`
    /// reserve (`scene.documents.capacity`, `scene.documents.limit`).
    ///
    /// # Errors
    ///
    /// A bound out of the range of its setting (`setting.out_of_range`).
    pub fn new(limits: CatalogLimits) -> Result<Self, SettingOutOfRange> {
        Ok(Self {
            documents: DocumentCatalog::new(limits)?,
        })
    }
}

//! The two states of the module: `SceneCatalog`, global, outside any world (the catalog of
//! open documents, the index of the project's documents, the running jobs), and
//! `EditedDocuments`, the private resource of each world (the documents edited there, their
//! histories and outboxes, the projection maps and the inbox of the track).
//!
//! Created empty by the lot scene-L0. The first lot that uses a state declares it here, and
//! each lot adds the fields whose type it writes (DEC-234).

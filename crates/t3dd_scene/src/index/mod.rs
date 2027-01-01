//! The index of the documents of the project.
//!
//! Written by the lot scene-L2 (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md §3.10, §3.13, §3.21).
//!
//! A link to another document (`instance_of`, `[[include]]`, a field linking to an object of
//! another document) carries the identity of the document and a path, which is only a hint.
//! The index maps each identity to the path of its file: built from the header of each scene
//! file under the roots of the project (`scene.index.roots`), without reading the objects,
//! by a service task. When it does not know an identity, the hint is tried, and the header of
//! that file must carry the identity. Renaming or moving a file breaks no link and leaves no
//! redirection; two files of the same identity, and two paths that differ only by case, are
//! said. The scene never touches a file itself: the files come through `DocumentFiles`, which
//! the host gives (the storage interface of the project); the asset registry of a later work
//! package answers in its place through `DocumentResolver`.

mod resolve;

pub use resolve::{
    DocumentFiles, DocumentIndex, DocumentNotFound, DocumentResolver, DocumentTexts, IndexReport,
    codes, header_key, is_document_path,
};
pub(crate) use resolve::{SINGLE_FILE_END, composed};

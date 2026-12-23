//! A reference to an object (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md §3.8), as the commands and the clients give
//! it: its stable identity, its readable path in a document, or the handle of its entity for
//! the time of the process. Each has a text form; the three never overlap.

use t3dd_base::{BaseError, RAW_HANDLE_TEXT_BYTES, STABLE_ID_TEXT_BYTES, StableId};
use t3dd_ecs::EntityHandle;

use crate::document::DocumentKey;
use crate::identity::path::path_segments;

/// The form named by `base.text_invalid` when a reference cannot be read.
const REFERENCE_FORM: &str =
    "a reference to an object: `<16 hex>-<16 hex>`, a path `/<name>/…`, or a handle `<n>v<g>`";

/// A reference to an object.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ObjectRef {
    /// Its stable identity: `1f2c4a1b7e3d5f60-000000000000002a`.
    Stable(StableId),
    /// Its readable path from the root of a document: `/Level/Props/Crate`. The document is
    /// given apart (the argument `document`); `None` names the one document open for edition
    /// on the track of the call.
    Path {
        /// The document the path starts in.
        document: Option<DocumentKey>,
        /// The path, as written, its escapes kept.
        path: String,
    },
    /// The handle of its entity in a world, valid for the time of the process: `17v3`.
    Handle(EntityHandle),
}

impl ObjectRef {
    /// Reads a reference from its text: a path when it starts with `/`, an identity when it
    /// has the form of one, a handle otherwise. A path is checked, not resolved.
    pub fn parse(text: &str) -> Result<Self, BaseError> {
        let invalid = BaseError::TextInvalid {
            expected: REFERENCE_FORM,
        };
        if text.starts_with('/') {
            path_segments(text)?;
            return Ok(Self::Path {
                document: None,
                path: text.to_owned(),
            });
        }
        if text.len() == STABLE_ID_TEXT_BYTES {
            return StableId::parse(text).map(Self::Stable).map_err(|_| invalid);
        }
        EntityHandle::parse(text)
            .map(Self::Handle)
            .map_err(|_| invalid)
    }

    /// Writes the text form: what `parse` reads back (the document of a path is given
    /// apart).
    pub fn write_text(&self, out: &mut String) {
        match self {
            Self::Stable(id) => {
                let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
                id.write_text(&mut text);
                out.push_str(core::str::from_utf8(&text).unwrap_or_default());
            }
            Self::Path { path, .. } => out.push_str(path),
            Self::Handle(handle) => {
                let mut text = [0_u8; RAW_HANDLE_TEXT_BYTES];
                let len = handle.write_text(&mut text);
                out.push_str(
                    text.get(..len)
                        .and_then(|bytes| core::str::from_utf8(bytes).ok())
                        .unwrap_or_default(),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_forms_read_back_from_their_text() -> Result<(), BaseError> {
        for text in [
            "1f2c4a1b7e3d5f60-000000000000002a",
            "/Level/Props/Crate",
            "/Level/A\\/B",
            "17v3",
        ] {
            let reference = ObjectRef::parse(text)?;
            let mut written = String::new();
            reference.write_text(&mut written);
            assert_eq!(written, text);
        }
        assert!(matches!(
            ObjectRef::parse("1f2c4a1b7e3d5f60-000000000000002a")?,
            ObjectRef::Stable(_)
        ));
        assert!(matches!(ObjectRef::parse("17v3")?, ObjectRef::Handle(_)));
        for wrong in [
            "",
            "Crate",
            "/",
            "17v0",
            "1F2C4A1B7E3D5F60-000000000000002A",
        ] {
            assert!(ObjectRef::parse(wrong).is_err(), "{wrong:?}");
        }
        Ok(())
    }
}

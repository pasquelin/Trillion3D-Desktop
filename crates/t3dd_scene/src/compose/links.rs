//! The links of a document to the others it needs (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md §3.10): its
//! inclusions and the sources of its instances. Found without walking its objects: only the
//! few objects the document holds keys of by syntax can be instances. A deferred object
//! (`load = "deferred"`), and everything under it, opens no source until it is projected
//! (§3.20).

use t3dd_base::StableId;

use crate::compose::keys::{deferred_here_or_above, includes, is_projected_occurrence};
use crate::document::{Document, DocumentKey};

/// What a link is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LinkKind {
    /// `[[include]]`: the objects of the other document belong to the same world, without
    /// transformation nor override.
    Include,
    /// `instance_of`: an object of this document is an instance of the other.
    Instance,
}

/// A link of a document to another.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Link<'d> {
    /// What it is.
    pub kind: LinkKind,
    /// The identity of the document linked to.
    pub document: DocumentKey,
    /// The path its file was last at: a hint only, the identity decides.
    pub hint: Option<&'d str>,
    /// The instance, for an instance.
    pub object: Option<StableId>,
}

/// Calls `each` with every link of `document`: its inclusions, in the order of its header,
/// then the sources of its instances that are not deferred. Walks the objects held by syntax,
/// never every object; an instance under a deferred object costs the walk up to its root.
pub fn each_link(document: &Document, each: &mut dyn FnMut(Link<'_>)) {
    for (key, hint) in includes(document.head()) {
        each(Link {
            kind: LinkKind::Include,
            document: key,
            hint,
            object: None,
        });
    }
    for slot in document.instances() {
        let Some(source) = document.instance_of(slot) else {
            continue;
        };
        if !is_projected_occurrence(document, slot) || deferred_here_or_above(document, slot) {
            continue;
        }
        each(Link {
            kind: LinkKind::Instance,
            document: source.document,
            hint: source.hint,
            object: document.id(slot),
        });
    }
}

//! The error codes of the domain `render`
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/008-surface-de-commande.md`
//! §9).

t3dd_base::error_codes! {
    /// No view has this identifier, or it is closed.
    pub UNKNOWN_VIEW = "render.unknown_view";
}

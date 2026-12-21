//! The error codes of the domain `render`
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/008-surface-de-commande.md`
//! §9).

t3dd_base::error_codes! {
    /// No view has this identifier, or it is closed.
    pub UNKNOWN_VIEW = "render.unknown_view";
    /// A pass of the scene found its records held by another: the image is given up, and the next
    /// one carries them.
    pub SCENE_NOT_THERE = "render.scene_not_there";
    /// The arrays of the scene grew past those the output was declared with: it shows the image
    /// before until its graph names the new ones.
    pub SCENE_REPLACED = "render.scene_replaced";
    /// The table of the meshes has no place left until the next point of service.
    pub MESH_TABLE_FULL = "render.mesh_table_full";
    /// Another name registered has the same fingerprint: choose another one.
    pub MESH_NAME_FINGERPRINT = "render.mesh_name_fingerprint";
}

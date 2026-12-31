//! The error codes of the domain `render`
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/008-surface-de-commande.md`
//! §9).

t3dd_base::error_codes! {
    list LIST;
    /// No view has this identifier, or it is closed.
    pub UNKNOWN_VIEW = "render.unknown_view";
    /// No output of a window has this identifier.
    pub UNKNOWN_OUTPUT = "render.unknown_output";
    /// The entity is not in the world the view shows, or has no placement.
    pub UNKNOWN_ENTITY = "render.unknown_entity";
    /// As many views are open as `render.views.max_per_image` allows.
    pub VIEWS_FULL = "render.views_full";
    /// A view larger than its output.
    pub VIEW_OVER_CAPACITY = "render.view_over_capacity";
    /// A projection no image can be made with, or a view of no pixel.
    pub VIEW_INVALID = "render.view_invalid";
    /// A part of the render this build does not have yet, named by the refusal.
    pub CAPABILITY_MISSING = "render.capability_missing";
    /// A section another module fills failed: the view is drawn without it.
    pub VIEW_SECTION_FAILED = "render.view_section_failed";
    /// No hook has this identifier.
    pub UNKNOWN_HOOK = "render.unknown_hook";
    /// The memory of the card has no room for the scene to grow.
    pub SCENE_OVER_BUDGET = "render.scene_over_budget";
    /// A pass of the scene found its records held by another: the image is given up, and the next
    /// one carries them.
    pub SCENE_NOT_THERE = "render.scene_not_there";
    /// The arrays of the scene grew past those the output was declared with: it shows the image
    /// before until its graph names the new ones.
    pub SCENE_REPLACED = "render.scene_replaced";
    /// The table of the meshes has no place left until the next point of service.
    pub MESH_TABLE_FULL = "render.mesh_table_full";
    /// The work that built this mesh was interrupted.
    pub MESH_BUILD_LOST = "render.mesh_build_lost";
    /// Another name registered has the same fingerprint: choose another one.
    pub MESH_NAME_FINGERPRINT = "render.mesh_name_fingerprint";
    /// The head of an image missed the scene while the card is not known to have its arrays yet: the
    /// output shows the image before, and the next head that reaches the scene sends them.
    pub SCENE_NOT_ARRIVED = "render.scene_not_arrived";
    /// The aids of a view take more room than `render.helpers.capacity`.
    pub HELPERS_FULL = "render.helpers_full";
    /// No command showed a batch of aids of this number in the view, or it left.
    pub UNKNOWN_HELPERS = "render.unknown_helpers";
    /// Aids no image can be drawn with.
    pub HELPERS_INVALID = "render.helpers_invalid";
    /// An image had no room for the aids that changed: its output shows the image before, and the
    /// next one sends them.
    pub HELPERS_NOT_ARRIVED = "render.helpers_not_arrived";
    /// No mesh of the scenes has this place or this name.
    pub UNKNOWN_MESH = "render.unknown_mesh";
    /// A name or a shape no mesh is registered with.
    pub MESH_INVALID = "render.mesh_invalid";
    /// An image reads the scene at this instant: ask again.
    pub SCENE_BUSY = "render.scene_busy";
    /// No device of this number is served.
    pub UNKNOWN_DEVICE = "render.unknown_device";
}

/// The number of `code` in the events of the module: its place in the list plus one, 0 for a code of
/// another list. A new code goes to the end of the list: no number published moves.
pub(crate) fn number_of(code: t3dd_base::ErrorCode) -> u64 {
    LIST.codes
        .iter()
        .position(|known| **known == code)
        .map_or(0, |rank| u64::from(t3dd_base::saturated_u32(rank)) + 1)
}

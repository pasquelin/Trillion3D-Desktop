//! What the culling of a view needs of the processor: the room of the list of the visible
//! meshlets, off the image, and the counts read later
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md`
//! §3.14, « La règle de la liste visible »). The culling itself is on the card
//! (`shaders/cull_instances.slang`, `shaders/cull_meshlets.slang`).

use crate::scene::model::SceneModel;

/// Fixed (format): the least room of the list of the visible meshlets.
pub const LEAST_VISIBLE: u32 = 1 << 10;
/// Fixed (format): the most meshlets a pixel of the visibility buffer can name: 32 bits, the
/// triangle in the lowest seven.
pub const MOST_VISIBLE: u32 = 1 << (u32::BITS - TRIANGLE_BITS);
/// Fixed (format): the bits of a triangle in its meshlet, in a pixel of the visibility buffer.
pub const TRIANGLE_BITS: u32 = 7;

/// The meshlets the list of a view must hold: those of every instance of the scene, within what a
/// pixel can name.
pub fn visible_capacity(scene: &SceneModel) -> u32 {
    let meshlets: u64 = scene
        .meshes()
        .iter()
        .map(|(_, entry)| u64::from(entry.users) * u64::from(entry.record.meshlet_count))
        .sum();
    t3dd_base::saturated_u32_of(meshlets).clamp(LEAST_VISIBLE, MOST_VISIBLE)
}

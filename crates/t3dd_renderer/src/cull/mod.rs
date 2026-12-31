//! What the culling of a view needs of the processor: the room of the list of the visible
//! meshlets, off the image, and the counts read later
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md`
//! §3.14, « La règle de la liste visible »). The culling itself is on the card
//! (`shaders/cull_instances.slang`, `shaders/cull_meshlets.slang`, `shaders/cull_fine.slang`), its
//! meshlets spread by [`meshlet_spread`].

pub mod meshlet_spread;

use crate::scene::model::SceneModel;

/// Fixed (format): the bits of the tests asked of the card (`TEST_CONE` and `TEST_SIZE` of
/// `shaders/cull_fine.slang`).
pub(crate) const TEST_CONE: u32 = 1 << 0;
pub(crate) const TEST_SIZE: u32 = 1 << 1;

/// The tests a meshlet takes after that of the volume of the view, `render.cull.*`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CullTests {
    /// `render.cull.backface_cone`: one that faces away as a whole is left out.
    pub backface_cone: bool,
    /// `render.cull.small_meshlets`: one over no centre of a pixel is left out.
    pub small_meshlets: bool,
}

impl CullTests {
    /// The same, as the card reads them.
    pub(crate) const fn word(self) -> u32 {
        (if self.backface_cone { TEST_CONE } else { 0 })
            | (if self.small_meshlets { TEST_SIZE } else { 0 })
    }
}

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
        .map(|(_, entry)| u64::from(entry.instances()) * u64::from(entry.record.meshlet_count))
        .sum();
    t3dd_base::saturated_u32_of(meshlets).clamp(LEAST_VISIBLE, MOST_VISIBLE)
}

/// What each view gets of the `total` meshlets the views of a world share, the views asking `asked`:
/// all it asks while they hold together; past `total`, the least ones keep all they ask and the
/// others are brought to one level. Off the image.
pub(crate) fn share_rooms(asked: &[u32], total: u32) -> Vec<u32> {
    let mut order: Vec<usize> = (0..asked.len()).collect();
    order.sort_unstable_by_key(|&rank| asked[rank]);
    let mut granted = vec![0; asked.len()];
    let mut left = total;
    for (rank, waiting) in order
        .into_iter()
        .zip((1..=t3dd_base::saturated_u32(asked.len())).rev())
    {
        granted[rank] = asked[rank].min(left / waiting);
        left -= granted[rank];
    }
    granted
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Views that hold together have what they ask; past the bound, a small one keeps all it asks, the
    /// large ones come down to one level, and nothing is left while one lacks. Faults to see failing:
    /// every view cut by the same share; the first one served whole.
    #[test]
    fn the_views_share_the_list_and_the_small_ones_keep_theirs() {
        assert_eq!(share_rooms(&[4_096, 1_024], 8_192), [4_096, 1_024]);
        assert_eq!(
            share_rooms(&[8_000, 1_000, 6_000], 9_000),
            [4_000, 1_000, 4_000]
        );
        assert_eq!(share_rooms(&[u32::MAX, u32::MAX], 10), [5, 5]);
        assert_eq!(share_rooms(&[], 10), [0; 0]);
        for total in [1, 7, 100, 12_345] {
            let granted = share_rooms(&[50, 9_000, 3, 4_000], total);
            assert_eq!(
                granted.iter().sum::<u32>(),
                total.min(13_053),
                "{granted:?}"
            );
        }
    }
}

//! What the passes of the views share: their names, their pipelines, the values an image writes for
//! them, and the few steps every recording makes
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md`
//! §3.8, §3.9).

use core::sync::atomic::{AtomicU32, Ordering};

use bytemuck::Pod;
use t3dd_base::{HasErrorCode, NameKey};
use t3dd_gpu::{BufferRange, PipelineId};
use t3dd_gpu_kernels::ScanPipelines;
use t3dd_render_graph::{BufferRead, PassContext, RecordFault, RenderGraphError, Stamp};

use crate::raster::groups::GROUPS;
use crate::shaders::generated::{CameraBlock, PlainLight};
use crate::view::switches::ViewSwitch;

/// Fixed (standard): the most groups on one axis of a dispatch, on every card.
pub(crate) const AXIS_GROUPS: u32 = 65_535;
/// Fixed (format): the words of the camera, and of the light.
pub(crate) const BLOCK_WORDS: usize = 16;
/// Fixed (format): the stamp of a pass whose commands follow its declaration alone.
pub(crate) const SAME_COMMANDS: Stamp = Stamp(0);

/// The stamp of a pass that records what an image brings, `due` or not: none twice alike, or none
/// new, so that what reads its output stays off with it.
pub(crate) const fn stamp_of(due: bool) -> Stamp {
    if due { Stamp::ALWAYS } else { SAME_COMMANDS }
}

/// The names of the passes and of the resources of the views.
pub(crate) mod names {
    use t3dd_base::NameKey;

    macro_rules! names {
        ($($name:ident = $text:literal;)+) => {
            $(pub(crate) const $name: NameKey = match NameKey::new($text) {
                Ok(name) => name,
                Err(_) => panic!("a name of the render follows the rule of the names"),
            };)+
        };
    }

    names! {
        SCENE_KEY = "render_scene";
        SCENE_ARRAY = "render_scene_array";
        STEP_RECORDS = "render_step_records";
        SCENE_UPLOAD_PASS = "render_scene_upload";
        SCENE_APPLY_PASS = "render_scene_apply";
        VIEWS = "render_view_constants";
        COUNTS = "render_cull_counts";
        INSTANCES = "render_visible_instances";
        MESHLETS = "render_visible_meshlets";
        DISPATCH = "render_meshlet_dispatch";
        HEADS = "render_group_heads";
        STARTS = "render_meshlet_starts";
        OWNERS = "render_meshlet_owners";
        SPINE = "render_meshlet_spine";
        UNSORTED = "render_unsorted_meshlets";
        SORT_DISPATCH = "render_sort_dispatch";
        DRAW_RECORDS = "render_draw_records";
        DRAWS = "render_meshlet_draws";
        VISIBILITY = "render_visibility";
        DEPTH = "render_depth";
        COLOR = "render_view_color";
        SETUP_PASS = "render_view_setup";
        CULL_INSTANCES_PASS = "render_cull_instances";
        SPREAD_PASS = "render_spread_meshlets";
        DISPATCH_PASS = "render_write_dispatch";
        CULL_MESHLETS_PASS = "render_cull_meshlets";
        GROUPS_PASS = "render_write_groups";
        SORT_PASS = "render_sort_groups";
        RASTER_PASS = "render_raster_instances";
        SHADE_PASS = "render_shade_plain";
        HELPER_ITEMS = "render_helper_items";
        HELPERS_SEND_PASS = "render_helpers_send";
        HELPERS_PASS = "render_helpers_draw";
        COUNTS_KEPT = "render_cull_counts_kept";
        READ_PASS = "render_read_counts";
    }
}

/// The pipelines of the views, made at the loading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewPipelines {
    /// `view_setup`.
    pub view_setup: PipelineId,
    /// `cull_instances`.
    pub cull_instances: PipelineId,
    /// The prefix sum of the meshlets of the entries, of the shared kernels.
    pub spread: ScanPipelines,
    /// `write_meshlet_dispatch`.
    pub write_meshlet_dispatch: PipelineId,
    /// `cull_meshlets`.
    pub cull_meshlets: PipelineId,
    /// `write_groups`.
    pub write_groups: PipelineId,
    /// `sort_groups`.
    pub sort_groups: PipelineId,
    /// The encoding of the draws, of the shared kernels.
    pub encode_draws: PipelineId,
    /// `raster_vertex` and `raster_fragment`, the depth reversed: one per group, in their order; one
    /// side, then two.
    pub raster: [PipelineId; GROUPS],
    /// `shade_plain`.
    pub shade_plain: PipelineId,
}

/// What a view reads at an image besides the scene: written in the head of the image, read by the
/// recording of its passes, which the order of the nodes puts after.
#[derive(Debug, Default)]
pub struct ViewValues {
    camera: [AtomicU32; BLOCK_WORDS],
    light: [AtomicU32; BLOCK_WORDS],
    /// Whether the view has an image to draw.
    pub(crate) switch: ViewSwitch,
}

impl ViewValues {
    /// Writes the values of the image to come: the camera and the light. Whether one changed.
    pub fn write(&self, camera: &CameraBlock, light: &PlainLight) -> bool {
        let camera = store(&self.camera, bytemuck::cast_ref(camera));
        let light = store(&self.light, bytemuck::cast_ref(light));
        camera || light
    }

    /// The camera, in words.
    pub(crate) fn camera(&self) -> [u32; BLOCK_WORDS] {
        load(&self.camera)
    }

    /// The light, in words.
    pub(crate) fn light(&self) -> [u32; BLOCK_WORDS] {
        load(&self.light)
    }
}

/// Writes `words` in `held`, and says whether one changed. Relaxed: the nodes of the image order the
/// writing and the readings.
fn store(held: &[AtomicU32; BLOCK_WORDS], words: &[u32; BLOCK_WORDS]) -> bool {
    held.iter().zip(words).fold(false, |changed, (held, word)| {
        (held.swap(*word, Ordering::Relaxed) != *word) | changed
    })
}

/// The words of `held`.
fn load(held: &[AtomicU32; BLOCK_WORDS]) -> [u32; BLOCK_WORDS] {
    core::array::from_fn(|word| held[word].load(Ordering::Relaxed))
}

/// What a refusal of the card is for the graph: the pass is skipped, counted, tried again.
pub(crate) fn fault(error: impl HasErrorCode) -> RecordFault {
    RecordFault { code: error.code() }
}

/// The groups, on a grid of two axes, that hold `groups` groups.
pub(crate) fn grid(groups: u32) -> [u32; t3dd_gpu::GROUP_AXES] {
    [
        groups.min(AXIS_GROUPS),
        groups.div_ceil(AXIS_GROUPS).max(1),
        1,
    ]
}

/// Writes `blocks`, of `WORDS` words each, one after the other in the upload ring for this image:
/// where a shader reads the first.
pub(crate) fn upload<const WORDS: usize>(
    ctx: &mut PassContext<'_>,
    blocks: impl ExactSizeIterator<Item = [u32; WORDS]>,
) -> Result<[u32; t3dd_math::PAIR_PARTS], RecordFault> {
    let block_bytes = WORDS * size_of::<u32>();
    let bytes = blocks.len() * block_bytes;
    let mut blocks = Some(blocks);
    let mut written = Ok(());
    let range = ctx
        .recorder()
        .upload(bytes, &mut |ring| {
            // Called once: the blocks are taken by the first call.
            for (rank, block) in blocks.take().into_iter().flatten().enumerate() {
                if written.is_ok() {
                    written = ring.write(rank * block_bytes, bytemuck::cast_slice(&block));
                }
            }
        })
        .map_err(fault)?;
    written.map_err(fault)?;
    let span = ctx.recorder().upload_span(&range).map_err(fault)?;
    Ok([span.index.0, span.offset])
}

/// Sets `pipeline` and pushes `block`.
pub(crate) fn begin<P: Pod>(
    ctx: &mut PassContext<'_>,
    pipeline: PipelineId,
    block: &P,
) -> Result<(), RecordFault> {
    ctx.set_pipeline(pipeline).map_err(fault)?;
    ctx.recorder()
        .push_data(bytemuck::bytes_of(block))
        .map_err(fault)
}

/// The range of the arguments `token` names.
pub(crate) fn arguments(
    ctx: &PassContext<'_>,
    token: BufferRead,
) -> Result<BufferRange, RecordFault> {
    ctx.range(token).ok_or(RecordFault {
        code: RenderGraphError::UnknownResource.code(),
    })
}

/// `name` for the view or the world of rank `rank` in its output. A rank whose text does not fit
/// gives the name of the first one, which the builder refuses as taken.
pub(crate) fn of_rank(name: NameKey, rank: u32) -> NameKey {
    if rank == 0 {
        return name;
    }
    NameKey::new(&format!("{}_{rank}", name.as_str())).unwrap_or(name)
}

/// The passes each view has, by the rank of the view.
const VIEW_PASSES: &[NameKey] = &[
    names::RASTER_PASS,
    names::SHADE_PASS,
    names::HELPERS_SEND_PASS,
    names::HELPERS_PASS,
];

/// The passes the views of a world share, by the rank of the world.
const WORLD_PASSES: &[NameKey] = &[
    names::SCENE_UPLOAD_PASS,
    names::SCENE_APPLY_PASS,
    names::SETUP_PASS,
    names::CULL_INSTANCES_PASS,
    names::SPREAD_PASS,
    names::DISPATCH_PASS,
    names::CULL_MESHLETS_PASS,
    names::GROUPS_PASS,
    names::SORT_PASS,
    names::READ_PASS,
];

/// The ranks of a view and of its world in its output: they name its passes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewRanks {
    pub(crate) view: u32,
    pub(crate) world: u32,
}

/// The rank `text` names after `name`, as [`of_rank`] writes it; `None` for another name.
fn rank_in(text: &str, name: NameKey) -> Option<u32> {
    match text.strip_prefix(name.as_str())? {
        "" => Some(0),
        rank => rank.strip_prefix('_')?.parse().ok(),
    }
}

impl ViewRanks {
    /// Whether the pass `text` of an image draws the view: one of its own, or one its world shares. A
    /// pass the render did not declare is of the whole image, so of every view.
    pub(crate) fn names(self, text: &str) -> bool {
        let rank = |names: &[NameKey]| names.iter().find_map(|name| rank_in(text, *name));
        match (rank(VIEW_PASSES), rank(WORLD_PASSES)) {
            (Some(view), _) => view == self.view,
            (None, Some(world)) => world == self.world,
            (None, None) => true,
        }
    }

    /// The pass no image of the view goes without.
    pub(crate) fn main_pass(self) -> NameKey {
        of_rank(names::RASTER_PASS, self.view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A view has its own passes and those of its world, never those of another. Faults to see failing:
    /// the rank of the view read on a pass of the world; the tenth view taken for the first.
    #[test]
    fn a_view_knows_its_passes() {
        let ranks = ViewRanks { view: 1, world: 0 };
        for (text, is_its) in [
            ("render_raster_instances_1", true),
            ("render_raster_instances", false),
            ("render_raster_instances_10", false),
            ("render_view_setup", true),
            ("render_view_setup_1", false),
            ("a_pass_of_another_module", true),
        ] {
            assert_eq!(ranks.names(text), is_its, "{text}");
        }
        assert_eq!(ranks.main_pass().as_str(), "render_raster_instances_1");
    }

    /// A grid holds every group asked, no axis past the bound of the cards. Fault to see failing:
    /// the second axis rounded down.
    #[test]
    fn a_grid_holds_every_group() {
        for groups in [1, 64, AXIS_GROUPS, AXIS_GROUPS + 1, 1 << 20] {
            let [width, height, depth] = grid(groups);
            assert!(width <= AXIS_GROUPS && height <= AXIS_GROUPS && depth == 1);
            assert!(u64::from(width) * u64::from(height) >= u64::from(groups));
        }
    }

    /// Two views of one output never share a name. Fault to see failing: the rank left out.
    #[test]
    fn each_view_has_names_of_its_own() {
        assert_eq!(of_rank(names::DEPTH, 0), names::DEPTH);
        assert_ne!(of_rank(names::DEPTH, 1), names::DEPTH);
        assert_ne!(of_rank(names::DEPTH, 1), of_rank(names::DEPTH, 2));
        // The longest name still takes a rank of three digits.
        assert_ne!(of_rank(names::INSTANCES, 255), names::INSTANCES);
    }

    /// The values an image writes are those its passes read, and the same ones written again change
    /// nothing. Faults to see failing: the light written over the camera; a change of the light
    /// alone not said.
    #[test]
    fn the_values_of_an_image_are_read_back() {
        let camera = CameraBlock {
            near_m: 0.05,
            layers: 3,
            ..CameraBlock::default()
        };
        let light = PlainLight {
            exposure: 2.0,
            ..PlainLight::default()
        };
        let values = ViewValues::default();
        assert!(values.write(&camera, &light));
        assert_eq!(bytemuck::cast::<_, CameraBlock>(values.camera()), camera);
        assert_eq!(bytemuck::cast::<_, PlainLight>(values.light()), light);
        assert!(!values.write(&camera, &light));
        assert!(values.write(&camera, &PlainLight::default()));
    }
}

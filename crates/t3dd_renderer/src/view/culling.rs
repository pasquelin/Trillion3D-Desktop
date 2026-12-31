//! The elimination of the views an output shows of one world: one pass of each kind for all of
//! them, their lists one after the other in the same buffers
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md`
//! §3.8, §3.9). The processor records the same few commands whatever the scene and whatever the
//! views: the card says how much there is.
//!
//! The section of the scene comes before, in the same contribution, and gives `scene`: the table of
//! the scene stands for all the buffers it names, so that its writing and its readings are ordered.
//!
//! Only `view_setup` reads a camera (§3.17): it records at each image that a view has to draw, and
//! is off with everything that follows it when none has. The other passes say the stamp of what
//! they depend on, so that the graph sends their kept tape again.

use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use t3dd_base::{NameKey, saturated_u32, saturated_u64};
use t3dd_gpu::PipelineId;
use t3dd_gpu_kernels::{CompactPlan, KernelError};
use t3dd_render_graph::{
    BufferRead, BufferReadWrite, BufferWrite, CurrentTextures, DeclaredBuffer, DeclaredBufferDesc,
    ImageFacts, PassContext, PassRecord, PassSetBuilder, ReadStage, RecordFault, Stamp,
};

use super::passes::{BLOCK_WORDS, ViewPipelines, begin, grid, names, of_rank, stamp_of, upload};
use super::sections::ViewShape;
use crate::cull::CullTests;
use crate::cull::meshlet_spread::{ENTRY_BYTES, SpreadLists, declare_meshlets, spread_plan};
use crate::raster::groups::{
    GROUP_COUNT, SortedLists, VIEW_GROUPS_BYTES, declare_groups, draws_bytes, heads_bytes,
    records_bytes,
};
use crate::scene::intake::ImagesMade;
use crate::scene::model::WORD_BYTES;
use crate::shaders::generated::{CameraBlock, CullCounts, CullInstancesPush, ViewSetupPush};

/// Fixed (format): the slots a group of `cull_instances` tests.
pub(crate) const SLOTS_PER_GROUP: u32 = 64;
/// Fixed (format): the bytes of the constants of a view, its tail included.
const VIEW_BYTES: u64 = 240;
/// Fixed (format): the bytes of a visible instance.
pub(crate) const VISIBLE_INSTANCE_BYTES: u64 = 48;
/// Fixed (format): the bytes of a visible meshlet.
pub(crate) const VISIBLE_MESHLET_BYTES: u64 = 8;
/// Fixed (format): the bytes of the arguments of an indirect dispatch.
const DISPATCH_BYTES: u64 = 12;

/// What the elimination of the views of one world is declared with. Another one asks a new
/// contribution, off the image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CullShape {
    /// The rank of the world among those its output shows: each has passes of its own.
    pub world: u32,
    /// The slots of the scene: the room each view has in the list of the visible instances.
    pub slots: u32,
    /// `render.meshlet.max_triangles`.
    pub max_triangles: u32,
    /// The tests of a meshlet after that of the volume.
    pub tests: CullTests,
}

/// The part of a view in the list of the visible meshlets its world shares: the views have parts of
/// different sizes, one after the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MeshletPart {
    /// Its first place.
    pub first: u32,
    /// The meshlets it has room for.
    pub room: u32,
}

/// Fixed (format): the words `view_setup` reads of a view: its camera, then its [`MeshletPart`]
/// (`INPUT_WORDS` of `shaders/view_setup.slang`).
pub(crate) const INPUT_WORDS: usize = BLOCK_WORDS + size_of::<MeshletPart>() / size_of::<u32>();

/// What `view_setup` reads of a view: `camera`, then `part`.
fn input_of(camera: &[u32; BLOCK_WORDS], part: MeshletPart) -> [u32; INPUT_WORDS] {
    let mut words = [0; INPUT_WORDS];
    let from = camera.iter().chain([&part.room, &part.first]);
    for (word, from) in words.iter_mut().zip(from) {
        *word = *from;
    }
    words
}

/// Fixed (format): the most meshlets the views of a world share: the shaders count the words of their
/// list in 32 bits, two per meshlet.
const MOST_SHARED: u32 = 1 << 31;

/// The visible meshlets the views of a world share on a card whose largest buffer holds
/// `largest_bytes`: `given`, `render.cull.visible_capacity_total`, never past what the card holds.
pub(crate) fn shared_room(given: Option<u32>, largest_bytes: u64) -> u32 {
    t3dd_base::saturated_u32_of(largest_bytes / VISIBLE_MESHLET_BYTES)
        .min(MOST_SHARED)
        .min(given.unwrap_or(MOST_SHARED))
}

/// Fixed (format): the hundredth of the memory of the card the state of the views holds in, by the
/// rule of `render.views.max_per_image`.
const BUDGET_PART: u64 = 100;

/// Fixed (format): the most places of the visible instances of the views of a world: an entry names one
/// under the bits of its group (`PLACE_BITS` of `shaders/view.slang`).
pub(crate) const MOST_PLACES: u32 = 1 << 30;

/// Fixed (structure): the lists of its visible meshlets a view takes: as the elimination leaves them,
/// then by groups.
const LISTS_OF_MESHLETS: u64 = 2;

/// The most views whose state holds in a hundredth of `budget_bytes`, each with room for `slots`
/// instances: those there are, `open`, each with the room it asks in the list of the visible
/// meshlets, then as many as there may be with that of the common setting, `visible_meshlets`. At
/// least one.
pub fn most_views(
    budget_bytes: u64,
    (slots, visible_meshlets): (u32, u32),
    open: impl Iterator<Item = u32>,
) -> u32 {
    let state = |meshlets: u32| {
        VIEW_BYTES
            + saturated_u64(size_of::<CullCounts>())
            + VIEW_GROUPS_BYTES
            + u64::from(slots) * (VISIBLE_INSTANCE_BYTES + ENTRY_BYTES)
            + u64::from(meshlets) * VISIBLE_MESHLET_BYTES * LISTS_OF_MESHLETS
    };
    let mut left = budget_bytes / BUDGET_PART;
    let mut views: u64 = 0;
    for meshlets in open {
        left = left.saturating_sub(state(meshlets));
        views += 1;
    }
    t3dd_base::saturated_u32_of(views + left / state(visible_meshlets)).max(1)
}

/// How far the slots of a scene are used, written in the head of the image, read by the recording
/// of the elimination, which the order of the nodes puts after. The images of a card never overlap: what
/// one pass reads of it, the next passes of the image read too.
#[derive(Debug, Default)]
pub struct SceneReach(AtomicU32);

impl SceneReach {
    /// Writes the slots the scene reached.
    pub fn write(&self, slots: u32) {
        self.0.store(slots, Ordering::Relaxed);
    }

    /// The slots the scene reached.
    pub fn slots(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }

    /// The slots an image tests, `room` being those its lists have place for. A scene that grew past the
    /// declared room is declared again; until then, what fits.
    pub(crate) fn within(&self, room: u32) -> u32 {
        self.slots().min(room)
    }

    /// The stamp of a pass that records for these slots.
    pub(crate) fn stamp(&self) -> Stamp {
        Stamp(u64::from(self.slots()))
    }
}

/// The buffers the elimination of the views of one world fills, one part per view.
#[derive(Clone, Copy, Debug)]
pub struct CulledViews {
    /// The table of the scene.
    pub scene: DeclaredBuffer,
    /// The constants of the views.
    pub views: DeclaredBuffer,
    /// What the elimination counts.
    pub counts: DeclaredBuffer,
    /// The visible instances.
    pub instances: DeclaredBuffer,
    /// The visible meshlets.
    pub meshlets: DeclaredBuffer,
    /// The heads of the groups of each view: where the meshlets of a group start.
    pub heads: DeclaredBuffer,
    /// The arguments of the draws of each view, one per group.
    pub draws: DeclaredBuffer,
    /// What it was declared with.
    pub shape: CullShape,
}

/// The cameras read, the constants of the views written, their counts and their groups emptied.
struct SetupPass {
    pipeline: PipelineId,
    shapes: Box<[ViewShape]>,
    /// Told that an image draws no view.
    images: Arc<ImagesMade>,
    views: BufferWrite,
    counts: BufferWrite,
    heads: BufferWrite,
}

impl SetupPass {
    /// Whether a view has an image to draw.
    fn is_due(&self, image: &ImageFacts) -> bool {
        self.shapes.iter().any(|shape| shape.is_drawn(image))
    }
}

impl PassRecord for SetupPass {
    fn stamp(&self, image: &ImageFacts) -> Stamp {
        stamp_of(self.is_due(image))
    }

    fn due(&self, image: &ImageFacts, _current: &CurrentTextures<'_>) -> bool {
        let due = self.is_due(image);
        if !due {
            self.images.note_idle();
        }
        due
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let facts = *ctx.facts();
        // A camera that sees nothing stands for a view with nothing new to draw: the card passes it.
        let inputs = self.shapes.iter().map(|shape| {
            let camera = if shape.is_drawn(&facts) {
                shape.values.camera()
            } else {
                bytemuck::cast(CameraBlock::default())
            };
            input_of(&camera, shape.meshlets)
        });
        let [cameras, cameras_at] = upload(ctx, inputs)?;
        let push = ViewSetupPush {
            cameras,
            cameras_at,
            views: ctx.bind(self.views.token()).0,
            counts: ctx.bind(self.counts.token()).0,
            heads: ctx.bind(self.heads.token()).0,
            ..ViewSetupPush::default()
        };
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder()
            .dispatch([saturated_u32(self.shapes.len()), 1, 1]);
        Ok(())
    }
}

/// The instances of the scene tested for each view.
struct InstancesPass {
    pipeline: PipelineId,
    reach: Arc<SceneReach>,
    views_shown: u32,
    instance_capacity: u32,
    scene: BufferRead,
    views: BufferRead,
    counts: BufferReadWrite,
    heads: BufferReadWrite,
    list: BufferWrite,
    starts: BufferWrite,
    owners: BufferWrite,
}

impl PassRecord for InstancesPass {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        self.reach.stamp()
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let slots = self.reach.within(self.instance_capacity);
        if slots == 0 {
            return Ok(());
        }
        let [width, height, _] = grid(slots.div_ceil(SLOTS_PER_GROUP));
        let push = CullInstancesPush {
            scene: ctx.bind(self.scene.token()).0,
            views: ctx.bind(self.views.token()).0,
            counts: ctx.bind(self.counts.token()).0,
            list: ctx.bind(self.list.token()).0,
            starts: ctx.bind(self.starts.token()).0,
            owners: ctx.bind(self.owners.token()).0,
            heads: ctx.bind(self.heads.token()).0,
            slots,
            grid_width: width,
            instance_capacity: self.instance_capacity,
            ..CullInstancesPush::default()
        };
        begin(ctx, self.pipeline, &push)?;
        ctx.recorder().dispatch([width, height, self.views_shown]);
        Ok(())
    }
}

/// Declares the elimination of the views of one world, after the section of the scene whose table
/// is `scene`: `shapes` gives the views, in the order of the parts of the buffers. An image where no
/// view has anything new is off, and says so to `images`; one that draws some tests nothing for the
/// others. Off the image.
///
/// # Errors
///
/// `gpu_kernels.too_large` for more places than the prefix sum counts.
pub fn declare_culling(
    set: &mut PassSetBuilder,
    scene: DeclaredBuffer,
    shape: &CullShape,
    shapes: &[ViewShape],
    (reach, images): (&Arc<SceneReach>, &Arc<ImagesMade>),
    pipelines: &ViewPipelines,
) -> Result<CulledViews, KernelError> {
    const COMPUTE: ReadStage = ReadStage::Compute;
    let named = |name: NameKey| of_rank(name, shape.world);
    let views_shown = saturated_u32(shapes.len());
    // Never empty: a scene without an instance keeps a room of one, and so does a world without a view.
    let shown = views_shown.max(1);
    let shape = CullShape {
        slots: shape.slots.max(1),
        ..*shape
    };
    let mut buffer = |name: NameKey, bytes: u64| {
        set.buffer(
            named(name),
            &DeclaredBufferDesc {
                bytes: bytes * u64::from(shown),
            },
        )
    };
    let views = buffer(names::VIEWS, VIEW_BYTES);
    let counts = buffer(names::COUNTS, saturated_u64(size_of::<CullCounts>()));
    let instances = buffer(
        names::INSTANCES,
        u64::from(shape.slots) * VISIBLE_INSTANCE_BYTES,
    );
    let starts = buffer(names::STARTS, u64::from(shape.slots) * WORD_BYTES);
    let owners = buffer(names::OWNERS, u64::from(shape.slots) * WORD_BYTES);
    let places = shape.slots.saturating_mul(shown);
    if places > MOST_PLACES {
        return Err(KernelError::TooLarge { capacity: places });
    }
    let spread = spread_plan(shape.slots, shown)?;
    let encoded = CompactPlan::new(GROUP_COUNT.get().saturating_mul(shown))?;
    let mut buffer =
        |name: NameKey, bytes: u64| set.buffer(named(name), &DeclaredBufferDesc { bytes });
    let rooms = shapes.iter().map(|shape| u64::from(shape.meshlets.room));
    let listed = rooms.sum::<u64>().max(1) * VISIBLE_MESHLET_BYTES;
    let meshlets = buffer(names::MESHLETS, listed);
    let unsorted = buffer(names::UNSORTED, listed);
    let heads = buffer(names::HEADS, heads_bytes(shown));
    let spine = buffer(names::SPINE, u64::from(spread.spine_words()) * WORD_BYTES);
    let records = buffer(names::DRAW_RECORDS, records_bytes(shown));
    let draws = buffer(names::DRAWS, draws_bytes(shown));
    let dispatch = buffer(names::DISPATCH, DISPATCH_BYTES);
    let sort_dispatch = buffer(names::SORT_DISPATCH, DISPATCH_BYTES);

    let mut pass = set.pass(named(names::SETUP_PASS));
    pass.pipeline(pipelines.view_setup);
    if shapes.iter().all(|shape| shape.rests) {
        pass.optional();
    }
    let record = SetupPass {
        pipeline: pipelines.view_setup,
        shapes: shapes.into(),
        images: Arc::clone(images),
        views: pass.storage_write_buffer(views, COMPUTE),
        counts: pass.storage_write_buffer(counts, COMPUTE),
        heads: pass.storage_write_buffer(heads, COMPUTE),
    };
    pass.full_write(record.views.token())
        .full_write(record.counts.token())
        .full_write(record.heads.token());
    pass.record(Box::new(record));

    let mut pass = set.pass(named(names::CULL_INSTANCES_PASS));
    pass.pipeline(pipelines.cull_instances);
    let record = InstancesPass {
        pipeline: pipelines.cull_instances,
        reach: Arc::clone(reach),
        views_shown,
        instance_capacity: shape.slots,
        scene: pass.storage_read_buffer(scene, COMPUTE),
        views: pass.storage_read_buffer(views, COMPUTE),
        counts: pass.storage_rw_buffer(counts, COMPUTE),
        heads: pass.storage_rw_buffer(heads, COMPUTE),
        list: pass.storage_write_buffer(instances, COMPUTE),
        starts: pass.storage_write_buffer(starts, COMPUTE),
        owners: pass.storage_write_buffer(owners, COMPUTE),
    };
    // Only the places the counts reach are read: nothing of an older content shows.
    pass.full_write(record.list.token())
        .full_write(record.starts.token())
        .full_write(record.owners.token());
    pass.record(Box::new(record));

    let spread_lists = SpreadLists {
        scene,
        views,
        counts,
        heads,
        instances,
        starts,
        owners,
        spine,
        dispatch,
        unsorted,
    };
    let spread = (spread, reach);
    declare_meshlets(set, &spread_lists, (shape, shown), spread, pipelines);
    let sorted_lists = SortedLists {
        counts,
        heads,
        unsorted,
        sorted: meshlets,
        records,
        draws,
        dispatch: sort_dispatch,
    };
    declare_groups(set, &sorted_lists, (shape, shown), encoded, pipelines);

    Ok(CulledViews {
        scene,
        views,
        counts,
        instances,
        meshlets,
        heads,
        draws,
        shape,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The state of the views holds in a hundredth of the memory of the card, and one view is always
    /// there. Fault to see failing: the whole budget divided.
    #[test]
    fn the_views_hold_in_a_hundredth_of_the_card() {
        let state = |slots: u32, meshlets: u32| {
            u64::from(slots) * (VISIBLE_INSTANCE_BYTES + ENTRY_BYTES)
                + u64::from(meshlets) * VISIBLE_MESHLET_BYTES * LISTS_OF_MESHLETS
        };
        let budget = 8_u64 << 30;
        let most = most_views(budget, (100_000, 1_000_000), core::iter::empty());
        assert!(u64::from(most) * state(100_000, 1_000_000) <= budget / 100);
        assert_eq!(most, 3);
        assert_eq!(most_views(0, (1, 1), core::iter::empty()), 1);
    }

    /// A view with a room of its own leaves the others the memory it does not take; views that all
    /// follow the common setting count as before, however many are open. Fault to see failing: every
    /// view counted at the common room.
    #[test]
    fn a_small_view_leaves_its_memory_to_the_others() {
        let (budget, common) = (8_u64 << 30, (1_000, 1_000_000));
        let ruled = most_views(budget, common, core::iter::empty());
        for open in 1..=ruled {
            let alike = core::iter::repeat_n(common.1, crate::scene::at(open));
            assert_eq!(most_views(budget, common, alike), ruled);
        }
        let small = most_views(budget, common, [1_024, 1_024].into_iter());
        assert_eq!(small, ruled + 2);
        let large = most_views(budget, common, core::iter::once(common.1 * 3));
        assert_eq!(large, ruled - 2);
    }

    /// The views share no more than the setting says, nor than the largest buffer of the card holds.
    /// Fault to see failing: the setting taken past the buffer.
    #[test]
    fn the_shared_room_is_that_of_the_card() {
        assert_eq!(shared_room(None, 1 << 30), 1 << 27);
        assert_eq!(shared_room(Some(1 << 20), 1 << 30), 1 << 20);
        assert_eq!(shared_room(Some(1 << 30), 1 << 30), 1 << 27);
        assert_eq!(shared_room(None, u64::MAX), MOST_SHARED);
    }

    /// The part of a view follows its camera. Fault to see failing: the room and the first place
    /// exchanged.
    #[test]
    fn the_part_of_a_view_follows_its_camera() {
        let part = MeshletPart { first: 7, room: 9 };
        let words = input_of(&[3; BLOCK_WORDS], part);
        assert_eq!(words[..BLOCK_WORDS], [3; BLOCK_WORDS]);
        assert_eq!(words[BLOCK_WORDS..], [9, 7]);
    }
}

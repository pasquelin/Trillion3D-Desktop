//! What the tests read of a view: a hook of the section `Export`, as another module adds one, that
//! copies what the view shows to a ring of reading back when a test asks it.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use bytemuck::{Pod, Zeroable};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::name_key;
use t3dd_base::{saturated_u32, saturated_u64};
use t3dd_gpu::{
    BufferCopy, BufferRange, BufferRef, EXTENT_AXES, GpuDevice, PipelineId, ReadOutcome,
    ReadSource, ReadTicket, ReadbackRing, TextureFormat, TextureRegion,
};
use t3dd_math::VEC4_AXES;
use t3dd_math::half::from_half;
use t3dd_render_graph::{
    BufferWrite, DeclaredBufferDesc, DeclaredResource, PassContext, PassRecord, PassSetBuilder,
    ReadStage, RecordFault, TextureRead, Use, UseToken,
};

use crate::error::RenderError;
use crate::shaders::generated::CullCounts;
use crate::view::desc::ViewOutputId;
use crate::view::hooks::{SectionHook, ViewFacts, ViewSection};
use crate::view::passes::{begin, fault, of_rank};
use crate::view::resources::ViewResources;

/// Fixed (format): the words of a visible instance, of a visible meshlet.
const INSTANCE_WORDS: usize = 12;
const MESHLET_WORDS: usize = 2;
/// Fixed (format): the word of a visible instance that names its slot.
const SLOT_WORD: usize = 7;
/// Fixed (format): the bits of a triangle in a texel of the visibility buffer.
const TRIANGLE_BITS: u32 = 7;
/// Fixed (test): the textures read: the visibility, the colour.
const TEXTURES: usize = 2;
/// Fixed (test): the readings of an image: the textures, then the instances, the meshlets, the
/// counts and the copy of the depth.
const READINGS: usize = TEXTURES + 4;
/// Fixed (format): the side of a group of the copy of the depth, in pixels.
pub(in crate::module) const DEPTH_GROUP_SIDE: u32 = 8;
/// Fixed (test): what a row of texels may be rounded up to, a power of two past what cards ask.
const ROW_ALIGN: u32 = 256;
/// Fixed (test): the bytes of the largest texel read.
const TEXEL_BYTES: u32 = 8;
/// Fixed (test): the least bytes of a case: the lists of most tests are far under a mebibyte.
const CASE_BYTES: u64 = 1 << 20;
/// Fixed (test): the bytes kept, so that the graph keeps the pass: those of a word.
const KEPT_BYTES: u64 = 4;

/// What a view showed in an image.
#[derive(Clone, Debug)]
pub(in crate::module) struct Seen {
    pub(in crate::module) extent: [u32; EXTENT_AXES],
    pub(in crate::module) visibility: Vec<u32>,
    pub(in crate::module) depth: Vec<f32>,
    pub(in crate::module) color: Vec<[f32; VEC4_AXES]>,
    instances: Vec<[u32; INSTANCE_WORDS]>,
    meshlets: Vec<[u32; MESHLET_WORDS]>,
    pub(in crate::module) counts: CullCounts,
}

impl Seen {
    /// The rank of the pixel `at` in the lists of texels.
    pub(in crate::module) fn rank(&self, [x, y]: [u32; EXTENT_AXES]) -> usize {
        crate::scene::at(y * self.extent[0] + x)
    }

    /// The slot of the instance shown at the pixel `at`; `None` where nothing is.
    pub(in crate::module) fn slot(&self, at: [u32; EXTENT_AXES]) -> Option<u32> {
        let rank = self.rank(at);
        if self.depth[rank] == 0.0 {
            return None;
        }
        let meshlet = self.visibility[rank] >> TRIANGLE_BITS;
        let [instance, _] = self.meshlets[crate::scene::at(meshlet)];
        Some(self.instances[crate::scene::at(instance)][SLOT_WORD])
    }

    /// The visible instances as the elimination wrote them, by slot.
    #[cfg(target_os = "macos")]
    pub(in crate::module) fn instances(&self) -> Vec<[u32; INSTANCE_WORDS]> {
        let kept = crate::scene::at(self.counts.instances_kept);
        let mut instances: Vec<_> = self.instances.iter().take(kept).copied().collect();
        instances.sort_by_key(|words| words[SLOT_WORD]);
        instances
    }

    /// The slots of the instances of the visible meshlets, in the order of their list.
    #[cfg(target_os = "macos")]
    pub(in crate::module) fn meshlet_slots(&self) -> Vec<u32> {
        self.visible_meshlets().map(|(slot, _)| slot).collect()
    }

    /// The visible meshlets, in the order of their list: the slot of the instance, and the rank of
    /// the meshlet in its mesh.
    #[cfg(target_os = "macos")]
    pub(in crate::module) fn visible_meshlets(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        let kept = crate::scene::at(self.counts.meshlets_kept - self.counts.meshlets_overflow);
        self.meshlets.iter().take(kept).map(|[instance, meshlet]| {
            let slot = self.instances[crate::scene::at(*instance)][SLOT_WORD];
            (slot, *meshlet)
        })
    }

    /// Its pixels.
    pub(in crate::module) fn pixels(&self) -> impl Iterator<Item = [u32; EXTENT_AXES]> + use<> {
        let [width, height] = self.extent;
        (0..height).flat_map(move |y| (0..width).map(move |x| [x, y]))
    }

    /// The pixels where something shows.
    pub(in crate::module) fn covered(&self) -> usize {
        self.depth.iter().filter(|depth| **depth != 0.0).count()
    }
}

/// The readings of the image under way: one ticket each.
type Tickets = [Option<ReadTicket>; READINGS];

/// One reading done: the bytes of a row, and the bytes.
type Reading = (usize, Vec<u8>);

/// What the copy of the depth is pushed.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(in crate::module) struct DepthCopyPush {
    depth: u32,
    copy: u32,
    extent: [u32; EXTENT_AXES],
}

/// What the hook and the test share.
pub(in crate::module) struct Probe {
    /// Its cases hold the lists of the last view asked.
    ring: Mutex<ReadbackRing>,
    /// The most pixels of a view.
    extent: [u32; EXTENT_AXES],
    /// The view to read at its next image, as a word; zero for none.
    asked: AtomicU64,
    slots: AtomicU32,
    meshlets: AtomicU32,
    under_way: Mutex<Option<([u32; EXTENT_AXES], Tickets)>>,
    read: Mutex<[Option<Reading>; READINGS]>,
}

/// A ring whose cases, one for each reading of an image, hold `case` bytes.
fn ring_of(device: &GpuDevice, case: u64) -> ReadbackRing {
    device
        .create_readback_ring(saturated_u32(READINGS), case)
        .unwrap_or_else(|error| panic!("a ring of reading back: {error}"))
}

/// The bytes of `count` values of `T`.
fn bytes_of<T>(count: u32) -> u64 {
    u64::from(count) * saturated_u64(size_of::<T>())
}

impl Probe {
    /// A probe for views of at most `extent` pixels.
    pub(in crate::module) fn new(device: &GpuDevice, extent: [u32; EXTENT_AXES]) -> Self {
        let row = (extent[0] * TEXEL_BYTES).next_multiple_of(ROW_ALIGN);
        let case = (u64::from(row) * u64::from(extent[1])).max(CASE_BYTES);
        Self {
            ring: Mutex::new(ring_of(device, case)),
            extent,
            asked: AtomicU64::new(0),
            slots: AtomicU32::new(0),
            meshlets: AtomicU32::new(0),
            under_way: Mutex::new(None),
            read: Mutex::new(Default::default()),
        }
    }

    /// Asks what `view` shows at its next image, given the room of its instances and meshlets. A list
    /// larger than a case would be refused, and every image that reads it lost: the ring grows first.
    pub(super) fn ask(&self, device: &GpuDevice, view: ViewOutputId, [slots, meshlets]: [u32; 2]) {
        let lists = bytes_of::<[u32; INSTANCE_WORDS]>(slots)
            .max(bytes_of::<[u32; MESHLET_WORDS]>(meshlets));
        let mut ring = self.ring.locked();
        if lists > ring.slot_bytes() {
            assert!(!self.is_under_way(), "no reading is under way");
            *ring = ring_of(device, lists);
        }
        drop(ring);
        self.slots.store(slots, Ordering::Relaxed);
        self.meshlets.store(meshlets, Ordering::Relaxed);
        self.asked.store(view.raw().to_word(), Ordering::Release);
    }

    /// Whether an image recorded the readings asked.
    pub(super) fn is_under_way(&self) -> bool {
        self.under_way.locked().is_some()
    }

    /// The image read, once every reading of it is done.
    pub(super) fn take(&self, device: &GpuDevice) -> Option<Seen> {
        let mut under_way = self.under_way.locked();
        let (extent, tickets) = under_way.as_mut()?;
        let extent = *extent;
        let mut read = self.read.locked();
        let ring = self.ring.locked();
        for (ticket, read) in tickets.iter_mut().zip(read.iter_mut()) {
            let Some(taken) = ticket.take() else { continue };
            let row = usize::try_from(taken.row_bytes()).unwrap_or(usize::MAX);
            let outcome = ring.try_take(device, taken, &mut |bytes| {
                *read = Some((row, bytes.to_vec()));
            });
            match outcome {
                Ok(ReadOutcome::Ready) => {}
                Ok(ReadOutcome::NotYet(again)) => *ticket = Some(again),
                _ => panic!("a reading of an image that ended is read"),
            }
        }
        if read.iter().any(Option::is_none) {
            return None;
        }
        *under_way = None;
        let [visibility, color, instances, meshlets, counts, depth] =
            read.each_mut().map(|held| held.take().unwrap_or_default());
        let color: Vec<[u16; VEC4_AXES]> = texels(&color, extent);
        Some(Seen {
            extent,
            visibility: texels(&visibility, extent),
            depth: bytemuck::pod_collect_to_vec(&depth.1),
            color: color.iter().map(|texel| texel.map(from_half)).collect(),
            instances: bytemuck::pod_collect_to_vec(&instances.1),
            meshlets: bytemuck::pod_collect_to_vec(&meshlets.1),
            counts: bytemuck::pod_read_unaligned(&counts.1),
        })
    }
}

/// The texels of a reading of a texture of `extent`, by rows.
fn texels<T: Pod>((row, bytes): &Reading, [width, height]: [u32; EXTENT_AXES]) -> Vec<T> {
    let wanted = crate::scene::at(width) * size_of::<T>();
    bytes
        .chunks(*row)
        .take(crate::scene::at(height))
        .flat_map(|line| bytemuck::pod_collect_to_vec::<u8, T>(&line[..wanted]))
        .collect()
}

/// The hook that reads what a view shows, the depth copied by a pipeline: a card may read back no
/// texture of depth.
pub(in crate::module) struct ProbeHook {
    pub(in crate::module) probe: Arc<Probe>,
    pub(in crate::module) copy_depth: PipelineId,
}

impl SectionHook for ProbeHook {
    fn section(&self) -> ViewSection {
        ViewSection::Export
    }

    fn declare(
        &self,
        view: &ViewFacts,
        resources: &ViewResources,
        set: &mut PassSetBuilder,
    ) -> Result<(), RenderError> {
        let named = |text| of_rank(name_key(text), view.rank);
        let kept = set.buffer(
            named("test_probe_kept"),
            &DeclaredBufferDesc { bytes: KEPT_BYTES },
        );
        set.export_buffer(kept, Use::CopySource)
            .unwrap_or_else(|error| panic!("an export: {error}"));
        let [width, height] = self.probe.extent;
        let depths = set.buffer(
            named("test_depths"),
            &DeclaredBufferDesc {
                bytes: bytes_of::<f32>(width * height),
            },
        );
        let mut pass = set.pass(named("test_depth_copy"));
        pass.pipeline(self.copy_depth);
        let copy = DepthCopyPass {
            view: view.clone(),
            pipeline: self.copy_depth,
            depth: pass.storage_read(resources.depth, ReadStage::Compute, None),
            copy: pass.storage_write_buffer(depths, ReadStage::Compute),
        };
        pass.full_write(copy.copy.token());
        pass.record(Box::new(copy));
        let mut pass = set.pass(named("test_probe"));
        let textures = [resources.visibility, resources.color]
            .map(|texture| pass.copy_from(DeclaredResource::Texture(texture)).token());
        let buffers = [
            resources.instances,
            resources.meshlets,
            resources.counts,
            depths,
        ]
        .map(|buffer| pass.copy_from(DeclaredResource::Buffer(buffer)).token());
        let kept = pass.copy_to(DeclaredResource::Buffer(kept)).token();
        pass.full_write(kept);
        pass.record(Box::new(ProbePass {
            probe: Arc::clone(&self.probe),
            view: view.clone(),
            textures,
            buffers,
            kept,
            firsts: [
                resources.first_instance,
                resources.first_meshlet,
                resources.part,
            ],
        }));
        Ok(())
    }
}

/// Copies the depth of the view, by rows of its extent.
struct DepthCopyPass {
    view: ViewFacts,
    pipeline: PipelineId,
    depth: TextureRead,
    copy: BufferWrite,
}

impl PassRecord for DepthCopyPass {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let extent = self.view.extent.read();
        let push = DepthCopyPush {
            depth: ctx.bind(self.depth.token()).0,
            copy: ctx.bind(self.copy.token()).0,
            extent,
        };
        begin(ctx, self.pipeline, &push)?;
        let [width, height] = extent.map(|side| side.div_ceil(DEPTH_GROUP_SIDE));
        ctx.recorder().dispatch([width, height, 1]);
        Ok(())
    }
}

struct ProbePass {
    probe: Arc<Probe>,
    view: ViewFacts,
    textures: [UseToken; TEXTURES],
    buffers: [UseToken; READINGS - TEXTURES],
    kept: UseToken,
    /// The first instance, the first meshlet and the part of the view.
    firsts: [u32; 3],
}

impl ProbePass {
    fn read(
        &self,
        ctx: &mut PassContext<'_>,
        source: ReadSource,
    ) -> Result<Option<ReadTicket>, RecordFault> {
        ctx.recorder()
            .read_back(&self.probe.ring.locked(), source)
            .map(Some)
            .map_err(fault)
    }
}

impl PassRecord for ProbePass {
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let there = "the graph bound what the probe named";
        let [instances, meshlets, counts, depths] = self
            .buffers
            .map(|token| ctx.buffer(token).unwrap_or_else(|| panic!("{there}")));
        let kept = ctx.buffer(self.kept).unwrap_or_else(|| panic!("{there}"));
        ctx.recorder().copy_buffer(&BufferCopy {
            from: BufferRange {
                buffer: BufferRef::Buffer(counts),
                offset: 0,
                bytes: KEPT_BYTES,
            },
            to: kept,
            to_offset: 0,
        });
        let asked = self.probe.asked.load(Ordering::Acquire);
        if asked != self.view.view.raw().to_word() || self.probe.is_under_way() {
            return Ok(());
        }
        let extent = self.view.extent.read();
        let mut tickets = Tickets::default();
        let formats = [TextureFormat::R32Uint, TextureFormat::Rgba16Float];
        for ((token, format), ticket) in self.textures.iter().zip(formats).zip(&mut tickets) {
            let texture = ctx.texture(*token).unwrap_or_else(|| panic!("{there}"));
            let source = ReadSource::Texture {
                from: TextureRegion::corner(texture),
                extent,
                format,
            };
            *ticket = self.read(ctx, source)?;
        }
        let [first_instance, first_meshlet, part] = self.firsts;
        let slots = self.probe.slots.load(Ordering::Relaxed);
        let room = self.probe.meshlets.load(Ordering::Relaxed);
        let ranges = [
            (
                instances,
                bytes_of::<[u32; INSTANCE_WORDS]>(first_instance),
                bytes_of::<[u32; INSTANCE_WORDS]>(slots),
            ),
            (
                meshlets,
                bytes_of::<[u32; MESHLET_WORDS]>(first_meshlet),
                bytes_of::<[u32; MESHLET_WORDS]>(room),
            ),
            (
                counts,
                bytes_of::<CullCounts>(part),
                bytes_of::<CullCounts>(1),
            ),
            (depths, 0, bytes_of::<f32>(extent[0] * extent[1])),
        ];
        for ((buffer, offset, bytes), ticket) in ranges.into_iter().zip(&mut tickets[TEXTURES..]) {
            let source = ReadSource::Buffer(BufferRange {
                buffer: BufferRef::Buffer(buffer),
                offset,
                bytes,
            });
            *ticket = self.read(ctx, source)?;
        }
        *self.probe.under_way.locked() = Some((extent, tickets));
        self.probe.asked.store(0, Ordering::Relaxed);
        Ok(())
    }
}

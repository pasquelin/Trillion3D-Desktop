//! What the tests of the crates that own outputs or declare passes share, behind the option
//! `test-support` and the assertions of debugging: the image of an output made and played on the
//! thread of a test, outside a host of the modules, and the faults a test asks of the outputs.

use core::num::NonZeroU32;
use std::sync::Arc;

use t3dd_base::{ErrorCode, RawHandle};
use t3dd_gpu::{BindIndex, BufferId, GpuDevice, ImageTapesSlot, TextureId};
use t3dd_tasks::ExclusiveOutcome;

use crate::bind::{CardObject, bind};
use crate::compile::{
    CompileInput, CompiledRenderGraph, CutsMode, Footprint, FootprintSource, OrderMode,
    ResourceShape, compile,
};
use crate::compile_work::CompileEnd;
use crate::declare::PassSet;
use crate::error::RenderGraphError;
use crate::graphs::open_upload_regions;
use crate::image::PlanSwitches;
use crate::nodes::{OutputImage, OutputImageParts};
use crate::output::{OutputExtent, OutputOutcome};
use crate::policy::ArenaScope;
use crate::record::NeutralObjects;

/// The handle of rank `rank`, that no device made. Not `t3dd_base::test_support::handle_at`: an
/// option of the tests turns on no other.
const fn unmade(rank: u32) -> RawHandle {
    RawHandle::new(rank, NonZeroU32::MIN)
}

/// The footprints of the image made by hand, whose passes hold no resource of their own: one that did
/// would go past every budget.
struct NoFootprints;

impl FootprintSource for NoFootprints {
    fn footprint(&self, _shape: &ResourceShape) -> Result<Footprint, RenderGraphError> {
        Ok(Footprint {
            bytes: u64::MAX,
            align: 1,
        })
    }
}

/// Fixed (test): the neutral objects of the image, which no pass of its tests reads.
const NEUTRAL: NeutralObjects = NeutralObjects {
    texture: TextureId::from_raw(unmade(u32::MAX - 1)),
    texture_index: BindIndex(u32::MAX - 1),
    buffer: BufferId::from_raw(unmade(u32::MAX - 2)),
    buffer_index: BindIndex(u32::MAX - 2),
    buffer_bytes: 256,
};
/// The place of a current import, as a form is bound before any image.
pub const CURRENT: CardObject = CardObject::Current {
    blank: NEUTRAL.texture,
    index: NEUTRAL.texture_index,
};
/// Fixed (test): the images it loses in a row before its form is given up.
const LOST_IMAGES: u32 = 2;
/// Fixed (test): the passes and the resources it holds at most.
const LIMIT: u32 = 64;
/// Fixed (test): the alignment of the blocks of an image.
const BLOCK_ALIGN: u64 = 256;
/// Fixed (test): the share of its budget the memory of a form warns past, in thousandths.
const WARN_PERMILLE: u32 = 250;

/// What goes wrong in the outputs of a test (`RenderGraphs::faults`).
#[derive(Clone, Copy, Debug, Default)]
pub struct GraphFaults {
    /// The compilations whose end is taken for an interruption, from now on.
    pub interrupted: u32,
    /// The code the graph of the form before is refused by, each time it is asked.
    pub no_graph_before: Option<ErrorCode>,
}

impl GraphFaults {
    /// The end `end` of a compilation, or an interruption while one is asked.
    pub(crate) fn end(&mut self, end: CompileEnd) -> CompileEnd {
        if self.interrupted == 0 {
            return end;
        }
        self.interrupted -= 1;
        CompileEnd::Interrupted
    }
}

/// The form of the contributions `sets` on `device`, at `extent`, one image in flight: none holds a
/// transient of the graph.
///
/// # Errors
///
/// Those of the compilation.
pub fn compile_by_hand(
    device: &GpuDevice,
    sets: &[PassSet],
    extent: [u32; t3dd_gpu::EXTENT_AXES],
) -> Result<CompiledRenderGraph, RenderGraphError> {
    let input = CompileInput {
        api: device.capabilities().profile().column,
        order: OrderMode::Declared,
        cuts: CutsMode::Precise,
        alias: true,
        arena: ArenaScope::Device,
        capacity: extent,
        images_in_flight: 1,
        regions: device.upload_ring().regions().max(1),
        budget_bytes: u64::MAX,
        warn_permille: WARN_PERMILLE,
        limit_passes: LIMIT,
        limit_resources: LIMIT,
        max_units: 1,
        block_align: BLOCK_ALIGN,
    };
    compile(sets, &input, &NoFootprints)
}

/// The image of the contribution `set` on `device`, at `extent`, one in flight, and how each of its
/// images ends: compiled and bound on the calling thread. `objects` gives the object of the
/// card of each resource, in the order `set` declares them ([`CURRENT`] for an import read at each
/// image); none is a transient of the graph.
///
/// # Panics
///
/// When the device or the compilation refuses it.
pub fn image_by_hand(
    device: &Arc<GpuDevice>,
    set: PassSet,
    objects: &[CardObject],
    extent: [u32; t3dd_gpu::EXTENT_AXES],
) -> (Arc<OutputImage>, OutputOutcome) {
    let access = device
        .image_access()
        .unwrap_or_else(|error| panic!("the gate: {error}"));
    let form =
        compile_by_hand(device, &[set], extent).unwrap_or_else(|error| panic!("the form: {error}"));
    let cases: Vec<Vec<CardObject>> = objects.iter().map(|object| vec![*object]).collect();
    let bound = bind(&form, &cases).unwrap_or_else(|error| panic!("the form bound: {error}"));
    let outcome = OutputOutcome::new(LOST_IMAGES);
    let slot = ImageTapesSlot::reporting(&access, form.kept_places(), outcome.tapes())
        .unwrap_or_else(|error| panic!("the case of the tapes: {error}"));
    let image = OutputImage::new(OutputImageParts {
        number: 1,
        outcome: outcome.clone(),
        form,
        bound,
        access,
        slot,
        claims: Arc::default(),
        extent: OutputExtent::new(extent, Arc::default()),
        images_in_flight: 1,
        neutral: NEUTRAL,
        switches: PlanSwitches {
            skip_unchanged: true,
            kept: true,
            split: true,
        },
        service: Arc::default(),
        switched_off: &[],
        timing: false,
        timing_images: 1,
        takes_over: false,
    });
    (image, outcome)
}

/// One image of `image` played on the calling thread: the plan, each unit recorded, the gathering.
/// The nodes of the card are played by nobody: an image gathered left. Whether it was. Nothing of it
/// allocates once warm, so that a test counts what its passes allocate.
pub fn play_by_hand(image: &OutputImage, device: &GpuDevice) -> bool {
    open_upload_regions(device);
    if image.plan(None) != ExclusiveOutcome::Continue {
        return false;
    }
    let facts = image.facts();
    for unit in 0..image.unit_count() {
        image.record(unit, Some(device), facts);
    }
    let left = image.gather() == ExclusiveOutcome::Continue;
    if left {
        image.played_out();
    }
    left
}

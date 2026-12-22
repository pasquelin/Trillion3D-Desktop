//! What the tests of the crates that own outputs share, behind the option `test-support` and the
//! assertions of debugging: the image of an output outside a host of the modules, and the faults
//! a test asks of the outputs.

use core::num::NonZeroU32;
use std::sync::Arc;

use t3dd_base::{ErrorCode, RawHandle};
use t3dd_gpu::{BindIndex, BufferId, GpuDevice, ImageTapesSlot, TextureId};

use crate::bind::{CardObject, bind};
use crate::compile::{
    CompileInput, CutsMode, Footprint, FootprintSource, OrderMode, ResourceShape, compile,
};
use crate::compile_work::CompileEnd;
use crate::declare::PassSet;
use crate::error::RenderGraphError;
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
/// Fixed (test): the images it loses in a row before its form is given up.
const LOST_IMAGES: u32 = 2;
/// Fixed (test): the passes and the resources it holds at most.
const LIMIT: u32 = 64;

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

/// The image of the contribution `set` on `device`, at `extent`, one in flight, and how each of its
/// images ends: compiled and bound on the calling thread, for a test that plays it without a host.
/// Every resource of `set` is an import read at each image (`ImportedTexture::Current`).
///
/// # Panics
///
/// When the device or the compilation refuses it.
pub fn image_of_currents(
    device: &Arc<GpuDevice>,
    set: PassSet,
    extent: [u32; t3dd_gpu::EXTENT_AXES],
) -> (Arc<OutputImage>, OutputOutcome) {
    let access = device
        .image_access()
        .unwrap_or_else(|error| panic!("the gate: {error}"));
    let current = CardObject::Current {
        blank: NEUTRAL.texture,
        index: NEUTRAL.texture_index,
    };
    let objects: Vec<Vec<CardObject>> = set.resources.iter().map(|_| vec![current]).collect();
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
        warn_permille: 1_000,
        limit_passes: LIMIT,
        limit_resources: LIMIT,
        max_units: 1,
        block_align: 256,
    };
    let form =
        compile(&[set], &input, &NoFootprints).unwrap_or_else(|error| panic!("compiled: {error}"));
    let bound = bind(&form, &objects).unwrap_or_else(|error| panic!("bound: {error}"));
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

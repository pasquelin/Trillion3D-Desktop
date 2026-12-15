//! The aids of the tests of the programs of the crate (`tests/stale_layer_image.rs`), under the
//! two barriers of the rule of the test aids (`docs/regles/07-conventions-rust.md`): a shipped
//! build, without debug assertions, has none of them.

use t3dd_base::{FrameIndex, NanoDuration};
use t3dd_gpu::{GpuDevice, GpuSurface, TextureFormat, TextureId};

use crate::counters::{LostReason, OutputCounters};

/// Fixed (structure): the format of the standard range an output prefers, which a test makes its
/// surface and its output with.
pub const SDR_FORMAT: TextureFormat = crate::thread::SDR_PREFERENCE[0].format;

/// The presentation of one output as its thread of presentation makes it, with its counts.
#[derive(Debug, Default)]
pub struct OutputPresenter {
    counters: OutputCounters,
}

impl OutputPresenter {
    /// Presents `output` on `surface` of `device` for the image `frame`, an acquisition bounded
    /// by `timeout`: the value of the main queue its presentation signals, or `None`, counted.
    pub fn present(
        &self,
        surface: &mut GpuSurface,
        device: &GpuDevice,
        frame: FrameIndex,
        output: TextureId,
        timeout: NanoDuration,
    ) -> Option<u64> {
        crate::thread::present_output(surface, device, frame, output, timeout, &self.counters)
    }

    /// The images of the layer let go as no longer fitting it.
    pub fn stale_images(&self) -> u64 {
        OutputCounters::read(&self.counters.stale_images)
    }

    /// The images lost because the surface is made again.
    pub fn lost_recreating(&self) -> u64 {
        self.counters.lost(LostReason::Recreating)
    }
}

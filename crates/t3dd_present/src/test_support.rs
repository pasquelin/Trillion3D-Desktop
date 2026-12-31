//! The aids of the tests of the programs of the crate (`tests/stale_layer_image.rs`) and of the
//! module that draws into its outputs (`t3dd_screen_pass`), under the two barriers of the rule of
//! the test aids (`docs/regles/07-conventions-rust.md`): a shipped build, without debug assertions,
//! has none of them.

use t3dd_base::{FrameIndex, NanoDuration};
use t3dd_gpu::{GpuDevice, GpuSurface, OutputLastWrite, TextureFormat, TextureId};

use crate::counters::{LostReason, OutputCounters};
use crate::painted::Area;
use crate::settings::{PresentFinalSettings, StretchFilter, ToneCurve};
use crate::stage::{DrawnOutput, OutputShared};
use crate::thread::PresentBounds;

/// Fixed (structure): the format of the standard range an output prefers, which a test makes its
/// surface and its output with.
pub const SDR_FORMAT: TextureFormat = crate::thread::SDR_PREFERENCE[0].format;

/// The presentation of one output as its thread of presentation makes it, with its counts.
#[derive(Debug, Default)]
pub struct OutputPresenter {
    counters: OutputCounters,
}

impl OutputPresenter {
    /// Presents `output`, last written by a copy into it, on `surface` of `device` for the image
    /// `frame`, an acquisition bounded by `timeout`: the value of the main queue its presentation
    /// signals, or `None`, counted.
    pub fn present(
        &self,
        surface: &mut GpuSurface,
        device: &GpuDevice,
        frame: FrameIndex,
        output: TextureId,
        timeout: NanoDuration,
    ) -> Option<u64> {
        let output = DrawnOutput {
            texture: output,
            left: OutputLastWrite::COPY_WRITE,
        };
        let bounds = PresentBounds {
            acquire: timeout,
            queue: NanoDuration(0),
            queue_pause: core::time::Duration::ZERO,
        };
        crate::thread::present_output(surface, device, frame, output, bounds, &self.counters)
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

/// Gives `output` the settings of its final pass, as the module gives them at its point of service:
/// for the tests of the module that draws it.
pub fn set_final(output: &OutputShared, tone_curve: ToneCurve, dither: bool) {
    output.apply_final(&PresentFinalSettings {
        tone_curve,
        dither,
        ..PresentFinalSettings::default()
    });
}

/// Gives `output` the filter of a stretched image, the other settings of its final pass those of the
/// default: for the tests of the module that draws it.
pub fn set_stretch_filter(output: &OutputShared, stretch_filter: StretchFilter) {
    output.apply_final(&PresentFinalSettings {
        stretch_filter,
        ..PresentFinalSettings::default()
    });
}

/// Makes the image being made of `output` hold a view at `area`, as the head of an image takes it from
/// a painter: for the tests of the module that draws the view.
pub fn place_view(output: &OutputShared, area: Area) {
    output.painted.place_view(area);
}

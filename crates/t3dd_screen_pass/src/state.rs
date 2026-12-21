//! What the producers of images and the commands share of the module: its pipelines, its sampler,
//! and who asks to be told when a plan may change. Its locks are taken at points of service and by
//! the commands, never by an image.

use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{ErrorCode, HasErrorCode as _};
use t3dd_gpu::{DeviceObject, GpuDevice, SamplerDesc, SamplerFilter, SamplerId};
use t3dd_module::ServiceRequester;
use t3dd_present::{FinalProfile, OutputShared};

use crate::error::ScreenPassError;
use crate::pass::ScreenPassPlan;
use crate::pipelines::{Line, Pipelines, Shaders, Unavailable};

/// The sampler of a stretched read: linear, the edge repeated past it.
fn stretched() -> SamplerDesc {
    SamplerDesc {
        magnify: SamplerFilter::Linear,
        minify: SamplerFilter::Linear,
        ..SamplerDesc::default()
    }
}

/// What the plans are made from, on the device of the module.
#[derive(Debug)]
struct Prepared {
    pipelines: Pipelines,
    /// The sampler of a stretched read, or why the layer refused it; `None` before a device.
    sampler: Option<Result<SamplerId, ErrorCode>>,
}

/// Who asks to be told when a plan may change.
#[derive(Debug, Default)]
struct Followers {
    /// Each with its number.
    asked: Vec<(u64, ServiceRequester)>,
    /// The number of the next one, never used again.
    next: u64,
}

/// The final pass, as a producer of images reaches it at its point of service.
#[derive(Debug)]
pub struct ScreenPass {
    prepared: Mutex<Prepared>,
    followers: Arc<Mutex<Followers>>,
}

/// A follower of the final pass: let go, it is told nothing more.
#[derive(Debug)]
#[must_use = "let go, the follower is told nothing"]
pub struct ScreenPassFollow {
    number: u64,
    followers: Arc<Mutex<Followers>>,
}

impl Drop for ScreenPassFollow {
    fn drop(&mut self) {
        let mut followers = self.followers.locked();
        followers.asked.retain(|(number, _)| *number != self.number);
    }
}

impl ScreenPass {
    /// Nothing prepared yet.
    pub(crate) fn new() -> Self {
        Self {
            prepared: Mutex::new(Prepared {
                pipelines: Pipelines::new(),
                sampler: None,
            }),
            followers: Arc::new(Mutex::new(Followers::default())),
        }
    }

    /// The final pass of `output`, for the format it has now: a pipeline already made. Off the
    /// image. Planned again when the format of the output changes, or when the module asks it.
    ///
    /// # Errors
    ///
    /// `screen_pass.not_ready` before the output has a surface, or while its pipeline is made: the
    /// follower is asked when it is; `screen_pass.shader_absent`, `screen_pass.pipeline_refused`,
    /// `screen_pass.format_unserved`: nothing is to be declared, and the window keeps its copy.
    pub fn plan(&self, output: &Arc<OutputShared>) -> Result<ScreenPassPlan, ScreenPassError> {
        let format = output.output_format().ok_or(ScreenPassError::NotReady)?;
        let prepared = self.prepared.locked();
        let pipeline = prepared.pipelines.pipeline(FinalProfile::Sdr, format)?;
        let sampler = prepared
            .sampler
            .ok_or(ScreenPassError::NotReady)?
            .map_err(|cause| ScreenPassError::PipelineRefused { cause })?;
        Ok(ScreenPassPlan {
            output: Arc::clone(output),
            format,
            pipeline,
            sampler: sampler.index(),
        })
    }

    /// Asks the service of `follower` each time a plan may give something else than before, and
    /// when the module stops, until what is given back is let go.
    pub fn follow(&self, follower: ServiceRequester) -> ScreenPassFollow {
        let mut followers = self.followers.locked();
        let number = followers.next;
        followers.next += 1;
        followers.asked.push((number, follower));
        ScreenPassFollow {
            number,
            followers: Arc::clone(&self.followers),
        }
    }

    /// Asks every follower.
    pub(crate) fn ask_followers(&self) {
        for (_, follower) in &self.followers.locked().asked {
            follower.request();
        }
    }

    /// Reads its lines, for the status.
    pub(crate) fn with_lines<R>(&self, read: impl FnOnce(&[Line]) -> R) -> R {
        read(self.prepared.locked().pipelines.lines())
    }

    /// Forgets what it held of a device that is gone or replaced: whether anything could have been
    /// planned with it.
    pub(crate) fn forget_device(&self) -> bool {
        let mut prepared = self.prepared.locked();
        prepared.pipelines.forget();
        prepared.sampler.take().is_some()
    }

    /// Moves its lines by what `shaders` says now, its sampler made with the first of a device.
    /// Whether a plan may have changed.
    pub(crate) fn serve(
        &self,
        shaders: &mut Shaders<'_>,
        say: &mut dyn FnMut(Unavailable),
    ) -> bool {
        let mut prepared = self.prepared.locked();
        let mut moved = false;
        if !matches!(prepared.sampler, Some(Ok(_))) {
            let made = shaders
                .device
                .create_sampler(&stretched())
                .map_err(|error| error.code());
            moved = prepared.sampler != Some(made);
            prepared.sampler = Some(made);
        }
        prepared.pipelines.serve(shaders, say) | moved
    }

    /// Moves its lines by `supply`, without a device, for the tests.
    #[cfg(test)]
    pub(crate) fn serve_with(
        &self,
        supply: &mut dyn crate::pipelines::Supply,
        sampler: SamplerId,
        say: &mut dyn FnMut(Unavailable),
    ) -> bool {
        let mut prepared = self.prepared.locked();
        prepared.sampler = Some(Ok(sampler));
        prepared.pipelines.serve(supply, say)
    }

    /// Gives its sampler back to `device`, as the module stops.
    pub(crate) fn give_back(&self, device: &GpuDevice) {
        if let Some(Ok(sampler)) = self.prepared.locked().sampler.take() {
            // Refused only for a sampler gone already.
            let _ = device.destroy(DeviceObject::Sampler(sampler));
        }
    }
}

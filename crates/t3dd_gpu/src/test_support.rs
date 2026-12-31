//! What the tests share, and nothing the crate ships: the aids of the tests of the crate, under
//! `cfg(test)`, and, for the programs of tests of this crate and of others, the device and the
//! surface of a test of a window (`window`) and the bound of a wait handed to a device
//! ([`TEST_DEVICE_WAIT_LIMIT`]), under the two barriers of the rule of the test aids
//! (`docs/regles/07-conventions-rust.md`) by the declaration of this module.

mod window;

#[cfg(test)]
use std::sync::Mutex;
#[cfg(test)]
use t3dd_base::sync::MutexThroughPoison;

#[cfg(test)]
use crate::reference::{ALL_LINKS, simulated_adapter, simulated_profile};
#[cfg(test)]
use crate::{AdapterId, AdapterKind, ApiFamily, CapabilityProfile, FloorVerdict, GpuAdapterInfo};

pub use window::{LendableWindow, WatchRefusal, watched_device, window_surface};

/// Fixed (structure): the bound of a wait a test hands to a device (`GpuDevice::wait_until`,
/// `wait_service_point`, the acquisition of an image of a surface) and of the steps around it:
/// under the default of `gpu.wait.max_ms`, which refuses a longer wait (`gpu.out_of_bounds`), so
/// not the bound of a wait of the tests, `TEST_WAIT_LIMIT` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`). Only a hang
/// reaches it.
pub const TEST_DEVICE_WAIT_LIMIT: core::time::Duration = core::time::Duration::from_secs(5);

/// Has `device`, which no module serves, take `settings` as the module carries a change of
/// `gpu.timing.*`.
pub fn carry_timing(device: &crate::GpuDevice, settings: &crate::GpuTimingSettings) {
    crate::settings::timing::carry_timing_setting(device, settings);
}

/// Has `device`, which no module serves, time the passes `names` as those of `image`: one tape of one
/// range each on the main queue, read at a service point of the times. The way of an image of the
/// conductor from its submission on, for the tests of who reads its times.
///
/// # Errors
///
/// What the device refuses of the tape or of its submission; `gpu.usage_mismatch` for one that did not
/// leave at once.
pub fn time_image(
    device: &crate::GpuDevice,
    image: crate::NumberedImage,
    names: &[t3dd_collections::NameId],
) -> Result<(), crate::GpuError> {
    let role = crate::QueueRole::Main;
    // The clock is calibrated first: a timestamp read before it is dropped.
    device.serve_timing();
    let header = crate::PassHeader::on(1, role, crate::PassRegion::without());
    let mut recorder = device.begin_copy(&header)?;
    for name in names {
        recorder.begin_timing(crate::TimingLabel(*name));
        recorder.end_timing();
    }
    let tape = recorder.finish()?;
    let sent = device.submit_background(role, &[&tape], &[], None)?;
    let crate::BackgroundSubmit::Submitted(point) = sent else {
        return Err(crate::GpuError::UsageMismatch {
            what: "the timed passes of a test wait behind another submission",
        });
    };
    device
        .timing
        .note_image(device.queues().native(role), point.value, image);
    device.serve_timing();
    Ok(())
}

/// Serves the times of the card of `device`, which no module serves, as the point of service of its
/// module does: its clock calibrated, the times it handed back kept.
pub fn serve_times(device: &crate::GpuDevice) {
    device.serve_timing();
}

/// The bytes of the PNG file `gpu.texture.export` writes of the first level of `texture`, by the same
/// checks and the same read.
///
/// # Errors
///
/// What the command refuses: `gpu.usage_mismatch` for a texture made without the use of a copy.
pub fn export_texture(
    device: &crate::GpuDevice,
    texture: crate::TextureId,
) -> Result<Vec<u8>, t3dd_command::CommandError> {
    use crate::commands::read::{ReadPart, texture_png};
    let until = std::time::Instant::now() + TEST_DEVICE_WAIT_LIMIT;
    texture_png(device, texture, ReadPart::FIRST_LEVEL, until).map(|(png, ..)| png)
}

// The bound stays under the default of `gpu.wait.max_ms`, checked as the crate builds: above it,
// the waits of the tests are refused (`gpu.out_of_bounds`), never waited.
const _: () = assert!(
    TEST_DEVICE_WAIT_LIMIT.as_millis() < crate::GpuWaitSettings::MAX_MS_DEFAULT as u128,
    "the bound of a wait of the tests on a device is under the default of gpu.wait.max_ms"
);

/// The length of `bytes`, as a send of the tests counts it (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`).
pub fn length_of(bytes: &[u8]) -> u64 {
    u64::try_from(bytes.len()).unwrap_or(u64::MAX)
}

/// [`TEST_DEVICE_WAIT_LIMIT`] in the nanoseconds a device takes.
pub const TEST_DEVICE_WAIT: t3dd_base::NanoDuration =
    t3dd_base::NanoDuration::from_duration(TEST_DEVICE_WAIT_LIMIT);

/// The codes of the faults the strict verifier of `device` kept since its opening, each once:
/// what `gpu.validate.status` says with `from_start`, for the programs of tests of a realization.
///
/// # Errors
///
/// `gpu.queue_busy` while a list holds the ring at this instant.
pub fn verifier_fault_codes(
    device: &crate::GpuDevice,
) -> Result<Vec<t3dd_base::ErrorCode>, crate::GpuError> {
    let mut codes = Vec::new();
    device
        .verify
        .status(true, &mut |fault| codes.push(fault.code))?;
    Ok(codes)
}

#[cfg(test)]
/// What an adapter under the floor misses in the tests, and why.
pub(crate) const BELOW: FloorVerdict = FloorVerdict::Below {
    missing: "gpu.family.apple7",
    reason: "Mac with an Intel processor (family Mac2)",
};

#[cfg(test)]
/// A simulated adapter `id` of `kind` and `floor`, of `profile`: its name interned, or the test
/// fails.
pub(crate) fn adapter_of(
    id: u64,
    kind: AdapterKind,
    floor: FloorVerdict,
    profile: CapabilityProfile,
) -> GpuAdapterInfo {
    simulated_adapter(AdapterId(id), kind, floor, profile)
        .unwrap_or_else(|error| panic!("the name of an adapter is interned: {error:?}"))
}

#[cfg(test)]
/// A simulated adapter `id` of `kind` and `floor`, of the column `column` carrying every link.
pub(crate) fn adapter(
    id: u64,
    kind: AdapterKind,
    floor: FloorVerdict,
    column: ApiFamily,
) -> GpuAdapterInfo {
    adapter_of(id, kind, floor, simulated_profile(column, ALL_LINKS))
}

#[cfg(test)]
/// What a step does to a `T`.
pub(crate) type Step<T> = Box<dyn FnOnce(&T) + Send>;

#[cfg(test)]
/// A step a test sets, run once on a `T` in the middle of a call.
pub(crate) struct OnceStep<T: 'static>(Mutex<Option<Step<T>>>);

#[cfg(test)]
impl<T> OnceStep<T> {
    /// No step set.
    pub(crate) fn new() -> Self {
        Self(Mutex::new(None))
    }

    /// Sets `step`, for the next `run`.
    pub(crate) fn set(&self, step: Step<T>) {
        *self.0.locked() = Some(step);
    }

    /// Runs the step set on `on`, once, outside the lock: a step may call what runs it.
    pub(crate) fn run(&self, on: &T) {
        let step = self.0.locked().take();
        if let Some(step) = step {
            step(on);
        }
    }
}

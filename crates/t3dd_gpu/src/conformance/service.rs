//! A service point of a device played outside the module: what the suite plays between the
//! creation of its objects and their first use, so that a realization whose resources are
//! resident only after the service point that follows their creation is played as a game
//! plays it. Off the image; nothing is allocated in this layer.

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::time::Instant;

use crate::device::GpuDevice;
use crate::model::error::GpuError;
use crate::retire::ServiceReport;
use crate::submit::{BackgroundState, BackgroundSubmit};

/// Plays one service point of `device`, in the order of that of the module: the deposits
/// drained, the objects served, the upload ring served and its background regions opened, the
/// deposits reread, its end. Off the image. Never two at once on a device: a call while one
/// runs is refused.
///
/// # Errors
///
/// `gpu.usage_mismatch` on a device a module serves: its service points are the module's; and
/// for a call while another service point outside the module runs on the device.
pub fn service_point(device: &GpuDevice) -> Result<ServiceReport, GpuError> {
    if device.objects.requester.is_some() {
        return Err(GpuError::UsageMismatch {
            what: "a service point outside the module, on a device a module serves",
        });
    }
    let Some(_running) = RunningPoint::take(&device.background.outside_point) else {
        return Err(GpuError::UsageMismatch {
            what: "a service point outside the module while another runs on the device",
        });
    };
    device.drain_every_queue();
    let report = device.serve_objects();
    let _ = device.serve_upload_ring(false);
    device.reread_every_queue();
    device.end_service_point();
    Ok(report)
}

/// What became of `submit` on `device`, which no module serves: queued behind a token held, or taken
/// by a drain that ran as it entered, it is no failure and leaves at a service point, played here
/// until it left, for at most `limit` (`Pending`: still queued). Off the image.
///
/// # Errors
///
/// The device does not know the ticket (`GpuDevice::background_state`).
pub fn state_once_left(
    device: &GpuDevice,
    submit: BackgroundSubmit,
    limit: Duration,
) -> Result<BackgroundState, GpuError> {
    let ticket = match submit {
        BackgroundSubmit::Submitted(point) => return Ok(BackgroundState::Submitted(point)),
        BackgroundSubmit::Queued(ticket) => ticket,
    };
    let started = Instant::now();
    loop {
        let state = device.background_state(ticket)?;
        if state != BackgroundState::Pending || started.elapsed() >= limit {
            return Ok(state);
        }
        // Refused while another runs, which drains the queue as well.
        let _ = service_point(device);
        std::thread::yield_now();
    }
}

/// The flag of a service point outside the module that runs, held: given back when it falls,
/// a panic of the service point included, so that a later call is never refused for it.
struct RunningPoint<'a>(&'a AtomicBool);

impl<'a> RunningPoint<'a> {
    /// Takes `running`: `None` when a service point holds it already.
    fn take(running: &'a AtomicBool) -> Option<Self> {
        // Acquire: the point that ran before gave the flag back after its end (release).
        running
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()
            .map(|_| Self(running))
    }
}

impl Drop for RunningPoint<'_> {
    fn drop(&mut self) {
        // Release: what the service point did comes before the flag given back.
        self.0.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::tests::{buffer, words};
    use crate::queue::QueueRole;
    use crate::retire::tests::reference;
    use crate::tape::format::{BufferCopy, BufferRange, BufferRef};
    use crate::tape::recorder::{PassHeader, PassRegion};

    /// A device opened on the reference backend, as the tests of a
    /// realization open theirs: no module serves it.
    fn opened() -> GpuDevice {
        crate::conformance::open_reference()
            .unwrap_or_else(|error| panic!("the device opens: {error}"))
    }

    #[test]
    fn a_second_service_point_at_once_is_refused() {
        let device = opened();
        // One running on the device: a second is refused, never taken for one that ran.
        device
            .background
            .outside_point
            .store(true, core::sync::atomic::Ordering::SeqCst);
        assert!(matches!(
            service_point(&device),
            Err(GpuError::UsageMismatch { .. })
        ));
        device
            .background
            .outside_point
            .store(false, core::sync::atomic::Ordering::SeqCst);
        assert!(service_point(&device).is_ok());
    }

    #[test]
    fn the_flag_of_a_running_point_falls_with_a_panic() {
        let running = core::sync::atomic::AtomicBool::new(false);
        let unwound = std::panic::catch_unwind(|| {
            let Some(_held) = RunningPoint::take(&running) else {
                return;
            };
            panic!("a service point that panics");
        });
        assert!(unwound.is_err());
        assert!(!running.load(core::sync::atomic::Ordering::SeqCst));
        assert!(RunningPoint::take(&running).is_some());
    }

    /// A submission queued behind a token held is no failure: it stays queued while the token is
    /// held, then leaves, and its bytes arrive.
    #[test]
    fn a_submission_queued_is_followed_until_it_leaves() {
        const HELD: u32 = 0x0BAD_F00D;
        let device = opened();
        let to = buffer(&device, 1);
        let tape = crate::encode::tests::copy_tape(
            &device,
            &PassHeader::main(1, PassRegion::without()),
            |pass| {
                pass.fill_buffer(
                    BufferRange {
                        buffer: BufferRef::Buffer(to),
                        offset: 0,
                        bytes: 4,
                    },
                    HELD,
                );
            },
        );
        let main = device.queues().native(QueueRole::Main);
        reference(&device).hold_token(main, true);
        let queued = device
            .submit_background(QueueRole::Main, &[&tape], &[], None)
            .unwrap_or_else(|error| panic!("a submission: {error}"));
        assert!(matches!(queued, BackgroundSubmit::Queued(_)));
        let held = state_once_left(&device, queued, Duration::ZERO);
        assert!(matches!(held, Ok(BackgroundState::Pending)), "{held:?}");
        reference(&device).hold_token(main, false);
        let limit = crate::test_support::TEST_DEVICE_WAIT_LIMIT;
        let left = state_once_left(&device, queued, limit);
        assert!(
            matches!(left, Ok(BackgroundState::Submitted(_))),
            "{left:?}"
        );
        assert_eq!(words(&device, to), [HELD], "the bytes arrived");
    }

    #[test]
    fn a_service_point_outside_the_module_opens_background_regions() {
        let device = opened();
        let to = buffer(&device, 1);
        // No service point yet: no background region is ready.
        assert!(matches!(
            device.begin_background_region(),
            Err(GpuError::UploadRegionBusy { .. })
        ));
        assert!(service_point(&device).is_ok());
        let mut leased = device
            .begin_background_region()
            .unwrap_or_else(|error| panic!("a region opened by the service point: {error}"));
        let header = PassHeader::main(1, leased.pass_region());
        let mut pass = device
            .begin_copy(&header)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        let sent = pass
            .upload(4, &mut |bytes| {
                assert!(bytes.write(0, &0x0BAD_F00D_u32.to_le_bytes()).is_ok());
            })
            .unwrap_or_else(|error| panic!("an upload into the lease: {error}"));
        pass.copy_buffer(&BufferCopy {
            from: sent,
            to,
            to_offset: 0,
        });
        let tape = pass
            .finish()
            .unwrap_or_else(|error| panic!("a tape: {error}"));
        let submitted = device.submit_background(QueueRole::Main, &[&tape], &[], Some(&mut leased));
        assert!(matches!(submitted, Ok(BackgroundSubmit::Submitted(_))));
        assert_eq!(words(&device, to), [0x0BAD_F00D], "the bytes sent arrived");
    }
}

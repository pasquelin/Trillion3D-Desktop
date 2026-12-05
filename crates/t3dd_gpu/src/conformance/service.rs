//! A service point of a device played outside the module: what the suite plays between the
//! creation of its objects and their first use, so that a realization whose resources are
//! resident only after the service point that follows their creation is played as a game
//! plays it. Off the image; nothing is allocated in this layer.

use core::sync::atomic::Ordering;

use crate::device::GpuDevice;
use crate::model::error::GpuError;
use crate::retire::ServiceReport;

/// Plays one service point of `device`, in the order of that of the module: the deposits
/// drained, the objects served, the upload ring served and its background regions opened, the
/// deposits reread, its end. Off the image. A second call while one runs on the same device
/// returns at once, as `GpuDevice::serve_objects` does: never two service points at once on a
/// device.
///
/// # Errors
///
/// `gpu.usage_mismatch` on a device a module serves: its service points are the module's.
pub fn service_point(device: &GpuDevice) -> Result<ServiceReport, GpuError> {
    if device.objects.requester.is_some() {
        return Err(GpuError::UsageMismatch {
            what: "a service point outside the module, on a device a module serves",
        });
    }
    let running = &device.background.outside_point;
    // Acquire: the call that ran before gave the flag back after its end (release).
    if running
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        return Ok(ServiceReport::default());
    }
    device.drain_every_queue();
    let report = device.serve_objects();
    let _ = device.serve_upload_ring(false);
    device.reread_every_queue();
    device.end_service_point();
    running.store(false, Ordering::Release);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{BackendOptions, DeviceOptions};
    use crate::encode::tests::{buffer, words};
    use crate::queue::QueueRole;
    use crate::reference::{REFERENCE_ADAPTER, REFERENCE_REALIZATION};
    use crate::submit::BackgroundSubmit;
    use crate::system::GpuSystem;
    use crate::tape::format::BufferCopy;
    use crate::tape::recorder::PassHeader;

    /// A device opened by `GpuSystem::open` on the reference backend, as the tests of a
    /// realization open theirs: no module serves it.
    fn opened() -> GpuDevice {
        let backend = (REFERENCE_REALIZATION.make)(&BackendOptions::default())
            .unwrap_or_else(|error| panic!("the reference backend: {error}"));
        GpuSystem::new(backend, None)
            .and_then(|mut system| system.open(REFERENCE_ADAPTER, &DeviceOptions::default()))
            .unwrap_or_else(|error| panic!("the device opens: {error}"))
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
        let header = PassHeader {
            pass: 1,
            queue: QueueRole::Main,
            region: leased.pass_region(),
            accesses: &[],
        };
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

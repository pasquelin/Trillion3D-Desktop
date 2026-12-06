//! The present of a surface (§3.20): its device lent for the call, a small submission of its
//! own on the main queue, after the deposits of the image. Each refusal comes before any native
//! call, the image held: dropped, the `SurfaceImage` marks its case, and the next acquisition
//! gives it again. No allocation: the list of one place is the surface's, reserved at its
//! creation.

use t3dd_base::{FrameIndex, Nanos};

use crate::backend::submit::{BatchKind, HeadCuts, NativeBatch};
use crate::backend::surface::{CopiedOutput, FinalStep};
use crate::device::GpuDevice;
use crate::handle_table::Resolved;
use crate::model::error::GpuError;
use crate::model::handles::TextureId;
use crate::queue::QueueRole;
use crate::queue::timeline::TimelinePoint;
use crate::surface::times::PresentTicket;
use crate::surface::{GpuSurface, SurfaceImage};
use crate::tape::format::{HandleKind, HandleWord};
use crate::watch::image_thread;

/// Fixed (format): the capability the paths that need the acquired image as a target name,
/// refused by their name until it is written.
pub(crate) const ACQUIRED_IMAGE_TARGET: &str = "acquired_image_target";

impl GpuSurface {
    /// Presents `image`: on `copy`, the copy of `output` into the acquired image, ordered after
    /// the last write of `output` that `step` gives, in a small submission of its own on the
    /// main queue of `device`, lent for the call, after the deposits of the image; the output
    /// is given back in the layout of that write. `frame` is the number of the image of the
    /// engine the ticket and the time of presentation carry; `target`, the time aimed at.
    ///
    /// # Errors
    ///
    /// Before any native call, the image held (`present` consumed it: acquire again, which gives
    /// it back at once, then present): `gpu.background_in_frame` on a thread of the image;
    /// `gpu.wrong_device` for another device; `gpu.stale_handle` for an image of another
    /// surface or an output gone; `gpu.usage_mismatch` for a step of another path than the
    /// surface's; `gpu.path_blocked` on `compose` and `direct`, whose acquired image as a
    /// target is not written yet; `gpu.queue_busy` when the token or the flag of the main queue
    /// is held while images are deposited; what the encoding refused. What the realization
    /// refused, the image held by it, but `gpu.surface.image_stale` (let go) and an image of a
    /// chain passed (retired); `gpu.queue_busy` at the submission, the list thrown away, the
    /// image held.
    pub fn present(
        &mut self,
        device: &GpuDevice,
        frame: FrameIndex,
        output: TextureId,
        image: SurfaceImage,
        step: FinalStep<'_>,
        target: Option<Nanos>,
    ) -> Result<PresentTicket, GpuError> {
        if let Some(thread) = image_thread() {
            return Err(GpuError::BackgroundInFrame { thread });
        }
        self.check_device(device)?;
        if !image.is_of(&self.marks) {
            return Err(GpuError::StaleHandle {
                object: "image of another surface",
            });
        }
        let last_write = match step {
            _ if step.path() != self.path => {
                return Err(GpuError::UsageMismatch {
                    what: "a final step of another path than the surface's",
                });
            }
            FinalStep::Copy { last_write } => last_write,
            FinalStep::Compose(_) | FinalStep::Direct => {
                return Err(GpuError::PathBlocked {
                    capability: ACQUIRED_IMAGE_TARGET,
                    reason: "the acquired image as a target is not written yet",
                });
            }
        };
        let word = HandleWord::of(HandleKind::Texture, output.raw());
        let Resolved::Live(slot) = device.handles().resolve(word) else {
            return Err(GpuError::StaleHandle {
                object: "output texture",
            });
        };
        let main = device.queues().native(QueueRole::Main);
        device.drain_before_own(main)?;
        let backend = device.backend_ref();
        let mut batch = NativeBatch::empty(BatchKind::Background, main);
        let report = backend.encode(&[], &device.handles(), 0, HeadCuts::NONE, &mut batch);
        if let Some(error) = report.refused {
            self.throw_away(device, batch);
            return Err(error);
        }
        let chain_image = image.disarm();
        let kept = self.backend.present(
            &self.target,
            &mut batch,
            frame,
            chain_image,
            Some(CopiedOutput { slot, last_write }),
            target,
        );
        let target = match kept {
            Ok(target) => target,
            Err(error) => {
                self.throw_away(device, batch);
                return Err(error);
            }
        };
        if self.list.push(batch).is_err() {
            // Never: the list of one place is emptied by each submission and each throwing.
            return Err(GpuError::QueueBusy);
        }
        let submitted = backend.submit(main, &mut self.list, &[]);
        if matches!(submitted, Err(GpuError::QueueBusy)) {
            // The list left as it was: thrown away, which gives the image back, held.
            let _ = backend.discard(&mut self.list);
        }
        // Whoever gave the token back rereads the deposits of the queue.
        device.reread_after_token(main);
        let value = submitted?;
        // The service armed on its own value: the point of service that comes once the card
        // reached it gives its background reserve back, never asked before it can.
        device.arm_service_at(main, value);
        let counters = self.backend.counters();
        self.table
            .write_present(self.record, output.raw(), frame, &counters);
        Ok(PresentTicket {
            frame,
            point: TimelinePoint {
                role: QueueRole::Main,
                value,
            },
            target,
        })
    }

    /// Throws `batch` away, unsubmitted, through the list of one place: its native batch
    /// closed, its case given back.
    fn throw_away(&mut self, device: &GpuDevice, batch: NativeBatch) {
        if batch.is_empty() {
            return;
        }
        if self.list.push(batch).is_ok() {
            let _ = device.backend_ref().discard(&mut self.list);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use core::num::NonZeroU32;
    use core::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    use t3dd_base::{ErrorCode, FrameIndex, HasErrorCode};
    use t3dd_tasks::{
        AttachedRole, Band, CoreOccupancy, TaskContext, TaskKind, TaskPayload, TaskTraits,
    };

    use crate::backend::DeviceOptions;
    use crate::backend::surface::{FinalStep, SurfaceDesc};
    use crate::device::GpuDevice;
    use crate::model::error::codes;
    use crate::model::handles::TextureId;
    use crate::queue::QueueRole;
    use crate::reference::CopyStep;
    use crate::retire::tests::{SurfaceProbe, device, device_probing_surfaces, reference};
    use crate::surface::tests::{COPIED, NO_WAIT, acquired, desc, output, surface, surface_of};
    use crate::surface::{GpuSurface, SurfaceImage};
    use crate::tape::cut::{AccessMask, Layout, StageMask, SubresourceRange};
    use crate::tape::recorder::{PassHeader, PassRecorder, PassRegion};
    use crate::watch::tests::{Outcome, scheduler};

    /// Fixed (test): the bound of a step of a test.
    pub(crate) const BOUND: Duration = Duration::from_secs(5);

    /// What a thread of the image gets of a surface: the codes of `acquire`,
    /// `wait_frame_latency` and `present`.
    type Codes = [Option<ErrorCode>; 3];

    /// The three calls on `surface` of `device`, `image` given to `present`.
    fn three_calls(
        surface: &mut GpuSurface,
        device: &GpuDevice,
        target: TextureId,
        image: SurfaceImage,
    ) -> Codes {
        [
            surface
                .acquire(device, NO_WAIT)
                .err()
                .map(|error| error.code()),
            surface
                .wait_frame_latency(NO_WAIT)
                .err()
                .map(|error| error.code()),
            surface
                .present(device, FrameIndex(1), target, image, COPIED, None)
                .err()
                .map(|error| error.code()),
        ]
    }

    /// What a task of the frame band takes and gives back: the surface, its device, its
    /// output, an image acquired, then the codes it got.
    type FrameWork = (GpuSurface, Arc<GpuDevice>, TextureId, SurfaceImage);
    static FRAME_WORK: Mutex<Option<FrameWork>> = Mutex::new(None);
    static FRAME_CODES: Mutex<Option<(Codes, GpuSurface)>> = Mutex::new(None);

    fn calls_in_frame_task(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
        let work = FRAME_WORK.lock().ok().and_then(|mut held| held.take());
        if let Some((mut surface, device, target, image)) = work {
            let codes = three_calls(&mut surface, &device, target, image);
            if let Ok(mut held) = FRAME_CODES.lock() {
                *held = Some((codes, surface));
            }
        }
    }

    static CALLS_IN_FRAME_TASK: TaskKind = TaskKind {
        name: "gpu.test.surface_calls_in_frame_task",
        run: calls_in_frame_task,
    };

    /// The codes a thread of the image must get.
    const REFUSED: Codes = [
        Some(codes::WAIT_IN_FRAME),
        Some(codes::WAIT_IN_FRAME),
        Some(codes::BACKGROUND_IN_FRAME),
    ];

    #[test]
    fn acquire_never_inside_encoding() -> Outcome {
        let scheduler = scheduler()?;
        let (device, calls) =
            device_probing_surfaces(SurfaceProbe::Forward, &DeviceOptions::default());
        let device = Arc::new(device);
        let mut surface = surface_of(&device, 3);
        let target = output(&device, 1);
        let mut images = (0..3).map(|_| acquired(&mut surface, &device));
        let mut image = || images.next().ok_or("an image");
        let (first, second, third) = (image()?, image()?, image()?);
        let before = calls.load(Ordering::SeqCst);
        // A frame worker.
        let (sender, receiver) = mpsc::channel();
        let on_worker = Arc::clone(&device);
        scheduler.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_ctx| {
                let mut surface = surface;
                let codes = three_calls(&mut surface, &on_worker, target, first);
                let _ = sender.send((codes, surface));
            }),
        )?;
        let (codes, mut surface) = receiver.recv_timeout(BOUND)?;
        assert_eq!(codes, REFUSED, "on a frame worker");
        // The conductor.
        let conductor =
            scheduler.attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)?;
        assert_eq!(
            three_calls(&mut surface, &device, target, second),
            REFUSED,
            "on the conductor"
        );
        drop(conductor);
        // A task of the frame band an attached participant plays at its pump.
        *FRAME_WORK.lock().map_err(|_| "poisoned")? =
            Some((surface, Arc::clone(&device), target, third));
        let mut participant = scheduler.attach_current_thread(
            AttachedRole::Participant("gpu.test.surface"),
            CoreOccupancy::Sleeping,
        )?;
        let to = participant.id().ok_or("the participant has no identity")?;
        scheduler.spawn_fixed_to(to, &CALLS_IN_FRAME_TASK, TaskPayload([0; 4]), Band::Frame)?;
        let started = std::time::Instant::now();
        let mut played = None;
        while played.is_none() && started.elapsed() < BOUND {
            // A refusal cannot come (this thread is in no task); `?` fails the test if it does.
            participant.pump(t3dd_base::NanoDuration(1_000_000))?;
            played = FRAME_CODES.lock().ok().and_then(|mut held| held.take());
        }
        drop(participant);
        let (codes, surface) = played.ok_or("the task of the frame band did not run")?;
        assert_eq!(codes, REFUSED, "on a task of the frame bands");
        // The realization was never called; the images dropped are held, given back at the
        // next turn on a thread of the standard library.
        assert_eq!(calls.load(Ordering::SeqCst), before);
        drop(surface);
        drop(device);
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn configure_lowers_images_within_the_creation_count() {
        let (device, calls) =
            device_probing_surfaces(SurfaceProbe::Forward, &DeviceOptions::default());
        let mut surface = surface_of(&device, 3);
        let listed = |surface: &GpuSurface| {
            surface
                .snapshot()
                .map(|record| (record.images, record.cases))
        };
        let asking = |images: u32| SurfaceDesc {
            images: NonZeroU32::new(images),
            ..desc()
        };
        assert_eq!(surface.configure(&device, &asking(2)), Ok(()));
        assert_eq!(listed(&surface), Some((2, 3)));
        // A recreation keeps the number in service.
        assert_eq!(surface.recreate(&device, desc().extent), Ok(()));
        assert_eq!(listed(&surface), Some((2, 3)));
        assert_eq!(surface.configure(&device, &asking(3)), Ok(()));
        assert_eq!(listed(&surface), Some((3, 3)));
        // Past the images of the creation: refused, nothing changed, the message saying the
        // number of the creation and that the surface is to be made again; the realization is
        // not called.
        let before = calls.load(Ordering::SeqCst);
        let refused = surface.configure(&device, &asking(4));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            before,
            "no call of the realization"
        );
        assert_eq!(
            refused.map_err(|error| error.code()),
            Err(codes::INVALID_DESCRIPTION)
        );
        let said = refused
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(
            said.contains("the 3 the surface was made with")
                && said.contains("make the surface again"),
            "{said}"
        );
        assert_eq!(listed(&surface), Some((3, 3)));
    }

    #[test]
    fn copy_is_cut_from_the_last_write_of_its_output() {
        let device = device(&DeviceOptions::default());
        let mut surface = surface(&device);
        let target = output(&device, 11);
        let image = acquired(&mut surface, &device);
        let ticket = surface.present(&device, FrameIndex(1), target, image, COPIED, None);
        assert!(ticket.is_ok());
        let whole = SubresourceRange {
            first_mip: 0,
            mips: 1,
            first_layer: 0,
            layers: 1,
        };
        assert_eq!(
            reference(&device).last_copy_steps(),
            Some([
                CopyStep::Stages {
                    before: StageMask::COLOR_OUTPUT,
                    after: StageMask::COPY,
                    before_access: AccessMask::COLOR_WRITE,
                    after_access: AccessMask::COPY_READ,
                },
                CopyStep::Layout {
                    range: whole,
                    from: Layout::ColorTarget,
                    to: Layout::CopySource,
                },
                CopyStep::Copy,
                CopyStep::Stages {
                    before: StageMask::COPY,
                    after: StageMask::COPY,
                    before_access: AccessMask(0),
                    after_access: AccessMask(0),
                },
                CopyStep::Layout {
                    range: whole,
                    from: Layout::CopySource,
                    to: Layout::ColorTarget,
                },
            ])
        );
        // The step of another path: refused, the image held and given back next.
        let header = PassHeader {
            pass: 1,
            queue: QueueRole::Main,
            region: PassRegion::without(),
            accesses: &[],
        };
        let tape = device
            .begin_copy(&header)
            .and_then(PassRecorder::finish)
            .unwrap_or_else(|error| panic!("a tape: {error}"));
        let image = acquired(&mut surface, &device);
        let case = image.image.case;
        let refused = surface.present(
            &device,
            FrameIndex(2),
            target,
            image,
            FinalStep::Compose(&tape),
            None,
        );
        assert_eq!(
            refused.map(drop).map_err(|error| error.code()),
            Err(codes::USAGE_MISMATCH)
        );
        assert_eq!(acquired(&mut surface, &device).image.case, case);
    }

    #[test]
    fn a_surface_refuses_another_device() {
        let (device, calls) =
            device_probing_surfaces(SurfaceProbe::Forward, &DeviceOptions::default());
        let (other, _) = device_probing_surfaces(SurfaceProbe::Forward, &DeviceOptions::default());
        let mut surface = surface(&device);
        let target = output(&device, 2);
        let image = acquired(&mut surface, &device);
        let before = calls.load(Ordering::SeqCst);
        let code = |error: crate::model::error::GpuError| error.code();
        assert_eq!(
            surface.acquire(&other, NO_WAIT).map(drop).map_err(code),
            Err(codes::WRONG_DEVICE)
        );
        assert_eq!(
            surface.configure(&other, &desc()).map_err(code),
            Err(codes::WRONG_DEVICE)
        );
        assert_eq!(
            surface.recreate(&other, desc().extent).map_err(code),
            Err(codes::WRONG_DEVICE)
        );
        assert_eq!(
            surface
                .present(&other, FrameIndex(1), target, image, COPIED, None)
                .map(drop)
                .map_err(code),
            Err(codes::WRONG_DEVICE)
        );
        assert_eq!(
            calls.load(Ordering::SeqCst),
            before,
            "the realization is not called"
        );
    }
}

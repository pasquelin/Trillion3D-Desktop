//! The card: the buffers of the bench, its pipelines, and a submission timed from its deposit to
//! its end.

use std::time::{Duration, Instant};

use t3dd_alloc::{MemoryAccount, declare_account};
use t3dd_collections::intern;
use t3dd_gpu::conformance::{NO_ADAPTER_AT_THE_FLOOR, open_auto_device, service_point};
use t3dd_gpu::{
    AccessMask, BackgroundSubmit, BufferDesc, BufferId, BufferRange, BufferRef, BufferUsage,
    DeviceOptions, FixedState, GpuDevice, MemoryKind, PassHeader, PassRecorder, PieceUse,
    PipelineDesc, PipelineFallbacks, PipelineId, PipelineKind, PipelineReads, PipelineState,
    PrimitiveKind, QueueRole, RasterState, ReadOutcome, ReadSource, ReadbackRing, ResourceState,
    SealedArtifact, StageEntry, StageMask, SyncCut, TARGET_SHAPE_COLORS, TargetBlend, TargetShape,
    ViewDesc, ViewResource, WRITE_ALL,
};
use t3dd_shader_package::{PackageBytes, read_package};

/// Fixed (format): the threads of a group, as the shaders write them.
pub const GROUP: u32 = 64;
/// Fixed (format): the bytes of an element, four reals.
const ELEMENT_BYTES: u64 = 16;
/// Fixed (format): the bytes of the block of pushed data of `work.slang`.
const PUSH_BYTES: u32 = 32;
/// Fixed (structure): the cases of the ring of reading back: one reading at a time.
const READ_SLOTS: u32 = 1;

/// The writes of a computation made visible to the next one.
const COMPUTE_TO_COMPUTE: SyncCut = SyncCut::Stages {
    before: StageMask::COMPUTE,
    after: StageMask::COMPUTE,
    before_access: AccessMask::SHADER_WRITE,
    after_access: AccessMask::SHADER_READ.with(AccessMask::SHADER_WRITE),
};

/// The writes of a computation made visible to the reading back.
const COMPUTE_TO_COPY: SyncCut = SyncCut::Stages {
    before: StageMask::COMPUTE,
    after: StageMask::COPY,
    before_access: AccessMask::SHADER_WRITE,
    after_access: AccessMask::COPY_READ,
};

/// A buffer of elements and its rank in the table of the resources.
#[derive(Clone, Copy)]
pub struct Elements {
    buffer: BufferId,
    /// Its rank.
    pub rank: u32,
}

/// A device of Metal.
pub struct Card {
    device: GpuDevice,
    ring: ReadbackRing,
    account: MemoryAccount,
    elements: u32,
    limit: Duration,
}

/// The text of a refusal of the layer.
fn said(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}

impl Card {
    /// The device, for buffers of `elements` elements; each wait lasts at most `limit`.
    pub fn open(elements: u32, limit: Duration) -> Result<Self, String> {
        let device = open_auto_device(&t3dd_gpu_metal::REALIZATION, &DeviceOptions::default())
            .map_err(said)?
            .ok_or(NO_ADAPTER_AT_THE_FLOOR)?;
        let ring = device
            .create_readback_ring(READ_SLOTS, u64::from(elements) * ELEMENT_BYTES)
            .map_err(said)?;
        let account = declare_account("bench.shaders").map_err(said)?;
        let card = Self {
            device,
            ring,
            account,
            elements,
            limit,
        };
        card.served("the rings", &mut || {
            card.device.upload_ring().background_regions() > 0 && card.ring.is_ready(&card.device)
        })?;
        Ok(card)
    }

    /// Waits until `done`, a service point of the device before each look.
    fn served(&self, what: &str, done: &mut dyn FnMut() -> bool) -> Result<(), String> {
        let start = Instant::now();
        loop {
            service_point(&self.device).map_err(said)?;
            if done() {
                return Ok(());
            }
            if start.elapsed() > self.limit {
                return Err(format!("{what}: not in {:?}", self.limit));
            }
            std::hint::spin_loop();
        }
    }

    /// A buffer of the elements of the bench, resident.
    pub fn elements(&self) -> Result<Elements, String> {
        let desc = BufferDesc {
            bytes: u64::from(self.elements) * ELEMENT_BYTES,
            kind: MemoryKind::Device,
            usage: BufferUsage::SHADER_READ
                .with(BufferUsage::SHADER_WRITE)
                .with(BufferUsage::COPY_SOURCE),
            account: self.account,
            name: intern("bench.elements").map_err(said)?,
        };
        let buffer = self.device.create_buffer(&desc, None).map_err(said)?;
        self.served("a buffer", &mut || {
            self.device.buffer_state(buffer) == ResourceState::Ready
        })?;
        let view = ViewDesc {
            resource: ViewResource::Buffer(buffer),
            writable: true,
        };
        let mut rank = None;
        self.served("a view", &mut || {
            rank = self.device.create_view(&view).ok().map(|view| view.index());
            rank.is_some()
        })?;
        let rank = rank.ok_or("a view without a rank")?.0;
        Ok(Elements { buffer, rank })
    }

    /// The pipeline of the computation `case`, the one artifact of `package`.
    pub fn pipeline(&self, package: &PackageBytes, case: &str) -> Result<PipelineId, String> {
        let read = read_package(package).map_err(said)?;
        let verified = self
            .device
            .verify_package(read.signed_table(), read.signature())
            .map_err(said)?;
        let index = read
            .recipes()
            .first()
            .and_then(|recipe| recipe.variants.first())
            .and_then(|variant| variant.stages.first())
            .ok_or("a package without a computation")?
            .artifact
            .to_native();
        let artifact = usize::try_from(index)
            .ok()
            .and_then(|index| read.artifacts().get(index))
            .ok_or("a package without its artifact")?;
        let entry = intern(case).map_err(said)?;
        let made = self.device.create_pipeline_now(&PipelineDesc {
            name: entry,
            kind: PipelineKind::Compute {
                kernel: StageEntry {
                    artifact: SealedArtifact {
                        bytes: &artifact.bytes,
                        package: &verified,
                        index,
                    },
                    entry,
                },
                group: [GROUP, 1, 1],
            },
            constants: &[],
            fixed: FixedState {
                raster: RasterState::default(),
                depth: None,
                stencil: None,
                blend: [TargetBlend {
                    blend: None,
                    write_mask: WRITE_ALL,
                }; TARGET_SHAPE_COLORS],
                topology: PrimitiveKind::Triangles,
                samples: 1,
                alpha_to_coverage: false,
            },
            targets: TargetShape::Flexible,
            push_bytes: PUSH_BYTES,
            reads: PipelineReads::default(),
            pieces: PieceUse::Whole,
            fallbacks: PipelineFallbacks::default(),
            account: self.account,
        });
        match self.device.pipeline_state(made) {
            PipelineState::Ready => Ok(made),
            other => Err(format!("{case}: its pipeline is {other:?}")),
        }
    }

    /// Submits the pass `record` fills and waits for its end: the time from the deposit to the end
    /// seen.
    fn submit(
        &self,
        copies: bool,
        record: &mut dyn FnMut(&mut PassRecorder<'_>) -> Result<(), String>,
    ) -> Result<Duration, String> {
        let device = &self.device;
        let mut lease = None;
        self.served("a region of the ring", &mut || {
            lease = device.begin_background_region().ok();
            lease.is_some()
        })?;
        let mut lease = lease.ok_or("no region of the ring")?;
        let header = PassHeader::main(1, lease.pass_region());
        let mut pass = if copies {
            device.begin_copy(&header)
        } else {
            device.begin_compute(&header)
        }
        .map_err(said)?;
        record(&mut pass)?;
        let tape = pass.finish().map_err(said)?;
        let start = Instant::now();
        let submitted = device
            .submit_background(QueueRole::Main, &[&tape], &[], Some(&mut lease))
            .map_err(said)?;
        let BackgroundSubmit::Submitted(point) = submitted else {
            return Err("the tape is not submitted".to_owned());
        };
        drop(lease);
        self.served("the end of the card", &mut || {
            device.completed(QueueRole::Main) >= point.value
        })?;
        Ok(start.elapsed())
    }

    /// Computes `dispatches` times `elements` elements with `pipeline`, one computation after the
    /// other: the time of the whole.
    pub fn compute(
        &self,
        pipeline: PipelineId,
        push: [u32; 6],
        elements: u32,
        dispatches: u32,
    ) -> Result<Duration, String> {
        let mut words = [0; 8];
        words[..push.len()].copy_from_slice(&push);
        let block = words.map(u32::to_le_bytes).concat();
        self.submit(false, &mut |pass| {
            pass.set_pipeline(pipeline)
                .and_then(|()| pass.push_data(&block))
                .map_err(said)?;
            for _ in 0..dispatches {
                pass.cuts(&[COMPUTE_TO_COMPUTE]);
                pass.dispatch([elements.div_ceil(GROUP), 1, 1]);
            }
            Ok(())
        })
    }

    /// The reals of `from`.
    pub fn read(&self, from: Elements) -> Result<Vec<f32>, String> {
        let mut ticket = None;
        self.submit(true, &mut |pass| {
            pass.cuts(&[COMPUTE_TO_COPY]);
            let range = BufferRange {
                buffer: BufferRef::Buffer(from.buffer),
                offset: 0,
                bytes: u64::from(self.elements) * ELEMENT_BYTES,
            };
            ticket = Some(
                pass.read_back(&self.ring, ReadSource::Buffer(range))
                    .map_err(said)?,
            );
            Ok(())
        })?;
        let mut reals = Vec::new();
        let mut failure = None;
        self.served("the reading back", &mut || {
            let Some(waiting) = ticket.take() else {
                return true;
            };
            let outcome = self.ring.try_take(&self.device, waiting, &mut |bytes| {
                reals.extend(
                    bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|word| f32::from_le_bytes(*word)),
                );
            });
            match outcome {
                Ok(ReadOutcome::NotYet(again)) => {
                    ticket = Some(again);
                    return false;
                }
                Ok(ReadOutcome::Ready) => {}
                Ok(other) => failure = Some(said(other)),
                Err(refused) => failure = Some(said(refused.error)),
            }
            true
        })?;
        failure.map_or(Ok(reals), Err)
    }
}

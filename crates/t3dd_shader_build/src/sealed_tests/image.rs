//! The variant with branches against the specialized ones, on the card
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/003-porte-de-chargement-repli-et-paquets.md`
//! §3.9): the same image, within the tolerance of its target. The image is computed into two
//! buffers, its steps of 8 bits and its reals, read back whole.

use core::time::Duration;

use t3dd_alloc::{MemoryAccount, declare_account};
use t3dd_base::test_support::{TEST_WAIT_LIMIT, TestFolder, until_within};
use t3dd_collections::{NameId, intern};
use t3dd_gpu::conformance::{NO_ADAPTER_AT_THE_FLOOR, open_auto_device, service_point};
use t3dd_gpu::{
    AccessMask, BackgroundSubmit, BufferCopy, BufferDesc, BufferId, BufferRange, BufferRef,
    BufferUsage, DeviceOptions, FixedState, GpuDevice, MemoryKind, PassHeader, PassRecorder,
    PieceUse, PipelineDesc, PipelineFallbacks, PipelineId, PipelineKind, PipelineReads,
    PipelineState, PrimitiveKind, QueueRole, RasterState, ReadOutcome, ReadSource, ReadbackRing,
    ResourceState, SealedArtifact, StageEntry, StageMask, SyncCut, TARGET_SHAPE_COLORS,
    TargetBlend, TargetShape, ViewDesc, ViewResource, WRITE_ALL,
};
use t3dd_shader_package::read_package;

use super::chain::{package, trial};
use crate::tests::Outcome;
use crate::variants::BRANCHING_AXIS;

/// Fixed (test): the sides of the image, and its pixels.
const SIZE: [u32; 2] = [96, 64];
const PIXELS: u32 = SIZE[0] * SIZE[1];
/// Fixed (format): the threads of a group along each side, as `paint.slang` writes them.
const GROUP: u32 = 8;
/// Fixed (format): the values of the axis `curve`, as `manifest.toml` writes them.
const CURVES: u32 = 3;
/// Fixed (format): the bytes of a word.
const WORD_BYTES: u32 = 4;
/// Fixed (format): the bytes of the block of pushed data of `paint.slang`.
const PUSH_BYTES: u32 = 32;
/// Fixed (test): the words of the reals of a pixel.
const REALS: u32 = 4;
/// Fixed (test): the cases of the ring of reading back.
const READ_SLOTS: u32 = 2;
/// Fixed (test): the tolerance of a target of 8 bits, in steps (`shader.check.branching_tolerance`).
const STEPS: u32 = 1;
/// Fixed (test): the tolerance of a target of reals (`shader.check.branching_tolerance_relative`).
const RELATIVE: f32 = 1.0 / 1024.0;
/// Fixed (format): under it, the smallest normal real of 16 bits, a difference is measured as it is.
const FLOOR: f32 = 1.0 / 16_384.0;

/// The writes of the processor made visible to the computation.
const COPY_TO_COMPUTE: SyncCut = SyncCut::Stages {
    before: StageMask::COPY,
    after: StageMask::COMPUTE,
    before_access: AccessMask::COPY_WRITE,
    after_access: AccessMask::SHADER_READ.with(AccessMask::SHADER_WRITE),
};

/// The writes of the computation made visible to the reading back.
const COMPUTE_TO_COPY: SyncCut = SyncCut::Stages {
    before: StageMask::COMPUTE,
    after: StageMask::COPY,
    before_access: AccessMask::SHADER_WRITE,
    after_access: AccessMask::COPY_READ,
};

/// The pipeline of the computation `entry` of `artifact`, of the block of `paint.slang`.
pub(super) fn computation(
    artifact: SealedArtifact<'_>,
    entry: NameId,
    account: MemoryAccount,
) -> PipelineDesc<'_> {
    PipelineDesc {
        name: entry,
        kind: PipelineKind::Compute {
            kernel: StageEntry { artifact, entry },
            group: [GROUP, GROUP, 1],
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
        account,
    }
}

/// An image: its steps of 8 bits per channel, and its reals.
struct Image {
    steps: Vec<u8>,
    reals: Vec<f32>,
}

/// Waits until `done`, a service point of `device` before each look.
fn served(device: &GpuDevice, what: &str, done: &mut dyn FnMut() -> bool) {
    let came = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        let _served = service_point(device);
        done()
    });
    assert!(came, "{what}");
}

/// A device of Metal with its ring of reading back.
struct Card {
    device: GpuDevice,
    ring: ReadbackRing,
    account: MemoryAccount,
}

impl Card {
    /// `None`, said "skipped", without an adapter at the floor.
    fn open() -> Outcome<Option<Self>> {
        let opened = open_auto_device(&t3dd_gpu_metal::REALIZATION, &DeviceOptions::default())?;
        let Some(device) = opened else {
            eprintln!("skipped: {NO_ADAPTER_AT_THE_FLOOR}");
            return Ok(None);
        };
        let bytes = PIXELS * REALS * WORD_BYTES;
        let ring = device.create_readback_ring(READ_SLOTS, u64::from(bytes))?;
        served(&device, "the rings are made", &mut || {
            device.upload_ring().background_regions() > 0 && ring.is_ready(&device)
        });
        let account = declare_account("test.shader_build").map_err(|error| format!("{error:?}"))?;
        Ok(Some(Self {
            device,
            ring,
            account,
        }))
    }

    /// A buffer of `words` words, resident, and its rank in the table of the resources.
    fn buffer(&self, words: u32) -> Outcome<(BufferId, u32)> {
        let device = &self.device;
        let desc = BufferDesc {
            bytes: u64::from(words * WORD_BYTES),
            kind: MemoryKind::Device,
            usage: BufferUsage::SHADER_READ
                .with(BufferUsage::SHADER_WRITE)
                .with(BufferUsage::COPY_SOURCE)
                .with(BufferUsage::COPY_DESTINATION),
            account: self.account,
            name: intern("trial").map_err(|error| format!("{error:?}"))?,
        };
        let buffer = device.create_buffer(&desc, None)?;
        served(device, "the buffer is resident", &mut || {
            device.buffer_state(buffer) == ResourceState::Ready
        });
        let view = ViewDesc {
            resource: ViewResource::Buffer(buffer),
            writable: true,
        };
        let mut rank = None;
        served(device, "the view is made", &mut || {
            rank = device.create_view(&view).ok().map(|view| view.index());
            rank.is_some()
        });
        Ok((buffer, rank.ok_or("a rank")?.0))
    }

    /// Submits the pass `record` fills, and waits for the card.
    fn submit(&self, copies: bool, record: &mut dyn FnMut(&mut PassRecorder<'_>)) -> Outcome {
        let device = &self.device;
        let mut lease = None;
        served(device, "a region of the ring", &mut || {
            lease = device.begin_background_region().ok();
            lease.is_some()
        });
        let mut lease = lease.ok_or("a region")?;
        let header = PassHeader::main(1, lease.pass_region());
        let mut pass = if copies {
            device.begin_copy(&header)?
        } else {
            device.begin_compute(&header)?
        };
        record(&mut pass);
        let tape = pass.finish()?;
        let submitted =
            device.submit_background(QueueRole::Main, &[&tape], &[], Some(&mut lease))?;
        let BackgroundSubmit::Submitted(point) = submitted else {
            return Err("the tape is submitted".into());
        };
        drop(lease);
        served(device, "the card ends", &mut || {
            device.completed(QueueRole::Main) >= point.value
        });
        Ok(())
    }

    /// Writes `bytes` at the start of `buffer`.
    fn write(&self, buffer: BufferId, bytes: &[u8]) -> Outcome {
        let mut refused = None;
        self.submit(true, &mut |pass| {
            let uploaded = pass.upload(bytes.len(), &mut |slice| {
                // The slice holds exactly the bytes asked: the write is never refused.
                let _written = slice.write(0, bytes);
            });
            match uploaded {
                Ok(from) => pass.copy_buffer(&BufferCopy {
                    from,
                    to: buffer,
                    to_offset: 0,
                }),
                Err(error) => refused = Some(error),
            }
        })?;
        refused.map_or(Ok(()), |error| Err(error.into()))
    }

    /// The first `words` words of `buffer`.
    fn read(&self, buffer: BufferId, words: u32) -> Outcome<Vec<[u8; 4]>> {
        let mut asked = None;
        self.submit(true, &mut |pass| {
            pass.cuts(&[COMPUTE_TO_COPY]);
            let from = BufferRange {
                buffer: BufferRef::Buffer(buffer),
                offset: 0,
                bytes: u64::from(words * WORD_BYTES),
            };
            asked = Some(pass.read_back(&self.ring, ReadSource::Buffer(from)));
        })?;
        let mut ticket = Some(asked.ok_or("a reading back")??);
        let mut read = Vec::new();
        let mut failure = None;
        served(&self.device, "the reading back is taken", &mut || {
            let Some(waiting) = ticket.take() else {
                return true;
            };
            let outcome = self.ring.try_take(&self.device, waiting, &mut |bytes| {
                read.extend_from_slice(bytes.as_chunks::<4>().0);
            });
            match outcome {
                Ok(ReadOutcome::NotYet(again)) => {
                    ticket = Some(again);
                    false
                }
                Ok(ReadOutcome::Ready) => true,
                Ok(other) => {
                    failure = Some(format!("{other:?}"));
                    true
                }
                Err(refused) => {
                    failure = Some(format!("{:?}", refused.error));
                    true
                }
            }
        });
        failure.map_or(Ok(read), |failure| Err(failure.into()))
    }

    /// The image the pipeline computes, the axis given as pushed data too.
    fn image(&self, pipeline: PipelineId, curve: u32) -> Outcome<Image> {
        let (steps, steps_rank) = self.buffer(PIXELS)?;
        let (reals, reals_rank) = self.buffer(PIXELS * REALS)?;
        // `Tint`: its colour, its strength, then the columns of its matrix.
        let tint: [f32; 20] = [
            0.9, 0.4, 0.1, 0.35, //
            0.8, 0.1, 0.0, 0.0, //
            0.1, 0.7, 0.2, 0.0, //
            0.1, 0.2, 0.8, 0.0, //
            0.02, 0.01, 0.03, 1.0,
        ];
        let (tints, tints_rank) = self.buffer(t3dd_base::saturated_u32(tint.len()))?;
        self.write(tints, &tint.map(f32::to_le_bytes).concat())?;
        let push = [
            SIZE[0], SIZE[1], steps_rank, reals_rank, tints_rank, curve, 0, 0,
        ]
        .map(u32::to_le_bytes)
        .concat();
        let mut recorded = Ok(());
        self.submit(false, &mut |pass| {
            pass.cuts(&[COPY_TO_COMPUTE]);
            recorded = pass
                .set_pipeline(pipeline)
                .and_then(|()| pass.push_data(&push));
            pass.dispatch([SIZE[0].div_ceil(GROUP), SIZE[1].div_ceil(GROUP), 1]);
        })?;
        recorded?;
        Ok(Image {
            steps: self.read(steps, PIXELS)?.concat(),
            reals: self
                .read(reals, PIXELS * REALS)?
                .into_iter()
                .map(f32::from_le_bytes)
                .collect(),
        })
    }
}

/// For each value of the axis `curve`, the image of its specialized variant and that of the variant
/// with branches; `None` when the machine cannot compute them, said "skipped".
fn images(label: &str) -> Outcome<Option<Vec<[Image; 2]>>> {
    let folder = TestFolder::new(label);
    let Some(request) = trial(folder.path()) else {
        return Ok(None);
    };
    let bytes = package(&request)?;
    let read = read_package(&bytes)?;
    let Some(card) = Card::open()? else {
        return Ok(None);
    };
    let verified = card
        .device
        .verify_package(read.signed_table(), read.signature())?;
    let recipe = read
        .recipes()
        .iter()
        .find(|recipe| recipe.name.as_str() == "trial.paint")
        .ok_or("the recipe")?;
    let entry = intern("paint").map_err(|error| format!("{error:?}"))?;
    let pipeline = |variant: usize| -> Outcome<PipelineId> {
        let index = recipe.variants[variant].stages[0].artifact.to_native();
        let artifact = SealedArtifact {
            bytes: &read.artifacts()[usize::try_from(index)?].bytes,
            package: &verified,
            index,
        };
        let made = card
            .device
            .create_pipeline_now(&computation(artifact, entry, card.account));
        assert_eq!(card.device.pipeline_state(made), PipelineState::Ready);
        Ok(made)
    };
    let branching = usize::try_from(recipe.branching.to_native())?;
    assert_eq!(branching, usize::try_from(CURVES)?);
    assert!(
        recipe
            .axes
            .iter()
            .any(|axis| axis.name.as_str() == BRANCHING_AXIS)
    );
    let with_branches = pipeline(branching)?;
    let mut images = Vec::new();
    for curve in 0..CURVES {
        let specialized = pipeline(usize::try_from(curve)?)?;
        images.push([
            card.image(specialized, curve)?,
            card.image(with_branches, curve)?,
        ]);
    }
    Ok(Some(images))
}

/// Whether two reals of a target are the same within the tolerance: relative above the floor,
/// absolute under it.
fn same_real(one: f32, other: f32) -> bool {
    let scale = one.abs().max(other.abs()).max(FLOOR);
    (one - other).abs() <= scale * RELATIVE
}

/// The variant with branches gives, on a target of 8 bits, the image of each specialized one within
/// one step per channel; the three images differ from one another. Faults: an axis given to the
/// wrong field of the pushed data, every image that of the first value; the variant with branches
/// compiled at a value.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn branching_matches_specialized_image() -> Outcome {
    let Some(images) = images("sealed-branching")? else {
        return Ok(());
    };
    for (curve, [specialized, branching]) in images.iter().enumerate() {
        let far = specialized
            .steps
            .iter()
            .zip(&branching.steps)
            .filter(|(one, other)| u32::from(one.abs_diff(**other)) > STEPS);
        assert_eq!(far.count(), 0, "the channels too far, curve {curve}");
    }
    assert!(images[0][0].steps != images[1][0].steps);
    assert!(images[1][0].steps != images[2][0].steps);
    Ok(())
}

/// On a target of reals the difference is measured against the value: a bright one may differ by
/// more than a dark one, and a dark one is not lost. Faults: one absolute bound for every value, a
/// light of 8 refused for its last bit and a wrong dark one taken.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn float_targets_compared_with_relative_tolerance() -> Outcome {
    assert!(same_real(8.0, 8.0 + 8.0 * RELATIVE * 0.5));
    assert!(!same_real(8.0, 8.0 + 8.0 * RELATIVE * 2.0));
    assert!(!same_real(0.001, 0.0015));
    assert!(same_real(0.0, FLOOR * RELATIVE * 0.5));
    let Some(images) = images("sealed-reals")? else {
        return Ok(());
    };
    for (curve, [specialized, branching]) in images.iter().enumerate() {
        let far = specialized
            .reals
            .iter()
            .zip(&branching.reals)
            .find(|(one, other)| !same_real(**one, **other));
        assert_eq!(far, None, "curve {curve}");
        let brightest = specialized.reals.iter().copied().fold(0.0, f32::max);
        assert!(
            brightest > 1.0,
            "the target holds more than one: {brightest}"
        );
    }
    Ok(())
}

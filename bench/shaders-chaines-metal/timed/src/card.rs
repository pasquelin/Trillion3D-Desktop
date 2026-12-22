//! The card: the buffers of the bench, its pipelines, and a submission timed from its deposit to
//! its end.

use std::time::Duration;

use t3dd_collections::intern;
use t3dd_gpu::conformance::{NO_ADAPTER_AT_THE_FLOOR, ServedCard};
use t3dd_gpu::{
    AccessMask, BufferId, FixedState, PieceUse, PipelineDesc, PipelineFallbacks, PipelineId,
    PipelineKind, PipelineReads, PipelineState, PrimitiveKind, RasterState, SealedArtifact,
    StageEntry, StageMask, SyncCut, TARGET_SHAPE_COLORS, TargetBlend, TargetShape, WRITE_ALL,
};
use t3dd_shader_package::{PackageBytes, read_package};

/// Fixed (structure): the words `WorkPush` gives the shaders of the bench, its filling left out.
const PUSH_FIELDS: usize = 6;

/// Fixed (structure): the words of the whole of `WorkPush`.
const PUSH_WORDS: usize = 8;

/// Fixed (format): the threads of a group, as the shaders write them.
pub const GROUP: u32 = 64;
/// Fixed (format): the bytes of an element, four reals.
const ELEMENT_BYTES: u32 = 16;
/// Fixed (format): the bytes of the block of pushed data of `work.slang`.
const PUSH_BYTES: u32 = 32;

/// The writes of a computation made visible to the next one.
const COMPUTE_TO_COMPUTE: SyncCut = SyncCut::Stages {
    before: StageMask::COMPUTE,
    after: StageMask::COMPUTE,
    before_access: AccessMask::SHADER_WRITE,
    after_access: AccessMask::SHADER_READ.with(AccessMask::SHADER_WRITE),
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
    served: ServedCard,
    bytes: u64,
}

/// The text of a refusal of the layer.
fn said(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}

impl Card {
    /// The device, for buffers of `elements` elements; each wait lasts at most `limit`.
    pub fn open(elements: u32, limit: Duration) -> Result<Self, String> {
        let bytes = elements
            .checked_mul(ELEMENT_BYTES)
            .ok_or("more elements than one reading back holds")?;
        let realization = &t3dd_gpu_metal::REALIZATION;
        let served = ServedCard::open(realization, "bench.shaders", bytes, limit)?
            .ok_or(NO_ADAPTER_AT_THE_FLOOR)?;
        Ok(Self {
            served,
            bytes: u64::from(bytes),
        })
    }

    /// A buffer of the elements of the bench, resident.
    pub fn elements(&self) -> Result<Elements, String> {
        let (buffer, rank) = self.served.buffer(self.bytes)?;
        Ok(Elements {
            buffer,
            rank: rank.0,
        })
    }

    /// The pipeline of the computation `case`, the one artifact of `package`.
    pub fn pipeline(&self, package: &PackageBytes, case: &str) -> Result<PipelineId, String> {
        let read = read_package(package).map_err(said)?;
        let device = self.served.device();
        let verified = device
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
        let made = device.create_pipeline_now(&PipelineDesc {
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
            account: self.served.account(),
        });
        match device.pipeline_state(made) {
            PipelineState::Ready => Ok(made),
            other => Err(format!("{case}: its pipeline is {other:?}")),
        }
    }

    /// Computes `dispatches` times `elements` elements with `pipeline`, one computation after the
    /// other: the time of the whole.
    pub fn compute(
        &self,
        pipeline: PipelineId,
        push: [u32; PUSH_FIELDS],
        elements: u32,
        dispatches: u32,
    ) -> Result<Duration, String> {
        let mut words = [0; PUSH_WORDS];
        words[..push.len()].copy_from_slice(&push);
        let block = words.map(u32::to_le_bytes).concat();
        self.served.compute(&mut |pass| {
            pass.set_pipeline(pipeline)?;
            pass.push_data(&block)?;
            for _ in 0..dispatches {
                pass.cuts(&[COMPUTE_TO_COMPUTE]);
                pass.dispatch([elements.div_ceil(GROUP), 1, 1]);
            }
            Ok(())
        })
    }

    /// The reals of `from`.
    pub fn read(&self, from: Elements) -> Result<Vec<f32>, String> {
        let bytes = self.served.read(from.buffer, self.bytes)?;
        let words = bytes.as_chunks::<{ size_of::<f32>() }>().0.iter();
        Ok(words.map(|word| f32::from_le_bytes(*word)).collect())
    }
}

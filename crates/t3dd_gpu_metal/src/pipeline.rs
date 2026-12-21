//! The pipelines of render and of compute under Metal (`009-gpu-lectures-gpu-vers-processeur-ex.md`
//! §3.14; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8 (a); `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
//! lines 2 and 3; spec `331-carte-graphique-metal-dessin-et-calcul` points 3 to 6): a package of
//! shaders verified by the boundary, whose proof the layer's package carries; a pipeline made from
//! its sealed artifacts by the compiler of Metal 4, or by the device under Metal 3, the permission
//! of the indirect command buffers asked, on a work of service of the module, never on a worker of
//! the image; its state of depth made with it from its fixed state, one per comparison and write
//! for the device.
//!
//! A pipeline lives in the table of the native objects of the device, as a buffer does: the layer
//! names it by its slot, retires and releases it as any object, and the encoding finds there the
//! slot of the boundary and how it is posed (its state of depth, its faces culled, its winding and
//! its bias of depth), read once per pose, without a lock.

use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_gpu::{
    CompareOp, CullMode, FillMode, FrontFace, GpuError, NativeSlot, PipelineDesc, PipelineKind,
    SIGNATURE_BYTES, SealedArtifact, StageEntry, TARGET_SHAPE_COLORS, TargetShape, VerifiedPackage,
};
use t3dd_metal_bridge as bridge;

use crate::device::{MetalDevice, blocked, refusal};
use crate::table::Native;

/// For the tests: each pipeline asked of the realization, by its name, and the thread its creation
/// ran on, so that a test sees that it ran on a worker of service, never on one of the image
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8 (d), `pipeline_is_made_off_the_workers_of_the_image`).
#[cfg(test)]
pub(crate) static MADE_ON: Mutex<Vec<(t3dd_collections::NameId, Option<String>)>> =
    Mutex::new(Vec::new());

/// How a pipeline is posed in a pass, besides its object: what the encoding reads at its pose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PipelinePose {
    /// A pipeline of render: its state of depth, none for a pipeline that tests no depth, and the
    /// state of the rasterizer its fixed state gives.
    Render(RenderPose),
    /// A pipeline of compute: its group of threads is the boundary's.
    Compute,
}

/// How a pipeline of render is posed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RenderPose {
    /// The state of depth posed with it.
    pub(crate) depth: Option<bridge::NativeSlot>,
    /// The faces not drawn.
    pub(crate) cull: bridge::CullFaces,
    /// The winding of the front faces.
    pub(crate) front: bridge::FrontWinding,
    /// The bias of depth: the constant, the slope, the clamp.
    pub(crate) bias: [f32; bridge::DEPTH_BIAS_VALUES],
}

/// Fixed (structure): the comparisons of depth, the eight of [`CompareOp`], each at its rank among
/// the states of depth: written here, so that no rank follows the order the type is declared in.
const COMPARISONS: [CompareOp; 8] = [
    CompareOp::Never,
    CompareOp::Less,
    CompareOp::Equal,
    CompareOp::LessEqual,
    CompareOp::Greater,
    CompareOp::NotEqual,
    CompareOp::GreaterEqual,
    CompareOp::Always,
];

/// Fixed (structure): the writes of a state of depth: written or not.
const DEPTH_WRITES: usize = 2;

/// Fixed (structure): the states of depth a device makes at most: one per comparison, written or
/// not. A state of stencil is never made before the lot `metal-gabarit-echantillons`. The boundary
/// counts them with the pipelines: it is opened with this room more than `gpu.objects.max_pipelines`.
pub(crate) const DEPTH_STATES: usize = COMPARISONS.len() * DEPTH_WRITES;

/// The rank of the state of depth of `op` and `write`: the place of `op` in [`COMPARISONS`], then
/// whether it writes; `None` for a comparison the table leaves out. Read at the creation of a
/// pipeline alone.
fn depth_rank(op: CompareOp, write: bool) -> Option<usize> {
    let place = COMPARISONS.iter().position(|known| *known == op)?;
    Some(place * DEPTH_WRITES + usize::from(write))
}

/// The states of depth of a device: made at the first pipeline that asks one, then shared by every
/// pipeline of the same comparison and write, kept as long as the device (at most
/// [`DEPTH_STATES`], in the room the boundary holds for them past `gpu.objects.max_pipelines`). Behind a lock
/// taken by a creation alone, off the image; the encoding reads the slot its pipeline keeps.
#[derive(Debug, Default)]
pub(crate) struct DepthStates {
    made: Mutex<[Option<bridge::NativeSlot>; DEPTH_STATES]>,
}

impl DepthStates {
    /// The state of depth of `compare` and `write`, made by `device` the first time.
    fn of(
        &self,
        device: &bridge::BridgeDevice,
        compare: CompareOp,
        write: bool,
    ) -> Result<bridge::NativeSlot, GpuError> {
        let mut made = self.made.locked();
        let held = depth_rank(compare, write)
            .and_then(|rank| made.get_mut(rank))
            .ok_or(GpuError::InvalidDescription {
                reason: "a comparison of depth outside the eight",
            })?;
        if let Some(slot) = *held {
            return Ok(slot);
        }
        let slot = device
            .create_depth_stencil(&bridge::DepthStencilDesc {
                compare,
                write,
                stencil: None,
            })
            .map_err(refusal)?;
        *held = Some(slot);
        Ok(slot)
    }
}

/// The pipelines of a device alive, from their making to their release, held to
/// `gpu.objects.max_pipelines` alone: the states of depth they share are not counted. One atomic
/// word, written by a creation and by a release, off the image.
#[derive(Debug, Default)]
pub(crate) struct PipelineCount {
    alive: AtomicU32,
}

impl PipelineCount {
    /// One pipeline more, within `most`: `gpu.table_full`, naming the setting, past it.
    fn take(&self, most: u32) -> Result<(), GpuError> {
        self.alive
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |alive| {
                (alive < most).then_some(alive + 1)
            })
            .map(drop)
            .map_err(|_| pipelines_full(most))
    }

    /// One pipeline less: given back, or never made.
    pub(crate) fn give(&self) {
        self.alive.fetch_sub(1, Ordering::Relaxed);
    }
}

/// The refusal of a pipeline past `most`, the bound `gpu.objects.max_pipelines` sets.
const fn pipelines_full(most: u32) -> GpuError {
    GpuError::TableFull {
        table: "pipelines",
        capacity: most,
        setting: t3dd_gpu::GpuHandleSettings::MAX_PIPELINES_NAME,
    }
}

/// The package of the boundary a package of the layer proves: its own proof, or none.
fn proof_of(package: &VerifiedPackage) -> Option<&bridge::VerifiedPackage> {
    package.proof().downcast_ref()
}

/// The artifact `artifact` as the boundary takes it: refused (`gpu.artifact_unsealed`) when its
/// package does not carry the proof of the boundary.
fn sealed<'a>(artifact: &SealedArtifact<'a>) -> Result<bridge::SealedArtifact<'a>, GpuError> {
    let package = proof_of(artifact.package).ok_or(GpuError::ArtifactUnsealed {
        artifact: Some(artifact.index),
    })?;
    Ok(bridge::SealedArtifact {
        bytes: artifact.bytes,
        package,
        index: artifact.index,
    })
}

/// The function of the stage `stage`, as the boundary takes it.
fn entry_of<'a>(stage: &StageEntry<'a>) -> Result<bridge::ShaderEntry<'a>, GpuError> {
    Ok(bridge::ShaderEntry {
        artifact: sealed(&stage.artifact)?,
        function: stage.entry.text(),
    })
}

/// What the fixed state of a pipeline asks that the boundary does not pose yet, refused by its
/// capability before any native call: a fill by lines, a clamp of depth, the coverage of alpha.
fn unposed(desc: &PipelineDesc<'_>) -> Option<GpuError> {
    let fixed = &desc.fixed;
    if fixed.raster.fill == FillMode::Lines {
        return Some(blocked("fill_by_lines"));
    }
    if fixed.raster.depth_clamp {
        return Some(blocked("depth_clamp"));
    }
    if fixed.alpha_to_coverage {
        return Some(blocked("alpha_to_coverage"));
    }
    if !desc.constants.is_empty() {
        return Some(blocked("function_constants"));
    }
    // The layer refuses a stencil before any realization that does not make it; the boundary
    // makes no format of depth and stencil before `metal-gabarit-echantillons`.
    if fixed.stencil.is_some() {
        return Some(GpuError::StencilOrSamplesUnsupported);
    }
    None
}

/// The pose of the rasterizer the fixed state of `desc` gives, and its state of depth.
fn render_pose(desc: &PipelineDesc<'_>, depth: Option<bridge::NativeSlot>) -> PipelinePose {
    let raster = &desc.fixed.raster;
    PipelinePose::Render(RenderPose {
        depth,
        cull: match raster.cull {
            CullMode::None => bridge::CullFaces::None,
            CullMode::Front => bridge::CullFaces::Front,
            CullMode::Back => bridge::CullFaces::Back,
        },
        front: match raster.front {
            FrontFace::CounterClockwise => bridge::FrontWinding::CounterClockwise,
            FrontFace::Clockwise => bridge::FrontWinding::Clockwise,
        },
        bias: [
            steps_as_float(raster.bias.constant),
            raster.bias.slope,
            raster.bias.clamp,
        ],
    })
}

/// The constant of a bias of depth, a count of the smallest steps of depth, as Metal takes it: a
/// float, exact for every count up to 2^24 steps in magnitude, far past any bias a pipeline asks,
/// rounded to the nearest float beyond.
fn steps_as_float(steps: i32) -> f32 {
    steps as f32
}

impl MetalDevice {
    /// Verifies the signed table of a package by the boundary (§3.14, F8): the package of the
    /// layer carries the boundary's own, its proof. Off the image, once per package.
    ///
    /// # Errors
    ///
    /// `gpu.artifact_unsealed`, as the boundary refuses it.
    pub(crate) fn verify_sealed(
        &self,
        table: &[u8],
        signature: &[u8; SIGNATURE_BYTES],
    ) -> Result<VerifiedPackage, GpuError> {
        let package = self
            .bridge()
            .verify_package(table, signature)
            .map_err(refusal)?;
        let artifacts = t3dd_base::saturated_u32(package.artifacts());
        Ok(VerifiedPackage::from_proof(
            t3dd_gpu::ContentHash(package.table_hash()),
            artifacts,
            Box::new(package),
        ))
    }

    /// Makes the pipeline `desc` describes (§3.14): its fixed state checked against what the
    /// boundary poses, each stage sealed by the proof of the boundary, then the pipeline and its
    /// state of depth made, the pipeline put in the table of the objects. On a work of service of
    /// the module, as one indivisible step: it allocates, and a creation of Metal takes from one to
    /// more than a hundred milliseconds.
    ///
    /// # Errors
    ///
    /// `gpu.artifact_unsealed`, `gpu.artifact_needs_unsupported`,
    /// `gpu.stencil_or_samples_unsupported`, `gpu.native_refused`, `gpu.invalid_description`;
    /// `gpu.path_blocked` for a pipeline of meshes or of tiles, made by `metal-pont-L2`, and for a
    /// fixed state the boundary does not pose yet; `gpu.table_full` past `gpu.objects.max_pipelines`.
    pub(crate) fn make_pipeline(&self, desc: &PipelineDesc<'_>) -> Result<NativeSlot, GpuError> {
        #[cfg(test)]
        MADE_ON
            .locked()
            .push((desc.name, std::thread::current().name().map(String::from)));
        if let Some(refused) = unposed(desc) {
            return Err(refused);
        }
        self.pipelines_alive.take(self.sizes.max_pipelines)?;
        // The table holds a cell per pipeline of the bound: never full for one counted.
        let made = self
            .objects()
            .reserve()
            .ok_or(pipelines_full(self.sizes.max_pipelines))
            .and_then(|rank| match self.make_native_pipeline(desc) {
                Ok((slot, pose)) => Ok(self.objects().fill(rank, Native::Pipeline { slot, pose })),
                Err(refused) => {
                    self.objects().unreserve(rank);
                    Err(refused)
                }
            });
        if made.is_err() {
            self.pipelines_alive.give();
        }
        made
    }

    /// The pipeline of the boundary `desc` describes, and its pose: its state of depth first,
    /// shared and kept by the device, so that a pipeline refused leaves nothing to give back.
    fn make_native_pipeline(
        &self,
        desc: &PipelineDesc<'_>,
    ) -> Result<(bridge::NativeSlot, PipelinePose), GpuError> {
        let label = desc.name.text();
        match &desc.kind {
            PipelineKind::Render { vertex, fragment } => {
                let TargetShape::Fixed { colors, depth } = desc.targets else {
                    return Err(GpuError::InvalidDescription {
                        reason: "a render pipeline without the formats of its targets",
                    });
                };
                let state = desc
                    .fixed
                    .depth
                    .map(|state| {
                        self.pipeline_states
                            .of(self.bridge(), state.compare, state.write)
                    })
                    .transpose()?;
                let mut targets = [bridge::ColorTargetState {
                    format: t3dd_gpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: 0,
                }; TARGET_SHAPE_COLORS];
                let mut count = 0;
                for ((target, format), blend) in targets
                    .iter_mut()
                    .zip(colors.iter().map_while(|format| *format))
                    .zip(desc.fixed.blend)
                {
                    *target = bridge::ColorTargetState {
                        format,
                        blend: blend.blend,
                        write_mask: blend.write_mask,
                    };
                    count += 1;
                }
                let made = self
                    .bridge()
                    .create_render_pipeline(&bridge::RenderPipelineDesc {
                        vertex: entry_of(vertex)?,
                        fragment: fragment.as_ref().map(entry_of).transpose()?,
                        colors: targets.get(..count).unwrap_or(&[]),
                        depth,
                        stencil: None,
                        samples: desc.fixed.samples,
                        primitive: desc.fixed.topology,
                        push_bytes: desc.push_bytes,
                        label,
                    })
                    .map_err(refusal)?;
                Ok((made, render_pose(desc, state)))
            }
            PipelineKind::Compute { kernel, group } => {
                let made = self
                    .bridge()
                    .create_compute_pipeline(&bridge::ComputePipelineDesc {
                        kernel: entry_of(kernel)?,
                        group_size: *group,
                        push_bytes: desc.push_bytes,
                        label,
                    })
                    .map_err(refusal)?;
                Ok((made, PipelinePose::Compute))
            }
            PipelineKind::Mesh { .. } => Err(blocked("mesh_pipeline")),
            PipelineKind::Tile { .. } => Err(blocked("tile_pipeline")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `each_comparison_has_its_own_rank` (spec `331-carte-graphique-metal-dessin-et-calcul`
    /// point 5): the rank of each comparison, written or not, is fixed, and the sixteen ranks fill
    /// the table of the states of depth, each once. Fault seen failing: the rank taken from the
    /// order [`CompareOp`] is declared in (`op as usize`), two of its cases swapped.
    #[test]
    fn each_comparison_has_its_own_rank() {
        for op in COMPARISONS {
            // Without a wildcard: a comparison added to the type does not build until its rank is
            // written here, beside the table that must hold it.
            let place = match op {
                CompareOp::Never => 0,
                CompareOp::Less => 1,
                CompareOp::Equal => 2,
                CompareOp::LessEqual => 3,
                CompareOp::Greater => 4,
                CompareOp::NotEqual => 5,
                CompareOp::GreaterEqual => 6,
                CompareOp::Always => 7,
            };
            let ranks = [false, true].map(|write| depth_rank(op, write));
            assert_eq!(ranks, [Some(2 * place), Some(2 * place + 1)], "{op:?}");
        }
    }
}

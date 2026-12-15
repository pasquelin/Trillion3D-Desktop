//! The form of a pipeline (`docs/design/gpu.md` §3.14, amendment 67 lines 2 and 3; the content
//! asked by `docs/design/shaders-et-pipelines.md` §3.4): what the module `shader` fills from a
//! recipe and the values of its axes, and what the layer gives a realization to make the native
//! object. Each stage is a sealed artifact: its bytes, the package whose signed table the
//! realization verified, and its index in that table.
//!
//! **The proof of a package** ([`VerifiedPackage`]) is made by a realization alone, from what its
//! boundary verified (`DeviceBackend::verify_package`): the value the layer carries holds that
//! proof, which only the boundary's own code makes (under Metal the boundary's own
//! `VerifiedPackage`, without a public constructor; on the reference backend its own seal), and a
//! realization trusts nothing else: a proof of another realization, or none, is refused
//! (`gpu.artifact_unsealed`). The layer itself never reads the bytes of an artifact.

use core::any::Any;
use core::fmt;
use std::sync::Arc;

use t3dd_alloc::MemoryAccount;
use t3dd_collections::{ContentHash, NameId};
use t3dd_gpu_words::{BlendState, GROUP_AXES, PathSet, PrimitiveKind, TextureFormat};

use crate::model::capability::GpuCapabilities;
use crate::model::handles::PipelineId;
use crate::model::path::Technique;

/// Fixed (structure): the most targets of color the shape of a pipeline holds: Direct3D 12 writes
/// 8 (`D3D12_SIMULTANEOUS_RENDER_TARGET_COUNT`), Metal 8 (*Metal Feature Set Tables*), and
/// Vulkan reads `maxColorAttachments`, of which the specification asks 4 at least
/// (`docs/design/gpu.md` amendment 67 line 2 (b)). A device that carries fewer is compared with
/// its own count (`GpuLimits::color_targets`).
pub const TARGET_SHAPE_COLORS: usize = 8;

/// [`TARGET_SHAPE_COLORS`] as the limits of a device count it.
pub(crate) const TARGET_SHAPE_COLORS_U32: u32 = {
    assert!(TARGET_SHAPE_COLORS <= u32::MAX as usize);
    TARGET_SHAPE_COLORS as u32
};

/// Fixed (format): the bytes of an Ed25519 signature (RFC 8032), which signs the table of a
/// package of shaders.
pub const SIGNATURE_BYTES: usize = 64;

/// A package of shaders whose signed table a realization verified (§3.14): the only proof that
/// an artifact may reach the driver. Known by the BLAKE3 hash of the bytes of its table, never by
/// a name the caller gives. Shared, never copied: the creation of a pipeline in the background
/// keeps the package its artifacts belong to while it runs; no `Clone`, no `Default`.
pub struct VerifiedPackage {
    seal: Arc<PackageSeal>,
}

/// What a verified package holds.
struct PackageSeal {
    /// The BLAKE3 hash of the bytes of its signed table.
    table_hash: ContentHash,
    /// The count of its artifacts.
    artifacts: u32,
    /// The proof of the boundary of the realization that verified it, which that realization
    /// alone reads back.
    proof: Box<dyn Any + Send + Sync>,
}

impl VerifiedPackage {
    /// The package a realization verified, carrying `proof`, the value its boundary made as it
    /// checked the signature (`DeviceBackend::verify_package`): `table_hash` and `artifacts` are
    /// what that proof says. The layer trusts the proof alone; a realization that is given back
    /// a package reads its proof by `proof` and refuses any other.
    pub fn from_proof(
        table_hash: ContentHash,
        artifacts: u32,
        proof: Box<dyn Any + Send + Sync>,
    ) -> Self {
        Self {
            seal: Arc::new(PackageSeal {
                table_hash,
                artifacts,
                proof,
            }),
        }
    }

    /// The BLAKE3 hash of the bytes of its signed table: what the package is known by.
    pub fn table_hash(&self) -> ContentHash {
        self.seal.table_hash
    }

    /// The count of its artifacts.
    pub fn artifacts(&self) -> u32 {
        self.seal.artifacts
    }

    /// The proof of the boundary that verified it: a realization downcasts it to its own type,
    /// and refuses a package whose proof is of another.
    pub fn proof(&self) -> &(dyn Any + Send + Sync) {
        self.seal.proof.as_ref()
    }

    /// The same package, shared with a creation of the background.
    pub(crate) fn share(&self) -> Self {
        Self {
            seal: Arc::clone(&self.seal),
        }
    }
}

impl fmt::Debug for VerifiedPackage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VerifiedPackage")
            .field("table_hash", &self.seal.table_hash)
            .field("artifacts", &self.seal.artifacts)
            .finish_non_exhaustive()
    }
}

/// An artifact of a verified package: its bytes, given from anywhere (a file, a download), the
/// package, and its index in the table. Nothing of it is trusted until the realization compares
/// its bytes with the table, at the creation of the pipeline.
#[derive(Clone, Copy, Debug)]
pub struct SealedArtifact<'p> {
    /// The bytes of the artifact, in the form of the API of the device.
    pub bytes: &'p [u8],
    /// The verified package it belongs to.
    pub package: &'p VerifiedPackage,
    /// Its index in the table of the package.
    pub index: u32,
}

/// A stage of a pipeline: a sealed artifact and the name of its entry point.
#[derive(Clone, Copy, Debug)]
pub struct StageEntry<'p> {
    /// The artifact.
    pub artifact: SealedArtifact<'p>,
    /// The name of its entry point.
    pub entry: NameId,
}

/// The sort of a pipeline, and its stages.
#[derive(Clone, Copy, Debug)]
pub enum PipelineKind<'p> {
    /// Drawn from vertices.
    Render {
        /// The stage of the vertices.
        vertex: StageEntry<'p>,
        /// The stage of the fragments, if any.
        fragment: Option<StageEntry<'p>>,
    },
    /// Drawn from meshes.
    Mesh {
        /// The stage of the tasks, if any.
        task: Option<StageEntry<'p>>,
        /// The stage of the meshes.
        mesh: StageEntry<'p>,
        /// The stage of the fragments, if any.
        fragment: Option<StageEntry<'p>>,
    },
    /// A computation.
    Compute {
        /// The kernel.
        kernel: StageEntry<'p>,
        /// The threads of one group, per axis.
        group: [u32; GROUP_AXES],
    },
    /// A stage that reads the memory of a tile (on a GPU that renders by tiles).
    Tile {
        /// The stage of the tile.
        tile: StageEntry<'p>,
    },
}

/// The sort of a pipeline, without its stages: what a replacement compares, what the commands
/// say.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PipelineSort {
    /// Drawn from vertices.
    Render,
    /// Drawn from meshes.
    Mesh,
    /// A computation.
    Compute,
    /// A stage of a tile.
    Tile,
}

impl PipelineSort {
    /// Its word, as the commands say it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Render => "render",
            Self::Mesh => "mesh",
            Self::Compute => "compute",
            Self::Tile => "tile",
        }
    }
}

/// Fixed (structure): the places of stage of a pipeline, the most a sort has: the tasks, the meshes
/// and the fragments.
pub(crate) const STAGE_SLOTS: usize = 3;

impl PipelineKind<'_> {
    /// Its sort.
    pub fn sort(&self) -> PipelineSort {
        match self {
            Self::Render { .. } => PipelineSort::Render,
            Self::Mesh { .. } => PipelineSort::Mesh,
            Self::Compute { .. } => PipelineSort::Compute,
            Self::Tile { .. } => PipelineSort::Tile,
        }
    }

    /// Its places of stage, in the order of the pipeline, `None` where it has none.
    pub(crate) fn stage_slots(&self) -> [Option<&StageEntry<'_>>; STAGE_SLOTS] {
        match self {
            Self::Render { vertex, fragment } => [Some(vertex), fragment.as_ref(), None],
            Self::Mesh {
                task,
                mesh,
                fragment,
            } => [task.as_ref(), Some(mesh), fragment.as_ref()],
            Self::Compute { kernel, .. } => [Some(kernel), None, None],
            Self::Tile { tile } => [Some(tile), None, None],
        }
    }

    /// Its stages, in the order of the pipeline: at most three.
    pub fn stages(&self) -> impl Iterator<Item = &StageEntry<'_>> {
        self.stage_slots().into_iter().flatten()
    }
}

/// The value of a constant a shader is specialized with: its identifier and its 32 bits.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ConstantValue {
    /// The identifier of the constant in the shader.
    pub id: u16,
    /// Its value, as its 32 bits.
    pub value: u32,
}

/// Which faces are not drawn.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum CullMode {
    /// Every face drawn.
    #[default]
    None,
    /// The faces turned to the eye are not drawn.
    Front,
    /// The faces turned away are not drawn.
    Back,
}

/// Which turn of its vertices makes a face turned to the eye.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum FrontFace {
    /// Counter-clockwise.
    #[default]
    CounterClockwise,
    /// Clockwise.
    Clockwise,
}

/// How a triangle is filled.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum FillMode {
    /// Filled.
    #[default]
    Solid,
    /// Its edges alone.
    Lines,
}

/// The bias added to the depth of a fragment.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct DepthBias {
    /// The constant part, in steps of the format of depth.
    pub constant: i32,
    /// The part that grows with the slope of the triangle.
    pub slope: f32,
    /// The largest bias, in absolute value; 0 for none.
    pub clamp: f32,
}

/// How a primitive is turned into fragments.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct RasterState {
    /// Which faces are not drawn.
    pub cull: CullMode,
    /// Which turn makes a face turned to the eye.
    pub front: FrontFace,
    /// How a triangle is filled.
    pub fill: FillMode,
    /// The bias of the depth.
    pub bias: DepthBias,
    /// Whether a fragment past the far or near plane is clamped rather than cut.
    pub depth_clamp: bool,
}

/// How two values are compared: the new one on the left.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum CompareOp {
    /// Never passes.
    Never,
    /// Less.
    Less,
    /// Equal.
    Equal,
    /// Less or equal.
    LessEqual,
    /// Greater.
    Greater,
    /// Not equal.
    NotEqual,
    /// Greater or equal.
    GreaterEqual,
    /// Always passes.
    #[default]
    Always,
}

/// The test of the depth.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct DepthState {
    /// How the depth of a fragment is compared with the one held.
    pub compare: CompareOp,
    /// Whether a fragment that passes writes its depth.
    pub write: bool,
}

/// What a stencil does to its value.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum StencilOp {
    /// Keeps it.
    #[default]
    Keep,
    /// Writes zero.
    Zero,
    /// Writes the reference.
    Replace,
    /// Adds one, up to its highest.
    IncrementClamp,
    /// Takes one, down to zero.
    DecrementClamp,
    /// Inverts its bits.
    Invert,
    /// Adds one, its highest wrapping to zero.
    IncrementWrap,
    /// Takes one, zero wrapping to its highest.
    DecrementWrap,
}

/// The test of the stencil of one sort of faces.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct StencilFace {
    /// How the reference is compared with the value held.
    pub compare: CompareOp,
    /// What a fragment that fails the stencil does.
    pub fail: StencilOp,
    /// What a fragment that passes the stencil and fails the depth does.
    pub depth_fail: StencilOp,
    /// What a fragment that passes both does.
    pub pass: StencilOp,
}

/// The test of the stencil.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct StencilState {
    /// Of the faces turned to the eye.
    pub front: StencilFace,
    /// Of the faces turned away.
    pub back: StencilFace,
    /// The bits read.
    pub read_mask: u8,
    /// The bits written.
    pub write_mask: u8,
}

/// The blending of one target of color, and the channels it writes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct TargetBlend {
    /// Its blending; none: the fragment replaces the value held.
    pub blend: Option<BlendState>,
    /// The channels written (`WRITE_RED` and the others, of `t3dd_gpu_words`).
    pub write_mask: u8,
}

/// The state a pipeline fixes: its rasterization, its tests of depth and stencil, the blending of
/// each target, its primitives and its samples (`shaders-et-pipelines.md` §3.4).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FixedState {
    /// How a primitive becomes fragments.
    pub raster: RasterState,
    /// The test of the depth; none: no test, no write.
    pub depth: Option<DepthState>,
    /// The test of the stencil; none: no test.
    pub stencil: Option<StencilState>,
    /// The blending of each target of color, in the order of the shape.
    pub blend: [TargetBlend; TARGET_SHAPE_COLORS],
    /// How the vertices of a draw are put together.
    pub topology: PrimitiveKind,
    /// The samples of a pixel, at least one.
    pub samples: u8,
    /// Whether the alpha of the first target decides which samples are covered.
    pub alpha_to_coverage: bool,
}

/// The targets a pipeline writes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TargetShape {
    /// These formats of color, in the order of the pass, `None` past the last, and this format of
    /// depth.
    Fixed {
        /// The formats of color.
        colors: [Option<TextureFormat>; TARGET_SHAPE_COLORS],
        /// The format of depth, if any.
        depth: Option<TextureFormat>,
    },
    /// Whatever the pass writes, its outputs mapped by the pass (the mapping of the outputs of a
    /// pass under Metal 4).
    Flexible,
}

impl TargetShape {
    /// The targets of color it writes: those of a fixed shape, packed from the first, none for a
    /// flexible one; `None` for a fixed shape with a target after a missing one, which no API
    /// reads the same.
    pub fn color_count(&self) -> Option<u32> {
        match self {
            Self::Fixed { colors, .. } => {
                let written = colors.iter().take_while(|color| color.is_some()).count();
                colors[written..]
                    .iter()
                    .all(Option::is_none)
                    .then(|| u32::try_from(written).unwrap_or(u32::MAX))
            }
            Self::Flexible => Some(0),
        }
    }
}

t3dd_base::define_flags! {
    /// The stages of a pipeline that read a field.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct ShaderStages(pub u8) {
        /// The stage of the vertices.
        VERTEX => "vertex",
        /// The stage of the fragments.
        FRAGMENT => "fragment",
        /// The stage of the tasks.
        TASK => "task",
        /// The stage of the meshes.
        MESH => "mesh",
        /// A kernel.
        COMPUTE => "compute",
        /// A stage of a tile.
        TILE => "tile",
    }
}

/// Where a field a pipeline may read lies.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FieldSource {
    /// In its block of pushed data.
    PushData,
    /// In a structure read by index, by its rank in `PipelineReads::layouts`.
    Structure(u16),
}

/// One field that is an index of a resource: whether the pipeline reads it, and by which stages.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ReadField {
    /// Where the field lies.
    pub source: FieldSource,
    /// Its rank in its block or its structure.
    pub field: u16,
    /// Whether the pipeline reads it.
    pub read: bool,
    /// The stages that read it.
    pub stages: ShaderStages,
}

/// What a pipeline reads of the indices of resources it is given: per field, read or not and by
/// which stages; and the hash of the layout of each structure read by index. What the graph of
/// rendering compiles its shapes against (`render-graph.md`). Shared, never copied: the layer
/// keeps it with the pipeline, the creation lends it to the realization, and `pipeline_reads`
/// gives it back, without an allocation.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct PipelineReads {
    /// The fields.
    pub fields: Arc<[ReadField]>,
    /// The hashes of the layouts of the structures read by index.
    pub layouts: Arc<[ContentHash]>,
}

/// Whether a pipeline is made whole or from pieces made apart (a part before the
/// rasterization, a part of the fragments), where the device carries pieces.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum PieceUse {
    /// Made whole.
    #[default]
    Whole,
    /// Made from pieces.
    Pieces,
}

/// The two fallbacks `shader` gives with a pipeline, which the layer keeps and gives back without
/// reading them: the variant of the recipe with branches, and the neutral matter of the family
/// and of the pass. Each, when given, a live pipeline of the same device.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct PipelineFallbacks {
    /// The variant with branches.
    pub branching: Option<PipelineId>,
    /// The neutral matter.
    pub neutral: Option<PipelineId>,
}

/// The description of a pipeline (`docs/design/gpu.md` amendment 67 line 2 (a)).
#[derive(Clone, Debug)]
pub struct PipelineDesc<'p> {
    /// Its name, for the tools.
    pub name: NameId,
    /// Its sort and its stages.
    pub kind: PipelineKind<'p>,
    /// The constants its shaders are specialized with.
    pub constants: &'p [ConstantValue],
    /// The state it fixes.
    pub fixed: FixedState,
    /// The targets it writes.
    pub targets: TargetShape,
    /// The bytes of its block of pushed data, at most `gpu.push_data_bytes`.
    pub push_bytes: u32,
    /// What it reads of the indices of resources.
    pub reads: PipelineReads,
    /// Whole or from pieces.
    pub pieces: PieceUse,
    /// Its two fallbacks.
    pub fallbacks: PipelineFallbacks,
    /// The account its memory counts against.
    pub account: MemoryAccount,
}

/// The paths a device turned on at its opening and those it carries, read once by
/// `GpuCapabilities::select`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) struct NeedsPaths {
    turned_on: PathSet,
    carried: PathSet,
}

impl GpuCapabilities {
    /// These capabilities with the paths they turned on and those they carry, walked once.
    pub(crate) fn with_needs_paths(mut self) -> Self {
        let turned_on = self.walk_turned_on();
        let carried = self.walk_carried(turned_on);
        self.needs_paths = NeedsPaths { turned_on, carried };
        self
    }

    /// The paths the device turned on at its opening: the path in use of each capability, what an
    /// artifact of shaders may need (§3.14). Read once, at the opening.
    pub fn turned_on_paths(&self) -> PathSet {
        self.needs_paths.turned_on
    }

    /// The paths the device carries, turned on or not: every link of every capability its
    /// profile reads in its column. Read once, at the opening.
    pub fn carried_paths(&self) -> PathSet {
        self.needs_paths.carried
    }

    /// The walk of the table for `turned_on_paths`.
    fn walk_turned_on(&self) -> PathSet {
        Technique::ALL
            .iter()
            .filter_map(|technique| self.path(*technique).path())
            .fold(PathSet::EMPTY, PathSet::with)
    }

    /// The walk of the table for `carried_paths`, with the paths `turned_on`.
    fn walk_carried(&self, turned_on: PathSet) -> PathSet {
        let profile = self.profile();
        Technique::ALL
            .iter()
            .flat_map(|technique| {
                let links = profile.links[technique.rank()];
                technique
                    .row()
                    .cell(profile.column)
                    .iter()
                    .enumerate()
                    .filter(move |(rank, _)| links.carries(*rank))
                    .map(|(_, link)| link.path)
            })
            .chain(turned_on.paths())
            .fold(PathSet::EMPTY, PathSet::with)
    }

    /// The paths of `needs`, what an artifact of shaders needs, the device has not turned on: those
    /// it does not carry, then those it carries turned off (forcible by `gpu.path.force` at the
    /// next opening). Both empty: the artifact may reach the driver. What a realization compares
    /// before any native call (§3.14, P119), off the image, at the creation.
    pub fn missing_needs(&self, needs: PathSet) -> (PathSet, PathSet) {
        let missing = needs.without(self.needs_paths.turned_on);
        let carried = self.needs_paths.carried;
        (missing.without(carried), missing.and(carried))
    }
}

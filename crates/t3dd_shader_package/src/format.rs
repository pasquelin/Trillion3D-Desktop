//! The archived types of a package of shaders (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/003-porte-de-chargement-repli-et-paquets.md` §3.10): one
//! package per API, written once by the tool that prepares the game and read in place by the
//! module `shader`. No timestamp anywhere: the identity of a package is the hash of its content,
//! and the same sources give the same bytes.
//!
//! A file of a package is a fixed header, then the archived form of [`Package`]. The fixed header
//! never changes with the archived types: a mark, the version of the format, and the BLAKE3 hash of
//! the archived form, so that a package of another version is said so before its archived form is
//! read, and a package changed after its writing is refused before it is read at all.
//!
//! The format names no type of the layer of the GPU (§3.1): the fixed state of a recipe and the
//! shape of its targets are records of their own, which the module `shader` turns into the
//! description of the layer when it declares the recipe; the capabilities an artifact needs are
//! names, in the signed table, which the boundary alone reads.

use rkyv::{Archive, Serialize};
use t3dd_collections::{CONTENT_HASH_BYTES, ContentHash};

/// Fixed (format): the bytes of the signature of the signed table, Ed25519 (RFC 8032).
pub const SIGNATURE_BYTES: usize = 64;

/// Fixed (format): the bits of the values of the axes of a variant (`AxisValues`, a word of 64
/// bits); a recipe whose axes need more is refused.
pub const AXIS_VALUE_BITS: u32 = u64::BITS;

/// Fixed (format): the stages of a pipeline, the most a sort has (tasks, meshes, fragments).
pub const STAGES_PER_PIPELINE: usize = 3;

/// Fixed (format): the axes of a group of threads of a computation (x, y, z).
pub const GROUP_AXES: usize = 3;

/// Fixed (format): the bits of `IndexField::stages`, one per stage: vertex, fragment, task, mesh,
/// compute, tile.
pub(crate) const INDEX_FIELD_STAGES: u8 = 0b11_1111;

/// A whole package of shaders for one API.
#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
pub struct Package {
    /// The head: version of the format, API, identity of the compiler.
    pub header: Header,
    /// The signed table and its signature, as the tool wrote them.
    pub seal: Seal,
    /// The bytes of each entry point, in the order of the signed table.
    pub artifacts: Vec<Artifact>,
    /// What the shaders read: shared structures, pushed data, fields that are indices.
    pub interfaces: Vec<Interface>,
    /// The recipes: their axes, kinds, fixed state, targets and variants.
    pub recipes: Vec<Recipe>,
    /// Every pipeline of the game for this API, with its statistics.
    pub inventory: Inventory,
    /// The archives of pipelines prepared off the game.
    pub archives: Vec<ArchiveRef>,
}

/// The head of a package. The version of the format is in the fixed header of the file, before
/// the archived form, where it can be read whatever the archived types of that version.
#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
pub struct Header {
    /// The API its artifacts are for.
    pub api: PackageApi,
    /// The identity of the compiler that made its artifacts (its name and version).
    pub compiler: String,
}

/// The API of the artifacts of a package.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[rkyv(derive(Debug, PartialEq, Eq))]
pub enum PackageApi {
    /// Metal libraries.
    Metal,
    /// SPIR-V modules.
    Vulkan,
    /// DXIL containers.
    Direct3d12,
    /// WGSL text, for the web export.
    WebGpu,
}

impl PackageApi {
    /// Its word, as the commands say it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Metal => "metal",
            Self::Vulkan => "vulkan",
            Self::Direct3d12 => "direct3d12",
            Self::WebGpu => "webgpu",
        }
    }
}

impl ArchivedPackageApi {
    /// The value it archives.
    pub const fn to_native(&self) -> PackageApi {
        match self {
            Self::Metal => PackageApi::Metal,
            Self::Vulkan => PackageApi::Vulkan,
            Self::Direct3d12 => PackageApi::Direct3d12,
            Self::WebGpu => PackageApi::WebGpu,
        }
    }
}

/// The signed table of a package, its bytes kept as the tool wrote them, and its signature.
#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
pub struct Seal {
    /// The bytes of the table (its form is in `t3dd_gpu_words::seal`).
    pub table: Vec<u8>,
    /// Its Ed25519 signature.
    pub signature: [u8; SIGNATURE_BYTES],
}

/// The stage of an entry point.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[rkyv(derive(Debug, PartialEq, Eq))]
pub enum Stage {
    /// Vertices.
    Vertex,
    /// Tasks, before meshes.
    Task,
    /// Meshes.
    Mesh,
    /// Fragments.
    Fragment,
    /// A kernel.
    Compute,
    /// A stage that reads the memory of a tile.
    Tile,
}

impl ArchivedStage {
    /// The value it archives.
    pub const fn to_native(&self) -> Stage {
        match self {
            Self::Vertex => Stage::Vertex,
            Self::Task => Stage::Task,
            Self::Mesh => Stage::Mesh,
            Self::Fragment => Stage::Fragment,
            Self::Compute => Stage::Compute,
            Self::Tile => Stage::Tile,
        }
    }
}

/// The bytes of one artifact for the API of its package: one or several entry points (a library
/// of Metal holds several).
#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
pub struct Artifact {
    /// Its bytes, in the form of the API.
    pub bytes: Vec<u8>,
    /// The rank of its interface in `Package::interfaces`.
    pub interface: u32,
}

/// A structure shared between shader and Rust: its name and the hash of its layout.
#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
pub struct SharedStructure {
    /// Its name, as the generated Rust names it.
    pub name: String,
    /// The hash of its fields, types and offsets (`LAYOUT_HASH`).
    pub layout_hash: [u8; CONTENT_HASH_BYTES],
}

impl ArchivedSharedStructure {
    /// The hash of its layout, as the foundation names a content hash.
    pub fn layout_hash(&self) -> ContentHash {
        ContentHash(self.layout_hash)
    }
}

/// One field that is an index of a resource.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexField {
    /// In the block of pushed data (`true`), or in a structure read by index.
    pub in_push_block: bool,
    /// The rank of that structure in `Interface::structures` (0 in the pushed block, and a rank
    /// inside the list otherwise).
    pub structure: u16,
    /// Its rank in its block or its structure.
    pub field: u16,
    /// Whether the shader reads it: whether a stage reads it.
    pub read: bool,
    /// The stages that read it, one bit each from the lowest: vertex, fragment, task, mesh,
    /// compute, tile; no other bit.
    pub stages: u8,
}

/// What the shaders of a recipe read.
#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
pub struct Interface {
    /// The structures it reads, with the hashes of their layouts.
    pub structures: Vec<SharedStructure>,
    /// The bytes of its block of pushed data.
    pub push_bytes: u32,
    /// The fields that are indices of resources.
    pub fields: Vec<IndexField>,
}

/// The sort of a pipeline.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[rkyv(derive(Debug, PartialEq, Eq))]
pub enum PipelineSortRecord {
    /// Drawn from vertices.
    Render,
    /// Drawn from meshes.
    Mesh,
    /// A computation; the threads of one group are `Recipe::group`.
    Compute,
    /// A stage of a tile.
    Tile,
}

/// The kind of an axis of variation (§3.5).
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[rkyv(derive(Debug, PartialEq, Eq))]
pub enum AxisKindRecord {
    /// One program per value.
    Program,
    /// One program; the value fixed at the creation of the pipeline.
    Constant,
    /// A value read when the shader runs.
    Branch,
}

/// An axis of variation of a recipe.
#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
pub struct Axis {
    /// Its name.
    pub name: String,
    /// Its count of values.
    pub values: u32,
    /// Its kind.
    pub kind: AxisKindRecord,
    /// The first bit of its values in the word of the values of a variant.
    pub first_bit: u8,
    /// The bits it takes there.
    pub bits: u8,
    /// Whether it changes the interface of the shader (resources read, outputs).
    pub changes_interface: bool,
}

/// Which faces are not drawn.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[rkyv(derive(Debug, PartialEq, Eq))]
pub enum CullRecord {
    /// Every face drawn.
    None,
    /// The faces turned to the eye are not drawn.
    Front,
    /// The faces turned away are not drawn.
    Back,
}

/// How a triangle is filled.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[rkyv(derive(Debug, PartialEq, Eq))]
pub enum FillRecord {
    /// Filled.
    Solid,
    /// Its edges alone.
    Lines,
}

/// How two values are compared, the new one on the left.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[rkyv(derive(Debug, PartialEq, Eq))]
pub enum CompareRecord {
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
    Always,
}

/// What a stencil does to its value.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[rkyv(derive(Debug, PartialEq, Eq))]
pub enum StencilOpRecord {
    /// Keeps it.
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
    /// Adds one, wrapping.
    IncrementWrap,
    /// Takes one, wrapping.
    DecrementWrap,
}

/// The test of the stencil of one sort of faces.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StencilFaceRecord {
    /// How the reference is compared with the value held.
    pub compare: CompareRecord,
    /// What a fragment that fails the stencil does.
    pub fail: StencilOpRecord,
    /// What a fragment that passes the stencil and fails the depth does.
    pub depth_fail: StencilOpRecord,
    /// What a fragment that passes both does.
    pub pass: StencilOpRecord,
}

/// The test of the stencil.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StencilRecord {
    /// Of the faces turned to the eye.
    pub front: StencilFaceRecord,
    /// Of the faces turned away.
    pub back: StencilFaceRecord,
    /// The bits read.
    pub read_mask: u8,
    /// The bits written.
    pub write_mask: u8,
}

/// What a term of a blending is multiplied by.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[rkyv(derive(Debug, PartialEq, Eq))]
pub enum BlendFactorRecord {
    /// Zero.
    Zero,
    /// One.
    One,
    /// The color the shader gives.
    SourceColor,
    /// One less the color the shader gives.
    OneMinusSourceColor,
    /// The alpha the shader gives.
    SourceAlpha,
    /// One less the alpha the shader gives.
    OneMinusSourceAlpha,
    /// The color held by the target.
    DestinationColor,
    /// One less the color held.
    OneMinusDestinationColor,
    /// The alpha held by the target.
    DestinationAlpha,
    /// One less the alpha held.
    OneMinusDestinationAlpha,
}

/// How the two terms of a blending are put together.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[rkyv(derive(Debug, PartialEq, Eq))]
pub enum BlendOpRecord {
    /// Their sum.
    Add,
    /// The source less the destination.
    Subtract,
    /// The destination less the source.
    ReverseSubtract,
    /// The lower.
    Min,
    /// The higher.
    Max,
}

/// One blending term.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlendTermRecord {
    /// The factor of the color the shader gives.
    pub source: BlendFactorRecord,
    /// The factor of the color held.
    pub destination: BlendFactorRecord,
    /// How the two are put together.
    pub op: BlendOpRecord,
}

/// The blending of one target of color, and the channels it writes.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetBlendRecord {
    /// The blending of its color and of its alpha; none: the fragment replaces the value held.
    pub blend: Option<(BlendTermRecord, BlendTermRecord)>,
    /// The channels written (red, green, blue, alpha: bits 0 to 3).
    pub write_mask: u8,
}

/// How the vertices of a draw are put together.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[rkyv(derive(Debug, PartialEq, Eq))]
pub enum TopologyRecord {
    /// Each vertex a point.
    Points,
    /// Each two vertices a line.
    Lines,
    /// Each vertex after the first ends a line.
    LineStrip,
    /// Each three vertices a triangle.
    Triangles,
    /// Each vertex after the second ends a triangle.
    TriangleStrip,
}

/// The state a pipeline of a recipe fixes.
#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
pub struct FixedStateRecord {
    /// Which faces are not drawn.
    pub cull: CullRecord,
    /// Whether a clockwise turn makes a face turned to the eye.
    pub front_clockwise: bool,
    /// How a triangle is filled.
    pub fill: FillRecord,
    /// The constant part of the bias of the depth.
    pub bias_constant: i32,
    /// The part of the bias that grows with the slope.
    pub bias_slope: f32,
    /// The largest bias, in absolute value; 0 for none.
    pub bias_clamp: f32,
    /// Whether a fragment past the planes is clamped rather than cut.
    pub depth_clamp: bool,
    /// The test of the depth, and whether it writes; none: no test.
    pub depth: Option<(CompareRecord, bool)>,
    /// The test of the stencil; none: no test.
    pub stencil: Option<StencilRecord>,
    /// The blending of each target of color, in the order of the shape.
    pub blend: Vec<TargetBlendRecord>,
    /// How the vertices of a draw are put together.
    pub topology: TopologyRecord,
    /// The samples of a pixel, at least one.
    pub samples: u8,
    /// Whether the alpha of the first target decides which samples are covered.
    pub alpha_to_coverage: bool,
}

/// The targets a pipeline of a recipe writes.
#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
pub struct TargetShapeRecord {
    /// Whatever the pass writes, its outputs mapped by the pass (then no format is named).
    pub flexible: bool,
    /// The names of the formats of color, in the order of the pass.
    pub colors: Vec<String>,
    /// The name of the format of depth, if any.
    pub depth: Option<String>,
}

/// The value of a constant a shader is specialized with.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstantRecord {
    /// The identifier of the constant in the shader.
    pub id: u16,
    /// Its value, as its 32 bits.
    pub value: u32,
}

/// One stage of a variant: the artifact, the stage and the name of the entry point.
#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
pub struct StageRecord {
    /// The rank of the artifact in `Package::artifacts`.
    pub artifact: u32,
    /// Its stage.
    pub stage: Stage,
    /// The name of its entry point.
    pub entry: String,
}

/// One variant of a recipe: its values and its stages. The value of each axis is below the values
/// of that axis.
#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
pub struct Variant {
    /// The values of its axes, packed by their bit ranges.
    pub values: u64,
    /// Its stages: each an entry point of an artifact.
    pub stages: Vec<StageRecord>,
    /// The constants it is specialized with.
    pub constants: Vec<ConstantRecord>,
}

/// The family of geometry and the pass a recipe draws for: where its neutral matter is found.
#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
pub struct DrawSlot {
    /// The family of geometry.
    pub family: String,
    /// The pass.
    pub pass: String,
}

/// A recipe: the one declaration of a pipeline (§3.5).
#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
pub struct Recipe {
    /// Its name.
    pub name: String,
    /// The sort of its pipelines.
    pub sort: PipelineSortRecord,
    /// The threads of one group per axis, for a computation; zeros otherwise.
    pub group: [u32; GROUP_AXES],
    /// Its axes of variation.
    pub axes: Vec<Axis>,
    /// The state its pipelines fix.
    pub fixed: FixedStateRecord,
    /// The targets its pipelines write.
    pub targets: TargetShapeRecord,
    /// Its variants: the specialized ones, and the one with branches; in the ascending order of
    /// their values, each values once, so that a reading finds one by a binary search and a
    /// package has one form only. The variant with branches is sorted with the others, by its own
    /// values: it is not taken out of the order.
    pub variants: Vec<Variant>,
    /// The rank in `variants`, once they are sorted, of the variant the others fall back on: the
    /// first the shipped game draws, among those with branches when there are some.
    pub branching: u32,
    /// The family and the pass it draws for, if any.
    pub slot: Option<DrawSlot>,
    /// Whether it is the neutral matter of its slot.
    pub neutral: bool,
    /// Whether it is a program of the engine (prepared first at the gate).
    pub engine: bool,
}

/// Whether an entry of the inventory is reachable by the shipped game.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[rkyv(derive(Debug, PartialEq, Eq))]
pub enum Reach {
    /// The shipped game may draw it: prepared at the first gate.
    Shipped,
    /// Only a development output draws it.
    DevelopmentOnly,
}

/// The statistics of one variant (§3.6).
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VariantStats {
    /// The first image it was used in, 0 if never seen.
    pub first_image: u64,
    /// Its count of uses.
    pub uses: u64,
    /// Its measured time of creation, in microseconds, 0 if never measured.
    pub creation_micros: u64,
    /// Its uses in fallback.
    pub fallback_uses: u64,
}

/// One pipeline of the game.
#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
pub struct InventoryEntry {
    /// The rank of its recipe in `Package::recipes`.
    pub recipe: u32,
    /// The values of its axes: those of a variant of its recipe.
    pub values: u64,
    /// Whether the shipped game reaches it.
    pub reach: Reach,
    /// Its statistics.
    pub stats: VariantStats,
}

/// Every pipeline of the game for the API of its package (§3.6).
#[derive(Archive, Serialize, Debug, Clone, PartialEq, Default)]
pub struct Inventory {
    /// The entries.
    pub entries: Vec<InventoryEntry>,
}

/// The sort of an archive of pipelines prepared off the game.
#[derive(Archive, Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[rkyv(derive(Debug, PartialEq, Eq))]
pub enum ArchiveKind {
    /// An archive of Metal, sealed as an artifact.
    MetalArchive,
    /// A reference to the database of states the store of Windows delivers.
    StateDatabase,
}

/// An archive of pipelines.
#[derive(Archive, Serialize, Debug, Clone, PartialEq)]
pub struct ArchiveRef {
    /// Its sort: an archive of Metal in a package for Metal, a database of states in a package for
    /// Direct3D 12.
    pub kind: ArchiveKind,
    /// The rank of its sealed artifact in `Package::artifacts`, for an archive of Metal; none for a
    /// database of states.
    pub artifact: Option<u32>,
    /// The name of the database the store delivers, for a database of states; empty for an
    /// archive of Metal.
    pub name: String,
}

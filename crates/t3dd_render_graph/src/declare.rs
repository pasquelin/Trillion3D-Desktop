//! Declaring a contribution (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/002-architecture.md` §3.6): its resources, its imports and
//! exports, its histories, its image blocks and its passes, each use of a pass a typed method that
//! gives back a token. Made off the image, by its author, with a builder that allocates freely.
//!
//! The kind of a pass is never declared: it follows from its uses (`PassKind`). The stage that
//! reads is said by the use, so that a cut waits for that stage only. The flags a pass carries are
//! properties, never corrections of the graph.

use std::sync::Arc;

use t3dd_base::NameKey;
use t3dd_gpu::{
    AccessMask, BufferId, Layout, LoadAction, PassKind, PipelineId, StageMask, StoreAction,
    SubresourceRange, TextureFormat, TextureId, TextureUsage,
};
use t3dd_module::ServiceRequester;

use crate::current::TextureCell;
use crate::error::RenderGraphError;
use crate::record::PassRecord;
use crate::version::VersionCell;

/// Fixed (structure): the bits of the rank of a use in the word of a token: the low half of the
/// word of 32 bits that holds the ranks of the pass and of the use, beside the identifier of the
/// contribution.
const USE_BITS: u32 = u16::BITS;

/// Fixed (structure): the fewest layers of a history: the layer of the image before and the
/// layer of this image.
const HISTORY_LAYERS_LEAST: u8 = 2;

/// The contribution a set of passes comes from: given by its author, unique in an output.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct ContributionId(pub u32);

/// A texture declared in a contribution: a resource of the graph, an import or a layer of a
/// history, by its rank in the contribution.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DeclaredTexture(pub(crate) u32);

/// A buffer declared in a contribution, by its rank in the contribution.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DeclaredBuffer(pub(crate) u32);

/// A history declared in a contribution: a texture of several layers the graph owns and turns
/// from one image to the next (§3.6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DeclaredHistory {
    /// The resource of the layer of the image before.
    pub(crate) previous: u32,
    /// The resource of the layer of this image.
    pub(crate) current: u32,
}

/// A texture or a buffer, for the uses that take either.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DeclaredResource {
    /// A texture.
    Texture(DeclaredTexture),
    /// A buffer.
    Buffer(DeclaredBuffer),
}

impl DeclaredResource {
    /// Its rank in its contribution.
    const fn rank(self) -> u32 {
        match self {
            Self::Texture(texture) => texture.0,
            Self::Buffer(buffer) => buffer.0,
        }
    }
}

/// The size of a texture of the graph.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Extent {
    /// A size given: width, height.
    Explicit([u32; t3dd_gpu::EXTENT_AXES]),
    /// A fraction of the extent of the output, in thousandths: made at the capacity of the form,
    /// drawn at the real extent of each image (§3.9).
    OutputScaled {
        /// The fraction, in thousandths of the extent of the output.
        permille: u32,
    },
}

/// The description of a texture of the graph. Its uses on the card follow from the uses its
/// passes declare: none is written here.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DeclaredTextureDesc {
    /// Its size.
    pub extent: Extent,
    /// Its format.
    pub format: TextureFormat,
    /// Its levels of detail; at least one.
    pub mips: u32,
    /// Its layers; at least one.
    pub layers: u32,
    /// Its samples per texel; at least one.
    pub samples: u32,
}

/// The description of a buffer of the graph.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DeclaredBufferDesc {
    /// Its length, in bytes; not zero.
    pub bytes: u64,
}

/// The stage that reads or writes, said by the use: a cut waits for that stage only.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReadStage {
    /// The vertex and mesh shaders.
    Vertex,
    /// The fragment shaders.
    Fragment,
    /// The compute shaders.
    Compute,
    /// Any shader stage.
    Any,
}

impl ReadStage {
    /// The stages of the card it names.
    pub(crate) const fn stages(self) -> StageMask {
        match self {
            Self::Vertex => StageMask::VERTEX,
            Self::Fragment => StageMask::FRAGMENT,
            Self::Compute => StageMask::COMPUTE,
            Self::Any => StageMask::VERTEX
                .with(StageMask::FRAGMENT)
                .with(StageMask::COMPUTE),
        }
    }
}

/// How a resource is used outside the graph: the use an import enters with, the use an import
/// or an export leaves with (§3.6, Q-7).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Use {
    /// Read filtered by a shader of a stage.
    Sampled(ReadStage),
    /// Read, unordered, by a shader of a stage.
    StorageRead(ReadStage),
    /// Written, unordered, by a shader of a stage.
    StorageWrite(ReadStage),
    /// Read and written, unordered, by a shader of a stage.
    StorageReadWrite(ReadStage),
    /// A colour target.
    Color,
    /// A depth target, read only.
    DepthRead,
    /// A depth target, written.
    DepthWrite,
    /// The source of a copy.
    CopySource,
    /// The destination of a copy.
    CopyDest,
    /// The arguments of indirect commands.
    IndirectArgs,
    /// Vertices or indices.
    VertexIndex,
    /// Presented.
    Present,
    /// Nothing is known of its content: the first pass must write it whole.
    Undefined,
}

impl Use {
    /// The stages, the accesses and the layout of the use.
    pub(crate) fn access(self) -> UseAccess {
        let shader = |stage: ReadStage, accesses: AccessMask, layout: Layout| UseAccess {
            stages: stage.stages(),
            accesses,
            layout,
            reads: accesses.intersects(AccessMask::SHADER_READ),
            writes: accesses.intersects(AccessMask::SHADER_WRITE),
            whole: false,
        };
        // A filtered read takes the layout of a read; an unordered access, read or written,
        // the general layout a storage view asks.
        match self {
            Self::Sampled(stage) => shader(stage, AccessMask::SHADER_READ, Layout::ShaderRead),
            Self::StorageRead(stage) => shader(stage, AccessMask::SHADER_READ, Layout::General),
            Self::StorageWrite(stage) => shader(stage, AccessMask::SHADER_WRITE, Layout::General),
            Self::StorageReadWrite(stage) => shader(
                stage,
                AccessMask::SHADER_READ.with(AccessMask::SHADER_WRITE),
                Layout::General,
            ),
            Self::Color => UseAccess::target(
                StageMask::COLOR_OUTPUT,
                AccessMask::COLOR_WRITE,
                Layout::ColorTarget,
                false,
            ),
            Self::DepthRead => UseAccess {
                stages: StageMask::DEPTH,
                accesses: AccessMask::DEPTH_READ,
                layout: Layout::DepthTarget,
                reads: true,
                writes: false,
                whole: false,
            },
            Self::DepthWrite => UseAccess::target(
                StageMask::DEPTH,
                AccessMask::DEPTH_READ.with(AccessMask::DEPTH_WRITE),
                Layout::DepthTarget,
                false,
            ),
            Self::CopySource => UseAccess {
                stages: StageMask::COPY,
                accesses: AccessMask::COPY_READ,
                layout: Layout::CopySource,
                reads: true,
                writes: false,
                whole: false,
            },
            Self::CopyDest => UseAccess {
                stages: StageMask::COPY,
                accesses: AccessMask::COPY_WRITE,
                layout: Layout::CopyDestination,
                reads: false,
                writes: true,
                whole: false,
            },
            Self::IndirectArgs => UseAccess::read(StageMask::INDIRECT, AccessMask::INDIRECT_READ),
            Self::VertexIndex => UseAccess::read(StageMask::VERTEX, AccessMask::SHADER_READ),
            Self::Present => UseAccess {
                stages: StageMask::NONE,
                accesses: AccessMask::NONE,
                layout: Layout::Present,
                reads: true,
                writes: false,
                whole: false,
            },
            Self::Undefined => UseAccess {
                stages: StageMask::NONE,
                accesses: AccessMask::NONE,
                layout: Layout::Undefined,
                reads: false,
                writes: false,
                whole: false,
            },
        }
    }

    /// What a resource must be made for to serve the use, in the words of a texture. For a buffer,
    /// only the uses of the shaders are read from it (`index_for_shaders`): they fetch its vertices
    /// and its indices, never the arguments of indirect commands.
    pub(crate) const fn card_usage(self) -> TextureUsage {
        match self {
            Self::Sampled(_) | Self::StorageRead(_) | Self::VertexIndex => {
                TextureUsage::SHADER_READ
            }
            Self::StorageWrite(_) => TextureUsage::SHADER_WRITE,
            Self::StorageReadWrite(_) => TextureUsage::SHADER_READ.with(TextureUsage::SHADER_WRITE),
            Self::Color | Self::DepthRead | Self::DepthWrite => TextureUsage::RENDER_TARGET,
            Self::CopySource => TextureUsage::COPY_SOURCE,
            Self::CopyDest => TextureUsage::COPY_DESTINATION,
            Self::IndirectArgs | Self::Present | Self::Undefined => TextureUsage::NONE,
        }
    }
}

/// What a use does to its resource, as the compilation reads it: its stages, its accesses, the
/// layout it needs, whether it reads the content before, whether it writes, and whether its write
/// covers the whole resource (what initializes a resource after an alias, §3.10).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct UseAccess {
    pub(crate) stages: StageMask,
    pub(crate) accesses: AccessMask,
    pub(crate) layout: Layout,
    pub(crate) reads: bool,
    pub(crate) writes: bool,
    pub(crate) whole: bool,
}

impl UseAccess {
    /// A read of `stages` and `accesses`, in no particular layout.
    const fn read(stages: StageMask, accesses: AccessMask) -> Self {
        Self {
            stages,
            accesses,
            layout: Layout::General,
            reads: true,
            writes: false,
            whole: false,
        }
    }

    /// A target written, reading its content before when `keeps`.
    const fn target(stages: StageMask, accesses: AccessMask, layout: Layout, keeps: bool) -> Self {
        Self {
            stages,
            accesses,
            layout,
            reads: keeps,
            writes: true,
            whole: !keeps,
        }
    }
}

/// What a pass declares it does to one resource (§3.6), one method of `PassDecl` each.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum UseKind {
    /// A filtered read, at a stage.
    Sample(ReadStage),
    /// An unordered read.
    StorageRead(ReadStage),
    /// An unordered write.
    StorageWrite(ReadStage),
    /// An unordered read and write.
    StorageReadWrite(ReadStage),
    /// A colour target.
    Color {
        load: LoadAction,
        store: StoreAction,
    },
    /// A depth target, written or not.
    Depth {
        load: LoadAction,
        store: StoreAction,
        writes: bool,
    },
    /// A read of a target of a pass before, at the same pixel.
    LocalRead,
    /// The arguments of indirect commands.
    IndirectArgs,
    /// Vertices or indices.
    VertexIndex,
    /// The source of a copy.
    CopyFrom,
    /// The destination of a copy.
    CopyTo,
}

impl UseKind {
    /// What the use does to its resource; `full_write` when the pass said its write covers the
    /// whole resource.
    pub(crate) fn access(self, full_write: bool) -> UseAccess {
        let base = match self {
            Self::Sample(stage) => Use::Sampled(stage).access(),
            Self::StorageRead(stage) => Use::StorageRead(stage).access(),
            Self::StorageWrite(stage) => Use::StorageWrite(stage).access(),
            Self::StorageReadWrite(stage) => Use::StorageReadWrite(stage).access(),
            Self::Color { load, .. } => {
                let keeps = matches!(load, LoadAction::Load);
                UseAccess::target(
                    StageMask::COLOR_OUTPUT,
                    if keeps {
                        AccessMask::COLOR_WRITE.with(AccessMask::SHADER_READ)
                    } else {
                        AccessMask::COLOR_WRITE
                    },
                    Layout::ColorTarget,
                    keeps,
                )
            }
            Self::Depth { load, writes, .. } => {
                let keeps = matches!(load, LoadAction::Load);
                // A depth read only that is not loaded is written whole by its load action.
                if writes || !keeps {
                    UseAccess::target(
                        StageMask::DEPTH,
                        AccessMask::DEPTH_READ.with(AccessMask::DEPTH_WRITE),
                        Layout::DepthTarget,
                        keeps,
                    )
                } else {
                    Use::DepthRead.access()
                }
            }
            Self::LocalRead => UseAccess {
                stages: StageMask::FRAGMENT,
                accesses: AccessMask::SHADER_READ,
                layout: Layout::ColorTarget,
                reads: true,
                writes: false,
                whole: false,
            },
            Self::IndirectArgs => Use::IndirectArgs.access(),
            Self::VertexIndex => Use::VertexIndex.access(),
            Self::CopyFrom => Use::CopySource.access(),
            Self::CopyTo => Use::CopyDest.access(),
        };
        UseAccess {
            whole: base.whole || (full_write && base.writes && !base.reads),
            ..base
        }
    }

    /// The use outside the graph that leaves the resource as this use does: its stages, its
    /// accesses and its layout.
    pub(crate) const fn as_use(self) -> Use {
        match self {
            Self::Sample(stage) => Use::Sampled(stage),
            Self::StorageRead(stage) => Use::StorageRead(stage),
            Self::StorageWrite(stage) => Use::StorageWrite(stage),
            Self::StorageReadWrite(stage) => Use::StorageReadWrite(stage),
            Self::Color { .. } | Self::LocalRead => Use::Color,
            Self::Depth { writes: true, .. } => Use::DepthWrite,
            Self::Depth { writes: false, .. } => Use::DepthRead,
            Self::IndirectArgs => Use::IndirectArgs,
            Self::VertexIndex => Use::VertexIndex,
            Self::CopyFrom => Use::CopySource,
            Self::CopyTo => Use::CopyDest,
        }
    }

    /// What a resource must be made for to serve the use (`Use::card_usage`).
    pub(crate) const fn card_usage(self) -> TextureUsage {
        match self {
            Self::LocalRead => TextureUsage::SHADER_READ,
            other => other.as_use().card_usage(),
        }
    }

    /// Whether the use makes its pass a render pass: a target.
    pub(crate) const fn is_target(self) -> bool {
        matches!(self, Self::Color { .. } | Self::Depth { .. })
    }

    /// Whether a current import takes the use: a copy or a colour target, which name the texture
    /// alone; any other asks a view, which its cell does not hold.
    pub(crate) const fn takes_current(self) -> bool {
        matches!(self, Self::CopyFrom | Self::CopyTo | Self::Color { .. })
    }

    /// Whether the use is a copy.
    pub(crate) const fn is_copy(self) -> bool {
        matches!(self, Self::CopyFrom | Self::CopyTo)
    }
}

/// The kind of a pass of `uses`, never declared: a render pass when it has a target, a copy
/// when it only copies, a compute pass otherwise, one without uses included (§3.6: never
/// declared apart).
pub(crate) fn pass_kind<'u>(mut uses: impl Iterator<Item = &'u DeclaredUse> + Clone) -> PassKind {
    if uses.clone().any(|used| used.kind.is_target()) {
        PassKind::Render
    } else if uses.clone().next().is_some() && uses.all(|used| used.kind.is_copy()) {
        PassKind::Copy
    } else {
        PassKind::Compute
    }
}

macro_rules! tokens {
    ($($(#[$meta:meta])* $name:ident;)+) => {
        $(
            $(#[$meta])*
            #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
            pub struct $name(pub(crate) UseToken);

            impl $name {
                /// The token as the one concrete type `PassContext::bind` takes.
                pub const fn token(self) -> UseToken {
                    self.0
                }
            }
        )+
    };
}

/// A use of a pass, as one concrete type: its contribution, then the rank of its pass in it,
/// high, and the rank of the use in its pass, low. It resolves only inside its pass, of its
/// contribution (§3.6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct UseToken {
    contribution: ContributionId,
    word: u32,
}

impl UseToken {
    /// Fixed (format): the token of a use refused at its declaration: it resolves nowhere.
    pub(crate) const REFUSED: Self = Self {
        contribution: ContributionId(u32::MAX),
        word: u32::MAX,
    };

    /// The token of the use `rank` of the pass `pass` of `contribution`.
    pub(crate) const fn of(contribution: ContributionId, pass: u16, rank: u16) -> Self {
        Self {
            contribution,
            word: ((pass as u32) << USE_BITS) | rank as u32,
        }
    }

    /// Its contribution.
    pub(crate) const fn contribution(self) -> ContributionId {
        self.contribution
    }

    /// The rank of its pass in its contribution.
    pub(crate) const fn pass(self) -> u16 {
        // The high half of a word of 32 bits: it fits.
        (self.word >> USE_BITS) as u16
    }

    /// The rank of the use in its pass.
    pub(crate) const fn rank(self) -> u16 {
        // The low half, masked.
        (self.word & u16::MAX as u32) as u16
    }
}

tokens! {
    /// A read of a texture.
    TextureRead;
    /// A write of a texture.
    TextureWrite;
    /// A read and a write of a texture.
    TextureReadWrite;
    /// A read of a buffer.
    BufferRead;
    /// A write of a buffer.
    BufferWrite;
    /// A read and a write of a buffer.
    BufferReadWrite;
    /// A target of a render pass.
    TargetSlot;
    /// A read of a target at the same pixel.
    LocalRead;
    /// The source of a copy.
    CopySource;
    /// The destination of a copy.
    CopyDest;
}

/// An image block: small data the card reads and that changes at each image, given an address
/// in the upload ring at each image (§3.16); its contribution and its rank in it: it resolves
/// only in a pass of its contribution.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ImageBlockId {
    pub(crate) contribution: ContributionId,
    pub(crate) rank: u16,
}

/// A texture that enters the graph from outside.
#[derive(Clone, Debug)]
pub enum ImportedTexture {
    /// One texture, its content version published by its owner.
    Fixed {
        /// The texture.
        texture: TextureId,
        /// The version its owner publishes.
        version: VersionCell,
    },
    /// One texture per case of image in flight: its content changes at each image.
    Varying(Vec<TextureId>),
    /// The texture its owner published last in the cell, read once at each image: changing it
    /// compiles nothing (R5.1). Copied, or drawn into as a colour target; a use by a shader is
    /// refused at the compilation (`render_graph.current_import_use`). An empty cell skips the
    /// passes that touch it.
    Current(TextureCell),
}

/// A buffer that enters the graph from outside.
#[derive(Clone, Debug)]
pub enum ImportedBuffer {
    /// One buffer, its content version published by its owner.
    Fixed {
        /// The buffer.
        buffer: BufferId,
        /// The version its owner publishes.
        version: VersionCell,
    },
    /// One buffer per case of image in flight.
    Varying(Vec<BufferId>),
}

/// Where a resource of a contribution comes from.
#[derive(Clone, Debug)]
pub(crate) enum ResourceOrigin {
    /// A texture of the graph.
    Texture(DeclaredTextureDesc),
    /// A buffer of the graph.
    Buffer(DeclaredBufferDesc),
    /// An imported texture.
    ImportedTexture(ImportedTexture),
    /// An imported buffer.
    ImportedBuffer(ImportedBuffer),
    /// The layer of the image before of a history of `layers` layers.
    HistoryPrevious(DeclaredTextureDesc, u8),
    /// The layer of this image of a history.
    HistoryCurrent(DeclaredTextureDesc, u8),
}

impl ResourceOrigin {
    /// Whether it is a texture.
    pub(crate) const fn is_texture(&self) -> bool {
        matches!(
            self,
            Self::Texture(_)
                | Self::ImportedTexture(_)
                | Self::HistoryPrevious(..)
                | Self::HistoryCurrent(..)
        )
    }

    /// The cell of a current import; `None` for any other resource.
    pub(crate) const fn current(&self) -> Option<&TextureCell> {
        match self {
            Self::ImportedTexture(ImportedTexture::Current(cell)) => Some(cell),
            _ => None,
        }
    }

    /// Whether it enters the graph with a content made before the image: an import, or the
    /// layer of the image before of a history.
    pub(crate) const fn enters_made(&self) -> bool {
        matches!(
            self,
            Self::ImportedTexture(_) | Self::ImportedBuffer(_) | Self::HistoryPrevious(..)
        )
    }
}

/// A resource of a contribution.
#[derive(Clone, Debug)]
pub(crate) struct DeclaredResourceEntry {
    pub(crate) name: NameKey,
    pub(crate) origin: ResourceOrigin,
    /// The use it enters with (imports), else `Undefined`.
    pub(crate) enter: Use,
    /// The use it leaves with: imports, exports, histories; `None` for a transient.
    pub(crate) leave: Option<Use>,
    /// Whether it is laid over what the contributions before it draw into the same cell
    /// (`PassSetBuilder::overlay_texture`): its uses are those of their import.
    pub(crate) over: bool,
    /// Whether it may be copied from outside the graph too (`PassSetBuilder::copied_outside`).
    pub(crate) copied: bool,
}

/// A use declared by a pass.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DeclaredUse {
    /// The rank of its resource in the contribution.
    pub(crate) resource: u32,
    pub(crate) kind: UseKind,
    /// The levels and layers it touches; `None`, the whole resource.
    pub(crate) range: Option<SubresourceRange>,
    /// Whether its write covers the whole resource (`full_write`).
    pub(crate) full_write: bool,
    /// Whether it is kept even when the reflection proves it unused (`keep_declared`).
    pub(crate) keep_declared: bool,
}

/// The flags of a pass: properties, never corrections of the graph.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct PassFlags {
    pub(crate) optional: bool,
    pub(crate) async_candidate: bool,
    pub(crate) keeps_output: bool,
    /// Whether it writes a texture laid over what others draw (`overlay_texture`): noted as the
    /// contributions are gathered, never declared.
    pub(crate) laid_over: bool,
}

/// A pass of a contribution.
#[derive(Clone)]
pub(crate) struct DeclaredPass {
    pub(crate) name: NameKey,
    pub(crate) uses: Vec<DeclaredUse>,
    pub(crate) flags: PassFlags,
    /// The items of a pass cut into units (`splittable`); 0, one unit.
    pub(crate) items: u32,
    pub(crate) pipelines: Vec<PipelineId>,
    pub(crate) anchors: Vec<NameKey>,
    pub(crate) concurrent_with: Vec<NameKey>,
    /// Its code, shared by the forms compiled from the contribution.
    pub(crate) record: Option<Arc<dyn PassRecord>>,
}

impl core::fmt::Debug for DeclaredPass {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DeclaredPass")
            .field("name", &self.name)
            .field("uses", &self.uses)
            .field("flags", &self.flags)
            .finish_non_exhaustive()
    }
}

/// An image block of a contribution: its name and its bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DeclaredBlock {
    pub(crate) name: NameKey,
    pub(crate) bytes: u32,
}

/// A contribution: what one author gives to one output, made off the image (§3.6).
#[derive(Clone, Debug)]
pub struct PassSet {
    pub(crate) contribution: ContributionId,
    pub(crate) rank: u16,
    pub(crate) resources: Vec<DeclaredResourceEntry>,
    pub(crate) passes: Vec<DeclaredPass>,
    pub(crate) blocks: Vec<DeclaredBlock>,
    /// Asked once nothing holds its passes; the last field, let go after them.
    pub(crate) end: Option<Arc<EndRequest>>,
}

/// Asks the service of the author of a contribution as its last holder lets it go: the set, the
/// compilations and the forms that hold its passes each hold it too, after them.
#[derive(Debug)]
pub(crate) struct EndRequest(ServiceRequester);

impl Drop for EndRequest {
    fn drop(&mut self) {
        self.0.request();
    }
}

impl PassSet {
    /// Asks `service` once, when the graph holds none of its passes any more: replaced or withdrawn,
    /// its last image over. Its author then gives back what they alone named, without looking for that
    /// end. From the thread that lets the last of them go: no wait, no allocation.
    pub fn ask_at_end(&mut self, service: ServiceRequester) {
        self.end = Some(Arc::new(EndRequest(service)));
    }

    /// The empty contribution `contribution`: depositing it withdraws the one before.
    pub(crate) const fn withdrawn(contribution: ContributionId) -> Self {
        Self {
            contribution,
            rank: 0,
            resources: Vec::new(),
            passes: Vec::new(),
            blocks: Vec::new(),
            end: None,
        }
    }

    /// Whether the graph can order its passes, the other contributions left out: what its compilation
    /// says later, asked before the deposit by an author that would rather leave a part of it out than
    /// have the whole form refused. The size of the resources, the memory and the limits of the graph
    /// are not looked at. Off the image: it allocates.
    ///
    /// # Errors
    ///
    /// What the compilation refuses: a read before any write, an export never written, a cycle, two
    /// layouts of one resource in a pass, an optional pass an output needs, an anchor on a pass it
    /// does not hold.
    pub fn check(&self) -> Result<(), RenderGraphError> {
        crate::compile::check_alone(self)
    }

    /// Whether it holds nothing: its deposit withdraws its contribution.
    pub(crate) fn is_empty(&self) -> bool {
        self.resources.is_empty() && self.passes.is_empty() && self.blocks.is_empty()
    }

    /// The contribution it is.
    pub fn contribution(&self) -> ContributionId {
        self.contribution
    }

    /// Its rank among the contributions of its output: lower first.
    pub fn rank(&self) -> u16 {
        self.rank
    }

    /// Its passes.
    pub fn passes(&self) -> usize {
        self.passes.len()
    }
}

/// Builds a contribution, off the image.
#[derive(Debug)]
pub struct PassSetBuilder {
    set: PassSet,
    /// The first refusal met: said by `finish`.
    refused: Option<RenderGraphError>,
}

impl PassSetBuilder {
    /// A contribution `contribution`, of rank `rank` among those of its output.
    pub fn new(contribution: ContributionId, rank: u16) -> Self {
        Self {
            set: PassSet {
                contribution,
                rank,
                resources: Vec::new(),
                passes: Vec::new(),
                blocks: Vec::new(),
                end: None,
            },
            refused: None,
        }
    }

    /// Notes `error` when none was noted before.
    fn refuse(&mut self, error: RenderGraphError) {
        self.refused.get_or_insert(error);
    }

    /// Adds a resource, its rank given back.
    fn resource(&mut self, entry: DeclaredResourceEntry) -> u32 {
        if self
            .set
            .resources
            .iter()
            .any(|resource| resource.name == entry.name)
        {
            self.refuse(RenderGraphError::NameTaken { name: entry.name });
        }
        let rank = t3dd_base::saturated_u32(self.set.resources.len());
        self.set.resources.push(entry);
        rank
    }

    /// A texture of the graph: transient unless exported or written by a pass that keeps its
    /// output.
    pub fn texture(&mut self, name: NameKey, desc: &DeclaredTextureDesc) -> DeclaredTexture {
        DeclaredTexture(self.resource(DeclaredResourceEntry {
            name,
            origin: ResourceOrigin::Texture(*desc),
            enter: Use::Undefined,
            leave: None,
            over: false,
            copied: false,
        }))
    }

    /// A buffer of the graph.
    pub fn buffer(&mut self, name: NameKey, desc: &DeclaredBufferDesc) -> DeclaredBuffer {
        DeclaredBuffer(self.resource(DeclaredResourceEntry {
            name,
            origin: ResourceOrigin::Buffer(*desc),
            enter: Use::Undefined,
            leave: None,
            over: false,
            copied: false,
        }))
    }

    /// A history of `layers` layers (at least two), owned by the graph and turned at each image:
    /// its passes read the layer of the image before by `PassDecl::previous` and write the layer
    /// of this image by `PassDecl::current`.
    pub fn history(
        &mut self,
        name: NameKey,
        desc: &DeclaredTextureDesc,
        layers: u8,
    ) -> DeclaredHistory {
        let previous = self.resource(DeclaredResourceEntry {
            name,
            origin: ResourceOrigin::HistoryPrevious(*desc, layers),
            enter: Use::Sampled(ReadStage::Any),
            leave: Some(Use::Sampled(ReadStage::Any)),
            over: false,
            copied: false,
        });
        // The two layers share the name of the history: the second is not a second name.
        let current = t3dd_base::saturated_u32(self.set.resources.len());
        self.set.resources.push(DeclaredResourceEntry {
            name,
            origin: ResourceOrigin::HistoryCurrent(*desc, layers),
            enter: Use::Undefined,
            leave: Some(Use::Sampled(ReadStage::Any)),
            over: false,
            copied: false,
        });
        if layers < HISTORY_LAYERS_LEAST {
            self.refuse(RenderGraphError::HistoryLayers { name });
        }
        DeclaredHistory { previous, current }
    }

    /// A texture of the card that enters the graph with the use `enter` and leaves it with
    /// `leave`.
    pub fn import_texture(
        &mut self,
        name: NameKey,
        from: ImportedTexture,
        enter: Use,
        leave: Use,
    ) -> DeclaredTexture {
        DeclaredTexture(self.resource(DeclaredResourceEntry {
            name,
            origin: ResourceOrigin::ImportedTexture(from),
            enter,
            leave: Some(leave),
            over: false,
            copied: false,
        }))
    }

    /// The texture of `cell`, which a contribution of a lower rank draws already, to lay something
    /// over what it drew: the passes that write it run after its writers, on one and the same import
    /// of the graph, and never say by themselves that the texture holds an image
    /// (`OutputImage::holds_content`). It enters and leaves with `held`, used when no contribution
    /// before this one names the cell.
    pub fn overlay_texture(
        &mut self,
        name: NameKey,
        cell: &TextureCell,
        held: Use,
    ) -> DeclaredTexture {
        DeclaredTexture(self.resource(DeclaredResourceEntry {
            name,
            origin: ResourceOrigin::ImportedTexture(ImportedTexture::Current(cell.clone())),
            enter: held,
            leave: Some(held),
            over: true,
            copied: false,
        }))
    }

    /// A buffer of the card that enters the graph with the use `enter` and leaves it with
    /// `leave`.
    pub fn import_buffer(
        &mut self,
        name: NameKey,
        from: ImportedBuffer,
        enter: Use,
        leave: Use,
    ) -> DeclaredBuffer {
        DeclaredBuffer(self.resource(DeclaredResourceEntry {
            name,
            origin: ResourceOrigin::ImportedBuffer(from),
            enter,
            leave: Some(leave),
            over: false,
            copied: false,
        }))
    }

    /// Marks `rank` exported with the use `leave`: it survives the image.
    fn export(&mut self, rank: u32, leave: Use) -> Result<(), RenderGraphError> {
        let entry = usize::try_from(rank)
            .ok()
            .and_then(|rank| self.set.resources.get_mut(rank))
            .ok_or(RenderGraphError::UnknownResource)?;
        match entry.origin {
            ResourceOrigin::Texture(_) | ResourceOrigin::Buffer(_) if entry.leave.is_none() => {
                entry.leave = Some(leave);
                Ok(())
            }
            _ => Err(RenderGraphError::NotExportable { name: entry.name }),
        }
    }

    /// Marks a texture of the graph exported, leaving with the use `leave`: it survives the image
    /// and is kept, never shared.
    ///
    /// # Errors
    ///
    /// `render_graph.not_exportable` for an import, a history or a texture already exported.
    pub fn export_texture(
        &mut self,
        resource: DeclaredTexture,
        leave: Use,
    ) -> Result<(), RenderGraphError> {
        self.export(resource.0, leave)
    }

    /// The texture `resource`, exported, may also be the source of a copy made outside the graph, at any
    /// moment: a command that writes it to a file, a tool that reads it. It is made for that, and
    /// costs no pass: its leave stays the use of what reads it at each image.
    ///
    /// # Errors
    ///
    /// `render_graph.not_exportable` for a texture that is not exported.
    pub fn copied_outside(&mut self, resource: DeclaredTexture) -> Result<(), RenderGraphError> {
        let entry = usize::try_from(resource.0)
            .ok()
            .and_then(|rank| self.set.resources.get_mut(rank))
            .ok_or(RenderGraphError::UnknownResource)?;
        if entry.leave.is_none() || !matches!(entry.origin, ResourceOrigin::Texture(_)) {
            return Err(RenderGraphError::NotExportable { name: entry.name });
        }
        entry.copied = true;
        Ok(())
    }

    /// Marks a buffer of the graph exported.
    ///
    /// # Errors
    ///
    /// `render_graph.not_exportable` for an import or a buffer already exported.
    pub fn export_buffer(
        &mut self,
        resource: DeclaredBuffer,
        leave: Use,
    ) -> Result<(), RenderGraphError> {
        self.export(resource.0, leave)
    }

    /// The rank of the next entry `name` of a list of `len` entries, `taken` when the name is
    /// already in it: the name taken and the list too long, each noted.
    fn next_rank(&mut self, name: NameKey, taken: bool, len: usize) -> u16 {
        if taken {
            self.refuse(RenderGraphError::NameTaken { name });
        }
        u16::try_from(len).unwrap_or_else(|_| {
            self.refuse(RenderGraphError::TooMany { name });
            u16::MAX
        })
    }

    /// An image block of `bytes` bytes.
    pub fn image_block(&mut self, name: NameKey, bytes: u32) -> ImageBlockId {
        let taken = self.set.blocks.iter().any(|block| block.name == name);
        let rank = self.next_rank(name, taken, self.set.blocks.len());
        self.set.blocks.push(DeclaredBlock { name, bytes });
        ImageBlockId {
            contribution: self.set.contribution,
            rank,
        }
    }

    /// Opens the declaration of the pass `name`; its code is given last, by `PassDecl::record`
    /// (`012-graphe-de-rendu`: the code knows the tokens of its uses).
    pub fn pass(&mut self, name: NameKey) -> PassDecl<'_> {
        let taken = self.set.passes.iter().any(|pass| pass.name == name);
        let rank = self.next_rank(name, taken, self.set.passes.len());
        self.set.passes.push(DeclaredPass {
            name,
            uses: Vec::new(),
            flags: PassFlags::default(),
            items: 0,
            pipelines: Vec::new(),
            anchors: Vec::new(),
            concurrent_with: Vec::new(),
            record: None,
        });
        PassDecl {
            builder: self,
            rank,
        }
    }

    /// The contribution.
    ///
    /// # Errors
    ///
    /// The first refusal met while declaring: a name taken, a pass without its code, a use of a
    /// resource of the wrong kind, too many passes or uses.
    pub fn finish(self) -> Result<PassSet, RenderGraphError> {
        if let Some(error) = self.refused {
            return Err(error);
        }
        if let Some(pass) = self.set.passes.iter().find(|pass| pass.record.is_none()) {
            return Err(RenderGraphError::PassWithoutRecord { pass: pass.name });
        }
        Ok(self.set)
    }
}

/// The declaration of one pass: each use a typed method that gives back its token.
#[derive(Debug)]
pub struct PassDecl<'b> {
    builder: &'b mut PassSetBuilder,
    rank: u16,
}

impl PassDecl<'_> {
    /// The pass being declared.
    fn pass(&mut self) -> Option<&mut DeclaredPass> {
        self.builder.set.passes.get_mut(usize::from(self.rank))
    }

    /// Adds a use of `resource` of `kind` on `range`, its token given back; `texture` says the
    /// kind of resource the method takes.
    fn add(
        &mut self,
        resource: u32,
        kind: UseKind,
        range: Option<SubresourceRange>,
        texture: Option<bool>,
    ) -> UseToken {
        let entry = usize::try_from(resource)
            .ok()
            .and_then(|rank| self.builder.set.resources.get(rank));
        let matches =
            entry.map(|entry| texture.is_none_or(|texture| entry.origin.is_texture() == texture));
        // An import is used whole: the graph does not hold its levels.
        let imported = entry.is_some_and(|entry| {
            matches!(
                entry.origin,
                ResourceOrigin::ImportedTexture(_) | ResourceOrigin::ImportedBuffer(_)
            )
        });
        let pass_rank = self.rank;
        let contribution = self.builder.set.contribution;
        let Some(pass) = self.pass() else {
            return UseToken::REFUSED;
        };
        let name = pass.name;
        let rank = u16::try_from(pass.uses.len());
        pass.uses.push(DeclaredUse {
            resource,
            kind,
            range,
            full_write: false,
            keep_declared: false,
        });
        let refusal = match (matches, rank) {
            (Some(true), _) if imported && range.is_some() => {
                RenderGraphError::RangeOnImport { pass: name }
            }
            (Some(true), Ok(rank)) => return UseToken::of(contribution, pass_rank, rank),
            (Some(true), Err(_)) => RenderGraphError::TooMany { name },
            (Some(false), _) => RenderGraphError::WrongResourceKind { pass: name },
            (None, _) => RenderGraphError::UnknownResource,
        };
        self.builder.refuse(refusal);
        UseToken::REFUSED
    }

    /// A filtered read of `tex` by the stage `stage`, on `range` (`None`: the whole texture).
    pub fn sample(
        &mut self,
        tex: DeclaredTexture,
        stage: ReadStage,
        range: Option<SubresourceRange>,
    ) -> TextureRead {
        TextureRead(self.add(tex.0, UseKind::Sample(stage), range, Some(true)))
    }

    /// An unordered read of `tex`, on `range` (`None`: the whole texture).
    pub fn storage_read(
        &mut self,
        tex: DeclaredTexture,
        stage: ReadStage,
        range: Option<SubresourceRange>,
    ) -> TextureRead {
        TextureRead(self.add(tex.0, UseKind::StorageRead(stage), range, Some(true)))
    }

    /// An unordered write of `tex`, on `range` (`None`: the whole texture).
    pub fn storage_write(
        &mut self,
        tex: DeclaredTexture,
        stage: ReadStage,
        range: Option<SubresourceRange>,
    ) -> TextureWrite {
        TextureWrite(self.add(tex.0, UseKind::StorageWrite(stage), range, Some(true)))
    }

    /// An unordered read and write of `tex`, on `range` (`None`: the whole texture).
    pub fn storage_rw(
        &mut self,
        tex: DeclaredTexture,
        stage: ReadStage,
        range: Option<SubresourceRange>,
    ) -> TextureReadWrite {
        TextureReadWrite(self.add(tex.0, UseKind::StorageReadWrite(stage), range, Some(true)))
    }

    /// An unordered read of `buf`.
    pub fn storage_read_buffer(&mut self, buf: DeclaredBuffer, stage: ReadStage) -> BufferRead {
        BufferRead(self.add(buf.0, UseKind::StorageRead(stage), None, Some(false)))
    }

    /// An unordered write of `buf`.
    pub fn storage_write_buffer(&mut self, buf: DeclaredBuffer, stage: ReadStage) -> BufferWrite {
        BufferWrite(self.add(buf.0, UseKind::StorageWrite(stage), None, Some(false)))
    }

    /// An unordered read and write of `buf`.
    pub fn storage_rw_buffer(&mut self, buf: DeclaredBuffer, stage: ReadStage) -> BufferReadWrite {
        BufferReadWrite(self.add(buf.0, UseKind::StorageReadWrite(stage), None, Some(false)))
    }

    /// `tex` as a colour target, loaded by `load`, stored by `store`.
    pub fn color(
        &mut self,
        tex: DeclaredTexture,
        load: LoadAction,
        store: StoreAction,
    ) -> TargetSlot {
        TargetSlot(self.add(tex.0, UseKind::Color { load, store }, None, Some(true)))
    }

    /// `tex` as the depth target, written when `writes`.
    pub fn depth(
        &mut self,
        tex: DeclaredTexture,
        load: LoadAction,
        store: StoreAction,
        writes: bool,
    ) -> TargetSlot {
        TargetSlot(self.add(
            tex.0,
            UseKind::Depth {
                load,
                store,
                writes,
            },
            None,
            Some(true),
        ))
    }

    /// A read of the target `tex` of a pass before, at the same pixel.
    pub fn local_read(&mut self, tex: DeclaredTexture) -> LocalRead {
        LocalRead(self.add(tex.0, UseKind::LocalRead, None, Some(true)))
    }

    /// A read of the layer of the image before of `history`, by `stage`.
    pub fn previous(&mut self, history: DeclaredHistory, stage: ReadStage) -> TextureRead {
        TextureRead(self.add(history.previous, UseKind::Sample(stage), None, Some(true)))
    }

    /// The write of the layer of this image of `history`, whole.
    pub fn current(&mut self, history: DeclaredHistory) -> TextureWrite {
        let token = self.add(
            history.current,
            UseKind::StorageWrite(ReadStage::Compute),
            None,
            Some(true),
        );
        if let Some(used) = self.pass().and_then(|pass| pass.uses.last_mut()) {
            used.full_write = true;
        }
        TextureWrite(token)
    }

    /// The arguments of indirect commands in `buf`.
    pub fn indirect_args(&mut self, buf: DeclaredBuffer) -> BufferRead {
        BufferRead(self.add(buf.0, UseKind::IndirectArgs, None, Some(false)))
    }

    /// Vertices or indices in `buf`.
    pub fn vertex_or_index(&mut self, buf: DeclaredBuffer) -> BufferRead {
        BufferRead(self.add(buf.0, UseKind::VertexIndex, None, Some(false)))
    }

    /// `res` as the source of a copy.
    pub fn copy_from(&mut self, res: DeclaredResource) -> CopySource {
        CopySource(self.add(res.rank(), UseKind::CopyFrom, None, None))
    }

    /// `res` as the destination of a copy.
    pub fn copy_to(&mut self, res: DeclaredResource) -> CopyDest {
        CopyDest(self.add(res.rank(), UseKind::CopyTo, None, None))
    }

    /// Changes the pass being declared by `change`.
    fn edit(&mut self, change: impl FnOnce(&mut DeclaredPass)) -> &mut Self {
        if let Some(pass) = self.pass() {
            change(pass);
        }
        self
    }

    /// A pipeline the pass may set (D6, C-3): every one is declared.
    pub fn pipeline(&mut self, pipeline: PipelineId) -> &mut Self {
        self.edit(|pass| pass.pipelines.push(pipeline))
    }

    /// The pass may be switched off for an image, its group with it (§3.13).
    pub fn optional(&mut self) -> &mut Self {
        self.edit(|pass| pass.flags.optional = true)
    }

    /// The pass may run on the compute queue, if the measured policy says so (§3.12).
    pub fn async_candidate(&mut self) -> &mut Self {
        self.edit(|pass| pass.flags.async_candidate = true)
    }

    /// The pass works on `items` items, which the graph may cut into units (§3.13).
    pub fn splittable(&mut self, items: u32) -> &mut Self {
        self.edit(|pass| pass.items = items)
    }

    /// The output of the pass is kept: unchanged, the pass is not submitted (§3.13).
    pub fn keeps_output(&mut self) -> &mut Self {
        self.edit(|pass| pass.flags.keeps_output = true)
    }

    /// The pass stays after the pass `pass`, without an edge of data (§3.8).
    pub fn anchor_after(&mut self, pass: NameKey) -> &mut Self {
        self.edit(|declared| declared.anchors.push(pass))
    }

    /// The pass and the pass `with` write disjoint parts of a resource: no edge, no cut between
    /// their writes.
    pub fn concurrent_writes(&mut self, with: NameKey) -> &mut Self {
        self.edit(|declared| declared.concurrent_with.push(with))
    }

    /// Finds the use of `token` in the pass, or notes a foreign token.
    fn use_of(&mut self, token: UseToken) -> Option<&mut DeclaredUse> {
        let rank = self.rank;
        let contribution = self.builder.set.contribution;
        let pass = self.builder.set.passes.get(usize::from(rank))?;
        if token.contribution() != contribution
            || token.pass() != rank
            || usize::from(token.rank()) >= pass.uses.len()
        {
            let name = pass.name;
            self.builder
                .refuse(RenderGraphError::ForeignToken { pass: name });
            return None;
        }
        self.pass()?.uses.get_mut(usize::from(token.rank()))
    }

    /// The write of `token` covers the whole resource: it initializes a resource after an alias.
    pub fn full_write(&mut self, token: UseToken) -> &mut Self {
        if let Some(used) = self.use_of(token) {
            used.full_write = true;
        }
        self
    }

    /// The use of `token` is kept even if the reflection proves it unused.
    pub fn keep_declared(&mut self, token: UseToken) -> &mut Self {
        if let Some(used) = self.use_of(token) {
            used.keep_declared = true;
        }
        self
    }

    /// The code of the pass, given last: the declaration ends.
    pub fn record(mut self, record: Box<dyn PassRecord>) {
        if let Some(pass) = self.pass() {
            pass.record = Some(Arc::from(record));
        }
    }
}

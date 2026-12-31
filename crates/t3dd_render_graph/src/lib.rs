//! The render graph: passes declared once, compiled off the image, recorded only when they
//! change (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`).
//!
//! - **Declaring** (`declare`): a contribution of an author to an output, made off the image by
//!   `PassSetBuilder`: its resources, imports, exports, histories, image blocks and passes, each
//!   use of a pass a typed method that gives back a token, the one way to an index (§3.6).
//! - **Compiling** (`compile`): a pure function of the contributions, off the image, that gives a
//!   form: the order of the passes, their cuts for the API of the device, the lives and the
//!   placement of the transients in the arena of the device, the groups of skip, the plan of
//!   recording (§3.7, §3.8, §3.10, §3.11); its strict replay against the model of the strictest
//!   APIs (§3.14).
//! - **The code of a pass** (`record`): an object owned by the form, called once per unit to
//!   record, with its context: the recorder of the card, the indices of its uses, the image
//!   blocks, the real extent (§3.6, §3.16).

pub mod bind;
pub mod card;
pub(crate) mod commands;
pub mod compile;
pub mod compile_work;
mod content;
pub mod current;
pub mod declare;
pub mod error;
pub mod graphs;
#[cfg(test)]
mod graphs_tests;
pub mod image;
#[cfg(test)]
mod image_tests;
mod loading;
pub mod module;
pub mod nodes;
#[cfg(test)]
mod nodes_tests;
pub mod output;
pub mod policy;
pub mod record;
pub mod settings;
#[cfg(test)]
mod test_kit;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;
pub mod version;

pub use bind::{BoundCase, BoundForm, CardObject, bind};
pub use compile::replay::{ReplayFinding, replay};
pub use compile::{
    CompileInput, CompiledRenderGraph, CutsMode, Footprint, FootprintSource, HeapClasses,
    OrderMode, PassSummary, ResourceShape, compile,
};
pub use compile_work::{CompileEnd, CompilePoster, CompileWork};
pub use current::{CurrentTexture, CurrentTextures, FirstEntry, TextureCell};
pub use declare::{
    BufferRead, BufferReadWrite, BufferWrite, ContributionId, CopyDest, CopySource, DeclaredBuffer,
    DeclaredBufferDesc, DeclaredHistory, DeclaredResource, DeclaredTexture, DeclaredTextureDesc,
    Extent, ImageBlockId, ImportedBuffer, ImportedTexture, LocalRead, PassDecl, PassSet,
    PassSetBuilder, ReadStage, TargetSlot, TextureRead, TextureReadWrite, TextureWrite, Use,
    UseToken,
};
pub use error::RenderGraphError;
pub use graphs::{
    ContributionSink, FootprintsOf, GraphBefore, GraphSettings, PolicyLine, RenderGraphs,
    RenderOutputId, ServeReport, open_upload_regions,
};
pub use image::{ImageCounts, ImagePlan, PassDecision, PlanSwitches, SkipReason};
pub use module::{MODULE, MODULE_NAME, RenderGraphModule, RenderGraphState};
pub use nodes::{
    BlockSlot, ContentSlot, OutputCounts, OutputImage, OutputImageParts, PassFault, image_graph,
};
pub use output::{
    ImageEnd, ImageLoss, OutputDesc, OutputExtent, OutputHooks, OutputOutcome, capacity_for, fits,
    rendered_extent,
};
pub use policy::{ArenaScope, MeasuredPolicy, PolicyChoice};
pub use record::{
    ImageBlockAddress, ImageFacts, NeutralObjects, PassContext, PassRecord, RecordFault, Stamp,
};
pub use version::VersionCell;

// The crate of the module `gpu`, which `requires = ["gpu"]` asks as a dependency (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
// §3.6): linked, its code reached through `t3dd_gpu`.
use t3dd_gpu_module as _;

use t3dd_base::NameKey;

/// Fixed (format): the name said of a pass or a resource a rank does not find, which the tables
/// of a form, made together, never leave.
pub(crate) const UNKNOWN_NAME: NameKey = match NameKey::new("unknown") {
    Ok(key) => key,
    Err(_) => panic!("`unknown` is a name key"),
};

/// The error codes of the domain `render_graph`.
pub mod codes {
    t3dd_base::error_codes! {
        /// A name given twice in one output: the names of the resources, passes and blocks are
        /// unique in it.
        pub NAME_TAKEN = "render_graph.name_taken";
        /// More passes, uses of a pass or image blocks than a token or a rank holds.
        pub TOO_MANY = "render_graph.too_many";
        /// A pass declared without its code.
        pub PASS_WITHOUT_RECORD = "render_graph.pass_without_record";
        /// A use of a buffer given a texture, or the reverse.
        pub WRONG_RESOURCE_KIND = "render_graph.wrong_resource_kind";
        /// A token of another pass given to a pass.
        pub FOREIGN_TOKEN = "render_graph.foreign_token";
        /// A resource the contribution does not hold.
        pub UNKNOWN_RESOURCE = "render_graph.unknown_resource";
        /// An import, a history or a resource already exported, exported.
        pub NOT_EXPORTABLE = "render_graph.not_exportable";
        /// A history of fewer than two layers.
        pub HISTORY_LAYERS = "render_graph.history_layers";
        /// A resource read before any pass wrote it: the compilation is refused.
        pub READ_BEFORE_WRITE = "render_graph.read_before_write";
        /// A pass that uses one range of a texture in two layouts at once: a target sampled in
        /// its own pass, say.
        pub CONFLICTING_USES = "render_graph.conflicting_uses";
        /// The passes and their anchors form a cycle.
        pub CYCLE = "render_graph.cycle";
        /// An anchor, or a declaration of concurrent writes, names no pass of the output.
        pub UNKNOWN_ANCHOR = "render_graph.unknown_anchor";
        /// An import entering without content whose first pass reads it.
        pub IMPORT_MISMATCH = "render_graph.import_mismatch";
        /// An export no pass writes.
        pub EXPORT_NEVER_WRITTEN = "render_graph.export_never_written";
        /// An optional pass whose group reaches an output without a fallback: declare a pass
        /// that clears it, or keep the output.
        pub OPTIONAL_REACHES_OUTPUT = "render_graph.optional_reaches_output";
        /// The first use of a resource that may share its memory reads its content.
        pub ALIASED_READ_UNINITIALIZED = "render_graph.aliased_read_uninitialized";
        /// The memory of the form passes the budget of the device.
        pub MEMORY_OVER_BUDGET = "render_graph.memory_over_budget";
        /// More passes or resources than `render_graph.limits.*` admit.
        pub OVER_LIMITS = "render_graph.over_limits";
        /// A first occupant of a range of the arena without its cut of alias: a fault of the
        /// compilation itself, refused rather than run.
        pub ALIAS_WITHOUT_CUT = "render_graph.alias_without_cut";
        /// No output of that identifier: `render_graph.output.list` says which exist.
        pub UNKNOWN_OUTPUT = "render_graph.unknown_output";
        /// The queue of the contributions is full: the contribution comes back to its author,
        /// who gives it again at the next point of service.
        pub CONTRIBUTION_QUEUE_FULL = "render_graph.contribution_queue_full";
        /// A pipeline set by a pass that did not declare it.
        pub UNDECLARED_PIPELINE = "render_graph.undeclared_pipeline";
        /// A pass switched on or off that is not optional.
        pub NOT_OPTIONAL = "render_graph.not_optional";
        /// A range of levels or layers named on an import, whose levels the graph does not hold:
        /// an import is used whole.
        pub RANGE_ON_IMPORT = "render_graph.range_on_import";
        /// A current import used by a shader or as a depth target: the texture its owner changes
        /// at any image has no view; copy it, or draw into it as a colour target.
        pub CURRENT_IMPORT_USE = "render_graph.current_import_use";
        /// A new form lost its images while it was tried: it is not tried again before a
        /// contribution is deposited or its shape changes.
        pub FORM_REJECTED = "render_graph.form_rejected";
        /// A compilation ended without its form: cancelled by a command, interrupted, or refused
        /// for good by the scheduler. It is not tried again before a contribution is deposited or
        /// its shape changes; an output without a form in place fails, and starts again.
        pub COMPILE_INTERRUPTED = "render_graph.compile_interrupted";
        /// The device of the output ends: its gate is closed.
        pub DEVICE_ENDED = "render_graph.device_ended";
        /// A pass declares more buffers and textures than the whole place of a list of the device
        /// (`gpu.tape.tapes_per_image` times `gpu.validate.declared_per_pass`, the setting to
        /// raise): the card would skip it at every image, so its form is refused.
        pub PASS_OVER_DECLARED = "render_graph.pass_over_declared";
        /// A pass the form in place does not hold or did not bind: a fault of the graph itself.
        pub PASS_UNBOUND = "render_graph.pass_unbound";
        /// The plan took the kept tape of a pass back and the gathering no longer found it: a fault
        /// of the graph itself. The pass is recorded again at the next image.
        pub KEPT_TAPE_MISSING = "render_graph.kept_tape_missing";
        /// The code of a pass panicked as it recorded: the pass is at fault as if it had refused, and
        /// recorded again at the next image. The journal, channel `task`, says the text of the panic.
        pub PASS_PANICKED = "render_graph.pass_panicked";
        /// A node of the graph of an image panicked, or the code of a pass asked for its stamp or
        /// whether it is due: the image is lost, and counts against its form. The journal, channel
        /// `task`, says the text of the panic.
        pub NODE_PANICKED = "render_graph.node_panicked";
        /// The graphics card refused the description of a resource asked for its size in memory: a
        /// size of zero, or too large, a format it does not take. The resource is named, with the
        /// code of the card; the form in place stays.
        pub FOOTPRINT_REFUSED = "render_graph.footprint_refused";
    }
}

//! The commands of the domain `render_graph` of the lot `graphe-L1` (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/006-surface-de-commande.md`
//! §9): the reads of the outputs, their forms, their passes, their resources, their memory, their
//! counts and their times — the compilation in the background of each output among them
//! —; the switches of the optional passes; the table of policy; the trim of
//! the memory. Each reads the state of the module in the world, off the image.

use std::sync::Arc;

use t3dd_base::{HasErrorCode as _, NameKey};
use t3dd_command::CommandError;

use crate::card::CardEntry;
use crate::compile::graph::ResourceRole;
use crate::error::RenderGraphError;
use crate::graphs::RenderOutputId;
use crate::module::RenderGraphState;
use crate::nodes::OutputImage;

/// Fixed (format): the longest text of an identifier of an output, `<slot>v<generation>`.
pub(crate) const ID_BYTES: u32 = 24;

/// Read from `t3dd_base::NAME_KEY_MAX_BYTES`: the longest name of a pass or of a resource.
pub(crate) const NAME_BYTES: u32 = t3dd_base::exact_u32_of_usize(t3dd_base::NAME_KEY_MAX_BYTES);

/// Fixed (format): why a pass has no time of the card when the images timed ran without it.
pub(crate) const NOT_RUN: &str = "no image kept ran this pass, or none is kept yet";

/// The times of the pass `name` in `cards`, the newest image first, or why there is none: the reason of
/// the newest image that ran it, untimed; else that the images timed ran without it; else the reason of
/// the newest image.
pub(crate) fn pass_times(cards: &[CardEntry], name: &str) -> (Vec<u64>, Option<String>) {
    let of_pass = |held: &CardEntry| held.passes.iter().find(|pass| pass.pass == name).cloned();
    let times: Vec<u64> = cards
        .iter()
        .filter_map(|held| of_pass(held)?.card_ns)
        .collect();
    let why = times.is_empty().then(|| {
        let is_timed = |held: &CardEntry| !held.passes.is_empty();
        let told = match cards.iter().find_map(of_pass) {
            None if cards.iter().any(is_timed) => None,
            None => cards.iter().find_map(|held| held.card_why.clone()),
            Some(ran) => ran.untimed.map(|untimed| untimed.why().to_owned()),
        };
        told.unwrap_or_else(|| NOT_RUN.to_owned())
    });
    (times, why)
}

/// How far back the times of the images are given, in nanoseconds: `render_graph.stats.history_ms`.
fn history_of(state: &RenderGraphState) -> u64 {
    t3dd_base::NanoDuration::from_millis(u64::from(state.settings.stats.history_ms)).0
}

/// The refusal of an unknown output.
fn unknown_output() -> CommandError {
    CommandError::new(
        crate::codes::UNKNOWN_OUTPUT,
        t3dd_base::message!(
            "no output of the render graph has that identifier";
            hint = "render_graph.output.list says which exist"
        ),
    )
}

/// The refusal of an unknown pass or resource.
fn unknown_name() -> CommandError {
    CommandError::new(
        crate::codes::UNKNOWN_RESOURCE,
        t3dd_base::message!(
            "the form of the output has no pass or resource of that name";
            hint = "render_graph.pass.list and render_graph.resource.list say which exist"
        ),
    )
}

/// The output named `text` among those of `state`: read without making a text.
fn output_of(state: &RenderGraphState, text: &str) -> Result<RenderOutputId, CommandError> {
    state
        .graphs
        .outputs()
        .find(|(id, _)| id.is_text(text))
        .map(|(id, _)| id)
        .ok_or_else(unknown_output)
}

/// The image of the output named `text` among those of `state`: an unknown output refused as
/// such, an output without an image as an unknown name.
fn image_of(state: &RenderGraphState, text: &str) -> Result<Arc<OutputImage>, CommandError> {
    let id = output_of(state, text)?;
    state.graphs.image(id).ok_or_else(unknown_name)
}

/// The refusal `error` of the render graph as a command gives it: its code, and a sentence.
fn refusal(error: RenderGraphError) -> CommandError {
    match error {
        RenderGraphError::UnknownOutput => unknown_output(),
        RenderGraphError::UnknownResource => unknown_name(),
        RenderGraphError::NotOptional { .. } => CommandError::new(
            crate::codes::NOT_OPTIONAL,
            t3dd_base::message!("the pass is not optional: only an optional pass is switched"),
        ),
        other => CommandError::new(
            other.code(),
            t3dd_base::message!("the render graph refused the command"),
        ),
    }
}

/// A name key of `text`.
fn key_of(text: &str) -> Result<NameKey, CommandError> {
    NameKey::new(text).map_err(|_| unknown_name())
}

/// The text of the use `used` of `form`: `resource:layout`, then `:kept` for a use kept even
/// when the reflection proves it unused (`keep_declared`).
pub(crate) fn use_text(
    form: &crate::compile::CompiledRenderGraph,
    used: &crate::compile::form::FormUse,
) -> String {
    let name = form
        .resource(used.resource)
        .map_or("", |entry| entry.name.as_str());
    named_use_text(name, used)
}

/// The text of the use `used` under `name` (its resource, or its pass): `name:layout`, then
/// `:kept` for a use kept even when the reflection proves it unused.
fn named_use_text(name: &str, used: &crate::compile::form::FormUse) -> String {
    let kept = if used.keep_declared { ":kept" } else { "" };
    format!("{name}:{:?}{kept}", used.access.layout)
}

/// The name of the kind of a pass.
const fn kind_name(kind: t3dd_gpu::PassKind) -> &'static str {
    match kind {
        t3dd_gpu::PassKind::Render => "render",
        t3dd_gpu::PassKind::Compute => "compute",
        t3dd_gpu::PassKind::Copy => "copy",
    }
}

/// The name of a role of a resource.
const fn role_name(role: ResourceRole) -> &'static str {
    match role {
        ResourceRole::Transient => "transient",
        ResourceRole::Kept => "kept",
        ResourceRole::Imported => "imported",
        ResourceRole::HistoryPrevious => "history_previous",
        ResourceRole::HistoryCurrent => "history_current",
    }
}

pub(crate) use set::{
    COMPILE_FAILED, COMPILED, DECLARED_UNUSED, FORM_REJECTED, IMPORT_LOST, PASS_SKIPPED,
    PASS_STATE_CHANGED, SET,
};

#[t3dd_command::command_set(module = "render_graph")]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan,
    };

    use t3dd_base::NameKey;

    use crate::error::RenderGraphError;

    use super::{
        ID_BYTES, NAME_BYTES, history_of, image_of, key_of, kind_name, named_use_text, output_of,
        pass_times, refusal, role_name, unknown_name, use_text,
    };
    use crate::card::{self, CardEntry};
    use crate::codes::{NOT_OPTIONAL, UNKNOWN_OUTPUT, UNKNOWN_RESOURCE};
    use crate::compile::CutsMode;
    use crate::compile::graph::ResourceRole;
    use crate::compile::replay::{ReplayFinding, replay};
    use crate::declare::{ImportedBuffer, ImportedTexture, ResourceOrigin};
    use crate::graphs::PolicyLine;
    use crate::image::PassDecision;
    use crate::module::RenderGraphState;
    use crate::nodes::ImageTiming;
    use crate::policy::ArenaScope;

    /// The arguments of the commands that name one output.
    #[t3dd_command::command_args]
    #[reflect(name = "render_graph.output_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct OutputArgs {
        /// The output, by its identifier as `render_graph.output.list` writes it.
        #[reflect(length(1..=ID_BYTES))]
        pub output: String,
    }

    /// How much of a form `render_graph.graph.get` says.
    #[t3dd_command::command_args]
    #[reflect(name = "render_graph.graph_detail", default)]
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
    pub(crate) enum GraphDetail {
        /// Its counts and its memory.
        #[default]
        Summary,
        /// And its passes in order, their units, their uses.
        Passes,
        /// And the cuts of each boundary, its resources, their lives and their places.
        Full,
    }

    /// The arguments of `render_graph.graph.get`.
    #[t3dd_command::command_args]
    #[reflect(name = "render_graph.graph_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct GraphArgs {
        /// The output.
        #[reflect(length(1..=ID_BYTES))]
        pub output: String,
        /// How much to say; the summary when absent.
        pub detail: Option<GraphDetail>,
    }

    /// The arguments of the commands that name one pass of an output.
    #[t3dd_command::command_args]
    #[reflect(name = "render_graph.pass_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PassArgs {
        /// The output.
        #[reflect(length(1..=ID_BYTES))]
        pub output: String,
        /// The name of the pass.
        #[reflect(length(1..=NAME_BYTES))]
        pub pass: String,
    }

    /// The arguments of `render_graph.resource.get`.
    #[t3dd_command::command_args]
    #[reflect(name = "render_graph.resource_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ResourceArgs {
        /// The output.
        #[reflect(length(1..=ID_BYTES))]
        pub output: String,
        /// The name of the resource.
        #[reflect(length(1..=NAME_BYTES))]
        pub resource: String,
    }

    /// The arguments of `render_graph.memory.get`.
    #[t3dd_command::command_args]
    #[reflect(name = "render_graph.memory_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct MemoryArgs {
        /// The output; every output when absent.
        #[reflect(length(1..=ID_BYTES))]
        pub output: Option<String>,
    }

    /// The arguments of `render_graph.timing.read`.
    #[t3dd_command::command_args]
    #[reflect(name = "render_graph.timing_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TimingArgs {
        /// The output.
        #[reflect(length(1..=ID_BYTES))]
        pub output: String,
        /// The most images, the newest first; every one the ring keeps when absent.
        #[reflect(range(1..=65_535))]
        pub images: Option<u32>,
    }

    /// The arguments of `render_graph.policy.list`.
    #[t3dd_command::command_args]
    #[reflect(name = "render_graph.policy_list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PolicyListArgs {
        /// The device, by its group; every device of an output when absent.
        pub device: Option<u32>,
    }

    /// A path blocked: what it waits for, and why.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.blocked_path", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct BlockedPath {
        /// What is missing.
        pub capability: String,
        /// What it blocks, and until when.
        pub reason: String,
    }

    /// The arena of a device, as the state of the module says it.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.device_status", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct DeviceStatus {
        /// The device, by its group.
        pub device: u32,
        /// The bytes of its arena, every class together.
        pub arena_bytes: u64,
        /// The largest arena a form in place on it asks.
        pub peak_bytes: u64,
        /// The outputs open on it.
        pub outputs: u32,
    }

    /// The counts of the images of an output.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.image_counts", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ImageCountsEntry {
        /// Images planned.
        pub images: u64,
        /// Passes recorded.
        pub recorded: u64,
        /// Passes whose kept tape was taken back.
        pub kept: u64,
        /// Passes skipped.
        pub skipped: u64,
        /// Passes at fault, skipped with their group.
        pub faults: u64,
        /// The last pass at fault noted since the output opened; empty without one.
        pub last_fault_pass: String,
        /// Why it was at fault, its error code: what its recording gave, or the refusal of the card
        /// (`gpu.tape_full`); empty without one.
        pub last_fault_code: String,
        /// Images lost.
        pub images_lost: u64,
        /// Tokens refused.
        pub tokens_refused: u64,
        /// Tapes the card refused to keep.
        pub keep_refused: u64,
        /// Passes without a stamp of their own, at the last image.
        pub passes_without_stamp: u64,
        /// Imports whose producer is gone, at the last image.
        pub imports_lost: u64,
        /// Forms made since the output opened.
        pub compiled: u64,
        /// Compilations refused since the output opened.
        pub refused: u64,
        /// New graphs given up since the output opened, their images lost.
        pub forms_rejected: u64,
        /// Compilations posted in the background since the output opened.
        pub compilations_posted: u64,
        /// Compilations cancelled since the output opened, by the module or by
        /// `module.background.cancel`.
        pub compilations_cancelled: u64,
        /// Compilations interrupted since the output opened: a panic, or the scheduler that
        /// stopped.
        pub compilations_interrupted: u64,
        /// Demands of a compilation whose post was refused since the output opened, once each.
        pub compilations_refused_to_post: u64,
        /// Compilations finished since the output opened whose graph was dropped: the shape had
        /// gone back to the graph in place meanwhile.
        pub compilations_stale: u64,
        /// Compilations finished since the output opened whose graph was dropped because no
        /// board of the outputs was there at their end: they are posted again.
        pub compilations_let_go: u64,
        /// How long its last compilation took, in microseconds; 0 before one.
        pub last_compile_us: u64,
    }

    /// The counts of an output, its facts `facts` and its image `image`.
    fn counts_of(
        facts: Option<crate::graphs::OutputFacts>,
        image: Option<&crate::nodes::OutputImage>,
    ) -> ImageCountsEntry {
        let read = |counter: &core::sync::atomic::AtomicU64| {
            counter.load(core::sync::atomic::Ordering::Relaxed)
        };
        let mut entry = facts.map_or_else(ImageCountsEntry::default, |facts| ImageCountsEntry {
            compiled: facts.compiled,
            refused: facts.refused,
            forms_rejected: facts.forms_rejected,
            compilations_posted: facts.compilations_posted,
            compilations_cancelled: facts.compilations_cancelled,
            compilations_interrupted: facts.compilations_interrupted,
            compilations_refused_to_post: facts.compilations_refused_to_post,
            compilations_stale: facts.compilations_stale,
            compilations_let_go: facts.compilations_let_go,
            last_compile_us: facts.last_compile_ns / t3dd_base::NS_PER_US,
            last_fault_pass: facts
                .last_fault
                .map_or_else(String::new, |fault| fault.pass.as_str().to_owned()),
            last_fault_code: facts
                .last_fault
                .map_or_else(String::new, |fault| fault.code.as_str().to_owned()),
            ..ImageCountsEntry::default()
        });
        if let Some(image) = image {
            let counts = &image.counts;
            entry.images = read(&counts.images);
            entry.recorded = read(&counts.recorded);
            entry.kept = read(&counts.kept);
            entry.skipped = read(&counts.skipped);
            entry.faults = read(&counts.faults);
            entry.images_lost = read(&counts.images_lost);
            entry.tokens_refused = read(&counts.tokens_refused);
            entry.keep_refused = read(&counts.keep_refused);
            entry.passes_without_stamp = read(&counts.without_stamp);
            entry.imports_lost = read(&counts.imports_lost);
        }
        entry
    }

    /// The compilation of an output in the background, as `render_graph.status` says it.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.compilation_status", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct CompilationStatus {
        /// `idle`, `in_flight`, or `waiting`: a demand without a work in flight, refused or
        /// waiting for its retry.
        pub state: String,
        /// `interactive` or `normal`; empty at rest.
        pub priority: String,
        /// Since its post, or since its demand began to wait, in milliseconds.
        pub age_ms: u64,
        /// The case of the ticket of the work in flight, as `module.background.list` shows it
        /// and `module.background.cancel` takes it.
        pub ticket_case: u32,
        /// The number of post of that ticket.
        pub ticket_sequence: u32,
        /// Whether the module asked the work in flight to be cancelled while it rested.
        pub cancel_asked: bool,
        /// Whether a newer demand waits for the end of the work in flight.
        pub waiting: bool,
        /// The priority of that demand; empty when none waits.
        pub waiting_priority: String,
        /// When a post refused for the reserve of the jobs is tried again, in milliseconds; 0
        /// otherwise.
        pub retry_in_ms: u64,
        /// The code of the last refusal of a post, while it stands; empty otherwise.
        pub refused_code: String,
    }

    /// The compilation of `facts`, as the status says it.
    fn compilation_of(facts: Option<crate::graphs::CompilationFacts>) -> CompilationStatus {
        use crate::graphs::CompilationState;
        let Some(facts) = facts else {
            return CompilationStatus::default();
        };
        let priority = |priority: Option<t3dd_command::JobPriority>| {
            priority.map_or_else(String::new, |priority| priority.as_str().to_owned())
        };
        let millis = |nanos: u64| nanos / t3dd_base::NS_PER_MS;
        CompilationStatus {
            state: match facts.state {
                CompilationState::Idle => "idle",
                CompilationState::InFlight => "in_flight",
                CompilationState::Waiting => "waiting",
            }
            .to_owned(),
            priority: priority(facts.priority),
            age_ms: millis(facts.age_ns),
            ticket_case: facts.ticket.map_or(0, t3dd_module::BackgroundTicket::case),
            ticket_sequence: facts
                .ticket
                .map_or(0, t3dd_module::BackgroundTicket::sequence),
            cancel_asked: facts.cancel_asked,
            waiting: facts.waiting.is_some(),
            waiting_priority: priority(facts.waiting),
            retry_in_ms: millis(facts.retry_in_ns),
            refused_code: facts
                .refused
                .map_or_else(String::new, |code| code.as_str().to_owned()),
        }
    }

    /// An output, as the state of the module says it.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.output_status", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct OutputStatus {
        /// Its identifier.
        pub id: String,
        /// Its name.
        pub name: String,
        /// Its shape key, in hexadecimal; empty before a first compilation.
        pub shape_key: String,
        /// The extent its owner asks, width and height.
        pub extent: Vec<u32>,
        /// The capacity of its form; the largest extent a word holds when nothing in it follows the
        /// extent of the output.
        pub capacity: Vec<u32>,
        /// The code of its last compilation refused, while it stands; empty otherwise.
        pub failed_code: String,
        /// The pass that refusal names, when it names one.
        pub failed_pass: String,
        /// The resource that refusal names, or the name it says given twice or past a bound,
        /// when it names one.
        pub failed_resource: String,
        /// The sentence of that refusal, as the module says it; empty otherwise.
        pub failed_message: String,
        /// Where its graphs stand: `none`, `waiting` (a new one waits for its owner to put it in
        /// the place of the one that draws), `on_trial` (in place, no image of it left yet) or
        /// `proved`.
        pub trial: String,
        /// The images the graph in place lost in a row by a fault of its own.
        pub lost_images: u32,
        /// The images lost in a row because the upload ring, which can grow no more, had no room for a
        /// pass that is not at fault: the last image stays in place meanwhile. 0 when images leave.
        pub images_without_room: u32,
        /// The first of those passes; empty when images leave.
        pub pass_without_room: String,
        /// The graphs it holds, their memory with them: one at rest, four at most.
        pub forms_held: u32,
        /// The counts of its images.
        pub counts: ImageCountsEntry,
        /// Its compilation in the background.
        pub compilation: CompilationStatus,
    }

    /// The state of the module.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.status_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct StatusResult {
        /// The arena of each device.
        pub devices: Vec<DeviceStatus>,
        /// Each output open.
        pub outputs: Vec<OutputStatus>,
        /// The passes without a stamp of their own at the last image, every output together.
        pub passes_without_stamp: u64,
        /// The paths blocked.
        pub blocked: Vec<BlockedPath>,
    }

    /// The text of a shape key, in hexadecimal; empty for none.
    fn key_text(key: Option<u64>) -> String {
        key.map_or_else(String::new, |key| format!("{key:016x}"))
    }

    /// The state of the module: its devices, its outputs, what is blocked.
    ///
    /// Per device its arena; per output its shape key, extent, capacity, refusal, counts and
    /// compilation in the background — its state, priority, age and ticket —; the passes without
    /// a stamp of their own at the last image; the paths blocked.
    #[command(name = "render_graph.status", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn render_graph_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<StatusResult, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            let blocked = |capability: &str, reason: &str| BlockedPath {
                capability: capability.to_owned(),
                reason: reason.to_owned(),
            };
            let mut result = StatusResult {
                devices: state
                    .graphs
                    .device_memory()
                    .map(|device| DeviceStatus {
                        device: device.device,
                        arena_bytes: device.heap_bytes.iter().sum(),
                        peak_bytes: device.forms_bytes,
                        outputs: device.outputs,
                    })
                    .collect(),
                blocked: vec![blocked(
                    "the measures of the table of policy of a graphics card",
                    "not made yet: every graphics card takes the lines it takes unmeasured",
                )],
                ..StatusResult::default()
            };
            let now = state.clock.now().0;
            for (id, name) in state.graphs.outputs() {
                let image = state.graphs.image(id);
                let facts = state.graphs.output_facts(id);
                let failure = state.graphs.failure(id);
                let counts = counts_of(facts, image.as_deref());
                result.passes_without_stamp += counts.passes_without_stamp;
                result.outputs.push(OutputStatus {
                    id: id.to_text(),
                    name: name.as_str().to_owned(),
                    shape_key: key_text(state.graphs.shape_key(id)),
                    extent: facts.map_or_else(Vec::new, |facts| facts.extent.to_vec()),
                    capacity: facts.map_or_else(Vec::new, |facts| facts.capacity.to_vec()),
                    failed_code: failure.map_or_else(String::new, |error| {
                        t3dd_base::HasErrorCode::code(&error).as_str().to_owned()
                    }),
                    failed_pass: failure
                        .and_then(|error| error.pass())
                        .map_or_else(String::new, |pass| pass.as_str().to_owned()),
                    failed_resource: failure
                        .and_then(|error| error.resource().or_else(|| error.name()))
                        .map_or_else(String::new, |resource| resource.as_str().to_owned()),
                    failed_message: failure.map_or_else(String::new, |error| error.to_string()),
                    trial: facts.map_or("", |facts| facts.trial.as_str()).to_owned(),
                    lost_images: facts.map_or(0, |facts| facts.lost_images),
                    images_without_room: facts.map_or(0, |facts| facts.images_without_room),
                    pass_without_room: facts
                        .and_then(|facts| facts.pass_without_room)
                        .map_or_else(String::new, |pass| pass.as_str().to_owned()),
                    forms_held: facts.map_or(0, |facts| facts.forms_held),
                    counts,
                    compilation: compilation_of(state.graphs.compilation(id, now)),
                });
            }
            result
        })
    }

    /// An output.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.output_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct OutputEntry {
        /// Its identifier.
        pub id: String,
        /// Its name.
        pub name: String,
        /// Its device, by its group.
        pub device: u32,
        /// Its contributions.
        pub contributions: u32,
        /// The passes of its form; 0 before one.
        pub passes: u32,
        /// The capacity of its form, width and height.
        pub capacity: Vec<u32>,
        /// The version of its form: its shape key, the content hash of what shapes it, in
        /// hexadecimal; empty before a first compilation.
        pub shape_key: String,
    }

    /// The outputs.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.output_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct OutputList {
        /// The outputs.
        pub outputs: Vec<OutputEntry>,
    }

    /// The outputs: identifier, name, device, contributions, passes, capacity, shape key.
    #[command(name = "render_graph.output.list", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn render_graph_output_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<OutputList, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| OutputList {
            outputs: state
                .graphs
                .outputs()
                .map(|(id, name)| {
                    let image = state.graphs.image(id);
                    let facts = state.graphs.output_facts(id);
                    OutputEntry {
                        id: id.to_text(),
                        name: name.as_str().to_owned(),
                        device: facts.map_or(0, |facts| facts.device),
                        contributions: facts.map_or(0, |facts| facts.contributions),
                        passes: image.as_ref().map_or(0, |image| {
                            t3dd_base::saturated_u32(image.form().passes.len())
                        }),
                        capacity: image
                            .map_or_else(Vec::new, |image| image.form().capacity().to_vec()),
                        shape_key: key_text(state.graphs.shape_key(id)),
                    }
                })
                .collect(),
        })
    }

    /// A pass of a form.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.pass_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PassEntry {
        /// Its name.
        pub name: String,
        /// Its contribution.
        pub contribution: u32,
        /// Its kind, from its uses.
        pub kind: String,
        /// Its queue: `main` (no pass is given the asynchronous queue yet).
        pub queue: String,
        /// Its fused chain: empty (no pass is fused with another yet).
        pub chain: String,
        /// Its position in the order of submission.
        pub position: u32,
        /// The most units it is cut into.
        pub units: u32,
        /// What the last image did with it: recorded, kept, or skipped and why.
        pub last: String,
        /// The words of its tape at its last recording, its units together.
        pub tape_words: u64,
        /// Its uses, each `resource:layout`, then `:kept` for a use kept even when the
        /// reflection proves it unused; empty in a list.
        pub uses: Vec<String>,
        /// The cuts at its entry and at its exit; empty in a list.
        pub cuts: Vec<String>,
        /// Its group of skip, by the names of its passes; empty in a list.
        pub group: Vec<String>,
        /// The stamp it gave at the last image, in hexadecimal; empty in a list or before.
        pub stamp: String,
        /// Its times on the card at the last images kept (`render_graph.stats.history_ms`), the newest
        /// first, in nanoseconds; empty in a list.
        pub card_ns: Vec<u64>,
        /// Why there is none; absent in a list, and when there are some.
        #[reflect(trusted)]
        pub card_why: Option<String>,
    }

    /// The passes of a form.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.pass_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PassList {
        /// The passes, in the order of submission.
        pub passes: Vec<PassEntry>,
    }

    /// How much of a pass its entry says.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum PassDetail {
        /// Its name, kind, queue, units, what the last image did.
        List,
        /// And its uses.
        Uses,
        /// And its cuts, its group of skip, its stamp.
        Full,
    }

    /// The entry of the pass at `position` of `image`, as much as `detail` says.
    fn pass_entry(
        image: &crate::nodes::OutputImage,
        position: usize,
        detail: PassDetail,
    ) -> Option<PassEntry> {
        let form = image.form();
        let pass = form.pass_at(position)?;
        let mut entry = PassEntry {
            name: pass.name.as_str().to_owned(),
            contribution: pass.contribution.0,
            kind: kind_name(pass.kind).to_owned(),
            queue: "main".to_owned(),
            chain: String::new(),
            position: t3dd_base::saturated_u32(position),
            units: pass.max_units,
            last: image
                .decision(position)
                .map_or("not_planned", PassDecision::as_str)
                .to_owned(),
            tape_words: image.tape_words(position),
            ..PassEntry::default()
        };
        if detail != PassDetail::List {
            entry.uses = form
                .uses_at(position)
                .iter()
                .map(|used| use_text(form, used))
                .collect();
        }
        if detail == PassDetail::Full {
            entry.cuts = form
                .entry_at(position)
                .iter()
                .map(|cut| format!("entry {cut:?}"))
                .chain(
                    form.exit_at(position)
                        .iter()
                        .map(|cut| format!("exit {cut:?}")),
                )
                .collect();
            entry.group = form
                .group_at(position)
                .iter()
                .filter_map(|&member| {
                    form.pass_at(usize::try_from(member).ok()?)
                        .map(|member| member.name.as_str().to_owned())
                })
                .collect();
            entry.stamp = key_text(image.last_stamp(position));
        }
        Some(entry)
    }

    /// The passes of `image` in order, each as much as `detail` says.
    fn pass_entries(image: &crate::nodes::OutputImage, detail: PassDetail) -> Vec<PassEntry> {
        (0..image.form().passes.len())
            .filter_map(|position| pass_entry(image, position, detail))
            .collect()
    }

    /// The times on the card of the pass `name` at `images`, the newest first, or why there is none.
    fn card_of_pass(
        image: &crate::nodes::OutputImage,
        images: &[Option<t3dd_gpu::NumberedImage>],
        name: &str,
    ) -> (Vec<u64>, Option<String>) {
        let cards = card::of_images(image.device().as_deref(), images);
        pass_times(&cards, name)
    }

    /// The passes of an output and what the last image did with each.
    ///
    /// Each its name, contribution, kind, queue, chain, units, and the words of its tape.
    #[command(name = "render_graph.pass.list", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT), example(args = "{\"output\":\"0v1\"}"))]
    fn render_graph_pass_list(
        args: &OutputArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PassList, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            let id = output_of(state, &args.output)?;
            Ok(PassList {
                passes: state
                    .graphs
                    .image(id)
                    .map_or_else(Vec::new, |image| pass_entries(&image, PassDetail::List)),
            })
        })?
    }

    /// One pass of an output: its uses, its cuts, its group of skip, its stamp, its times on the card.
    #[command(name = "render_graph.pass.get", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT, UNKNOWN_RESOURCE), example(args = "{\"output\":\"0v1\",\"pass\":\"draw\"}"))]
    fn render_graph_pass_get(
        args: &PassArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PassEntry, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            let image = image_of(state, &args.output)?;
            let position = image
                .form()
                .pass_names()
                .position(|name| name.as_str() == args.pass)
                .ok_or_else(unknown_name)?;
            let mut entry =
                pass_entry(&image, position, PassDetail::Full).ok_or_else(unknown_name)?;
            let mut images = Vec::new();
            image.timings(usize::MAX, history_of(state), |timing| {
                images.push(timing.numbered);
            });
            (entry.card_ns, entry.card_why) = card_of_pass(&image, &images, &args.pass);
            Ok(entry)
        })?
    }

    /// A compiled form, as `render_graph.graph.get` says it.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.graph_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct GraphResult {
        /// Its passes, in the order of submission.
        pub pass_count: u32,
        /// Its resources.
        pub resource_count: u32,
        /// The passes culled.
        pub culled: Vec<CulledPass>,
        /// Its memory.
        pub memory: OutputMemory,
        /// Its passes in order, from `passes` on; their cuts from `full` on.
        pub passes: Vec<PassEntry>,
        /// Its resources, their lives and their places, with `full`.
        pub resources: Vec<ResourceEntry>,
    }

    /// The compiled form of an output, as much as `detail` asks.
    ///
    /// Its order, queues, chains, units, the cuts of each boundary, its resources, their lives
    /// and their places.
    #[command(name = "render_graph.graph.get", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT), example(args = "{\"output\":\"0v1\"}"), example(args = "{\"output\":\"0v1\",\"detail\":\"full\"}"))]
    fn render_graph_graph_get(
        args: &GraphArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<GraphResult, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            let id = output_of(state, &args.output)?;
            let Some(image) = state.graphs.image(id) else {
                return Ok(GraphResult::default());
            };
            let form = image.form();
            let detail = args.detail.unwrap_or_default();
            let mut result = GraphResult {
                pass_count: t3dd_base::saturated_u32(form.passes.len()),
                resource_count: t3dd_base::saturated_u32(form.resources.len()),
                culled: culled_of(form),
                memory: memory_of(id, &image),
                ..GraphResult::default()
            };
            if detail != GraphDetail::Summary {
                result.passes = pass_entries(
                    &image,
                    if detail == GraphDetail::Full {
                        PassDetail::Full
                    } else {
                        PassDetail::Uses
                    },
                );
            }
            if detail == GraphDetail::Full {
                result.resources = resource_entries(form);
            }
            Ok(result)
        })?
    }

    /// What the strict replay found.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.check_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct CheckResult {
        /// The findings, empty for a right form.
        pub findings: Vec<String>,
    }

    /// The strict replay of the form in place of an output, against the model of the strictest
    /// APIs.
    #[command(name = "render_graph.graph.check", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT), example(args = "{\"output\":\"0v1\"}"))]
    fn render_graph_graph_check(
        args: &OutputArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<CheckResult, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            let id = output_of(state, &args.output)?;
            Ok(CheckResult {
                findings: state.graphs.image(id).map_or_else(Vec::new, |image| {
                    replay(image.form())
                        .iter()
                        .map(|finding: &ReplayFinding| format!("{finding:?}"))
                        .collect()
                }),
            })
        })?
    }

    /// A place in an arena: its class of heap, its offset, its bytes.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.place", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Place {
        /// The class of heap.
        pub class: u32,
        /// The offset in the heap of its class.
        pub offset: u64,
        /// The bytes.
        pub bytes: u64,
    }

    impl From<crate::compile::memory::Placed> for Place {
        fn from(placed: crate::compile::memory::Placed) -> Self {
            Self {
                class: u32::from(placed.class),
                offset: placed.offset,
                bytes: placed.bytes,
            }
        }
    }

    /// A resource of a form.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.resource_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ResourceEntry {
        /// Its name.
        pub name: String,
        /// Its kind: transient, kept, exported, imported, a layer of a history.
        pub kind: String,
        /// Its description: its format, extent, levels and layers, or its bytes, or what it
        /// imports.
        pub description: String,
        /// Its first and last position, for a transient.
        pub life: Vec<u32>,
        /// Its place in the arena, for a transient placed.
        pub place: Option<Place>,
        /// The transients whose bytes it shares.
        pub aliases: Vec<String>,
        /// Its uses, each `pass:layout`; empty in a list.
        pub uses: Vec<String>,
    }

    /// The resources of a form.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.resource_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ResourceList {
        /// The resources.
        pub resources: Vec<ResourceEntry>,
    }

    /// The kind of the resource `resource`.
    fn resource_kind(resource: &crate::compile::form::FormResource) -> &'static str {
        if resource.role == ResourceRole::Kept && resource.exits {
            "exported"
        } else {
            role_name(resource.role)
        }
    }

    /// The description of the origin `origin`.
    fn describe(origin: &ResourceOrigin) -> String {
        let texture = |desc: &crate::declare::DeclaredTextureDesc| {
            format!(
                "texture {:?} {:?} mips {} layers {} samples {}",
                desc.format, desc.extent, desc.mips, desc.layers, desc.samples
            )
        };
        match origin {
            ResourceOrigin::Texture(desc) => texture(desc),
            ResourceOrigin::Buffer(desc) => format!("buffer {} bytes", desc.bytes),
            ResourceOrigin::ImportedTexture(ImportedTexture::Fixed { texture, .. }) => {
                format!("imported texture {texture}")
            }
            ResourceOrigin::ImportedTexture(ImportedTexture::Varying(textures)) => {
                format!(
                    "imported texture, one of {} per image in flight",
                    textures.len()
                )
            }
            ResourceOrigin::ImportedTexture(ImportedTexture::Current(cell)) => {
                cell.read().map_or_else(
                    || "imported texture its owner changes, none published".to_owned(),
                    |current| {
                        format!(
                            "imported texture its owner changes, now {} {:?} {:?}",
                            current.texture, current.format, current.extent
                        )
                    },
                )
            }
            ResourceOrigin::ImportedBuffer(ImportedBuffer::Fixed { buffer, .. }) => {
                format!("imported buffer {buffer}")
            }
            ResourceOrigin::ImportedBuffer(ImportedBuffer::Varying(buffers)) => {
                format!(
                    "imported buffer, one of {} per image in flight",
                    buffers.len()
                )
            }
            ResourceOrigin::HistoryPrevious(desc, layers)
            | ResourceOrigin::HistoryCurrent(desc, layers) => {
                format!("history of {layers} layers, {}", texture(desc))
            }
        }
    }

    /// The entry of the resource of rank `rank` of `form`, its uses when `detailed`.
    fn resource_entry(
        form: &crate::compile::CompiledRenderGraph,
        rank: usize,
        detailed: bool,
    ) -> Option<ResourceEntry> {
        let resource = form.resources.get(rank)?;
        let at = u32::try_from(rank).ok()?;
        let mut entry = ResourceEntry {
            name: resource.name.as_str().to_owned(),
            kind: resource_kind(resource).to_owned(),
            description: describe(&resource.origin),
            life: resource.life.map_or_else(Vec::new, |life| life.to_vec()),
            place: resource.placed.map(Place::from),
            aliases: resource.placed.map_or_else(Vec::new, |mine| {
                form.resources
                    .iter()
                    .enumerate()
                    .filter(|(other, entry)| {
                        *other != rank && entry.placed.is_some_and(|theirs| theirs.overlaps(mine))
                    })
                    .map(|(_, entry)| entry.name.as_str().to_owned())
                    .collect()
            }),
            uses: Vec::new(),
        };
        if detailed {
            for (position, pass) in form.passes.iter().enumerate() {
                for used in form
                    .uses_at(position)
                    .iter()
                    .filter(|used| used.resource == at)
                {
                    entry.uses.push(named_use_text(pass.name.as_str(), used));
                }
            }
        }
        Some(entry)
    }

    /// The resources of `form` in order, without their uses.
    fn resource_entries(form: &crate::compile::CompiledRenderGraph) -> Vec<ResourceEntry> {
        (0..form.resources.len())
            .filter_map(|rank| resource_entry(form, rank, false))
            .collect()
    }

    /// The resources of an output: name, kind, description, life, place, aliases.
    #[command(name = "render_graph.resource.list", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT), example(args = "{\"output\":\"0v1\"}"))]
    fn render_graph_resource_list(
        args: &OutputArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ResourceList, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            let id = output_of(state, &args.output)?;
            Ok(ResourceList {
                resources: state
                    .graphs
                    .image(id)
                    .map_or_else(Vec::new, |image| resource_entries(image.form())),
            })
        })?
    }

    /// One resource of an output and its uses.
    #[command(name = "render_graph.resource.get", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT, UNKNOWN_RESOURCE), example(args = "{\"output\":\"0v1\",\"resource\":\"scene\"}"))]
    fn render_graph_resource_get(
        args: &ResourceArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ResourceEntry, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            let image = image_of(state, &args.output)?;
            let form = image.form();
            let rank = form
                .resources
                .iter()
                .position(|resource| resource.name.as_str() == args.resource)
                .ok_or_else(unknown_name)?;
            resource_entry(form, rank, true).ok_or_else(unknown_name)
        })?
    }

    /// A range of an arena and the transient that holds it.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.arena_range", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ArenaRange {
        /// The transient.
        pub resource: String,
        /// Its place.
        pub place: Place,
        /// Its first and last position.
        pub life: Vec<u32>,
    }

    /// The memory of the form of an output.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.output_memory", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct OutputMemory {
        /// The output.
        pub output: String,
        /// The bytes of its arena of one region, by class of heap.
        pub classes: Vec<u64>,
        /// The bytes of its arenas of transients, one per region of the upload ring for an arena
        /// per image in flight.
        pub arena_bytes: u64,
        /// The bytes of the arena of one region; the whole arena when it is the device's.
        pub region_arena_bytes: u64,
        /// The sum of the sizes live at its worst pass: the lower bound of its placement.
        pub lower_bound: u64,
        /// The sum of its transients, as if none shared.
        pub transient_sum: u64,
        /// The bytes of its kept resources.
        pub kept_bytes: u64,
        /// Whether it passes `render_graph.memory.warn_permille` of the budget.
        pub warns: bool,
        /// Its transients by range of the arena.
        pub ranges: Vec<ArenaRange>,
    }

    /// The arena of a device.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.device_memory", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct DeviceMemoryEntry {
        /// The device, by its group.
        pub device: u32,
        /// The bytes of its heap of each class.
        pub classes: Vec<u64>,
        /// The largest arena a form in place on it asks: its peak.
        pub peak_bytes: u64,
        /// Its generation, raised each time it is made anew.
        pub generation: u64,
        /// The heaps it replaced, not given back yet.
        pub stale_heaps: u32,
    }

    /// The memory of the forms and of the arenas.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.memory_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct MemoryResult {
        /// The arena of each device; empty when one output is asked.
        pub devices: Vec<DeviceMemoryEntry>,
        /// The memory of the form of each output asked.
        pub outputs: Vec<OutputMemory>,
    }

    /// The memory of the form of the output `id`, its image `image`.
    fn memory_of(
        id: crate::graphs::RenderOutputId,
        image: &crate::nodes::OutputImage,
    ) -> OutputMemory {
        let form = image.form();
        OutputMemory {
            output: id.to_text(),
            classes: form.arena.to_vec(),
            arena_bytes: form.arena_bytes(),
            region_arena_bytes: form.region_arena_bytes(),
            lower_bound: form.lower_bound(),
            transient_sum: form.transient_sum(),
            kept_bytes: form.kept_bytes(),
            warns: form.warns(),
            ranges: form
                .resources
                .iter()
                .filter_map(|resource| {
                    let placed = resource.placed?;
                    Some(ArenaRange {
                        resource: resource.name.as_str().to_owned(),
                        place: Place::from(placed),
                        life: resource.life.map_or_else(Vec::new, |life| life.to_vec()),
                    })
                })
                .collect(),
        }
    }

    /// The memory of the transients, of every output or of one.
    ///
    /// The arena of each device, its heaps, its peak; the form of each output, its classes, its
    /// lower bound, its transients by range.
    #[command(name = "render_graph.memory.get", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT), example(args = "{}"), example(args = "{\"output\":\"0v1\"}"))]
    fn render_graph_memory_get(
        args: &MemoryArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<MemoryResult, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            let asked = args
                .output
                .as_deref()
                .map(|output| output_of(state, output))
                .transpose()?;
            let mut result = MemoryResult::default();
            if asked.is_none() {
                result.devices = state
                    .graphs
                    .device_memory()
                    .map(|device| DeviceMemoryEntry {
                        device: device.device,
                        classes: device.heap_bytes.to_vec(),
                        peak_bytes: device.forms_bytes,
                        generation: device.generation,
                        stale_heaps: device.stale_heaps,
                    })
                    .collect();
            }
            for (id, _) in state.graphs.outputs() {
                if asked.is_some_and(|asked| asked != id) {
                    continue;
                }
                if let Some(image) = state.graphs.image(id) {
                    result.outputs.push(memory_of(id, &image));
                }
            }
            Ok(result)
        })?
    }

    /// A pass culled and the first resource it writes that nothing reads.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.culled_pass", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct CulledPass {
        /// The pass.
        pub pass: String,
        /// The resource nothing reads; empty when it writes none.
        pub resource: String,
    }

    /// The passes culled at the compilation of `form`.
    fn culled_of(form: &crate::compile::CompiledRenderGraph) -> Vec<CulledPass> {
        form.culled()
            .iter()
            .map(|(pass, unread)| CulledPass {
                pass: pass.as_str().to_owned(),
                resource: unread.as_ref().map_or("", NameKey::as_str).to_owned(),
            })
            .collect()
    }

    /// The counts of an output.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.stats_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct StatsResult {
        /// The counts of its images and of its compilations.
        pub counts: ImageCountsEntry,
        /// The passes culled at its compilation.
        pub culled: Vec<CulledPass>,
    }

    /// The counts of the images of an output and of its compilations, and what its compilation
    /// culled.
    #[command(name = "render_graph.stats.read", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT), example(args = "{\"output\":\"0v1\"}"))]
    fn render_graph_stats_read(
        args: &OutputArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<StatsResult, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            let id = output_of(state, &args.output)?;
            let image = state.graphs.image(id);
            Ok(StatsResult {
                counts: counts_of(state.graphs.output_facts(id), image.as_deref()),
                culled: image.map_or_else(Vec::new, |image| culled_of(image.form())),
            })
        })?
    }

    /// The times of the processor of the three nodes of one image.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.image_timing", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ImageTimingEntry {
        /// The number of the image.
        pub image: u64,
        /// The node of the plan, in nanoseconds.
        pub plan_ns: u64,
        /// The recording, every unit together, in nanoseconds of the processor.
        pub record_ns: u64,
        /// The node of the gathering, in nanoseconds.
        pub gather_ns: u64,
        /// Its times on the card, whole and by pass.
        pub card: CardEntry,
    }

    /// The times of an output.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.timing_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TimingResult {
        /// The times of the processor of the three nodes, per image, the newest first, within
        /// `render_graph.stats.history_ms` of the newest.
        pub images: Vec<ImageTimingEntry>,
    }

    /// The times of an output, per image: the processor, by node, and the card, by pass.
    ///
    /// The card ends an image after the processor: the newest have no time of the card yet.
    #[command(name = "render_graph.timing.read", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT), example(args = "{\"output\":\"0v1\"}"), example(args = "{\"output\":\"0v1\",\"images\":4}"))]
    fn render_graph_timing_read(
        args: &TimingArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<TimingResult, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            let id = output_of(state, &args.output)?;
            let images = args.images.map_or(usize::MAX, |images| {
                usize::try_from(images).unwrap_or(usize::MAX)
            });
            let Some(image) = state.graphs.image(id) else {
                return Ok(TimingResult::default());
            };
            let mut read = Vec::new();
            image.timings(images, history_of(state), |timing| read.push(timing));
            let numbered: Vec<_> = read.iter().map(|timing| timing.numbered).collect();
            let cards = card::of_images(image.device().as_deref(), &numbered);
            let entry = |(timing, card): (ImageTiming, CardEntry)| ImageTimingEntry {
                image: timing.image,
                plan_ns: timing.plan_ns,
                record_ns: timing.record_ns,
                gather_ns: timing.gather_ns,
                card,
            };
            Ok(TimingResult {
                images: read.into_iter().zip(cards).map(entry).collect(),
            })
        })?
    }

    /// What a switch of a pass did.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.switched", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Switched {
        /// Whether the pass is now off.
        pub off: bool,
    }

    /// Switches the optional pass of `args` of `state` to `off`: taken at the next image, even
    /// while one runs; said only when its state changed.
    fn switch(
        state: &mut RenderGraphState,
        args: &PassArgs,
        off: bool,
    ) -> Result<Switched, CommandError> {
        let id = output_of(state, &args.output)?;
        let name = key_of(&args.pass)?;
        state.graphs.switch(id, name, off).map_err(refusal)?;
        Ok(Switched { off })
    }

    /// Switches an optional pass on, its group with it.
    #[command(name = "render_graph.pass.enable", effect = control, scope = global, errors(UNKNOWN_OUTPUT, UNKNOWN_RESOURCE, NOT_OPTIONAL), example(args = "{\"output\":\"0v1\",\"pass\":\"glow\"}"))]
    fn render_graph_pass_enable(
        args: &PassArgs,
        result: &mut Switched,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        *result =
            ctx.with_module_state::<RenderGraphState, _>(|state| switch(state, args, false))??;
        Ok(Applied::Done)
    }

    /// What `render_graph.pass.enable` would do.
    #[plan]
    fn render_graph_pass_enable_plan(
        args: &PassArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        switch_plan(
            args,
            ctx,
            "the optional pass and its group would record again from the next image",
        )
    }

    /// The plan of a switch of a pass: what the command checks — the output, the pass, that it
    /// is optional — checked the same, `summary` said.
    fn switch_plan(
        args: &PassArgs,
        ctx: &ObserveCtx<'_>,
        summary: &str,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            let image = image_of(state, &args.output)?;
            let name = key_of(&args.pass)?;
            match image.form().optional_pass(name) {
                Ok(_) => Ok(()),
                Err(RenderGraphError::UnknownResource) => Err(unknown_name()),
                Err(error) => Err(refusal(error)),
            }
        })??;
        Ok(Plan {
            summary: summary.to_owned(),
            ..Plan::default()
        })
    }

    /// Switches an optional pass off, its group with it.
    #[command(name = "render_graph.pass.disable", effect = control, scope = global, errors(UNKNOWN_OUTPUT, UNKNOWN_RESOURCE, NOT_OPTIONAL), example(args = "{\"output\":\"0v1\",\"pass\":\"glow\"}"))]
    fn render_graph_pass_disable(
        args: &PassArgs,
        result: &mut Switched,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        *result =
            ctx.with_module_state::<RenderGraphState, _>(|state| switch(state, args, true))??;
        Ok(Applied::Done)
    }

    /// What `render_graph.pass.disable` would do.
    #[plan]
    fn render_graph_pass_disable_plan(
        args: &PassArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        switch_plan(
            args,
            ctx,
            "the optional pass and its group would be skipped from the next image",
        )
    }

    /// A line of a table of policy.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.policy_line", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PolicyEntry {
        /// The device, by its group.
        pub device: u32,
        /// The kind of the line: `cuts` or `arena`.
        pub kind: String,
        /// Its choice, in the words `render_graph.policy.set` reads.
        pub choice: String,
        /// How it was decided: `measured`, `forced` or `unmeasured`.
        pub how: String,
        /// For a measured line, the gain of its choice, in thousandths (negative: the other
        /// choice lost by that much).
        pub gain_permille: Option<i32>,
    }

    /// The tables of policy.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.policy_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PolicyList {
        /// The lines, device by device.
        pub lines: Vec<PolicyEntry>,
    }

    /// The text of the cuts `mode`, as `render_graph.policy.set` reads it.
    const fn cuts_text(mode: CutsMode) -> &'static str {
        match mode {
            CutsMode::Precise => "precise",
            CutsMode::Coarse => "coarse",
        }
    }

    /// The text of the scope `scope`, as `render_graph.policy.set` reads it.
    const fn scope_text(scope: ArenaScope) -> &'static str {
        match scope {
            ArenaScope::Device => "device",
            ArenaScope::Image => "image",
        }
    }

    /// The line `kind` of the device `device`, its choice `choice` decided `how`.
    fn policy_entry(
        device: u32,
        kind: &str,
        choice: &str,
        how: crate::policy::PolicyChoice,
    ) -> PolicyEntry {
        PolicyEntry {
            device,
            kind: kind.to_owned(),
            choice: choice.to_owned(),
            how: how.as_str().to_owned(),
            gain_permille: match how {
                crate::policy::PolicyChoice::Measured { gain_permille } => Some(gain_permille),
                crate::policy::PolicyChoice::Forced | crate::policy::PolicyChoice::Unmeasured => {
                    None
                }
            },
        }
    }

    /// Fixed (structure): the kinds of lines of a table of policy this lot holds, the cuts and the
    /// arena.
    const POLICY_KINDS: usize = 2;

    /// The two lines of the table of policy `policy` of the device `device`: its cuts, its arena.
    fn policy_entries(
        device: u32,
        policy: &crate::policy::MeasuredPolicy,
    ) -> [PolicyEntry; POLICY_KINDS] {
        [
            policy_entry(device, "cuts", cuts_text(policy.cuts.0), policy.cuts.1),
            policy_entry(device, "arena", scope_text(policy.arena.0), policy.arena.1),
        ]
    }

    /// The table of policy of each device, or of the one `device` names.
    ///
    /// Each line its kind, its choice in the words `render_graph.policy.set` reads, how it was
    /// decided, and the gain of a measured one.
    #[command(name = "render_graph.policy.list", effect = observe, scope = global, idempotent, example(args = "{}"), example(args = "{\"device\":0}"))]
    fn render_graph_policy_list(
        args: &PolicyListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PolicyList, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| PolicyList {
            lines: state
                .graphs
                .devices()
                .into_iter()
                .filter(|group| args.device.is_none_or(|device| device == *group))
                .flat_map(|group| policy_entries(group, &state.graphs.policy(group)))
                .collect(),
        })
    }

    /// The arguments of `render_graph.policy.set`.
    #[t3dd_command::command_args]
    #[reflect(name = "render_graph.policy_set_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PolicySetArgs {
        /// The device, by its group as `render_graph.policy.list` writes it.
        pub device: u32,
        /// `cuts` or `arena`.
        #[reflect(pattern = "^(cuts|arena)$")]
        pub kind: String,
        /// The pair of passes or the shape of a chain a line of `async` or `fusion` names; none
        /// for `cuts` and `arena`, which have one line per device.
        #[reflect(length(1..=NAME_BYTES))]
        pub key: Option<String>,
        /// `precise` or `coarse` for the cuts, `device` or `image` for the arena, or `measured`
        /// to give the line back to the measure.
        #[reflect(pattern = "^(precise|coarse|device|image|measured)$")]
        pub choice: String,
    }

    /// The line `args` asks; `None` for a choice of the other kind, or a key on a kind of one
    /// line.
    fn line_of(args: &PolicySetArgs) -> Option<PolicyLine> {
        if args.key.is_some() {
            return None;
        }
        Some(match (args.kind.as_str(), args.choice.as_str()) {
            ("cuts", "precise") => PolicyLine::Cuts(Some(CutsMode::Precise)),
            ("cuts", "coarse") => PolicyLine::Cuts(Some(CutsMode::Coarse)),
            ("cuts", "measured") => PolicyLine::Cuts(None),
            ("arena", "device") => PolicyLine::Arena(Some(ArenaScope::Device)),
            ("arena", "image") => PolicyLine::Arena(Some(ArenaScope::Image)),
            ("arena", "measured") => PolicyLine::Arena(None),
            _ => return None,
        })
    }

    /// The refusal of a choice of the other kind, or of a key on a kind of one line.
    fn wrong_choice() -> CommandError {
        CommandError::new(
            t3dd_command::codes::INVALID_ARGUMENTS,
            t3dd_base::message!(
                "the choice is not one of the kind, or the kind has no key";
                hint = "precise, coarse or measured for the cuts; device, image or measured for the arena; no key for either"
            ),
        )
    }

    /// Force a line of the table of policy of a device.
    ///
    /// `measured` gives it back to the measure. The outputs of the device compile again.
    #[command(name = "render_graph.policy.set", effect = control, scope = global, errors(UNKNOWN_OUTPUT), example(args = "{\"device\":0,\"kind\":\"cuts\",\"choice\":\"coarse\"}"))]
    fn render_graph_policy_set(
        args: &PolicySetArgs,
        result: &mut PolicyList,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let line = line_of(args).ok_or_else(wrong_choice)?;
        *result = ctx.with_module_state::<RenderGraphState, _>(|state| {
            state
                .graphs
                .force_policy(args.device, line)
                .map_err(refusal)?;
            let [cuts, arena] = policy_entries(args.device, &state.graphs.policy(args.device));
            Ok::<_, CommandError>(PolicyList {
                lines: vec![match line {
                    PolicyLine::Cuts(_) => cuts,
                    PolicyLine::Arena(_) => arena,
                }],
            })
        })??;
        Ok(Applied::Done)
    }

    /// What `render_graph.policy.set` would do.
    #[plan]
    fn render_graph_policy_set_plan(
        args: &PolicySetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        line_of(args).ok_or_else(wrong_choice)?;
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            if state.graphs.has_device(args.device) {
                Ok(())
            } else {
                Err(refusal(RenderGraphError::UnknownOutput))
            }
        })??;
        Ok(Plan {
            summary:
                "the line of the table would be forced and the outputs of the device compiled again"
                    .to_owned(),
            ..Plan::default()
        })
    }

    /// A form of an output was compiled, made and bound: its graph waits for its owner.
    ///
    /// Its words: the output (its slot, its generation), then the passes of the form.
    #[event_topic(name = "render_graph.compiled")]
    pub(crate) type Compiled;

    /// The compilation of an output was refused: its form in place stays.
    ///
    /// Its words: the output (its slot, its generation), then the rank of the code of the refusal
    /// among the codes of `render_graph` plus one; `render_graph.status` says it by name.
    #[event_topic(name = "render_graph.compile_failed")]
    pub(crate) type CompileFailed;

    /// A new graph of an output lost its images and was given up.
    ///
    /// Its words: the output (its slot, its generation), then the images it lost in a row, then 1
    /// when the graph proved before it draws again. It is not compiled again before a contribution
    /// is deposited or the shape of the output changes.
    #[event_topic(name = "render_graph.form_rejected")]
    pub(crate) type FormRejected;

    /// Passes of an output were skipped, or at fault, since the last point of service.
    ///
    /// Its words: the output (its slot, its generation), then the passes skipped, then the passes
    /// at fault: one event that counts, never one per image. `render_graph.stats.read` says the
    /// last pass at fault and why, by name.
    #[event_topic(name = "render_graph.pass_skipped")]
    pub(crate) type PassSkipped;

    /// An import of an output lost its producer: the neutral texture is read in its place.
    ///
    /// Its words: the output (its slot, its generation), then the imports lost; said once until
    /// none is lost.
    #[event_topic(name = "render_graph.import_lost")]
    pub(crate) type ImportLost;

    /// A use of a pass was never bound by its recordings: said only, never removed.
    ///
    /// Watched during `render_graph.unused.window_ms` of its recordings. Its words: the output (its slot, its generation), then the position of the pass in the
    /// order of submission, then the rank of the use in it.
    #[event_topic(name = "render_graph.declared_unused")]
    pub(crate) type DeclaredUnused;

    /// An optional pass of an output was switched on or off.
    ///
    /// Its words: the output (its slot, its generation), then the position of the pass in the
    /// order of submission, then 1 when it is off.
    #[event_topic(name = "render_graph.pass_state_changed")]
    pub(crate) type PassStateChanged;

    /// What a trim gave back.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.trimmed", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Trimmed {
        /// The bytes held past what the forms in place need: given back once every output of the
        /// device has taken its graph bound to the arena made anew.
        pub bytes: u64,
    }

    /// Gives back the arena of a device held past what its forms in place need.
    ///
    /// The arena is made anew at their size at the next point of service; the outputs on the
    /// device are bound to it and record once. The arenas of an output per image in flight are
    /// not touched.
    #[command(name = "render_graph.memory.trim", effect = control, scope = global, example(args = "{}"))]
    fn render_graph_memory_trim(
        _args: &NoArgs,
        result: &mut Trimmed,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        *result = ctx.with_module_state::<RenderGraphState, _>(|state| Trimmed {
            bytes: state.graphs.trim(),
        })?;
        Ok(Applied::Done)
    }

    /// What `render_graph.memory.trim` would do.
    #[plan]
    fn render_graph_memory_trim_plan(
        _args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: "the arena of each device held past what its forms need would be given up, then made anew at their size at the next point of service; its outputs bound again".to_owned(),
            ..Plan::default()
        })
    }
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;

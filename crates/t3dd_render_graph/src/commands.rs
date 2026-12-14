//! The commands of the domain `render_graph` of the lot `graphe-L1` (`docs/design/render-graph.md`
//! §9): the reads of the outputs, their forms, their passes, their resources, their memory, their
//! counts and their times; the switches of the optional passes; the table of policy; the trim of
//! the memory. Each reads the state of the module in the world, off the image.

use t3dd_base::{HasErrorCode as _, NameKey};
use t3dd_command::CommandError;

use crate::compile::graph::ResourceRole;
use crate::error::RenderGraphError;
use crate::graphs::RenderOutputId;
use crate::module::RenderGraphState;

/// Fixed (format): the longest text of an identifier of an output, `<slot>v<generation>`.
pub(crate) const ID_BYTES: u32 = 24;

/// Read from `t3dd_base::NAME_KEY_MAX_BYTES`: the longest name of a pass or of a resource.
pub(crate) const NAME_BYTES: u32 = {
    assert!(t3dd_base::NAME_KEY_MAX_BYTES <= u32::MAX as usize);
    t3dd_base::NAME_KEY_MAX_BYTES as u32
};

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
    COMPILE_FAILED, COMPILED, DECLARED_UNUSED, IMPORT_LOST, PASS_SKIPPED, PASS_STATE_CHANGED, SET,
};

#[t3dd_command::command_set(module = "render_graph")]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan,
    };

    use t3dd_base::NameKey;

    use crate::error::RenderGraphError;

    use super::{
        ID_BYTES, NAME_BYTES, key_of, kind_name, output_of, refusal, role_name, unknown_name,
        use_text,
    };
    use crate::codes::{NOT_OPTIONAL, UNKNOWN_OUTPUT, UNKNOWN_RESOURCE};
    use crate::compile::CutsMode;
    use crate::compile::replay::{ReplayFinding, replay};
    use crate::graphs::PolicyLine;
    use crate::image::PassDecision;
    use crate::module::RenderGraphState;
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

    /// The arguments of the commands that name one pass or one resource of an output.
    #[t3dd_command::command_args]
    #[reflect(name = "render_graph.named_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct NamedArgs {
        /// The output.
        #[reflect(length(1..=ID_BYTES))]
        pub output: String,
        /// The name of the pass or of the resource.
        #[reflect(length(1..=NAME_BYTES))]
        pub name: String,
    }

    /// The state of the module.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.status_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct StatusResult {
        /// The outputs open.
        pub outputs: u32,
        /// Those whose last compilation was refused, each with its code.
        pub failed: Vec<String>,
        /// The passes without a stamp of their own at the last image, every output together.
        pub passes_without_stamp: u64,
        /// What waits for another design: each a sentence.
        pub blocked: Vec<String>,
    }

    /// The state of the module: its outputs, their refusals, what is blocked.
    ///
    /// Also the passes without a stamp of their own at the last image.
    #[command(name = "render_graph.status", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn render_graph_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<StatusResult, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            let mut result = StatusResult {
                blocked: vec![
                    "the footprints of the resources are not read from the card yet: a form with resources of its own is refused by its budget".to_owned(),
                    "the table of policy is not measured yet: every card takes its unmeasured lines".to_owned(),
                ],
                ..StatusResult::default()
            };
            for (id, name) in state.graphs.outputs() {
                result.outputs += 1;
                if let Some(error) = state.graphs.failure(id) {
                    result.failed.push(format!("{} {}", name.as_str(), error));
                }
                if let Some(image) = state.graphs.image(id) {
                    result.passes_without_stamp += image
                        .counts
                        .without_stamp
                        .load(core::sync::atomic::Ordering::Relaxed);
                }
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
        /// The passes of its form; 0 before one.
        pub passes: u32,
        /// The capacity of its form, width and height.
        pub capacity: Vec<u32>,
        /// Its shape key, the content hash of what shapes its form, in hexadecimal; empty
        /// before a first compilation.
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

    /// The outputs: identifier, name, passes, capacity, shape key.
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
                    OutputEntry {
                        id: id.to_text(),
                        name: name.as_str().to_owned(),
                        passes: image.as_ref().map_or(0, |image| {
                            t3dd_base::noise::saturated_u32(image.form().passes.len())
                        }),
                        capacity: image
                            .map_or_else(Vec::new, |image| image.form().capacity().to_vec()),
                        shape_key: state
                            .graphs
                            .shape_key(id)
                            .map_or_else(String::new, |key| format!("{key:016x}")),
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
        /// Its kind, from its uses.
        pub kind: String,
        /// Its position in the order of submission.
        pub position: u32,
        /// What the last image did with it.
        pub last: String,
        /// Its uses, each `resource:layout`, then `:kept` for a use kept even when the
        /// reflection proves it unused.
        pub uses: Vec<String>,
        /// The cuts at its entry and at its exit.
        pub cuts: Vec<String>,
    }

    /// The passes of a form.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.pass_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PassList {
        /// The passes, in the order of submission.
        pub passes: Vec<PassEntry>,
    }

    /// The passes of the output `output`, those named `only` alone.
    fn passes(
        state: &RenderGraphState,
        output: &str,
        only: Option<&str>,
    ) -> Result<PassList, CommandError> {
        let id = output_of(state, output)?;
        // Without a form, no pass: one asked by its name is unknown.
        let Some(image) = state.graphs.image(id) else {
            return match only {
                Some(_) => Err(unknown_name()),
                None => Ok(PassList::default()),
            };
        };
        let form = image.form();
        let mut list = PassList::default();
        for (position, pass) in form.passes.iter().enumerate() {
            if only.is_some_and(|name| name != pass.name.as_str()) {
                continue;
            }
            let last = image
                .decision(position)
                .map_or("not_planned", PassDecision::as_str);
            list.passes.push(PassEntry {
                name: pass.name.as_str().to_owned(),
                kind: kind_name(pass.kind).to_owned(),
                position: t3dd_base::noise::saturated_u32(position),
                last: last.to_owned(),
                uses: form
                    .uses_at(position)
                    .iter()
                    .map(|used| use_text(form, used))
                    .collect(),
                cuts: form
                    .entry_at(position)
                    .iter()
                    .map(|cut| format!("entry {cut:?}"))
                    .chain(
                        form.exit_at(position)
                            .iter()
                            .map(|cut| format!("exit {cut:?}")),
                    )
                    .collect(),
            });
        }
        if only.is_some() && list.passes.is_empty() {
            return Err(unknown_name());
        }
        Ok(list)
    }

    /// The passes of an output: name, kind, position, what the last image did with each.
    #[command(name = "render_graph.pass.list", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT), example(args = "{\"output\":\"0v1\"}"))]
    fn render_graph_pass_list(
        args: &OutputArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PassList, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| passes(state, &args.output, None))?
    }

    /// One pass of an output: its uses and its cuts.
    #[command(name = "render_graph.pass.get", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT, UNKNOWN_RESOURCE), example(args = "{\"output\":\"0v1\",\"name\":\"draw\"}"))]
    fn render_graph_pass_get(
        args: &NamedArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PassList, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            passes(state, &args.output, Some(&args.name))
        })?
    }

    /// The compiled form of an output: its passes in order, their uses and cuts.
    #[command(name = "render_graph.graph.get", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT), example(args = "{\"output\":\"0v1\"}"))]
    fn render_graph_graph_get(
        args: &OutputArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PassList, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| passes(state, &args.output, None))?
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

    /// A resource of a form.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.resource_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ResourceEntry {
        /// Its name.
        pub name: String,
        /// Its role: transient, kept, imported, a layer of a history.
        pub role: String,
        /// Its first and last position, for a transient.
        pub life: Vec<u32>,
        /// Its class of heap, its offset and its bytes in the arena, for a transient placed.
        pub placed: Vec<u64>,
    }

    /// The resources of a form.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.resource_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ResourceList {
        /// The resources.
        pub resources: Vec<ResourceEntry>,
    }

    /// The resources of the output `output`, the one named `only` alone.
    fn resources(
        state: &RenderGraphState,
        output: &str,
        only: Option<&str>,
    ) -> Result<ResourceList, CommandError> {
        let id = output_of(state, output)?;
        // Without a form, no resource: one asked by its name is unknown.
        let Some(image) = state.graphs.image(id) else {
            return match only {
                Some(_) => Err(unknown_name()),
                None => Ok(ResourceList::default()),
            };
        };
        let mut list = ResourceList::default();
        for resource in &image.form().resources {
            if only.is_some_and(|name| name != resource.name.as_str()) {
                continue;
            }
            list.resources.push(ResourceEntry {
                name: resource.name.as_str().to_owned(),
                role: role_name(resource.role).to_owned(),
                life: resource.life.map_or_else(Vec::new, |life| life.to_vec()),
                placed: resource.placed.map_or_else(Vec::new, |placed| {
                    vec![u64::from(placed.class), placed.offset, placed.bytes]
                }),
            });
        }
        if only.is_some() && list.resources.is_empty() {
            return Err(unknown_name());
        }
        Ok(list)
    }

    /// The resources of an output: name, role, life, place in the arena.
    #[command(name = "render_graph.resource.list", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT), example(args = "{\"output\":\"0v1\"}"))]
    fn render_graph_resource_list(
        args: &OutputArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ResourceList, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| resources(state, &args.output, None))?
    }

    /// One resource of an output.
    #[command(name = "render_graph.resource.get", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT, UNKNOWN_RESOURCE), example(args = "{\"output\":\"0v1\",\"name\":\"scene\"}"))]
    fn render_graph_resource_get(
        args: &NamedArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ResourceList, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            resources(state, &args.output, Some(&args.name))
        })?
    }

    /// The memory of a form.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.memory_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct MemoryResult {
        /// The bytes of its arenas of transients, one per region of the upload ring for an arena
        /// per image in flight.
        pub arena_bytes: u64,
        /// The bytes of the arena of one region; the whole arena when it is the device's.
        pub region_arena_bytes: u64,
        /// The sum of the sizes live at its worst pass.
        pub lower_bound: u64,
        /// The sum of its transients, as if none shared.
        pub transient_sum: u64,
        /// The bytes of its kept resources.
        pub kept_bytes: u64,
        /// Whether it passes `render_graph.memory.warn_permille` of the budget.
        pub warns: bool,
    }

    /// The memory of the form of an output: its arena and its lower bound.
    ///
    /// Also the sum of its transients and the bytes of its kept resources.
    #[command(name = "render_graph.memory.get", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT), example(args = "{\"output\":\"0v1\"}"))]
    fn render_graph_memory_get(
        args: &OutputArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<MemoryResult, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            let id = output_of(state, &args.output)?;
            Ok(state
                .graphs
                .image(id)
                .map_or_else(MemoryResult::default, |image| {
                    let form = image.form();
                    MemoryResult {
                        arena_bytes: form.arena_bytes(),
                        region_arena_bytes: form.region_arena_bytes(),
                        lower_bound: form.lower_bound(),
                        transient_sum: form.transient_sum(),
                        kept_bytes: form.kept_bytes(),
                        warns: form.warns(),
                    }
                }))
        })?
    }

    /// The counts of an output.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.stats_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct StatsResult {
        /// Images planned, passes recorded, kept, skipped, faults, images lost, tokens refused,
        /// tapes the card refused to keep, passes without a stamp, imports lost, in that order.
        pub counts: Vec<u64>,
        /// The forms culled at the compilation, each `pass:resource never read`.
        pub culled: Vec<String>,
    }

    /// The counts of the images of an output and what its compilation culled.
    #[command(name = "render_graph.stats.read", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT), example(args = "{\"output\":\"0v1\"}"))]
    fn render_graph_stats_read(
        args: &OutputArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<StatsResult, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            let id = output_of(state, &args.output)?;
            Ok(state
                .graphs
                .image(id)
                .map_or_else(StatsResult::default, |image| {
                    let counts = &image.counts;
                    let read = |counter: &core::sync::atomic::AtomicU64| {
                        counter.load(core::sync::atomic::Ordering::Relaxed)
                    };
                    StatsResult {
                        counts: vec![
                            read(&counts.images),
                            read(&counts.recorded),
                            read(&counts.kept),
                            read(&counts.skipped),
                            read(&counts.faults),
                            read(&counts.images_lost),
                            read(&counts.tokens_refused),
                            read(&counts.keep_refused),
                            read(&counts.without_stamp),
                            read(&counts.imports_lost),
                        ],
                        culled: image
                            .form()
                            .culled()
                            .iter()
                            .map(|(pass, unread)| {
                                format!(
                                    "{}:{}",
                                    pass.as_str(),
                                    unread.as_ref().map_or("", NameKey::as_str)
                                )
                            })
                            .collect(),
                    }
                }))
        })?
    }

    /// The times of the passes of an output.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.timing_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TimingResult {
        /// The times of the card per pass, in nanoseconds; empty until the ranges of time of the
        /// card are read back.
        pub card_ns: Vec<u64>,
        /// Why there are none, when there are none.
        pub why: String,
    }

    /// The times of the passes of an output on the card.
    #[command(name = "render_graph.timing.read", effect = observe, scope = global, idempotent, errors(UNKNOWN_OUTPUT), example(args = "{\"output\":\"0v1\"}"))]
    fn render_graph_timing_read(
        args: &OutputArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<TimingResult, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            output_of(state, &args.output)?;
            Ok(TimingResult {
                card_ns: Vec::new(),
                why: "the ranges of time of the card are posed, not read back yet".to_owned(),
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
        args: &NamedArgs,
        off: bool,
    ) -> Result<Switched, CommandError> {
        let id = output_of(state, &args.output)?;
        let name = key_of(&args.name)?;
        state.graphs.switch(id, name, off).map_err(refusal)?;
        Ok(Switched { off })
    }

    /// Switches an optional pass on, its group with it.
    #[command(name = "render_graph.pass.enable", effect = control, scope = global, errors(UNKNOWN_OUTPUT, UNKNOWN_RESOURCE, NOT_OPTIONAL), example(args = "{\"output\":\"0v1\",\"name\":\"glow\"}"))]
    fn render_graph_pass_enable(
        args: &NamedArgs,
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
        args: &NamedArgs,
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
        args: &NamedArgs,
        ctx: &ObserveCtx<'_>,
        summary: &str,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            let id = output_of(state, &args.output)?;
            let name = key_of(&args.name)?;
            let image = state.graphs.image(id).ok_or_else(unknown_name)?;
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
    #[command(name = "render_graph.pass.disable", effect = control, scope = global, errors(UNKNOWN_OUTPUT, UNKNOWN_RESOURCE, NOT_OPTIONAL), example(args = "{\"output\":\"0v1\",\"name\":\"glow\"}"))]
    fn render_graph_pass_disable(
        args: &NamedArgs,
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
        args: &NamedArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        switch_plan(
            args,
            ctx,
            "the optional pass and its group would be skipped from the next image",
        )
    }

    /// The tables of policy.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.policy_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PolicyList {
        /// One line per device of an output and per kind: `device kind value how`.
        pub lines: Vec<String>,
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

    /// The table of policy of each device.
    ///
    /// Each line `device kind choice how`, its choice as `render_graph.policy.set` reads it.
    #[command(name = "render_graph.policy.list", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn render_graph_policy_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PolicyList, CommandError> {
        ctx.with_module_state::<RenderGraphState, _>(|state| PolicyList {
            lines: state
                .graphs
                .devices()
                .into_iter()
                .flat_map(|group| {
                    let policy = state.graphs.policy(group);
                    [
                        format!(
                            "{group} cuts {} {}",
                            cuts_text(policy.cuts.0),
                            policy.cuts.1.as_str()
                        ),
                        format!(
                            "{group} arena {} {}",
                            scope_text(policy.arena.0),
                            policy.arena.1.as_str()
                        ),
                    ]
                })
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
        /// `precise` or `coarse` for the cuts, `device` or `image` for the arena, or `measured`
        /// to give the line back to the measure.
        #[reflect(pattern = "^(precise|coarse|device|image|measured)$")]
        pub choice: String,
    }

    /// The line `args` asks; `None` for a choice of the other kind.
    fn line_of(args: &PolicySetArgs) -> Option<PolicyLine> {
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

    /// The refusal of a choice of the other kind.
    fn wrong_choice() -> CommandError {
        CommandError::new(
            t3dd_command::codes::INVALID_ARGUMENTS,
            t3dd_base::message!(
                "the choice is not one of the kind";
                hint = "precise, coarse or measured for the cuts; device, image or measured for the arena"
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
        ctx.with_module_state::<RenderGraphState, _>(|state| {
            state
                .graphs
                .force_policy(args.device, line)
                .map_err(refusal)
        })??;
        *result = PolicyList {
            lines: vec![format!(
                "{} {} {} forced",
                args.device, args.kind, args.choice
            )],
        };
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

    /// The words of an event of an output: `{slot, generation, first, second, 0, 0}`.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.event_words", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct OutputEventWords {
        /// The words.
        pub words: Vec<u64>,
    }

    /// A form of an output was compiled, made and bound: its graph waits for its owner.
    ///
    /// Its words: the output (its slot, its generation), then the passes of the form.
    #[event_topic(name = "render_graph.compiled")]
    pub(crate) type Compiled = OutputEventWords;

    /// The compilation of an output was refused: its form in place stays.
    ///
    /// Its words: the output (its slot, its generation), then the rank of the code of the refusal
    /// among the codes of `render_graph` plus one; `render_graph.status` says it by name.
    #[event_topic(name = "render_graph.compile_failed")]
    pub(crate) type CompileFailed = OutputEventWords;

    /// Passes of an output were skipped since the last point of service.
    ///
    /// Its words: the output (its slot, its generation), then the passes skipped: one event that
    /// counts, never one per image.
    #[event_topic(name = "render_graph.pass_skipped")]
    pub(crate) type PassSkipped = OutputEventWords;

    /// An import of an output lost its producer: the neutral texture is read in its place.
    ///
    /// Its words: the output (its slot, its generation), then the imports lost; said once until
    /// none is lost.
    #[event_topic(name = "render_graph.import_lost")]
    pub(crate) type ImportLost = OutputEventWords;

    /// A use of a pass was never bound by its recordings: said only, never removed.
    ///
    /// Watched during `render_graph.unused.window_ms` of its recordings. Its words: the output (its slot, its generation), then the position of the pass in the
    /// order of submission, then the rank of the use in it.
    #[event_topic(name = "render_graph.declared_unused")]
    pub(crate) type DeclaredUnused = OutputEventWords;

    /// An optional pass of an output was switched on or off.
    ///
    /// Its words: the output (its slot, its generation), then the position of the pass in the
    /// order of submission, then 1 when it is off.
    #[event_topic(name = "render_graph.pass_state_changed")]
    pub(crate) type PassStateChanged = OutputEventWords;

    /// What a trim gave back.
    #[t3dd_command::command_result]
    #[reflect(name = "render_graph.trimmed", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Trimmed {
        /// The bytes given back.
        pub bytes: u64,
    }

    /// Gives back the arenas of transients past the largest form in place on their device.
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
            summary: "the arenas past the largest form in place would be made smaller at the next service".to_owned(),
            ..Plan::default()
        })
    }
}

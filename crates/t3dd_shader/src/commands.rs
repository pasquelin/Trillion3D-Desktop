//! The commands of the domain `shader` of the lot `shader-L1` (`docs/design/shaders-et-pipelines.md`
//! §9): the reads of the packages, the recipes, the pipelines, the inventory, the preparation, the
//! cases in fallback and the counters; the loading and the unloading of a package, the preparation
//! of the inventory, its pause, and the trim. Each reads or changes the state of the module in the
//! world, off the image; what needs the device is done at the point of service it asks.

use t3dd_base::HasErrorCode as _;
use t3dd_command::CommandError;

use crate::error::ShaderError;
use crate::recipe::{Need, PackageId, PipelineQuality, RecipeId};

/// Fixed (format): the longest text of an identifier, `<slot>v<generation>`.
pub(crate) const ID_BYTES: u32 = 24;

/// Fixed (format): the longest path a command takes, in bytes.
pub(crate) const PATH_BYTES: u32 = 4_096;

/// Fixed (format): the longest name of a recipe a command takes, in bytes.
pub(crate) const NAME_BYTES: u32 = 256;

/// The text of a handle: `<slot>v<generation>`.
fn id_text(raw: t3dd_base::RawHandle) -> String {
    format!("{}v{}", raw.index(), raw.generation())
}

/// The handle of `text`, written `<slot>v<generation>`.
fn raw_of(text: &str) -> Option<t3dd_base::RawHandle> {
    let (index, generation) = text.split_once('v')?;
    Some(t3dd_base::RawHandle::new(
        index.parse().ok()?,
        generation.parse().ok()?,
    ))
}

/// The refusal `error` of the module as a command gives it: its code, and a sentence.
fn refusal(error: ShaderError) -> CommandError {
    CommandError::new(
        error.code(),
        t3dd_base::message!("the module shader refused the command; its code says why"),
    )
}

/// The refusal of an unknown recipe.
fn unknown_recipe() -> CommandError {
    CommandError::new(
        crate::codes::UNKNOWN_RECIPE,
        t3dd_base::message!(
            "no loaded package declares that recipe";
            hint = "shader.recipe.list says which exist"
        ),
    )
}

/// The refusal of an unknown package.
fn unknown_package() -> CommandError {
    CommandError::new(
        crate::codes::UNKNOWN_PACKAGE,
        t3dd_base::message!(
            "no loaded package has that identifier";
            hint = "shader.package.list says which exist"
        ),
    )
}

/// The recipe of `text`: its name, or its identifier.
fn recipe_of(state: &crate::module::ShaderState, text: &str) -> Result<RecipeId, CommandError> {
    state
        .system
        .recipe_named(text)
        .or_else(|| {
            let id = RecipeId::from_raw(raw_of(text)?);
            state.system.recipe_name(id).is_some().then_some(id)
        })
        .ok_or_else(unknown_recipe)
}

/// The package of `text`, its identifier.
fn package_of(text: &str) -> Result<PackageId, CommandError> {
    raw_of(text)
        .map(PackageId::from_raw)
        .ok_or_else(unknown_package)
}

pub(crate) use set::{GATE_LATE, PACKAGE_LOADED, PACKAGE_REFUSED, PIPELINE_READY, SET, UNFORESEEN};

/// Fixed (format): the qualities of a pipeline `shader.pipeline.list` filters by, by their words.
const QUALITIES: [PipelineQuality; 3] = [
    PipelineQuality::Specialized,
    PipelineQuality::Branching,
    PipelineQuality::Neutral,
];

/// Fixed (format): the needs `shader.pipeline.list` filters by, by their words.
const NEEDS: [Need; 4] = [
    Need::ForLoad,
    Need::Ahead,
    Need::Reconfigure,
    Need::OnDemand,
];

/// The one of `known` whose word (`word_of`) is `word`; refused when it is none of them
/// (`command.invalid_arguments`, naming `field`).
fn known_word<T: Copy>(
    field: &'static str,
    word: Option<&str>,
    known: &[T],
    word_of: fn(T) -> &'static str,
) -> Result<Option<T>, CommandError> {
    let Some(word) = word else {
        return Ok(None);
    };
    match known.iter().copied().find(|value| word_of(*value) == word) {
        Some(value) => Ok(Some(value)),
        None => Err(CommandError::new(
            t3dd_command::codes::INVALID_ARGUMENTS,
            t3dd_base::message!(
                "{field} takes one of {known}, not {word}",
                field = field,
                known = known
                    .iter()
                    .map(|value| word_of(*value))
                    .collect::<Vec<_>>()
                    .join(", "),
                word = word
            ),
        )),
    }
}

#[t3dd_command::command_set(module = "shader")]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, DestroyCtx, FileWrite, HandlerResult, JobCtx, JobStep,
        NoArgs, ObserveCtx, Plan, Prepared, StoragePath, StorageRoot,
    };

    use super::{
        ID_BYTES, NAME_BYTES, NEEDS, PATH_BYTES, QUALITIES, id_text, known_word, package_of,
        raw_of, recipe_of, refusal, unknown_package,
    };
    use crate::codes::{
        FILE_EXISTS, PACKAGE_IN_USE, SCOPE_BLOCKED, UNKNOWN_PACKAGE, UNKNOWN_PIPELINE,
        UNKNOWN_RECIPE,
    };
    use crate::module::ShaderState;
    use crate::recipe::{Need, PipelineQuality};

    /// The arguments of `shader.pipeline.list`.
    #[t3dd_command::command_args]
    #[reflect(name = "shader.pipeline_list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PipelineListArgs {
        /// Only the pipelines of this quality (`specialized`, `branching`, `neutral`).
        #[reflect(length(1..=16))]
        pub quality: Option<String>,
        /// Only the pipelines first asked for this need (`for_load`, `ahead`, `reconfigure`,
        /// `on_demand`).
        #[reflect(length(1..=16))]
        pub need: Option<String>,
    }

    /// The arguments of the commands that name one pipeline.
    #[t3dd_command::command_args]
    #[reflect(name = "shader.pipeline_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PipelineArgs {
        /// The pipeline, by its identifier as `shader.pipeline.list` writes it.
        #[reflect(length(1..=ID_BYTES))]
        pub pipeline: String,
    }

    /// The arguments of the commands that name one recipe.
    #[t3dd_command::command_args]
    #[reflect(name = "shader.recipe_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct RecipeArgs {
        /// The recipe, by its name or its identifier.
        #[reflect(length(1..=NAME_BYTES))]
        pub recipe: String,
    }

    /// The arguments of `shader.recipe.list`.
    #[t3dd_command::command_args]
    #[reflect(name = "shader.recipe_list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct RecipeListArgs {
        /// Only the recipes of this package, by its identifier.
        #[reflect(length(1..=ID_BYTES))]
        pub source: Option<String>,
    }

    /// The arguments of `shader.inventory.get`.
    #[t3dd_command::command_args]
    #[reflect(name = "shader.inventory_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct InventoryArgs {
        /// Only this API (`metal`, `vulkan`, `direct3d12`, `webgpu`).
        #[reflect(length(1..=16))]
        pub api: Option<String>,
    }

    /// The arguments of `shader.prepare.run`.
    #[t3dd_command::command_args]
    #[reflect(name = "shader.prepare_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PrepareArgs {
        /// What to prepare: `build`, the whole reachable inventory; `scene`, `recipe` and
        /// `reconfigure` are refused until their way is written (`shader.scope_blocked`).
        #[reflect(length(1..=16))]
        pub scope: String,
    }

    /// The arguments of `shader.package.load`.
    #[t3dd_command::command_args]
    #[reflect(name = "shader.package_load_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PackageLoadArgs {
        /// The file of the package, or a folder of packages.
        #[reflect(length(1..=PATH_BYTES))]
        pub path: String,
    }

    /// The arguments of `shader.package.unload`.
    #[t3dd_command::command_args]
    #[reflect(name = "shader.package_unload_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PackageArgs {
        /// The package, by its identifier as `shader.package.list` writes it.
        #[reflect(length(1..=ID_BYTES))]
        pub package: String,
    }

    /// The state of the module.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.status_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct StatusResult {
        /// The packages loaded.
        pub packages: u32,
        /// The recipes declared.
        pub recipes: u32,
        /// The pipelines made, specialized.
        pub specialized: u32,
        /// The pipelines made, variants with branches.
        pub branching: u32,
        /// The pipelines made, first asked for the loading.
        pub for_load: u32,
        /// The pipelines made, first asked on demand.
        pub on_demand: u32,
        /// The creations the gate still waits for.
        pub gate_pending: u32,
        /// The creations of the gate that failed.
        pub gate_failed: u32,
        /// Whether the gate is open.
        pub gate_open: bool,
        /// Whether the loading ended.
        pub loading_done: bool,
        /// The policy after the loading in force.
        pub policy: String,
        /// The fallback of an unforeseen case in force.
        pub fallback: String,
        /// The paths blocked, each with what it waits for.
        pub blocked: Vec<String>,
    }

    /// The state of the module: packages, recipes, pipelines, gate, policies, paths blocked.
    ///
    /// The pipelines are counted by quality and by need.
    #[command(name = "shader.status", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn shader_status(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<StatusResult, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| {
            let system = &state.system;
            // The pipelines counted in one pass.
            let mut counted = [0_usize; 4];
            for line in system.pipelines() {
                counted[0] += usize::from(line.quality == PipelineQuality::Specialized);
                counted[1] += usize::from(line.quality == PipelineQuality::Branching);
                counted[2] += usize::from(line.need == Need::ForLoad);
                counted[3] += usize::from(line.need == Need::OnDemand);
            }
            let [specialized, branching, for_load, on_demand] =
                counted.map(t3dd_base::saturated_u32);
            let gate = system.load_gate();
            let config = system.config();
            StatusResult {
                packages: t3dd_base::saturated_u32(system.package_count()),
                recipes: t3dd_base::saturated_u32(system.recipe_count()),
                specialized,
                branching,
                for_load,
                on_demand,
                gate_pending: gate.pending(),
                gate_failed: gate.failed(),
                gate_open: gate.is_open(),
                loading_done: system.loading_done(),
                policy: config.policy.as_str().to_owned(),
                fallback: config.fallback.as_str().to_owned(),
                blocked: vec![
                    "fast_link: until the pieces by API (lot shader-morceaux); as never".to_owned(),
                    "trim: the layer destroys no pipeline yet; nothing is given back".to_owned(),
                    "wait_offline: no output whose clock is not real time yet".to_owned(),
                ],
            }
        })
    }

    /// One pipeline, as only the module knows it: its native state, its time and its memory are
    /// at `gpu.pipeline.list`, joined by the identifier.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.pipeline_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PipelineEntry {
        /// Its identifier.
        pub pipeline: String,
        /// Its recipe, by its name.
        pub recipe: String,
        /// The values of its axes.
        pub values: u64,
        /// `specialized`, `branching` or `neutral`.
        pub quality: String,
        /// The need it was first asked for.
        pub need: String,
        /// Its owners.
        pub owners: u32,
    }

    /// The pipelines of `shader.pipeline.list`.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.pipeline_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PipelineList {
        /// The pipelines.
        pub pipelines: Vec<PipelineEntry>,
    }

    /// The entry of `line` of `state`.
    fn entry_of(state: &ShaderState, line: &crate::system::PipelineLine) -> PipelineEntry {
        PipelineEntry {
            pipeline: id_text(line.pipeline.raw()),
            recipe: state
                .system
                .recipe_name(line.recipe)
                .unwrap_or_default()
                .to_owned(),
            values: line.values.0,
            quality: line.quality.as_str().to_owned(),
            need: line.need.as_str().to_owned(),
            owners: line.owners,
        }
    }

    /// The pipelines made, with what only the module knows of each.
    #[command(name = "shader.pipeline.list", effect = observe, scope = global, idempotent, example(args = "{}"), example(args = "{\"quality\":\"branching\"}"))]
    fn shader_pipeline_list(
        args: &PipelineListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PipelineList, CommandError> {
        let quality = known_word(
            "quality",
            args.quality.as_deref(),
            &QUALITIES,
            PipelineQuality::as_str,
        )?;
        let need = known_word("need", args.need.as_deref(), &NEEDS, Need::as_str)?;
        ctx.with_module_state::<ShaderState, _>(|state| PipelineList {
            pipelines: state
                .system
                .pipelines()
                .filter(|line| {
                    quality.is_none_or(|quality| quality == line.quality)
                        && need.is_none_or(|need| need == line.need)
                })
                .map(|line| entry_of(state, &line))
                .collect(),
        })
    }

    /// One pipeline, with the state the module last read of it.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.pipeline_detail", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PipelineDetail {
        /// What the list says of it.
        pub entry: PipelineEntry,
        /// `pending`, `ready` or `failed`, as the module last read it from the layer.
        pub state: String,
    }

    /// One pipeline: what the list says, and its state as last read from the layer.
    #[command(name = "shader.pipeline.get", effect = observe, scope = global, idempotent, errors(UNKNOWN_PIPELINE), example(args = "{\"pipeline\":\"0v1\"}"))]
    fn shader_pipeline_get(
        args: &PipelineArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PipelineDetail, CommandError> {
        let pipeline = raw_of(&args.pipeline).map(t3dd_gpu::PipelineId::from_raw);
        ctx.with_module_state::<ShaderState, _>(|state| {
            let line = pipeline
                .and_then(|pipeline| state.system.pipeline_line(pipeline))
                .ok_or_else(|| {
                    CommandError::new(
                        UNKNOWN_PIPELINE,
                        t3dd_base::message!(
                            "the module made no pipeline of that identifier";
                            hint = "shader.pipeline.list says which exist"
                        ),
                    )
                })?;
            Ok(PipelineDetail {
                entry: entry_of(state, &line),
                state: line.state.as_str().to_owned(),
            })
        })?
    }

    /// One axis of a recipe.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.axis_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct AxisEntry {
        /// Its name.
        pub name: String,
        /// Its count of values.
        pub values: u32,
        /// `program`, `constant` or `branch`.
        pub kind: String,
        /// Its first bit in the word of the values.
        pub first_bit: u32,
        /// Its bits.
        pub bits: u32,
    }

    /// One recipe.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.recipe_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct RecipeEntry {
        /// Its identifier.
        pub id: String,
        /// Its name.
        pub name: String,
        /// Its package.
        pub package: String,
        /// Its axes.
        pub axes: Vec<AxisEntry>,
        /// Its variants.
        pub variants: u32,
        /// The values of its variant with branches.
        pub branching: u64,
        /// Whether it is a neutral matter.
        pub neutral: bool,
        /// Whether it is a program of the engine.
        pub engine: bool,
    }

    /// The entry of `line`.
    fn recipe_entry(line: &crate::system::RecipeLine) -> RecipeEntry {
        RecipeEntry {
            id: id_text(line.id.raw()),
            name: line.name.clone(),
            package: id_text(line.package.raw()),
            axes: line
                .axes
                .iter()
                .map(|axis| AxisEntry {
                    name: axis.name.clone(),
                    values: axis.values,
                    kind: axis.kind.as_str().to_owned(),
                    first_bit: u32::from(axis.bits.0),
                    bits: u32::from(axis.bits.1),
                })
                .collect(),
            variants: line.variants,
            branching: line.branching.0,
            neutral: line.neutral,
            engine: line.engine,
        }
    }

    /// The recipes of `shader.recipe.list`.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.recipe_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct RecipeList {
        /// The recipes.
        pub recipes: Vec<RecipeEntry>,
    }

    /// The recipes declared, their axes and their sorts.
    #[command(name = "shader.recipe.list", effect = observe, scope = global, idempotent, errors(UNKNOWN_PACKAGE), example(args = "{}"))]
    fn shader_recipe_list(
        args: &RecipeListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<RecipeList, CommandError> {
        let source = args.source.as_deref().map(package_of).transpose()?;
        ctx.with_module_state::<ShaderState, _>(|state| {
            if source.is_some_and(|package| !state.system.has_package(package)) {
                return Err(unknown_package());
            }
            Ok(RecipeList {
                recipes: state
                    .system
                    .recipes()
                    .iter()
                    .filter(|line| source.is_none_or(|package| package == line.package))
                    .map(recipe_entry)
                    .collect(),
            })
        })?
    }

    /// One recipe and its pipelines made.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.recipe_detail", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct RecipeDetail {
        /// What the list says of it.
        pub recipe: RecipeEntry,
        /// Its pipelines made.
        pub pipelines: Vec<PipelineEntry>,
        /// Its unforeseen cases captured, with their uses in fallback.
        pub fallback_uses: u64,
    }

    /// One recipe: its variants, its variant with branches, its pipelines made.
    #[command(name = "shader.recipe.get", effect = observe, scope = global, idempotent, errors(UNKNOWN_RECIPE), example(args = "{\"recipe\":\"draw\"}"))]
    fn shader_recipe_get(
        args: &RecipeArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<RecipeDetail, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| {
            let id = recipe_of(state, &args.recipe)?;
            let line = state
                .system
                .recipe_line(id)
                .ok_or_else(super::unknown_recipe)?;
            Ok(RecipeDetail {
                recipe: recipe_entry(&line),
                pipelines: state
                    .system
                    .pipelines()
                    .filter(|pipeline| pipeline.recipe == id)
                    .map(|pipeline| entry_of(state, &pipeline))
                    .collect(),
                fallback_uses: state
                    .system
                    .known_cases()
                    .cases()
                    .filter(|(recipe, _, _, _)| *recipe == id)
                    .map(|(_, _, _, uses)| uses)
                    .sum(),
            })
        })?
    }

    /// The inventory of one API.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.inventory_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct InventoryEntry {
        /// The API.
        pub api: String,
        /// The entries the shipped game may draw.
        pub shipped: u32,
        /// The entries of development only.
        pub development: u32,
    }

    /// The inventory of `shader.inventory.get`.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.inventory_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct InventoryResult {
        /// Per API.
        pub apis: Vec<InventoryEntry>,
        /// The unforeseen cases captured this session.
        pub captured: u32,
        /// The new cases counted and not captured, for lack of room.
        pub not_captured: u64,
    }

    /// The inventory: its count per API, and the capture of the session.
    #[command(name = "shader.inventory.get", effect = observe, scope = global, idempotent, example(args = "{}"), example(args = "{\"api\":\"metal\"}"))]
    fn shader_inventory_get(
        args: &InventoryArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<InventoryResult, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| InventoryResult {
            apis: state
                .system
                .inventory()
                .iter()
                .filter(|(api, _, _)| {
                    args.api
                        .as_deref()
                        .is_none_or(|asked| asked == api.as_str())
                })
                .map(|(api, shipped, development)| InventoryEntry {
                    api: api.as_str().to_owned(),
                    shipped: *shipped,
                    development: *development,
                })
                .collect(),
            captured: t3dd_base::saturated_u32(state.system.known_cases().distinct()),
            not_captured: state.system.known_cases().not_captured(),
        })
    }

    /// The preparation, as `shader.prepare.status` says it.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.prepare_status", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PrepareStatus {
        /// The creations waiting in the queue of the gate.
        pub waiting: u32,
        /// The creations handed to the layer and not ended.
        pub in_flight: u32,
        /// The pipelines ready.
        pub ready: u64,
        /// The pipelines whose creation failed.
        pub failed: u64,
        /// Whether the creations of the queue are suspended.
        pub paused: bool,
    }

    /// What the preparation has left, what is ready and what failed.
    #[command(name = "shader.prepare.status", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn shader_prepare_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PrepareStatus, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| {
            let (waiting, in_flight) = state.system.waiting();
            let counts = state.system.counts();
            PrepareStatus {
                waiting,
                in_flight,
                ready: counts.ready,
                failed: counts.failed,
                paused: state.system.paused(),
            }
        })
    }

    /// What `shader.prepare.run` queued.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.prepare_run", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PrepareRun {
        /// The creations queued.
        pub queued: u32,
    }

    /// Prepares a set: `build`, every entry of the inventory not yet made.
    ///
    /// The entries the host may draw are queued in the order of `shader.prepare.order` and
    /// created at the points of service.
    #[command(name = "shader.prepare.run", effect = control, scope = global, errors(SCOPE_BLOCKED), example(args = "{\"scope\":\"build\"}"))]
    fn shader_prepare_run(
        args: &PrepareArgs,
        result: &mut PrepareRun,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        scope_checked(&args.scope)?;
        *result = ctx.with_module_state::<ShaderState, _>(|state| {
            let queued = state.system.prepare_inventory();
            state.ask_service();
            PrepareRun { queued }
        })?;
        Ok(Applied::Done)
    }

    /// The scope `scope`, when its way is written.
    fn scope_checked(scope: &str) -> Result<(), CommandError> {
        if scope == "build" {
            Ok(())
        } else {
            Err(CommandError::new(
                SCOPE_BLOCKED,
                t3dd_base::message!(
                    "only the scope build prepares yet";
                    hint = "prepare the whole inventory: {{\"scope\":\"build\"}}"
                ),
            ))
        }
    }

    /// What `shader.prepare.run` would do.
    #[plan]
    fn shader_prepare_run_plan(
        args: &PrepareArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        scope_checked(&args.scope)?;
        Ok(Plan {
            summary: "every entry of the inventory not yet made would be queued and created at the points of service".to_owned(),
            ..Plan::default()
        })
    }

    /// Suspends the creations handed from the queue.
    #[command(name = "shader.prepare.pause", effect = control, scope = global, example(args = "{}"))]
    fn shader_prepare_pause(
        _args: &NoArgs,
        _result: &mut t3dd_command::NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        ctx.with_module_state::<ShaderState, _>(|state| state.system.pause(true))?;
        Ok(Applied::Done)
    }

    /// What `shader.prepare.pause` would do.
    #[plan]
    fn shader_prepare_pause_plan(
        _args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: "no creation would leave the queue until shader.prepare.resume".to_owned(),
            ..Plan::default()
        })
    }

    /// Takes the creations of the queue up again.
    #[command(name = "shader.prepare.resume", effect = control, scope = global, example(args = "{}"))]
    fn shader_prepare_resume(
        _args: &NoArgs,
        _result: &mut t3dd_command::NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        ctx.with_module_state::<ShaderState, _>(|state| {
            state.system.pause(false);
            state.ask_service();
        })?;
        Ok(Applied::Done)
    }

    /// What `shader.prepare.resume` would do.
    #[plan]
    fn shader_prepare_resume_plan(
        _args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary:
                "the creations of the queue would be handed again at the next point of service"
                    .to_owned(),
            ..Plan::default()
        })
    }

    /// The arguments of `shader.inventory.export`.
    #[t3dd_command::command_args]
    #[reflect(name = "shader.inventory_export_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct InventoryExportArgs {
        /// The file to write, `<root>:<relative>` or relative to the project.
        #[reflect(length(1..=PATH_BYTES))]
        pub path: String,
        /// Whether a file that exists is replaced; refused otherwise (`shader.file_exists`).
        pub replace: Option<bool>,
    }

    /// What `shader.inventory.export` wrote.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.inventory_exported", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct InventoryExported {
        /// The path written.
        pub path: String,
        /// The cases written.
        pub cases: u32,
    }

    /// The capture the preparation hands to the job: its text, and its count of cases.
    pub(crate) struct Capture {
        pub(crate) text: String,
        pub(crate) cases: u32,
    }

    /// The path `text` names.
    fn export_path(text: &str) -> Result<StoragePath, CommandError> {
        StoragePath::parse(text)
            .or_else(|| StoragePath::new(StorageRoot::Project, text))
            .ok_or_else(|| {
                CommandError::new(
                    t3dd_command::codes::INVALID_ARGUMENTS,
                    t3dd_base::message!(
                        "the path {path} climbs out of its root or is empty",
                        path = text
                    ),
                )
            })
    }

    /// Writes the unforeseen cases captured this session in a file, in the background.
    ///
    /// One line per case, `<recipe> <values> <uses>`, after a first line that names the form;
    /// `shader_build.inventory.import` pours it into the inventory of the project.
    #[command(name = "shader.inventory.export", effect = persist, phase = background, scope = global, priority = background, prepared_at_boundary = shader_inventory_export_prepare, errors(FILE_EXISTS), example(args = "{\"path\":\"project:capture.shaders.txt\"}"))]
    fn shader_inventory_export(
        args: &InventoryExportArgs,
        result: &mut InventoryExported,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let path = export_path(&args.path)?;
        if !args.replace.unwrap_or(false)
            && ctx
                .files()
                .exists(&path)
                .map_err(t3dd_command::StorageError::into_command)?
        {
            return Err(CommandError::new(
                FILE_EXISTS,
                t3dd_base::message!(
                    "the file {path} exists",
                    path = args.path.as_str();
                    hint = "name another path, or pass \"replace\": true"
                ),
            ));
        }
        let Some(capture) = ctx
            .handed()
            .and_then(|handed| handed.downcast_mut::<Capture>())
            .map(|capture| (core::mem::take(&mut capture.text), capture.cases))
        else {
            return Err(CommandError::new(
                t3dd_command::codes::UNAVAILABLE,
                t3dd_base::message!("the capture was not handed to the export"),
            ));
        };
        let _ = ctx.replace_files(&[FileWrite {
            path: &path,
            bytes: capture.0.as_bytes(),
        }])?;
        *result = InventoryExported {
            path: path.to_text(),
            cases: capture.1,
        };
        Ok(JobStep::Done)
    }

    /// The capture, written in its text at the boundary, handed to the job that writes it.
    fn shader_inventory_export_prepare(
        args: &InventoryExportArgs,
        _result: &mut InventoryExported,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        export_path(&args.path)?;
        let capture = ctx.with_module_state::<ShaderState, _>(|state| {
            capture_text(
                state
                    .system
                    .known_cases()
                    .cases()
                    .map(|(_, name, values, uses)| {
                        (t3dd_collections::name_text(name), values.0, uses)
                    }),
            )
        })?;
        Ok(Prepared::Job(Box::new(capture)))
    }

    /// Fixed (format): the first line of a file of captured cases, which names its form.
    pub(crate) const CAPTURE_FORMAT: &str = "t3dd.shader.capture v1";

    /// The text of `cases`, sorted, so that one capture always writes the same bytes. The name
    /// of a recipe is one word (a package whose recipe names hold a blank is refused at its
    /// preparation), kept with its case when its package is unloaded since.
    pub(crate) fn capture_text<'n>(cases: impl Iterator<Item = (&'n str, u64, u64)>) -> Capture {
        use core::fmt::Write as _;
        let mut lines: Vec<(&str, u64, u64)> = cases.collect();
        lines.sort_unstable();
        let mut text = String::from(CAPTURE_FORMAT);
        text.push('\n');
        for (recipe, values, uses) in &lines {
            // Writing into a `String` does not fail.
            let _ = writeln!(text, "{recipe} {values} {uses}");
        }
        Capture {
            text,
            cases: t3dd_base::saturated_u32(lines.len()),
        }
    }

    /// What `shader.inventory.export` would write.
    #[plan]
    fn shader_inventory_export_plan(
        args: &InventoryExportArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let path = export_path(&args.path)?;
        Ok(Plan {
            summary: format!(
                "the unforeseen cases captured would be written to {}",
                path.to_text()
            ),
            ..Plan::default()
        })
    }

    /// What `shader.inventory.clear` forgot.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.inventory_cleared", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct InventoryCleared {
        /// The cases forgotten.
        pub cases: u32,
    }

    /// Forgets the capture of the session; cannot be undone.
    ///
    /// The cases captured and the count of those not captured are forgotten; the inventory of the
    /// packages is untouched.
    #[command(name = "shader.inventory.clear", effect = destroy, scope = global, example(args = "{}"))]
    fn shader_inventory_clear(
        _args: &NoArgs,
        ctx: &mut DestroyCtx<'_>,
    ) -> Result<InventoryCleared, CommandError> {
        t3dd_command::with_resource_mut::<ShaderState, _>(ctx.world()?, |state| {
            let cases = t3dd_base::saturated_u32(state.system.known_cases().distinct());
            state.system.clear_capture();
            InventoryCleared { cases }
        })
    }

    /// What `shader.inventory.clear` would forget.
    #[plan]
    fn shader_inventory_clear_plan(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let cases =
            ctx.with_module_state::<ShaderState, _>(|state| state.system.known_cases().distinct())?;
        Ok(Plan {
            summary: format!(
                "the {cases} unforeseen cases captured this session would be forgotten; this cannot be undone"
            ),
            ..Plan::default()
        })
    }

    /// One unforeseen case in fallback.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.fallback_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct FallbackEntry {
        /// Its recipe, by its name.
        pub recipe: String,
        /// The values asked.
        pub values: u64,
        /// The fallback in force.
        pub level: String,
        /// Its uses in fallback.
        pub uses: u64,
    }

    /// The cases of `shader.fallback.list`.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.fallback_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct FallbackList {
        /// The cases.
        pub cases: Vec<FallbackEntry>,
    }

    /// The cases in fallback: recipe, values, level, uses.
    #[command(name = "shader.fallback.list", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn shader_fallback_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<FallbackList, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| {
            let level = state.system.config().fallback.as_str();
            FallbackList {
                cases: state
                    .system
                    .known_cases()
                    .cases()
                    .map(|(_, name, values, uses)| FallbackEntry {
                        recipe: t3dd_collections::name_text(name).to_owned(),
                        values: values.0,
                        level: level.to_owned(),
                        uses,
                    })
                    .collect(),
            }
        })
    }

    /// One package.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.package_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PackageEntry {
        /// Its identifier.
        pub id: String,
        /// Where it was read from.
        pub path: String,
        /// Its API.
        pub api: String,
        /// The identity of its compiler.
        pub compiler: String,
        /// Its recipes.
        pub recipes: u32,
        /// Its entries of the inventory.
        pub inventory: u32,
        /// The bytes of its artifacts held now.
        pub held_bytes: u64,
    }

    /// The packages of `shader.package.list`.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.package_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PackageList {
        /// The packages.
        pub packages: Vec<PackageEntry>,
    }

    /// The packages loaded, their API and the bytes they hold; each was verified at its loading.
    #[command(name = "shader.package.list", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn shader_package_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PackageList, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| PackageList {
            packages: state
                .system
                .packages()
                .into_iter()
                .map(|line| PackageEntry {
                    id: id_text(line.id.raw()),
                    path: line.path,
                    api: line.api.as_str().to_owned(),
                    compiler: line.compiler,
                    recipes: line.recipes,
                    inventory: line.inventory,
                    held_bytes: line.held_bytes,
                })
                .collect(),
        })
    }

    /// Reads a package, or every package of a folder, in the background.
    ///
    /// Each is verified (its seal, its layouts) and its recipes declared at the point of service
    /// after; no pipeline is created. Its end is said by `shader.package_loaded` or
    /// `shader.package_refused`.
    #[command(name = "shader.package.load", effect = control, scope = global, example(args = "{\"path\":\"packages/game.t3dshaders\"}"))]
    fn shader_package_load(
        args: &PackageLoadArgs,
        _result: &mut t3dd_command::NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let path = std::path::PathBuf::from(&args.path);
        ctx.with_module_state::<ShaderState, _>(|state| state.ask_load(path))?;
        Ok(Applied::Done)
    }

    /// What `shader.package.load` would do.
    #[plan]
    fn shader_package_load_plan(
        _args: &PackageLoadArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: "the package would be read in the background, verified, and its recipes declared; undone by shader.package.unload".to_owned(),
            ..Plan::default()
        })
    }

    /// Unloads a package: refused while one of its pipelines has an owner.
    #[command(name = "shader.package.unload", effect = control, scope = global, errors(UNKNOWN_PACKAGE, PACKAGE_IN_USE), example(args = "{\"package\":\"0v1\"}"))]
    fn shader_package_unload(
        args: &PackageArgs,
        _result: &mut t3dd_command::NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let package = package_of(&args.package)?;
        ctx.with_module_state::<ShaderState, _>(|state| {
            state.system.unload_package(package).map_err(refusal)?;
            state.ask_service();
            Ok::<(), CommandError>(())
        })??;
        Ok(Applied::Done)
    }

    /// What `shader.package.unload` would do: the same checks, nothing changed.
    #[plan]
    fn shader_package_unload_plan(
        args: &PackageArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let package = package_of(&args.package)?;
        ctx.with_module_state::<ShaderState, _>(|state| {
            state
                .system
                .has_package(package)
                .then_some(())
                .ok_or_else(unknown_package)
        })??;
        Ok(Plan {
            summary: "the package and its recipes would be forgotten, refused if one of its pipelines has an owner; undone by shader.package.load".to_owned(),
            ..Plan::default()
        })
    }

    /// The counters of the module.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.stats", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Stats {
        /// Packages loaded since the opening.
        pub packages_loaded: u64,
        /// Packages refused since the opening.
        pub packages_refused: u64,
        /// Pipelines asked of the layer.
        pub created: u64,
        /// Of them, ready.
        pub ready: u64,
        /// Of them, failed.
        pub failed: u64,
        /// Requests answered by a pipeline already made.
        pub reused: u64,
        /// Requests of a combination its recipe does not declare.
        pub unforeseen_requests: u64,
        /// Creations refused after the loading by the policy.
        pub refused_after_load: u64,
        /// Tables of the variants built.
        pub tables_built: u64,
        /// Deposits of unforeseen cases lost to a full queue.
        pub deposits_lost: u64,
    }

    /// The counters of the module (§3.13).
    #[command(name = "shader.stats.read", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn shader_stats_read(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<Stats, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| {
            let counts = state.system.counts();
            Stats {
                packages_loaded: counts.packages_loaded,
                packages_refused: counts.packages_refused,
                created: counts.created,
                ready: counts.ready,
                failed: counts.failed,
                reused: counts.reused,
                unforeseen_requests: counts.unforeseen_requests,
                refused_after_load: counts.refused_after_load,
                tables_built: counts.tables_built,
                deposits_lost: state.system.unforeseen_queue().dropped(),
            }
        })
    }

    /// What `shader.trim` found.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.trim_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TrimResult {
        /// The pipelines no content asks any more.
        pub unowned: u32,
        /// The pipelines given back: none while the layer destroys none.
        pub given_back: u32,
    }

    /// Gives back the pipelines no content asks any more.
    ///
    /// They are counted; the layer destroys none yet, so none is given back (said by
    /// `shader.status`).
    #[command(name = "shader.trim", effect = control, scope = global, example(args = "{}"))]
    fn shader_trim(
        _args: &NoArgs,
        result: &mut TrimResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        *result = ctx.with_module_state::<ShaderState, _>(|state| TrimResult {
            unowned: state.system.unowned(),
            given_back: 0,
        })?;
        Ok(Applied::Done)
    }

    /// What `shader.trim` would do.
    #[plan]
    fn shader_trim_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: "the pipelines no content asks would be counted; none is given back while the layer destroys none".to_owned(),
            ..Plan::default()
        })
    }

    /// A package was loaded: its recipes declared.
    ///
    /// Its words: the package (its slot, its generation).
    #[event_topic(name = "shader.package_loaded")]
    pub(crate) type PackageLoaded;

    /// A package was refused: by its reading, its format, its layouts or its seal.
    ///
    /// Its words: the rank of the code among the codes of `shader`, then of the format, plus one.
    #[event_topic(name = "shader.package_refused")]
    pub(crate) type PackageRefused;

    /// New unforeseen cases were captured since the last point of service.
    ///
    /// Its words: the new cases captured, then those counted and not captured.
    #[event_topic(name = "shader.unforeseen")]
    pub(crate) type Unforeseen;

    /// The gate of loading stayed closed past `shader.prepare.warn_after_ms`.
    ///
    /// Said once per closing of the gate; the loading goes on.
    ///
    /// Its words: the creations the gate still waits for, those still in its queue, and the
    /// milliseconds it has been closed.
    #[event_topic(name = "shader.gate_late")]
    pub(crate) type GateLate;

    /// Pipelines became ready since the last point of service.
    ///
    /// Its words: their count.
    #[event_topic(name = "shader.pipeline_ready")]
    pub(crate) type PipelineReady;
}

#[cfg(test)]
mod tests {
    use super::set::{CAPTURE_FORMAT, capture_text};

    /// `capture_text_is_sorted_and_named`: the capture written by `shader.inventory.export`
    /// names its form first, then one case per line, sorted, so that one capture always gives the
    /// same bytes. Fault seen failing: the order of the map of the cases written as it comes.
    #[test]
    fn capture_text_is_sorted_and_named() {
        let cases = [("draw", 3_u64, 2_u64), ("blur", 1, 9), ("draw", 1, 1)];
        let capture = capture_text(cases.into_iter());
        assert_eq!(capture.cases, 3);
        assert_eq!(
            capture.text,
            format!("{CAPTURE_FORMAT}\nblur 1 9\ndraw 1 1\ndraw 3 2\n")
        );
    }
}

//! The commands of the domain `shader` of the lot `shader-L1` (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/006-surface-de-commande.md`
//! §9): the reads of the packages, the recipes, the pipelines, the inventory, the preparation, the
//! cases in fallback and the counters; the loading and the unloading of a package, the preparation
//! of the inventory, its pause, and the trim. Each reads or changes the state of the module in the
//! world, off the image; what needs the device is done at the point of service it asks.

use t3dd_base::HasErrorCode as _;
use t3dd_command::CommandError;

use crate::error::ShaderError;
use crate::module::ShaderState;
use crate::recipe::{PackageId, RecipeId};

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

/// The refusal `error` of the module as a command gives it: its code, and what it says.
fn refusal(error: ShaderError) -> CommandError {
    CommandError::new(
        error.code(),
        t3dd_base::message!("{why}", why = error.to_string()),
    )
}

/// Whether `device`, as a command names it, is the device the module serves, or, before its
/// first point of service, the device of the module `gpu` it will serve: any when it names none.
///
/// # Errors
///
/// `shader.no_device` for a device the module does not serve.
pub(crate) fn on_device(state: &ShaderState, device: Option<u32>) -> Result<(), CommandError> {
    if names_served(&state.system, state.device_id(), device) {
        Ok(())
    } else {
        Err(refusal(ShaderError::NoDevice))
    }
}

/// Whether the device `device` a command names (none: any) is the one `system` serves, or, before
/// its first point of service, `module_device`, the device of the module `gpu` it will serve.
fn names_served(
    system: &crate::system::ShaderSystem,
    module_device: Option<t3dd_gpu::DeviceId>,
    device: Option<u32>,
) -> bool {
    device.is_none_or(|number| {
        let named = t3dd_gpu::DeviceId(number);
        system.serves(named) || module_device == Some(named)
    })
}

/// The refusal of a package held (`shader.package_in_use`), naming who holds it: the owners of
/// its pipelines and the recipes that draw with a neutral matter only it holds.
fn in_use(state: &crate::module::ShaderState, package: PackageId) -> CommandError {
    let Ok((owners, recipes)) = state.system.package_holders(package) else {
        return unknown_package();
    };
    let owners: Vec<String> = owners
        .iter()
        .map(|owner| owner.word().to_string())
        .collect();
    let recipes: Vec<&str> = recipes
        .iter()
        .map(|name| t3dd_collections::name_text(*name))
        .collect();
    CommandError::new(
        crate::codes::PACKAGE_IN_USE,
        t3dd_base::message!(
            "the package is held by the owners [{owners}] and drawn with by the recipes [{recipes}]",
            owners = owners.join(", "),
            recipes = recipes.join(", ");
            hint = "release its owners, or unload the packages of those recipes, then unload it"
        ),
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

pub(crate) use set::{
    FALLBACK_USED, GATE_LATE, LAYOUT_MISMATCH, PACKAGE_LOADED, PACKAGE_REFUSED, PACKAGE_UNLOADED,
    PIPELINE_READY, PREPARE_DONE, PREPARE_PROGRESS, SET, UNFORESEEN,
};

#[cfg(test)]
pub(crate) use set::{PackageList, PackageLoadAsked, StatusResult};

/// The bytes of `bytes` in lower hexadecimal digits.
fn hex_of(bytes: &[u8]) -> String {
    let mut text = vec![0_u8; bytes.len() * t3dd_base::HEX_DIGITS_PER_BYTE];
    t3dd_base::write_hex(bytes, &mut text);
    // Hexadecimal digits are ASCII: the text is always valid.
    String::from_utf8(text).unwrap_or_default()
}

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

mod words;

#[t3dd_command::command_set(module = "shader")]
mod set {
    use t3dd_base::HasErrorCode as _;
    use t3dd_command::{
        Applied, CommandError, ControlCtx, DestroyCtx, FileWrite, HandlerResult, JobCtx, JobStep,
        NoArgs, ObserveCtx, Plan, Prepared, StoragePath, StorageRoot,
    };

    use super::words::{FixedText, TargetsText, fixed_text, source_word, targets_text};
    use super::{
        ID_BYTES, NAME_BYTES, PATH_BYTES, hex_of, id_text, in_use, known_word, on_device,
        package_of, raw_of, recipe_of, refusal, unknown_package,
    };
    use crate::codes::{
        FILE_EXISTS, NO_DEVICE, PACKAGE_IN_USE, PREPARE_AFTER_LOAD, SCOPE_BLOCKED, UNKNOWN_PACKAGE,
        UNKNOWN_PIPELINE, UNKNOWN_RECIPE,
    };
    use crate::error::ShaderError;
    use crate::module::ShaderState;
    use crate::recipe::{Need, PipelineQuality};
    use crate::refusals::Refusal;
    use crate::settings::LIST_LIMIT_HIGHEST;
    use crate::system::MadeState;

    /// The arguments of the commands that read or change the state of one device.
    #[t3dd_command::command_args]
    #[reflect(name = "shader.device_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct DeviceArgs {
        /// The device, by its number in the module `gpu` (`gpu.status`); empty: the device the
        /// module serves.
        pub device: Option<u32>,
    }

    /// The arguments of `shader.pipeline.list`.
    #[t3dd_command::command_args]
    #[reflect(name = "shader.pipeline_list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PipelineListArgs {
        /// The device, by its number in the module `gpu`; empty: the device the module serves.
        pub device: Option<u32>,
        /// Only the pipelines of this quality (`specialized`, `branching`, `neutral`).
        #[reflect(length(1..=16))]
        pub quality: Option<String>,
        /// Only the pipelines first asked for this need (`for_load`, `ahead`, `reconfigure`,
        /// `on_demand`).
        #[reflect(length(1..=16))]
        pub need: Option<String>,
        /// The `next_cursor` of a page before; 0 for the first.
        #[reflect(range(0..=t3dd_reflect::EXACT_JSON_INTEGER))]
        pub cursor: u64,
        /// The entries of the page; `shader.commands.list_limit` when 0, at most its highest
        /// bound.
        #[reflect(range(0..=LIST_LIMIT_HIGHEST))]
        pub limit: u32,
    }

    /// The arguments of the commands that name one pipeline.
    #[t3dd_command::command_args]
    #[reflect(name = "shader.pipeline_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PipelineArgs {
        /// The device, by its number in the module `gpu`; empty: the device the module serves.
        pub device: Option<u32>,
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
        /// The device, by its number in the module `gpu`; empty: the device the module serves.
        pub device: Option<u32>,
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

    /// A package refused, and not loaded since.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.package_refusal", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PackageRefusal {
        /// The path read: a package, or a folder that could not be listed.
        #[reflect(untrusted)]
        pub path: String,
        /// The code of the refusal.
        pub code: String,
        /// Why, the part refused named.
        pub reason: String,
        /// What to do.
        pub hint: String,
    }

    impl PackageRefusal {
        /// `refusal` as a command says it.
        fn of(refusal: &Refusal) -> Self {
            Self {
                path: refusal.path.to_string_lossy().into_owned(),
                code: refusal.error.code().as_str().to_owned(),
                reason: refusal.error.to_string(),
                hint: refusal.remedy().to_owned(),
            }
        }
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
        /// The pipelines made, neutral matters.
        pub neutral: u32,
        /// The pipelines made, first asked for the loading.
        pub for_load: u32,
        /// The pipelines made, first asked ahead of a progressive loading.
        pub ahead: u32,
        /// The pipelines made, first asked for a reconfiguration.
        pub reconfigure: u32,
        /// The pipelines made, first asked on demand.
        pub on_demand: u32,
        /// The creations the gate still waits for.
        pub gate_pending: u32,
        /// The creations of the gate that failed.
        pub gate_failed: u32,
        /// Whether the gate is open.
        pub gate_open: bool,
        /// Whether creations wait for a place in the table of the pipelines of the layer, full.
        pub awaits_room: bool,
        /// The entries of the gate failed because that table was full and nothing could free a
        /// place: the loading ended on their fallbacks.
        pub failed_for_room: u64,
        /// The shapes of the render graph refused at their admission (`shader.unknown_pipeline`,
        /// `shader.no_device`): they hold nothing of the window of loading.
        pub shapes_refused: u64,
        /// The code of the last refusal of a shape; none before the first.
        pub last_shape_refusal: Option<String>,
        /// Packages refused since the opening.
        pub packages_refused: u64,
        /// The last package refused and not loaded since; none when each loaded since.
        pub last_package_refusal: Option<PackageRefusal>,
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
    #[command(name = "shader.status", effect = observe, scope = global, idempotent, errors(NO_DEVICE), example(args = "{}"))]
    fn shader_status(
        args: &DeviceArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<StatusResult, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| on_device(state, args.device))??;
        ctx.with_module_state::<ShaderState, _>(|state| {
            let system = &state.system;
            // The pipelines counted in one pass, by quality then by need.
            let mut qualities = [0_usize; PipelineQuality::ALL.len()];
            let mut needs = [0_usize; Need::ALL.len()];
            for line in system.pipelines() {
                qualities[line.quality.rank()] += 1;
                needs[line.need.rank()] += 1;
            }
            let [specialized, branching, neutral] = qualities.map(t3dd_base::saturated_u32);
            let [for_load, ahead, reconfigure, on_demand] = needs.map(t3dd_base::saturated_u32);
            let gate = system.gate();
            let config = system.config();
            let counts = system.counts();
            StatusResult {
                packages: t3dd_base::saturated_u32(system.package_count()),
                recipes: t3dd_base::saturated_u32(system.recipe_count()),
                specialized,
                branching,
                neutral,
                for_load,
                ahead,
                reconfigure,
                on_demand,
                gate_pending: gate.pending(),
                gate_failed: gate.failed(),
                gate_open: gate.is_open(),
                awaits_room: system.awaits_room(),
                failed_for_room: counts.failed_for_room,
                shapes_refused: counts.shapes_refused,
                last_shape_refusal: counts.last_shape_refusal.map(|code| code.as_str().to_owned()),
                packages_refused: counts.packages_refused,
                last_package_refusal: state.refusals.last().map(PackageRefusal::of),
                loading_done: system.loading_done(),
                policy: config.policy.as_str().to_owned(),
                fallback: config.fallback.as_str().to_owned(),
                blocked: vec![
                    "fast_link: until the pieces by API (lot shader-morceaux); as never".to_owned(),
                    "wait_offline: no output whose clock is not real time yet".to_owned(),
                    "device: one device served at a time until several GPUs (lot gpu-L9)".to_owned(),
                    "package.dir: empty reads nothing until a module is given the folder of its project".to_owned(),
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
        /// The pipelines of the page.
        pub pipelines: Vec<PipelineEntry>,
        /// The cursor of the next page; 0 at the end.
        pub next_cursor: u64,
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
    #[command(name = "shader.pipeline.list", effect = observe, scope = global, idempotent, errors(NO_DEVICE), example(args = "{}"), example(args = "{\"quality\":\"branching\"}"))]
    fn shader_pipeline_list(
        args: &PipelineListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PipelineList, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| on_device(state, args.device))??;
        let quality = known_word(
            "quality",
            args.quality.as_deref(),
            &PipelineQuality::ALL,
            PipelineQuality::as_str,
        )?;
        let need = known_word("need", args.need.as_deref(), &Need::ALL, Need::as_str)?;
        ctx.with_module_state::<ShaderState, _>(|state| {
            let limit = match args.limit {
                0 => state.settings.commands.list_limit,
                asked => asked,
            };
            let limit = usize::try_from(limit).unwrap_or(usize::MAX);
            let mut kept = state
                .system
                .pipelines_from(args.cursor)
                .filter(|(_, line)| {
                    quality.is_none_or(|quality| quality == line.quality)
                        && need.is_none_or(|need| need == line.need)
                });
            let pipelines = kept
                .by_ref()
                .take(limit)
                .map(|(_, line)| entry_of(state, &line))
                .collect();
            PipelineList {
                pipelines,
                next_cursor: kept.next().map_or(0, |(serial, _)| serial),
            }
        })
    }

    /// One stage of a pipeline: its word and the name of its entry point.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.stage_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct StageText {
        /// `vertex`, `task`, `mesh`, `fragment`, `compute` or `tile`.
        pub stage: String,
        /// The name of its entry point.
        pub entry: String,
    }

    /// One field of the indices of resources a pipeline reads, as the layer keeps it.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.read_field", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ReadFieldText {
        /// Where it lies: `push_data`, its block of pushed data, or `structure`, a structure read
        /// by index.
        pub source: String,
        /// The rank of that structure among the layouts it reads; 0 in the block of pushed data.
        pub structure: u32,
        /// Its rank in its block or its structure.
        pub field: u32,
        /// Whether the pipeline reads it.
        pub read: bool,
        /// The bits of the stages that read it.
        pub stages: u32,
    }

    /// One pipeline: what the list says, the description the module filled, and what the layer
    /// says of it at the answer.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.pipeline_detail", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PipelineDetail {
        /// What the list says of it.
        pub entry: PipelineEntry,
        /// `pending`, `ready` or `failed`, read from the layer at the answer; `closed` without
        /// the device.
        pub state: String,
        /// The code of its failure, when it failed.
        pub error: String,
        /// `render`, `mesh`, `compute` or `tile`.
        pub sort: String,
        /// The size of a group of a computation; zeros otherwise.
        pub group: Vec<u32>,
        /// Its stages and their entry points.
        pub stages: Vec<StageText>,
        /// The constants its shaders are specialized with.
        pub constants: u32,
        /// The bytes of its block of pushed data.
        pub push_bytes: u32,
        /// The state it fixes, as filled.
        pub fixed: FixedText,
        /// The targets it writes, read from the layer.
        pub targets: TargetsText,
        /// The fields of the indices of resources it reads, read from the layer (its reflection).
        pub reads: Vec<ReadFieldText>,
        /// The hashes of the layouts of the structures it reads by index, from the layer.
        pub layouts: Vec<String>,
        /// Its variant with branches given to the layer, from the layer.
        pub fallback_branching: String,
        /// Its neutral matter given to the layer, from the layer.
        pub fallback_neutral: String,
        /// How long its creation took, in microseconds, as the module saw its end.
        pub creation_us: Option<u64>,
    }

    /// One pipeline: its description filled and its reflection.
    ///
    /// Its state, its targets, its reflection and its fallbacks are read from the layer at the
    /// answer, never copied.
    #[command(name = "shader.pipeline.get", effect = observe, scope = global, idempotent, errors(NO_DEVICE, UNKNOWN_PIPELINE), example(args = "{\"pipeline\":\"0v1\"}"))]
    fn shader_pipeline_get(
        args: &PipelineArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PipelineDetail, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| on_device(state, args.device))??;
        let pipeline = raw_of(&args.pipeline).map(t3dd_gpu::PipelineId::from_raw);
        ctx.with_module_state::<ShaderState, _>(|state| {
            let unknown = || {
                CommandError::new(
                    UNKNOWN_PIPELINE,
                    t3dd_base::message!(
                        "the module made no pipeline of that identifier";
                        hint = "shader.pipeline.list says which exist"
                    ),
                )
            };
            let pipeline = pipeline.ok_or_else(unknown)?;
            let line = state.system.pipeline_line(pipeline).ok_or_else(unknown)?;
            let filled = state
                .system
                .pipeline_description(pipeline)
                .ok_or_else(unknown)?;
            let mut detail = PipelineDetail {
                entry: entry_of(state, &line),
                state: "closed".to_owned(),
                sort: filled.sort.to_owned(),
                group: filled.group.to_vec(),
                stages: filled
                    .stages
                    .iter()
                    .map(|(stage, entry)| StageText {
                        stage: (*stage).to_owned(),
                        entry: t3dd_collections::name_text(*entry).to_owned(),
                    })
                    .collect(),
                constants: t3dd_base::saturated_u32(filled.constants),
                push_bytes: filled.push_bytes,
                fixed: fixed_text(&filled.fixed, &filled.targets),
                creation_us: filled.took_us,
                ..PipelineDetail::default()
            };
            if let Some(device) = state.device() {
                use t3dd_base::HasErrorCode as _;
                let now = device.pipeline_state(pipeline);
                MadeState::of(&now).as_str().clone_into(&mut detail.state);
                if let t3dd_gpu::PipelineState::Failed { error } = now {
                    error.code().as_str().clone_into(&mut detail.error);
                }
                if let Ok(targets) = device.pipeline_targets(pipeline) {
                    detail.targets = targets_text(&targets);
                }
                if let Ok(reads) = device.pipeline_reads(pipeline) {
                    detail.reads = reads
                        .fields
                        .iter()
                        .map(|field| {
                            let (source, structure) = source_word(field.source);
                            ReadFieldText {
                                source: source.to_owned(),
                                structure,
                                field: u32::from(field.field),
                                read: field.read,
                                stages: u32::from(field.stages.0),
                            }
                        })
                        .collect();
                    detail.layouts = reads.layouts.iter().map(ToString::to_string).collect();
                }
                if let Ok(fallbacks) = device.pipeline_fallbacks(pipeline) {
                    let text = |id: Option<t3dd_gpu::PipelineId>| {
                        id.map(|id| id_text(id.raw())).unwrap_or_default()
                    };
                    detail.fallback_branching = text(fallbacks.branching);
                    detail.fallback_neutral = text(fallbacks.neutral);
                }
            }
            Ok(detail)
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
        /// Each of its variants, with its statistics.
        pub variants: Vec<VariantEntry>,
    }

    /// One variant of a recipe and its statistics (§3.6).
    #[t3dd_command::command_result]
    #[reflect(name = "shader.variant_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct VariantEntry {
        /// The values of its axes.
        pub values: u64,
        /// Whether it is the variant with branches.
        pub branching: bool,
        /// Its entry of the inventory: `shipped`, `development`, or `none`.
        pub reach: String,
        /// The duration of its creation the preparation measured, in microseconds; 0 unmeasured.
        pub measured_micros: u64,
        /// The first image it was drawn at, as measured; 0 unmeasured.
        pub first_image: u64,
        /// Its pipeline, when made; empty otherwise.
        pub pipeline: String,
        /// `pending`, `ready` or `failed`, as last read; empty when not made.
        pub state: String,
        /// The owners of its pipeline.
        pub owners: u32,
        /// How long its creation took here, in microseconds, once ended.
        pub creation_us: Option<u64>,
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
            let name = state.system.recipe_name_id(id);
            let variants = state
                .system
                .variant_lines(id)
                .into_iter()
                .map(|variant| VariantEntry {
                    values: variant.values.0,
                    branching: variant.branching,
                    reach: match variant.shipped {
                        Some(true) => "shipped",
                        Some(false) => "development",
                        None => "none",
                    }
                    .to_owned(),
                    measured_micros: variant.measured_micros,
                    first_image: variant.first_image,
                    pipeline: variant
                        .pipeline
                        .map(|pipeline| id_text(pipeline.raw()))
                        .unwrap_or_default(),
                    state: variant
                        .state
                        .map(|state| state.as_str().to_owned())
                        .unwrap_or_default(),
                    owners: variant.owners,
                    creation_us: variant.took_us,
                })
                .collect();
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
                    .filter(|(case, _, _)| Some(*case) == name)
                    .map(|(_, _, uses)| uses)
                    .sum(),
                variants,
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
        /// The entries whose creation the preparation measured.
        pub measured: u32,
        /// The sum of their measured creations, in microseconds.
        pub measured_micros: u64,
        /// The longest of them, in microseconds.
        pub longest_micros: u64,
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
                .filter(|line| {
                    args.api
                        .as_deref()
                        .is_none_or(|asked| asked == line.api.as_str())
                })
                .map(|line| InventoryEntry {
                    api: line.api.as_str().to_owned(),
                    shipped: line.shipped,
                    development: line.development,
                    measured: line.measured,
                    measured_micros: line.measured_micros,
                    longest_micros: line.longest_micros,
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
        /// Whether the creations outside the gate are suspended.
        pub paused: bool,
        /// Per need: the pipelines asked of the layer, ready, failed.
        pub per_need: Vec<NeedStats>,
        /// The creations queued after the loading let go uncreated: their bytes refused at the
        /// reading again, or their creation refused before the layer.
        pub dropped: u64,
    }

    /// What the preparation has left, what is ready and what failed.
    #[command(name = "shader.prepare.status", effect = observe, scope = global, idempotent, errors(NO_DEVICE), example(args = "{}"))]
    fn shader_prepare_status(
        args: &DeviceArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PrepareStatus, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| on_device(state, args.device))??;
        ctx.with_module_state::<ShaderState, _>(|state| {
            let (waiting, in_flight) = state.system.waiting();
            let counts = state.system.counts();
            PrepareStatus {
                waiting,
                in_flight,
                ready: counts.ready,
                failed: counts.failed,
                paused: state.system.paused(),
                per_need: need_stats(&counts),
                dropped: counts.later_dropped,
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
    #[command(name = "shader.prepare.run", effect = control, scope = global, errors(NO_DEVICE, SCOPE_BLOCKED, PREPARE_AFTER_LOAD), example(args = "{\"scope\":\"build\"}"))]
    fn shader_prepare_run(
        args: &PrepareArgs,
        result: &mut PrepareRun,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        ctx.with_module_state::<ShaderState, _>(|state| on_device(state, args.device))??;
        scope_checked(&args.scope)?;
        *result = ctx.with_module_state::<ShaderState, _>(|state| {
            let queued = state.system.prepare_run().map_err(refusal)?;
            state.ask_service();
            Ok::<_, CommandError>(PrepareRun { queued })
        })??;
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
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| on_device(state, args.device))??;
        scope_checked(&args.scope)?;
        // The refusal the run would give, read without changing anything.
        ctx.with_module_state::<ShaderState, _>(|state| {
            state.system.prepare_run_allowed().map_err(refusal)
        })??;
        Ok(Plan {
            summary: "every entry of the inventory not yet made would be queued and created at the points of service, outside the gate after the loading; refused after the loading of a host that creates nothing after it (shader.prepare_after_load)".to_owned(),
            ..Plan::default()
        })
    }

    /// Suspends the creations outside the gate of loading.
    ///
    /// Those asked after the loading, ahead, or for a reconfiguration wait; those of the gate go
    /// on.
    #[command(name = "shader.prepare.pause", effect = control, scope = global, errors(NO_DEVICE), example(args = "{}"))]
    fn shader_prepare_pause(
        args: &DeviceArgs,
        _result: &mut t3dd_command::NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        ctx.with_module_state::<ShaderState, _>(|state| on_device(state, args.device))??;
        ctx.with_module_state::<ShaderState, _>(|state| state.system.pause(true))?;
        Ok(Applied::Done)
    }

    /// What `shader.prepare.pause` would do.
    #[plan]
    fn shader_prepare_pause_plan(
        args: &DeviceArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| on_device(state, args.device))??;
        Ok(Plan {
            summary: "the creations outside the gate of loading would wait until shader.prepare.resume; those of the gate go on".to_owned(),
            ..Plan::default()
        })
    }

    /// Takes the creations outside the gate up again.
    #[command(name = "shader.prepare.resume", effect = control, scope = global, errors(NO_DEVICE), example(args = "{}"))]
    fn shader_prepare_resume(
        args: &DeviceArgs,
        _result: &mut t3dd_command::NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        ctx.with_module_state::<ShaderState, _>(|state| on_device(state, args.device))??;
        ctx.with_module_state::<ShaderState, _>(|state| {
            state.system.pause(false);
            state.ask_service();
        })?;
        Ok(Applied::Done)
    }

    /// What `shader.prepare.resume` would do.
    #[plan]
    fn shader_prepare_resume_plan(
        args: &DeviceArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| on_device(state, args.device))??;
        Ok(Plan {
            summary:
                "the creations outside the gate would be handed again at the next point of service"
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

    /// The scopes of a write at the path given: its class, and a person for a file of settings.
    fn inventory_export_check(
        registry: &t3dd_command::Registry,
        args: &InventoryExportArgs,
        grants: t3dd_command::Grants,
    ) -> Result<bool, CommandError> {
        t3dd_command::write_waits_at(registry, t3dd_command::Effect::Persist, &args.path, grants)
    }

    /// Writes the unforeseen cases captured this session in a file, in the background.
    ///
    /// One line per case, `<recipe> <values> <uses>`, after a first line that names the form;
    /// `shader_build.inventory.import` pours it into the inventory of the project.
    #[command(name = "shader.inventory.export", effect = persist, checked_by = inventory_export_check, undone_by = t3dd_command::BACKUP_RESTORE, phase = background, scope = global, priority = background, prepared_at_boundary = shader_inventory_export_prepare, errors(FILE_EXISTS), example(args = "{\"path\":\"project:capture.shaders.txt\"}"))]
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
                    .map(|(name, values, uses)| {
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
    #[command(name = "shader.inventory.clear", effect = destroy, no_way_back(reason = "the cases captured in the session"), scope = global, example(args = "{}"))]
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
        /// What it is drawn with now, by the chain of fallback: `specialized` once prepared,
        /// `branching`, `neutral`, `skipped` when nothing of the chain is ready, `gone` when its
        /// recipe is unloaded.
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
    #[command(name = "shader.fallback.list", effect = observe, scope = global, idempotent, errors(NO_DEVICE), example(args = "{}"))]
    fn shader_fallback_list(
        args: &DeviceArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<FallbackList, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| on_device(state, args.device))??;
        ctx.with_module_state::<ShaderState, _>(|state| {
            let by_name = state.system.recipes_by_name();
            FallbackList {
                cases: state
                    .system
                    .known_cases()
                    .cases()
                    .map(|(name, values, uses)| FallbackEntry {
                        recipe: t3dd_collections::name_text(name).to_owned(),
                        values: values.0,
                        level: by_name
                            .get(&name)
                            .map_or("gone", |&recipe| {
                                state
                                    .table
                                    .resolve(recipe, values)
                                    .map_or("skipped", |resolved| resolved.quality.as_str())
                            })
                            .to_owned(),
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
        /// The signature of its table, verified by the layer at its loading, in hexadecimal.
        pub signature: String,
    }

    /// The packages of `shader.package.list`.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.package_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PackageList {
        /// The packages.
        pub packages: Vec<PackageEntry>,
        /// The packages refused and not loaded since, the last refused last: at most
        /// `shader.commands.list_limit`, the oldest given up.
        pub refused: Vec<PackageRefusal>,
    }

    /// The packages loaded, their API, their signature and their bytes held; the packages refused.
    ///
    /// Each loaded was verified at its loading. Each refused says why, and what to do.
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
                    signature: hex_of(&line.signature),
                })
                .collect(),
            refused: state.refusals.iter().map(PackageRefusal::of).collect(),
        })
    }

    /// What `shader.package.load` answers: the reading is asked, its end is still to come.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.package_load_asked", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PackageLoadAsked {
        /// The refusal of the reading before of that path, or of a package of that folder, when it
        /// did not load since: this reading ends the same way until its cause is mended.
        pub refused_before: Option<PackageRefusal>,
    }

    /// Reads a package, or every package of a folder, in the background.
    ///
    /// Each is verified (its seal, its layouts) and its recipes declared at the point of service
    /// after; no pipeline is created. The answer comes at once. The end of the reading is said by
    /// `shader.package_loaded` or `shader.package_refused`, and a refusal is kept, with its reason
    /// and what to do, in `shader.package.list` and `shader.status`. `refused_before` gives the one
    /// already known of that path.
    #[command(name = "shader.package.load", effect = control, scope = global, example(args = "{\"path\":\"packages/game.t3dshaders\"}"))]
    fn shader_package_load(
        args: &PackageLoadArgs,
        result: &mut PackageLoadAsked,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let path = std::path::PathBuf::from(&args.path);
        result.refused_before = ctx.with_module_state::<ShaderState, _>(|state| {
            let before = state.refusals.of(&path).map(PackageRefusal::of);
            state.ask_load(path);
            before
        })?;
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
        ctx.with_module_state::<ShaderState, _>(|state| match state.unload(package) {
            Ok(()) => Ok(()),
            Err(ShaderError::PackageInUse { .. }) => Err(in_use(state, package)),
            Err(error) => Err(refusal(error)),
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
            let (owners, recipes) = state
                .system
                .package_holders(package)
                .map_err(|_| unknown_package())?;
            if owners.is_empty() && recipes.is_empty() {
                Ok(())
            } else {
                Err(in_use(state, package))
            }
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
        /// Variants that took a pipeline made for another variant of the same folded key.
        pub deduplicated: u64,
        /// Per need: the pipelines asked, ready and failed.
        pub per_need: Vec<NeedStats>,
        /// The pipelines the layer created after the end of the loading, read from it (C-3);
        /// absent without the device.
        pub created_after_load: Option<u64>,
        /// The distinct unforeseen cases captured.
        pub unforeseen_cases: u32,
        /// The lookups answered by a fallback (the variant with branches or the neutral matter).
        pub fallback_uses: u64,
        /// The passes skipped: lookups answered by nothing ready.
        pub skipped_passes: u64,
        /// The median creation, in microseconds, as the module saw the ends.
        pub creation_p50_us: u64,
        /// The 99th centile of the creations, in microseconds.
        pub creation_p99_us: u64,
        /// The longest creation, in microseconds.
        pub creation_max_us: u64,
        /// The creations that entered the gate since the opening.
        pub gate_entered: u32,
        /// The creations of the gate that ended since the opening.
        pub gate_ended: u32,
        /// The creations the gate still waits for.
        pub gate_pending: u32,
        /// The creations of the gate that failed.
        pub gate_failed: u32,
    }

    /// The counters of each need, in the order of `Need::ALL`: what `shader.stats.read` and
    /// `shader.prepare.status` say.
    fn need_stats(counts: &crate::system::ShaderCounts) -> Vec<NeedStats> {
        Need::ALL
            .iter()
            .zip(counts.per_need)
            .map(|(need, counted)| NeedStats {
                need: need.as_str().to_owned(),
                requested: counted.requested,
                ready: counted.ready,
                failed: counted.failed,
            })
            .collect()
    }

    /// The counters of one need.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.need_stats", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct NeedStats {
        /// `for_load`, `ahead`, `reconfigure` or `on_demand`.
        pub need: String,
        /// The pipelines asked of the layer for it; one pending dropped by an unloading is taken
        /// back.
        pub requested: u64,
        /// Those made ready.
        pub ready: u64,
        /// Those whose creation failed.
        pub failed: u64,
    }

    /// The counters of the module (§3.13).
    #[command(name = "shader.stats.read", effect = observe, scope = global, idempotent, errors(NO_DEVICE), example(args = "{}"))]
    fn shader_stats_read(args: &DeviceArgs, ctx: &ObserveCtx<'_>) -> Result<Stats, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| on_device(state, args.device))??;
        ctx.with_module_state::<ShaderState, _>(|state| {
            let counts = state.system.counts();
            let queue = state.system.unforeseen_queue();
            let gate = state.system.gate();
            let (entered, ended) = gate.progress();
            let (p50, p99, longest) = state.system.creation_micros();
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
                deposits_lost: queue.dropped(),
                deduplicated: counts.deduplicated,
                per_need: need_stats(&counts),
                created_after_load: state
                    .device()
                    .map(|device| device.pipeline_counts().after_load),
                unforeseen_cases: t3dd_base::saturated_u32(state.system.known_cases().distinct()),
                fallback_uses: queue.fallbacks(),
                skipped_passes: queue.skipped(),
                creation_p50_us: p50,
                creation_p99_us: p99,
                creation_max_us: longest,
                gate_entered: entered,
                gate_ended: ended,
                gate_pending: gate.pending(),
                gate_failed: gate.failed(),
            }
        })
    }

    /// What `shader.trim` found.
    #[t3dd_command::command_result]
    #[reflect(name = "shader.trim_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TrimResult {
        /// The pipelines without an owner before the trim.
        pub unowned: u32,
        /// The pipelines forgotten by the module: given back to the layer once a table of the
        /// variants that no longer names them is published, at a later point of service.
        pub forgotten: u32,
    }

    /// Gives back the pipelines no content asks any more.
    ///
    /// Each made specialized pipeline without an owner, its creation ended, that no entry of the
    /// inventory of a loaded package names, is given back to the layer once a table that no
    /// longer names it is published; the layer gives its native object back after the last
    /// submission that may bind it. The fallbacks of a loaded recipe stay. Done again by
    /// `shader.prepare.run`.
    #[command(name = "shader.trim", effect = control, scope = global, errors(NO_DEVICE), example(args = "{}"))]
    fn shader_trim(
        args: &DeviceArgs,
        result: &mut TrimResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        ctx.with_module_state::<ShaderState, _>(|state| on_device(state, args.device))??;
        *result = ctx.with_module_state::<ShaderState, _>(|state| {
            let unowned = state.system.unowned();
            let forgotten = state.system.trim();
            if forgotten > 0 {
                state.ask_service();
            }
            TrimResult { unowned, forgotten }
        })?;
        Ok(Applied::Done)
    }

    /// What `shader.trim` would do.
    #[plan]
    fn shader_trim_plan(args: &DeviceArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        ctx.with_module_state::<ShaderState, _>(|state| on_device(state, args.device))??;
        Ok(Plan {
            summary: "the specialized pipelines no owner and no loaded inventory asks would be given back to the layer once a table without them is published, their native objects after the last submission that may bind them".to_owned(),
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
    /// Which one, why and what to do are in `shader.package.list` (`refused`) and in the journal.
    ///
    /// Its words: the number of its code, fixed for good (`codes::rank_of`): 1 to 11 for the codes
    /// of the module first published, 12 to 14 for those of the format, then each new code the
    /// next free number.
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
    /// Its words: the creations the gate still waits for, those still in its queue, the
    /// milliseconds it has been closed, and 1 when they wait for a place in the table of the
    /// pipelines of the layer, full (`shader.pipelines_full`), 0 otherwise.
    #[event_topic(name = "shader.gate_late")]
    pub(crate) type GateLate;

    /// Pipelines became ready since the last point of service.
    ///
    /// Its words: their count.
    #[event_topic(name = "shader.pipeline_ready")]
    pub(crate) type PipelineReady;

    /// A package was unloaded by `shader.package.unload`.
    ///
    /// Its words: the package (its slot, its generation).
    #[event_topic(name = "shader.package_unloaded")]
    pub(crate) type PackageUnloaded;

    /// The preparation moved: creations of the gate entered or ended since it was last said.
    ///
    /// Its words: the creations entered since the opening, those ended, those the gate still
    /// waits for, those that failed.
    #[event_topic(name = "shader.prepare.progress")]
    pub(crate) type PrepareProgress;

    /// The gate of loading opened: every creation of its closing ended. Said once per closing.
    ///
    /// Its words: the creations ended since the opening, those that failed, the number of the
    /// closing.
    #[event_topic(name = "shader.prepare.done")]
    pub(crate) type PrepareDone;

    /// Draws were answered by a fallback, or skipped, since it was last said.
    ///
    /// Its words: the lookups answered by a fallback since, the passes skipped since, then both
    /// since the opening.
    #[event_topic(name = "shader.fallback_used")]
    pub(crate) type FallbackUsed;

    /// A package was refused for the layout of a shared structure.
    ///
    /// The layout in the package differs from the one compiled in the game; the refusal is said by
    /// `shader.package_refused` too.
    ///
    /// Its words: the rank of the interface in the package, the rank of the structure in it.
    #[event_topic(name = "shader.layout_mismatch")]
    pub(crate) type LayoutMismatch;
}

#[cfg(test)]
mod tests {
    use t3dd_gpu::DeviceId;

    use super::set::{CAPTURE_FORMAT, capture_text};
    use super::{ShaderError, names_served, refusal};
    use crate::system::tests::system;

    /// The argument `device` of a command names the device the module serves, or, before its first
    /// point of service, the device of the module `gpu`: `{"device":0}` is taken whenever `{}` is.
    /// Fault seen failing: the number of the device of the module refused before the first point of
    /// service, while no number was taken.
    #[test]
    fn a_command_names_the_device_before_the_first_service() {
        let mut served = system();
        assert!(names_served(&served, None, None));
        assert!(names_served(&served, Some(DeviceId(0)), Some(0)));
        assert!(!names_served(&served, Some(DeviceId(0)), Some(1)));
        assert!(!names_served(&served, None, Some(0)));
        served.serve_device(DeviceId(0));
        assert!(names_served(&served, None, Some(0)));
        assert!(!names_served(&served, None, Some(1)));
    }

    /// A refusal of the module carries its code and what the refusal says. Fault seen failing: a
    /// fixed sentence that hid which part of a package was refused.
    #[test]
    fn a_refusal_says_what_was_refused() {
        let refused = refusal(ShaderError::PackageRefused { part: "seal" });
        assert_eq!(refused.code(), crate::codes::PACKAGE_REFUSED);
        assert!(
            refused
                .to_string()
                .contains("the package was refused: seal"),
            "{refused}"
        );
    }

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

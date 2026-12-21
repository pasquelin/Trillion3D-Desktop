//! The commands `gpu.pipeline.*` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/017-gpu-surface-de-commande.md` §9): the pipelines of the device, each with
//! its state, the time of its creation, whether it was asked after the end of the loading; the
//! counters of C-3 and what reading the cache of the driver gave. And the event
//! `gpu.pipeline.created_after_load`, said by the module at its service point when its counter
//! moved.

use t3dd_base::{EngineError, HasErrorCode, NS_PER_MS};
use t3dd_command::EVENT_PAYLOAD_WORDS;
use t3dd_module::{PrepareContext, TopicEmitter};
use t3dd_reflect::Reflected;

use crate::device::GpuDevice;
use crate::model::handles::PipelineId;
use crate::pipeline::cache::CacheLoad;
use crate::pipeline::state::PipelineState;
use crate::settings::memory::LIST_LIMIT_HIGHEST;

pub(crate) use set::{CREATED_AFTER_LOAD, SET};

/// The state of a pipeline, as `gpu.pipeline.list` writes it and as its filter takes it: its name
/// is the one the reflection publishes.
#[t3dd_command::command_args]
#[reflect(name = "gpu.pipeline_state", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PipelineStateName {
    /// Its creation runs or waits (`pending`).
    #[default]
    Pending,
    /// Made (`ready`).
    Ready,
    /// Its creation failed (`failed`).
    Failed,
}

t3dd_base::define_choice_table!(pub(crate) PipelineStateName { Pending, Ready, Failed });

impl PipelineStateName {
    /// Its name, as `gpu.pipeline.list` writes it.
    pub(crate) fn name(self) -> &'static str {
        <Self as Reflected>::TYPE_DESC.variants[self.rank()].name
    }

    /// The name of `state`.
    fn of(state: PipelineState) -> Self {
        match state {
            PipelineState::Pending => Self::Pending,
            PipelineState::Ready => Self::Ready,
            PipelineState::Failed { .. } => Self::Failed,
        }
    }
}

/// The arguments of `gpu.pipeline.list`.
#[t3dd_command::command_args]
#[reflect(name = "gpu.pipeline_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PipelineListArgs {
    /// Only the pipelines in this state; every one when absent.
    pub(crate) state: Option<PipelineStateName>,
    /// The `next_cursor` of a page before; 0 for the first.
    #[reflect(range(0..=t3dd_reflect::EXACT_JSON_INTEGER))]
    pub(crate) cursor: u64,
    /// The entries of the page; `gpu.memory.list_limit` when 0, at most its highest bound.
    #[reflect(range(0..=LIST_LIMIT_HIGHEST))]
    pub(crate) limit: u32,
}

/// One pipeline, as `gpu.pipeline.list` says it.
#[t3dd_command::command_result]
#[reflect(name = "gpu.pipeline_line", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PipelineLine {
    /// Its handle: `pipeline:3v1`.
    #[reflect(trusted)]
    pub(crate) handle: String,
    /// Its name, for the tools.
    #[reflect(trusted)]
    pub(crate) name: String,
    /// `render`, `mesh`, `compute` or `tile`.
    #[reflect(trusted)]
    pub(crate) sort: String,
    /// `pending`, `ready` or `failed`.
    #[reflect(trusted)]
    pub(crate) state: String,
    /// The code of its failure; empty unless it failed.
    #[reflect(trusted)]
    pub(crate) error: String,
    /// How long its creation took on its worker, in milliseconds; absent while it runs.
    pub(crate) creation_ms: Option<f64>,
    /// The bytes of memory its native object holds, once made; absent where the API does not say
    /// it (Metal gives no size of a pipeline state).
    pub(crate) bytes: Option<u64>,
    /// Whether it was asked after the end of the loading (C-3).
    pub(crate) after_load: bool,
    /// The account of memory it counts against, by its number.
    pub(crate) account: u32,
}

/// What `gpu.pipeline.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "gpu.pipeline_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PipelineListResult {
    /// The pipelines of the page, in the order of their slots.
    pub(crate) pipelines: Vec<PipelineLine>,
    /// The cursor of the next page; 0 at the end.
    pub(crate) next_cursor: u64,
}

/// What `gpu.pipeline.status` answers.
#[t3dd_command::command_result]
#[reflect(name = "gpu.pipeline_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PipelineStatusResult {
    /// The pipelines asked since the opening.
    pub(crate) asked: u64,
    /// Those made.
    pub(crate) ready: u64,
    /// Those whose creation runs or waits.
    pub(crate) pending: u64,
    /// Those whose creation failed.
    pub(crate) failed: u64,
    /// Those asked after the end of the loading (C-3: 0 in a game that prepared its pipelines).
    pub(crate) created_after_load: u64,
    /// Those given back (`release_pipeline`).
    pub(crate) released: u64,
    /// Those given back whose native object waits for the card.
    pub(crate) retiring: u64,
    /// What reading the cache of the driver at the opening gave: `loaded`, `absent`, `off`,
    /// `unsupported`, or why it was refused (`truncated`, `oversized`, `other_form`, `foreign`,
    /// `corrupt`, `unreadable`, `setting_out_of_range`).
    #[reflect(trusted)]
    pub(crate) cache: String,
    /// The bytes of the cache read, when it was.
    pub(crate) cache_bytes: u64,
    /// Whether the device makes pipelines from pieces.
    pub(crate) pieces: bool,
}

/// The milliseconds of `ns`.
fn millis(ns: u64) -> f64 {
    t3dd_base::noise::real(ns) / t3dd_base::noise::real(NS_PER_MS)
}

/// The handle of `id`, as the commands write it: `pipeline:12v3`.
fn handle_text(id: PipelineId) -> String {
    format!("pipeline:{id}")
}

/// A page of `gpu.pipeline.list` on `device`.
pub(crate) fn pipeline_page(device: &GpuDevice, args: &PipelineListArgs) -> PipelineListResult {
    let limit = match args.limit {
        0 => device.list_limit(),
        asked => asked,
    };
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let from = t3dd_base::saturated_u32_of(args.cursor);
    let kept = args.state;
    let (listed, next) = device.pipelines.shared.table.listed(from, limit, |state| {
        kept.is_none_or(|kept| kept == PipelineStateName::of(state))
    });
    let mut pipelines = Vec::with_capacity(listed.len());
    for (id, state, entry) in listed {
        let name = PipelineStateName::of(state);
        pipelines.push(PipelineLine {
            handle: handle_text(id),
            name: entry.name.text().to_owned(),
            sort: entry.sort.as_str().to_owned(),
            state: name.name().to_owned(),
            error: match state {
                PipelineState::Failed { error } => error.code().as_str().to_owned(),
                _ => String::new(),
            },
            creation_ms: entry.took.map(|took| millis(took.0)),
            bytes: entry.bytes,
            after_load: entry.after_load,
            account: u32::from(entry.account.raw()),
        });
    }
    PipelineListResult {
        pipelines,
        next_cursor: next.map_or(0, u64::from),
    }
}

/// What `gpu.pipeline.status` answers on `device`.
pub(crate) fn pipeline_status_of(device: &GpuDevice) -> PipelineStatusResult {
    let counts = device.pipeline_counts();
    let cache = device.pipeline_cache_load();
    PipelineStatusResult {
        asked: counts.asked,
        ready: counts.ready,
        pending: counts.pending,
        failed: counts.failed,
        created_after_load: counts.after_load,
        released: counts.released,
        retiring: counts.retiring,
        cache: cache.as_str().to_owned(),
        cache_bytes: match cache {
            CacheLoad::Loaded { bytes } => bytes,
            _ => 0,
        },
        pieces: device.carries_pipeline_pieces(),
    }
}

/// What the service point of the module does for the pipelines: says
/// `gpu.pipeline.created_after_load` when the count of the pipelines asked after the end of the
/// loading moved since it last said it.
pub(crate) struct PipelineService {
    created_after_load: TopicEmitter,
    /// The count said last.
    said: u64,
}

impl PipelineService {
    /// Its emitter, opened by the preparation.
    ///
    /// # Errors
    ///
    /// The refusal of the emitter, as it is.
    pub(crate) fn new(context: &PrepareContext<'_>) -> Result<Self, EngineError> {
        Ok(Self {
            created_after_load: context.emitter(CREATED_AFTER_LOAD.name)?,
            said: 0,
        })
    }

    /// Says the count of the pipelines asked after the loading when it moved: once per service
    /// point at most.
    pub(crate) fn serve(&mut self, device: &GpuDevice) {
        let counts = device.pipeline_counts();
        if self.said != counts.after_load {
            self.said = counts.after_load;
            let mut words = [0; EVENT_PAYLOAD_WORDS];
            words[0] = counts.after_load;
            words[1] = counts.asked;
            self.created_after_load.emit(words);
        }
    }
}

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{CommandError, NoArgs, ObserveCtx};

    use super::{
        PipelineListArgs, PipelineListResult, PipelineStatusResult, pipeline_page,
        pipeline_status_of,
    };
    use crate::commands::memory::observe_device;

    /// The pipelines of the device, by pages: handle, name, sort, state, time of creation, memory.
    ///
    /// Each pipeline in the order of its slot, of one `state` when given: its handle, its name, its
    /// sort (`render`, `mesh`, `compute`, `tile`), its state (`pending`, `ready`, `failed`, with
    /// the code of its failure), how long its creation took on its worker, whether it was asked
    /// after the end of the loading, its account of memory, and the bytes its native object holds
    /// once made, absent where the API does not say it (Metal gives no size of a pipeline
    /// state). A page holds `limit` entries,
    /// `gpu.memory.list_limit` when 0; `next_cursor` starts the next page, 0 at the end. Read at
    /// the call, off the frame.
    #[command(
        name = "gpu.pipeline.list",
        when_module_off = answers_blocked,
        effect = observe,
        scope = global,
        idempotent,
        requires(gpu),
        example(args = "{}"),
        example(args = "{\"state\":\"failed\"}"),
    )]
    fn gpu_pipeline_list(
        args: &PipelineListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PipelineListResult, CommandError> {
        observe_device(ctx, |device| Ok(pipeline_page(device, args)))
    }

    /// The counters of the pipelines: asked, pending, failed, asked after the loading; the cache.
    ///
    /// The pipelines asked since the opening, made, whose creation runs, failed, and **asked after
    /// the end of the loading** (C-3: 0 in a game that prepared its pipelines); what reading the
    /// cache of the driver gave at the opening (read, absent, off, or why it was refused); and
    /// whether the device makes pipelines from pieces.
    #[command(
        name = "gpu.pipeline.status",
        when_module_off = answers_blocked,
        effect = observe,
        scope = global,
        idempotent,
        requires(gpu),
        example(args = "{}"),
    )]
    fn gpu_pipeline_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PipelineStatusResult, CommandError> {
        observe_device(ctx, |device| Ok(pipeline_status_of(device)))
    }

    /// A pipeline was asked after the end of the loading (C-3).
    ///
    /// Said at a service point of the module when the count of the pipelines asked after
    /// `mark_loading_done` moved since it was last said: a game that prepared its pipelines never
    /// says it. `gpu.pipeline.status` says the same count at any time.
    ///
    /// Its words: `{created_after_load, asked, 0, 0, 0, 0}`.
    #[event_topic(name = "gpu.pipeline.created_after_load")]
    pub(crate) type CreatedAfterLoad;
}

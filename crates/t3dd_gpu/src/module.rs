//! The module `gpu`: what makes the layer a feature a project chooses (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.3). It declares
//! its settings, its codes and the capability `gpu`; its preparation, off the frame, makes the
//! system on a realization of the binary, chooses an adapter and opens the device; its
//! installation places the state its commands read; its stop gives everything back.
//!
//! Not chosen, the crate of the module is not in the game. Chosen and switched off, it has
//! made nothing: no system, no device, no call to a backend, no thread. Running, nothing of it
//! is on the path of an image: its work is at its preparation and at the service it asks.

use core::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Arc;
use std::sync::mpsc::{RecvError, sync_channel};

use t3dd_base::{
    EngineError, ErrorMessage, HasErrorCode, HostProfile, MessageTemplate, ModuleName,
    MonotonicClock, NameKey,
};
use t3dd_collections::NameId;
use t3dd_journal::{JournalLevel, journal};
use t3dd_module::codes::PREPARE_INTERRUPTED;
use t3dd_module::{
    BackgroundDone, FactOutbox, HeldResource, LoadingPhase, LoadingWatch, ModuleDeclarations,
    ModuleDefinition, ModuleOpener, PrepareContext, PreparedModule, RunningModule, ServiceContext,
    StartOutput, StopContext,
};
use t3dd_settings::fact_names::{GPU_ADAPTER_COUNT, HOST_PROFILE, OS_VERSION, USER_CACHE_DIR};
use t3dd_settings::{DeclaredKey, FactSet, FactValue, FieldBits, SettingSetDecl, SettingSetValue};
use t3dd_tasks::{DedicatedContext, DedicatedSpec, TaskError};

use crate::backend::{BackendOptions, DeviceOptions, Realization};
use crate::commands;
use crate::commands::pipeline::PipelineService;
use crate::commands::status::{GPU_RESOURCES, GpuState, OpenedBy, STATE_RESOURCE};
use crate::device::GpuDevice;
use crate::facts;
use crate::memory::serve::ObjectService;
use crate::model::error::{GpuError, codes};
use crate::model::handles::AdapterId;
use crate::model::identity::{AdapterKind, FloorVerdict, OsVersion};
use crate::model::path::{BlockReason, Technique};
use crate::settings::base::{
    BackendChoice, GpuAdapterSettings, GpuIndirectSettings, GpuMeshSettings, GpuMetalSettings,
    GpuPathSettings, GpuQueueSettings, GpuRaysSettings, GpuSettings, GpuTileSettings,
    GpuVulkanSettings, HeadlessChoice, PATH_FORCE_KEYS, PathSettingValues, path_force_keys,
};
use crate::settings::memory::{
    GpuBindSettings, GpuFlightSettings, GpuHandleSettings, GpuHeapSettings, GpuMemorySettings,
    GpuRetireSettings, GpuTableSettings, GpuUploadSettings, ObjectOptions, carry_memory_setting,
};
use crate::settings::metal::GpuMetalTimesSettings;
use crate::settings::pipeline::{
    GpuPipelineCacheSettings, GpuPipelineSettings, PipelineOptions, carry_pipeline_setting,
};
use crate::settings::surface::{GpuSurfaceSettings, SurfaceOptions, carry_surface_setting};
use crate::settings::tape::{
    GpuEncodeSettings, GpuKeptSettings, GpuPoolSettings, GpuPushSettings, GpuTapeSettings,
    TapeOptions, carry_tape_setting, check_reservoir,
};
use crate::settings::timing::{GpuTimingSettings, carry_timing_setting};
use crate::settings::validate::{GpuValidateSettings, carry_validate_setting};
use crate::settings::watch::{
    GpuDeviceSettings, GpuEpochSettings, GpuReadSettings, GpuReadbackSettings, GpuWaitSettings,
    GpuWatchSettings, WatchOptions, carry_watch_setting,
};
use crate::system::{AdapterChoice, GpuSystem};

/// Fixed (format): the name a project takes the module under, as its manifest writes it
/// (`[package.metadata.t3dd.module]` of `t3dd_gpu_module`).
pub const MODULE_NAME: ModuleName = ModuleName("gpu");
/// Fixed (format): the journal channel of the module: another name than `MODULE_NAME`, a channel
/// of the journal, that happens to be the same word; one may change without the other.
pub const GPU_CHANNEL: &str = "gpu";

// The settings, under this module, name it as the provider of its facts without seeing this
// declaration: the two names held equal (`001-socle-du-moteur-et-reglages/241-reglages-decision-061-zero-doublon-tout-verifier-sans-exception.md`).
t3dd_base::named_below! {
    MODULE_NAME.0 => t3dd_settings::fact_providers::GPU,
}
/// Setting default (journal.level.gpu): what the module says of its devices and of its
/// refusals, read in development; a shipped game keeps its warnings only, the default of the
/// host being the quieter there (the rule of `journal_level_keys` of the facade).
pub const GPU_CHANNEL_LEVEL: JournalLevel = JournalLevel::Info;
/// Fixed (format): the capability of the host the module gives while a device is open.
const HOST_CAPABILITY: &str = "gpu";
/// Fixed (format): what a module blocked misses: an adapter it can open.
const ADAPTER_CAPABILITY: &str = "gpu.adapter";

/// The sets of settings of the module, in the order they are declared.
const SETTING_SETS: &[&SettingSetDecl] = &[
    GpuSettings::DECL,
    GpuAdapterSettings::DECL,
    GpuMetalSettings::DECL,
    GpuVulkanSettings::DECL,
    GpuQueueSettings::DECL,
    GpuTileSettings::DECL,
    GpuMeshSettings::DECL,
    GpuRaysSettings::DECL,
    GpuIndirectSettings::DECL,
    GpuPathSettings::DECL,
    GpuFlightSettings::DECL,
    GpuTableSettings::DECL,
    GpuHeapSettings::DECL,
    GpuUploadSettings::DECL,
    GpuRetireSettings::DECL,
    GpuBindSettings::DECL,
    GpuMemorySettings::DECL,
    GpuHandleSettings::DECL,
    GpuTapeSettings::DECL,
    GpuEncodeSettings::DECL,
    GpuKeptSettings::DECL,
    GpuPushSettings::DECL,
    GpuPoolSettings::DECL,
    GpuReadbackSettings::DECL,
    GpuWatchSettings::DECL,
    GpuDeviceSettings::DECL,
    GpuEpochSettings::DECL,
    GpuWaitSettings::DECL,
    GpuReadSettings::DECL,
    GpuSurfaceSettings::DECL,
    GpuTimingSettings::DECL,
    GpuMetalTimesSettings::DECL,
    GpuPipelineSettings::DECL,
    GpuPipelineCacheSettings::DECL,
    GpuValidateSettings::DECL,
];

/// Fixed (format): the name of the thread that opens a device (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`).
const OPEN_THREAD: &str = "t3dd-gpu-open";

/// The module `gpu`: the realizations the binary holds for its platform, and the reference
/// backend when the build takes it. Its crate of module writes the one value
/// (`t3dd_gpu_module::MODULE`).
#[derive(Debug)]
pub struct GpuModule {
    platform: &'static [Realization],
    reference: Option<Realization>,
    /// For the tests only: a preparation that says itself blocked asks its service at once, as
    /// the thread that watches the adapters does when one comes.
    #[cfg(test)]
    asks_service_when_blocked: bool,
}

impl GpuModule {
    /// The module over `platform`, the realizations of the platform in the order `auto` tries
    /// them, and `reference`, the reference backend when the build takes it.
    pub const fn new(platform: &'static [Realization], reference: Option<Realization>) -> Self {
        Self {
            platform,
            reference,
            #[cfg(test)]
            asks_service_when_blocked: false,
        }
    }

    /// The realizations `asked` names, in the order they are tried: those of the platform for
    /// `auto`, else the one of that value.
    fn tried(&self, asked: BackendChoice) -> Result<Vec<Realization>, EngineError> {
        let tried: Vec<Realization> = match asked {
            BackendChoice::Auto => self.platform.to_vec(),
            asked => self
                .platform
                .iter()
                .chain(&self.reference)
                .filter(|realization| realization.backend == asked)
                .copied()
                .collect(),
        };
        if tried.is_empty() {
            return Err(self.absent(asked));
        }
        Ok(tried)
    }

    /// The names of the realizations the binary holds, those of the platform first.
    fn held(&self) -> Vec<&'static str> {
        self.platform
            .iter()
            .chain(&self.reference)
            .map(|realization| realization.backend.as_str())
            .collect()
    }

    /// The refusal of `asked`, absent from this binary: it lists those the binary holds, and
    /// advises from them, never what just failed.
    fn absent(&self, asked: BackendChoice) -> EngineError {
        let error = GpuError::BackendAbsent {
            asked: asked.as_str(),
        };
        let held = self.held();
        let advice = self.absent_advice(asked, &held);
        let held = if held.is_empty() {
            NONE_HELD.to_owned()
        } else {
            held.join(HELD_SEPARATOR)
        };
        EngineError::built(
            error.code(),
            &REFUSAL,
            format!("{}; this binary holds: {held}; {advice}", error.text()),
            Vec::new(),
        )
    }

    /// What the refusal of `asked` advises: the realizations the binary holds (`held`), `auto`
    /// first only when a named value was asked and the binary holds a realization of its
    /// platform; else, or besides, a binary that holds what was asked.
    fn absent_advice(&self, asked: BackendChoice, held: &[&'static str]) -> String {
        let wanted = match asked {
            BackendChoice::Auto => PLATFORM_REALIZATION,
            asked => asked.as_str(),
        };
        let auto = (asked != BackendChoice::Auto && !self.platform.is_empty())
            .then_some(BackendChoice::Auto.as_str());
        let options: Vec<&str> = auto.into_iter().chain(held.iter().copied()).collect();
        if options.is_empty() {
            format!("choose a binary that holds {wanted}")
        } else {
            format!(
                "choose {setting} = {}, or a binary that holds {wanted}",
                options.join(OPTION_SEPARATOR),
                setting = crate::GpuSettings::BACKEND_NAME
            )
        }
    }

    /// What the opening of the device of `values` needs, read on the thread of the preparation:
    /// the realizations tried, the options of the device, the choice of adapter. A refusal of
    /// these is given here, before any thread opens.
    fn order(&self, values: &Values, os_version: Option<OsVersion>) -> Result<OpenOrder, Unopened> {
        let tried = self
            .tried(values.backend.backend)
            .map_err(Unopened::Failed)?;
        let options = values.device_options().map_err(failed)?;
        // The registry refuses any text outside the pattern first; every text of it reads.
        let choice = AdapterChoice::parse(&values.adapter.choice).unwrap_or(AdapterChoice::Auto);
        Ok(OpenOrder {
            tried,
            options,
            choice,
            allow_software: values.adapter.allow_software,
            clock: values.clock,
            os_version,
        })
    }

    /// Opens the device `order` asks on the first realization it tries that lists an adapter
    /// it may open, with what an earlier preparation of this life kept. When none does, the
    /// module is blocked by what every realization tried saw, those that listed nothing
    /// counting none and said in the journal. The system takes the clock of the engine the
    /// order carries, which its device gives its surfaces. On the thread that opens the device
    /// (`open_on_its_thread`).
    fn open(order: OpenOrder, mut kept: Kept) -> Result<Opened, Unopened> {
        let OpenOrder {
            tried,
            options,
            choice,
            allow_software,
            clock,
            os_version,
        } = order;
        // What the realizations tried saw, added up.
        let (mut listed, mut below_floor, mut software_refused) = (0_u32, 0_u32, 0_u32);
        for realization in tried {
            let made = match kept.take(realization.backend) {
                Some(mut system) => system.reread_adapters().map(|_| system),
                None => (realization.make)(&BackendOptions::default())
                    .and_then(|backend| GpuSystem::new(backend, os_version)),
            };
            let mut system = match made {
                Ok(mut system) => {
                    if let Some(clock) = clock {
                        system.set_clock(clock);
                    }
                    system
                }
                Err(error) => {
                    say_lists_none(realization.backend, &error.to_string());
                    continue;
                }
            };
            match choose(&system, choice, allow_software) {
                Ok((adapter, fallback)) => {
                    let device = system.open(adapter, &options).map_err(failed)?;
                    if let Some((asked, code)) = fallback {
                        let asked = asked.to_string();
                        journal!(
                            warn,
                            GPU_CHANNEL,
                            t3dd_base::joined_text!(
                                crate::GpuAdapterSettings::CHOICE_NAME,
                                " {} names no adapter at the floor ({}): the rule of auto opened {}"
                            ),
                            asked,
                            code,
                            adapter.to_string()
                        );
                    }
                    return Ok(Opened {
                        device,
                        system,
                        by: OpenedBy {
                            realization: realization.backend.as_str(),
                            fallback,
                            os_version,
                        },
                    });
                }
                Err(GpuError::NoUsableAdapter {
                    listed: listed_here,
                    below_floor: below_here,
                    software_refused: refused_here,
                }) => {
                    listed = listed.saturating_add(listed_here);
                    below_floor = below_floor.saturating_add(below_here);
                    software_refused = software_refused.saturating_add(refused_here);
                    say_unchosen(realization.backend, &system, allow_software);
                    kept.put(realization.backend, system);
                }
                Err(error) => return Err(failed(error)),
            }
        }
        Err(Unopened::Blocked {
            reason: GpuError::NoUsableAdapter {
                listed,
                below_floor,
                software_refused,
            },
            kept,
        })
    }
}

/// Opens the device `order` asks, with what `kept` holds, on the dedicated thread
/// `t3dd-gpu-open` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`), opened by `opener` under the module and its life, and waits
/// for it, asleep in the system. The thread works for a person who waits (`DedicatedSpec::waited`,
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` of the scheduler): the scheduler gives it, at its birth, the highest of
/// `task.waited_class` and of the class of the calling thread, that one at `critical` at most;
/// the services of the system the opening calls serve it at that class whatever thread plays the
/// preparation, and a launch the conductor helps never opens lower than the conductor. Once its
/// answer is taken, the preparation waits for its place to be given back: the watcher, opened
/// next, never finds it still counted. A panic on that thread is given back here, as if the
/// opening had run on this one.
///
/// # Errors
///
/// What the opening gives; a refusal of the thread (`task.too_many_threads`,
/// `task.thread_spawn_failed`), as a refusal of the watcher; `task.stopping` when the thread
/// is asked to stop before it opens anything; `module.prepare_interrupted` when it gives no
/// answer.
fn open_on_its_thread(
    opener: &ModuleOpener,
    order: OpenOrder,
    kept: Kept,
) -> Result<Opened, Unopened> {
    // One place: the thread gives one answer, then ends.
    let (answer, answered) = sync_channel(1);
    let spec = DedicatedSpec {
        waited: true,
        ..DedicatedSpec::sleeping_service(OPEN_THREAD)
    };
    let thread = opener
        .spawn_dedicated(
            spec,
            Box::new(move |context: &DedicatedContext| {
                let opened = if context.should_stop() {
                    Ok(Err(Unopened::Failed(refusal(&TaskError::Stopping))))
                } else {
                    catch_unwind(AssertUnwindSafe(|| GpuModule::open(order, kept)))
                };
                // The preparation waits for this answer until it comes: it is always taken.
                drop(answer.send(opened));
            }),
        )
        .map_err(|error| Unopened::Failed(refusal(&error)))?;
    match answered.recv() {
        Ok(answer) => {
            // The answer came: the body returns at once, and the wait is short.
            thread.wait_end();
            match answer {
                Ok(opened) => opened,
                Err(panic) => resume_unwind(panic),
            }
        }
        // A body that runs always answers: only one dropped without running gives none — its
        // place already given back as it dropped —, and the preparation is then interrupted, as
        // by a panic.
        Err(RecvError) => Err(Unopened::Failed(EngineError::new(
            PREPARE_INTERRUPTED,
            t3dd_base::message!("the thread that opens the device ended without an answer"),
        ))),
    }
}

/// Says in the journal of the module that `realization` lists no adapter, and why: `reason`.
/// Off the frame, as a preparation skips it or blocks.
fn say_lists_none(realization: BackendChoice, reason: &str) {
    journal!(
        warn,
        GPU_CHANNEL,
        "the realization {} lists no adapter: {}",
        realization.as_str(),
        reason
    );
}

/// Fixed (format): why a realization whose backend was made lists no adapter.
const NONE_LISTED: &str = "the system lists none";

/// Says in the journal of the module why `realization` took none of the adapters of `system`:
/// none listed, that the system lists none; else, for each it refused, at its rank as
/// `gpu.adapter.choice` writes it, what it misses under the floor, or that it runs on the
/// processor and `allow_software` refuses it, from the verdict `gpu.adapter.list` shows
/// (`say_refused_adapter`). Off the frame, as a preparation blocks.
fn say_unchosen(realization: BackendChoice, system: &GpuSystem, allow_software: bool) {
    if system.adapters().is_empty() {
        say_lists_none(realization, NONE_LISTED);
        return;
    }
    let realization = realization.as_str();
    for (rank, adapter) in system.adapters().iter().enumerate() {
        let why = match adapter.floor {
            FloorVerdict::Below { missing, reason } => RefusedWhy::Below { missing, reason },
            FloorVerdict::Meets if adapter.kind == AdapterKind::Software && !allow_software => {
                RefusedWhy::Software
            }
            FloorVerdict::Meets => continue,
        };
        say_refused_adapter(realization, rank, adapter.name, why);
    }
}

/// Why a realization refused an adapter, as `say_refused_adapter` says it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RefusedWhy<'a> {
    /// Under the floor: what it misses (a dotted path, `gpu.family.apple7`), and why in words.
    Below {
        /// What it misses.
        missing: &'a str,
        /// Why, in words.
        reason: &'a str,
    },
    /// It runs on the processor, and `gpu.adapter.allow_software` refuses it.
    Software,
}

/// Says in the journal of the module, channel `gpu`, that `realization` did not take its
/// adapter at `rank` (as `gpu.adapter.choice` writes it), named `name`, and why: two records,
/// the verdict first, whole, without the name; then the name, in its own record, after the
/// realization and the rank that tie it to its verdict. The name is interned: it takes one
/// place of its record and the reader writes it whole, however long; a verdict is never cut.
/// The one place that orders them. No allocation; off the frame, as a preparation blocks.
pub fn say_refused_adapter(realization: &str, rank: usize, name: NameId, why: RefusedWhy<'_>) {
    match why {
        RefusedWhy::Below { missing, reason } => journal!(
            warn,
            GPU_CHANNEL,
            "the realization {} did not take the adapter rank:{}: it misses {} ({})",
            realization,
            rank,
            missing,
            reason
        ),
        RefusedWhy::Software => journal!(
            warn,
            GPU_CHANNEL,
            t3dd_base::joined_text!(
                "the realization {} did not take the adapter rank:{}: it runs on the processor, and ",
                crate::GpuAdapterSettings::ALLOW_SOFTWARE_NAME,
                " refuses it"
            ),
            realization,
            rank
        ),
    }
    journal!(
        warn,
        GPU_CHANNEL,
        "the realization {} names the adapter rank:{} {}",
        realization,
        rank,
        name
    );
}

/// Fixed (format): what the refusal of a realization absent says when the binary holds none.
const NONE_HELD: &str = "none";
/// Fixed (format): what joins the realizations the binary holds, in that refusal.
const HELD_SEPARATOR: &str = ", ";
/// Fixed (format): what joins the values of `gpu.backend` that refusal advises.
const OPTION_SEPARATOR: &str = " or ";
/// Fixed (format): what `auto` asks of a binary, as that refusal says it.
const PLATFORM_REALIZATION: &str = "the realization of its platform";

/// The template of a refusal of the layer told as an error of the engine: its text is the
/// refusal's.
static REFUSAL: MessageTemplate = MessageTemplate::checked("{refusal}", &["refusal"], None, None);

/// A refusal this module tells as an error of the engine: its code, and its text without the
/// code, written once by the error itself, never formatted and cut again.
trait RefusalText: HasErrorCode {
    /// Its text, without its code.
    fn text_of(&self) -> String;
}

impl RefusalText for GpuError {
    fn text_of(&self) -> String {
        self.text().to_string()
    }
}

/// The refusals of other layers this module tells: their text is their whole `Display`, which
/// writes no code.
macro_rules! text_without_code {
    ($($error:ty),+) => {$(
        impl RefusalText for $error {
            fn text_of(&self) -> String {
                self.to_string()
            }
        }
    )+};
}

text_without_code!(TaskError, t3dd_base::BaseError, t3dd_ecs::EcsError);

/// `error` as an error of the engine, its code kept.
fn refusal(error: &impl RefusalText) -> EngineError {
    EngineError::built(error.code(), &REFUSAL, error.text_of(), Vec::new())
}

/// The message of `error`.
fn refusal_message(error: &impl RefusalText) -> ErrorMessage {
    ErrorMessage::built(&REFUSAL, error.text_of(), Vec::new())
}

/// A refusal of the layer that fails the preparation.
fn failed(error: GpuError) -> Unopened {
    Unopened::Failed(refusal(&error))
}

/// `choice` on `system`: the adapter it names at the floor, or, for a rank or an identifier
/// that names none, the rule of `auto`, with the choice and the code of why.
fn choose(
    system: &GpuSystem,
    choice: AdapterChoice,
    allow_software: bool,
) -> Result<(AdapterId, Option<(AdapterChoice, t3dd_base::ErrorCode)>), GpuError> {
    match system.choose(choice, allow_software, None) {
        Ok(adapter) => Ok((adapter, None)),
        Err(error @ (GpuError::AdapterNotFound { .. } | GpuError::AdapterBelowFloor { .. })) => {
            let adapter = system.choose(AdapterChoice::Auto, allow_software, None)?;
            Ok((adapter, Some((choice, error.code()))))
        }
        Err(error) => Err(error),
    }
}

/// What a preparation did not open.
enum Unopened {
    /// It failed: the module stays off.
    Failed(EngineError),
    /// No adapter it may open: the module waits, blocked, keeping its systems.
    Blocked {
        /// Why.
        reason: GpuError,
        /// The systems made, for the next preparation of this life.
        kept: Kept,
    },
}

/// The systems a blocked preparation made, kept for the next one of the same life: it reads
/// their adapters again instead of making them anew.
#[derive(Default)]
struct Kept {
    systems: Vec<(BackendChoice, GpuSystem)>,
}

impl Kept {
    /// The system made on the realization `backend`, taken out.
    fn take(&mut self, backend: BackendChoice) -> Option<GpuSystem> {
        let at = self.systems.iter().position(|(made, _)| *made == backend)?;
        Some(self.systems.swap_remove(at).1)
    }

    /// Keeps `system`, made on `backend`.
    fn put(&mut self, backend: BackendChoice, system: GpuSystem) {
        self.systems.push((backend, system));
    }
}

/// What an opening of a device needs, read on the thread of the preparation and moved to the
/// thread that opens it.
struct OpenOrder {
    /// The realizations tried, in their order.
    tried: Vec<Realization>,
    /// How the device opens.
    options: DeviceOptions,
    /// The adapter `gpu.adapter.choice` names.
    choice: AdapterChoice,
    /// Whether an adapter of the processor may open (`gpu.adapter.allow_software`).
    allow_software: bool,
    /// The clock of the engine, which the system gives the surfaces of its device.
    clock: Option<MonotonicClock>,
    /// The version of the system the fact `os.version` gives.
    os_version: Option<OsVersion>,
}

/// A device open, on its system. The device drops before the system that made it.
struct Opened {
    device: GpuDevice,
    system: GpuSystem,
    by: OpenedBy,
}

/// The values of the settings of the module, as its preparation was given them: a set the host
/// did not give reads its declared default.
#[derive(Default)]
struct Values {
    backend: GpuSettings,
    adapter: GpuAdapterSettings,
    metal: GpuMetalSettings,
    vulkan: GpuVulkanSettings,
    queue: GpuQueueSettings,
    tile: GpuTileSettings,
    mesh: GpuMeshSettings,
    rays: GpuRaysSettings,
    indirect: GpuIndirectSettings,
    path: GpuPathSettings,
    objects: ObjectOptions,
    tapes: TapeOptions,
    watch: WatchOptions,
    surfaces: SurfaceOptions,
    pipelines: PipelineOptions,
    validate: GpuValidateSettings,
    /// The clock of the engine the preparation gives; none outside a preparation.
    clock: Option<MonotonicClock>,
}

impl Values {
    /// The values `context` gives.
    fn read(context: &PrepareContext<'_>) -> Self {
        Self {
            backend: context.settings_or_default(GpuSettings::DECL),
            adapter: context.settings_or_default(GpuAdapterSettings::DECL),
            metal: context.settings_or_default(GpuMetalSettings::DECL),
            vulkan: context.settings_or_default(GpuVulkanSettings::DECL),
            queue: context.settings_or_default(GpuQueueSettings::DECL),
            tile: context.settings_or_default(GpuTileSettings::DECL),
            mesh: context.settings_or_default(GpuMeshSettings::DECL),
            rays: context.settings_or_default(GpuRaysSettings::DECL),
            indirect: context.settings_or_default(GpuIndirectSettings::DECL),
            path: context.settings_or_default(GpuPathSettings::DECL),
            objects: ObjectOptions {
                flight: context.settings_or_default(GpuFlightSettings::DECL),
                table: context.settings_or_default(GpuTableSettings::DECL),
                heap: context.settings_or_default(GpuHeapSettings::DECL),
                upload: context.settings_or_default(GpuUploadSettings::DECL),
                retire: context.settings_or_default(GpuRetireSettings::DECL),
                bind: context.settings_or_default(GpuBindSettings::DECL),
                memory: context.settings_or_default(GpuMemorySettings::DECL),
                objects: context.settings_or_default(GpuHandleSettings::DECL),
            },
            tapes: TapeOptions {
                tape: context.settings_or_default(GpuTapeSettings::DECL),
                encode: context.settings_or_default(GpuEncodeSettings::DECL),
                kept: context.settings_or_default(GpuKeptSettings::DECL),
                pools: context.settings_or_default(GpuPoolSettings::DECL),
            },
            watch: WatchOptions {
                readback: context.settings_or_default(GpuReadbackSettings::DECL),
                watch: context.settings_or_default(GpuWatchSettings::DECL),
                device: context.settings_or_default(GpuDeviceSettings::DECL),
                wait: context.settings_or_default(GpuWaitSettings::DECL),
                read: context.settings_or_default(GpuReadSettings::DECL),
                epoch: context.settings_or_default(GpuEpochSettings::DECL),
            },
            surfaces: SurfaceOptions {
                surface: context.settings_or_default(GpuSurfaceSettings::DECL),
                timing: context.settings_or_default(GpuTimingSettings::DECL),
                metal: context.settings_or_default(GpuMetalTimesSettings::DECL),
            },
            pipelines: pipeline_options(
                context.settings_or_default(GpuPipelineSettings::DECL),
                context.settings_or_default(GpuPipelineCacheSettings::DECL),
                context.facts(),
            ),
            validate: context.settings_or_default(GpuValidateSettings::DECL),
            clock: Some(context.clock()),
        }
    }

    /// Whether the host opens no device: a host without a window, under `gpu.headless =
    /// none`.
    fn no_device(&self, facts: &FactSet) -> bool {
        let headless_host = match facts.get(HOST_PROFILE) {
            FactValue::Text(text) => HostProfile::parse(text) == Ok(HostProfile::Headless),
            _ => false,
        };
        headless_host && self.backend.headless == HeadlessChoice::None
    }

    /// How the device opens.
    fn device_options(&self) -> Result<DeviceOptions, GpuError> {
        let paths = PathSettingValues {
            queue: &self.queue,
            tile: self.tile.mode,
            mesh: self.mesh.mode,
            rays: self.rays.mode,
            indirect_max_level: self.indirect.max_level,
            force: &self.path.force,
        }
        .forces()
        .map_err(|capability| GpuError::PathBlocked {
            capability,
            reason: BlockReason::ForcedNotCarried.text(),
        })?;
        let options = DeviceOptions {
            paths,
            metal_api: self.metal.api,
            vulkan_binding: self.vulkan.binding,
            runtime: None,
            objects: self.objects.clone(),
            tapes: self.tapes.clone(),
            watch: self.watch.clone(),
            surfaces: self.surfaces.clone(),
            pipelines: self.pipelines.clone(),
            validate: self.validate.clone(),
        };
        // The places of the reserves checked before any opening: refused here by the name of
        // the setting to change, as every opening refuses them again.
        options.image_case_bound()?;
        Ok(options)
    }
}

/// What a device reads of its pipelines: the settings, and the folder of the cache of its driver
/// under the folder of cache of the person the fact `os.user_cache_dir` gives, for this program.
fn pipeline_options(
    pipeline: GpuPipelineSettings,
    cache: GpuPipelineCacheSettings,
    facts: &FactSet,
) -> PipelineOptions {
    let user_cache = match facts.get(USER_CACHE_DIR) {
        FactValue::Text(text) if !text.is_empty() => Some(std::path::PathBuf::from(&**text)),
        _ => None,
    };
    let cache_folder = cache.folder_under(user_cache, program_name);
    PipelineOptions {
        pipeline,
        cache,
        cache_folder,
    }
}

/// The name of the program running, its folder of cache under the rule: read only when the rule
/// needs it; the name of the module when the system does not give it.
fn program_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|path| Some(path.file_stem()?.to_string_lossy().into_owned()))
        .unwrap_or_else(|| crate::MODULE_NAME.0.to_owned())
}

/// The version of the system the fact `os.version` gives; said in the journal when absent or
/// unreadable, the key of the pipeline cache losing it.
fn os_version(facts: &FactSet) -> Option<OsVersion> {
    let read = match facts.get(OS_VERSION) {
        FactValue::Text(text) => OsVersion::parse(text),
        _ => None,
    };
    if read.is_none() {
        journal!(
            warn,
            GPU_CHANNEL,
            t3dd_base::joined_text!(
                "the fact ",
                OS_VERSION,
                " is absent or unreadable: the identities of the adapters, the key of the pipeline cache, hold no version of the system"
            )
        );
    }
    read
}

impl ModuleDefinition for GpuModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        for set in SETTING_SETS {
            declared.settings(set);
        }
        let keys = path_force_keys()
            .map(|technique: Technique| {
                NameKey::new(technique.name())
                    .map(DeclaredKey::plain)
                    .map_err(|error| refusal(&error))
            })
            .collect::<Result<Vec<_>, _>>()?;
        declared.setting_keys(PATH_FORCE_KEYS, keys);
        declared.error_codes(&codes::LIST);
        // The codes of the boundaries alone, which reach a person through a host that calls a
        // boundary itself (the editor's buttons of the system): in the table of the codes too.
        declared.error_codes(&codes::BRIDGE_CODES);
        declared.journal_channel(GPU_CHANNEL, t3dd_module::channel_level!(GPU_CHANNEL_LEVEL));
        declared.capability(HOST_CAPABILITY);
        declared.fact(facts::GPU_FACTS);
        declared.commands(&commands::SET);
        declared.commands(&commands::memory::SET);
        declared.commands(&commands::read::SET);
        declared.commands(&commands::surface::SET);
        declared.commands(&commands::pipeline::SET);
        declared.commands(&commands::validate::SET);
        declared.commands(&commands::timing::SET);
        declared.resources(&GPU_RESOURCES);
        declared.stop_wait(GpuDeviceSettings::CLOSE_WAIT_MS_NAME);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let values = Values::read(context);
        let os_version = os_version(context.facts());
        if values.no_device(context.facts()) {
            return Ok(Box::new(Prepared {
                live: None,
                state: GpuState::without_device(os_version),
            }));
        }
        // Before anything is made: the worst image past the memory allowed is refused, and a
        // reservoir brought under its ceiling is said.
        check_reservoir(
            context.facts(),
            &values.tapes,
            values.objects.flight.images_in_flight_capacity,
        )
        .map_err(|error| refusal(&error))?;
        let kept = context
            .take_kept()
            .and_then(|kept| kept.downcast::<Kept>().ok())
            .map(|kept| *kept)
            .unwrap_or_default();
        let opened = self
            .order(&values, os_version)
            .and_then(|order| open_on_its_thread(context.opener(), order, kept));
        match opened {
            Ok(mut opened) => {
                // What may fail is done on `Opened` whole: dropped, its device goes before its
                // system.
                let objects = ObjectService::new(context, &mut opened.device)?;
                let pipelines = PipelineService::new(context)?;
                opened.device.arm_pipeline_creation(context.opener());
                let opener = context.opener();
                opened
                    .device
                    .start_watch(0, |spec, index, body| {
                        opener.spawn_dedicated_indexed(spec, index, body)
                    })
                    .map_err(|error| refusal(&error))?;
                let allow_software = values.adapter.allow_software;
                let adapter_count = facts::publish_device(
                    context.facts_out(),
                    &opened.system,
                    &opened.device,
                    allow_software,
                )?;
                // Declared after `opened`, the device drops before the system it still holds.
                let device = Arc::new(opened.device);
                let state = GpuState::open(
                    &opened.system,
                    &device,
                    opened.by,
                    context.opener().service_requester(),
                );
                let live = Live {
                    device: Some(device),
                    system: Some(opened.system),
                    facts: context.facts_out().clone(),
                    allow_software,
                    adapter_count,
                    objects,
                    pipelines,
                    // Registered to the wakes of the window of loading: its first closing wakes
                    // the module, which says the loading ended to its device (C-3).
                    loading: context.opener().loading_watch(),
                };
                Ok(Box::new(Prepared {
                    live: Some(live),
                    state,
                }))
            }
            Err(Unopened::Failed(error)) => Err(error),
            Err(Unopened::Blocked { reason, kept }) => {
                #[cfg(test)]
                if self.asks_service_when_blocked {
                    context.opener().request_service();
                }
                let kept: Box<dyn Any + Send> = Box::new(kept);
                Err(context.blocked(ADAPTER_CAPABILITY, refusal_message(&reason), Some(kept)))
            }
        }
    }
}

/// A device open, and what its service needs: the outbox of the facts and what the count of
/// the adapters was published as. The module alone owns the device, the state of its commands
/// holding only a weak reference; a tool or a job may hold it a while longer, a task of an
/// image only through the gate of the image, which the watcher closes and empties before it
/// lets the device go. On every end, the system follows the device: given back to it, it drops
/// after its realization, with the last reference to the device. Every end gives both to the
/// watcher (`close_on_watcher`): the stop takes them out; any other end (a panic, the host
/// dropped without a stop) by the drop of `Live`, so that the device never ends on a worker of
/// the image. Both are set from the preparation until one of these ends takes them.
struct Live {
    device: Option<Arc<GpuDevice>>,
    system: Option<GpuSystem>,
    facts: FactOutbox,
    allow_software: bool,
    adapter_count: u64,
    /// The service of the objects of the device.
    objects: ObjectService,
    /// The service of its pipelines.
    pipelines: PipelineService,
    /// What the module reads of the window of loading of the host (core decision 090, row 2 (e);
    /// gpu decision 067, row 11: see `follow_loading`).
    loading: LoadingWatch,
}

impl Drop for Live {
    fn drop(&mut self) {
        // Both are set or both taken: one deposit and one wake, no wait.
        if let (Some(device), Some(system)) = (self.device.take(), self.system.take()) {
            device.close_on_watcher(system);
        }
    }
}

impl Live {
    /// Reads the adapters again, as the reading `number` a command asked, and writes what it
    /// found in `state`; publishes the count again when it changed. Off the frame, at node S3.
    fn read_again(&mut self, state: &mut GpuState, number: u64) {
        let (Some(device), Some(system)) = (&self.device, &mut self.system) else {
            return;
        };
        let reading = system.reread_adapters();
        if let Err(error) = &reading {
            journal!(
                warn,
                GPU_CHANNEL,
                "the adapters could not be read again ({}): the former list is kept",
                error.code()
            );
        }
        state.read_again(system, device, number, reading);
        let count = facts::adapter_count(system, self.allow_software);
        if count != self.adapter_count {
            self.adapter_count = count;
            let published = self
                .facts
                .publish(GPU_ADAPTER_COUNT, FactValue::Unsigned(count));
            if let Err(error) = published {
                journal!(
                    warn,
                    GPU_CHANNEL,
                    t3dd_base::joined_text!(
                        "the fact ",
                        GPU_ADAPTER_COUNT,
                        " was not published: {}"
                    ),
                    error.code
                );
            }
        }
    }
}

/// Says the loading ended to `device` (C-3) once the first window of loading of the host closed,
/// as `loading` reads it: once, a second call changing nothing; one atomic load and the flag of
/// the device otherwise. The closing wakes the module, which watches the window: no other service
/// is needed. Design: gpu decision 067, row 11
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`); core decision 090
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
fn follow_loading(loading: &LoadingWatch, device: &GpuDevice) {
    if let LoadingPhase::Closed { epoch } = loading.phase()
        && epoch > 0
        && !device.loading_done()
    {
        device.mark_loading_done();
    }
}

/// The module prepared: its device, when the host opens one, and the state its commands read.
struct Prepared {
    live: Option<Live>,
    state: GpuState,
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        let Self { live, state } = *self;
        if let Some(device) = live.as_ref().and_then(|live| live.device.as_ref()) {
            device.take_image_requests(ctx.output);
        }
        ctx.world
            .insert_resource(state)
            .map_err(|error| refusal(&error))?;
        output.resource(HeldResource::of::<GpuState>(STATE_RESOURCE));
        if live.is_none() {
            output.withhold_capability(HOST_CAPABILITY);
        }
        Ok(Box::new(Running { live }))
    }
}

/// The module running: its device, when the host opens one.
struct Running {
    live: Option<Live>,
}

impl RunningModule for Running {
    t3dd_module::trims_nothing!();

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        values: &dyn SettingSetValue,
        _ctx: &mut ServiceContext<'_>,
    ) {
        if let Some(device) = self.live.as_ref().and_then(|live| live.device.as_ref()) {
            carry_memory_setting(device, values);
            carry_tape_setting(device, values);
            carry_watch_setting(device, values);
            carry_surface_setting(device, values);
            carry_pipeline_setting(device, values);
            carry_validate_setting(device, values);
            carry_timing_setting(device, values);
        }
    }

    fn background_done(&mut self, done: BackgroundDone, _ctx: &mut ServiceContext<'_>) {
        // Its works are the creations of pipelines and the writing of their cache: the end of one
        // may let the creations held by a writing go on. The end is let go first: a work that
        // creates gives its place back as it drops, before the works are posted again.
        drop(done);
        if let Some(device) = self.live.as_ref().and_then(|live| live.device.as_ref()) {
            device.resume_pipeline_creation();
        }
    }

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        let Some(live) = &mut self.live else {
            return;
        };
        let Some(device) = &live.device else {
            return;
        };
        // At the first service point whose context lends the board, when the installation's did
        // not: one load otherwise.
        device.take_image_requests(ctx.output);
        // The state, found once per service point: what the objects and the reading of the
        // adapters take, each marking it written only when it writes.
        let mut state = ctx.world.resource_mut::<GpuState>().ok();
        // Before the objects, whose service ends the service point and wakes the tools that
        // wait for it: they find the reservoir grown.
        device.serve_tapes();
        // The verifier turned on or off as `gpu.validate.tracking` asks: three loads otherwise.
        // Its state given back, a list refused while it was held waits behind: read again.
        if device.verify.serve() {
            device.reread_every_queue();
        }
        // Before the objects too: a tool that waits for the service point reads the times.
        device.serve_timing();
        live.objects.serve(device, state.as_mut());
        live.pipelines.serve(device);
        follow_loading(&live.loading, device);
        if let Some(state) = &mut state
            && let Some(number) = state.reread_due()
        {
            live.read_again(state, number);
        }
    }

    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        context.remove_resource(STATE_RESOURCE);
        // The device, its system given back, goes to its watcher, which closes it, waiting for
        // the work in flight at most `gpu.device.close_wait_ms`, unless another holds it a while
        // longer; its system drops after it, and the stop never waits.
        let Self { live } = *self;
        drop(live);
    }
}

#[cfg(test)]
pub(crate) mod tests;
// The tests of the gate of the image through the module (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`).
#[cfg(test)]
mod tests_gate;
// The tests of the window of loading through the module (core decision 090, row 5 (c)).
#[cfg(test)]
mod tests_loading;

//! The module `shader` (§3.1): a module a project chooses, which requires `gpu`. Switched on and
//! idle, it costs nothing per image: its point of service runs only when it asks it (a package
//! asked, a work of the background ended, a creation in flight).
//!
//! **Its state** lives in the world (`ShaderState`): the system, the table of the variants the
//! passes read, the settings as last applied. **The packages** are read and checked by a work of
//! the background (`ReadWork`), never at a point of service; their seal is verified and their
//! recipes declared when the work ends. **The table of the variants** is built again by another
//! work (`TableWork`) when what it is built from changed, and published at the end of that work:
//! the point of service only copies what it is built from.

use core::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::Arc;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, HasErrorCode as _, ModuleName, Nanos};
use t3dd_ecs::{Resource, ResourceSet};
use t3dd_gpu::GpuDevice;
use t3dd_module::{
    BackgroundContext, BackgroundDone, BackgroundEnd, BackgroundStep, BackgroundTicket,
    BackgroundWork, HeldResource, JobPriority, JobTraits, ModuleDeclarations, ModuleDefinition,
    ModuleOpener, PrepareContext, PreparedModule, RunningModule, ServiceContext, ServiceRequester,
    StartOutput, StopContext, TopicEmitter,
};
use t3dd_reflect::Reflect;
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue};
use t3dd_shader_package::{PACKAGE_EXTENSION, PackageBytes};

use crate::error::ShaderError;
use crate::settings::{HostRules, SETTING_SETS, ShaderSettings};
use crate::system::{PreparedPackage, ShaderSystem, prepare_package};
use crate::variants::{UnforeseenFallback, UnforeseenQueue, VariantTable, VariantTableBuilder};

/// Fixed (format): the name a project takes the module under, its domain of commands.
pub const MODULE_NAME: ModuleName = ModuleName("shader");

/// Fixed (format): the account of the memory of the pipelines the module asks.
const ACCOUNT: &str = "shader.pipelines";

/// The state of the module in the world.
#[derive(Reflect, Resource)]
#[reflect(name = "shader.state")]
pub struct ShaderState {
    /// The system: packages, recipes, pipelines, owners, gate.
    #[reflect(skip)]
    pub system: ShaderSystem,
    /// The table of the variants the passes read, as last published.
    #[reflect(skip)]
    pub table: VariantTable,
    /// The settings, as last applied.
    #[reflect(skip)]
    pub settings: ShaderSettings,
    /// What the rules of the settings read of the host.
    #[reflect(skip)]
    rules: HostRules,
    /// The packages asked and not yet posted to a work of the background.
    #[reflect(skip)]
    asked: Vec<PathBuf>,
    /// How a command asks the point of service.
    #[reflect(skip)]
    service: ServiceRequester,
}

impl core::fmt::Debug for ShaderState {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ShaderState")
            .field("asked", &self.asked)
            .finish_non_exhaustive()
    }
}

impl ShaderState {
    /// Asks the reading of the package of `path`: posted to a work of the background at the next
    /// point of service; its end is said by `shader.package_loaded` or `shader.package_refused`.
    pub fn ask_load(&mut self, path: PathBuf) {
        self.asked.push(path);
        self.service.request();
    }

    /// Asks a point of service: a command that changed what the module serves.
    pub fn ask_service(&self) {
        self.service.request();
    }
}

/// The name of the state, as the installation registers it.
const STATE_RESOURCE: &str = <ShaderState as Resource>::DECL.desc.stable_name;

/// The resources of the module, for the registry of the types of its world.
pub(crate) static SHADER_RESOURCES: ResourceSet = ResourceSet {
    module: "shader",
    resources: &[ShaderState::DECL],
    events: &[],
};

/// The module `shader`, which the generated list of a game names.
pub static MODULE: ShaderModule = ShaderModule;

/// The module `shader`.
#[derive(Debug)]
pub struct ShaderModule;

/// The shared structures compiled in the game: none yet. The generated declarations of the
/// structures (`shader-build-L1`) fill this list; until then every layout of a package is taken.
static COMPILED_LAYOUTS: &[(&str, t3dd_collections::ContentHash)] = &[];

impl ModuleDefinition for ShaderModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        for set in SETTING_SETS {
            declared.settings(set);
        }
        declared.error_codes(&crate::codes::LIST);
        declared.error_codes(&t3dd_shader_package::codes::LIST);
        declared.resources(&SHADER_RESOURCES);
        declared.commands(&crate::commands::SET);
        let _ = declared.memory_account(ACCOUNT)?;
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let settings = ShaderSettings::read(context);
        let rules = HostRules::of(context.facts());
        let account = t3dd_alloc::declare_account(ACCOUNT).map_err(|error| {
            EngineError::new(
                error.code(),
                t3dd_base::message!("the module shader has no account of memory left"),
            )
        })?;
        let slots = NonZeroUsize::new(
            usize::try_from(settings.unforeseen.queue_slots).unwrap_or(usize::MAX),
        )
        .unwrap_or(NonZeroUsize::MIN);
        let unforeseen = UnforeseenQueue::new(slots);
        let config = settings.config(rules);
        let table = VariantTableBuilder::new().build(config.fallback, &unforeseen);
        let system = ShaderSystem::new(config, COMPILED_LAYOUTS, account, unforeseen);
        let mut asked = Vec::new();
        if let Some(dir) = &settings.package.dir {
            asked.push(PathBuf::from(dir));
        }
        Ok(Box::new(Prepared {
            state: ShaderState {
                system,
                table,
                settings,
                rules,
                asked,
                service: context.opener().service_requester(),
            },
            opener: context.opener().clone(),
            emitters: Emitters {
                loaded: context.emitter(crate::commands::PACKAGE_LOADED.name)?,
                refused: context.emitter(crate::commands::PACKAGE_REFUSED.name)?,
                unforeseen: context.emitter(crate::commands::UNFORESEEN.name)?,
                ready: context.emitter(crate::commands::PIPELINE_READY.name)?,
            },
        }))
    }
}

/// The module prepared: its state, placed in the world at its installation.
struct Prepared {
    state: ShaderState,
    opener: ModuleOpener,
    emitters: Emitters,
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        let opening = !self.state.asked.is_empty();
        ctx.world.insert_resource(self.state).map_err(|error| {
            EngineError::new(
                error.code(),
                t3dd_base::message!("the module shader could not place its state"),
            )
        })?;
        output.resource(HeldResource::of::<ShaderState>(STATE_RESOURCE));
        if opening {
            self.opener.request_service();
        }
        Ok(Box::new(Running {
            opener: self.opener,
            emitters: self.emitters,
            reads: Vec::new(),
            table: None,
            table_again: false,
            opening,
            due: None,
        }))
    }
}

/// The emitters of the events of the module.
struct Emitters {
    loaded: TopicEmitter,
    refused: TopicEmitter,
    unforeseen: TopicEmitter,
    ready: TopicEmitter,
}

/// The module running.
struct Running {
    /// Held for the life of the module: its works are posted through it.
    opener: ModuleOpener,
    emitters: Emitters,
    /// The readings of packages in flight.
    reads: Vec<BackgroundTicket>,
    /// The building of the table in flight.
    table: Option<BackgroundTicket>,
    /// The table must be built again once the building in flight ends.
    table_again: bool,
    /// The packages of the opening are being read: the loading ends with them and the gate.
    opening: bool,
    /// When the module wants to be served again: a creation in flight is read then.
    due: Option<u64>,
}

/// Fixed (format): the period at which the ends of the creations in flight are read, while one
/// is. The layer wakes no module at the end of a creation yet (amendment 3); a hundredth of a
/// second keeps the gate within an image of its end at 60 Hz without serving the module more.
const IN_FLIGHT_PERIOD_NS: u64 = 10_000_000;

/// The traits of the works of the module: a reading of a file blocks, a building does not.
const fn traits(blocking: bool) -> JobTraits {
    JobTraits {
        priority: JobPriority::Background,
        blocking,
        indivisible: true,
        preparation: false,
    }
}

impl Running {
    /// The device of the module `gpu`, while it lives.
    fn device(ctx: &ServiceContext<'_>) -> Option<Arc<GpuDevice>> {
        t3dd_gpu::module_device(ctx.world)?.upgrade()
    }

    /// Posts the building of the table when what it is built from changed: one at a time, the
    /// next asked at the end of the one in flight.
    fn build_table(&mut self, state: &mut ShaderState) {
        if self.table.is_some() {
            self.table_again = true;
            return;
        }
        let (builder, fallback) = state.system.table_builder();
        let work = TableWork {
            builder: Some(builder),
            fallback,
            queue: Arc::clone(state.system.unforeseen_queue()),
            built: None,
        };
        self.table = self
            .opener
            .spawn_background(Box::new(work), traits(false))
            .ok();
    }

    /// Takes the end of a reading: each package prepared loaded, each refusal said.
    fn read_ended(&self, work: ReadWork, device: Option<&GpuDevice>, state: &mut ShaderState) {
        for (_, prepared) in work.read {
            let loaded = match (prepared, device) {
                (Ok(prepared), Some(device)) => state.system.load_package(device, prepared),
                (Ok(_), None) => {
                    state.system.count_refused();
                    Err(ShaderError::NoDevice)
                }
                (Err(error), _) => {
                    state.system.count_refused();
                    Err(error)
                }
            };
            match loaded {
                Ok(package) => {
                    let raw = package.raw();
                    let _ = self.emitters.loaded.emit([
                        u64::from(raw.index()),
                        u64::from(raw.generation().get()),
                        0,
                        0,
                        0,
                        0,
                    ]);
                }
                Err(error) => {
                    let rank = crate::codes::rank_of(error.code());
                    let _ = self.emitters.refused.emit([rank, 0, 0, 0, 0, 0]);
                }
            }
        }
        let _ = state.system.prepare_inventory();
    }
}

impl RunningModule for Running {
    /// The pipelines stay resident (Q-10): the layer destroys none yet, so nothing is given back.
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        values: &dyn SettingSetValue,
        ctx: &mut ServiceContext<'_>,
    ) {
        if let Ok(mut state) = ctx.world.resource_mut::<ShaderState>()
            && state.settings.write(values)
        {
            let config = state.settings.config(state.rules);
            // The clock of every output is real time until an output off line exists: a policy
            // `wait_offline` is refused and the one before kept, which `shader.status` says.
            let _ = state.system.configure(config, true);
            state.ask_service();
        }
    }

    /// The end of a work of the module, at the point of service: a reading's packages loaded, a
    /// table published. A cancelled or interrupted work is let go; a table asked meanwhile is
    /// built again.
    fn background_done(&mut self, done: BackgroundDone, ctx: &mut ServiceContext<'_>) {
        let _zone = t3dd_profiling::cpu_zone!("shader.background_done");
        let device = Self::device(ctx);
        let Ok(mut state) = ctx.world.resource_mut::<ShaderState>() else {
            return;
        };
        let work: Option<Box<dyn core::any::Any>> = match done.end {
            BackgroundEnd::Finished(work) => Some(work),
            BackgroundEnd::Cancelled(_) | BackgroundEnd::Interrupted => None,
        };
        if self.table == Some(done.ticket) {
            self.table = None;
            if let Some(Ok(built)) = work.map(|work| work.downcast::<TableWork>())
                && let Some(table) = built.built
            {
                state.table = table;
            }
            if core::mem::take(&mut self.table_again) {
                self.build_table(&mut state);
            }
        } else if let Some(rank) = self.reads.iter().position(|ticket| *ticket == done.ticket) {
            let _ = self.reads.swap_remove(rank);
            if let Some(Ok(read)) = work.map(|work| work.downcast::<ReadWork>()) {
                self.read_ended(*read, device.as_deref(), &mut state);
            }
            state.ask_service();
        }
    }

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        let _zone = t3dd_profiling::cpu_zone!("shader.serve");
        let Some(device) = Self::device(ctx) else {
            return;
        };
        let Ok(mut state) = ctx.world.resource_mut::<ShaderState>() else {
            return;
        };
        let layouts = state.system.layouts();
        let max_bytes = state.settings.package.max_bytes;
        for path in core::mem::take(&mut state.asked) {
            let work = ReadWork {
                path,
                layouts,
                max_bytes,
                read: Vec::new(),
            };
            match self.opener.spawn_background(Box::new(work), traits(true)) {
                Ok(ticket) => self.reads.push(ticket),
                Err(_) => {
                    state.system.count_refused();
                    let rank = crate::codes::rank_of(crate::codes::PACKAGE_REFUSED);
                    let _ = self.emitters.refused.emit([rank, 0, 0, 0, 0, 0]);
                }
            }
        }
        let ready_before = state.system.counts().ready;
        let (changed, drained) = state.system.serve(&device);
        let ready = state.system.counts().ready - ready_before;
        if ready > 0 {
            let _ = self.emitters.ready.emit([ready, 0, 0, 0, 0, 0]);
        }
        if drained.new_cases > 0 {
            let _ = self.emitters.unforeseen.emit([
                u64::from(drained.new_cases),
                u64::from(drained.not_captured),
                0,
                0,
                0,
                0,
            ]);
        }
        if changed {
            self.build_table(&mut state);
        }
        if self.opening && self.reads.is_empty() && state.system.load_gate().is_open() {
            self.opening = false;
            state.system.mark_loading_done();
        }
        let (_, in_flight) = state.system.waiting();
        self.due = (in_flight > 0).then_some(IN_FLIGHT_PERIOD_NS);
    }

    fn service_due(&self) -> Option<Nanos> {
        self.due.map(Nanos)
    }

    /// Its state taken out of the world and dropped; its works cancelled.
    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        for ticket in self.reads.iter().chain(self.table.iter()) {
            let _ = self.opener.cancel_background(*ticket);
        }
        context.remove_resource(STATE_RESOURCE);
    }
}

/// The reading of packages, in the background: a file, or every package of a folder, each read
/// whole once and checked once (`prepare_package`).
pub(crate) struct ReadWork {
    path: PathBuf,
    layouts: &'static [(&'static str, t3dd_collections::ContentHash)],
    /// The most bytes of a file read (`shader.package.max_bytes`).
    max_bytes: u64,
    pub(crate) read: Vec<(PathBuf, Result<PreparedPackage, ShaderError>)>,
}

impl ReadWork {
    /// Reads `self.path`: the packages of a folder in the order of their names, or the file.
    pub(crate) fn run(&mut self) {
        let files = match std::fs::read_dir(&self.path) {
            Ok(entries) => {
                let mut files: Vec<PathBuf> = entries
                    .filter_map(|entry| Some(entry.ok()?.path()))
                    .filter(|path| {
                        path.extension()
                            .is_some_and(|extension| extension == PACKAGE_EXTENSION)
                    })
                    .collect();
                files.sort();
                files
            }
            Err(_) => vec![self.path.clone()],
        };
        for file in files {
            let prepared = PackageBytes::read_file(&file, self.max_bytes)
                .map_err(ShaderError::from)
                .and_then(|bytes| prepare_package(&file.to_string_lossy(), bytes, self.layouts));
            self.read.push((file, prepared));
        }
    }
}

impl BackgroundWork for ReadWork {
    fn step(&mut self, _ctx: &BackgroundContext<'_>) -> BackgroundStep {
        let _zone = t3dd_profiling::cpu_zone!("shader.read_packages");
        self.run();
        BackgroundStep::Done
    }

    fn name(&self) -> &'static str {
        "shader.read_packages"
    }
}

/// The building of the table of the variants, in the background.
pub(crate) struct TableWork {
    builder: Option<VariantTableBuilder>,
    fallback: UnforeseenFallback,
    queue: Arc<UnforeseenQueue>,
    pub(crate) built: Option<VariantTable>,
}

impl TableWork {
    /// Builds the table.
    pub(crate) fn run(&mut self) {
        if let Some(builder) = self.builder.take() {
            self.built = Some(builder.build(self.fallback, &self.queue));
        }
    }
}

impl BackgroundWork for TableWork {
    fn step(&mut self, _ctx: &BackgroundContext<'_>) -> BackgroundStep {
        let _zone = t3dd_profiling::cpu_zone!("shader.build_table");
        self.run();
        BackgroundStep::Done
    }

    fn name(&self) -> &'static str {
        "shader.build_table"
    }
}

#[cfg(test)]
mod tests;

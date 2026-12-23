//! The module `shader` (§3.1): a module a project chooses, which requires `gpu`. Switched on and
//! idle, it costs nothing per image: its point of service runs only when it is asked (a package
//! asked, a work of the background ended, the end of a creation, a gate closed too long). **The
//! ends of the creations** wake it: the layer puts each in its ring and asks its point of service
//! (`GpuDevice::watch_pipeline_ends_for`, row 1 of
//! `010-carte-graphique/docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`), which reads only the
//! creations that ended, never the others; nothing is read by a period.
//!
//! **Its state** lives in the world (`ShaderState`): the system, the table of the variants the
//! passes read, the settings as last applied. **The packages** are read and checked by a work of
//! the background (`ReadWork`), one file at a time, never at a point of service: the memory a
//! reading holds is that of one package; their seal is verified and their recipes declared when
//! the work ends; a package longer than `shader.package.parallel_hash_bytes` is hashed in parts,
//! one work of the background each, then joined and checked by a last work (`HashWork`).
//! **The table of the variants** is built again by another work (`TableWork`) when
//! what it is built from changed, and published at the end of that work: the point of service
//! only copies what it is built from.

use core::num::NonZeroUsize;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, HasErrorCode as _, ModuleName, MonotonicClock, NS_PER_MS, Nanos};
use t3dd_ecs::{Resource, ResourceSet, RoomToFree};
use t3dd_gpu::{DeviceId, GpuDevice, OwnerKey, PipelineEnds, PipelineId};
use t3dd_journal::{JournalLevel, journal};
use t3dd_module::{
    BackgroundContext, BackgroundDone, BackgroundEnd, BackgroundStep, BackgroundTicket,
    BackgroundWork, HeldResource, JobPriority, JobTraits, ModuleDeclarations, ModuleDefinition,
    ModuleOpener, PrepareContext, PreparedModule, RunningModule, ServiceContext, ServiceRequester,
    StartOutput, StopContext, TopicEmitter, channel_level,
};
use t3dd_reflect::Reflect;
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue};
use t3dd_shader_package::{HashPart, HashedPart, PACKAGE_EXTENSION, PackageBytes, PackageError};

use crate::error::{READING_PART, SEAL_PART, SEAL_REMEDY, ShaderError};
use crate::known::Drained;
use crate::loading::ShaderLoading;
use crate::recipe::PackageId;
use crate::refusals::Refusals;
use crate::settings::{HostRules, SETTING_SETS, ShaderSettings};
use crate::system::{
    PreparedPackage, RereadPackage, ShaderSystem, prepare_package, reread_package,
};
use crate::variants::{UnforeseenFallback, UnforeseenQueue, VariantTable, VariantTableBuilder};

/// Fixed (format): the name a project takes the module under, its domain of commands.
pub const MODULE_NAME: ModuleName = ModuleName("shader");

/// Fixed (format): the account of the memory of the pipelines the module asks.
const ACCOUNT: &str = "shader.pipelines";

/// Fixed (structure): the parts a package is hashed in at least: one is hashed in one pass.
const LEAST_PARTS: usize = 2;

/// A reading lost or not posted: its package refused.
const LOST_READING: ShaderError = ShaderError::PackageRefused { part: READING_PART };

/// Setting default (journal.level.shader): what the module says of its packages, read in
/// development; a shipped game keeps its warnings, a package refused among them (the rule of the
/// levels of the facade).
pub const SHADER_CHANNEL_LEVEL: JournalLevel = JournalLevel::Info;

/// What a reading reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reading {
    /// A path asked: the packages of a folder, or the package of a file.
    Path,
    /// A file listed in a folder: its package, never a folder again (a link that loops back
    /// lists nothing more).
    File,
    /// The file of the loaded package whose bytes a creation needs again.
    Restore(PackageId),
}

/// One reading asked.
#[derive(Clone, Debug)]
struct Asked {
    path: PathBuf,
    reading: Reading,
}

impl Asked {
    /// The reading of the packages of `path`, to load.
    fn load(path: PathBuf) -> Self {
        Self {
            path,
            reading: Reading::Path,
        }
    }
}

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
    /// The table where nothing is prepared, given for a device the module does not serve: built
    /// once, and again when the settings change.
    #[reflect(skip)]
    idle_table: VariantTable,
    /// The settings, as last applied.
    #[reflect(skip)]
    pub(crate) settings: ShaderSettings,
    /// What the rules of the settings read of the host.
    #[reflect(skip)]
    rules: HostRules,
    /// The readings asked and not yet posted to a work of the background, in their order.
    #[reflect(skip)]
    asked: VecDeque<Asked>,
    /// How a command asks the point of service.
    #[reflect(skip)]
    service: ServiceRequester,
    /// The device of the module `gpu`, as the installation and the last point of service found it
    /// (`t3dd_gpu::module_devices`): its number, which a command names, and a weak reference the
    /// commands read the layer through at their answer, never a copy of its state.
    #[reflect(skip)]
    device: Option<(DeviceId, Weak<GpuDevice>)>,
    /// The packages unloaded by a command, said by `shader.package_unloaded` at the next point
    /// of service.
    #[reflect(skip)]
    unloaded: Vec<PackageId>,
    /// The modules asked each time a package is loaded, by the owner of their pipelines.
    #[reflect(skip)]
    package_followers: Vec<(OwnerKey, ServiceRequester)>,
    /// The packages refused that did not load since.
    #[reflect(skip)]
    pub(crate) refusals: Refusals,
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
    pub(crate) fn ask_load(&mut self, path: PathBuf) {
        self.asked.push_back(Asked::load(path));
        self.service.request();
    }

    /// Asks the service of `follower` each time a package is loaded, so that the module which owns
    /// the pipelines of `owner` asks again those no package gave. Given again, a new life takes the
    /// place of the one before; a life that ended is asked nothing. Off the image.
    pub fn follow_packages(&mut self, owner: OwnerKey, follower: ServiceRequester) {
        self.package_followers.retain(|(held, _)| *held != owner);
        self.package_followers.push((owner, follower));
    }

    /// The package refused last that did not load since: its path, why, and what to do. For who
    /// waits for a pipeline no package gave.
    pub fn last_refusal(&self) -> Option<(&Path, ShaderError, &'static str)> {
        let refusal = self.refusals.last()?;
        Some((&refusal.path, refusal.error, refusal.remedy()))
    }

    /// Asks every module that follows the packages: one was loaded.
    fn ask_package_followers(&self) {
        for (_, follower) in &self.package_followers {
            follower.request();
        }
    }

    /// Asks a point of service: a command that changed what the module serves.
    pub(crate) fn ask_service(&self) {
        self.service.request();
    }

    /// Unloads `package` (`ShaderSystem::unload_package`), its readings again asked and not
    /// posted let go with it.
    ///
    /// # Errors
    ///
    /// `shader.unknown_package`, `shader.package_in_use`.
    pub(crate) fn unload(&mut self, package: PackageId) -> Result<(), ShaderError> {
        let path = self.system.package_path(package).map(Path::to_path_buf);
        self.system.unload_package(package)?;
        if let Some(path) = path {
            self.refusals.unloaded(&path);
        }
        self.asked
            .retain(|asked| asked.reading != Reading::Restore(package));
        self.unloaded.push(package);
        self.service.request();
        Ok(())
    }

    /// The device of the module `gpu`, while it lives.
    pub(crate) fn device(&self) -> Option<Arc<GpuDevice>> {
        self.device.as_ref()?.1.upgrade()
    }

    /// The number of the device of the module `gpu`, read without reaching the device.
    pub(crate) fn device_id(&self) -> Option<DeviceId> {
        self.device.as_ref().map(|(id, _)| *id)
    }

    /// The table of the variants of `device`, as last published, which its passes read: for a
    /// device the module does not serve, a table where nothing is prepared, every lookup skipped.
    pub fn variant_table(&self, device: DeviceId) -> VariantTable {
        if self.system.serves(device) {
            self.table.clone()
        } else {
            self.idle_table.clone()
        }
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
        declared.journal_channel(crate::CHANNEL, channel_level!(SHADER_CHANNEL_LEVEL));
        let _ = declared.memory_account(ACCOUNT)?;
        // The lists of the pipelines of the compiled shapes, handed by the render graph through
        // the window of loading (core decision 090, row 5 (b):
        // `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
        declared.loading_depot_takes(t3dd_gpu::SHAPE_PIPELINES_DEPOT);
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
        let table = VariantTableBuilder::new().build(config.fallback, config.capture, &unforeseen);
        let mut system = ShaderSystem::new(config, account, unforeseen, context.clock());
        let service = context.opener().service_requester();
        let wake = service.clone();
        system.wake_with(Box::new(move || wake.request()));
        let mut asked = VecDeque::new();
        if let Some(dir) = &settings.package.dir {
            asked.push_back(Asked::load(PathBuf::from(dir)));
        }
        let pacing = Pacing::new(&settings);
        let opener = context.opener();
        let loading = ShaderLoading::new(
            opener.loading_hold()?,
            opener.loading_watch(),
            opener.loading_depot_intake(t3dd_gpu::SHAPE_PIPELINES_DEPOT)?,
        );
        Ok(Box::new(Prepared {
            loading,
            state: ShaderState {
                system,
                idle_table: table.clone(),
                table,
                settings,
                rules,
                asked,
                service,
                device: None,
                unloaded: Vec::new(),
                package_followers: Vec::new(),
                refusals: Refusals::default(),
            },
            opener: context.opener().clone(),
            clock: context.clock(),
            pacing,
            emitters: Emitters {
                loaded: context.emitter(crate::commands::PACKAGE_LOADED.name)?,
                refused: context.emitter(crate::commands::PACKAGE_REFUSED.name)?,
                unforeseen: context.emitter(crate::commands::UNFORESEEN.name)?,
                ready: context.emitter(crate::commands::PIPELINE_READY.name)?,
                late: context.emitter(crate::commands::GATE_LATE.name)?,
                unloaded: context.emitter(crate::commands::PACKAGE_UNLOADED.name)?,
                progress: context.emitter(crate::commands::PREPARE_PROGRESS.name)?,
                done: context.emitter(crate::commands::PREPARE_DONE.name)?,
                fallback_used: context.emitter(crate::commands::FALLBACK_USED.name)?,
                layout_mismatch: context.emitter(crate::commands::LAYOUT_MISMATCH.name)?,
            },
        }))
    }
}

/// The module prepared: its state, placed in the world at its installation.
struct Prepared {
    loading: ShaderLoading,
    state: ShaderState,
    opener: ModuleOpener,
    clock: MonotonicClock,
    pacing: Pacing<BackgroundTicket>,
    emitters: Emitters,
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        let mut state = self.state;
        // The device of the module `gpu` (installed first, as `shader` requires it), known from
        // the installation: a command names it before the first point of service.
        state.device = t3dd_gpu::module_devices(ctx.world).next();
        ctx.world.insert_resource(state).map_err(|error| {
            EngineError::new(
                error.code(),
                t3dd_base::message!("the module shader could not place its state"),
            )
        })?;
        output.resource(HeldResource::of::<ShaderState>(STATE_RESOURCE));
        // One first point of service: the packages of the opening posted, the ends of the
        // creations watched.
        self.opener.request_service();
        Ok(Box::new(Running {
            loading: self.loading,
            opener: self.opener,
            emitters: self.emitters,
            clock: self.clock,
            pacing: self.pacing,
            reading: Asked::load(PathBuf::new()),
            hashing: None,
            said: Said::default(),
            ends: None,
            ended: Vec::new(),
        }))
    }
}

/// The emitters of the events of the module.
struct Emitters {
    loaded: TopicEmitter,
    refused: TopicEmitter,
    unforeseen: TopicEmitter,
    ready: TopicEmitter,
    late: TopicEmitter,
    unloaded: TopicEmitter,
    progress: TopicEmitter,
    done: TopicEmitter,
    fallback_used: TopicEmitter,
    layout_mismatch: TopicEmitter,
}

impl Emitters {
    /// Says a package refused, by the code of `error`; a layout that differs is said by its own
    /// event too, with the ranks of its interface and its structure.
    fn refused(&self, error: &ShaderError) {
        let rank = crate::codes::rank_of(error.code());
        let _ = self.refused.emit([rank, 0, 0, 0, 0, 0]);
        if let ShaderError::LayoutMismatch {
            interface,
            structure,
        } = error
        {
            let _ = self.layout_mismatch.emit([
                u64::from(*interface),
                u64::from(*structure),
                0,
                0,
                0,
                0,
            ]);
        }
    }
}

/// What the module last said of the preparation and of the fallbacks: each event is said when
/// what it carries changed since.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Said {
    /// The creations of the gate entered and ended, as `shader.prepare.progress` last said them.
    progress: (u32, u32),
    /// The closing of the gate whose opening `shader.prepare.done` last said.
    done: u32,
    /// The lookups answered by a fallback, and the passes skipped, as `shader.fallback_used`
    /// last said them.
    fallbacks: (u64, u64),
}

/// The words of `shader.unforeseen` for what one emptying of the deposits found: said when a case
/// is new, captured or not.
fn unforeseen_words(drained: Drained) -> Option<[u64; t3dd_command::EVENT_PAYLOAD_WORDS]> {
    (drained.new_cases > 0 || drained.not_captured > 0).then_some([
        u64::from(drained.new_cases),
        u64::from(drained.not_captured),
        0,
        0,
        0,
        0,
    ])
}

/// What ended among the works of the module.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ended {
    /// The building of the table.
    Table,
    /// A reading; `lost` when it was cancelled or interrupted before its end.
    Read { lost: bool },
    /// The hashing of a part of the package read; `lost` as for a reading.
    Hash { lost: bool },
    /// A work the module does not know.
    Other,
}

/// The gate as the pace of the module last found it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum GateWatch {
    /// Open.
    Open,
    /// Closed since this moment, by its closing of that number, not yet said.
    Closed { since: u64, closing: u32 },
    /// Closed too long, and said, for its closing of that number.
    Said { closing: u32 },
}

/// The pace of the module, apart from its host so that it is tested alone: its works in flight,
/// the gate closed too long, and when it wants to be served again: to say a gate closed too long,
/// and to try again what was refused with nothing of its own left to ask its service (a building
/// of the table not posted, pipelines the layer did not take back yet). The ends of the creations
/// and of the works ask the service themselves: never a period. `T` is the ticket of a work.
#[derive(Debug)]
struct Pacing<T> {
    /// How long the gate may stay closed before it is said (`shader.prepare.warn_after_ms`).
    warn_after_ns: u64,
    /// How long before a refused step is tried again (`shader.prepare.retry_ms`).
    retry_ns: u64,
    /// The reading in flight: one at a time, so that a reading holds one package.
    reading: Option<T>,
    /// The hashings in flight of the parts of the package read, between its reading and its
    /// check: of one package at a time too.
    hashes: Vec<T>,
    /// The building of the table in flight.
    table: Option<T>,
    /// The table must be built (again): what it is built from changed while one was in flight,
    /// one was lost, or one could not be posted; posted at the end of the next work of the
    /// module or at its next point of service.
    table_again: bool,
    /// The last post of a building was refused because the scheduler stops: no due for it.
    table_stopped: bool,
    /// The gate as last found: closed since when, or said closed too long.
    gate: GateWatch,
    /// When the module wants to be served again.
    due: Option<u64>,
}

impl<T: Copy + PartialEq> Pacing<T> {
    /// The pace the settings give, nothing in flight, the loading to come.
    fn new(settings: &ShaderSettings) -> Self {
        let mut pacing = Self {
            warn_after_ns: 0,
            retry_ns: 0,
            reading: None,
            hashes: Vec::new(),
            table: None,
            table_again: false,
            table_stopped: false,
            gate: GateWatch::Open,
            due: None,
        };
        pacing.configure(settings);
        pacing
    }

    /// Takes the settings as last applied.
    fn configure(&mut self, settings: &ShaderSettings) {
        self.warn_after_ns = u64::from(settings.prepare.warn_after_ms).saturating_mul(NS_PER_MS);
        self.retry_ns = u64::from(settings.prepare.retry_ms).saturating_mul(NS_PER_MS);
    }

    /// Wants a point of service `shader.prepare.retry_ms` after `now` at the latest: a step was
    /// refused and nothing of the module's own may ask its service again.
    fn retry_from(&mut self, now: u64) {
        self.due_by(now.saturating_add(self.retry_ns));
    }

    /// Wants a point of service at `at` at the latest: the nearest due kept.
    fn due_by(&mut self, at: u64) {
        self.due = Some(self.due.map_or(at, |due| due.min(at)));
    }

    /// Whether a building of the table is owed and none is in flight, whose end would post it, its
    /// last post not refused because the scheduler stops.
    fn table_owed(&self) -> bool {
        self.table_again && self.table.is_none() && !self.table_stopped
    }

    /// The work of `ticket` ended, `finished` or not.
    fn ended(&mut self, ticket: T, finished: bool) -> Ended {
        if self.table == Some(ticket) {
            self.table = None;
            if !finished {
                self.table_again = true;
            }
            Ended::Table
        } else if self.reading == Some(ticket) {
            self.reading = None;
            Ended::Read { lost: !finished }
        } else if let Some(rank) = self.hashes.iter().position(|hash| *hash == ticket) {
            let _ = self.hashes.swap_remove(rank);
            Ended::Hash { lost: !finished }
        } else {
            Ended::Other
        }
    }

    /// Whether a package is being read: its reading, or the hashing of its parts, in flight.
    fn busy(&self) -> bool {
        self.reading.is_some() || !self.hashes.is_empty()
    }

    /// Whether a building of the table is to be posted now: what it is built from `changed`, or
    /// one is owed; never two at a time.
    fn table_wanted(&mut self, changed: bool) -> bool {
        self.table_again |= changed;
        self.table.is_none() && core::mem::take(&mut self.table_again)
    }

    /// The building posted under `ticket`; `None` when it could not be, owed for the next point
    /// of service, `stopping` when it was refused because the scheduler stops.
    fn table_posted(&mut self, ticket: Option<T>, stopping: bool) {
        self.table_stopped = stopping;
        match ticket {
            Some(ticket) => self.table = Some(ticket),
            None => self.table_again = true,
        }
    }

    /// The end of a point of service at `now`: the gate closed past its warning said once per
    /// closing; the next due set at the moment of the warning while the gate stays closed, and
    /// `shader.prepare.retry_ms` later when a building of the table is owed with none in flight or
    /// `give_back` (pipelines the layer did not take back), none otherwise (the ends of the
    /// creations ask the service themselves). `closed` is the number of the closing of the gate
    /// (`LoadGate::closings`), `None` when it is open: a gate that opened and closed again between
    /// two points of service is a new closing. How long the gate stayed closed, in milliseconds,
    /// when it passed `shader.prepare.warn_after_ms` now.
    fn end_of_service(&mut self, now: u64, closed: Option<u32>, give_back: bool) -> Option<u64> {
        self.due = None;
        if give_back || self.table_owed() {
            self.retry_from(now);
        }
        let Some(closing) = closed else {
            self.gate = GateWatch::Open;
            return None;
        };
        let since = match self.gate {
            GateWatch::Closed {
                since,
                closing: seen,
            } if seen == closing => Some(since),
            GateWatch::Said { closing: seen } if seen == closing => None,
            _ => Some(now),
        };
        let since = since?;
        let warn_at = since.saturating_add(self.warn_after_ns);
        if now >= warn_at {
            self.gate = GateWatch::Said { closing };
            return Some((now - since) / NS_PER_MS);
        }
        self.gate = GateWatch::Closed { since, closing };
        self.due_by(warn_at);
        None
    }
}

/// The module running.
struct Running {
    /// Its part in the window of loading: its hold, the shapes the render graph hands it.
    loading: ShaderLoading,
    /// Held for the life of the module: its works are posted through it.
    opener: ModuleOpener,
    emitters: Emitters,
    /// The clock of the engine: the dues of service are read on it.
    clock: MonotonicClock,
    pacing: Pacing<BackgroundTicket>,
    /// The reading in flight, or the last: its path names a package whose reading is lost.
    reading: Asked,
    /// The package read whose parts are being hashed.
    hashing: Option<Hashing>,
    /// What the events last said.
    said: Said,
    /// The ends of the creations of the device served, as the layer gives them at each end; made
    /// again when the device changes.
    ends: Option<WatchedEnds>,
    /// The creations that ended since the last point of service: drained in place, its room
    /// kept.
    ended: Vec<PipelineId>,
}

/// The ends of the creations of one device, watched by the point of service of the module.
struct WatchedEnds {
    /// The device watched.
    device: Weak<GpuDevice>,
    /// Its ends.
    ends: PipelineEnds,
}

/// A package read whose parts are hashed apart, each by a work of its own (`HashWork`), before
/// the work that joins their values and checks it.
struct Hashing {
    /// Its bytes, shared in reading with the works that hash them: taken back whole once they
    /// all ended.
    bytes: Arc<PackageBytes>,
    /// Its parts, as many as the cores allowed at most (`PackageBytes::hash_parts`).
    parts: Vec<HashPart>,
    /// The first part not posted yet: the parts are posted as places free.
    next: usize,
    /// The works of its parts in flight at most: lowered below those in flight when a post is
    /// refused (the places of the works of the module taken), a place left to its other works.
    most: usize,
    /// The value of each part, as its work ends.
    values: Vec<Option<HashedPart>>,
}

impl Hashing {
    /// Posts its parts not posted yet by `spawn`, the tickets kept in `hashes`, as many as `most`
    /// allows. A refusal with works in flight lowers `most` one below them, the rest posted as
    /// they end. Whether the hashing goes on: not for a refusal with none in flight.
    fn post<T>(
        &mut self,
        hashes: &mut Vec<T>,
        mut spawn: impl FnMut(HashWork) -> Option<T>,
    ) -> bool {
        while let Some(part) = self
            .parts
            .get(self.next)
            .filter(|_| hashes.len() < self.most)
        {
            let work = HashWork {
                bytes: Arc::clone(&self.bytes),
                part: part.clone(),
                value: None,
            };
            match spawn(work) {
                Some(ticket) => {
                    hashes.push(ticket);
                    self.next += 1;
                }
                None if hashes.is_empty() => return false,
                None => {
                    self.most = (hashes.len() - 1).max(1);
                    break;
                }
            }
        }
        true
    }

    /// Whether every part is posted.
    fn all_posted(&self) -> bool {
        self.next >= self.parts.len()
    }
}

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
    /// Counts the package of `path` refused and says it ([`Self::say_refused`]).
    fn refuse(&self, state: &mut ShaderState, path: &Path, error: ShaderError, loaded: bool) {
        state.system.count_refused();
        self.say_refused(state, path, error, loaded);
    }

    /// Says the package of `path` refused: kept for the commands, written to the journal with what
    /// to do for a seal, emitted by the code of `error`. A package refused again for the same cause
    /// writes no second line: read in a loop, it would fill the journal. The journal names the file
    /// alone, since a record holds a short text, and it last: a long name cuts neither the code nor
    /// the cause.
    /// `shader.package.list` gives the whole path.
    /// `loaded`: the bytes read again were those of a loaded package.
    fn say_refused(&self, state: &mut ShaderState, path: &Path, error: ShaderError, loaded: bool) {
        let most = state.settings.refusals_kept();
        let news = state.refusals.note(path, error, loaded, most);
        self.emitters.refused(&error);
        if !news {
            return;
        }
        let named = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        if matches!(error, ShaderError::PackageRefused { part: SEAL_PART }) {
            journal!(
                warn,
                crate::CHANNEL,
                code = crate::codes::PACKAGE_REFUSED,
                t3dd_base::joined_text!(
                    "the package {} was refused by its seal: the key this program trusts does not verify it, and nothing of it is drawn; ",
                    SEAL_REMEDY,
                    "; shader.package.list gives its path"
                ),
                &*named
            );
        } else {
            journal!(
                warn,
                crate::CHANNEL,
                "a package was refused ({}), {}: {}; shader.package.list gives its path and what to do",
                error.code(),
                error.cause(),
                &*named
            );
        }
    }

    /// The device of the module `gpu`, while it lives.
    fn device(ctx: &ServiceContext<'_>) -> Option<Arc<GpuDevice>> {
        t3dd_gpu::module_device(ctx.world)?.upgrade()
    }

    /// Posts the building of the table when one is wanted (`changed`, or owed): one at a time.
    fn build_table(&mut self, state: &mut ShaderState, changed: bool) {
        if !self.pacing.table_wanted(changed) {
            return;
        }
        let (builder, fallback, capture, build) = state.system.table_builder();
        let work = TableWork {
            builder: Some(builder),
            fallback,
            capture,
            queue: Arc::clone(state.system.unforeseen_queue()),
            build,
            built: None,
        };
        let posted = self.opener.spawn_background(Box::new(work), traits(false));
        // Refused because the scheduler stops, or the life of the module ended: never tried again
        // by a due, the module being stopped next.
        let stopping = posted.as_ref().is_err_and(|refused| {
            refused.code == t3dd_tasks::codes::STOPPING
                || refused.code == t3dd_tasks::codes::OWNER_REVOKED
        });
        self.pacing.table_posted(posted.ok(), stopping);
        if self.pacing.table_owed() {
            // Refused with no building in flight, whose end would post it again.
            self.pacing.retry_from(self.clock.now().0);
        }
    }

    /// Posts the next reading asked, if none is in flight: a reading that cannot be posted is a
    /// package refused, and the next one is tried.
    fn post_reading(&mut self, state: &mut ShaderState) {
        let max_bytes = state.settings.package.max_bytes;
        let part_bytes =
            usize::try_from(state.settings.package.parallel_hash_bytes).unwrap_or(usize::MAX);
        while !self.pacing.busy() {
            let Some(asked) = state.asked.pop_front() else {
                return;
            };
            let work = ReadWork {
                path: asked.path.clone(),
                reading: asked.reading,
                layouts: state.system.layouts().into(),
                max_bytes,
                part_bytes,
                given: None,
                outcome: None,
            };
            match self.opener.spawn_background(Box::new(work), traits(true)) {
                Ok(ticket) => {
                    self.pacing.reading = Some(ticket);
                    self.reading = asked;
                }
                Err(_) => self.lost(state, &asked, false),
            }
        }
    }

    /// The reading `asked` lost, or not posted: a package to load refused and said; a listing
    /// lost (`listed`) nothing; a reading again nothing, its package asked again by a next request.
    fn lost(&self, state: &mut ShaderState, asked: &Asked, listed: bool) {
        match asked.reading {
            Reading::Restore(package) => state.system.reread_lost(package),
            Reading::Path if listed => {}
            Reading::Path | Reading::File => self.refuse(state, &asked.path, LOST_READING, false),
        }
    }

    /// Hashes `bytes`, those of the reading in flight, in parts of `part_bytes` at least, as many
    /// as the cores allowed at most: one work of the background each, posted as places free. A
    /// package of one part only, then, is checked at once, hashed in one pass; one whose works
    /// cannot be posted loses the reading.
    fn hash_parts(&mut self, state: &mut ShaderState, part_bytes: usize, bytes: PackageBytes) {
        let most_parts = usize::try_from(state.rules.allowed_units)
            .unwrap_or(usize::MAX)
            .max(LEAST_PARTS);
        let parts = bytes.hash_parts(part_bytes, most_parts);
        if parts.len() < LEAST_PARTS {
            return self.check(state, bytes);
        }
        let mut hashing = Hashing {
            bytes: Arc::new(bytes),
            values: vec![None; parts.len()],
            most: parts.len(),
            next: 0,
            parts,
        };
        let opener = &self.opener;
        let posted = hashing.post(&mut self.pacing.hashes, |hash| {
            opener.spawn_background(Box::new(hash), traits(false)).ok()
        });
        if !posted {
            return self.lost(state, &self.reading, false);
        }
        self.hashing = Some(hashing);
    }

    /// Posts the work that checks the bytes of the reading in flight, their hash joined (or hashed
    /// then in one pass).
    fn check(&mut self, state: &mut ShaderState, bytes: PackageBytes) {
        let work = ReadWork {
            path: self.reading.path.clone(),
            reading: self.reading.reading,
            layouts: state.system.layouts().into(),
            max_bytes: state.settings.package.max_bytes,
            part_bytes: usize::try_from(state.settings.package.parallel_hash_bytes)
                .unwrap_or(usize::MAX),
            given: Some(bytes),
            outcome: None,
        };
        match self.opener.spawn_background(Box::new(work), traits(false)) {
            Ok(ticket) => self.pacing.reading = Some(ticket),
            Err(_) => self.lost(state, &self.reading, false),
        }
    }

    /// Cancels the hashing of every part in flight.
    fn cancel_hashes(&mut self) {
        for ticket in self.pacing.hashes.drain(..) {
            let _ = self.opener.cancel_background(ticket);
        }
    }

    /// Takes the end of the hashing of a part: its value kept, the next parts posted; once every
    /// part is hashed, the values joined and the package checked by a last work. A part lost, or
    /// one that cannot be posted with none in flight, loses the reading.
    fn hash_ended(&mut self, state: &mut ShaderState, value: Option<HashedPart>) {
        let opener = &self.opener;
        let hashes = &mut self.pacing.hashes;
        let goes_on = match (value, self.hashing.as_mut()) {
            (Some(value), Some(hashing)) => {
                hashing
                    .values
                    .get_mut(value.rank())
                    .map(|slot| *slot = Some(value))
                    .is_some()
                    && hashing.post(hashes, |hash| {
                        opener.spawn_background(Box::new(hash), traits(false)).ok()
                    })
            }
            _ => false,
        };
        if !goes_on {
            self.cancel_hashes();
            // The reading in flight is the one hashed: no other is posted while it is hashed.
            if self.hashing.take().is_some() {
                self.lost(state, &self.reading, false);
            }
            return;
        }
        if !self.pacing.hashes.is_empty() || !self.hashing.as_ref().is_some_and(Hashing::all_posted)
        {
            return;
        }
        let Some(hashing) = self.hashing.take() else {
            return;
        };
        let values: Option<Vec<HashedPart>> = hashing.values.iter().copied().collect();
        // Every work of a part ended and was dropped: the bytes are whole again.
        let joined = values
            .zip(Arc::into_inner(hashing.bytes))
            .and_then(|(values, mut bytes)| bytes.join_hash(&values).then_some(bytes));
        match joined {
            Some(bytes) => self.check(state, bytes),
            None => self.lost(state, &self.reading, false),
        }
    }

    /// Takes the end of a reading: a folder's packages asked in its place, a package long enough
    /// hashed in parts, a package prepared loaded (or its bytes given back), each refusal said.
    /// Bytes read again for a package unloaded meanwhile are let go in silence.
    fn read_ended(
        &mut self,
        mut work: ReadWork,
        device: Option<&GpuDevice>,
        state: &mut ShaderState,
    ) {
        let prepared = match work.outcome.take() {
            Some(ReadOutcome::Hash(bytes)) => {
                return self.hash_parts(state, work.part_bytes, *bytes);
            }
            Some(ReadOutcome::Listed(files)) => {
                state.refusals.listed(&work.path, &files);
                for path in files.into_iter().rev() {
                    state.asked.push_front(Asked {
                        path,
                        reading: Reading::File,
                    });
                }
                return;
            }
            Some(ReadOutcome::Reread { package, reread }) => {
                match state.system.restore_bytes(package, reread) {
                    Ok(()) => state.refusals.forget(&work.path),
                    Err(ShaderError::UnknownPackage) => {}
                    Err(error) => self.refuse(state, &work.path, error, true),
                }
                return;
            }
            Some(ReadOutcome::Read(prepared)) => prepared.map(|prepared| *prepared),
            None => Err(LOST_READING),
        };
        let loading = prepared.and_then(|prepared| {
            device
                .map(|device| (prepared, device))
                .ok_or(ShaderError::NoDevice)
        });
        let (prepared, device) = match loading {
            Ok(loading) => loading,
            Err(error) => return self.refuse(state, &work.path, error, false),
        };
        // Its folder read again: refused as loaded already, and nothing to mend.
        let held = state.system.holds(&prepared);
        match state.system.load_package(device, prepared) {
            Ok(package) => {
                state.refusals.forget(&work.path);
                let raw = package.raw();
                let _ = self.emitters.loaded.emit([
                    u64::from(raw.index()),
                    u64::from(raw.generation().get()),
                    0,
                    0,
                    0,
                    0,
                ]);
                let _ = state.system.prepare_package_inventory(package);
                state.ask_package_followers();
            }
            // Counted by `load_package`.
            Err(error) if held => {
                state.refusals.forget_unloaded(&work.path);
                self.emitters.refused(&error);
            }
            Err(error) => self.say_refused(state, &work.path, error, false),
        }
    }
}

impl Running {
    /// Says the progress of the gate when it moved (`shader.prepare.progress`), its opening once
    /// per closing (`shader.prepare.done`), and the lookups answered by a fallback or by nothing
    /// since the last saying (`shader.fallback_used`).
    fn say_preparation(&mut self, state: &ShaderState) {
        let gate = state.system.gate();
        let progress = gate.progress();
        if progress != self.said.progress {
            self.said.progress = progress;
            let _ = self.emitters.progress.emit([
                u64::from(progress.0),
                u64::from(progress.1),
                u64::from(gate.pending()),
                u64::from(gate.failed()),
                0,
                0,
            ]);
        }
        let closing = gate.closings();
        if gate.is_open() && closing != self.said.done {
            self.said.done = closing;
            let _ = self.emitters.done.emit([
                u64::from(progress.1),
                u64::from(gate.failed()),
                u64::from(closing),
                0,
                0,
                0,
            ]);
        }
        let queue = state.system.unforeseen_queue();
        let fallbacks = (queue.fallbacks(), queue.skipped());
        if fallbacks != self.said.fallbacks {
            let words = [
                fallbacks.0.saturating_sub(self.said.fallbacks.0),
                fallbacks.1.saturating_sub(self.said.fallbacks.1),
                fallbacks.0,
                fallbacks.1,
                0,
                0,
            ];
            self.said.fallbacks = fallbacks;
            let _ = self.emitters.fallback_used.emit(words);
        }
    }

    /// The creations of `device` that ended since the last point of service, into `self.ended`;
    /// whether every creation in flight is to be read again: the first watch of a device (its
    /// creations may have ended before it), or ends lost to a full ring.
    fn take_ends(&mut self, device: &Arc<GpuDevice>) -> bool {
        let watched = self
            .ends
            .as_ref()
            .is_some_and(|watched| core::ptr::eq(watched.device.as_ptr(), Arc::as_ptr(device)));
        let mut reread = false;
        if !watched {
            self.ends = Some(WatchedEnds {
                device: Arc::downgrade(device),
                ends: device.watch_pipeline_ends_for(self.opener.service_requester()),
            });
            reread = true;
        }
        if let Some(watched) = &self.ends {
            reread |= watched.ends.take(&mut self.ended);
        }
        reread
    }

    /// The packages asked and not read yet, the one being read or hashed included: what the
    /// window of loading waits for besides the gate (core decision 090, row 5 (b) (i)).
    fn readings(&self, state: &ShaderState) -> u32 {
        let in_flight = self.pacing.reading.is_some() || self.hashing.is_some();
        t3dd_base::saturated_u32(state.asked.len()).saturating_add(u32::from(in_flight))
    }

    /// Whether the layer gave pipelines back since the last point of service: what a fallback
    /// forgotten and held, or a creation that waits for a place, waits for.
    fn take_given_back(&self) -> bool {
        self.ends
            .as_ref()
            .is_some_and(|watched| watched.ends.take_given_back())
    }
}

impl RunningModule for Running {
    /// The pipelines stay resident (Q-10): giving them back under a pressure of the memory would
    /// create them again after the loading; `shader.trim` gives back those no content asks.
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport, _gone: &mut RoomToFree) {}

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
            let most = state.settings.refusals_kept();
            state.refusals.bound(most);
            self.pacing.configure(&state.settings);
            // The clock of every output is real time until an output off line exists: a policy
            // `wait_offline` is refused and the one before kept, which `shader.status` says.
            let _ = state.system.configure(config, true);
            let config = state.system.config();
            state.idle_table = VariantTableBuilder::new().build(
                config.fallback,
                config.capture,
                state.system.unforeseen_queue(),
            );
            state.ask_service();
        }
    }

    /// The end of a work of the module, at the point of service: a reading's packages loaded, a
    /// table published. A building lost is posted again; a reading lost is a package refused.
    fn background_done(&mut self, done: BackgroundDone, ctx: &mut ServiceContext<'_>) {
        let _zone = t3dd_profiling::cpu_zone!("shader.background_done");
        let device = Self::device(ctx);
        let Ok(mut state) = ctx.world.resource_mut::<ShaderState>() else {
            return;
        };
        let (work, finished): (Option<Box<dyn core::any::Any>>, bool) = match done.end {
            BackgroundEnd::Finished(work) => (Some(work), true),
            // A work cancelled gives back what it holds: a listing lost is told apart.
            BackgroundEnd::Cancelled(work) => (Some(work), false),
            BackgroundEnd::Interrupted => (None, false),
        };
        match self.pacing.ended(done.ticket, finished) {
            Ended::Table => {
                if let Some(Ok(built)) = work.map(|work| work.downcast::<TableWork>())
                    && let Some(table) = built.built
                {
                    state.table = table;
                    // Published: the pipelines forgotten before it are named by no table now.
                    state.system.table_published(built.build);
                    if state.system.give_back_due() {
                        state.ask_service();
                    }
                }
                self.build_table(&mut state, false);
            }
            Ended::Read { lost } => {
                let read = work
                    .and_then(|work| work.downcast::<ReadWork>().ok())
                    .map(|read| *read);
                match read {
                    Some(read) if !lost => self.read_ended(read, device.as_deref(), &mut state),
                    read => {
                        let listed = read.is_some_and(|read| {
                            matches!(read.outcome, Some(ReadOutcome::Listed(_)))
                        });
                        self.lost(&mut state, &self.reading, listed);
                    }
                }
                // The next reading posted now, without waiting for a point of service.
                self.post_reading(&mut state);
                state.ask_service();
            }
            Ended::Hash { lost } => {
                // The work dropped here: it shares the bytes no more.
                let value = work
                    .and_then(|work| work.downcast::<HashWork>().ok())
                    .filter(|_| !lost)
                    .and_then(|hash| hash.value);
                self.hash_ended(&mut state, value);
                self.post_reading(&mut state);
                state.ask_service();
            }
            // A place of the works of the module freed: a building of the table owed is posted.
            Ended::Other => self.build_table(&mut state, false),
        }
    }

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        let _zone = t3dd_profiling::cpu_zone!("shader.serve");
        let now = self.clock.now().0;
        // One lookup of the device: the module's handle kept for the commands, a strong one here.
        let named = t3dd_gpu::module_devices(ctx.world).next();
        let device = named.as_ref().and_then(|(_, weak)| weak.upgrade());
        let Ok(mut state) = ctx.world.resource_mut::<ShaderState>() else {
            return;
        };
        state.device = named;
        // Drained in place: the list keeps its room for the next unloading.
        for package in state.unloaded.drain(..) {
            let raw = package.raw();
            let _ = self.emitters.unloaded.emit([
                u64::from(raw.index()),
                u64::from(raw.generation().get()),
                0,
                0,
                0,
                0,
            ]);
        }
        // The readings first: they need no device, and what is asked never waits on one.
        for (package, path) in state.system.take_reread() {
            state.asked.push_back(Asked {
                path,
                reading: Reading::Restore(package),
            });
        }
        self.post_reading(&mut state);
        let mut changed = false;
        // A giving back is tried again only for a device served: without one, nothing gives back.
        let served = device.is_some();
        if let Some(device) = device {
            // The end of the loading is the layer's (row 3 of
            // `010-carte-graphique/docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): read, never held apart.
            state.system.follow_loading(&device);
            state.system.serve_device(device.id());
            // The shapes compiled or let go since: admitted once the end of the loading is
            // followed, so that a shape taken after it never enters the gate; before the ends are
            // read, so that a pipeline of a shape still pending during the loading enters it.
            // Without a device they wait in the depot, whose places are bounded.
            self.loading.take_shapes(&mut state.system);
            let reread = self.take_ends(&device);
            if self.take_given_back() {
                state.system.note_given_back();
            }
            let ready_before = state.system.counts().ready;
            let (served, drained) = state.system.serve(&device, &self.ended, reread);
            self.ended.clear();
            changed = served;
            let ready = state.system.counts().ready - ready_before;
            if ready > 0 {
                let _ = self.emitters.ready.emit([ready, 0, 0, 0, 0, 0]);
            }
            if let Some(words) = unforeseen_words(drained) {
                let _ = self.emitters.unforeseen.emit(words);
            }
        }
        self.build_table(&mut state, changed);
        let gate = state.system.gate();
        let (waiting, _) = state.system.waiting();
        let closed = (!gate.is_open()).then(|| gate.closings());
        let late = self
            .pacing
            .end_of_service(now, closed, served && state.system.give_back_due());
        self.say_preparation(&state);
        self.loading.after(&gate, self.readings(&state));
        if let Some(late_ms) = late {
            // Its fourth word names a table of the pipelines of the layer full.
            let _ = self.emitters.late.emit([
                u64::from(gate.pending()),
                u64::from(waiting),
                late_ms,
                u64::from(state.system.awaits_room()),
                0,
                0,
            ]);
        }
    }

    fn service_due(&self) -> Option<Nanos> {
        self.pacing.due.map(Nanos)
    }

    /// Its state taken out of the world and dropped; its works cancelled.
    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        for ticket in self
            .pacing
            .reading
            .iter()
            .chain(self.pacing.table.iter())
            .chain(self.pacing.hashes.iter())
        {
            let _ = self.opener.cancel_background(*ticket);
        }
        context.remove_resource(STATE_RESOURCE);
    }
}

/// What a reading found.
pub(crate) enum ReadOutcome {
    /// A folder: its packages, by their extension, in the order of their names, read each by a
    /// reading of its own.
    Listed(Vec<PathBuf>),
    /// A file: its package read whole once and checked once (`prepare_package`).
    Read(Result<Box<PreparedPackage>, ShaderError>),
    /// The file of a loaded package read again for its bytes: checked once, nothing prepared
    /// again (`reread_package`).
    Reread {
        package: PackageId,
        reread: Result<RereadPackage, ShaderError>,
    },
    /// A file longer than `shader.package.parallel_hash_bytes`: read, its parts to hash apart
    /// before it is checked.
    Hash(Box<PackageBytes>),
}

/// The reading of one path, in the background: the packages a folder holds, or the one package of
/// a file, so that a reading holds one package at most.
pub(crate) struct ReadWork {
    path: PathBuf,
    /// What it reads.
    reading: Reading,
    /// The shared structures compiled in the game, as the recipes declared read them.
    layouts: Box<[(&'static str, t3dd_collections::ContentHash)]>,
    /// The most bytes of a file read (`shader.package.max_bytes`).
    max_bytes: u64,
    /// The size of the parts of a long package hashed apart (`shader.package.parallel_hash_bytes`).
    part_bytes: usize,
    /// The bytes read already, their hash joined from their parts: checked only.
    given: Option<PackageBytes>,
    pub(crate) outcome: Option<ReadOutcome>,
}

impl ReadWork {
    /// Reads `self.path`: the list of the packages of a folder, or the package of a file; a long
    /// one handed back to be hashed in parts; bytes given, checked only.
    pub(crate) fn run(&mut self) {
        if let Some(bytes) = self.given.take() {
            self.outcome = Some(self.checked(Ok(bytes)));
            return;
        }
        let bytes = match self.reading {
            Reading::Path => match std::fs::metadata(&self.path) {
                Ok(named) if named.is_dir() => {
                    self.outcome = Some(self.listed());
                    return;
                }
                _ => PackageBytes::read_file(&self.path, self.max_bytes),
            },
            // Listed in a folder: a link is not followed.
            Reading::File => PackageBytes::read_listed_file(&self.path, self.max_bytes),
            Reading::Restore(_) => PackageBytes::read_file(&self.path, self.max_bytes),
        };
        self.outcome = Some(match bytes {
            Ok(bytes) if bytes.is_hashed_in_parts(self.part_bytes) => {
                ReadOutcome::Hash(Box::new(bytes))
            }
            read => self.checked(read.map_err(ShaderError::from)),
        });
    }

    /// The packages of the folder `self.path`, its regular files only; a folder that cannot be
    /// listed is unreadable, with the kind of its error.
    fn listed(&self) -> ReadOutcome {
        match std::fs::read_dir(&self.path) {
            Ok(entries) => {
                // Regular files only: a folder, a link or a pipe named as a package is not read.
                let mut files: Vec<PathBuf> = entries
                    .filter_map(Result::ok)
                    .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
                    .map(|entry| entry.path())
                    .filter(|path| {
                        path.extension()
                            .is_some_and(|extension| extension == PACKAGE_EXTENSION)
                    })
                    .collect();
                files.sort();
                ReadOutcome::Listed(files)
            }
            Err(error) => ReadOutcome::Read(Err(ShaderError::from(PackageError::from(error)))),
        }
    }

    /// The check of the bytes `read`: the package prepared, or the bytes read again for a loaded
    /// one.
    fn checked(&self, read: Result<PackageBytes, ShaderError>) -> ReadOutcome {
        match self.reading {
            Reading::Restore(package) => ReadOutcome::Reread {
                package,
                reread: read.and_then(reread_package),
            },
            Reading::Path | Reading::File => ReadOutcome::Read(
                read.and_then(|bytes| prepare_package(&self.path, bytes, &self.layouts))
                    .map(Box::new),
            ),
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

/// The hashing of one part of a package read, in the background: its value, which the module joins
/// with those of the other parts.
pub(crate) struct HashWork {
    bytes: Arc<PackageBytes>,
    part: HashPart,
    pub(crate) value: Option<HashedPart>,
}

impl HashWork {
    /// Hashes its part.
    pub(crate) fn run(&mut self) {
        self.value = self.bytes.hash_part(&self.part);
    }
}

impl BackgroundWork for HashWork {
    fn step(&mut self, _ctx: &BackgroundContext<'_>) -> BackgroundStep {
        let _zone = t3dd_profiling::cpu_zone!("shader.hash_package");
        self.run();
        BackgroundStep::Done
    }

    fn name(&self) -> &'static str {
        "shader.hash_package"
    }
}

/// The building of the table of the variants, in the background.
pub(crate) struct TableWork {
    builder: Option<VariantTableBuilder>,
    fallback: UnforeseenFallback,
    capture: bool,
    queue: Arc<UnforeseenQueue>,
    /// The number of its building (`ShaderSystem::table_builder`), said at its publication.
    build: u64,
    pub(crate) built: Option<VariantTable>,
}

impl TableWork {
    /// Builds the table.
    pub(crate) fn run(&mut self) {
        if let Some(builder) = self.builder.take() {
            self.built = Some(builder.build(self.fallback, self.capture, &self.queue));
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
pub(crate) mod tests;

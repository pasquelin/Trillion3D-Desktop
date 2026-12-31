//! The module `present` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/016-presentation-modules-au-choix-ou-socle-dec-10.md` §3.3, §3.6, §3.7):
//! one output per window it shows images on, each with its stage, the graph of its image, its
//! thread of presentation and its surface.
//!
//! **Its point of service**, off the image, at node S3: it reaches the windows through the client
//! of the module `window` and the device through the module `gpu` (`module_device`), holds the
//! device only while it builds, and lets it go before the end of the service; for each window
//! without an output, it takes the gate of the image of the device and opens an output of the graph
//! of rendering, whose passes compile in the background; the first graph ready, it deposits the
//! stage with it (`OutputBoard::add_stage`), keeps its lease, then starts the thread of
//! presentation. Each graph after it replaces the one in place, the stage and the window kept
//! (`crate::graph`). A device that changes or goes rebuilds every output; a device without a watcher is noted and
//! never asked again until another comes; a board full asks again at the next service.
//!
//! **Its stop** never waits: each thread of presentation is asked to stop and woken; it gives its
//! surface to the main thread, which destroys it; the windows stay open. The line of the main
//! thread and the cases of the loans are kept by the host from one life to the next.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering, fence};
use std::sync::{Arc, Mutex, Weak};

use t3dd_alloc::MemoryAccount;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EngineError, HasErrorCode, MonotonicClock, Rate};
use t3dd_collections::NameId;
use t3dd_ecs::World;
use t3dd_frame::conductor::{OutputBoard, OutputId, StageLease, StageRequest, StageState};
use t3dd_gpu::{GpuDevice, GpuError, ImageAccess};
use t3dd_module::{
    HeldResource, ModuleDeclarations, ModuleDefinition, ModuleOpener, PrepareContext,
    PreparedModule, RunningModule, ServiceContext, StartOutput, StopContext, TopicEmitter,
};
use t3dd_platform::{WindowClient, WindowId, WindowView};
use t3dd_reflect::value_as;
use t3dd_render_graph::{RenderGraphState, RenderGraphs, RenderOutputId};
use t3dd_settings::{
    FieldBits, FieldIndex, ReloadTarget, SettingRef, SettingSetDecl, SettingSetValue, SettingValue,
    TakesEffect,
};
use t3dd_tasks::{CoreOccupancy, DedicatedClass, DedicatedRole, DedicatedSpec, DedicatedThread};

use crate::commands::{self, PresentState, STATE_RESOURCE};
use crate::follow::{Followers, OutputFollow};
use crate::graph::{GraphDesk, GraphFacts, Opening, OutputGraph, output_name};
use crate::handoff::{Handoff, PresentLine, WindowEntry};
use crate::in_flight::InFlight;
use crate::restart::{AfterFailure, RestartBook};
use crate::settings::{
    InFlightReason, LayerImagesChoice, OccludedPolicy, PresentBaseSettings, PresentFinalSettings,
    PresentInFlightSettings, PresentOutputSettings, PresentPaintedSettings,
};
use crate::stage::{OutputShared, OutputState, PresentStage};
use crate::thread::{PresentThreadParts, ThreadEnd, run};

/// Fixed (format): the name a project takes the module under, as its manifest writes it.
pub const MODULE_NAME: t3dd_base::ModuleName = t3dd_base::ModuleName("present");

/// Fixed (format): the name of the threads of presentation, `t3dd-present-<n>` in the list.
pub(crate) const THREAD_NAME: &str = "t3dd-present";

/// Fixed (format): the name of the outputs and their surfaces, as the lists of the card say it.
const OUTPUT_NAME: &str = "present.output";

/// Fixed (format): the account of the memory of the outputs.
const ACCOUNT: &str = "present.outputs";

/// Fixed (format): the journal channel of the module: another name than `MODULE_NAME`, a channel
/// of the journal, that happens to be the same word; one may change without the other.
pub(crate) const PRESENT_CHANNEL: &str = "present";

/// Setting default (journal.level.present): what the module says of its outputs, their
/// failures and their restarts first; read in development, a shipped game keeping its warnings
/// only (the rule of the levels of the facade).
pub const PRESENT_CHANNEL_LEVEL: t3dd_journal::JournalLevel = t3dd_journal::JournalLevel::Info;

/// The sets of settings of the module, in the order they are declared.
pub(crate) const SETTING_SETS: &[&SettingSetDecl] = &[
    PresentBaseSettings::DECL,
    PresentOutputSettings::DECL,
    PresentFinalSettings::DECL,
    PresentPaintedSettings::DECL,
    PresentInFlightSettings::DECL,
];

/// The module `present`, which the generated list of a game names.
pub static MODULE: PresentModule = PresentModule;

/// The module `present`.
#[derive(Debug)]
pub struct PresentModule;

impl ModuleDefinition for PresentModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        for set in SETTING_SETS {
            declared.settings(set);
        }
        declared.error_codes(&crate::codes::LIST);
        declared.resources(&commands::PRESENT_RESOURCES);
        declared.commands(&commands::SET);
        declared.journal_channel(
            PRESENT_CHANNEL,
            t3dd_module::channel_level!(PRESENT_CHANNEL_LEVEL),
        );
        let _ = declared.memory_account(ACCOUNT)?;
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let base: PresentBaseSettings = context.settings_or_default(PresentBaseSettings::DECL);
        let output: PresentOutputSettings =
            context.settings_or_default(PresentOutputSettings::DECL);
        let final_pass: PresentFinalSettings =
            context.settings_or_default(PresentFinalSettings::DECL);
        let painted: PresentPaintedSettings =
            context.settings_or_default(PresentPaintedSettings::DECL);
        let in_flight: PresentInFlightSettings =
            context.settings_or_default(PresentInFlightSettings::DECL);
        let name = t3dd_collections::intern(OUTPUT_NAME).map_err(|error| refused(error.code()))?;
        // The line and the cases of the loans outlive a life: the first life makes them.
        let handoff = context
            .kept_for_host()
            .and_then(|kept| kept.downcast::<Handoff>().ok())
            .unwrap_or_else(|| Arc::new(Handoff::new(name)));
        context.keep_for_host(Arc::clone(&handoff) as Arc<dyn core::any::Any + Send + Sync>);
        let account =
            t3dd_alloc::declare_account(ACCOUNT).map_err(|error| refused(error.code()))?;
        let failed = context.emitter(commands::OUTPUT_FAILED.name)?;
        let restarted = context.emitter(commands::OUTPUT_RESTARTED.name)?;
        let hdr_changed = context.emitter(commands::HDR_CHANGED.name)?;
        let mode_changed = context.emitter(commands::MODE_CHANGED.name)?;
        let in_flight_changed = context.emitter(commands::IN_FLIGHT_CHANGED.name)?;
        let opener = context.opener().clone();
        let commands = context.shared_commands();
        let shared = Arc::new(PresentShared::new(opener.service_requester(), handoff));
        let life = Life {
            opener,
            clock: context.clock(),
            shared,
            base,
            output,
            final_pass,
            painted,
            in_flight,
            account,
            name,
            failed,
            restarted,
            hdr_changed,
            mode_changed,
            in_flight_changed,
            commands,
            outputs: Vec::new(),
            device: None,
            device_flight: None,
            refused_device: None,
            layer_waiting: None,
            class_waiting: None,
            fallback_waiting: None,
            displays: Vec::new(),
            views: Vec::new(),
            open: Vec::new(),
        };
        // The handoff outlives a life: the class its threads hold is this life's, never the one a
        // life before left there.
        life.pose_thread_class();
        life.pose_layer_awaited();
        Ok(Box::new(Prepared { life }))
    }
}

/// What the commands read of the module, and what they ask it: shared with the state in the
/// world.
#[derive(Debug)]
pub struct PresentShared {
    /// The outputs, as the last service left them: a lock taken at the service and by the
    /// commands, never on a frame.
    pub outputs: Mutex<Vec<OutputRecord>>,
    /// No board of the outputs: a host without a conductor.
    pub no_output_board: AtomicBool,
    /// No device in the module `gpu`.
    pub no_device: AtomicBool,
    /// The device has no watcher: no output is posed until another comes.
    pub device_unwatched: AtomicBool,
    /// No window module: no window to show images on.
    pub no_window: AtomicBool,
    /// The stages a full board sent back.
    pub stage_requests_refused: AtomicU64,
    /// The gates of the image asked of a device.
    pub gates_asked: AtomicU64,
    /// The restarts asked by `present.output.run`, by window, and whether each follows a
    /// failure (`reason = failure`), waiting for the next service.
    restarts_asked: Mutex<Vec<(WindowId, bool)>>,
    /// The restarts after a failure the module could not pose, or posed and put aside as they
    /// applied (the output started again meanwhile, or a thread ran on it).
    pub restarts_unposed: AtomicU64,
    service: t3dd_module::ServiceRequester,
    /// What the module and its line share: their counts, read by `present.status`.
    pub(crate) handoff: Arc<Handoff>,
    /// The followers of the outputs: the producer of the images they show, the modules that draw
    /// for a window or take its simulation.
    followers: Arc<Followers>,
    /// The reads of the list of the displays `Life::pose_periods` made, for the tests.
    #[cfg(test)]
    pub(crate) display_reads: AtomicU64,
    /// For the tests: the device the module finds.
    #[cfg(test)]
    pub(crate) device_found: Mutex<DeviceFound>,
}

/// The device the module finds, as a test says it: the module `gpu` opens one for its whole life.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) enum DeviceFound {
    /// That of the module `gpu`.
    #[default]
    OfTheModule,
    /// None: it went.
    Gone,
    /// Another, which replaced it.
    Replaced(Weak<GpuDevice>),
}

#[cfg(test)]
impl DeviceFound {
    /// The device found, `device` being that of the module `gpu`.
    pub(crate) fn over(&self, device: Option<Weak<GpuDevice>>) -> Option<Weak<GpuDevice>> {
        match self {
            Self::OfTheModule => device,
            Self::Gone => None,
            Self::Replaced(other) => Some(Weak::clone(other)),
        }
    }
}

impl PresentShared {
    /// The shared state over the requester of the service of the module and its `handoff`.
    fn new(service: t3dd_module::ServiceRequester, handoff: Arc<Handoff>) -> Self {
        Self {
            outputs: Mutex::new(Vec::new()),
            no_output_board: AtomicBool::new(false),
            no_device: AtomicBool::new(false),
            device_unwatched: AtomicBool::new(false),
            no_window: AtomicBool::new(false),
            stage_requests_refused: AtomicU64::new(0),
            gates_asked: AtomicU64::new(0),
            restarts_asked: Mutex::new(Vec::new()),
            restarts_unposed: AtomicU64::new(0),
            service,
            handoff,
            followers: Arc::new(Followers::default()),
            #[cfg(test)]
            display_reads: AtomicU64::new(0),
            #[cfg(test)]
            device_found: Mutex::new(DeviceFound::default()),
        }
    }

    /// Follows the outputs: the service of `follower` is asked, off the image, each time an output
    /// is added, made anew (a restart, a device changed) or let go, each time its graph or its
    /// stage is another (`OutputRecord`), and each time one is published anew (its surface made,
    /// resized, or of another format); and once now, so that it reads the outputs there are.
    /// Several follow at once, each until it drops its lease.
    pub fn follow_outputs(&self, follower: t3dd_module::ServiceRequester) -> OutputFollow {
        self.followers.add(follower)
    }

    /// The followers of the outputs now, for the tests.
    #[cfg(test)]
    pub(crate) fn followers_count(&self) -> usize {
        self.followers.count()
    }

    /// Asks the service of the module, for the tests.
    #[cfg(test)]
    pub(crate) fn ask_service_for_tests(&self) {
        self.service.request();
    }

    /// Asks the restart of the output of `window`, after a failure (`after_failure`) or from
    /// outside: applied at the next service.
    pub fn ask_restart(&self, window: WindowId, after_failure: bool) {
        self.restarts_asked.locked().push((window, after_failure));
        self.service.request();
    }

    /// The outputs, locked.
    pub fn outputs(&self) -> std::sync::MutexGuard<'_, Vec<OutputRecord>> {
        self.outputs.locked()
    }
}

/// What the commands read of one output.
#[derive(Clone, Debug)]
pub struct OutputRecord {
    /// Its window.
    pub window: WindowId,
    /// Its shared state.
    pub shared: Arc<OutputShared>,
    /// Its stage, once added, and the generation of its place: where a module inscribes a consumer
    /// of the simulation for this window (`OutputBoard::add_consumer`). Another once the output is
    /// made again; kept through a graph replaced.
    pub stage: Option<(OutputId, u32)>,
    /// Its output of the graph of rendering, once open: where a module deposits its passes for
    /// this window (`RenderGraphs::sink`). Another once the output is made again.
    pub graph: Option<RenderOutputId>,
    /// Where that graph stands, for `present.output.list`.
    pub(crate) graph_facts: Option<GraphFacts>,
    /// Its restarts.
    pub restarts: RestartBook,
    /// The code that failed it last.
    pub failure: Option<t3dd_base::ErrorCode>,
    /// The entry of its window: the surfaces made for it, the card of its display, the ring of
    /// its notices, read as the command reads them.
    pub entry: Arc<WindowEntry>,
}

/// One output of a life.
struct Output {
    window: WindowId,
    shared: Arc<OutputShared>,
    entry: Arc<WindowEntry>,
    lease: Option<StageLease>,
    stage: Option<(OutputId, u32)>,
    /// The word by which that stage says its consumers failed the output.
    consumers_failed: Option<Arc<AtomicBool>>,
    /// Its output of the graph of rendering, open from before its stage to after its lease.
    graph: Option<OutputGraph>,
    thread: Option<DedicatedThread>,
    end: Arc<Mutex<Option<ThreadEnd>>>,
    restarts: RestartBook,
    failure: Option<t3dd_base::ErrorCode>,
    /// Its thread asked to stop and not seen ended yet, and what follows its end: no stage is
    /// posed and no thread started for it until then, so that two threads never present on one
    /// output.
    stopping: Option<AfterStop>,
    /// A restart after its failure posed by `present.output.run` and not applied yet: never
    /// posed twice.
    restart_posed: bool,
    /// What its period was last posed with by `Life::pose_periods`; `None` until then, or once
    /// its shared state is made anew: no stage is posed for it before.
    period_with: Option<PeriodKey>,
    /// The images in flight and their reason as last looked at, for `present.in_flight_changed`.
    in_flight_said: Option<(u32, InFlightReason)>,
}

/// What the period of an output is posed from: the cadence of fallback
/// (`present.fallback_refresh_hz`), the display of its window, and the version of the list of
/// the displays it was read at (`DisplayListView::version`). The same again, the
/// list is not read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct PeriodKey {
    fallback_hz: u32,
    display: Option<t3dd_platform::DisplayKey>,
    version: u64,
}

/// What follows a thread of presentation seen ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum EndFollow {
    /// A restart asked from outside.
    RestartFromOutside,
    /// The output starts again on a state of its own; `failed`, it stays failed (its stage
    /// refused).
    Fresh {
        /// Whether it stays failed.
        failed: bool,
    },
    /// The thread failed on its own: counted, restarted within the bound.
    Failed(t3dd_base::ErrorCode),
    /// Nothing said of its end.
    Nothing,
}

/// What follows the end `end` of a thread asked to stop by `stopping`, if it was: a stop asked
/// decides first, whatever the end (a thread stopped for a device changed that fails as it
/// goes is not a failure of the output); only a thread not asked to stop fails the output.
fn after_end(stopping: Option<AfterStop>, end: Option<ThreadEnd>) -> EndFollow {
    match (stopping, end) {
        (Some(AfterStop::Restart), _) => EndFollow::RestartFromOutside,
        (Some(AfterStop::StayFailed), _) => EndFollow::Fresh { failed: true },
        (Some(AfterStop::Fresh), _) | (None, Some(ThreadEnd::Asked)) => {
            EndFollow::Fresh { failed: false }
        }
        (None, Some(ThreadEnd::Failed(code))) => EndFollow::Failed(code),
        (None, None) => EndFollow::Nothing,
    }
}

/// What follows the end of a thread of presentation asked to stop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AfterStop {
    /// The output starts again on a state of its own at the next point of service.
    Fresh,
    /// The output stays failed: the board refused its stage.
    StayFailed,
    /// The output starts again, a restart asked from outside.
    Restart,
}

/// The state of one life of the module.
struct Life {
    opener: ModuleOpener,
    clock: MonotonicClock,
    shared: Arc<PresentShared>,
    base: PresentBaseSettings,
    output: PresentOutputSettings,
    /// What the final pass of each output reads (`present.final.*`).
    final_pass: PresentFinalSettings,
    /// How a painted image reaches each output (`present.painted.*`).
    painted: PresentPaintedSettings,
    /// When `auto` changes the images in flight (`present.in_flight.*`).
    in_flight: PresentInFlightSettings,
    account: MemoryAccount,
    name: NameId,
    failed: TopicEmitter,
    restarted: TopicEmitter,
    hdr_changed: TopicEmitter,
    mode_changed: TopicEmitter,
    in_flight_changed: TopicEmitter,
    /// The registry of the commands, through which the module poses `present.output.run` after a
    /// failure: off the image, at its point of service.
    commands: Arc<t3dd_command::Registry>,
    outputs: Vec<Output>,
    /// The device the outputs are on, weakly.
    device: Option<Weak<GpuDevice>>,
    /// The images in flight of all the outputs of that device, once one is posed.
    device_flight: Option<Arc<InFlight>>,
    /// A device refused for want of a watcher, never asked again while it is the module's.
    refused_device: Option<Weak<GpuDevice>>,
    /// The value of `present.layer_images` that waits for its surfaces to be made again
    /// (`RunningModule::settings_waiting`), and whether they are said made with it.
    layer_waiting: Option<Wait<LayerImagesChoice>>,
    /// The value of `present.thread_class` that waits for the threads of presentation to pose it
    /// on themselves, and whether they are said to hold it.
    class_waiting: Option<Wait<DedicatedClass>>,
    /// The value of `present.fallback_refresh_hz` that waits for the periods of the outputs to be
    /// posed with it, and whether the module is said reloaded.
    fallback_waiting: Option<Wait<u32>>,
    /// The displays read at each point of service, kept from one to the next: no allocation once
    /// the list is as long as the displays.
    displays: Vec<t3dd_platform::DisplayInfo>,
    /// The windows created, read at each point of service by `follow_outputs` and kept for
    /// `pose_periods`: one read of the list per service, its buffer kept from one to the next.
    views: Vec<t3dd_platform::WindowView>,
    /// The windows open, read at each point of service by `follow_outputs`: its buffer kept from
    /// one to the next, no allocation once as long as the windows.
    open: Vec<WindowId>,
}

/// A value of a setting of the module that waits for the reload of its target
/// (`RunningModule::settings_waiting`), and whether the target is said reloaded with it.
#[derive(Clone, Copy, Debug)]
struct Wait<T> {
    choice: T,
    said: bool,
}

impl<T: Copy + PartialEq> Wait<T> {
    /// The wait of `choice`, told after `before`: the same choice told again (a lot without
    /// the host, an installation) keeps what was said of it; another one is not said yet.
    fn told(before: Option<Self>, choice: T) -> Self {
        Self {
            choice,
            said: before.is_some_and(|wait| wait.said && wait.choice == choice),
        }
    }

    /// The choice that waits and is not said yet.
    fn unsaid(wait: Option<Self>) -> Option<T> {
        wait.filter(|wait| !wait.said).map(|wait| wait.choice)
    }
}

/// Says `handle`'s target reloaded through `opener`, for the value of `wait` not said yet:
/// noted said when the module's word is taken, so that it is said once per value.
fn say_reloaded<T: Copy>(opener: &ModuleOpener, handle: SettingRef, wait: &mut Option<Wait<T>>) {
    let said = target_of(handle).is_some_and(|target| opener.say_reloaded(target));
    if let Some(wait) = wait {
        wait.said = said;
    }
}

/// Whether an output holds what a value that waits for its thread asks: its thread runs
/// (`runs`) and holds `wanted` (`held`: the images of the layer its surface was made with, 0
/// before any; the class it posed), or its thread does not run — absent or stopping —, so that
/// its next thread takes it.
fn holds<T: PartialEq>(runs: bool, held: T, wanted: T) -> bool {
    !runs || held == wanted
}

/// The module prepared.
struct Prepared {
    life: Life,
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        let mut life = self.life;
        ctx.world
            .insert_resource(PresentState::new(Arc::clone(&life.shared)))
            .map_err(|error| refused(error.code()))?;
        output.resource(HeldResource::of::<PresentState>(STATE_RESOURCE));
        // Its outputs posed at once, without waiting for another event.
        life.opener.request_service();
        life.serve(ctx);
        Ok(Box::new(Running { life }))
    }
}

/// A step of the module refused by `code`.
fn refused(code: t3dd_base::ErrorCode) -> EngineError {
    EngineError::new(
        code,
        t3dd_base::message!(
            t3dd_base::joined_text!(
                "the module ",
                crate::MODULE_NAME.0,
                " could not take what it needs: {code}"
            ),
            code = code.as_str()
        ),
    )
}

/// The outputs of the module, as what gives an output its image to show reaches them at its
/// point of service, off the image: a clone of the shared state. `None`
/// when the module `present` is absent, off, or not installed in `world`.
pub fn present_outputs(world: &World) -> Option<Arc<PresentShared>> {
    world
        .resource::<PresentState>()
        .ok()
        .map(|state| Arc::clone(&state.shared))
}

/// The target the setting `handle` takes effect at the reload of, as its declaration writes it:
/// the surfaces for `present.layer_images`, the threads for `present.thread_class`, the module
/// for `present.fallback_refresh_hz`.
fn target_of(handle: SettingRef) -> Option<ReloadTarget> {
    let TakesEffect::Reload { target, .. } = handle.decl()?.takes_effect else {
        return None;
    };
    Some(target)
}

/// The module running.
struct Running {
    life: Life,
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
        if let Some(base) = value_as::<PresentBaseSettings>(values) {
            let fallback_before = self.life.fallback_hz();
            // The policy of the hidden windows says which of them take a share of the images in
            // flight.
            let in_flight_changed = self.life.base.images_in_flight != base.images_in_flight
                || self.life.base.occluded_policy != base.occluded_policy;
            self.life.base = base.clone();
            // The surfaces made from now on take the images of the layer of the images in flight
            // applied, by the value of `present.layer_images` that waits if one does; changed,
            // each surface made with others is made again by its thread, woken. The threads hold
            // the class of `present.thread_class` that waits if one does, else the one that runs.
            let layer_changed = self.life.pose_layer_images();
            let class_changed = self.life.pose_thread_class();
            // The periods of the outputs posed again at the next point of service, and the change
            // of the images in flight said there.
            if self.life.fallback_hz() != fallback_before || in_flight_changed {
                self.life.opener.request_service();
            }
            // Taken while the outputs run: each read at its next use, an image due or a turn of
            // its thread.
            for output in &self.life.outputs {
                let mode_changed = output.shared.mode_choice() != base.mode;
                output.shared.apply(base);
                if layer_changed || class_changed || mode_changed {
                    output.shared.wake();
                }
            }
        } else if let Some(output) = value_as::<PresentOutputSettings>(values) {
            self.life.output = output.clone();
        } else if let Some(final_pass) = value_as::<PresentFinalSettings>(values) {
            self.life.final_pass = final_pass.clone();
            for output in &self.life.outputs {
                output.shared.apply_final(final_pass);
            }
        } else if let Some(painted) = value_as::<PresentPaintedSettings>(values) {
            self.life.painted = painted.clone();
            for output in &self.life.outputs {
                output.shared.painted.apply(painted);
            }
        } else if let Some(in_flight) = value_as::<PresentInFlightSettings>(values) {
            self.life.in_flight = in_flight.clone();
            for output in &self.life.outputs {
                output.shared.apply_in_flight(in_flight);
            }
        }
    }

    fn settings_waiting(
        &mut self,
        set: &'static SettingSetDecl,
        field: FieldIndex,
        waiting: Option<&SettingValue>,
        _ctx: &mut ServiceContext<'_>,
    ) {
        if !core::ptr::eq(set, PresentBaseSettings::DECL) {
            return;
        }
        // The settings that wait, read by the set itself: a copy of the one that runs, the field
        // written. A value the set refuses waits as if none did. The same choice told again (a
        // lot without the host, an installation) keeps what was said of it.
        let next = waiting.and_then(|value| {
            let mut next = self.life.base.clone();
            next.write(field, value).ok().map(|()| next)
        });
        let life = &mut self.life;
        if field == PresentBaseSettings::LAYER_IMAGES.field {
            life.layer_waiting = next.map(|next| Wait::told(life.layer_waiting, next.layer_images));
            if life.pose_layer_images() {
                life.wake_outputs();
            }
            life.say_layer_if_made();
        } else if field == PresentBaseSettings::THREAD_CLASS.field {
            life.class_waiting = next.map(|next| Wait::told(life.class_waiting, next.thread_class));
            if life.pose_thread_class() {
                life.wake_outputs();
            }
            life.say_class_if_posed();
        } else if field == PresentBaseSettings::FALLBACK_REFRESH_HZ.field {
            life.fallback_waiting =
                next.map(|next| Wait::told(life.fallback_waiting, next.fallback_refresh_hz));
            // The periods posed with it at the next point of service, then said.
            life.opener.request_service();
        }
    }

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        self.life.serve(ctx);
        self.life.say_layer_if_made();
        self.life.say_class_if_posed();
        self.life.say_fallback_if_posed();
    }

    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        let Running { mut life } = *self;
        // Never a wait: each thread asked to stop and woken; it gives its surface to the main
        // thread, which destroys it; the windows stay open.
        let mut state = context.world().resource_mut::<RenderGraphState>().ok();
        for mut output in life.outputs.drain(..) {
            output.end(state.as_mut().map(|state| &mut state.graphs));
        }
        drop(state);
        life.shared.outputs().clear();
        // The followers are told the outputs are gone, so that each gives back what it made for
        // them.
        life.shared.followers.ask();
        context.remove_resource(STATE_RESOURCE);
    }
}

impl Life {
    /// The images of the layer the surfaces are made with: by the value of `present.layer_images`
    /// that waits for them if one does, else by the one that runs, for the most images in flight
    /// the choice applied gives: a switch of `auto` never makes a surface again.
    fn layer_images(&self) -> u32 {
        self.layer_waiting
            .map_or(self.base.layer_images, |wait| wait.choice)
            .images(self.base.images_in_flight.most_images())
    }

    /// Poses the images of the layer of the surfaces made from now on, and whether a value
    /// waits for them not said yet, for their threads: whether the number changed.
    fn pose_layer_images(&self) -> bool {
        let handoff = &self.shared.handoff;
        let layer_images = self.layer_images();
        let changed = layer_images != handoff.layer_images();
        handoff.set_layer_images(layer_images);
        self.pose_layer_awaited();
        changed
    }

    /// Poses, for the threads of the surfaces, whether a value of `present.layer_images` waits
    /// for them, not said yet.
    fn pose_layer_awaited(&self) {
        self.shared
            .handoff
            .set_layer_awaited(Wait::unsaid(self.layer_waiting).is_some());
    }

    /// Says the surfaces reloaded (`present.layer_images`, its target), once per value that
    /// waits, when every output whose thread runs holds a surface made with the images of the
    /// layer posed; an output without a thread, or whose thread stops, makes its next surface
    /// with them. Until then, each surface made asks the service of the module, which looks
    /// again.
    fn say_layer_if_made(&mut self) {
        if Wait::unsaid(self.layer_waiting).is_none() {
            return;
        }
        let made = self
            .every_running_output_holds(Handoff::layer_images, |output| output.entry.made_images());
        if !made {
            return;
        }
        say_reloaded(
            &self.opener,
            PresentBaseSettings::LAYER_IMAGES,
            &mut self.layer_waiting,
        );
        self.pose_layer_awaited();
    }

    /// Whether every output whose thread runs holds the value `wanted` reads from the handoff,
    /// each output's read by `held`; both read after a fence. The fence pairs with the one of the
    /// thread that makes a surface (`Handoff::surface_made_with`) or poses its class
    /// (`Handoff::class_posed_with`): the module wrote that a value waits, the thread wrote what
    /// it holds, each then reads the other's; the two fences keep both from reading the old one,
    /// so that a surface made, or a class posed, as the value began to wait is seen here or asks
    /// the service.
    fn every_running_output_holds<T: PartialEq + Copy>(
        &self,
        wanted: impl FnOnce(&Handoff) -> T,
        held: impl Fn(&Output) -> T,
    ) -> bool {
        fence(Ordering::SeqCst);
        let wanted = wanted(self.shared.handoff.as_ref());
        self.outputs
            .iter()
            .all(|output| holds(output.runs(), held(output), wanted))
    }

    /// Wakes the thread of each output: it reads what changed at its turn.
    fn wake_outputs(&self) {
        for output in &self.outputs {
            output.shared.wake();
        }
    }

    /// The class the threads of presentation hold: the value of `present.thread_class` that
    /// waits for them if one does, else the one that runs.
    fn thread_class(&self) -> DedicatedClass {
        self.class_waiting
            .map_or(self.base.thread_class, |wait| wait.choice)
    }

    /// Poses the class the threads hold from now on, and whether a value waits for them not said
    /// yet: whether the class changed. Each thread that holds another poses it on itself at its
    /// next turn without an image waiting.
    fn pose_thread_class(&self) -> bool {
        let handoff = &self.shared.handoff;
        let rank = crate::settings::class_rank(self.thread_class());
        let changed = rank != handoff.thread_class_rank();
        handoff.set_thread_class(rank);
        self.pose_class_awaited();
        changed
    }

    /// Poses, for the threads, whether a value of `present.thread_class` waits for them, not said
    /// yet.
    fn pose_class_awaited(&self) {
        self.shared
            .handoff
            .set_class_awaited(Wait::unsaid(self.class_waiting).is_some());
    }

    /// Says the threads reloaded (`present.thread_class`, its target), once per value that
    /// waits, when every output whose thread runs holds the class asked, posed by the thread on
    /// itself; an output without a thread, or whose thread stops, opens its next one at it. Until
    /// then, each thread that poses it asks the service of the module, which looks again.
    fn say_class_if_posed(&mut self) {
        if Wait::unsaid(self.class_waiting).is_none() {
            return;
        }
        let posed = self.every_running_output_holds(Handoff::thread_class_rank, |output| {
            output.shared.class_posed_rank()
        });
        if !posed {
            return;
        }
        say_reloaded(
            &self.opener,
            PresentBaseSettings::THREAD_CLASS,
            &mut self.class_waiting,
        );
        self.pose_class_awaited();
    }

    /// The cadence of the timer of an output whose display says none: the value of
    /// `present.fallback_refresh_hz` that waits if one does, else the one that runs; at least 1.
    fn fallback_hz(&self) -> u32 {
        self.fallback_waiting
            .map_or(self.base.fallback_refresh_hz, |wait| wait.choice)
            .max(1)
    }

    /// Says the module reloaded (`present.fallback_refresh_hz`, its target), once per value that
    /// waits, when the period of every output that has a stage was posed with it at a point of
    /// service (`pose_periods`): in force from the next refresh of its stage and the next
    /// acquisition of its thread. An output without a stage takes it as its stage is posed.
    fn say_fallback_if_posed(&mut self) {
        let Some(wanted) = Wait::unsaid(self.fallback_waiting).map(|hz| hz.max(1)) else {
            return;
        };
        let posed = self.outputs.iter().all(|output| {
            output
                .period_with
                .is_some_and(|key| key.fallback_hz == wanted)
                || (output.lease.is_none() && output.stage.is_none())
        });
        if posed {
            say_reloaded(
                &self.opener,
                PresentBaseSettings::FALLBACK_REFRESH_HZ,
                &mut self.fallback_waiting,
            );
        }
    }

    /// Poses the period of each output: of the display its window is on, else of the fastest
    /// display read, else of `present.fallback_refresh_hz` (`fallback_hz`). Written into its
    /// shared state, in force at the next refresh of its stage and the next acquisition of its
    /// thread: a stage never added again for it, no image lost. The list of the
    /// displays is read only when an output asks it: an output new or made anew, a
    /// window on another display, another cadence of fallback, or a list whose version moved
    /// since its period was posed (a display changed, its cadence comprised, under a window that
    /// stays on it; the notice `displays_changed` asks the service then). Nothing changed, nothing
    /// is read: one load of the version. A period is written only when it changes, and the list
    /// is kept from one service to the next (no allocation once as long as the displays). A list
    /// read while the main thread writes it (the list before given, or none when that one cannot
    /// be read either) poses nothing: every period and what it was posed with stay as they were,
    /// and the service is asked again, so that an empty list never gives a window the cadence of
    /// fallback. The display of each window read from the list `follow_outputs` read; a window
    /// the list skipped (busy for a moment) keeps the period it had, and `follow_outputs` asked
    /// the service again.
    fn pose_periods(&mut self, client: &WindowClient) {
        if self.outputs.is_empty() {
            return;
        }
        let fallback_hz = self.fallback_hz();
        // Read before the list: a change written between the two is seen at the next service.
        let version = client.displays().version();
        let key_of = |view: &WindowView| PeriodKey {
            fallback_hz,
            display: view.on_display,
            version,
        };
        let views = &self.views;
        let asked = self.outputs.iter().any(|output| {
            views
                .iter()
                .find(|view| view.id == output.window)
                .is_some_and(|view| output.period_with != Some(key_of(view)))
        });
        if !asked {
            return;
        }
        #[cfg(test)]
        self.shared.display_reads.fetch_add(1, Ordering::Relaxed);
        if client.displays().read(&mut self.displays) {
            self.opener.request_service();
            return;
        }
        let fallback = Rate::whole(fallback_hz);
        for output in &mut self.outputs {
            let Some(view) = self.views.iter().find(|view| view.id == output.window) else {
                continue;
            };
            let cadence = crate::source::cadence_of(&self.displays, view.on_display);
            let period = crate::source::period_of(cadence, fallback);
            output.shared.set_screen_says(cadence.is_some());
            if output.shared.period() != period {
                output.shared.set_period(period);
            }
            output.period_with = Some(key_of(view));
        }
    }

    /// The point of service: the windows and the device read, the outputs posed, followed,
    /// restarted or let go. Off the image; the device held only while building.
    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        let client = t3dd_platform::window_client(ctx.world);
        self.shared
            .no_window
            .store(client.is_none(), Ordering::Relaxed);
        let Some(client) = client else {
            return;
        };
        let handoff = &self.shared.handoff;
        if handoff.register_once()
            && client
                .register_line(Box::new(PresentLine::new(Arc::clone(handoff))))
                .is_err()
        {
            // Refused (the loop full of lines, or gone): tried again at the next point of
            // service, never marked registered.
            handoff.registration_failed();
        }
        handoff.serve_with(
            ctx.output.map(OutputBoard::image_requests),
            self.opener.service_requester(),
            self.layer_images(),
        );
        let device = t3dd_gpu::module_device(ctx.world);
        #[cfg(test)]
        let device = self.shared.device_found.locked().over(device);
        // The module is required: its state is there for as long as this one is served.
        let Ok(mut state) = ctx.world.resource_mut::<RenderGraphState>() else {
            return;
        };
        let graphs = &mut state.graphs;
        self.follow_device(device.as_ref(), graphs);
        let Some(board) = ctx.output else {
            self.shared.no_output_board.store(true, Ordering::Relaxed);
            self.publish(graphs);
            return;
        };
        self.shared.no_output_board.store(false, Ordering::Relaxed);
        self.take_restarts_asked(graphs);
        self.follow_outputs(&client, graphs);
        self.pose_periods(&client);
        if let Some(device) = device.as_ref().and_then(Weak::upgrade) {
            self.pose_outputs(&client, board, &device, graphs);
        }
        self.publish(graphs);
        // Served again at the next lot only for a cause that passes: a stage asked and not
        // answered yet, or a thread that ends and is not seen finished yet (its own ask of the
        // service may come before its end is seen). Every other cause asks the service itself
        // when it changes (a window created, an output to build again, a restart asked, a full
        // board), never by a look at each lot (D16).
        if self.outputs.iter().any(Output::awaits_a_passing_cause) {
            self.opener.request_service();
        }
    }

    /// Follows the device of the module `gpu`: changed or gone, every output lets its lease go
    /// and is made again on the device present.
    fn follow_device(&mut self, device: Option<&Weak<GpuDevice>>, graphs: &mut RenderGraphs) {
        self.shared
            .no_device
            .store(device.is_none(), Ordering::Relaxed);
        let same = |held: &Option<Weak<GpuDevice>>| match (held, device) {
            (Some(held), Some(device)) => Weak::ptr_eq(held, device),
            (None, None) => true,
            _ => false,
        };
        if !same(&self.device) {
            // Every thread on the device before stops; each output starts again on the device
            // present once its thread is seen ended.
            for output in &mut self.outputs {
                output.unpose(graphs);
                output.stop_thread(AfterStop::Fresh);
            }
            self.device = device.cloned();
            self.device_flight = None;
        }
        if !same(&self.refused_device) {
            self.refused_device = None;
            self.shared.device_unwatched.store(false, Ordering::Relaxed);
        }
    }

    /// The restarts asked by `present.output.run`, applied to their outputs: after a failure,
    /// counted against `present.output.max_restarts`, said by `present.output_restarted` and to
    /// the journal; from outside, a base for the count.
    fn take_restarts_asked(&mut self, graphs: &mut RenderGraphs) {
        let asked = core::mem::take(&mut *self.shared.restarts_asked.locked());
        for (window, after_failure) in asked {
            let Some(output) = self
                .outputs
                .iter_mut()
                .find(|output| output.window == window)
            else {
                continue;
            };
            let failed = output.shared.state() == OutputState::Failed;
            if after_failure {
                // Posed by the module after the end of its thread: none runs. Put aside (a thread
                // runs on it), the next failure poses its own: counted as a restart not posed. One
                // put aside by a restart from outside was counted there.
                if failed && output.thread.is_none() {
                    output.restart_after_failure(&self.opener, &self.base, &self.restarted, graphs);
                } else if core::mem::take(&mut output.restart_posed) {
                    self.shared.restarts_unposed.fetch_add(1, Ordering::Relaxed);
                }
            } else if failed && output.ask_restart() {
                output.restart_from_outside(
                    &self.opener,
                    &self.base,
                    &self.restarted,
                    &self.shared.restarts_unposed,
                    graphs,
                );
            }
        }
    }

    /// Poses `present.output.run` for the output of `window` after its failure (§3.7): applied
    /// at the next boundary of the commands. Whether it was posed; refused (the queue of the
    /// commands full), counted, the output left failed.
    fn pose_restart(
        commands: &t3dd_command::Registry,
        shared: &PresentShared,
        window: WindowId,
    ) -> bool {
        let args = format!("{{\"output\":\"{window}\",\"reason\":\"failure\"}}");
        let posed = shared.handoff.with_caller(commands, |source| {
            match commands.call(
                source,
                t3dd_command::CallRequest::json(
                    crate::commands::PresentOutputRunCommand::NAME,
                    &args,
                ),
            ) {
                t3dd_command::CallTicket::Queued(_) => true,
                t3dd_command::CallTicket::Ready(envelope) => envelope.error.is_none(),
            }
        });
        if !posed {
            shared.restarts_unposed.fetch_add(1, Ordering::Relaxed);
            t3dd_journal::journal!(
                warn,
                PRESENT_CHANNEL,
                "the restart of the output of the window {} could not be posed: it stays failed",
                window.raw()
            );
        }
        posed
    }

    /// Follows the outputs: the leases answered read, the threads ended handled, the outputs of
    /// windows gone let go. When the list skipped a window the loop was writing, each output
    /// absent from it reads its window alone: busy, it is open and keeps its output and its
    /// entry; any other answer (`window.stale_handle`) says it went, its output ended even while
    /// another window is skipped. The service is asked again: a new window skipped has its output
    /// at the next point of service.
    fn follow_outputs(&mut self, client: &WindowClient, graphs: &mut RenderGraphs) {
        let now = self.clock.now();
        let mut views = core::mem::take(&mut self.views);
        let partial = client.windows(&mut views) > 0;
        // A window its program draws in by a surface of its own takes no output.
        views.retain(|view| view.created && !view.own_surface);
        let mut open = core::mem::take(&mut self.open);
        open.clear();
        open.extend(views.iter().map(|view| view.id));
        // The list skipped a window the loop was writing as it was read: each output absent from
        // it reads its window alone, kept when busy (open, never gone), ended otherwise; the
        // module looks again at the next point of service. A full list: an absent window went.
        if partial {
            self.opener.request_service();
            for output in &self.outputs {
                if !open.contains(&output.window) && still_open(&client.window(output.window)) {
                    open.push(output.window);
                }
            }
        }
        let settings = &self.output;
        let opener = &self.opener;
        let base = &self.base;
        let failed = &self.failed;
        let restarted = &self.restarted;
        let commands = &self.commands;
        let shared_state = &self.shared;
        self.outputs.retain_mut(|output| {
            if let Some(state) = output.lease.as_mut().map(StageLease::state)
                && output.stage_answered(state)
            {
                output.unpose(graphs);
                failed.emit(output.failed_words(false, settings));
            }
            if output.shared.take_rebuild() {
                output.unpose(graphs);
            }
            let ended = output
                .thread
                .as_ref()
                .is_some_and(DedicatedThread::is_finished);
            if ended {
                output.thread = None;
                let end = output.end.locked().take();
                // The next thread of the output starts on a state of its own: the wakes of the
                // stage and of the line reach it, never the thread that ended (its place of
                // thread is written once).
                match after_end(output.stopping.take(), end) {
                    EndFollow::RestartFromOutside => {
                        output.restart_from_outside(
                            opener,
                            base,
                            restarted,
                            &shared_state.restarts_unposed,
                            graphs,
                        );
                    }
                    EndFollow::Fresh {
                        failed: stays_failed,
                    } => {
                        output.fresh(opener, base);
                        if stays_failed {
                            output.shared.set_state(OutputState::Failed);
                        }
                        output.unpose(graphs);
                    }
                    EndFollow::Failed(code) => {
                        output.failure = Some(code);
                        output.unpose(graphs);
                        // Said failed whatever follows; a restart within the bound is posed as
                        // the command `present.output.run`, which counts it as it applies.
                        output.shared.set_state(OutputState::Failed);
                        let after = output.restarts.may_restart(now, settings);
                        let follows = after == AfterFailure::Restart
                            && !output.restart_posed
                            && Self::pose_restart(commands, shared_state, output.window);
                        output.restart_posed |= follows;
                        failed.emit(output.failed_words(follows, settings));
                        t3dd_journal::journal!(
                            warn,
                            PRESENT_CHANNEL,
                            "the output of the window {} failed ({}): {} restarts counted of {}{}",
                            output.window.raw(),
                            code.as_str(),
                            output.restarts.counted(),
                            settings.max_restarts,
                            if follows {
                                ", a restart posed"
                            } else {
                                ", it stays failed"
                            }
                        );
                    }
                    EndFollow::Nothing => {}
                }
            }
            if open.contains(&output.window) {
                return true;
            }
            // The window went: its output with it.
            output.end(Some(&mut *graphs));
            false
        });
        self.shared.handoff.forget_closed(&open);
        for view in &views {
            let window = view.id;
            if !self.outputs.iter().any(|output| output.window == window) {
                // Hidden as its description says, read under the lock of the entries: a notice
                // of it before the entry is never lost. Busy now, or gone: looked at again at the
                // next point of service, as a window the list skipped.
                let Some(entry) = self.shared.handoff.entry(window, &|| {
                    client.window(window).ok().map(|now| now.occluded)
                }) else {
                    self.opener.request_service();
                    continue;
                };
                self.outputs.push(Output {
                    window,
                    shared: fresh_shared(window, &self.opener, &self.base),
                    entry,
                    lease: None,
                    stage: None,
                    consumers_failed: None,
                    graph: None,
                    thread: None,
                    end: Arc::new(Mutex::new(None)),
                    restarts: RestartBook::default(),
                    failure: None,
                    stopping: None,
                    restart_posed: false,
                    period_with: None,
                    in_flight_said: None,
                });
            }
        }
        self.views = views;
        self.open = open;
    }

    /// Opens the graph of each output that has none on `device`, poses its stage once its first
    /// form is ready, starts its thread, and follows the graphs it is given after.
    fn pose_outputs(
        &mut self,
        client: &WindowClient,
        board: &OutputBoard,
        device: &Arc<GpuDevice>,
        graphs: &mut RenderGraphs,
    ) {
        let Some(compiler) = board.graph_compiler() else {
            return;
        };
        if self
            .refused_device
            .as_ref()
            .is_some_and(|refused| refused.ptr_eq(&Arc::downgrade(device)))
        {
            return;
        }
        self.shared.gates_asked.fetch_add(1, Ordering::Relaxed);
        let access = match device.image_access() {
            Ok(access) => access,
            Err(error) => {
                self.refuse_device(device, error);
                return;
            }
        };
        let desk = GraphDesk {
            board,
            compiler: &compiler,
        };
        // Taken out for the loop, which starts threads through `self`; put back after.
        let mut outputs = core::mem::take(&mut self.outputs);
        // A window whose hiding pauses its images has none in flight: it takes no share.
        let pauses = self.base.occluded_policy == OccludedPolicy::Pause;
        let paused = |output: &Output| pauses && output.entry.occluded();
        let sharing = outputs
            .iter()
            .filter(|output| output.presents() && !paused(output))
            .count();
        let sharing = t3dd_base::saturated_u32(sharing);
        let capacity = device.images_in_flight_capacity();
        let flight = Arc::clone(
            self.device_flight
                .get_or_insert_with(|| Arc::new(InFlight::of_device(capacity))),
        );
        for (index, output) in outputs.iter_mut().enumerate() {
            if !output.presents() {
                continue;
            }
            // Its period not posed yet, its window busy for a moment (`follow_outputs` asked the
            // service again).
            if output.period_with.is_none() {
                continue;
            }
            // The images in flight of every output together held one under those the rings of the
            // device hold (request 195).
            // A paused window gets the share it takes once shown again: its first image may leave
            // before the next point of service.
            let sharing = sharing.saturating_add(u32::from(paused(output)));
            output
                .shared
                .set_device_capacity(capacity, sharing, &flight);
            output.shared.painted.follow_device(device);
            if output.consumers_failed() {
                // Its images lost in a row by a consumer: no form is at fault, another graph would
                // be fed the same way.
                self.graph_failed(output, crate::codes::CONSUMER_PANICKED, graphs);
                continue;
            }
            if let Err(code) = self.follow_graph(output, &desk, &access, device, graphs) {
                self.graph_failed(output, code, graphs);
                continue;
            }
            // No thread before its stage, which would ask a surface of a device not given.
            if output.lease.is_none() {
                continue;
            }
            if output.thread.is_none() {
                output.thread = self.start_thread(index, output, client, &access);
                if output.thread.is_some() {
                    output.restarts.started(self.clock.now());
                }
            }
        }
        self.outputs = outputs;
    }

    /// Brings the graph of `output` forward: opened when it is not, its stage added with its first
    /// graph once that one is ready, then followed.
    ///
    /// # Errors
    ///
    /// The code by which no form is left to draw: the output fails.
    fn follow_graph(
        &self,
        output: &mut Output,
        desk: &GraphDesk<'_>,
        access: &ImageAccess,
        device: &GpuDevice,
        graphs: &mut RenderGraphs,
    ) -> Result<(), t3dd_base::ErrorCode> {
        if output.graph.is_none() {
            // The window busy for a moment, no output made yet: `follow_outputs` asked the service
            // again.
            let Some(extent) = self.extent_of(output) else {
                return Ok(());
            };
            output.graph = Some(OutputGraph::open(
                graphs,
                &Opening {
                    shared: &output.shared,
                    access,
                    images_in_flight: device.images_in_flight_capacity(),
                    extent,
                    owner: self.opener.service_requester(),
                },
            )?);
        }
        let Some(graph) = output.graph.as_mut() else {
            return Ok(());
        };
        let _ = graphs.set_period(graph.id(), output.shared.period());
        match output.lease.as_mut() {
            // Its stage asked and not answered: nothing given meanwhile.
            Some(_) if output.stage.is_none() => Ok(()),
            Some(lease) => graph.follow(graphs, desk, lease, &output.shared),
            None => self.add_stage(output, desk.board, access, graphs),
        }
    }

    /// The extent the graph of `output` opens at: of the output its thread made, else of its
    /// window; a window without a size yet (reduced) opens at one texel, its thread writing the
    /// extent as it makes the output. `None` for a window the last read skipped.
    fn extent_of(&self, output: &Output) -> Option<[u32; crate::PAIR]> {
        let made = output.shared.output().map(|(_, size)| size);
        made.or_else(|| {
            self.views
                .iter()
                .find(|view| view.id == output.window)
                .map(|view| view.size_px)
        })
        .map(|size| size.map(|side| side.max(1)))
    }

    /// Asks the stage of `output` of `board` with its first graph, once ready; asked again at the
    /// next point of service when the board is full.
    ///
    /// # Errors
    ///
    /// The code the first form was refused by.
    fn add_stage(
        &self,
        output: &mut Output,
        board: &OutputBoard,
        access: &ImageAccess,
        graphs: &mut RenderGraphs,
    ) -> Result<(), t3dd_base::ErrorCode> {
        let Some(graph) = output.graph.as_mut() else {
            return Ok(());
        };
        let request = match graph.first.take() {
            Some(request) => request,
            None => {
                let Some(first) = graph.first_graph(graphs)? else {
                    return Ok(());
                };
                let outcome = graphs
                    .outcome_handle(graph.id())
                    .map_err(|error| error.code())?;
                let stage = PresentStage::new(
                    Arc::clone(&output.shared),
                    Arc::clone(&output.entry),
                    access.clone(),
                    outcome,
                );
                output.consumers_failed = Some(stage.consumers_failed());
                StageRequest {
                    // The scope of the settings of the stage: one per window.
                    name: output_name(output.window)?,
                    stage: Box::new(stage),
                    graph: first,
                }
            }
        };
        if let Some(compiler) = board.graph_compiler() {
            output
                .shared
                .set_conductor(board.image_requests().wake_handle(), compiler.clock());
        }
        match board.add_stage(request) {
            Ok(lease) => {
                output.lease = Some(lease);
                // Its thread runs on, its graph opened again after a failure: a run of its own.
                if output.thread.is_some() {
                    output.restarts.runs(self.clock.now());
                }
                output.entry.present_with(Some(access.clone()), None);
            }
            Err(request) => {
                graph.first = Some(request);
                self.shared
                    .stage_requests_refused
                    .fetch_add(1, Ordering::Relaxed);
                self.opener.request_service();
            }
        }
        Ok(())
    }

    /// The graph of `output` draws no more (`code`: no form left, or its images lost in a row by a
    /// consumer): a failure of the output, said by `present.output_failed`; within the bound of its
    /// restarts, said restarted, its graph opened again at the next point of service, its thread
    /// kept; past it, failed, its thread stopped.
    fn graph_failed(
        &self,
        output: &mut Output,
        code: t3dd_base::ErrorCode,
        graphs: &mut RenderGraphs,
    ) {
        output.unpose(graphs);
        let after = output.graph_refused(code, self.clock.now(), &self.output);
        let restarts = after == AfterFailure::Restart;
        self.failed
            .emit(output.failed_words(restarts, &self.output));
        if restarts {
            self.restarted.emit(output.restarted_words(true));
            t3dd_journal::journal!(
                warn,
                PRESENT_CHANNEL,
                "the graph of the output of the window {} failed ({}): opened again, restart {} of {}",
                output.window.raw(),
                code.as_str(),
                output.restarts.counted(),
                self.output.max_restarts
            );
            self.opener.request_service();
        }
    }

    /// A device refused for want of a watcher: noted, said once, never asked again while it is
    /// the module's.
    fn refuse_device(&mut self, device: &Arc<GpuDevice>, error: GpuError) {
        self.refused_device = Some(Arc::downgrade(device));
        self.shared.device_unwatched.store(true, Ordering::Relaxed);
        for output in &mut self.outputs {
            output.failure = Some(error.code());
            self.failed.emit(output.failed_words(false, &self.output));
        }
    }

    /// Starts the thread of presentation of `output`.
    fn start_thread(
        &self,
        index: usize,
        output: &Output,
        client: &WindowClient,
        access: &ImageAccess,
    ) -> Option<DedicatedThread> {
        let parts = PresentThreadParts {
            shared: Arc::clone(&output.shared),
            clock: self.clock,
            loan: Arc::clone(&output.entry.loan),
            access: access.clone(),
            entry: Arc::clone(&output.entry),
            handoff: Arc::clone(&self.shared.handoff),
            client: client.clone(),
            account: self.account,
            name: self.name,
            hdr_changed: Some(self.hdr_changed.clone()),
            mode_changed: Some(self.mode_changed.clone()),
            service: Some(self.opener.service_requester()),
        };
        let end = Arc::clone(&output.end);
        // Opened at the class the threads hold now, the one that waits if one does: a thread
        // opened while a value waits holds it from its first instruction.
        let class = self.thread_class();
        output
            .shared
            .set_class_posed(crate::settings::class_rank(class));
        let spec = DedicatedSpec {
            name: THREAD_NAME,
            role: DedicatedRole::Service,
            class: Some(class.class()),
            waited: false,
            stack_bytes: None,
            occupancy: CoreOccupancy::Sleeping,
        };
        let index = t3dd_base::saturated_u32(index);
        self.opener
            .spawn_dedicated_indexed(
                spec,
                index,
                Box::new(move |context| {
                    let ended = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
                        run(&parts, &|| context.should_stop(), &|class| {
                            context.pose_class(class.class());
                        })
                    }))
                    .unwrap_or(ThreadEnd::Failed(crate::codes::THREAD_PANICKED));
                    *end.locked() = Some(ended);
                }),
            )
            .ok()
    }

    /// Publishes the outputs for the commands.
    fn publish(&mut self, graphs: &RenderGraphs) {
        for output in &mut self.outputs {
            // The first look says nothing: no change is known before it.
            let now = output.shared.in_flight_effective();
            if output
                .in_flight_said
                .replace(now)
                .is_some_and(|said| said != now)
            {
                let (images, reason) = now;
                self.in_flight_changed.emit(event_words(
                    output.window,
                    u64::from(images),
                    u64::from(reason.byte()),
                ));
            }
        }
        let mut records = self.shared.outputs();
        // The followers are asked when the outputs are not those they read last time: one added,
        // made anew or let go, its graph opened again, where they deposit their passes, or its
        // stage answered or let go, where they inscribe their consumers.
        let mut changed = records.len() != self.outputs.len()
            || records
                .iter()
                .zip(&self.outputs)
                .any(|(record, output)| !output.is_as_read(record));
        // Or published anew: each word taken, so that the next look starts afresh.
        for output in &self.outputs {
            changed |= output.shared.take_republished();
            // An output made anew takes the settings of the final pass here; one that holds them
            // already changes nothing and asks nothing.
            output.shared.apply_final(&self.final_pass);
            output.shared.painted.apply(&self.painted);
            output.shared.apply_in_flight(&self.in_flight);
        }
        records.clear();
        records.extend(self.outputs.iter().map(|output| OutputRecord {
            window: output.window,
            shared: Arc::clone(&output.shared),
            stage: output.stage,
            graph: output.graph.as_ref().map(OutputGraph::id),
            graph_facts: output.graph.as_ref().map(|graph| graph.facts(graphs)),
            restarts: output.restarts,
            failure: output.failure,
            entry: Arc::clone(&output.entry),
        }));
        drop(records);
        if changed {
            self.shared.followers.ask();
        }
    }
}

impl Output {
    /// Whether it presents, or is about to: not failed, its thread not seen ended yet, nor its
    /// surface wanted back for good (the window closes, or the system took its surface). For
    /// another, nothing is posed and nothing started.
    fn presents(&self) -> bool {
        self.shared.state() != OutputState::Failed
            && self.stopping.is_none()
            && !self.entry.loan.wanted_back()
    }

    /// Whether what a follower holds on to is as `record` says it: its shared state, its graph and
    /// its stage.
    fn is_as_read(&self, record: &OutputRecord) -> bool {
        Arc::ptr_eq(&record.shared, &self.shared)
            && record.graph == self.graph.as_ref().map(OutputGraph::id)
            && record.stage == self.stage
    }

    /// Whether its thread runs: started, not asked to stop.
    fn runs(&self) -> bool {
        self.thread.is_some() && self.stopping.is_none()
    }

    /// Starts it again on a shared state of its own, its period posed again before its stage.
    fn fresh(&mut self, opener: &ModuleOpener, base: &PresentBaseSettings) {
        self.shared = fresh_shared(self.window, opener, base);
        self.period_with = None;
    }

    /// Lets its stage go, then closes its graph, whose forms are given back: both posed again at the
    /// next point of service.
    fn unpose(&mut self, graphs: &mut RenderGraphs) {
        self.lease = None;
        self.stage = None;
        self.consumers_failed = None;
        if let Some(graph) = self.graph.take() {
            graph.close(graphs);
        }
    }

    /// Whether its stage says its consumers failed it.
    fn consumers_failed(&self) -> bool {
        self.consumers_failed
            .as_ref()
            .is_some_and(|failed| failed.load(Ordering::Acquire))
    }

    /// Whether its stage is asked of the board and not answered yet: the one cause that passes
    /// for which the module is served again at the next lot.
    fn awaits_its_stage(&self) -> bool {
        self.lease.is_some() && self.stage.is_none()
    }

    /// Whether the module is served again at the next lot for it: its stage asked and not
    /// answered, a graph given and not exchanged, a contribution a full queue gave back, or its
    /// thread asked to stop, or said ended or failed, and not seen finished yet. All pass: a stage
    /// is answered, a graph is exchanged between two images, a thread ends within its bounded turn.
    fn awaits_a_passing_cause(&self) -> bool {
        self.awaits_its_stage()
            || self.graph.as_ref().is_some_and(OutputGraph::awaits)
            || self.thread.as_ref().is_some_and(|thread| {
                !thread.is_finished()
                    && (self.stopping.is_some()
                        || matches!(
                            self.shared.state(),
                            OutputState::Ended | OutputState::Failed
                        ))
            })
    }

    /// The graph of the output has no form left to draw (`code`) at `now`: counted as a failure of
    /// the output under `settings`. What follows: within the bound, opened again at the next point
    /// of service; past it, the output fails and its thread, which may run on, is asked to stop,
    /// the output staying failed after it until `present.output.run`.
    fn graph_refused(
        &mut self,
        code: t3dd_base::ErrorCode,
        now: t3dd_base::Nanos,
        settings: &PresentOutputSettings,
    ) -> AfterFailure {
        self.failure = Some(code);
        let after = self.restarts.failed(now, settings);
        if after == AfterFailure::StayFailed {
            self.shared.set_state(OutputState::Failed);
            self.stop_thread(AfterStop::StayFailed);
        }
        after
    }

    /// The words of `present.output_failed` for it: its window, its cause, the restarts
    /// counted, the bound of `settings`, whether a restart follows (`restart_follows`).
    fn failed_words(
        &self,
        restart_follows: bool,
        settings: &PresentOutputSettings,
    ) -> t3dd_command::EventPayload {
        output_words(
            self.window,
            [
                cause_of(self.failure),
                u64::from(self.restarts.counted()),
                u64::from(settings.max_restarts),
                u64::from(restart_follows),
            ],
        )
    }

    /// The words of `present.output_restarted` for it: its window, the cause of its failure, the
    /// restarts counted, every restart, whether after a failure (`after_failure`).
    fn restarted_words(&self, after_failure: bool) -> t3dd_command::EventPayload {
        output_words(
            self.window,
            [
                cause_of(self.failure),
                u64::from(self.restarts.counted()),
                u64::from(self.restarts.total),
                u64::from(after_failure),
            ],
        )
    }

    /// Starts the output again after its failure, by `present.output.run` (`reason = failure`):
    /// the restart counted against the bound, a state of its own, its stage posed at the next
    /// point of service; said by `restarted` and to the journal.
    fn restart_after_failure(
        &mut self,
        opener: &ModuleOpener,
        base: &PresentBaseSettings,
        restarted: &TopicEmitter,
        graphs: &mut RenderGraphs,
    ) {
        self.restarts.restarted_after_failure();
        self.restart_posed = false;
        self.unpose(graphs);
        self.fresh(opener, base);
        restarted.emit(self.restarted_words(true));
        t3dd_journal::journal!(
            warn,
            PRESENT_CHANNEL,
            "the output of the window {} starts again after its failure ({}): restart {}",
            self.window.raw(),
            self.failure.map_or("", |code| code.as_str()),
            self.restarts.counted()
        );
    }

    /// Asks its thread to stop and wakes it, `after` following its end; never a wait. Without a
    /// thread, nothing to stop.
    fn stop_thread(&mut self, after: AfterStop) {
        if let Some(thread) = &self.thread {
            thread.request_stop();
            // A restart asked or a refusal outranks a stop that only starts again.
            self.stopping = Some(match self.stopping {
                Some(before) if after == AfterStop::Fresh => before,
                _ => after,
            });
        }
        self.shared.wake();
    }

    /// Follows the answer `state` of the board to its stage: added, read; refused, the output
    /// fails and its thread, started meanwhile, is asked to stop, the output staying failed after
    /// it. Whether it failed now.
    fn stage_answered(&mut self, state: StageState) -> bool {
        match state {
            StageState::Added {
                output: id,
                generation,
            } => {
                self.stage = Some((id, generation));
                self.entry.present_with(self.entry.access(), Some(id));
                false
            }
            StageState::Refused(code) => {
                self.failure = Some(code);
                self.lease = None;
                self.shared.set_state(OutputState::Failed);
                self.stop_thread(AfterStop::StayFailed);
                true
            }
            StageState::Waiting => false,
        }
    }

    /// A restart asked from outside of the output, which failed: whether it starts again now.
    /// Its thread still running (its stage refused), it is asked to stop first, and the restart
    /// follows its end: two threads never present on one output.
    fn ask_restart(&mut self) -> bool {
        if self.thread.is_none() {
            return true;
        }
        self.stop_thread(AfterStop::Restart);
        false
    }

    /// Starts the output again, a restart asked from outside: a base for its count, a state of
    /// its own, its stage posed at the next point of service; said by `restarted`. A restart the
    /// module posed after a failure and not applied yet is put aside by it: counted in `unposed`.
    fn restart_from_outside(
        &mut self,
        opener: &ModuleOpener,
        base: &PresentBaseSettings,
        restarted: &TopicEmitter,
        unposed: &AtomicU64,
        graphs: &mut RenderGraphs,
    ) {
        self.restarts.asked_from_outside();
        if core::mem::take(&mut self.restart_posed) {
            unposed.fetch_add(1, Ordering::Relaxed);
        }
        self.unpose(graphs);
        self.fresh(opener, base);
        restarted.emit(self.restarted_words(false));
    }

    /// Ends the output, never waiting: its thread asked to stop and woken, it gives its surface
    /// to the main thread, which destroys it; its stage goes, then its graph is closed in `graphs`,
    /// `None` when their module went.
    fn end(&mut self, graphs: Option<&mut RenderGraphs>) {
        self.lease = None;
        if let Some((graph, graphs)) = self.graph.take().zip(graphs) {
            graph.close(graphs);
        }
        if let Some(thread) = &self.thread {
            thread.request_stop();
        }
        self.shared.wake();
        self.entry.present_with(None, None);
    }
}

/// Whether a window the list of the windows skipped is open still, by a read of it alone: a read
/// that crossed the writes of the loop (`window.busy`) is a window open, never one gone; any
/// other refusal (`window.stale_handle`) says it went.
fn still_open(read: &Result<t3dd_platform::WindowView, t3dd_platform::WindowError>) -> bool {
    match read {
        Ok(view) => view.created,
        Err(error) => error.code() == t3dd_platform::codes::BUSY,
    }
}

/// A shared state for the output of `window`: its service asked through `opener`, its pause when
/// hidden by `base`.
fn fresh_shared(
    window: WindowId,
    opener: &ModuleOpener,
    base: &PresentBaseSettings,
) -> Arc<OutputShared> {
    let shared = OutputShared::new(window).with_service(opener.service_requester());
    shared.apply(base);
    Arc::new(shared)
}

/// Fixed (format): the words of an event of an output after its window.
const OUTPUT_WORDS: usize = t3dd_command::EVENT_PAYLOAD_WORDS - 2;

/// The words of an event of an output: the slot and the generation of its window, then `values`.
pub(crate) fn output_words(
    window: WindowId,
    values: [u64; OUTPUT_WORDS],
) -> t3dd_command::EventPayload {
    let raw = window.raw();
    let [first, second, third, fourth] = values;
    [
        u64::from(raw.index()),
        u64::from(raw.generation().get()),
        first,
        second,
        third,
        fourth,
    ]
}

/// The words of an event of an output: the slot and the generation of its window, then two
/// values, the rest 0.
pub(crate) fn event_words(window: WindowId, first: u64, second: u64) -> t3dd_command::EventPayload {
    output_words(window, [first, second, 0, 0])
}

/// The number of the cause `failure` in an event: the rank of its code among the codes of
/// `present` plus one; 0 for none or for a code of another domain, which `present.status` says.
fn cause_of(failure: Option<t3dd_base::ErrorCode>) -> u64 {
    failure.map_or(0, |code| crate::codes::LIST.number_of(code))
}

#[cfg(test)]
mod layer_tests {
    use super::{LayerImagesChoice, Wait, holds};

    /// The same choice told again keeps what was said of it; another choice, or one told after
    /// nothing was said, is not said. Fault seen failing: every choice told starts unsaid (the
    /// surfaces said reloaded twice for one value).
    #[test]
    fn a_choice_told_again_keeps_what_was_said() {
        let said = Wait {
            choice: LayerImagesChoice::Three,
            said: true,
        };
        assert!(Wait::told(Some(said), LayerImagesChoice::Three).said);
        assert!(!Wait::told(Some(said), LayerImagesChoice::Two).said);
        let unsaid = Wait {
            said: false,
            ..said
        };
        assert!(!Wait::told(Some(unsaid), LayerImagesChoice::Three).said);
        assert!(!Wait::told(None, LayerImagesChoice::Three).said);
    }

    /// An output whose thread runs and has made no surface yet does not hold the value: it
    /// says it when its surface is made with it. One whose thread does not run makes its next
    /// surface with it. Fault seen failing: a surface not made yet counted as made.
    #[test]
    fn a_running_output_without_a_surface_is_not_made() {
        assert!(!holds(true, 0, 3));
        assert!(!holds(true, 2, 3));
        assert!(holds(true, 3, 3));
        assert!(holds(false, 0, 3));
        assert!(holds(false, 2, 3));
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_tasks::{NativeThreads, Scheduler, SchedulerConfig};
    use t3dd_topology::test_support::one_level_machine;

    use super::*;
    use crate::tests::test_name;

    /// The number of each code published never moves. Fault seen failing: two codes changed place.
    #[test]
    fn the_numbers_of_the_codes_do_not_move() {
        t3dd_base::test_support::codes_keep_their_numbers(
            &crate::codes::LIST,
            &[
                "present.unknown_output",
                "present.surface_refused",
                "present.thread_panicked",
                "present.node_panicked",
                "present.format_not_carried",
                "present.consumer_panicked",
            ],
        );
    }

    /// The cause of a failure is said by the rank of its code in the list plus one; 0 without a
    /// failure, and for a code of another domain. Fault seen failing: the rank said without the
    /// one more.
    #[test]
    fn a_cause_is_said_by_the_number_of_its_code() {
        for (code, wanted) in crate::codes::LIST.codes.iter().zip(1_u64..) {
            assert_eq!(cause_of(Some(**code)), wanted, "{code}");
        }
        assert_eq!(cause_of(Some(t3dd_base::codes::TEXT_INVALID)), 0);
        assert_eq!(cause_of(None), 0);
    }

    /// Fixed (test): the cores of the machine the scheduler runs on.
    const CORES: u16 = 4;

    /// An output of `window` whose thread, started on `scheduler`, runs until it is asked to stop.
    fn running_output(scheduler: &Scheduler, window: WindowId) -> Output {
        let handoff = Handoff::new(test_name());
        let thread = scheduler
            .spawn_dedicated(
                DedicatedSpec::sleeping_service(THREAD_NAME),
                Box::new(|context| {
                    while !context.should_stop() {
                        std::thread::park_timeout(TEST_PAUSE);
                    }
                }),
            )
            .unwrap_or_else(|error| panic!("a thread: {error}"));
        Output {
            window,
            shared: Arc::new(OutputShared::new(window)),
            entry: handoff.entry_for_tests(window, false),
            lease: None,
            stage: None,
            consumers_failed: None,
            graph: None,
            thread: Some(thread),
            end: Arc::new(Mutex::new(None)),
            restarts: RestartBook::default(),
            failure: None,
            stopping: None,
            restart_posed: false,
            period_with: None,
            in_flight_said: None,
        }
    }

    /// A scheduler for the threads of the tests.
    fn scheduler() -> Scheduler {
        Scheduler::start_with(
            &SchedulerConfig::for_tests(1, 1),
            &one_level_machine(CORES),
            Box::new(NativeThreads),
        )
        .unwrap_or_else(|error| panic!("a scheduler: {error}"))
    }

    /// Whether the thread of `output` ends within the patience of the tests; asked to stop after
    /// in any case, so that a failure leaves no thread behind.
    fn ends(output: &Output) -> bool {
        let thread = output.thread.as_ref().unwrap_or_else(|| panic!("a thread"));
        let ended = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || thread.is_finished());
        thread.request_stop();
        ended
    }

    /// Asks the thread of `output` to stop: whether it ended within the patience.
    fn stops(output: &Output) -> bool {
        if let Some(thread) = &output.thread {
            thread.request_stop();
        }
        ends(output)
    }

    fn window() -> WindowId {
        WindowId::from_raw(t3dd_base::test_support::handle_at(0))
    }

    /// The followers are asked once the stage of an output is answered, and once it is let go: a
    /// record read before says another stage, whatever its surface does. Fault: the stage left out
    /// of what is compared (a module inscribes its consumer only once the surface is published).
    #[test]
    fn a_stage_answered_or_let_go_is_told_to_the_followers() {
        let scheduler = scheduler();
        let mut output = running_output(&scheduler, window());
        let read = |output: &Output| OutputRecord {
            window: output.window,
            shared: Arc::clone(&output.shared),
            stage: output.stage,
            graph: None,
            graph_facts: None,
            restarts: output.restarts,
            failure: output.failure,
            entry: Arc::clone(&output.entry),
        };
        let before = read(&output);
        assert!(output.is_as_read(&before), "nothing changed yet");
        let added = StageState::Added {
            output: OutputId::from_raw(0),
            generation: 1,
        };
        assert!(!output.stage_answered(added));
        assert!(!output.is_as_read(&before), "the stage answered");
        let answered = read(&output);
        assert!(output.is_as_read(&answered), "read, nothing more to tell");
        output.stage = None;
        assert!(!output.is_as_read(&answered), "the stage let go");
        assert!(stops(&output), "the thread stopped");
    }

    /// The board refuses the stage of an output whose thread started meanwhile: the output fails,
    /// its thread is asked to stop, and the output stays failed after it. Fault seen failing: the
    /// refusal that writes `failed` and leaves the thread running (it presents on an output said
    /// failed, and a restart starts a second thread beside it).
    #[test]
    fn a_refused_stage_stops_its_thread() {
        let scheduler = scheduler();
        let mut output = running_output(&scheduler, window());
        assert!(output.stage_answered(StageState::Refused(crate::codes::UNKNOWN_OUTPUT)));
        let ended = ends(&output);
        assert!(ended, "the thread stopped");
        assert_eq!(output.shared.state(), OutputState::Failed);
        assert_eq!(
            output.stopping,
            Some(AfterStop::StayFailed),
            "nothing posed until its end is seen, then failed"
        );
    }

    /// A restart asked from outside of a failed output whose thread still runs stops that thread
    /// first, the restart following its end; without a thread, it starts at once. Fault seen
    /// failing: the restart that lets go of the handle of the thread without stopping it (two
    /// threads on one output).
    #[test]
    fn a_restart_asked_stops_the_thread_first() {
        let scheduler = scheduler();
        let mut output = running_output(&scheduler, window());
        assert!(!output.ask_restart(), "not at once: its thread runs");
        let ended = ends(&output);
        assert!(ended, "the thread stopped");
        assert!(output.thread.is_some(), "its end is followed, never let go");
        assert_eq!(output.stopping, Some(AfterStop::Restart));
        output.thread = None;
        assert!(output.ask_restart(), "without a thread, at once");
    }

    /// A thread asked to stop, or said ended, and not seen finished yet keeps the service of the
    /// module asked at each lot: its own ask, made as it ends, may come before its end is seen,
    /// and the output would never be posed again. Once seen finished, no more. Fault seen
    /// failing: the service asked again only for a stage not answered (the end of a thread
    /// seen by no point of service).
    #[test]
    fn a_thread_ending_keeps_the_service_asked() {
        let scheduler = scheduler();
        let mut output = running_output(&scheduler, window());
        assert!(
            !output.awaits_a_passing_cause(),
            "a thread that runs: nothing"
        );
        output.stopping = Some(AfterStop::Fresh);
        assert!(
            output.awaits_a_passing_cause(),
            "asked to stop, not finished"
        );
        output.stopping = None;
        output.shared.set_state(OutputState::Ended);
        assert!(output.awaits_a_passing_cause(), "said ended, not finished");
        assert!(stops(&output), "the thread stopped");
        assert!(!output.awaits_a_passing_cause(), "finished: nothing more");
    }

    /// A graph with no form left to draw is opened again at the next point of service, counted as a
    /// failure of the output, within `present.output.max_restarts`; past it, the output stays
    /// failed and its thread, which ran on, stops. Faults seen failing: the failure noted and
    /// nothing asked (the output never posed until another cause serves the module); past the
    /// bound, `failed` written and the thread left running (the module served at each lot for
    /// ever); each failure after a healthy run counted from nothing again (the bound never
    /// reached).
    #[test]
    fn a_graph_refused_is_opened_again_within_the_bound() {
        let scheduler = scheduler();
        let mut output = running_output(&scheduler, window());
        let settings = PresentOutputSettings::default();
        // Its thread started long ago and ran healthy: that run counts once, never at each
        // failure after it.
        output.restarts.started(t3dd_base::Nanos(0));
        let now = t3dd_base::Nanos(
            u64::from(settings.healthy_run_ms).saturating_mul(t3dd_base::NS_PER_MS),
        );
        for _ in 0..settings.max_restarts {
            assert_eq!(
                output.graph_refused(crate::codes::UNKNOWN_OUTPUT, now, &settings),
                AfterFailure::Restart
            );
        }
        assert_eq!(
            output.graph_refused(crate::codes::UNKNOWN_OUTPUT, now, &settings),
            AfterFailure::StayFailed,
            "the bound reached after a healthy run"
        );
        assert_eq!(output.shared.state(), OutputState::Failed, "past the bound");
        let thread = output.thread.as_ref().unwrap_or_else(|| panic!("a thread"));
        assert!(thread.watch().stop_requested(), "its thread asked to stop");
        // Asked to stop, not seen finished: the module is served again until it is. Read before
        // the end: false only once the thread finished.
        let awaits = output.awaits_a_passing_cause();
        assert!(awaits || thread.is_finished(), "its end awaited");
        // Its thread, which ran on, stops: the module is not served at each lot.
        let ended = ends(&output);
        assert!(ended, "the thread stopped");
        assert_eq!(output.stopping, Some(AfterStop::StayFailed));
        assert!(
            !output.awaits_a_passing_cause(),
            "its thread finished: nothing more asked"
        );
    }

    /// A window the list of the windows skipped because the loop was writing it as it was read
    /// is open: its output and its entry are kept; one the loop says gone is let go. Fault seen
    /// failing: every window missing from the list taken for gone (under load, an output ended
    /// and made again with its thread, its stage and its surface, at a resize: the test
    /// `resize_never_waits_for_gpu_idle` waited for ever on the output before).
    #[test]
    fn a_window_read_busy_is_open_still() {
        let refusal = |code| {
            Err(t3dd_platform::WindowError::new(
                code,
                t3dd_base::message!("a refusal of the tests"),
            ))
        };
        assert!(still_open(&refusal(t3dd_platform::codes::BUSY)), "busy");
        assert!(
            !still_open(&refusal(t3dd_platform::codes::STALE_HANDLE)),
            "gone"
        );
    }

    /// A thread asked to stop decides what follows its end whatever the end: stopped for a device
    /// changed, a thread that fails as it goes starts again fresh, never counted a failure of the
    /// output. Fault seen failing: the failure of the thread read before the stop asked (a
    /// restart counted, `present.output_failed` said, for a device changed).
    #[test]
    fn a_stop_asked_decides_before_the_end_of_the_thread() {
        let code = crate::codes::THREAD_PANICKED;
        assert_eq!(
            after_end(Some(AfterStop::Fresh), Some(ThreadEnd::Failed(code))),
            EndFollow::Fresh { failed: false }
        );
        assert_eq!(
            after_end(Some(AfterStop::StayFailed), Some(ThreadEnd::Failed(code))),
            EndFollow::Fresh { failed: true }
        );
        assert_eq!(
            after_end(Some(AfterStop::Restart), Some(ThreadEnd::Asked)),
            EndFollow::RestartFromOutside
        );
        assert_eq!(
            after_end(None, Some(ThreadEnd::Failed(code))),
            EndFollow::Failed(code)
        );
        assert_eq!(
            after_end(None, Some(ThreadEnd::Asked)),
            EndFollow::Fresh { failed: false }
        );
    }
}

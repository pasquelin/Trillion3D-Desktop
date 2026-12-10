//! The module `present` (`docs/design/presentation.md` §3.3, §3.6, §3.7; amendment 23 lines 1 to
//! 8): one output per window it shows images on, each with its stage, the graph of its image, its
//! thread of presentation and its surface.
//!
//! **Its point of service**, off the image, at node S3: it reaches the windows through the client
//! of the module `window` and the device through the module `gpu` (`module_device`), holds the
//! device only while it builds, and lets it go before the end of the service; for each window
//! without an output, it takes the gate of the image of the device and a case of the tapes, builds
//! the graph of the output, compiles it by the board of the outputs, deposits the stage there
//! (`OutputBoard::add_stage`) and keeps its lease, then starts the thread of presentation. A
//! device that changes or goes rebuilds every output; a device without a watcher is noted and
//! never asked again until another comes; a board full asks again at the next service.
//!
//! **Its stop** never waits: each thread of presentation is asked to stop and woken; it gives its
//! surface to the main thread, which destroys it; the windows stay open. The line of the main
//! thread and the cases of the loans are kept by the host from one life to the next.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use t3dd_alloc::{MemoryAccount, TrimReport, TrimScope};
use t3dd_base::{EngineError, HasErrorCode, MonotonicClock, NanoDuration, Rate};
use t3dd_collections::NameId;
use t3dd_ecs::World;
use t3dd_frame::conductor::{OutputBoard, StageLease, StageRequest, StageState};
use t3dd_gpu::{GpuDevice, GpuError, ImageAccess, ImageTapesSlot};
use t3dd_module::{
    HeldResource, ModuleDeclarations, ModuleDefinition, ModuleOpener, PrepareContext,
    PreparedModule, RunningModule, ServiceContext, StartOutput, StopContext, TopicEmitter,
};
use t3dd_platform::{WindowClient, WindowId};
use t3dd_reflect::value_as;
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue};
use t3dd_tasks::{CoreOccupancy, DedicatedRole, DedicatedSpec, DedicatedThread};

use crate::commands::{self, PresentState, STATE_RESOURCE};
use crate::handoff::{Handoff, PresentLine, WindowEntry};
use crate::restart::{AfterFailure, RestartBook};
use crate::settings::{PresentBaseSettings, PresentOutputSettings};
use crate::stage::{OutputShared, OutputState, PresentStage, build_graph};
use crate::thread::{PresentThreadParts, ThreadEnd, run};

/// Fixed (format): the name a project takes the module under, as its manifest writes it.
pub const MODULE_NAME: t3dd_base::ModuleName = t3dd_base::ModuleName("present");

/// Fixed (format): the name of the threads of presentation, `t3dd-present-<n>` in the list.
const THREAD_NAME: &str = "t3dd-present";

/// Fixed (format): the start of the name of the stage of a window, its slot after it.
const STAGE_PREFIX: &str = "present_window_";

/// Fixed (format): the name of the outputs and their surfaces, as the lists of the card say it.
const OUTPUT_NAME: &str = "present.output";

/// Fixed (format): the account of the memory of the outputs.
const ACCOUNT: &str = "present.outputs";

/// The sets of settings of the module, in the order they are declared.
const SETTING_SETS: &[&SettingSetDecl] = &[PresentBaseSettings::DECL, PresentOutputSettings::DECL];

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
        declared.error_codes(crate::codes::LIST.codes);
        declared.resources(&commands::PRESENT_RESOURCES);
        declared.commands(&commands::SET);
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
        let opener = context.opener().clone();
        let shared = Arc::new(PresentShared::new(opener.service_requester()));
        Ok(Box::new(Prepared {
            life: Life {
                opener,
                clock: context.clock(),
                handoff,
                shared,
                base,
                output,
                account,
                name,
                failed,
                restarted,
                hdr_changed,
                outputs: Vec::new(),
                device: None,
                refused_device: None,
            },
        }))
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
    /// The restarts asked from outside, by window, waiting for the next service.
    restarts_asked: Mutex<Vec<WindowId>>,
    service: t3dd_module::ServiceRequester,
}

impl PresentShared {
    /// The shared state over the requester of the service of the module.
    fn new(service: t3dd_module::ServiceRequester) -> Self {
        Self {
            outputs: Mutex::new(Vec::new()),
            no_output_board: AtomicBool::new(false),
            no_device: AtomicBool::new(false),
            device_unwatched: AtomicBool::new(false),
            no_window: AtomicBool::new(false),
            stage_requests_refused: AtomicU64::new(0),
            gates_asked: AtomicU64::new(0),
            restarts_asked: Mutex::new(Vec::new()),
            service,
        }
    }

    /// Asks the service of the module, for the tests.
    #[cfg(test)]
    pub(crate) fn ask_service_for_tests(&self) {
        self.service.request();
    }

    /// Asks the restart of the output of `window`, from outside: applied at the next service.
    pub fn ask_restart(&self, window: WindowId) {
        self.restarts_asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(window);
        self.service.request();
    }

    /// The outputs, locked.
    pub fn outputs(&self) -> std::sync::MutexGuard<'_, Vec<OutputRecord>> {
        self.outputs.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What the commands read of one output.
#[derive(Clone, Debug)]
pub struct OutputRecord {
    /// Its window.
    pub window: WindowId,
    /// Its shared state.
    pub shared: Arc<OutputShared>,
    /// Its stage, once added: its number and generation.
    pub stage: Option<(u16, u32)>,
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
    stage: Option<(u16, u32)>,
    thread: Option<DedicatedThread>,
    end: Arc<Mutex<Option<ThreadEnd>>>,
    restarts: RestartBook,
    failure: Option<t3dd_base::ErrorCode>,
    /// Its thread asked to stop and not seen ended yet: no stage is posed and no thread started
    /// for it until then, so that two threads never present on one output.
    stopping: bool,
    /// What follows the end of its thread when it was asked to stop.
    after_stop: AfterStop,
}

/// What follows the end of a thread of presentation asked to stop.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum AfterStop {
    /// The output starts again on a state of its own at the next point of service.
    #[default]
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
    handoff: Arc<Handoff>,
    shared: Arc<PresentShared>,
    base: PresentBaseSettings,
    output: PresentOutputSettings,
    account: MemoryAccount,
    name: NameId,
    failed: TopicEmitter,
    restarted: TopicEmitter,
    hdr_changed: TopicEmitter,
    outputs: Vec<Output>,
    /// The device the outputs are on, weakly.
    device: Option<Weak<GpuDevice>>,
    /// A device refused for want of a watcher, never asked again while it is the module's.
    refused_device: Option<Weak<GpuDevice>>,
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
        output.resource(HeldResource {
            name: STATE_RESOURCE,
            remove: remove_state,
        });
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
            "the module present could not take what it needs: {code}",
            code = code.as_str()
        ),
    )
}

/// Takes the state of the module out of `world`.
fn remove_state(world: &mut World) -> bool {
    matches!(world.remove_resource::<PresentState>(), Ok(Some(_)))
}

/// The module running.
struct Running {
    life: Life,
}

impl RunningModule for Running {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        values: &dyn SettingSetValue,
        _ctx: &mut ServiceContext<'_>,
    ) {
        if let Some(base) = value_as::<PresentBaseSettings>(values) {
            self.life.base = base.clone();
            // Taken while the outputs run: each read at its next use, an image due or a turn of
            // its thread.
            for output in &self.life.outputs {
                output.shared.apply(base);
            }
        } else if let Some(output) = value_as::<PresentOutputSettings>(values) {
            self.life.output = output.clone();
        }
    }

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        self.life.serve(ctx);
    }

    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        let Running { mut life } = *self;
        // Never a wait: each thread asked to stop and woken; it gives its surface to the main
        // thread, which destroys it; the windows stay open.
        for output in life.outputs.drain(..) {
            output.end();
        }
        life.shared.outputs().clear();
        context.remove_resource(STATE_RESOURCE);
    }
}

impl Life {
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
        if self.handoff.register_once()
            && client
                .register_line(Box::new(PresentLine::new(Arc::clone(&self.handoff))))
                .is_err()
        {
            // Refused (the loop full of lines, or gone): tried again at the next point of
            // service, never marked registered.
            self.handoff.registration_failed();
        }
        self.handoff.serve_with(
            ctx.output.map(OutputBoard::image_requests),
            self.opener.service_requester(),
            self.base
                .layer_images
                .images(self.base.images_in_flight.images()),
        );
        let device = t3dd_gpu::module_device(ctx.world);
        self.follow_device(device.as_ref());
        let Some(board) = ctx.output else {
            self.shared.no_output_board.store(true, Ordering::Relaxed);
            self.publish();
            return;
        };
        self.shared.no_output_board.store(false, Ordering::Relaxed);
        self.take_restarts_asked();
        self.follow_outputs(&client);
        if let Some(device) = device.as_ref().and_then(Weak::upgrade) {
            self.pose_outputs(&client, board, &device);
        }
        self.publish();
        // Served again at the next lot only for a cause that passes: a stage asked and not
        // answered yet. Every other cause asks the service itself when it changes (a window
        // created, a thread ended, an output to build again, a restart asked, a full board),
        // never by a look at each lot (D16).
        if self.outputs.iter().any(Output::awaits_its_stage) {
            self.opener.request_service();
        }
    }

    /// Follows the device of the module `gpu`: changed or gone, every output lets its lease go
    /// and is made again on the device present.
    fn follow_device(&mut self, device: Option<&Weak<GpuDevice>>) {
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
                output.unpose();
                output.stop_thread(AfterStop::Fresh);
            }
            self.device = device.cloned();
        }
        if !same(&self.refused_device) {
            self.refused_device = None;
            self.shared.device_unwatched.store(false, Ordering::Relaxed);
        }
    }

    /// The restarts asked from outside, applied to their outputs.
    fn take_restarts_asked(&mut self) {
        let asked = core::mem::take(
            &mut *self
                .shared
                .restarts_asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        for window in asked {
            if let Some(output) = self
                .outputs
                .iter_mut()
                .find(|output| output.window == window)
                && output.shared.state() == OutputState::Failed
                && output.ask_restart()
            {
                output.restart_from_outside(&self.opener, &self.base, &self.restarted);
            }
        }
    }

    /// Follows the outputs: the leases answered read, the threads ended handled, the outputs of
    /// windows gone let go.
    fn follow_outputs(&mut self, client: &WindowClient) {
        let now = self.clock.now();
        let mut open = Vec::new();
        client.windows(&mut open);
        let open: Vec<WindowId> = open
            .iter()
            .filter(|view| view.created)
            .map(|view| view.id)
            .collect();
        let settings = &self.output;
        let opener = &self.opener;
        let base = &self.base;
        let failed = &self.failed;
        let restarted = &self.restarted;
        self.outputs.retain_mut(|output| {
            if let Some(state) = output.lease.as_mut().map(StageLease::state)
                && output.stage_answered(state)
            {
                failed.emit(event_words(
                    output.window,
                    0,
                    u64::from(output.restarts.counted()),
                ));
            }
            if output.shared.take_rebuild() {
                output.unpose();
            }
            let ended = output
                .thread
                .as_ref()
                .is_some_and(DedicatedThread::is_finished);
            if ended {
                output.thread = None;
                output.stopping = false;
                let end = output
                    .end
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take();
                // The next thread of the output starts on a state of its own: the wakes of the
                // stage and of the line reach it, never the thread that ended (its place of
                // thread is written once).
                let after = core::mem::take(&mut output.after_stop);
                if after == AfterStop::Restart {
                    output.restart_from_outside(opener, base, restarted);
                } else if after == AfterStop::StayFailed {
                    output.shared = fresh_shared(output.window, opener, base);
                    output.shared.set_state(OutputState::Failed);
                    output.unpose();
                } else if end == Some(ThreadEnd::Asked) {
                    output.shared = fresh_shared(output.window, opener, base);
                    output.unpose();
                } else if let Some(ThreadEnd::Failed(code)) = end {
                    output.failure = Some(code);
                    output.unpose();
                    let after = output.restarts.failed(now, settings);
                    failed.emit(event_words(
                        output.window,
                        u64::from(after == AfterFailure::Restart),
                        u64::from(output.restarts.counted()),
                    ));
                    if after == AfterFailure::Restart {
                        output.shared = fresh_shared(output.window, opener, base);
                        restarted.emit(event_words(
                            output.window,
                            1,
                            u64::from(output.restarts.total),
                        ));
                    }
                }
            }
            if open.contains(&output.window) {
                return true;
            }
            // The window went: its output with it.
            output.end();
            false
        });
        self.handoff.forget_closed(&open);
        for window in open {
            if !self.outputs.iter().any(|output| output.window == window) {
                let entry = self.handoff.entry(window);
                self.outputs.push(Output {
                    window,
                    shared: fresh_shared(window, &self.opener, &self.base),
                    entry,
                    lease: None,
                    stage: None,
                    thread: None,
                    end: Arc::new(Mutex::new(None)),
                    restarts: RestartBook::default(),
                    failure: None,
                    stopping: false,
                    after_stop: AfterStop::Fresh,
                });
            }
        }
    }

    /// Poses the stage and starts the thread of each output that has none, on `device`.
    fn pose_outputs(
        &mut self,
        client: &WindowClient,
        board: &OutputBoard,
        device: &Arc<GpuDevice>,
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
        let mut displays = Vec::new();
        client.displays().read(&mut displays);
        let fallback = Rate::whole(self.base.fallback_refresh_hz.max(1));
        // Taken out for the loop, which starts threads through `self`; put back after.
        let mut outputs = core::mem::take(&mut self.outputs);
        for (index, output) in outputs.iter_mut().enumerate() {
            // Failed, or its thread not seen ended yet, or its surface wanted back for good (the
            // window closes, or the system took its surface): nothing posed, nothing started.
            if output.shared.state() == OutputState::Failed
                || output.stopping
                || output.entry.loan.wanted_back()
            {
                continue;
            }
            let Ok(view) = client.window(output.window) else {
                continue;
            };
            let period = period_of(&displays, view.on_display, fallback);
            if output.lease.is_none() && output.stage.is_none() {
                // Refused, the code is said by `present.status`, and asked again at the next
                // point of service.
                let built = ImageTapesSlot::new(&access, 0)
                    .map_err(|error| error.code())
                    .and_then(|slot| {
                        build_graph(&compiler, &output.shared, &access, &slot)
                            .map(|graph| (slot, graph))
                    });
                let (slot, graph) = match built {
                    Ok(built) => built,
                    Err(code) => {
                        output.failure = Some(code);
                        continue;
                    }
                };
                #[cfg(test)]
                output.shared.keep_slot_for_tests(&slot);
                let stage = PresentStage::new(
                    Arc::clone(&output.shared),
                    Arc::clone(&output.entry),
                    access.clone(),
                    slot,
                    period,
                );
                // The scope of the settings of the stage: one per window.
                let Ok(name) = t3dd_base::NameKey::new(&format!(
                    "{STAGE_PREFIX}{}",
                    output.window.raw().index()
                )) else {
                    continue;
                };
                match board.add_stage(StageRequest {
                    name,
                    stage: Box::new(stage),
                    graph,
                }) {
                    Ok(lease) => {
                        output.lease = Some(lease);
                        output.entry.present_with(Some(access.clone()), None);
                    }
                    Err(_) => {
                        // The board full: asked again at the next point of service, and no
                        // thread meanwhile, which would ask a surface of a device not given.
                        self.shared
                            .stage_requests_refused
                            .fetch_add(1, Ordering::Relaxed);
                        self.opener.request_service();
                        continue;
                    }
                }
            }
            if output.thread.is_none() {
                output.thread = self.start_thread(index, output, client, &access, period);
                if output.thread.is_some() {
                    output.restarts.started(self.clock.now());
                }
            }
        }
        self.outputs = outputs;
    }

    /// A device refused for want of a watcher: noted, said once, never asked again while it is
    /// the module's.
    fn refuse_device(&mut self, device: &Arc<GpuDevice>, error: GpuError) {
        self.refused_device = Some(Arc::downgrade(device));
        self.shared.device_unwatched.store(true, Ordering::Relaxed);
        for output in &mut self.outputs {
            output.failure = Some(error.code());
            self.failed.emit(event_words(
                output.window,
                0,
                u64::from(output.restarts.counted()),
            ));
        }
    }

    /// Starts the thread of presentation of `output`.
    fn start_thread(
        &self,
        index: usize,
        output: &Output,
        client: &WindowClient,
        access: &ImageAccess,
        period: NanoDuration,
    ) -> Option<DedicatedThread> {
        let parts = PresentThreadParts {
            shared: Arc::clone(&output.shared),
            loan: Arc::clone(&output.entry.loan),
            access: access.clone(),
            entry: Arc::clone(&output.entry),
            handoff: Arc::clone(&self.handoff),
            client: client.clone(),
            period,
            account: self.account,
            name: self.name,
            desc: Some(self.handoff.surface_desc([0, 0])),
            hdr_changed: Some(self.hdr_changed.clone()),
        };
        let end = Arc::clone(&output.end);
        let spec = DedicatedSpec {
            name: THREAD_NAME,
            role: DedicatedRole::Service,
            class: Some(self.base.thread_class.class()),
            stack_bytes: None,
            occupancy: CoreOccupancy::Sleeping,
        };
        let index = u32::try_from(index).unwrap_or(u32::MAX);
        self.opener
            .spawn_dedicated_indexed(
                spec,
                index,
                Box::new(move |context| {
                    let ended = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
                        run(&parts, &|| context.should_stop())
                    }))
                    .unwrap_or(ThreadEnd::Failed(crate::codes::THREAD_PANICKED));
                    *end.lock().unwrap_or_else(PoisonError::into_inner) = Some(ended);
                }),
            )
            .ok()
    }

    /// Publishes the outputs for the commands.
    fn publish(&self) {
        let mut records = self.shared.outputs();
        records.clear();
        records.extend(self.outputs.iter().map(|output| OutputRecord {
            window: output.window,
            shared: Arc::clone(&output.shared),
            stage: output.stage,
            restarts: output.restarts,
            failure: output.failure,
            entry: Arc::clone(&output.entry),
        }));
    }
}

impl Output {
    /// Lets its stage go: posed again at the next point of service.
    fn unpose(&mut self) {
        self.lease = None;
        self.stage = None;
    }

    /// Whether its stage is asked of the board and not answered yet: the one cause that passes
    /// for which the module is served again at the next lot.
    fn awaits_its_stage(&self) -> bool {
        self.lease.is_some() && self.stage.is_none()
    }

    /// Asks its thread to stop and wakes it, `after` following its end; never a wait. Without a
    /// thread, nothing to stop.
    fn stop_thread(&mut self, after: AfterStop) {
        if let Some(thread) = &self.thread {
            thread.request_stop();
            self.stopping = true;
            // A restart asked or a refusal outranks a stop that only starts again.
            if after != AfterStop::Fresh || self.after_stop == AfterStop::Fresh {
                self.after_stop = after;
            }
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
                self.stage = Some((id.to_raw(), generation));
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
    /// its own, its stage posed at the next point of service; said by `restarted`.
    fn restart_from_outside(
        &mut self,
        opener: &ModuleOpener,
        base: &PresentBaseSettings,
        restarted: &TopicEmitter,
    ) {
        self.restarts.asked_from_outside();
        self.unpose();
        self.shared = fresh_shared(self.window, opener, base);
        restarted.emit(event_words(self.window, 0, u64::from(self.restarts.total)));
    }

    /// Ends the output, never waiting: its thread asked to stop and woken, it gives its surface
    /// to the main thread, which destroys it; its stage goes as the output drops.
    fn end(&self) {
        if let Some(thread) = &self.thread {
            thread.request_stop();
        }
        self.shared.wake();
        self.entry.present_with(None, None);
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

/// The period of the display `on`, or of the fastest display read when the window says none, or
/// of `fallback` (`present.fallback_refresh_hz`) when no display says its cadence: an output is
/// never left without a timer.
fn period_of(
    displays: &[t3dd_platform::DisplayInfo],
    on: Option<t3dd_platform::DisplayKey>,
    fallback: Rate,
) -> NanoDuration {
    let rate = on
        .and_then(|key| displays.iter().find(|display| display.key == key))
        .and_then(|display| display.nominal)
        .or_else(|| {
            displays
                .iter()
                .filter_map(|display| display.nominal)
                .min_by_key(|rate| rate.instant_ns(1))
        })
        .unwrap_or(fallback);
    let period_of = |rate: Rate| u64::try_from(rate.instant_ns(1)).ok().filter(|ns| *ns > 0);
    NanoDuration(
        period_of(rate)
            .or_else(|| period_of(fallback))
            .unwrap_or(u64::MAX),
    )
}

/// The words of an event of an output: the slot and the generation of its window, then two
/// values.
fn event_words(
    window: WindowId,
    first: u64,
    second: u64,
) -> [u64; t3dd_command::EVENT_PAYLOAD_WORDS] {
    let raw = window.raw();
    let mut words = [0; t3dd_command::EVENT_PAYLOAD_WORDS];
    words[0] = u64::from(raw.index());
    words[1] = u64::from(raw.generation().get());
    words[2] = first;
    words[3] = second;
    words
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;

    use t3dd_base::RawHandle;
    use t3dd_base::test_support::until_within;
    use t3dd_tasks::{NativeThreads, Scheduler, SchedulerConfig};
    use t3dd_topology::test_support::one_level_machine;

    use super::*;
    use crate::tests::{LOOK, PATIENCE, test_name};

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
                        std::thread::park_timeout(LOOK);
                    }
                }),
            )
            .unwrap_or_else(|error| panic!("a thread: {error}"));
        Output {
            window,
            shared: Arc::new(OutputShared::new(window)),
            entry: handoff.entry(window),
            lease: None,
            stage: None,
            thread: Some(thread),
            end: Arc::new(Mutex::new(None)),
            restarts: RestartBook::default(),
            failure: None,
            stopping: false,
            after_stop: AfterStop::Fresh,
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
        let ended = until_within(PATIENCE, LOOK, &mut || thread.is_finished());
        thread.request_stop();
        ended
    }

    fn window() -> WindowId {
        WindowId::from_raw(RawHandle::new(0, NonZeroU32::MIN))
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
        assert!(output.stopping, "nothing posed until its end is seen");
        assert_eq!(output.after_stop, AfterStop::StayFailed);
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
        assert_eq!(output.after_stop, AfterStop::Restart);
        output.thread = None;
        assert!(output.ask_restart(), "without a thread, at once");
    }
}

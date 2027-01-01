//! The module `window`: what makes the windows a feature a project chooses (§3.3). It declares
//! its settings, its commands, its events, its codes and its facts, and takes the ring of the
//! window the module `input` offers. Its preparation, off the frame and never on the main thread,
//! finds the door of the main thread the facade published, reserves the table, the queue and the
//! displays, takes the ring, and gives the door a loop: on the main thread, that loop attaches the
//! thread in the role `Main`, makes the realisation of the system there, and runs until it is asked
//! to leave.
//!
//! **One loop per engine** (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`): the door passes one loop. A module
//! switched off then on again, or started again by a setting that reloads it, does not give the
//! door a second loop: its preparation hands the state of its new life (its table, its ring of
//! the window, its settings) to the loop already running, by the link the host keeps for it
//! between its lives; the loop takes it at its next turn.
//!
//! **Without a door** — the conductor kept the main thread, `window` being off at the start or
//! the profile without a window —, the module is blocked by its name (`window.main_thread`): the
//! main thread does not change hands in operation. Under tvOS and visionOS, where winit has no
//! path, it is blocked by its name too (`window.system`). A loop that left on a fault refuses a
//! next life (`window.loop_failed`).
//!
//! **Its stop** asks the loop to close every window, its surfaces first, and never waits: the
//! loop goes on serving until the facade asks it to leave, once the modules stopped. A loop that
//! left already (on a fault, or the system closed the application) closed its windows as it left.

use core::num::NonZeroUsize;
use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{EngineError, HasErrorCode, MonotonicClock, Nanos};
use t3dd_ecs::{EcsError, World};
use t3dd_module::{
    EngineEnd, HeldResource, LoopLeave, MainThreadDoor, MainThreadLoop, ModuleDeclarations,
    ModuleDefinition, PrepareContext, PreparedModule, RunningModule, ServiceContext, StartOutput,
    StopContext,
};
use t3dd_reflect::value_as;
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue};

use crate::backend::{NativeWindows, PumpHost, WindowBackend, WindowError};
use crate::client::{DisplaysSeen, LoopLink, PumpShared, WindowClient, loop_failed};
use crate::codes;
use crate::commands::{self, STATE_RESOURCE, TOPICS, WINDOW_RESOURCES, WindowState};
use crate::facts::FACTS;
use crate::pump::{
    LifeState, LoopTraits, PumpCore, PumpOutlets, PumpProducers, RunningHost, WindowPump,
    WindowSettings, apply_settings,
};
use crate::settings::{WindowBaseSettings, WindowDisplaySettings, WindowScrollSettings};

/// Fixed (format): the name a project takes the module under: the module whose loop takes the
/// main thread, as the module contract names it. Its manifest (`[package.metadata.t3dd.module]`
/// of `t3dd_platform`) writes it again, for the readers of the catalog, which read manifests as
/// text; the editor's test `the_name_of_each_module_is_the_one_its_manifest_gives` holds the two
/// equal.
pub const MODULE_NAME: t3dd_base::ModuleName = t3dd_module::MAIN_THREAD_MODULE;

/// Fixed (format): the journal channel of the module: another name than `MODULE_NAME`, a channel
/// of the journal, that happens to be the same word; one may change without the other.
pub(crate) const WINDOW_CHANNEL: &str = "window";

// The settings, under this module, name it as the provider of the facts of the displays without
// seeing this declaration: the two names held equal (`001-socle-du-moteur-et-reglages/241-reglages-decision-061-zero-doublon-tout-verifier-sans-exception.md`).
t3dd_base::named_below! {
    MODULE_NAME.0 => t3dd_settings::fact_providers::WINDOW,
}

/// Setting default (journal.level.window): what the loop says of its windows and their surfaces,
/// its warnings first; read in development, a shipped game keeping its warnings only (the rule
/// of the levels of the facade).
pub const WINDOW_CHANNEL_LEVEL: t3dd_journal::JournalLevel = t3dd_journal::JournalLevel::Info;

/// The module whose offer the window takes: the name its own crate gives it.
const INPUT_MODULE: &str = t3dd_input::MODULE_NAME.0;

/// Fixed (format): the capability a module of the window misses without the door of the main
/// thread.
const MAIN_THREAD_CAPABILITY: &str = "window.main_thread";

/// Fixed (format): the capability a module of the window misses in a session without a display.
const DISPLAY_CAPABILITY: &str = "window.display";

/// Fixed (format): the capability a module of the window misses where no library of windows
/// carries the system.
const SYSTEM_CAPABILITY: &str = "window.system";

/// The sets of settings of the module, in the order they are declared.
const SETTING_SETS: &[&SettingSetDecl] = &[
    WindowBaseSettings::DECL,
    WindowDisplaySettings::DECL,
    WindowScrollSettings::DECL,
];

/// What makes the realisation of the loop, on the main thread.
pub type BackendMaker = fn() -> Result<Box<dyn WindowBackend>, WindowError>;

/// The module `window`, over the maker of its realisation: winit here, a kit elsewhere, the
/// reference realisation in the tests.
#[derive(Debug)]
pub struct WindowModule {
    make_backend: BackendMaker,
}

impl WindowModule {
    /// The module whose loop runs on the realisation `make_backend` makes.
    pub const fn new(make_backend: BackendMaker) -> Self {
        Self { make_backend }
    }
}

/// The module `window` on winit, which the generated list of a game names.
#[cfg(not(any(target_os = "tvos", target_os = "visionos")))]
pub static MODULE: WindowModule = WindowModule::new(crate::winit_backend::boxed);

/// The module `window` where winit has no path: its preparation blocks it by its name.
#[cfg(any(target_os = "tvos", target_os = "visionos"))]
pub static MODULE: WindowModule = WindowModule::new(no_backend);

/// No realisation: winit has no path on this system (W8).
#[cfg(any(target_os = "tvos", target_os = "visionos"))]
fn no_backend() -> Result<Box<dyn WindowBackend>, WindowError> {
    Err(WindowError::new(
        codes::SYSTEM_REFUSED,
        t3dd_base::message!("no library of windows carries this system yet"),
    ))
}

/// The values of the settings of the module, as its preparation was given them.
fn settings_of(
    context: &PrepareContext<'_>,
) -> Result<(WindowBaseSettings, WindowSettings), EngineError> {
    let base: WindowBaseSettings = context.settings_or_default(WindowBaseSettings::DECL);
    let display: WindowDisplaySettings = context.settings_or_default(WindowDisplaySettings::DECL);
    let scroll: WindowScrollSettings = context.settings_or_default(WindowScrollSettings::DECL);
    let sized = |count: usize| NonZeroUsize::new(count).ok_or_else(out_of_bounds);
    let settings = WindowSettings {
        pump_class: base.pump_class,
        max: sized(usize::from(base.max))?,
        request_capacity: sized(usize::try_from(base.request_capacity).unwrap_or(0))?,
        display_max: sized(usize::from(display.max))?,
        title_max_bytes: sized(usize::try_from(base.title_max_bytes).unwrap_or(0))?,
        read_retries: display.read_retries,
        close_policy: base.close_policy,
        initial_size_permille: base.initial_size_permille,
        pixels_per_line: scroll.pixels_per_line,
        notice_capacity: base.notice_capacity,
        surface_release_warn_ms: base.surface_release_warn_ms,
        display_poll_ms: display.poll_ms,
    };
    Ok((base, settings))
}

/// The refusal of settings that give no size: only a host that gives values the registry did not
/// check sees it.
fn out_of_bounds() -> EngineError {
    EngineError::new(
        t3dd_settings::codes::OUT_OF_RANGE,
        t3dd_base::message!(
            t3dd_base::joined_text!(
                "the settings ",
                WindowBaseSettings::MAX_NAME,
                ", ",
                WindowBaseSettings::REQUEST_CAPACITY_NAME,
                ", ",
                WindowDisplaySettings::MAX_NAME,
                " and ",
                WindowBaseSettings::TITLE_MAX_BYTES_NAME,
                " give no size to the table of the windows"
            );
            hint = "give each setting a value within its bounds"
        ),
    )
}

impl ModuleDefinition for WindowModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        for set in SETTING_SETS {
            declared.settings(set);
        }
        declared.error_codes(&codes::LIST);
        declared.resources(&WINDOW_RESOURCES);
        declared.commands(&commands::SET);
        for fact in FACTS {
            declared.fact(fact);
        }
        declared.takes(INPUT_MODULE, t3dd_input::WINDOW_RING);
        declared.journal_channel(
            WINDOW_CHANNEL,
            t3dd_module::channel_level!(WINDOW_CHANNEL_LEVEL),
        );
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(self.prepared(context)?))
    }
}

impl WindowModule {
    /// The preparation of the module, off the frame and off the main thread: the door found, the
    /// table and the queue reserved, the settings applied, the ring taken; for the first life,
    /// the loop given to the door; for a next one, its state handed to the loop already running.
    /// Under tvOS and visionOS, where winit has no path (W8), the module is blocked by its name.
    fn prepared(&self, context: &mut PrepareContext<'_>) -> Result<Prepared, EngineError> {
        if cfg!(any(target_os = "tvos", target_os = "visionos")) {
            return Err(context.blocked(
                SYSTEM_CAPABILITY,
                t3dd_base::message!(
                    "no library of windows carries this system yet";
                    hint = "a stable version of winit that carries it opens the module by the code of iOS"
                ),
                None,
            ));
        }
        let commands = context.shared_commands();
        let Some(door) = t3dd_command::published::<MainThreadDoor>(&commands) else {
            return Err(context.blocked(
                MAIN_THREAD_CAPABILITY,
                t3dd_base::message!(
                    "the conductor holds the main thread since the start";
                    hint = t3dd_base::joined_text!("take the module ", crate::MODULE_NAME.0, " on at the start, then start again")
                ),
                None,
            ));
        };
        let kept = context
            .kept_for_host()
            .and_then(|kept| kept.downcast::<LoopLink>().ok());
        let first_life = kept.is_none();
        let link = kept.unwrap_or_else(|| Arc::new(LoopLink::new()));
        if link.failed.load(Ordering::Acquire) {
            return Err(loop_failed().0);
        }
        // What a blocked preparation of this life kept: dropped here, before a new wait.
        drop(context.take_kept());
        // The loop found no display at its last read: blocked, until it sees one and asks the
        // service of the module, whose preparation then runs again. The guard kept by the host
        // forgets the wait when the module is switched off meanwhile, or its life ends.
        if link.displays_seen() == DisplaysSeen::None {
            let requester = context.opener().service_requester();
            if let Some(number) = link.wait_for_display(Box::new(move || requester.request())) {
                return Err(context.blocked(
                    DISPLAY_CAPABILITY,
                    t3dd_base::message!(
                        "no display is connected: the module starts when one appears";
                        hint = "connect a display"
                    ),
                    Some(Box::new(DisplayWait(Arc::clone(&link), number))),
                ));
            }
        }
        let (base, settings) = settings_of(context)?;
        let client = WindowClient {
            shared: Arc::new(PumpShared::new(settings.sizes(), Arc::clone(&link))),
        };
        // Applied here, before the client is given: a life the loop takes late never brings back
        // the values of its preparation over those a change of the settings applied since.
        apply_settings(&client.shared, &settings);
        client
            .shared
            .line_values
            .set_sight_settle_ms(base.sight_settle_ms);
        client
            .shared
            .line_values
            .set_focus_settle_ms(base.focus_settle_ms);
        client
            .shared
            .line_values
            .menus_follow_desktop
            .store(base.menus_follow_desktop, Ordering::Relaxed);
        client.shared.apply_rights(base.rights());
        let producers =
            PumpProducers::of_lease(context.take_offer(INPUT_MODULE, t3dd_input::WINDOW_RING)?);
        let topics = TOPICS
            .iter()
            .map(|topic| context.emitter(topic))
            .collect::<Result<Vec<_>, _>>()?;
        let life = LifeState {
            opener: Some(context.opener().clone()),
            client: client.clone(),
            producers,
            outlets: PumpOutlets {
                facts: Some(context.facts_out().clone()),
                topics,
            },
            settings,
        };
        if first_life {
            let given = PumpLoop {
                left: LeftForGood(Arc::clone(&link)),
                life,
                clock: context.clock(),
                make_backend: self.make_backend,
            };
            door.give(Box::new(given), Arc::new(PumpLeave(Arc::clone(&link))))?;
            context.keep_for_host(link);
        } else {
            link.hand_next(Box::new(life));
        }
        Ok(Prepared {
            unstarted: UnstartedLife(Some(Arc::clone(&client.shared))),
            state: WindowState::new(client, &base),
        })
    }
}

/// The loop given the main thread by the first life of the module, which it outlives: on that
/// thread, it attaches the thread by the opener of that life, makes the realisation of the
/// system, and runs with that life, then with each next life the module hands it (`hand_next`).
/// A first life ended before the loop ran (the module switched off as the engine starts), or a
/// scheduler that stops, attaches nothing and is no fault: the loop runs without an attachment
/// and without a window, asleep in the loop of the system until a next life or a request to
/// leave wakes it, and attaches by the first next life that lives. Another refusal is a fault: at
/// the start the loop does not start; at a next life, that life serves nothing, the clients
/// refuse at once, and the loop leaves on it (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`). A
/// loop that leaves drops the lives left in its link.
struct PumpLoop {
    /// Made with the loop: one that never runs leaves for good as it drops.
    left: LeftForGood,
    life: LifeState,
    clock: MonotonicClock,
    make_backend: BackendMaker,
}

impl MainThreadLoop for PumpLoop {
    fn run(self: Box<Self>, end: &dyn EngineEnd) -> Result<(), EngineError> {
        let Self {
            left: _left,
            life,
            clock,
            make_backend,
        } = *self;
        // Asked to leave before it started: it leaves at once, attaching nothing.
        let link = Arc::clone(&life.client.shared.link);
        if link.leave.load(Ordering::SeqCst) {
            return Ok(());
        }
        // A loop that cannot start is a loop that left on a fault: the clients refuse then. A
        // life ended before the loop ran attaches nothing: the loop runs without a window, asleep
        // in the loop of the system, and attaches by the next life it is handed
        // (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`). The settings of the life were applied by
        // its preparation, and since by their changes.
        let started = life.attach_main_thread().and_then(|attached| {
            let backend = make_backend()?;
            Ok(WindowPump::of_life(attached, backend, life, clock))
        });
        let pump = started.inspect_err(|_| {
            link.failed.store(true, Ordering::Release);
        })?;
        pump.run(end)?;
        Ok(())
    }
}

/// The module served turn by turn by a program that runs the loop of the system itself — the
/// editor, whose loop and windows outlive an engine: the loop the module gave the main thread,
/// taken in place of being run ([`Self::begin`]), served at each turn of the loop of the program
/// ([`Self::serve`]), and left once it is asked to ([`Self::leave_asked`], [`Self::leave`]). It is
/// the same state and the same steps as a loop that runs, but for who holds the loop of the
/// system.
pub struct ServedPump {
    core: PumpCore,
    /// Falls after `core`: what is left in the link dropped, whatever path the service ends by.
    _left: LeftForGood,
}

impl ServedPump {
    /// Serves `run`, the loop the module `window` gave the main thread, from the loop of the
    /// system that is `traits`, on this thread, which is the main one. None when it was asked to
    /// leave before: it attached nothing.
    ///
    /// # Errors
    ///
    /// `run` is not the loop of the module; the refusal of the scheduler to attach the main
    /// thread. The clients of the module refuse then (`window.loop_failed`).
    pub fn begin(
        run: Box<dyn MainThreadLoop>,
        traits: &LoopTraits,
    ) -> Result<Option<Self>, EngineError> {
        let run: Box<dyn core::any::Any> = run;
        let Ok(given) = run.downcast::<PumpLoop>() else {
            return Err(EngineError::new(
                codes::LOOP_FAILED,
                t3dd_base::message!(
                    "the loop given the main thread is not the one of the windows";
                    hint = "serve the loop of the module `window`, or run the other with the engine"
                ),
            ));
        };
        let PumpLoop {
            left, life, clock, ..
        } = *given;
        let link = Arc::clone(&life.client.shared.link);
        if link.leave.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let attached = life.attach_main_thread().inspect_err(|_| {
            link.failed.store(true, Ordering::Release);
        })?;
        let core = PumpCore::attached_by(attached, life, clock);
        if !core.begins_on(traits) {
            return Ok(None);
        }
        Ok(Some(Self { core, _left: left }))
    }

    /// The module for one call of the loop of the program, `end` stopping its engine.
    pub fn serve<'a>(&'a mut self, end: &'a dyn EngineEnd) -> impl PumpHost + 'a {
        RunningHost {
            core: &mut self.core,
            end,
        }
    }

    /// The nearest turn the module asks, on the clock of its engine; none: it waits for an event.
    pub fn next_turn_due(&self) -> Option<Nanos> {
        self.core.next_turn_due()
    }

    /// The clock of its engine, read now.
    pub fn now(&self) -> Nanos {
        self.core.now()
    }

    /// What asks windows of the module.
    pub fn client(&self) -> WindowClient {
        self.core.client()
    }

    /// Whether the engine asks this service to leave: its modules stopped.
    pub fn leave_asked(&self) -> bool {
        self.core.leave_asked()
    }

    /// Leaves: every window of the module closed through `out`, the main thread given back.
    ///
    /// # Errors
    ///
    /// The main thread refused by a next life of the module, which would have attached it.
    pub fn leave(mut self, out: &mut dyn NativeWindows) -> Result<(), EngineError> {
        self.core.close_and_finish(out);
        self.core.left(Ok(()))?;
        Ok(())
    }
}

/// Drops what is left in the link as the loop leaves, whatever path it leaves by.
struct LeftForGood(Arc<LoopLink>);

impl Drop for LeftForGood {
    fn drop(&mut self) {
        self.0.leave_for_good();
    }
}

/// What asks the loop to leave, from any thread: the link every life shares.
struct PumpLeave(Arc<LoopLink>);

impl LoopLeave for PumpLeave {
    fn leave(&self) {
        self.0.ask_leave();
    }
}

/// The refusal of the state of the module by the world: the code of `error` kept.
fn not_in_world(error: &EcsError) -> EngineError {
    EngineError::new(
        error.code(),
        t3dd_base::message!(t3dd_base::joined_text!(
            "the state of the module ",
            crate::MODULE_NAME.0,
            " does not enter the world: the world refused it; its code says why"
        )),
    )
}

/// The wait of a start blocked for want of a display, kept by the host for the blocked life:
/// dropped (the module switched off, the life ended, or the preparation running again), the loop
/// forgets the wait.
struct DisplayWait(Arc<LoopLink>, u64);

impl Drop for DisplayWait {
    fn drop(&mut self) {
        self.0.forget_display_waiter(self.1);
    }
}

/// The module prepared: the state its commands read, and the guard of its life, which the loop
/// holds already.
struct Prepared {
    state: WindowState,
    unstarted: UnstartedLife,
}

/// The guard of a life passed to the loop and not installed yet. A preparation the host drops
/// unstarted (the module switched off before its start), or whose installation fails, asks the
/// loop to end that life: its windows closed, its ring given back to the module `input`, so that a
/// next life takes it again. Disarmed at the installation.
struct UnstartedLife(Option<Arc<PumpShared>>);

impl UnstartedLife {
    /// The life installed: the stop of the module ends it from now on.
    fn installed(mut self) {
        self.0 = None;
    }
}

impl Drop for UnstartedLife {
    fn drop(&mut self) {
        if let Some(shared) = self.0.take() {
            shared.ask_close_all();
        }
    }
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        let Prepared { state, unstarted } = *self;
        let client = state.client.clone();
        // Refused, the guard dropped here ends the life the loop holds.
        ctx.world
            .insert_resource(state)
            .map_err(|error| not_in_world(&error))?;
        unstarted.installed();
        output.resource(HeldResource::of::<WindowState>(STATE_RESOURCE));
        Ok(Box::new(Running { client }))
    }
}

/// The client of the loop of the windows, as a module that presents reaches it at its point of
/// service: a clone, off the image. `None` when the module `window` is absent, off, or not
/// installed in `world`.
pub fn window_client(world: &World) -> Option<WindowClient> {
    world
        .resource::<WindowState>()
        .ok()
        .map(|state| state.client.clone())
}

/// The module running: the client of its loop.
struct Running {
    client: WindowClient,
}

impl RunningModule for Running {
    t3dd_module::trims_nothing!();

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        values: &dyn SettingSetValue,
        ctx: &mut ServiceContext<'_>,
    ) {
        let shared = &self.client.shared;
        if let Some(base) = value_as::<WindowBaseSettings>(values) {
            shared.apply_base(base.close_policy, base.initial_size_permille);
            shared
                .line_values
                .set_release_warn_ms(base.surface_release_warn_ms);
            shared.line_values.set_sight_settle_ms(base.sight_settle_ms);
            shared.line_values.set_focus_settle_ms(base.focus_settle_ms);
            shared
                .line_values
                .menus_follow_desktop
                .store(base.menus_follow_desktop, Ordering::Relaxed);
            shared.apply_rights(base.rights());
            if let Ok(mut state) = ctx.world.resource_mut::<WindowState>() {
                state.follow(base);
            }
        } else if let Some(display) = value_as::<WindowDisplaySettings>(values) {
            shared.displays.set_read_retries(display.read_retries);
            shared.line_values.set_poll_ms(display.poll_ms);
        } else if let Some(scroll) = value_as::<WindowScrollSettings>(values) {
            shared.set_pixels_per_line(scroll.pixels_per_line);
        }
    }

    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        // The loop closes every window at its next turn, surfaces first; the stop never waits for
        // it.
        self.client.shared.ask_close_all();
        context.remove_resource(STATE_RESOURCE);
    }
}

#[cfg(test)]
#[path = "../tests/common/hosted_module.rs"]
mod hosted_module;

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_base::test_support::{Outcome, TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_base::{HostKind, HostSet, MonotonicClock, Nanos};
    use t3dd_ecs::test_support::test_world;
    use t3dd_module::test_support::types_of;
    use t3dd_module::{
        EngineEnd, LeaveAsker, MainThreadLoop, ModuleHost, ModuleState, PresentModule,
        ServiceContext, Switch, SwitchSense,
    };
    use t3dd_tasks::test_support::test_scheduler;
    use t3dd_tasks::{AttachedRole, CoreOccupancy};
    use t3dd_topology::CpuTopology;
    use t3dd_topology::test_support::TEST_CORES;

    use super::hosted_module::{
        Given, ask_leave, given_loop, prepared_listening, serve_until, stop,
    };
    use super::{LoopTraits, MAIN_THREAD_CAPABILITY, ServedPump, WindowModule};
    use crate::backend::{
        NativeWindowId, NativeWindows, PlatformEvent, PumpHost, WindowBackend, WindowError,
    };
    use crate::client::{WindowClient, WindowSpec};
    use crate::commands::WindowState;
    use crate::conformance::{NativeLog, ReferenceBackend, ReferenceNatives};

    /// The name of the module of the windows, as the board and the switches give it.
    const WINDOW: &str = super::MODULE_NAME.0;

    /// The reference realisation, made on the thread of the loop.
    fn reference() -> Result<Box<dyn WindowBackend>, WindowError> {
        Ok(Box::new(
            ReferenceBackend::new(
                NativeLog::default(),
                vec![crate::conformance::one_display()],
            )
            .0,
        ))
    }

    static ON_REFERENCE: WindowModule = WindowModule::new(reference);

    /// Whether the loop of the test of a cancelled start made its realisation: its thread
    /// attached.
    static CANCELLED_LOOP_MADE: AtomicBool = AtomicBool::new(false);

    /// The reference realisation of the test of a cancelled start, which notes it was made.
    fn reference_noted() -> Result<Box<dyn WindowBackend>, WindowError> {
        CANCELLED_LOOP_MADE.store(true, Ordering::SeqCst);
        reference()
    }

    static ON_REFERENCE_NOTED: WindowModule = WindowModule::new(reference_noted);

    /// Whether the loop of the test of a session without a display made its realisation.
    static BARE_LOOP_MADE: AtomicBool = AtomicBool::new(false);

    /// The reference realisation without a display, which notes it was made.
    fn reference_bare() -> Result<Box<dyn WindowBackend>, WindowError> {
        BARE_LOOP_MADE.store(true, Ordering::SeqCst);
        Ok(Box::new(
            ReferenceBackend::new(NativeLog::default(), Vec::new()).0,
        ))
    }

    static ON_REFERENCE_BARE: WindowModule = WindowModule::new(reference_bare);

    static P_WINDOW: PresentModule = PresentModule::new(
        super::MODULE_NAME,
        &[super::INPUT_MODULE],
        HostSet::of(&[HostKind::Game]),
        &ON_REFERENCE,
    );
    static P_WINDOW_BARE: PresentModule = PresentModule::new(
        super::MODULE_NAME,
        &[super::INPUT_MODULE],
        HostSet::of(&[HostKind::Game]),
        &ON_REFERENCE_BARE,
    );
    static P_WINDOW_NOTED: PresentModule = PresentModule::new(
        super::MODULE_NAME,
        &[super::INPUT_MODULE],
        HostSet::of(&[HostKind::Game]),
        &ON_REFERENCE_NOTED,
    );

    /// The host of `input` and `window`, prepared, `window` on when `window_on`, the door
    /// published when `door`.
    fn prepared(
        door: bool,
        window_on: bool,
    ) -> Outcome<(ModuleHost, Given, Option<LeaveAsker>, t3dd_tasks::Scheduler)> {
        prepared_with(&P_WINDOW, door, window_on)
    }

    /// As `prepared`, with the module `window` as `window` presents it.
    fn prepared_with(
        window: &'static PresentModule,
        door: bool,
        window_on: bool,
    ) -> Outcome<(ModuleHost, Given, Option<LeaveAsker>, t3dd_tasks::Scheduler)> {
        prepared_listening(window, door, window_on)
            .map(|(host, given, asker, scheduler, _)| (host, given, asker, scheduler))
    }

    /// Switches the module `window` on or off by the board, for the invocation `invocation`, then
    /// serves `host` until it is in `state`: whether it came within `TEST_WAIT_LIMIT`.
    fn switched(
        host: &mut ModuleHost,
        ctx: &mut ServiceContext<'_>,
        on: bool,
        invocation: u64,
        state: ModuleState,
    ) -> Outcome<bool> {
        let sense = if on {
            SwitchSense::On
        } else {
            SwitchSense::Off { cascade: false }
        };
        drop(host.board().request(
            WINDOW,
            Switch {
                sense,
                admin: true,
                invocation,
            },
        )?);
        Ok(serve_until(host, ctx, WINDOW, state))
    }

    /// The module `window` switched off (invocation 1), seen off, then on again (invocation 2):
    /// whether it came to `state` within `TEST_WAIT_LIMIT`.
    #[track_caller]
    fn off_then_on(
        host: &mut ModuleHost,
        ctx: &mut ServiceContext<'_>,
        state: ModuleState,
    ) -> Outcome<bool> {
        assert!(
            switched(host, ctx, false, 1, ModuleState::Off)?,
            "the module is switched off"
        );
        switched(host, ctx, true, 2, state)
    }

    /// The loop the door was given, run on a thread of its own as the main thread of an engine
    /// runs it: whether it left without an error, once joined.
    fn started_loop(given: &Given) -> Outcome<std::thread::JoinHandle<bool>> {
        let run = given_loop(given)?;
        Ok(std::thread::spawn(move || run.run(&NoEnd).is_ok()))
    }

    /// Whether the loop of `link` runs, its waker set, within `TEST_WAIT_LIMIT`.
    fn loop_runs(link: &crate::client::LoopLink) -> bool {
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            link.waker.get().is_some()
        })
    }

    /// Fixed (test): the size of the windows the tests of the module ask.
    const SMALL_PX: [u32; t3dd_math::PAIR_PARTS] = [320, 200];

    /// A small window of the tests, titled `title`.
    fn small_spec(title: &str) -> WindowSpec {
        WindowSpec::windowed_for_tests(title, Some(SMALL_PX))
    }

    /// The loop `main` asked to leave and left without an error, then the host stopped.
    #[track_caller]
    fn leave(
        host: &mut ModuleHost,
        ctx: &mut ServiceContext<'_>,
        asker: Option<LeaveAsker>,
        main: std::thread::JoinHandle<bool>,
        scheduler: t3dd_tasks::Scheduler,
    ) -> Outcome {
        ask_leave(asker)?;
        assert!(
            main.join().unwrap_or(false),
            "the loop leaves without an error"
        );
        stop(host, ctx, scheduler);
        Ok(())
    }

    /// Counts nothing: the loop of the tests never stops the engine.
    struct NoEnd;

    impl EngineEnd for NoEnd {
        fn ask_stop(&self) {}

        fn stop_and_wait(&self) {}
    }

    #[test]
    fn without_a_door_the_window_is_blocked_by_its_name() -> Outcome {
        let (host, given, _asker, scheduler) = prepared(false, true)?;
        assert_eq!(
            host.board().state_of(WINDOW),
            Some(ModuleState::Blocked {
                capability: MAIN_THREAD_CAPABILITY
            })
        );
        assert!(given.locked().is_empty());
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn the_preparation_gives_the_door_a_loop_and_touches_no_main_thread() -> Outcome {
        let (host, given, asker, scheduler) = prepared(true, true)?;
        assert_ne!(
            host.board().state_of(WINDOW),
            Some(ModuleState::Blocked {
                capability: MAIN_THREAD_CAPABILITY
            })
        );
        assert_eq!(given.locked().len(), 1, "one loop passed the door");
        // Asked to leave before it runs, the loop leaves as it starts: no loop of the system is
        // made, no window, no attachment of the thread.
        ask_leave(asker)?;
        let ran = started_loop(&given)?;
        assert!(ran.join().unwrap_or(false));
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn a_module_switched_off_then_on_hands_its_new_life_to_the_loop() -> Outcome {
        let (mut host, given, asker, scheduler) = prepared(true, true)?;
        let mut world = test_world(types_of(&host))?;
        let mut ctx = ServiceContext::main(&mut world);
        assert!(serve_until(&mut host, &mut ctx, WINDOW, ModuleState::On));
        let main = started_loop(&given)?;
        // The loop runs before the module is switched off, as in an engine, where it starts with
        // the engine: its waker set.
        let link = std::sync::Arc::clone(&ctx.world.resource::<WindowState>()?.client.shared.link);
        assert!(loop_runs(&link));
        assert!(off_then_on(&mut host, &mut ctx, ModuleState::On)?);
        // No second loop at the door: the new life went to the loop already running.
        assert!(given.locked().is_empty());
        made_then_left(&mut host, &mut ctx, asker, main, scheduler, "second life")
    }

    /// The first life of the module ended before the loop runs on its thread (the module switched
    /// off as the engine starts): the loop runs all the same, without a fault and without an
    /// attachment, asleep without a life; a second life handed to it attaches the main thread at
    /// its class and opens a window; the loop leaves without an error. Fault seen failing: the
    /// attachment by the first life alone (the loop left on `task.owner_revoked`).
    #[test]
    fn a_life_ended_before_the_loop_runs_waits_for_the_next_and_attaches_by_it() -> Outcome {
        let (mut host, given, asker, scheduler) = prepared(true, true)?;
        let mut world = test_world(types_of(&host))?;
        let mut ctx = ServiceContext::main(&mut world);
        assert!(serve_until(&mut host, &mut ctx, WINDOW, ModuleState::On));
        let link = std::sync::Arc::clone(&ctx.world.resource::<WindowState>()?.client.shared.link);
        assert!(switched(&mut host, &mut ctx, false, 1, ModuleState::Off)?);
        let main = started_loop(&given)?;
        assert!(
            until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || link
                .waker
                .get()
                .is_some()
                || main.is_finished()),
            "the loop runs or leaves"
        );
        assert!(
            !main.is_finished(),
            "the loop runs without a life, no fault"
        );
        assert_eq!(link.main_class(), None, "nothing attached by a life ended");
        assert!(switched(&mut host, &mut ctx, true, 2, ModuleState::On)?);
        made_then_left(&mut host, &mut ctx, asker, main, scheduler, "a life after")
    }

    /// Fixed (test): the most threads a test attaches to take every place of attached thread;
    /// far past the places of the scheduler of the tests.
    const MOST_FILLERS: usize = 256;

    /// Attaches threads until the scheduler refuses one: every place of attached thread taken.
    /// The threads hold their attachment until the senders returned are dropped; the code of the
    /// refusal.
    fn take_every_attached_place<'scope>(
        scope: &'scope std::thread::Scope<'scope, '_>,
        scheduler: &'scope t3dd_tasks::Scheduler,
    ) -> Outcome<(Vec<std::sync::mpsc::Sender<()>>, t3dd_base::ErrorCode)> {
        let mut held = Vec::new();
        for _ in 0..MOST_FILLERS {
            let (attached_send, attached) = std::sync::mpsc::channel();
            let (release, released) = std::sync::mpsc::channel::<()>();
            scope.spawn(move || {
                let taken = scheduler.attach_current_thread(
                    AttachedRole::Participant("filler"),
                    CoreOccupancy::Sleeping,
                );
                let refused = taken.as_ref().err().map(t3dd_base::HasErrorCode::code);
                let _sent = attached_send.send(refused);
                if taken.is_ok() {
                    let _held = released.recv();
                }
            });
            match attached.recv()? {
                None => held.push(release),
                Some(code) => return Ok((held, code)),
            }
        }
        Err("every place of attached thread taken".into())
    }

    /// A next life the loop cannot attach by, for another cause than its end (every place of
    /// attached thread taken): the loop leaves on the refusal, its code said; the clients of that
    /// life refuse (the link says the loop failed), a window asked of it is never made.
    #[test]
    fn a_life_the_loop_cannot_attach_by_serves_nothing() -> Outcome {
        let (mut host, given, _asker, scheduler) = prepared(true, true)?;
        let mut world = test_world(types_of(&host))?;
        let mut ctx = ServiceContext::main(&mut world);
        assert!(serve_until(&mut host, &mut ctx, WINDOW, ModuleState::On));
        let link = Arc::clone(&ctx.world.resource::<WindowState>()?.client.shared.link);
        assert!(switched(&mut host, &mut ctx, false, 1, ModuleState::Off)?);
        let run = given_loop(&given)?;
        // The places taken by threads of a scope, held until the loop left.
        std::thread::scope(|scope| {
            let (fillers, full) = take_every_attached_place(scope, &scheduler)?;
            let main = std::thread::spawn(move || run.run(&NoEnd).err().map(|error| error.code));
            assert!(loop_runs(&link), "the loop runs without a life");
            assert!(switched(&mut host, &mut ctx, true, 2, ModuleState::On)?);
            let left = main.join().map_err(|_| "the loop ran")?;
            assert_eq!(left, Some(full), "the loop leaves on the refusal");
            assert!(link.failed.load(Ordering::Acquire), "the clients refuse");
            let client = ctx.world.resource::<WindowState>()?.client.clone();
            assert!(
                client.request_create(&small_spec("never made")).is_err(),
                "a window asked of the life refused is refused"
            );
            drop(fillers);
            Outcome::Ok(())
        })?;
        stop(&mut host, &mut ctx, scheduler);
        Ok(())
    }

    /// A loop that has left keeps no life in its link: one handed after (the module switched on
    /// again) is dropped at once, never kept by the link it keeps. Fault seen failing: the link
    /// left as it was.
    #[test]
    fn a_loop_that_left_keeps_no_life_in_its_link() -> Outcome {
        let (mut host, given, asker, scheduler) = prepared(true, true)?;
        let mut world = test_world(types_of(&host))?;
        let mut ctx = ServiceContext::main(&mut world);
        assert!(serve_until(&mut host, &mut ctx, WINDOW, ModuleState::On));
        let link = Arc::clone(&ctx.world.resource::<WindowState>()?.client.shared.link);
        let main = started_loop(&given)?;
        assert!(loop_runs(&link));
        assert!(switched(&mut host, &mut ctx, false, 1, ModuleState::Off)?);
        ask_leave(asker)?;
        assert!(main.join().unwrap_or(false), "it leaves without an error");
        assert!(
            switched(&mut host, &mut ctx, true, 2, ModuleState::On)?,
            "the module prepares a next life: {:?}",
            host.board().state_of(WINDOW)
        );
        assert!(link.next.pop().is_none(), "no life kept in the link");
        stop(&mut host, &mut ctx, scheduler);
        Ok(())
    }

    /// What a module hands the loop — a line, or what makes one —, a client of the loop in it, as
    /// the interface of the system holds: counted as it falls.
    struct Handed {
        fell: Arc<AtomicUsize>,
        _client: WindowClient,
    }

    impl Drop for Handed {
        fn drop(&mut self) {
            self.fell.fetch_add(1, Ordering::SeqCst);
        }
    }

    impl crate::line::SurfaceLine for Handed {
        fn serve(&mut self, _windows: &mut dyn crate::line::LineWindows) {}
        fn notice(
            &mut self,
            _notice: crate::line::WindowNotice,
            _windows: &mut dyn crate::line::LineWindows,
        ) {
        }
        fn displays_changed(&mut self, _windows: &mut dyn crate::line::LineWindows) {}
        fn release(
            &mut self,
            _window: crate::WindowId,
            _windows: &mut dyn crate::line::LineWindows,
            _wait: crate::line::ReleaseWait,
        ) -> bool {
            true
        }
        fn ended(&self) -> bool {
            false
        }
    }

    /// Hands the loop of `client` one of each: a line, what makes the line of the headers, what
    /// makes that of the events. How many there are.
    fn one_of_each(client: &WindowClient, fell: &Arc<AtomicUsize>) -> usize {
        let handed = || Handed {
            fell: Arc::clone(fell),
            _client: client.clone(),
        };
        let (headers, events) = (handed(), handed());
        let taken = [
            client.register_line(Box::new(handed())),
            client.serve_headers(Box::new(move || {
                drop(headers);
                unreachable!("the loop serves no turn")
            })),
            client.serve_events(Box::new(move || {
                drop(events);
                unreachable!("the loop serves no turn")
            })),
        ];
        assert!(taken.iter().all(Result::is_ok), "the loop left no fault");
        taken.len()
    }

    /// An engine stopped before its loop served a turn: what its modules handed the loop falls as
    /// the loop leaves, and what they hand it after falls at once — whether the loop began or never
    /// ran. Each holds a client of the loop, whose link holds it: kept, it would hold the registry of
    /// the engine for ever. Faults posed: one of the queues not emptied (`leave_for_good`), or not
    /// read after a push → one of each never falls; the guard made as the loop runs, not with it →
    /// nothing falls of a loop never run.
    #[test]
    fn what_a_loop_did_not_take_falls_as_it_leaves() -> Outcome {
        for begins in [true, false] {
            let (mut host, given, asker, scheduler) = prepared(true, true)?;
            let mut world = test_world(types_of(&host))?;
            let mut ctx = ServiceContext::main(&mut world);
            assert!(serve_until(&mut host, &mut ctx, WINDOW, ModuleState::On));
            let client = ctx.world.resource::<WindowState>()?.client.clone();
            let (before, after) = (Arc::default(), Arc::default());
            let backend = ReferenceBackend::new(NativeLog::default(), Vec::new()).0;
            let mut windows = ReferenceNatives::new(NativeLog::default(), Vec::new());
            let loop_given = given_loop(&given)?;
            let pump = if begins {
                ServedPump::begin(loop_given, &LoopTraits::of(&backend))?
            } else {
                drop(loop_given);
                None
            };
            assert_eq!(pump.is_some(), begins);
            let handed = one_of_each(&client, &before);
            ask_leave(asker)?;
            if let Some(pump) = pump {
                assert_eq!(before.load(Ordering::SeqCst), 0, "they wait for a turn");
                pump.leave(&mut windows)?;
            }
            assert_eq!(before.load(Ordering::SeqCst), handed, "begins: {begins}");
            let handed = one_of_each(&client, &after);
            assert_eq!(after.load(Ordering::SeqCst), handed, "begins: {begins}");
            stop(&mut host, &mut ctx, scheduler);
        }
        Ok(())
    }

    /// A window made by the life running, then the loop asked to leave and the host stopped.
    fn made_then_left(
        host: &mut ModuleHost,
        ctx: &mut ServiceContext<'_>,
        asker: Option<LeaveAsker>,
        main: std::thread::JoinHandle<bool>,
        scheduler: t3dd_tasks::Scheduler,
        title: &str,
    ) -> Outcome {
        let client = ctx.world.resource::<WindowState>()?.client.clone();
        // The loop attaches by a life on its own thread: its class noted once it did.
        let link = Arc::clone(&client.shared.link);
        assert!(
            until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || link
                .main_class()
                .is_some()),
            "the loop attached the main thread"
        );
        // The class the loop posed on the main thread, as `window.status` says it.
        assert_eq!(
            ctx.world
                .resource::<WindowState>()?
                .status()
                .main_thread_class,
            "critical"
        );
        let id = client
            .request_create(&small_spec(title))
            .map_err(|refused| refused.to_string())?;
        assert!(
            until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || client
                .window(id)
                .is_ok_and(|view| view.created)),
            "the loop serves the life running"
        );
        leave(host, ctx, asker, main, scheduler)
    }

    #[test]
    fn a_start_cancelled_then_asked_again_takes_the_ring_back() -> Outcome {
        // Prepared, its life passed to the loop, then switched off before its start: the life
        // ends, its ring given back, and the next start takes it again.
        let (mut host, given, asker, scheduler) = prepared_with(&P_WINDOW_NOTED, true, true)?;
        let mut world = test_world(types_of(&host))?;
        let mut ctx = ServiceContext::main(&mut world);
        let main = started_loop(&given)?;
        // The loop runs, as in an engine, where it starts with the engine: its thread attached,
        // its realisation made, the module not installed yet.
        assert!(until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            CANCELLED_LOOP_MADE.load(Ordering::SeqCst)
        }));
        assert_eq!(host.board().state_of(WINDOW), Some(ModuleState::Starting));
        assert!(
            off_then_on(&mut host, &mut ctx, ModuleState::On)?,
            "the second start takes the ring the first gave back"
        );
        made_then_left(
            &mut host,
            &mut ctx,
            asker,
            main,
            scheduler,
            "after a cancelled start",
        )
    }

    #[test]
    fn a_start_without_a_display_is_blocked_by_its_name() -> Outcome {
        let (mut host, given, asker, scheduler) = prepared_with(&P_WINDOW_BARE, true, true)?;
        let mut world = test_world(types_of(&host))?;
        let mut ctx = ServiceContext::main(&mut world);
        assert!(serve_until(&mut host, &mut ctx, WINDOW, ModuleState::On));
        let main = started_loop(&given)?;
        assert!(until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            BARE_LOOP_MADE.load(Ordering::SeqCst)
        }));
        // The loop read the displays at its first passage and found none.
        let client = ctx.world.resource::<WindowState>()?.client.clone();
        assert!(until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            client.shared.link.displays_seen() == crate::client::DisplaysSeen::None
        }));
        assert!(off_then_on(
            &mut host,
            &mut ctx,
            ModuleState::Blocked {
                capability: super::DISPLAY_CAPABILITY
            }
        )?);
        assert!(client.shared.link.awaits_display());
        // Switched off while blocked: the wait forgotten, nothing read for it any more.
        assert!(switched(&mut host, &mut ctx, false, 3, ModuleState::Off)?);
        assert!(!client.shared.link.awaits_display());
        leave(&mut host, &mut ctx, asker, main, scheduler)
    }

    /// The module asked on without a display waits blocked: its commands are refused at the gate
    /// by `module.blocked`, with what it misses, never by a gate that would say it off, nor
    /// passed to a state the module has not made.
    #[test]
    fn a_window_without_a_display_says_blocked_at_the_gate() -> Outcome {
        let (mut host, given, asker, scheduler, commands) =
            prepared_listening(&P_WINDOW_BARE, true, true)?;
        let mut world = test_world(types_of(&host))?;
        let mut ctx = ServiceContext::main(&mut world);
        assert!(serve_until(&mut host, &mut ctx, WINDOW, ModuleState::On));
        let main = started_loop(&given)?;
        let client = ctx.world.resource::<WindowState>()?.client.clone();
        assert!(until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            client.shared.link.displays_seen() == crate::client::DisplaysSeen::None
        }));
        assert!(off_then_on(
            &mut host,
            &mut ctx,
            ModuleState::Blocked {
                capability: super::DISPLAY_CAPABILITY
            }
        )?);
        let status = t3dd_command::test_support::answered_now(
            &commands,
            &mut t3dd_command::test_support::local_person(false),
            t3dd_command::CallRequest::json("window.status", "{}"),
        )?;
        assert_eq!(
            status.error_code(),
            Some(t3dd_module::codes::BLOCKED),
            "{status:?}"
        );
        let said = status
            .error
            .as_ref()
            .map(|error| error.0.to_string())
            .unwrap_or_default();
        assert!(said.contains(super::DISPLAY_CAPABILITY), "{said}");
        assert!(switched(&mut host, &mut ctx, false, 3, ModuleState::Off)?);
        leave(&mut host, &mut ctx, asker, main, scheduler)
    }

    #[test]
    fn window_off_costs_nothing() -> Outcome {
        let threads = test_scheduler(&CpuTopology::given_one_level(TEST_CORES)?)?;
        let before = threads.thread_list().len();
        threads.stop();
        let (host, given, _asker, scheduler) = prepared(true, false)?;
        assert_eq!(host.board().state_of(WINDOW), Some(ModuleState::Off));
        // No loop given, no thread of its own.
        assert!(given.locked().is_empty());
        assert_eq!(scheduler.thread_list().len(), before);
        scheduler.stop();
        Ok(())
    }

    /// A line whose surface is slow to go: its release says it waited `SLOW_WAIT_MS`, as a line
    /// whose thread of presentation keeps its surface past `window.surface_release_warn_ms` does.
    struct SlowLine;

    /// Fixed (test): the wait the slow line says.
    const SLOW_WAIT_MS: u64 = 1_234;

    impl crate::line::SurfaceLine for SlowLine {
        fn serve(&mut self, _windows: &mut dyn crate::line::LineWindows) {}
        fn notice(
            &mut self,
            _notice: crate::line::WindowNotice,
            _windows: &mut dyn crate::line::LineWindows,
        ) {
        }
        fn displays_changed(&mut self, _windows: &mut dyn crate::line::LineWindows) {}
        fn release(
            &mut self,
            window: crate::WindowId,
            windows: &mut dyn crate::line::LineWindows,
            _wait: crate::line::ReleaseWait,
        ) -> bool {
            windows.release_slow(window, SLOW_WAIT_MS);
            true
        }
        fn ended(&self) -> bool {
            false
        }
    }

    /// A surface slow to go as its window closes is said to the journal of the module, at the
    /// level `warn`, and by the event `window.surface_release_slow`, with the window and the wait.
    /// Faults seen failing: the journal line left out; the event left out.
    #[test]
    fn a_surface_slow_to_go_is_said_to_the_journal_and_as_an_event() -> Outcome {
        let (mut host, given, asker, scheduler, commands) =
            prepared_listening(&P_WINDOW, true, true)?;
        let topic = commands
            .topic("window.surface_release_slow")
            .ok_or("the topic")?;
        let source = t3dd_command::SourceId::live(1);
        let listening = commands.subscribe(source, &[topic]).ok_or("subscribed")?;
        let mut sorter = commands.event_sorter().ok_or("the sorter")?;
        let mut world = test_world(types_of(&host))?;
        let mut ctx = ServiceContext::main(&mut world);
        assert!(serve_until(&mut host, &mut ctx, WINDOW, ModuleState::On));
        let main = started_loop(&given)?;
        let client = ctx.world.resource::<WindowState>()?.client.clone();
        client
            .register_line(Box::new(SlowLine))
            .map_err(|refused| refused.to_string())?;
        let id = client
            .request_create(&small_spec("slow"))
            .map_err(|refused| refused.to_string())?;
        assert!(until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || client
            .window(id)
            .is_ok_and(|view| view.created)));
        let before = t3dd_journal::newest_sequence();
        client
            .request_destroy(id)
            .map_err(|refused| refused.to_string())?;
        let raw = id.raw();
        let mut heard = false;
        assert!(until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            client.wake_loop();
            commands.sort_events(&mut sorter);
            heard |= commands
                .read_subscription(source, listening, 16)
                .is_ok_and(|read| {
                    read.events.iter().any(|event| {
                        event.payload[0] == u64::from(raw.index())
                            && event.payload[1] == u64::from(raw.generation().get())
                            && event.payload[2] == SLOW_WAIT_MS
                    })
                });
            heard
        }));
        assert!(t3dd_journal::test_support::settle_within(TEST_WAIT_LIMIT));
        let said = format!(
            "the surface of the window {}v{} still holds it {SLOW_WAIT_MS} ms",
            raw.index(),
            raw.generation().get()
        );
        assert_eq!(
            t3dd_journal::test_support::count_after(before, Some(super::WINDOW_CHANNEL), &said).0,
            1,
            "said once to the journal"
        );
        leave(&mut host, &mut ctx, asker, main, scheduler)
    }

    /// What the program of [`Outliving`] is told by its test.
    enum Told {
        /// The loop an engine gave the main thread, to serve.
        Serve(Box<dyn MainThreadLoop>),
        /// Leave the loop of the system.
        Close,
    }

    /// A program whose loop of the system outlives the engines it serves one after another.
    struct Outliving {
        traits: LoopTraits,
        told: std::sync::mpsc::Receiver<Told>,
        pump: Option<ServedPump>,
        /// Whether each service that ended left without an error.
        left: std::sync::mpsc::Sender<bool>,
        closes: bool,
        clock: MonotonicClock,
    }

    impl PumpHost for Outliving {
        fn on_event(&mut self, event: &PlatformEvent<'_>, received: Nanos) {
            if let Some(pump) = self.pump.as_mut() {
                pump.serve(&NoEnd).on_event(event, received);
            }
        }

        fn take_requests(&mut self, out: &mut dyn NativeWindows) {
            while let Ok(told) = self.told.try_recv() {
                match told {
                    Told::Serve(run) => match ServedPump::begin(run, &self.traits) {
                        Ok(pump) => self.pump = pump,
                        Err(why) => panic!("{why}"),
                    },
                    Told::Close => self.closes = true,
                }
            }
            if let Some(pump) = self.pump.as_mut() {
                pump.serve(&NoEnd).take_requests(out);
            }
            if let Some(pump) = self.pump.take_if(|pump| pump.leave_asked()) {
                let _told = self.left.send(pump.leave(out).is_ok());
            }
        }

        fn header_moment(
            &mut self,
            _: &mut dyn NativeWindows,
            _: NativeWindowId,
            _: crate::header::HeaderMoment,
        ) {
        }

        fn header_pointer(
            &mut self,
            _: &mut dyn NativeWindows,
            _: NativeWindowId,
            _: Option<[f64; t3dd_math::PAIR_PARTS]>,
        ) {
        }

        fn header_pressed(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId) -> bool {
            false
        }

        fn header_released(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId) {}

        fn header_second(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId, _: bool) -> bool {
            false
        }

        fn displays_notified(&mut self) {}

        fn next_turn_due(&self) -> Option<Nanos> {
            self.pump.as_ref().and_then(ServedPump::next_turn_due)
        }

        fn now(&self) -> Nanos {
            self.pump
                .as_ref()
                .map_or_else(|| self.clock.now(), ServedPump::now)
        }

        fn leave_asked(&self) -> bool {
            self.closes
        }

        fn exiting(&mut self, _: &mut dyn NativeWindows) {}
    }

    /// One loop of the system serves the modules of two engines, one after the other: the module
    /// of each opens a window through it, and closes it as it leaves; the main thread is given
    /// back each time, attached again by the next. Faults posed: the main thread kept attached
    /// (`left` that keeps `attached`) → the scheduler waits for its place; the windows left open
    /// as the service leaves → no destruction written.
    #[test]
    fn one_loop_serves_the_modules_of_two_engines_in_turn() -> Outcome {
        let log = NativeLog::default();
        let written = log.clone();
        let (tell, told) = std::sync::mpsc::channel();
        let (left, has_left) = std::sync::mpsc::channel();
        let (give_waker, waker) = std::sync::mpsc::channel();
        let main = std::thread::spawn(move || {
            let displays = vec![crate::conformance::one_display()];
            let backend = Box::new(ReferenceBackend::new(log, displays).0);
            let _given = give_waker.send(backend.waker());
            let mut program = Outliving {
                traits: LoopTraits::of(&*backend),
                told,
                pump: None,
                left,
                closes: false,
                clock: MonotonicClock::start(),
            };
            backend.run(&mut program).is_ok()
        });
        let waker = waker.recv()?;
        for (served, title) in ["the first", "the second"].into_iter().enumerate() {
            let (mut host, given, asker, scheduler) = prepared(true, true)?;
            let mut world = test_world(types_of(&host))?;
            let mut ctx = ServiceContext::main(&mut world);
            assert!(serve_until(&mut host, &mut ctx, WINDOW, ModuleState::On));
            tell.send(Told::Serve(given_loop(&given)?))?;
            waker.wake();
            let client = ctx.world.resource::<WindowState>()?.client.clone();
            let id = client
                .request_create(&small_spec(title))
                .map_err(|refused| refused.to_string())?;
            assert!(
                until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || client
                    .window(id)
                    .is_ok_and(|view| view.created)),
                "{title}: the loop serves the module"
            );
            assert!(client.shared.link.main_class().is_some(), "{title}");
            ask_leave(asker)?;
            assert!(has_left.recv_timeout(TEST_WAIT_LIMIT)?, "{title}");
            let closed = written
                .ops()
                .iter()
                .filter(|(op, _)| matches!(op, crate::conformance::NativeOp::Destroyed(_)))
                .count();
            assert_eq!(closed, served + 1, "{title}: its window closed with it");
            stop(&mut host, &mut ctx, scheduler);
        }
        tell.send(Told::Close)?;
        waker.wake();
        assert!(main.join().unwrap_or(false), "the loop leaves at the end");
        Ok(())
    }

    /// A loop that is not the one of the module is refused, never served.
    #[test]
    fn another_loop_than_the_one_of_the_windows_is_not_served() {
        struct Other;
        impl MainThreadLoop for Other {
            fn run(self: Box<Self>, _: &dyn EngineEnd) -> Result<(), t3dd_base::EngineError> {
                Ok(())
            }
        }
        let backend = ReferenceBackend::new(NativeLog::default(), Vec::new()).0;
        let refused = ServedPump::begin(Box::new(Other), &LoopTraits::of(&backend)).err();
        assert_eq!(refused.map(|why| why.code), Some(crate::codes::LOOP_FAILED));
    }
}

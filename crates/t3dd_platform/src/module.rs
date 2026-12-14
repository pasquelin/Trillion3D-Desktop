//! The module `window`: what makes the windows a feature a project chooses (§3.3). It declares
//! its settings, its commands, its events, its codes and its facts, and takes the ring of the
//! window the module `input` offers (amendment 7 point 1). Its preparation, off the frame and
//! never on the main thread (`core.md` amendment 46 point 10 (b)), finds the door of the main
//! thread the facade published, reserves the table, the queue and the displays, takes the ring,
//! and gives the door a loop: on the main thread, that loop attaches the thread in the role
//! `Main`, makes the realisation of the system there, and runs until it is asked to leave.
//!
//! **One loop per engine** (`presentation.md` amendment 22): the door passes one loop. A module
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
//! loop goes on serving until the facade asks it to leave, once the modules stopped (point 10
//! (c)). A loop that left already (on a fault, or the system closed the application) closed its
//! windows as it left.

use core::num::NonZeroUsize;
use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{EngineError, HasErrorCode, MonotonicClock};
use t3dd_ecs::{EcsError, World};
use t3dd_module::{
    EngineEnd, HeldResource, LoopLeave, MainThreadDoor, MainThreadLoop, ModuleDeclarations,
    ModuleDefinition, PrepareContext, PreparedModule, RunningModule, ServiceContext, StartOutput,
    StopContext,
};
use t3dd_reflect::value_as;
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue};

use crate::backend::{WindowBackend, WindowError};
use crate::client::{DisplaysSeen, LoopLink, PumpShared, WindowClient, loop_failed};
use crate::codes;
use crate::commands::{self, STATE_RESOURCE, TOPICS, WINDOW_RESOURCES, WindowState};
use crate::facts::FACTS;
use crate::pump::{
    LifeState, PumpOutlets, PumpProducers, WindowPump, WindowSettings, apply_settings,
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
// seeing this declaration: the two names held equal (docs/design/reglages.md, amendment 61).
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
/// refuse at once, and the loop leaves on it (`docs/design/presentation.md` amendment 27). A
/// loop that leaves drops the lives left in its link.
struct PumpLoop {
    life: LifeState,
    clock: MonotonicClock,
    make_backend: BackendMaker,
}

impl MainThreadLoop for PumpLoop {
    fn run(self: Box<Self>, end: &dyn EngineEnd) -> Result<(), EngineError> {
        let Self {
            life,
            clock,
            make_backend,
        } = *self;
        // Asked to leave before it started: it leaves at once, attaching nothing.
        let link = Arc::clone(&life.client.shared.link);
        let _left = LivesDropped(Arc::clone(&link));
        if link.leave.load(Ordering::SeqCst) {
            return Ok(());
        }
        // A loop that cannot start is a loop that left on a fault: the clients refuse then. A
        // life ended before the loop ran attaches nothing: the loop runs without a window, asleep
        // in the loop of the system, and attaches by the next life it is handed
        // (`docs/design/presentation.md` amendment 27). The settings of the life were applied by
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

/// Drops the lives left in the link as the loop leaves, whatever path it leaves by.
struct LivesDropped(Arc<LoopLink>);

impl Drop for LivesDropped {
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
        output.resource(HeldResource {
            name: STATE_RESOURCE,
            remove: remove_state,
        });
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

/// Takes the state of the module out of `world`: whether it was there.
fn remove_state(world: &mut World) -> bool {
    matches!(world.remove_resource::<WindowState>(), Ok(Some(_)))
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
        // it (`core.md` amendment 46 point 10 (c)).
        self.client.shared.ask_close_all();
        context.remove_resource(STATE_RESOURCE);
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};

    use t3dd_base::test_support::{Outcome, TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_base::{
        HostKind, HostProfile, HostSet, KnownModule, ModuleName, MonotonicClock, TrackId,
    };
    use t3dd_command::{HostFacts, Registry};
    use t3dd_ecs::test_support::test_world;
    use t3dd_module::test_support::{
        self, PrepareGiven, TEST_DEDICATED_THREADS, host_values, types_of,
    };
    use t3dd_module::{
        ChangeCause, EngineEnd, LeaveAsker, MainThreadDoor, MainThreadLoop, ModuleHost,
        ModuleState, PresentModule, ServeLent, ServiceContext, Switch, SwitchSense,
    };
    use t3dd_settings::FactSet;
    use t3dd_tasks::test_support::test_scheduler;
    use t3dd_tasks::{AttachedRole, CoreOccupancy};
    use t3dd_topology::CpuTopology;

    use super::{MAIN_THREAD_CAPABILITY, WindowModule};
    use crate::backend::{WindowBackend, WindowError};
    use crate::client::{WindowMode, WindowSpec};
    use crate::commands::WindowState;
    use crate::conformance::{NativeLog, ReferenceBackend};

    /// The directory of the tests: no module beyond those present.
    static DIRECTORY: &[KnownModule] = &[];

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

    static P_INPUT: PresentModule = PresentModule::new(
        t3dd_input::MODULE_NAME,
        &[],
        HostSet::of(&[HostKind::Game]),
        &t3dd_input::MODULE,
    );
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

    /// The loops given the main thread, kept by the door of the tests.
    type Given = Arc<Mutex<Vec<Box<dyn MainThreadLoop>>>>;

    /// The frozen registry of the commands of `host`, its board published, and a door of the main
    /// thread when `door`: what the facade publishes when the conductor leaves the main thread.
    fn commands_of(
        host: &ModuleHost,
        door: bool,
    ) -> Outcome<(Arc<Registry>, Given, Option<LeaveAsker>)> {
        let mut builder = t3dd_command::test_support::test_registry_builder(
            DIRECTORY,
            HostFacts {
                kind: HostKind::Game,
                profile: HostProfile::Development,
                ..HostFacts::for_tests()
            },
        );
        for (_, declared) in host.declarations() {
            for set in declared.command_sets() {
                builder.add_set(set)?;
            }
        }
        builder.publish(Box::new(host.board()))?;
        let given: Given = Arc::default();
        let mut asker = None;
        if door {
            let posted = Arc::clone(&given);
            let (door, leave) = MainThreadDoor::new(Box::new(move |run| {
                posted
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(run);
                true
            }));
            builder.publish(Box::new(door))?;
            asker = Some(leave);
        }
        Ok((Arc::new(builder.freeze()?), given, asker))
    }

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

    /// A host prepared, its loops given, what asks them to leave, its scheduler, and the registry
    /// of its commands, whose events a test listens to.
    type Listening = (
        ModuleHost,
        Given,
        Option<LeaveAsker>,
        t3dd_tasks::Scheduler,
        Arc<Registry>,
    );

    /// As `prepared_with`, with the registry of the commands, whose events a test listens to.
    fn prepared_listening(
        window: &'static PresentModule,
        door: bool,
        window_on: bool,
    ) -> Outcome<Listening> {
        let scheduler = test_scheduler(&CpuTopology::given_one_level(4)?)?;
        let clock = MonotonicClock::start();
        let mut host = ModuleHost::declare(
            &[&P_INPUT, window],
            DIRECTORY,
            host_values(TEST_DEDICATED_THREADS),
            clock,
        )?;
        let (commands, given, asker) = commands_of(&host, door)?;
        let facts = FactSet::new();
        let read = PrepareGiven {
            facts: &facts,
            settings: &[],
            clock,
        };
        let on = move |name: ModuleName| window_on || name != super::MODULE_NAME;
        test_support::prepare(&mut host, &scheduler, &commands, &read, &on)?;
        Ok((host, given, asker, scheduler, commands))
    }

    /// Serves `host` until `name` is in `state`, the graphs of each generation put in force as
    /// node S3 does: whether it came within `TEST_WAIT_LIMIT`.
    fn serve_until(
        host: &mut ModuleHost,
        ctx: &mut ServiceContext<'_>,
        name: &str,
        state: ModuleState,
    ) -> bool {
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            let wanted = host.board().wanted_generation();
            host.graphs_in_force(wanted);
            host.serve(
                ctx,
                ServeLent {
                    settings: None,
                    budget: None,
                },
            );
            host.board().state_of(name) == Some(state)
        })
    }

    /// Switches `name` on or off by the board, for the invocation `invocation`.
    fn switch(host: &ModuleHost, name: &str, on: bool, invocation: u64) -> Outcome {
        let sense = if on {
            SwitchSense::On
        } else {
            SwitchSense::Off { cascade: false }
        };
        drop(host.board().request(
            name,
            Switch {
                sense,
                admin: true,
                invocation,
            },
        )?);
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
            host.board().state_of(super::MODULE_NAME.0),
            Some(ModuleState::Blocked {
                capability: MAIN_THREAD_CAPABILITY
            })
        );
        assert!(
            given
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_empty()
        );
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn the_preparation_gives_the_door_a_loop_and_touches_no_main_thread() -> Outcome {
        let (host, given, asker, scheduler) = prepared(true, true)?;
        assert_ne!(
            host.board().state_of(super::MODULE_NAME.0),
            Some(ModuleState::Blocked {
                capability: MAIN_THREAD_CAPABILITY
            })
        );
        let mut loops = core::mem::take(&mut *given.lock().unwrap_or_else(PoisonError::into_inner));
        assert_eq!(loops.len(), 1, "one loop passed the door");
        // Asked to leave before it runs, the loop leaves as it starts: no loop of the system is
        // made, no window, no attachment of the thread.
        let Some(asker) = asker else {
            return Err("the door is published".into());
        };
        asker.ask();
        let Some(run) = loops.pop() else {
            return Err("a loop was given".into());
        };
        let ran = std::thread::spawn(move || run.run(&NoEnd).is_ok());
        assert!(ran.join().unwrap_or(false));
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn a_module_switched_off_then_on_hands_its_new_life_to_the_loop() -> Outcome {
        let (mut host, given, asker, scheduler) = prepared(true, true)?;
        let mut world = test_world(types_of(&host))?;
        let mut ctx = ServiceContext {
            track: TrackId::MAIN,
            world: &mut world,
            output: None,
        };
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::On
        ));
        let Some(run) = given.lock().unwrap_or_else(PoisonError::into_inner).pop() else {
            return Err("a loop was given".into());
        };
        let main = std::thread::spawn(move || run.run(&NoEnd).is_ok());
        // The loop runs before the module is switched off, as in an engine, where it starts with
        // the engine: its waker set.
        let link = std::sync::Arc::clone(&ctx.world.resource::<WindowState>()?.client.shared.link);
        assert!(until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || link
            .waker
            .get()
            .is_some()));
        switch(&host, super::MODULE_NAME.0, false, 1)?;
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::Off
        ));
        switch(&host, super::MODULE_NAME.0, true, 2)?;
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::On
        ));
        // No second loop at the door: the new life went to the loop already running.
        assert!(
            given
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_empty()
        );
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
        let mut ctx = ServiceContext {
            track: TrackId::MAIN,
            world: &mut world,
            output: None,
        };
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::On
        ));
        let link = std::sync::Arc::clone(&ctx.world.resource::<WindowState>()?.client.shared.link);
        switch(&host, super::MODULE_NAME.0, false, 1)?;
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::Off
        ));
        let Some(run) = given.lock().unwrap_or_else(PoisonError::into_inner).pop() else {
            return Err("a loop was given".into());
        };
        let main = std::thread::spawn(move || run.run(&NoEnd).is_ok());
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
        switch(&host, super::MODULE_NAME.0, true, 2)?;
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::On
        ));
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
        let mut ctx = ServiceContext {
            track: TrackId::MAIN,
            world: &mut world,
            output: None,
        };
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::On
        ));
        let link = Arc::clone(&ctx.world.resource::<WindowState>()?.client.shared.link);
        switch(&host, super::MODULE_NAME.0, false, 1)?;
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::Off
        ));
        let Some(run) = given.lock().unwrap_or_else(PoisonError::into_inner).pop() else {
            return Err("a loop was given".into());
        };
        // The places taken by threads of a scope, held until the loop left.
        std::thread::scope(|scope| {
            let (fillers, full) = take_every_attached_place(scope, &scheduler)?;
            let main = std::thread::spawn(move || run.run(&NoEnd).err().map(|error| error.code));
            assert!(
                until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || link
                    .waker
                    .get()
                    .is_some()),
                "the loop runs without a life"
            );
            switch(&host, super::MODULE_NAME.0, true, 2)?;
            assert!(serve_until(
                &mut host,
                &mut ctx,
                super::MODULE_NAME.0,
                ModuleState::On
            ));
            let left = main.join().map_err(|_| "the loop ran")?;
            assert_eq!(left, Some(full), "the loop leaves on the refusal");
            assert!(link.failed.load(Ordering::Acquire), "the clients refuse");
            let client = ctx.world.resource::<WindowState>()?.client.clone();
            let spec = WindowSpec {
                title: "never made".into(),
                size_px: Some([320, 200]),
                mode: WindowMode::Windowed,
                decorations: true,
                ime: false,
            };
            assert!(
                client.request_create(&spec).is_err(),
                "a window asked of the life refused is refused"
            );
            drop(fillers);
            Outcome::Ok(())
        })?;
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        scheduler.stop();
        Ok(())
    }

    /// A loop that has left keeps no life in its link: one handed after (the module switched on
    /// again) is dropped at once, never kept by the link it keeps. Fault seen failing: the link
    /// left as it was.
    #[test]
    fn a_loop_that_left_keeps_no_life_in_its_link() -> Outcome {
        let (mut host, given, asker, scheduler) = prepared(true, true)?;
        let mut world = test_world(types_of(&host))?;
        let mut ctx = ServiceContext {
            track: TrackId::MAIN,
            world: &mut world,
            output: None,
        };
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::On
        ));
        let link = Arc::clone(&ctx.world.resource::<WindowState>()?.client.shared.link);
        let Some(run) = given.lock().unwrap_or_else(PoisonError::into_inner).pop() else {
            return Err("a loop was given".into());
        };
        let main = std::thread::spawn(move || run.run(&NoEnd).is_ok());
        assert!(until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || link
            .waker
            .get()
            .is_some()));
        switch(&host, super::MODULE_NAME.0, false, 1)?;
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::Off
        ));
        let Some(asker) = asker else {
            return Err("the door is published".into());
        };
        asker.ask();
        assert!(main.join().unwrap_or(false), "it leaves without an error");
        switch(&host, super::MODULE_NAME.0, true, 2)?;
        assert!(
            until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                let wanted = host.board().wanted_generation();
                host.graphs_in_force(wanted);
                host.serve(
                    &mut ctx,
                    ServeLent {
                        settings: None,
                        budget: None,
                    },
                );
                host.board().state_of(super::MODULE_NAME.0) == Some(ModuleState::On)
            }),
            "the module prepares a next life: {:?}",
            host.board().state_of(super::MODULE_NAME.0)
        );
        assert!(link.next.pop().is_none(), "no life kept in the link");
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        scheduler.stop();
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
        let spec = WindowSpec {
            title: title.into(),
            size_px: Some([320, 200]),
            mode: WindowMode::Windowed,
            decorations: true,
            ime: false,
        };
        let id = client
            .request_create(&spec)
            .map_err(|refused| refused.to_string())?;
        assert!(
            until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || client
                .window(id)
                .is_ok_and(|view| view.created)),
            "the loop serves the life running"
        );
        let Some(asker) = asker else {
            return Err("the door is published".into());
        };
        asker.ask();
        assert!(main.join().unwrap_or(false));
        host.stop_all(ctx, ChangeCause::HostStop);
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn a_start_cancelled_then_asked_again_takes_the_ring_back() -> Outcome {
        // Prepared, its life passed to the loop, then switched off before its start: the life
        // ends, its ring given back, and the next start takes it again.
        let (mut host, given, asker, scheduler) = prepared_with(&P_WINDOW_NOTED, true, true)?;
        let mut world = test_world(types_of(&host))?;
        let mut ctx = ServiceContext {
            track: TrackId::MAIN,
            world: &mut world,
            output: None,
        };
        let Some(run) = given.lock().unwrap_or_else(PoisonError::into_inner).pop() else {
            return Err("a loop was given".into());
        };
        let main = std::thread::spawn(move || run.run(&NoEnd).is_ok());
        // The loop runs, as in an engine, where it starts with the engine: its thread attached,
        // its realisation made, the module not installed yet.
        assert!(until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            CANCELLED_LOOP_MADE.load(Ordering::SeqCst)
        }));
        assert_eq!(
            host.board().state_of(super::MODULE_NAME.0),
            Some(ModuleState::Starting)
        );
        switch(&host, super::MODULE_NAME.0, false, 1)?;
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::Off
        ));
        switch(&host, super::MODULE_NAME.0, true, 2)?;
        assert!(
            serve_until(&mut host, &mut ctx, super::MODULE_NAME.0, ModuleState::On),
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
        let mut ctx = ServiceContext {
            track: TrackId::MAIN,
            world: &mut world,
            output: None,
        };
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::On
        ));
        let Some(run) = given.lock().unwrap_or_else(PoisonError::into_inner).pop() else {
            return Err("a loop was given".into());
        };
        let main = std::thread::spawn(move || run.run(&NoEnd).is_ok());
        assert!(until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            BARE_LOOP_MADE.load(Ordering::SeqCst)
        }));
        // The loop read the displays at its first passage and found none.
        let client = ctx.world.resource::<WindowState>()?.client.clone();
        assert!(until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            client.shared.link.displays_seen() == crate::client::DisplaysSeen::None
        }));
        switch(&host, super::MODULE_NAME.0, false, 1)?;
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::Off
        ));
        switch(&host, super::MODULE_NAME.0, true, 2)?;
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::Blocked {
                capability: super::DISPLAY_CAPABILITY
            }
        ));
        assert!(client.shared.link.awaits_display());
        // Switched off while blocked: the wait forgotten, nothing read for it any more.
        switch(&host, super::MODULE_NAME.0, false, 3)?;
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::Off
        ));
        assert!(!client.shared.link.awaits_display());
        let Some(asker) = asker else {
            return Err("the door is published".into());
        };
        asker.ask();
        assert!(main.join().unwrap_or(false));
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        scheduler.stop();
        Ok(())
    }

    /// The module asked on without a display waits blocked: its commands are refused at the gate
    /// by `module.blocked`, with what it misses, never by a gate that would say it off, nor
    /// passed to a state the module has not made.
    #[test]
    fn a_window_without_a_display_says_blocked_at_the_gate() -> Outcome {
        let (mut host, given, asker, scheduler, commands) =
            prepared_listening(&P_WINDOW_BARE, true, true)?;
        let mut world = test_world(types_of(&host))?;
        let mut ctx = ServiceContext {
            track: TrackId::MAIN,
            world: &mut world,
            output: None,
        };
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::On
        ));
        let Some(run) = given.lock().unwrap_or_else(PoisonError::into_inner).pop() else {
            return Err("a loop was given".into());
        };
        let main = std::thread::spawn(move || run.run(&NoEnd).is_ok());
        let client = ctx.world.resource::<WindowState>()?.client.clone();
        assert!(until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            client.shared.link.displays_seen() == crate::client::DisplaysSeen::None
        }));
        switch(&host, super::MODULE_NAME.0, false, 1)?;
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::Off
        ));
        switch(&host, super::MODULE_NAME.0, true, 2)?;
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::Blocked {
                capability: super::DISPLAY_CAPABILITY
            }
        ));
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
        switch(&host, super::MODULE_NAME.0, false, 3)?;
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::Off
        ));
        let Some(asker) = asker else {
            return Err("the door is published".into());
        };
        asker.ask();
        assert!(main.join().unwrap_or(false));
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn window_off_costs_nothing() -> Outcome {
        let threads = test_scheduler(&CpuTopology::given_one_level(4)?)?;
        let before = threads.thread_list().len();
        threads.stop();
        let (host, given, _asker, scheduler) = prepared(true, false)?;
        assert_eq!(
            host.board().state_of(super::MODULE_NAME.0),
            Some(ModuleState::Off)
        );
        // No loop given, no thread of its own.
        assert!(
            given
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_empty()
        );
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
        let mut ctx = ServiceContext {
            track: TrackId::MAIN,
            world: &mut world,
            output: None,
        };
        assert!(serve_until(
            &mut host,
            &mut ctx,
            super::MODULE_NAME.0,
            ModuleState::On
        ));
        let Some(run) = given.lock().unwrap_or_else(PoisonError::into_inner).pop() else {
            return Err("a loop was given".into());
        };
        let main = std::thread::spawn(move || run.run(&NoEnd).is_ok());
        let client = ctx.world.resource::<WindowState>()?.client.clone();
        client
            .register_line(Box::new(SlowLine))
            .map_err(|refused| refused.to_string())?;
        let spec = WindowSpec {
            title: "slow".into(),
            size_px: Some([320, 200]),
            mode: WindowMode::Windowed,
            decorations: true,
            ime: false,
        };
        let id = client
            .request_create(&spec)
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
        let Some(asker) = asker else {
            return Err("the door is published".into());
        };
        asker.ask();
        assert!(main.join().unwrap_or(false));
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        scheduler.stop();
        Ok(())
    }
}

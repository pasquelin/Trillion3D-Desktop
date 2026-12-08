//! The module `window`: what makes the windows a feature a project chooses (§3.3). It declares
//! its settings, its commands, its events, its codes and its facts, and takes the ring of the
//! window the module `input` offers (amendment 7 point 1). Its preparation, off the frame and
//! never on the main thread (`core.md` amendment 46 point 10 (b)), finds the door of the main
//! thread the facade published, reserves the table, the queue and the displays, takes the ring,
//! and gives the door a loop: on the main thread, that loop attaches the thread in the role
//! `Main`, makes the realisation of the system there, and runs until it is asked to leave.
//!
//! **Without a door** — the conductor kept the main thread, `window` being off at the start or
//! the profile without a window —, the module is blocked by its name (`window.main_thread`): the
//! main thread does not change hands in operation. Under tvOS and visionOS, where winit has no
//! path, it is blocked by its name too (`window.system`).
//!
//! **Its stop** asks the loop to close every window, its surfaces first, and never waits: the
//! loop goes on serving until the facade asks it to leave, once the modules stopped (point 10
//! (c)). A loop that left already (on a fault, or the system closed the application) closed its
//! windows as it left.

use core::num::NonZeroUsize;
use std::sync::Arc;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, HasErrorCode, MonotonicClock};
use t3dd_ecs::{EcsError, World};
use t3dd_module::{
    EngineEnd, HeldResource, LoopLeave, MainThreadDoor, MainThreadLoop, ModuleDeclarations,
    ModuleDefinition, ModuleOpener, PrepareContext, PreparedModule, RunningModule, ServiceContext,
    StartOutput, StopContext,
};
use t3dd_reflect::value_as;
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue};

use crate::client::{PumpShared, WindowClient};
use crate::codes;
use crate::commands::{self, STATE_RESOURCE, TOPICS, WINDOW_RESOURCES, WindowState};
use crate::facts::FACTS;
use crate::pump::{PumpOutlets, PumpProducers, WindowSettings};
use crate::settings::{ClosePolicy, WindowBaseSettings, WindowDisplaySettings};

/// Fixed (format): the name a project takes the module under, as its manifest writes it
/// (`[package.metadata.t3dd.module]` of `t3dd_platform`).
pub const MODULE_NAME: t3dd_base::ModuleName = t3dd_base::ModuleName("window");

/// Fixed (format): the module whose offer the window takes, and the offer.
const INPUT_MODULE: &str = "input";

/// Fixed (format): the capability a module of the window misses without the door of the main
/// thread.
const MAIN_THREAD_CAPABILITY: &str = "window.main_thread";

/// The sets of settings of the module, in the order they are declared.
const SETTING_SETS: &[&SettingSetDecl] = &[WindowBaseSettings::DECL, WindowDisplaySettings::DECL];

/// The module `window`.
#[derive(Debug, Default)]
pub struct WindowModule;

/// The module `window`, which the generated list of a game names.
pub static MODULE: WindowModule = WindowModule;

/// The values of the settings of the module, as its preparation was given them.
fn settings_of(
    context: &PrepareContext<'_>,
) -> Result<(WindowBaseSettings, WindowSettings), EngineError> {
    let base: WindowBaseSettings = context.settings_or_default(WindowBaseSettings::DECL);
    let display: WindowDisplaySettings = context.settings_or_default(WindowDisplaySettings::DECL);
    let sized = |count: usize| NonZeroUsize::new(count).ok_or_else(out_of_bounds);
    let settings = WindowSettings {
        pump_class: base.pump_class,
        max: sized(usize::from(base.max))?,
        request_capacity: sized(usize::try_from(base.request_capacity).unwrap_or(0))?,
        display_max: sized(usize::from(display.max))?,
        read_retries: display.read_retries,
        close_policy: base.close_policy,
        initial_size_permille: base.initial_size_permille,
    };
    Ok((base, settings))
}

/// The refusal of settings that give no size: only a host that gives values the registry did not
/// check sees it.
fn out_of_bounds() -> EngineError {
    EngineError::new(
        t3dd_settings::codes::OUT_OF_RANGE,
        t3dd_base::message!(
            "the settings window.max, window.request_capacity and window.display.max give no size to the table of the windows";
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
        declared.error_codes(codes::LIST.codes);
        declared.resources(&WINDOW_RESOURCES);
        declared.commands(&commands::SET);
        for fact in FACTS {
            declared.fact(fact);
        }
        declared.takes(INPUT_MODULE, t3dd_input::WINDOW_RING);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(prepared(context)?))
    }
}

/// The preparation of the module, off the frame and off the main thread: the door found, the
/// table and the queue reserved, the ring taken, and the loop given to the door.
#[cfg(not(any(target_os = "tvos", target_os = "visionos")))]
fn prepared(context: &mut PrepareContext<'_>) -> Result<Prepared, EngineError> {
    let commands = context.shared_commands();
    let Some(door) = t3dd_command::published::<MainThreadDoor>(&commands) else {
        return Err(context.blocked(
            MAIN_THREAD_CAPABILITY,
            t3dd_base::message!(
                "the conductor holds the main thread since the start";
                hint = "take the module window on at the start, then start again"
            ),
            None,
        ));
    };
    let (base, settings) = settings_of(context)?;
    let shared = Arc::new(PumpShared::new(
        settings.max,
        settings.request_capacity,
        settings.display_max,
    ));
    let client = WindowClient {
        shared: Arc::clone(&shared),
    };
    let producers =
        PumpProducers::of_lease(context.take_offer(INPUT_MODULE, t3dd_input::WINDOW_RING)?);
    let topics = TOPICS
        .iter()
        .map(|topic| context.emitter(topic))
        .collect::<Result<Vec<_>, _>>()?;
    let outlets = PumpOutlets {
        facts: Some(context.facts_out().clone()),
        topics,
    };
    let given = PumpLoop {
        opener: context.opener().clone(),
        client: client.clone(),
        producers,
        outlets,
        settings,
        clock: context.clock(),
    };
    door.give(Box::new(given), Arc::new(PumpLeave(Arc::clone(&shared))))?;
    Ok(Prepared {
        state: WindowState {
            client,
            initial_mode: base.initial_mode,
            ime_default: base.ime_default,
            request_capacity: base.request_capacity,
        },
    })
}

/// Under tvOS and visionOS winit has no path (W8): the module is blocked by its name.
#[cfg(any(target_os = "tvos", target_os = "visionos"))]
fn prepared(context: &mut PrepareContext<'_>) -> Result<Prepared, EngineError> {
    Err(context.blocked(
        "window.system",
        t3dd_base::message!(
            "no library of windows carries this system yet";
            hint = "a stable version of winit that carries it opens the module by the code of iOS"
        ),
        None,
    ))
}

/// The loop given the main thread: on that thread, it attaches it, makes the realisation of the
/// system, and runs.
#[cfg(not(any(target_os = "tvos", target_os = "visionos")))]
struct PumpLoop {
    opener: ModuleOpener,
    client: WindowClient,
    producers: PumpProducers,
    outlets: PumpOutlets,
    settings: WindowSettings,
    clock: MonotonicClock,
}

#[cfg(not(any(target_os = "tvos", target_os = "visionos")))]
impl MainThreadLoop for PumpLoop {
    fn run(self: Box<Self>, end: &dyn EngineEnd) -> Result<(), EngineError> {
        let Self {
            opener,
            client,
            producers,
            outlets,
            settings,
            clock,
        } = *self;
        // Asked to leave before it started: it leaves at once, attaching nothing.
        if client
            .shared
            .leave
            .load(core::sync::atomic::Ordering::SeqCst)
        {
            return Ok(());
        }
        let attached = opener
            .attach_main_thread(settings.pump_class, t3dd_tasks::CoreOccupancy::Sleeping)
            .map_err(|error| EngineError::new(error.code(), attach_refused()))?;
        let backend = crate::winit_backend::WinitBackend::new()?;
        let pump = crate::pump::WindowPump::new(
            Some(attached),
            Box::new(backend),
            producers,
            &client,
            outlets,
            &settings,
            clock,
        )?;
        pump.run(end)?;
        Ok(())
    }
}

/// The refusal of the attachment of the main thread.
fn attach_refused() -> t3dd_base::ErrorMessage {
    t3dd_base::message!(
        "the loop of the windows could not attach the main thread to the scheduler; its code says why";
        hint = "raise task.attached_participants_max, or read the journal"
    )
}

/// What asks the loop to leave, from any thread.
struct PumpLeave(Arc<PumpShared>);

impl LoopLeave for PumpLeave {
    fn leave(&self) {
        self.0.ask_leave();
    }
}

/// The refusal of the state of the module by the world: the code of `error` kept.
fn not_in_world(error: &EcsError) -> EngineError {
    EngineError::new(
        error.code(),
        t3dd_base::message!(
            "the state of the module window does not enter the world: the world refused it; its code says why"
        ),
    )
}

/// The module prepared: the state its commands read.
struct Prepared {
    state: WindowState,
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        let client = self.state.client.clone();
        ctx.world
            .insert_resource(self.state)
            .map_err(|error| not_in_world(&error))?;
        output.resource(HeldResource {
            name: STATE_RESOURCE,
            remove: remove_state,
        });
        Ok(Box::new(Running { client }))
    }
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
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        values: &dyn SettingSetValue,
        ctx: &mut ServiceContext<'_>,
    ) {
        let shared = &self.client.shared;
        if let Some(base) = value_as::<WindowBaseSettings>(values) {
            shared.close_stops.store(
                base.close_policy == ClosePolicy::Stop,
                core::sync::atomic::Ordering::Relaxed,
            );
            shared.size_permille.store(
                u32::from(base.initial_size_permille),
                core::sync::atomic::Ordering::Relaxed,
            );
            if let Ok(mut state) = ctx.world.resource_mut::<WindowState>() {
                state.initial_mode = base.initial_mode;
                state.ime_default = base.ime_default;
            }
        } else if let Some(display) = value_as::<WindowDisplaySettings>(values) {
            shared.displays.set_read_retries(display.read_retries);
        }
    }

    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        // The loop closes every window at its next turn, surfaces first; the stop never waits for
        // it (`core.md` amendment 46 point 10 (c)).
        self.client.shared.ask_close_all();
        context.remove_resource(STATE_RESOURCE);
    }
}

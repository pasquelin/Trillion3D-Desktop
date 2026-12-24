//! The module `system_ui`: a module a project chooses, which requires `window`. Its installation
//! hands the loop of the windows the line of the headers, or says the system is not served; its stop
//! asks that line to give everything back to the system. It has no point of service.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{EngineError, ModuleName};
use t3dd_ecs::{Resource, ResourceSet, World};
use t3dd_module::{
    HeldResource, ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule,
    RunningModule, ServiceContext, StartOutput, StopContext, TopicEmitter,
};
use t3dd_platform::WindowClient;
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue};

use crate::settings::{ButtonsSettings, FullScreenSettings, HeaderSettings, Values};
use crate::state::{Shared, SystemUi};

/// Fixed (format): the name a project takes the module under, its domain of commands.
pub const MODULE_NAME: ModuleName = ModuleName("system_ui");

/// The state of the module in the world: what its commands and the interface reach.
#[derive(Debug, Reflect, Resource)]
#[reflect(name = "system_ui.state")]
pub(crate) struct SystemUiState {
    #[reflect(skip)]
    pub(crate) ui: SystemUi,
}

/// The name of the state, as the installation registers it.
const STATE_RESOURCE: &str = <SystemUiState as Resource>::DECL.desc.stable_name;

/// The resources of the module, for the registry of the types of its world.
pub(crate) static SYSTEM_UI_RESOURCES: ResourceSet = ResourceSet {
    module: MODULE_NAME.0,
    resources: &[SystemUiState::DECL],
    events: &[],
};

/// The headers of the windows, as the interface reaches them at its point of service; `None` when
/// the module `system_ui` is absent, off, or not installed in `world`.
pub fn system_ui(world: &World) -> Option<SystemUi> {
    world
        .resource::<SystemUiState>()
        .ok()
        .map(|state| state.ui.clone())
}

/// The module `system_ui`, which the generated list of a game names.
pub static MODULE: SystemUiModule = SystemUiModule::new(|_| {});

/// The module `system_ui`.
#[derive(Debug)]
pub struct SystemUiModule {
    given: fn(&SystemUi),
}

impl SystemUiModule {
    /// The module, whose service is handed to `given` at each start too: for a program whose
    /// interface draws outside of the world, where [`system_ui`] is not read.
    pub const fn new(given: fn(&SystemUi)) -> Self {
        Self { given }
    }
}

impl ModuleDefinition for SystemUiModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        for set in [
            ButtonsSettings::DECL,
            HeaderSettings::DECL,
            FullScreenSettings::DECL,
        ] {
            declared.settings(set);
        }
        declared.error_codes(&crate::codes::LIST);
        declared.resources(&SYSTEM_UI_RESOURCES);
        declared.commands(&crate::commands::SET);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Prepared {
            given: self.given,
            values: Values {
                buttons: context.settings_or_default(ButtonsSettings::DECL),
                header: context.settings_or_default(HeaderSettings::DECL),
                full_screen: context.settings_or_default(FullScreenSettings::DECL),
            },
            events: Events {
                buttons_changed: context.emitter(crate::commands::BUTTONS_CHANGED.name)?,
                exit_given_up: context.emitter(crate::commands::EXIT_GIVEN_UP.name)?,
            },
        }))
    }
}

/// The module prepared: its settings, and its events.
struct Prepared {
    given: fn(&SystemUi),
    values: Values,
    events: Events,
}

/// What emits the events of the module.
#[cfg_attr(
    not(target_os = "macos"),
    expect(dead_code, reason = "no line emits them there yet")
)]
struct Events {
    buttons_changed: TopicEmitter,
    exit_given_up: TopicEmitter,
}

/// The refusal of the installation, the code of `error` kept.
fn not_installed(error: &impl t3dd_base::HasErrorCode) -> EngineError {
    EngineError::new(
        error.code(),
        t3dd_base::message!("the module system_ui could not place its state"),
    )
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        let Some(client) = t3dd_platform::window_client(ctx.world) else {
            return Err(EngineError::new(
                crate::codes::UNAVAILABLE,
                t3dd_base::message!(
                    "the module window, which system_ui requires, is not installed"
                ),
            ));
        };
        let shared = Arc::new(Shared::new(client.slots(), self.values));
        let ui = SystemUi {
            shared,
            windows: client.clone(),
            available: cfg!(target_os = "macos"),
        };
        ctx.world
            .insert_resource(SystemUiState { ui: ui.clone() })
            .map_err(|error| not_installed(&error))?;
        output.resource(HeldResource::of::<SystemUiState>(STATE_RESOURCE));
        serve(&client, &ui.shared, self.events)?;
        (self.given)(&ui);
        Ok(Box::new(Running {
            shared: ui.shared,
            client,
        }))
    }
}

/// Hands the loop the line of the headers.
#[cfg(target_os = "macos")]
fn serve(client: &WindowClient, shared: &Arc<Shared>, events: Events) -> Result<(), EngineError> {
    use crate::shell::header::{
        appkit,
        line::{ButtonsLine, Told},
    };

    let shared = Arc::clone(shared);
    client
        .serve_headers(Box::new(move || {
            Box::new(ButtonsLine::new(
                shared,
                Box::new(appkit::boxed),
                Box::new(move |window, told| {
                    let raw = window.raw();
                    let (slot, generation) = (u64::from(raw.index()), raw.generation().get());
                    let (event, sends) = match told {
                        Told::ButtonsChanged => (&events.buttons_changed, 0),
                        Told::ExitGivenUp(sends) => (&events.exit_given_up, sends),
                    };
                    event.emit([slot, u64::from(generation), sends, 0, 0, 0]);
                }),
            ))
        }))
        .map_err(|error| error.0)
}

/// Says that this system is not served.
#[cfg(not(target_os = "macos"))]
fn serve(client: &WindowClient, _shared: &Arc<Shared>, _events: Events) -> Result<(), EngineError> {
    client.headers_unavailable();
    Ok(())
}

/// The module running.
struct Running {
    shared: Arc<Shared>,
    client: WindowClient,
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
        let mut next = Values::clone(&self.shared.values.load());
        if let Some(buttons) = value_as::<ButtonsSettings>(values) {
            next.buttons = buttons.clone();
        } else if let Some(header) = value_as::<HeaderSettings>(values) {
            next.header = header.clone();
        } else if let Some(full_screen) = value_as::<FullScreenSettings>(values) {
            next.full_screen = full_screen.clone();
        }
        self.shared.values.store(Arc::new(next));
        self.client.wake_loop();
    }

    /// The loop told that the headers are served no more, the line asked to give everything back.
    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        self.client.headers_absent();
        self.shared.stopping.store(true, Ordering::Release);
        self.client.wake_loop();
        context.remove_resource(STATE_RESOURCE);
    }
}

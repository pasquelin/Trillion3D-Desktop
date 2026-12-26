//! The module `system_ui`: a module a project chooses, which requires `window`. Its installation
//! hands the loop of the windows the line of the headers, of the boxes, of the surfaces and of the bubbles, or says the system is not
//! served; its stop asks that line to give everything back to the system. It has no point of service.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{EngineError, ModuleName};
use t3dd_ecs::{Resource, ResourceSet, World};
use t3dd_module::{
    FactOutbox, HeldResource, ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule,
    RunningModule, ServiceContext, StartOutput, StopContext, TopicEmitter,
};
use t3dd_platform::{WindowClient, WindowId};
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue, fact_names};

use crate::alert::AlertShared;
use crate::file_dialog::FileDialogShared;
use crate::notification::NotificationShared;
use crate::popup::{PopupShared, PopupTold};
use crate::settings::{
    ButtonsSettings, FullScreenSettings, HeaderSettings, NotificationSettings, OsDialogSettings,
    PopupSettings, Values,
};
use crate::state::{Shared, SystemUi};

/// Fixed (format): the name a project takes the module under, its domain of commands.
pub const MODULE_NAME: ModuleName = ModuleName("system_ui");

// The settings, under this module, name it as the provider of its fact without seeing this name.
t3dd_base::named_below! {
    MODULE_NAME.0 => t3dd_settings::fact_providers::SYSTEM_UI,
}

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
            OsDialogSettings::DECL,
            NotificationSettings::DECL,
            PopupSettings::DECL,
        ] {
            declared.settings(set);
        }
        declared.fact(fact_names::PLATFORM_APPEARANCE_SCROLLBARS);
        declared.error_codes(&crate::codes::LIST);
        declared.resources(&SYSTEM_UI_RESOURCES);
        declared.commands(&crate::commands::SET);
        declared.commands(&crate::desktop_commands::SET);
        declared.commands(&crate::alert_commands::SET);
        declared.commands(&crate::file_dialog_commands::SET);
        declared.commands(&crate::notification_commands::SET);
        declared.commands(&crate::popup_commands::SET);
        declared.commands(&crate::tip_commands::SET);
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
                os_dialog: context.settings_or_default(OsDialogSettings::DECL),
                notification: context.settings_or_default(NotificationSettings::DECL),
                popup: context.settings_or_default(PopupSettings::DECL),
            },
            events: Events {
                buttons_changed: context.emitter(crate::commands::BUTTONS_CHANGED.name)?,
                exit_given_up: context.emitter(crate::commands::EXIT_GIVEN_UP.name)?,
                desktop_changed: context.emitter(crate::desktop_commands::DESKTOP_CHANGED.name)?,
            },
            alert_answered: context.emitter(crate::alert_commands::ANSWERED.name)?,
            file_dialog_answered: context.emitter(crate::file_dialog_commands::ANSWERED.name)?,
            file_dialog_cancelled: context.emitter(crate::file_dialog_commands::CANCELLED.name)?,
            notification_refused: context.emitter(crate::notification_commands::REFUSED.name)?,
            popups: PopupEvents {
                opened: context.emitter(crate::popup_commands::OPENED.name)?,
                moved: context.emitter(crate::popup_commands::MOVED.name)?,
                closed: context.emitter(crate::popup_commands::CLOSED.name)?,
                activation: context.emitter(crate::popup_commands::ACTIVATION_CHANGED.name)?,
                box_opened: context.emitter(crate::popup_commands::BOX_OPENED.name)?,
            },
            facts: context.facts_out().clone(),
            #[cfg(target_os = "linux")]
            opener: context.opener().clone(),
        }))
    }
}

/// The module prepared: its settings, and its events.
struct Prepared {
    given: fn(&SystemUi),
    values: Values,
    events: Events,
    alert_answered: TopicEmitter,
    file_dialog_answered: TopicEmitter,
    file_dialog_cancelled: TopicEmitter,
    notification_refused: TopicEmitter,
    popups: PopupEvents,
    facts: FactOutbox,
    /// What starts the thread that follows the desktop, one for each box of files, and the
    /// one that looks what the desktop has to show them.
    #[cfg(target_os = "linux")]
    opener: t3dd_module::ModuleOpener,
}

/// What emits the events of the surfaces.
struct PopupEvents {
    opened: TopicEmitter,
    moved: TopicEmitter,
    closed: TopicEmitter,
    activation: TopicEmitter,
    box_opened: TopicEmitter,
}

impl PopupEvents {
    fn tell(&self, told: PopupTold) {
        let of = |id: u64, window: WindowId, word: u64| {
            let raw = window.raw();
            let (slot, generation) = (u64::from(raw.index()), raw.generation().get());
            [id, slot, u64::from(generation), word, 0, 0]
        };
        let (event, words) = match told {
            PopupTold::Opened(id, window) => (&self.opened, of(id, window, 0)),
            PopupTold::Moved(id, window) => (&self.moved, of(id, window, 0)),
            PopupTold::Closed(id, window, cause) => (&self.closed, of(id, window, cause.word())),
            PopupTold::Active(active) => (&self.activation, [u64::from(active), 0, 0, 0, 0, 0]),
            PopupTold::BoxOpened { files } => (&self.box_opened, [u64::from(files), 0, 0, 0, 0, 0]),
        };
        event.emit(words);
    }
}

/// What emits the events of the module.
struct Events {
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "linux", windows)),
        expect(dead_code, reason = "no line emits it there yet")
    )]
    buttons_changed: TopicEmitter,
    #[cfg_attr(
        not(target_os = "macos"),
        expect(dead_code, reason = "the exit is asked again under macOS alone")
    )]
    exit_given_up: TopicEmitter,
    #[cfg_attr(
        not(target_os = "linux"),
        expect(
            dead_code,
            reason = "no desktop is followed where the system draws the buttons"
        )
    )]
    desktop_changed: TopicEmitter,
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
        let (answered, loop_client) = (self.alert_answered, client.clone());
        let alerts = Arc::new(AlertShared::new(Box::new(move |request, answer| {
            let (button, origin) = (u64::from(answer.button), answer.origin.word());
            answered.emit([request, button, origin, 0, 0, 0]);
            // The interface reads the answer, the main thread shows the next alert.
            loop_client.wake_loop();
        })));
        let (chosen, cancelled) = (self.file_dialog_answered, self.file_dialog_cancelled);
        let loop_client = client.clone();
        let file_dialogs = Arc::new(FileDialogShared::new(Box::new(move |request, answer| {
            if answer.cancelled() {
                cancelled.emit([request, answer.origin.word(), 0, 0, 0, 0]);
            } else {
                let count = t3dd_base::saturated_u32(answer.paths.len());
                chosen.emit([request, u64::from(count), 0, 0, 0, 0]);
            }
            loop_client.wake_loop();
        })));
        let refused = self.notification_refused;
        let notifications = Arc::new(NotificationShared::new(
            bundle_identifier(),
            Box::new(move |refusal| {
                refused.emit([refusal.word(), 0, 0, 0, 0, 0]);
            }),
        ));
        let events = self.popups;
        let loop_client = client.clone();
        let popups = Arc::new(PopupShared::new(Box::new(move |told| {
            events.tell(told);
            // The interface hears it, and the main thread follows the pool.
            loop_client.wake_loop();
        })));
        let ui = SystemUi {
            shared,
            alerts,
            file_dialogs,
            notifications,
            popups,
            tips: Arc::default(),
            windows: client.clone(),
            available: cfg!(target_os = "macos"),
        };
        ctx.world
            .insert_resource(SystemUiState { ui: ui.clone() })
            .map_err(|error| not_installed(&error))?;
        output.resource(HeldResource::of::<SystemUiState>(STATE_RESOURCE));
        #[cfg(target_os = "linux")]
        serve(&client, &ui, self.events, self.facts, self.opener)?;
        #[cfg(not(target_os = "linux"))]
        serve(&client, &ui, self.events, self.facts)?;
        (self.given)(&ui);
        Ok(Box::new(Running {
            shared: ui.shared,
            alerts: ui.alerts,
            file_dialogs: ui.file_dialogs,
            popups: ui.popups,
            client,
        }))
    }
}

/// The identifier of the bundle the program runs from; none where the system has no bundle.
fn bundle_identifier() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        crate::shell::bundle::identifier()
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// Hands the loop the line of the headers, of the alerts, of the boxes of files, of the surfaces and of the bubbles.
#[cfg(target_os = "macos")]
fn serve(
    client: &WindowClient,
    ui: &SystemUi,
    events: Events,
    facts: FactOutbox,
) -> Result<(), EngineError> {
    use crate::shell::appkit::AppKitSheets;
    use crate::shell::header::{
        appkit,
        line::{ButtonsLine, Told},
    };
    use crate::shell::line::SystemLine;
    use crate::shell::popup::{PopupsLine, appkit::AppKitDesk};
    use crate::shell::sheet::SheetsLine;
    use crate::shell::tips::{TipsLine, appkit::AppKitTips};

    let (shared, alerts) = (Arc::clone(&ui.shared), Arc::clone(&ui.alerts));
    let file_dialogs = Arc::clone(&ui.file_dialogs);
    let (popups, windows) = (Arc::clone(&ui.popups), client.clone());
    let tips = Arc::clone(&ui.tips);
    client
        .serve_headers(Box::new(move || {
            let alerts = SheetsLine::new(
                alerts,
                Arc::clone(&shared),
                Box::new(AppKitSheets::default()),
            );
            let file_dialogs = SheetsLine::new(
                file_dialogs,
                Arc::clone(&shared),
                Box::new(AppKitSheets::default()),
            );
            let desk = AppKitDesk::new(windows.clone(), facts);
            let popups = PopupsLine::new(popups, Arc::clone(&shared), windows, Box::new(desk));
            let tips = TipsLine::new(tips, Arc::clone(&shared), Box::new(AppKitTips));
            let header = ButtonsLine::new(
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
            );
            Box::new(SystemLine {
                header: Box::new(header),
                parts: vec![
                    Box::new(alerts),
                    Box::new(file_dialogs),
                    Box::new(popups),
                    Box::new(tips),
                ],
            })
        }))
        .map_err(|error| error.0)
}

/// Hands the loop the line of the headers whose buttons the interface draws, and of the boxes of files
/// of the desktop; nothing else is served.
#[cfg(target_os = "linux")]
fn serve(
    client: &WindowClient,
    ui: &SystemUi,
    events: Events,
    facts: FactOutbox,
    opener: t3dd_module::ModuleOpener,
) -> Result<(), EngineError> {
    use t3dd_base::MonotonicClock;
    use t3dd_tasks::{DedicatedContext, DedicatedSpec};

    use crate::desktop::{DesktopChoices, DesktopSource};
    use crate::drawn::{line::DrawnLine, portal};
    use crate::shell::file_dialog::desktop::{DesktopBoxes, look::WaysLine};
    use crate::shell::line::SystemLine;
    use crate::shell::sheet::SheetsLine;

    /// Fixed (format): the name of the thread that follows the desktop, in the list of the threads.
    const THREAD_NAME: &str = "system_ui.desktop";

    no_scrollbars_said(&facts)?;
    let (shared, windows) = (Arc::clone(&ui.shared), client.clone());
    let file_dialogs = Arc::clone(&ui.file_dialogs);
    let (buttons_changed, desktop_changed) = (events.buttons_changed, events.desktop_changed);
    client
        .serve_headers(Box::new(move || {
            let asked = Arc::clone(&file_dialogs);
            let boxes = DesktopBoxes::new(Arc::clone(&shared), asked, opener.clone());
            let file_dialogs = SheetsLine::new(file_dialogs, Arc::clone(&shared), Box::new(boxes));
            let ways = WaysLine {
                shared: Arc::clone(&shared),
                opener: opener.clone(),
                windows: windows.clone(),
            };
            let followed = Arc::clone(&shared);
            let follow = move || {
                let within = followed.values.load().header.desktop_answer_ms;
                let within = core::time::Duration::from_millis(u64::from(within));
                let kept = Arc::clone(&followed);
                let body = Box::new(move |_: &DedicatedContext| {
                    portal::follow(&followed, within, &|| {
                        desktop_changed.emit(Default::default());
                        windows.wake_loop();
                    });
                });
                let spec = DedicatedSpec::sleeping_service(THREAD_NAME);
                if let Err(refused) = opener.spawn_dedicated(spec, body) {
                    use t3dd_base::HasErrorCode as _;
                    kept.desktop.say(DesktopChoices {
                        source: DesktopSource::Refused(refused.code().as_str().to_owned()),
                        ..DesktopChoices::default()
                    });
                }
            };
            let clock = MonotonicClock::start();
            let header = DrawnLine::new(
                shared,
                drawn_buttons_told(buttons_changed),
                Box::new(follow),
                Box::new(move || clock.now()),
            );
            Box::new(SystemLine {
                header: Box::new(header),
                parts: vec![Box::new(file_dialogs), Box::new(ways)],
            })
        }))
        .map_err(|error| error.0)
}

/// Says that the bars of scrolling the person chose are not read on this system: absent rather than
/// guessed.
#[cfg(not(target_os = "macos"))]
fn no_scrollbars_said(facts: &FactOutbox) -> Result<(), EngineError> {
    facts.publish(
        fact_names::PLATFORM_APPEARANCE_SCROLLBARS,
        t3dd_settings::FactValue::Absent,
    )?;
    Ok(())
}

/// Hands the loop the line of the headers, whose buttons Windows draws or the interface; nothing else is
/// served.
#[cfg(windows)]
fn serve(
    client: &WindowClient,
    ui: &SystemUi,
    events: Events,
    facts: FactOutbox,
) -> Result<(), EngineError> {
    use t3dd_base::MonotonicClock;

    use crate::drawn::{line::DrawnLine, win32::Win32Caption};

    no_scrollbars_said(&facts)?;
    let shared = Arc::clone(&ui.shared);
    client
        .serve_headers(Box::new(move || {
            let clock = MonotonicClock::start();
            let line = DrawnLine::new(
                shared,
                drawn_buttons_told(events.buttons_changed),
                // Windows has no choice of the buttons to follow: the settings alone say it.
                Box::new(|| {}),
                Box::new(move || clock.now()),
            );
            Box::new(line.over(Box::new(Win32Caption::default())))
        }))
        .map_err(|error| error.0)
}

/// What says that the buttons of a window changed, by `event`.
#[cfg(any(target_os = "linux", windows))]
fn drawn_buttons_told(event: TopicEmitter) -> crate::drawn::line::Tell {
    Box::new(move |window| {
        let raw = window.raw();
        let (slot, generation) = (u64::from(raw.index()), raw.generation().get());
        event.emit([slot, u64::from(generation), 0, 0, 0, 0]);
    })
}

/// Says that this system is not served.
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn serve(
    client: &WindowClient,
    _ui: &SystemUi,
    _events: Events,
    facts: FactOutbox,
) -> Result<(), EngineError> {
    client.headers_unavailable();
    no_scrollbars_said(&facts)
}

/// The module running.
struct Running {
    shared: Arc<Shared>,
    alerts: Arc<AlertShared>,
    file_dialogs: Arc<FileDialogShared>,
    popups: Arc<PopupShared>,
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
        } else if let Some(os_dialog) = value_as::<OsDialogSettings>(values) {
            next.os_dialog = os_dialog.clone();
        } else if let Some(notification) = value_as::<NotificationSettings>(values) {
            next.notification = notification.clone();
        } else if let Some(popup) = value_as::<PopupSettings>(values) {
            next.popup = popup.clone();
        }
        self.shared.values.store(Arc::new(next));
        self.popups.note_short();
        self.client.wake_loop();
    }

    /// The loop told that the headers are served no more, the line asked to give everything back; an
    /// alert that waits is answered by the button that loses nothing, a box of files is cancelled.
    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        self.client.headers_absent();
        self.shared.stopping.store(true, Ordering::SeqCst);
        self.shared.desktop.follower.wake();
        #[cfg(target_os = "linux")]
        self.shared.file_ways.wake();
        self.alerts.end();
        self.file_dialogs.end();
        self.client.wake_loop();
        context.remove_resource(STATE_RESOURCE);
    }
}

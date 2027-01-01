//! The module `system_ui`: a module a project chooses, which requires `window`. Its installation
//! hands the loop of the windows the line of the headers, of the boxes, of the surfaces, of the bubbles
//! and of the menus, or says the system is not served; its stop asks that line to give everything back
//! to the system. It has no point of service.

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
use crate::menu::{MenuCloser, MenuFrom, MenuShared, MenuTold};
use crate::notification::{NotificationEnd, NotificationShared};
use crate::popup::{PopupShared, PopupTold};
use crate::settings::{
    AppMenuSettings, ButtonsSettings, FullScreenSettings, HeaderSettings, MenuSettings,
    NotificationSettings, OsDialogSettings, PopupSettings, SystemUiSettings, Values,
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
    program: Program,
}

/// What Windows and Linux know a program by when its settings say nothing: its identity, then its name; none
/// for those made of the name of its file.
type Program = Option<(&'static str, &'static str)>;

impl SystemUiModule {
    /// The module, whose service is handed to `given` at each start too: for a program whose
    /// interface draws outside of the world, where [`system_ui`] is not read.
    pub const fn new(given: fn(&SystemUi)) -> Self {
        Self {
            given,
            program: None,
        }
    }

    /// The same for a program Windows and Linux know by the identity `app_id` and the name `app_name`, unless
    /// the settings of the same names say others.
    #[must_use]
    pub const fn known_as(self, app_id: &'static str, app_name: &'static str) -> Self {
        Self {
            program: Some((app_id, app_name)),
            ..self
        }
    }
}

impl SystemUiModule {
    /// `chosen`, what it leaves empty given by the program.
    pub(crate) fn known(&self, mut chosen: SystemUiSettings) -> SystemUiSettings {
        if let Some((app_id, app_name)) = self.program {
            for (value, own) in [
                (&mut chosen.app_id, app_id),
                (&mut chosen.app_name, app_name),
            ] {
                if value.is_empty() {
                    own.clone_into(value);
                }
            }
        }
        chosen
    }
}

impl ModuleDefinition for SystemUiModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        for set in [
            ButtonsSettings::DECL,
            HeaderSettings::DECL,
            FullScreenSettings::DECL,
            MenuSettings::DECL,
            AppMenuSettings::DECL,
            OsDialogSettings::DECL,
            NotificationSettings::DECL,
            PopupSettings::DECL,
            SystemUiSettings::DECL,
        ] {
            declared.settings(set);
        }
        declared.fact(fact_names::PLATFORM_APPEARANCE_SCROLLBARS);
        declared.error_codes(&crate::codes::LIST);
        declared.resources(&SYSTEM_UI_RESOURCES);
        declared.commands(&crate::commands::SET);
        declared.commands(&crate::desktop_commands::SET);
        declared.commands(&crate::menu_commands::SET);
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
                menu: context.settings_or_default(MenuSettings::DECL),
                app_menu: context.settings_or_default(AppMenuSettings::DECL),
                os_dialog: context.settings_or_default(OsDialogSettings::DECL),
                notification: context.settings_or_default(NotificationSettings::DECL),
                popup: context.settings_or_default(PopupSettings::DECL),
                system: self.known(context.settings_or_default(SystemUiSettings::DECL)),
            },
            events: Events {
                buttons_changed: context.emitter(crate::commands::BUTTONS_CHANGED.name)?,
                exit_given_up: context.emitter(crate::commands::EXIT_GIVEN_UP.name)?,
                desktop_changed: context.emitter(crate::desktop_commands::DESKTOP_CHANGED.name)?,
            },
            menu_events: MenuEvents {
                bar_chosen: context.emitter(crate::menu_commands::BAR_CHOSEN.name)?,
                context_chosen: context.emitter(crate::menu_commands::CONTEXT_CHOSEN.name)?,
                context_dismissed: context.emitter(crate::menu_commands::CONTEXT_DISMISSED.name)?,
                box_opened: context.emitter(crate::popup_commands::BOX_OPENED.name)?,
            },
            alert_answered: context.emitter(crate::alert_commands::ANSWERED.name)?,
            file_dialog_answered: context.emitter(crate::file_dialog_commands::ANSWERED.name)?,
            file_dialog_cancelled: context.emitter(crate::file_dialog_commands::CANCELLED.name)?,
            notifications: NotificationEvents {
                refused: context.emitter(crate::notification_commands::REFUSED.name)?,
                activated: context.emitter(crate::notification_commands::ACTIVATED.name)?,
                dismissed: context.emitter(crate::notification_commands::DISMISSED.name)?,
            },
            popups: PopupEvents {
                opened: context.emitter(crate::popup_commands::OPENED.name)?,
                moved: context.emitter(crate::popup_commands::MOVED.name)?,
                closed: context.emitter(crate::popup_commands::CLOSED.name)?,
                activation: context.emitter(crate::popup_commands::ACTIVATION_CHANGED.name)?,
                box_opened: context.emitter(crate::popup_commands::BOX_OPENED.name)?,
            },
            facts: context.facts_out().clone(),
            #[cfg(any(target_os = "linux", windows))]
            opener: context.opener().clone(),
        }))
    }
}

/// The module prepared: its settings, and its events.
struct Prepared {
    given: fn(&SystemUi),
    values: Values,
    events: Events,
    menu_events: MenuEvents,
    alert_answered: TopicEmitter,
    file_dialog_answered: TopicEmitter,
    file_dialog_cancelled: TopicEmitter,
    notifications: NotificationEvents,
    popups: PopupEvents,
    facts: FactOutbox,
    /// What starts the thread that follows the desktop, and those that wait for the system: one for
    /// each box of files and the one that looks what the desktop has to show them under Linux, those of
    /// the alerts and of the boxes of files under Windows, and that of the notifications under both.
    #[cfg(any(target_os = "linux", windows))]
    opener: t3dd_module::ModuleOpener,
}

/// What emits the events of the notifications.
struct NotificationEvents {
    refused: TopicEmitter,
    activated: TopicEmitter,
    dismissed: TopicEmitter,
}

impl NotificationEvents {
    /// The notifications of the program `identity`, whose ends these events tell.
    fn shared(self, identity: Option<String>, client: &WindowClient) -> NotificationShared {
        let (ended, told) = (client.clone(), client.clone());
        let refused = self.refused.clone();
        NotificationShared::new(
            identity,
            Box::new(move |request, (end, origin)| {
                match end {
                    NotificationEnd::Activated { by_action } => {
                        let word = u64::from(by_action);
                        self.activated.emit([request, word, 0, 0, 0, 0]);
                    }
                    NotificationEnd::Dismissed => {
                        self.dismissed.emit([request, origin.word(), 0, 0, 0, 0]);
                    }
                    NotificationEnd::Refused(why) => {
                        self.refused.emit([why.word(), request, 0, 0, 0, 0]);
                    }
                }
                // The interface reads the end, the main thread takes it off the screen.
                ended.wake_loop();
            }),
            Box::new(move |why| {
                refused.emit([why.word(), 0, 0, 0, 0, 0]);
            }),
            Box::new(move || told.wake_loop()),
        )
    }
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
            PopupTold::BoxOpened(kind) => (&self.box_opened, [kind.word(), 0, 0, 0, 0, 0]),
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

/// What emits the events of the menus.
struct MenuEvents {
    bar_chosen: TopicEmitter,
    context_chosen: TopicEmitter,
    context_dismissed: TopicEmitter,
    box_opened: TopicEmitter,
}

impl MenuEvents {
    fn tell(&self, told: MenuTold) {
        match told {
            MenuTold::Chosen(choice) => {
                let (row, origin) = (u64::from(choice.row), choice.origin.word());
                match choice.from {
                    MenuFrom::Bar => {
                        self.bar_chosen.emit([row, origin, 0, 0, 0, 0]);
                    }
                    MenuFrom::Context(request) => {
                        self.context_chosen.emit([request, row, origin, 0, 0, 0]);
                    }
                }
            }
            MenuTold::Dismissed(request) => {
                self.context_dismissed.emit([request, 0, 0, 0, 0, 0]);
            }
            MenuTold::AppAsked => {
                let kind = crate::popup::SystemBoxKind::Menu;
                self.box_opened.emit([kind.word(), 0, 0, 0, 0, 0]);
            }
        }
    }
}

/// What closes the menu of a request open on the screen, asked from any thread.
#[cfg(target_os = "macos")]
fn menu_closer() -> MenuCloser {
    Box::new(crate::shell::menu::appkit::close)
}

/// No menu of the system opens there yet.
#[cfg(not(any(target_os = "macos", windows)))]
fn menu_closer() -> MenuCloser {
    Box::new(|_| {})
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
        #[cfg(not(windows))]
        let close_menu = menu_closer();
        #[cfg(windows)]
        let door = Arc::new(crate::shell::door::ModalDoor::default());
        #[cfg(windows)]
        let close_menu: MenuCloser = {
            let door = Arc::clone(&door);
            Box::new(move |request| door.close(request))
        };
        let menu_events = self.menu_events;
        let menus = Arc::new(MenuShared::new(
            self.values.menu.choices_max,
            Box::new(move |told| menu_events.tell(told)),
            close_menu,
        ));
        let identity = identity(&self.values.system);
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
        let notifications = Arc::new(self.notifications.shared(identity, &client));
        let events = self.popups;
        let loop_client = client.clone();
        let popups = Arc::new(PopupShared::new(Box::new(move |told| {
            events.tell(told);
            // The interface hears it, and the main thread follows the pool.
            loop_client.wake_loop();
        })));
        let ui = SystemUi {
            shared,
            menus,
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
        #[cfg(windows)]
        serve(&client, &ui, self.events, self.facts, door, self.opener)?;
        #[cfg(not(any(target_os = "linux", windows)))]
        serve(&client, &ui, self.events, self.facts)?;
        (self.given)(&ui);
        Ok(Box::new(Running {
            shared: ui.shared,
            menus: ui.menus,
            alerts: ui.alerts,
            file_dialogs: ui.file_dialogs,
            notifications: ui.notifications,
            popups: ui.popups,
            client,
        }))
    }
}

/// The identity the system knows the program by: that of the bundle it runs from.
#[cfg(target_os = "macos")]
fn identity(_settings: &SystemUiSettings) -> Option<String> {
    t3dd_metal_bridge::application_bundle()
}

/// The identity the system knows the program by: the one chosen, else that of its file.
#[cfg(any(target_os = "linux", windows))]
fn identity(settings: &SystemUiSettings) -> Option<String> {
    crate::shell::notification::program::identity(&settings.app_id, &program_file())
}

/// No system there knows a program by an identity of ours yet.
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn identity(_settings: &SystemUiSettings) -> Option<String> {
    None
}

/// The name of the file of the program, as [`crate::shell::notification::program::file_name`] says it;
/// empty when the system does not say it.
#[cfg(any(target_os = "linux", windows))]
fn program_file() -> String {
    crate::shell::notification::program::file_name(&std::env::current_exe().unwrap_or_default())
}

/// The name the notifications show the program under: the one chosen, else that of its file.
#[cfg(any(target_os = "linux", windows))]
pub(crate) fn program_name(settings: &SystemUiSettings) -> String {
    if settings.app_name.is_empty() {
        program_file()
    } else {
        settings.app_name.clone()
    }
}

/// Whether the program is in front, read at each call: a window of `windows` has the focus, or, under
/// Windows, a box of the system it opened has it.
#[cfg(any(target_os = "linux", windows))]
fn in_front(windows: WindowClient) -> Box<dyn Fn() -> bool> {
    Box::new(move || {
        let mut views = Vec::new();
        // One the loop is writing is not counted: the notification then shows.
        let _busy = windows.windows(&mut views);
        #[cfg(windows)]
        let box_in_front = t3dd_win32_bridge::program_in_use();
        #[cfg(not(windows))]
        let box_in_front = false;
        box_in_front || views.iter().any(|window| window.focused)
    })
}

/// Hands the loop the line of the headers, of the alerts, of the boxes of files, of the
/// notifications, of the surfaces, of the bubbles and of the menus.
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
    use crate::shell::menu::{appkit::AppKitMenus, line::MenusLine};
    use crate::shell::notification::{NotificationsLine, center::SystemCenter};
    use crate::shell::popup::{PopupsLine, appkit::AppKitDesktop, desk::SystemDesk};
    use crate::shell::sheet::SheetsLine;
    use crate::shell::tips::{TipsLine, appkit::AppKitTips};

    let (shared, menus) = (Arc::clone(&ui.shared), Arc::clone(&ui.menus));
    let (alerts, file_dialogs) = (Arc::clone(&ui.alerts), Arc::clone(&ui.file_dialogs));
    let notifications = Arc::clone(&ui.notifications);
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
            let center = SystemCenter::new(Arc::clone(&notifications), Arc::clone(&shared));
            let notifications =
                NotificationsLine::new(notifications, Arc::clone(&shared), Box::new(center));
            let desk = SystemDesk::new(AppKitDesktop, windows.clone(), facts);
            let popups = PopupsLine::new(popups, Arc::clone(&shared), windows, Box::new(desk));
            let menus = MenusLine::new(
                menus,
                Arc::clone(&shared),
                Box::new(AppKitMenus::default()),
                // The bar opens over no window.
                Box::new(|_| false),
            );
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
                pointer_px: None,
                header: Box::new(header),
                // The menus last: one that opens holds the main thread.
                parts: vec![
                    Box::new(alerts),
                    Box::new(file_dialogs),
                    Box::new(notifications),
                    Box::new(popups),
                    Box::new(tips),
                    Box::new(menus),
                ],
            })
        }))
        .map_err(|error| error.0)
}

/// Hands the loop the line of the headers, whose buttons Windows draws or the interface, of the alerts,
/// of the boxes of files, of the notifications, of the surfaces, of the bubbles of help and of the menus.
#[cfg(windows)]
fn serve(
    client: &WindowClient,
    ui: &SystemUi,
    events: Events,
    facts: FactOutbox,
    door: Arc<crate::shell::door::ModalDoor>,
    opener: t3dd_module::ModuleOpener,
) -> Result<(), EngineError> {
    use t3dd_base::MonotonicClock;

    use crate::drawn::{line::DrawnLine, win32::Win32Caption};
    use crate::menu::box_over;
    use crate::shell::line::SystemLine;
    use crate::shell::menu::{line::MenusLine, win32::Win32Menus};
    use crate::shell::notification::{NotificationsLine, asker::ThreadCenter, win32};
    use crate::shell::popup::{PopupsLine, desk::SystemDesk, win32::Win32Desktop};
    use crate::shell::sheet::SheetsLine;
    use crate::shell::tips::{TipsLine, win32::Win32Tips};
    use crate::shell::win32::{BoxThreads, Win32Sheets};

    let (shared, menus) = (Arc::clone(&ui.shared), Arc::clone(&ui.menus));
    let file_dialogs = Arc::clone(&ui.file_dialogs);
    let (alerts, notifications) = (Arc::clone(&ui.alerts), Arc::clone(&ui.notifications));
    let (popups, tips) = (Arc::clone(&ui.popups), Arc::clone(&ui.tips));
    let windows = client.clone();
    let system = shared.values.load().system.clone();
    let name = program_name(&system);
    let class = system.os_dialog_class;
    client
        .serve_headers(Box::new(move || {
            let threads = BoxThreads::new(Arc::clone(&shared), opener.clone(), class, &name);
            let held = {
                let (alerts, files) = (Arc::clone(&alerts), Arc::clone(&file_dialogs));
                Box::new(move |window| box_over(&alerts, &files, window).is_some())
            };
            let alerts = SheetsLine::new(
                alerts,
                Arc::clone(&shared),
                Box::new(Win32Sheets::new(&threads)),
            );
            let file_dialogs = SheetsLine::new(
                file_dialogs,
                Arc::clone(&shared),
                Box::new(Win32Sheets::new(&threads)),
            );
            let desk = SystemDesk::new(Win32Desktop, windows.clone(), facts);
            let raised = Arc::clone(&popups);
            let popups =
                PopupsLine::new(popups, Arc::clone(&shared), windows.clone(), Box::new(desk));
            let known = notifications.identity.clone().unwrap_or_default();
            let served = win32::server(Arc::clone(&notifications), known, name);
            let center = ThreadCenter::new(
                Arc::clone(&notifications),
                opener,
                class,
                in_front(windows),
                Arc::clone(&shared),
                served,
            );
            let notifications =
                NotificationsLine::new(notifications, Arc::clone(&shared), Box::new(center));
            let tips = TipsLine::new(tips, Arc::clone(&shared), Box::<Win32Tips>::default());
            let menus = MenusLine::new(
                menus,
                Arc::clone(&shared),
                Box::new(Win32Menus::new(door)),
                held,
            );
            let clock = MonotonicClock::start();
            let header = DrawnLine::new(
                shared,
                drawn_buttons_told(events.buttons_changed),
                // Windows has no choice of the buttons to follow: the settings alone say it.
                Box::new(|| {}),
                Box::new(move || clock.now()),
            );
            Box::new(SystemLine {
                pointer_px: None,
                header: Box::new(header.under(raised).over(Box::new(Win32Caption::default()))),
                // The menus last: one that opens holds the main thread.
                parts: vec![
                    Box::new(alerts),
                    Box::new(file_dialogs),
                    Box::new(notifications),
                    Box::new(popups),
                    Box::new(tips),
                    Box::new(menus),
                ],
            })
        }))
        .map_err(|error| error.0)
}

/// Hands the loop the line of the headers whose buttons the interface draws, of the alerts, of the boxes
/// of files and of the notifications of the desktop, and of the surfaces; nothing else is served.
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
    use crate::shell::alert::zenity::ZenityAlerts;
    use crate::shell::file_dialog::desktop::{DesktopBoxes, look::WaysLine};
    use crate::shell::line::SystemLine;
    use crate::shell::notification::{NotificationsLine, asker::ThreadCenter, desktop};
    use crate::shell::popup::{PopupsLine, desk::SystemDesk, x11::X11Desktop};
    use crate::shell::sheet::SheetsLine;

    /// Fixed (format): the name of the thread that follows the desktop, in the list of the threads.
    const THREAD_NAME: &str = "system_ui.desktop";

    let (shared, windows) = (Arc::clone(&ui.shared), client.clone());
    let (popups, alerts) = (Arc::clone(&ui.popups), Arc::clone(&ui.alerts));
    let (file_dialogs, notifications) =
        (Arc::clone(&ui.file_dialogs), Arc::clone(&ui.notifications));
    let system = shared.values.load().system.clone();
    let (buttons_changed, desktop_changed) = (events.buttons_changed, events.desktop_changed);
    client
        .serve_headers(Box::new(move || {
            let woken = windows.clone();
            let bridge = ZenityAlerts::new(
                Arc::clone(&shared),
                Arc::clone(&alerts),
                Arc::new(move || woken.wake_loop()),
                opener.clone(),
            );
            let alerts = SheetsLine::new(alerts, Arc::clone(&shared), Box::new(bridge));
            let asked = Arc::clone(&file_dialogs);
            let boxes = DesktopBoxes::new(Arc::clone(&shared), asked, opener.clone());
            let file_dialogs = SheetsLine::new(file_dialogs, Arc::clone(&shared), Box::new(boxes));
            let ways = WaysLine {
                shared: Arc::clone(&shared),
                opener: opener.clone(),
                windows: windows.clone(),
            };
            let served = desktop::server(
                Arc::clone(&notifications),
                Arc::clone(&shared),
                notifications.identity.clone().unwrap_or_default(),
                program_name(&system),
            );
            let center = ThreadCenter::new(
                Arc::clone(&notifications),
                opener.clone(),
                system.os_dialog_class,
                in_front(windows.clone()),
                Arc::clone(&shared),
                served,
            );
            let notifications =
                NotificationsLine::new(notifications, Arc::clone(&shared), Box::new(center));
            let system = X11Desktop::new(windows.clone(), Arc::clone(&shared));
            let desk = SystemDesk::new(system, windows.clone(), facts);
            let raised = Arc::clone(&popups);
            let popups =
                PopupsLine::new(popups, Arc::clone(&shared), windows.clone(), Box::new(desk));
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
                pointer_px: None,
                header: Box::new(header.under(raised)),
                parts: vec![
                    Box::new(alerts),
                    Box::new(file_dialogs),
                    Box::new(ways),
                    Box::new(notifications),
                    Box::new(popups),
                ],
            })
        }))
        .map_err(|error| error.0)
}

/// Says that the bars of scrolling the person chose are not read on this system: absent rather than
/// guessed.
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn no_scrollbars_said(facts: &FactOutbox) -> Result<(), EngineError> {
    facts.publish(
        fact_names::PLATFORM_APPEARANCE_SCROLLBARS,
        t3dd_settings::FactValue::Absent,
    )?;
    Ok(())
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
    menus: Arc<MenuShared>,
    alerts: Arc<AlertShared>,
    file_dialogs: Arc<FileDialogShared>,
    notifications: Arc<NotificationShared>,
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
        } else if let Some(menu) = value_as::<MenuSettings>(values) {
            next.menu = menu.clone();
        } else if let Some(app_menu) = value_as::<AppMenuSettings>(values) {
            next.app_menu = app_menu.clone();
        } else if let Some(os_dialog) = value_as::<OsDialogSettings>(values) {
            next.os_dialog = os_dialog.clone();
        } else if let Some(notification) = value_as::<NotificationSettings>(values) {
            next.notification = notification.clone();
        } else if let Some(popup) = value_as::<PopupSettings>(values) {
            next.popup = popup.clone();
        } else if let Some(system) = value_as::<SystemUiSettings>(values) {
            next.system = system.clone();
        }
        self.shared.values.store(Arc::new(next));
        self.popups.note_short();
        self.client.wake_loop();
    }

    /// The loop told that the headers are served no more, the line asked to give everything back; an
    /// alert that waits is answered by the button that loses nothing, a box of files is cancelled, a
    /// notification leaves the screen; a menu open closes, which lets the main thread go.
    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        self.client.headers_absent();
        self.shared.stopping.store(true, Ordering::SeqCst);
        self.shared.desktop.follower.wake();
        #[cfg(target_os = "linux")]
        self.shared.file_ways.wake();
        self.alerts.end();
        self.file_dialogs.end();
        self.notifications.asked.end();
        self.menus.end();
        self.client.wake_loop();
        context.remove_resource(STATE_RESOURCE);
    }
}

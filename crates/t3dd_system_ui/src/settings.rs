//! The settings of the module `system_ui`: `system_ui.buttons.*`, `system_ui.header.*`,
//! `system_ui.full_screen.*`, `system_ui.menu.*`, `system_ui.os_dialog.*`,
//! `system_ui.notification.*`, `system_ui.popup.*`, `system_ui.app_id`, `system_ui.app_name`
//! and `system_ui.os_dialog_class`.

use t3dd_reflect::Reflect;
use t3dd_settings::{SettingChoice, Settings};
use t3dd_tasks::DedicatedClass;

/// Fixed (structure): the longest text of the buttons of a window: more than every name, twice.
const LAYOUT_BYTES_MOST: u32 = 64;
/// Fixed (format): the longest identity of a program for Windows, and the longest name we give it.
const IDENTITY_BYTES_MOST: u32 = 128;

/// Who draws the buttons of a window whose header is ours, where the system can and the interface can.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "system_ui.buttons_drawn_by", version = 1, default)]
pub enum ButtonsDrawnBy {
    /// The system, wherever it can.
    #[default]
    System,
    /// The interface.
    Interface,
}

/// How the buttons of the system follow the header (`system_ui.buttons.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "system_ui.buttons_settings",
    version = 1,
    default,
    editor(title = "Buttons of the system", category = "general")
)]
#[settings(domain = "system_ui.buttons", group = none)]
pub struct ButtonsSettings {
    /// Whether the buttons are placed on the row the header asks; off, they stay where the system
    /// puts them.
    #[reflect(editor(title = "Buttons on the line of the header", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: the buttons centred in the header, as the maintainer asked (011-presentation 15.1)",
              scope = user, sources = "user, session", writer = player)]
    pub follow_header: bool,

    /// Who draws the buttons of a window whose header is ours, under Windows: the system, or the
    /// interface. The interface draws them all the same where those of the system would not be seen.
    /// No effect elsewhere: macOS draws its own, Linux has none to draw.
    #[reflect(editor(title = "Who draws the buttons of a window", category = "general"))]
    #[setting(default = ButtonsDrawnBy::System, machine = none,
              origin = "reasoning: every window of the system has its buttons, as the maintainer chose (403-fenetre-en-tete, question 12)",
              scope = user, sources = "user, session", writer = player)]
    pub drawn_by: ButtonsDrawnBy,

    /// The buttons of a window where the interface draws them: those of the left, a colon, those of
    /// the right, by the names `close`, `minimize` and `maximize` cut by commas. Empty: those the
    /// desktop says.
    #[reflect(length(0..=LAYOUT_BYTES_MOST), editor(title = "Buttons of a window", category = "general"))]
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: every window of the desktop has the buttons the person chose there",
              scope = user, sources = "user, session", writer = player)]
    pub layout: String,

    /// The same, where the desktop does not say.
    #[reflect(length(0..=LAYOUT_BYTES_MOST), editor(title = "Buttons where the desktop does not say", category = "general"))]
    #[setting(default = ":minimize,maximize,close".to_owned(), machine = none,
              origin = "reasoning: the three at the right end, close last: what most desktops without this choice show",
              scope = user, sources = "user, session", writer = player)]
    pub fallback_layout: String,

    /// The side of a button the interface draws, in points; never above the height of its row.
    #[reflect(range(12.0..=64.0), unit = "count(points)", editor(title = "Side of a drawn button", category = "general"))]
    #[setting(default = 24.0, machine = none,
              origin = "reasoning: the smallest target the accessibility rules of the web take (WCAG 2.2, 2.5.8)",
              scope = user, sources = "user, session", writer = player)]
    pub drawn_size_pt: f64,

    /// The gap between two buttons the interface draws, in points.
    #[reflect(range(0.0..=32.0), unit = "count(points)", editor(title = "Gap between drawn buttons", category = "general"))]
    #[setting(default = 6.0, machine = none,
              origin = "reasoning: a quarter of the side of a button: a click between two of them presses none",
              scope = user, sources = "user, session", writer = player)]
    pub drawn_gap_pt: f64,

    /// How far from its place a button may be read and count as placed, in points.
    #[reflect(range(0.01..=4.0), unit = "count(points)", editor(title = "Tolerance of the place of a button", category = "general"))]
    #[setting(default = 0.5, machine = none,
              origin = "reasoning: half a point, under one pixel at the scale of two: the system rounds a place to a pixel",
              scope = global, sources = "user, session", writer = player)]
    pub tolerance_pt: f64,
}

/// What a click on a part of the header that drags the window does: the double click, the second button
/// or the middle one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "system_ui.header_click", version = 1, default)]
pub enum HeaderClick {
    /// What the person chose in the settings of the system.
    #[default]
    System,
    /// The window is maximised, or given back.
    Maximize,
    /// The window is minimised.
    Minimize,
    /// The window goes under every other window, where the interface draws the buttons; nothing elsewhere,
    /// nor under Wayland.
    Lower,
    /// The menu the system has for the window opens, where the interface draws the buttons; nothing
    /// elsewhere.
    WindowMenu,
    /// Nothing.
    None,
}

impl HeaderClick {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Maximize => "maximize",
            Self::Minimize => "minimize",
            Self::Lower => "lower",
            Self::WindowMenu => "window_menu",
            Self::None => "none",
        }
    }
}

/// The header drawn by the interface (`system_ui.header.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "system_ui.header_settings",
    version = 1,
    default,
    editor(title = "Header of the window", category = "general")
)]
#[settings(domain = "system_ui.header", group = none)]
pub struct HeaderSettings {
    /// The most zones a map of the parts of a header holds; taken by the next writer made.
    #[reflect(range(4..=256), unit = "count(zones)", editor(title = "Zones of the header", category = "general"))]
    #[setting(default = 32, machine = none,
              origin = "reasoning: a header of a menu, a row of tabs and its tools holds about twenty zones",
              scope = global, sources = "user, session", writer = player)]
    pub zones_max: u32,

    /// The maps reserved for a header: the one in place, one a click may still read, one to fill;
    /// taken by the next writer made.
    #[reflect(range(2..=8), unit = "count(maps)", editor(title = "Maps of the zones", category = "general"))]
    #[setting(default = 3, machine = none,
              origin = "reasoning: one in place, one still read, one to fill (011-presentation 14.3)",
              scope = global, sources = "user, session", writer = player)]
    pub map_slots: u32,

    /// What a double click on a part that drags the window does.
    #[reflect(editor(title = "Double click on the header", category = "general"))]
    #[setting(default = HeaderClick::System, machine = none,
              origin = "reasoning: every window of the system does what the person chose there",
              scope = user, sources = "user, session", writer = player)]
    pub double_click: HeaderClick,

    /// What the second button of the pointer does on a part that drags the window, where the
    /// interface draws the buttons.
    #[reflect(editor(title = "Second button on the header", category = "general"))]
    #[setting(default = HeaderClick::System, machine = none,
              origin = "reasoning: every window of the desktop does what the person chose there",
              scope = user, sources = "user, session", writer = player)]
    pub second_click: HeaderClick,

    /// What the middle button of the pointer does there, where the interface draws the buttons.
    #[reflect(editor(title = "Middle button on the header", category = "general"))]
    #[setting(default = HeaderClick::System, machine = none,
              origin = "reasoning: every window of the desktop does what the person chose there; nothing where it says nothing",
              scope = user, sources = "user, session", writer = player)]
    pub middle_click: HeaderClick,

    /// Whether the time of a double click and the width of the edges are those the system says, where the
    /// interface draws the buttons and the system says them: Windows. Off, and elsewhere, the two settings
    /// under this one hold.
    #[reflect(editor(title = "Times and widths of the system", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: a window of ours answers the hand as the others of the system do (014-presentation 14.3, the choice auto)",
              scope = user, sources = "user, session", writer = player)]
    pub follow_system: bool,

    /// The longest time between the two presses of a double click, where the interface draws the
    /// buttons.
    #[reflect(range(100..=2000), unit = "ms", editor(title = "Time of a double click", category = "general"))]
    #[setting(default = 400, machine = none,
              origin = "fact: the default of the key double-click of org.gnome.desktop.peripherals.mouse",
              scope = user, sources = "user, session", writer = player)]
    pub double_click_ms: u32,

    /// The farthest the pointer may go between the two, in points: a press held on a part that drags
    /// moves the window once the pointer goes further.
    #[reflect(range(0.0..=32.0), unit = "count(points)", editor(title = "Distance of a double click", category = "general"))]
    #[setting(default = 5.0, machine = none,
              origin = "reasoning: a hand that trembles, less than a drag",
              scope = user, sources = "user, session", writer = player)]
    pub double_click_distance_pt: f64,

    /// How far inside the window its edges resize it, in points, where the interface draws the
    /// buttons.
    #[reflect(range(1.0..=32.0), unit = "count(points)", editor(title = "Edge that resizes", category = "general"))]
    #[setting(default = 6.0, machine = none,
              origin = "reasoning: (014-presentation 14.3): wide enough to catch, narrow enough to leave the content",
              scope = user, sources = "user, session", writer = player)]
    pub resize_border_pt: f64,

    /// How far from a corner, along an edge, the corner is taken, in points.
    #[reflect(range(1.0..=64.0), unit = "count(points)", editor(title = "Corner that resizes", category = "general"))]
    #[setting(default = 16.0, machine = none,
              origin = "reasoning: a corner as thin as an edge is a target of six points, which nobody catches",
              scope = user, sources = "user, session", writer = player)]
    pub resize_corner_pt: f64,

    /// How long the desktop has to answer each question on its choices; taken by the next start of the
    /// module.
    #[reflect(range(100..=60000), unit = "ms", editor(title = "Wait for the desktop", category = "general"))]
    #[setting(default = 5000, machine = none,
              origin = "reasoning: the first question starts the service of the desktop, seconds on a slow disk; no window waits for it",
              scope = global, sources = "user, session", writer = player)]
    pub desktop_answer_ms: u32,
}

/// What the band at the top of the window is painted with in full screen, by the interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "system_ui.band_fill", version = 1, default)]
pub enum BandFill {
    /// Black, as the band the system leaves on a screen with a housing of a camera.
    #[default]
    Black,
    /// The ground of the header.
    Header,
}

impl BandFill {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Black => "black",
            Self::Header => "header",
        }
    }
}

/// The header in the full screen of the system (`system_ui.full_screen.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "system_ui.full_screen_settings",
    version = 1,
    default,
    editor(title = "Full screen", category = "general")
)]
#[settings(domain = "system_ui.full_screen", group = none)]
pub struct FullScreenSettings {
    /// The header held whole in full screen: the band of the menu bar kept free at the top, the
    /// header under it with the three buttons of the window on its row.
    #[reflect(editor(title = "Hold the head", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: the ask of the maintainer (011-presentation 16.2)",
              scope = user, sources = "user, session", writer = player)]
    pub hold_head: bool,

    /// The band of the menu bar kept free where the system leaves none.
    #[reflect(editor(title = "Keep the band of the menu bar", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: the ask of the maintainer (011-presentation 16.3)",
              scope = user, sources = "user, session", writer = player)]
    pub reserve_menu_band: bool,

    /// Close and zoom show their signs while the pointer is over the three buttons.
    #[reflect(editor(title = "Signs of the buttons", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: the ask of the maintainer (011-presentation 16.7)",
              scope = user, sources = "user, session", writer = player)]
    pub hover_signs: bool,

    /// What the band is painted with: `black` or `header`.
    #[reflect(editor(title = "Fill of the band", category = "general"))]
    #[setting(default = BandFill::Black, machine = none,
              origin = "reasoning: the band the system leaves on a screen with a notch is black: the same on every screen",
              scope = user, sources = "user, session", writer = player)]
    pub band_fill: BandFill,

    /// How long an entry asked is taken as under way while the window is not in full screen, in
    /// milliseconds; past it, the entry is asked again.
    #[reflect(range(500..=10_000), unit = "ms", editor(title = "Wait of an entry", category = "general"))]
    #[setting(default = 1500, machine = none,
              origin = "to_measure: more than the animation of an entry, half a second to a second",
              scope = global, sources = "user, session", writer = player)]
    pub entry_answer_wait_ms: u64,

    /// How long after it was asked an entry the system did not take is asked again, in milliseconds;
    /// 0, never.
    #[reflect(range(0..=30_000), unit = "ms", editor(title = "Span of the resends of an entry", category = "general"))]
    #[setting(default = 6000, machine = none,
              origin = "reasoning: four more tries at the default wait",
              scope = global, sources = "user, session", writer = player)]
    pub entry_resend_span_ms: u64,

    /// How long the window keeps the full screen before an entry asked is taken for good, in
    /// milliseconds: an exit that comes later is the person's, and the entry is not asked again.
    #[reflect(range(50..=2000), unit = "ms", editor(title = "Time to take an entry", category = "general"))]
    #[setting(default = 500, machine = none,
              origin = "to_measure: far more than the few milliseconds of a refusal, no more than the animation, during which nobody leaves",
              scope = global, sources = "user, session", writer = player)]
    pub entry_taken_after_ms: u64,

    /// How long an exit asked is taken as under way while the window keeps the full screen, in
    /// milliseconds; past it, the exit is sent again.
    #[reflect(range(100..=5000), unit = "ms", editor(title = "Wait of an exit", category = "general"))]
    #[setting(default = 500, machine = none,
              origin = "to_measure: a wide margin over the time the style of the window takes to lose the full screen",
              scope = global, sources = "user, session", writer = player)]
    pub exit_answer_wait_ms: u64,

    /// How long after its first send an exit the system did not take is sent again, in
    /// milliseconds; 0, never.
    #[reflect(range(0..=10_000), unit = "ms", editor(title = "Span of the resends of an exit", category = "general"))]
    #[setting(default = 2000, machine = none,
              origin = "reasoning: four resends at the default wait",
              scope = global, sources = "user, session", writer = player)]
    pub exit_resend_span_ms: u64,

    /// The calls the pointer may make, crossing the top of the header while the title bar of the
    /// system is not hidden yet.
    #[reflect(range(0..=16), unit = "count(calls)", editor(title = "Calls of the pointer at the top", category = "general"))]
    #[setting(default = 2, machine = none,
              origin = "reasoning: one call going up, one coming down",
              scope = global, sources = "user, session", writer = player,
              renamed_from = ["editor.system_buttons.pointer_recalls"])]
    pub pointer_recalls: u8,

    /// The looks at the system after a change of the full screen, at most, until the buttons are
    /// on the row. After an exclusive full screen, whose end nothing says, all of them pass before
    /// the buttons are put back.
    #[reflect(range(1..=255), unit = "count(times)", editor(title = "Looks while the full screen settles", category = "general"))]
    #[setting(default = 15, machine = none,
              origin = "to_measure: the looks span the animation of the full screen, half a second to a second",
              scope = global, sources = "user, session", writer = player,
              renamed_from = ["editor.system_buttons.settle_looks"])]
    pub settle_looks: u8,

    /// How often the system is looked at again while the full screen settles, in milliseconds.
    #[reflect(range(10..=1000), unit = "ms", editor(title = "Period of the looks while the full screen settles", category = "general"))]
    #[setting(default = 100, machine = none,
              origin = "to_measure: a tenth of a second, under the step of the animation of the full screen",
              scope = global, sources = "user, session", writer = player,
              renamed_from = ["editor.system_buttons.settle_every_ms"])]
    pub settle_every_ms: u64,
}

/// The menus of the system (`system_ui.menu.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "system_ui.menu_settings",
    version = 1,
    default,
    editor(title = "Menus of the system", category = "general")
)]
#[settings(domain = "system_ui.menu", group = none)]
pub struct MenuSettings {
    /// The most rows a menu holds, what hangs from it comprised.
    #[reflect(range(16..=8192), unit = "count(rows)", editor(title = "Rows of a menu", category = "general"))]
    #[setting(default = 1024, machine = none,
              origin = "reasoning: the bar of a large editor holds a few hundred rows",
              scope = global, sources = "user, session", writer = player)]
    pub rows_max: u32,

    /// The menus of the right click whose answer is kept, the newest first.
    #[reflect(range(1..=256), unit = "count(menus)", editor(title = "Answers of the menus kept", category = "general"))]
    #[setting(default = 16, machine = none,
              origin = "reasoning: one menu is open at a time; the others wait for a slow reader",
              scope = global, sources = "user, session", writer = player)]
    pub answers_kept: u32,

    /// The rows chosen that wait for the interface; past it, the oldest goes. Taken by the next start
    /// of the module.
    #[reflect(range(8..=1024), unit = "count(choices)", editor(title = "Choices of the menus waiting", category = "general"))]
    #[setting(default = 64, machine = none,
              origin = "reasoning: a person chooses a row or two a second, the interface reads at each turn",
              scope = global, sources = "user, session", writer = player)]
    pub choices_max: u32,

    /// How long `system_ui.context_menu.wait` waits at most, in milliseconds.
    #[reflect(range(0..=60_000), unit = "ms", editor(title = "Longest wait for a menu", category = "general"))]
    #[setting(default = 5000, machine = none,
              origin = "reasoning: a caller hears soon that nothing is chosen yet; ask again past it",
              scope = global, sources = "user, session", writer = player)]
    pub wait_max_ms: u32,
}

/// What the icon of the application opens at the left of a header, under Windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "system_ui.app_menu_layout", version = 1, default)]
pub enum AppMenuLayout {
    /// The menu of the window, the menus of the application at its top.
    #[default]
    WindowMenu,
    /// The menus of the application alone.
    MenuButton,
}

/// The menu of the application in its window (`system_ui.app_menu.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "system_ui.app_menu_settings",
    version = 1,
    default,
    editor(title = "Menu of the application", category = "general")
)]
#[settings(domain = "system_ui.app_menu", group = none)]
pub struct AppMenuSettings {
    /// What the icon at the left of a header opens, under Windows: the menu of the window with the
    /// menus of the application at its top, or these alone. A second click on the header
    /// opens the menu of the window in both cases. No effect elsewhere: macOS has its bar.
    #[reflect(editor(title = "Menu behind the icon of a window", category = "general"))]
    #[setting(default = AppMenuLayout::WindowMenu, machine = none,
              origin = "reasoning: one icon at the left for both, as the maintainer chose (404-fenetre-menu-natif, question 13)",
              scope = user, sources = "user, session", writer = player)]
    pub layout: AppMenuLayout,

    /// Whether the keyboard opens that menu, under Windows, in a window that has one: Alt alone and F10,
    /// as they come up. Never while the pointer is held in the window.
    #[reflect(editor(title = "Menu of a window by the keyboard", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: the keys every program of Windows opens its menus by",
              scope = user, sources = "user, session", writer = player)]
    pub by_keys: bool,
}

/// What shows the boxes of files under Linux.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "system_ui.linux_file_box", version = 1, default)]
pub enum LinuxFileBox {
    /// The portal of the desktop, else the program `zenity`.
    #[default]
    Auto,
    /// The portal of the desktop alone.
    Portal,
    /// The program `zenity` alone.
    Zenity,
}

impl LinuxFileBox {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Portal => "portal",
            Self::Zenity => "zenity",
        }
    }
}

/// What shows the alerts under Linux.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "system_ui.linux_alert", version = 1, default)]
pub enum LinuxAlert {
    /// Nothing of the desktop, which has no alert: the interface shows its own.
    #[default]
    Absent,
    /// The program `zenity`; the interface where it is not here, and for an alert a person alone answers.
    Zenity,
}

/// What shows the notifications under Linux.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "system_ui.linux_notifier", version = 1, default)]
pub enum LinuxNotifier {
    /// The service of notifications of the desktop; in a sandbox, its portal, then the service.
    #[default]
    Auto,
    /// The service of notifications of the desktop alone.
    Service,
    /// The portal of the desktop alone. Out of a sandbox, it may take a notification and show nothing.
    Portal,
}

impl LinuxNotifier {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Service => "service",
            Self::Portal => "portal",
        }
    }
}

/// The alerts and the boxes of files of the system (`system_ui.os_dialog.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "system_ui.os_dialog_settings",
    version = 1,
    default,
    editor(title = "Alerts and boxes of files", category = "general")
)]
#[settings(domain = "system_ui.os_dialog", group = none)]
pub struct OsDialogSettings {
    /// The most alerts that wait for an answer, and the most boxes of files; past it, one more is
    /// refused.
    #[reflect(range(1..=256), unit = "count(boxes)", editor(title = "Alerts or boxes of files waiting", category = "general"))]
    #[setting(default = 8, machine = none,
              origin = "reasoning: a few alerts asked while one is open (011-presentation 14.8)",
              scope = global, sources = "user, session", writer = player)]
    pub queue: u32,

    /// The answers kept of the alerts, and those of the boxes of files, the newest first.
    #[reflect(range(1..=256), unit = "count(boxes)", editor(title = "Answers kept", category = "general"))]
    #[setting(default = 16, machine = none,
              origin = "reasoning: twice the alerts that may wait, for a slow reader",
              scope = global, sources = "user, session", writer = player)]
    pub answers_kept: u32,

    /// How long `system_ui.alert.wait` and `system_ui.file_dialog.wait` wait at most, in
    /// milliseconds.
    #[reflect(range(0..=60_000), unit = "ms", editor(title = "Longest wait for an answer", category = "general"))]
    #[setting(default = 5000, machine = none,
              origin = "reasoning: a caller hears soon that nothing is chosen yet; ask again past it",
              scope = global, sources = "user, session", writer = player)]
    pub wait_max_ms: u32,

    /// How often an alert or a box of files that cannot show yet is tried again, in milliseconds: a
    /// button of the mouse is held, or another sheet of the system is on the window. Also the longest
    /// step of a `wait` command, that of a menu too, which gives its thread back between two; and how
    /// often a menu of the right click asked over a window not made yet is tried again.
    #[reflect(range(10..=1000), unit = "ms", editor(title = "Period of the tries of a box", category = "general"))]
    #[setting(default = 50, machine = none,
              origin = "reasoning: a person does not see a twentieth of a second, and nothing turns otherwise",
              scope = global, sources = "user, session", writer = player)]
    pub look_every_ms: u64,

    /// What shows the boxes of files under Linux; taken by the next box.
    #[reflect(editor(title = "Boxes of files of Linux", category = "general"))]
    #[setting(default = LinuxFileBox::Auto, machine = none,
              origin = "reasoning: the box of the desktop first, which knows the places of the person (011-presentation 14.6)",
              scope = user, sources = "user, session", writer = player)]
    pub linux_file_box: LinuxFileBox,

    /// What shows the alerts under Linux; taken by the next alert. One a person alone answers is never
    /// shown by another program.
    #[reflect(editor(title = "Alerts of Linux", category = "general"))]
    #[setting(default = LinuxAlert::Absent, machine = none,
              origin = "reasoning: the desktop has no alert of its own; another program has neither the look nor the words of the interface",
              scope = user, sources = "user, session", writer = player)]
    pub linux_alert: LinuxAlert,

    /// How long the desktop has to answer each question before it shows a box of files under Linux, and
    /// each question about a notification; the person then has all their time. Taken by the next box, and
    /// by the next notification once the desktop shows none of the program.
    #[reflect(range(100..=60000), unit = "ms", editor(title = "Wait for the boxes and notifications of the desktop", category = "general"))]
    #[setting(default = 5000, machine = none,
              origin = "reasoning: the first question starts the portal, seconds on a slow disk; no window waits for it",
              scope = global, sources = "user, session", writer = player)]
    pub portal_answer_ms: u32,

    /// The most lines of the title and of the message of an alert of Windows or of Linux, together; past it, the
    /// end is left out, and `…` says it. Its box does not scroll: longer, it would push its buttons out of the screen.
    #[reflect(range(5..=100), unit = "count(lines)", editor(title = "Lines of an alert (Windows, Linux)", category = "general"))]
    #[setting(default = 20, machine = none,
              origin = "reasoning: with the buttons, about half the height of a screen of 1080 lines",
              scope = global, sources = "user, session", writer = player)]
    pub text_lines_most: u32,

    /// The most signs of the title and of the message of an alert of Windows or of Linux, together, the `…` of a
    /// text cut comprised: a long line folds, and takes the place of several.
    #[reflect(range(100..=10_000), unit = "count(signs)", editor(title = "Signs of an alert (Windows, Linux)", category = "general"))]
    #[setting(default = 1200, machine = none,
              origin = "reasoning: twenty lines of sixty signs",
              scope = global, sources = "user, session", writer = player)]
    pub text_signs_most: u32,

    /// The most signs of the words of one button, which an alert of Windows shows under its message, the
    /// `…` of words cut comprised. An end of line cuts them too.
    #[reflect(range(10..=200), unit = "count(signs)", editor(title = "Signs of a button (Windows)", category = "general"))]
    #[setting(default = 80, machine = none,
              origin = "reasoning: a sentence of a dozen words",
              scope = global, sources = "user, session", writer = player)]
    pub button_signs_most: u32,

    /// The stack of the thread of an alert or of a box of files, under Windows; taken when the box
    /// opens. What other programs add to the boxes of Windows runs on it: a cloud, an archive, a
    /// preview.
    #[reflect(range(1_048_576..=67_108_864), unit = "bytes", editor(title = "Stack of the thread of a box (Windows)", category = "general"))]
    #[setting(default = t3dd_base::MIB, machine = none,
              origin = "reasoning: the stack Windows gives to a program that asks none, which these additions are written for",
              scope = global, sources = "user, session", writer = player)]
    pub stack_bytes: u64,
}

/// What the system knows the program by, where no bundle says it, and the threads that wait for the
/// system (`system_ui.app_id`, `system_ui.app_name`, `system_ui.os_dialog_class`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "system_ui.settings",
    version = 1,
    default,
    editor(title = "The program and the system", category = "general")
)]
#[settings(domain = "system_ui", group = none)]
pub struct SystemUiSettings {
    /// The identity Windows and a desktop of Linux know the program by, that of its notifications: letters,
    /// digits, dots, dashes and low lines; under Linux, the name of its file `.desktop`. Empty, it is the
    /// one the program gives itself, else one made of the name of its file. macOS reads it from the bundle.
    #[reflect(length(0..=IDENTITY_BYTES_MOST), editor(title = "Identity of the program", category = "general"))]
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: one identity for a program, not for each project it opens (011-presentation 14.8)",
              scope = global, sources = "user, session", writer = player,
              takes_effect = reload(module, reason = "the program is registered once, at its first notification"))]
    pub app_id: String,

    /// The name of the program in the title of its alerts and on its notifications, under Windows; under
    /// Linux, on its notifications. Empty, it is the one the program gives itself, else the name of its
    /// file. macOS reads it from the bundle.
    #[reflect(length(0..=IDENTITY_BYTES_MOST), editor(title = "Name of the program", category = "general"))]
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: the name of the file is the one name every program has",
              scope = global, sources = "user, session", writer = player,
              takes_effect = reload(module, reason = "the program is registered once, at its first notification"))]
    pub app_name: String,

    /// The class of the thread that holds an alert or a box of files of the system, and of the one that
    /// hands it the notifications, where the call of the system waits: under Windows; under Linux, that
    /// of the notifications.
    #[reflect(editor(title = "Class of the threads of the boxes", category = "general"))]
    #[setting(default = DedicatedClass::Prompt, machine = none,
              origin = "reasoning: a person waits for the box this thread draws and for the folders it lists (003-ordonnanceur-architecture)",
              scope = global, sources = "user, session", writer = player,
              takes_effect = reload(module, reason = "the threads take their class from the start of the module"))]
    pub os_dialog_class: DedicatedClass,
}

/// The notifications of the system (`system_ui.notification.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "system_ui.notification_settings",
    version = 1,
    default,
    editor(title = "Notifications of the system", category = "general")
)]
#[settings(domain = "system_ui.notification", group = none)]
pub struct NotificationSettings {
    /// Whether the system may be asked to show a notification.
    #[reflect(editor(title = "Notifications of the system", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: a person in another program learns that a long work is done (011-presentation 14.8)",
              scope = user, sources = "user, session", writer = player)]
    pub enabled: bool,

    /// Whether a notification plays the sound of the system. The person hears it only if they allowed
    /// the sounds: the system asks them with the first notification.
    #[reflect(editor(title = "Sound of the notifications", category = "general"))]
    #[setting(default = false, machine = none,
              origin = "reasoning: a long work that ends does not have to be heard",
              scope = user, sources = "user, session", writer = player)]
    pub sound: bool,

    /// Whether a notification shows on the screen while the program is in front too. Off, it goes in
    /// silence to the centre of notifications of the system, where a person finds it.
    #[reflect(editor(
        title = "Notifications while the program is in front",
        category = "general"
    ))]
    #[setting(default = true, machine = none,
              origin = "reasoning: a person in one window of the program may not see the one that worked",
              scope = user, sources = "user, session", writer = player)]
    pub while_in_front: bool,

    /// The most notifications that wait for a person, the ones replaced left out; past it, the oldest
    /// goes. The system does not say that a person ignores one.
    #[reflect(range(1..=256), unit = "count(notifications)", editor(title = "Notifications kept", category = "general"))]
    #[setting(default = 16, machine = none,
              origin = "reasoning: past this, a person reads the newest alone",
              scope = global, sources = "user, session", writer = player)]
    pub kept: u32,

    /// The longest the end of the module, or of the program, waits for Windows, or for the desktop of
    /// Linux, to take its last notifications away; past it, they may stay in the centre, where a press
    /// does nothing. macOS is not waited for.
    #[reflect(range(0..=5000), unit = "ms", editor(title = "Wait for the last notifications", category = "general"))]
    #[setting(default = 500, machine = none,
              origin = "reasoning: a few calls to a service of the system, and an exit nobody sees wait",
              scope = global, sources = "user, session", writer = player)]
    pub stop_wait_ms: u32,

    /// What shows the notifications under Linux; taken by the next one.
    #[reflect(editor(title = "Notifications of Linux", category = "general"))]
    #[setting(default = LinuxNotifier::Auto, machine = none,
              origin = "reasoning: the service every desktop has; its portal where a sandbox hides the service (011-presentation 14.6)",
              scope = user, sources = "user, session", writer = player)]
    pub linux_way: LinuxNotifier,
}

/// The windows the lists, the chooser of colours and the bubbles open in (`system_ui.popup.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "system_ui.popup_settings",
    version = 1,
    default,
    editor(title = "Lists and bubbles over a window", category = "general")
)]
#[settings(domain = "system_ui.popup", group = none)]
pub struct PopupSettings {
    /// The windows kept for the surfaces; one more raised at the same time makes its own window, which
    /// goes as it closes.
    #[reflect(range(0..=16), unit = "count(windows)", editor(title = "Windows kept ready", category = "general"))]
    #[setting(default = 3, machine = none,
              origin = "reasoning: a list, the list it opens, and a bubble (011-presentation 14.8)",
              scope = global, sources = "user, session", writer = player)]
    pub pool: u32,

    /// How long a hidden window keeps what draws it, in milliseconds.
    #[reflect(range(0..=3_600_000), unit = "ms", editor(title = "Time a hidden window keeps its images", category = "general"))]
    #[setting(default = 30_000, machine = none,
              origin = "reasoning: a person who opens lists opens the next one within half a minute (011-presentation 14.8)",
              scope = global, sources = "user, session", writer = player)]
    pub keep_ms: u64,

    /// The most bytes the images of the hidden windows take, estimated; past it, the one hidden first
    /// gives its own back. 0: half of the largest screen for each window kept.
    #[reflect(range(0..=1_073_741_824), unit = "bytes", editor(title = "Memory of the hidden windows", category = "general"))]
    #[setting(default = 0, machine = none,
              origin = "reasoning: a rule on the largest screen, read when it is applied (011-presentation 14.8)",
              scope = global, sources = "user, session", writer = player)]
    pub pool_bytes: u64,

    /// Whether the windows are made before the first surface, which then opens as fast as the next ones.
    #[reflect(editor(title = "Make the windows ahead", category = "general"))]
    #[setting(default = false, machine = none,
              origin = "reasoning: a program that raises no surface makes no window for them",
              scope = global, sources = "user, session", writer = player)]
    pub prewarm: bool,

    /// Whether the wheel turned elsewhere closes the surfaces.
    #[reflect(editor(title = "Close on the wheel elsewhere", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: what is under a list moves away from it (011-presentation 14.8)",
              scope = user, sources = "user, session", writer = player)]
    pub close_on_outside_wheel: bool,

    /// How long the program is without the focus before the surfaces close, in milliseconds: the system
    /// takes the focus from a window some time before it gives it to the next one.
    #[reflect(range(0..=5000), unit = "ms", editor(title = "Time without the focus before closing", category = "general"))]
    #[setting(default = 100, machine = none,
              origin = "reasoning: under what a person sees, over the time the focus takes between two windows",
              scope = global, sources = "user, session", writer = player)]
    pub focus_settle_ms: u64,
}

impl PopupSettings {
    /// [`Self::pool`], as a length.
    pub(crate) fn places(&self) -> usize {
        usize::try_from(self.pool).unwrap_or(usize::MAX)
    }
}

#[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
impl PopupSettings {
    /// [`Self::keep_ms`], as a duration.
    pub(crate) const fn keep(&self) -> t3dd_base::NanoDuration {
        t3dd_base::NanoDuration::from_millis(self.keep_ms)
    }

    /// [`Self::focus_settle_ms`], as a duration.
    pub(crate) const fn focus_settle(&self) -> t3dd_base::NanoDuration {
        t3dd_base::NanoDuration::from_millis(self.focus_settle_ms)
    }
}

/// The settings of the module, as its last change left them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Values {
    pub(crate) buttons: ButtonsSettings,
    pub(crate) header: HeaderSettings,
    pub(crate) full_screen: FullScreenSettings,
    pub(crate) menu: MenuSettings,
    pub(crate) app_menu: AppMenuSettings,
    pub(crate) os_dialog: OsDialogSettings,
    pub(crate) notification: NotificationSettings,
    pub(crate) popup: PopupSettings,
    pub(crate) system: SystemUiSettings,
}

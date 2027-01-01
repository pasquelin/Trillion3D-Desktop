//! The settings `window.*` of the loop and the table (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/026-presentation-surface-de-commande.md` §9): the class
//! of the main thread, the bounds of the table, of the queue of the requests and of the displays,
//! the bounded reads, and what a window takes when it is created or closed.

use t3dd_reflect::Reflect;
use t3dd_settings::fact_names;
use t3dd_settings::{FactView, SettingValue, Settings};
use t3dd_tasks::DedicatedClass;

use crate::client::WindowMode;
use crate::display::DisplayKey;

/// How a window takes the screen, without the display it names: the mode a new window takes
/// (`window.initial_mode`), and the mode of a window on the board, kept as its rank (`rank`,
/// written by `SettingChoice`), read back by `from_rank`.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Debug,
    Default,
    t3dd_settings::SettingChoice,
    t3dd_reflect::Reflect,
)]
#[reflect(name = "window.initial_mode_choice")]
#[setting_choice(table, read, byte, crate)]
pub enum WindowModeKind {
    /// A window of the desktop, with its frame.
    #[default]
    Windowed,
    /// The whole display, without a frame, the mode of the display kept.
    Borderless,
    /// The whole display, in a video mode of its own: the size of the display at its highest
    /// cadence.
    Exclusive,
}

impl WindowModeKind {
    /// The kind of `mode`.
    pub(crate) const fn of_mode(mode: WindowMode) -> Self {
        match mode {
            WindowMode::Windowed => Self::Windowed,
            WindowMode::Borderless { .. } => Self::Borderless,
            WindowMode::Exclusive { .. } => Self::Exclusive,
        }
    }

    /// The mode of this kind on `display`; a window of the desktop names none.
    pub(crate) const fn on(self, display: Option<DisplayKey>) -> WindowMode {
        match self {
            Self::Windowed => WindowMode::Windowed,
            Self::Borderless => WindowMode::Borderless { display },
            Self::Exclusive => WindowMode::Exclusive { display },
        }
    }
}

/// What a window the player asks to close does.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Debug,
    Default,
    t3dd_settings::SettingChoice,
    t3dd_reflect::Reflect,
)]
#[reflect(name = "window.close_policy_choice")]
pub enum ClosePolicy {
    /// The engine stops in order.
    #[default]
    Stop,
    /// The event `window.close_requested` only: the host decides (the editor asks whether a
    /// document is to be kept).
    Notify,
}

/// `window.close_policy`: `notify` in the editor, which asks whether a document is to be kept;
/// `stop` everywhere else.
fn close_policy_rule(view: &FactView<'_>) -> SettingValue {
    let policy = if view.text(t3dd_settings::fact_names::HOST_KIND)
        == Some(t3dd_base::HostKind::Editor.as_str())
    {
        ClosePolicy::Notify
    } else {
        ClosePolicy::Stop
    };
    t3dd_settings::SettingType::to_value(&policy)
}

/// The settings `window.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "window.base_settings", version = 1, default)]
#[settings(domain = "window", group = none)]
pub struct WindowBaseSettings {
    /// The class of the main thread, posed when the loop attaches it.
    #[setting(default = DedicatedClass::Critical, machine = none,
              origin = "reasoning: each event is dated at its receipt on this thread",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(host, reason = "the class is posed when the loop attaches the main thread"))]
    pub pump_class: DedicatedClass,

    /// The slots of the table of the windows.
    #[reflect(range(1..=WINDOW_MAX_MOST), unit = "count(windows)")]
    #[setting(default = 16, machine = none,
              origin = "reasoning: the windows the editor detaches and their previews",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the table is reserved when the module starts"))]
    pub max: u16,

    /// The places of the queue of the requests to the loop; full, a command answers
    /// `window.busy`, to retry.
    #[reflect(range(8..=4_096), unit = "count(requests)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: the requests of several threads between two turns of the loop",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the queue is reserved when the module starts"))]
    pub request_capacity: u32,

    /// How a new window takes the screen.
    #[setting(default = WindowModeKind::Windowed, machine = none,
              origin = "reasoning: the player's choice, kept",
              sources = "project, platform, user, session", writer = player)]
    pub initial_mode: WindowModeKind,

    /// The share of the display a new window takes, when no size is given.
    #[reflect(range(100..=1_000), unit = "count(permille)")]
    #[setting(default = 750, machine = none,
              origin = "reasoning: a new window lets the desktop show around it",
              sources = "project, platform, user, session", writer = author)]
    pub initial_size_permille: u16,

    /// What a window the player asks to close does.
    #[setting(default = derived(close_policy_rule, reads = [fact_names::HOST_KIND]),
              origin = "fact: host.kind",
              sources = "project, platform, user, session", writer = author)]
    pub close_policy: ClosePolicy,

    /// Whether a new window opens the method of input of the system.
    #[setting(default = false, machine = none,
              origin = "reasoning: a game opens the input of text only in a field",
              sources = "project, platform, user, session", writer = author)]
    pub ime_default: bool,

    /// Whether the system draws the frame of a new window when its command does not say.
    #[setting(default = true, machine = none,
              origin = "reasoning: a window of the desktop has the frame of its system, its buttons and its title",
              sources = "project, platform, user, session", writer = author)]
    pub decorations_default: bool,

    /// The bytes of the title of a window, kept in its slot: a longer title is refused by the
    /// commands, and cut at a character for a window made otherwise.
    #[reflect(range(TITLE_MAX_BYTES_LEAST..=TITLE_MAX_BYTES_MOST), unit = "bytes")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: the title of a document and its path, far past what the bar of a window shows",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the titles are reserved with the table when the module starts"))]
    pub title_max_bytes: u32,

    /// The places of a ring of the notices of the windows, one per reader (a thread that
    /// presents): full, the notices of size merge, the last winning, and are counted.
    #[reflect(range(16..=65_536), unit = "count(notices)")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: a resize with the mouse makes many notices; full, the notices of size merge, the last winning, and are counted",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the rings are reserved when a reader registers"))]
    pub notice_capacity: u32,

    /// The wait for the surface of a window to go past which it is said
    /// (`window.surface_release_slow`): the wait goes on.
    #[reflect(range(10..=60_000), unit = "ms")]
    #[setting(default = 250, machine = none,
              origin = "reasoning: a quarter of a second; past it, the wait of the main thread or of a new thread that presents on the surface going is a fault to correct, said",
              sources = "project, platform, user, session", writer = author)]
    pub surface_release_warn_ms: u32,

    /// How long after a window is shown its sight is read again of a system that then said it out of
    /// sight (macOS): until then, the window draws. How long, too, after a window is asked minimised the
    /// system is asked whether it is: one it left in sight draws again.
    #[reflect(range(0..=60_000), unit = "ms")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: macOS 26 says a window out of sight as it is shown, and in sight 0.14 s later (measured); far above, and too short for a window behind a locked screen to draw much for nothing",
              sources = "project, platform, user, session", writer = author)]
    pub sight_settle_ms: u32,

    /// Whether the menus, the lists and the tooltips over a window left on another virtual desktop are
    /// hidden with it, and shown again with it (X11, whose manager does it for the other windows).
    /// Switched off, those that stay open stay on every desktop. Read as the desktop shown changes.
    #[setting(default = true, machine = none,
              origin = "reasoning: a menu of a window out of sight floats alone; switched off for a manager that shows several desktops at once, one per display, and says one of them alone",
              sources = "project, platform, user, session", writer = author)]
    pub menus_follow_desktop: bool,

    /// How long the windows of the engine stay without the focus before the windows over them, menus
    /// and palettes, go down with them. Zero, at once: they may then blink as the focus goes from one
    /// window of the engine to another.
    #[reflect(range(0..=1_000), unit = "ms")]
    #[setting(default = 100, machine = none,
              origin = "reasoning: a system takes the focus from a window, or closes it, some time before it gives it to the next one (X11); far above that time, and short for an eye",
              sources = "project, platform, user, session", writer = player)]
    pub focus_settle_ms: u32,

    /// Whether the person closes a window over no other by its button. Switched off, the program needs a
    /// way out of its own: the button is not there, or does nothing. The system may still close it.
    /// Under Linux the frame of the system keeps its button, which does nothing.
    #[setting(default = true, machine = none,
              origin = "reasoning: every window of the systems has it; a game that must keep its shape or its place switches it off",
              sources = "project, platform, user, session", writer = author)]
    pub allow_close: bool,

    /// Whether the person maximises such a window, by its button or a double click on its header. The
    /// frame of the system does not follow it under Linux: a header of yours does.
    #[setting(default = true, machine = none,
              origin = "reasoning: every window of the systems has it; a game that must keep its shape or its place switches it off",
              sources = "project, platform, user, session", writer = author)]
    pub allow_maximize: bool,

    /// Whether the person minimises such a window, by its button. The frame of the system does not follow it
    /// under Linux: a header of yours does.
    #[setting(default = true, machine = none,
              origin = "reasoning: every window of the systems has it; a game that must keep its shape or its place switches it off",
              sources = "project, platform, user, session", writer = author)]
    pub allow_minimize: bool,

    /// Whether the person resizes such a window by its edges; one made with a fixed size keeps it.
    #[setting(default = true, machine = none,
              origin = "reasoning: every window of the systems has it; a game that must keep its shape or its place switches it off",
              sources = "project, platform, user, session", writer = author)]
    pub allow_resize: bool,
}

impl WindowBaseSettings {
    /// What the person may do of a window.
    pub(crate) const fn rights(&self) -> crate::client::WindowRights {
        crate::client::WindowRights {
            close: self.allow_close,
            maximize: self.allow_maximize,
            minimize: self.allow_minimize,
            resize: self.allow_resize,
        }
    }
}

/// Setting bound (window.max): the most slots of the table of the windows, which bounds the
/// windows `window.list` gives at once too.
pub const WINDOW_MAX_MOST: u16 = 256;

/// Setting bound (window.title_max_bytes): the fewest bytes of a title.
pub const TITLE_MAX_BYTES_LEAST: u32 = 16;

/// Setting bound (window.title_max_bytes): the most bytes of a title, which bounds the argument of
/// a command too.
pub const TITLE_MAX_BYTES_MOST: u32 = 4_096;

/// The settings `window.scroll.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "window.scroll_settings", version = 1, default)]
#[settings(domain = "window.scroll", group = none)]
pub struct WindowScrollSettings {
    /// The pixels of a line of the wheel: a scroll the system gives in pixels (a touchpad, a
    /// precise wheel) is written in lines, as every wheel is.
    #[reflect(range(1.0..=1_000.0), unit = "px")]
    #[setting(default = 16.0, machine = none,
              origin = "reasoning: a line of the text of a system at the scale of one; winit gives no value of the system",
              sources = "project, platform, user, session", writer = player)]
    pub pixels_per_line: f32,
}

/// The settings `window.display.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "window.display_settings", version = 1, default)]
#[settings(domain = "window.display", group = none)]
pub struct WindowDisplaySettings {
    /// The displays the list holds; one more is counted, not written.
    #[reflect(range(1..=256), unit = "count(displays)")]
    #[setting(default = 16, machine = none,
              origin = "reasoning: a wall of displays of a production",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the list is reserved when the module starts"))]
    pub max: u16,

    /// The tries a read of the list of the displays, or of the table of the windows, makes when
    /// it crosses a write of the main thread, before it gives the previous list.
    #[reflect(range(1..=64), unit = "count(tries)")]
    #[setting(default = 4, machine = none,
              origin = "reasoning: the list is written rarely; a read that crosses it four times in a row gives the previous list and is counted",
              sources = "project, platform, user, session", writer = author)]
    pub read_retries: u32,

    /// How often an output that presents asks the displays read again, where no notice of the
    /// system says a display plugged: never at rest.
    #[reflect(range(100..=60_000), unit = "ms")]
    #[setting(default = 2_000, machine = none,
              origin = "reasoning: where no notice of the system is read, a display plugged while an output presents is seen in two seconds; never at rest",
              sources = "project, platform, user, session", writer = author)]
    pub poll_ms: u32,
}

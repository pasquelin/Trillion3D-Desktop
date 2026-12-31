//! Windowing and OS event pump: the module `window`.
//!
//! Work package P2. Design: `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/017-presentation-les-fils-qui-recoit-qui-presente.md` (§3.6, §3.7, §3.8, §3.20, §4, §9).
//!
//! The loop of the system's events runs on the main thread, given by the facade through its door
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): only that thread speaks to the window system. Every other thread asks
//! through a bounded queue of requests (`WindowClient`), which wakes the loop once per batch; the
//! loop creates, changes and destroys the windows between two of its turns, dates each event at
//! its receipt and writes it into the ring of the window that the module `input` offers. The table
//! of the windows (`window.max` slots, reserved at the start) and the list of the displays are
//! read by the commands without a lock. winit is one realisation of the contract (`WindowBackend`,
//! `PumpHost`, `NativeWindows`, `DisplaySource`), not the contract: a console kit fills it too,
//! and the conformance suite of the loop (`conformance`) is played by every realisation.
//!
//! It also holds the band of the menu bar a header keeps free in the full screen of the system,
//! computed from values the boundary read ([`menu_band`], 16.15 (a)), the plan of the place of
//! the buttons of the system in a row of the header, which the boundary follows ([`button_plan`],
//! 16.16 (a)), and whether the giving back of a head held in full screen takes the window of the
//! system's bar off the screen ([`full_screen_exit`], 16.17 (d)).

pub mod backend;
pub mod button_plan;
pub mod client;
pub(crate) mod commands;
#[cfg(any(test, all(feature = "conformance", debug_assertions)))]
pub mod conformance;
pub mod cursor;
pub mod display;
pub mod drawn_buttons;
pub mod event_line;
pub(crate) mod facts;
pub mod full_screen_exit;
pub mod header;
pub mod keepalive;
pub mod keys;
pub mod line;
pub mod menu_band;
pub mod module;
pub mod pump;
pub mod raised;
pub mod settings;
pub(crate) mod sight;
// The harness of a test of a window on the main thread, for the programs of tests of other crates,
// under the two barriers of the rule of the test aids, where winit has a path.
#[cfg(all(
    any(test, all(feature = "test-support", debug_assertions)),
    not(any(target_os = "tvos", target_os = "visionos"))
))]
pub mod test_support;
pub(crate) mod translate;
pub(crate) mod window;
#[cfg(not(any(target_os = "tvos", target_os = "visionos")))]
pub mod winit_backend;

pub use backend::{
    LoopWaker, NativeCreated, NativeWindowId, NativeWindows, PlatformEvent, PumpHost, WheelUnit,
    WindowBackend, WindowError,
};
pub use button_plan::{ButtonsOnRow, HeadOnRow, PlaceBack, SystemButtonsRow, button_group};
pub use client::{
    AttentionKind, ChildRole, ChildWindow, WindowChange, WindowClient, WindowId, WindowMode,
    WindowPlace, WindowPlacement, WindowRaise, WindowSpec, WindowView,
};
pub use cursor::{CursorIcon, CursorMode};
pub use display::{
    DisplayInfo, DisplayKey, DisplayListView, DisplayReadOutcome, DisplayReads, DisplaySource,
    DisplayTable, HdrCaps,
};
pub use drawn_buttons::{
    ButtonLayout, DrawnButton, DrawnButtonSize, EdgeBand, HeaderSide, WINDOW_BUTTONS, WindowButton,
    WindowEdge, edge_at, placed_buttons, side_group,
};
pub use event_line::{EventLine, EventLineMaker, EventWindows, WindowFrame};
pub use full_screen_exit::{GiveBackOnExit, bar_window_to_put_away};
pub use header::{
    HeaderLine, HeaderLineMaker, HeaderMoment, HeaderPress, HeaderWindow, HeaderWindows,
    PublishOutcome, WindowHeader, WindowPart, WindowPartCell, WindowPartWriter, WindowPartZone,
};
pub use keepalive::{HeldWindow, WindowKeepAlive};
pub use keys::{KeyModifiers, KeyPlace, KeySigns, LogicalKey, NamedKey};
pub use line::{LineWindows, NoticeRing, ReleaseWait, SurfaceLine, SurfaceState, WindowNotice};
pub use menu_band::{BandSource, MenuBandReading, ReservedBand, reserved_menu_band};
pub use module::{BackendMaker, MODULE, MODULE_NAME, ServedPump, WindowModule, window_client};
pub use pump::{LoopTraits, PumpOutlets, PumpProducers, WindowPump, WindowSettings};
pub use raised::{RaisedAlign, RaisedRules, RaisedSide, place_raised};
pub use sight::SettlingSight;

/// The error codes of the domain `window`.
pub mod codes {
    t3dd_base::error_codes! {
        list LIST;
        /// Every slot of the table of the windows is taken (`window.max`): the window is not
        /// created. Destroy a window, or raise `window.max` (taken when the module starts again).
        pub TABLE_FULL = "window.table_full";
        /// No display is connected: a window cannot be created.
        pub NO_DISPLAY = "window.no_display";
        /// The window system refused to create or to change the window; the message says why.
        pub SYSTEM_REFUSED = "window.system_refused";
        /// This window no longer exists: `window.list` says which exist.
        pub STALE_HANDLE = "window.stale_handle";
        /// The queue of the requests to the loop is full (`window.request_capacity`): retry
        /// after the next turn of the loop.
        pub BUSY = "window.busy";
        /// The loop of the system's events left on a fault: the message says which.
        pub LOOP_FAILED = "window.loop_failed";
        /// No display has the key given: `window.display.list` says which exist.
        pub UNKNOWN_DISPLAY = "window.unknown_display";
        /// The system does not give the focus to a window hidden or minimised: show it, or give it
        /// back, in the same call.
        pub FOCUS_REFUSED = "window.focus_refused";
        /// A header of the interface was asked, and no module serves it: switch the module
        /// `system_ui` on, or ask the header of the system.
        pub HEADER_NEEDS_SYSTEM_UI = "window.header_needs_system_ui";
        /// A header of the interface is not available on this system yet: ask the header of the
        /// system.
        pub HEADER_UNAVAILABLE = "window.header_unavailable";
        /// A window whose header is the interface's has no frame drawn by the system: give one of
        /// the two, not both.
        pub HEADER_CONFLICT = "window.header_conflict";
        /// This system puts no menu nor tooltip over a window where it is asked: draw it inside the
        /// window.
        pub CHILD_UNAVAILABLE = "window.child_unavailable";
        /// The program that asked this window alone closes it, as a menu or a tooltip it opened:
        /// `window.list` says so (`own_close`).
        pub PROGRAM_CLOSES = "window.program_closes";
        /// This system, or what manages its windows, has no menu of a window to open: its entries are
        /// the commands of the window (`window.set`).
        pub MENU_UNAVAILABLE = "window.menu_unavailable";
    }
}

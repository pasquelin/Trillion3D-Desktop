//! What the threads other than the main thread hold of the windows (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/018-presentation-la-fenetre.md`
//! §3.7, §4): a client that never calls the window system itself. It reserves a slot of the table
//! for a window asked, writes each request into a bounded queue of several writers, and wakes the
//! loop once per batch; it reads the table and the displays without a lock. The main thread
//! applies the requests at its next turn.
//!
//! **The link of the loop** (`LoopLink`) outlives the lives of the module: the loop is given the
//! main thread once per engine (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), so a module switched off then on again
//! hands its new state to the loop already running (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`), and what
//! wakes the loop, asks it to leave, and says it left on a fault is the same for every life.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering, fence};
use std::sync::{Arc, Mutex, OnceLock};

use arc_swap::ArcSwap;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{BuiltDetail, NanoDuration, define_handle};
use t3dd_collections::BoundedQueue;
use t3dd_math::PAIR_PARTS;

use crate::backend::{LoopWaker, WindowError};
use crate::codes;
use crate::cursor::{CursorIcon, CursorMode};
use crate::display::{DisplayBoard, DisplayKey, DisplayListView};
use crate::event_line::EventLineMaker;
use crate::header::{HeaderLineMaker, HeaderService, WindowHeader};
use crate::line::{SurfaceLine, SurfaceState};
use crate::pump::LifeState;
use crate::settings::{ClosePolicy, WindowBaseSettings};
use crate::window::{BoardRead, SlotState, WindowBoard};

define_handle! {
    /// A window of the table: its slot and its generation. A handle of a window destroyed is
    /// refused (`window.stale_handle`).
    pub struct WindowId;
}

/// How a window takes the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum WindowMode {
    /// A window of the desktop, with its frame.
    #[default]
    Windowed,
    /// The whole display named, without a frame, the mode of the display kept; the display of
    /// the window when none is named.
    Borderless {
        /// The display; the window's own when absent.
        display: Option<DisplayKey>,
    },
    /// The whole display named, in a video mode of its own: the size of the display at its
    /// highest cadence; the display of the window when none is named.
    Exclusive {
        /// The display; the window's own when absent.
        display: Option<DisplayKey>,
    },
}

impl WindowMode {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Windowed => "windowed",
            Self::Borderless { .. } => "borderless",
            Self::Exclusive { .. } => "exclusive",
        }
    }

    /// The display it names.
    pub const fn display(self) -> Option<DisplayKey> {
        match self {
            Self::Windowed => None,
            Self::Borderless { display } | Self::Exclusive { display } => display,
        }
    }

    /// Whether `displays` holds the display it names, when it names one.
    pub(crate) fn names_one_of(self, displays: &[crate::display::DisplayInfo]) -> bool {
        self.display()
            .is_none_or(|key| displays.iter().any(|display| display.key == key))
    }
}

/// How a window asks the attention of the player without taking the focus.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AttentionKind {
    /// Once, discreetly.
    Informational,
    /// Until the player looks.
    Critical,
}

/// What a window is created with.
#[derive(Clone, PartialEq, Debug)]
pub struct WindowSpec {
    /// Its title, at most `window.title_max_bytes` bytes: kept in the slot of the window, never in
    /// the table of the names.
    pub title: Box<str>,
    /// The size of its inner area, in pixels; the system's choice when absent, a part of the
    /// display (`window.initial_size_permille`).
    pub size_px: Option<[u32; PAIR_PARTS]>,
    /// How it takes the screen.
    pub mode: WindowMode,
    /// Whether the system draws its frame.
    pub decorations: bool,
    /// Who draws its header.
    pub header: WindowHeader,
    /// Whether the method of input of the system is open for it: what a field of text needs, dead
    /// keys comprised.
    pub ime: bool,
    /// Where it opens, how, and over which window: the defaults for a window as any other.
    pub placement: WindowPlacement,
}

/// Where a window opens, how, and over which window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WindowPlacement {
    /// Where; the system's choice when absent, or where the system places its windows itself
    /// (Wayland).
    pub place: Option<WindowPlace>,
    /// The window it is a child of, and what it is there.
    pub child: Option<ChildWindow>,
    /// The least inner size the person can give it, in pixels.
    pub least_size_px: Option<[u32; PAIR_PARTS]>,
    /// Whether the person can resize it.
    pub resizable: bool,
    /// Whether it is shown as it opens; else by `WindowChange::Visible`, which
    /// gives it the focus under macOS. Wayland shows it anyway.
    pub visible: bool,
    /// Whether what is under it shows through its clear pixels.
    pub transparent: bool,
    /// Whether it asks the focus as it opens; X11 and Wayland decide alone.
    pub active: bool,
    /// The appearance of its frame, dark or light; the one of the system when absent.
    pub dark: Option<bool>,
    /// Whether the program that asks it draws in it by a surface of its own: the module that presents
    /// gives it no output.
    pub own_surface: bool,
    /// Whether the program that asks it alone closes it, as a menu it opened: the command
    /// `window.destroy` is refused for it (`window.program_closes`).
    pub own_close: bool,
}

impl WindowPlacement {
    /// Whether it is the one of a menu or a tooltip.
    pub(crate) fn floats(&self) -> bool {
        self.child.is_some_and(|child| child.role.floats())
    }
}

impl Default for WindowPlacement {
    fn default() -> Self {
        Self {
            place: None,
            child: None,
            least_size_px: None,
            resizable: true,
            visible: true,
            transparent: false,
            active: true,
            dark: None,
            own_surface: false,
            own_close: false,
        }
    }
}

/// Where a window is put, in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowPlace {
    /// The top left corner of its outer frame, on the desktop. Under macOS, whose displays of
    /// different scales share no pixel, `OnDisplay` alone says the same place again.
    Desktop([i32; PAIR_PARTS]),
    /// The top left corner of its outer frame, from the one of a display, in the pixels of that
    /// display: `EventWindows::place_of` gives it. The system's choice for a display that is gone.
    /// macOS and X11 may number a display otherwise at the next run: a place kept that long is kept
    /// with the name of the display (`DisplayInfo::name`), which finds its key again.
    OnDisplay {
        /// The display.
        display: DisplayKey,
        /// The corner, from the one of the display.
        at_px: [i32; PAIR_PARTS],
    },
    /// The top left corner of its outer frame, from the one of the inner area of its parent: a menu
    /// under its button.
    InParent([i32; PAIR_PARTS]),
    /// In the middle of the inner area of its parent.
    CentredOnParent,
}

/// A window over another: it stays above it, and closes before it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChildWindow {
    /// The window under it.
    pub parent: WindowId,
    /// What it is.
    pub role: ChildRole,
}

/// How a hidden child window is raised again, for another use: its size and its place, then shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WindowRaise {
    /// The window it is over from now on.
    pub over: WindowId,
    /// Whether the pointer goes through it.
    pub passes_pointer: bool,
    /// The size of its inner area, in pixels.
    pub size_px: [u32; PAIR_PARTS],
    /// Where it is.
    pub place: WindowPlace,
}

impl WindowRaise {
    /// The changes it makes, in their order; its surface is allowed again.
    pub(crate) const fn changes(self) -> [WindowChange; Self::CHANGES] {
        [
            WindowChange::Over(self.over),
            WindowChange::Surface(true),
            WindowChange::PassesPointer(self.passes_pointer),
            WindowChange::Size(self.size_px),
            WindowChange::Place(self.place),
            // A display of another scale makes the window larger or smaller as it is put there; its size
            // given back, its corner may have moved.
            WindowChange::Size(self.size_px),
            WindowChange::Place(self.place),
            WindowChange::Visible(true),
        ]
    }

    /// Fixed (structure): the changes of [`Self::changes`].
    const CHANGES: usize = 8;
}

/// What a child window is, which says how the system treats it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ChildRole {
    /// A panel of tools, or one taken out of its window: a window with its frame, which takes the
    /// focus and the keys. One that is not resizable has a single button, the one that
    /// closes it.
    Palette,
    /// A menu or a list: no frame, no focus asked as it opens. A press in it may give it the focus
    /// (macOS, Windows): its interface gives it back by `WindowChange::Focus`.
    Menu,
    /// What only shows: as a menu, and the pointer goes through it to what is under it.
    Tooltip,
}

impl ChildRole {
    /// Whether it has no frame and floats at the place asked: what `window.child_unavailable`
    /// refuses where the system does not do it.
    pub const fn floats(self) -> bool {
        matches!(self, Self::Menu | Self::Tooltip)
    }
}

#[cfg(test)]
impl WindowSpec {
    /// The spec the tests of the crate ask: windowed, framed by the system, without the method of
    /// input, titled `title`, of the size `size_px` (the system's choice when absent).
    pub(crate) fn windowed_for_tests(title: &str, size_px: Option<[u32; PAIR_PARTS]>) -> Self {
        Self {
            title: title.into(),
            size_px,
            mode: WindowMode::Windowed,
            decorations: true,
            header: WindowHeader::System,
            ime: false,
            placement: WindowPlacement::default(),
        }
    }
}

/// A change of a window, applied on the main thread at its next turn: the system may adjust or
/// refuse, and `window.get` says what it did.
#[derive(Clone, PartialEq, Debug)]
pub enum WindowChange {
    /// Its title, at most `window.title_max_bytes` bytes.
    Title(Box<str>),
    /// The size of its inner area, in pixels.
    Size([u32; PAIR_PARTS]),
    /// The position of its outer frame, in pixels.
    Position([i32; PAIR_PARTS]),
    /// Where it is, on the desktop, on a display or over its parent; refused where the system does
    /// not say where the parent is, and for a display that is gone.
    Place(WindowPlace),
    /// The least inner size the person can give it, in pixels; none takes the limit off.
    LeastSize(Option<[u32; PAIR_PARTS]>),
    /// Where the text is typed, in pixels from the top left corner of the inner area: the method of
    /// input puts its list of choices beside it. Asked again when the caret or the field moves. X11
    /// takes its place alone.
    CompositionArea {
        /// Its top left corner.
        position_px: [i32; PAIR_PARTS],
        /// Its size.
        size_px: [u32; PAIR_PARTS],
    },
    /// Whether its document has changes not saved: the mark of macOS on the button that closes it;
    /// nothing elsewhere, where the title says it.
    DocumentEdited(bool),
    /// How it takes the screen.
    Mode(WindowMode),
    /// The cursor over it.
    Cursor(CursorMode),
    /// The shape of the cursor over it.
    CursorIcon(CursorIcon),
    /// Whether the method of input is open.
    Ime(bool),
    /// Whether the system draws its frame.
    Decorations(bool),
    /// Shown, or hidden.
    Visible(bool),
    /// Minimised, or given back.
    Minimized(bool),
    /// Maximised, or given back.
    Maximized(bool),
    /// Asks the system to bring it to the front with the focus; the system may refuse.
    Focus,
    /// Asks the attention of the player.
    Attention(AttentionKind),
    /// Whether the pointer goes through it to what is under it.
    PassesPointer(bool),
    /// The window a child is over from now on, and closes before; refused where the system ties a child
    /// to its parent for its life. Applied before the other changes of its request.
    Over(WindowId),
    /// Whether it may hold a surface: given up, its images and what draws them go, and the window stays;
    /// asked for a window hidden for long. Applied before the other changes of its request.
    Surface(bool),
}

impl WindowChange {
    /// Its name, the one of the argument of `window.set` that asks it when there is one.
    pub(crate) const fn name(&self) -> &'static str {
        match self {
            Self::Title(_) => "title",
            Self::Size(_) => "size_px",
            Self::Position(_) => "position_px",
            Self::Place(_) => "place",
            Self::LeastSize(_) => "least_size_px",
            Self::CompositionArea { .. } => "composition_area",
            Self::DocumentEdited(_) => "document_edited",
            Self::Mode(_) => "mode",
            Self::Cursor(_) => "cursor",
            Self::CursorIcon(_) => "cursor_icon",
            Self::Ime(_) => "ime",
            Self::Decorations(_) => "decorations",
            Self::Visible(_) => "visible",
            Self::Minimized(_) => "minimized",
            Self::Maximized(_) => "maximized",
            Self::Focus => "focus",
            Self::Attention(_) => "attention",
            Self::PassesPointer(_) => "passes_pointer",
            Self::Over(_) => "over",
            Self::Surface(_) => "surface",
        }
    }
}

/// What a thread asks of the loop.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Request {
    /// Create the window of the slot reserved.
    Create {
        /// The window, its slot reserved.
        id: WindowId,
        /// What it is created with.
        spec: WindowSpec,
    },
    /// Change a window: every change of one command in one request, checked before it was sent.
    Change {
        /// The window.
        id: WindowId,
        /// The changes, in their order.
        changes: Box<[WindowChange]>,
    },
    /// Raise a hidden child again.
    Raise {
        /// The window.
        id: WindowId,
        /// How it is raised.
        raise: WindowRaise,
    },
    /// Destroy a window.
    Destroy {
        /// The window.
        id: WindowId,
    },
    /// Read the displays again.
    RereadDisplays,
    /// Ask a turn of the loop for a window at a time: the request of a test, in place of the hook
    /// of the main thread, which asks it in the module shipped (`fenetre-systeme`).
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    AskTurn {
        /// The window.
        id: WindowId,
        /// The time, on the clock of the engine.
        at: t3dd_base::Nanos,
    },
}

/// The counts the loop and its clients keep, read by `window.status`.
#[derive(Debug, Default)]
pub(crate) struct PumpCounts {
    /// Requests refused for a full queue.
    pub busy: AtomicU64,
    /// Windows the system refused to create.
    pub refused: AtomicU64,
    /// Keys the system wrote itself when the focus changed, not written.
    pub synthetic_keys: AtomicU64,
    /// Batches of requests applied.
    pub request_turns: AtomicU64,
    /// Reads of the displays made by the loop.
    pub display_reads: AtomicU64,
    /// Changes of the displays the loop published (facts and events).
    pub display_changes_published: AtomicU64,
    /// What the last read of the displays found, added, removed and changed, in one word
    /// (`LAST_READ_BITS` bits each), written whole: a reader never mixes two reads.
    pub last_read: AtomicU64,
}

/// Fixed (format): the bits of each count in the word of the last read of the displays; a count
/// past them is kept at their most (the counts are bounded by `window.display.max`).
const LAST_READ_BITS: u32 = 16;

/// The place of the count of the displays added, above those removed and changed.
const LAST_READ_ADDED: u32 = LAST_READ_BITS + LAST_READ_BITS;

/// The most a count of the word of the last read holds: all its bits set.
const LAST_READ_MOST: u64 = (1 << LAST_READ_BITS) - 1;

/// What the last read of the displays found: added, removed, changed.
pub(crate) struct LastRead {
    pub(crate) added: u32,
    pub(crate) removed: u32,
    pub(crate) changed: u32,
}

impl PumpCounts {
    /// Notes what the last read of the displays found.
    pub(crate) fn note_last_read(&self, added: u32, removed: u32, changed: u32) {
        let field = |count: u32| u64::from(count).min(LAST_READ_MOST);
        let word =
            (field(added) << LAST_READ_ADDED) | (field(removed) << LAST_READ_BITS) | field(changed);
        self.last_read.store(word, Ordering::Release);
    }

    /// What the last read of the displays found: added, removed, changed.
    pub(crate) fn last_read(&self) -> LastRead {
        let word = self.last_read.load(Ordering::Acquire);
        let field = |shift: u32| t3dd_base::saturated_u32_of((word >> shift) & LAST_READ_MOST);
        LastRead {
            added: field(LAST_READ_ADDED),
            removed: field(LAST_READ_BITS),
            changed: field(0),
        }
    }
}

/// Fixed (format): what the loop knows of the displays, its rank on the link.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DisplaysSeen {
    /// Not read yet.
    Unknown,
    /// The last read found none: a session without a display.
    None,
    /// The last read found at least one.
    Some,
}

t3dd_base::define_choice_table!(pub(crate) DisplaysSeen { Unknown, None, Some } read byte);

impl DisplaysSeen {
    /// The state of its byte; not read yet for a byte no state has.
    fn of(byte: u8) -> Self {
        Self::from_byte(byte).unwrap_or(Self::Unknown)
    }
}

/// What a start of the module blocked for want of a display runs when one appears: it asks the
/// service of the module, whose preparation runs again.
pub(crate) type DisplayWaiter = Box<dyn FnOnce() + Send>;

/// What every life of the module shares with the loop, for the life of the engine: what wakes it,
/// what asks it to leave, whether it left on a fault, and the state of a next life.
pub(crate) struct LoopLink {
    /// What wakes the loop: set by the loop as it starts, on the main thread.
    pub(crate) waker: OnceLock<Arc<dyn LoopWaker>>,
    /// Whether the loop is asked to leave.
    pub(crate) leave: AtomicBool,
    /// Whether the loop left on a fault: the clients refuse then (`window.loop_failed`).
    pub(crate) failed: AtomicBool,
    /// The state of the next life of the module, waiting for the loop to take it at its next turn:
    /// one place, a newer life replacing an older one not taken yet.
    pub(crate) next: BoundedQueue<Box<LifeState>>,
    /// The loop has left for good: what is handed to it is dropped (`leave_for_good`).
    gone: AtomicBool,
    /// What the loop knows of the displays (`DisplaysSeen`).
    displays_seen: AtomicU8,
    /// A start blocked for want of a display, waiting for one, with its number: one place, a
    /// newer wait replacing an older one. A lock taken only by a preparation, by the drop of its
    /// guard, and by the loop when a read finds a display while one waits: never on a frame.
    display_wait: Mutex<Option<(u64, DisplayWaiter)>>,
    /// The number of the last wait given.
    display_wait_number: AtomicU64,
    /// Whether a start waits for a display: what the loop reads at each passage, without the
    /// lock.
    display_waiting: AtomicBool,
    /// The class the loop posed on the main thread, its rank (`ThreadClass::rank`) plus one; 0
    /// before it attached it.
    main_class: AtomicU8,
    /// The class of the main thread read back from the system, its rank plus one; 0 where
    /// nothing reads it.
    main_class_read: AtomicU8,
    /// The lines of the main thread registered and not taken by the loop yet
    /// (`WindowClient::register_line`): the line of a life of the module that presents ending,
    /// and the one of its next life.
    pub(crate) lines: BoundedQueue<Box<dyn SurfaceLine>>,
    /// Whether the headers of the interface are served (`HeaderService`).
    header_service: AtomicU8,
    /// What makes the line of the headers, registered and not taken by the loop yet.
    pub(crate) header_makers: BoundedQueue<HeaderLineMaker>,
    /// What makes the line of the events, registered and not taken by the loop yet.
    pub(crate) event_makers: BoundedQueue<EventLineMaker>,
    /// Whether the system of the loop puts no menu over another window: written as the loop starts.
    pub(crate) no_floating: AtomicBool,
    /// Whether the system of the loop hides no window (`WindowBackend::hides_windows`): written as
    /// the loop starts.
    pub(crate) no_hiding: AtomicBool,
    /// Whether a button that closes stays on a window the project refuses it to
    /// (`WindowBackend::takes_close_away`): written as the loop starts.
    pub(crate) close_stays: AtomicBool,
}

/// Fixed (structure): the lines the loop takes at once: the one of a life of the module that
/// presents ending, and the one of its next life.
pub(crate) const LINES_AT_ONCE: NonZeroUsize = NonZeroUsize::MIN.saturating_add(1);

impl LoopLink {
    /// A link without a next life.
    pub(crate) fn new() -> Self {
        Self {
            waker: OnceLock::new(),
            leave: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            next: BoundedQueue::new(NonZeroUsize::MIN),
            gone: AtomicBool::new(false),
            displays_seen: AtomicU8::new(DisplaysSeen::Unknown.byte()),
            display_wait: Mutex::new(None),
            display_wait_number: AtomicU64::new(0),
            display_waiting: AtomicBool::new(false),
            main_class: AtomicU8::new(0),
            main_class_read: AtomicU8::new(0),
            lines: BoundedQueue::new(LINES_AT_ONCE),
            header_service: AtomicU8::new(HeaderService::Absent.byte()),
            header_makers: BoundedQueue::new(NonZeroUsize::MIN),
            event_makers: BoundedQueue::new(NonZeroUsize::MIN),
            no_floating: AtomicBool::new(false),
            no_hiding: AtomicBool::new(false),
            close_stays: AtomicBool::new(false),
        }
    }

    /// Whether a window may ask `header`.
    pub(crate) fn takes_header(&self, header: WindowHeader) -> Result<(), WindowError> {
        if header == WindowHeader::System {
            return Ok(());
        }
        let service = HeaderService::from_byte(self.header_service.load(Ordering::Acquire));
        match service.unwrap_or(HeaderService::Absent) {
            HeaderService::Served => Ok(()),
            HeaderService::Absent => Err(WindowError::new(
                codes::HEADER_NEEDS_SYSTEM_UI,
                t3dd_base::message!("no module serves a header drawn by the interface";
                    hint = "switch the module system_ui on, or ask the header system"),
            )),
            HeaderService::Unavailable => Err(WindowError::new(
                codes::HEADER_UNAVAILABLE,
                t3dd_base::message!("a header drawn by the interface is not available on this system yet";
                    hint = "ask the header system"),
            )),
        }
    }

    /// What the loop knows of the displays.
    pub(crate) fn displays_seen(&self) -> DisplaysSeen {
        DisplaysSeen::of(self.displays_seen.load(Ordering::Acquire))
    }

    /// Notes what the read of the displays the loop just made found (`any`, at least one), on
    /// the main thread; a start that waited for a display is asked to run again.
    pub(crate) fn note_displays(&self, any: bool) {
        let seen = if any {
            DisplaysSeen::Some
        } else {
            DisplaysSeen::None
        };
        self.displays_seen.store(seen.byte(), Ordering::Release);
        // Called out of the lock, which `take_display_wait` gives back on its return.
        if any
            && self.display_waiting.load(Ordering::Acquire)
            && let Some(waiter) = self.take_display_wait(None)
        {
            waiter();
        }
    }

    /// Takes the wait for a display, the one numbered `number` only when one is given: none when
    /// another waits, or none at all.
    fn take_display_wait(&self, number: Option<u64>) -> Option<DisplayWaiter> {
        let mut wait = self.display_wait.locked();
        let ours = wait
            .as_ref()
            .is_some_and(|(kept, _)| number.is_none_or(|number| *kept == number));
        if !ours {
            return None;
        }
        self.display_waiting.store(false, Ordering::Release);
        wait.take().map(|(_, waiter)| waiter)
    }

    /// Forgets the wait for a display numbered `number`: the module was switched off, or its
    /// life ended. A newer wait stays: an older guard dropped late never forgets it.
    pub(crate) fn forget_display_waiter(&self, number: u64) {
        drop(self.take_display_wait(Some(number)));
    }

    /// Whether a start waits for a display: the loop reads the displays at each passage then.
    pub(crate) fn awaits_display(&self) -> bool {
        self.display_waiting.load(Ordering::Acquire)
    }

    /// Keeps `waiter` for a start blocked for want of a display, an older wait replaced: the
    /// number of the wait while the start stays blocked; none when a display was seen meanwhile,
    /// the start given at once.
    pub(crate) fn wait_for_display(&self, waiter: DisplayWaiter) -> Option<u64> {
        let (number, replaced) = {
            let mut wait = self.display_wait.locked();
            // The number drawn under the lock: the wait kept is always the one of the last number.
            let number = self
                .display_wait_number
                .fetch_add(1, Ordering::Relaxed)
                .wrapping_add(1);
            let replaced = wait.replace((number, waiter));
            self.display_waiting.store(true, Ordering::Release);
            (number, replaced)
        };
        // The wait replaced dropped once the lock is given back.
        drop(replaced);
        self.wake();
        if self.displays_seen() == DisplaysSeen::None {
            return Some(number);
        }
        drop(self.take_display_wait(Some(number)));
        None
    }

    /// Notes the class the loop posed on the main thread, and what reading it back gave.
    pub(crate) fn note_main_class(
        &self,
        posed: t3dd_topology::ThreadClass,
        read: t3dd_topology::ReadBack,
    ) {
        let number = |class: t3dd_topology::ThreadClass| class.byte() + 1;
        self.main_class.store(number(posed), Ordering::Relaxed);
        self.main_class_read
            .store(class_read(read).map_or(0, number), Ordering::Relaxed);
    }

    /// The class the loop posed on the main thread, once attached.
    pub(crate) fn main_class(&self) -> Option<t3dd_topology::ThreadClass> {
        class_of_number(self.main_class.load(Ordering::Relaxed))
    }

    /// The class of the main thread read back, where the system reads it.
    pub(crate) fn main_class_read(&self) -> Option<t3dd_topology::ThreadClass> {
        class_of_number(self.main_class_read.load(Ordering::Relaxed))
    }

    /// Wakes the loop once it set its waker; before, nothing: the loop reads the queue and the
    /// flags as it starts.
    pub(crate) fn wake(&self) {
        if let Some(waker) = self.waker.get() {
            waker.wake();
        }
    }

    /// Asks the loop to leave, from any thread: the flag, a fence, then the waker read. A loop
    /// that has not started finds the flag as it starts and leaves at once (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
    /// it sets its waker, a fence, then reads the flag, so one of the two sides
    /// sees the other.
    pub(crate) fn ask_leave(&self) {
        self.leave.store(true, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        self.wake();
    }

    /// The loop leaves for good: all it was handed and did not take is dropped — a next life, a
    /// line, what makes one —, and all it is handed from now on, so that none keeps the link,
    /// which would keep it, alive for ever: each may hold a client of the loop, and the registry
    /// of the commands with it. The flag, a fence, then the queues emptied; who hands pushes, then
    /// `drop_if_gone` fences and reads the flag: one of the two sides sees the other.
    pub(crate) fn leave_for_good(&self) {
        self.gone.store(true, Ordering::SeqCst);
        self.drop_if_gone(&self.next);
        self.drop_if_gone(&self.lines);
        self.drop_if_gone(&self.header_makers);
        self.drop_if_gone(&self.event_makers);
    }

    /// Drops what waits in `handed` once the loop left for good: read after each push there.
    fn drop_if_gone<T>(&self, handed: &BoundedQueue<T>) {
        fence(Ordering::SeqCst);
        if self.gone.load(Ordering::SeqCst) {
            while handed.pop().is_some() {}
        }
    }

    /// Hands the loop `given` in `handed`: an older one not taken yet is dropped for it, and
    /// `given` itself once the loop left for good. The caller wakes the loop.
    fn hand<T>(&self, handed: &BoundedQueue<T>, given: T) {
        let mut given = given;
        while let Err(back) = handed.push(given) {
            drop(handed.pop());
            given = back;
        }
        self.drop_if_gone(handed);
    }

    /// Hands the loop the state of a next life of the module, and wakes it: an older one not
    /// taken yet is dropped.
    pub(crate) fn hand_next(&self, life: Box<LifeState>) {
        self.hand(&self.next, life);
        self.wake();
    }
}

/// The class a read back gives, when one is read.
pub(crate) fn class_read(read: t3dd_topology::ReadBack) -> Option<t3dd_topology::ThreadClass> {
    match read {
        t3dd_topology::ReadBack::Exact(class) | t3dd_topology::ReadBack::Differs(class) => {
            Some(class)
        }
        t3dd_topology::ReadBack::NotReadable => None,
    }
}

// Every rank plus one fits a byte.
const _: () = assert!(t3dd_topology::ThreadClass::ALL.len() < u8::MAX as usize);

/// The class of its rank plus one (`ThreadClass::rank`); none for 0.
fn class_of_number(number: u8) -> Option<t3dd_topology::ThreadClass> {
    usize::from(number)
        .checked_sub(1)
        .and_then(t3dd_topology::ThreadClass::from_rank)
}

/// What the loop and every client of one life share: the table, the displays, the queue of the
/// requests, and the link of the loop.
pub(crate) struct PumpShared {
    pub(crate) board: WindowBoard,
    pub(crate) displays: DisplayBoard,
    pub(crate) requests: BoundedQueue<Request>,
    pub(crate) link: Arc<LoopLink>,
    /// Whether a wake is posted that the loop has not served: a batch of requests wakes it once.
    pub(crate) wake_posted: AtomicBool,
    /// Whether the loop is asked to end this life: every window closed, the devices of the window
    /// detached, the ring given back; the module `window` stops. A flag, not a request, so that a
    /// full queue never keeps a window open.
    pub(crate) close_all: AtomicBool,
    /// `window.close_policy` is `stop`, as the module last applied it.
    pub(crate) close_stops: AtomicBool,
    /// `window.initial_size_permille`, as the module last applied it.
    pub(crate) size_permille: AtomicU32,
    /// The bits of `window.scroll.pixels_per_line`, as the module last applied it.
    pub(crate) pixels_per_line: AtomicU32,
    /// `window.notice_capacity`, `window.surface_release_warn_ms` and `window.display.poll_ms`,
    /// as the module last applied them: what the loop gives a line.
    pub(crate) line_values: LineValues,
    pub(crate) counts: PumpCounts,
}

/// The settings of the windows the loop gives a line (`LineWindows`), as the module last applied
/// them.
#[derive(Debug, Default)]
pub(crate) struct LineValues {
    /// `window.notice_capacity`.
    pub(crate) notice_capacity: AtomicU32,
    /// `window.surface_release_warn_ms`.
    pub(crate) release_warn_ms: AtomicU32,
    /// `window.display.poll_ms`.
    pub(crate) poll_ms: AtomicU32,
    /// `window.sight_settle_ms`, which the loop alone reads.
    pub(crate) sight_settle_ms: AtomicU32,
    /// What the person may do of a window (`window.allow_*`), which the loop alone reads.
    rights: ArcSwap<WindowRights>,
    /// `window.menus_follow_desktop`, which the loop alone reads.
    pub(crate) menus_follow_desktop: AtomicBool,
    /// `window.focus_settle_ms`, which the loop alone reads.
    pub(crate) focus_settle_ms: AtomicU32,
}

impl LineValues {
    /// Applies the three values, at the start of a life.
    pub(crate) fn apply(&self, notice_capacity: u32, release_warn_ms: u32, poll_ms: u32) {
        self.notice_capacity
            .store(notice_capacity, Ordering::Relaxed);
        self.set_release_warn_ms(release_warn_ms);
        self.set_poll_ms(poll_ms);
    }

    /// Applies `window.surface_release_warn_ms`, at the start or as it changes.
    pub(crate) fn set_release_warn_ms(&self, release_warn_ms: u32) {
        self.release_warn_ms
            .store(release_warn_ms, Ordering::Relaxed);
    }

    /// Applies `window.display.poll_ms`, at the start or as it changes.
    pub(crate) fn set_poll_ms(&self, poll_ms: u32) {
        self.poll_ms.store(poll_ms, Ordering::Relaxed);
    }

    /// `window.sight_settle_ms`, as last applied.
    pub(crate) fn sight_settle(&self) -> NanoDuration {
        NanoDuration::from_millis(u64::from(self.sight_settle_ms.load(Ordering::Relaxed)))
    }

    /// Applies `window.sight_settle_ms`, at the start or as it changes.
    pub(crate) fn set_sight_settle_ms(&self, sight_settle_ms: u32) {
        self.sight_settle_ms
            .store(sight_settle_ms, Ordering::Relaxed);
    }

    /// `window.focus_settle_ms`, as last applied.
    pub(crate) fn focus_settle(&self) -> NanoDuration {
        NanoDuration::from_millis(u64::from(self.focus_settle_ms.load(Ordering::Relaxed)))
    }

    /// Applies `window.focus_settle_ms`, at the start or as it changes.
    pub(crate) fn set_focus_settle_ms(&self, focus_settle_ms: u32) {
        self.focus_settle_ms
            .store(focus_settle_ms, Ordering::Relaxed);
    }

    /// Keeps `window.allow_*`: whether they changed.
    fn set_rights(&self, rights: WindowRights) -> bool {
        *self.rights.swap(Arc::new(rights)) != rights
    }

    /// `window.allow_*`, as last applied.
    pub(crate) fn rights(&self) -> WindowRights {
        **self.rights.load()
    }
}

/// What the person may do of a window over no other (`window.allow_*`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct WindowRights {
    /// Close it.
    pub(crate) close: bool,
    /// Maximise it.
    pub(crate) maximize: bool,
    /// Minimise it.
    pub(crate) minimize: bool,
    /// Resize it.
    pub(crate) resize: bool,
}

impl Default for WindowRights {
    fn default() -> Self {
        Self::ALL
    }
}

impl WindowRights {
    /// Fixed (structure): what a window opens with, before the settings are written over it.
    pub(crate) const ALL: Self = Self {
        close: true,
        maximize: true,
        minimize: true,
        resize: true,
    };
}

/// The sizes of the state of one life.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Sizes {
    /// `window.max`.
    pub(crate) windows: NonZeroUsize,
    /// `window.request_capacity`.
    pub(crate) requests: NonZeroUsize,
    /// `window.display.max`.
    pub(crate) displays: NonZeroUsize,
    /// `window.title_max_bytes`.
    pub(crate) title_bytes: NonZeroUsize,
}

impl PumpShared {
    /// The state of one life, of `sizes`, on the link of the loop `link`.
    pub(crate) fn new(sizes: Sizes, link: Arc<LoopLink>) -> Self {
        // What the settings say until a module applies them: a loop is also run without one.
        let base = crate::settings::WindowBaseSettings::default();
        Self {
            board: WindowBoard::new(sizes.windows, sizes.title_bytes),
            displays: DisplayBoard::new(sizes.displays),
            requests: BoundedQueue::new(sizes.requests),
            link,
            wake_posted: AtomicBool::new(false),
            close_all: AtomicBool::new(false),
            close_stops: AtomicBool::new(true),
            size_permille: AtomicU32::new(0),
            pixels_per_line: AtomicU32::new(1.0_f32.to_bits()),
            line_values: LineValues {
                rights: ArcSwap::from_pointee(base.rights()),
                menus_follow_desktop: AtomicBool::new(base.menus_follow_desktop),
                focus_settle_ms: AtomicU32::new(base.focus_settle_ms),
                ..LineValues::default()
            },
            counts: PumpCounts::default(),
        }
    }

    /// Wakes the loop, once per batch: the first request after a turn wakes it, the others find
    /// the wake posted. Before the loop runs, the request waits in its queue, which the loop reads
    /// as it starts. Sequentially consistent with the lowering of the loop, so that a request
    /// pushed while the loop reads its queue is never left without a wake.
    pub(crate) fn wake(&self) {
        if !self.wake_posted.swap(true, Ordering::SeqCst) {
            self.link.wake();
        }
    }

    /// Applies `window.allow_*`, at the start or as they change. The loop, which may rest, is woken by a
    /// change: it gives them to the system at its next turn.
    pub(crate) fn apply_rights(&self, rights: WindowRights) {
        if self.line_values.set_rights(rights) {
            self.wake();
        }
    }

    /// Applies `window.close_policy` and `window.initial_size_permille`, as the module last read
    /// them: by the loop as it is made, by the module when the settings change.
    pub(crate) fn apply_base(&self, close_policy: ClosePolicy, initial_size_permille: u16) {
        self.close_stops
            .store(close_policy == ClosePolicy::Stop, Ordering::Relaxed);
        self.size_permille
            .store(u32::from(initial_size_permille), Ordering::Relaxed);
    }

    /// Applies `window.scroll.pixels_per_line`, as the module last read it: by the loop as it is
    /// made, by the module when the setting changes.
    pub(crate) fn set_pixels_per_line(&self, pixels_per_line: f32) {
        self.pixels_per_line
            .store(pixels_per_line.to_bits(), Ordering::Relaxed);
    }

    /// `window.scroll.pixels_per_line`.
    pub(crate) fn pixels_per_line(&self) -> f32 {
        f32::from_bits(self.pixels_per_line.load(Ordering::Relaxed))
    }

    /// Asks the loop to end this life, from any thread, never waiting: the module stops; its
    /// windows close and its ring goes back to the module `input` at the next turn of the loop.
    pub(crate) fn ask_close_all(&self) {
        self.close_all.store(true, Ordering::SeqCst);
        self.wake_posted.store(true, Ordering::SeqCst);
        self.link.wake();
    }

    /// Whether the loop serves: `window.loop_failed` once it left on a fault.
    pub(crate) fn serving(&self) -> Result<(), WindowError> {
        if self.link.failed.load(Ordering::Acquire) {
            return Err(loop_failed());
        }
        Ok(())
    }

    /// Whether a window can be asked: the loop serves, and its last read of the displays did not
    /// find none (`window.loop_failed`, then `window.no_display`).
    pub(crate) fn takes_windows(&self) -> Result<(), WindowError> {
        self.serving()?;
        if self.link.displays_seen() == DisplaysSeen::None {
            return Err(no_display());
        }
        Ok(())
    }

    /// Pushes `request`, a creation or a change of the window `id`, noted waiting until the loop
    /// applies it.
    fn post_for(&self, id: WindowId, request: Request) -> Result<(), WindowError> {
        self.board.note_pending(id);
        let posted = self.post(request);
        if posted.is_err() {
            self.board.done_pending(id);
        }
        posted
    }

    /// Pushes `request` and wakes the loop.
    pub(crate) fn post(&self, request: Request) -> Result<(), WindowError> {
        self.serving()?;
        if self.requests.push(request).is_err() {
            self.counts.busy.fetch_add(1, Ordering::Relaxed);
            return Err(busy());
        }
        self.wake();
        Ok(())
    }
}

/// The refusal of a full queue of requests, or of a read that crossed the writes of the loop.
pub(crate) fn busy() -> WindowError {
    let mut error = WindowError::new(
        codes::BUSY,
        t3dd_base::message!("the loop of the windows is busy: its queue is full, or it was writing what was read";
        hint = t3dd_base::joined_text!(
            "retry after the next turn of the loop, or raise ",
            WindowBaseSettings::REQUEST_CAPACITY_NAME
        )),
    );
    error.0.retryable = true;
    error
}

/// The refusal of a handle of a window destroyed.
pub(crate) fn stale() -> WindowError {
    WindowError::new(
        codes::STALE_HANDLE,
        t3dd_base::message!("this window no longer exists; window.list says which exist";
            hint_command = "window.list"),
    )
}

/// The refusal of a full table.
pub(crate) fn table_full() -> WindowError {
    WindowError::new(
        codes::TABLE_FULL,
        t3dd_base::message!("every slot of the table of the windows is taken";
        hint = t3dd_base::joined_text!(
            "destroy a window, or raise ",
            WindowBaseSettings::MAX_NAME,
            ", taken when the module starts again"
        )),
    )
}

/// The refusal of a window asked in a session without a display.
pub(crate) fn no_display() -> WindowError {
    WindowError::new(
        codes::NO_DISPLAY,
        t3dd_base::message!("no display is connected: no window can be made";
            hint = "connect a display; window.display.reread reads them again"),
    )
}

/// The refusal of a display no display of the list has.
pub(crate) fn unknown_display() -> WindowError {
    WindowError::new(
        codes::UNKNOWN_DISPLAY,
        t3dd_base::message!("no display has this key; window.display.list says which exist";
            hint_command = "window.display.list"),
    )
}

/// The refusal of a menu or a tooltip where the system floats none.
pub(crate) fn child_unavailable() -> WindowError {
    WindowError::new(
        codes::CHILD_UNAVAILABLE,
        t3dd_base::message!("this system puts no menu nor tooltip over a window where it is asked";
            hint = "draw it inside the window"),
    )
}

/// The refusal of a child whose parent closed before it was made.
pub(crate) fn parent_gone() -> WindowError {
    WindowError::new(
        codes::STALE_HANDLE,
        t3dd_base::message!("the window it was to be over no longer exists";
            hint_command = "window.list"),
    )
}

/// The refusal of a window asked as the module stops.
pub(crate) fn life_ended() -> WindowError {
    WindowError::new(
        codes::LOOP_FAILED,
        t3dd_base::message!("the windows of the engine were closing: none is made any more";
            hint = "ask it again once the engine runs"),
    )
}

/// The refusal of a frame of the system given to a window whose header is the interface's.
pub(crate) fn header_conflict() -> WindowError {
    WindowError::new(
        codes::HEADER_CONFLICT,
        t3dd_base::message!("a window whose header is own has no frame drawn by the system";
            hint = "give header own without decorations, or header system"),
    )
}

/// The refusal of a loop that left on a fault.
pub(crate) fn loop_failed() -> WindowError {
    WindowError::new(
        codes::LOOP_FAILED,
        t3dd_base::message!("the loop of the windows left on a fault: no window can be made or changed until the engine starts again";
            hint = "read the journal of the engine, then start it again"),
    )
}

/// What a client reads of one window.
#[derive(Clone, PartialEq, Debug)]
pub struct WindowView {
    /// The window.
    pub id: WindowId,
    /// Asked and not yet created, open, or closing.
    pub created: bool,
    /// Its title.
    pub title: String,
    /// The size of its inner area, in pixels.
    pub size_px: [u32; PAIR_PARTS],
    /// The position of its outer frame, in pixels.
    pub position_px: [i32; PAIR_PARTS],
    /// Its scale.
    pub scale: f64,
    /// Whether it has the focus.
    pub focused: bool,
    /// Whether it is hidden from sight: the system says it, or it is minimised, or not shown.
    pub occluded: bool,
    /// Whether it is minimised.
    pub minimized: bool,
    /// Whether it is maximised.
    pub maximized: bool,
    /// Whether it is shown.
    pub visible: bool,
    /// The cursor over it.
    pub cursor: CursorMode,
    /// The shape of the cursor over it.
    pub cursor_icon: CursorIcon,
    /// The display the system gives it, when the list holds it.
    pub on_display: Option<DisplayKey>,
    /// Whether the method of input is open for it.
    pub ime: bool,
    /// The least size of its inner area a person can give it, in pixels.
    pub least_size_px: Option<[u32; PAIR_PARTS]>,
    /// The area of the text a method of input composes in it, its corner from the one of its inner area
    /// and its size, in pixels: beside which the list of the choices opens.
    pub composition_area: Option<([i32; PAIR_PARTS], [u32; PAIR_PARTS])>,
    /// Whether its document is marked as not saved.
    pub document_edited: bool,
    /// How it takes the screen, and the display it names.
    pub mode: WindowMode,
    /// Whether the system draws its frame.
    pub decorations: bool,
    /// Who draws its header.
    pub header: WindowHeader,
    /// The holders of its native window: the main thread, its surface, and a box of files of Linux; read
    /// as its surface changes.
    pub holders: u32,
    /// The state of its surface.
    pub surface: SurfaceState,
    /// Whether its program draws in it by a surface of its own (`WindowPlacement::own_surface`).
    pub own_surface: bool,
    /// Whether the program that asked it alone closes it (`WindowPlacement::own_close`).
    pub own_close: bool,
    /// Whether its creation, or a change asked of it, still waits for the loop.
    pub waiting: bool,
}

/// What a thread other than the main thread holds of the windows: `Send + Sync`, never calls the
/// window system itself.
#[derive(Clone)]
pub struct WindowClient {
    pub(crate) shared: Arc<PumpShared>,
}

impl core::fmt::Debug for WindowClient {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WindowClient").finish_non_exhaustive()
    }
}

impl WindowClient {
    /// How long after a window is shown its sight is asked again of the system
    /// (`window.sight_settle_ms`), for a loop that holds windows of its own ([`crate::SettlingSight`]).
    pub fn sight_settle(&self) -> NanoDuration {
        self.shared.line_values.sight_settle()
    }

    /// How long the windows of the engine stay without the focus before those over them go down
    /// (`window.focus_settle_ms`).
    pub(crate) fn focus_settle(&self) -> NanoDuration {
        self.shared.line_values.focus_settle()
    }

    /// What the project lets the person do of a window over no other (`window.allow_*`).
    pub(crate) fn rights(&self) -> WindowRights {
        self.shared.line_values.rights()
    }

    /// Whether the menus and the tooltips over a window left on another virtual desktop are hidden with
    /// it (`window.menus_follow_desktop`).
    pub(crate) fn menus_follow_desktop(&self) -> bool {
        self.shared
            .line_values
            .menus_follow_desktop
            .load(Ordering::Relaxed)
    }

    /// Asks a window: its slot reserved now, the window created by the main thread at its next
    /// turn. A window the system refuses then frees its slot, its handle stale: a read of it says why
    /// (`window`), and the event `window.create_refused` says it at once.
    ///
    /// # Errors
    ///
    /// `window.table_full`; `window.no_display` (the last read of the displays found none);
    /// `window.child_unavailable`; `window.stale_handle` (its parent is gone); `window.busy`
    /// (`retryable`); `window.loop_failed`.
    pub fn request_create(&self, spec: &WindowSpec) -> Result<WindowId, WindowError> {
        self.shared.takes_windows()?;
        self.shared.link.takes_header(spec.header)?;
        if let Some(child) = spec.placement.child {
            self.live(child.parent)?;
            if child.role.floats() && !self.floats_children() {
                return Err(child_unavailable());
            }
        }
        let id = self.shared.board.claim().ok_or_else(table_full)?;
        self.shared.board.ask_flags(id, spec);
        let request = Request::Create {
            id,
            spec: spec.clone(),
        };
        if let Err(refused) = self.shared.post_for(id, request) {
            self.shared.board.unclaim(id);
            return Err(refused);
        }
        Ok(id)
    }

    /// Whether the system puts a menu or a tooltip over a window, where it is asked
    /// (`WindowBackend::floats_children`): known once the loop runs, taken as so before. A menu asked
    /// before is refused by the loop then: its handle is stale, and the line told `closed`.
    pub fn floats_children(&self) -> bool {
        !self.shared.link.no_floating.load(Ordering::Acquire)
    }

    /// Hands every event of the windows, from now on, to the line `maker` makes on the main thread at
    /// the next batch of requests; the windows open are told to it first (`EventLine::opened`). One
    /// line at a time: a newer one replaces the one before, which is dropped on the main thread.
    ///
    /// # Errors
    ///
    /// `window.loop_failed`.
    pub fn serve_events(&self, maker: EventLineMaker) -> Result<(), WindowError> {
        self.shared.serving()?;
        let link = &self.shared.link;
        link.hand(&link.event_makers, maker);
        self.shared.wake();
        Ok(())
    }

    /// Registers `line` with the loop: called on the main thread from the next batch of requests
    /// on, until it says it ended. Off the image. As the loop takes it, the line is first told the
    /// state of the windows open, as a line there from the start: `Created` for each, then
    /// `SurfaceRevoked` for one whose surface the system holds back; a window « closing » is not
    /// told. A window created between this call and that batch may so be told `Created` twice,
    /// which changes nothing for a line that knows it.
    ///
    /// # Errors
    ///
    /// `window.loop_failed`; `window.busy` (`retryable`) when two lines wait already.
    pub fn register_line(&self, line: Box<dyn SurfaceLine>) -> Result<(), WindowError> {
        self.shared.serving()?;
        let link = &self.shared.link;
        if link.lines.push(line).is_err() {
            return Err(busy());
        }
        link.drop_if_gone(&link.lines);
        self.shared.wake();
        Ok(())
    }

    /// Serves the headers drawn by the interface from now on, by the line `maker` makes on the main
    /// thread at the next batch of requests; the windows open whose header is ours are told to it
    /// first (`HeaderMoment::Opened`). One line at a time: a newer maker replaces one not taken yet,
    /// and the line of an earlier life is served once more, then let go.
    ///
    /// # Errors
    ///
    /// `window.loop_failed`.
    pub fn serve_headers(&self, maker: HeaderLineMaker) -> Result<(), WindowError> {
        self.shared.serving()?;
        let link = &self.shared.link;
        link.hand(&link.header_makers, maker);
        self.note_headers(HeaderService::Served);
        self.shared.wake();
        Ok(())
    }

    /// Says that no line serves the headers drawn by the interface on this system: a window that
    /// asks one is refused by its name (`window.header_unavailable`).
    pub fn headers_unavailable(&self) {
        self.note_headers(HeaderService::Unavailable);
    }

    /// Says that nothing serves the headers drawn by the interface any more: the module that did
    /// stops.
    pub fn headers_absent(&self) {
        self.note_headers(HeaderService::Absent);
    }

    /// Writes whether the headers are served.
    fn note_headers(&self, service: HeaderService) {
        self.shared
            .link
            .header_service
            .store(service.byte(), Ordering::Release);
    }

    /// The slots of the table of the windows (`window.max`): the place of a window in it is the
    /// index of its handle.
    pub fn slots(&self) -> usize {
        self.shared.board.len()
    }

    /// Wakes the loop, which serves its lines at its next batch: a surface lent or given up waits
    /// for it. Once per batch; never waits, never allocates.
    pub fn wake_loop(&self) {
        self.shared.wake();
    }

    /// Asks changes of a window, in one request: every one applied at the same turn, in order.
    ///
    /// # Errors
    ///
    /// `window.stale_handle`; `window.busy` (`retryable`); `window.loop_failed`.
    pub fn request_changes(
        &self,
        id: WindowId,
        changes: &[WindowChange],
    ) -> Result<(), WindowError> {
        self.live(id)?;
        self.shared.post_for(
            id,
            Request::Change {
                id,
                changes: changes.into(),
            },
        )
    }

    /// Raises the hidden child `id` as `raise` says, at the next turn of the loop. Allocates nothing.
    ///
    /// # Errors
    ///
    /// `window.stale_handle`; `window.busy` (`retryable`); `window.loop_failed`.
    pub fn request_raise(&self, id: WindowId, raise: WindowRaise) -> Result<(), WindowError> {
        self.live(id)?;
        self.shared.post_for(id, Request::Raise { id, raise })
    }

    /// Asks the destruction of a window: its surface first, then the window, on the main thread.
    ///
    /// # Errors
    ///
    /// `window.stale_handle`; `window.busy` (`retryable`); `window.loop_failed`.
    pub fn request_destroy(&self, id: WindowId) -> Result<(), WindowError> {
        self.live(id)?;
        self.shared.post(Request::Destroy { id })
    }

    /// Asks the main thread to read the displays again.
    ///
    /// # Errors
    ///
    /// `window.busy` (`retryable`); `window.loop_failed`.
    pub fn request_display_reread(&self) -> Result<(), WindowError> {
        self.shared.post(Request::RereadDisplays)
    }

    /// Asks a turn of the loop for the window `id` at `at`: the request of a test, in place of the
    /// hook of the main thread (16.17 (n) (3)).
    ///
    /// # Errors
    ///
    /// `window.stale_handle`; `window.busy` (`retryable`).
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    pub fn ask_turn_for_tests(
        &self,
        id: WindowId,
        at: t3dd_base::Nanos,
    ) -> Result<(), WindowError> {
        self.live(id)?;
        self.shared.post(Request::AskTurn { id, at })
    }

    /// The displays, read under a sequence number, without a lock.
    pub fn displays(&self) -> DisplayListView<'_> {
        self.shared.displays.view()
    }

    /// One window, read without a lock.
    ///
    /// # Errors
    ///
    /// `window.stale_handle`; `window.busy` (`retryable`): the read crossed the writes of the
    /// loop `window.display.read_retries` times.
    pub fn window(&self, id: WindowId) -> Result<WindowView, WindowError> {
        match self
            .shared
            .board
            .view(id, self.shared.displays.read_retries())
        {
            BoardRead::Read(view) => Ok(view),
            BoardRead::Stale => Err(self.gone(id)),
            BoardRead::Busy => Err(busy()),
        }
    }

    /// The display the system gives the window `id`, read without a lock and without its title:
    /// nothing allocated. `None` when it is on no display of the list.
    ///
    /// # Errors
    ///
    /// `window.stale_handle`; `window.busy` (`retryable`): the read crossed the writes of the
    /// loop `window.display.read_retries` times.
    pub fn window_display(&self, id: WindowId) -> Result<Option<DisplayKey>, WindowError> {
        match self
            .shared
            .board
            .display_of(id, self.shared.displays.read_retries())
        {
            BoardRead::Read(display) => Ok(display),
            BoardRead::Stale => Err(self.gone(id)),
            BoardRead::Busy => Err(busy()),
        }
    }

    /// Every window of the table that could be read, in the order of the slots: written into
    /// `out`, which is cleared first. Returns the windows left out because the loop was writing
    /// them as they were read (`window.busy`, `window.display.read_retries` reads each): each was
    /// asked or open as its slot was last looked at, a window that goes never counted; a reader
    /// that must see every window reads again later (the loop's write is short and never waits).
    #[must_use = "a window the loop was writing is left out of the list: the count says so"]
    pub fn windows(&self, out: &mut Vec<WindowView>) -> usize {
        self.read_windows(0, usize::MAX, out, false).1
    }

    /// The windows asked or open from the slot `from`, at most `most` of them, into `out`: when
    /// `most` stopped the reading, the next slot that held a window, its state only read (the
    /// window may be gone when that slot is read, and a next page be empty); when a window could
    /// not be read because the loop was writing it (`window.busy`), the page ends before it and
    /// its slot is the next, so that a window is never left out of the pages; none when no slot
    /// is left to read.
    pub fn windows_from(
        &self,
        from: usize,
        most: usize,
        out: &mut Vec<WindowView>,
    ) -> Option<usize> {
        self.read_windows(from, most, out, true).0
    }

    /// The windows asked or open from the slot `from`, at most `most` of them, into `out`,
    /// cleared first: the slot to go on from, when `most`, or a window the loop was writing and
    /// `stop_at_busy`, stopped the reading; and the windows skipped because the loop was writing
    /// them (none when `stop_at_busy`).
    fn read_windows(
        &self,
        from: usize,
        most: usize,
        out: &mut Vec<WindowView>,
        stop_at_busy: bool,
    ) -> (Option<usize>, usize) {
        out.clear();
        let tries = self.shared.displays.read_retries();
        let mut skipped = 0;
        for slot in from..self.shared.board.len() {
            // Full: the next slot that holds a window is where to go on, its state only read.
            if out.len() == most {
                if self.shared.board.holds_window(slot) {
                    return (Some(slot), skipped);
                }
                continue;
            }
            match self.shared.board.view_slot(slot, tries) {
                BoardRead::Read(view) => out.push(view),
                // Read again from here by the next page.
                BoardRead::Busy if stop_at_busy => return (Some(slot), skipped),
                BoardRead::Busy => skipped += 1,
                BoardRead::Stale => {}
            }
        }
        (None, skipped)
    }

    /// Leaves the slot of `id` as if the loop were in the middle of writing it, or ends that
    /// write when one is left so: for the tests of a reader that crosses it.
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    pub fn hold_window_write_for_tests(&self, id: WindowId) {
        self.shared.board.hold_write_for_tests(id);
    }

    /// Whether the loop serves (`window.loop_failed` first, whatever `id`), then whether `id`
    /// names a window asked or open.
    fn live(&self, id: WindowId) -> Result<(), WindowError> {
        self.shared.serving()?;
        match self.shared.board.state_of(id) {
            Some(SlotState::Asked | SlotState::Open) => Ok(()),
            _ => Err(self.gone(id)),
        }
    }

    /// The refusal of the handle `id` of no window: why it was never made, when it was not.
    fn gone(&self, id: WindowId) -> WindowError {
        let Some(refused) = self.shared.board.creation_refused(id) else {
            return stale();
        };
        WindowError::new(
            codes::STALE_HANDLE,
            // Made now, not encoded: the reason of the system is said whole.
            t3dd_base::ErrorMessage::built(
                &NOT_CREATED,
                format!(
                    "this window was not created ({}): {}",
                    refused.code.as_str(),
                    refused.message
                ),
                vec![
                    ("code", BuiltDetail::Text(refused.code.as_str().to_owned())),
                    ("why", BuiltDetail::Text(refused.message.clone())),
                ],
            ),
        )
    }
}

/// The refusal of the handle of a window that was never made.
static NOT_CREATED: t3dd_base::MessageTemplate = t3dd_base::MessageTemplate::checked(
    "this window was not created ({code}): {why}",
    &["code", "why"],
    Some("correct what the reason says, then ask it again"),
    None,
);

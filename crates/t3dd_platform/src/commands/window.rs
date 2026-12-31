//! What the commands `window.*` of the windows read and ask: the state of the module, a resource
//! of the world of the main track that its installation places and its stop takes out. It holds
//! the client of the loop: every read takes the table without a lock, every change is a request
//! the main thread applies at its next turn.

use core::sync::atomic::Ordering;

use t3dd_base::BuiltDetail;
use t3dd_command::CommandError;
use t3dd_ecs::{Resource, ResourceSet};
use t3dd_math::PAIR_PARTS;
use t3dd_reflect::Reflect;

use crate::backend::WindowError;
use crate::client::{
    AttentionKind, WindowChange, WindowClient, WindowId, WindowMode, WindowPlace, WindowPlacement,
    WindowSpec, WindowView, header_conflict, unknown_display,
};
use crate::cursor::{CursorIcon, CursorMode};
use crate::display::DisplayKey;
use crate::header::WindowHeader;
use crate::settings::{TITLE_MAX_BYTES_MOST, WindowBaseSettings, WindowModeKind};
use crate::window::ChangeRefused;

/// The name of the state of the module, as its installation registers it: its stable name.
pub(crate) const STATE_RESOURCE: &str = <WindowState as Resource>::DECL.desc.stable_name;

/// The state of the module that its commands read and ask through. Changed only by the module,
/// at node S3, when one of its settings changes.
#[derive(Reflect, Resource)]
#[reflect(name = "window.state")]
pub(crate) struct WindowState {
    #[reflect(skip)]
    pub(crate) client: WindowClient,
    /// `window.initial_mode`.
    #[reflect(skip)]
    pub(crate) initial_mode: WindowModeKind,
    /// `window.ime_default`.
    pub(crate) ime_default: bool,
    /// `window.decorations_default`.
    pub(crate) decorations_default: bool,
    /// `window.request_capacity`.
    pub(crate) request_capacity: u32,
    /// `window.title_max_bytes`, as the table of this life was reserved with.
    pub(crate) title_max_bytes: u32,
}

impl core::fmt::Debug for WindowState {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WindowState")
            .field("ime_default", &self.ime_default)
            .finish_non_exhaustive()
    }
}

/// The resources of the module `window`, for the registry of the types of its world: its state.
pub(crate) static WINDOW_RESOURCES: ResourceSet = ResourceSet {
    module: crate::MODULE_NAME.0,
    resources: &[WindowState::DECL],
    events: &[],
};

/// Read from `t3dd_base::RAW_HANDLE_TEXT_BYTES`: the longest identifier of a window given in an
/// argument, the text of its handle, `<slot>v<generation>`; narrowed exactly, at compile time.
pub(crate) const ID_ARG_MAX_BYTES: u32 =
    t3dd_base::exact_u32_of_usize(t3dd_base::RAW_HANDLE_TEXT_BYTES);

/// Fixed (format): what `window.status` says of a class of the main thread nothing reads back.
const CLASS_NOT_READABLE: &str = "not_readable";

/// The refusal of a command, from a refusal of the client.
pub(crate) fn refused(error: WindowError) -> CommandError {
    CommandError(error.0)
}

/// The refusal of the destruction, by a command, of a window its program alone closes.
fn program_closes() -> CommandError {
    CommandError::new(
        crate::codes::PROGRAM_CLOSES,
        t3dd_base::message!("the program that opened this window alone closes it";
            hint = "a menu or a tooltip closes with the window under it; the main window of a program, by the command that closes that program"),
    )
}

/// The refusal of an argument the commands read themselves.
pub(crate) fn bad_argument(what: &'static str) -> CommandError {
    CommandError::new(
        t3dd_command::codes::INVALID_ARGUMENTS,
        t3dd_base::message!(
            "the argument {what} is not what the command takes",
            what = what
        ),
    )
}

/// The refusal of an argument the commands read themselves, which says what it `needs`.
fn wrong_argument(what: &'static str, needs: &'static str) -> CommandError {
    static WRONG: t3dd_base::MessageTemplate = t3dd_base::MessageTemplate::checked(
        "the argument {what} is not what the command takes: {needs}",
        &["what", "needs"],
        None,
        None,
    );
    CommandError::new(
        t3dd_command::codes::INVALID_ARGUMENTS,
        // Made now, not encoded: what it needs is said whole.
        t3dd_base::ErrorMessage::built(
            &WRONG,
            format!("the argument {what} is not what the command takes: {needs}"),
            vec![
                ("what", BuiltDetail::Text(what.to_owned())),
                ("needs", BuiltDetail::Text(needs.to_owned())),
            ],
        ),
    )
}

/// The window of an identifier, as `window.list` writes it: an identifier that does not read as
/// one is a bad argument, not a window gone.
pub(crate) fn window_of(text: &str) -> Result<WindowId, CommandError> {
    WindowId::parse(text).map_err(|_| bad_argument("id"))
}

/// The text of the identifier of a window.
pub(crate) fn id_text(id: WindowId) -> String {
    let mut out = [0; t3dd_base::RAW_HANDLE_TEXT_BYTES];
    let length = id.write_text(&mut out);
    String::from_utf8_lossy(&out[..length]).into_owned()
}

/// One window, as `window.list`, `window.get` and `window.destroy` say it: all that
/// `window.create` takes to make an equal one.
#[t3dd_command::command_result]
#[reflect(name = "window.entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct WindowEntry {
    /// Its identifier, as the commands take it.
    #[reflect(trusted)]
    pub id: String,
    /// `asked` until the main thread created it, then `open`.
    #[reflect(trusted)]
    pub state: String,
    /// Its title.
    #[reflect(untrusted)]
    pub title: String,
    /// The size of its inner area, in pixels.
    pub size_px: Vec<u32>,
    /// The position of its outer frame, in pixels.
    pub position_px: Vec<i32>,
    /// Its scale.
    pub scale: f64,
    /// `windowed`, `borderless` or `exclusive`.
    #[reflect(trusted)]
    pub mode: String,
    /// The display its mode names, as `window.display.list` writes it; absent when it names none.
    pub display: Option<u64>,
    /// The display the system gives the window, as `window.display.list` writes it; absent when
    /// none of the list holds it.
    pub on_display: Option<u64>,
    /// Whether the system draws its frame.
    pub decorations: bool,
    /// Who draws its header: `system`, or `own` for the interface.
    #[reflect(trusted)]
    pub header: String,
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
    /// The cursor over it: `visible`, `hidden`, `confined` or `locked`.
    #[reflect(trusted)]
    pub cursor: String,
    /// The shape of the cursor over it, as `window.set` takes it (`default`, `pointer`, `text`…).
    #[reflect(trusted)]
    pub cursor_icon: String,
    /// Whether the method of input is open for it.
    pub ime: bool,
    /// The least size of its inner area a person can give it, in pixels; absent for no limit.
    pub least_size_px: Option<Vec<u32>>,
    /// The area of the text a method of input composes in it: x and y from the corner of its inner
    /// area, width, height, in pixels; absent until one is given.
    pub composition_area: Option<Vec<i64>>,
    /// Whether its document is marked as not saved. macOS alone shows it, in the button that closes
    /// the window.
    pub document_edited: bool,
    /// The holders of its native window.
    pub holders: u32,
    /// The state of its surface: `none`, `creating`, `presenting`, `releasing` or `revoked`.
    #[reflect(trusted)]
    pub surface: String,
    /// The area of the window nothing covers (a notch, rounded corners, the edges of a
    /// television), as insets left, top, right, bottom, in pixels; absent until a path of the
    /// system reads it.
    pub safe_area_px: Option<Vec<u32>>,
    /// Why the safe area is absent.
    #[reflect(trusted)]
    pub safe_area_absent: Option<String>,
    /// Whether its program draws in it by a surface of its own: the engine presents nothing there.
    pub own_surface: bool,
    /// Whether its program alone closes it, as a menu or a tooltip: `window.destroy` is refused for
    /// it.
    pub own_close: bool,
    /// Whether its creation, or a change asked of it, still waits for the main thread. False: what
    /// `window.set` asked before this read is done, or is among `refused`.
    pub waiting: bool,
    /// The changes last refused, each with its reason; one leaves the list once it is taken.
    pub refused: Vec<RefusedChange>,
}

/// A change `window.set` asked that was not done, by the system or by the program that holds the
/// window.
#[t3dd_command::command_result]
#[reflect(name = "window.refused_change", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct RefusedChange {
    /// The change, by the name of its argument of `window.set`.
    #[reflect(trusted)]
    pub change: String,
    /// The code of the refusal, `window.system_refused` for one.
    #[reflect(trusted)]
    pub code: String,
    /// Why, in words.
    #[reflect(untrusted)]
    pub message: String,
}

/// Fixed (format): why the safe area of a window is absent, until the native path of the systems
/// that have one reads it.
pub(crate) const SAFE_AREA_UNREAD: &str = "no path of this system reads the safe area yet";

impl WindowEntry {
    /// The entry of `view`, its title moved in, with the changes `refused` to its window.
    pub(crate) fn of(view: WindowView, refused: &[ChangeRefused]) -> Self {
        Self {
            id: id_text(view.id),
            state: if view.created { "open" } else { "asked" }.to_owned(),
            title: view.title,
            size_px: view.size_px.to_vec(),
            position_px: view.position_px.to_vec(),
            scale: view.scale,
            mode: view.mode.name().to_owned(),
            display: view.mode.display().map(|key| key.0),
            decorations: view.decorations,
            header: view.header.name().to_owned(),
            focused: view.focused,
            occluded: view.occluded,
            minimized: view.minimized,
            maximized: view.maximized,
            visible: view.visible,
            cursor: view.cursor.name().to_owned(),
            cursor_icon: view.cursor_icon.name().to_owned(),
            ime: view.ime,
            least_size_px: view.least_size_px.map(|size| size.to_vec()),
            composition_area: view.composition_area.map(area_words),
            document_edited: view.document_edited,
            holders: view.holders,
            surface: view.surface.name().to_owned(),
            on_display: view.on_display.map(|key| key.0),
            safe_area_px: None,
            safe_area_absent: Some(SAFE_AREA_UNREAD.to_owned()),
            own_surface: view.own_surface,
            own_close: view.own_close,
            waiting: view.waiting,
            refused: refused
                .iter()
                .map(|refused| RefusedChange {
                    change: refused.change.to_owned(),
                    code: refused.code.as_str().to_owned(),
                    message: refused.message.clone(),
                })
                .collect(),
        }
    }
}

/// An area as the commands write it: its corner, then its size.
fn area_words((corner, size): ([i32; PAIR_PARTS], [u32; PAIR_PARTS])) -> Vec<i64> {
    let corner = corner.map(i64::from);
    corner.into_iter().chain(size.map(i64::from)).collect()
}

/// What `window.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "window.list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct WindowList {
    /// The windows, in the order of their slots.
    pub windows: Vec<WindowEntry>,
    /// The slot to read from next (`cursor`): when `limit` stopped the list, or when the page
    /// stopped before a window the loop was writing as it was read; a page empty whose
    /// `next_cursor` equals the `cursor` asked means "retry after the next turn of the loop".
    /// Absent at the end of the list.
    pub next_cursor: Option<u32>,
}

/// What `window.status` answers.
#[t3dd_command::command_result]
#[reflect(name = "window.status_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct WindowStatus {
    /// The windows asked or open.
    pub windows: u32,
    /// The slots of the table.
    pub slots: u32,
    /// The displays read.
    pub displays: u32,
    /// The displays the system gave past `window.display.max` at the last read: counted, not
    /// listed.
    pub displays_past_capacity: u32,
    /// How the displays are read again: `notice` (the system tells a change) or `events` (when a
    /// window leaves its display, changes its scale or shows again, and at a request).
    #[reflect(trusted)]
    pub display_watch: String,
    /// The reads of the displays the loop made.
    pub display_reads: u64,
    /// The changes of the displays the loop published.
    pub display_changes: u64,
    /// The free places of the queue of the requests.
    pub free_requests: u32,
    /// The requests refused for a full queue.
    pub busy: u64,
    /// The windows the system refused to create.
    pub refused: u64,
    /// The keys the system wrote itself when the focus changed, not written.
    pub synthetic_keys: u64,
    /// The batches of requests the loop applied.
    pub request_turns: u64,
    /// The reads of the displays that gave the previous list (`window.display_read_stale`).
    pub display_read_stale: u64,
    /// Whether the loop left on a fault: no window is made or changed until the engine starts
    /// again.
    pub loop_failed: bool,
    /// The class the loop posed on the main thread (`window.pump_class`); empty until it
    /// attached it.
    #[reflect(trusted)]
    pub main_thread_class: String,
    /// The class of the main thread read back from the system; `not_readable` where nothing
    /// reads it.
    #[reflect(trusted)]
    pub main_thread_class_read: String,
    /// Whether the last read of the displays found none: no window can be made.
    pub no_display: bool,
}

/// What `window.create` answers.
#[t3dd_command::command_result]
#[reflect(name = "window.create_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct WindowCreated {
    /// The window, created by the main thread at its next turn.
    #[reflect(trusted)]
    pub id: String,
}

/// What `window.set` answers.
#[t3dd_command::command_result]
#[reflect(name = "window.set_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct WindowSetResult {
    /// The changes asked, in one request the main thread serves at its next turn; `window.get`
    /// says what was done, and what was `refused` with its reason, once `waiting` is false.
    pub asked: u32,
    /// The values asked, field by field, not done yet: the system may adjust one (the size it
    /// gives) or refuse it.
    pub asked_values: SetValues,
    /// The values of the same fields before the call.
    pub before: SetValues,
}

/// The values of the fields `window.set` takes that hold a value: absent for a field not posed.
#[t3dd_command::command_result]
#[reflect(name = "window.set_values", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SetValues {
    /// Its title.
    #[reflect(untrusted)]
    pub title: Option<String>,
    /// The size of its inner area, in pixels.
    pub size_px: Option<Vec<u32>>,
    /// The position of its outer frame, in pixels.
    pub position_px: Option<Vec<i32>>,
    /// What its place is counted from; of before, `on_display`, or `desktop` for one on no display.
    #[reflect(trusted)]
    pub place: Option<String>,
    /// Its corner from there, in pixels.
    pub place_px: Option<Vec<i32>>,
    /// The display it is counted from.
    pub place_display: Option<u64>,
    /// The least size of its inner area, in pixels; two zeros for no limit.
    pub least_size_px: Option<Vec<u32>>,
    /// The area of the text a method of input composes; absent of before when none was given.
    pub composition_area: Option<Vec<i64>>,
    /// Whether its document is marked as not saved.
    pub document_edited: Option<bool>,
    /// `windowed`, `borderless` or `exclusive`.
    #[reflect(trusted)]
    pub mode: Option<String>,
    /// The display its mode names.
    pub display: Option<u64>,
    /// The cursor over it.
    #[reflect(trusted)]
    pub cursor: Option<String>,
    /// The shape of the cursor over it.
    #[reflect(trusted)]
    pub cursor_icon: Option<String>,
    /// Whether the method of input is open.
    pub ime: Option<bool>,
    /// Whether the system draws its frame.
    pub decorations: Option<bool>,
    /// Whether it is shown.
    pub visible: Option<bool>,
    /// Whether it is minimised.
    pub minimized: Option<bool>,
    /// Whether it is maximised.
    pub maximized: Option<bool>,
}

impl SetValues {
    /// The values of the fields `changes` pose: as asked, or, with `was`, as the window was.
    pub(crate) fn of(changes: &[WindowChange], was: Option<&WindowView>) -> Self {
        let mut out = Self::default();
        for change in changes {
            match change {
                WindowChange::Title(title) => {
                    out.title =
                        Some(was.map_or_else(|| title.to_string(), |view| view.title.clone()));
                }
                WindowChange::Size(size) => {
                    out.size_px = Some(was.map_or(*size, |view| view.size_px).to_vec());
                }
                WindowChange::Position(position) => {
                    out.position_px = Some(was.map_or(*position, |view| view.position_px).to_vec());
                }
                WindowChange::Place(place) => {
                    let place = was.map_or(*place, |view| WindowPlace::Desktop(view.position_px));
                    out.set_place(place);
                }
                WindowChange::LeastSize(least) => {
                    let least = was.map_or(*least, |view| view.least_size_px);
                    out.least_size_px = Some(least.unwrap_or_default().to_vec());
                }
                WindowChange::CompositionArea {
                    position_px,
                    size_px,
                } => {
                    let area = Some((*position_px, *size_px));
                    let area = was.map_or(area, |view| view.composition_area);
                    out.composition_area = area.map(area_words);
                }
                WindowChange::DocumentEdited(on) => {
                    out.document_edited = Some(was.map_or(*on, |view| view.document_edited));
                }
                WindowChange::Mode(mode) => {
                    let mode = was.map_or(*mode, |view| view.mode);
                    out.mode = Some(mode.name().to_owned());
                    out.display = mode.display().map(|key| key.0);
                }
                WindowChange::Cursor(cursor) => {
                    out.cursor = Some(was.map_or(*cursor, |view| view.cursor).name().to_owned());
                }
                WindowChange::CursorIcon(icon) => {
                    out.cursor_icon =
                        Some(was.map_or(*icon, |view| view.cursor_icon).name().to_owned());
                }
                WindowChange::Ime(on) => out.ime = Some(was.map_or(*on, |view| view.ime)),
                WindowChange::Decorations(on) => {
                    out.decorations = Some(was.map_or(*on, |view| view.decorations));
                }
                WindowChange::Visible(on) => {
                    out.visible = Some(was.map_or(*on, |view| view.visible));
                }
                WindowChange::Minimized(on) => {
                    out.minimized = Some(was.map_or(*on, |view| view.minimized));
                }
                WindowChange::Maximized(on) => {
                    out.maximized = Some(was.map_or(*on, |view| view.maximized));
                }
                // The last ones are the interface's own, asked by no field of the command.
                WindowChange::Focus
                | WindowChange::Attention(_)
                | WindowChange::PassesPointer(_)
                | WindowChange::Over(_)
                | WindowChange::Surface(_) => {}
            }
        }
        out
    }

    /// Writes `place`, as the arguments of `window.set` take it.
    fn set_place(&mut self, place: WindowPlace) {
        let (name, at_px, display) = match place {
            WindowPlace::Desktop(at) => (PLACE_DESKTOP, Some(at), None),
            WindowPlace::OnDisplay { display, at_px } => {
                (PLACE_ON_DISPLAY, Some(at_px), Some(display.0))
            }
            WindowPlace::InParent(at) => (PLACE_IN_PARENT, Some(at), None),
            WindowPlace::CentredOnParent => (PLACE_CENTRED, None, None),
        };
        self.place = Some(name.to_owned());
        self.place_px = at_px.map(|at| at.to_vec());
        self.place_display = display;
    }
}

/// The refusal of a focus the system does not give: to a window that stays hidden or minimised
/// after `changes`, as `view` shows it.
pub(crate) fn focus_given(view: &WindowView, changes: &[WindowChange]) -> Result<(), CommandError> {
    if !changes.contains(&WindowChange::Focus) {
        return Ok(());
    }
    let mut visible = view.visible;
    let mut minimized = view.minimized;
    for change in changes {
        match change {
            WindowChange::Visible(on) => visible = *on,
            WindowChange::Minimized(on) => minimized = *on,
            _ => {}
        }
    }
    if visible && !minimized {
        return Ok(());
    }
    Err(CommandError::new(
        crate::codes::FOCUS_REFUSED,
        t3dd_base::message!(
            "the system does not give the focus to a window hidden or minimised";
            hint = "show the window (visible) or give it back (minimized false) in the same call"
        ),
    ))
}

/// What `window.display.reread` answers.
#[t3dd_command::command_result]
#[reflect(name = "window.display_reread_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DisplayReread {
    /// The reads of the displays the loop finished before this call; the one asked comes after
    /// them, not always as the next (a read of the loop may come in between).
    pub reads: u64,
    /// The displays the last read found added.
    pub added: u32,
    /// The displays the last read found removed.
    pub removed: u32,
    /// The displays the last read found changed.
    pub changed: u32,
}

/// What `window.destroy` answers: the window as it was, to create an equal one.
#[t3dd_command::command_result]
#[reflect(name = "window.destroy_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct WindowDestroyed {
    /// The window as it was when its destruction was asked.
    pub window: WindowEntry,
}

impl WindowState {
    /// The state of a life of the module, over `client`, at the settings `base`.
    pub(crate) fn new(client: WindowClient, base: &WindowBaseSettings) -> Self {
        Self {
            client,
            initial_mode: base.initial_mode,
            ime_default: base.ime_default,
            decorations_default: base.decorations_default,
            request_capacity: base.request_capacity,
            title_max_bytes: base.title_max_bytes,
        }
    }

    /// Takes the settings `base` that take effect at once; the others wait for the next life.
    pub(crate) fn follow(&mut self, base: &WindowBaseSettings) {
        self.initial_mode = base.initial_mode;
        self.ime_default = base.ime_default;
        self.decorations_default = base.decorations_default;
    }

    /// What `window.status` answers.
    pub(crate) fn status(&self) -> WindowStatus {
        let shared = &self.client.shared;
        let mut windows = Vec::new();
        // A window the loop was writing as it was read is a window still: counted.
        let skipped = self.client.windows(&mut windows);
        let mut displays = Vec::new();
        let view = self.client.displays();
        view.read(&mut displays);
        let free = usize::try_from(self.request_capacity)
            .unwrap_or(usize::MAX)
            .saturating_sub(shared.requests.len());
        let count = |counter: &core::sync::atomic::AtomicU64| counter.load(Ordering::Relaxed);
        WindowStatus {
            windows: t3dd_base::saturated_u32(windows.len() + skipped),
            slots: t3dd_base::saturated_u32(shared.board.len()),
            displays: t3dd_base::saturated_u32(displays.len()),
            displays_past_capacity: shared.displays.past_capacity(),
            display_watch: if view.notified() { "notice" } else { "events" }.to_owned(),
            display_reads: count(&shared.counts.display_reads),
            display_changes: count(&shared.counts.display_changes_published),
            free_requests: t3dd_base::saturated_u32(free),
            busy: count(&shared.counts.busy),
            refused: count(&shared.counts.refused),
            synthetic_keys: count(&shared.counts.synthetic_keys),
            request_turns: count(&shared.counts.request_turns),
            display_read_stale: shared.displays.stale_reads(),
            loop_failed: shared.link.failed.load(Ordering::Relaxed),
            main_thread_class: shared
                .link
                .main_class()
                .map(|class| class.name().to_owned())
                .unwrap_or_default(),
            main_thread_class_read: shared
                .link
                .main_class_read()
                .map_or(CLASS_NOT_READABLE, t3dd_topology::ThreadClass::name)
                .to_owned(),
            no_display: shared.link.displays_seen() == crate::client::DisplaysSeen::None,
        }
    }

    /// What `window.list` answers: from the slot `cursor`, at most `limit` windows; a limit of
    /// none is refused.
    pub(crate) fn list(
        &self,
        cursor: Option<u32>,
        limit: Option<u32>,
    ) -> Result<WindowList, CommandError> {
        if limit == Some(0) {
            return Err(bad_argument("limit"));
        }
        let mut views = Vec::new();
        let from = usize::try_from(cursor.unwrap_or(0)).unwrap_or(usize::MAX);
        let most = limit.map_or(usize::MAX, |limit| {
            usize::try_from(limit).unwrap_or(usize::MAX)
        });
        let next = self.client.windows_from(from, most, &mut views);
        Ok(WindowList {
            windows: views.into_iter().map(|view| self.entry(view)).collect(),
            next_cursor: next.and_then(|slot| u32::try_from(slot).ok()),
        })
    }

    /// The entry of `view`, with what was refused to its window: read after the view, so that a
    /// view that waits for nothing has the refusals of all it no longer waits for.
    pub(crate) fn entry(&self, view: WindowView) -> WindowEntry {
        let refused = self.client.shared.board.refusals(view.id);
        WindowEntry::of(view, refused.as_deref().map_or(&[], Vec::as_slice))
    }

    /// The checks of `window.destroy`, its command and its plan alike, in their order: the loop
    /// serves, the window exists, a command may close it.
    pub(crate) fn checked_destroy(&self, id: &str) -> Result<WindowView, CommandError> {
        self.serving()?;
        let view = self.client.window(window_of(id)?).map_err(refused)?;
        if view.own_close {
            return Err(program_closes());
        }
        Ok(view)
    }

    /// What `window.display.reread` answers: the reads so far, and what the last one found.
    pub(crate) fn display_reread(&self) -> DisplayReread {
        let counts = &self.client.shared.counts;
        // The count first, then what was found: that read, or a later one (the loop writes in
        // the other order).
        let reads = counts.display_reads.load(Ordering::Acquire);
        let last = counts.last_read();
        DisplayReread {
            reads,
            added: last.added,
            removed: last.removed,
            changed: last.changed,
        }
    }

    /// `window.loop_failed`, before any other check of a command that asks the loop.
    pub(crate) fn serving(&self) -> Result<(), CommandError> {
        self.client.shared.serving().map_err(refused)
    }

    /// The checks of `window.create`, its command and its plan alike, in their order: the loop
    /// serves, a display is connected, the arguments (`spec`), the display named.
    pub(crate) fn checked_create(
        &self,
        spec: impl FnOnce(&Self) -> Result<WindowSpec, CommandError>,
    ) -> Result<WindowSpec, CommandError> {
        self.client.shared.takes_windows().map_err(refused)?;
        let spec = spec(self)?;
        self.client
            .shared
            .link
            .takes_header(spec.header)
            .map_err(refused)?;
        self.known_display(spec.mode)?;
        Ok(spec)
    }

    /// The window `id` as `window.set` reads it, and whether a request of it waits: the requests
    /// waiting read before the view, so that a request applied between the two reads leaves the
    /// view newer than what was waiting, never older.
    pub(crate) fn view_for_set(&self, id: WindowId) -> Result<(WindowView, bool), CommandError> {
        let pending = self.client.shared.board.has_pending(id);
        let view = self.client.window(id).map_err(refused)?;
        Ok((view, pending))
    }

    /// The checks of `window.set` that read the window and the displays, its command and its
    /// plan alike: a display named that the list has; a focus the system gives, judged here only
    /// when the table says the window as it was asked (created, and `pending`, read before the
    /// view, says no request of it waiting), otherwise left to the loop. The values of before:
    /// none for a window not created yet.
    pub(crate) fn checked_set(
        &self,
        view: &WindowView,
        pending: bool,
        changes: &[WindowChange],
    ) -> Result<SetValues, CommandError> {
        for change in changes {
            match change {
                WindowChange::Mode(mode) => self.known_display(*mode)?,
                WindowChange::Place(WindowPlace::OnDisplay { display, .. }) => {
                    self.known_display(WindowMode::Borderless {
                        display: Some(*display),
                    })?;
                }
                _ => {}
            }
        }
        if view.header == WindowHeader::Own
            && changes
                .iter()
                .any(|change| matches!(change, WindowChange::Decorations(true)))
        {
            return Err(refused(header_conflict()));
        }
        if !view.created {
            return Ok(SetValues::default());
        }
        if !pending {
            focus_given(view, changes)?;
        }
        let mut before = SetValues::of(changes, Some(view));
        // From its display where there is one: what says the same place again on every system.
        if before.place.is_some()
            && let Some(place) = self.place_on_display(view)
        {
            before.set_place(place);
        }
        Ok(before)
    }

    /// Where the window of `view` is, from the corner of its display; `None` on none of the list.
    fn place_on_display(&self, view: &WindowView) -> Option<WindowPlace> {
        let key = view.on_display?;
        let mut displays = Vec::new();
        self.client.displays().read(&mut displays);
        let from = displays.iter().find(|display| display.key == key)?;
        let [left, top] = from.position_px;
        let [x, y] = view.position_px;
        Some(WindowPlace::OnDisplay {
            display: key,
            at_px: [x.saturating_sub(left), y.saturating_sub(top)],
        })
    }

    /// The refusal of a display no display of the list the loop last read has, named by `mode`.
    /// Before the first read, nothing is known: the loop judges.
    pub(crate) fn known_display(&self, mode: WindowMode) -> Result<(), CommandError> {
        if mode.display().is_none()
            || self.client.shared.link.displays_seen() == crate::client::DisplaysSeen::Unknown
        {
            return Ok(());
        }
        let mut displays = Vec::new();
        self.client.displays().read(&mut displays);
        if mode.names_one_of(&displays) {
            return Ok(());
        }
        Err(refused(unknown_display()))
    }

    /// The mode a new window takes when none is given.
    pub(crate) fn initial_mode(&self) -> WindowMode {
        self.initial_mode.on(None)
    }

    /// A title checked against `window.title_max_bytes`, nothing interned.
    pub(crate) fn title(&self, title: &str) -> Result<Box<str>, CommandError> {
        let most = usize::try_from(self.title_max_bytes).unwrap_or(usize::MAX);
        if title.len() > most {
            return Err(bad_argument("title"));
        }
        Ok(title.into())
    }
}

/// The mode of the arguments `mode` and `display`: a display without a mode that takes it is
/// refused.
pub(crate) fn mode_arg(
    mode: Option<&str>,
    display: Option<u64>,
) -> Result<Option<WindowMode>, CommandError> {
    let display = display.map(DisplayKey);
    match (mode, display) {
        (None, None) => Ok(None),
        (None | Some("windowed"), Some(_)) => Err(bad_argument("display")),
        (Some("windowed"), None) => Ok(Some(WindowMode::Windowed)),
        (Some("borderless"), _) => Ok(Some(WindowMode::Borderless { display })),
        (Some("exclusive"), _) => Ok(Some(WindowMode::Exclusive { display })),
        (Some(_), _) => Err(bad_argument("mode")),
    }
}

/// Fixed (format): what a place is counted from, as `window.set` takes it: the desktop.
const PLACE_DESKTOP: &str = "desktop";
/// Fixed (format): as [`PLACE_DESKTOP`]: a display.
const PLACE_ON_DISPLAY: &str = "on_display";
/// Fixed (format): as [`PLACE_DESKTOP`]: the inner area of its parent.
const PLACE_IN_PARENT: &str = "in_parent";
/// Fixed (format): as [`PLACE_DESKTOP`]: the middle of its parent, which takes no corner.
const PLACE_CENTRED: &str = "centred_on_parent";

/// The place of the arguments `place`, `place_px` and `place_display`: a corner or a display given to
/// a place that takes none, or left out of one that does, is refused.
fn place_arg(
    place: Option<&str>,
    at_px: Option<&[i32]>,
    display: Option<u64>,
) -> Result<Option<WindowPlace>, CommandError> {
    let at_px = at_px.map(|at| pair_of(at, "place_px")).transpose()?;
    let on_display = place == Some(PLACE_ON_DISPLAY);
    if display.is_some() != on_display {
        return Err(wrong_argument(
            "place_display",
            "it goes with the place on_display, and with no other",
        ));
    }
    if at_px.is_some() != place.is_some_and(|place| place != PLACE_CENTRED) {
        return Err(wrong_argument(
            "place_px",
            "it goes with every place but centred_on_parent, and with no other argument",
        ));
    }
    let display = DisplayKey(display.unwrap_or_default());
    match (place, at_px.unwrap_or_default()) {
        (None, _) => Ok(None),
        (Some(PLACE_DESKTOP), at) => Ok(Some(WindowPlace::Desktop(at))),
        (Some(PLACE_ON_DISPLAY), at_px) => Ok(Some(WindowPlace::OnDisplay { display, at_px })),
        (Some(PLACE_IN_PARENT), at) => Ok(Some(WindowPlace::InParent(at))),
        (Some(PLACE_CENTRED), _) => Ok(Some(WindowPlace::CentredOnParent)),
        (Some(_), _) => Err(wrong_argument(
            "place",
            "desktop, on_display, in_parent or centred_on_parent",
        )),
    }
}

/// The change of the argument `composition_area`: a corner, then a size of no less than nothing. Its
/// far corner is a place too: the systems add the two.
fn area_arg(area: &[i32]) -> Result<WindowChange, CommandError> {
    let bad = || {
        wrong_argument(
            "composition_area",
            "x, y, width and height, no side under 0 and no corner past 2147483647",
        )
    };
    let &[x, y, width, height] = area else {
        return Err(bad());
    };
    let side = |from: i32, side: i32| {
        from.checked_add(side)
            .and_then(|_| u32::try_from(side).ok())
            .ok_or_else(bad)
    };
    Ok(WindowChange::CompositionArea {
        position_px: [x, y],
        size_px: [side(x, width)?, side(y, height)?],
    })
}

/// The change of the argument `least_size_px`. The systems count the sides of a window in signed
/// numbers: a longer one would be read as less than nothing.
fn least_arg(least: &[u32]) -> Result<WindowChange, CommandError> {
    let bad = || {
        wrong_argument(
            "least_size_px",
            "a width and a height, none past 2147483647; two zeros for no limit",
        )
    };
    let &[width, height] = least else {
        return Err(bad());
    };
    if [width, height]
        .iter()
        .any(|&side| i32::try_from(side).is_err())
    {
        return Err(bad());
    }
    let least = [width, height];
    Ok(WindowChange::LeastSize((least != [0, 0]).then_some(least)))
}

/// A pair of an argument, two numbers.
pub(crate) fn pair_of<T: Copy>(
    values: &[T],
    what: &'static str,
) -> Result<[T; PAIR_PARTS], CommandError> {
    match values {
        [first, second] => Ok([*first, *second]),
        _ => Err(bad_argument(what)),
    }
}

/// The spec of a window asked by `window.create`.
pub(crate) fn spec_of(
    state: &WindowState,
    title: Option<&str>,
    size_px: Option<&[u32]>,
    mode: Option<WindowMode>,
    decorations: Option<bool>,
    header: Option<&str>,
    ime: Option<bool>,
) -> Result<WindowSpec, CommandError> {
    let header = match header {
        Some(name) => WindowHeader::of_name(name).ok_or_else(|| bad_argument("header"))?,
        None => WindowHeader::System,
    };
    let own = header == WindowHeader::Own;
    if own && decorations == Some(true) {
        return Err(refused(header_conflict()));
    }
    Ok(WindowSpec {
        title: state.title(title.unwrap_or_default())?,
        size_px: size_px.map(|size| pair_of(size, "size_px")).transpose()?,
        mode: mode.unwrap_or_else(|| state.initial_mode()),
        decorations: !own && decorations.unwrap_or(state.decorations_default),
        header,
        ime: ime.unwrap_or(state.ime_default),
        placement: WindowPlacement::default(),
    })
}

/// The arguments of `window.set`.
#[t3dd_command::command_args]
#[reflect(name = "window.set_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SetArgs {
    /// The window, as `window.list` writes it.
    #[reflect(length(1..=ID_ARG_MAX_BYTES))]
    pub id: String,
    /// Its title, at most `window.title_max_bytes` bytes.
    #[reflect(length(0..=TITLE_MAX_BYTES_MOST))]
    pub title: Option<String>,
    /// The size of its inner area, width then height, in pixels.
    pub size_px: Option<Vec<u32>>,
    /// The position of its outer frame, x then y, in pixels.
    pub position_px: Option<Vec<i32>>,
    /// Moves it, its place counted from `desktop`, from a display (`on_display`, named by
    /// `place_display`), or from the window it is over (`in_parent`, `centred_on_parent`). Never with
    /// `position_px`.
    #[reflect(pattern = "^(desktop|on_display|in_parent|centred_on_parent)$")]
    pub place: Option<String>,
    /// The top left corner of its outer frame, x then y, in pixels, from what `place` names; left out
    /// of `centred_on_parent` alone.
    pub place_px: Option<Vec<i32>>,
    /// The display `on_display` names, as `window.display.list` writes it.
    pub place_display: Option<u64>,
    /// The least size of its inner area a person can give it, width then height, in pixels; `[0,0]`
    /// takes the limit off.
    pub least_size_px: Option<Vec<u32>>,
    /// The area of the text a method of input composes, beside which the list of its choices opens: x
    /// and y from the corner of the inner area, width, height, in pixels.
    pub composition_area: Option<Vec<i32>>,
    /// Marks its document as not saved, or as saved; macOS alone shows it.
    pub document_edited: Option<bool>,
    /// `windowed`, `borderless` or `exclusive`.
    #[reflect(pattern = "^(windowed|borderless|exclusive)$")]
    pub mode: Option<String>,
    /// The display of a mode that takes a whole display.
    pub display: Option<u64>,
    /// `visible`, `hidden`, `confined` or `locked`.
    #[reflect(pattern = "^(visible|hidden|confined|locked)$")]
    pub cursor: Option<String>,
    /// The shape of the cursor: `default`, `pointer`, `text`, `crosshair`, `move`, `grab`,
    /// `grabbing`, `wait`, `progress`, `not-allowed`, `help`, `ew-resize`, `ns-resize`,
    /// `nesw-resize`, `nwse-resize`, `col-resize` or `row-resize`.
    #[reflect(
        pattern = "^(default|pointer|text|crosshair|move|grab|grabbing|wait|progress|not-allowed|help|ew-resize|ns-resize|nesw-resize|nwse-resize|col-resize|row-resize)$"
    )]
    pub cursor_icon: Option<String>,
    /// Whether the method of input is open.
    pub ime: Option<bool>,
    /// Whether the system draws its frame.
    pub decorations: Option<bool>,
    /// Shown, or hidden.
    pub visible: Option<bool>,
    /// Minimised, or given back.
    pub minimized: Option<bool>,
    /// Maximised, or given back.
    pub maximized: Option<bool>,
    /// Asks the system to bring it to the front with the focus; the system may refuse.
    pub focus: Option<bool>,
    /// Asks the attention of the player: `informational` or `critical`.
    #[reflect(pattern = "^(informational|critical)$")]
    pub attention: Option<String>,
}

impl SetArgs {
    /// Every change these arguments ask, in their order, checked before any is sent: the mode
    /// and its display first, then the title against `state`, then the others.
    pub(crate) fn changes(&self, state: &WindowState) -> Result<Vec<WindowChange>, CommandError> {
        let mode = mode_arg(self.mode.as_deref(), self.display)?;
        let mut out = Vec::new();
        if let Some(title) = self.title.as_deref() {
            out.push(WindowChange::Title(state.title(title)?));
        }
        if let Some(size) = self.size_px.as_deref() {
            out.push(WindowChange::Size(pair_of(size, "size_px")?));
        }
        if let Some(position) = self.position_px.as_deref() {
            out.push(WindowChange::Position(pair_of(position, "position_px")?));
        }
        if let Some(least) = self.least_size_px.as_deref() {
            out.push(least_arg(least)?);
        }
        let place = place_arg(
            self.place.as_deref(),
            self.place_px.as_deref(),
            self.place_display,
        )?;
        if let Some(place) = place {
            if self.position_px.is_some() {
                return Err(wrong_argument("place", "it never goes with position_px"));
            }
            out.push(WindowChange::Place(place));
        }
        if let Some(area) = self.composition_area.as_deref() {
            out.push(area_arg(area)?);
        }
        out.extend(self.document_edited.map(WindowChange::DocumentEdited));
        if let Some(mode) = mode {
            out.push(WindowChange::Mode(mode));
        }
        if let Some(cursor) = self.cursor.as_deref() {
            out.push(WindowChange::Cursor(
                CursorMode::of_name(cursor).ok_or_else(|| bad_argument("cursor"))?,
            ));
        }
        if let Some(icon) = self.cursor_icon.as_deref() {
            out.push(WindowChange::CursorIcon(
                CursorIcon::of_name(icon).ok_or_else(|| bad_argument("cursor_icon"))?,
            ));
        }
        out.extend(self.ime.map(WindowChange::Ime));
        out.extend(self.decorations.map(WindowChange::Decorations));
        out.extend(self.visible.map(WindowChange::Visible));
        out.extend(self.minimized.map(WindowChange::Minimized));
        out.extend(self.maximized.map(WindowChange::Maximized));
        if self.focus == Some(true) {
            out.push(WindowChange::Focus);
        }
        if let Some(attention) = self.attention.as_deref() {
            out.push(WindowChange::Attention(match attention {
                "informational" => AttentionKind::Informational,
                "critical" => AttentionKind::Critical,
                _ => return Err(bad_argument("attention")),
            }));
        }
        if out.is_empty() {
            return Err(bad_argument("at least one change"));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use t3dd_base::test_support::handle_at;

    use super::{
        SAFE_AREA_UNREAD, SetArgs, SetValues, WindowEntry, WindowState, focus_given, mode_arg,
        spec_of, window_of,
    };
    use crate::client::{WindowChange, WindowId, WindowMode, WindowPlace, WindowView};
    use crate::cursor::{CursorIcon, CursorMode};
    use crate::display::DisplayKey;
    use crate::header::WindowHeader;
    use crate::line::SurfaceState;
    use crate::settings::WindowBaseSettings;

    fn state() -> WindowState {
        let one = NonZeroUsize::MIN;
        let client = crate::conformance::test_client(one, one, one, one);
        let base = WindowBaseSettings {
            title_max_bytes: 8,
            ..WindowBaseSettings::default()
        };
        WindowState::new(client, &base)
    }

    /// A window open, shown, at the scale of one, of the slot 0.
    fn view() -> WindowView {
        WindowView {
            id: WindowId::from_raw(handle_at(0)),
            created: true,
            title: "before".to_owned(),
            size_px: [640, 480],
            position_px: [10, 20],
            scale: 1.0,
            focused: false,
            occluded: false,
            minimized: false,
            maximized: false,
            visible: true,
            cursor: CursorMode::Visible,
            cursor_icon: CursorIcon::Default,
            on_display: Some(DisplayKey(1)),
            ime: false,
            least_size_px: None,
            composition_area: None,
            document_edited: false,
            mode: WindowMode::Windowed,
            decorations: true,
            header: WindowHeader::System,
            holders: 1,
            surface: SurfaceState::None,
            own_surface: false,
            own_close: false,
            waiting: false,
        }
    }

    #[test]
    fn a_set_without_a_change_is_refused() {
        let state = state();
        assert_eq!(
            SetArgs::default()
                .changes(&state)
                .map_err(|error| error.0.code),
            Err(t3dd_command::codes::INVALID_ARGUMENTS)
        );
    }

    #[test]
    fn the_shape_of_the_cursor_is_asked_by_its_name() {
        let state = state();
        let asked = SetArgs {
            cursor_icon: Some("pointer".to_owned()),
            ..SetArgs::default()
        };
        assert_eq!(
            asked.changes(&state).ok(),
            Some(vec![WindowChange::CursorIcon(CursorIcon::Pointer)])
        );
        let wrong = SetArgs {
            cursor_icon: Some("pointing".to_owned()),
            ..SetArgs::default()
        };
        assert!(wrong.changes(&state).is_err());
    }

    /// Each change the interface asks of a window is asked by a command too, by a name `refused` gives
    /// back. A place that lacks what it is counted from, or that has too much, is refused.
    #[test]
    fn a_place_a_least_size_an_area_and_a_mark_are_asked_by_a_command() {
        let state = state();
        let on_display = |place_px: Option<Vec<i32>>, place_display| SetArgs {
            place: Some("on_display".to_owned()),
            place_px,
            place_display,
            ..SetArgs::default()
        };
        let asked = SetArgs {
            least_size_px: Some(vec![320, 200]),
            composition_area: Some(vec![-4, 5, 6, 7]),
            document_edited: Some(true),
            ..on_display(Some(vec![30, 40]), Some(1))
        };
        let changes = asked.changes(&state).ok().unwrap_or_default();
        assert_eq!(
            changes,
            [
                WindowChange::LeastSize(Some([320, 200])),
                WindowChange::Place(WindowPlace::OnDisplay {
                    display: DisplayKey(1),
                    at_px: [30, 40],
                }),
                WindowChange::CompositionArea {
                    position_px: [-4, 5],
                    size_px: [6, 7],
                },
                WindowChange::DocumentEdited(true),
            ]
        );
        let values = SetValues::of(&changes, None);
        assert_eq!(values.place, asked.place);
        assert_eq!(values.place_px, asked.place_px);
        assert_eq!(values.place_display, asked.place_display);
        assert_eq!(values.least_size_px, asked.least_size_px);
        assert_eq!(values.composition_area, Some(vec![-4, 5, 6, 7]));
        assert_eq!(values.document_edited, Some(true));
        // What takes them back: no limit, no mark, the place it had.
        let before = SetValues::of(&changes, Some(&view()));
        assert_eq!(before.least_size_px, Some(vec![0, 0]));
        assert_eq!(before.document_edited, Some(false));
        assert_eq!(before.place.as_deref(), Some("desktop"));
        assert_eq!(before.place_px, Some(vec![10, 20]));
        let none = SetArgs {
            least_size_px: Some(vec![0, 0]),
            ..SetArgs::default()
        };
        assert_eq!(
            none.changes(&state).ok(),
            Some(vec![WindowChange::LeastSize(None)])
        );
        let of = |place: &str, place_px: Option<Vec<i32>>| SetArgs {
            place: Some(place.to_owned()),
            place_px,
            ..SetArgs::default()
        };
        for wrong in [
            on_display(Some(vec![0, 0]), None),
            on_display(None, Some(1)),
            of("desktop", None),
            of("centred_on_parent", Some(vec![0, 0])),
            of("elsewhere", Some(vec![0, 0])),
            SetArgs {
                position_px: Some(vec![0, 0]),
                ..of("desktop", Some(vec![0, 0]))
            },
            SetArgs {
                place_px: Some(vec![0, 0]),
                ..SetArgs::default()
            },
            SetArgs {
                composition_area: Some(vec![0, 0, -1, 1]),
                ..SetArgs::default()
            },
            SetArgs {
                composition_area: Some(vec![0, i32::MAX, 1, 1]),
                ..SetArgs::default()
            },
            SetArgs {
                least_size_px: Some(vec![u32::MAX, 200]),
                ..SetArgs::default()
            },
        ] {
            let refused = wrong.changes(&state).err();
            let said = refused.map(|error| error.0.message.to_string());
            // Why, not the name of the argument alone.
            assert!(
                said.as_deref().is_some_and(|said| said.contains("takes: ")),
                "{wrong:?}: {said:?}"
            );
        }
        assert!(of("in_parent", Some(vec![1, 2])).changes(&state).is_ok());
        assert!(of("centred_on_parent", None).changes(&state).is_ok());
        // A display the list read does not have.
        state.client.shared.link.note_displays(true);
        let place = &changes[1..2];
        assert_eq!(
            state
                .checked_set(&view(), false, place)
                .map_err(|error| error.0.code),
            Err(crate::codes::UNKNOWN_DISPLAY)
        );
    }

    #[test]
    fn a_set_answers_the_values_asked_and_those_of_before() {
        let changes = [
            WindowChange::Size([800, 600]),
            WindowChange::CursorIcon(CursorIcon::Text),
            WindowChange::Visible(false),
            WindowChange::Focus,
        ];
        let asked = SetValues::of(&changes, None);
        assert_eq!(asked.size_px, Some(vec![800, 600]));
        assert_eq!(asked.cursor_icon.as_deref(), Some("text"));
        assert_eq!(asked.visible, Some(false));
        assert_eq!(asked.title, None);
        let before = SetValues::of(&changes, Some(&view()));
        assert_eq!(before.size_px, Some(vec![640, 480]));
        assert_eq!(before.cursor_icon.as_deref(), Some("default"));
        assert_eq!(before.visible, Some(true));
        assert_eq!(before.title, None);
    }

    #[test]
    fn a_focus_the_system_does_not_give_is_refused_by_its_name() {
        let shown = view();
        assert!(focus_given(&shown, &[WindowChange::Focus]).is_ok());
        let hidden = WindowView {
            visible: false,
            ..view()
        };
        assert_eq!(
            focus_given(&hidden, &[WindowChange::Focus]).map_err(|error| error.0.code),
            Err(crate::codes::FOCUS_REFUSED)
        );
        // Shown in the same call: given.
        assert!(focus_given(&hidden, &[WindowChange::Visible(true), WindowChange::Focus]).is_ok());
        let minimised = WindowView {
            minimized: true,
            ..view()
        };
        assert!(focus_given(&minimised, &[WindowChange::Focus]).is_err());
        assert!(
            focus_given(
                &minimised,
                &[WindowChange::Attention(
                    crate::client::AttentionKind::Critical
                )]
            )
            .is_ok()
        );
    }

    #[test]
    fn a_display_the_list_does_not_have_is_refused() {
        let state = state();
        let named = WindowMode::Exclusive {
            display: Some(DisplayKey(9)),
        };
        // Before the first read of the displays nothing is known: the loop judges.
        assert!(state.known_display(named).is_ok());
        // Read, the list without it: refused.
        state.client.shared.link.note_displays(true);
        assert_eq!(
            state.known_display(named).map_err(|error| error.0.code),
            Err(crate::codes::UNKNOWN_DISPLAY)
        );
        assert!(
            state
                .known_display(WindowMode::Exclusive { display: None })
                .is_ok()
        );
    }

    /// The spec of the tests, asked through `window.create`.
    fn spec_asked() -> crate::client::WindowSpec {
        crate::client::WindowSpec::windowed_for_tests("a", None)
    }

    #[test]
    fn the_refusals_of_a_creation_come_in_their_order() {
        let state = state();
        let bad =
            |_: &WindowState| -> Result<crate::client::WindowSpec, t3dd_command::CommandError> {
                Err(super::bad_argument("title"))
            };
        // No display: said before the arguments.
        state.client.shared.link.note_displays(false);
        assert_eq!(
            state.checked_create(bad).map_err(|error| error.0.code),
            Err(crate::codes::NO_DISPLAY)
        );
        // A loop gone: said before everything.
        state
            .client
            .shared
            .link
            .failed
            .store(true, core::sync::atomic::Ordering::Release);
        assert_eq!(
            state.checked_create(bad).map_err(|error| error.0.code),
            Err(crate::codes::LOOP_FAILED)
        );
    }

    /// A window its program alone closes is refused to `window.destroy` from the moment it is asked,
    /// and said so; any other is not. Fault posed: the flag not noted as the window is asked → the
    /// destruction is accepted.
    #[test]
    fn a_window_its_program_closes_is_refused_to_a_command() {
        let state = state();
        let mut spec = spec_asked();
        let Ok(any) = state.client.request_create(&spec) else {
            panic!("a window is asked");
        };
        assert!(state.checked_destroy(&super::id_text(any)).is_ok());
        // Its slot and its place in the queue given back, as the loop does.
        state.client.shared.board.free(any);
        while state.client.shared.requests.pop().is_some() {}
        spec.placement.own_close = true;
        let Ok(own) = state.client.request_create(&spec) else {
            panic!("a window its program closes is asked");
        };
        assert_eq!(
            state
                .checked_destroy(&super::id_text(own))
                .map(drop)
                .map_err(|error| error.0.code),
            Err(crate::codes::PROGRAM_CLOSES)
        );
        assert!(state.client.window(own).is_ok_and(|view| view.own_close));
    }

    #[test]
    fn a_focus_asked_of_a_window_the_loop_has_not_settled_is_left_to_the_loop() {
        let state = state();
        let Ok(id) = state.client.request_create(&spec_asked()) else {
            panic!("a window is asked");
        };
        // Asked, not created: the table says it hidden; the loop judges, nothing of before.
        let Ok((asked, pending)) = state.view_for_set(id) else {
            panic!("the window is read");
        };
        assert_eq!(
            state
                .checked_set(
                    &asked,
                    pending,
                    &[WindowChange::Size([800, 600]), WindowChange::Focus]
                )
                .ok(),
            Some(SetValues::default())
        );
        // Created, its creation still noted as waiting: the loop judges.
        assert!(state.client.shared.board.move_state(
            id,
            crate::window::SlotState::Asked,
            crate::window::SlotState::Open
        ));
        let Ok((open, pending)) = state.view_for_set(id) else {
            panic!("the window is read");
        };
        assert!(pending);
        assert!(
            state
                .checked_set(&open, pending, &[WindowChange::Focus])
                .is_ok()
        );
        // Settled, hidden: refused here.
        state.client.shared.board.done_pending(id);
        let Ok((open, pending)) = state.view_for_set(id) else {
            panic!("the window is read");
        };
        assert_eq!(
            state
                .checked_set(&open, pending, &[WindowChange::Focus])
                .map(drop)
                .map_err(|error| error.0.code),
            Err(crate::codes::FOCUS_REFUSED)
        );
    }

    #[test]
    fn a_list_of_no_window_is_refused() {
        let state = state();
        assert_eq!(
            state
                .list(None, Some(0))
                .map(drop)
                .map_err(|error| error.0.code),
            Err(t3dd_command::codes::INVALID_ARGUMENTS)
        );
        assert!(state.list(None, Some(1)).is_ok());
    }

    #[test]
    fn an_entry_says_its_display_and_why_its_safe_area_is_absent() {
        let entry = WindowEntry::of(view(), &[]);
        assert_eq!(entry.on_display, Some(1));
        assert_eq!(entry.display, None);
        assert_eq!(entry.safe_area_px, None);
        assert_eq!(entry.safe_area_absent.as_deref(), Some(SAFE_AREA_UNREAD));
    }

    #[test]
    fn an_identifier_that_does_not_read_is_a_bad_argument() {
        let refused = window_of("not an id").map_err(|error| error.0.code);
        assert_eq!(refused, Err(t3dd_command::codes::INVALID_ARGUMENTS));
    }

    #[test]
    fn a_display_without_a_mode_that_takes_it_is_refused() {
        assert!(mode_arg(None, Some(1)).is_err());
        assert!(mode_arg(Some("windowed"), Some(1)).is_err());
        assert_eq!(
            mode_arg(Some("exclusive"), Some(1)).ok().flatten(),
            Some(WindowMode::Exclusive {
                display: Some(DisplayKey(1))
            })
        );
        assert_eq!(mode_arg(None, None).ok().flatten(), None);
    }

    #[test]
    fn a_title_past_its_bound_is_refused_and_nothing_is_interned() {
        let state = state();
        assert!(spec_of(&state, Some("123456789"), None, None, None, None, None).is_err());
        assert!(spec_of(&state, Some("12345678"), None, None, None, None, None).is_ok());
    }

    /// The settings `window.*` a launch gives with `--set` are those of a window its command says
    /// nothing of: its mode and its frame. Fault to see failing: `spec_of` with the mode or the
    /// frame of the declaration.
    #[test]
    fn a_window_takes_the_mode_and_the_frame_the_launch_gives() {
        use t3dd_base::{HostKind, HostProfile, ModuleName};
        use t3dd_settings::{RegistrySettings, SettingsBuilder};
        let spec = |arguments: &[&str]| {
            let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
            builder
                .add_set(ModuleName("window"), WindowBaseSettings::DECL)
                .unwrap_or_else(|error| panic!("{error}"));
            let read = t3dd_settings::file::read_command_line(
                arguments,
                builder.decl_index(),
                &RegistrySettings::default(),
            );
            assert!(read.errors.is_empty(), "{:?}", read.errors);
            builder.add_command_line(&read.settings);
            let (registry, _) = builder.freeze().unwrap_or_else(|error| panic!("{error}"));
            let Some(base) = registry
                .current(WindowBaseSettings::DECL, None)
                .and_then(|values| t3dd_reflect::value_as::<WindowBaseSettings>(values))
            else {
                panic!("the set is declared");
            };
            let mut state = state();
            state.follow(base);
            spec_of(&state, None, None, None, None, None, None)
                .map(|spec| (spec.mode, spec.decorations))
                .map_err(|error| error.0.code)
        };
        assert_eq!(spec(&[]), Ok((WindowMode::Windowed, true)));
        assert_eq!(
            spec(&[
                "--set=window.initial_mode=borderless",
                "--set=window.decorations_default=false",
            ]),
            Ok((WindowMode::Borderless { display: None }, false))
        );
    }

    #[test]
    fn a_header_and_a_frame_that_disagree_are_refused() {
        let state = state();
        let code = |decorations, header: &str| {
            spec_of(&state, None, None, None, decorations, Some(header), None)
                .map(|spec| (spec.header, spec.decorations))
                .map_err(|error| error.0.code)
        };
        assert_eq!(code(None, "own"), Ok((WindowHeader::Own, false)));
        assert_eq!(code(Some(false), "own"), Ok((WindowHeader::Own, false)));
        assert_eq!(code(Some(true), "own"), Err(crate::codes::HEADER_CONFLICT));
        assert_eq!(code(Some(true), "system"), Ok((WindowHeader::System, true)));
        let own = WindowView {
            header: WindowHeader::Own,
            decorations: false,
            ..view()
        };
        let set = |change| {
            state
                .checked_set(&own, false, &[change])
                .map_err(|error| error.0.code)
        };
        assert_eq!(
            set(WindowChange::Decorations(true)),
            Err(crate::codes::HEADER_CONFLICT)
        );
        assert!(set(WindowChange::Decorations(false)).is_ok());
        assert!(set(WindowChange::Visible(true)).is_ok());
    }

    #[test]
    fn a_window_destroyed_is_made_again_equal_from_its_entry() {
        // What `window.destroy` answers is what `window.create` takes: the title, the size, the
        // mode and its display, the frame, the input of text.
        let state = state();
        let view = WindowView {
            id: WindowId::from_raw(handle_at(0)),
            created: true,
            title: "a".to_owned(),
            size_px: [640, 480],
            position_px: [10, 20],
            scale: 2.0,
            focused: false,
            occluded: false,
            minimized: false,
            maximized: false,
            visible: true,
            cursor: CursorMode::Visible,
            cursor_icon: CursorIcon::Default,
            on_display: None,
            ime: true,
            least_size_px: None,
            composition_area: None,
            document_edited: false,
            mode: WindowMode::Exclusive {
                display: Some(DisplayKey(7)),
            },
            decorations: false,
            header: WindowHeader::System,
            holders: 1,
            surface: SurfaceState::None,
            own_surface: false,
            own_close: false,
            waiting: false,
        };
        let entry = WindowEntry::of(view.clone(), &[]);
        let mode = mode_arg(Some(&entry.mode), entry.display).ok().flatten();
        let Ok(spec) = spec_of(
            &state,
            Some(&entry.title),
            Some(&entry.size_px),
            mode,
            Some(entry.decorations),
            Some(&entry.header),
            Some(entry.ime),
        ) else {
            panic!("the entry makes a spec");
        };
        assert_eq!(&*spec.title, "a");
        assert_eq!(spec.size_px, Some([640, 480]));
        assert_eq!(spec.mode, view.mode);
        assert!(!spec.decorations && spec.ime);
    }
}

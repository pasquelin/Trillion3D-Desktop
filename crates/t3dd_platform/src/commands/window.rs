//! What the commands `window.*` of the windows read and ask: the state of the module, a resource
//! of the world of the main track that its installation places and its stop takes out. It holds
//! the client of the loop: every read takes the table without a lock, every change is a request
//! the main thread applies at its next turn.

use core::sync::atomic::Ordering;

use t3dd_collections::{intern, name_text};
use t3dd_command::CommandError;
use t3dd_ecs::{Resource, ResourceSet};
use t3dd_reflect::Reflect;

use crate::backend::{PAIR, WindowError};
use crate::client::{
    AttentionKind, WindowChange, WindowClient, WindowId, WindowMode, WindowSpec, WindowView,
};
use crate::cursor::CursorMode;
use crate::display::DisplayKey;
use crate::settings::InitialMode;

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
    pub(crate) initial_mode: InitialMode,
    /// `window.ime_default`.
    pub(crate) ime_default: bool,
    /// `window.request_capacity`.
    pub(crate) request_capacity: u32,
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
    module: "window",
    resources: &[WindowState::DECL],
    events: &[],
};

/// Read from `t3dd_base::RAW_HANDLE_TEXT_BYTES`: the longest identifier of a window given in an
/// argument, the text of its handle, `<slot>v<generation>`; the assertion makes the cast exact,
/// at compile time.
pub(crate) const ID_ARG_MAX_BYTES: u32 = {
    assert!(t3dd_base::RAW_HANDLE_TEXT_BYTES <= u32::MAX as usize);
    t3dd_base::RAW_HANDLE_TEXT_BYTES as u32
};

/// The refusal of a command, from a refusal of the client.
pub(crate) fn refused(error: WindowError) -> CommandError {
    CommandError(error.0)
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

/// The window of an identifier, as `window.list` writes it.
pub(crate) fn window_of(text: &str) -> Result<WindowId, CommandError> {
    WindowId::parse(text).map_err(|_| refused(crate::client::stale()))
}

/// The text of the identifier of a window.
pub(crate) fn id_text(id: WindowId) -> String {
    let mut out = [0; t3dd_base::RAW_HANDLE_TEXT_BYTES];
    let length = id.write_text(&mut out);
    String::from_utf8_lossy(&out[..length]).into_owned()
}

/// One window, as `window.list` and `window.get` say it.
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
    /// `windowed` or `borderless`.
    #[reflect(trusted)]
    pub mode: String,
    /// Whether it has the focus.
    pub focused: bool,
    /// Whether it is hidden from sight.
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
    /// Whether the method of input is open for it.
    pub ime: bool,
    /// The holders of its native window.
    pub holders: u32,
}

impl WindowEntry {
    /// The entry of `view`.
    pub(crate) fn of(view: &WindowView) -> Self {
        Self {
            id: id_text(view.id),
            state: if view.created { "open" } else { "asked" }.to_owned(),
            title: view.title.map(name_text).unwrap_or_default().to_owned(),
            size_px: view.size_px.to_vec(),
            position_px: view.position_px.to_vec(),
            scale: view.scale,
            mode: if view.borderless {
                "borderless"
            } else {
                "windowed"
            }
            .to_owned(),
            focused: view.focused,
            occluded: view.occluded,
            minimized: view.minimized,
            maximized: view.maximized,
            visible: view.visible,
            cursor: view.cursor.name().to_owned(),
            ime: view.ime,
            holders: view.holders,
        }
    }
}

/// What `window.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "window.list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct WindowList {
    /// The windows, in the order of their slots.
    pub windows: Vec<WindowEntry>,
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
    /// How the displays are read again: `notice` (the system tells a change) or `events` (at the
    /// events of a window and at a request).
    #[reflect(trusted)]
    pub display_watch: String,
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
    /// The reads of the displays that gave the previous list.
    pub display_reads_stale: u64,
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
    /// The changes asked, applied by the main thread at its next turn; `window.get` says what
    /// the system did.
    pub asked: u32,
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
    /// What `window.status` answers.
    pub(crate) fn status(&self) -> WindowStatus {
        let shared = &self.client.shared;
        let mut windows = Vec::new();
        self.client.windows(&mut windows);
        let mut displays = Vec::new();
        let view = self.client.displays();
        view.read(&mut displays);
        let free = usize::try_from(self.request_capacity)
            .unwrap_or(usize::MAX)
            .saturating_sub(shared.requests.len());
        WindowStatus {
            windows: u32::try_from(windows.len()).unwrap_or(u32::MAX),
            slots: u32::try_from(shared.board.len()).unwrap_or(u32::MAX),
            displays: u32::try_from(displays.len()).unwrap_or(u32::MAX),
            display_watch: if view.notified() { "notice" } else { "events" }.to_owned(),
            free_requests: u32::try_from(free).unwrap_or(u32::MAX),
            busy: shared.counts.busy.load(Ordering::Relaxed),
            refused: shared.counts.refused.load(Ordering::Relaxed),
            synthetic_keys: shared.counts.synthetic_keys.load(Ordering::Relaxed),
            request_turns: shared.counts.request_turns.load(Ordering::Relaxed),
            display_reads_stale: shared.displays.stale_reads(),
        }
    }

    /// What `window.list` answers.
    pub(crate) fn list(&self) -> WindowList {
        let mut views = Vec::new();
        self.client.windows(&mut views);
        WindowList {
            windows: views.iter().map(WindowEntry::of).collect(),
        }
    }

    /// The mode a new window takes when none is given.
    pub(crate) fn initial_mode(&self) -> WindowMode {
        match self.initial_mode {
            InitialMode::Windowed => WindowMode::Windowed,
            InitialMode::Borderless => WindowMode::Borderless { display: None },
            InitialMode::Exclusive => WindowMode::Exclusive { display: None },
        }
    }
}

/// The mode of its name, on `display`.
pub(crate) fn mode_of(name: &str, display: Option<DisplayKey>) -> Result<WindowMode, CommandError> {
    match name {
        "windowed" => Ok(WindowMode::Windowed),
        "borderless" => Ok(WindowMode::Borderless { display }),
        "exclusive" => Ok(WindowMode::Exclusive { display }),
        _ => Err(bad_argument("mode")),
    }
}

/// A pair of an argument, two numbers.
pub(crate) fn pair_of<T: Copy>(
    values: &[T],
    what: &'static str,
) -> Result<[T; PAIR], CommandError> {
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
    ime: Option<bool>,
) -> Result<WindowSpec, CommandError> {
    let title = intern(title.unwrap_or_default()).map_err(|_| bad_argument("title"))?;
    Ok(WindowSpec {
        title,
        size_px: size_px.map(|size| pair_of(size, "size_px")).transpose()?,
        mode: mode.unwrap_or_else(|| state.initial_mode()),
        decorations: decorations.unwrap_or(true),
        ime: ime.unwrap_or(state.ime_default),
    })
}

/// The changes `window.set` asks, in the order of its arguments.
pub(crate) struct SetAsked<'a> {
    pub(crate) title: Option<&'a str>,
    pub(crate) size_px: Option<&'a [u32]>,
    pub(crate) position_px: Option<&'a [i32]>,
    pub(crate) mode: Option<WindowMode>,
    pub(crate) cursor: Option<&'a str>,
    pub(crate) ime: Option<bool>,
    pub(crate) decorations: Option<bool>,
    pub(crate) visible: Option<bool>,
    pub(crate) minimized: Option<bool>,
    pub(crate) maximized: Option<bool>,
    pub(crate) focus: bool,
    pub(crate) attention: Option<&'a str>,
}

impl SetAsked<'_> {
    /// Every change asked, checked before any is sent.
    pub(crate) fn changes(&self) -> Result<Vec<WindowChange>, CommandError> {
        let mut out = Vec::new();
        if let Some(title) = self.title {
            out.push(WindowChange::Title(
                intern(title).map_err(|_| bad_argument("title"))?,
            ));
        }
        if let Some(size) = self.size_px {
            out.push(WindowChange::Size(pair_of(size, "size_px")?));
        }
        if let Some(position) = self.position_px {
            out.push(WindowChange::Position(pair_of(position, "position_px")?));
        }
        if let Some(mode) = self.mode {
            out.push(WindowChange::Mode(mode));
        }
        if let Some(cursor) = self.cursor {
            out.push(WindowChange::Cursor(
                CursorMode::of_name(cursor).ok_or_else(|| bad_argument("cursor"))?,
            ));
        }
        out.extend(self.ime.map(WindowChange::Ime));
        out.extend(self.decorations.map(WindowChange::Decorations));
        out.extend(self.visible.map(WindowChange::Visible));
        out.extend(self.minimized.map(WindowChange::Minimized));
        out.extend(self.maximized.map(WindowChange::Maximized));
        if self.focus {
            out.push(WindowChange::Focus);
        }
        if let Some(attention) = self.attention {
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

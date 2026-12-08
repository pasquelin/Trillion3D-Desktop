//! What the commands `window.*` of the windows read and ask: the state of the module, a resource
//! of the world of the main track that its installation places and its stop takes out. It holds
//! the client of the loop: every read takes the table without a lock, every change is a request
//! the main thread applies at its next turn.

use core::sync::atomic::Ordering;

use t3dd_command::CommandError;
use t3dd_ecs::{Resource, ResourceSet};
use t3dd_reflect::Reflect;

use crate::backend::{PAIR, WindowError};
use crate::client::{
    AttentionKind, WindowChange, WindowClient, WindowId, WindowMode, WindowSpec, WindowView,
};
use crate::cursor::CursorMode;
use crate::display::DisplayKey;
use crate::settings::{InitialMode, WindowBaseSettings};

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
    /// Whether the system draws its frame.
    pub decorations: bool,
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
            title: view.title.clone(),
            size_px: view.size_px.to_vec(),
            position_px: view.position_px.to_vec(),
            scale: view.scale,
            mode: view.mode.name().to_owned(),
            display: view.mode.display().map(|key| key.0),
            decorations: view.decorations,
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
    /// The reads of the displays that gave the previous list.
    pub display_reads_stale: u64,
    /// Whether the loop left on a fault: no window is made or changed until the engine starts
    /// again.
    pub loop_failed: bool,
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
    /// The changes asked, in one request the main thread applies at its next turn; `window.get`
    /// says what the system did.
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
        self.client.windows(&mut windows);
        let mut displays = Vec::new();
        let view = self.client.displays();
        view.read(&mut displays);
        let free = usize::try_from(self.request_capacity)
            .unwrap_or(usize::MAX)
            .saturating_sub(shared.requests.len());
        let count = |counter: &core::sync::atomic::AtomicU64| counter.load(Ordering::Relaxed);
        WindowStatus {
            windows: u32::try_from(windows.len()).unwrap_or(u32::MAX),
            slots: u32::try_from(shared.board.len()).unwrap_or(u32::MAX),
            displays: u32::try_from(displays.len()).unwrap_or(u32::MAX),
            displays_past_capacity: shared.displays.past_capacity(),
            display_watch: if view.notified() { "notice" } else { "events" }.to_owned(),
            display_reads: count(&shared.counts.display_reads),
            display_changes: count(&shared.counts.display_changes_published),
            free_requests: u32::try_from(free).unwrap_or(u32::MAX),
            busy: count(&shared.counts.busy),
            refused: count(&shared.counts.refused),
            synthetic_keys: count(&shared.counts.synthetic_keys),
            request_turns: count(&shared.counts.request_turns),
            display_reads_stale: shared.displays.stale_reads(),
            loop_failed: shared.link.failed.load(Ordering::Relaxed),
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

    /// A title checked against `window.title_max_bytes`, nothing interned.
    pub(crate) fn title(&self, title: &str) -> Result<Box<str>, CommandError> {
        let most = usize::try_from(self.title_max_bytes).unwrap_or(usize::MAX);
        if title.len() > most {
            return Err(bad_argument("title"));
        }
        Ok(title.into())
    }
}

/// The mode of its name, on `display`: a display named for a mode that takes none is refused.
pub(crate) fn mode_of(name: &str, display: Option<DisplayKey>) -> Result<WindowMode, CommandError> {
    match (name, display) {
        ("windowed", None) => Ok(WindowMode::Windowed),
        ("windowed", Some(_)) => Err(bad_argument("display")),
        ("borderless", _) => Ok(WindowMode::Borderless { display }),
        ("exclusive", _) => Ok(WindowMode::Exclusive { display }),
        _ => Err(bad_argument("mode")),
    }
}

/// The mode of the arguments `mode` and `display`: a display without a mode that takes it is
/// refused.
pub(crate) fn mode_arg(
    mode: Option<&str>,
    display: Option<u64>,
) -> Result<Option<WindowMode>, CommandError> {
    let display = display.map(DisplayKey);
    match mode {
        Some(name) => mode_of(name, display).map(Some),
        None if display.is_some() => Err(bad_argument("display")),
        None => Ok(None),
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
    Ok(WindowSpec {
        title: state.title(title.unwrap_or_default())?,
        size_px: size_px.map(|size| pair_of(size, "size_px")).transpose()?,
        mode: mode.unwrap_or_else(|| state.initial_mode()),
        decorations: decorations.unwrap_or(state.decorations_default),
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
    /// Every change asked, checked before any is sent, the title against `state`.
    pub(crate) fn changes(&self, state: &WindowState) -> Result<Vec<WindowChange>, CommandError> {
        let mut out = Vec::new();
        if let Some(title) = self.title {
            out.push(WindowChange::Title(state.title(title)?));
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

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;
    use std::sync::Arc;

    use super::{WindowEntry, WindowState, mode_arg, spec_of, window_of};
    use crate::client::{
        LoopLink, PumpShared, Sizes, WindowClient, WindowId, WindowMode, WindowView,
    };
    use crate::cursor::CursorMode;
    use crate::display::DisplayKey;
    use crate::settings::WindowBaseSettings;

    fn state() -> WindowState {
        let one = NonZeroUsize::MIN;
        let sizes = Sizes {
            windows: one,
            requests: one,
            displays: one,
            title_bytes: one,
        };
        let client = WindowClient {
            shared: Arc::new(PumpShared::new(sizes, Arc::new(LoopLink::new()))),
        };
        let base = WindowBaseSettings {
            title_max_bytes: 8,
            ..WindowBaseSettings::default()
        };
        WindowState::new(client, &base)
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
        assert!(spec_of(&state, Some("123456789"), None, None, None, None).is_err());
        assert!(spec_of(&state, Some("12345678"), None, None, None, None).is_ok());
    }

    #[test]
    fn a_window_destroyed_is_made_again_equal_from_its_entry() {
        // What `window.destroy` answers is what `window.create` takes: the title, the size, the
        // mode and its display, the frame, the input of text.
        let state = state();
        let view = WindowView {
            id: WindowId::from_raw(t3dd_base::RawHandle::new(0, core::num::NonZeroU32::MIN)),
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
            ime: true,
            mode: WindowMode::Exclusive {
                display: Some(DisplayKey(7)),
            },
            decorations: false,
            holders: 1,
        };
        let entry = WindowEntry::of(&view);
        let mode = mode_arg(Some(&entry.mode), entry.display).ok().flatten();
        let Ok(spec) = spec_of(
            &state,
            Some(&entry.title),
            Some(&entry.size_px),
            mode,
            Some(entry.decorations),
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

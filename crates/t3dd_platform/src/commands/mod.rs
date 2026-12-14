//! The commands `window.*` of the module, and the state they read (`docs/design/presentation.md`
//! §9). They are global: the windows belong to the process. Accepted at the boundary of the main
//! track, they run at node S2 of its service lot, on the state of the module in its world: a read
//! takes the table and the displays without a lock, a change is a request the main thread applies
//! at its next turn. Never on the path of an image.

pub(crate) mod display;
pub(crate) mod window;

pub(crate) use set::{SET, TOPICS};
pub(crate) use window::{STATE_RESOURCE, WINDOW_RESOURCES, WindowState};

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan,
    };

    use super::display::{DisplayEntry, DisplayList};
    use super::window::{
        DisplayReread, SetAsked, SetValues, WindowCreated, WindowDestroyed, WindowEntry,
        WindowList, WindowSetResult, WindowState, WindowStatus, id_text, mode_arg, refused,
        spec_of, unknown_display, window_of,
    };
    use crate::client::{WindowChange, WindowSpec};
    use crate::codes::{
        BUSY, FOCUS_REFUSED, LOOP_FAILED, NO_DISPLAY, STALE_HANDLE, TABLE_FULL, UNKNOWN_DISPLAY,
    };
    use crate::settings::{TITLE_MAX_BYTES_MOST, WINDOW_MAX_MOST};

    /// The module, its windows, its displays and its queue.
    ///
    /// The windows asked or open and the slots of the table; the displays read, and how they are
    /// read again (on a notice of the system, or at the events of a window); the free places of
    /// the queue of the requests, and the counts of the loop.
    #[command(
        name = "window.status",
        effect = observe,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn window_status(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<WindowStatus, CommandError> {
        ctx.with_module_state::<WindowState, _>(WindowState::status)
    }

    /// The arguments of `window.list`.
    #[t3dd_command::command_args]
    #[reflect(name = "window.list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ListArgs {
        /// The slot to read from, as the previous answer's `next_cursor` gives it; the first
        /// when absent.
        pub cursor: Option<u32>,
        /// The most windows to give; all when absent.
        #[reflect(range(1..=WINDOW_MAX_MOST))]
        pub limit: Option<u32>,
    }

    /// The windows: identifier, title, size, scale, mode, displays, flags, cursor, holders.
    ///
    /// The windows of the table, asked or open, in the order of the slots, from `cursor`, at most
    /// `limit` of them; `next_cursor` says where to go on.
    #[command(
        name = "window.list",
        effect = observe,
        scope = global,
        idempotent,
        example(args = "{\"limit\":8}"),
    )]
    fn window_list(args: &ListArgs, ctx: &ObserveCtx<'_>) -> Result<WindowList, CommandError> {
        ctx.with_module_state::<WindowState, _>(|state| state.list(args.cursor, args.limit))?
    }

    /// The arguments of the commands that name one window.
    #[t3dd_command::command_args]
    #[reflect(name = "window.id_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct WindowIdArgs {
        /// The window, as `window.list` writes it.
        #[reflect(length(1..=super::window::ID_ARG_MAX_BYTES))]
        pub id: String,
    }

    /// One window: everything `window.list` says of it.
    ///
    /// With its cursor, its input of text, and its safe area: absent, with its reason, until a
    /// path of the system reads it.
    #[command(
        name = "window.get",
        effect = observe,
        scope = global,
        idempotent,
        errors(STALE_HANDLE, BUSY),
        example(args = "{\"id\":\"0v1\"}"),
    )]
    fn window_get(args: &WindowIdArgs, ctx: &ObserveCtx<'_>) -> Result<WindowEntry, CommandError> {
        let id = window_of(&args.id)?;
        ctx.with_module_state::<WindowState, _>(|state| {
            state
                .client
                .window(id)
                .map(WindowEntry::of)
                .map_err(refused)
        })?
    }

    /// The arguments of `window.create`.
    #[t3dd_command::command_args]
    #[reflect(name = "window.create_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct CreateArgs {
        /// Its title, at most `window.title_max_bytes` bytes.
        #[reflect(length(0..=TITLE_MAX_BYTES_MOST))]
        pub title: Option<String>,
        /// The size of its inner area, width then height, in pixels; a share of the display
        /// (`window.initial_size_permille`) when absent.
        pub size_px: Option<Vec<u32>>,
        /// `windowed`, `borderless` or `exclusive`; `window.initial_mode` when absent.
        #[reflect(pattern = "^(windowed|borderless|exclusive)$")]
        pub mode: Option<String>,
        /// The display of a mode that takes a whole display, as `window.display.list` writes it.
        pub display: Option<u64>,
        /// Whether the system draws its frame; `window.decorations_default` when absent.
        pub decorations: Option<bool>,
        /// Whether the method of input is open; `window.ime_default` when absent.
        pub ime: Option<bool>,
    }

    impl CreateArgs {
        /// The spec these arguments ask, the defaults read from `state`.
        fn spec(&self, state: &WindowState) -> Result<WindowSpec, CommandError> {
            let mode = mode_arg(self.mode.as_deref(), self.display)?;
            spec_of(
                state,
                self.title.as_deref(),
                self.size_px.as_deref(),
                mode,
                self.decorations,
                self.ime,
            )
        }
    }

    /// Ask a window: created by the main thread at its next turn.
    ///
    /// Its slot is reserved now and its identifier given; the main thread creates the window at
    /// its next turn and the event `window.created` says it. A window the system refuses frees
    /// its slot, its identifier then refused.
    #[command(
        name = "window.create",
        effect = control,
        scope = global,
        errors(TABLE_FULL, NO_DISPLAY, UNKNOWN_DISPLAY, BUSY, LOOP_FAILED),
        example(args = "{\"title\":\"main\"}"),
    )]
    fn window_create(
        args: &CreateArgs,
        result: &mut WindowCreated,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let id = ctx.with_module_state::<WindowState, _>(|state| {
            let spec = state.checked_create(|state| args.spec(state))?;
            state.client.request_create(&spec).map_err(refused)
        })??;
        result.id = id_text(id);
        Ok(Applied::Done)
    }

    /// What `window.create` would ask: the arguments checked, no slot reserved.
    #[plan]
    fn window_create_plan(args: &CreateArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        ctx.with_module_state::<WindowState, _>(|state| {
            state.checked_create(|state| args.spec(state)).map(drop)
        })??;
        Ok(Plan {
            summary: "a window would be asked of the loop".to_owned(),
            ..Plan::default()
        })
    }

    /// The arguments of `window.set`.
    #[t3dd_command::command_args]
    #[reflect(name = "window.set_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct SetArgs {
        /// The window, as `window.list` writes it.
        #[reflect(length(1..=super::window::ID_ARG_MAX_BYTES))]
        pub id: String,
        /// Its title, at most `window.title_max_bytes` bytes.
        #[reflect(length(0..=TITLE_MAX_BYTES_MOST))]
        pub title: Option<String>,
        /// The size of its inner area, width then height, in pixels.
        pub size_px: Option<Vec<u32>>,
        /// The position of its outer frame, x then y, in pixels.
        pub position_px: Option<Vec<i32>>,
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
        /// `nesw-resize` or `nwse-resize`.
        #[reflect(
            pattern = "^(default|pointer|text|crosshair|move|grab|grabbing|wait|progress|not-allowed|help|ew-resize|ns-resize|nesw-resize|nwse-resize)$"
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
        /// Every change these arguments ask, checked before any is sent, the title against
        /// `state`.
        fn changes(&self, state: &WindowState) -> Result<Vec<WindowChange>, CommandError> {
            SetAsked {
                title: self.title.as_deref(),
                size_px: self.size_px.as_deref(),
                position_px: self.position_px.as_deref(),
                mode: mode_arg(self.mode.as_deref(), self.display)?,
                cursor: self.cursor.as_deref(),
                cursor_icon: self.cursor_icon.as_deref(),
                ime: self.ime,
                decorations: self.decorations,
                visible: self.visible,
                minimized: self.minimized,
                maximized: self.maximized,
                focus: self.focus.unwrap_or(false),
                attention: self.attention.as_deref(),
            }
            .changes(state)
        }
    }

    /// Change a window: applied by the main thread at its next turn.
    ///
    /// Every change is checked before any is sent, then all go in one request, applied at the
    /// same turn; the answer gives the values applied and those of before. The system may adjust
    /// or refuse, and `window.get` says what it did; it never gives the focus to a window hidden
    /// or minimised (`window.focus_refused`).
    #[command(
        name = "window.set",
        effect = control,
        scope = global,
        errors(STALE_HANDLE, UNKNOWN_DISPLAY, FOCUS_REFUSED, BUSY, LOOP_FAILED),
        example(args = "{\"id\":\"0v1\",\"visible\":false}"),
    )]
    fn window_set(
        args: &SetArgs,
        result: &mut WindowSetResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        *result = ctx.with_module_state::<WindowState, _>(|state| {
            state.serving()?;
            let id = window_of(&args.id)?;
            let (view, pending) = state.view_for_set(id)?;
            let changes = args.changes(state)?;
            let before = state.checked_set(&view, pending, &changes)?;
            state
                .client
                .request_changes(id, &changes)
                .map_err(refused)?;
            Ok::<WindowSetResult, CommandError>(WindowSetResult {
                asked: u32::try_from(changes.len()).unwrap_or(u32::MAX),
                applied: SetValues::of(&changes, None),
                before,
            })
        })??;
        Ok(Applied::Done)
    }

    /// What `window.set` would ask: the changes checked, none sent.
    #[plan]
    fn window_set_plan(args: &SetArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let changes = ctx.with_module_state::<WindowState, _>(|state| {
            state.serving()?;
            let id = window_of(&args.id)?;
            let (view, pending) = state.view_for_set(id)?;
            let changes = args.changes(state)?;
            state.checked_set(&view, pending, &changes)?;
            Ok::<Vec<WindowChange>, CommandError>(changes)
        })??;
        Ok(Plan {
            summary: format!("{} changes would be asked of the loop", changes.len()),
            ..Plan::default()
        })
    }

    /// Destroy a window: its surface first, then the window, on the main thread.
    ///
    /// The answer gives the window as it was, from which `window.create` makes an equal one.
    #[command(
        name = "window.destroy",
        effect = control,
        scope = global,
        errors(STALE_HANDLE, BUSY, LOOP_FAILED),
        example(args = "{\"id\":\"0v1\"}"),
    )]
    fn window_destroy(
        args: &WindowIdArgs,
        result: &mut WindowDestroyed,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        result.window = ctx.with_module_state::<WindowState, _>(|state| {
            state.serving()?;
            let id = window_of(&args.id)?;
            let view = state.client.window(id).map_err(refused)?;
            state.client.request_destroy(id).map_err(refused)?;
            Ok::<WindowEntry, CommandError>(WindowEntry::of(view))
        })??;
        Ok(Applied::Done)
    }

    /// What `window.destroy` would ask: the window checked.
    #[plan]
    fn window_destroy_plan(
        args: &WindowIdArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<WindowState, _>(|state| {
            state.serving()?;
            let id = window_of(&args.id)?;
            state.client.window(id).map_err(refused).map(drop)
        })??;
        Ok(Plan {
            summary: "the window would be destroyed, its surface first".to_owned(),
            ..Plan::default()
        })
    }

    /// The displays: identity, name, position, size, scale, cadence, variable range, high range.
    ///
    /// As the main thread last read them; a cadence the system does not say is empty, never
    /// assumed.
    #[command(
        name = "window.display.list",
        effect = observe,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn window_display_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<DisplayList, CommandError> {
        ctx.with_module_state::<WindowState, _>(|state| {
            let mut displays = Vec::new();
            let previous = state.client.displays().read(&mut displays);
            DisplayList {
                displays: displays.iter().map(DisplayEntry::of).collect(),
                previous,
            }
        })
    }

    /// The arguments of `window.display.get`.
    #[t3dd_command::command_args]
    #[reflect(name = "window.display_get_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct DisplayGetArgs {
        /// The display, as `window.display.list` writes it.
        pub key: u64,
    }

    /// One display.
    #[command(
        name = "window.display.get",
        effect = observe,
        scope = global,
        idempotent,
        errors(UNKNOWN_DISPLAY),
        example(args = "{\"key\":1}"),
    )]
    fn window_display_get(
        args: &DisplayGetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<DisplayEntry, CommandError> {
        ctx.with_module_state::<WindowState, _>(|state| {
            let mut displays = Vec::new();
            state.client.displays().read(&mut displays);
            displays
                .iter()
                .find(|display| display.key.0 == args.key)
                .map(DisplayEntry::of)
                .ok_or_else(unknown_display)
        })?
    }

    /// Read the displays again: the main thread reads them at its next turn.
    ///
    /// The answer says the reads made so far and what the last of them found added, removed and
    /// changed; what the read asked finds comes with its events: `window.display.added`,
    /// `window.display.removed` or `window.display.changed`, and the facts `display.*`.
    #[command(
        name = "window.display.reread",
        effect = control,
        scope = global,
        errors(BUSY, LOOP_FAILED),
        example(args = "{}"),
    )]
    fn window_display_reread(
        _args: &NoArgs,
        result: &mut DisplayReread,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        *result = ctx.with_module_state::<WindowState, _>(|state| {
            let read = state.display_reread();
            state.client.request_display_reread().map_err(refused)?;
            Ok::<DisplayReread, CommandError>(read)
        })??;
        Ok(Applied::Done)
    }

    /// What `window.display.reread` would ask: nothing changed.
    #[plan]
    fn window_display_reread_plan(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<WindowState, _>(WindowState::serving)??;
        Ok(Plan {
            summary: "the displays would be read again by the loop".to_owned(),
            ..Plan::default()
        })
    }

    /// The words of an event of a window: `{slot, generation, value, 0, 0, 0}`, the value being,
    /// for `window.resized`, the width high and the height low; for `window.moved`, x high and y
    /// low; for `window.focus_changed`, `window.occlusion_changed` and
    /// `window.visibility_changed`, 1 or 0; for `window.display_changed`, the key of the display,
    /// 0 for none of the list; 0 otherwise. For the events of the displays:
    /// `{changed, displays now, 0, 0, 0, 0}`.
    #[t3dd_command::command_result]
    #[reflect(name = "window.event_words", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct WindowEventWords {
        /// The words.
        pub words: Vec<u64>,
    }

    /// A window was created by the main thread.
    #[event_topic(name = "window.created")]
    pub(crate) type Created = WindowEventWords;

    /// A window was destroyed, its surface first.
    #[event_topic(name = "window.destroyed")]
    pub(crate) type Destroyed = WindowEventWords;

    /// The size of the inner area of a window changed.
    #[event_topic(name = "window.resized")]
    pub(crate) type Resized = WindowEventWords;

    /// A window moved.
    #[event_topic(name = "window.moved")]
    pub(crate) type Moved = WindowEventWords;

    /// A window took or lost the focus.
    #[event_topic(name = "window.focus_changed")]
    pub(crate) type FocusChanged = WindowEventWords;

    /// A window was hidden from sight, or came back.
    #[event_topic(name = "window.occlusion_changed")]
    pub(crate) type OcclusionChanged = WindowEventWords;

    /// A window was shown or hidden.
    #[event_topic(name = "window.visibility_changed")]
    pub(crate) type VisibilityChanged = WindowEventWords;

    /// How a window takes the screen changed.
    #[event_topic(name = "window.mode_changed")]
    pub(crate) type ModeChanged = WindowEventWords;

    /// The player asked to close a window; under `window.close_policy = stop`, the engine stops.
    #[event_topic(name = "window.close_requested")]
    pub(crate) type CloseRequested = WindowEventWords;

    /// Displays appeared.
    #[event_topic(name = "window.display.added")]
    pub(crate) type DisplayAdded = WindowEventWords;

    /// Displays went away.
    #[event_topic(name = "window.display.removed")]
    pub(crate) type DisplayRemoved = WindowEventWords;

    /// Displays changed.
    #[event_topic(name = "window.display.changed")]
    pub(crate) type DisplayChanged = WindowEventWords;

    /// The display the system gives a window changed.
    ///
    /// Its words carry the key of the new one, 0 for none of the list.
    #[event_topic(name = "window.display_changed")]
    pub(crate) type WindowDisplayChanged = WindowEventWords;

    /// The system took the surface of a window back.
    ///
    /// Android in the background: the surface went before the window was given back to the
    /// system; the window is kept.
    #[event_topic(name = "window.surface_revoked")]
    pub(crate) type SurfaceRevoked = WindowEventWords;

    /// The system gave the surface of a window back: a surface is made again for it.
    #[event_topic(name = "window.surface_restored")]
    pub(crate) type SurfaceRestored = WindowEventWords;

    /// The surface of a window was slow to go.
    ///
    /// The wait went past `window.surface_release_warn_ms`, and goes on, without a cut. Its words
    /// carry the wait so far, in milliseconds: a fault to correct.
    #[event_topic(name = "window.surface_release_slow")]
    pub(crate) type SurfaceReleaseSlow = WindowEventWords;

    /// The topics, in the order of the ranks of `crate::facts::Topic`.
    pub(crate) const TOPICS: &[&str] = &[
        "window.created",
        "window.destroyed",
        "window.resized",
        "window.moved",
        "window.focus_changed",
        "window.occlusion_changed",
        "window.visibility_changed",
        "window.mode_changed",
        "window.close_requested",
        "window.display.added",
        "window.display.removed",
        "window.display.changed",
        "window.display_changed",
        "window.surface_revoked",
        "window.surface_restored",
        "window.surface_release_slow",
    ];
}

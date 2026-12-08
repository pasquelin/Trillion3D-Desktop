//! The commands `window.*` of the module, and the state they read (`docs/design/presentation.md`
//! §9). They are global: the windows belong to the process. Accepted at the boundary of the main
//! track, they run at node S2 of its service lot, on the state of the module in its world: a read
//! takes the table and the displays without a lock, a change is a request the main thread applies
//! at its next turn. Never on the path of an image.

pub(crate) mod display;
pub(crate) mod window;

pub(crate) use set::{SET, TOPICS};
pub(crate) use window::{STATE_RESOURCE, WINDOW_RESOURCES, WindowState};

#[t3dd_command::command_set(module = "window")]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, NoResult, ObserveCtx, Plan,
    };

    use super::display::{DisplayEntry, DisplayList};
    use super::window::{
        SetAsked, WindowCreated, WindowDestroyed, WindowEntry, WindowList, WindowSetResult,
        WindowState, WindowStatus, id_text, mode_of, refused, spec_of, window_of,
    };
    use crate::codes::{BUSY, STALE_HANDLE, TABLE_FULL, UNKNOWN_DISPLAY};
    use crate::display::DisplayKey;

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

    /// The windows: identifier, title, size, scale, mode, flags, cursor, holders.
    ///
    /// Every window of the table, asked or open, in the order of the slots.
    #[command(
        name = "window.list",
        effect = observe,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn window_list(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<WindowList, CommandError> {
        ctx.with_module_state::<WindowState, _>(WindowState::list)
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
    #[command(
        name = "window.get",
        effect = observe,
        scope = global,
        idempotent,
        errors(STALE_HANDLE),
        example(args = "{\"id\":\"0v1\"}"),
    )]
    fn window_get(args: &WindowIdArgs, ctx: &ObserveCtx<'_>) -> Result<WindowEntry, CommandError> {
        let id = window_of(&args.id)?;
        ctx.with_module_state::<WindowState, _>(|state| {
            state
                .client
                .window(id)
                .map(|view| WindowEntry::of(&view))
                .map_err(refused)
        })?
    }

    /// The arguments of `window.create`.
    #[t3dd_command::command_args]
    #[reflect(name = "window.create_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct CreateArgs {
        /// Its title.
        #[reflect(length(0..=256))]
        pub title: Option<String>,
        /// The size of its inner area, width then height, in pixels; a share of the display
        /// (`window.initial_size_permille`) when absent.
        pub size_px: Option<Vec<u32>>,
        /// `windowed`, `borderless` or `exclusive`; `window.initial_mode` when absent.
        #[reflect(pattern = "^(windowed|borderless|exclusive)$")]
        pub mode: Option<String>,
        /// The display of a mode that takes a whole display, as `window.display.list` writes it.
        pub display: Option<u64>,
        /// Whether the system draws its frame; yes when absent.
        pub decorations: Option<bool>,
        /// Whether the method of input is open; `window.ime_default` when absent.
        pub ime: Option<bool>,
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
        errors(TABLE_FULL, BUSY),
        example(args = "{\"title\":\"main\"}"),
    )]
    fn window_create(
        args: &CreateArgs,
        result: &mut WindowCreated,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let display = args.display.map(DisplayKey);
        let mode = args
            .mode
            .as_deref()
            .map(|name| mode_of(name, display))
            .transpose()?;
        let id = ctx.with_module_state::<WindowState, _>(|state| {
            let spec = spec_of(
                state,
                args.title.as_deref(),
                args.size_px.as_deref(),
                mode,
                args.decorations,
                args.ime,
            )?;
            state.client.request_create(&spec).map_err(refused)
        })??;
        result.id = id_text(id);
        Ok(Applied::Done)
    }

    /// What `window.create` would ask: the arguments checked, no slot reserved.
    #[plan]
    fn window_create_plan(args: &CreateArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let display = args.display.map(DisplayKey);
        let mode = args
            .mode
            .as_deref()
            .map(|name| mode_of(name, display))
            .transpose()?;
        ctx.with_module_state::<WindowState, _>(|state| {
            spec_of(
                state,
                args.title.as_deref(),
                args.size_px.as_deref(),
                mode,
                args.decorations,
                args.ime,
            )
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
        /// Its title.
        #[reflect(length(0..=256))]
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

    /// Change a window: applied by the main thread at its next turn.
    ///
    /// Every change is checked before any is sent; the system may adjust or refuse, and
    /// `window.get` says what it did.
    #[command(
        name = "window.set",
        effect = control,
        scope = global,
        errors(STALE_HANDLE, BUSY),
        example(args = "{\"id\":\"0v1\",\"visible\":false}"),
    )]
    fn window_set(
        args: &SetArgs,
        result: &mut WindowSetResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let id = window_of(&args.id)?;
        let display = args.display.map(DisplayKey);
        let asked = SetAsked {
            title: args.title.as_deref(),
            size_px: args.size_px.as_deref(),
            position_px: args.position_px.as_deref(),
            mode: args
                .mode
                .as_deref()
                .map(|name| mode_of(name, display))
                .transpose()?,
            cursor: args.cursor.as_deref(),
            ime: args.ime,
            decorations: args.decorations,
            visible: args.visible,
            minimized: args.minimized,
            maximized: args.maximized,
            focus: args.focus.unwrap_or(false),
            attention: args.attention.as_deref(),
        };
        let changes = asked.changes()?;
        ctx.with_module_state::<WindowState, _>(|state| {
            for change in &changes {
                state.client.request_change(id, change).map_err(refused)?;
                result.asked += 1;
            }
            Ok::<(), CommandError>(())
        })??;
        Ok(Applied::Done)
    }

    /// What `window.set` would ask: the changes checked, none sent.
    #[plan]
    fn window_set_plan(args: &SetArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let id = window_of(&args.id)?;
        let display = args.display.map(DisplayKey);
        let asked = SetAsked {
            title: args.title.as_deref(),
            size_px: args.size_px.as_deref(),
            position_px: args.position_px.as_deref(),
            mode: args
                .mode
                .as_deref()
                .map(|name| mode_of(name, display))
                .transpose()?,
            cursor: args.cursor.as_deref(),
            ime: args.ime,
            decorations: args.decorations,
            visible: args.visible,
            minimized: args.minimized,
            maximized: args.maximized,
            focus: args.focus.unwrap_or(false),
            attention: args.attention.as_deref(),
        };
        let changes = asked.changes()?;
        ctx.with_module_state::<WindowState, _>(|state| state.client.window(id).map_err(refused))??;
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
        errors(STALE_HANDLE, BUSY),
        example(args = "{\"id\":\"0v1\"}"),
    )]
    fn window_destroy(
        args: &WindowIdArgs,
        result: &mut WindowDestroyed,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let id = window_of(&args.id)?;
        result.window = ctx.with_module_state::<WindowState, _>(|state| {
            let view = state.client.window(id).map_err(refused)?;
            state.client.request_destroy(id).map_err(refused)?;
            Ok::<WindowEntry, CommandError>(WindowEntry::of(&view))
        })??;
        Ok(Applied::Done)
    }

    /// What `window.destroy` would ask: the window checked.
    #[plan]
    fn window_destroy_plan(
        args: &WindowIdArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let id = window_of(&args.id)?;
        ctx.with_module_state::<WindowState, _>(|state| state.client.window(id).map_err(refused))??;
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
                .ok_or_else(|| {
                    CommandError::new(
                        UNKNOWN_DISPLAY,
                        t3dd_base::message!("no display has this key; window.display.list says which exist";
                            hint_command = "window.display.list"),
                    )
                })
        })?
    }

    /// Read the displays again: the main thread reads them at its next turn.
    ///
    /// A change seen emits `window.display.added`, `window.display.removed` or
    /// `window.display.changed`, and pushes the facts `display.*`.
    #[command(
        name = "window.display.reread",
        effect = control,
        scope = global,
        errors(BUSY),
        example(args = "{}"),
    )]
    fn window_display_reread(
        _args: &NoArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        ctx.with_module_state::<WindowState, _>(|state| {
            state.client.request_display_reread().map_err(refused)
        })??;
        Ok(Applied::Done)
    }

    /// What `window.display.reread` would ask: nothing changed.
    #[plan]
    fn window_display_reread_plan(
        _args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: "the displays would be read again by the loop".to_owned(),
            ..Plan::default()
        })
    }

    /// The words of an event of a window: `{slot, generation, value, 0, 0, 0}`, the value being,
    /// for `window.resized`, the width high and the height low; for `window.moved`, x high and y
    /// low; for `window.focus_changed`, `window.occlusion_changed` and
    /// `window.visibility_changed`, 1 or 0; 0 otherwise. For the events of the displays:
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
    ];
}

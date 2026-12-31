//! The commands of the menus of the system and their events.

pub(crate) use set::{BAR_CHOSEN, CONTEXT_CHOSEN, CONTEXT_DISMISSED, SET};

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, JobCtx, JobStep, NoArgs, NoResult,
        ObserveCtx, Plan, Prepared,
    };
    use t3dd_math::Rect;

    use crate::asked::{WaitJob, WaitStep};
    use crate::codes::{MENU_UNKNOWN, MENU_WINDOW_HELD, ROWS_INVALID, UNAVAILABLE};
    use crate::commands::{WINDOW_MAX_BYTES, path_name, planned, window_of};
    use crate::menu::{ContextMenuState, MenuRow, MenuRowKind, MenuShared, unknown_request};
    use crate::module::SystemUiState;

    /// Fixed (structure): the most rows a call carries, the upper bound of
    /// `system_ui.menu.rows_max`, which bounds a menu.
    const ROWS_MOST: u32 = 8192;
    /// Fixed (structure): the longest name of a kind, in bytes, with room.
    const KIND_MAX_BYTES: u32 = 16;
    /// Fixed (structure): the longest words of a row, in bytes: past the width of a screen.
    const WORDS_MAX_BYTES: u32 = 1024;
    /// Fixed (structure): the longest shortcut, in bytes: every key held, and the longest name.
    const KEYS_MAX_BYTES: u32 = 64;

    /// A row of a menu, as a command gives it.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.menu_row", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct RowArg {
        /// Its number, one of a kind in the menu; a separator and a heading need none.
        pub id: u32,
        /// The number of the menu it hangs from, listed before it; absent at the top.
        pub under: Option<u32>,
        /// `action` (the default), `tick`, `separator`, `heading`, `menu`, and in the bar
        /// `window_menu` or `help_menu`.
        #[reflect(length(1..=KIND_MAX_BYTES))]
        pub kind: Option<String>,
        /// Its words.
        #[reflect(length(0..=WORDS_MAX_BYTES))]
        pub words: String,
        /// Whether a `tick` is ticked.
        pub on: bool,
        /// Whether it shows greyed, never chosen.
        pub greyed: bool,
        /// Its shortcut, as `Shift+Meta+KeyS` (the place of the key; on macOS, its letter) or
        /// `Meta+s` (the sign typed). Windows shows `Ctrl`, `Shift` and `Alt`, never `Meta`.
        #[reflect(length(1..=KEYS_MAX_BYTES))]
        pub keys: Option<String>,
    }

    /// The rows `args` give.
    fn rows_of(args: &[RowArg]) -> Result<Vec<MenuRow>, CommandError> {
        args.iter()
            .map(|row| {
                let kind = match &row.kind {
                    None => MenuRowKind::Action,
                    Some(kind) => MenuRowKind::of_name(kind, row.on).ok_or_else(|| {
                        CommandError::new(
                            ROWS_INVALID,
                            t3dd_base::message!("the row {id} is of no known kind", id = row.id;
                                hint = "give action, tick, separator, heading, menu, window_menu or help_menu"),
                        )
                    })?,
                };
                Ok(MenuRow {
                    id: row.id,
                    under: row.under,
                    kind,
                    words: row.words.clone(),
                    greyed: row.greyed,
                    keys: row.keys.clone(),
                    picture: None,
                })
            })
            .collect()
    }

    /// A row of a menu, as it is said.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.menu_row_said", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Row {
        /// Its number.
        pub id: u32,
        /// The number of the menu it hangs from; absent at the top.
        pub under: Option<u32>,
        /// Its kind, as `system_ui.app_menu.set` takes it.
        #[reflect(trusted)]
        pub kind: String,
        /// Its words.
        pub words: String,
        /// Whether a `tick` is ticked.
        pub on: bool,
        /// Whether it is greyed.
        pub greyed: bool,
        /// Its shortcut.
        pub keys: Option<String>,
    }

    fn said(rows: &[MenuRow]) -> Vec<Row> {
        rows.iter()
            .map(|row| Row {
                id: row.id,
                under: row.under,
                kind: row.kind.name().to_owned(),
                words: row.words.clone(),
                on: row.kind == MenuRowKind::Tick(true),
                greyed: row.greyed,
                keys: row.keys.clone(),
            })
            .collect()
    }

    /// The rows of the bar of menus.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.app_menu_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct AppMenu {
        /// Whether the system shows them now: in its bar, or behind the icon of a window.
        pub shown: bool,
        /// The window they are asked or open over, as `window.list` writes it; absent when closed. The
        /// bar of macOS does not say it.
        #[reflect(trusted)]
        pub open_in: Option<String>,
        /// The rows asked; none, and the bar is the system's.
        pub rows: Vec<Row>,
    }

    /// The bar of menus of the application: the rows asked, and whether the system shows them.
    #[command(name = "system_ui.app_menu.get", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn system_ui_app_menu_get(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<AppMenu, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| AppMenu {
            shown: state.ui.app_menu_shown(),
            open_in: state.ui.app_menu_window().map(|window| window.to_string()),
            rows: state
                .ui
                .app_menu()
                .map_or_else(Vec::new, |rows| said(&rows)),
        })
    }

    /// The arguments of `system_ui.app_menu.set`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.app_menu_set_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct AppMenuSetArgs {
        /// The rows of the bar, the menus at the top; none gives back the bar of before.
        #[reflect(length(0..=ROWS_MOST))]
        pub rows: Vec<RowArg>,
    }

    impl AppMenuSetArgs {
        fn rows(&self) -> Result<Option<Vec<MenuRow>>, CommandError> {
            if self.rows.is_empty() {
                return Ok(None);
            }
            rows_of(&self.rows).map(Some)
        }
    }

    /// What `system_ui.app_menu.set` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.app_menu_set_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct AppMenuSetResult {
        /// The rows asked before the call, which the same command gives back; none, and the bar was
        /// the system's.
        pub before: Vec<Row>,
    }

    /// Show rows in the bar of menus of the application, or give back the bar of before.
    ///
    /// Under Windows they open from the icon at the left of a header, or by `system_ui.app_menu.open`.
    ///
    /// The whole table each time: the same rows in the same order, with the same shortcuts, write only
    /// what changed; another shortcut makes the bar again. Applied by the main thread at its next turn;
    /// `system_ui.app_menu.get` says when it shows.
    #[command(
        name = "system_ui.app_menu.set",
        effect = control,
        scope = global,
        errors(UNAVAILABLE, ROWS_INVALID),
        example(args = "{\"rows\":[{\"id\":1,\"kind\":\"menu\",\"words\":\"File\"},{\"id\":2,\"under\":1,\"words\":\"Save\",\"keys\":\"Meta+KeyS\"}]}"),
    )]
    fn system_ui_app_menu_set(
        args: &AppMenuSetArgs,
        result: &mut AppMenuSetResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let rows = args.rows()?;
        let before = ctx
            .with_module_state::<SystemUiState, _>(|state| state.ui.set_app_menu(rows))?
            .map_err(CommandError)?;
        result.before = before.map_or_else(Vec::new, |rows| said(&rows));
        Ok(Applied::Done)
    }

    /// What `system_ui.app_menu.set` would ask: the rows checked, nothing asked.
    #[plan]
    fn system_ui_app_menu_set_plan(
        args: &AppMenuSetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let rows = args.rows()?;
        ctx.with_module_state::<SystemUiState, _>(|state| {
            state.ui.checked_app_menu(rows.as_deref())
        })?
        .map_err(CommandError)?;
        let summary = if rows.is_some() {
            "the bar of menus would show the rows"
        } else {
            "the bar of menus of before would come back"
        };
        Ok(planned(summary))
    }

    /// The arguments of `system_ui.app_menu.open`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.app_menu_open_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct AppMenuOpenArgs {
        /// The window, as `window.list` writes it.
        #[reflect(length(1..=WINDOW_MAX_BYTES))]
        pub window: String,
    }

    /// Open the menu of the application over a window, as a click on its icon does (Windows).
    ///
    /// The menu before, if any, closes. Applied by the main thread at its next turn:
    /// `system_ui.app_menu.get` says the window it is open over and its rows, `system_ui.menu.simulate`
    /// chooses one, `system_ui.app_menu.close` closes it. Refused under macOS, whose bar is always shown.
    #[command(
        name = "system_ui.app_menu.open",
        effect = control,
        scope = global,
        errors(UNAVAILABLE, MENU_UNKNOWN, MENU_WINDOW_HELD),
        example(args = "{\"window\":\"0v1\"}"),
    )]
    fn system_ui_app_menu_open(
        args: &AppMenuOpenArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let window = window_of(&args.window)?;
        ctx.with_module_state::<SystemUiState, _>(|state| state.ui.open_app_menu(window))?
            .map_err(CommandError)?;
        Ok(Applied::Done)
    }

    /// What `system_ui.app_menu.open` would open: the rows and the window checked.
    #[plan]
    fn system_ui_app_menu_open_plan(
        args: &AppMenuOpenArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let window = window_of(&args.window)?;
        ctx.with_module_state::<SystemUiState, _>(|state| {
            state.ui.checked_app_menu_opening(window)
        })?
        .map_err(CommandError)?;
        Ok(planned(
            "the menu of the application would open over the window",
        ))
    }

    /// Close the menu of the application open over a window, without a choice; nothing when none is.
    #[command(
        name = "system_ui.app_menu.close",
        effect = control,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn system_ui_app_menu_close(
        _args: &NoArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        ctx.with_module_state::<SystemUiState, _>(|state| state.ui.close_app_menu())?;
        Ok(Applied::Done)
    }

    /// What `system_ui.app_menu.close` would close.
    #[plan]
    fn system_ui_app_menu_close_plan(
        _args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(planned(
            "the menu of the application would close without a choice",
        ))
    }

    /// The arguments of `system_ui.context_menu.create`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.context_menu_create_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ContextMenuCreateArgs {
        /// The window, as `window.list` writes it.
        #[reflect(length(1..=WINDOW_MAX_BYTES))]
        pub window: String,
        /// The left of the place it opens under, in pixels from the left of the window.
        pub left_px: f64,
        /// Its top, in pixels from the top of the window.
        pub top_px: f64,
        /// Its width; 0 for a menu at a point.
        pub width_px: f64,
        /// Its height; 0 for a menu at a point.
        pub height_px: f64,
        /// The rows of the menu.
        #[reflect(length(1..=ROWS_MOST))]
        pub rows: Vec<RowArg>,
    }

    impl ContextMenuCreateArgs {
        fn anchor_px(&self) -> Rect {
            Rect {
                left: self.left_px,
                top: self.top_px,
                width: self.width_px,
                height: self.height_px,
            }
        }
    }

    /// What `system_ui.context_menu.create` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.context_menu_create_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ContextMenuCreateResult {
        /// The number of the request, which the other commands name; absent when nothing opens.
        pub request: Option<u64>,
        /// `system`: the menu of the system opens; `absent`: this system has none, and the interface
        /// opens its own.
        #[reflect(trusted)]
        pub path: String,
        /// Why it is absent.
        #[reflect(trusted)]
        pub reason: Option<String>,
    }

    /// Open a menu of the system over a window, under a point or a rectangle.
    ///
    /// The menu before, if any, closes. Applied by the main thread at its next turn;
    /// `system_ui.context_menu.wait` gives the row chosen. Where the system has no such menu, the
    /// answer says `absent` and its reason.
    #[command(
        name = "system_ui.context_menu.create",
        effect = control,
        scope = global,
        errors(UNAVAILABLE, ROWS_INVALID, MENU_WINDOW_HELD),
        example(args = "{\"window\":\"0v1\",\"left_px\":40,\"top_px\":60,\"rows\":[{\"id\":1,\"words\":\"Copy\"}]}"),
    )]
    fn system_ui_context_menu_create(
        args: &ContextMenuCreateArgs,
        result: &mut ContextMenuCreateResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let (window, rows) = (window_of(&args.window)?, rows_of(&args.rows)?);
        *result = ctx.with_module_state::<SystemUiState, _>(|state| {
            if !state.ui.context_menu_available() {
                return Ok(ContextMenuCreateResult {
                    request: None,
                    path: path_name(false).to_owned(),
                    reason: Some(UNAVAILABLE.as_str().to_owned()),
                });
            }
            let request = state
                .ui
                .open_context_menu(window, args.anchor_px(), rows)
                .map_err(CommandError)?;
            Ok::<_, CommandError>(ContextMenuCreateResult {
                request: Some(request),
                path: path_name(true).to_owned(),
                reason: None,
            })
        })??;
        Ok(Applied::Done)
    }

    /// What `system_ui.context_menu.create` would open: the rows and the window checked.
    #[plan]
    fn system_ui_context_menu_create_plan(
        args: &ContextMenuCreateArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let (window, rows) = (window_of(&args.window)?, rows_of(&args.rows)?);
        let opens = ctx.with_module_state::<SystemUiState, _>(|state| {
            if !state.ui.context_menu_available() {
                return Ok(false);
            }
            state
                .ui
                .checked_context_menu(window, args.anchor_px(), &rows)
                .map(|()| true)
                .map_err(CommandError)
        })??;
        Ok(planned(if opens {
            "the menu would open over the window"
        } else {
            "nothing would open: this system has no menu of its own here"
        }))
    }

    /// A menu of the right click that waits for its answer.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.context_menu_said", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ContextMenu {
        /// The number of its request.
        pub request: u64,
        /// Its window, as `window.list` writes it.
        #[reflect(trusted)]
        pub window: String,
        /// Whether it is open; else the main thread has not opened it yet.
        pub open: bool,
        /// Its rows.
        pub rows: Vec<Row>,
    }

    /// What `system_ui.context_menu.list` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.context_menu_list_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ContextMenuList {
        /// The menus that wait for an answer: one at most, a new one closes the one before.
        pub menus: Vec<ContextMenu>,
    }

    /// The menu of the right click that waits for an answer: its request, its window, its rows.
    ///
    /// `system_ui.menu.simulate` chooses one of these rows, and `system_ui.context_menu.destroy` closes
    /// the menu.
    #[command(name = "system_ui.context_menu.list", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn system_ui_context_menu_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ContextMenuList, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| ContextMenuList {
            menus: state
                .ui
                .waiting_context_menu()
                .into_iter()
                .map(|menu| ContextMenu {
                    request: menu.request,
                    window: menu.window.to_string(),
                    open: menu.state == ContextMenuState::Open,
                    rows: said(&menu.rows),
                })
                .collect(),
        })
    }

    /// The arguments of `system_ui.context_menu.wait`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.context_menu_wait_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ContextMenuWaitArgs {
        /// The request, as `system_ui.context_menu.create` gave it.
        pub request: u64,
        /// How long the wait lasts at most, in milliseconds; at most `system_ui.menu.wait_max_ms`.
        /// 0 answers at once.
        pub timeout_ms: u32,
    }

    /// What `system_ui.context_menu.wait` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.context_menu_wait_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ContextMenuWaitResult {
        /// `chosen`, `dismissed`, or `pending` when the delay passed first.
        #[reflect(trusted)]
        pub state: String,
        /// The number of the row chosen.
        pub row: Option<u32>,
    }

    /// Wait until a menu of the right click closes, at most a delay; answers the row chosen.
    ///
    /// A background job, never on a thread of the image. The delay passed is an answer (`pending`),
    /// not a failure: ask again.
    #[command(
        name = "system_ui.context_menu.wait",
        effect = observe,
        phase = background,
        scope = global,
        priority = interactive,
        prepared_at_boundary = context_menu_wait_prepare,
        errors(MENU_UNKNOWN),
        example(args = "{\"request\":\"1\",\"timeout_ms\":1000}"),
    )]
    fn system_ui_context_menu_wait(
        args: &ContextMenuWaitArgs,
        result: &mut ContextMenuWaitResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let state = match WaitJob::<MenuShared>::step(ctx, args.request, args.timeout_ms) {
            WaitStep::Again => return Ok(JobStep::Continue),
            WaitStep::Over(state) => state,
            WaitStep::Unknown => return Err(CommandError(unknown_request())),
        };
        state.name().clone_into(&mut result.state);
        result.row = match state {
            ContextMenuState::Chosen(row) => Some(row),
            _ => None,
        };
        Ok(JobStep::Done)
    }

    fn context_menu_wait_prepare(
        _args: &ContextMenuWaitArgs,
        _result: &mut ContextMenuWaitResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| {
            Prepared::Job(Box::new(WaitJob::new(&state.ui.menus, &state.ui.shared)))
        })
    }

    /// The arguments of `system_ui.context_menu.destroy`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.context_menu_destroy_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ContextMenuDestroyArgs {
        /// The request, as `system_ui.context_menu.create` gave it.
        pub request: u64,
    }

    /// Close a menu of the right click without a choice; nothing when it is closed already.
    #[command(
        name = "system_ui.context_menu.destroy",
        effect = control,
        scope = global,
        idempotent,
        errors(MENU_UNKNOWN),
        example(args = "{\"request\":\"1\"}"),
    )]
    fn system_ui_context_menu_destroy(
        args: &ContextMenuDestroyArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        ctx.with_module_state::<SystemUiState, _>(|state| {
            state.ui.close_context_menu(args.request)
        })?
        .map_err(CommandError)?;
        Ok(Applied::Done)
    }

    /// What `system_ui.context_menu.destroy` would close.
    #[plan]
    fn system_ui_context_menu_destroy_plan(
        args: &ContextMenuDestroyArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| state.ui.context_menu(args.request))?
            .ok_or_else(|| CommandError(unknown_request()))?;
        Ok(planned("the menu would close without a choice"))
    }

    /// The arguments of `system_ui.menu.simulate`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.menu_simulate_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct MenuSimulateArgs {
        /// The row to choose.
        pub row: u32,
        /// The request of a menu of the right click that waits; absent, the bar.
        pub request: Option<u64>,
    }

    /// Choose a row of the bar, or of a menu of the right click, as a person does.
    ///
    /// The choice goes to the interface by the same way, and says that a command made it. A greyed row
    /// is refused, as the system refuses it to a person; the menu closes.
    #[command(
        name = "system_ui.menu.simulate",
        effect = control,
        scope = global,
        errors(UNAVAILABLE, MENU_UNKNOWN),
        example(args = "{\"row\":2}"),
    )]
    fn system_ui_menu_simulate(
        args: &MenuSimulateArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        ctx.with_module_state::<SystemUiState, _>(|state| {
            state.ui.choose_menu_row(args.request, args.row)
        })?
        .map_err(CommandError)?;
        Ok(Applied::Done)
    }

    /// What `system_ui.menu.simulate` would choose.
    #[plan]
    fn system_ui_menu_simulate_plan(
        args: &MenuSimulateArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| {
            state.ui.checked_choice(args.request, args.row)
        })?
        .map_err(CommandError)?;
        Ok(planned("the row would be chosen"))
    }

    /// A row of the bar of menus was chosen.
    ///
    /// Its words: the number of the row, then who chose it: 0 a person, 1 a command.
    #[event_topic(name = "system_ui.app_menu.chosen")]
    pub(crate) type BarChosen;

    /// A row of a menu of the right click was chosen; the menu is closed.
    ///
    /// Its words: the request, the number of the row, then who chose it: 0 a person, 1 a command.
    #[event_topic(name = "system_ui.context_menu.chosen")]
    pub(crate) type ContextChosen;

    /// A menu of the right click closed without a choice.
    ///
    /// Its word: the request.
    #[event_topic(name = "system_ui.context_menu.dismissed")]
    pub(crate) type ContextDismissed;
}

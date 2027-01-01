//! The commands of the domain `system_ui` and its event.

pub(crate) use set::{
    BUTTONS_CHANGED, EXIT_GIVEN_UP, SET, WINDOW_MAX_BYTES, WindowArgs, file_dialog_path,
    notification_path, path_name, planned, window_of,
};

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use core::sync::atomic::{AtomicU64, Ordering};

    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan,
    };
    use t3dd_math::Rect;
    use t3dd_platform::{DrawnButton, SystemButtonsRow, WindowButton, WindowId};

    use crate::codes::{HEADER_NOT_OWN, ROW_INVALID, UNAVAILABLE};
    use crate::module::SystemUiState;
    use crate::notification::NotificationRefusal;
    use crate::state::{DrawnButtons, ExitAsked, SystemUi};

    /// Read from `t3dd_base::RAW_HANDLE_TEXT_BYTES`: the longest identifier of a window.
    pub(crate) const WINDOW_MAX_BYTES: u32 =
        t3dd_base::exact_u32_of_usize(t3dd_base::RAW_HANDLE_TEXT_BYTES);

    /// Fixed (format): the way a thing of the system takes, in a command: `system` where it is
    /// served, else `absent`.
    pub(crate) const fn path_name(served: bool) -> &'static str {
        if served { "system" } else { "absent" }
    }

    /// Fixed (format): the way a box of files or a surface takes, in a command: `system` where it is
    /// served, else `blocked`: the engine shows none in its place.
    pub(crate) const fn file_dialog_path(served: bool) -> &'static str {
        if served { "system" } else { "blocked" }
    }

    /// Fixed (format): the way a surface takes, in a command: a window of the `system`;
    /// `inside_window`, where the interface has to draw it; or `blocked`.
    fn popup_path(ui: &SystemUi) -> &'static str {
        if ui.popup_inside_window() {
            "inside_window"
        } else {
            file_dialog_path(ui.popup_available())
        }
    }

    /// Fixed (format): the way a notification takes, in a command: `system`, or `refused` for `why`: the
    /// engine draws none in its place.
    pub(crate) const fn notification_path(why: Option<NotificationRefusal>) -> &'static str {
        if why.is_none() { "system" } else { "refused" }
    }

    /// The plan of a command, which `summary` says whole.
    pub(crate) fn planned(summary: &str) -> Plan {
        Plan {
            summary: summary.to_owned(),
            ..Plan::default()
        }
    }

    /// An exit from the full screen a command asked, not finished yet.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.exit_asked", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ExitEntry {
        /// The window, as `window.list` writes it.
        #[reflect(trusted)]
        pub window: String,
        /// The times it was sent to the system; 0 while it waits for the end of the entry.
        pub sends: u64,
        /// The instant it is looked at again, in nanoseconds of the clock of the engine; absent
        /// while it waits for the end of the entry.
        pub due_at_ns: Option<u64>,
    }

    /// What `system_ui.status` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.status_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Status {
        /// Whether this system is served whole: a window may be created with `header: own`. Where it
        /// is not, a menu, an alert or a surface may be all the same: read its own field.
        pub available: bool,
        /// Why it is not; absent when it is.
        #[reflect(trusted)]
        pub reason: Option<String>,
        /// Who draws the buttons of a window whose header is `own`: `system`, `interface`,
        /// `per_window` where each window says it (`system_ui.buttons.get`), or `absent` where no such
        /// window is made.
        #[reflect(trusted)]
        pub buttons: String,
        /// The menu of a window a press on a header opens: `system`; `absent` where the system, or the
        /// manager of its windows, has none; `unknown` before a window with such a header opened.
        #[reflect(trusted)]
        pub window_menu: String,
        /// Where the thread that follows the choices of the desktop is, under Linux: `not_asked`,
        /// `followed` or `refused` (`system_ui.desktop.get` says why); absent elsewhere.
        #[reflect(trusted)]
        pub desktop_follower: Option<String>,
        /// The presses of a header the system refused: a move, a resize, the menu of the window.
        pub header_presses_refused: u64,
        /// The code of the last one: `window.menu_unavailable` where the system has no such menu.
        #[reflect(trusted)]
        pub header_press_refusal: Option<String>,
        /// The way the menus of the application take: `system`, or `absent` where they are not served.
        #[reflect(trusted)]
        pub app_menu: String,
        /// Whether the system shows our rows: in its bar, or behind the icon.
        pub app_menu_shown: bool,
        /// Whether they open from an icon the interface draws at the left of its header (Windows);
        /// else from the bar of the system.
        pub app_menu_behind_icon: bool,
        /// The way a menu of the right click takes: `system`, or `absent` where it is not served.
        #[reflect(trusted)]
        pub context_menu: String,
        /// How long the menus of the system held the main thread, in milliseconds: those of the right
        /// click, that of the application behind its icon, and those of the bar of macOS.
        pub context_menu_held_ms: u64,
        /// The rows chosen that nobody read in time, gone past `system_ui.menu.choices_max`.
        pub menu_choices_lost: u64,
        /// The way an alert takes: `system`, or `absent` where the interface shows its own dialog, as it
        /// always does under Windows for one a person alone may answer.
        #[reflect(trusted)]
        pub alert: String,
        /// The alerts that wait for an answer.
        pub alerts_waiting: u32,
        /// Whether the program that hosts the engine, the editor, shows a box of its own, or is about to:
        /// the next alerts and boxes of files wait for it to close.
        pub boxes_held: bool,
        /// The way a box of files takes: `system`, or `blocked` where there is none to show.
        #[reflect(trusted)]
        pub file_dialog: String,
        /// Why it is blocked; absent when it is not.
        #[reflect(trusted)]
        pub file_dialog_reason: Option<String>,
        /// Under Linux, what the last box of files was asked of: `portal`, the desktop, or `zenity`,
        /// the program; absent before the first one, and on the other systems.
        #[reflect(trusted)]
        pub file_dialog_way: Option<String>,
        /// The boxes of files that wait for an answer.
        pub file_dialogs_waiting: u32,
        /// The way a notification takes: `system`, or `refused`; `system_ui.notification.status` says why.
        #[reflect(trusted)]
        pub notification: String,
        /// The notifications that wait for a person.
        pub notifications_waiting: u32,
        /// The way a surface raised over a window takes: `system`; `inside_window` where the system puts
        /// no window over another, and the interface has to draw it inside its window (Wayland); or `blocked`
        /// where the engine raises none yet.
        #[reflect(trusted)]
        pub popup: String,
        /// The surfaces raised.
        pub popups_open: u32,
        /// The hidden windows kept for the next ones.
        pub popup_pool_windows: u32,
        /// What the images of those hidden windows take, estimated.
        pub popup_pool_bytes: u64,
        /// Those of the hidden windows that still hold a surface: each keeps one thread of presentation
        /// asleep until `system_ui.popup.keep_ms`.
        pub popup_pool_threads: u32,
        /// The windows made while the whole pool was in use (`system_ui.popup.pool`).
        pub popups_created_beyond_pool: u64,
        /// Who draws the bubbles of help: `system`, or `interface` where the system has none.
        #[reflect(trusted)]
        pub tooltip: String,
        /// The bubbles asked of the system.
        pub tooltips: u32,
        /// The rows the system refused, or moved the buttons off.
        pub buttons_unplaced: u64,
        /// The full screens in which the header could not be held.
        pub full_screen_unheld: u64,
        /// The full screens in which the title bar of the system stayed after every call the
        /// pointer may make.
        pub full_screen_bar_not_hidden: u64,
        /// The windows of the title bar of the system taken off the screen after a full screen.
        pub full_screen_bar_windows_put_away: u64,
        /// The full screens after which the content of that title bar was in a window neither ours
        /// nor its own.
        pub full_screen_bar_in_another_window: u64,
        /// The looks at a window while it leaves the full screen; an exit that never ends makes it
        /// grow.
        pub full_screen_exit_mask_reads: u64,
        /// The exits asked during an entry, kept until it ended.
        pub full_screen_exit_requests_kept: u64,
        /// The entries into the full screen the system refused or took no notice of, asked again.
        pub full_screen_entries_ignored: u64,
        /// The entries into the full screen the system never took.
        pub full_screen_entries_given_up: u64,
        /// The exits the system took no notice of, sent again.
        pub full_screen_exits_ignored: u64,
        /// The exits from the full screen the system never took.
        pub full_screen_exits_given_up: u64,
        /// The exits from the full screen asked and not finished.
        pub full_screen_exits_asked: Vec<ExitEntry>,
    }

    /// Fixed (format): who draws the buttons of a window whose header is ours, in a command.
    fn buttons_path(ui: &SystemUi) -> &'static str {
        if cfg!(windows) {
            "per_window"
        } else if ui.draws_buttons() {
            "interface"
        } else {
            path_name(ui.available())
        }
    }

    /// Fixed (format): the way the menu of a window takes, in a command.
    fn window_menu_path(ui: &SystemUi) -> &'static str {
        ui.window_menu_available().map_or("unknown", path_name)
    }

    /// What the status says of an exit asked.
    fn exit_entry((window, exit): &(WindowId, ExitAsked)) -> ExitEntry {
        ExitEntry {
            window: window.to_string(),
            sends: exit.sends,
            due_at_ns: exit.due.map(|due| due.0),
        }
    }

    /// The headers, the surfaces and the menus of the interface; the boxes of the system.
    ///
    /// Served or not; then what did not go as asked.
    #[command(name = "system_ui.status", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn system_ui_status(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<Status, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| {
            let counts = &state.ui.shared.counts;
            let count = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
            let served = state.ui.header_available();
            let popups = state.ui.popups.state();
            let no_file_dialog = state.ui.file_dialogs_refusal();
            Status {
                available: served,
                reason: (!served).then(|| UNAVAILABLE.as_str().to_owned()),
                buttons: buttons_path(&state.ui).to_owned(),
                window_menu: window_menu_path(&state.ui).to_owned(),
                desktop_follower: cfg!(target_os = "linux")
                    .then(|| state.ui.desktop().source.name().to_owned()),
                header_presses_refused: count(&counts.presses_refused),
                header_press_refusal: state
                    .ui
                    .shared
                    .press_refused()
                    .map(|code| code.as_str().to_owned()),
                app_menu: path_name(state.ui.app_menu_available()).to_owned(),
                app_menu_shown: state.ui.app_menu_shown(),
                app_menu_behind_icon: state.ui.app_menu_behind_icon(),
                context_menu: path_name(state.ui.context_menu_available()).to_owned(),
                context_menu_held_ms: state.ui.menus.held_ms(),
                menu_choices_lost: state.ui.menus.choices_lost(),
                alert: path_name(state.ui.alert_available(false)).to_owned(),
                alerts_waiting: state.ui.alerts.waiting(),
                boxes_held: state.ui.shared.boxes_held.load(Ordering::Acquire),
                file_dialog: file_dialog_path(no_file_dialog.is_none()).to_owned(),
                file_dialog_reason: no_file_dialog.map(|code| code.as_str().to_owned()),
                file_dialog_way: state.ui.shared.file_box_way().map(str::to_owned),
                file_dialogs_waiting: state.ui.file_dialogs.waiting(),
                notification: notification_path(state.ui.notification_blocked()).to_owned(),
                notifications_waiting: state.ui.notifications.asked.waiting(),
                popup: popup_path(&state.ui).to_owned(),
                popups_open: t3dd_base::saturated_u32(popups.open.len()),
                popup_pool_windows: t3dd_base::saturated_u32(popups.pool.len()),
                popup_pool_bytes: popups.pool_bytes(),
                popup_pool_threads: state.ui.surfaces_held(&popups),
                popups_created_beyond_pool: popups.beyond_pool,
                tooltip: crate::TipPath::HERE.name().to_owned(),
                tooltips: t3dd_base::saturated_u32(state.ui.tips.count()),
                buttons_unplaced: count(&counts.unplaced),
                full_screen_unheld: count(&counts.unheld),
                full_screen_bar_not_hidden: count(&counts.bar_not_hidden),
                full_screen_bar_windows_put_away: count(&counts.bar_windows_put_away),
                full_screen_bar_in_another_window: count(&counts.bar_in_another_window),
                full_screen_exit_mask_reads: count(&counts.exit_mask_reads),
                full_screen_exit_requests_kept: count(&counts.exit_requests_kept),
                full_screen_entries_ignored: count(&counts.entries_ignored),
                full_screen_entries_given_up: count(&counts.entries_given_up),
                full_screen_exits_ignored: count(&counts.exits_ignored),
                full_screen_exits_given_up: count(&counts.exits_given_up),
                full_screen_exits_asked: state.ui.shared.exits().iter().map(exit_entry).collect(),
            }
        })
    }

    /// The arguments of the commands that name one window.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.window_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct WindowArgs {
        /// The window, as `window.list` writes it.
        #[reflect(length(1..=WINDOW_MAX_BYTES))]
        pub window: String,
    }

    /// The row the buttons are centred in, in points from the window's top-left corner.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.buttons_row", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Row {
        /// Its top.
        pub top_pt: f64,
        /// Its height.
        pub height_pt: f64,
        /// The margin of the first button from the side the title starts at: the right one in a
        /// language written from right to left.
        pub left_pt: f64,
    }

    impl Row {
        fn of(row: SystemButtonsRow) -> Self {
            Self {
                top_pt: row.top_pt,
                height_pt: row.height_pt,
                left_pt: row.left_pt,
            }
        }
    }

    /// The numbers of `rect`: left, top, width, height.
    fn numbers(rect: Rect) -> Vec<f64> {
        rect.parts().to_vec()
    }

    /// The window `text` names: a text that does not read as one is a bad argument.
    pub(crate) fn window_of(text: &str) -> Result<WindowId, CommandError> {
        WindowId::parse(text).map_err(|_| {
            CommandError::new(
                t3dd_command::codes::INVALID_ARGUMENTS,
                t3dd_base::message!("the argument window is not what the command takes"),
            )
        })
    }

    /// One button the interface draws.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.drawn_button", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Drawn {
        /// `close`, `minimize` or `maximize`.
        #[reflect(trusted)]
        pub button: String,
        /// The end of the header it is on: `left` or `right`.
        #[reflect(trusted)]
        pub side: String,
        /// Its rectangle, in points: left, top, width, height.
        pub rect_pt: Vec<f64>,
        /// Whether it is under the pointer.
        pub hovered: bool,
        /// Whether it is held down.
        pub pressed: bool,
        /// Whether it gives the window back rather than maximising it.
        pub restores: bool,
    }

    impl Drawn {
        fn of(drawn: &DrawnButtons, one: &DrawnButton) -> Self {
            Self {
                button: one.button.name().to_owned(),
                side: one.side.name().to_owned(),
                rect_pt: numbers(one.rect_pt),
                hovered: drawn.hovered == Some(one.button),
                pressed: drawn.pressed == Some(one.button),
                restores: drawn.restores && one.button == WindowButton::Maximize,
            }
        }
    }

    /// What `system_ui.buttons.get` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.buttons_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Buttons {
        /// Where they are: `placed` on the row, `full_screen` on the row in full screen, `system`
        /// where the system puts them, `none`, or `unplaced` when the system refused the row.
        #[reflect(trusted)]
        pub placement: String,
        /// The rectangle of the three on the row, in points: left, top, width, height; absent when
        /// they are on both ends of it.
        pub rect_pt: Option<Vec<f64>>,
        /// The same in pixels.
        pub rect_px: Option<Vec<f64>>,
        /// The row asked; absent when the buttons are left to the system.
        pub row: Option<Row>,
        /// The rows the system refused in this window.
        pub unplaced: u32,
        /// The title bar of the system in full screen: `hidden`, `not_found` or `in_window`.
        #[reflect(trusted)]
        pub bar: Option<String>,
        /// Whether close and zoom show their signs, in full screen.
        pub signs_shown: bool,
        /// The buttons the interface draws, from left to right; none where the system draws them.
        pub drawn: Vec<Drawn>,
        /// Whether those buttons are drawn for a window with the focus.
        pub focused: Option<bool>,
        /// Why the interface draws them: `system_has_none`, `chosen` (`system_ui.buttons.drawn_by`),
        /// `image_opaque`, `full_screen` or `system_refused`; absent where the system does.
        #[reflect(trusted)]
        pub interface_because: Option<String>,
    }

    /// The three buttons of the system in a window: where they are, and the row asked.
    #[command(
        name = "system_ui.buttons.get",
        effect = observe,
        scope = global,
        idempotent,
        example(args = "{\"window\":\"0v1\"}"),
    )]
    fn system_ui_buttons_get(
        args: &WindowArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Buttons, CommandError> {
        let window = window_of(&args.window)?;
        ctx.with_module_state::<SystemUiState, _>(|state| {
            state.ui.known(window).map_err(CommandError)?;
            let said = state.ui.buttons(window);
            Ok(Buttons {
                placement: said.place.name().to_owned(),
                rect_pt: said.rect_pt.map(numbers),
                rect_px: said.rect_px().map(numbers),
                row: state.ui.shared.row(window).map(Row::of),
                unplaced: said.unplaced,
                bar: said.bar.map(|bar| bar.name().to_owned()),
                signs_shown: state.ui.shared.signs(window),
                drawn: said.drawn.map_or_else(Vec::new, |drawn| {
                    let buttons = drawn.buttons.iter().flatten();
                    buttons.map(|one| Drawn::of(&drawn, one)).collect()
                }),
                focused: said.drawn.map(|drawn| drawn.focused),
                interface_because: said.interface_because.map(|why| why.name().to_owned()),
            })
        })?
    }

    /// The arguments of `system_ui.buttons.set`: a window, and a row or none of its three numbers.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.buttons_set_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct SetArgs {
        /// The window, as `window.list` writes it; its header is `own`.
        #[reflect(length(1..=WINDOW_MAX_BYTES))]
        pub window: String,
        /// The top of the row, in points from the top of the window.
        pub top_pt: Option<f64>,
        /// The height of the row, in points: the buttons are centred in it.
        pub height_pt: Option<f64>,
        /// The margin of the first button from the side the title starts at, in points.
        pub left_pt: Option<f64>,
    }

    impl SetArgs {
        /// The window and the row asked, checked against `ui`.
        fn checked(
            &self,
            ui: &SystemUi,
        ) -> Result<(WindowId, Option<SystemButtonsRow>), CommandError> {
            let window = window_of(&self.window)?;
            let row = match (self.top_pt, self.height_pt, self.left_pt) {
                (Some(top_pt), Some(height_pt), Some(left_pt)) => Some(SystemButtonsRow {
                    top_pt,
                    height_pt,
                    left_pt,
                }),
                (None, None, None) => None,
                _ => {
                    return Err(CommandError::new(
                        ROW_INVALID,
                        t3dd_base::message!("a part of the row of the buttons is missing";
                            hint = "give top_pt, height_pt and left_pt, or none of them"),
                    ));
                }
            };
            ui.checked_row(window, row).map_err(CommandError)?;
            Ok((window, row))
        }
    }

    /// What `system_ui.buttons.set` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.buttons_set_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct SetResult {
        /// The row asked before the call, which the same command gives back; absent when the
        /// buttons were left to the system.
        pub before: Option<Row>,
    }

    /// Place the three buttons of the system in a row of the header, or leave them to the system.
    ///
    /// Without a row, they go back where the system puts them. Applied by the main thread at its
    /// next turn; `system_ui.buttons.get` says what the system did. The answer gives the row
    /// before.
    #[command(
        name = "system_ui.buttons.set",
        effect = control,
        scope = global,
        errors(UNAVAILABLE, ROW_INVALID, HEADER_NOT_OWN),
        example(args = "{\"window\":\"0v1\",\"top_pt\":8,\"height_pt\":28,\"left_pt\":14}"),
    )]
    fn system_ui_buttons_set(
        args: &SetArgs,
        result: &mut SetResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        result.before = ctx
            .with_module_state::<SystemUiState, _>(|state| {
                let (window, row) = args.checked(&state.ui)?;
                state.ui.set_row(window, row).map_err(CommandError)
            })??
            .map(Row::of);
        Ok(Applied::Done)
    }

    /// What `system_ui.buttons.set` would ask: the row checked, nothing asked.
    #[plan]
    fn system_ui_buttons_set_plan(
        args: &SetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let (_, row) =
            ctx.with_module_state::<SystemUiState, _>(|state| args.checked(&state.ui))??;
        Ok(planned(if row.is_some() {
            "the buttons of the system would be centred in the row"
        } else {
            "the buttons would go back where the system puts them"
        }))
    }

    /// One zone of a header, as `system_ui.header.get` says it.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.header_zone", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Zone {
        /// `content`, `drag` or `window_menu`.
        #[reflect(trusted)]
        pub part: String,
        /// Its rectangle in pixels: left, top, width, height.
        pub rect_px: Vec<f64>,
    }

    /// What `system_ui.header.get` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.header_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Header {
        /// The zones in place; where two cover each other, the last one wins.
        pub zones: Vec<Zone>,
        /// The menu of the window a press on it opens, as `system_ui.status` says it.
        #[reflect(trusted)]
        pub window_menu: String,
        /// The most zones a map of this header holds.
        pub zones_max: u32,
        /// The maps put in place.
        pub publishes: u64,
        /// The maps deferred to the next image.
        pub publish_deferred: u64,
        /// The rectangle of the three buttons, in pixels, that the header keeps free.
        pub rect_px: Option<Vec<f64>>,
        /// The band to keep free above the header in full screen, in points.
        pub top_band_pt: f64,
        /// Who leaves it: `system`, `reserved` by us, `unknown` or `none`.
        #[reflect(trusted)]
        pub top_band_source: String,
        /// What the interface paints it with: `black` or `header`.
        #[reflect(trusted)]
        pub top_band_fill: String,
    }

    /// The header of a window: its zones, the place of the buttons, the band above it.
    ///
    /// The zones are written by who draws the header alone, never by a command.
    #[command(
        name = "system_ui.header.get",
        effect = observe,
        scope = global,
        idempotent,
        example(args = "{\"window\":\"0v1\"}"),
    )]
    fn system_ui_header_get(
        args: &WindowArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Header, CommandError> {
        let window = window_of(&args.window)?;
        ctx.with_module_state::<SystemUiState, _>(|state| {
            state.ui.known(window).map_err(CommandError)?;
            let said = state.ui.buttons(window);
            let mut header = Header {
                window_menu: window_menu_path(&state.ui).to_owned(),
                rect_px: said.rect_px().map(numbers),
                top_band_pt: said.top_band.map_or(0.0, |band| band.pt),
                top_band_source: said.top_band_source().to_owned(),
                top_band_fill: state.ui.band_fill().name().to_owned(),
                ..Header::default()
            };
            if let Some(parts) = state.ui.shared.parts(window) {
                header.zones = parts
                    .zones()
                    .into_iter()
                    .map(|zone| Zone {
                        part: zone.part.name().to_owned(),
                        rect_px: numbers(zone.rect_px),
                    })
                    .collect();
                header.zones_max = t3dd_base::saturated_u32(parts.zones_max());
                header.publishes = parts.publishes();
                header.publish_deferred = parts.deferred();
            }
            Ok(header)
        })?
    }

    /// The buttons of a window moved, or the band above its header changed.
    ///
    /// Where the interface draws them, the one under the pointer, the one pressed or the focus too.
    ///
    /// Its words: the slot and the generation of the window; `system_ui.buttons.get` says the rest.
    /// The signs shown under the pointer make no event.
    #[event_topic(name = "system_ui.buttons.changed")]
    pub(crate) type ButtonsChanged;

    /// An exit from the full screen asked by a command was given up: the system never took it.
    ///
    /// The window keeps the full screen; ask the exit again.
    /// Its words: the slot and the generation of the window, then how many times it was sent.
    #[event_topic(name = "system_ui.full_screen.exit_given_up")]
    pub(crate) type ExitGivenUp;
}

//! The commands of the surfaces raised over a window, and their events.

pub(crate) use set::{ACTIVATION_CHANGED, BOX_OPENED, CLOSED, MOVED, OPENED, SET};

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoResult, ObserveCtx, Plan,
    };
    use t3dd_math::{PAIR_PARTS, RECT_PARTS, Rect};
    use t3dd_platform::{RaisedAlign, RaisedSide};

    use crate::codes::{POPUP_INVALID, POPUP_OWNER_NOT_SHOWN, POPUP_UNKNOWN, UNAVAILABLE};
    use crate::commands::{WINDOW_MAX_BYTES, window_of};
    use crate::module::SystemUiState;
    use crate::popup::{RaisedWindowPlaced, RaisedWindowRequest, unknown_popup};

    /// Fixed (structure): the longest name of a side or of an alignment, in bytes, with room.
    const NAME_MAX_BYTES: u32 = 16;
    /// Read from `t3dd_math::RECT_PARTS`: the numbers of an anchor.
    const ANCHOR_NUMBERS: u32 = t3dd_base::exact_u32_of_usize(RECT_PARTS);
    /// Read from `t3dd_math::PAIR_PARTS`: the numbers of a size.
    const SIZE_NUMBERS: u32 = t3dd_base::exact_u32_of_usize(PAIR_PARTS);

    /// The refusal of an argument, which `message` names.
    fn invalid(message: t3dd_base::ErrorMessage) -> CommandError {
        CommandError::new(t3dd_command::codes::INVALID_ARGUMENTS, message)
    }

    fn anchor_of(numbers: &[f64]) -> Result<Rect, CommandError> {
        let parts: [f64; RECT_PARTS] = numbers.try_into().map_err(|_| {
            invalid(t3dd_base::message!("anchor_px does not have four numbers";
                hint = "give left, top, width and height, in pixels of the owner"))
        })?;
        Ok(Rect::of(parts))
    }

    fn size_of(numbers: &[u32]) -> Result<[u32; PAIR_PARTS], CommandError> {
        numbers.try_into().map_err(|_| {
            invalid(t3dd_base::message!("size_px does not have two numbers";
                hint = "give width and height, in pixels of the owner"))
        })
    }

    /// The arguments of `system_ui.popup.create`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.popup_create_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PopupCreateArgs {
        /// The window it is raised over, as `window.list` writes it; the window of another surface too.
        #[reflect(length(1..=WINDOW_MAX_BYTES))]
        pub owner: String,
        /// What it is raised beside: left, top, width and height, in pixels from the top left corner of
        /// the inside of the owner.
        #[reflect(length(ANCHOR_NUMBERS..=ANCHOR_NUMBERS))]
        pub anchor_px: Vec<f64>,
        /// Its width and height, in pixels of the owner.
        #[reflect(length(SIZE_NUMBERS..=SIZE_NUMBERS))]
        pub size_px: Vec<u32>,
        /// `below` (the default), `above`, `right` or `left` of the anchor.
        #[reflect(length(1..=NAME_MAX_BYTES))]
        pub side: Option<String>,
        /// The edges it shares with the anchor along that side: `start` (the default), `centre` or
        /// `end`.
        #[reflect(length(1..=NAME_MAX_BYTES))]
        pub align: Option<String>,
        /// Whether it goes to the other side when it has no room; it does when absent.
        pub may_flip: Option<bool>,
        /// Whether it is moved to stay whole on its screen; it is when absent.
        pub may_slide: Option<bool>,
        /// Whether the pointer goes through it: a bubble.
        pub passes_pointer: bool,
        /// Whether it stays when the person works elsewhere: a chooser of colours.
        pub stays_open: bool,
    }

    impl PopupCreateArgs {
        fn request(&self) -> Result<RaisedWindowRequest, CommandError> {
            let owner = window_of(&self.owner)?;
            let mut request = RaisedWindowRequest::new(
                owner,
                anchor_of(&self.anchor_px)?,
                size_of(&self.size_px)?,
            );
            if let Some(name) = self.side.as_deref() {
                let named = RaisedSide::ALL.into_iter().find(|side| side.name() == name);
                request.side = named.ok_or_else(|| {
                    invalid(t3dd_base::message!("the side of the surface is not known";
                        hint = "give below, above, right or left"))
                })?;
            }
            if let Some(name) = self.align.as_deref() {
                let named = RaisedAlign::ALL
                    .into_iter()
                    .find(|align| align.name() == name);
                request.align = named.ok_or_else(|| {
                    invalid(
                        t3dd_base::message!("the alignment of the surface is not known";
                        hint = "give start, centre or end"),
                    )
                })?;
            }
            request.may_flip = self.may_flip.unwrap_or(request.may_flip);
            request.may_slide = self.may_slide.unwrap_or(request.may_slide);
            request.passes_pointer = self.passes_pointer;
            request.stays_open = self.stays_open;
            Ok(request)
        }
    }

    /// Where a surface is.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.popup_placement", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Placement {
        /// Its window, which the interface draws in.
        #[reflect(trusted)]
        pub window: String,
        /// Left, top, width and height on the desktop, in the pixels of its screen.
        pub rect_px: Vec<f64>,
        /// The side of the anchor it is on.
        #[reflect(trusted)]
        pub side: String,
        /// Its screen, as `window.display.list` numbers it.
        pub display: u64,
        /// The scale of that screen, at which the interface draws it.
        pub scale: f64,
    }

    impl Placement {
        fn of(placed: &RaisedWindowPlaced) -> Self {
            Self {
                window: placed.window.to_string(),
                rect_px: placed.rect_px.parts().to_vec(),
                side: placed.side.name().to_owned(),
                display: placed.display.0,
                scale: placed.scale,
            }
        }
    }

    /// What `system_ui.popup.create` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.popup_create_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PopupCreateResult {
        /// The number of the surface, which the other commands name.
        pub id: u64,
        /// Where it is.
        pub placement: Placement,
    }

    /// Raise a surface over a window: the window of a list, of a chooser of colours or of a bubble.
    ///
    /// Taken from the pool, placed whole in the work area of its screen, without the focus. It closes by
    /// Escape, a press or the wheel elsewhere, a change of its owner, or another program in use.
    #[command(
        name = "system_ui.popup.create",
        effect = control,
        scope = global,
        errors(UNAVAILABLE, POPUP_INVALID, POPUP_OWNER_NOT_SHOWN),
        example(args = "{\"owner\":\"0v1\",\"anchor_px\":[40,80,120,24],\"size_px\":[240,320]}"),
    )]
    fn system_ui_popup_create(
        args: &PopupCreateArgs,
        result: &mut PopupCreateResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let request = args.request()?;
        let (id, placed) = ctx
            .with_module_state::<SystemUiState, _>(|state| state.ui.open_popup(request))?
            .map_err(CommandError)?;
        *result = PopupCreateResult {
            id,
            placement: Placement::of(&placed),
        };
        Ok(Applied::Done)
    }

    fn planned(summary: &str) -> Plan {
        Plan {
            summary: summary.to_owned(),
            ..Plan::default()
        }
    }

    /// What `system_ui.popup.create` would do: the surface and its owner checked.
    #[plan]
    fn system_ui_popup_create_plan(
        args: &PopupCreateArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let request = args.request()?;
        ctx.with_module_state::<SystemUiState, _>(|state| state.ui.checked_popup(&request))?
            .map_err(CommandError)?;
        Ok(planned("the surface would be raised over its owner"))
    }

    /// The arguments of `system_ui.popup.set`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.popup_set_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PopupSetArgs {
        /// The surface, as `system_ui.popup.create` numbered it.
        pub id: u64,
        /// The anchor, as in `system_ui.popup.create`; absent, the one it has.
        #[reflect(length(ANCHOR_NUMBERS..=ANCHOR_NUMBERS))]
        pub anchor_px: Option<Vec<f64>>,
        /// The size, as in `system_ui.popup.create`; absent, the one it has.
        #[reflect(length(SIZE_NUMBERS..=SIZE_NUMBERS))]
        pub size_px: Option<Vec<u32>>,
    }

    impl PopupSetArgs {
        fn read(&self) -> Result<(Option<Rect>, Option<[u32; PAIR_PARTS]>), CommandError> {
            Ok((
                self.anchor_px.as_deref().map(anchor_of).transpose()?,
                self.size_px.as_deref().map(size_of).transpose()?,
            ))
        }
    }

    /// What `system_ui.popup.set` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.popup_set_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PopupSetResult {
        /// Where it is now.
        pub placement: Placement,
        /// Where it was.
        pub before: Placement,
    }

    /// Place a raised surface again: beside another anchor, or at another size.
    ///
    /// The surfaces raised over it close when it moves.
    #[command(
        name = "system_ui.popup.set",
        effect = control,
        scope = global,
        idempotent,
        errors(UNAVAILABLE, POPUP_UNKNOWN, POPUP_INVALID, POPUP_OWNER_NOT_SHOWN),
        example(args = "{\"id\":\"1\",\"size_px\":[240,400]}"),
    )]
    fn system_ui_popup_set(
        args: &PopupSetArgs,
        result: &mut PopupSetResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let (anchor, size) = args.read()?;
        let [now, before] = ctx
            .with_module_state::<SystemUiState, _>(|state| {
                state.ui.set_popup(args.id, anchor, size)
            })?
            .map_err(CommandError)?;
        *result = PopupSetResult {
            placement: Placement::of(&now),
            before: Placement::of(&before),
        };
        Ok(Applied::Done)
    }

    /// What `system_ui.popup.set` would place: the surface checked, nothing moved.
    #[plan]
    fn system_ui_popup_set_plan(
        args: &PopupSetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        args.read()?;
        ctx.with_module_state::<SystemUiState, _>(|state| state.ui.popup(args.id))?
            .ok_or_else(|| CommandError(unknown_popup()))?;
        Ok(planned("the surface would be placed again"))
    }

    /// The arguments of `system_ui.popup.destroy`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.popup_destroy_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PopupDestroyArgs {
        /// The surface, as `system_ui.popup.create` numbered it.
        pub id: u64,
    }

    /// Close a raised surface, and those raised over it.
    #[command(
        name = "system_ui.popup.destroy",
        effect = control,
        scope = global,
        errors(POPUP_UNKNOWN),
        example(args = "{\"id\":\"1\"}"),
    )]
    fn system_ui_popup_destroy(
        args: &PopupDestroyArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        ctx.with_module_state::<SystemUiState, _>(|state| state.ui.close_popup(args.id))?
            .map_err(CommandError)?;
        Ok(Applied::Done)
    }

    /// What `system_ui.popup.destroy` would close.
    #[plan]
    fn system_ui_popup_destroy_plan(
        args: &PopupDestroyArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| state.ui.popup(args.id))?
            .ok_or_else(|| CommandError(unknown_popup()))?;
        Ok(planned(
            "the surface would close, with those raised over it",
        ))
    }

    /// The arguments of `system_ui.popup.list`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.popup_list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PopupListArgs {
        /// The window whose surfaces are listed; absent, every window.
        #[reflect(length(1..=WINDOW_MAX_BYTES))]
        pub owner: Option<String>,
    }

    /// A surface raised.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.popup_said", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PopupEntry {
        /// Its number.
        pub id: u64,
        /// The window it is raised over.
        #[reflect(trusted)]
        pub owner: String,
        /// Where it is.
        pub placement: Placement,
        /// Whether the pointer goes through it.
        pub passes_pointer: bool,
        /// Whether it stays when the person works elsewhere.
        pub stays_open: bool,
        /// Whether the interface holds what draws it.
        pub surface_held: bool,
    }

    /// A hidden window of the pool.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.popup_pooled", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PooledEntry {
        /// The window.
        #[reflect(trusted)]
        pub window: String,
        /// Its width and height, in pixels: those of the last surface it was, one by one before the first.
        pub size_px: Vec<u32>,
        /// Whether the interface holds what draws it.
        pub surface_held: bool,
    }

    /// What `system_ui.popup.list` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.popup_list_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct PopupList {
        /// The surfaces raised, the oldest first.
        pub popups: Vec<PopupEntry>,
        /// The hidden windows kept for the next ones, whatever the owner asked.
        pub pool: Vec<PooledEntry>,
        /// What the images of the hidden windows take, estimated.
        pub pool_bytes: u64,
    }

    /// The surfaces raised over the windows: where they are, and the hidden windows of the pool.
    #[command(name = "system_ui.popup.list", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn system_ui_popup_list(
        args: &PopupListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PopupList, CommandError> {
        let owner = args.owner.as_deref().map(window_of).transpose()?;
        ctx.with_module_state::<SystemUiState, _>(|state| {
            let held = |window| state.ui.surface_held(window);
            let popups = state.ui.popups.state();
            PopupList {
                popups: popups
                    .open
                    .iter()
                    .filter(|open| owner.is_none_or(|owner| open.request.owner == owner))
                    .map(|open| PopupEntry {
                        id: open.id,
                        owner: open.request.owner.to_string(),
                        placement: Placement::of(&open.placed),
                        passes_pointer: open.request.passes_pointer,
                        stays_open: open.request.stays_open,
                        surface_held: held(open.placed.window),
                    })
                    .collect(),
                pool: popups
                    .pool
                    .iter()
                    .map(|kept| PooledEntry {
                        window: kept.window.to_string(),
                        size_px: kept.size_px.to_vec(),
                        surface_held: held(kept.window),
                    })
                    .collect(),
                pool_bytes: popups.pool_bytes(),
            }
        })
    }

    /// A surface was raised over a window.
    ///
    /// Its words: its number, then the slot and the generation of its window.
    #[event_topic(name = "system_ui.popup.opened")]
    pub(crate) type Opened;

    /// A raised surface was placed again.
    ///
    /// Its words: its number, then the slot and the generation of its window.
    #[event_topic(name = "system_ui.popup.moved")]
    pub(crate) type Moved;

    /// A raised surface closed, or gave back what drew it.
    ///
    /// Its words: its number, the slot and the generation of its window, then the cause: 0 Escape, 1 a
    /// press elsewhere, 2 another program in use, 3 its owner changed, 4 the wheel elsewhere, 5 a box of
    /// the system, 6 a command, 7 closed before and hidden for long, 8 its window went away.
    #[event_topic(name = "system_ui.popup.closed")]
    pub(crate) type Closed;

    /// The person came to the program, or went to another one.
    ///
    /// Its word: 1 when one of its windows took the focus, 0 when the program is no more in use.
    #[event_topic(name = "system_ui.app_activation_changed")]
    pub(crate) type ActivationChanged;

    /// A box or a menu of the system was asked; the surfaces are closed.
    ///
    /// Its word: 0 an alert, 1 a box of files, 2 a menu of the right click, or under
    /// Windows the menu of the application over a window.
    #[event_topic(name = "system_ui.os_box_opened")]
    pub(crate) type BoxOpened;
}

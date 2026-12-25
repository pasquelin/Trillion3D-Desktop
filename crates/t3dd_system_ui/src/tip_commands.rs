//! The commands of the bubbles of help of the system.

pub(crate) use set::SET;

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan,
    };
    use t3dd_math::{RECT_PARTS, Rect};
    use t3dd_platform::WindowId;

    use crate::codes::{TOOLTIP_INVALID, UNAVAILABLE};
    use crate::commands::{WINDOW_MAX_BYTES, WindowArgs, planned, window_of};
    use crate::module::SystemUiState;
    use crate::tip::{TEXT_MAX_BYTES, TipPath};

    /// Read from `t3dd_math::RECT_PARTS`: the numbers of a part of a window.
    const RECT_NUMBERS: u32 = t3dd_base::exact_u32_of_usize(RECT_PARTS);

    /// The arguments of `system_ui.tooltip.set`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.tooltip_set_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TooltipSetArgs {
        /// The window, as `window.list` writes it.
        #[reflect(length(1..=WINDOW_MAX_BYTES))]
        pub window: String,
        /// The part of the window the bubble belongs to: left, top, width and height, in pixels from
        /// the top left corner of the inside of the window.
        #[reflect(length(RECT_NUMBERS..=RECT_NUMBERS))]
        pub rect_px: Vec<f64>,
        /// What it says, already in the language of the person.
        #[reflect(length(1..=TEXT_MAX_BYTES))]
        pub text: String,
    }

    impl TooltipSetArgs {
        fn read(&self) -> Result<(WindowId, Rect), CommandError> {
            let parts: [f64; RECT_PARTS] = self.rect_px.as_slice().try_into().map_err(|_| {
                CommandError::new(
                    t3dd_command::codes::INVALID_ARGUMENTS,
                    t3dd_base::message!("rect_px does not have four numbers";
                        hint = "give left, top, width and height, in pixels of the window"),
                )
            })?;
            Ok((window_of(&self.window)?, Rect::of(parts)))
        }
    }

    /// Whether the window had a bubble.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.tooltip_changed", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TooltipChanged {
        /// Whether the window had a bubble before.
        pub had: bool,
    }

    /// Ask the system the bubble of help of a part of a window, in place of the one the window had.
    ///
    /// The system shows it while the pointer is on that part, after its own delay. A press, the wheel or
    /// a key puts it away until the pointer leaves the part. `system_ui.tooltip.list` says where it is.
    #[command(
        name = "system_ui.tooltip.set",
        effect = control,
        scope = global,
        idempotent,
        errors(UNAVAILABLE, TOOLTIP_INVALID),
        example(args = "{\"window\":\"0v1\",\"rect_px\":[40,80,120,24],\"text\":\"Save the level\"}"),
    )]
    fn system_ui_tooltip_set(
        args: &TooltipSetArgs,
        result: &mut TooltipChanged,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let (window, rect_px) = args.read()?;
        result.had = ctx
            .with_module_state::<SystemUiState, _>(|state| {
                let had = state.ui.has_tip(window);
                state.ui.set_tip(window, rect_px, &args.text).map(|()| had)
            })?
            .map_err(CommandError)?;
        Ok(Applied::Done)
    }

    /// What `system_ui.tooltip.set` would ask: the part and the text checked, nothing asked.
    #[plan]
    fn system_ui_tooltip_set_plan(
        args: &TooltipSetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let (window, rect_px) = args.read()?;
        ctx.with_module_state::<SystemUiState, _>(|state| {
            state.ui.checked_tip(window, &rect_px, &args.text)
        })?
        .map_err(CommandError)?;
        Ok(planned("the system would show the bubble over that part"))
    }

    /// Take back the bubble of help of a window: the system hides it at once.
    #[command(
        name = "system_ui.tooltip.clear",
        effect = control,
        scope = global,
        idempotent,
        example(args = "{\"window\":\"0v1\"}"),
    )]
    fn system_ui_tooltip_clear(
        args: &WindowArgs,
        result: &mut TooltipChanged,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let window = window_of(&args.window)?;
        result.had =
            ctx.with_module_state::<SystemUiState, _>(|state| state.ui.clear_tip(window))?;
        Ok(Applied::Done)
    }

    /// What `system_ui.tooltip.clear` would take back.
    #[plan]
    fn system_ui_tooltip_clear_plan(
        args: &WindowArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let window = window_of(&args.window)?;
        let had = ctx.with_module_state::<SystemUiState, _>(|state| state.ui.has_tip(window))?;
        Ok(planned(if had {
            "the bubble of the window would go"
        } else {
            "the window has no bubble"
        }))
    }

    /// A bubble asked of the system.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.tooltip_said", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TooltipEntry {
        /// Its window, as `window.list` writes it.
        #[reflect(trusted)]
        pub window: String,
        /// The part of the window it belongs to: left, top, width and height, in pixels.
        pub rect_px: Vec<f64>,
        /// What it says.
        pub text: String,
        /// `waiting` while the pointer is elsewhere; `given` once the system has it, and shows it after
        /// its delay; `put_away` by a press, the wheel or a key; `refused` by the system.
        #[reflect(trusted)]
        pub state: String,
    }

    /// What `system_ui.tooltip.list` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.tooltip_list_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct TooltipList {
        /// Who draws the bubbles of help: `system`; `interface` where the system has none; `blocked`
        /// where it has, and the engine does not ask them yet.
        #[reflect(trusted)]
        pub path: String,
        /// The bubbles asked, one by window at most.
        pub tooltips: Vec<TooltipEntry>,
    }

    /// The bubbles of help asked of the system: their window, their text, and where each is.
    #[command(name = "system_ui.tooltip.list", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn system_ui_tooltip_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<TooltipList, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| TooltipList {
            path: TipPath::HERE.name().to_owned(),
            tooltips: state
                .ui
                .tips()
                .into_iter()
                .map(|tip| TooltipEntry {
                    window: tip.window.to_string(),
                    rect_px: tip.rect_px.parts().to_vec(),
                    text: tip.text,
                    state: tip.state.name().to_owned(),
                })
                .collect(),
        })
    }
}

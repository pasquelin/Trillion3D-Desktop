//! The commands of the domain `debug_panel`.

pub(crate) use set::SET;

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan,
    };

    use crate::drawer::Reading;
    use crate::module::DebugPanelState;

    /// The figures of one window; what is absent is not measured.
    #[t3dd_command::command_result]
    #[reflect(name = "debug_panel.window_row", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct WindowRow {
        /// The window, as `window.list` writes it.
        #[reflect(trusted)]
        pub window: String,
        /// The images shown per second, over `debug_panel.window_ms`.
        pub fps: Option<f64>,
        /// Whether `fps`, `mean_ns` and `worst_ns` count the instants the images showed, said by the
        /// system; else those the images were handed to it.
        pub by_display: bool,
        /// The images per second its screen shows at most.
        pub screen_hz: Option<f64>,
        /// Whether the images come at the cadence of the screen: more cannot be shown.
        pub at_screen_rate: bool,
        /// The mean time between two images shown, in nanoseconds.
        pub mean_ns: Option<u64>,
        /// The longest one, in nanoseconds.
        pub worst_ns: Option<u64>,
        /// The mean time of an image from its start on the processor to its return, in nanoseconds:
        /// its work, then its wait.
        pub cpu_ns: Option<u64>,
        /// The mean time the processor worked on an image, from its start until it was handed to the
        /// graphics card, in nanoseconds.
        pub cpu_work_ns: Option<u64>,
        /// The mean time it then waited for the image to come back, in nanoseconds.
        pub cpu_wait_ns: Option<u64>,
        /// The mean time the graphics card spent on an image, in nanoseconds.
        pub gpu_ns: Option<u64>,
        /// The memory of the program the system holds in place, in bytes.
        pub ram_bytes: Option<u64>,
        /// The memory of the graphics card the program uses, in bytes.
        pub gpu_bytes: Option<u64>,
        /// The width of the image, in pixels.
        pub width_px: Option<u32>,
        /// The height of the image, in pixels.
        pub height_px: Option<u32>,
    }

    impl WindowRow {
        /// What the commands say of `reading`.
        fn of(reading: &Reading) -> Self {
            let figures = &reading.figures;
            let rates = &figures.rates;
            Self {
                window: reading.window.raw().to_string(),
                fps: rates.fps,
                by_display: rates.by_display,
                screen_hz: figures.screen_hz,
                at_screen_rate: figures.at_screen_rate(),
                mean_ns: rates.mean_ns,
                worst_ns: rates.worst_ns,
                cpu_ns: rates.cpu_ns,
                cpu_work_ns: rates.cpu_work_ns,
                cpu_wait_ns: rates.cpu_wait_ns,
                gpu_ns: rates.gpu_ns,
                ram_bytes: figures.ram_bytes,
                gpu_bytes: figures.gpu_bytes,
                width_px: figures.image.map(|[width, _]| width),
                height_px: figures.image.map(|[_, height]| height),
            }
        }
    }

    /// What `debug_panel.status` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "debug_panel.status_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct StatusResult {
        /// Whether the panel is shown.
        pub visible: bool,
        /// One line per window that has a panel; none while it is hidden, when nothing is measured.
        pub windows: Vec<WindowRow>,
    }

    /// The figures of the panel of measures, window by window, as it last drew them.
    #[command(name = "debug_panel.status", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn debug_panel_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<StatusResult, CommandError> {
        ctx.with_module_state::<DebugPanelState, _>(|state| StatusResult {
            visible: state.shared.visible(),
            windows: state
                .shared
                .with_readings(|readings| readings.iter().map(WindowRow::of).collect()),
        })
    }

    /// The arguments of `debug_panel.visibility.set`.
    #[t3dd_command::command_args]
    #[reflect(name = "debug_panel.visibility_set_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ShowArgs {
        /// Whether the panel is shown; absent, the other of what it is now.
        pub visible: Option<bool>,
    }

    /// What `debug_panel.visibility.set` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "debug_panel.visibility_set_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ShowResult {
        /// Whether the panel is shown from now on.
        pub visible: bool,
    }

    /// Show or hide the panel of measures, until its setting changes or the program ends.
    ///
    /// Without `visible`, the panel shown is hidden and the panel hidden is shown. The setting
    /// `debug_panel.visible` is not written: changed later, it decides again.
    #[command(
        name = "debug_panel.visibility.set",
        effect = control,
        scope = global,
        example(args = "{\"visible\":false}"),
    )]
    fn debug_panel_visibility_set(
        args: &ShowArgs,
        result: &mut ShowResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let changed = ctx.with_module_state::<DebugPanelState, _>(|state| {
            let before = state.shared.visible();
            let visible = args.visible.unwrap_or(!before);
            result.visible = visible;
            state.shared.show(visible);
            visible != before
        })?;
        Ok(if changed {
            Applied::Done
        } else {
            Applied::Unchanged
        })
    }

    /// What `debug_panel.visibility.set` would do.
    #[plan]
    fn debug_panel_visibility_set_plan(
        args: &ShowArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<DebugPanelState, _>(|state| {
            let visible = args.visible.unwrap_or(!state.shared.visible());
            let shown = if visible { "shown" } else { "hidden" };
            Plan {
                summary: format!("the panel of measures would be {shown}"),
                ..Plan::default()
            }
        })
    }
}

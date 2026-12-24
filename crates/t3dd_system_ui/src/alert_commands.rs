//! The commands of the alerts of the system and their event. None chooses a button.

pub(crate) use set::{ANSWERED, MESSAGE_MAX_BYTES, NAME_MAX_BYTES, SET, TITLE_MAX_BYTES, level_of};

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use core::time::Duration;
    use std::sync::Arc;

    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, JobCtx, JobStep, NoResult, ObserveCtx,
        Plan, Prepared,
    };

    use crate::alert::{
        AlertButton, AlertLevel, AlertRequest, AlertRole, AlertShared, AlertState, AlertView,
        BUTTONS_MOST, unknown_alert,
    };
    use crate::codes::{
        ALERT_DESTRUCTIVE_DEFAULT, ALERT_INVALID, ALERT_UNKNOWN, BUSY, UNAVAILABLE,
    };
    use crate::commands::{WINDOW_MAX_BYTES, path_name, window_of};
    use crate::module::SystemUiState;

    /// Fixed (structure): the longest name of a level or of a role, in bytes, with room.
    pub(crate) const NAME_MAX_BYTES: u32 = 16;
    /// Fixed (structure): the longest words of a button or of a title, in bytes: past the width of
    /// an alert.
    pub(crate) const TITLE_MAX_BYTES: u32 = 1024;
    /// Fixed (structure): the longest message, in bytes: past the height of a screen.
    pub(crate) const MESSAGE_MAX_BYTES: u32 = 8192;

    /// A button of an alert, as a command gives it.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.alert_button", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct ButtonArg {
        /// Its words, already in the language of the person.
        #[reflect(length(1..=TITLE_MAX_BYTES))]
        pub words: String,
        /// `action` (the default), `cancel` for the one that loses nothing, `destructive` for one
        /// that loses work.
        #[reflect(length(1..=NAME_MAX_BYTES))]
        pub role: Option<String>,
        /// Whether Enter presses it; never a `destructive` one.
        pub enter: bool,
    }

    /// The level `name` names; `info` with none.
    pub(crate) fn level_of(name: Option<&str>) -> Result<AlertLevel, CommandError> {
        name.map_or(Some(AlertLevel::default()), AlertLevel::of_name)
            .ok_or_else(|| {
                CommandError::new(
                    t3dd_command::codes::INVALID_ARGUMENTS,
                    t3dd_base::message!("the level is not known";
                        hint = "give info, warning or error"),
                )
            })
    }

    /// The button `arg` gives.
    fn button_of(arg: &ButtonArg) -> Result<AlertButton, CommandError> {
        let role = arg
            .role
            .as_deref()
            .map_or(Some(AlertRole::default()), AlertRole::of_name)
            .ok_or_else(|| {
                CommandError::new(
                    ALERT_INVALID,
                    t3dd_base::message!("the role of a button is not known";
                        hint = "give action, cancel or destructive"),
                )
            })?;
        Ok(AlertButton {
            words: arg.words.clone(),
            role,
            enter: arg.enter,
        })
    }

    /// The arguments of `system_ui.alert.create`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.alert_create_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct AlertCreateArgs {
        /// The window it is attached to, as `window.list` writes it; absent, the window in use.
        #[reflect(length(1..=WINDOW_MAX_BYTES))]
        pub parent: Option<String>,
        /// `info` (the default), `warning` or `error`.
        #[reflect(length(1..=NAME_MAX_BYTES))]
        pub level: Option<String>,
        /// The question, or what happened, in a few words.
        #[reflect(length(1..=TITLE_MAX_BYTES))]
        pub title: String,
        /// The rest.
        #[reflect(length(0..=MESSAGE_MAX_BYTES))]
        pub message: String,
        /// Its buttons; none for the one button of the system. From two on, one is `cancel`.
        #[reflect(length(0..=BUTTONS_MOST))]
        pub buttons: Vec<ButtonArg>,
        /// Whether a person alone may answer it.
        pub person_only: bool,
    }

    impl AlertCreateArgs {
        fn alert(&self) -> Result<AlertRequest, CommandError> {
            Ok(AlertRequest {
                parent: self.parent.as_deref().map(window_of).transpose()?,
                level: level_of(self.level.as_deref())?,
                title: self.title.clone(),
                message: self.message.clone(),
                buttons: self
                    .buttons
                    .iter()
                    .map(button_of)
                    .collect::<Result<_, _>>()?,
                person_only: self.person_only,
            })
        }
    }

    /// What `system_ui.alert.create` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.alert_create_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct AlertCreateResult {
        /// The number of the request, which the other commands name.
        pub request: u64,
        /// `system`: the system shows it; `absent`: this system shows none, and the interface shows
        /// its own dialog for the same request.
        #[reflect(trusted)]
        pub path: String,
        /// Why it is absent.
        #[reflect(trusted)]
        pub reason: Option<String>,
    }

    /// Ask a person a question, or tell something, in an alert of the system over a window.
    ///
    /// Answers at once; `system_ui.alert.wait` gives the button pressed. Alerts of one window show
    /// one after the other. The images and the simulation go on. A command never presses a button.
    #[command(
        name = "system_ui.alert.create",
        effect = control,
        scope = global,
        errors(UNAVAILABLE, ALERT_INVALID, ALERT_DESTRUCTIVE_DEFAULT, BUSY),
        example(args = "{\"level\":\"warning\",\"title\":\"Delete the level?\",\"buttons\":[{\"words\":\"Cancel\",\"role\":\"cancel\"},{\"words\":\"Delete\",\"role\":\"destructive\"}]}"),
    )]
    fn system_ui_alert_create(
        args: &AlertCreateArgs,
        result: &mut AlertCreateResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let alert = args.alert()?;
        *result = ctx.with_module_state::<SystemUiState, _>(|state| {
            let available = state.ui.available();
            state
                .ui
                .open_alert(alert)
                .map(|request| AlertCreateResult {
                    request,
                    path: path_name(available).to_owned(),
                    reason: (!available).then(|| UNAVAILABLE.as_str().to_owned()),
                })
                .map_err(CommandError)
        })??;
        Ok(Applied::Done)
    }

    fn planned(summary: &str) -> Plan {
        Plan {
            summary: summary.to_owned(),
            ..Plan::default()
        }
    }

    /// What `system_ui.alert.create` would show: the alert and its window checked.
    #[plan]
    fn system_ui_alert_create_plan(
        args: &AlertCreateArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let alert = args.alert()?;
        let shows = ctx.with_module_state::<SystemUiState, _>(|state| {
            state
                .ui
                .checked_alert(&alert)
                .map(|_| state.ui.available())
                .map_err(CommandError)
        })??;
        Ok(planned(if shows {
            "the system would show the alert over its window"
        } else {
            "the alert would wait for the dialog of the interface: this system shows none here"
        }))
    }

    /// The arguments of `system_ui.alert.list`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.alert_list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct AlertListArgs {
        /// The window whose alerts are listed; absent, every window.
        #[reflect(length(1..=WINDOW_MAX_BYTES))]
        pub parent: Option<String>,
    }

    /// A button of an alert, as it is said.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.alert_button_said", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Button {
        /// Its words.
        pub words: String,
        /// `action`, `cancel` or `destructive`.
        #[reflect(trusted)]
        pub role: String,
        /// Whether Enter presses it.
        pub enter: bool,
    }

    /// An alert that waits for its answer.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.alert_said", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Alert {
        /// The number of its request.
        pub request: u64,
        /// `asked`: it waits for its turn; `open`: the system shows it; `absent`: the interface is to
        /// show its own dialog.
        #[reflect(trusted)]
        pub state: String,
        /// Its window; absent when there was none.
        #[reflect(trusted)]
        pub parent: Option<String>,
        /// `info`, `warning` or `error`.
        #[reflect(trusted)]
        pub level: String,
        /// Its title.
        pub title: String,
        /// Its message.
        pub message: String,
        /// Its buttons, in the order of their numbers from zero; none for the one of the system.
        pub buttons: Vec<Button>,
        /// Whether a person alone may answer it.
        pub person_only: bool,
    }

    fn said(view: &AlertView) -> Alert {
        let (alert, mut place) = (&view.alert, 0..);
        let enter = alert.enter_button();
        Alert {
            request: view.request,
            state: view.state.name().to_owned(),
            parent: view.parent.map(|parent| parent.to_string()),
            level: alert.level.name().to_owned(),
            title: alert.title.clone(),
            message: alert.message.clone(),
            buttons: alert
                .buttons
                .iter()
                .map(|button| Button {
                    words: button.words.clone(),
                    role: button.role.name().to_owned(),
                    enter: place.next() == Some(enter),
                })
                .collect(),
            person_only: alert.person_only,
        }
    }

    /// What `system_ui.alert.list` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.alert_list_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct AlertList {
        /// The alerts, the oldest first.
        pub alerts: Vec<Alert>,
    }

    /// The alerts that wait for an answer: their words, their buttons, where they stand.
    #[command(name = "system_ui.alert.list", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn system_ui_alert_list(
        args: &AlertListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<AlertList, CommandError> {
        let parent = args.parent.as_deref().map(window_of).transpose()?;
        ctx.with_module_state::<SystemUiState, _>(|state| AlertList {
            alerts: state
                .ui
                .alerts()
                .iter()
                .filter(|view| parent.is_none() || view.parent == parent)
                .map(said)
                .collect(),
        })
    }

    /// The arguments of `system_ui.alert.wait`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.alert_wait_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct AlertWaitArgs {
        /// The request, as `system_ui.alert.create` gave it.
        pub request: u64,
        /// How long the wait lasts at most, in milliseconds; at most
        /// `system_ui.os_dialog.wait_max_ms`. 0 answers at once.
        pub timeout_ms: u32,
    }

    /// What `system_ui.alert.wait` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.alert_wait_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct AlertWaitResult {
        /// `answered`, or `pending` when the delay passed first.
        #[reflect(trusted)]
        pub state: String,
        /// The number of the button in the request, from zero.
        pub button: Option<u32>,
        /// Who answered: `person`, `command` when the alert was closed by one, or `system` when its
        /// window closed.
        #[reflect(trusted)]
        pub origin: Option<String>,
    }

    /// Fixed (format): the state of an alert not answered yet.
    const PENDING: &str = "pending";

    /// What the preparation hands the job: the alerts, and the longest wait.
    struct AlertsOfJob {
        alerts: Arc<AlertShared>,
        wait_max: Duration,
    }

    /// Wait until an alert is answered, at most a delay; answers the button and who pressed it.
    ///
    /// A background job, never on a thread of the image. The delay passed is an answer (`pending`),
    /// not a failure: ask again.
    #[command(
        name = "system_ui.alert.wait",
        effect = observe,
        phase = background,
        scope = global,
        priority = interactive,
        prepared_at_boundary = alert_wait_prepare,
        errors(ALERT_UNKNOWN),
        example(args = "{\"request\":\"1\",\"timeout_ms\":1000}"),
    )]
    fn system_ui_alert_wait(
        args: &AlertWaitArgs,
        result: &mut AlertWaitResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let handed = ctx
            .handed()
            .and_then(|handed| handed.downcast_ref::<AlertsOfJob>());
        let state = handed.and_then(|AlertsOfJob { alerts, wait_max }| {
            let timeout = Duration::from_millis(u64::from(args.timeout_ms)).min(*wait_max);
            alerts.waited(args.request, timeout)
        });
        let state = state.ok_or_else(|| CommandError(unknown_alert()))?;
        let name = if let AlertState::Answered(answer) = state {
            result.button = Some(answer.button);
            result.origin = Some(answer.origin.name().to_owned());
            state.name()
        } else {
            PENDING
        };
        name.clone_into(&mut result.state);
        Ok(JobStep::Done)
    }

    fn alert_wait_prepare(
        _args: &AlertWaitArgs,
        _result: &mut AlertWaitResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| {
            let wait_max = state.ui.shared.values.load().os_dialog.wait_max_ms;
            Prepared::Job(Box::new(AlertsOfJob {
                alerts: Arc::clone(&state.ui.alerts),
                wait_max: Duration::from_millis(u64::from(wait_max)),
            }))
        })
    }

    /// The arguments of `system_ui.alert.destroy`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.alert_destroy_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct AlertDestroyArgs {
        /// The request, as `system_ui.alert.create` gave it.
        pub request: u64,
    }

    /// Close an alert: its answer is the button that loses nothing, never another one.
    ///
    /// Nothing when it is answered already.
    #[command(
        name = "system_ui.alert.destroy",
        effect = control,
        scope = global,
        idempotent,
        errors(ALERT_UNKNOWN),
        example(args = "{\"request\":\"1\"}"),
    )]
    fn system_ui_alert_destroy(
        args: &AlertDestroyArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        ctx.with_module_state::<SystemUiState, _>(|state| state.ui.close_alert(args.request))?
            .map_err(CommandError)?;
        Ok(Applied::Done)
    }

    /// What `system_ui.alert.destroy` would close.
    #[plan]
    fn system_ui_alert_destroy_plan(
        args: &AlertDestroyArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| state.ui.alert(args.request))?
            .ok_or_else(|| CommandError(unknown_alert()))?;
        Ok(planned(
            "the alert would close with the button that loses nothing",
        ))
    }

    /// An alert was answered; it is closed.
    ///
    /// Its words: the request, the number of the button from zero, then who answered: 0 a person, 1 a
    /// command, 2 the system, whose window closed.
    #[event_topic(name = "system_ui.alert.answered")]
    pub(crate) type Answered;
}

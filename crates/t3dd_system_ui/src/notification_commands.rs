//! The commands of the notifications of the system and their event.

pub(crate) use set::{REFUSED, SET};

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan,
    };

    use crate::alert_commands::{MESSAGE_MAX_BYTES, NAME_MAX_BYTES, TITLE_MAX_BYTES, level_of};
    use crate::codes::{NOTIFICATION_INVALID, UNAVAILABLE};
    use crate::module::SystemUiState;
    use crate::notification::{NotificationAnswer, NotificationRequest};

    /// Fixed (format): the way of a notification the system does not show.
    const REFUSED_PATH: &str = "refused";

    /// The arguments of `system_ui.notification.create`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.notification_create_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct NotificationCreateArgs {
        /// `info` (the default), `warning` or `error`.
        #[reflect(length(1..=NAME_MAX_BYTES))]
        pub level: Option<String>,
        /// What happened, in a few words.
        #[reflect(length(1..=TITLE_MAX_BYTES))]
        pub title: String,
        /// The rest.
        #[reflect(length(0..=MESSAGE_MAX_BYTES))]
        pub body: String,
    }

    impl NotificationCreateArgs {
        fn notification(&self) -> Result<NotificationRequest, CommandError> {
            Ok(NotificationRequest {
                level: level_of(self.level.as_deref())?,
                title: self.title.clone(),
                body: self.body.clone(),
            })
        }
    }

    /// What `system_ui.notification.create` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.notification_create_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct NotificationCreateResult {
        /// `refused`: the system does not show it, and nothing is drawn in its place.
        #[reflect(trusted)]
        pub path: String,
        /// Why it is refused.
        #[reflect(trusted)]
        pub reason: Option<String>,
    }

    /// Tell a person who is in another program that something happened, by the system.
    ///
    /// A refusal is an answer (`refused` and its reason), never a notification drawn by the engine:
    /// say the words in the interface.
    #[command(
        name = "system_ui.notification.create",
        effect = control,
        scope = global,
        errors(UNAVAILABLE, NOTIFICATION_INVALID),
        example(args = "{\"title\":\"The import is done\",\"body\":\"42 files\"}"),
    )]
    fn system_ui_notification_create(
        args: &NotificationCreateArgs,
        result: &mut NotificationCreateResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let notification = args.notification()?;
        let NotificationAnswer::Refused(refusal) = ctx
            .with_module_state::<SystemUiState, _>(|state| state.ui.notify(&notification))?
            .map_err(CommandError)?;
        REFUSED_PATH.clone_into(&mut result.path);
        result.reason = Some(refusal.code().as_str().to_owned());
        Ok(Applied::Done)
    }

    /// What `system_ui.notification.create` would show.
    #[plan]
    fn system_ui_notification_create_plan(
        args: &NotificationCreateArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let notification = args.notification()?;
        ctx.with_module_state::<SystemUiState, _>(|state| {
            state.ui.checked_notification(&notification)
        })?
        .map_err(CommandError)?;
        Ok(Plan {
            summary: "the notification would be refused: system_ui.notification.status says why"
                .to_owned(),
            ..Plan::default()
        })
    }

    /// What `system_ui.notification.status` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.notification_status_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct NotificationStatus {
        /// `refused`: the system shows none.
        #[reflect(trusted)]
        pub path: String,
        /// Why.
        #[reflect(trusted)]
        pub reason: Option<String>,
        /// The identifier of the bundle the program runs from, which macOS asks for; absent when it
        /// runs bare, as in development.
        pub bundle: Option<String>,
    }

    /// The notifications of the system: shown or refused, and why.
    #[command(name = "system_ui.notification.status", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn system_ui_notification_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<NotificationStatus, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| NotificationStatus {
            path: REFUSED_PATH.to_owned(),
            reason: Some(state.ui.notification_refusal().code().as_str().to_owned()),
            bundle: state.ui.notifications.bundle.clone(),
        })
    }

    /// A notification was refused; nothing was drawn in its place.
    ///
    /// Its word: 0 switched off by its setting, 1 not available on this system, 2 the program does not
    /// run from a bundle.
    #[event_topic(name = "system_ui.notification.refused")]
    pub(crate) type Refused;
}

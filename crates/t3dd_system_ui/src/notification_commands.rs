//! The commands of the notifications of the system and their events. None presses one.

pub(crate) use set::{ACTIVATED, DISMISSED, REFUSED, SET};

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, JobCtx, JobStep, NoArgs, NoResult,
        ObserveCtx, Plan, Prepared,
    };

    use crate::alert_commands::{MESSAGE_MAX_BYTES, NAME_MAX_BYTES, TITLE_MAX_BYTES, level_of};
    use crate::asked::{AnswerOrigin, AskedShared, Kept, PENDING, WaitJob, WaitStep};
    use crate::codes::{NOTIFICATION_INVALID, NOTIFICATION_UNKNOWN, UNAVAILABLE};
    use crate::commands::{notification_path, planned};
    use crate::module::SystemUiState;
    use crate::notification::{
        NotificationAnswer, NotificationEnd, NotificationRefusal, NotificationRequest,
        NotificationState, unknown_notification,
    };

    /// Why a notification is refused, and what to do about it, as the commands say them.
    fn reason_and_hint(refusal: Option<NotificationRefusal>) -> (Option<String>, Option<String>) {
        refusal
            .map(|why| (why.code().as_str().to_owned(), why.hint().to_owned()))
            .unzip()
    }

    /// The arguments of `system_ui.notification.create`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.notification_create_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct NotificationCreateArgs {
        /// `info` (the default), `warning` or `error`. The system shows the three alike.
        #[reflect(length(1..=NAME_MAX_BYTES))]
        pub level: Option<String>,
        /// What happened, in a few words.
        #[reflect(length(1..=TITLE_MAX_BYTES))]
        pub title: String,
        /// The rest.
        #[reflect(length(0..=MESSAGE_MAX_BYTES))]
        pub body: String,
        /// The request of the notification this one takes the place of, once the system took this one.
        pub replaces: Option<u64>,
        /// The words of its button; absent, it has none.
        #[reflect(length(1..=TITLE_MAX_BYTES))]
        pub action: Option<String>,
    }

    impl NotificationCreateArgs {
        fn notification(&self) -> Result<NotificationRequest, CommandError> {
            Ok(NotificationRequest {
                level: level_of(self.level.as_deref())?,
                title: self.title.clone(),
                body: self.body.clone(),
                replaces: self.replaces,
                action: self.action.clone(),
            })
        }
    }

    /// What `system_ui.notification.create` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.notification_create_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct NotificationCreateResult {
        /// The number of the request, which the other commands name; absent when it is refused.
        pub request: Option<u64>,
        /// `system`: handed to the system, which may first ask the person; `refused`: not shown, and
        /// nothing is drawn in its place.
        #[reflect(trusted)]
        pub path: String,
        /// Why it is refused.
        #[reflect(trusted)]
        pub reason: Option<String>,
        /// What to do about it.
        #[reflect(trusted)]
        pub hint: Option<String>,
    }

    /// Tell a person who is in another program that something happened, by the system.
    ///
    /// Answers at once; `system_ui.notification.wait` gives what became of it. The first one makes the
    /// system ask the person whether they allow the notifications of this program. A refusal is an answer
    /// (`refused`, its reason, what to do), never a notification drawn by the engine: say the words in
    /// the interface.
    #[command(
        name = "system_ui.notification.create",
        effect = control,
        scope = global,
        errors(UNAVAILABLE, NOTIFICATION_INVALID, NOTIFICATION_UNKNOWN),
        example(args = "{\"title\":\"The import is done\",\"body\":\"42 files\"}"),
        example(args = "{\"title\":\"The import failed\",\"level\":\"error\",\"action\":\"Show\"}"),
    )]
    fn system_ui_notification_create(
        args: &NotificationCreateArgs,
        result: &mut NotificationCreateResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let notification = args.notification()?;
        let answer = ctx
            .with_module_state::<SystemUiState, _>(|state| state.ui.notify(notification))?
            .map_err(CommandError)?;
        let refusal = match answer {
            NotificationAnswer::Asked(request) => {
                result.request = Some(request);
                None
            }
            NotificationAnswer::Refused(refusal) => Some(refusal),
        };
        notification_path(refusal).clone_into(&mut result.path);
        (result.reason, result.hint) = reason_and_hint(refusal);
        Ok(Applied::Done)
    }

    /// What `system_ui.notification.create` would do.
    #[plan]
    fn system_ui_notification_create_plan(
        args: &NotificationCreateArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let notification = args.notification()?;
        let blocked = ctx
            .with_module_state::<SystemUiState, _>(|state| {
                state
                    .ui
                    .checked_notification(&notification)
                    .map(|()| state.ui.notification_blocked())
            })?
            .map_err(CommandError)?;
        Ok(planned(if blocked.is_some() {
            "the notification would be refused: system_ui.notification.status says why"
        } else {
            "the notification would be handed to the system, which may first ask the person"
        }))
    }

    /// A notification that waits for a person.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.notification_said", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct Notification {
        /// The number of its request.
        pub request: u64,
        /// `asked`: the person is asked whether they allow it; `shown`: the system took it.
        #[reflect(trusted)]
        pub state: String,
        /// `info`, `warning` or `error`.
        #[reflect(trusted)]
        pub level: String,
        /// Its title.
        pub title: String,
        /// The rest.
        pub body: String,
        /// The words of its button.
        pub action: Option<String>,
        /// Under Linux, what it was asked of: `service` or `portal`; absent elsewhere, and before it is
        /// asked.
        #[reflect(trusted)]
        pub way: Option<String>,
    }

    fn said(kept: Kept<NotificationRequest>) -> Notification {
        Notification {
            request: kept.request,
            state: kept.state.name().to_owned(),
            level: kept.asked.level.name().to_owned(),
            title: kept.asked.title.clone(),
            body: kept.asked.body.clone(),
            action: kept.asked.action.clone(),
            way: kept.way.map(str::to_owned),
        }
    }

    /// A notification that ended, kept for who asks.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.notification_over", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct NotificationOver {
        /// The number of its request.
        pub request: u64,
        /// `activated`: a person pressed it; `dismissed`: it was closed; `refused`: never shown.
        #[reflect(trusted)]
        pub state: String,
        /// Whether the person pressed its button rather than its body.
        pub by_action: bool,
        /// Whether a person touched it: they pressed it or closed it.
        pub by_person: bool,
    }

    fn over(kept: &Kept<NotificationRequest>) -> NotificationOver {
        let (by_action, by_person) = match kept.state {
            NotificationState::Ended(end, origin) => (
                end == (NotificationEnd::Activated { by_action: true }),
                origin == AnswerOrigin::Person,
            ),
            _ => (false, false),
        };
        NotificationOver {
            request: kept.request,
            state: kept.state.name().to_owned(),
            by_action,
            by_person,
        }
    }

    /// What `system_ui.notification.list` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.notification_list_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct NotificationList {
        /// The notifications, the oldest first.
        pub notifications: Vec<Notification>,
        /// Those that ended, the last ones alone, in the order they did
        /// (`system_ui.os_dialog.answers_kept`).
        pub over: Vec<NotificationOver>,
    }

    /// The notifications that wait for a person, and whether one touched those that ended.
    ///
    /// The system does not say that a person ignored one: it stays here until it is closed, or pushed out
    /// (`system_ui.notification.kept`).
    #[command(name = "system_ui.notification.list", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn system_ui_notification_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<NotificationList, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| NotificationList {
            notifications: state
                .ui
                .notifications_waiting()
                .into_iter()
                .map(said)
                .collect(),
            over: state
                .ui
                .notifications
                .asked
                .answers()
                .iter()
                .map(over)
                .collect(),
        })
    }

    /// The arguments of `system_ui.notification.wait`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.notification_wait_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct NotificationWaitArgs {
        /// The request, as `system_ui.notification.create` gave it.
        pub request: u64,
        /// How long the wait lasts at most, in milliseconds; at most
        /// `system_ui.os_dialog.wait_max_ms`. 0 answers at once.
        pub timeout_ms: u32,
    }

    /// What `system_ui.notification.wait` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.notification_wait_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct NotificationWaitResult {
        /// `activated`: a person pressed it; `dismissed`: it was closed; `refused`: never shown;
        /// `pending` when the delay passed first.
        #[reflect(trusted)]
        pub state: String,
        /// Whether the person pressed its button rather than its body.
        pub by_action: bool,
        /// Who ended it: `person`, `command`, or `system` when it was refused, pushed out by newer ones,
        /// or when the module stopped; under Linux, when its time passed or the desktop lost it too.
        #[reflect(trusted)]
        pub origin: Option<String>,
        /// Why it is refused.
        #[reflect(trusted)]
        pub reason: Option<String>,
        /// What to do about it.
        #[reflect(trusted)]
        pub hint: Option<String>,
        /// Under Linux, what it was asked of last: `service` or `portal`; absent elsewhere.
        #[reflect(trusted)]
        pub way: Option<String>,
    }

    /// Wait until a person acts on a notification, at most a delay.
    ///
    /// A background job, never on a thread of the image. The delay passed is an answer (`pending`), not a
    /// failure: ask again. A person who ignores a notification never ends it.
    #[command(
        name = "system_ui.notification.wait",
        effect = observe,
        phase = background,
        scope = global,
        priority = interactive,
        prepared_at_boundary = notification_wait_prepare,
        errors(NOTIFICATION_UNKNOWN),
        example(args = "{\"request\":\"1\",\"timeout_ms\":1000}"),
    )]
    fn system_ui_notification_wait(
        args: &NotificationWaitArgs,
        result: &mut NotificationWaitResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let step =
            WaitJob::<AskedShared<NotificationRequest>>::step(ctx, args.request, args.timeout_ms);
        let state = match step {
            WaitStep::Again => return Ok(JobStep::Continue),
            WaitStep::Over(kept) => {
                result.way = kept.way.map(str::to_owned);
                kept.state
            }
            WaitStep::Unknown => return Err(CommandError(unknown_notification())),
        };
        let name = if let NotificationState::Ended(end, origin) = state {
            result.origin = Some(origin.name().to_owned());
            match end {
                NotificationEnd::Activated { by_action } => result.by_action = by_action,
                NotificationEnd::Dismissed => {}
                NotificationEnd::Refused(why) => {
                    (result.reason, result.hint) = reason_and_hint(Some(why));
                }
            }
            state.name()
        } else {
            PENDING
        };
        name.clone_into(&mut result.state);
        Ok(JobStep::Done)
    }

    fn notification_wait_prepare(
        _args: &NotificationWaitArgs,
        _result: &mut NotificationWaitResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| {
            let asked = &state.ui.notifications.asked;
            Prepared::Job(Box::new(WaitJob::new(asked, &state.ui.shared)))
        })
    }

    /// The arguments of `system_ui.notification.destroy`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.notification_destroy_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct NotificationDestroyArgs {
        /// The request, as `system_ui.notification.create` gave it.
        pub request: u64,
    }

    /// Take a notification off the screen and out of the centre of the system.
    ///
    /// Nothing when it ended already.
    #[command(
        name = "system_ui.notification.destroy",
        effect = control,
        no_way_back(reason = "the notification, which its person may not have read"),
        scope = global,
        idempotent,
        errors(NOTIFICATION_UNKNOWN),
        example(args = "{\"request\":\"1\"}"),
    )]
    fn system_ui_notification_destroy(
        args: &NotificationDestroyArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        ctx.with_module_state::<SystemUiState, _>(|state| {
            state.ui.close_notification(args.request)
        })?
        .map_err(CommandError)?;
        Ok(Applied::Done)
    }

    /// What `system_ui.notification.destroy` would take away.
    #[plan]
    fn system_ui_notification_destroy_plan(
        args: &NotificationDestroyArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| state.ui.notification(args.request))?
            .ok_or_else(|| CommandError(unknown_notification()))?;
        Ok(planned("the notification would leave the screen"))
    }

    /// What `system_ui.notification.clear` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.notification_clear_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct NotificationClearResult {
        /// The identity taken off the system, which the next notification registers again.
        pub identity: Option<String>,
        /// The name the system showed the program under, taken off with it.
        pub name: Option<String>,
        /// The notifications that waited, taken away.
        pub closed: u32,
    }

    /// Take the notifications away, and what the system registered of the program.
    ///
    /// Under Windows, which registers a program at its first notification. The next one registers it again.
    #[command(
        name = "system_ui.notification.clear",
        effect = control,
        no_way_back(reason = "the notifications of the program, which their person may not have read"),
        scope = global,
        idempotent,
        errors(UNAVAILABLE),
        example(args = "{}"),
    )]
    fn system_ui_notification_clear(
        _args: &NoArgs,
        result: &mut NotificationClearResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        *result = ctx
            .with_module_state::<SystemUiState, _>(|state| {
                let closed = state.ui.notifications.asked.waiting();
                state.ui.clear_notifications()?;
                Ok(NotificationClearResult {
                    identity: state.ui.notifications.identity.clone(),
                    name: state.ui.registered_name(),
                    closed,
                })
            })?
            .map_err(CommandError)?;
        Ok(Applied::Done)
    }

    /// What `system_ui.notification.clear` would take off.
    #[plan]
    fn system_ui_notification_clear_plan(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| state.ui.notifications_register())?
            .map_err(CommandError)?;
        Ok(planned(
            "the notifications would leave the system, and the name of the program its registry",
        ))
    }

    /// What `system_ui.notification.status` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.notification_status_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct NotificationStatus {
        /// `system`: the next one is handed to the system; `refused`: it would not be shown.
        #[reflect(trusted)]
        pub path: String,
        /// Why it is refused.
        #[reflect(trusted)]
        pub reason: Option<String>,
        /// What to do about it.
        #[reflect(trusted)]
        pub hint: Option<String>,
        /// Whether this system is served.
        pub served: bool,
        /// The identity the system knows the program by: under macOS, that of the bundle it runs from,
        /// absent when it runs bare, as in development; under Windows and Linux,
        /// `system_ui.app_id`, which Windows registers at the first notification.
        pub bundle: Option<String>,
        /// What the person said, as last read: `granted`, `denied`, `not_asked`, or `unknown` until the
        /// system answers. This call has it read again: call once more for the fresh one. `asking`: macOS
        /// asks the person now, and waits for their answer; they refused nothing. A desktop of Linux says
        /// nothing: `unknown`, and `denied` once its portal refused one for the person.
        #[reflect(trusted)]
        pub authorization: String,
        /// Under Linux, what the last notification was asked of: `service` or `portal`; absent elsewhere,
        /// and before the first one.
        #[reflect(trusted)]
        pub way: Option<String>,
    }

    /// The notifications of the system: shown or refused, why, and what to do. Asks the person nothing.
    #[command(name = "system_ui.notification.status", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn system_ui_notification_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<NotificationStatus, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| {
            let refusal = state.ui.notification_blocked();
            let authorization = state.ui.notifications.authorization();
            let (reason, hint) = reason_and_hint(refusal);
            NotificationStatus {
                path: notification_path(refusal).to_owned(),
                reason,
                hint,
                served: state.ui.notifications_available(),
                bundle: state.ui.notifications.identity.clone(),
                authorization: authorization.name().to_owned(),
                way: state.ui.notifications.way().map(str::to_owned),
            }
        })
    }

    /// A notification was refused; nothing was drawn in its place.
    ///
    /// Its words: why, then the request, 0 when it has none. Why: 0 switched off by its setting, 1 not
    /// available on this system, 2 the program does not run from a bundle, 3 the person refuses the
    /// notifications of this program, 4 the system did not take it, 5 nothing on the desktop of Linux shows
    /// them, 6 the desktop of Linux did not answer in time.
    #[event_topic(name = "system_ui.notification.refused")]
    pub(crate) type Refused;

    /// A person pressed a notification.
    ///
    /// Its words: the request, then 1 for its button and 0 for its body.
    #[event_topic(name = "system_ui.notification.activated")]
    pub(crate) type Activated;

    /// A notification was closed.
    ///
    /// Its words: the request, then who closed it: 0 a person, 1 a command, 2 the system.
    #[event_topic(name = "system_ui.notification.dismissed")]
    pub(crate) type Dismissed;
}

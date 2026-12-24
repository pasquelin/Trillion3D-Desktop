//! The commands of the boxes of files of the system and their events. None chooses a file.

pub(crate) use set::{ANSWERED, CANCELLED, SET};

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use core::time::Duration;
    use std::path::PathBuf;
    use std::sync::Arc;

    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, JobCtx, JobStep, NoResult, ObserveCtx,
        Plan, Prepared,
    };

    use crate::codes::{BUSY, FILE_DIALOG_INVALID, FILE_DIALOG_UNKNOWN, UNAVAILABLE};
    use crate::commands::{WINDOW_MAX_BYTES, file_dialog_path, window_of};
    use crate::file_dialog::{
        FileDialogKind, FileDialogRequest, FileDialogShared, FileDialogState, FileDialogView,
        FileFilter, unknown_file_dialog,
    };
    use crate::module::SystemUiState;

    /// Fixed (structure): the longest name of a kind, or end of a file, in bytes, with room.
    const NAME_MAX_BYTES: u32 = 32;
    /// Fixed (structure): the longest words of a box, and the longest name of a file, in bytes: past
    /// the width of a box, and past what the systems take.
    const TITLE_MAX_BYTES: u32 = 1024;
    /// Fixed (structure): the longest path, in bytes: what the systems take at most.
    const PATH_MAX_BYTES: u32 = 4096;
    /// Fixed (structure): the most filters, and the most ends of files of one.
    const FILTERS_MOST: u32 = 64;

    /// A kind of files a person may choose, as a command gives it.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.file_filter", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct FilterArg {
        /// Its words, already in the language of the person; macOS shows none.
        #[reflect(length(0..=TITLE_MAX_BYTES))]
        pub name: String,
        /// The ends of its files, without the point.
        #[reflect(length(1..=FILTERS_MOST))]
        pub extensions: Vec<String>,
    }

    /// The arguments of `system_ui.file_dialog.create`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.file_dialog_create_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct FileDialogCreateArgs {
        /// `open` (the default), `save` or `folder`.
        #[reflect(length(1..=NAME_MAX_BYTES))]
        pub kind: Option<String>,
        /// Whether several files may be chosen; with `open` alone.
        pub many: bool,
        /// The window it is attached to, as `window.list` writes it; absent, the window in use.
        #[reflect(length(1..=WINDOW_MAX_BYTES))]
        pub parent: Option<String>,
        /// What the choice is for, in a few words; empty, the words of the system alone.
        #[reflect(length(0..=TITLE_MAX_BYTES))]
        pub title: String,
        /// The files that may be chosen; none for every file.
        #[reflect(length(0..=FILTERS_MOST))]
        pub filters: Vec<FilterArg>,
        /// The folder shown first, by its whole path; absent, the last one the person used.
        #[reflect(length(1..=PATH_MAX_BYTES), path)]
        pub start_dir: Option<String>,
        /// The name written first; with `save` alone.
        #[reflect(length(0..=TITLE_MAX_BYTES))]
        pub name: String,
    }

    impl FileDialogCreateArgs {
        fn dialog(&self) -> Result<FileDialogRequest, CommandError> {
            let kind = self
                .kind
                .as_deref()
                .map_or(Some(FileDialogKind::default()), FileDialogKind::of_name)
                .ok_or_else(|| {
                    CommandError::new(
                        t3dd_command::codes::INVALID_ARGUMENTS,
                        t3dd_base::message!("the kind of the box is not known";
                            hint = "give open, save or folder"),
                    )
                })?;
            Ok(FileDialogRequest {
                parent: self.parent.as_deref().map(window_of).transpose()?,
                kind,
                many: self.many,
                title: self.title.clone(),
                filters: self
                    .filters
                    .iter()
                    .map(|filter| FileFilter {
                        name: filter.name.clone(),
                        extensions: filter.extensions.clone(),
                    })
                    .collect(),
                start_dir: self.start_dir.as_deref().map(PathBuf::from),
                name: self.name.clone(),
            })
        }
    }

    /// What `system_ui.file_dialog.create` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.file_dialog_create_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct FileDialogCreateResult {
        /// The number of the request, which the other commands name; absent when it is blocked.
        pub request: Option<u64>,
        /// `system`: the system shows it; `blocked`: the engine shows none on this system yet, and
        /// nothing was asked.
        #[reflect(trusted)]
        pub path: String,
        /// Why it is blocked.
        #[reflect(trusted)]
        pub reason: Option<String>,
    }

    /// Ask a person for files to open, a file to save to or a folder, in a box of the system.
    ///
    /// Answers at once; `system_ui.file_dialog.wait` gives the paths chosen. The box reads and writes
    /// no file. The images and the simulation go on. A command never chooses: when you know the path,
    /// give it to the command that opens or saves, without a box.
    #[command(
        name = "system_ui.file_dialog.create",
        effect = control,
        scope = global,
        errors(UNAVAILABLE, FILE_DIALOG_INVALID, BUSY),
        example(args = "{\"kind\":\"open\",\"title\":\"Choose an image\",\"filters\":[{\"name\":\"Images\",\"extensions\":[\"png\",\"jpg\"]}]}"),
    )]
    fn system_ui_file_dialog_create(
        args: &FileDialogCreateArgs,
        result: &mut FileDialogCreateResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let dialog = args.dialog()?;
        *result = ctx.with_module_state::<SystemUiState, _>(|state| {
            let available = state.ui.available();
            let request = if available {
                state.ui.open_file_dialog(dialog).map(Some)
            } else {
                state.ui.checked_file_dialog(&dialog).map(|_| None)
            };
            request
                .map(|request| FileDialogCreateResult {
                    request,
                    path: file_dialog_path(available).to_owned(),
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

    /// What `system_ui.file_dialog.create` would show: the box and its window checked.
    #[plan]
    fn system_ui_file_dialog_create_plan(
        args: &FileDialogCreateArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let dialog = args.dialog()?;
        let shows = ctx.with_module_state::<SystemUiState, _>(|state| {
            state
                .ui
                .checked_file_dialog(&dialog)
                .map(|_| state.ui.available())
                .map_err(CommandError)
        })??;
        Ok(planned(if shows {
            "the system would show the box of files over its window"
        } else {
            "nothing would show: the engine shows no box of files on this system yet"
        }))
    }

    /// The arguments of `system_ui.file_dialog.list`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.file_dialog_list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct FileDialogListArgs {
        /// The window whose boxes are listed; absent, every window.
        #[reflect(length(1..=WINDOW_MAX_BYTES))]
        pub parent: Option<String>,
    }

    /// A box of files that waits for its answer.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.file_dialog_said", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct FileDialog {
        /// The number of its request.
        pub request: u64,
        /// `asked`: it waits for its turn; `open`: the system shows it.
        #[reflect(trusted)]
        pub state: String,
        /// Its window.
        #[reflect(trusted)]
        pub parent: Option<String>,
        /// `open`, `save` or `folder`.
        #[reflect(trusted)]
        pub kind: String,
        /// Whether several files may be chosen.
        pub many: bool,
        /// What the choice is for.
        pub title: String,
        /// The ends of the files that may be chosen; none for every file.
        pub extensions: Vec<String>,
    }

    fn said(view: &FileDialogView) -> FileDialog {
        let dialog = &view.dialog;
        FileDialog {
            request: view.request,
            state: view.state.name().to_owned(),
            parent: view.parent.map(|parent| parent.to_string()),
            kind: dialog.kind.name().to_owned(),
            many: dialog.many,
            title: dialog.title.clone(),
            extensions: dialog
                .filters
                .iter()
                .flat_map(|filter| filter.extensions.iter().cloned())
                .collect(),
        }
    }

    /// What `system_ui.file_dialog.list` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.file_dialog_list_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct FileDialogList {
        /// The boxes of files, the oldest first.
        pub file_dialogs: Vec<FileDialog>,
    }

    /// The boxes of files that wait for an answer: what they ask, where they stand.
    #[command(name = "system_ui.file_dialog.list", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn system_ui_file_dialog_list(
        args: &FileDialogListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<FileDialogList, CommandError> {
        let parent = args.parent.as_deref().map(window_of).transpose()?;
        ctx.with_module_state::<SystemUiState, _>(|state| FileDialogList {
            file_dialogs: state
                .ui
                .file_dialogs()
                .iter()
                .filter(|view| parent.is_none() || view.parent == parent)
                .map(said)
                .collect(),
        })
    }

    /// The arguments of `system_ui.file_dialog.wait`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.file_dialog_wait_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct FileDialogWaitArgs {
        /// The request, as `system_ui.file_dialog.create` gave it.
        pub request: u64,
        /// How long the wait lasts at most, in milliseconds; at most
        /// `system_ui.os_dialog.wait_max_ms`. 0 answers at once.
        pub timeout_ms: u32,
    }

    /// What `system_ui.file_dialog.wait` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "system_ui.file_dialog_wait_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct FileDialogWaitResult {
        /// `answered`, `cancelled` when nothing was chosen, or `pending` when the delay passed first.
        #[reflect(trusted)]
        pub state: String,
        /// The paths chosen, whole.
        #[reflect(path)]
        pub paths: Vec<String>,
        /// Who answered: `person`, `command` when the box was closed by one, or `system` when its
        /// window closed.
        #[reflect(trusted)]
        pub origin: Option<String>,
    }

    /// Fixed (format): the state of a box of files not answered yet.
    const PENDING: &str = "pending";

    /// What the preparation hands the job: the boxes of files, and the longest wait.
    struct FileDialogsOfJob {
        file_dialogs: Arc<FileDialogShared>,
        wait_max: Duration,
    }

    /// Wait until a box of files is answered, at most a delay; answers the paths and who chose them.
    ///
    /// A background job, never on a thread of the image. The delay passed is an answer (`pending`),
    /// not a failure: ask again.
    #[command(
        name = "system_ui.file_dialog.wait",
        effect = observe,
        phase = background,
        scope = global,
        priority = interactive,
        prepared_at_boundary = file_dialog_wait_prepare,
        errors(FILE_DIALOG_UNKNOWN),
        example(args = "{\"request\":\"1\",\"timeout_ms\":1000}"),
    )]
    fn system_ui_file_dialog_wait(
        args: &FileDialogWaitArgs,
        result: &mut FileDialogWaitResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let handed = ctx
            .handed()
            .and_then(|handed| handed.downcast_ref::<FileDialogsOfJob>());
        let state = handed.and_then(
            |FileDialogsOfJob {
                 file_dialogs,
                 wait_max,
             }| {
                let timeout = Duration::from_millis(u64::from(args.timeout_ms)).min(*wait_max);
                file_dialogs.waited(args.request, timeout)
            },
        );
        let state = state.ok_or_else(|| CommandError(unknown_file_dialog()))?;
        let name = if let FileDialogState::Answered(answer) = &state {
            let text = |path: &PathBuf| path.to_string_lossy().into_owned();
            result.paths = answer.paths.iter().map(text).collect();
            result.origin = Some(answer.origin.name().to_owned());
            state.name()
        } else {
            PENDING
        };
        name.clone_into(&mut result.state);
        Ok(JobStep::Done)
    }

    fn file_dialog_wait_prepare(
        _args: &FileDialogWaitArgs,
        _result: &mut FileDialogWaitResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| {
            let wait_max = state.ui.shared.values.load().os_dialog.wait_max_ms;
            Prepared::Job(Box::new(FileDialogsOfJob {
                file_dialogs: Arc::clone(&state.ui.file_dialogs),
                wait_max: Duration::from_millis(u64::from(wait_max)),
            }))
        })
    }

    /// The arguments of `system_ui.file_dialog.destroy`.
    #[t3dd_command::command_args]
    #[reflect(name = "system_ui.file_dialog_destroy_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct FileDialogDestroyArgs {
        /// The request, as `system_ui.file_dialog.create` gave it.
        pub request: u64,
    }

    /// Close a box of files: nothing is chosen.
    ///
    /// Nothing when it is answered already.
    #[command(
        name = "system_ui.file_dialog.destroy",
        effect = control,
        scope = global,
        idempotent,
        errors(FILE_DIALOG_UNKNOWN),
        example(args = "{\"request\":\"1\"}"),
    )]
    fn system_ui_file_dialog_destroy(
        args: &FileDialogDestroyArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        ctx.with_module_state::<SystemUiState, _>(|state| {
            state.ui.close_file_dialog(args.request)
        })?
        .map_err(CommandError)?;
        Ok(Applied::Done)
    }

    /// What `system_ui.file_dialog.destroy` would close.
    #[plan]
    fn system_ui_file_dialog_destroy_plan(
        args: &FileDialogDestroyArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        ctx.with_module_state::<SystemUiState, _>(|state| state.ui.file_dialog(args.request))?
            .ok_or_else(|| CommandError(unknown_file_dialog()))?;
        Ok(planned("the box of files would close, nothing chosen"))
    }

    /// A person chose files, or a folder; the box is closed.
    ///
    /// Its words: the request, then the number of paths. `system_ui.file_dialog.wait` gives them.
    #[event_topic(name = "system_ui.file_dialog.answered")]
    pub(crate) type Answered;

    /// A box of files is closed, nothing chosen.
    ///
    /// Its words: the request, then who closed it: 0 a person, 1 a command, 2 the system, whose window
    /// closed.
    #[event_topic(name = "system_ui.file_dialog.cancelled")]
    pub(crate) type Cancelled;
}

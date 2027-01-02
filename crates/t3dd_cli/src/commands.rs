//! The commands the tool serves itself (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/012-commandes-surface-de-commande.md §9.1): `host.list`,
//! `host.launch`, `utcp.get_manual` and `utcp.export_manual`, `mcp.get_client_config`,
//! `http.enable`, `http.disable` and `http.status`. They read what the tool knows of its process — the private
//! folder where the hosts announce themselves, the gate it serves — through [`ToolContext`], set
//! once when the tool starts serving: the facade gives a program no state to publish with its
//! registry.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_command::{CommandError, Registry, command_args, command_result};
use t3dd_mcp::{McpSettings, SettingsInbox};
use t3dd_project_settings::VcsSettings;
use t3dd_utcp::{TEMPLATES_MOST, UtcpSettings};

use crate::http::{HttpGate, HttpRunning};
use crate::relay::ToolHost;
use crate::settings::{
    CliSettings, HttpSettings, LAUNCH_ARGS_MOST, PATH_BYTES_MOST, ProviderSettings,
};

/// What makes the gate the server of HTTP serves, at each `http.enable`: its own source of the
/// tool's registry, of the scopes `http.*`, and its own connection to the host the tool is
/// attached to, made only then.
pub(crate) type HttpMaker = Box<dyn Fn() -> Result<Arc<HttpGate>, CommandError> + Send + Sync>;

/// What the commands of the tool read of its process, and the running copies of its settings,
/// followed at each lot that changes them.
pub(crate) struct ToolContext {
    /// The private folder where the hosts announce themselves (`link.socket_dir`); `None` when
    /// the system gives none.
    pub(crate) private_dir: Option<PathBuf>,
    /// The words of the command line of the tool that chose that folder (`--project`, `--fact
    /// os.user_runtime_dir=…`, `--fact os.user_config_dir=…`), made absolute: given again to a
    /// client of MCP, and to the host it launches (`mcp.get_client_config`).
    pub(crate) private_folder_words: Vec<String>,
    /// The tool's registry, held weakly: what takes a job of the tool again
    /// (`crate::step_waker`).
    pub(crate) registry: Weak<Registry>,
    /// `cli.*`, as the registry published it last.
    pub(crate) cli: Mutex<CliSettings>,
    /// `utcp.*`, as the registry published it last.
    pub(crate) utcp: Mutex<UtcpSettings>,
    /// `http.*`, as the registry published it last; the server reads it at each request.
    pub(crate) http_settings: Arc<Mutex<HttpSettings>>,
    /// The scopes `http.grants` and `http.confirm_classes` give, made once per copy of `http.*`:
    /// what a source of the server of HTTP is given at each call.
    pub(crate) http_grants: Mutex<t3dd_command::Grants>,
    /// `cli.provider.*`, as the registry published it last; the launch of the provider `dev`
    /// reads it at each call.
    pub(crate) provider: Arc<Mutex<ProviderSettings>>,
    /// `project.vcs.*`, as the registry published it last: what `project.create` prepares for git.
    pub(crate) vcs: Mutex<VcsSettings>,
    /// `mcp.*`, as the registry published it last: what a server of MCP made later starts with.
    pub(crate) mcp: Mutex<McpSettings>,
    /// The box of the settings of the server of MCP of the standard input, in `t3dd mcp`.
    pub(crate) mcp_inbox: OnceLock<SettingsInbox>,
    /// The gate the tool serves: what `utcp.get_manual` reads the catalogue from.
    pub(crate) host: Mutex<Weak<ToolHost>>,
    /// What makes the gate of the server of HTTP, where the tool serves (`t3dd serve`,
    /// `t3dd mcp`); none in a call of the terminal, which ends with its answer.
    pub(crate) http_maker: OnceLock<HttpMaker>,
    /// The server of HTTP, while it runs.
    pub(crate) http: Mutex<Option<HttpRunning>>,
    /// What ends what the server waits for when the tool stops.
    pub(crate) stops: Mutex<Stops>,
}

/// What ends what the server of the tool waits for, when the tool stops: a stop signal heard
/// beside the facade, or the stop of the host itself (`engine.stop`, a signal under Windows).
#[derive(Default)]
pub(crate) struct Stops {
    /// The tool stops: an action given from now on runs at once.
    stopped: bool,
    /// The actions given, run once at the stop.
    actions: Vec<crate::stop::OnStop>,
}

impl ToolContext {
    /// Runs `action` when the tool stops, or now when it stops already.
    pub(crate) fn on_stop(&self, action: crate::stop::OnStop) {
        let mut stops = self.stops.locked();
        if stops.stopped {
            drop(stops);
            action();
        } else {
            stops.actions.push(action);
        }
    }

    /// The tool stops: every action given runs, once.
    /// The server of HTTP goes too, its files first: `http.enable` refuses to start it again
    /// once the tool stops.
    pub(crate) fn stop(&self) {
        let actions = {
            let mut stops = self.stops.locked();
            stops.stopped = true;
            std::mem::take(&mut stops.actions)
        };
        // Taken after the mark is raised: an `http.enable` that holds the server now reads the
        // mark before it keeps a server it started.
        self.stop_http();
        for action in actions {
            action();
        }
    }

    /// The server of HTTP stops with the tool, waiting for nothing here (`run` waits for its
    /// answers); one that `http.disable` stopped before has what it cuts said by the process too.
    pub(crate) fn stop_http(&self) {
        // Let go once the lock is given back, which a call in flight (`http.status`) may wait for.
        let running = self.http.locked().take();
        if let Some(running) = running {
            running.stop_with_the_tool();
        } else {
            crate::http::tool_stops();
        }
    }

    /// Whether the tool stops.
    pub(crate) fn stopped(&self) -> bool {
        self.stops.locked().stopped
    }

    /// How long `host.launch` waits for the announcement of the host it launched, and how often
    /// it looks for it: `cli.call_timeout_ms` and `cli.launch_look_ms`, as they are now.
    pub(crate) fn launch_wait_and_look(&self) -> (Duration, Duration) {
        let cli = self.cli.locked();
        (cli.call_timeout(), cli.launch_look())
    }

    /// The most arguments `host.launch` gives a host: `cli.launch_args_max`, as it is now.
    pub(crate) fn launch_args_max(&self) -> u32 {
        self.cli.locked().launch_args_max()
    }
}

/// The refusal of a launch given more arguments than the setting admits.
static TOO_MANY_ARGS: t3dd_base::MessageTemplate = t3dd_base::MessageTemplate::checked(
    "a host is launched with {most} arguments at most",
    &["most"],
    Some("give fewer arguments, or raise cli.launch_args_max"),
    None,
);

/// The refusal of a server of HTTP asked while the tool stops.
static STOPPING: t3dd_base::MessageTemplate = t3dd_base::MessageTemplate::checked(
    "the tool stops: its server of HTTP is not started again",
    &[],
    None,
    None,
);

/// The refusal when the system gives no private folder.
static NO_FOLDER: t3dd_base::MessageTemplate = t3dd_base::MessageTemplate::checked(
    "no private folder: link.socket_dir is empty and the system gives none",
    &[],
    Some("set link.socket_dir"),
    Some(t3dd_settings::commands::commands::SetCommand::NAME),
);

/// The refusal of a launch, or of a list of the hosts, without a private folder: none would be
/// found where the host announces itself.
pub(crate) fn no_private_folder() -> CommandError {
    t3dd_utcp::refusal_of(t3dd_command::codes::UNAVAILABLE, &NO_FOLDER, Vec::new())
}

/// The refusal of what the tool no longer starts once it stops.
pub(crate) fn stopping() -> CommandError {
    t3dd_utcp::refusal_of(t3dd_command::codes::UNAVAILABLE, &STOPPING, Vec::new())
}

/// The context of the commands of the tool, set once by the process when it starts serving.
pub(crate) static CONTEXT: OnceLock<ToolContext> = OnceLock::new();

/// One host announced, as `host.list` lists it.
#[command_result]
#[reflect(name = "host.row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct HostRow {
    /// The number of its process.
    pub pid: u32,
    /// Its kind (`game`, `editor`, `server`, `tool`), as it announces it.
    #[reflect(untrusted)]
    pub kind: String,
    /// Its project, as it announces it.
    #[reflect(untrusted)]
    pub project: String,
    /// The folder of its project: what names it to `--attach`, after a restart too.
    #[reflect(untrusted)]
    pub project_folder: String,
    /// The version of the wire it speaks.
    #[reflect(untrusted)]
    pub wire: String,
    /// Whether it answers: a host killed leaves its announcement behind and does not.
    pub reachable: bool,
    /// The file of its announcement: what `--attach` takes.
    #[reflect(trusted)]
    pub announcement: String,
}

/// The hosts announced.
#[command_result]
#[reflect(name = "host.list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct HostList {
    /// The private folder read.
    #[reflect(trusted)]
    pub folder: String,
    /// The hosts, by their process numbers.
    pub hosts: Vec<HostRow>,
}

/// The arguments of `host.launch`.
#[command_args]
#[reflect(name = "host.launch_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LaunchArgs {
    /// The program of the host: a path, or a name found on the search path.
    #[reflect(length(1..=PATH_BYTES_MOST))]
    pub program: String,
    /// Its arguments, as many as `cli.launch_args_max` admits, which give it no scope: those pass by
    /// `host_grant` alone.
    #[reflect(length(0..=LAUNCH_ARGS_MOST))]
    pub host_args: Vec<String>,
    /// The scopes the host grants to a connection of an agent (`--grant` of its launch): classes
    /// of effect and `admin`, separated by commas, each one the caller holds; empty: none. The
    /// one way to give the host scopes: `args` passes none.
    #[reflect(length(0..=GRANT_BYTES_MOST))]
    pub host_grant: String,
}

/// Fixed (structure): the longest list of scopes `host.launch` passes: every class of effect and
/// `admin`, named once each, with room.
const GRANT_BYTES_MOST: u32 = 256;

/// The first word of `args`, the arguments a launch gives a host, that is an option of the facade
/// other than those it admits: `--project`, and `--fact os.user_runtime_dir=…` (where the host
/// announces itself). Every other option of the facade is refused, whatever its value: `--grant`
/// gives scopes; `--set` may set a setting of scopes; `--settings-file`, and `--fact` of any other
/// fact (the folder of configuration of the person among them, where the file of the user is
/// read), change where the settings come from. A project gives no scope: every setting of scopes
/// is read from the person and the session only (`user, session`), never from a project. The
/// words that are no option of the facade pass, as the program reads them. Every word is read,
/// past `--` too: the program decides what it gives the facade, and the facade reads its options
/// wherever they are.
fn refused_word(args: &[String]) -> Option<&str> {
    use t3dd_settings::fact_names::USER_RUNTIME_DIR;
    let fact = t3dd_settings::file::FACT_FLAG.trim_start_matches('-');
    let mut words = args.iter().map(String::as_str);
    while let Some(word) = words.next() {
        let Some((flag, inline)) = crate::entry::host_flag_of(word) else {
            continue;
        };
        let value = if inline {
            word.split_once('=').map(|(_, value)| value)
        } else {
            words.next()
        };
        let admitted = flag.name == crate::entry::PROJECT_FLAG
            || (flag.name == fact
                && value
                    .and_then(|value| value.split_once('='))
                    .map(|(name, _)| name)
                    == Some(USER_RUNTIME_DIR));
        if !admitted {
            return Some(word);
        }
    }
    None
}

/// Refuses the arguments of a launch when they are more than `most` (`cli.launch_args_max`).
pub(crate) fn check_launch_args(args: &[String], most: u32) -> Result<(), CommandError> {
    if t3dd_base::saturated_u32(args.len()) <= most {
        return Ok(());
    }
    Err(t3dd_utcp::refusal_of(
        t3dd_command::codes::INVALID_ARGUMENTS,
        &TOO_MANY_ARGS,
        vec![("most", most.to_string())],
    ))
}

/// The refusal of a scope the caller of `host.launch` does not hold, or that is no scope.
static GRANT_REFUSED: t3dd_base::MessageTemplate = t3dd_base::MessageTemplate::checked(
    "the scope {scope} is not granted to the host launched: {why}",
    &["scope", "why"],
    Some("grant only the classes of effect, and admin, that you hold yourself"),
    None,
);

/// The words `host.launch` gives the program: its arguments, then `--grant` with the scopes of
/// `grant` when there are some, each bounded by `caller`, the scopes of whoever calls: a launch
/// never grants more than its caller holds.
///
/// # Errors
///
/// `command.invalid_arguments` for a word that is no scope; `command.permission_denied` for a
/// scope the caller does not hold outright, or for an option of the facade the arguments of the
/// host do not admit ([`refused_word`]).
pub(crate) fn launch_words(
    args: &[String],
    grant: &str,
    caller: t3dd_command::Grants,
) -> Result<Vec<std::ffi::OsString>, CommandError> {
    use t3dd_command::{Grants, codes};
    let refused = |code, scope: &str, why: &str| {
        t3dd_utcp::refusal_of(
            code,
            &GRANT_REFUSED,
            vec![("scope", scope.to_owned()), ("why", why.to_owned())],
        )
    };
    let mut scopes: Vec<&str> = Vec::new();
    for (scope, granted) in Grants::launch_scopes(grant) {
        scopes.push(scope);
        let held = match granted {
            Some(granted) => caller.holds(granted),
            None => {
                return Err(refused(
                    codes::INVALID_ARGUMENTS,
                    scope,
                    "it is no class of effect, nor admin",
                ));
            }
        };
        if !held {
            return Err(refused(
                codes::PERMISSION_DENIED,
                scope,
                "the caller does not hold it",
            ));
        }
    }
    if let Some(word) = refused_word(args) {
        return Err(refused(
            codes::PERMISSION_DENIED,
            word,
            "the arguments of the host take, of the options of the facade, --project and --fact os.user_runtime_dir only; scopes pass by host_grant",
        ));
    }
    let mut words: Vec<std::ffi::OsString> = args.iter().map(Into::into).collect();
    if !scopes.is_empty() {
        words.push(format!("--{}", crate::entry::GRANT).into());
        words.push(scopes.join(Grants::LAUNCH_SCOPE_SEPARATOR).into());
    }
    Ok(words)
}

/// The host launched.
#[command_result]
#[reflect(name = "host.launch_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Launched {
    /// The number of its process.
    pub pid: u32,
    /// Its kind, as it announces it.
    #[reflect(untrusted)]
    pub kind: String,
    /// Its project, as it announces it.
    #[reflect(untrusted)]
    pub project: String,
}

/// The arguments of `utcp.get_manual`.
#[command_args]
#[reflect(name = "utcp.manual_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ManualArgs {
    /// The templates to write (`cli`, `http`, `sse`); none: those of `utcp.templates`.
    #[reflect(length(0..=TEMPLATES_MOST))]
    pub templates: Vec<String>,
}

/// A manual of UTCP.
#[command_result]
#[reflect(name = "utcp.manual_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Manual {
    /// The manual UTCP 1.1, as JSON: its texts come from the catalogue.
    #[reflect(untrusted)]
    pub manual: String,
}

/// Fixed (structure): the longest name of the server in the configuration of a client of MCP: a
/// key of a file a person reads, never a path.
const SERVER_NAME_BYTES_MOST: u32 = 64;

/// The arguments of `mcp.get_client_config`.
#[command_args]
#[reflect(name = "mcp.client_config_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ClientConfigArgs {
    /// The name the client gives the server in its configuration; empty: `t3dd`.
    #[reflect(length(0..=SERVER_NAME_BYTES_MOST))]
    pub(crate) client: String,
    /// The program of a host the client launches through the tool (`t3dd mcp --launch`), and
    /// stops when it leaves; empty: the client reaches the host the tool serves, or the one that
    /// answers.
    #[reflect(length(0..=PATH_BYTES_MOST))]
    pub(crate) launch_program: String,
}

/// What a client of MCP is configured with to reach the engine through the tool.
#[command_result]
#[reflect(name = "mcp.client_config", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ClientConfig {
    /// The program the client runs: `utcp.cli.program`, the tool as a client finds it.
    #[reflect(trusted)]
    pub(crate) program: String,
    /// Its arguments: `mcp`, the words that choose the private folder, then `--launch <program>`
    /// when one is asked, else `--attach <pid>` when the tool serves a host now.
    #[reflect(trusted)]
    pub(crate) args: Vec<String>,
    /// The entry of the configuration, as JSON: `mcpServers`, its server of the type `stdio`.
    #[reflect(untrusted)]
    pub(crate) config: String,
}

/// The arguments of `http.enable`.
#[command_args]
#[reflect(name = "http.enable_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct HttpEnableArgs {
    /// The port of 127.0.0.1; 0: `http.port`.
    #[reflect(range(0..=crate::settings::PORT_MOST))]
    pub port: u32,
}

/// What the HTTP server of the tool is.
#[command_result]
#[reflect(name = "http.state", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct HttpState {
    /// Whether it is on.
    pub on: bool,
    /// Its address, `127.0.0.1:<port>`; empty when off.
    #[reflect(trusted)]
    pub address: String,
    /// Its port; 0 when off.
    pub port: u32,
    /// The connections it serves now.
    pub connections: u64,
    /// The origins of a browser it admits (`http.allowed_origins`).
    #[reflect(trusted)]
    pub allowed_origins: Vec<String>,
}

/// The arguments of `utcp.export_manual`.
#[command_args]
#[reflect(name = "utcp.export_manual_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ExportManualArgs {
    /// The file, a logical path `root:relative`.
    #[reflect(length(1..=PATH_BYTES_MOST), path)]
    pub path: String,
    /// The templates to write (`cli`, `http`, `sse`); none: those of `utcp.templates`.
    #[reflect(length(0..=TEMPLATES_MOST))]
    pub templates: Vec<String>,
}

/// The manual written.
#[command_result]
#[reflect(name = "utcp.exported_manual", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ExportedManual {
    /// The file written.
    #[reflect(trusted)]
    pub path: String,
    /// Its length.
    pub bytes: u64,
}

/// The commands of the tool.
#[t3dd_command::command_set]
pub(crate) mod tool_commands {
    use std::ffi::OsString;
    use std::path::Path;

    use t3dd_base::MessageTemplate;
    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, JobCtx, JobStep, ObserveCtx, PersistCtx,
        Plan, StoragePath, codes,
    };
    use t3dd_mcp::McpHost as _;
    use t3dd_utcp::{Template, TemplateSet, refusal_of, utcp_manual};

    use super::{
        CONTEXT, ClientConfig, ClientConfigArgs, ExportManualArgs, ExportedManual, HostList,
        HostRow, HttpEnableArgs, HttpState, LaunchArgs, Launched, Manual, ManualArgs, ToolContext,
    };
    use crate::hosts::{Launching, announced_hosts, reap_when_it_ends, unreadable};

    /// The state of a job of `host.launch`: the launch, and what takes the job again between two
    /// looks; both go with the job.
    struct LaunchJob {
        launching: Launching,
        _waker: crate::step_waker::StepWaker,
    }

    /// The refusal of a command of the tool called before the tool serves.
    static NOT_SERVING: MessageTemplate =
        MessageTemplate::checked("the tool does not serve its commands yet", &[], None, None);

    /// The refusal of a launch whose waker could not start.
    static NO_WAKER: MessageTemplate = MessageTemplate::checked(
        "the launch has no thread to look again for the announcement: {why}",
        &["why"],
        None,
        None,
    );

    /// The refusal of a template unknown.
    static UNKNOWN_TEMPLATE: MessageTemplate = MessageTemplate::checked(
        "{template} is not a template of UTCP: cli, http or sse",
        &["template"],
        None,
        None,
    );

    /// The context of the tool, once it serves.
    fn context() -> Result<&'static ToolContext, CommandError> {
        CONTEXT
            .get()
            .ok_or_else(|| refusal_of(codes::UNAVAILABLE, &NOT_SERVING, Vec::new()))
    }

    /// The private folder of the hosts.
    fn private_dir(context: &ToolContext) -> Result<&Path, CommandError> {
        context
            .private_dir
            .as_deref()
            .ok_or_else(super::no_private_folder)
    }

    /// List the hosts announced in the private folder, and say which answer.
    ///
    /// A host announces itself by a file of the private folder of the person (`link.socket_dir`)
    /// while its module `link` is on. A host killed leaves its file behind: it is listed, said
    /// not reachable. `--attach` takes the folder of a project, its name, the number of a process or
    /// the file of an announcement.
    #[command(
        name = "host.list",
        effect = observe,
        phase = immediate,
        scope = global,
        example(args = "{}"),
    )]
    pub(crate) fn host_list(
        _args: &t3dd_command::NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<HostList, CommandError> {
        let dir = private_dir(context()?)?;
        let hosts = announced_hosts(dir).map_err(|error| unreadable(dir, &error))?;
        Ok(HostList {
            folder: dir.to_string_lossy().into_owned(),
            hosts: hosts
                .into_iter()
                .map(|host| HostRow {
                    pid: host.announcement.pid,
                    kind: host.announcement.host,
                    project: host.announcement.project,
                    project_folder: host.announcement.project_folder,
                    wire: host.announcement.wire,
                    reachable: host.reachable,
                    announcement: host.file.to_string_lossy().into_owned(),
                })
                .collect(),
        })
    }

    /// Launch a host as a child of the tool and wait for its announcement.
    ///
    /// A job: the program runs with its standard input closed; it outlives the tool, which waits
    /// for its end on a thread of its own while it runs. Each step looks once for the announcement
    /// of the host in the private folder, then the job sleeps, taken again every
    /// `cli.launch_look_ms` by the one thread of the tool that takes jobs again, within
    /// `cli.call_timeout_ms`; no thread of the scheduler waits meanwhile. A host that does not
    /// announce itself in time is stopped, with its group under Unix, and so is one whose job is
    /// cancelled. `host_grant` gives the host `--grant`, never more than the caller holds;
    /// `host_args` gives it no scope. Reserved to `admin`: it chooses a program the tool runs.
    #[command(
        name = "host.launch",
        effect = control,
        phase = background,
        scope = global,
        admin,
        example(args = r#"{"program": "p1-simulation", "host_args": [], "host_grant": "control"}"#),
    )]
    pub(crate) fn host_launch(
        args: &LaunchArgs,
        out: &mut Launched,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let context = context()?;
        if ctx.is_cancelled() {
            // Never `Done`, which would end the job finished: the scheduler, which reads the
            // cancellation before the next step, ends it cancelled, and its state goes with it —
            // the launch given up stops the program it launched.
            return Ok(JobStep::Continue);
        }
        let (job, caller) = (ctx.job(), ctx.caller_grants());
        let launch = ctx.state(|_| {
            super::check_launch_args(&args.host_args, context.launch_args_max())?;
            let (wait, look) = context.launch_wait_and_look();
            let dir = private_dir(context)?;
            let arguments: Vec<OsString> =
                super::launch_words(&args.host_args, &args.host_grant, caller)?;
            let launching = Launching::start(Path::new(&args.program), &arguments, dir, wait)?;
            let waker = crate::step_waker::process_wakers()
                .wake(context.registry.clone(), job, look)
                .map_err(|error| {
                    refusal_of(
                        codes::UNAVAILABLE,
                        &NO_WAKER,
                        vec![("why", error.to_string())],
                    )
                })?;
            Ok(LaunchJob {
                launching,
                _waker: waker,
            })
        })?;
        let Some(launched) = launch.launching.look()? else {
            // Not yet: the job sleeps, taken again by its waker after `cli.launch_look_ms`.
            ctx.sleep();
            return Ok(JobStep::Continue);
        };
        out.pid = launched.announcement.pid;
        out.kind = launched.announcement.host;
        out.project = launched.announcement.project;
        reap_when_it_ends(launched.child);
        Ok(JobStep::Done)
    }

    /// What `host.launch` would do.
    #[plan]
    fn host_launch_plan(args: &LaunchArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: {
                let granting = if args.host_grant.is_empty() {
                    String::new()
                } else {
                    format!(
                        ", granting {} to a connection of an agent,",
                        args.host_grant
                    )
                };
                format!(
                    "launch the host {}{granting} and wait for its announcement",
                    args.program
                )
            },
            ..Plan::default()
        })
    }

    /// Give the manual of UTCP of the catalogue the tool serves.
    ///
    /// One tool per command, named as the command, with a template that says how to call it:
    /// `cli` (`t3dd call`), `http` while the HTTP server of the tool is on. `templates` chooses
    /// among them; none given: those of `utcp.templates`.
    #[command(
        name = "utcp.get_manual",
        effect = observe,
        phase = immediate,
        scope = global,
        example(args = r#"{"templates": ["cli"]}"#),
    )]
    pub(crate) fn utcp_get_manual(
        args: &ManualArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Manual, CommandError> {
        Ok(Manual {
            manual: String::from_utf8_lossy(&manual_of(&args.templates)?).into_owned(),
        })
    }

    /// The manual of UTCP of the catalogue the tool serves, for the templates `templates` (none:
    /// those of `utcp.templates`), the server of HTTP offered while it runs.
    fn manual_of(templates: &[String]) -> Result<Vec<u8>, CommandError> {
        let context = context()?;
        let host = context
            .host
            .locked()
            .upgrade()
            .ok_or_else(|| refusal_of(codes::UNAVAILABLE, &NOT_SERVING, Vec::new()))?;
        let mut asked = None;
        for name in templates {
            let template = Template::from_name(name).ok_or_else(|| {
                refusal_of(
                    codes::INVALID_ARGUMENTS,
                    &UNKNOWN_TEMPLATE,
                    vec![("template", name.clone())],
                )
            })?;
            asked = Some(asked.unwrap_or(TemplateSet::NONE).with(template));
        }
        let http = context
            .http
            .locked()
            .as_ref()
            .and_then(|running| t3dd_utcp::HttpEndpoint::loopback(running.address()).ok());
        let endpoints = context.utcp.locked().endpoints(asked, http)?;
        Ok(utcp_manual(&host.catalog(), &endpoints)?.into_bytes())
    }

    /// The scopes of a write at the path given: its class, and a person for a file of settings.
    fn export_manual_check(
        registry: &t3dd_command::Registry,
        args: &ExportManualArgs,
        grants: t3dd_command::Grants,
    ) -> Result<bool, CommandError> {
        t3dd_command::write_waits_at(registry, t3dd_command::Effect::Persist, &args.path, grants)
    }

    /// Write the manual of UTCP of the catalogue the tool serves to a file.
    ///
    /// `path` is a logical path, `root:relative`; a file that exists is replaced, its version
    /// kept (`backup.restore` puts it back). `templates` as for `utcp.get_manual`.
    #[command(
        name = "utcp.export_manual",
        effect = persist,
        checked_by = export_manual_check,
        undone_by = t3dd_command::BACKUP_RESTORE,
        scope = global,
        undo = recoverable,
        example(args = r#"{"path": "project:utcp-manual.json", "templates": ["cli"]}"#),
    )]
    fn utcp_export_manual(
        args: &ExportManualArgs,
        out: &mut ExportedManual,
        ctx: &mut PersistCtx<'_>,
    ) -> HandlerResult {
        let path = StoragePath::parse(&args.path).ok_or_else(|| {
            refusal_of(
                codes::INVALID_ARGUMENTS,
                &NOT_A_PATH,
                vec![("path", args.path.clone())],
            )
        })?;
        let manual = manual_of(&args.templates)?;
        ctx.replace_file(&path, &manual)?;
        out.path = path.to_text();
        out.bytes = u64::try_from(manual.len()).unwrap_or(u64::MAX);
        Ok(Applied::Done)
    }

    /// What `utcp.export_manual` would change.
    #[plan]
    fn utcp_export_manual_plan(
        args: &ExportManualArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: format!(
                "write the manual of UTCP to {}, its previous version kept",
                args.path
            ),
            changes: vec![args.path.clone()],
            ..Plan::default()
        })
    }

    /// The refusal of a path that is no logical path.
    static NOT_A_PATH: MessageTemplate = MessageTemplate::checked(
        "not a logical path `root:relative`: {path}",
        &["path"],
        Some("name a root of the project, such as project:manual.json"),
        None,
    );

    /// The refusal of the server of HTTP where the tool does not serve.
    static NO_SERVER: MessageTemplate = MessageTemplate::checked(
        "the tool serves no HTTP in a call of the terminal, which ends with its answer",
        &[],
        Some(t3dd_base::joined_text!(
            "run `",
            t3dd_command::grammar::TOOL_NAME,
            " serve --http`, or call http.enable through `",
            t3dd_command::grammar::TOOL_NAME,
            " mcp`"
        )),
        None,
    );

    /// The refusal of a server of HTTP that does not start.
    static NOT_STARTED: MessageTemplate = MessageTemplate::checked(
        "the server of HTTP does not start: {why}",
        &["why"],
        Some("choose another http.port, or 0 for one the system gives"),
        Some(HttpStatusCommand::NAME),
    );

    /// What the server of HTTP is.
    fn http_state(context: &ToolContext) -> HttpState {
        let (on, address, port, connections) = match context.http.locked().as_ref() {
            Some(running) => (
                true,
                running.address().to_string(),
                u32::from(running.address().port()),
                running.connections(),
            ),
            None => Default::default(),
        };
        HttpState {
            on,
            address,
            port,
            connections,
            allowed_origins: context
                .http_settings
                .locked()
                .allowed_origins()
                .iter()
                .map(|origin| (*origin).to_owned())
                .collect(),
        }
    }

    /// Switch on the HTTP server of the tool, on 127.0.0.1.
    ///
    /// It serves MCP (`POST /mcp`), each command (`POST /v1/commands/<name>`) and the manual of
    /// UTCP (`GET /utcp`); a bearer token always asked, written with the port in the announcement
    /// of the tool in the private folder. `port` 0 takes `http.port`. Reserved to `admin`.
    #[command(
        name = "http.enable",
        effect = control,
        scope = global,
        admin,
        example(args = r#"{"port": 0}"#),
    )]
    pub(crate) fn http_enable(
        args: &HttpEnableArgs,
        out: &mut HttpState,
        _ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let context = context()?;
        let make = context
            .http_maker
            .get()
            .ok_or_else(|| refusal_of(codes::UNAVAILABLE, &NO_SERVER, Vec::new()))?;
        let dir = private_dir(context)?;
        let unchanged = |out: &mut HttpState| {
            *out = http_state(context);
            Ok(Applied::Unchanged)
        };
        if context.stopped() {
            return Err(super::stopping());
        }
        if context.http.locked().is_some() {
            return unchanged(out);
        }
        let port = match u16::try_from(args.port) {
            Ok(0) | Err(_) => context.http_settings.locked().port(),
            Ok(port) => port,
        };
        // Made and started without the lock of the server held: `http.status` and the stop of the
        // tool read it meanwhile.
        let started = crate::http::start(make()?, port, dir).map_err(|error| {
            refusal_of(
                codes::IO_FAILED,
                &NOT_STARTED,
                vec![("why", error.to_string())],
            )
        })?;
        let mut running = context.http.locked();
        if context.stopped() {
            // Stopped meanwhile: the server started goes, its files with it.
            drop(running);
            drop(started);
            return Err(super::stopping());
        }
        if running.is_some() {
            // Another call started one meanwhile: it is the server.
            drop(running);
            drop(started);
            return unchanged(out);
        }
        // Announced under the lock of the server: a client that finds it finds it on for
        // `http.status`, and `http.disable` stops it.
        if let Err(error) = started.announce() {
            drop(running);
            drop(started);
            return Err(refusal_of(
                codes::IO_FAILED,
                &NOT_STARTED,
                vec![("why", error.to_string())],
            ));
        }
        *running = Some(started);
        drop(running);
        *out = http_state(context);
        Ok(Applied::Done)
    }

    /// Give the configuration a client of MCP takes to reach the engine through the tool.
    ///
    /// The program is `utcp.cli.program`; its arguments `mcp` and the words that chose the private
    /// folder of this tool, then `--launch <program> -- <those words>` when `launch_program` names a
    /// host for the client to launch (the program made absolute when it is a path, the host
    /// announcing itself in the same folder), else `--attach <project>` when the tool serves a
    /// host now, so that the client finds the host of the same project again after a restart (its
    /// process number when it has no project). `client` names the server in the
    /// configuration of the client.
    #[command(
        name = "mcp.get_client_config",
        effect = observe,
        phase = immediate,
        scope = global,
        example(args = r#"{"client": "t3dd"}"#),
    )]
    pub(crate) fn mcp_get_client_config(
        args: &ClientConfigArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<ClientConfig, CommandError> {
        let context = context()?;
        let endpoints = context.utcp.locked().endpoints(None, None)?;
        let program = endpoints.program().to_owned();
        let mut words = vec![crate::entry::MCP.to_owned()];
        // The same private folder as this tool's: the client reaches the same hosts.
        words.extend(context.private_folder_words.iter().cloned());
        // The gate upgraded, then let go, once the lock is given back.
        let host = context.host.locked().upgrade();
        if !args.launch_program.is_empty() {
            // A path made absolute against the folder of this tool: the client launches the tool
            // from another folder. A bare name stays, found on the search path.
            let given = Path::new(&args.launch_program);
            let program = if given.components().count() > 1 {
                std::env::current_dir()
                    .map(|here| here.join(given))
                    .unwrap_or_else(|_| given.to_path_buf())
                    .to_string_lossy()
                    .into_owned()
            } else {
                args.launch_program.clone()
            };
            words.push(format!("--{}", crate::entry::LAUNCH));
            words.push(program);
            // The host announces itself in the same private folder, which the tool reads.
            words.push(crate::entry::ARGUMENTS_END.to_owned());
            words.extend(context.private_folder_words.iter().cloned());
        } else if let Some(named) = host.and_then(|host| {
            host.remote()
                .map(|remote| crate::hosts::lasting_name(&remote.announcement()))
        }) {
            words.push(format!("--{}", crate::terminal::ATTACH));
            words.push(named);
        }
        let config = t3dd_mcp::client_config(&args.client, &program, &words);
        Ok(ClientConfig {
            program,
            args: words,
            config,
        })
    }

    /// What `http.enable` would do.
    #[plan]
    fn http_enable_plan(
        _args: &HttpEnableArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: "switch on the HTTP server of the tool on 127.0.0.1".to_owned(),
            ..Plan::default()
        })
    }

    /// Switch off the HTTP server of the tool.
    ///
    /// Its announcement and its token are removed first; then it accepts no more, and the command
    /// ends without waiting. The calls it accepted are answered, this one included, within
    /// `command.stop_wait_max_ms`; what is left then is cut. The answer gives the port it had,
    /// which `http.enable` takes again.
    #[command(
        name = "http.disable",
        effect = control,
        undone_by = "http.enable",
        scope = global,
        admin,
        example(args = "{}"),
    )]
    pub(crate) fn http_disable(
        _args: &t3dd_command::NoArgs,
        out: &mut HttpState,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let context = context()?;
        *out = http_state(context);
        let Some(running) = context.http.locked().take() else {
            return Ok(Applied::Unchanged);
        };
        drop(running);
        out.on = false;
        ctx.site()
            .undone_by("http.enable", &HttpEnableArgs { port: out.port });
        Ok(Applied::Done)
    }

    /// What `http.disable` would do.
    #[plan]
    fn http_disable_plan(
        _args: &t3dd_command::NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: "switch off the HTTP server of the tool, the calls it accepted answered"
                .to_owned(),
            ..Plan::default()
        })
    }

    /// Say whether the HTTP server of the tool is on, its address, its connections.
    #[command(
        name = "http.status",
        effect = observe,
        phase = immediate,
        scope = global,
        example(args = "{}"),
    )]
    pub(crate) fn http_status(
        _args: &t3dd_command::NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<HttpState, CommandError> {
        Ok(http_state(context()?))
    }
}

// The names of the commands of the tool that `t3dd_utcp`, below it, cites, held once by
// `t3dd_command::grammar::cited_below`: each is the name declared here.
t3dd_base::named_below! {
    tool_commands::HttpStatusCommand::NAME => t3dd_command::grammar::cited_below::HTTP_STATUS,
    tool_commands::HttpEnableCommand::NAME => t3dd_command::grammar::cited_below::HTTP_ENABLE,
}

#[cfg(test)]
mod tests {
    use t3dd_command::{Effect, Grants, codes};

    use super::*;

    /// A launch takes as many arguments as the setting admits, and no more. Fault to see failing: the
    /// bound of the form, 4096, whatever the setting says.
    #[test]
    fn a_launch_takes_as_many_arguments_as_the_setting_admits() {
        let args = vec![String::from("word"); 17];
        assert!(check_launch_args(&args, 17).is_ok());
        let refused = check_launch_args(&args, 16);
        let code = refused.map_err(|error| error.code());
        assert_eq!(code, Err(codes::INVALID_ARGUMENTS));
    }

    /// A launch grants the host no more than its caller holds: the scopes passed as `--grant`
    /// after its arguments; a scope the caller lacks refused, and a word that is no scope.
    #[test]
    fn a_launch_grants_no_more_than_its_caller_holds() {
        let caller = Grants::NONE
            .grant(Effect::Observe)
            .grant(Effect::Control)
            .grant_admin();
        let args = vec!["--project".to_owned(), "/p".to_owned()];
        let words = launch_words(&args, " control, admin ", caller);
        assert_eq!(
            words.ok(),
            Some(
                ["--project", "/p", "--grant", "control,admin"]
                    .map(std::ffi::OsString::from)
                    .to_vec()
            )
        );
        assert_eq!(
            launch_words(&args, "", caller)
                .ok()
                .map(|words| words.len()),
            Some(2)
        );
        let beyond = launch_words(&args, "destroy", caller);
        assert!(beyond.is_err_and(|error| error.code() == codes::PERMISSION_DENIED));
        let unknown = launch_words(&args, "everything", caller);
        assert!(unknown.is_err_and(|error| error.code() == codes::INVALID_ARGUMENTS));
        let no_admin = launch_words(&args, "admin", Grants::NONE.grant(Effect::Control));
        assert!(no_admin.is_err_and(|error| error.code() == codes::PERMISSION_DENIED));
        // Of the options of the facade, the arguments of the host admit `--project` and the
        // folder of run alone, whatever the form; anything else is refused, past `--` too.
        for given in [
            vec!["--grant", "destroy"],
            vec!["--grant=destroy"],
            vec!["--set", "mcp.grants=[\"destroy\"]"],
            vec!["--set=frame.rate=60"],
            vec!["--set", "frame.rate=60"],
            vec!["--settings-file", "/tmp/scopes.toml"],
            vec!["--settings-file=/tmp/scopes.toml"],
            vec!["--fact", "os.user_config_dir=/tmp/elsewhere"],
            vec!["--fact=os.user_config_dir=/tmp/elsewhere"],
            vec!["--fact", "cpu.model=x"],
            vec!["--fact"],
            vec!["--", "--grant", "x"],
            vec!["run", "-p", "host", "--", "--fact=os.user_data_dir=/tmp/d"],
        ] {
            let given: Vec<String> = given.into_iter().map(str::to_owned).collect();
            let refused = launch_words(&given, "", caller);
            assert!(
                refused.is_err_and(|error| error.code() == codes::PERMISSION_DENIED),
                "{given:?}"
            );
        }
        let admitted: Vec<String> = [
            "run",
            "-p",
            "host",
            "--",
            "--project",
            "/p",
            "--project=/q",
            "--fact",
            "os.user_runtime_dir=/r",
            "--fact=os.user_runtime_dir=/s",
        ]
        .map(str::to_owned)
        .to_vec();
        assert!(launch_words(&admitted, "", caller).is_ok());
    }
}

/// The public names of the commands of the tool `t3dd`, written in clear: besides their declarations, the
/// one place they are written, since every other citation takes `<Function>Command::NAME`; a
/// renaming fails here.
#[cfg(test)]
mod declared_names {
    /// The names of the set, in their order.
    const NAMES: [&str; 8] = [
        "host.launch",
        "host.list",
        "http.disable",
        "http.enable",
        "http.status",
        "mcp.get_client_config",
        "utcp.export_manual",
        "utcp.get_manual",
    ];

    #[test]
    fn the_names_of_the_set_are_pinned() {
        t3dd_command::test_support::assert_names_pinned(&super::tool_commands::SET, &NAMES);
    }
}

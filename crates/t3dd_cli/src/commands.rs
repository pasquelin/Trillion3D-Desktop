//! The commands the tool serves itself (docs/design/commandes.md §9.1): `host.list`,
//! `host.launch`, `utcp.get_manual`. They read what the tool knows of its process — the private
//! folder where the hosts announce themselves, the gate it serves — through [`ToolContext`], set
//! once when the tool starts serving: the facade gives a program no state to publish with its
//! registry.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, Weak};
use std::time::Duration;

use t3dd_command::{command_args, command_result};

use crate::relay::ToolHost;

/// What the commands of the tool read of its process.
#[derive(Debug)]
pub(crate) struct ToolContext {
    /// The private folder where the hosts announce themselves (`link.socket_dir`); `None` when
    /// the system gives none.
    pub(crate) private_dir: Option<PathBuf>,
    /// How long `host.launch` waits for the announcement of the host it launched.
    pub(crate) launch_wait: Duration,
    /// How often it looks for that announcement.
    pub(crate) launch_look: Duration,
    /// The gate the tool serves: what `utcp.get_manual` reads the catalogue from.
    pub(crate) host: OnceLock<Weak<ToolHost>>,
    /// The values of `utcp.*`, the copy the registry published last.
    pub(crate) utcp: Mutex<t3dd_utcp::UtcpSettings>,
    /// What the server of HTTP serves, made when the tool serves (`t3dd serve`, `t3dd mcp`);
    /// none in a call of the terminal, which ends with its answer.
    pub(crate) http_gate: OnceLock<std::sync::Arc<crate::http::HttpGate>>,
    /// The server of HTTP, while it runs.
    pub(crate) http: Mutex<Option<crate::http::HttpRunning>>,
}

/// The context of the commands of the tool, set once by the process when it starts serving.
pub(crate) static CONTEXT: OnceLock<ToolContext> = OnceLock::new();

/// One host announced, as `host.list` lists it.
#[command_result]
#[reflect(name = "host.row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostRow {
    /// The number of its process.
    pub pid: u32,
    /// Its kind (`game`, `editor`, `server`, `tool`), as it announces it.
    #[reflect(untrusted)]
    pub kind: String,
    /// Its project, as it announces it.
    #[reflect(untrusted)]
    pub project: String,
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
pub struct HostList {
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
pub struct LaunchArgs {
    /// The program of the host: a path, or a name found on the search path.
    #[reflect(length(1..=4096))]
    pub program: String,
    /// Its arguments.
    #[reflect(length(0..=256))]
    pub args: Vec<String>,
}

/// The host launched.
#[command_result]
#[reflect(name = "host.launch_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Launched {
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
pub struct ManualArgs {
    /// The templates to write (`cli`, `http`, `sse`); none: those of `utcp.templates`.
    #[reflect(length(0..=3))]
    pub templates: Vec<String>,
}

/// A manual of UTCP.
#[command_result]
#[reflect(name = "utcp.manual_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manual {
    /// The manual UTCP 1.1, as JSON: its texts come from the catalogue.
    #[reflect(untrusted)]
    pub manual: String,
}

/// The arguments of `http.enable`.
#[command_args]
#[reflect(name = "http.enable_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HttpEnableArgs {
    /// The port of 127.0.0.1; 0: `http.port`.
    #[reflect(range(0..=65_535))]
    pub port: u32,
}

/// What the HTTP server of the tool is.
#[command_result]
#[reflect(name = "http.state", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HttpState {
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

/// Locks `mutex`, a lock a fallen thread left taken all the same.
pub(crate) fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The arguments of `utcp.export_manual`.
#[command_args]
#[reflect(name = "utcp.export_manual_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExportManualArgs {
    /// The file, a logical path `root:relative`.
    #[reflect(length(1..=crate::settings::PATH_BYTES_MOST), path)]
    pub path: String,
    /// The templates to write (`cli`, `http`, `sse`); none: those of `utcp.templates`.
    #[reflect(length(0..=3))]
    pub templates: Vec<String>,
}

/// The manual written.
#[command_result]
#[reflect(name = "utcp.exported_manual", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExportedManual {
    /// The file written.
    #[reflect(trusted)]
    pub path: String,
    /// Its length.
    pub bytes: u64,
}

/// The commands of the tool.
#[t3dd_command::command_set]
pub mod tool_commands {
    use std::ffi::OsString;
    use std::path::Path;

    use t3dd_base::MessageTemplate;
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, ObserveCtx, PersistCtx, Plan,
        StoragePath, codes,
    };
    use t3dd_mcp::McpHost as _;
    use t3dd_utcp::{Template, TemplateSet, utcp_manual};

    use super::{
        CONTEXT, ExportManualArgs, ExportedManual, HostList, HostRow, HttpEnableArgs, HttpState,
        LaunchArgs, Launched, Manual, ManualArgs, ToolContext, locked,
    };
    use crate::hosts::{announced_hosts, launch_host, refusal};

    /// The refusal of a command of the tool called before the tool serves.
    static NOT_SERVING: MessageTemplate =
        MessageTemplate::checked("the tool does not serve its commands yet", &[], None, None);

    /// The refusal when the system gives no private folder.
    static NO_FOLDER: MessageTemplate = MessageTemplate::checked(
        "no private folder: link.socket_dir is empty and the system gives none",
        &[],
        Some("set link.socket_dir"),
        Some("setting.set"),
    );

    /// The refusal of a folder that cannot be read.
    static UNREADABLE: MessageTemplate = MessageTemplate::checked(
        "the private folder {folder} cannot be read: {why}",
        &["folder", "why"],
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
            .ok_or_else(|| refusal(codes::UNAVAILABLE, &NOT_SERVING, &[]))
    }

    /// The private folder of the hosts.
    fn private_dir(context: &ToolContext) -> Result<&Path, CommandError> {
        context
            .private_dir
            .as_deref()
            .ok_or_else(|| refusal(codes::UNAVAILABLE, &NO_FOLDER, &[]))
    }

    /// List the hosts announced in the private folder, and say which answer.
    ///
    /// A host announces itself by a file of the private folder of the person (`link.socket_dir`)
    /// while its module `link` is on. A host killed leaves its file behind: it is listed, said
    /// not reachable. `--attach` takes the number of a process or the file of an announcement.
    #[command(
        name = "host.list",
        effect = observe,
        phase = immediate,
        scope = global,
        example(args = "{}"),
    )]
    fn host_list(
        _args: &t3dd_command::NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<HostList, CommandError> {
        let dir = private_dir(context()?)?;
        let hosts = announced_hosts(dir).map_err(|error| {
            refusal(
                codes::IO_FAILED,
                &UNREADABLE,
                &[
                    ("folder", dir.to_string_lossy().into_owned()),
                    ("why", error.to_string()),
                ],
            )
        })?;
        Ok(HostList {
            folder: dir.to_string_lossy().into_owned(),
            hosts: hosts
                .into_iter()
                .map(|host| HostRow {
                    pid: host.announcement.pid,
                    kind: host.announcement.host,
                    project: host.announcement.project,
                    wire: host.announcement.wire,
                    reachable: host.reachable,
                    announcement: host.file.to_string_lossy().into_owned(),
                })
                .collect(),
        })
    }

    /// Launch a host as a child of the tool and wait for its announcement.
    ///
    /// The program runs with its standard input closed; it outlives the tool. The call ends when
    /// the host announces itself in the private folder, within `cli.call_timeout_ms`; a host that
    /// does not is stopped. Reserved to `admin`: it chooses a program the tool runs.
    #[command(
        name = "host.launch",
        effect = control,
        scope = global,
        admin,
        example(args = r#"{"program": "p1-simulation", "args": []}"#),
    )]
    fn host_launch(
        args: &LaunchArgs,
        out: &mut Launched,
        _ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let context = context()?;
        let dir = private_dir(context)?;
        let arguments: Vec<OsString> = args.args.iter().map(OsString::from).collect();
        let launched = launch_host(
            Path::new(&args.program),
            &arguments,
            dir,
            context.launch_wait,
            context.launch_look,
        )?;
        out.pid = launched.announcement.pid;
        out.kind = launched.announcement.host;
        out.project = launched.announcement.project;
        Ok(Applied::Done)
    }

    /// What `host.launch` would do.
    #[plan]
    fn host_launch_plan(args: &LaunchArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: format!(
                "launch the host {} and wait for its announcement",
                args.program
            ),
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
    fn utcp_get_manual(args: &ManualArgs, _ctx: &ObserveCtx<'_>) -> Result<Manual, CommandError> {
        Ok(Manual {
            manual: String::from_utf8_lossy(&manual_of(&args.templates)?).into_owned(),
        })
    }

    /// The manual of UTCP of the catalogue the tool serves, for the templates `templates` (none:
    /// those of `utcp.templates`), the server of HTTP offered while it runs.
    fn manual_of(templates: &[String]) -> Result<Vec<u8>, CommandError> {
        let args = ManualArgs {
            templates: templates.to_vec(),
        };
        let host = context()?
            .host
            .get()
            .and_then(std::sync::Weak::upgrade)
            .ok_or_else(|| refusal(codes::UNAVAILABLE, &NOT_SERVING, &[]))?;
        let mut asked = None;
        for name in &args.templates {
            let template = Template::from_name(name).ok_or_else(|| {
                refusal(
                    codes::INVALID_ARGUMENTS,
                    &UNKNOWN_TEMPLATE,
                    &[("template", name.clone())],
                )
            })?;
            asked = Some(asked.unwrap_or(TemplateSet::NONE).with(template));
        }
        let context = context()?;
        let http = locked(&context.http)
            .as_ref()
            .and_then(|running| t3dd_utcp::HttpEndpoint::loopback(running.address()).ok());
        let endpoints = locked(&context.utcp).endpoints(asked, http)?;
        Ok(utcp_manual(&host.catalog(), &endpoints)?
            .as_bytes()
            .to_vec())
    }

    /// Write the manual of UTCP of the catalogue the tool serves to a file.
    ///
    /// `path` is a logical path, `root:relative`; a file that exists is replaced, its version
    /// kept (`backup.restore` puts it back). `templates` as for `utcp.get_manual`.
    #[command(
        name = "utcp.export_manual",
        effect = persist,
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
            refusal(
                codes::INVALID_ARGUMENTS,
                &NOT_A_PATH,
                &[("path", args.path.clone())],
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
        Some("run `t3dd serve --http`, or call http.enable through `t3dd mcp`"),
        None,
    );

    /// The refusal of a server of HTTP that does not start.
    static NOT_STARTED: MessageTemplate = MessageTemplate::checked(
        "the server of HTTP does not start: {why}",
        &["why"],
        Some("choose another http.port, or 0 for one the system gives"),
        Some("http.status"),
    );

    /// What the server of HTTP is.
    fn http_state(context: &ToolContext) -> HttpState {
        let running = locked(&context.http);
        let settings = context.http_gate.get().map(|gate| &gate.settings);
        HttpState {
            on: running.is_some(),
            address: running
                .as_ref()
                .map(|running| running.address().to_string())
                .unwrap_or_default(),
            port: running
                .as_ref()
                .map_or(0, |running| u32::from(running.address().port())),
            connections: running.as_ref().map_or(0, |running| running.connections()),
            allowed_origins: settings
                .map(|settings| {
                    settings
                        .allowed_origins()
                        .iter()
                        .map(|origin| (*origin).to_owned())
                        .collect()
                })
                .unwrap_or_default(),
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
    fn http_enable(
        args: &HttpEnableArgs,
        out: &mut HttpState,
        _ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let context = context()?;
        let gate = context
            .http_gate
            .get()
            .ok_or_else(|| refusal(codes::UNAVAILABLE, &NO_SERVER, &[]))?;
        let dir = private_dir(context)?;
        let mut running = locked(&context.http);
        if running.is_some() {
            drop(running);
            *out = http_state(context);
            return Ok(Applied::Unchanged);
        }
        let port = match u16::try_from(args.port) {
            Ok(0) | Err(_) => gate.settings.port(),
            Ok(port) => port,
        };
        let started =
            crate::http::start(std::sync::Arc::clone(gate), port, dir).map_err(|error| {
                refusal(
                    codes::IO_FAILED,
                    &NOT_STARTED,
                    &[("why", error.to_string())],
                )
            })?;
        *running = Some(started);
        drop(running);
        *out = http_state(context);
        Ok(Applied::Done)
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
    /// Its connections are cut, its calls in flight answered cut; its announcement and its token
    /// removed. The answer gives the port it had, which `http.enable` takes again.
    #[command(
        name = "http.disable",
        effect = control,
        scope = global,
        admin,
        example(args = "{}"),
    )]
    fn http_disable(
        _args: &t3dd_command::NoArgs,
        out: &mut HttpState,
        _ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let context = context()?;
        *out = http_state(context);
        let Some(running) = locked(&context.http).take() else {
            return Ok(Applied::Unchanged);
        };
        running.stop();
        out.on = false;
        Ok(Applied::Done)
    }

    /// What `http.disable` would do.
    #[plan]
    fn http_disable_plan(
        _args: &t3dd_command::NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: "switch off the HTTP server of the tool, its connections cut".to_owned(),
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
    fn http_status(
        _args: &t3dd_command::NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<HttpState, CommandError> {
        Ok(http_state(context()?))
    }
}

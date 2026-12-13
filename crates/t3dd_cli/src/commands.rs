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

/// The commands of the tool.
#[t3dd_command::command_set]
pub mod tool_commands {
    use std::ffi::OsString;
    use std::path::Path;

    use t3dd_base::MessageTemplate;
    use t3dd_command::{Applied, CommandError, ControlCtx, HandlerResult, ObserveCtx, Plan, codes};
    use t3dd_mcp::McpHost as _;
    use t3dd_utcp::{Template, TemplateSet, utcp_manual};

    use super::{
        CONTEXT, HostList, HostRow, LaunchArgs, Launched, Manual, ManualArgs, ToolContext,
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
        let endpoints = context()?
            .utcp
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .endpoints(asked, None)?;
        let manual = utcp_manual(&host.catalog(), &endpoints)?;
        Ok(Manual {
            manual: String::from_utf8_lossy(manual.as_bytes()).into_owned(),
        })
    }
}

//! The program `t3dd` (docs/design/commandes.md §3.1, §3.12): a host of the kind `tool`, started by
//! the facade with the arguments the facade reads (`--project`, `--set`, `--settings-file`,
//! `--fact`, `--grant`), serving the terminal, MCP (`t3dd mcp`) or HTTP (`t3dd serve`). The
//! commands of its domains are served by its registry; the others are relayed to the host it
//! attaches to, or launches.
//!
//! Each surface calls the tool's registry by a source of its own scopes, which the gate of the
//! registry judges at each call: the terminal with the scopes of a person, MCP of the standard
//! input with `mcp.grants` (the one way out of the registry, `GateHost`), HTTP with `http.grants`
//! (a local source of the registry). The settings of the tool are followed: a new copy published
//! by the registry is read at the next call.

use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};
use std::time::Instant;

use clap::{Arg, ArgAction, ArgMatches, Command};
use t3dd_base::{HostKind, HostProfile};
use t3dd_command::grammar::{DEV_DOMAIN, TOOL_ALIAS};
use t3dd_command::{
    AuthorKind, CallOrigin, CallSource, CommandError, Effect, Grants, JobState, Registry,
    ServiceWaker, Status, WrittenEnvelope,
};
use t3dd_engine::{
    HostLaunch, LaunchGrants, MainTrackHolder, ProgramCommands, ServedBy, error_text, start,
};
use t3dd_link::{ClientCall, ClientIdentity, HostAnnouncement, LinkClient, LinkSettings};
use t3dd_mcp::{GateHost, HostCall, McpHost, McpServer, McpSettings, ServeThreads};
use t3dd_process_transport::{CallSettings, LaunchDescription, LaunchSource, provider_declaration};
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::SettingSetDecl;
use t3dd_settings::file::{FACT_FLAG, FILE_FLAG, SET_FLAG};
use t3dd_utcp::UtcpSettings;

use crate::commands::{CONTEXT, HttpMaker, ToolContext, locked, tool_commands};
use crate::hosts::{LaunchedHost, announced_hosts_where, choose_host, launch_host, unreadable};
use crate::http::HttpGate;
use crate::local_gate::{LiveGrants, LocalGate, SharedGate};
use crate::relay::{Route, ToolHost};
use crate::remote::RemoteHost;
use crate::settings::{
    CliSettings, ColorMode, HttpSettings, OutputMode, ProviderSettings, TOOL_SETS,
};
use crate::terminal::{
    ATTACH, ATTACH_ID, FOLLOW, JSON, JSON_ID, STATUS_DONE, STATUS_FAILED, STATUS_LINK,
    STATUS_USAGE, call_of, cli_tree, code_status, exit_status, follow_of, for_a_person,
    global_arguments, leak_catalog, status_of,
};

/// An argument the facade reads, before the tool reads the rest: its identifier in the tree of
/// `clap`, its name without its dashes, the form of its value, and its help.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HostFlag {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) value: &'static str,
    pub(crate) help: &'static str,
}

/// Fixed (structure): the arguments the facade reads, as `t3dd_engine` and `t3dd_settings` name
/// them (`--project`, `--grant` by the facade; the others by the reader of the registry); their
/// identifiers apart from every field of a schema (`crate::terminal::ARGS_ID`).
pub(crate) static HOST_FLAGS: &[HostFlag] = &[
    HostFlag {
        id: "t3dd:project",
        name: "project",
        value: "FOLDER",
        help: "The folder of the project",
    },
    HostFlag {
        id: "t3dd:grant",
        name: "grant",
        value: "SCOPES",
        help: "The scopes granted to a connection of an agent (MCP)",
    },
    HostFlag {
        id: "t3dd:set",
        name: SET_FLAG.split_at(2).1,
        value: "NAME=VALUE",
        help: "A value of a setting, for this session",
    },
    HostFlag {
        id: "t3dd:settings-file",
        name: FILE_FLAG.split_at(2).1,
        value: "PATH",
        help: "A file of settings, for this session",
    },
    HostFlag {
        id: "t3dd:fact",
        name: FACT_FLAG.split_at(2).1,
        value: "NAME=VALUE",
        help: "A fact given (development)",
    },
];

/// Fixed (structure): the entry point that keeps the tool alive as a server.
const SERVE: &str = "serve";
/// Fixed (structure): the option of `serve` that switches the server of HTTP on.
const HTTP: &str = "http";
/// Fixed (structure): its identifier in the tree of `clap`.
const HTTP_ID: &str = "t3dd:http";
/// Fixed (format): the command that switches the server of HTTP on.
const HTTP_ENABLE: &str = "http.enable";
/// Fixed (structure): the entry point that serves MCP.
pub(crate) const MCP: &str = "mcp";
/// Fixed (structure): the option of `mcp` that launches a host.
const LAUNCH: &str = "launch";
/// Fixed (structure): its identifier in the tree of `clap`.
const LAUNCH_ID: &str = "t3dd:launch";
/// Fixed (structure): the words given to the host `mcp` launches, their identifier.
const LAUNCH_ARGS_ID: &str = "t3dd:host-args";
/// Fixed (format): the name the tool gives itself when it greets a host.
const CLIENT_NAME: &str = "t3dd";
/// Fixed (format): the command that stops a host, called on the host `t3dd mcp` launched when its
/// client leaves.
const ENGINE_STOP: &str = "engine.stop";
/// Fixed (format): the name of the provider of the tooling of the repository.
const DEV_PROVIDER: &str = "dev";
/// Fixed (structure): the domains of the provider of the tooling.
static DEV_DOMAINS: &[&str] = &[DEV_DOMAIN];
/// Fixed (standard): the manifest of a package of Cargo, which says the folder of the tooling.
const MANIFEST: &str = "Cargo.toml";
/// Fixed (format): the name of the threads of the executor of `t3dd mcp`.
const SERVE_THREAD: &str = "t3dd-cli-serve";
/// Fixed (structure): the codes of a refusal of the start that say the command line, as the facade
/// declares them, which exit with the status of a command line not understood; any other refusal
/// of the start is a failure.
const USAGE_REFUSALS: [t3dd_base::ErrorCode; 3] = [
    t3dd_engine::ARGUMENT_INVALID,
    t3dd_engine::FACT_INVALID,
    t3dd_engine::FILE_REFUSED,
];
/// Fixed (standard): the variable of the environment that asks no colour, whatever the program
/// would choose (no-color.org).
const NO_COLOR: &str = "NO_COLOR";

/// The subcommand `mcp`: the bridge of MCP on the standard input and output.
pub(crate) fn mcp_subcommand() -> Command {
    Command::new(MCP)
        .about("Serve MCP on the standard input and output, relaying to a host")
        .arg(
            Arg::new(LAUNCH_ID)
                .long(LAUNCH)
                .value_name("PROGRAM")
                .conflicts_with(ATTACH_ID)
                .help("Launch this host as a child of the tool, and relay to it"),
        )
        .arg(
            Arg::new(LAUNCH_ARGS_ID)
                .value_name("HOST_ARGS")
                .num_args(0..)
                .last(true)
                .value_parser(clap::value_parser!(OsString))
                .action(ArgAction::Append)
                .help("The arguments of the host launched, after --"),
        )
}

/// Fixed (structure): the identifier of the help of an entry point in the tree of the mode.
const HELP_ID: &str = "t3dd:help";

/// The help of an entry point, in the tree of the mode, whose root gives none.
fn help_flag() -> Arg {
    Arg::new(HELP_ID)
        .long("help")
        .short('h')
        .action(ArgAction::Help)
        .help("Print help")
}

/// The subcommand `serve`: the tool kept alive as a server, until a stop signal.
pub(crate) fn serve_subcommand() -> Command {
    Command::new(SERVE)
        .about("Keep the tool alive as a server, without a terminal, until a stop signal")
        .arg(
            Arg::new(HTTP_ID)
                .long(HTTP)
                .action(ArgAction::SetTrue)
                .help("Switch the HTTP server of the tool on at the start (http.enable)"),
        )
}

/// What the command line asks of the tool.
#[derive(Debug, PartialEq, Eq)]
enum Mode {
    /// One call of the terminal.
    Terminal,
    /// The bridge of MCP, attached to the host named, or launching `launch` with its arguments.
    Mcp {
        attach: Option<String>,
        launch: Option<(String, Vec<OsString>)>,
    },
    /// The tool as a server, attached to the host named; the server of HTTP on at the start when
    /// `http`, its answer written as JSON when `json` (`--json`).
    Serve {
        attach: Option<String>,
        http: bool,
        json: bool,
    },
}

/// The mode the command line asks, by the subcommand `clap` reads (A2): `mcp` and `serve` read
/// whole, any other subcommand left to the tree of the terminal, which needs the catalogue. The
/// status to exit with when the line is answered already (the help of `mcp` or of `serve`).
fn read_mode(arguments: &[OsString]) -> Result<Mode, u8> {
    let tree = global_arguments(
        Command::new(CLIENT_NAME)
            .disable_help_flag(true)
            .disable_version_flag(true)
            .disable_help_subcommand(true)
            .allow_external_subcommands(true),
    )
    // The help of the tool is the terminal's; `mcp` and `serve` give theirs here.
    .subcommand(mcp_subcommand().arg(help_flag()))
    .subcommand(serve_subcommand().arg(help_flag()));
    let argv = std::iter::once(OsString::from(CLIENT_NAME)).chain(arguments.iter().cloned());
    let matches = match tree.clone().try_get_matches_from(argv) {
        Ok(matches) => matches,
        Err(error) => {
            use clap::error::ErrorKind;
            return match error.kind() {
                // Only `mcp` and `serve` give their help here: the tool's is the terminal's.
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
                    let _shown = error.print();
                    Err(STATUS_DONE)
                }
                // A line of `mcp` or of `serve` misspelt is said here, with the status of a command
                // line not understood; any other, by the tree of the terminal, with every command.
                _ if names_an_entry_point(&tree, arguments) => {
                    let _shown = error.print();
                    Err(STATUS_USAGE)
                }
                _ => Ok(Mode::Terminal),
            };
        }
    };
    let attach_of = |sub: &ArgMatches| sub.get_one::<String>(ATTACH_ID).cloned();
    Ok(match matches.subcommand() {
        Some((MCP, sub)) => Mode::Mcp {
            attach: attach_of(sub),
            launch: sub.get_one::<String>(LAUNCH_ID).map(|program| {
                let arguments = sub
                    .get_many::<OsString>(LAUNCH_ARGS_ID)
                    .into_iter()
                    .flatten()
                    .cloned()
                    .collect();
                (program.clone(), arguments)
            }),
        },
        Some((SERVE, sub)) => Mode::Serve {
            attach: attach_of(sub),
            http: sub.get_flag(HTTP_ID),
            json: sub.get_flag(JSON_ID),
        },
        _ => Mode::Terminal,
    })
}

/// Whether the line `arguments`, refused by `tree`, names `mcp` or `serve` as its subcommand: read
/// again by the same tree, its errors let pass.
fn names_an_entry_point(tree: &Command, arguments: &[OsString]) -> bool {
    let argv = std::iter::once(OsString::from(CLIENT_NAME)).chain(arguments.iter().cloned());
    tree.clone()
        .ignore_errors(true)
        .try_get_matches_from(argv)
        .is_ok_and(|matches| matches!(matches.subcommand_name(), Some(MCP | SERVE)))
}

/// The words of the command line the facade reads, taken out of `words`; the first word of them
/// that is not UTF-8, which the facade cannot read, as the error.
fn host_arguments(words: &[OsString]) -> Result<Vec<String>, OsString> {
    let text = |word: &OsString| word.to_str().map(str::to_owned).ok_or_else(|| word.clone());
    let mut taken = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let word = words[at].to_string_lossy();
        let flag = HOST_FLAGS.iter().find_map(|flag| {
            let long = word.strip_prefix("--")?;
            if long == flag.name {
                Some(false)
            } else {
                long.strip_prefix(flag.name)
                    .filter(|rest| rest.starts_with('='))
                    .map(|_| true)
            }
        });
        match flag {
            Some(inline) => {
                taken.push(text(&words[at])?);
                if !inline && let Some(value) = words.get(at + 1) {
                    taken.push(text(value)?);
                    at += 1;
                }
            }
            None if word == "--" => break,
            None => {}
        }
        at += 1;
    }
    Ok(taken)
}

/// The program of the tool, as the facade takes it: the commands of its domains and its codes;
/// the main track left to the facade.
const PROGRAM: ProgramCommands = ProgramCommands {
    sets: &[&tool_commands::SET],
    codes: &[&crate::codes::LIST],
    main_track: MainTrackHolder::Facade,
};

/// Runs the tool on the command line `arguments`, the name of the program left out.
pub fn run(arguments: Vec<OsString>) -> ExitCode {
    let mode = match read_mode(&arguments) {
        Ok(mode) => mode,
        Err(status) => return ExitCode::from(status),
    };
    let taken = match host_arguments(&arguments) {
        Ok(taken) => taken,
        Err(word) => {
            eprintln!(
                "error: the argument {} is not UTF-8, and the engine reads the arguments of its launch as text",
                word.to_string_lossy()
            );
            return ExitCode::from(STATUS_USAGE);
        }
    };
    let launch = HostLaunch {
        kind: HostKind::Tool,
        profile: HostProfile::Headless,
        arguments: taken,
        sets: TOOL_SETS,
        program: PROGRAM,
    };
    // The status the server gives, once it returned: told to the thread of the facade, which
    // may end its stop before the server (a stop signal heard by both).
    let told = Arc::new((Mutex::new(None::<u8>), Condvar::new()));
    let telling = Arc::clone(&told);
    match start(launch) {
        Ok(host) => {
            let stopped = host.serve_without_track(Box::new(move |served| {
                let outcome = serve(&served, &arguments, mode);
                // The registry let go before the status is told: the last hold of it closes the
                // transports of the providers and waits for the end of the tree of each call
                // (`Federation`, `ChildTransport`), before the process may end.
                drop(served);
                *locked(&telling.0) = Some(outcome);
                telling.1.notify_all();
                Ok(())
            }));
            // The host stopped, by a signal or by `engine.stop`: what the server waits for ends —
            // its gates closed, its relayed calls cut —, and its status is awaited within
            // `cli.call_timeout_ms`; past it, the stop of the host says the status.
            let wait = CONTEXT.get().map_or_else(Default::default, |context| {
                context.stop();
                locked(&context.cli).call_timeout()
            });
            let (status, _waited) = told
                .1
                .wait_timeout_while(locked(&told.0), wait, |status| status.is_none())
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            status.map_or(stopped, ExitCode::from)
        }
        Err(refused) => {
            eprintln!("{}", error_text(&refused));
            let usage = USAGE_REFUSALS.contains(&refused.code);
            ExitCode::from(if usage { STATUS_USAGE } else { STATUS_FAILED })
        }
    }
}

/// The scopes of a person at the terminal (docs/design/commandes.md §3.9.2): `observe`,
/// `control`, `edit`, `persist` and `admin`; `destroy` and `external` under confirmation, the
/// question asked at the terminal; `approve`, to answer it. The scopes of `--grant` on top: a
/// class granted there is out of confirmation.
fn person(launch: LaunchGrants) -> Grants {
    let base = [
        Effect::Observe,
        Effect::Control,
        Effect::Edit,
        Effect::Persist,
    ]
    .into_iter()
    .fold(Grants::NONE, Grants::grant)
    .under_confirmation(Effect::Destroy)
    .under_confirmation(Effect::External)
    .grant_admin();
    launch.over(base).grant_approve()
}

/// The threads of the tool's server: dedicated threads of the scheduler.
struct HostThreads<'a>(&'a ServedBy);

impl ServeThreads for HostThreads<'_> {
    fn spawn(&self, name: &'static str, body: Box<dyn FnOnce() + Send>) -> io::Result<()> {
        self.0
            .spawn_dedicated(name, body)
            .map_err(|error| io::Error::other(error_text(&error)))
    }
}

/// The values of the set `T` the program passed.
fn resolved<T: Reflect + Clone + Default>(served: &ServedBy, decl: &'static SettingSetDecl) -> T {
    served
        .resolved(decl)
        .and_then(value_as::<T>)
        .cloned()
        .unwrap_or_default()
}

/// What wakes the service of the tool's registry when a provider answers.
struct WakeTheService(Weak<Registry>);

impl ServiceWaker for WakeTheService {
    fn wake(&self) {
        if let Some(registry) = self.0.upgrade() {
            registry.wake_service();
        }
    }
}

/// How the provider `dev` is launched: `cargo xtask` in the folder of the tooling above the
/// current folder, by the program `project.cargo.program`, with `cli.provider.*` as they are at
/// each call.
struct DevLaunch {
    cargo: String,
    provider: Arc<Mutex<ProviderSettings>>,
}

impl LaunchSource for DevLaunch {
    fn describe(&self) -> Result<LaunchDescription, String> {
        let here = std::env::current_dir().map_err(|error| error.to_string())?;
        let folder = here
            .ancestors()
            .find(|folder| folder.join(TOOL_ALIAS).join(MANIFEST).is_file())
            .ok_or_else(|| {
                format!(
                    "no repository of the engine with its tooling ({TOOL_ALIAS}/{MANIFEST}) above {}",
                    here.display()
                )
            })?;
        let provider = locked(&self.provider);
        Ok(LaunchDescription {
            program: self.cargo.clone().into(),
            folder: folder.to_path_buf(),
            lead: vec![OsString::from(TOOL_ALIAS)],
            queue_capacity: std::num::NonZeroU32::new(provider.queue_capacity())
                .unwrap_or(std::num::NonZeroU32::MIN),
            event_line_bytes: std::num::NonZeroU32::new(provider.event_line_bytes())
                .unwrap_or(std::num::NonZeroU32::MIN),
        })
    }

    fn call_settings(&self) -> CallSettings {
        locked(&self.provider).call_settings()
    }
}

/// A shared gate of the tool, as a server holds it.
struct SharedHost(Arc<ToolHost>);

impl McpHost for SharedHost {
    fn generation(&self) -> u64 {
        self.0.generation()
    }
    fn catalog(&self) -> Vec<u8> {
        self.0.catalog()
    }
    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        self.0.call(call)
    }
    fn call_value(&self, call: &HostCall<'_>) -> serde_json::Value {
        self.0.call_value(call)
    }
    fn call_cancelled(&self, cancelled: &AtomicBool) {
        self.0.call_cancelled(cancelled);
    }
}

/// Copies the values `values` of a set into `cell`, when they are of its type.
fn copy_into<T: Reflect + Clone>(cell: &Mutex<T>, values: &dyn Reflect) {
    if let Some(copy) = value_as::<T>(values) {
        copy.clone_into(&mut locked(cell));
    }
}

/// Follows every set of the tool: each new copy the registry publishes replaces the running one
/// of `context`, read at the next call; a copy of `mcp.*` is posted too in the box of each server
/// of MCP of the tool (amendment 33 point 12 (e)).
fn follow_settings(served: &ServedBy, context: &'static ToolContext) {
    let followed = [
        served.follow(
            CliSettings::DECL,
            Box::new(|values| copy_into(&context.cli, values)),
        ),
        served.follow(
            UtcpSettings::DECL,
            Box::new(|values| copy_into(&context.utcp, values)),
        ),
        served.follow(
            HttpSettings::DECL,
            Box::new(|values| copy_into(&context.http_settings, values)),
        ),
        served.follow(
            ProviderSettings::DECL,
            Box::new(|values| copy_into(&context.provider, values)),
        ),
        served.follow(
            McpSettings::DECL,
            Box::new(|values| {
                let Some(settings) = value_as::<McpSettings>(values) else {
                    return;
                };
                settings.clone_into(&mut locked(&context.mcp));
                if let Some(inbox) = context.mcp_inbox.get() {
                    inbox.post(settings);
                }
                if let Some(running) = locked(&context.http).as_ref() {
                    running.gate().post(settings);
                }
            }),
        ),
    ];
    if followed.contains(&false) {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "a set of settings of the tool is not followed: its changes are read at the next start"
        );
    }
}

/// Serves the command line `words` as `mode` asks: the bridge of MCP, the server, or one call of
/// the terminal. Gives the exit status.
fn serve(served: &ServedBy, words: &[OsString], mode: Mode) -> u8 {
    let cli: CliSettings = resolved(served, CliSettings::DECL);
    let link: LinkSettings = resolved(served, LinkSettings::DECL);
    let cargo: t3dd_project_settings::CargoSettings =
        resolved(served, t3dd_project_settings::CargoSettings::DECL);
    let context = CONTEXT.get_or_init(|| ToolContext {
        private_dir: link.socket_dir(),
        cli: Mutex::new(cli.clone()),
        utcp: Mutex::new(resolved(served, UtcpSettings::DECL)),
        http_settings: Arc::new(Mutex::new(resolved(served, HttpSettings::DECL))),
        provider: Arc::new(Mutex::new(resolved(served, ProviderSettings::DECL))),
        mcp: Mutex::new(resolved(served, McpSettings::DECL)),
        mcp_inbox: OnceLock::new(),
        host: Mutex::new(Weak::new()),
        http_maker: OnceLock::new(),
        http: Mutex::new(None),
        stops: Mutex::default(),
    });
    follow_settings(served, context);
    // A stop signal, heard beside the facade, ends what the server waits for.
    let _watch = crate::stop::on_stop_signal(Box::new(|| context.stop()));
    let registry = served.commands();
    let declared = registry.declare_provider(provider_declaration(
        DEV_PROVIDER,
        DEV_DOMAINS,
        Box::new(DevLaunch {
            cargo: cargo.program,
            provider: Arc::clone(&context.provider),
        }),
        Box::new(WakeTheService(Arc::downgrade(&registry))),
    ));
    if let Err(refused) = declared {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the provider dev is not declared: {}",
            refused.to_string().as_str()
        );
    }
    let status = match mode {
        Mode::Mcp { attach, launch } => serve_mcp(served, context, attach.as_deref(), launch),
        Mode::Serve { attach, http, json } => {
            serve_server(served, context, attach.as_deref(), http, json)
        }
        Mode::Terminal => serve_terminal(served, words, context),
    };
    // The server of HTTP, if a call switched it on, stops with the tool, waiting for nothing.
    if let Some(running) = locked(&context.http).take() {
        drop(running);
    }
    status
}

/// The identity the tool greets a host with; `terminal`: whether a person types at it.
fn identity_of(cli: &CliSettings, terminal: bool) -> ClientIdentity {
    ClientIdentity {
        client: CLIENT_NAME.to_owned(),
        terminal,
        resume: None,
        wait: Some(cli.call_timeout()),
    }
}

/// Gives `host` to the commands of the tool (`utcp.get_manual` reads its catalogue), unless one
/// they read lives already.
fn serve_with(context: &ToolContext, host: &Arc<ToolHost>) {
    let mut given = locked(&context.host);
    if given.upgrade().is_none() {
        *given = Arc::downgrade(host);
    }
}

/// Sets what makes the gate of the server of HTTP at each `http.enable`, with the settings as
/// they are then: local sources of the tool's registry (at most `http.local_sources`) of the
/// scopes `http.grants` and `http.confirm_classes` (with `--grant` on top, as the facade gives
/// them), so that scopes narrowed take effect at the next start of the server; a connection of
/// its own to the host of `announcement` — none, as at the start, when that host no longer
/// answers —; a server of MCP with `mcp.*`.
fn make_http_gate_at_enable(
    served: &ServedBy,
    context: &'static ToolContext,
    announcement: Option<HostAnnouncement>,
    no_host: Option<CommandError>,
) {
    let launch = served.launch_grants();
    let author = served.agent_source(Grants::NONE).id().number;
    // Weak: what the context keeps never holds the registry past the stop of the tool.
    let weak = Arc::downgrade(&served.commands());
    let make: HttpMaker = Box::new(move || {
        let registry = weak.upgrade().ok_or_else(crate::commands::stopping)?;
        let cli = locked(&context.cli).clone();
        let sources = locked(&context.http_settings).local_sources();
        // Read at each call: `http.grants` and `http.confirm_classes` take effect at the next one.
        let grants: LiveGrants =
            Arc::new(move || launch.over(locked(&context.http_settings).grants()));
        let local = LocalGate::open(
            Arc::clone(&registry),
            CallOrigin::Link,
            Arc::clone(&grants),
            (AuthorKind::Agent, author),
            sources,
        )?;
        let (remote, no_host) = match &announcement {
            Some(announcement) => match RemoteHost::attach(
                announcement.clone(),
                identity_of(&cli, false),
                cli.call_timeout(),
            ) {
                Ok(remote) => (Some(remote), None),
                Err(error) => {
                    let refused =
                        crate::hosts::not_reached(&format!("{} ({error})", announcement.pid));
                    t3dd_journal::journal!(
                        warn,
                        crate::CHANNEL,
                        "the server of HTTP serves without a host: {}",
                        refused.to_string().as_str()
                    );
                    (None, Some(refused))
                }
            },
            None => (None, no_host.clone()),
        };
        let local = Arc::new(local);
        let host = Arc::new(ToolHost::new(
            Box::new(SharedGate(Arc::clone(&local))),
            Arc::clone(&registry),
            remote,
            Some(grants),
            &cli,
            no_host,
        ));
        serve_with(context, &host);
        let mcp = locked(&context.mcp).clone();
        let blocking_threads = mcp.blocking_threads();
        let max_message_bytes = AtomicU64::new(mcp.max_message_bytes());
        let server = McpServer::new(Box::new(SharedHost(Arc::clone(&host))), mcp);
        let inbox = server.settings_inbox();
        Ok(Arc::new(HttpGate {
            host,
            local,
            mcp: Mutex::new(server),
            inbox,
            max_message_bytes,
            settings: Arc::clone(&context.http_settings),
            blocking_threads,
        }))
    });
    // Set once per process: the tool serves once.
    let _set = context.http_maker.set(make);
}

/// The tool as a server, without a terminal: `t3dd serve [--http]`, until a stop signal. A host
/// named by `--attach` and not reached ends it at once with the status of the link (A11).
fn serve_server(
    served: &ServedBy,
    context: &'static ToolContext,
    asked: Option<&str>,
    http: bool,
    json: bool,
) -> u8 {
    let cli = locked(&context.cli).clone();
    let output = Output::of(&cli, json);
    // Known first: a stop that comes while the server starts ends it all the same.
    let (stopped, stop) = std::sync::mpsc::channel::<()>();
    context.on_stop(Box::new(move || {
        let _told = stopped.send(());
    }));
    let (announcement, no_host) = match attach(context, asked, identity_of(&cli, false), &cli) {
        Ok(remote) => (Some(remote.announcement().clone()), None),
        Err(refused) if asked.is_some() => {
            let envelope = refused_envelope(served, refused);
            output.write(&envelope);
            return exit_status(&envelope);
        }
        Err(refused) => {
            t3dd_journal::journal!(info, crate::CHANNEL, "{}", refused.to_string().as_str());
            (None, Some(refused))
        }
    };
    make_http_gate_at_enable(served, context, announcement, no_host);
    if http {
        // `--http` is the word of the person who launched the tool: called with the scopes of a
        // person, through a source of the registry of its own.
        let envelope = match person_gate(served) {
            Ok(gate) => gate.call(&HostCall::new(HTTP_ENABLE, "{}")),
            Err(refused) => refused_envelope(served, refused),
        };
        output.write(&envelope);
        let status = exit_status(&envelope);
        if status != STATUS_DONE {
            return status;
        }
    }
    let _ended = stop.recv();
    STATUS_DONE
}

/// The one way out of the tool's registry, by `source`; `None`, said on the error stream, when it
/// is not opened.
fn open_gate(
    served: &ServedBy,
    source: CallSource,
    settings: &McpSettings,
    threads: &HostThreads<'_>,
) -> Option<GateHost> {
    GateHost::new(served.commands(), source, settings, threads)
        .inspect_err(|error| eprintln!("error: the gate of the tool is not opened: {error}"))
        .ok()
}

/// Fixed (structure): the sources of a gate that serves one call.
const ONE_SOURCE: usize = 1;

/// A source of the tool's registry with the scopes of a person at its terminal: of the origin of
/// the program itself (`local`), the one that keeps `approve`.
fn person_gate(served: &ServedBy) -> Result<LocalGate, CommandError> {
    let grants = person(served.launch_grants());
    LocalGate::open(
        served.commands(),
        CallOrigin::Local,
        Arc::new(move || grants),
        (AuthorKind::Person, 0),
        ONE_SOURCE,
    )
}

/// The envelope of `refused`, written by the registry of the tool.
fn refused_envelope(served: &ServedBy, refused: CommandError) -> Vec<u8> {
    crate::relay::refusal_envelope(&served.commands(), refused)
}

/// The value of `--attach` in `words`, inline (`--attach=12`) or not: read before the tree of the
/// terminal, which the catalogue of the host it names makes.
fn attach_asked(words: &[OsString]) -> Option<String> {
    let flag = format!("--{ATTACH}");
    let inline = format!("--{ATTACH}=");
    words.iter().enumerate().find_map(|(at, word)| {
        let word = word.to_str()?;
        if word == flag {
            words
                .get(at + 1)
                .and_then(|value| value.to_str())
                .map(str::to_owned)
        } else {
            word.strip_prefix(inline.as_str()).map(str::to_owned)
        }
    })
}

/// The host the tool attaches to, as `identity`: the one `asked` names, else the only one that
/// answers; the refusal of the choice when none is reached, or of a private folder that cannot be
/// read (B6).
fn attach(
    context: &ToolContext,
    asked: Option<&str>,
    identity: ClientIdentity,
    cli: &CliSettings,
) -> Result<RemoteHost, CommandError> {
    let dir = context.private_dir.clone().unwrap_or_default();
    // A host named is the only one tried.
    let pid = asked.and_then(|asked| asked.parse::<u32>().ok());
    let hosts = announced_hosts_where(&dir, |file, announcement| {
        asked.is_none_or(|asked| {
            Some(announcement.pid) == pid || file == std::path::Path::new(asked)
        })
    })
    .map_err(|error| unreadable(&dir, &error))?;
    let announcement = choose_host(&hosts, asked, &dir)?;
    let shown = announcement.pid.to_string();
    RemoteHost::attach(announcement, identity, cli.call_timeout())
        .map_err(|error| crate::hosts::not_reached(&format!("{shown} ({error})")))
}

/// How the terminal writes an answer: as JSON, or for a person, in colour or not.
#[derive(Clone, Copy)]
struct Output {
    json: bool,
    colour: bool,
}

impl Output {
    /// As `cli.output` and `cli.color` say, the envelope as JSON when `json` (`--json`).
    fn of(cli: &CliSettings, json: bool) -> Self {
        let terminal = io::stdout().is_terminal();
        let json = json
            || match cli.output() {
                OutputMode::Json => true,
                OutputMode::Human => false,
                OutputMode::Auto => !terminal,
            };
        let colour = match cli.color() {
            ColorMode::Always => true,
            ColorMode::Never => false,
            ColorMode::Auto => terminal && std::env::var_os(NO_COLOR).is_none(),
        };
        Self { json, colour }
    }

    /// Writes `envelope` on the standard output.
    fn write(self, envelope: &[u8]) {
        let mut out = io::stdout().lock();
        // A closed output (a pipe whose reader left) loses the answer; the status still says it.
        let _written = if self.json {
            out.write_all(envelope).and_then(|()| out.write_all(b"\n"))
        } else {
            out.write_all(for_a_person(envelope, self.colour).as_bytes())
        };
    }
}

/// Fixed (format): what the terminal asks a person before a call that waits for a confirmation,
/// and the answers that approve it.
const QUESTION: &str = "confirm? [y/N] ";
/// Fixed (format): the answers of a person that approve a confirmation, any case.
const YES: [&str; 2] = ["y", "yes"];

/// The decision of a person at the terminal on the confirmation `asked` (`needs_confirmation`,
/// its message and its plan): asked on the error stream and read from the standard input when
/// both are a terminal (§3.9.2); `None` otherwise — no one to ask.
fn ask_a_person(asked: &serde_json::Value) -> Option<bool> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return None;
    }
    let error = &asked["error"];
    let mut said = io::stderr().lock();
    let _told = writeln!(
        said,
        "{}\nplan: {}",
        error["message"].as_str().unwrap_or_default(),
        error["details"]["plan"].as_str().unwrap_or_default()
    )
    .and_then(|()| write!(said, "{QUESTION}"))
    .and_then(|()| said.flush());
    drop(said);
    let mut line = String::new();
    io::stdin().read_line(&mut line).ok()?;
    Some(YES.contains(&line.trim().to_ascii_lowercase().as_str()))
}

/// Fixed (format): what the terminal says when no person can confirm a call.
const NO_ONE_TO_ASK: &str = "this call waits for a person to confirm it, and no terminal is there to ask: run it from a terminal, which asks the question, or launch the tool with --grant <class> to grant its class";

/// One call of the terminal.
fn serve_terminal(served: &ServedBy, words: &[OsString], context: &'static ToolContext) -> u8 {
    let cli = locked(&context.cli).clone();
    // The source of a person, of the origin of the program: the registry judges each call by it,
    // `destroy` and `external` under confirmation, which the person answers here.
    let gate = match person_gate(served) {
        Ok(gate) => Arc::new(gate.keeping_job_ends()),
        Err(refused) => {
            eprintln!("error: the gate of the tool is not opened: {refused}");
            return STATUS_FAILED;
        }
    };
    let asked = attach_asked(words);
    let identity = identity_of(&cli, io::stdin().is_terminal());
    let (remote, not_attached) = match attach(context, asked.as_deref(), identity, &cli) {
        Ok(remote) => (Some(remote), None),
        Err(refused) => (None, Some(refused)),
    };
    let host = Arc::new(ToolHost::new(
        Box::new(SharedGate(Arc::clone(&gate))),
        served.commands(),
        remote,
        None,
        &cli,
        not_attached.clone(),
    ));
    let json = words
        .iter()
        .any(|word| word.to_str().and_then(|word| word.strip_prefix("--")) == Some(JSON));
    let output = Output::of(&cli, json);
    // A host named and not reached is said at once: no call goes elsewhere than where it was sent.
    if asked.is_some()
        && let Some(refused) = not_attached.clone()
    {
        let envelope = host.refused(refused);
        output.write(&envelope);
        gate.close();
        return exit_status(&envelope);
    }
    serve_with(context, &host);
    let catalog = leak_catalog(&host.catalog());
    let argv = std::iter::once(OsString::from(CLIENT_NAME)).chain(words.iter().cloned());
    // A stop signal while the call waits answers it cut, a relayed call too: the tool ends, and
    // the trees of its federated calls are stopped with its registry.
    let (closing, cutting) = (Arc::clone(&gate), Arc::clone(&host));
    let stopped = Arc::new(AtomicBool::new(false));
    let told = Arc::clone(&stopped);
    context.on_stop(Box::new(move || {
        told.store(true, Ordering::Release);
        closing.close();
        cutting.close();
    }));
    let pause = |route: Route| {
        if route == Route::Tool {
            gate.pause(std::time::Duration::from_millis(u64::from(
                cli.longest_host_wait_ms(),
            )));
        }
    };
    let status = match cli_tree(catalog).try_get_matches_from(argv) {
        Ok(matches) => match follow_of(&matches) {
            Some((topics, after)) => follow(&host, &topics, after, &cli, &stopped, &pause),
            None => match call_of(&matches, catalog) {
                Ok(Some(call)) => {
                    let asked_call = HostCall::new(&call.name, &call.args);
                    let route = host.route_of_call(&asked_call);
                    let envelope = match route {
                        // A confirmation of the tool's registry is asked here.
                        Route::Tool => match host.refused_before_the_tool(&asked_call) {
                            Some(refused) => refused,
                            None => gate.call_confirmed(&asked_call, &ask_a_person),
                        },
                        Route::Host => host.call_on(route, &asked_call),
                    };
                    if WrittenEnvelope::read(&envelope)
                        .and_then(|read| read.error_code().map(str::to_owned))
                        .as_deref()
                        == Some(t3dd_command::codes::NEEDS_CONFIRMATION.as_str())
                    {
                        eprintln!("{NO_ONE_TO_ASK}");
                    }
                    let (envelope, job_failed) =
                        waited(&host, route, envelope, &cli, &stopped, &pause);
                    output.write(&envelope);
                    if job_failed {
                        STATUS_FAILED
                    } else {
                        exit_status(&envelope)
                    }
                }
                Ok(None) => STATUS_USAGE,
                Err(refused) => {
                    let envelope = host.refused(refused);
                    output.write(&envelope);
                    exit_status(&envelope)
                }
            },
        },
        Err(error) => {
            use clap::error::ErrorKind;
            match (error.kind(), &not_attached) {
                (ErrorKind::DisplayHelp | ErrorKind::DisplayVersion, _) => {
                    let _shown = error.print();
                    STATUS_DONE
                }
                (ErrorKind::InvalidSubcommand, Some(refused)) => {
                    // A command of a host, and no host: how to launch or reach one.
                    let envelope = host.refused(refused.clone());
                    output.write(&envelope);
                    exit_status(&envelope)
                }
                _ => {
                    let _shown = error.print();
                    STATUS_USAGE
                }
            }
        }
    };
    gate.close();
    status
}

/// Fixed (format): the command a terminal waits for a job with, its fields.
const JOB_WAIT: (&str, &str, &str, &str) = ("job.wait", "id", "wait_ms", "state");
/// Fixed (structure): the states of a job that has not ended (`JobState::is_over` false):
/// `finishing` too, whose result is not written yet.
const JOB_GOES_ON: [&str; 3] = [
    JobState::Running.as_str(),
    JobState::Paused.as_str(),
    JobState::Finishing.as_str(),
];
/// Fixed (structure): the states of a job that ended without its effect.
const JOB_FAILED: [&str; 2] = [JobState::Failed.as_str(), JobState::Cancelled.as_str()];

/// The answer a person waits for: a call answered `pending` with a job is waited for by
/// `job.wait`, sent to the registry that answered (`route`: the tool's for a job of the tool or of
/// the provider `dev`, the host's otherwise), again until the job ends; the last answer of
/// `job.wait` is the answer, with whether the job failed or was cancelled. A stop signal that
/// comes meanwhile answers `link.interrupted`: the wait ends in failure, never in success (A8).
fn waited(
    host: &ToolHost,
    route: Route,
    envelope: Vec<u8>,
    cli: &CliSettings,
    stopped: &AtomicBool,
    pause: &dyn Fn(Route),
) -> (Vec<u8>, bool) {
    let (command, id_field, wait_field, state_field) = JOB_WAIT;
    let read: serde_json::Value = serde_json::from_slice(&envelope).unwrap_or_default();
    let (Some(status), Some(job)) = (read["status"].as_str(), read["job"].as_str()) else {
        return (envelope, false);
    };
    if status != Status::Pending.as_str() {
        return (envelope, false);
    }
    let args =
        serde_json::json!({ id_field: job, wait_field: cli.longest_host_wait_ms() }).to_string();
    while !stopped.load(Ordering::Acquire) {
        let answer = host.call_on(route, &HostCall::new(command, &args));
        let read = WrittenEnvelope::read(&answer);
        let state = read
            .as_ref()
            .and_then(|read| read.result_text(state_field))
            .unwrap_or_default();
        if status_of(read.as_ref()) != STATUS_DONE || !JOB_GOES_ON.contains(&state) {
            return (answer, JOB_FAILED.contains(&state));
        }
        // The tool's registry answers a wait at once: the next call waits for a wake first.
        pause(route);
    }
    (host.interrupted(), false)
}

/// Fixed (format): the fields of the arguments and of the result of `event.read` the terminal
/// reads to follow the events.
const EVENT_READ_FIELDS: (&str, &str, &str, &str) = ("topics", "after", "wait_ms", "last");

/// `t3dd events follow`: `event.read` called again after the last number read, each event
/// written as one line of JSON, until a stop signal (the status of the link: the following was
/// cut) or a failure.
fn follow(
    host: &ToolHost,
    topics: &[String],
    after: u64,
    cli: &CliSettings,
    stopped: &AtomicBool,
    pause: &dyn Fn(Route),
) -> u8 {
    let (topics_field, after_field, wait_field, last_field) = EVENT_READ_FIELDS;
    let mut args = serde_json::json!({
        topics_field: topics,
        after_field: after,
        wait_field: cli.longest_host_wait_ms(),
    });
    let mut after = after;
    while !stopped.load(Ordering::Acquire) {
        args[after_field] = after.into();
        let asked = args.to_string();
        let read_call = HostCall::new(FOLLOW.2, &asked);
        let route = host.route_of_call(&read_call);
        let envelope = host.call(&read_call);
        let status = exit_status(&envelope);
        if status != STATUS_DONE {
            if stopped.load(Ordering::Acquire) {
                break;
            }
            Output {
                json: true,
                colour: false,
            }
            .write(&envelope);
            return status;
        }
        let read: serde_json::Value = serde_json::from_slice(&envelope).unwrap_or_default();
        // One lock and one write to the system for each lot read, not for each event.
        let mut out = io::BufWriter::new(io::stdout().lock());
        let written = read["result"]["events"]
            .as_array()
            .into_iter()
            .flatten()
            .try_for_each(|event| writeln!(out, "{event}"))
            .and_then(|()| out.flush());
        if written.is_err() {
            // The reader of the output left: nothing more to write to.
            return STATUS_DONE;
        }
        after = read["result"][last_field].as_u64().unwrap_or(after);
        // The tool's registry answers a read at once, events or none: the next read waits for a
        // wake first.
        pause(route);
    }
    STATUS_LINK
}

/// Stops `host`, which `t3dd mcp --launch` launched for its client, within what `run` waits for
/// the status of the server (`cli.call_timeout_ms` less `cli.timeout_margin_ms`): asked by
/// `engine.stop` on a connection of its own (the tool's were cut), its end awaited, looking every
/// `cli.launch_look_ms`; stopped with its group past the deadline, so that no host outlives the
/// tool. A launcher that ended within it is reaped already: its group is not signalled then, its
/// number possibly another process's.
fn stop_launched(host: LaunchedHost, cli: &CliSettings) {
    let deadline =
        Instant::now() + std::time::Duration::from_millis(u64::from(cli.longest_host_wait_ms()));
    let left = || deadline.saturating_duration_since(Instant::now());
    let asked = host.announcement.read_token().is_ok_and(|token| {
        let identity = ClientIdentity {
            wait: Some(left()),
            ..identity_of(cli, false)
        };
        LinkClient::attach_as(&host.announcement, &token, &identity).is_ok_and(|mut client| {
            let remaining = left();
            !remaining.is_zero()
                && client.set_read_timeout(Some(remaining)).is_ok()
                && client.call(&ClientCall::new(ENGINE_STOP, "{}")).is_ok()
        })
    });
    let mut host = host;
    if asked {
        while !left().is_zero() {
            if !matches!(host.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(cli.launch_look().min(left()));
        }
    }
    host.stop();
}

/// Waits until `serving` ends, or `stop` is told: the executor of `t3dd mcp` ends on a stop
/// signal, whatever its server waits for (its standard input) (A6).
async fn until_stopped(
    serving: impl std::future::Future<Output = io::Result<()>>,
    stop: &tokio::sync::Notify,
) -> io::Result<()> {
    let mut serving = std::pin::pin!(serving);
    let mut told = std::pin::pin!(stop.notified());
    std::future::poll_fn(|context| {
        if told.as_mut().poll(context).is_ready() {
            return std::task::Poll::Ready(Ok(()));
        }
        serving.as_mut().poll(context)
    })
    .await
}

/// The bridge of MCP: `t3dd mcp [--attach <host> | --launch <program> [-- <args>…]]`. A host
/// named and not reached is said in the journal: the bridge serves the tool's own commands.
fn serve_mcp(
    served: &ServedBy,
    context: &'static ToolContext,
    asked: Option<&str>,
    launch: Option<(String, Vec<OsString>)>,
) -> u8 {
    let cli = locked(&context.cli).clone();
    let settings = locked(&context.mcp).clone();
    let identity = identity_of(&cli, false);
    let mut launched: Option<LaunchedHost> = None;
    let (remote, no_host) = match launch {
        Some((program, arguments)) => {
            let dir = context.private_dir.clone().unwrap_or_default();
            match launch_host(
                std::path::Path::new(&program),
                &arguments,
                &dir,
                cli.call_timeout(),
                cli.launch_look(),
            ) {
                Ok(host) => {
                    let remote = RemoteHost::attach(
                        host.announcement.clone(),
                        identity,
                        cli.call_timeout(),
                    )
                    .inspect_err(|error| {
                        // The bridge serves the tool's own commands then; it says why.
                        t3dd_journal::journal!(
                            warn,
                            crate::CHANNEL,
                            "the host launched announced itself but does not welcome the tool: {}",
                            error.to_string().as_str()
                        );
                    })
                    .ok();
                    launched = Some(host);
                    (remote, None)
                }
                Err(refused) => {
                    eprintln!("error: {refused}");
                    return code_status(refused.code().as_str());
                }
            }
        }
        None => match attach(context, asked, identity, &cli) {
            Ok(remote) => (Some(remote), None),
            Err(refused) => {
                // The bridge serves the tool's own commands without a host; it says why.
                t3dd_journal::journal!(warn, crate::CHANNEL, "{}", refused.to_string().as_str());
                (None, Some(refused))
            }
        },
    };
    if let Some(remote) = &remote
        && settings.max_message_bytes() > remote.max_message_bytes()
    {
        let said = format!(
            "mcp.max_message_bytes ({}) is past the bound of the host ({}): a longer message is refused before it is sent",
            settings.max_message_bytes(),
            remote.max_message_bytes()
        );
        t3dd_journal::journal!(warn, crate::CHANNEL, "{}", said.as_str());
        // Said on the error stream too, which a client of MCP reads as the log of its server.
        eprintln!("warning: {said}");
    }
    let threads = HostThreads(served);
    // The one way out of the registry, with the scopes of `mcp.grants` (and `--grant`): the
    // registry judges each call of the bridge by them.
    let source = served.agent_source(settings.grants());
    let grants = source.grants();
    let Some(gate) = open_gate(served, source, &settings, &threads) else {
        return STATUS_FAILED;
    };
    let announcement = remote.as_ref().map(|remote| remote.announcement().clone());
    let host = Arc::new(ToolHost::new(
        Box::new(gate.clone()),
        served.commands(),
        remote,
        Some(Arc::new(move || grants)),
        &cli,
        no_host.clone(),
    ));
    serve_with(context, &host);
    // The server of HTTP has a connection of its own to the same host, made at `http.enable`.
    make_http_gate_at_enable(served, context, announcement, no_host);
    let blocking = settings.blocking_threads();
    let server = McpServer::new(Box::new(SharedHost(Arc::clone(&host))), settings);
    let _boxed = context.mcp_inbox.set(server.settings_inbox());
    let stop = Arc::new(tokio::sync::Notify::new());
    let (closing, cutting, telling) = (gate.clone(), Arc::clone(&host), Arc::clone(&stop));
    context.on_stop(Box::new(move || {
        closing.close();
        cutting.close();
        // A permit kept when the executor does not wait yet.
        telling.notify_one();
    }));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(blocking)
        .thread_name(SERVE_THREAD)
        .build();
    let outcome = match runtime {
        Ok(runtime) => {
            let outcome = runtime.block_on(until_stopped(
                t3dd_mcp::serve_rmcp(
                    server,
                    Box::new(tokio::io::stdin()),
                    Box::new(tokio::io::stdout()),
                ),
                &stop,
            ));
            // The reading of the standard input is let go, never waited for.
            runtime.shutdown_background();
            outcome
        }
        Err(error) => Err(error),
    };
    gate.close();
    host.close();
    if let Some(host) = launched {
        stop_launched(host, &cli);
    }
    match outcome {
        Ok(()) => STATUS_DONE,
        Err(error) => {
            eprintln!("error: the server of MCP ended: {error}");
            STATUS_FAILED
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_mcp::SettingsInbox;

    use super::*;

    /// The words of `list`, as the system gives them.
    fn words(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    /// The words the facade reads are taken out, with their values, inline or not.
    #[test]
    fn the_arguments_of_the_facade_are_taken_out() {
        let taken = host_arguments(&words(&[
            "--set",
            "cli.output=json",
            "frame",
            "step",
            "--steps",
            "2",
            "--grant=control",
            "--project",
            "/p",
            "--",
            "--set",
            "x",
        ]));
        assert_eq!(
            taken,
            Ok(vec![
                "--set".to_owned(),
                "cli.output=json".to_owned(),
                "--grant=control".to_owned(),
                "--project".to_owned(),
                "/p".to_owned()
            ])
        );
    }

    /// A value the facade reads that is not UTF-8 is refused, never read changed.
    #[cfg(unix)]
    #[test]
    fn a_value_of_the_facade_not_utf8_is_refused() {
        use std::os::unix::ffi::OsStringExt as _;
        let bad = OsString::from_vec(vec![b'/', 0xff]);
        let taken = host_arguments(&[OsString::from("--project"), bad.clone()]);
        assert_eq!(taken, Err(bad));
    }

    /// `--attach` is read inline or not.
    #[test]
    fn attach_is_read_inline_or_not() {
        assert_eq!(
            attach_asked(&words(&["--attach", "12", "hosts"])),
            Some("12".to_owned())
        );
        assert_eq!(
            attach_asked(&words(&["hosts", "--attach=13"])),
            Some("13".to_owned())
        );
        assert_eq!(attach_asked(&words(&["hosts"])), None);
    }

    /// The mode is the subcommand `clap` reads, never a word found anywhere in the line: a value
    /// `mcp` of a field is a call of the terminal (A2); `serve --http` and its refusal of a word
    /// it does not know.
    #[test]
    fn the_mode_is_the_subcommand_read() {
        assert_eq!(
            read_mode(&words(&["frame", "step", "--label", "mcp"])),
            Ok(Mode::Terminal)
        );
        assert_eq!(
            read_mode(&words(&[
                "--set",
                "cli.output=json",
                "mcp",
                "--attach",
                "12"
            ])),
            Ok(Mode::Mcp {
                attach: Some("12".to_owned()),
                launch: None
            })
        );
        assert_eq!(
            read_mode(&words(&["serve", "--http"])),
            Ok(Mode::Serve {
                attach: None,
                http: true,
                json: false
            })
        );
        assert_eq!(
            read_mode(&words(&["serve"])),
            Ok(Mode::Serve {
                attach: None,
                http: false,
                json: false
            })
        );
        assert_eq!(
            read_mode(&words(&["serve", "--http", "--json"])),
            Ok(Mode::Serve {
                attach: None,
                http: true,
                json: true
            })
        );
        // A line of an entry point misspelt is a command line not understood (2); another word
        // is left to the tree of the terminal.
        assert_eq!(read_mode(&words(&["serve", "--htpp"])), Err(STATUS_USAGE));
        assert_eq!(read_mode(&words(&["mcp", "--launch"])), Err(STATUS_USAGE));
        assert_eq!(read_mode(&words(&["--htpp", "frame"])), Ok(Mode::Terminal));
        assert_eq!(
            read_mode(&words(&["mcp", "--launch", "p", "--", "-x"])),
            Ok(Mode::Mcp {
                attach: None,
                launch: Some(("p".to_owned(), words(&["-x"])))
            })
        );
    }

    /// A host of tests with eight commands of the domain `demo`.
    struct EightCommands;

    impl McpHost for EightCommands {
        fn generation(&self) -> u64 {
            1
        }
        fn catalog(&self) -> Vec<u8> {
            let commands: Vec<serde_json::Value> = (0..8)
                .map(|rank| {
                    serde_json::json!({
                        "name": format!("demo.get_{rank}"), "title": "t", "effect": "observe",
                        "undo": "none", "input_schema": {"type": "object"},
                        "result_schema": {"type": "object"},
                    })
                })
                .collect();
            serde_json::json!({ "commands": commands })
                .to_string()
                .into_bytes()
        }
        fn call(&self, _call: &HostCall<'_>) -> Vec<u8> {
            Vec::new()
        }
    }

    /// The tools `tools/list` gives, read by `server`.
    fn listed(server: &mut McpServer) -> usize {
        let input: &[u8] = br#"{"jsonrpc": "2.0", "id": 1, "method": "tools/list"}"#;
        let mut output = Vec::new();
        let served = t3dd_mcp::serve_lines(server, Box::new(input), &mut output);
        assert!(served.is_ok());
        // A list changed is told first, on a line of its own: the answer is the line of the request.
        let answer = String::from_utf8_lossy(&output)
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .find(|message| message["id"] == 1)
            .unwrap_or_default();
        answer["result"]["tools"].as_array().map_or(0, Vec::len)
    }

    /// A copy of `mcp.*` posted in the box of a server of MCP reaches it at its next request
    /// (amendment 33 point 12 (e)).
    #[test]
    fn a_new_copy_of_the_settings_of_mcp_reaches_each_server() {
        let mut servers = [
            McpServer::new(Box::new(EightCommands), McpSettings::default()),
            McpServer::new(Box::new(EightCommands), McpSettings::default()),
        ];
        let inboxes: Vec<SettingsInbox> = servers.iter().map(McpServer::settings_inbox).collect();
        // `search`: the meta-tools only, none of the eight.
        assert!(listed(&mut servers[0]) < 8);
        let all = McpSettings::default().with_exposure(t3dd_mcp::Exposure::All);
        for inbox in &inboxes {
            inbox.post(&all);
        }
        for server in &mut servers {
            assert_eq!(listed(server), 8);
        }
    }

    /// A copy of a set the registry publishes replaces the running one; a value of another type
    /// changes nothing (the settings no longer stay as they were at the start).
    #[test]
    fn a_new_copy_of_a_set_replaces_the_running_one() {
        let cell = Mutex::new(McpSettings::default());
        copy_into(&cell, &HttpSettings::default());
        assert_eq!(*locked(&cell), McpSettings::default());
        let all = McpSettings::default().with_exposure(t3dd_mcp::Exposure::All);
        copy_into(&cell, &all);
        assert_eq!(*locked(&cell), all);
    }

    /// The names of the flags of the facade are those it reads.
    #[test]
    fn the_flags_of_the_facade_have_their_names() {
        let names: Vec<&str> = HOST_FLAGS.iter().map(|flag| flag.name).collect();
        assert_eq!(names, ["project", "grant", "set", "settings-file", "fact"]);
    }
}

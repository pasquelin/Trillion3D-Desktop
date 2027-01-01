//! The program `t3dd` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md §3.1, §3.12): a host of the kind `tool`, started by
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
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak, mpsc};
use std::time::{Duration, Instant};

use clap::{Arg, ArgAction, ArgMatches, Command};
use t3dd_base::sync::{CondvarThroughPoison, MutexThroughPoison};
use t3dd_base::{CodeList, HostKind, HostProfile, exit_status};
use t3dd_command::grammar::{DEV_DOMAIN, TOOL_ALIAS};
use t3dd_command::{
    AuthorKind, CallOrigin, CallSource, ClientSession, CommandError, CommandSet, EVENT_SUBSCRIBE,
    Grants, JobState, Registry, Status, WakeThroughRegistry, WrittenEnvelope,
};
use t3dd_engine::{
    HostLaunch, LaunchGrants, MainTrackHolder, ProgramCommands, ServedBy, error_text, start,
};
use t3dd_link::{
    ClientCall, ClientIdentity, HostAnnouncement, LinkClient, LinkSettings, SessionToken,
};
use t3dd_mcp::{GateHost, HostCall, McpHost, McpServer, McpSettings, ServeThreads};
use t3dd_process_transport::{CallSettings, LaunchDescription, LaunchSource, provider_declaration};
use t3dd_project_settings::VcsSettings;
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::SettingSetDecl;
use t3dd_settings::file::{FACT_FLAG, FILE_FLAG, SET_FLAG};
use t3dd_utcp::UtcpSettings;

use crate::commands::{CONTEXT, HttpMaker, ToolContext, tool_commands};
use crate::hosts::{LaunchedHost, announced_hosts_where, choose_host, launch_host, unreadable};
use crate::http::HttpGate;
use crate::local_gate::{LiveGrants, LocalGate, SharedGate};
use crate::relay::{Route, ToolHost};
use crate::remote::RemoteHost;
use crate::settings::{
    CliSettings, ColorMode, HttpSettings, OutputMode, ProviderSettings, tool_sets,
};
use crate::shader_build::BuildPlace;
use crate::terminal::{
    ATTACH, ATTACH_ID, FOLLOW, JSON, JSON_ID, call_of, cli_tree, code_status, envelope_status,
    follow_of, for_a_person, global_arguments, leak_catalog, status_of,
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

/// Fixed (format): the argument of the facade that grants scopes to a connection of an agent,
/// without its dashes: given to a host launched by `host.launch`.
pub(crate) const GRANT: &str = "grant";

/// Fixed (structure): the arguments the facade reads, as `t3dd_engine` and `t3dd_settings` name
/// them (`--project`, `--grant` by the facade; the others by the reader of the registry); their
/// identifiers apart from every field of a schema (`crate::terminal::ARGS_ID`).
pub(crate) static HOST_FLAGS: &[HostFlag] = &[
    HostFlag {
        id: "t3dd:project",
        name: PROJECT_FLAG,
        value: "FOLDER",
        help: "The folder of the project",
    },
    HostFlag {
        id: "t3dd:grant",
        name: GRANT,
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
        name: FACT_FLAG_NAME,
        value: "NAME=VALUE",
        help: "A fact given (development)",
    },
];

/// Fixed (structure): the argument of the facade that names the folder of the project, without its
/// dashes.
pub(crate) const PROJECT_FLAG: &str = "project";

/// Fixed (structure): the argument of the facade that gives a fact, without its dashes.
pub(crate) const FACT_FLAG_NAME: &str = FACT_FLAG.split_at(2).1;

/// The words among `taken`, the words of the facade ([`host_arguments`]), that choose the private
/// folder where the hosts announce themselves: `--project`, and the facts of the folders of the
/// person that place it — the folder of run (`--fact os.user_runtime_dir=…`), and the folder of
/// configuration, whose file of the user may set `link.socket_dir` (`--fact
/// os.user_config_dir=…`) —, inline or not, in their order, each folder made absolute against
/// `here`, the current folder of the tool: what a client of MCP, launched from another folder,
/// gives the tool to reach the hosts this tool reaches.
pub(crate) fn private_folder_words(taken: &[String], here: &Path) -> Vec<String> {
    use t3dd_settings::fact_names::{USER_CONFIG_DIR, USER_RUNTIME_DIR};
    let fact = FACT_FLAG.strip_prefix("--");
    let absolute = |folder: &str| here.join(folder).to_string_lossy().into_owned();
    let mut chosen = Vec::new();
    let mut words = taken.iter();
    while let Some(word) = words.next() {
        let Some((flag, inline)) = host_flag_of(word) else {
            continue;
        };
        let value = if inline { None } else { words.next() };
        // A flag that ends the line without its value chooses nothing.
        let Some(given) = value.map_or_else(
            || word.split_once('=').map(|(_, given)| given),
            |value| Some(value.as_str()),
        ) else {
            continue;
        };
        let made = if flag.name == PROJECT_FLAG {
            absolute(given)
        } else if Some(flag.name) == fact
            && let Some((name, folder)) = given.split_once('=')
            && [USER_RUNTIME_DIR, USER_CONFIG_DIR].contains(&name)
        {
            format!("{name}={}", absolute(folder))
        } else {
            continue;
        };
        if inline {
            chosen.push(format!("--{}={made}", flag.name));
        } else {
            chosen.extend([word.clone(), made]);
        }
    }
    chosen
}

/// Fixed (format): the name of the thread that closes the transports of the providers as the tool
/// stops.
const CLOSE_THREAD: &str = "t3dd-cli-close";

/// The hold of the registry the tool keeps for the life of the process when the thread that closes
/// the providers outlives its wait: a static is never dropped, so that thread never lets the registry
/// go last.
static KEPT_TILL_EXIT: OnceLock<Arc<Registry>> = OnceLock::new();

/// Closes the transports of the providers of `registry` and waits for the end of the tree of each
/// call (`Registry::close_providers`), within `left`: on a thread of its own, whose end is awaited
/// no longer than that. A thread the system refuses: the providers are closed on this one without
/// waiting (`Registry::close_providers_at_once`), the trees ending by themselves.
fn close_providers_within(registry: Arc<Registry>, left: Duration) {
    let (closing, closed) = mpsc::channel::<()>();
    let held = Arc::clone(&registry);
    let spawned = std::thread::Builder::new()
        .name(CLOSE_THREAD.to_owned())
        .spawn(move || {
            held.close_providers();
            // Its hold let go before its end is told: once its end is heard, the thread holds the
            // registry no more, and never lets it go last.
            drop(held);
            drop(closing);
        });
    match spawned {
        // Nothing is ever sent: the wait ends when the thread lets its end of the channel go.
        Ok(_thread) => {
            if closed.recv_timeout(left) == Err(mpsc::RecvTimeoutError::Timeout) {
                // Past the wait, the thread still holds the registry: this hold is kept for the
                // life of the process, so that the end of the registry never runs on that thread
                // while the process ends. Its end does not run then: its folder of checkpoints,
                // left whole, goes at a later harvest (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.14.1).
                let _kept = KEPT_TILL_EXIT.set(registry);
            }
        }
        Err(_) => registry.close_providers_at_once(),
    }
}

/// Fixed (structure): the entry point that keeps the tool alive as a server.
const SERVE: &str = "serve";
/// Fixed (structure): the option of `serve` that switches the server of HTTP on.
const HTTP: &str = "http";
/// Fixed (structure): its identifier in the tree of `clap`.
const HTTP_ID: &str = "t3dd:http";
/// Fixed (structure): the entry point that serves MCP.
pub(crate) const MCP: &str = "mcp";
/// Fixed (structure): the option, of the terminal and of `mcp`, that launches a host.
pub(crate) const LAUNCH: &str = "launch";
/// Fixed (structure): its identifier in the tree of `clap`.
pub(crate) const LAUNCH_ID: &str = "t3dd:launch";
/// Fixed (structure): the words given to the host `mcp` launches, their identifier.
const LAUNCH_ARGS_ID: &str = "t3dd:host-args";
/// Fixed (format): the name the tool gives itself when it greets a host.
const CLIENT_NAME: &str = t3dd_command::grammar::TOOL_NAME;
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
                    Err(exit_status::DONE)
                }
                // `--attach` with `--launch`: said here, before anything is launched.
                ErrorKind::ArgumentConflict => {
                    let _shown = error.print();
                    Err(exit_status::USAGE)
                }
                // A line of `mcp` or of `serve` misspelt is said here, with the status of a command
                // line not understood; any other, by the tree of the terminal, with every command.
                _ if names_an_entry_point(&tree, arguments) => {
                    let _shown = error.print();
                    Err(exit_status::USAGE)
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
        // The server serves the hosts it finds; it launches none.
        Some((SERVE, sub)) if sub.get_one::<String>(LAUNCH_ID).is_some() => {
            t3dd_base::say_error!(
                "error: {SERVE} launches no host: launch it apart, then attach with --{ATTACH}"
            );
            return Err(exit_status::USAGE);
        }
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

/// The flag of the facade `word` names (`--name`, or `--name=value`), and whether its value is
/// inline.
pub(crate) fn host_flag_of(word: &str) -> Option<(&'static HostFlag, bool)> {
    let long = word.strip_prefix("--")?;
    HOST_FLAGS.iter().find_map(|flag| {
        if long == flag.name {
            Some((flag, false))
        } else {
            long.strip_prefix(flag.name)
                .filter(|rest| rest.starts_with('='))
                .map(|_| (flag, true))
        }
    })
}

/// The values the words `taken` ([`host_arguments`]) give the flag `name`, in their order.
pub(crate) fn given<'a>(taken: &'a [String], name: &'a str) -> impl Iterator<Item = &'a str> {
    let mut words = taken.iter();
    std::iter::from_fn(move || {
        loop {
            let word = words.next()?;
            let Some((flag, inline)) = host_flag_of(word) else {
                continue;
            };
            let value = if inline {
                word.split_once('=').map(|(_, value)| value)
            } else {
                words.next().map(String::as_str)
            };
            if flag.name == name && value.is_some() {
                return value;
            }
        }
    })
}

/// The words of the command line the facade reads, taken out of `words`; the first word of them
/// that is not UTF-8, which the facade cannot read, as the error.
fn host_arguments(words: &[OsString]) -> Result<Vec<String>, OsString> {
    let text = |word: &OsString| word.to_str().map(str::to_owned).ok_or_else(|| word.clone());
    let mut taken = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let word = words[at].to_string_lossy();
        match host_flag_of(&word) {
            Some((_, inline)) => {
                taken.push(text(&words[at])?);
                if !inline && let Some(value) = words.get(at + 1) {
                    taken.push(text(value)?);
                    at += 1;
                }
            }
            None if word == ARGUMENTS_END => break,
            None => {}
        }
        at += 1;
    }
    Ok(taken)
}

/// The program of the tool, as the facade takes it: the commands of its domains and its codes;
/// the main track left to the facade.
fn program() -> ProgramCommands {
    const OWN: &[&CommandSet] = &[
        &tool_commands::SET,
        &crate::project::project_commands::SET,
        &crate::build_settings::build_setting_commands::SET,
    ];
    const CODES: &[&CodeList] = &[
        &crate::codes::LIST,
        &t3dd_project_settings::codes::LIST,
        &t3dd_shader_build::codes::LIST,
    ];
    static SETS: OnceLock<Vec<&'static CommandSet>> = OnceLock::new();
    ProgramCommands {
        sets: SETS.get_or_init(|| [OWN, t3dd_shader_build::commands::COMMAND_SETS].concat()),
        codes: CODES,
        main_track: MainTrackHolder::Facade,
    }
}

/// Runs the tool on the command line `arguments`, the name of the program left out.
pub fn run(arguments: Vec<OsString>) -> ExitCode {
    // First of all: no thread of the tool holds a stream yet.
    #[cfg(windows)]
    if let Err(error) = crate::own_streams::keep_from_launched_programs() {
        t3dd_base::say_error!("error: a standard stream could not be replaced: {error}");
        return ExitCode::from(exit_status::FAILED);
    }
    let mode = match read_mode(&arguments) {
        Ok(mode) => mode,
        Err(status) => return ExitCode::from(status),
    };
    let taken = match host_arguments(&arguments) {
        Ok(taken) => taken,
        Err(word) => {
            t3dd_base::say_error!(
                "error: the argument {} is not UTF-8, and the engine reads the arguments of its launch as text",
                word.to_string_lossy()
            );
            return ExitCode::from(exit_status::USAGE);
        }
    };
    let here = std::env::current_dir().unwrap_or_default();
    let folder_words = private_folder_words(&taken, &here);
    let build_place = BuildPlace::read(&taken, &here);
    let launch = HostLaunch {
        kind: HostKind::Tool,
        profile: HostProfile::Headless,
        arguments: taken,
        sets: tool_sets(),
        program: program(),
    };
    // The status the server gives, once it returned: told to the thread of the facade, which
    // may end its stop before the server (a stop signal heard by both).
    let told = Arc::new((Mutex::new(None::<u8>), Condvar::new()));
    let telling = Arc::clone(&told);
    // The end of the transport of the provider `dev`, told by the destruction of its launch
    // (`DevLaunch`): awaited when the registry was gone already as the tool stopped.
    let (transports_told, transports_ended) = mpsc::channel::<()>();
    match start(launch) {
        Ok(host) => {
            let stopped = host.serve_without_track(Box::new(move |served| {
                crate::shader_build::serve(&served, build_place);
                let outcome = serve(&served, &arguments, &folder_words, mode, transports_told);
                // The thread that takes jobs again stopped and joined first: the last hold of the
                // registry is never on it.
                crate::step_waker::process_wakers().stop_and_join();
                drop(served);
                *telling.0.locked() = Some(outcome);
                telling.1.notify_all();
                Ok(())
            }));
            // The host stopped, by a signal or by `engine.stop`: what the server waits for ends —
            // its gates closed, its relayed calls cut —, and its status is awaited within
            // `cli.call_timeout_ms`; past it, the stop of the host says the status.
            let began = Instant::now();
            let (wait, closed) = CONTEXT.get().map_or_else(Default::default, |context| {
                context.stop();
                let wait = context.cli.locked().call_timeout();
                // The transports of the providers closed, and the tree of each call stopped and
                // reaped, whatever still holds the registry: a call of HTTP that outlives
                // `cli.call_timeout_ms` keeps it on a thread of blocking (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md`
                // §3.14.1). Within the same wait: the close runs on a thread of its own,
                // which a transport waiting for the end of a stream (Windows) may hold longer.
                let closed = context.registry.upgrade().map(|registry| {
                    close_providers_within(registry, wait.saturating_sub(began.elapsed()));
                });
                (wait, closed.is_some())
            });
            let (status, _waited) = told.1.wait_timeout_while_locked(
                told.0.locked(),
                wait.saturating_sub(began.elapsed()),
                |status| status.is_none(),
            );
            // The registry gone already: its last hold, maybe on another thread than the server's,
            // closes the transports as it drops them, the tree of each call stopped and reaped
            // first. Awaited within what is left of the same wait; nothing is ever sent, the wait
            // ends when the transport is gone.
            if !closed {
                let _ended = transports_ended.recv_timeout(wait.saturating_sub(began.elapsed()));
            }
            // The answers of the calls its server of HTTP accepted, `engine.stop` first, are
            // written before the process ends: at most `command.stop_wait_max_ms` from its stop,
            // and what is left of the same wait.
            let cut = crate::http::servers_ended(wait.saturating_sub(began.elapsed()));
            // The journal of the host is closed: the standard error is the one place left.
            if cut > 0 {
                t3dd_base::say_error!(
                    "warning: the server of HTTP cut {cut} connections as the tool stopped: their answers were not written in time"
                );
            }
            status.map_or(stopped, ExitCode::from)
        }
        Err(refused) => {
            t3dd_base::say_error!("{}", error_text(&refused));
            let usage = USAGE_REFUSALS.contains(&refused.code);
            ExitCode::from(if usage {
                exit_status::USAGE
            } else {
                exit_status::FAILED
            })
        }
    }
}

/// The scopes of a person at the terminal (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2), those of a person at
/// the interface: `observe`, `control`, `edit`, `persist` and `admin`; `destroy` and `external`
/// under confirmation, the question asked at the terminal; `approve`, to answer it. The scopes of
/// `--grant` on top: a class granted there is out of confirmation.
fn person(launch: LaunchGrants) -> Grants {
    launch.over(Grants::interface()).grant_approve()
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

/// How the provider `dev` is launched: `cargo xtask` in the folder of the tooling above the
/// current folder, by the program `project.cargo.program`, with `cli.provider.*` as they are at
/// each call.
struct DevLaunch {
    cargo: String,
    provider: Arc<Mutex<ProviderSettings>>,
    /// Dropped with the launch, which its transport drops only once the tree of each of its calls
    /// is stopped and reaped and its threads joined: the receiver hears the end, whatever thread
    /// lets the registry go last. Nothing is ever sent.
    _told: mpsc::Sender<()>,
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
        let provider = self.provider.locked();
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
        self.provider.locked().call_settings()
    }
}

/// Copies the values `values` of a set into `cell`, when they are of its type.
fn copy_into<T: Reflect + Clone>(cell: &Mutex<T>, values: &dyn Reflect) {
    if let Some(copy) = value_as::<T>(values) {
        copy.clone_into(&mut cell.locked());
    }
}

/// Follows every set of the tool: each new copy the registry publishes replaces the running one
/// of `context`, read at the next call; a copy of `mcp.*` is posted too in the box of each server
/// of MCP of the tool (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2).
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
            Box::new(|values| {
                copy_into(&context.http_settings, values);
                let grants = context.http_settings.locked().grants();
                *context.http_grants.locked() = grants;
            }),
        ),
        served.follow(
            ProviderSettings::DECL,
            Box::new(|values| copy_into(&context.provider, values)),
        ),
        served.follow(
            VcsSettings::DECL,
            Box::new(|values| copy_into(&context.vcs, values)),
        ),
        served.follow(
            McpSettings::DECL,
            Box::new(|values| {
                let Some(settings) = value_as::<McpSettings>(values) else {
                    return;
                };
                settings.clone_into(&mut context.mcp.locked());
                if let Some(inbox) = context.mcp_inbox.get() {
                    inbox.post(settings);
                }
                if let Some(running) = context.http.locked().as_ref() {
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
/// the terminal, `folder_words` its words that choose the private folder
/// ([`private_folder_words`]). Gives the exit status.
fn serve(
    served: &ServedBy,
    words: &[OsString],
    folder_words: &[String],
    mode: Mode,
    transport_told: mpsc::Sender<()>,
) -> u8 {
    let cli: CliSettings = resolved(served, CliSettings::DECL);
    let link: LinkSettings = resolved(served, LinkSettings::DECL);
    let cargo: t3dd_project_settings::CargoSettings =
        resolved(served, t3dd_project_settings::CargoSettings::DECL);
    let http: HttpSettings = resolved(served, HttpSettings::DECL);
    let context = CONTEXT.get_or_init(|| ToolContext {
        private_dir: link.socket_dir(),
        private_folder_words: folder_words.to_vec(),
        registry: Arc::downgrade(&served.commands()),
        cli: Mutex::new(cli.clone()),
        utcp: Mutex::new(resolved(served, UtcpSettings::DECL)),
        http_settings: Arc::new(Mutex::new(http.clone())),
        http_grants: Mutex::new(http.grants()),
        provider: Arc::new(Mutex::new(resolved(served, ProviderSettings::DECL))),
        vcs: Mutex::new(resolved(served, VcsSettings::DECL)),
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
            _told: transport_told,
        }),
        Box::new(WakeThroughRegistry(Arc::downgrade(&registry))),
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
    context.stop_http();
    status
}

/// The identity the tool greets a host with; `terminal`: whether a person types at it.
fn identity_of(cli: &CliSettings, terminal: bool) -> ClientIdentity {
    ClientIdentity {
        client: CLIENT_NAME.to_owned(),
        terminal,
        resume: None,
        session: None,
        scopes: None,
        wait: Some(cli.call_timeout()),
    }
}

/// Gives `host` to the commands of the tool (`utcp.get_manual` reads its catalogue), unless one
/// they read lives already.
fn serve_with(context: &ToolContext, host: &Arc<ToolHost>) {
    let mut given = context.host.locked();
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
    let weak = context.registry.clone();
    let make: HttpMaker = Box::new(move || {
        let registry = weak.upgrade().ok_or_else(crate::commands::stopping)?;
        let cli = context.cli.locked().clone();
        let sources = context.http_settings.locked().local_sources();
        // Read at each call: `http.grants` and `http.confirm_classes` take effect at the next one.
        let grants: LiveGrants = Arc::new(move || launch.over(*context.http_grants.locked()));
        let local = LocalGate::open(
            Arc::clone(&registry),
            CallOrigin::Link,
            Arc::clone(&grants),
            (AuthorKind::Agent, author),
            sources,
        )?;
        let (remote, no_host) = match &announcement {
            Some(announcement) => {
                // Where its process opened its entry point last (an editor whose project changed).
                let now = crate::remote::announced_now(announcement);
                let now = now.unwrap_or_else(|| announcement.clone());
                // Held by the host to the scopes of HTTP, as the tool of MCP is to its own: what
                // the host alone knows (a scene not saved) is judged by them too.
                let identity = ClientIdentity {
                    scopes: Some(grants()),
                    ..identity_of(&cli, false)
                };
                match attach_announced(now, identity, &cli) {
                    Ok(remote) => (Some(remote), None),
                    Err(refused) => {
                        t3dd_journal::journal!(
                            warn,
                            crate::CHANNEL,
                            "the server of HTTP serves without a host: {}",
                            refused.to_string().as_str()
                        );
                        (None, Some(refused))
                    }
                }
            }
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
        let mcp = context.mcp.locked().clone();
        let blocking_threads = mcp.blocking_threads();
        let max_message_bytes = AtomicU64::new(mcp.max_message_bytes());
        let server = McpServer::new(Box::new(SharedGate(Arc::clone(&host))), mcp);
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
    let cli = context.cli.locked().clone();
    let output = Output::of(&cli, json);
    // Known first: a stop that comes while the server starts ends it all the same.
    let (stopped, stop) = std::sync::mpsc::channel::<()>();
    context.on_stop(Box::new(move || {
        let _told = stopped.send(());
    }));
    let (announcement, no_host) = match attach(context, asked, identity_of(&cli, false), &cli) {
        Ok(remote) => (Some(remote.announcement()), None),
        Err(refused) if asked.is_some() => {
            let envelope = refused_envelope(served, refused);
            output.write(&envelope);
            return envelope_status(&envelope);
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
            Ok(gate) => gate.call(&HostCall::new(tool_commands::HttpEnableCommand::NAME, "{}")),
            Err(refused) => refused_envelope(served, refused),
        };
        output.write(&envelope);
        let status = envelope_status(&envelope);
        if status != exit_status::DONE {
            return status;
        }
    }
    let _ended = stop.recv();
    exit_status::DONE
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
        .inspect_err(|error| {
            t3dd_base::say_error!("error: the gate of the tool is not opened: {error}")
        })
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

/// What `--launch` asks in `words`, read before the tree of the terminal, which the catalogue of
/// the host launched makes: the program, the words after `--` its arguments, and the words of the
/// terminal without them. `None` without `--launch`: the words stay as they are.
fn launch_asked(words: &[OsString]) -> Option<(String, Vec<OsString>, Vec<OsString>)> {
    let program = option_asked(words, LAUNCH)?;
    let end = words
        .iter()
        .position(|word| word == ARGUMENTS_END)
        .unwrap_or(words.len());
    let (terminal, host) = words.split_at(end);
    Some((
        program,
        host.iter().skip(1).cloned().collect(),
        terminal.to_vec(),
    ))
}

/// Fixed (standard): the word after which the arguments of the host launched come.
pub(crate) const ARGUMENTS_END: &str = "--";

/// The value of the option `name` in `words`, inline (`--name=value`) or not: `--attach` and
/// `--launch` read before the tree of the terminal, which the catalogue of the host they name
/// makes.
fn option_asked(words: &[OsString], name: &str) -> Option<String> {
    let flag = format!("--{name}");
    let inline = format!("--{name}=");
    // The words after `--` are the host's: never read as the tool's.
    let end = words
        .iter()
        .position(|word| word == ARGUMENTS_END)
        .unwrap_or(words.len());
    let words = &words[..end];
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
    let hosts = announced_hosts_where(&dir, |file, announcement| {
        asked.is_none_or(|asked| crate::hosts::names(asked, file, announcement))
    })
    .map_err(|error| unreadable(&dir, &error))?;
    let announcement = choose_host(&hosts, asked, &dir)?;
    attach_announced(announcement, identity, cli)
}

/// The host that announced itself as `announcement`, attached to as `identity`; refused
/// `host.unreachable` with its number when it does not welcome the tool.
fn attach_announced(
    announcement: HostAnnouncement,
    identity: ClientIdentity,
    cli: &CliSettings,
) -> Result<RemoteHost, CommandError> {
    let shown = announcement.pid.to_string();
    RemoteHost::attach(announcement, identity, cli.call_timeout())
        .map_err(|error| crate::hosts::not_reached(&format!("{shown} ({error})")))
}

/// A host the tool launched (`--launch`), stopped with its group when it is no longer held
/// (`stop_launched`), whatever the way out of the call: its end, a refusal, a stop signal. Its
/// limit: a tool that ends without running its drops (a panic in the release profile, built with
/// `panic = "abort"`; a kill of the tool) leaves the host running; a host that dies with its
/// parent, where the system allows it, is the work of the lot `lanceur-mort-du-parent`.
struct HeldHost {
    host: Option<LaunchedHost>,
    cli: CliSettings,
}

impl Drop for HeldHost {
    fn drop(&mut self) {
        if let Some(host) = self.host.take() {
            stop_launched(host, &self.cli);
        }
    }
}

/// Launches `program` with `arguments` as a child of the tool (`--launch`), waits for its
/// announcement in the private folder, and attaches to it as `identity`: the host launched, held
/// until its stop ([`HeldHost`]), and the attachment, or its refusal. A stop of the tool while it
/// waits gives the launch up, the program stopped.
///
/// # Errors
///
/// The refusal of [`launch_host`]: no host launched, none to stop.
fn launch_attached(
    context: &ToolContext,
    program: &str,
    arguments: &[OsString],
    identity: ClientIdentity,
    cli: &CliSettings,
) -> Result<(HeldHost, Result<RemoteHost, CommandError>), CommandError> {
    // Without a private folder, no announcement is found: refused as `host.launch` refuses.
    let dir = context
        .private_dir
        .as_deref()
        .ok_or_else(crate::commands::no_private_folder)?;
    let host = launch_host(
        std::path::Path::new(program),
        arguments,
        dir,
        (cli.call_timeout(), cli.launch_look()),
        &|| context.stopped(),
    )?;
    let remote = attach_announced(host.announcement.clone(), identity, cli);
    let held = HeldHost {
        host: Some(host),
        cli: cli.clone(),
    };
    Ok((held, remote))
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
        if self.json {
            write_line(&mut out, envelope);
        } else {
            let _written = out.write_all(for_a_person(envelope, self.colour).as_bytes());
        }
    }
}

/// Fixed (format): what the terminal asks a person before a call that waits for a confirmation,
/// and the answers that approve it.
const QUESTION: &str = "confirm? [y/N] ";
/// Fixed (format): the answers of a person that approve a confirmation, any case.
const YES: [&str; 2] = ["y", "yes"];

/// What the terminal hears while it waits for a person to answer a confirmation: the line read
/// from the standard input, nothing read, or the stop of the tool.
enum Heard {
    /// The line the person wrote.
    Line(String),
    /// The standard input failed: no answer.
    Nothing,
    /// The tool stops (a stop signal): its gate is closed already.
    Stopped,
}

/// The decision of a person at the terminal on the confirmation `asked` (`needs_confirmation`,
/// its message and its plan): asked on the error stream when the standard input and the error
/// stream are a terminal (§3.9.2), its answer read on a thread of its own and told by `said`,
/// whose first word `heard` waits for — a stop signal tells it too; `None` otherwise: no one to
/// ask.
fn ask_a_person(
    asked: &serde_json::Value,
    said: &mpsc::Sender<Heard>,
    heard: &mpsc::Receiver<Heard>,
) -> Option<bool> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return None;
    }
    let error = &asked[crate::local_gate::ERROR_FIELD];
    let mut question = io::stderr().lock();
    let _told = writeln!(
        question,
        "{}\nplan: {}",
        error["message"].as_str().unwrap_or_default(),
        error[crate::local_gate::DETAILS_FIELD]["plan"]
            .as_str()
            .unwrap_or_default()
    )
    .and_then(|()| write!(question, "{QUESTION}"))
    .and_then(|()| question.flush());
    drop(question);
    let reader = said.clone();
    let reading = std::thread::Builder::new()
        .name(ANSWER_THREAD.to_owned())
        .spawn(move || {
            let mut line = String::new();
            // The end of the input (Ctrl-D) is an empty line: a no.
            let read = match io::stdin().read_line(&mut line) {
                Err(_) => Heard::Nothing,
                Ok(_) => Heard::Line(line),
            };
            let _told = reader.send(read);
        });
    if reading.is_err() {
        return None;
    }
    decision_of(heard)
}

/// The decision `heard` brings first: the line of a person, read as a yes or a no; `None` for no
/// answer; `Some(false)` once the tool stops, whose gate, closed already, answers the refusal
/// `link.interrupted`: the question is given up, and nothing waits for the person.
fn decision_of(heard: &mpsc::Receiver<Heard>) -> Option<bool> {
    match heard.recv() {
        Ok(Heard::Line(line)) => Some(YES.contains(&line.trim().to_ascii_lowercase().as_str())),
        Ok(Heard::Stopped) => Some(false),
        Ok(Heard::Nothing) | Err(_) => None,
    }
}

/// Fixed (format): the name of the thread that reads the answer of a person to a confirmation.
const ANSWER_THREAD: &str = "t3dd-cli-answer";

/// Fixed (format): what the terminal says when no person can confirm a call of the tool's
/// registry.
const NO_ONE_TO_ASK: &str = "this call waits for a person to confirm it, and no terminal is there to ask: run it from a terminal, which asks the question, or launch the tool with --grant <class> to grant its class";

/// What the terminal says on its error stream of an answer `envelope` that waits for a person
/// (`needs_confirmation`), `route` the registry that answered: she is asked at the terminal, so
/// such an answer says that no one could be asked. The request of a host `attached` (its process)
/// ends with the tool: no token to answer it by is said. The advice is also the `hint`
/// of the answer written ([`without_its_request`]). `None` for any other answer.
fn confirmation_advice(route: Route, envelope: &[u8], attached: Option<u32>) -> Option<String> {
    if !crate::relay::waits_for_a_person(envelope) {
        return None;
    }
    let (Route::Host, Some(pid)) = (route, attached) else {
        return Some(NO_ONE_TO_ASK.to_owned());
    };
    Some(format!(
        "nothing was done: the host {pid} asks a person to confirm this call, and no terminal is there to ask her: run it again from a terminal, which asks the question"
    ))
}

/// `envelope`, an answer that waits for a person, as a tool that ends now gives it: its request ends
/// with the tool, so neither its token nor the command that approves it is left in it, and its hint is
/// `advice`. What the call would do (its plan) stays.
pub(crate) fn without_its_request(envelope: &[u8], advice: &str) -> Vec<u8> {
    use crate::local_gate::{DETAILS_FIELD, ERROR_FIELD, TOKEN_FIELD};
    let Ok(mut answer) = serde_json::from_slice::<serde_json::Value>(envelope) else {
        return envelope.to_vec();
    };
    if let Some(error) = answer[ERROR_FIELD].as_object_mut() {
        error.remove("hint_command");
        error.insert("hint".to_owned(), advice.into());
        let details = error.get_mut(DETAILS_FIELD);
        if let Some(details) = details.and_then(serde_json::Value::as_object_mut) {
            details.remove(TOKEN_FIELD);
        }
    }
    answer.to_string().into_bytes()
}

/// One call of the terminal.
fn serve_terminal(served: &ServedBy, words: &[OsString], context: &'static ToolContext) -> u8 {
    let cli = context.cli.locked().clone();
    // The source of a person, of the origin of the program: the registry judges each call by it,
    // `destroy` and `external` under confirmation, which the person answers here.
    let gate = match person_gate(served) {
        Ok(gate) => Arc::new(gate.keeping_job_ends()),
        Err(refused) => {
            t3dd_base::say_error!("error: the gate of the tool is not opened: {refused}");
            return exit_status::FAILED;
        }
    };
    let asked = option_asked(words, ATTACH);
    let identity = identity_of(&cli, io::stdin().is_terminal());
    // `--launch`: the host launched as a child of the tool, attached to, and stopped at the end.
    let launch = launch_asked(words);
    let mut launched = None;
    let attached = match &launch {
        Some((program, arguments, _)) => launch_attached(
            context, program, arguments, identity, &cli,
        )
        .and_then(|(host, remote)| {
            launched = Some(host);
            remote
        }),
        None => attach(context, asked.as_deref(), identity, &cli),
    };
    let named = asked.is_some() || launch.is_some();
    let words: &[OsString] = launch.as_ref().map_or(words, |(_, _, terminal)| terminal);
    let status = served_terminal(served, words, context, &gate, &cli, attached, named);
    gate.close();
    // The host launched stopped, after the gate is closed.
    drop(launched);
    status
}

/// The call of the terminal `words`, through `gate`, the host `attached` (or the refusal of one),
/// `named` when the line named or launched it: its exit status.
fn served_terminal(
    served: &ServedBy,
    words: &[OsString],
    context: &'static ToolContext,
    gate: &Arc<LocalGate>,
    cli: &CliSettings,
    attached: Result<RemoteHost, CommandError>,
    named: bool,
) -> u8 {
    let (remote, not_attached) = match attached {
        Ok(remote) => (Some(remote), None),
        Err(refused) => (None, Some(refused)),
    };
    let host = Arc::new(ToolHost::new(
        Box::new(SharedGate(Arc::clone(gate))),
        served.commands(),
        remote,
        None,
        cli,
        not_attached.clone(),
    ));
    let json = words
        .iter()
        .any(|word| word.to_str().and_then(|word| word.strip_prefix("--")) == Some(JSON));
    let output = Output::of(cli, json);
    // A host named or launched and not reached is said at once: no call goes elsewhere than
    // where it was sent.
    if named && let Some(refused) = not_attached.clone() {
        let envelope = host.refused(refused);
        output.write(&envelope);
        return envelope_status(&envelope);
    }
    serve_with(context, &host);
    let catalog = leak_catalog(&host.catalog());
    let argv = std::iter::once(OsString::from(CLIENT_NAME)).chain(words.iter().cloned());
    // A stop signal while the call waits answers it cut, a relayed call too: the tool ends, and
    // the trees of its federated calls are stopped with its registry.
    let (closing, cutting) = (Arc::clone(gate), Arc::clone(&host));
    let stopped = Arc::new(AtomicBool::new(false));
    let told = Arc::clone(&stopped);
    // The answer of a person to a confirmation, read on a thread of its own: a stop signal gives
    // the question up, once the gate is closed.
    let (said, heard) = mpsc::channel();
    let stop_said = said.clone();
    context.on_stop(Box::new(move || {
        told.store(true, Ordering::Release);
        closing.close();
        cutting.close();
        let _told = stop_said.send(Heard::Stopped);
    }));
    let pause = ToolPause::new(gate, cli);
    match cli_tree(catalog).try_get_matches_from(argv) {
        Ok(matches) => match follow_of(&matches) {
            Some((topics, after)) => follow(
                &host,
                &topics,
                after,
                cli,
                &stopped,
                &pause,
                &mut io::stdout(),
            ),
            None => match call_of(&matches, catalog) {
                Ok(Some(call)) => {
                    let asked_call = HostCall::new(&call.name, &call.args);
                    // A confirmation of the tool's registry is asked here.
                    let (route, envelope) = host.call_routed_with(&asked_call, &|call| {
                        gate.call_confirmed(call, &|asked| ask_a_person(asked, &said, &heard))
                    });
                    // Nor is that of a host with nobody in front of it left without an answer.
                    let envelope = if route == Route::Host {
                        host.confirmed_there(&asked_call, envelope, &|asked| {
                            ask_a_person(asked, &said, &heard)
                        })
                    } else {
                        envelope
                    };
                    let attached = host.remote().map(|remote| remote.announcement().pid);
                    let envelope = match confirmation_advice(route, &envelope, attached) {
                        Some(advice) => {
                            t3dd_base::say_error!("{advice}");
                            without_its_request(&envelope, &advice)
                        }
                        None => envelope,
                    };
                    let (envelope, job_failed) =
                        waited(&host, route, envelope, cli, &stopped, &pause);
                    output.write(&envelope);
                    if job_failed {
                        exit_status::FAILED
                    } else {
                        envelope_status(&envelope)
                    }
                }
                Ok(None) => exit_status::USAGE,
                Err(refused) => {
                    let envelope = host.refused(refused);
                    output.write(&envelope);
                    envelope_status(&envelope)
                }
            },
        },
        Err(error) => {
            use clap::error::ErrorKind;
            match (error.kind(), &not_attached) {
                (ErrorKind::DisplayHelp | ErrorKind::DisplayVersion, _) => {
                    let _shown = error.print();
                    exit_status::DONE
                }
                (ErrorKind::InvalidSubcommand, Some(refused)) => {
                    // A command of a host, and no host: how to launch or reach one.
                    let envelope = host.refused(refused.clone());
                    output.write(&envelope);
                    envelope_status(&envelope)
                }
                _ => {
                    let _shown = error.print();
                    exit_status::USAGE
                }
            }
        }
    }
}

/// Fixed (format): the command a terminal waits for a job with, its fields.
const JOB_WAIT: (&str, &str, &str, &str) = (t3dd_command::JOB_WAIT, "id", "wait_ms", "state");
/// Fixed (structure): the states of a job that has not ended (`JobState::is_over` false):
/// `finishing` too, whose result is not written yet.
const JOB_GOES_ON: [&str; 3] = [
    JobState::Running.as_str(),
    JobState::Paused.as_str(),
    JobState::Finishing.as_str(),
];
/// Fixed (structure): the states of a job that ended without its effect.
const JOB_FAILED: [&str; 2] = [JobState::Failed.as_str(), JobState::Cancelled.as_str()];

/// How the terminal waits between two calls of `job.wait` or `event.read` that the tool's
/// registry answers at once, its local source holding no wait: on the wakes of its gate, the
/// longest wait of a host (`cli.call_timeout_ms` less `cli.timeout_margin_ms`) at most. A call a
/// host answers waits there, within the `wait_ms` it asks, and is not paused again.
struct ToolPause<'a> {
    gate: &'a LocalGate,
    most: std::time::Duration,
}

impl<'a> ToolPause<'a> {
    /// The pause of `gate`, as `cli` bounds it.
    fn new(gate: &'a LocalGate, cli: &CliSettings) -> Self {
        Self {
            gate,
            most: std::time::Duration::from_millis(u64::from(cli.longest_host_wait_ms())),
        }
    }

    /// Read before a call: what [`Self::after`] is given, so that a wake that comes between the
    /// call and the pause ends the pause at once (`LocalGate::wakes_seen`).
    fn before(&self) -> u64 {
        self.gate.wakes_seen()
    }

    /// After a call answered by `route`, `seen` read before it: a pause until the tool's registry
    /// wakes the gate; none after a host, which waited already.
    fn after(&self, route: Route, seen: u64) {
        if route == Route::Tool {
            self.gate.pause(seen, self.most);
        }
    }
}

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
    pause: &ToolPause<'_>,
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
        let seen = pause.before();
        let answer = host.call_on(route, &HostCall::new(command, &args));
        let read = WrittenEnvelope::read(&answer);
        let state = read
            .as_ref()
            .and_then(|read| read.result_text(state_field))
            .unwrap_or_default();
        if status_of(read.as_ref()) != exit_status::DONE || !JOB_GOES_ON.contains(&state) {
            return (answer, JOB_FAILED.contains(&state));
        }
        // The tool's registry answers a wait at once: the next call waits for a wake first.
        pause.after(route, seen);
    }
    (host.interrupted(), false)
}

/// Fixed (format): the fields of the arguments and of the result of `event.read` the terminal
/// reads to follow the events.
const EVENT_READ_FIELDS: (&str, &str, &str, &str) = ("topics", "after", "wait_ms", "last");

/// `t3dd events follow`: `event.read` called again after the last number read, each event
/// written to `out` as one line of JSON, one write of the lot read at a time, until a stop signal
/// (the status of the link: the following was cut) or a failure, whose envelope is written to
/// `out` as JSON. The topics are followed by the source of the reads first (`event.subscribe`,
/// given back with the source): an event nobody reads is never written, so one that came between
/// two reads would be lost without a word. Without a host, the reads go to the tool's registry,
/// whose local source holds no wait, and the event kept wakes the pause between two reads as soon
/// as it is sorted. A subscription refused is said, and the reads go on.
fn follow(
    host: &ToolHost,
    topics: &[String],
    after: u64,
    cli: &CliSettings,
    stopped: &AtomicBool,
    pause: &ToolPause<'_>,
    out: &mut dyn Write,
) -> u8 {
    let (topics_field, after_field, wait_field, last_field) = EVENT_READ_FIELDS;
    // Before the first read: an event the registry would let go, nobody following its topic,
    // between the read and the subscription is kept.
    let followed = serde_json::json!({ topics_field: topics }).to_string();
    let (route, answer) = host.call_routed(&HostCall::new(EVENT_SUBSCRIBE, &followed));
    if envelope_status(&answer) != exit_status::DONE {
        let costs = match route {
            Route::Tool => {
                "each event comes at the end of a pause of cli.call_timeout_ms less cli.timeout_margin_ms at most"
            }
            Route::Host => "an event that comes between two reads may be lost",
        };
        t3dd_base::say_error!(
            "warning: the topics are not followed ({}): {costs}",
            String::from_utf8_lossy(&answer)
        );
    }
    let mut args = serde_json::json!({
        topics_field: topics,
        after_field: after,
        wait_field: cli.longest_host_wait_ms(),
    });
    let mut after = after;
    // The lot read, written at once: one write, and one lock of the output, per lot.
    let mut lot = Vec::new();
    while !stopped.load(Ordering::Acquire) {
        args[after_field] = after.into();
        let asked = args.to_string();
        let read_call = HostCall::new(FOLLOW.2, &asked);
        let seen = pause.before();
        let (route, envelope) = host.call_routed(&read_call);
        let status = envelope_status(&envelope);
        if status != exit_status::DONE {
            if stopped.load(Ordering::Acquire) {
                break;
            }
            write_line(out, &envelope);
            return status;
        }
        let read: serde_json::Value = serde_json::from_slice(&envelope).unwrap_or_default();
        lot.clear();
        let written = read["result"]["events"]
            .as_array()
            .into_iter()
            .flatten()
            .try_for_each(|event| writeln!(lot, "{event}"))
            .and_then(|()| {
                if lot.is_empty() {
                    Ok(())
                } else {
                    out.write_all(&lot).and_then(|()| out.flush())
                }
            });
        if written.is_err() {
            // The reader of the output left: nothing more to write to.
            return exit_status::DONE;
        }
        after = read["result"][last_field].as_u64().unwrap_or(after);
        // The tool's registry answers a read at once, events or none: the next read waits for a
        // wake first.
        pause.after(route, seen);
    }
    exit_status::LINK
}

/// Writes `envelope` and an end of line to `out`: a closed output loses it, the status still says
/// it.
fn write_line(out: &mut dyn Write, envelope: &[u8]) {
    let _written = out
        .write_all(envelope)
        .and_then(|()| out.write_all(b"\n"))
        .and_then(|()| out.flush());
}

/// Stops `host`, which `--launch` launched (for one call of the terminal, or for the client of
/// `t3dd mcp`), within what `run` waits for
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
                && client
                    .call(&ClientCall::new(t3dd_engine::EngineStopCommand::NAME, "{}"))
                    .is_ok()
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
    let cli = context.cli.locked().clone();
    let settings = context.mcp.locked().clone();
    // The one way out of the registry, with the scopes of `mcp.grants` (and `--grant`): the
    // registry judges each call of the bridge by them, and the host is asked to hold it to them.
    let source = served.agent_source(settings.grants());
    let grants = source.grants();
    let identity = ClientIdentity {
        // Without random bytes of the system, no accord for the session: each change is asked.
        session: SessionToken::draw().ok().map(|secret| ClientSession {
            key: secret.to_text().into(),
        }),
        scopes: Some(grants),
        ..identity_of(&cli, false)
    };
    let mut launched: Option<HeldHost> = None;
    let (remote, no_host) = match launch {
        Some((program, arguments)) => {
            match launch_attached(context, &program, &arguments, identity, &cli) {
                Ok((host, remote)) => {
                    let remote = remote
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
                    t3dd_base::say_error!("error: {refused}");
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
        t3dd_base::say_error!("warning: {said}");
    }
    let threads = HostThreads(served);
    let Some(gate) = open_gate(served, source, &settings, &threads) else {
        return exit_status::FAILED;
    };
    let announcement = remote.as_ref().map(|remote| remote.announcement());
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
    let server = McpServer::new(Box::new(SharedGate(Arc::clone(&host))), settings);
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
    // The host launched for the client stopped, after the gates are closed.
    drop(launched);
    match outcome {
        Ok(()) => exit_status::DONE,
        Err(error) => {
            t3dd_base::say_error!("error: the server of MCP ended: {error}");
            exit_status::FAILED
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_base::test_support::Outcome;
    use t3dd_base::{TickIndex, TrackId};
    use t3dd_command::InvocationId;
    use t3dd_mcp::SettingsInbox;

    use super::*;
    use crate::local_gate::tests::core_registry_and_finished;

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
            option_asked(&words(&["--attach", "12", "hosts"]), ATTACH),
            Some("12".to_owned())
        );
        assert_eq!(
            option_asked(&words(&["hosts", "--attach=13"]), ATTACH),
            Some("13".to_owned())
        );
        assert_eq!(option_asked(&words(&["hosts"]), ATTACH), None);
    }

    /// The mode is the subcommand `clap` reads, never a word found anywhere in the line: a value
    /// `mcp` of a field is a call of the terminal (A2); `serve --http` and its refusal of a word
    /// it does not know.
    #[test]
    fn the_mode_is_the_subcommand_read() {
        // `serve` launches nothing; `--attach` with `--launch` is refused before any launch.
        assert_eq!(
            read_mode(&words(&["serve", "--launch", "./host"])),
            Err(exit_status::USAGE)
        );
        assert_eq!(
            read_mode(&words(&["--attach", "12", "--launch", "./host", "hosts"])),
            Err(exit_status::USAGE)
        );
        assert_eq!(
            read_mode(&words(&["mcp", "--attach", "12", "--launch", "./host"])),
            Err(exit_status::USAGE)
        );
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
        assert_eq!(
            read_mode(&words(&["serve", "--htpp"])),
            Err(exit_status::USAGE)
        );
        assert_eq!(
            read_mode(&words(&["mcp", "--launch"])),
            Err(exit_status::USAGE)
        );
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
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2).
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
        assert_eq!(*cell.locked(), McpSettings::default());
        let all = McpSettings::default().with_exposure(t3dd_mcp::Exposure::All);
        copy_into(&cell, &all);
        assert_eq!(*cell.locked(), all);
    }

    /// The words that choose the private folder are kept, inline or not, in their order; the
    /// other words of the facade are not, nor a flag that ends the line without its value.
    #[test]
    fn the_words_of_the_private_folder_are_kept() {
        let taken: Vec<String> = [
            "--set",
            "cli.output=json",
            "--project",
            "/p",
            "--fact",
            "os.user_config_dir=c",
            "--fact",
            "os.user_runtime_dir=/r",
            "--fact=os.user_runtime_dir=s",
            "--fact=os.user_cache_dir=/k",
            "--project=q",
            "--grant=control",
            "--project",
        ]
        .map(str::to_owned)
        .to_vec();
        // Made absolute with the separator of the system.
        let here = |name: &str| Path::new("/here").join(name).display().to_string();
        assert_eq!(
            private_folder_words(&taken, Path::new("/here")),
            [
                "--project",
                "/p",
                "--fact",
                &format!("os.user_config_dir={}", here("c")),
                "--fact",
                "os.user_runtime_dir=/r",
                &format!("--fact=os.user_runtime_dir={}", here("s")),
                &format!("--project={}", here("q")),
            ]
        );
    }

    /// `--launch` gives the program, its arguments after `--`, and the words of the terminal
    /// without them; without it, nothing is taken.
    #[test]
    fn the_launch_of_the_terminal_is_read_apart() {
        let (program, host, terminal) = launch_asked(&words(&[
            "--launch",
            "./host",
            "script",
            "run",
            "batch.t3s",
            "--",
            "--set",
            "a=b",
        ]))
        .unwrap_or_default();
        assert_eq!(program, "./host");
        assert_eq!(host, words(&["--set", "a=b"]));
        assert_eq!(
            terminal,
            words(&["--launch", "./host", "script", "run", "batch.t3s"])
        );
        let inline = launch_asked(&words(&["--launch=./host", "hosts"]));
        assert_eq!(
            inline.map(|(program, host, _)| (program, host.len())),
            Some(("./host".to_owned(), 0))
        );
        assert_eq!(launch_asked(&words(&["hosts", "--", "x"])), None);
        // The words of the host, after `--`, are never read as the tool's.
        assert_eq!(
            launch_asked(&words(&["hosts", "--", "--launch", "./other"])),
            None
        );
        assert_eq!(
            option_asked(
                &words(&["--launch", "./host", "hosts", "--", "--attach", "9"]),
                ATTACH
            ),
            None
        );
    }

    /// The names of the flags of the facade are those it reads.
    #[test]
    fn the_flags_of_the_facade_have_their_names() {
        let names: Vec<&str> = HOST_FLAGS.iter().map(|flag| flag.name).collect();
        assert_eq!(names, ["project", "grant", "set", "settings-file", "fact"]);
    }

    /// What `follow` writes, line by line, told to the test as it comes.
    struct Lines(mpsc::Sender<Vec<u8>>);

    impl Write for Lines {
        fn write(&mut self, written: &[u8]) -> io::Result<usize> {
            let _told = self.0.send(written.to_vec());
            Ok(written.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// The gate of the terminal, which notes how many follow `topic` at each `event.read`.
    struct FollowersAtEachRead {
        gate: SharedGate<LocalGate>,
        registry: Arc<Registry>,
        topic: t3dd_command::TopicId,
        seen: Arc<Mutex<Vec<u32>>>,
    }

    impl McpHost for FollowersAtEachRead {
        fn generation(&self) -> u64 {
            self.gate.generation()
        }
        fn catalog(&self) -> Vec<u8> {
            self.gate.catalog()
        }
        fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
            if call.name == FOLLOW.2 {
                self.seen
                    .locked()
                    .push(self.registry.subscribers(self.topic));
            }
            self.gate.call(call)
        }
    }

    /// `t3dd events follow` without a host: an event of a topic followed comes as soon as it is
    /// sorted, long before the end of the pause between two reads of the tool's registry, whose
    /// local source holds no wait (its source follows the topic, whose event wakes the pause).
    #[test]
    fn an_event_followed_without_a_host_comes_before_the_end_of_the_pause() -> Outcome {
        use t3dd_base::test_support::{TEST_WAIT_LIMIT, until_within};
        let (registry, mut sorter, topic) = core_registry_and_finished()?;
        let gate = Arc::new(LocalGate::open(
            Arc::clone(&registry),
            CallOrigin::Local,
            Arc::new(Grants::interface),
            (AuthorKind::Person, 0),
            1,
        )?);
        let cli = CliSettings::default();
        let followers_at_each_read = Arc::new(Mutex::new(Vec::new()));
        let host = ToolHost::new(
            Box::new(FollowersAtEachRead {
                gate: SharedGate(Arc::clone(&gate)),
                registry: Arc::clone(&registry),
                topic,
                seen: Arc::clone(&followers_at_each_read),
            }),
            Arc::clone(&registry),
            None,
            None,
            &cli,
            None,
        );
        // A pause far longer than the wait of the test: an event that waited for its end would
        // never come in time.
        let pause = ToolPause {
            gate: &gate,
            most: TEST_WAIT_LIMIT * 10,
        };
        let stopped = AtomicBool::new(false);
        let (said, heard) = mpsc::channel();
        let status = std::thread::scope(|scope| {
            let following = scope.spawn(|| {
                follow(
                    &host,
                    &["job.finished".to_owned()],
                    0,
                    &cli,
                    &stopped,
                    &pause,
                    &mut Lines(said),
                )
            });
            let subscribed = until_within(TEST_WAIT_LIMIT, Duration::from_millis(1), &mut || {
                registry.subscribers(topic) > 0
            });
            registry.emit(
                topic,
                TrackId::MAIN,
                TickIndex(0),
                InvocationId::NONE,
                [7; 6],
            );
            registry.sort_events(&mut sorter);
            let line = heard.recv_timeout(TEST_WAIT_LIMIT);
            stopped.store(true, Ordering::Release);
            gate.close();
            let status = following.join();
            (subscribed, line, status)
        });
        let (subscribed, line, status) = status;
        assert!(subscribed, "the topic is never followed");
        // Followed from the first read on: an event between a read and the subscription is kept.
        let followers = followers_at_each_read.locked().clone();
        assert!(
            !followers.is_empty() && followers.iter().all(|&count| count > 0),
            "{followers:?}"
        );
        let line = line.map_err(|_| "the event did not come before the end of the pause")?;
        let event: serde_json::Value = serde_json::from_slice(&line)?;
        assert_eq!(event["topic"], "job.finished", "{event}");
        assert_eq!(status.ok(), Some(exit_status::LINK));
        Ok(())
    }

    /// A stop signal while the terminal waits for the answer of a person gives the question up:
    /// the decision is a refusal, which the closed gate answers `link.interrupted`; a line read
    /// is a yes or a no; no answer leaves the call.
    #[test]
    fn a_stop_gives_up_the_question_to_a_person() {
        let (said, heard) = mpsc::channel();
        let stopping = said.clone();
        let stop = std::thread::spawn(move || stopping.send(Heard::Stopped));
        assert_eq!(decision_of(&heard), Some(false));
        assert!(stop.join().is_ok_and(|sent| sent.is_ok()));
        // The end of the input (Ctrl-D) reads as an empty line: a no.
        for (line, decided) in [
            ("Yes\n", Some(true)),
            ("n\n", Some(false)),
            ("", Some(false)),
        ] {
            assert!(said.send(Heard::Line(line.to_owned())).is_ok());
            assert_eq!(decision_of(&heard), decided, "{line}");
        }
        assert!(said.send(Heard::Nothing).is_ok());
        assert_eq!(decision_of(&heard), None);
    }

    /// An answer that waits for a person says that no one could be asked, and where she is: never the
    /// token of a host, dead once the tool ends; nothing for another answer.
    #[test]
    fn an_answer_waiting_for_a_person_says_where_she_is_asked() {
        let waiting = serde_json::json!({
            "format": "t3dd.result.v1",
            "status": "failed",
            "error": { "code": t3dd_command::codes::NEEDS_CONFIRMATION.as_str(),
                       "details": { "token": "c42" } }
        })
        .to_string();
        let waiting = waiting.as_bytes();
        assert_eq!(
            confirmation_advice(Route::Tool, waiting, Some(12)).as_deref(),
            Some(NO_ONE_TO_ASK)
        );
        assert_eq!(
            confirmation_advice(Route::Tool, waiting, None).as_deref(),
            Some(NO_ONE_TO_ASK)
        );
        let advice = confirmation_advice(Route::Host, waiting, Some(12)).unwrap_or_default();
        assert!(
            advice.contains("host 12") && advice.contains("terminal") && !advice.contains("c42"),
            "{advice}"
        );
        assert_eq!(
            confirmation_advice(Route::Host, br#"{"status":"done"}"#, Some(12)),
            None
        );
    }
}

//! The program `t3dd` (docs/design/commandes.md §3.1, §3.12): a host of the kind `tool`, started by
//! the facade with the arguments the facade reads (`--project`, `--set`, `--settings-file`,
//! `--fact`, `--grant`), serving the terminal or MCP. The commands of its domains are served by
//! its registry; the others are relayed to the host it attaches to, or launches.

use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::process::{Child, ExitCode};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use clap::{Arg, ArgAction, Command};
use t3dd_base::{HostKind, HostProfile};
use t3dd_command::grammar::{DEV_DOMAIN, TOOL_ALIAS};
use t3dd_command::{Grants, Registry, ServiceWaker};
use t3dd_engine::{HostLaunch, MainTrackHolder, ProgramCommands, ServedBy, error_text, start};
use t3dd_link::{ClientCall, ClientIdentity, LinkSettings};
use t3dd_mcp::{GateHost, HostCall, McpHost, McpServer, McpSettings, ServeThreads};
use t3dd_process_transport::{CallSettings, LaunchDescription, LaunchSource, provider_declaration};
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::file::{FACT_FLAG, FILE_FLAG, SET_FLAG};
use t3dd_utcp::UtcpSettings;

use crate::commands::{CONTEXT, ToolContext, tool_commands};
use crate::hosts::{LaunchedHost, announced_hosts, choose_host, launch_host};
use crate::relay::ToolHost;
use crate::remote::RemoteHost;
use crate::settings::{CliSettings, OutputMode, ProviderSettings, TOOL_SETS};
use crate::terminal::{
    ATTACH, JSON, STATUS_DONE, STATUS_FAILED, STATUS_USAGE, call_of, cli_tree, code_status,
    exit_status, for_a_person, leak_catalog,
};

/// An argument the facade reads, before the tool reads the rest: its name without its dashes,
/// the form of its value, and its help.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HostFlag {
    pub(crate) name: &'static str,
    pub(crate) value: &'static str,
    pub(crate) help: &'static str,
}

/// Fixed (structure): the arguments the facade reads, as `t3dd_engine` and `t3dd_settings` name
/// them (`--project`, `--grant` by the facade; the others by the reader of the registry).
pub(crate) static HOST_FLAGS: &[HostFlag] = &[
    HostFlag {
        name: "project",
        value: "FOLDER",
        help: "The folder of the project",
    },
    HostFlag {
        name: "grant",
        value: "SCOPES",
        help: "The scopes granted to a connection of an agent (MCP)",
    },
    HostFlag {
        name: SET_FLAG.split_at(2).1,
        value: "NAME=VALUE",
        help: "A value of a setting, for this session",
    },
    HostFlag {
        name: FILE_FLAG.split_at(2).1,
        value: "PATH",
        help: "A file of settings, for this session",
    },
    HostFlag {
        name: FACT_FLAG.split_at(2).1,
        value: "NAME=VALUE",
        help: "A fact given (development)",
    },
];

/// Fixed (structure): the entry point that serves MCP.
const MCP: &str = "mcp";
/// Fixed (structure): the option of `mcp` that launches a host.
const LAUNCH: &str = "launch";
/// Fixed (structure): the words given to the host `mcp` launches.
const LAUNCH_ARGS: &str = "host-args";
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
/// Fixed (format): the name of the thread that hands the envelopes of the tool's registry to the
/// calls that wait for them.
const SERVE_THREAD: &str = "t3dd-cli-serve";

/// The subcommand `mcp`: the bridge of MCP on the standard input and output.
pub(crate) fn mcp_subcommand() -> Command {
    Command::new(MCP)
        .about("Serve MCP on the standard input and output, relaying to a host")
        .arg(
            Arg::new(LAUNCH)
                .long(LAUNCH)
                .value_name("PROGRAM")
                .conflicts_with(ATTACH)
                .help("Launch this host as a child of the tool, and relay to it"),
        )
        .arg(
            Arg::new(LAUNCH_ARGS)
                .num_args(0..)
                .last(true)
                .action(ArgAction::Append)
                .help("The arguments of the host launched, after --"),
        )
}

/// The words of the command line the facade reads, taken out of `words`.
fn host_arguments(words: &[String]) -> Vec<String> {
    let mut taken = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let word = &words[at];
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
                taken.push(word.clone());
                if !inline && let Some(value) = words.get(at + 1) {
                    taken.push(value.clone());
                    at += 1;
                }
            }
            None if word == "--" => break,
            None => {}
        }
        at += 1;
    }
    taken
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
    let words: Vec<String> = arguments
        .into_iter()
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    let launch = HostLaunch {
        kind: HostKind::Tool,
        profile: HostProfile::Headless,
        arguments: host_arguments(&words),
        sets: TOOL_SETS,
        program: PROGRAM,
    };
    let status = Arc::new(AtomicU8::new(STATUS_FAILED));
    let told = Arc::clone(&status);
    match start(launch) {
        Ok(host) => {
            // The status the server sets is the one of the tool; the stop of the host says its own
            // trouble in its journal.
            let _stopped = host.serve_without_track(Box::new(move |served| {
                let outcome = serve(&served, &words);
                told.store(outcome, Ordering::Release);
                Ok(())
            }));
            ExitCode::from(status.load(Ordering::Acquire))
        }
        Err(refused) => {
            eprintln!("{}", error_text(&refused));
            ExitCode::from(STATUS_USAGE)
        }
    }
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
fn resolved<T: Reflect + Clone + Default>(
    served: &ServedBy,
    decl: &'static t3dd_settings::SettingSetDecl,
) -> T {
    served
        .resolved(decl)
        .and_then(value_as::<T>)
        .cloned()
        .unwrap_or_default()
}

/// What wakes the service of the tool's registry when a provider answers.
struct WakeTheService(std::sync::Weak<Registry>);

impl ServiceWaker for WakeTheService {
    fn wake(&self) {
        if let Some(registry) = self.0.upgrade() {
            registry.wake_service();
        }
    }
}

/// How the provider `dev` is launched: `cargo xtask` in the folder of the tooling above the
/// current folder, by the program `project.cargo.program`.
struct DevLaunch {
    cargo: String,
    provider: Mutex<ProviderSettings>,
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
        let provider = self
            .provider
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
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
        self.provider
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .call_settings()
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

/// Serves the command line `words`: the bridge of MCP, or one call of the terminal. Gives the exit
/// status.
fn serve(served: &ServedBy, words: &[String]) -> u8 {
    let cli: CliSettings = resolved(served, CliSettings::DECL);
    let link: LinkSettings = resolved(served, LinkSettings::DECL);
    let provider: ProviderSettings = resolved(served, ProviderSettings::DECL);
    let utcp: UtcpSettings = resolved(served, UtcpSettings::DECL);
    let cargo: t3dd_project_settings::CargoSettings =
        resolved(served, t3dd_project_settings::CargoSettings::DECL);
    let context = CONTEXT.get_or_init(|| ToolContext {
        private_dir: link.socket_dir(),
        launch_wait: cli.call_timeout(),
        launch_look: cli.launch_look(),
        host: OnceLock::new(),
        utcp: Mutex::new(utcp),
    });
    let registry = served.commands();
    let declared = registry.declare_provider(provider_declaration(
        DEV_PROVIDER,
        DEV_DOMAINS,
        Box::new(DevLaunch {
            cargo: cargo.program,
            provider: Mutex::new(provider),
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
    let threads = HostThreads(served);
    if words.iter().any(|word| word == MCP) {
        return serve_mcp(served, words, &cli, context, &threads);
    }
    serve_terminal(served, words, &cli, context, &threads)
}

/// The value of `--attach` in `words`, inline (`--attach=12`) or not.
fn attach_asked(words: &[String]) -> Option<String> {
    let flag = format!("--{ATTACH}");
    let inline = format!("--{ATTACH}=");
    words.iter().enumerate().find_map(|(at, word)| {
        if *word == flag {
            words.get(at + 1).cloned()
        } else {
            word.strip_prefix(inline.as_str()).map(str::to_owned)
        }
    })
}

/// The host the tool attaches to, as `identity`: the one `asked` names, else the only one that
/// answers; the refusal of the choice when none is reached.
fn attach(
    context: &ToolContext,
    asked: Option<&str>,
    identity: ClientIdentity,
    cli: &CliSettings,
) -> Result<RemoteHost, t3dd_command::CommandError> {
    let dir = context.private_dir.clone().unwrap_or_default();
    let hosts = announced_hosts(&dir).unwrap_or_default();
    let announcement = choose_host(&hosts, asked, &dir)?;
    let shown = announcement.pid.to_string();
    RemoteHost::attach(announcement, identity, cli.call_timeout()).map_err(|error| {
        crate::hosts::refusal(
            crate::codes::HOST_UNREACHABLE,
            &crate::hosts::NOT_REACHED,
            &[("host", format!("{shown} ({error})"))],
        )
    })
}

/// One call of the terminal.
fn serve_terminal(
    served: &ServedBy,
    words: &[String],
    cli: &CliSettings,
    context: &'static ToolContext,
    threads: &HostThreads<'_>,
) -> u8 {
    let mcp_settings: McpSettings = resolved(served, McpSettings::DECL);
    let person = Grants::NONE.grant_all().grant_admin();
    let local = match GateHost::new(
        served.commands(),
        served.agent_source(person),
        &mcp_settings,
        threads,
    ) {
        Ok(local) => local,
        Err(error) => {
            eprintln!("the gate of the tool is not opened: {error}");
            return STATUS_FAILED;
        }
    };
    let identity = ClientIdentity {
        client: CLIENT_NAME.to_owned(),
        terminal: io::stdin().is_terminal(),
        resume: None,
        wait: Some(cli.call_timeout()),
    };
    let asked = attach_asked(words);
    let (remote, not_attached) = match attach(context, asked.as_deref(), identity, cli) {
        Ok(remote) => (Some(remote), None),
        Err(refused) => (None, Some(refused)),
    };
    let host = Arc::new(ToolHost::new(
        Box::new(local.clone()),
        served.commands(),
        remote,
        cli.catalog_cache_dir(),
        None,
    ));
    let json = words
        .iter()
        .any(|word| word.strip_prefix("--") == Some(JSON));
    // A host named and not reached is said at once: no call goes elsewhere than where it was sent.
    if asked.is_some()
        && let Some(refused) = not_attached
    {
        let envelope = host.refused(refused);
        write_answer(&envelope, cli.output(), json);
        local.close();
        return exit_status(&envelope);
    }
    let _given = context.host.set(Arc::downgrade(&host));
    let catalog = leak_catalog(&host.catalog());
    let mut argv = vec![CLIENT_NAME.to_owned()];
    argv.extend(words.iter().cloned());
    let status = match cli_tree(catalog).try_get_matches_from(&argv) {
        Ok(matches) => match call_of(&matches, catalog) {
            Ok(Some(call)) => {
                let envelope = host.call(&HostCall::new(&call.name, &call.args));
                write_answer(&envelope, cli.output(), matches.get_flag(JSON));
                exit_status(&envelope)
            }
            Ok(None) => STATUS_USAGE,
            Err(refused) => {
                let envelope = host.refused(refused);
                write_answer(&envelope, cli.output(), matches.get_flag(JSON));
                exit_status(&envelope)
            }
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
                    write_answer(&envelope, cli.output(), json);
                    exit_status(&envelope)
                }
                _ => {
                    let _shown = error.print();
                    STATUS_USAGE
                }
            }
        }
    };
    local.close();
    status
}

/// Writes `envelope` on the standard output: as JSON when asked, or when the output is not a
/// terminal under `auto`; for a person otherwise.
fn write_answer(envelope: &[u8], mode: OutputMode, json: bool) {
    let as_json = json
        || match mode {
            OutputMode::Json => true,
            OutputMode::Human => false,
            OutputMode::Auto => !io::stdout().is_terminal(),
        };
    let mut out = io::stdout().lock();
    // A closed output (a pipe whose reader left) loses the answer; the status still says it.
    let _written = if as_json {
        out.write_all(envelope).and_then(|()| out.write_all(b"\n"))
    } else {
        out.write_all(for_a_person(envelope).as_bytes())
    };
}

/// The bridge of MCP: `t3dd mcp [--attach <host> | --launch <program> [-- <args>…]]`.
fn serve_mcp(
    served: &ServedBy,
    words: &[String],
    cli: &CliSettings,
    context: &'static ToolContext,
    threads: &HostThreads<'_>,
) -> u8 {
    let settings: McpSettings = resolved(served, McpSettings::DECL);
    let mut argv = vec![CLIENT_NAME.to_owned()];
    argv.extend(words.iter().cloned());
    let matches = match Command::new(CLIENT_NAME)
        .arg(Arg::new(ATTACH).long(ATTACH).global(true))
        .args(HOST_FLAGS.iter().map(|flag| {
            Arg::new(flag.name)
                .long(flag.name)
                .global(true)
                .action(ArgAction::Append)
        }))
        .subcommand(mcp_subcommand())
        .try_get_matches_from(&argv)
    {
        Ok(matches) => matches,
        Err(error) => {
            let _shown = error.print();
            return STATUS_USAGE;
        }
    };
    let Some((_, mcp)) = matches.subcommand() else {
        return STATUS_USAGE;
    };
    let identity = ClientIdentity {
        client: CLIENT_NAME.to_owned(),
        terminal: false,
        resume: None,
        wait: Some(cli.call_timeout()),
    };
    let mut launched: Option<Child> = None;
    let remote = match mcp.get_one::<String>(LAUNCH) {
        Some(program) => {
            let arguments: Vec<OsString> = mcp
                .get_many::<String>(LAUNCH_ARGS)
                .into_iter()
                .flatten()
                .map(OsString::from)
                .collect();
            let dir = context.private_dir.clone().unwrap_or_default();
            match launch_host(
                std::path::Path::new(program),
                &arguments,
                &dir,
                context.launch_wait,
                context.launch_look,
            ) {
                Ok(LaunchedHost {
                    child,
                    announcement,
                }) => {
                    launched = Some(child);
                    RemoteHost::attach(announcement, identity, cli.call_timeout()).ok()
                }
                Err(refused) => {
                    eprintln!("{refused}");
                    return code_status(refused.code().as_str());
                }
            }
        }
        None => match attach(
            context,
            matches.get_one::<String>(ATTACH).map(String::as_str),
            identity,
            cli,
        ) {
            Ok(remote) => Some(remote),
            Err(refused) => {
                // The bridge serves the tool's own commands without a host; it says why.
                t3dd_journal::journal!(warn, crate::CHANNEL, "{}", refused.to_string().as_str());
                None
            }
        },
    };
    if let Some(remote) = &remote
        && settings.max_message_bytes() > remote.max_message_bytes()
    {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "mcp.max_message_bytes ({}) is past the bound of the host ({}): a longer message is refused before it is sent",
            settings.max_message_bytes(),
            remote.max_message_bytes()
        );
    }
    let local = match GateHost::new(
        served.commands(),
        served.agent_source(settings.grants()),
        &settings,
        threads,
    ) {
        Ok(local) => local,
        Err(error) => {
            eprintln!("the gate of the tool is not opened: {error}");
            return STATUS_FAILED;
        }
    };
    let host = Arc::new(ToolHost::new(
        Box::new(local.clone()),
        served.commands(),
        remote,
        cli.catalog_cache_dir(),
        Some(settings.grants()),
    ));
    let _given = context.host.set(Arc::downgrade(&host));
    let blocking = settings.blocking_threads();
    let server = McpServer::new(Box::new(SharedHost(Arc::clone(&host))), settings);
    let inbox = server.settings_inbox();
    let _followed = served.follow(
        McpSettings::DECL,
        Box::new(move |values| {
            if let Some(settings) = value_as::<McpSettings>(values) {
                inbox.post(settings);
            }
        }),
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(blocking)
        .thread_name(SERVE_THREAD)
        .build();
    let outcome = match runtime {
        Ok(runtime) => runtime.block_on(t3dd_mcp::serve_rmcp(
            server,
            Box::new(tokio::io::stdin()),
            Box::new(tokio::io::stdout()),
        )),
        Err(error) => Err(error),
    };
    local.close();
    if let Some(mut child) = launched {
        // The host launched for this client stops with it.
        let stopped = host
            .remote()
            .map(|remote| remote.call(&ClientCall::new(ENGINE_STOP, "{}")).is_ok())
            .unwrap_or(false);
        if !stopped {
            let _killed = child.kill();
        }
        let _ended = child.wait();
    }
    match outcome {
        Ok(()) => STATUS_DONE,
        Err(error) => {
            eprintln!("the server of MCP ended: {error}");
            STATUS_FAILED
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words the facade reads are taken out, with their values, inline or not.
    #[test]
    fn the_arguments_of_the_facade_are_taken_out() {
        let words: Vec<String> = [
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
        ]
        .iter()
        .map(|word| (*word).to_owned())
        .collect();
        assert_eq!(
            host_arguments(&words),
            [
                "--set",
                "cli.output=json",
                "--grant=control",
                "--project",
                "/p"
            ]
        );
    }

    /// `--attach` is read inline or not.
    #[test]
    fn attach_is_read_inline_or_not() {
        let words =
            |list: &[&str]| -> Vec<String> { list.iter().map(|w| (*w).to_owned()).collect() };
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

    /// The names of the flags of the facade are those it reads.
    #[test]
    fn the_flags_of_the_facade_have_their_names() {
        let names: Vec<&str> = HOST_FLAGS.iter().map(|flag| flag.name).collect();
        assert_eq!(names, ["project", "grant", "set", "settings-file", "fact"]);
    }
}

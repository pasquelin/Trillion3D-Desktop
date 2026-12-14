//! Terminal front end generated from the command registry: the tool `t3dd`.
//!
//! Work package P1, lot `commandes-L6` (first pass). Design: `docs/design/commandes.md` (§3.1,
//! §3.9, §3.12, §9.1, §9.4, §14; amendments 27, 30, 32, 33, 43, 87).
//!
//! The tool is where every public protocol is translated: the terminal, MCP and UTCP. A host
//! speaks only its link (`t3dd_link`); the tool reaches it by its announcement and relays.
//!
//! - **A host of the kind `tool`.** The tool is started by the facade like any host that is
//!   never a game: its own registry holds its commands (`host.*`, `utcp.*`), the federation of
//!   the providers outside it, and the settings it inscribes ([`TOOL_SETS`]).
//! - **[`ToolHost`]**: the gate as the surfaces see it: the commands of the tool's domains go to
//!   its registry, by a source of the scopes of the surface that the gate of the registry judges
//!   at each call; the others to the host it is attached to, through the link, judged first by
//!   the tool through every command they hold; the catalogue is the merge of the two.
//! - **The terminal** ([`cli_tree`]): a tree of subcommands built at run time from the catalogue,
//!   one per command, a field an option; the envelope as JSON, or for a person; a stable exit
//!   status ([`exit_status`]).
//! - **The entry points of the process** ([`PROCESS_ENTRY_POINTS`]): `t3dd mcp` makes the standard
//!   input and output of the process its channel of MCP; `t3dd serve` keeps the tool alive as a
//!   server of HTTP; `--help` and `--version`.

mod codes;
mod commands;
mod entry;
mod hosts;
mod http;
mod local_gate;
mod relay;
mod remote;
mod settings;
mod stop;
mod terminal;

pub use codes::{HOST_AMBIGUOUS, HOST_NONE, HOST_UNREACHABLE};
pub use commands::{HostList, HostRow, HttpEnableArgs, HttpState, Launched, Manual, tool_commands};
pub use entry::run;
pub use hosts::{AnnouncedHost, LaunchedHost, announced_hosts, choose_host, launch_host};
pub use relay::ToolHost;
pub use remote::RemoteHost;
pub use settings::{
    CliSettings, ColorMode, HttpSettings, LOCAL_SOURCES_MOST, OutputMode, PATH_BYTES_MOST,
    PORT_MOST, ProviderSettings, TIMEOUT_MARGIN_MS_LEAST, TOOL_SETS,
};
pub use terminal::{
    ALIASES, FILE_FIELDS, FOLLOW, PROCESS_ENTRY_POINTS, ProcessEntryPoint, SHORTCUTS, STATUS_DONE,
    STATUS_FAILED, STATUS_LINK, STATUS_PARTIAL, STATUS_REFUSED, STATUS_USAGE, Shortcut,
    TerminalCall, call_of, cli_tree, code_status, exit_status, follow_of, for_a_person,
    leak_catalog,
};

/// Fixed (format): the channel of the journal of the tool.
pub const CHANNEL: &str = "cli";

//! Terminal front end generated from the command registry: the tool `t3dd`.
//!
//! Work package P1, lot `commandes-L6` (first pass). Design: `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md` (§3.1,
//! §3.9, §3.12, §9.1, §9.4, §14; docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §9.4, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2 and docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.14.1).
//!
//! The tool is where every public protocol is translated: the terminal, MCP and UTCP. A host
//! speaks only its link (`t3dd_link`); the tool reaches it by its announcement and relays.
//!
//! - **A host of the kind `tool`.** The tool is started by the facade like any host that is
//!   never a game: its own registry holds its commands (`host.*`, `utcp.*`), the federation of
//!   the providers outside it, and the settings it inscribes (`tool_sets`).
//! - **`ToolHost`**: the gate as the surfaces see it: the commands of the tool's domains go to
//!   its registry, by a source of the scopes of the surface that the gate of the registry judges
//!   at each call; the others to the host it is attached to, through the link, judged first by
//!   the tool through every command they hold; the catalogue is the merge of the two.
//! - **The terminal** ([`cli_tree`]): a tree of subcommands built at run time from the catalogue,
//!   one per command, a field an option; the envelope as JSON, or for a person; a stable exit
//!   status (`exit_status`).
//! - **The entry points of the process** (`PROCESS_ENTRY_POINTS`): `t3dd mcp` makes the standard
//!   input and output of the process its channel of MCP; `t3dd serve` keeps the tool alive as a
//!   server of HTTP; `--help` and `--version`.

// A line for the person goes by `t3dd_base::say!` and `say_error!`, which no closed stream stops.
#![cfg_attr(not(test), deny(clippy::print_stdout, clippy::print_stderr))]

mod build_settings;
mod codes;
mod commands;
mod entry;
mod hosts;
mod http;
mod local_gate;
#[cfg(windows)]
mod own_streams;
mod project;
mod relay;
mod remote;
mod settings;
mod shader_build;
mod step_waker;
mod stop;
mod terminal;

pub use entry::run;
pub use http::{tool_announcement_file_name, tool_token_file_name};
pub use terminal::{cli_tree, leak_catalog};

/// Fixed (format): the channel of the journal of the tool.
pub(crate) const CHANNEL: &str = "cli";

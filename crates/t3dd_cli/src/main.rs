//! The program `t3dd`: drives the engine from a terminal, and serves MCP (`t3dd mcp`).
//! `t3dd --help` lists the commands of the catalogue.

use std::process::ExitCode;

// The name of this program, which Cargo takes from the manifest, is the name of the tool every
// surface gives (`t3dd_command::grammar::TOOL_NAME`): a manifest that renames one without the
// other does not compile.
t3dd_base::named_below! {
    t3dd_command::grammar::TOOL_NAME => env!("CARGO_BIN_NAME"),
}

fn main() -> ExitCode {
    t3dd_cli::run(std::env::args_os().skip(1).collect())
}

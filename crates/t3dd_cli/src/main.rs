//! The program `t3dd`: drives the engine from a terminal, and serves MCP (`t3dd mcp`).
//! `t3dd --help` lists the commands of the catalogue.

use std::process::ExitCode;

fn main() -> ExitCode {
    t3dd_cli::run(std::env::args_os().skip(1).collect())
}

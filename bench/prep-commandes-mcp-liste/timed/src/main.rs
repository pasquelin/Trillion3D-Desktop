//! The measured program of `prep-commandes-mcp-liste`. Its modes:
//!
//! - `describe`: what the build is (level, debug assertions, allocations counted), as JSON;
//! - `serve-stdio --mode <rmcp|bytes|serialize> --tools <n> --seed <s> --page-size <n> --ttl-ms <ms>
//!   --stats <file>`: a server over standard input and output (module [`server`]);
//! - `serve-http --mode <rmcp|bytes|serialize> --tools <n> --seed <s> --page-size <n> --ttl-ms <ms>`: a
//!   server over HTTP in streams on `127.0.0.1`;
//! - `run --output <file> …` (options in [`client::Plan::read`]): the client that starts the
//!   servers and times the requests.

mod catalog;
mod client;
mod server;

use prep_commandes_probe::Args;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run_mode() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("prep-commandes-mcp-liste-timed: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run_mode() -> Result<(), String> {
    let args = Args::parse(std::env::args().skip(1))?;
    match args.mode() {
        "describe" => {
            println!("{}", prep_commandes_probe::describe());
            Ok(())
        }
        "serve-stdio" | "serve-http" => {
            let mode = server::Mode::parse(args.text("mode")?)?;
            let tools = catalog::catalogue(args.number("tools")?, args.number("seed")?);
            let paging = (args.number("page-size")?, args.number("ttl-ms")?);
            if args.mode() == "serve-stdio" {
                server::serve_stdio(mode, tools, paging, args.text("stats")?)
            } else {
                server::serve_http(mode, tools, paging)
            }
        }
        "run" => client::Plan::read(&args)?.run(),
        other => Err(format!("unknown mode '{other}'")),
    }
}

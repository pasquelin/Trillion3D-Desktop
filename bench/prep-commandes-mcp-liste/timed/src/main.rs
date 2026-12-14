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
mod fields;
mod series_ids;
mod server;
mod servers;

use prep_commandes_probe::Args;
use std::process::ExitCode;

fn main() -> ExitCode {
    bench_runner::program_exit(env!("CARGO_PKG_NAME"), run_mode())
}

fn run_mode() -> Result<(), String> {
    let args = Args::parse(std::env::args().skip(1))?;
    match args.mode() {
        fields::DESCRIBE => prep_commandes_probe::print_description(),
        "serve-stdio" | "serve-http" => {
            let mode = server::Mode::parse(args.text("mode")?)?;
            let tools = catalog::catalogue(args.value(fields::TOOLS)?, args.value(fields::SEED)?);
            let paging = (
                args.value(fields::PAGE_SIZE_OPTION)?,
                args.value(fields::TTL_MS)?,
            );
            if args.mode() == "serve-stdio" {
                server::serve_stdio(mode, tools, paging, args.text("stats")?)
            } else {
                server::serve_http(mode, tools, paging)
            }
        }
        fields::RUN => client::Plan::read(&args)?.run(),
        other => Err(bench_runner::unknown("mode", other)),
    }
}

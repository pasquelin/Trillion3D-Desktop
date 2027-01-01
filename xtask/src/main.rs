//! Workspace tooling: the commands of the domain `dev`, run as `cargo xtask call <name>`.
//!
//! - `dev.build_time.measure` measures how long the workspace takes to build: from an empty
//!   build directory, after a one-line change in a leaf crate, when nothing changed, and the
//!   first build of a working tree just made; `dev.build_time.run_series` runs one measure
//!   alone on a quiet machine and writes it with the conditions it ran in.
//! - `dev.bench.check` checks the projects of `bench/`, outside the workspace; `dev.bench.run`
//!   runs one of them with the settings of its machine side resolved.
//! - `dev.crate_graph.check` verifies the rules the crates keep between them: layers without
//!   cycles, nothing taken from a path where no member lives, what the manifests declare
//!   about modules, features tied to platforms, refused and reserved dependencies, the
//!   citation of the shared dependencies, the graph of each game, a single stable compiler.
//! - `dev.features.list` gives the features permitted on a system; `dev.target.check`
//!   compiles crates for the phone and web targets.
//! - `dev.math_api.check` and `dev.math_usage.measure` read the maths crate and its users.
//! - `dev.shipped_build.check` proves that no shipped program holds a test or an aid of the
//!   tests, the test pattern excepted.
//! - `dev.test_shaders.generate` compiles the test shaders and signs their table with the key of
//!   development of the machine, for the tests of drawing.
//! - `dev.check.run` runs the steps of `tools/check.sh`; `dev.ignored_test.run` runs one
//!   ignored test alone; `dev.crate_skeleton.create` makes the crates of the table not made
//!   yet.
//! - `dev.notification_bundle.create` puts the editor in a small bundle signed on this machine, for the
//!   notifications of macOS; `dev.notification_bundle.clear` removes it.
//!
//! Every command runs from a terminal without interaction (`commands`): `cargo xtask catalog`
//! writes their catalogue, `cargo xtask call` runs one and writes its envelope, `cargo xtask
//! help` lists them. The exit statuses are those of the terminal of the commands.
//!
//! The tool is a member of the workspace, though not a default one: a plain
//! `cargo build`, the build it times, leaves it out.

mod bench_projects;
mod bench_run;
mod build_settings;
mod build_time;
mod cargo_configuration;
mod changed_crates;
mod commands;
mod crate_graph;
mod crate_skeleton;
mod document;
#[cfg(test)]
mod engine_sets;
mod error;
mod features;
mod hardcoded;
mod math_api;
mod math_usage;
mod notification_bundle;
mod process;
mod provenance;
mod rust_text;
mod settings;
mod settings_coverage;
#[cfg(test)]
mod settings_reach;
mod shipped_build;
mod test_shaders;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod ways_back;
mod words;
mod workspace;

use std::env;
use std::io;
use std::process::ExitCode;

use t3dd_base::exit_status;

fn main() -> ExitCode {
    let mut arguments = Vec::new();
    for argument in env::args_os().skip(1) {
        match argument.into_string() {
            Ok(argument) => arguments.push(argument),
            Err(argument) => {
                commands::say_error(
                    &mut io::stderr(),
                    format_args!("the argument `{}` is not UTF-8 text", argument.display()),
                );
                return ExitCode::from(exit_status::USAGE);
            }
        }
    }
    ExitCode::from(commands::run(
        &arguments,
        &mut io::stdout().lock(),
        Box::new(io::stderr()),
    ))
}

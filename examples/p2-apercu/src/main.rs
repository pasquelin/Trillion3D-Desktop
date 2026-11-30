//! A preview, provisional: a real window that shows the world of the engine's ECS in 3D, composed
//! on the processor (the engine has no renderer yet) and presented through the engine's bridge to
//! Metal (`t3dd_metal_bridge`). It lives on a branch of
//! its own and gives way to the example of the window of P2 once that one exists.
//!
//! Its values are named constants and arguments of its command line: it does not go through the
//! registry of settings of the engine. `--help` lists the arguments.

#[cfg(target_os = "macos")]
mod app;
#[cfg(target_os = "macos")]
mod args;
#[cfg(target_os = "macos")]
mod browser;
#[cfg(target_os = "macos")]
mod canvas;
#[cfg(target_os = "macos")]
mod command;
#[cfg(target_os = "macos")]
mod editor;
#[cfg(target_os = "macos")]
mod font;
#[cfg(target_os = "macos")]
mod history;
#[cfg(target_os = "macos")]
mod icons;
#[cfg(target_os = "macos")]
mod input;
#[cfg(target_os = "macos")]
mod panel;
#[cfg(target_os = "macos")]
mod presenter;
#[cfg(target_os = "macos")]
mod press;
#[cfg(target_os = "macos")]
mod selftest;
#[cfg(target_os = "macos")]
mod snapshot;
#[cfg(target_os = "macos")]
mod space;
#[cfg(target_os = "macos")]
mod status;
#[cfg(target_os = "macos")]
mod swarm;
#[cfg(target_os = "macos")]
mod text;
#[cfg(target_os = "macos")]
mod theme;
#[cfg(target_os = "macos")]
mod toolbar;
#[cfg(target_os = "macos")]
mod widgets;

use std::process::ExitCode;

#[cfg(target_os = "macos")]
fn main() -> ExitCode {
    app::run()
}

/// Elsewhere than on macOS, the bridge to Metal is empty: the preview says so and stops.
#[cfg(not(target_os = "macos"))]
fn main() -> ExitCode {
    eprintln!("p2-apercu: runs on macOS only (the bridge to Metal)");
    ExitCode::FAILURE
}

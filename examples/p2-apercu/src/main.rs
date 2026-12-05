//! A preview, provisional: a real window laid out as the editor, that shows a scene of the
//! engine's ECS in 3D, composed on the processor (the engine has no renderer yet) and presented
//! through the engine's bridge to Metal (`t3dd_metal_bridge`); its actions on the scene and its
//! panels are commands of the engine's registry (`t3dd_command`), played from the window alone
//! for now. It lives on a branch of its own and gives way to the example of the window of P2 once
//! that one exists.
//!
//! The settings of the engine its window of settings shows are those of the engine's registry of
//! settings (`t3dd_settings`); the values of the editor itself are named constants and arguments
//! of its command line. `--help` lists the arguments.

#[cfg(target_os = "macos")]
mod app;
#[cfg(target_os = "macos")]
mod args;
// What the editor asks the system to show: its alerts, its boxes to open.
#[cfg(target_os = "macos")]
mod asks;
// The view in space drawn on several cores, a band of its rows to each.
#[cfg(target_os = "macos")]
mod bands;
#[cfg(target_os = "macos")]
mod bundle;
#[cfg(target_os = "macos")]
mod canvas;
// The icon of a panel held on its rail: a click, carried, landed, or sent back.
#[cfg(target_os = "macos")]
mod carry;
#[cfg(target_os = "macos")]
mod command;
#[cfg(target_os = "macos")]
mod config;
// The texts of the windows of their own of the panels on a screen of another density.
#[cfg(target_os = "macos")]
mod densities;
#[cfg(target_os = "macos")]
mod editor;
// The documents of the centre: their tabs, the editor of each, the welcome.
#[cfg(target_os = "macos")]
mod documents;
// The windows of the editor: the modules, a new document, the licences.
#[cfg(target_os = "macos")]
mod editor_windows;
// The engine's settings the window of settings reads and writes.
#[cfg(target_os = "macos")]
mod engine_settings;
// The journal of the events, written when `--events-log` asks it.
#[cfg(target_os = "macos")]
mod events_log;
#[cfg(target_os = "macos")]
mod font;
// The guard: no control drawn by hand outside the components.
#[cfg(all(test, target_os = "macos"))]
mod guard;
// Who has the hand: where the keys that are no field's go.
#[cfg(target_os = "macos")]
mod hand;
// The thread of presentation of a window, and the hand-off of its images to it.
#[cfg(target_os = "macos")]
mod handoff;
#[cfg(target_os = "macos")]
mod history;
#[cfg(target_os = "macos")]
mod icons;
#[cfg(target_os = "macos")]
mod input;
#[cfg(target_os = "macos")]
mod labels;
#[cfg(target_os = "macos")]
mod layout;
// How the mouse and the keys drive the camera of the view.
#[cfg(target_os = "macos")]
mod navigation;
#[cfg(target_os = "macos")]
mod panel_menu;
#[cfg(target_os = "macos")]
mod panels;
// The windows of the system the editor opens over its main window.
#[cfg(target_os = "macos")]
mod panes;
// The picker of a colour, in a window of the editor of its own.
#[cfg(target_os = "macos")]
mod picker;
#[cfg(target_os = "macos")]
mod presenter;
// The readout of the engine: the power left, in the header and the status bar.
#[cfg(target_os = "macos")]
mod readout;
#[cfg(target_os = "macos")]
mod sample_data;
// The menu of a right click on a row of the tree of the scene.
#[cfg(target_os = "macos")]
mod scene_menu;
#[cfg(target_os = "macos")]
mod selftest;
#[cfg(target_os = "macos")]
mod session;
#[cfg(target_os = "macos")]
mod shell;
#[cfg(target_os = "macos")]
mod snapshot;
#[cfg(target_os = "macos")]
mod space;
// What a control opens over the content, in a window of its own.
#[cfg(target_os = "macos")]
mod surfaces;
#[cfg(target_os = "macos")]
mod swarm;
#[cfg(target_os = "macos")]
mod sysmenu;
// The three buttons of the system of the main window, on the line of the header.
#[cfg(target_os = "macos")]
mod system_buttons;
#[cfg(target_os = "macos")]
mod text;
#[cfg(target_os = "macos")]
mod theme;
#[cfg(target_os = "macos")]
mod ui;
// The bars of tools over the view.
#[cfg(target_os = "macos")]
mod view_tools;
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

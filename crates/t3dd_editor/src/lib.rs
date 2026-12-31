//! The editor of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md): a real window laid out as the editor of the
//! style, its panels, its windows of the system, its settings, its commands and its session, and a
//! view of a scene of the engine's ECS in 3D, composed on the processor until the engine renders
//! one (§3.10) and presented through the engine's bridge to Metal (`t3dd_metal_bridge`). Its
//! controls are those of `t3dd_controls`, each written once (DEC-265); its actions are commands of
//! the engine's registry (`t3dd_command`). The program `t3dd-editor` runs it.
//!
//! It runs on macOS alone while its presentation goes through the bridge to Metal (§3.16):
//! elsewhere [`run_windowed`] says that it has no display yet, and stops.

// A line for the person goes by `t3dd_base::say!` and `say_error!`, which no closed stream stops.
#![cfg_attr(not(test), deny(clippy::print_stdout, clippy::print_stderr))]

// The threads that answer the loop once.
#[cfg(target_os = "macos")]
mod answering;
#[cfg(target_os = "macos")]
mod app;
#[cfg(target_os = "macos")]
mod args;
// What the engine refused, and when it is asked again.
#[cfg(target_os = "macos")]
mod ask_again;
// What the editor asks the system to show: its alerts, its boxes to open.
#[cfg(target_os = "macos")]
mod asks;
// The view in space drawn on several cores, a band of its rows to each.
#[cfg(target_os = "macos")]
mod bands;
#[cfg(target_os = "macos")]
mod bundle;
// The icon of a panel held on its rail: a click, carried, landed, or sent back.
#[cfg(target_os = "macos")]
mod carry;
// What a close held back by the scene does: the questions asked first, the savings waited for.
#[cfg(target_os = "macos")]
mod closing;
// The clipboard of the system, given to every field of text.
#[cfg(target_os = "macos")]
mod clipboard;
// The calibrator of the test scenes: the submenu Tools › Debug, its tab, its panes.
#[cfg(target_os = "macos")]
mod calibrator;
// The program of a test image of the calibrator, launched beside the editor.
#[cfg(target_os = "macos")]
mod child;
#[cfg(target_os = "macos")]
mod command;
#[cfg(target_os = "macos")]
mod config;
// The texts of the windows of their own of the panels on a screen of another density.
#[cfg(target_os = "macos")]
mod densities;
#[cfg(target_os = "macos")]
mod editor;
// The windows of the system the editor holds, and what a turn of its loop lends it.
#[cfg(target_os = "macos")]
mod desk;
// The debugging of the engine: what it measures, shown by a pill and a panel.
#[cfg(target_os = "macos")]
mod debug;
// The documents of the centre: their tabs, the editor of each, the welcome.
#[cfg(target_os = "macos")]
mod documents;
// The windows of the editor: the modules, a new document, the licences.
#[cfg(target_os = "macos")]
mod editor_windows;
// The host of the engine the editor opens, on its thread, and the window's link to it.
#[cfg(target_os = "macos")]
mod engine_host;
// The entry point of that host: a terminal, MCP and UTCP reach the commands of the editor by it.
#[cfg(target_os = "macos")]
mod link;
// The engine's settings the window of settings reads and writes.
#[cfg(target_os = "macos")]
mod engine_settings;
// Where a value of the window of settings is kept: its level, the target chosen, the gesture.
#[cfg(target_os = "macos")]
mod settings_target;
// Where the value of a line of the window of settings comes from, and what holds it.
#[cfg(target_os = "macos")]
mod settings_origin;
// The stream of errors and the standard output, each written by a thread of its own.
#[cfg(target_os = "macos")]
mod lines_out;
// The journal of the events, written when `--events-log` asks it.
#[cfg(target_os = "macos")]
mod events_log;
// The guard: no control drawn by hand outside the components.
#[cfg(all(test, target_os = "macos"))]
mod guard;
// The main window presented by the engine, on the device its render draws on.
#[cfg(target_os = "macos")]
mod display;
// Who has the hand: where the keys that are no field's go.
#[cfg(target_os = "macos")]
mod hand;
// The thread of presentation of a window, and the hand-off of its images to it.
#[cfg(target_os = "macos")]
mod handoff;
#[cfg(target_os = "macos")]
mod history;
#[cfg(target_os = "macos")]
mod input;
// The files of the person's preferences, written off the images and at the close.
#[cfg(target_os = "macos")]
mod kept_files;
#[cfg(target_os = "macos")]
mod labels;
#[cfg(target_os = "macos")]
mod layout;
// Whether the images of the main window follow one another, or come after a rest.
#[cfg(target_os = "macos")]
mod movement;
// How the mouse and the keys drive the camera of the view.
#[cfg(target_os = "macos")]
mod navigation;
// The profiles of the navigation: what each press does, as data.
#[cfg(target_os = "macos")]
mod navigation_profile;
// The few numbers the geometry and the clocks write, each named once.
#[cfg(target_os = "macos")]
mod numbers;
// What the first image needs, made at the opening on a thread of its own.
#[cfg(target_os = "macos")]
mod opening;
// The header of the main window, with the buttons of the system on its line.
#[cfg(target_os = "macos")]
mod own_header;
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
// The pointer over a window, and where a press let go is given.
#[cfg(target_os = "macos")]
mod pointer;
#[cfg(target_os = "macos")]
mod presenter;
#[cfg(target_os = "macos")]
mod project_change;
#[cfg(target_os = "macos")]
mod project_strip;
// The other programs the editor starts for the projects.
#[cfg(target_os = "macos")]
mod outside;
// The readout of the engine: the power left, in the header and the status bar.
#[cfg(target_os = "macos")]
mod readout;
// The rescue copies of the scenes, written as the display fails, offered at the next launch.
#[cfg(target_os = "macos")]
mod rescue;
#[cfg(target_os = "macos")]
mod sample_data;
// The file of a scene, read and written off the images.
#[cfg(target_os = "macos")]
mod scene_file;
// The menu of a right click on a row of the tree of the scene.
#[cfg(target_os = "macos")]
mod scene_menu;
// The thread of the files of the scenes, as the window follows it.
#[cfg(target_os = "macos")]
mod scene_thread;
// The self-test (`--self-test`): only in a build that turns on the feature `self-test`, never in
// the editor shipped.
#[cfg(all(target_os = "macos", feature = "self-test"))]
mod selftest;
// What is chosen in the scene.
#[cfg(target_os = "macos")]
mod selection;
// How an entity stands, and what the tools make of it.
#[cfg(target_os = "macos")]
mod pose;
#[cfg(target_os = "macos")]
mod session;
// The settings of the editor itself, `editor.*`.
#[cfg(target_os = "macos")]
mod settings;
#[cfg(target_os = "macos")]
mod shell;
#[cfg(target_os = "macos")]
mod space;
// What a control opens over the content, in a window of its own.
#[cfg(target_os = "macos")]
mod surfaces;
#[cfg(target_os = "macos")]
mod swarm;
#[cfg(target_os = "macos")]
mod sysmenu;
#[cfg(target_os = "macos")]
mod tabs;
// What the tests of the editor share.
#[cfg(all(test, target_os = "macos"))]
mod test_kit;
#[cfg(target_os = "macos")]
mod theme;
// The wait of the threads of presentation for the token of the queue they share.
#[cfg(target_os = "macos")]
mod token_wait;
#[cfg(target_os = "macos")]
mod ui;
// The values of the settings no plain field writes: lists, rates, colors, absent values.
#[cfg(target_os = "macos")]
mod value_shape;
// What a window shows, as a command reads it.
#[cfg(target_os = "macos")]
mod window_said;
// The view in space drawn by the render of the engine, and the scene it reads.
#[cfg(target_os = "macos")]
mod view;
// The bars of tools over the view.
#[cfg(target_os = "macos")]
mod view_tools;
// The world the view shows replaced by another, whole or not at all.
#[cfg(target_os = "macos")]
mod world_swap;

#[cfg(target_os = "macos")]
use std::ffi::OsString;
use std::process::ExitCode;

/// What the editor is opened with: the arguments of its command line, read with the settings of
/// the editor (`editor.*`), of which the command line is one source (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/011-editeur-surface-de-commande.md §9).
#[derive(Debug, Clone, Default)]
pub struct EditorOptions {
    /// The arguments, the name of the program left out. Kept only where a window reads them.
    #[cfg(target_os = "macos")]
    arguments: Vec<OsString>,
}

impl EditorOptions {
    /// The options of the command line the program was started with.
    pub fn from_command_line() -> EditorOptions {
        EditorOptions {
            #[cfg(target_os = "macos")]
            arguments: std::env::args_os().skip(1).collect(),
        }
    }
}

/// Opens the editor in its window and runs its loop until it closes; what it ends with.
#[cfg(target_os = "macos")]
pub fn run_windowed(options: EditorOptions) -> ExitCode {
    app::run(options.arguments)
}

/// Elsewhere than on macOS the editor has no display yet (its presentation goes through the bridge
/// to Metal, docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.16): it says so, and stops.
#[cfg(not(target_os = "macos"))]
pub fn run_windowed(_options: EditorOptions) -> ExitCode {
    t3dd_base::say_error!(
        "t3dd-editor: no display yet on this system: the editor presents its images through the \
         bridge to Metal, on macOS alone, until the presentation of the engine serves it here"
    );
    ExitCode::FAILURE
}

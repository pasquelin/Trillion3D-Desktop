//! A box of files shown by the program `zenity`, for a desktop without a portal.

use std::ffi::OsString;
use std::io::Read as _;
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
use t3dd_platform::WindowKeepAlive;

use super::{Closing, Ended, shown_filter, whole_path};
use crate::codes;
use crate::file_dialog::{FileDialogKind, FileDialogRequest};

/// Fixed (format): the name of the program, found as every program of the person. Not a setting: a
/// command that wrote it would run any program.
const PROGRAM: &str = "zenity";

/// Fixed (format): the variables by which the program is told what to end with as the person closes the
/// box.
const CLOSED_ENDS_WITH: [&str; 2] = ["ZENITY_CANCEL", "ZENITY_ESC"];
/// Fixed (format): what it is told: its own number is that of its failures too.
const CLOSED: i32 = 10;

/// Fixed (format): what cuts two paths: no whole path has it.
const BETWEEN: &str = "//";

/// Whether the program is here, as [`started`] finds it.
pub(super) fn is_here() -> bool {
    /// Fixed (format): the marks of a file that may be run.
    const RUNS: u32 = 0o111;
    // Without the list of the folders, the system has its own.
    std::env::var_os("PATH").is_none_or(|folders| {
        std::env::split_paths(&folders).any(|folder| {
            let found = std::fs::metadata(folder.join(PROGRAM));
            found.is_ok_and(|file| file.is_file() && file.permissions().mode() & RUNS != 0)
        })
    })
}

/// Starts the program that shows `dialog` over the window `hold`; none where it is not here.
pub(super) fn started(dialog: &FileDialogRequest, hold: &WindowKeepAlive) -> Option<Child> {
    Command::new(PROGRAM)
        .args(arguments(dialog, x11_window(hold)))
        .envs(CLOSED_ENDS_WITH.map(|name| (name, CLOSED.to_string())))
        // A group of its own, ended whole.
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

/// Waits for the end of `program`, whose box lets choose `many` files; none once the box is closed.
pub(super) fn ended(mut program: Child, many: bool, closing: &Closing) -> Option<Ended> {
    let written = program.stdout.take();
    closing.holds(program);
    let mut said = Vec::new();
    // Until the program ends, by the person or by the main thread.
    let read = written.map(|mut written| written.read_to_end(&mut said));
    let ended = closing.gives_back().map(|mut program| program.wait());
    if closing.closed() {
        return None;
    }
    let code = match (read, ended) {
        (Some(Ok(_)), Some(Ok(status))) => status.code(),
        _ => None,
    };
    Some(match code {
        Some(0) => paths_in(&said, many).map_or(FAILED, Ended::Chosen),
        Some(CLOSED) => Ended::GivenUp,
        _ => FAILED,
    })
}

/// The end of a box whose program failed.
const FAILED: Ended = Ended::Lost(codes::FILE_DIALOG_ZENITY_FAILED);

/// The number of the window `hold` under X11; none under Wayland, where the program takes no window.
fn x11_window(hold: &WindowKeepAlive) -> Option<u64> {
    match hold.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(xlib) => Some(xlib.window),
        RawWindowHandle::Xcb(xcb) => Some(u64::from(xcb.window.get())),
        _ => None,
    }
}

/// What the program is asked for `dialog`, over the window `window` of X11.
pub(super) fn arguments(dialog: &FileDialogRequest, window: Option<u64>) -> Vec<OsString> {
    let mut asked: Vec<OsString> = vec!["--file-selection".into()];
    if let Some(window) = window {
        // A newer program ignores the window, and says so to nobody.
        asked.extend(["--modal".into(), format!("--attach={window}").into()]);
    }
    if !dialog.title.is_empty() {
        asked.push(format!("--title={}", dialog.title).into());
    }
    match dialog.kind {
        FileDialogKind::Open if dialog.many => {
            asked.extend(["--multiple".into(), format!("--separator={BETWEEN}").into()]);
        }
        FileDialogKind::Open => {}
        // The older program takes the name of a file that exists without a word; the newer one asks.
        FileDialogKind::Save => {
            asked.extend(["--save".into(), "--confirm-overwrite".into()]);
        }
        FileDialogKind::Folder => asked.push("--directory".into()),
    }
    if dialog.start_dir.is_some() || !dialog.name.is_empty() {
        let mut first = OsString::from("--filename=");
        if let Some(folder) = &dialog.start_dir {
            // The end that says a folder, whether it was given or not.
            first.push(folder.join(""));
        }
        first.push(&dialog.name);
        asked.push(first);
    }
    for filter in &dialog.filters {
        let (name, patterns) = shown_filter(filter);
        // The name ends where the program reads the patterns.
        let name = name.replace('|', " ");
        asked.push(format!("--file-filter={name} | {}", patterns.join(" ")).into());
    }
    asked
}

/// The paths the program wrote, `many` or one; none for what is no whole path.
pub(super) fn paths_in(said: &[u8], many: bool) -> Option<Vec<PathBuf>> {
    let mut rest = said.strip_suffix(b"\n").unwrap_or(said);
    let mut paths = Vec::new();
    while many
        && let Some(at) = rest
            .windows(BETWEEN.len())
            .position(|part| part == BETWEEN.as_bytes())
    {
        paths.push(&rest[..at]);
        rest = &rest[at + BETWEEN.len()..];
    }
    paths.push(rest);
    paths
        .into_iter()
        .map(|path| whole_path(path.to_vec()))
        .collect()
}

//! The other programs the editor starts for the projects: the one that shows the files of the system,
//! and a second editor, for a project in a window of its own. The editor never waits for them, and
//! none of them ends with it.

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};

/// Fixed (format): the program that shows a folder in the files of the system.
#[cfg(target_os = "macos")]
const FILES_PROGRAM: &str = "/usr/bin/open";
/// Fixed (format): see the one of the first system.
#[cfg(target_os = "windows")]
const FILES_PROGRAM: &str = "explorer";
/// Fixed (format): see the one of the first system.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const FILES_PROGRAM: &str = "xdg-open";

/// Fixed (format): the name of the thread that waits for a program to end.
const WAITER: &str = "t3dd-outside";

/// Shows `folder` in the files of the system.
pub(crate) fn show_folder(folder: &Path) {
    start(OsStr::new(FILES_PROGRAM), &[folder.as_os_str()]);
}

/// Opens the project of `folder` in another editor, of the same program.
pub(crate) fn open_editor(folder: &Path) {
    match std::env::current_exe() {
        Ok(program) => start(
            program.as_os_str(),
            &[OsStr::new("--project"), folder.as_os_str()],
        ),
        Err(error) => t3dd_base::say_error!("t3dd-editor: the program of the editor: {error}"),
    }
}

/// Starts `program` with `arguments`, on a thread of its own that reaps it once it ends: a system
/// may be slow to start one. What does not start is said.
fn start(program: &OsStr, arguments: &[&OsStr]) {
    let mut command = Command::new(program);
    command
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let name = program.to_owned();
    let started = std::thread::Builder::new()
        .name(WAITER.to_owned())
        .spawn(move || {
            if let Err(error) = command.status() {
                t3dd_base::say_error!("t3dd-editor: {}: {error}", name.display());
            }
        });
    if let Err(error) = started {
        t3dd_base::say_error!("t3dd-editor: the thread of a program: {error}");
    }
}

//! The program of the host of the tests: the example of a game without a window, built for
//! development with its module `link` on. Shared by the tests of the crate, inside and outside.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The example, and the option that builds it for development, its module `link` on.
const HOST: (&str, &str) = ("p1-simulation", "t3dd-development");
/// Fixed (test): the file, beside the programs of the tests, that one test at a time holds while it
/// builds the host.
const LOCK_FILE: &str = "t3dd-cli-host-program.lock";

/// The program of the host, built then copied in `folder`. Each test runs in its own process and
/// builds it for itself. Under macOS, Cargo writes the program again at each build, even with nothing
/// to build: it takes the old one away first. A test that launches the program of Cargo while another
/// one builds then finds no file. So one test at a time builds, and launches a copy nobody else
/// touches.
///
/// # Errors
///
/// What the build says, or the file that cannot be read or written.
pub fn host_program(folder: &Path) -> Result<PathBuf, String> {
    let said = |error: std::io::Error| error.to_string();
    let beside = std::env::current_exe().map_err(said)?;
    let lock = File::create(beside.with_file_name(LOCK_FILE)).map_err(said)?;
    // Held until `lock` is dropped, or its process ends.
    lock.lock().map_err(said)?;
    let built = build()?;
    let name = built
        .file_name()
        .ok_or("the program of the host has a name")?;
    let own = folder.join(name);
    std::fs::copy(&built, &own).map_err(said)?;
    Ok(own)
}

/// Builds the host: where Cargo puts its program.
fn build() -> Result<PathBuf, String> {
    let (package, feature) = HOST;
    let output = Command::new(env!("CARGO"))
        .args(["build", "--quiet", "--message-format=json", "-p", package])
        .args(["--features", feature])
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| message["target"]["name"] == package)
        .find_map(|message| message["executable"].as_str().map(PathBuf::from))
        .ok_or_else(|| "the host was built without a program".to_owned())
}

//! What the two benches of the editor share, written once: the editor built in release at the CPU
//! level of the machine, launched in the full screen of the system with its journal of the events,
//! and the facts of that journal read. `editeur-interface-locale` takes this file by its path
//! (`#[path]`), as a command of a bench includes a file of another.

use bench_runner::{
    Context, CpuLevel, PINNED_RELEASE, Stop, logged_cargo, machine_cpu, release_build_args_with,
    released_program,
};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The program the benches run and measure, as `ps` names it.
pub const EDITOR: &str = "t3dd-editor";

/// Fixed (format): the milliseconds of a second.
pub const MILLI: f64 = 1000.0;

/// The package of the editor in the engine's workspace.
const EDITOR_PACKAGE: &str = "t3dd_editor";

/// The editor built for a bench: its program, the level it was built at, the line that builds it
/// again from the root.
pub struct BuiltEditor {
    pub program: PathBuf,
    pub cpu: CpuLevel,
    pub replay: String,
}

/// Builds the editor in release, at the CPU level of the machine, with the pinned release profile,
/// into `build_folder` (relative to the root), the log of the build in the raw folder.
pub fn build_editor(context: &Context, build_folder: &str) -> Result<BuiltEditor, Stop> {
    let cpu = machine_cpu(&context.root).map_err(Stop::Failed)?;
    let mut args =
        release_build_args_with(build_folder, cpu.rustflags_config(), &PINNED_RELEASE, "");
    args.extend(["-p".to_owned(), EDITOR_PACKAGE.to_owned()]);
    let replay = bench_runner::cargo_line(args.clone());
    logged_cargo(
        &context.root,
        &args,
        &context.raw.join("build.log"),
        "the build of the editor",
    )?;
    Ok(BuiltEditor {
        program: released_program(&context.root.join(build_folder), EDITOR),
        cpu,
        replay,
    })
}

/// One launch of the editor: what it printed, and its journal.
pub struct Launch {
    pub stdout: String,
    pub journal: String,
}

/// Launches `editor` in the full screen of the system with `args`, its journal of the events
/// written to `journal` (under the raw folder); `watch` is given its process while it runs; then
/// waits for its end (it closes by itself: `--seconds` is among `args`). A launch that fails stops
/// the run, with what it said.
pub fn launch(
    editor: &BuiltEditor,
    args: &[String],
    journal: &Path,
    watch: &mut dyn FnMut(u32) -> Result<(), Stop>,
) -> Result<Launch, Stop> {
    let child = Command::new(&editor.program)
        .arg("--full-screen")
        .args(args)
        .arg("--events-log")
        .arg(journal)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| Stop::Failed(format!("{EDITOR}: {error}")))?;
    let watched = watch(child.id());
    let output = child
        .wait_with_output()
        .map_err(|error| Stop::Failed(format!("{EDITOR}: {error}")))?;
    watched?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.status.success() {
        return Err(Stop::Failed(format!(
            "{EDITOR} {} ended with {}: {}{}",
            args.join(" "),
            output.status,
            stdout,
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    let journal = std::fs::read_to_string(journal)
        .map_err(|error| Stop::Failed(format!("{}: {error}", journal.display())))?;
    Ok(Launch { stdout, journal })
}

/// The facts of a journal: each line's milliseconds since the opening, and its fact.
pub fn facts(journal: &str) -> impl Iterator<Item = (f64, &str)> {
    journal.lines().filter_map(|line| {
        let (ms, fact) = line.trim_start().split_once(' ')?;
        Some((ms.parse().ok()?, fact))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_fact_of_the_journal_is_read_with_its_time() {
        let journal =
            "      10.0 loop woken by an event\nnot a fact\n      12.5 main: image by asked\n";
        let read: Vec<(f64, &str)> = facts(journal).collect();
        assert_eq!(
            read,
            [
                (10.0, "loop woken by an event"),
                (12.5, "main: image by asked")
            ]
        );
    }
}

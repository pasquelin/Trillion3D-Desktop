//! What the two benches of the editor share, written once: the editor built in release at the CPU
//! level of the machine, launched in the full screen of the system with its journal of the events,
//! and the facts of that journal read. `editeur-interface-locale` takes this file by its path
//! (`#[path]`), as a command of a bench includes a file of another.

use bench_runner::{
    Context, CpuLevel, PINNED_RELEASE, Stop, logged_cargo, machine_cpu, release_build_args_with,
    released_program,
};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::JoinHandle;

/// The program the benches run and measure, as `ps` names it.
pub const EDITOR: &str = "t3dd-editor";

/// Fixed (format): the milliseconds of a second.
pub const MILLI: f64 = 1000.0;

/// What names the build of the editor in a message: its log, a step that reads it.
pub const THE_EDITOR_BUILD: &str = "the build of the editor";

/// What starts the fact of the journal of the editor that says an image was made.
pub const IMAGE_FACT: &str = "main: image by ";

/// The package of the editor in the engine's workspace.
const EDITOR_PACKAGE: &str = "t3dd_editor";

/// The folder the editor is built into, relative to the root: one per bench, named after the
/// package of the bench that takes this file.
const BUILD_FOLDER: &str = bench_runner::timed_build_folder!("editor");

/// The editor built for a bench: its program, the level it was built at, the line that builds it
/// again from the root.
pub struct BuiltEditor {
    pub program: PathBuf,
    pub cpu: CpuLevel,
    pub replay: String,
}

/// Builds the editor in release, at the CPU level of the machine, with the pinned release profile,
/// into [`BUILD_FOLDER`], the log of the build in the raw folder.
pub fn build_editor(context: &Context) -> Result<BuiltEditor, Stop> {
    let cpu = machine_cpu(&context.root).map_err(Stop::Failed)?;
    let mut args =
        release_build_args_with(BUILD_FOLDER, cpu.rustflags_config(), &PINNED_RELEASE, "");
    args.extend(["-p".to_owned(), EDITOR_PACKAGE.to_owned()]);
    let replay = bench_runner::cargo_line(args.clone());
    logged_cargo(
        &context.root,
        &args,
        &context.raw.join("build.log"),
        THE_EDITOR_BUILD,
    )?;
    Ok(BuiltEditor {
        program: released_program(&context.root.join(BUILD_FOLDER), EDITOR),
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
    let mut child = Command::new(&editor.program)
        .arg("--full-screen")
        .args(args)
        .arg("--events-log")
        .arg(journal)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| Stop::Failed(format!("{EDITOR}: {error}")))?;
    // Its outputs read while it runs, on threads of their own: a pipe full never holds it.
    let stdout = child.stdout.take().map(read_aside);
    let stderr = child.stderr.take().map(read_aside);
    let watched = watch(child.id());
    let status = child
        .wait()
        .map_err(|error| Stop::Failed(format!("{EDITOR}: {error}")))?;
    let stdout = stdout.map(joined).unwrap_or_default();
    let stderr = stderr.map(joined).unwrap_or_default();
    // Its end first: what failed in it is the cause, whatever the watch saw after.
    if !status.success() {
        return Err(Stop::Failed(format!(
            "{EDITOR} {} ended with {status}: {stdout}{stderr}",
            args.join(" "),
        )));
    }
    watched?;
    let journal = std::fs::read_to_string(journal)
        .map_err(|error| Stop::Failed(format!("{}: {error}", journal.display())))?;
    Ok(Launch { stdout, journal })
}

/// What `pipe` gives until its end, read on a thread of its own.
fn read_aside(mut pipe: impl Read + Send + 'static) -> JoinHandle<String> {
    std::thread::spawn(move || {
        let mut text = String::new();
        // What could not be read is lost with its error; what was read is kept.
        let _ = pipe.read_to_string(&mut text);
        text
    })
}

/// What a thread of [`read_aside`] read; empty if it panicked.
fn joined(reader: JoinHandle<String>) -> String {
    reader.join().unwrap_or_default()
}

/// What the journal says it lost: lines of the journal itself, rows of the menu, times of the
/// screen past the room kept or lost by the surface; none when it lost nothing. A figure read from
/// a journal that lost some would be read from part of what happened.
pub fn losses(journal: &str) -> Option<String> {
    let lost: Vec<&str> = facts(journal)
        .map(|(_, fact)| fact)
        .filter(|fact| {
            fact.starts_with("journal: ")
                || (fact.starts_with("screen: ")
                    && fact.contains(" times kept, ")
                    && !fact.ends_with(" 0 lost past the room kept, 0 lost by the surface"))
        })
        .collect();
    (!lost.is_empty()).then(|| lost.join("; "))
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
        assert_eq!(losses(journal), None);
        let kept =
            "      40.0 screen: 9 times kept, 0 lost past the room kept, 0 lost by the surface\n";
        assert_eq!(losses(kept), None);
        let lost = "      40.0 journal: 3 lines lost, the disk behind\n";
        assert!(losses(lost).is_some_and(|said| said.contains("3 lines lost")));
        let times = kept.replace("0 lost by the surface", "2 lost by the surface");
        assert!(losses(&times).is_some(), "times lost by the surface");
        assert_eq!(
            read,
            [
                (10.0, "loop woken by an event"),
                (12.5, "main: image by asked")
            ]
        );
    }
}

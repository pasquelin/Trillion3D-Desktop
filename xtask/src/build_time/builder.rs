//! Running the builds of a measure, and telling afterwards what each one rebuilt.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use super::Options;
use super::layout::{Layout, text_of};
use crate::error::{Error, Result};
use crate::json::{self, Value};
use crate::process;

/// Cargo configuration key of the directory of intermediate build files.
const BUILD_DIRECTORY_KEY: &str = "build.build-dir";

/// What asks Cargo to print, as JSON, what a build produced, and to leave the messages
/// of the compiler on the error stream, where the log keeps them readable.
const MESSAGE_FORMAT: &str = "--message-format=json-render-diagnostics";

/// The message Cargo prints for each unit it produced.
const ARTIFACT_MESSAGE: &str = "compiler-artifact";

/// Kind of Cargo target of a build script.
const BUILD_SCRIPT_KIND: &str = "custom-build";

/// Where the messages of a build come from, for error messages.
const MESSAGES_ORIGIN: &str = "the messages printed by `cargo build`";

/// Runs the builds of a measure.
pub(super) struct Builder<'a> {
    /// The workspace root: the directory every build runs from.
    pub(super) root: &'a Path,
    /// Where the measure works.
    pub(super) layout: &'a Layout,
    /// What the measure is asked to do.
    pub(super) options: &'a Options,
}

impl Builder<'_> {
    /// A Cargo command on the copy, run from the workspace root and reading nothing:
    /// `leading` (the subcommand and its first options), then the manifest of the copy.
    fn cargo(&self, leading: &[&str]) -> Command {
        let mut command = process::cargo();
        command
            .args(leading)
            .arg("--manifest-path")
            .arg(&self.layout.manifest)
            .current_dir(self.root)
            .stdin(Stdio::null());
        command
    }

    /// The measured command: the build of the copy, with the profile of the measure, its
    /// own target directory, and the directory of intermediate files pinned to it.
    fn command(&self) -> Result<Command> {
        let target = text_of(&self.layout.target)?;
        let mut command = self.cargo(&["build", "--profile", &self.options.profile]);
        command
            .args(["--target-dir", target])
            .args([
                "--config",
                &format!("{BUILD_DIRECTORY_KEY}={}", json::quote(target)),
            ])
            .args(&self.options.cargo_arguments);
        Ok(command)
    }

    /// The measured command as one types it, with `cargo` for the program: the tool runs
    /// the Cargo that started it, whose place on the machine is not part of a result.
    pub(super) fn command_line(&self) -> Result<String> {
        let command = self.command()?;
        Ok(process::command_line(
            process::CARGO_PROGRAM.as_ref(),
            command.get_args(),
        ))
    }

    fn log(&self, step: &str, extension: &str) -> Result<(PathBuf, File)> {
        let path = self
            .root
            .join(&self.layout.logs)
            .join(format!("{step}.{extension}"));
        let file = File::create(&path).map_err(Error::io("create", &path))?;
        Ok((path, file))
    }

    /// Runs `command` to its end, its error stream sent to the log of `step`, and returns
    /// how long it ran.
    ///
    /// The clock is read right before the command starts and right after it ends. The
    /// tool sleeps in between: it reads nothing from the command while it runs.
    fn run(&self, step: &str, mut command: Command) -> Result<Duration> {
        let (log_path, log) = self.log(step, "log")?;
        command.stderr(Stdio::from(log));
        let start = Instant::now();
        let status = command.status();
        let elapsed = start.elapsed();
        let status = status.map_err(|source| Error::Spawn {
            program: process::program_of(&command),
            source,
        })?;
        if !status.success() {
            return Err(Error::CommandFailed {
                command: process::describe(&command),
                code: status.code(),
                // The log explains the failure; when it cannot be read, the status does.
                stderr: fs::read_to_string(&log_path).unwrap_or_default(),
            });
        }
        Ok(elapsed)
    }

    /// Runs the measured command and returns how long it took.
    pub(super) fn timed_build(&self, step: &str) -> Result<Duration> {
        let mut command = self.command()?;
        command.stdout(Stdio::null());
        self.run(step, command)
    }

    /// Builds without timing, asking Cargo what it produced: the units of the build,
    /// each with its files.
    pub(super) fn priming_build(&self, step: &str) -> Result<Vec<Unit>> {
        let (messages_path, messages) = self.log(step, "json")?;
        let mut command = self.command()?;
        command.arg(MESSAGE_FORMAT).stdout(Stdio::from(messages));
        self.run(step, command)?;
        let text = fs::read_to_string(&messages_path).map_err(Error::io("read", &messages_path))?;
        units_of(&text)
    }

    /// Downloads what the workspace depends on, so that no trial waits for the network.
    pub(super) fn fetch(&self, step: &str) -> Result<()> {
        let mut command = self.cargo(&["fetch"]);
        command.stdout(Stdio::null());
        self.run(step, command).map(|_| ())
    }

    /// Empties the target directory of the measure.
    pub(super) fn empty_target(&self) -> Result<()> {
        let target = self.root.join(&self.layout.target);
        match fs::remove_dir_all(&target) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                Err(Error::io("delete", &target)(error))
            }
            _ => Ok(()),
        }
    }
}

/// One thing a build compiles: a library, a binary, a build script.
#[derive(Debug)]
pub(super) struct Unit {
    /// What names it in a result.
    pub(super) label: String,
    /// The manifest of its package.
    pub(super) manifest: PathBuf,
    /// Whether it is a build script.
    pub(super) build_script: bool,
    /// The files the build produces for it.
    files: Vec<PathBuf>,
}

/// Reads the units of a build from the messages Cargo printed, one JSON document a line.
fn units_of(messages: &str) -> Result<Vec<Unit>> {
    let shape = |expected: &str| Error::UnexpectedShape {
        origin: MESSAGES_ORIGIN.to_owned(),
        expected: expected.to_owned(),
    };
    let mut units = Vec::new();
    for line in messages.lines().filter(|line| !line.trim().is_empty()) {
        let message = json::parse(line).map_err(|source| Error::Json {
            origin: MESSAGES_ORIGIN.to_owned(),
            source,
        })?;
        if message.get("reason").and_then(Value::as_str) != Some(ARTIFACT_MESSAGE) {
            continue;
        }
        let manifest = message
            .get("manifest_path")
            .and_then(Value::as_str)
            .map(PathBuf::from)
            .ok_or_else(|| shape("string `manifest_path`"))?;
        let target = message
            .get("target")
            .ok_or_else(|| shape("object `target`"))?;
        let name = target
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| shape("string `name`"))?;
        let build_script = target
            .get("kind")
            .and_then(Value::as_array)
            .ok_or_else(|| shape("array `kind`"))?
            .iter()
            .any(|kind| kind.as_str() == Some(BUILD_SCRIPT_KIND));
        let files = message
            .get("filenames")
            .and_then(Value::as_array)
            .ok_or_else(|| shape("array `filenames`"))?
            .iter()
            .map(|file| file.as_str().map(PathBuf::from))
            .collect::<Option<Vec<PathBuf>>>()
            .ok_or_else(|| shape("string in `filenames`"))?;
        // Every build script is named alike: the directory of its package tells them apart.
        let label = if build_script {
            let package = manifest
                .parent()
                .and_then(Path::file_name)
                .unwrap_or_default();
            format!("{} (build script)", package.to_string_lossy())
        } else {
            name.to_owned()
        };
        units.push(Unit {
            label,
            manifest,
            build_script,
            files,
        });
    }
    Ok(units)
}

/// What tells one version of a file from the next: when it was written, and its size.
/// `None` for a file that does not exist.
type Stamp = Option<(SystemTime, u64)>;

/// Watches the files of the units of a build, to tell what each later build rewrote.
///
/// A build that finds a unit up to date leaves its files alone; a build that compiles it
/// writes them again. Reading this from the files, after the build, costs the build
/// nothing.
pub(super) struct Watch<'a> {
    units: &'a [Unit],
    /// The stamp of every file of every unit, at the last look.
    stamps: Vec<Vec<Stamp>>,
}

impl<'a> Watch<'a> {
    /// Starts watching: looks at the files as they are now.
    pub(super) fn start(units: &'a [Unit]) -> Self {
        Self {
            units,
            stamps: Self::look(units),
        }
    }

    fn look(units: &[Unit]) -> Vec<Vec<Stamp>> {
        let stamp = |file: &PathBuf| {
            let metadata = fs::metadata(file).ok()?;
            Some((metadata.modified().ok()?, metadata.len()))
        };
        units
            .iter()
            .map(|unit| unit.files.iter().map(stamp).collect())
            .collect()
    }

    /// Looks again, and returns the indices of the units rewritten since the last look.
    pub(super) fn rebuilt_since_last_look(&mut self) -> BTreeSet<usize> {
        let stamps = Self::look(self.units);
        let rebuilt = self
            .stamps
            .iter()
            .zip(&stamps)
            .enumerate()
            .filter(|(_, (before, after))| before != after)
            .map(|(index, _)| index)
            .collect();
        self.stamps = stamps;
        rebuilt
    }

    /// The labels of the units at `indices`, sorted.
    pub(super) fn labels(&self, indices: &BTreeSet<usize>) -> Vec<String> {
        let mut labels: Vec<String> = indices
            .iter()
            .filter_map(|&index| self.units.get(index))
            .map(|unit| unit.label.clone())
            .collect();
        labels.sort_unstable();
        labels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TemporaryDirectory;

    const MESSAGES: &str = concat!(
        r#"{"reason":"compiler-artifact","manifest_path":"/w/crates/alpha/Cargo.toml","#,
        r#""target":{"kind":["lib"],"name":"alpha"},"filenames":["/t/libalpha.rlib","/t/libalpha.rmeta"],"fresh":false}"#,
        "\n\n",
        r#"{"reason":"build-script-executed","package_id":"native 0.1.0"}"#,
        "\n",
        r#"{"reason":"compiler-artifact","manifest_path":"/registry/native-0.1.0/Cargo.toml","#,
        r#""target":{"kind":["custom-build"],"name":"build-script-build"},"filenames":["/t/build/native/build-script-build"],"fresh":true}"#,
        "\n",
        r#"{"reason":"build-finished","success":true}"#,
        "\n",
    );

    #[test]
    fn reads_the_units_of_a_build() -> Result<()> {
        let units = units_of(MESSAGES)?;
        let [alpha, native] = units.as_slice() else {
            panic!("expected two units, got {units:?}");
        };
        assert_eq!(alpha.label, "alpha");
        assert_eq!(alpha.manifest, Path::new("/w/crates/alpha/Cargo.toml"));
        assert!(!alpha.build_script);
        assert_eq!(
            alpha.files,
            [
                Path::new("/t/libalpha.rlib"),
                Path::new("/t/libalpha.rmeta")
            ]
        );
        assert_eq!(native.label, "native-0.1.0 (build script)");
        assert!(native.build_script);
        Ok(())
    }

    #[test]
    fn refuses_messages_with_another_shape() {
        assert!(matches!(units_of("not json"), Err(Error::Json { .. })));
        for message in [
            r#"{"reason":"compiler-artifact"}"#,
            r#"{"reason":"compiler-artifact","manifest_path":"/m","target":{"kind":["lib"]},"filenames":[]}"#,
            r#"{"reason":"compiler-artifact","manifest_path":"/m","target":{"kind":["lib"],"name":"a"},"filenames":[1]}"#,
        ] {
            assert!(
                matches!(units_of(message), Err(Error::UnexpectedShape { .. })),
                "{message}"
            );
        }
    }

    #[test]
    fn tells_which_units_were_rewritten() -> Result<()> {
        let directory = TemporaryDirectory::create("watch")?;
        directory.write("first.rlib", "one")?;
        directory.write("second.rlib", "one")?;
        let unit = |label: &str, files: &[&str]| Unit {
            label: label.to_owned(),
            manifest: PathBuf::new(),
            build_script: false,
            files: files
                .iter()
                .map(|file| directory.path().join(file))
                .collect(),
        };
        let units = [
            unit("second", &["second.rlib"]),
            unit("first", &["first.rlib", "first.rmeta"]),
        ];
        let mut watch = Watch::start(&units);
        assert!(watch.rebuilt_since_last_look().is_empty());

        // A file written again, with another size: its unit was rebuilt.
        directory.write("second.rlib", "one more")?;
        let rebuilt = watch.rebuilt_since_last_look();
        assert_eq!(watch.labels(&rebuilt), ["second"]);
        assert!(watch.rebuilt_since_last_look().is_empty());

        // A file that appears counts too; labels come out sorted.
        directory.write("first.rmeta", "new")?;
        directory.write("second.rlib", "again, longer")?;
        let rebuilt = watch.rebuilt_since_last_look();
        assert_eq!(watch.labels(&rebuilt), ["first", "second"]);
        Ok(())
    }
}

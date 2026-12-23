//! The program of the tests is the test binary itself, launched again with arguments that choose
//! its role (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, point 16): write lines, launch a grandchild, wait
//! for a file, freeze. No interpreter nor program of the system is supposed: the same everywhere.
//!
//! The transport launches `<this binary> <lead…> catalog`, or `<lead…> call dev.trial.run --args
//! <json>`. The lead runs one test only, `provider_role`, and puts every word after `--`, which
//! the test harness takes as filters that name no test: the role reads them after
//! [`ROLE_MARK`]. Its output replaces what the harness wrote on the standard output before it, and
//! it ends the process itself, so that the file of the call holds its output alone.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use t3dd_command::grammar::{ARGS_OPTION, CALL_ENTRY, CATALOG_ENTRY};
use t3dd_command::{API_LEVEL, CATALOG_FORMAT, RESULT_FORMAT};

use super::TEST_WAIT_LIMIT;

/// Fixed (test): the word after which the words of a role come.
const ROLE_MARK: &str = "t3dd-transport-role";

/// Fixed (test): the path of the test that plays a role, as the harness names it.
const ROLE_TEST: &str = "tests::roles::provider_role";

/// Fixed (test): the one command of the provider of the tests.
pub(crate) const TRIAL_COMMAND: &str = "dev.trial.run";

/// Fixed (test): the pause of a role that waits for a file the test writes.
const FILE_LOOK: Duration = Duration::from_millis(5);

/// Fixed (test): the code a role ends with when its words are not understood.
const NOT_UNDERSTOOD: i32 = 64;

/// Fixed (test): the code of a provider that does not build.
pub(crate) const NOT_BUILT: i32 = 101;

/// Fixed (test): the code of the role `exit7`.
pub(crate) const SEVEN: i32 = 7;

/// Fixed (test): the length of the line of the role `crlf_line` without its end, the longest event
/// line its test sets.
pub(crate) const CRLF_LINE_BYTES: usize = 256;

/// Fixed (test): the bytes the role `flood_err` writes on its error stream, past the capacity of a
/// pipe on every system.
const FLOOD_ERR_BYTES: usize = 1 << 20;

/// Fixed (test): the event lines the role `measure` writes once the test opened its window.
pub(crate) const MEASURED_LINES: u64 = 64;

/// Fixed (test): the variable the role `env` writes in `<name>.env`, given to the child of a
/// one-shot launch alone.
pub(crate) const TRIAL_VARIABLE: &str = "T3DD_TRIAL_RUN_VARIABLE";

/// The catalogue of the provider of the tests: `dev.trial.run`, a command that writes.
const CATALOGUE_COMMANDS: &str = r#"[{"name":"dev.trial.run","title":"dev.trial.run","summary":"dev.trial.run plays a role of the tests","effect":"persist","phase":"background","scope":"global","module":null,"undo":"none","idempotent":false,"connection_state":false,"admin":false,"alloc_free":false,"play":"none","requires":[],"errors":[],"examples":[{"args":{"role":"envelope","dir":"00"},"result":null}],"since":1,"input_schema":{"type":"object","properties":{"role":{"type":"string","description":"the role"},"dir":{"type":"string","description":"the folder of the trial"},"name":{"type":"string","description":"the name of the process"}}},"result_schema":{"type":"object"},"hints":{"readOnlyHint":false}}]"#;

/// The words before the entry, for the variant `variant` of the provider of the tests.
pub(crate) fn lead(variant: &str) -> Vec<OsString> {
    [
        ROLE_TEST,
        "--exact",
        "--nocapture",
        "--test-threads=1",
        "-q",
        "--",
        ROLE_MARK,
        variant,
    ]
    .into_iter()
    .map(OsString::from)
    .collect()
}

/// The arguments of a call of `role`, in the folder `dir`, the process named `name`.
pub(crate) fn args_of(role: &str, dir: &Path, name: &str) -> String {
    format!(
        r#"{{"role":"{role}","dir":"{}","name":"{name}"}}"#,
        hex(dir.to_string_lossy().as_bytes())
    )
}

/// Plays a role, when the binary was launched for one: never returns then. Run as a test
/// otherwise, it does nothing.
#[test]
fn provider_role() {
    let words: Vec<String> = std::env::args().collect();
    let Some(at) = words.iter().position(|word| word == ROLE_MARK) else {
        return;
    };
    let code = play(words.get(at + 1..).unwrap_or_default());
    std::process::exit(code);
}

/// Plays the role `words` say: the code the process ends with.
fn play(words: &[String]) -> i32 {
    let [variant, entry, rest @ ..] = words else {
        return NOT_UNDERSTOOD;
    };
    if entry == CATALOG_ENTRY {
        return written(&catalogue(variant)).map_or(NOT_UNDERSTOOD, |()| 0);
    }
    let (Some(json), true) = (
        rest.get(2),
        entry == CALL_ENTRY && rest.get(1).is_some_and(|option| option == ARGS_OPTION),
    ) else {
        return NOT_UNDERSTOOD;
    };
    let (Some(role), Some(dir), Some(name)) = (
        field(json, "role"),
        field(json, "dir").and_then(unhex).map(PathBuf::from),
        field(json, "name"),
    ) else {
        return NOT_UNDERSTOOD;
    };
    let _ran = File::create(dir.join(format!("{name}.ran")));
    let played = match role {
        "envelope" => written(&envelope()),
        "exit7" => return SEVEN,
        "fail" => {
            say(b"error[E0425]: cannot find value `x` in this scope\n");
            // Nothing on its output: what the harness wrote there taken off.
            let _emptied = written(b"");
            return NOT_BUILT;
        }
        "lines" => {
            say(b"dev.trial.step_done step=1 steps=2\n");
            wait_for(&dir.join("go"));
            written(&envelope())
        }
        "noise" => {
            say(b"   Compiling trial v0.1.0 (/trial)\n");
            say(b"dev.trial.step_done step=1 steps=2\n");
            say(b"warning: unused variable: `x`\n");
            written(&envelope())
        }
        "not_text" => {
            say(b"dev.trial.step_done \xff\xfe step=1 steps=2\n");
            let _emptied = written(b"");
            return NOT_BUILT;
        }
        "long_line" => {
            let mut long = b"dev.trial.step_done step=1 steps=4 ".to_vec();
            long.resize(long.len() + 400, b'x');
            long.push(b'\n');
            say(&long);
            say(b"dev.trial.step_done step=2 steps=4\n");
            written(&envelope())
        }
        "crlf_line" => {
            // A line exactly as long as the longest event line of the test, ended by `\r\n`.
            let mut line = b"dev.trial.step_done step=1 steps=4 ".to_vec();
            line.resize(CRLF_LINE_BYTES, b'x');
            line.extend_from_slice(b"\r\n");
            say(&line);
            say(b"dev.trial.step_done step=2 steps=4\r\n");
            written(&envelope())
        }
        "flood_err" => {
            // More than any pipe holds: a pipe nobody reads blocks it.
            let line = b"   Compiling trial v0.1.0 (/trial): a line of the noise of a build\n";
            say(&line.repeat(FLOOD_ERR_BYTES / line.len()));
            written(&envelope())
        }
        "measure" => {
            say(b"dev.trial.step_done step=1 steps=2\n");
            wait_for_word(&dir.join("go"));
            for _ in 0..MEASURED_LINES {
                say(b"dev.trial.step_done step=1 steps=2\n");
            }
            wait_for(&dir.join("end"));
            written(&envelope())
        }
        "hang" => {
            launch_grandchild(&dir, "hold", "grandchild", false);
            hold(&dir, name)
        }
        "leave_grandchild" => {
            launch_grandchild(&dir, "hold", "grandchild", false);
            written(&envelope())
        }
        #[cfg(unix)]
        "escape" => {
            launch_grandchild(&dir, "hold", "escaped", true);
            say(b"dev.trial.step_done step=1 steps=1\n");
            written(&envelope())
        }
        #[cfg(unix)]
        "flood" => {
            launch_grandchild(&dir, "flood_hold", "escaped", true);
            written(&envelope())
        }
        #[cfg(unix)]
        "freeze" => {
            let _lock = mark(&dir, name);
            let _frozen = rustix::process::kill_process(
                rustix::process::getpid(),
                rustix::process::Signal::STOP,
            );
            written(&envelope())
        }
        "hold" => hold(&dir, name),
        "env" => fs::write(
            dir.join(format!("{name}.env")),
            std::env::var(TRIAL_VARIABLE).unwrap_or_default(),
        ),
        "flood_hold" => {
            let _lock = mark(&dir, name);
            let line = b"dev.trial.flooding a line of a holder outside the tree\n";
            while io::stderr().write_all(line).is_ok() {}
            Ok(())
        }
        _ => return NOT_UNDERSTOOD,
    };
    played.map_or(NOT_UNDERSTOOD, |()| 0)
}

/// The catalogue of the variant `variant`: `big` writes two mebibytes and one byte.
fn catalogue(variant: &str) -> Vec<u8> {
    if variant == "big" {
        return vec![b' '; (2 << 20) + 1];
    }
    format!(
        r#"{{"format":"{CATALOG_FORMAT}","api_level":{API_LEVEL},"fingerprint":"of the trials","texts":"present","modules":[],"commands":{CATALOGUE_COMMANDS}}}"#
    )
    .into_bytes()
}

/// An envelope `done` with an empty result.
fn envelope() -> Vec<u8> {
    format!(
        r#"{{"format":"{RESULT_FORMAT}","status":"done","result":{{}},"error":null,"invocation":{{"id":"provider"}},"track":0,"dry_run":false,"warnings":[],"warnings_dropped":0,"events_after":0}}"#
    )
    .into_bytes()
}

/// Writes `bytes` on the standard output, in place of what the harness wrote there before: the
/// file of the call holds them alone.
fn written(bytes: &[u8]) -> io::Result<()> {
    io::stdout().flush()?;
    let mut out = File::from(own_stdout()?);
    out.set_len(0)?;
    out.seek(SeekFrom::Start(0))?;
    out.write_all(bytes)?;
    out.flush()
}

/// A handle of the standard output of this process, its own.
#[cfg(unix)]
fn own_stdout() -> io::Result<std::os::fd::OwnedFd> {
    use std::os::fd::AsFd;
    io::stdout().as_fd().try_clone_to_owned()
}

/// A handle of the standard output of this process, its own.
#[cfg(windows)]
fn own_stdout() -> io::Result<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::AsHandle;
    io::stdout().as_handle().try_clone_to_owned()
}

/// Writes `line` on the error stream.
fn say(line: &[u8]) {
    let mut stderr = io::stderr();
    let _said = stderr.write_all(line).and_then(|()| stderr.flush());
}

/// Holds the lock of the process `name` in `dir`, marks it ready, then waits until it is
/// stopped from outside.
fn hold(dir: &Path, name: &str) -> io::Result<()> {
    let _lock = mark(dir, name);
    loop {
        thread::park();
    }
}

/// Locks `<name>.lock` in `dir`, writes the number of the process in `<name>.pid`, then
/// `<name>.ready`: the lock, kept by the caller for the life of the process, is free only once
/// the process ended.
fn mark(dir: &Path, name: &str) -> Option<File> {
    let lock = File::create(dir.join(format!("{name}.lock")))
        .ok()
        .filter(|lock| lock.lock().is_ok());
    let _numbered = fs::write(
        dir.join(format!("{name}.pid")),
        std::process::id().to_string(),
    );
    let _ready = File::create(dir.join(format!("{name}.ready")));
    lock
}

/// Launches a grandchild that plays `role` in `dir`, named `name`, its error stream inherited; in a
/// group of its own when `escaped`. Waits until it is ready.
fn launch_grandchild(dir: &Path, role: &str, name: &str, escaped: bool) {
    let Ok(mut command) = super::role_command(role, dir, name) else {
        return;
    };
    #[cfg(unix)]
    if escaped {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = escaped;
    if command.spawn().is_ok() {
        wait_for(&dir.join(format!("{name}.ready")));
    }
}

/// Waits until `path` exists, at most the limit of the tests.
fn wait_for(path: &Path) {
    look_until(|| path.exists());
}

/// Waits until the file `path` holds something, at most the limit of the tests: a test that
/// counts its allocations writes in a file it opened before, where making one writes its path on
/// the heap under Windows.
fn wait_for_word(path: &Path) {
    look_until(|| path.metadata().is_ok_and(|file| file.len() > 0));
}

/// Looks until `done` holds, at most the limit of the tests.
fn look_until(done: impl Fn() -> bool) {
    let since = Instant::now();
    while !done() && since.elapsed() < TEST_WAIT_LIMIT {
        thread::sleep(FILE_LOOK);
    }
}

/// The text of the field `key` of the flat JSON object `json`, when it has one.
fn field<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let opening = format!(r#""{key}":""#);
    let (_, after) = json.split_once(opening.as_str())?;
    after.split_once('"').map(|(value, _)| value)
}

/// `bytes` in hexadecimal.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The text written in hexadecimal by [`hex`].
fn unhex(text: &str) -> Option<String> {
    let bytes = text
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

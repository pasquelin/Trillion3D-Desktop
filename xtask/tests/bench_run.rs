//! `dev.bench.run` through the program of the tool, with a Cargo of the test: what the bench
//! prints on its standard output never reaches the standard output of the tool, which is its
//! envelope alone; the line it gives replays, whatever the user's name.

#![cfg(unix)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// The folder of a test, removed with what it holds when the test ends, however it ends.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        // A folder that cannot be removed is left to the system's cleaning of its temporary
        // folder: the outcome of the test does not depend on it.
        let _cleaned = std::fs::remove_dir_all(&self.0);
    }
}

/// The root of the repository.
fn root() -> Result<PathBuf, String> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "the tool lies in the repository".to_owned())
}

/// A folder of its own for the test `label`, and in it a Cargo that prints on its output, then
/// says the result of the bench; written and made executable by a child process, so that no
/// file of this process is open for writing when it runs.
fn with_cargo(label: &str) -> Result<Folder, String> {
    let folder = Folder(
        std::env::temp_dir().join(format!("xtask-bench-run-{label}-{}", std::process::id())),
    );
    std::fs::create_dir_all(&folder.0).map_err(|error| error.to_string())?;
    let mut writer = Command::new("sh")
        .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
        .arg(folder.0.join("cargo"))
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    writer
        .stdin
        .take()
        .ok_or("the writer takes its input")?
        .write_all(
            b"#!/bin/sh\necho 'printed on its output'\necho 'prep-pistes: result x.json' >&2\n",
        )
        .map_err(|error| error.to_string())?;
    let written = writer.wait().map_err(|error| error.to_string())?;
    if !written.success() {
        return Err("the fake Cargo is written".to_owned());
    }
    Ok(folder)
}

/// `dev.bench.run` of `prep-pistes` with the arguments `args`, from the root, with the Cargo and
/// a lock of the machine of `folder`, and the user's name `user` when one is given.
fn run_bench(folder: &Folder, args: &str, user: Option<&str>) -> Result<Output, String> {
    let mut call = Command::new(env!("CARGO_BIN_EXE_xtask"));
    call.args(["call", "dev.bench.run", "--args", args])
        .current_dir(root()?)
        .env("CARGO", folder.0.join("cargo"))
        .env("TMPDIR", &folder.0);
    if let Some(user) = user {
        call.env("USER", user);
    }
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("T3DD_BENCH_") {
            call.env_remove(name);
        }
    }
    call.output().map_err(|error| error.to_string())
}

/// The envelope the tool wrote, when the call ended well.
fn envelope(output: &Output) -> Result<serde_json::Value, String> {
    let out = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        return Err(format!("{out}\n{errors}"));
    }
    serde_json::from_str(&out).map_err(|error| format!("{error}: {out}"))
}

#[test]
fn what_a_bench_prints_stays_out_of_the_envelope() -> Result<(), String> {
    let folder = with_cargo("out")?;
    let output = run_bench(&folder, r#"{"bench": "prep-pistes", "trial": true}"#, None)?;
    let envelope = envelope(&output)?;
    let out = String::from_utf8_lossy(&output.stdout);
    assert!(!out.contains("printed on its output"), "{out}");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.contains("printed on its output"), "{errors}");
    assert_eq!(envelope["result"]["result"], "x.json", "{out}");
    Ok(())
}

/// The file of the result in the line of the run, read back by a shell from the root, is the
/// file given: a user's name inside a word of it (`al` in `final`) changes nothing, and an
/// absolute file that holds the user's name is quoted whole, never hidden.
#[test]
fn the_line_of_the_run_replays_whatever_the_user_s_name() -> Result<(), String> {
    let folder = with_cargo("replay")?;
    for (user, file) in [
        ("al", "bench/resultats/brut/final.json"),
        ("ann", "/Volumes/ann/x.json"),
    ] {
        let args = serde_json::json!({ "bench": "prep-pistes", "trial": true, "output": file });
        let output = run_bench(&folder, &args.to_string(), Some(user))?;
        let envelope = envelope(&output)?;
        let line = envelope["result"]["command"].as_str().unwrap_or_default();
        let word = line
            .split_once(" --output ")
            .map(|(_, word)| word)
            .ok_or_else(|| format!("no file of a result in {line}"))?;
        let replayed = Command::new("sh")
            .arg("-c")
            .arg(format!("printf '%s' {word}"))
            .current_dir(root()?)
            .output()
            .map_err(|error| error.to_string())?;
        assert_eq!(
            String::from_utf8_lossy(&replayed.stdout),
            file,
            "{user}: {line}"
        );
    }
    Ok(())
}

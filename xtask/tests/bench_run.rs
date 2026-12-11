//! `dev.bench.run` through the program of the tool: what the bench prints on its standard output
//! never reaches the standard output of the tool, which is its envelope alone.

#[cfg(unix)]
#[test]
fn what_a_bench_prints_stays_out_of_the_envelope() -> Result<(), String> {
    use std::io::Write as _;
    use std::path::Path;
    use std::process::{Command, Stdio};

    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("the tool lies in the repository")?
        .to_path_buf();
    /// The folder of the test, removed with what it holds when the test ends, however it ends.
    struct Folder(std::path::PathBuf);
    impl Drop for Folder {
        fn drop(&mut self) {
            // A folder that cannot be removed is left to the system's cleaning of its temporary
            // folder: the outcome of the test does not depend on it.
            let _cleaned = std::fs::remove_dir_all(&self.0);
        }
    }
    let folder =
        Folder(std::env::temp_dir().join(format!("xtask-bench-run-out-{}", std::process::id())));
    std::fs::create_dir_all(&folder.0).map_err(|error| error.to_string())?;
    let folder = &folder.0;
    // A Cargo that prints on its output, then says the result of the bench; written and made
    // executable by a child process, so that no file of this process is open for writing when
    // it runs.
    let cargo = folder.join("cargo");
    let mut writer = Command::new("sh")
        .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
        .arg(&cargo)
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
    let mut call = Command::new(env!("CARGO_BIN_EXE_xtask"));
    call.args([
        "call",
        "dev.bench.run",
        "--args",
        r#"{"bench": "prep-pistes", "trial": true}"#,
    ])
    .current_dir(&root)
    // The Cargo of the test, and a lock of the machine in its own folder.
    .env("CARGO", &cargo)
    .env("TMPDIR", folder);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("T3DD_BENCH_") {
            call.env_remove(name);
        }
    }
    let output = call.output().map_err(|error| error.to_string())?;
    let out = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{out}\n{errors}");
    assert!(!out.contains("printed on its output"), "{out}");
    assert!(errors.contains("printed on its output"), "{errors}");
    let envelope: serde_json::Value =
        serde_json::from_str(&out).map_err(|error| format!("{error}: {out}"))?;
    assert_eq!(envelope["result"]["result"], "x.json", "{out}");
    Ok(())
}

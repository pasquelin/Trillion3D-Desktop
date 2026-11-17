//! The minimal program of F5 and F6 (README.md of the bench): for each candidate its options
//! name, it reads the user file in that candidate's format from `<folder>`, changes the first
//! integer of its settings, and writes the text back on the standard output.
//!
//! ```text
//! prep-reglages-formats-minimal <folder>
//! ```
//!
//! Each candidate lives in a file of its own, the one the bench changes by one line for an
//! incremental build (its `MARK`); with no candidate, this file.

#[cfg(feature = "json")]
mod with_json;
#[cfg(feature = "kdl")]
mod with_kdl;
#[cfg(feature = "ron")]
mod with_ron;
#[cfg(feature = "toml")]
mod with_toml;
#[cfg(feature = "toml-edit")]
mod with_toml_edit;

use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

/// The line the bench changes for an incremental build with no candidate.
const MARK: i64 = 0;

/// One candidate: the extension of its file, and what it does with the text.
type Candidate = (&'static str, fn(&str) -> Result<String, String>);

/// The candidates of this build: each one whose option is on.
const CANDIDATES: &[Candidate] = &[
    #[cfg(feature = "json")]
    ("json", with_json::read_write),
    #[cfg(feature = "toml-edit")]
    ("toml", with_toml_edit::read_write),
    #[cfg(feature = "toml")]
    ("toml", with_toml::read_write),
    #[cfg(feature = "ron")]
    ("ron", with_ron::read_write),
    #[cfg(feature = "kdl")]
    ("kdl", with_kdl::read_write),
];

fn run(folder: &Path) -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    for &(extension, read_write) in CANDIDATES {
        let path = folder.join(format!("user.{extension}"));
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let written = read_write(&text)?;
        out.write_all(written.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    writeln!(out, "{MARK}").map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let Some(folder) = std::env::args_os().nth(1) else {
        eprintln!("usage: prep-reglages-formats-minimal <folder>");
        return ExitCode::from(2);
    };
    match run(Path::new(&folder)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("prep-reglages-formats-minimal: {message}");
            ExitCode::FAILURE
        }
    }
}

//! The minimal program of F5 and F6 (README.md of the bench): for each candidate its options
//! name, it reads the user file in that candidate's format from `<folder>`, changes the first
//! integer of its settings, and writes the text back on the standard output.
//!
//! ```text
//! prep-reglages-formats-minimal <folder>
//! ```
//!
//! Each candidate lives in a file of its own, the one the bench changes by one line for an
//! incremental build (its `MARK`); with no candidate, this file. With the option `common-std`,
//! it first does what any reader of a settings file takes from the standard library (see
//! `common_std`).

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

/// What a candidate says when the file holds no integer setting to change.
#[cfg(any(
    feature = "json",
    feature = "kdl",
    feature = "ron",
    feature = "toml",
    feature = "toml-edit"
))]
const NO_INTEGER_SETTING: &str = "no integer setting";
/// What a candidate that keeps positions says when it reads none.
#[cfg(any(feature = "kdl-span", feature = "toml-edit"))]
const NO_POSITION: &str = "no position";
/// What a candidate says when the file holds no table of values.
#[cfg(any(feature = "json", feature = "ron"))]
const NO_TABLE_OF_VALUES: &str = "no table of values";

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

/// The file of the user file's folder that the common part of the standard library reads: one
/// the bench always writes.
#[cfg(feature = "common-std")]
const COMMON_FILE: &str = "user.json";

/// The text of the user file `name` in `folder`.
fn read(folder: &Path, name: &str) -> Result<String, String> {
    let path = folder.join(name);
    std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The common part of the standard library (README.md of the bench, F6): what any reader of a
/// settings file takes from it, whatever its format. A float read from text and written as
/// text, and the words of the file counted in a hash map with a random seed; all of it
/// written out, so that nothing is optimised away. `toml_edit` brings this code with it (its
/// writer formats a float by `Display`, it parses one by `str::parse`, its tables hash with a
/// random seed), `serde_json` has its own: without this part, the weight of that code of the
/// standard library would be counted against `toml_edit`, though a game that reads any
/// settings has it.
#[cfg(feature = "common-std")]
fn common_std(text: &str, out: &mut impl std::io::Write) -> Result<(), String> {
    let mut words = std::collections::HashMap::new();
    let mut sum = 0.0_f64;
    for word in text
        .split(|c: char| c.is_whitespace() || matches!(c, '=' | ':' | ',' | '{' | '}' | '[' | ']'))
        .filter(|w| !w.is_empty())
    {
        if let Ok(x) = word.parse::<f64>() {
            sum += x;
        }
        *words.entry(word).or_insert(0_usize) += 1;
    }
    writeln!(out, "{sum} {}", words.len()).map_err(|e| e.to_string())
}

fn run(folder: &Path) -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    #[cfg(feature = "common-std")]
    common_std(&read(folder, COMMON_FILE)?, &mut out)?;
    for &(extension, read_write) in CANDIDATES {
        let written = read_write(&read(folder, &format!("user.{extension}"))?)?;
        out.write_all(written.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    writeln!(out, "{MARK}").map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let Some(folder) = std::env::args_os().nth(1) else {
        eprintln!(concat!("usage: ", env!("CARGO_PKG_NAME"), " <folder>"));
        return ExitCode::from(2);
    };
    match run(Path::new(&folder)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!(concat!(env!("CARGO_PKG_NAME"), ": {}"), message);
            ExitCode::FAILURE
        }
    }
}

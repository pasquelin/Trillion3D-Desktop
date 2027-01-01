//! The work of the merge driver of git (`t3dd merge-driver`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.1), without a host: three files in, the
//! merged file out. What cannot be merged field by field goes to the text merge of git, which
//! the person would have had without this driver, and the outcome says why.

use std::io;
use std::path::Path;
use std::process::Command;

use crate::diff::tree::MAX_SIDES;
use crate::merge::error::MergeError;
use crate::merge::text::merge_texts;
use crate::merge::three_way::{MergeOptions, MergeReport};

/// Fixed (format): what the text merge names each version in the markers it leaves, in the order
/// `git merge-file` takes them.
const LABELS: [&str; MAX_SIDES] = ["ours", "base", "theirs"];

/// Fixed (format): the most conflicts the status of `git merge-file` counts; above, the status
/// says an error.
const GIT_MERGE_MOST_CONFLICTS: i32 = 127;

/// What the driver did of three files.
#[derive(Debug)]
pub struct DriverOutcome {
    /// The conflicts and the changes of the merge field by field; empty for a merge of texts.
    pub report: MergeReport,
    /// Why git merged the texts instead, with its markers: what the driver warns of.
    pub fallback: Option<MergeError>,
    /// Whether a conflict waits for a person: the driver then ends with the status that makes
    /// git keep the file in conflict.
    pub conflicts: bool,
}

/// Merges the file `theirs` into the file `ours`, both made from the file `base`, and writes the
/// result in `ours`. When the three cannot be merged field by field (unreadable, of an unknown
/// or a newer format, not text, too many conflicts), the program `git` merges their lines.
///
/// # Errors
///
/// A file cannot be read or written, or `git` cannot be run or merge them: `ours` is left as it
/// was.
pub fn merge_files(
    base: &Path,
    ours: &Path,
    theirs: &Path,
    options: &MergeOptions,
) -> io::Result<DriverOutcome> {
    let [base_text, ours_text, theirs_text] = [
        std::fs::read(base)?,
        std::fs::read(ours)?,
        std::fs::read(theirs)?,
    ];
    let mut report = MergeReport::default();
    // Bytes that are not text are not TOML: read as the empty text, they would be a file that
    // did not exist.
    let merged = merge_texts(
        [&base_text, &ours_text, &theirs_text].map(|bytes| text_of(bytes)),
        options,
        &mut report,
    );
    match merged {
        Ok(text) => {
            std::fs::write(ours, text)?;
            let conflicts = report.blocks();
            Ok(DriverOutcome {
                report,
                fallback: None,
                conflicts,
            })
        }
        Err(error) => {
            let (text, conflicts) = merge_lines([ours, base, theirs])?;
            std::fs::write(ours, text)?;
            Ok(DriverOutcome {
                report: MergeReport::default(),
                fallback: Some(error),
                conflicts,
            })
        }
    }
}

/// The text of `bytes`; for bytes that are not text, one that no reader of scenes takes, so that
/// git merges the file.
fn text_of(bytes: &[u8]) -> &str {
    /// Not TOML: a value is missing.
    const NOT_TEXT: &str = "= not text";
    core::str::from_utf8(bytes).unwrap_or(NOT_TEXT)
}

/// Merges the lines of the files `[ours, base, theirs]` by `git merge-file`; the text, and
/// whether it holds markers of conflicts.
fn merge_lines(files: [&Path; MAX_SIDES]) -> io::Result<(Vec<u8>, bool)> {
    let mut git = Command::new("git");
    git.args(["merge-file", "--stdout"]);
    for label in LABELS {
        git.args(["-L", label]);
    }
    let done = git.arg("--").args(files).output()?;
    match done.status.code() {
        Some(0) => Ok((done.stdout, false)),
        Some(1..=GIT_MERGE_MOST_CONFLICTS) => Ok((done.stdout, true)),
        _ => Err(io::Error::other(format!(
            "git merge-file: {}",
            String::from_utf8_lossy(&done.stderr).trim()
        ))),
    }
}

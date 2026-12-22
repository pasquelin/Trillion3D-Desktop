//! The key that signs, the needs a source declares, and the search of the compiler
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/004-chaine-de-compilation-et-rechargement.md`
//! §3.11): written once, for the build of the engine and for the tooling that seals the test
//! shaders. It launches no process.
//!
//! The option `signing` adds the key and the signature (`key.rs`): a program built without it, as the
//! editor is, reads the needs of a source and finds its compiler, and holds no way to sign.

#[cfg(feature = "signing")]
mod key;

use core::fmt;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

#[cfg(all(feature = "signing", feature = "compile"))]
pub(crate) use key::release_key;
#[cfg(feature = "signing")]
pub use key::{
    KEY_FOLDER, KeyPair, PublicKey, SEED_FILE, Signature, development_public_key, machine_key,
    public_key_text, sign,
};

/// Fixed (format): the variable that names `slangc` when the setting of the caller is empty.
pub const SLANGC_VARIABLE: &str = "T3DD_SLANGC";

/// Fixed (format): the name of the compiler of the shaders, looked for in the path of the system,
/// the extension of the system's programs added.
const SLANGC_PROGRAM: &str = "slangc";

/// Fixed (format): what starts a comment of a line, in Slang as in Rust.
const LINE_COMMENT: &str = "//";

/// Fixed (format): the word of the line that names the capabilities a source needs: a line that
/// holds it and cannot be read as one, or that lies past the head of its source, is refused.
const NEEDS_WORD: &str = "t3dd-needs";

/// Fixed (format): what starts a line of the head of a source that names the capabilities it
/// needs of the device, separated by commas.
const NEEDS_MARK: &str = t3dd_base::joined_text!(LINE_COMMENT, " ", NEEDS_WORD, ":");

/// Fixed (format): what separates two capabilities on a line [`NEEDS_MARK`] starts.
const NEEDS_SEPARATOR: char = ',';

/// Fixed (format): the mark of the order of the bytes some editors write first in a text.
const BYTE_ORDER_MARK: char = '\u{feff}';

/// Fixed (standard): the bytes of a seed of Ed25519 (RFC 8032).
pub(crate) const SEED_BYTES: usize = 32;

/// What the key, the needs of a source or the search of the compiler refuse.
#[derive(Debug)]
pub enum SigningError {
    /// The system gives no folder of data of the person.
    NoDataFolder,
    /// A file or a folder of the key could not be read, made, written or linked.
    File {
        /// What was asked of it, a verb.
        action: &'static str,
        /// The file or the folder.
        path: PathBuf,
        /// What the system said.
        source: io::Error,
    },
    /// The seed is not a plain file.
    NotAFile {
        /// Its path.
        path: PathBuf,
    },
    /// The seed has not the bytes of one.
    Damaged {
        /// Its path.
        path: PathBuf,
        /// The bytes it holds.
        bytes: usize,
    },
    /// The rights of the folder or of the file of the key let others than its owner in.
    WideRights {
        /// The folder or the file.
        path: PathBuf,
        /// Its rights.
        mode: u32,
        /// The rights it must have.
        narrowed: u32,
    },
    /// The seed written is not there.
    NotKept {
        /// Its path.
        path: PathBuf,
    },
    /// A line of a source that names its needs and is not read as one.
    NeedsLine {
        /// The source.
        source: String,
        /// The line.
        line: String,
    },
    /// A word of a line of needs that is not a name of a capability.
    NeedsName {
        /// The source.
        source: String,
        /// The line.
        line: String,
        /// The word.
        name: String,
    },
    /// The compiler named is not a file.
    NotAProgram {
        /// The setting or the variable that names it.
        by: String,
        /// The path it names.
        path: PathBuf,
    },
}

impl SigningError {
    /// What the failure `source` of `action` on `path` is.
    #[cfg(feature = "signing")]
    pub(crate) fn file(action: &'static str, path: &Path) -> impl FnOnce(io::Error) -> Self {
        let path = path.to_path_buf();
        move |source| Self::File {
            action,
            path,
            source,
        }
    }
}

impl fmt::Display for SigningError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDataFolder => f.write_str(
                "the system gives no folder of data of the person, where the key of development of \
                 the machine is kept",
            ),
            Self::File {
                action,
                path,
                source,
            } => write!(f, "cannot {action} {}: {source}", path.display()),
            Self::NotAFile { path } => write!(
                f,
                "{} is not a plain file: the seed of the key of development is refused",
                path.display()
            ),
            Self::Damaged { path, bytes } => write!(
                f,
                "{} is damaged: it holds {bytes} bytes, not the {SEED_BYTES} of a seed of \
                 Ed25519; it is never replaced by the tool. A seed of delivery: put its copy back, \
                 never remove it. The seed of development of this machine: remove it to draw a new \
                 key, which refuses every package made before",
                path.display()
            ),
            Self::WideRights {
                path,
                mode,
                narrowed,
            } => write!(
                f,
                "{} lets others than its owner in (rights {mode:o}): the key of development is \
                 refused; narrow its rights with `chmod {narrowed:o}`",
                path.display()
            ),
            Self::NotKept { path } => write!(
                f,
                "{} was written and is not there: the key of development is not kept",
                path.display()
            ),
            Self::NeedsLine { source, line } => write!(
                f,
                "{source}: `{line}` names `{NEEDS_WORD}` but is not read as `{NEEDS_MARK} <name>, \
                 <name>` among the first lines of comment of the source: write it so, at the head"
            ),
            Self::NeedsName { source, line, name } => write!(
                f,
                "{source}: `{line}` names `{name}`, which is not a capability: a lowercase \
                 letter, then lowercase letters, digits and `_`; separated by commas"
            ),
            Self::NotAProgram { by, path } => write!(
                f,
                "`{by}` names {}, which is not a file: install slangc there, or name the one that \
                 is",
                path.display()
            ),
        }
    }
}

impl std::error::Error for SigningError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::File { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// The capabilities the head of `text`, the source `shown`, says it needs: each line
/// `// t3dd-needs: <name>, <name>` among its first lines of comment (a mark of the order of the
/// bytes and the empty lines skipped). A name said twice is kept once. Whether the engine knows
/// each name is judged by the chain, then by the boundary that loads the package.
///
/// # Errors
///
/// A name that is not one segment of a name of the engine; a line that holds the word and is not
/// read as one, in the head or past it: a need never goes unseen.
pub fn needs_of(shown: &str, text: &str) -> Result<Vec<String>, SigningError> {
    let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    let mut needs: Vec<String> = Vec::new();
    let mut in_head = true;
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        in_head = in_head && line.starts_with(LINE_COMMENT);
        if !line.contains(NEEDS_WORD) {
            continue;
        }
        let names = line
            .strip_prefix(NEEDS_MARK)
            .filter(|_| in_head)
            .ok_or_else(|| SigningError::NeedsLine {
                source: shown.to_owned(),
                line: line.to_owned(),
            })?;
        for name in names.split(NEEDS_SEPARATOR).map(str::trim) {
            if !t3dd_base::is_name_segment(name) {
                return Err(SigningError::NeedsName {
                    source: shown.to_owned(),
                    line: line.to_owned(),
                    name: name.to_owned(),
                });
            }
            if !needs.iter().any(|need| need == name) {
                needs.push(name.to_owned());
            }
        }
    }
    Ok(needs)
}

/// The compiler of the shaders: the path the setting of the caller names (`setting`: its value,
/// then its name); when it is empty, the one the variable [`SLANGC_VARIABLE`] names (`variable`),
/// either read from the root of the repository `root` when it is relative, as the sources are;
/// when neither names one, the first `slangc` of the folders of `path`. `None` only when nothing
/// names one and the path holds none: the one reason to compile nothing.
///
/// # Errors
///
/// A path named that is not a file.
pub fn find_slangc(
    root: &Path,
    setting: (&str, &str),
    variable: Option<&OsStr>,
    path: Option<&OsStr>,
) -> Result<Option<PathBuf>, SigningError> {
    let (value, name) = setting;
    let named = if value.is_empty() {
        variable
            .filter(|named| !named.is_empty())
            .map(|named| (root.join(named), SLANGC_VARIABLE))
    } else {
        Some((root.join(value), name))
    };
    match named {
        Some((program, _)) if program.is_file() => Ok(Some(program)),
        Some((path, by)) => Err(SigningError::NotAProgram {
            by: by.to_owned(),
            path,
        }),
        None => Ok(path.and_then(|path| first_on_path(path, SLANGC_PROGRAM))),
    }
}

/// The first program `program` of the folders of `path`, the extension of the system's programs
/// added.
pub(crate) fn first_on_path(path: &OsStr, program: &str) -> Option<PathBuf> {
    let file = format!("{program}{}", std::env::consts::EXE_SUFFIX);
    t3dd_process_transport::programs_on_path(path, &file)
        .into_iter()
        .next()
}

/// The version `slangc -v` wrote in `output`, one of its streams: the first line that is not
/// empty. Pure: each process launches the compiler in its own way.
pub fn slangc_version_of(output: &str) -> Option<&str> {
    output.lines().map(str::trim).find(|line| !line.is_empty())
}

/// Fixed (format): the numbers of a version of `slangc` an event carries: the year, the release,
/// the patch.
pub const VERSION_NUMBERS: usize = 3;

/// The numbers of a version of `slangc`, its first runs of digits, 0 for those it lacks:
/// `2026.24` gives 2026, 24, 0. What an event, of whole numbers, carries of it.
pub fn version_numbers(version: &str) -> [u64; VERSION_NUMBERS] {
    let mut numbers = [0; VERSION_NUMBERS];
    let runs = version
        .split(|character: char| !character.is_ascii_digit())
        .filter(|run| !run.is_empty())
        .map(|run| run.parse().unwrap_or(u64::MAX));
    for (number, run) in numbers.iter_mut().zip(runs) {
        *number = run;
    }
    numbers
}

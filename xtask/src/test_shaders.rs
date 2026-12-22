//! The seal of the test shaders, `dev.test_shaders.generate` (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md,
//! amendments 49 and 50; docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md §3.14 and amendment 62, lines 7 and 13).
//!
//! The boundary of a graphics API takes only sealed artifacts: a table of the BLAKE3 hashes of
//! the artifacts of a package, signed with Ed25519 by a private key that never enters the
//! process of the engine, whose public key is a build setting of the engine
//! (`gpu.shader.trust_key`, read at compile time from `T3DD_GPU_SHADER_TRUST_KEY`). The tests of
//! drawing read such a package, made here before they are built:
//!
//! - **the key of development of the machine**: a seed of Ed25519 drawn once, at the first call,
//!   kept in the folder of data of the person, never in the repository nor under the target
//!   directory (it cannot be made again: losing it changes the build key and refuses every
//!   package made before). Its folder is `0700`, its file `0600` on the systems of the Unix
//!   family, set when they are made; a folder or a file whose rights are wider is refused, never
//!   taken back in silence. Two calls at once (two runs of the checks, two working trees) share
//!   one seed: the file is published whole by one link that never replaces a file, and the call
//!   whose link finds a seed there reads it;
//! - **the package**, under the target directory Cargo gives (`dev.test_shaders.target_dir`):
//!   one `metallib` per source, compiled by `slangc -target metallib`, the signed table (with
//!   the capabilities each source says it needs, `// t3dd-needs: <name>, …` at its head), its
//!   signature, and the record of what made it (the hashes of the sources, the version of
//!   `slangc`, the public key). It is made again when one of them changes, or when asked, and
//!   otherwise left as it is, nothing run. It is made in a folder of its own beside it, then put
//!   in its place whole: the old one set aside, the new one renamed, the old one removed.
//!
//! This file is the one writing of the signed table and the one aid of signing of the repository
//! (docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md, amendment 62, line 13 (b)): its one reader is the boundary of each API
//! (`verify_package`).

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use ed25519_compact::{KeyPair, PublicKey, Seed, Signature};
use t3dd_collections::ContentHash;
use t3dd_gpu_words::{SealWritten, write_seal_table};

use crate::error::{Error, Result};
use crate::process;
use crate::settings::TestShadersSettings;

/// Fixed (structure): the folder of the key of development, under the folder of data of the
/// person (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, amendment 49, point 3).
const KEY_FOLDER: &str =
    t3dd_base::joined_text!(t3dd_user_folders::ENGINE_USER_FOLDER, "/dev-shader-key");

/// Fixed (structure): the file of the seed of the key, in [`KEY_FOLDER`].
const SEED_FILE: &str = "seed";

/// The variable of the build setting `gpu.shader.trust_key`, which the readers of the seal read
/// at compile time: the public key they trust, in lowercase hexadecimal (written once, in
/// `t3dd_gpu_words`, docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md amendment 72 line 1).
pub use t3dd_gpu_words::TRUST_KEY_VARIABLE;

/// Fixed (format): the variable that gives the tests the folder of the sealed package.
const PACKAGE_VARIABLE: &str = "T3DD_TEST_SHADERS";

/// Fixed (format): the variable that names `slangc` when the setting `dev.test_shaders.slangc`
/// is empty.
pub const SLANGC_VARIABLE: &str = "T3DD_SLANGC";

/// Fixed (format): the name of the compiler of the shaders, looked for in the `PATH`, the
/// extension of the system's programs added.
const SLANGC_PROGRAM: &str = "slangc";

/// Fixed (format): the option of `slangc` that writes its version.
const SLANGC_VERSION_OPTION: &str = "-v";

/// Fixed (format): the option of `slangc` that names its target, and the target of Metal.
const SLANGC_TARGET: [&str; 2] = ["-target", "metallib"];

/// Fixed (format): the option of `slangc` that names the file it writes.
const SLANGC_OUTPUT_OPTION: &str = "-o";

/// Fixed (format): the extension of a source of a shader.
const SOURCE_EXTENSION: &str = conformity_check::layout::SLANG_EXTENSION;

/// Fixed (format): the extension of an artifact of Metal.
const ARTIFACT_EXTENSION: &str = "metallib";

/// Fixed (format): the file of the signed table, in the package.
const TABLE_FILE: &str = "table";

/// Fixed (format): the file of the signature of the table, in the package.
const SIGNATURE_FILE: &str = "signature";

/// Fixed (format): the file of the record of what made the package, in the package, written
/// last.
const RECORD_FILE: &str = "made-from";

/// Fixed (format): the first line of the record of a package, which names its form.
const RECORD_FORMAT: &str = "format t3dd.test-shaders.v1";

/// Fixed (structure): what is added to the name of a file or a folder made beside its place,
/// before it is put there.
const MADE_SUFFIX: &str = "new";

/// Fixed (structure): what is added to the name of the package set aside while the new one is
/// put in its place.
const OLD_SUFFIX: &str = "old";

/// Fixed (format): what starts a line of the head of a source that names the capabilities it
/// needs of the device, separated by commas (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, amendment 50, point 6).
const NEEDS_MARK: &str =
    t3dd_base::joined_text!(crate::rust_text::LINE_COMMENT, " ", NEEDS_WORD, ":");

/// Fixed (format): the word of [`NEEDS_MARK`]: a line that holds it and cannot be read as one,
/// or that lies past the head of its source, is refused.
const NEEDS_WORD: &str = "t3dd-needs";

/// Fixed (structure): what is added to the name of the package for the file whose lock a seal
/// holds while it reads, sweeps, makes and puts the package in place.
const LOCK_SUFFIX: &str = "lock";

/// Fixed (format): what separates two capabilities on a line [`NEEDS_MARK`] starts.
const NEEDS_SEPARATOR: char = ',';

/// Fixed (structure): the rights of the folder of the key: its owner alone reads, writes and
/// enters it.
#[cfg(unix)]
const KEY_FOLDER_MODE: u32 = 0o700;

/// Fixed (structure): the rights of the file of the seed: its owner alone reads and writes it.
#[cfg(unix)]
const SEED_FILE_MODE: u32 = 0o600;

/// Fixed (structure): the bits of the rights of the group and of the others, none of which the
/// folder of the key nor the file of the seed may hold.
#[cfg(unix)]
const SHARED_RIGHTS: u32 = 0o077;

/// The count of the folders and files this process makes beside their place, so that two of its
/// threads never draw one name.
static MADE: AtomicU64 = AtomicU64::new(0);

/// Why the seal did nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skipped {
    /// The system has no Metal.
    NotApple,
    /// `slangc` was not found.
    NoSlangc,
}

impl Skipped {
    /// Its name in the result.
    pub fn name(self) -> &'static str {
        match self {
            Self::NotApple => "not_apple",
            Self::NoSlangc => "no_slangc",
        }
    }

    /// Its word in the event `dev.test_shaders.sealed`, for whoever follows the events: 1 without
    /// Metal, 2 without `slangc`; 0 is a package made. `tools/check.sh` reads the reason from the
    /// line `# skipped:` of `shell_exports`, never from the event.
    pub fn event_word(self) -> u64 {
        match self {
            Self::NotApple => SKIPPED_WITHOUT_METAL,
            Self::NoSlangc => SKIPPED_WITHOUT_SLANGC,
        }
    }
}

/// Fixed (format): the word of the event `dev.test_shaders.sealed` that says nothing was compiled
/// on a system without Metal.
const SKIPPED_WITHOUT_METAL: u64 = 1;

/// Fixed (format): the word of the event `dev.test_shaders.sealed` that says nothing was compiled
/// as `slangc` was not found.
const SKIPPED_WITHOUT_SLANGC: u64 = 2;

/// What failed, by the code the command answers.
#[derive(Debug)]
pub enum SealError {
    /// `slangc` refused a source, or could not say its version.
    Compile(Error),
    /// The folder or the file of the key is unreadable, damaged, or its rights are too wide; or
    /// it could not be made.
    Key(Error),
    /// The package could not be written.
    Write(Error),
    /// The setting `dev.test_shaders.target_dir` names no folder under the target directory.
    TargetDir(Error),
    /// A source could not be read, two make one artifact, a line of its head that names
    /// capabilities is refused, or it changed while it was compiled.
    Sources(Error),
    /// The `slangc` named, by the setting or by `T3DD_SLANGC`, is not a file.
    Slangc(Error),
}

/// The compiler of the shaders: its path and its version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slangc {
    /// Its path.
    pub path: PathBuf,
    /// Its version, as `slangc -v` writes it.
    pub version: String,
}

/// One source and its artifact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealedArtifact {
    /// The source, relative to the root of the repository.
    pub source: String,
    /// The bytes of its `metallib`.
    pub bytes: u64,
    /// The BLAKE3 hash of its `metallib`, in hexadecimal.
    pub hash: String,
}

/// What the seal did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sealed {
    /// Why it did nothing; `None` when the package is made.
    pub skipped: Option<Skipped>,
    /// The folder of the package.
    pub package_dir: PathBuf,
    /// The public key of development of the machine, in hexadecimal; empty when it could not be
    /// drawn on a system without Metal, where nothing is signed (`key_failure` says why).
    pub trust_key: String,
    /// Why the key could not be drawn, on a system without Metal only: there it never fails the
    /// seal, which signs nothing.
    pub key_failure: Option<String>,
    /// The compiler, when found.
    pub slangc: Option<Slangc>,
    /// Whether the package was made again.
    pub resealed: bool,
    /// The artifacts, by source.
    pub artifacts: Vec<SealedArtifact>,
}

/// What the seal is asked.
#[derive(Debug)]
pub struct SealRequest<'a> {
    /// The root of the repository.
    pub root: &'a Path,
    /// The target directory Cargo gives.
    pub target_directory: &'a Path,
    /// The settings, resolved.
    pub settings: &'a TestShadersSettings,
    /// The value of the variable `T3DD_SLANGC`.
    pub slangc_variable: Option<OsString>,
    /// The `PATH` the compiler is looked for in.
    pub search_path: Option<OsString>,
    /// The folder of data of the person.
    pub data_folder: Option<&'a Path>,
    /// Whether the system has Metal.
    pub metal: bool,
    /// Whether the package is made again even when nothing changed.
    pub force: bool,
}

/// One source of a shader.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Source {
    /// Its path, relative to the root of the repository, with `/`.
    pub shown: String,
    /// Its path.
    pub path: PathBuf,
    /// The name of its artifact, without its extension.
    pub stem: String,
    /// The BLAKE3 hash of its bytes.
    hash: ContentHash,
    /// The capabilities its head says it needs.
    needs: Vec<String>,
}

/// One entry of the signed table: the hash of an artifact and the capabilities it needs.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TableEntry {
    /// The BLAKE3 hash of the artifact.
    hash: ContentHash,
    /// The names of the capabilities it needs, as the table of the paths names them.
    needs: Vec<String>,
}

/// Whether the system the tool runs on has Metal: the systems of Apple.
pub const fn host_has_metal() -> bool {
    cfg!(target_vendor = "apple")
}

/// The text of the public key `key`, the one text of a key of the build
/// (`t3dd_gpu_words::trust_key_text`, docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md amendment 72 line 1).
fn key_text(key: &PublicKey) -> String {
    t3dd_gpu_words::trust_key_text(**key).to_string()
}

/// `bytes` in lowercase hexadecimal, for the tests of the shipped build
/// (`xtask/src/shipped_build.rs`), which take it until they take [`key_text`].
#[cfg(test)]
pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut digits = vec![0; bytes.len() * t3dd_base::HEX_DIGITS_PER_BYTE];
    t3dd_base::write_hex(bytes, &mut digits);
    digits.into_iter().map(char::from).collect()
}

/// A failure whose text the tool writes.
fn failed(message: String) -> Error {
    Error::Failed { message }
}

/// The file of the seed of the key under the folder of data `data`.
fn seed_path(data: Option<&Path>) -> Result<PathBuf> {
    data.map(|data| data.join(KEY_FOLDER).join(SEED_FILE))
        .ok_or_else(|| {
            failed(
            "the system gives no folder of data of the person, where the key of development of \
             the machine is kept"
                .to_owned(),
        )
        })
}

/// The key read from the file of the seed `path`: `None` when there is none. With `rights`, a
/// file whose rights are wider than its owner's is refused, with the command that narrows them.
fn read_seed(path: &Path, rights: bool) -> Result<Option<KeyPair>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Error::io("read", path)(error)),
    };
    if !metadata.is_file() {
        return Err(failed(format!(
            "{} is not a plain file: the seed of the key of development is refused",
            path.display()
        )));
    }
    if rights {
        refuse_wide_key(path, &metadata)?;
    }
    let bytes = fs::read(path).map_err(Error::io("read", path))?;
    let damaged = || {
        failed(format!(
            "{} is damaged: it holds {} bytes, not the {} of a seed of Ed25519; it is never \
             replaced by the tool: remove it to draw a new key, which refuses every package made \
             before",
            path.display(),
            bytes.len(),
            Seed::BYTES
        ))
    };
    let seed = Seed::from_slice(&bytes).map_err(|_| damaged())?;
    KeyPair::try_from_seed(seed)
        .map(Some)
        .map_err(|_| damaged())
}

/// Refuses the key whose seed is `path`, of `metadata`, when the rights of its folder or of its
/// file let the group or the others in.
#[cfg(unix)]
fn refuse_wide_key(path: &Path, metadata: &fs::Metadata) -> Result<()> {
    if let Some(folder) = path.parent() {
        let folder_metadata = fs::metadata(folder).map_err(Error::io("read", folder))?;
        refuse_wide_rights(folder, &folder_metadata, KEY_FOLDER_MODE)?;
    }
    refuse_wide_rights(path, metadata, SEED_FILE_MODE)
}

/// Refuses the folder of the key or the file of the seed, `path`, whose rights let the group or
/// the others in, saying the `chmod` that narrows them to `narrowed`.
#[cfg(unix)]
fn refuse_wide_rights(path: &Path, metadata: &fs::Metadata, narrowed: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = metadata.permissions().mode();
    if mode & SHARED_RIGHTS != 0 {
        return Err(failed(format!(
            "{} lets others than its owner in (rights {:o}): the key of development is refused; \
             narrow them with `chmod {narrowed:o} {}`",
            path.display(),
            mode & (KEY_FOLDER_MODE | SHARED_RIGHTS),
            bench_runner::quote(&path.to_string_lossy())
        )));
    }
    Ok(())
}

/// Windows: the folder of data of the person is hers alone by default, which the tool does not
/// change.
#[cfg(not(unix))]
fn refuse_wide_key(_path: &Path, _metadata: &fs::Metadata) -> Result<()> {
    Ok(())
}

/// What makes the folder of the key: `0700` on the systems of the Unix family.
#[cfg(unix)]
fn key_folder_builder() -> fs::DirBuilder {
    let mut builder = fs::DirBuilder::new();
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, KEY_FOLDER_MODE);
    builder
}

/// What makes the folder of the key: outside the Unix family, the rights of its parent.
#[cfg(not(unix))]
fn key_folder_builder() -> fs::DirBuilder {
    fs::DirBuilder::new()
}

/// Makes the folder of the key, `0700` on the systems of the Unix family; one already there is
/// kept.
fn make_key_folder(folder: &Path) -> Result<()> {
    if let Some(parent) = folder.parent() {
        fs::create_dir_all(parent).map_err(Error::io("create directory", parent))?;
    }
    match key_folder_builder().create(folder) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(Error::io("create directory", folder)(error)),
    }
}

/// The name of `path` marked by `suffix`, `<name>.<suffix>`: the one writing of a name made
/// beside a path, its lock and what is drawn beside it.
fn marked_name(path: &Path, suffix: &str) -> OsString {
    let mut name = path.file_name().unwrap_or(OsStr::new(suffix)).to_owned();
    name.push(format!(".{suffix}"));
    name
}

/// The start of the name of what is made beside `path`, marked by `suffix`, which [`beside`]
/// draws and [`sweep_fresh_seeds`] looks for.
fn beside_prefix(path: &Path, suffix: &str) -> OsString {
    let mut prefix = marked_name(path, suffix);
    prefix.push("-");
    prefix
}

/// A path beside `path`, marked by `suffix`, of a name this process never draws twice: for what
/// it makes before putting it at `path` ([`MADE_SUFFIX`]), or what it sets aside
/// ([`OLD_SUFFIX`]).
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut made = beside_prefix(path, suffix);
    made.push(format!(
        "{}-{}",
        std::process::id(),
        MADE.fetch_add(1, Ordering::Relaxed)
    ));
    path.with_file_name(made)
}

/// Removes the files a stopped call left beside the seed `path`, once a seed is there: a call
/// that still writes one finds the seed when its link fails, and reads it.
fn sweep_fresh_seeds(path: &Path) {
    let Some(folder) = path.parent() else {
        return;
    };
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let prefix = beside_prefix(path, MADE_SUFFIX);
    let prefix = prefix.as_encoded_bytes();
    for entry in entries.flatten() {
        if entry.file_name().as_encoded_bytes().starts_with(prefix) {
            // One that cannot be removed now is tried again by the next call.
            let _removed = fs::remove_file(entry.path()).is_ok();
        }
    }
}

/// Writes `seed` at `path`, whole, unless a seed is there already: the bytes go to a new file of
/// their own beside it (`create_new`, `0600`), written and synced, then linked to `path`, which
/// fails when a file is there and never replaces it. A reader therefore never sees a seed half
/// written, and of two calls at once, one seed stays.
fn publish_seed(path: &Path, seed: &Seed) -> Result<()> {
    let fresh = beside(path, MADE_SUFFIX);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, SEED_FILE_MODE);
    let written = options
        .open(&fresh)
        .and_then(|mut file| {
            file.write_all(seed.as_ref())?;
            file.sync_all()
        })
        .map_err(Error::io("write", &fresh))
        .and_then(|()| match fs::hard_link(&fresh, path) {
            Ok(()) => Ok(()),
            // A seed is there: another call linked its own first (or swept this file, which it
            // does only once its seed is there).
            Err(_) if path.is_file() => Ok(()),
            Err(error) => Err(Error::io("link", path)(error)),
        });
    // The new file is only the way in: removed whatever happened; one a stopped call left is
    // swept by the next call that finds a seed ([`sweep_fresh_seeds`]).
    let _removed = fs::remove_file(&fresh).is_ok();
    written
}

/// The key of development of the machine, drawn once, at the first call, by `getrandom`, and kept
/// in the folder of data `data` (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, amendment 49, point 3).
pub fn machine_key(data: Option<&Path>) -> Result<KeyPair> {
    let path = seed_path(data)?;
    let key = match read_seed(&path, true)? {
        Some(key) => key,
        None => {
            make_key_folder(path.parent().unwrap_or(&path))?;
            publish_seed(&path, &Seed::generate())?;
            read_seed(&path, true)?.ok_or_else(|| {
                failed(format!(
                    "{} was written and is not there: the key of development is not kept",
                    path.display()
                ))
            })?
        }
    };
    sweep_fresh_seeds(&path);
    Ok(key)
}

/// The public key of development of the machine, in hexadecimal, read from the folder of data
/// `data` without ever drawing it: `None` when there is no seed, or none that reads.
pub fn development_public_key(data: Option<&Path>) -> Option<String> {
    let path = seed_path(data).ok()?;
    read_seed(&path, false)
        .ok()
        .flatten()
        .map(|key| key_text(&key.pk))
}

/// The compiler of the shaders: the path the setting `setting` names; when it is empty, the one
/// the variable `T3DD_SLANGC` names (`variable`), either read from the root of the repository
/// `root` when it is relative, as the sources are; when neither names one, the first `slangc` of
/// the folders of `path`. A path named that is not a file is an error: only when nothing is named
/// is a missing `slangc` a reason to compile nothing (`None`).
fn find_slangc(
    root: &Path,
    setting: &str,
    variable: Option<&OsStr>,
    path: Option<&OsStr>,
) -> Result<Option<PathBuf>> {
    let named = if setting.is_empty() {
        variable
            .filter(|named| !named.is_empty())
            .map(|named| (root.join(named), SLANGC_VARIABLE))
    } else {
        Some((root.join(setting), TestShadersSettings::SLANGC.name()))
    };
    match named {
        Some((program, _)) if program.is_file() => Ok(Some(program)),
        Some((program, by)) => Err(failed(format!(
            "`{by}` names {}, which is not a file: install slangc there, or name the one that is",
            program.display()
        ))),
        None => Ok(path.and_then(|path| {
            crate::commands::check::programs_on_path(
                path,
                &format!("{SLANGC_PROGRAM}{}", std::env::consts::EXE_SUFFIX),
            )
            .into_iter()
            .next()
        })),
    }
}

/// The version of `slangc`, as `-v` writes it, on either stream: its first line that is not
/// empty.
fn slangc_version(slangc: &Path) -> Result<String> {
    let mut command = Command::new(slangc);
    command.arg(SLANGC_VERSION_OPTION).stdin(Stdio::null());
    let output = command.output().map_err(process::spawn_error(&command))?;
    let out = String::from_utf8_lossy(&output.stdout);
    let err = String::from_utf8_lossy(&output.stderr);
    let version = out
        .lines()
        .chain(err.lines())
        .map(str::trim)
        .find(|line| !line.is_empty());
    match version {
        Some(version) if output.status.success() => Ok(version.to_owned()),
        _ => Err(failed(format!(
            "`{}` gave no version: {} {}",
            process::describe(&command),
            out.trim(),
            err.trim()
        ))),
    }
}

/// Fixed (format): the numbers of a version of `slangc` its event carries: the year, the
/// release, the patch.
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

/// The capabilities the head of `text`, a source, says it needs: each line [`NEEDS_MARK`] starts
/// among its first lines of comment (a mark of the order of the bytes and the empty lines
/// skipped), its names separated by commas. A name that is not one segment of a name of the
/// engine (`[a-z][a-z0-9_]*`, [`t3dd_base::is_name_segment`]) is refused; a name said twice is
/// kept once. A line that holds [`NEEDS_WORD`] and is not read as one, in the head or past it, is
/// refused: a need never goes unseen. Whether the engine knows each name is the boundary's to
/// judge: its list lives in `t3dd_gpu`, which the tooling does not take
/// (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, amendment 50, point 14).
fn needs_of(shown: &str, text: &str) -> Result<Vec<String>> {
    let text = text
        .strip_prefix(bench_runner::BYTE_ORDER_MARK)
        .unwrap_or(text);
    let mut needs: Vec<String> = Vec::new();
    let mut in_head = true;
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        in_head = in_head && line.starts_with(crate::rust_text::LINE_COMMENT);
        if !line.contains(NEEDS_WORD) {
            continue;
        }
        let names = line.strip_prefix(NEEDS_MARK).filter(|_| in_head).ok_or_else(|| {
            failed(format!(
                "{shown}: `{line}` names `{NEEDS_WORD}` but is not read as `{NEEDS_MARK} <name>, \
                 <name>` among the first lines of comment of the source: write it so, at the head"
            ))
        })?;
        for name in names.split(NEEDS_SEPARATOR).map(str::trim) {
            if !t3dd_base::is_name_segment(name) {
                return Err(failed(format!(
                    "{shown}: `{line}` names `{name}`, which is not a capability: a lowercase \
                     letter, then lowercase letters, digits and `_`; separated by commas"
                )));
            }
            if !needs.iter().any(|need| need == name) {
                needs.push(name.to_owned());
            }
        }
    }
    Ok(needs)
}

/// The sources the setting `entries` names under `root`, in their order, each folder read in the
/// order of its names: a folder gives its `.slang` files, a file itself, a path where nothing
/// lies nothing. Their paths only, nothing read: each shown, its path and the name of its
/// artifact. Two sources that would make one artifact, their names compared without case as a
/// system that ignores it would, are refused.
pub fn listed_sources(root: &Path, entries: &[String]) -> Result<Vec<(String, PathBuf, String)>> {
    let mut listed = Vec::new();
    // The name of each artifact without case, and the source that makes it.
    let mut artifacts: HashMap<String, String> = HashMap::new();
    for entry in entries {
        let path = root.join(entry);
        let mut found: Vec<(String, PathBuf)> = Vec::new();
        if path.is_dir() {
            for item in fs::read_dir(&path).map_err(Error::io("read", &path))? {
                let item = item.map_err(Error::io("read", &path))?;
                let file = item.path();
                if file.is_file() && file.extension() == Some(OsStr::new(SOURCE_EXTENSION)) {
                    let name = item.file_name().to_string_lossy().into_owned();
                    found.push((format!("{}/{name}", entry.trim_end_matches('/')), file));
                }
            }
            found.sort();
        } else if path.is_file() {
            found.push((entry.clone(), path));
        }
        for (shown, path) in found {
            let stem = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            if let Some(before) = artifacts.insert(stem.to_lowercase(), shown.clone()) {
                return Err(failed(format!(
                    "{shown} and {before} would both make the artifact \
                     `{stem}.{ARTIFACT_EXTENSION}`, on a system that ignores case: rename one"
                )));
            }
            listed.push((shown, path, stem));
        }
    }
    Ok(listed)
}

/// The sources [`listed_sources`] gives, each read once: the hash of its bytes, the capabilities
/// its head needs.
fn sources_of(root: &Path, entries: &[String]) -> Result<Vec<Source>> {
    listed_sources(root, entries)?
        .into_iter()
        .map(|(shown, path, stem)| {
            let bytes = fs::read(&path).map_err(Error::io("read", &path))?;
            let needs = needs_of(&shown, &String::from_utf8_lossy(&bytes))?;
            Ok(Source {
                shown,
                path,
                stem,
                hash: ContentHash::of(&bytes),
                needs,
            })
        })
        .collect()
}

/// The signed table of `entries` (docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md, amendment 62, line 13 (b)), by the one
/// writing of its form, `t3dd_gpu_words::write_seal_table` (amendment 72 line 1).
fn table_bytes(entries: &[TableEntry]) -> Result<Vec<u8>> {
    let names: Vec<Vec<&str>> = entries
        .iter()
        .map(|entry| entry.needs.iter().map(String::as_str).collect())
        .collect();
    let written: Vec<SealWritten<'_>> = entries
        .iter()
        .zip(&names)
        .map(|(entry, needs)| SealWritten {
            hash: entry.hash,
            needs,
        })
        .collect();
    let mut table = Vec::new();
    write_seal_table(&written, &mut |bytes| table.extend_from_slice(bytes))
        .map_err(|count| failed(format!("{count} does not fit a word of the signed table")))?;
    Ok(table)
}

/// The signature of `table` by `key`: the one aid of signing of the repository. Deterministic
/// (RFC 8032, no noise): the same table and key give the same signature, so that a package made
/// again from the same sources is the same.
fn sign(key: &KeyPair, table: &[u8]) -> Signature {
    key.sk.sign(table, None)
}

/// The record of what makes the package: the version of `slangc`, the public key, each source
/// and the BLAKE3 hash of its bytes.
fn record_of(version: &str, trust_key: &str, sources: &[Source]) -> String {
    let mut record = format!("{RECORD_FORMAT}\nslangc {version}\ntrust_key {trust_key}\n");
    for source in sources {
        record.push_str(&format!("source {} {}\n", source.shown, source.hash));
    }
    record
}

/// The entry of the table and the line of the result of the artifact of `source`, `bytes`.
fn artifact_of(source: &Source, bytes: &[u8]) -> (TableEntry, SealedArtifact) {
    let hash = ContentHash::of(bytes);
    (
        TableEntry {
            hash,
            needs: source.needs.clone(),
        },
        SealedArtifact {
            source: source.shown.clone(),
            bytes: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
            hash: hash.to_string(),
        },
    )
}

/// The path of the artifact of `stem` in the package `folder`.
fn artifact_path(folder: &Path, stem: &str) -> PathBuf {
    folder.join(format!("{stem}.{ARTIFACT_EXTENSION}"))
}

/// The entries of the table and the artifacts of `sources`, read from the package `folder`, in
/// the order of the sources.
fn artifacts_in(
    folder: &Path,
    sources: &[Source],
) -> Result<(Vec<TableEntry>, Vec<SealedArtifact>)> {
    sources
        .iter()
        .map(|source| {
            let path = artifact_path(folder, &source.stem);
            let bytes = fs::read(&path).map_err(Error::io("read", &path))?;
            Ok(artifact_of(source, &bytes))
        })
        .collect::<Result<Vec<_>>>()
        .map(|read| read.into_iter().unzip())
}

/// The artifacts of the package `folder` when it is whole and made from `record`: its record
/// is `record`, its table is signed by `key`, and each artifact of `sources` is there with the
/// hash the table gives it, in the order of the sources. `None` otherwise.
fn whole_package(
    folder: &Path,
    record: &str,
    key: &PublicKey,
    sources: &[Source],
) -> Option<Vec<SealedArtifact>> {
    if fs::read_to_string(folder.join(RECORD_FILE)).ok()? != record {
        return None;
    }
    let table = fs::read(folder.join(TABLE_FILE)).ok()?;
    let signature = Signature::from_slice(&fs::read(folder.join(SIGNATURE_FILE)).ok()?).ok()?;
    key.verify(&table, &signature).ok()?;
    let (entries, artifacts) = artifacts_in(folder, sources).ok()?;
    (table_bytes(&entries).ok()? == table).then_some(artifacts)
}

/// A folder made beside the package, removed when it goes unless it was put in its place.
struct MadeFolder(Option<PathBuf>);

impl Drop for MadeFolder {
    fn drop(&mut self) {
        if let Some(folder) = self.0.take() {
            // A folder that cannot be removed is left beside the package, under the target
            // directory, which `cargo clean` empties: the seal does not depend on it.
            let _removed = fs::remove_dir_all(folder).is_ok();
        }
    }
}

/// Compiles `source` into `artifact` by `slangc`.
fn compile(slangc: &Path, source: &Source, artifact: &Path) -> std::result::Result<(), SealError> {
    let mut command = Command::new(slangc);
    command
        .arg(&source.path)
        .args(SLANGC_TARGET)
        .arg(SLANGC_OUTPUT_OPTION)
        .arg(artifact);
    process::capture(&mut command).map_err(|error| {
        SealError::Compile(failed(format!(
            "slangc refused the source {}: {error}",
            source.shown
        )))
    })?;
    if !artifact.is_file() {
        return Err(SealError::Compile(failed(format!(
            "`{}` wrote no artifact",
            process::describe(&command)
        ))));
    }
    Ok(())
}

/// Refuses two of `sources` whose artifacts are one file in `made`, the folder of the package
/// being made: the system itself says it, which may read as one two names of other letters (an
/// accent written as one character or as two). [`listed_sources`] refuses before it, on any
/// system, the names that differ by their case alone.
fn refuse_shared_artifacts(made: &Path, sources: &[Source]) -> std::result::Result<(), SealError> {
    for source in sources {
        let artifact = artifact_path(made, &source.stem);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&artifact)
        {
            Ok(_made) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(SealError::Sources(failed(format!(
                    "{} and another source would both make the artifact \
                     `{}.{ARTIFACT_EXTENSION}` on this system, which reads their names as one: \
                     rename one",
                    source.shown, source.stem
                ))));
            }
            Err(error) => return Err(SealError::Write(Error::io("create", &artifact)(error))),
        }
    }
    // None is left: an artifact that `slangc` does not write is missing, never empty.
    for source in sources {
        let artifact = artifact_path(made, &source.stem);
        fs::remove_file(&artifact)
            .map_err(Error::io("remove", &artifact))
            .map_err(SealError::Write)?;
    }
    Ok(())
}

/// Refuses a source whose text changed since `sources` was read: what `slangc` compiled may be
/// another text than the one whose hash and needs the package would say, and the next seal would
/// take that package for the old text.
fn refuse_changed_sources(sources: &[Source]) -> std::result::Result<(), SealError> {
    for source in sources {
        let bytes = fs::read(&source.path)
            .map_err(Error::io("read", &source.path))
            .map_err(SealError::Sources)?;
        if ContentHash::of(&bytes) != source.hash {
            return Err(SealError::Sources(failed(format!(
                "{} changed while it was compiled: seal again",
                source.shown
            ))));
        }
    }
    Ok(())
}

/// Makes the package of `sources` in `folder`, beside it then put in its place: the artifacts by
/// `slangc`, one process per source, all at once, the signed table, its signature, the record
/// last.
fn make_package(
    folder: &Path,
    slangc: &Path,
    key: &KeyPair,
    sources: &[Source],
    record: &str,
) -> std::result::Result<Vec<SealedArtifact>, SealError> {
    let parent = folder.parent().unwrap_or(folder);
    fs::create_dir_all(parent)
        .map_err(Error::io("create directory", parent))
        .map_err(SealError::Write)?;
    let made = beside(folder, MADE_SUFFIX);
    fs::create_dir(&made)
        .map_err(Error::io("create directory", &made))
        .map_err(SealError::Write)?;
    let mut guard = MadeFolder(Some(made.clone()));
    refuse_shared_artifacts(&made, sources)?;
    // The sources do not depend on one another: each compiles in its own process, all at once;
    // the first failure, in the order of the sources, is said.
    std::thread::scope(|scope| {
        let compiling: Vec<_> = sources
            .iter()
            .map(|source| {
                let artifact = artifact_path(&made, &source.stem);
                scope.spawn(move || compile(slangc, source, &artifact))
            })
            .collect();
        compiling
            .into_iter()
            .map(|compiled| {
                compiled
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect::<std::result::Result<Vec<()>, SealError>>()
    })?;
    refuse_changed_sources(sources)?;
    let (entries, artifacts) = artifacts_in(&made, sources).map_err(SealError::Write)?;
    let table = table_bytes(&entries).map_err(SealError::Write)?;
    let signature = sign(key, &table);
    let write = |file: &str, bytes: &[u8]| {
        let path = made.join(file);
        fs::write(&path, bytes)
            .map_err(Error::io("write", &path))
            .map_err(SealError::Write)
    };
    write(TABLE_FILE, &table)?;
    write(SIGNATURE_FILE, signature.as_ref())?;
    write(RECORD_FILE, record.as_bytes())?;
    put_in_place(&made, folder).map_err(SealError::Write)?;
    guard.0 = None;
    Ok(artifacts)
}

/// Removes the folders a stopped call left beside the package `folder`, made (`.new-*`) or set
/// aside (`.old-*`): called under the lock of the package, while no other call makes one.
fn sweep_beside_package(folder: &Path) {
    let Some(parent) = folder.parent() else {
        return;
    };
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    let made = beside_prefix(folder, MADE_SUFFIX);
    let old = beside_prefix(folder, OLD_SUFFIX);
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.as_encoded_bytes();
        if name.starts_with(made.as_encoded_bytes()) || name.starts_with(old.as_encoded_bytes()) {
            // One that cannot be removed now is tried again by the next seal.
            let _removed = fs::remove_dir_all(entry.path()).is_ok();
        }
    }
}

/// The file of the lock of the package `folder`, beside it: `<package>.lock`.
fn lock_path(folder: &Path) -> PathBuf {
    folder.with_file_name(marked_name(folder, LOCK_SUFFIX))
}

/// The lock of the package `folder`, held until the file it gives back goes: a file beside it,
/// `<package>.lock`, locked whole by the system, so that two seals never read, sweep, make or put
/// the package in place at once. The second waits, then finds the package the first made.
fn lock_package(folder: &Path) -> Result<fs::File> {
    let parent = folder.parent().unwrap_or(folder);
    fs::create_dir_all(parent).map_err(Error::io("create directory", parent))?;
    let path = lock_path(folder);
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(Error::io("open", &path))?;
    file.lock().map_err(Error::io("lock", &path))?;
    Ok(file)
}

/// Puts the package made in `made` at `folder`, under the lock of the package: the old one set
/// aside, the new one renamed, the old one removed. When the rename fails, the old one is put
/// back and the failure said, `made` left to its caller.
fn put_in_place(made: &Path, folder: &Path) -> Result<()> {
    let aside = beside(folder, OLD_SUFFIX);
    let set_aside = match fs::rename(folder, &aside) {
        Ok(()) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(Error::io("rename", folder)(error)),
    };
    let remove_aside = || {
        if set_aside {
            // One that cannot be removed stays beside the package, under the target directory,
            // which `cargo clean` empties.
            let _removed = fs::remove_dir_all(&aside).is_ok();
        }
    };
    match fs::rename(made, folder) {
        Ok(()) => {
            remove_aside();
            Ok(())
        }
        Err(error) => {
            if set_aside {
                let _put_back = fs::rename(&aside, folder).is_ok();
            }
            Err(Error::io("rename", made)(error))
        }
    }
}

/// The folder of the package: the setting `dev.test_shaders.target_dir` under the target
/// directory `target_directory`.
pub fn package_dir(target_directory: &Path, settings: &TestShadersSettings) -> Result<PathBuf> {
    crate::shipped_build::folder_under_target(
        target_directory,
        &settings.target_dir,
        TestShadersSettings::TARGET_DIR,
    )
}

/// Seals the test shaders as `request` asks (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, amendment 49, points 1 to
/// 4; amendment 50): the key drawn if it is not there, even when the seal does nothing, so that
/// the builds stay the same from one day to the next. Without Metal, nothing is compiled
/// (`not_apple`), and a key that cannot be drawn is said in `key_failure`, its `trust_key` empty,
/// never a failure. With Metal: the key must be drawn; a `slangc` named that is not a file fails;
/// none named nor found compiles nothing (`no_slangc`); otherwise the sources are read, then,
/// under the lock of the package, what stopped calls left beside it is swept, and the package is
/// made again when what makes it changed, or when asked.
pub fn seal(request: &SealRequest<'_>) -> std::result::Result<Sealed, SealError> {
    let package_dir =
        package_dir(request.target_directory, request.settings).map_err(SealError::TargetDir)?;
    let skipped = |skipped: Skipped, trust_key: String, key_failure: Option<String>| Sealed {
        skipped: Some(skipped),
        package_dir: package_dir.clone(),
        trust_key,
        key_failure,
        slangc: None,
        resealed: false,
        artifacts: Vec::new(),
    };
    // Without Metal nothing is signed: a key that cannot be drawn is said, never a failure
    // (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, amendment 50, point 10).
    if !request.metal {
        return Ok(match machine_key(request.data_folder) {
            Ok(key) => skipped(Skipped::NotApple, key_text(&key.pk), None),
            Err(error) => skipped(Skipped::NotApple, String::new(), Some(error.to_string())),
        });
    }
    let key = machine_key(request.data_folder).map_err(SealError::Key)?;
    let trust_key = key_text(&key.pk);
    let found = find_slangc(
        request.root,
        &request.settings.slangc,
        request.slangc_variable.as_deref(),
        request.search_path.as_deref(),
    )
    .map_err(SealError::Slangc)?;
    let Some(slangc) = found else {
        return Ok(skipped(Skipped::NoSlangc, trust_key, None));
    };
    let entries = crate::settings::texts(&request.settings.sources);
    let sources = sources_of(request.root, &entries).map_err(SealError::Sources)?;
    let version = slangc_version(&slangc).map_err(SealError::Compile)?;
    let record = record_of(&version, &trust_key, &sources);
    let _lock = lock_package(&package_dir).map_err(SealError::Write)?;
    sweep_beside_package(&package_dir);
    let kept = (!request.force)
        .then(|| whole_package(&package_dir, &record, &key.pk, &sources))
        .flatten();
    let (artifacts, resealed) = match kept {
        Some(artifacts) => (artifacts, false),
        None => (
            make_package(&package_dir, &slangc, &key, &sources, &record)?,
            true,
        ),
    };
    Ok(Sealed {
        skipped: None,
        package_dir,
        trust_key,
        key_failure: None,
        slangc: Some(Slangc {
            path: slangc,
            version,
        }),
        resealed,
        artifacts,
    })
}

/// Fixed (format): what starts the line of comment of [`shell_exports`] that says why nothing
/// was compiled; `tools/check.sh` reads it.
const SKIPPED_LINE: &str = "# skipped: ";

/// The two lines a launch of the tests by hand takes again, and `tools/check.sh` evaluates:
/// `export` of the two variables, each value quoted for a shell, one text; when nothing was
/// compiled, a third, a comment a shell passes over, `# skipped: <reason>`.
pub fn shell_exports(sealed: &Sealed) -> String {
    let mut exports = format!(
        "export {TRUST_KEY_VARIABLE}={}\nexport {PACKAGE_VARIABLE}={}",
        bench_runner::quote(&sealed.trust_key),
        bench_runner::quote(&sealed.package_dir.to_string_lossy())
    );
    if let Some(skipped) = sealed.skipped {
        exports.push_str(&format!("\n{SKIPPED_LINE}{}", skipped.name()));
    }
    exports
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use t3dd_base::test_support::{TestFolder, write_file};
    use t3dd_collections::{CONTENT_HASH_BYTES, ContentHash};
    use t3dd_gpu_words::{PathId, PathSet, SealEntry, SealTable};

    use super::{
        KEY_FOLDER, SEED_FILE, SealError, SealRequest, Sealed, Skipped, TableEntry, machine_key,
        seal, sign, table_bytes,
    };
    use crate::settings::TestShadersSettings;
    #[cfg(unix)]
    use crate::test_support::TemporaryDirectory;
    use crate::workspace::DEFAULT_BUILD_FOLDER;

    /// The outcome of a test: an error of the tool or of the system fails it.
    type Outcome = std::result::Result<(), Box<dyn std::error::Error>>;

    /// The names of what the folder `path` holds.
    fn names(path: &Path) -> std::io::Result<Vec<std::ffi::OsString>> {
        std::fs::read_dir(path)?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect()
    }

    /// The folder of the package the settings of a test name, under the build directory.
    const PACKAGE_FOLDER: &str = "test-shaders";

    /// The settings of a test: the sources of `sources`, `slangc` the compiler named (empty:
    /// none), the package in [`PACKAGE_FOLDER`].
    fn settings_of(sources: &[&str], slangc: &str) -> TestShadersSettings {
        let sources: Vec<String> = sources.iter().map(|&source| source.to_owned()).collect();
        TestShadersSettings {
            sources: t3dd_settings::SettingList::of(&sources),
            target_dir: PACKAGE_FOLDER.to_owned(),
            slangc: slangc.to_owned(),
        }
    }

    /// The request of a test: in the repository `root`, its target directory under it, the data
    /// `data`, neither `T3DD_SLANGC` nor a `PATH`.
    fn request<'a>(
        root: &'a Path,
        target: &'a Path,
        settings: &'a TestShadersSettings,
        data: Option<&'a Path>,
        metal: bool,
        force: bool,
    ) -> SealRequest<'a> {
        SealRequest {
            root,
            target_directory: target,
            settings,
            slangc_variable: None,
            search_path: None,
            data_folder: data,
            metal,
            force,
        }
    }

    /// Seals in the repository `root`, on a system with Metal.
    fn sealed(
        root: &Path,
        settings: &TestShadersSettings,
        data: &Path,
        force: bool,
    ) -> std::result::Result<Sealed, SealError> {
        let target = root.join(DEFAULT_BUILD_FOLDER);
        seal(&request(root, &target, settings, Some(data), true, force))
    }

    /// What the seal passed, or the test fails saying `what`.
    fn passed(result: std::result::Result<Sealed, SealError>, what: &str) -> Sealed {
        result.unwrap_or_else(|failure| panic!("{what}: {failure:?}"))
    }

    /// A `slangc` of the tests, a script in `folder`: `-v` writes the text of the file `version`
    /// of `folder`; a compilation copies its source into its artifact and adds a line to the file
    /// `runs`, which counts them. Its path, as a setting names it.
    #[cfg(unix)]
    fn fake_slangc(folder: &TemporaryDirectory, version: &str) -> crate::error::Result<String> {
        folder.write("version", version);
        crate::test_support::executable_script(
            folder,
            "slangc",
            &format!(
                "if [ \"$1\" = -v ]; then cat '{dir}/version' >&2; exit 0; fi\n\
                 echo run >> '{dir}/runs'\ncp \"$1\" \"$5\"\n",
                dir = folder.path().display()
            ),
        )
        .map(|program| program.to_string_lossy().into_owned())
    }

    /// The compilations the `slangc` of the tests in `folder` ran.
    #[cfg(unix)]
    fn runs(folder: &Path) -> usize {
        std::fs::read_to_string(folder.join("runs")).map_or(0, |runs| runs.lines().count())
    }

    /// A second call does not run `slangc` when nothing changed; a source changed, or `force`,
    /// makes the package again. Fault posed: the record of the package left out of the
    /// comparison, the second call compiles.
    #[cfg(unix)]
    #[test]
    fn seal_makes_the_package_once() -> Outcome {
        let folder = TestFolder::new("seal-once");
        let root = folder.path().join("repository");
        write_file(&root.join("shaders/triangle.slang"), "triangle");
        write_file(&root.join("shaders/notes.txt"), "not a source");
        let tools = TemporaryDirectory::create("seal-once-tools");
        let settings = settings_of(&["shaders"], &fake_slangc(&tools, "2026.24")?);
        let data = folder.path().join("data");
        let first = passed(sealed(&root, &settings, &data, false), "the first seal");
        assert!(first.resealed);
        assert_eq!(first.skipped, None);
        assert_eq!(
            first.package_dir,
            root.join(DEFAULT_BUILD_FOLDER).join(PACKAGE_FOLDER)
        );
        assert_eq!(first.artifacts.len(), 1);
        assert_eq!(first.artifacts[0].source, "shaders/triangle.slang");
        assert_eq!(first.artifacts[0].bytes, 8);
        assert_eq!(runs(tools.path()), 1);
        let second = passed(sealed(&root, &settings, &data, false), "the second seal");
        assert!(!second.resealed);
        assert_eq!(second.artifacts, first.artifacts);
        assert_eq!(runs(tools.path()), 1, "nothing changed: slangc is not run");
        write_file(
            &root.join("shaders/triangle.slang"),
            "\u{feff}// A triangle.\n\n// t3dd-needs: mesh_shader\nshader, changed",
        );
        let changed = passed(
            sealed(&root, &settings, &data, false),
            "the seal of a changed source",
        );
        assert!(changed.resealed);
        assert_eq!(runs(tools.path()), 2);
        let forced = passed(sealed(&root, &settings, &data, true), "the forced seal");
        assert!(forced.resealed);
        assert_eq!(runs(tools.path()), 3);
        // The package is whole: its table, signed by the key of the machine, holds the hash of
        // its one artifact and the capability its head needs; nothing is left beside it.
        let package = &forced.package_dir;
        let table = std::fs::read(package.join(super::TABLE_FILE))?;
        let signature = ed25519_compact::Signature::from_slice(&std::fs::read(
            package.join(super::SIGNATURE_FILE),
        )?)
        .unwrap_or_else(|_| panic!("the signature reads"));
        let key = machine_key(Some(&data))?;
        assert!(key.pk.verify(&table, &signature).is_ok());
        let hash =
            t3dd_collections::ContentHash::of(&std::fs::read(package.join("triangle.metallib"))?);
        assert_eq!(
            table,
            table_bytes(&[TableEntry {
                hash,
                needs: vec!["mesh_shader".to_owned()]
            }])?
        );
        let mut beside = names(&root.join(DEFAULT_BUILD_FOLDER))?;
        beside.sort();
        let lock = super::lock_path(Path::new(PACKAGE_FOLDER));
        assert_eq!(
            beside,
            [Path::new(PACKAGE_FOLDER).as_os_str(), lock.as_os_str()],
            "the old package is removed"
        );
        Ok(())
    }

    /// The seal from end to end, on a system with Metal and the real `slangc` (`T3DD_SLANGC`, or
    /// the first of the `PATH`): a source of a triangle compiled into a `metallib` of Metal, the
    /// table holding its hash, signed by the key of the machine of the test. Elsewhere it says
    /// `skipped:` and passes (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, amendment 49, point 10, the criterion of
    /// the end of the lot).
    #[test]
    fn the_real_slangc_seals_a_triangle() -> Outcome {
        // A relative `T3DD_SLANGC` is read from the root of the repository, as the seal reads it.
        let repository = bench_runner::test_support::repository_root();
        let found = super::find_slangc(
            repository,
            "",
            std::env::var_os(super::SLANGC_VARIABLE).as_deref(),
            std::env::var_os("PATH").as_deref(),
        )?;
        let Some(slangc) = found.filter(|_| super::host_has_metal()) else {
            println!("skipped: no slangc on a system with Metal");
            return Ok(());
        };
        let folder = TestFolder::new("seal-real");
        let root = folder.path().join("repository");
        write_file(
            &root.join("shaders/triangle.slang"),
            "// A triangle of one color.\n\
             struct VertexOut { float4 position : SV_Position; };\n\
             [shader(\"vertex\")]\n\
             VertexOut vertexMain(uint id : SV_VertexID)\n\
             {\n    VertexOut o;\n\
                 float2 p = float2(float(id & 1u), float(id >> 1u));\n\
                 o.position = float4(p * 2.0 - 1.0, 0.0, 1.0);\n    return o;\n}\n\
             [shader(\"fragment\")]\n\
             float4 fragmentMain() : SV_Target { return float4(1.0, 0.0, 0.0, 1.0); }\n",
        );
        let settings = settings_of(&["shaders"], &slangc.to_string_lossy());
        let data = folder.path().join("data");
        let sealed = passed(
            sealed(&root, &settings, &data, false),
            "the seal by the real slangc",
        );
        let package = &sealed.package_dir;
        let metallib = std::fs::read(package.join("triangle.metallib"))?;
        assert_eq!(
            metallib.get(..4),
            Some(b"MTLB".as_slice()),
            "a library of Metal"
        );
        let hash = t3dd_collections::ContentHash::of(&metallib);
        assert_eq!(sealed.artifacts[0].hash, hash.to_string());
        let table = std::fs::read(package.join(super::TABLE_FILE))?;
        assert_eq!(
            table,
            table_bytes(&[TableEntry {
                hash,
                needs: Vec::new()
            }])?
        );
        let signature = ed25519_compact::Signature::from_slice(&std::fs::read(
            package.join(super::SIGNATURE_FILE),
        )?)
        .unwrap_or_else(|_| panic!("the signature reads"));
        assert!(
            machine_key(Some(&data))?
                .pk
                .verify(&table, &signature)
                .is_ok()
        );
        println!(
            "sealed by {} into {}: triangle.metallib {} bytes, table {} bytes",
            slangc.display(),
            package.display(),
            metallib.len(),
            table.len()
        );
        Ok(())
    }

    /// A new version of `slangc` makes the package again.
    #[cfg(unix)]
    #[test]
    fn seal_redoes_the_package_when_slangc_changes() -> Outcome {
        let folder = TestFolder::new("seal-slangc");
        let root = folder.path().join("repository");
        write_file(&root.join("shaders/triangle.slang"), "triangle");
        let tools = TemporaryDirectory::create("seal-slangc-tools");
        let settings = settings_of(&["shaders"], &fake_slangc(&tools, "2026.24")?);
        let data = folder.path().join("data");
        let before = passed(sealed(&root, &settings, &data, false), "the first seal");
        assert_eq!(
            before.slangc.as_ref().map(|slangc| slangc.version.as_str()),
            Some("2026.24")
        );
        tools.write("version", "2026.25");
        let after = passed(sealed(&root, &settings, &data, false), "the second seal");
        assert!(after.resealed);
        assert_eq!(runs(tools.path()), 2);
        Ok(())
    }

    /// A seed, or a folder of the key, whose rights let others in is refused with the `chmod`
    /// that narrows them, never taken back nor replaced. Fault posed: the folder left unread, its
    /// wide rights pass.
    #[cfg(unix)]
    #[test]
    fn seal_refuses_a_key_with_wide_rights() -> Outcome {
        use std::os::unix::fs::PermissionsExt;
        let folder = TestFolder::new("seal-rights");
        let data = folder.path().join("data");
        let made = machine_key(Some(&data))?;
        let key_folder = data.join(KEY_FOLDER);
        let seed = key_folder.join(SEED_FILE);
        let mode = std::fs::metadata(&seed)?.permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let folder_mode = std::fs::metadata(&key_folder)?.permissions().mode();
        assert_eq!(folder_mode & 0o777, 0o700);
        let refused = |what: &str| match machine_key(Some(&data)) {
            Ok(_) => panic!("{what} others can read is refused"),
            Err(error) => error.to_string(),
        };
        std::fs::set_permissions(&seed, std::fs::Permissions::from_mode(0o644))?;
        let error = refused("a seed");
        assert!(error.contains("chmod 600"), "{error}");
        let root = folder.path().join("repository");
        assert!(matches!(
            sealed(&root, &settings_of(&["shaders"], ""), &data, false),
            Err(SealError::Key(_))
        ));
        std::fs::set_permissions(&seed, std::fs::Permissions::from_mode(0o600))?;
        std::fs::set_permissions(&key_folder, std::fs::Permissions::from_mode(0o755))?;
        let error = refused("a folder");
        assert!(error.contains("chmod 700"), "{error}");
        // Narrowed again, the same key: the seal never replaced it.
        std::fs::set_permissions(&key_folder, std::fs::Permissions::from_mode(0o700))?;
        assert_eq!(machine_key(Some(&data))?.pk, made.pk);
        Ok(())
    }

    /// Without `slangc` named nor found, or without Metal, nothing is compiled and the seal says
    /// why; the key is drawn all the same, so that the builds stay the same from one day to the
    /// next. Without Metal, a key that cannot be drawn is said, never a failure; with Metal, it
    /// fails the seal.
    #[test]
    fn seal_says_skipped_without_slangc() {
        let folder = TestFolder::new("seal-skipped");
        let root = folder.path().join("repository");
        write_file(&root.join("shaders/triangle.slang"), "triangle");
        let target = root.join(DEFAULT_BUILD_FOLDER);
        let data = folder.path().join("data");
        let settings = settings_of(&["shaders"], "");
        let without = passed(
            sealed(&root, &settings, &data, false),
            "the seal without slangc",
        );
        assert_eq!(without.skipped, Some(Skipped::NoSlangc));
        assert!(without.artifacts.is_empty());
        assert!(!without.package_dir.exists());
        assert_eq!(without.trust_key.len(), 64);
        let off_apple = passed(
            seal(&request(
                &root,
                &target,
                &settings,
                Some(&data),
                false,
                false,
            )),
            "the seal without Metal",
        );
        assert_eq!(off_apple.skipped, Some(Skipped::NotApple));
        assert_eq!(off_apple.trust_key, without.trust_key);
        assert_eq!(off_apple.key_failure, None);
        let no_key = passed(
            seal(&request(&root, &target, &settings, None, false, false)),
            "the seal without Metal nor a folder of data",
        );
        assert_eq!(no_key.skipped, Some(Skipped::NotApple));
        assert_eq!(no_key.trust_key, "");
        assert!(no_key.key_failure.is_some());
        assert!(matches!(
            seal(&request(&root, &target, &settings, None, true, false)),
            Err(SealError::Key(_))
        ));
        // Not found in a PATH without it; an empty variable names nothing.
        assert_eq!(
            super::find_slangc(&root, "", None, Some(folder.path().as_os_str())).ok(),
            Some(None)
        );
        assert_eq!(
            super::find_slangc(&root, "", Some(std::ffi::OsStr::new("")), None).ok(),
            Some(None)
        );
    }

    /// A `slangc` named that is not a file fails the seal with its own code, by the setting as by
    /// the variable; a relative path of the setting is read from the root of the repository.
    /// Fault posed: a named path missing taken for « not found », the seal passes as `no_slangc`.
    #[test]
    fn a_named_slangc_that_is_not_a_file_fails() {
        let folder = TestFolder::new("seal-named");
        let root = folder.path().join("repository");
        write_file(&root.join("tools/slangc"), "a program");
        let target = root.join(DEFAULT_BUILD_FOLDER);
        let data = folder.path().join("data");
        let missing = settings_of(&["shaders"], "tools/missing");
        assert!(matches!(
            sealed(&root, &missing, &data, false),
            Err(SealError::Slangc(_))
        ));
        let none = settings_of(&["shaders"], "");
        let mut by_variable = request(&root, &target, &none, Some(&data), true, false);
        by_variable.slangc_variable = Some(folder.path().join("missing").into_os_string());
        assert!(matches!(seal(&by_variable), Err(SealError::Slangc(_))));
        assert_eq!(
            super::find_slangc(&root, "tools/slangc", None, None).ok(),
            Some(Some(root.join("tools/slangc")))
        );
        // A relative variable is read from the root too.
        assert_eq!(
            super::find_slangc(&root, "", Some(std::ffi::OsStr::new("tools/slangc")), None).ok(),
            Some(Some(root.join("tools/slangc")))
        );
        assert!(super::find_slangc(&root, "tools", None, None).is_err());
    }

    /// The package lies under the target directory Cargo gives, `CARGO_TARGET_DIR` followed, and
    /// never outside it.
    #[test]
    fn seal_follows_the_target_dir_of_cargo() -> Outcome {
        let folder = TestFolder::new("seal-target");
        let elsewhere = folder.path().join("elsewhere");
        let metadata = crate::process::capture(
            crate::process::cargo()
                .current_dir(env!("CARGO_MANIFEST_DIR"))
                .env("CARGO_TARGET_DIR", &elsewhere)
                .args([
                    "metadata",
                    "--format-version",
                    "1",
                    "--no-deps",
                    "--offline",
                ]),
        )?;
        let workspace = crate::workspace::Workspace::from_metadata(&metadata)?;
        let settings = TestShadersSettings::default();
        assert_eq!(
            super::package_dir(&workspace.target_directory, &settings)?,
            elsewhere.join("t3dd-test-shaders")
        );
        for outside in ["..", "../t3dd-test-shaders", "/tmp/t3dd-test-shaders", ""] {
            let settings = TestShadersSettings {
                target_dir: outside.to_owned(),
                ..TestShadersSettings::default()
            };
            assert!(
                super::package_dir(&workspace.target_directory, &settings).is_err(),
                "{outside:?}"
            );
        }
        Ok(())
    }

    /// Two calls at once share one seed: one file, one key, whoever made it.
    #[test]
    fn seal_two_callers_share_one_key() -> Outcome {
        for round in 0..16 {
            let folder = TestFolder::new("seal-two");
            let data = folder.path().join("data");
            let start = std::sync::Barrier::new(2);
            let keys: Vec<_> = std::thread::scope(|scope| {
                let callers: Vec<_> = (0..2)
                    .map(|_| {
                        scope.spawn(|| {
                            start.wait();
                            machine_key(Some(&data)).map(|key| key.pk)
                        })
                    })
                    .collect();
                callers
                    .into_iter()
                    .map(|caller| caller.join().unwrap_or_else(|_| panic!("a caller ends")))
                    .collect()
            });
            let [Ok(first), Ok(second)] = keys.as_slice() else {
                panic!("round {round}: both callers have a key: {keys:?}");
            };
            assert_eq!(first, second, "round {round}");
            assert_eq!(
                names(&data.join(KEY_FOLDER))?,
                [SEED_FILE],
                "round {round}: one file, the seed"
            );
        }
        Ok(())
    }

    /// The files a stopped call left beside the seed are swept by the next call; any other file
    /// of the folder stays. Fault posed: the sweep taken away, the file stays.
    #[test]
    fn seeds_left_beside_are_swept() -> Outcome {
        let folder = TestFolder::new("seal-sweep");
        let data = folder.path().join("data");
        let made = machine_key(Some(&data))?;
        let key_folder = data.join(KEY_FOLDER);
        write_file(&key_folder.join("seed.new-1-2"), "left by a stop");
        write_file(&key_folder.join("notes"), "kept");
        assert_eq!(machine_key(Some(&data))?.pk, made.pk);
        assert!(!key_folder.join("seed.new-1-2").exists());
        assert!(key_folder.join("notes").exists());
        Ok(())
    }

    /// The new package is put in its place and the old one removed; when the rename fails, the
    /// old one is put back. Fault posed: the old one removed before the rename, it is lost.
    #[test]
    fn the_package_is_put_in_place_whole() -> Outcome {
        let folder = TestFolder::new("seal-place");
        let package = folder.path().join("package");
        let made = folder.path().join("made");
        write_file(&package.join("table"), "old");
        write_file(&made.join("table"), "new");
        super::put_in_place(&made, &package)?;
        assert_eq!(std::fs::read_to_string(package.join("table"))?, "new");
        assert_eq!(names(folder.path())?, ["package"], "nothing left beside");
        // The rename fails (nothing was made): the old one comes back.
        let gone = folder.path().join("gone");
        assert!(super::put_in_place(&gone, &package).is_err());
        assert_eq!(std::fs::read_to_string(package.join("table"))?, "new");
        assert_eq!(names(folder.path())?, ["package"], "nothing left beside");
        Ok(())
    }

    /// What stopped calls left beside the package, made or set aside, is swept by the next seal,
    /// under the lock of the package; any other folder stays. Fault posed: the sweep taken away,
    /// the folders stay.
    #[test]
    fn folders_left_beside_the_package_are_swept() {
        let folder = TestFolder::new("seal-sweep-package");
        let package = folder.path().join("test-shaders");
        write_file(&folder.path().join("test-shaders.new-1-2/table"), "made");
        write_file(&folder.path().join("test-shaders.old-1-3/table"), "old");
        write_file(&folder.path().join("other/table"), "kept");
        let lock = super::lock_package(&package)
            .unwrap_or_else(|error| panic!("the lock of the package is taken: {error}"));
        super::sweep_beside_package(&package);
        drop(lock);
        let mut left = names(folder.path()).unwrap_or_else(|error| panic!("{error}"));
        left.sort();
        let lock = super::lock_path(Path::new("test-shaders"));
        // The form of the name of the lock, pinned: `<package>.lock`.
        assert_eq!(lock, Path::new("test-shaders.lock"));
        assert_eq!(left, [std::ffi::OsStr::new("other"), lock.as_os_str()]);
    }

    /// The signed table has the form its reader reads (its bytes are held once, by the test
    /// `signed_table_form_is_unchanged` of `t3dd_gpu_words`, docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md amendment 72
    /// line 1), and its signature verifies under the key that signed it only, for those bytes
    /// only.
    #[test]
    fn the_signed_table_has_its_form() -> Outcome {
        let first = ContentHash([7; CONTENT_HASH_BYTES]);
        let second = ContentHash([9; CONTENT_HASH_BYTES]);
        let table = table_bytes(&[
            TableEntry {
                hash: first,
                needs: vec!["mesh_shader".to_owned()],
            },
            TableEntry {
                hash: second,
                needs: Vec::new(),
            },
        ])?;
        let mut read = Vec::new();
        let head = SealTable::open(&table);
        let whole = head.and_then(|head| head.read(&mut |entry| read.push(entry)));
        assert_eq!(whole, Some(()));
        let mesh = PathSet::EMPTY.with(PathId::MESH_SHADER);
        assert_eq!(
            read,
            [
                SealEntry {
                    hash: first,
                    needs: mesh,
                },
                SealEntry {
                    hash: second,
                    needs: PathSet::EMPTY,
                },
            ]
        );
        let folder = TestFolder::new("seal-table");
        let key = machine_key(Some(folder.path()))?;
        let signature = sign(&key, &table);
        assert!(key.pk.verify(&table, &signature).is_ok());
        assert_eq!(
            sign(&key, &table),
            signature,
            "the same table, the same signature"
        );
        let other = ed25519_compact::KeyPair::from_seed(ed25519_compact::Seed::new([3; 32]));
        assert!(other.pk.verify(&table, &signature).is_err());
        let mut changed = table.clone();
        changed[8] ^= 1;
        assert!(key.pk.verify(&changed, &signature).is_err());
        Ok(())
    }

    /// Two sources that would make one artifact, their names compared without case, are refused
    /// with the code of the sources, never that of a compilation; a path where nothing lies
    /// gives nothing. Fault posed: the names compared with their case, `Triangle` and `triangle`
    /// pass.
    #[test]
    fn two_sources_of_one_artifact_are_refused() {
        let folder = TestFolder::new("seal-stems");
        let root = folder.path();
        write_file(&root.join("a/Triangle.slang"), "a");
        write_file(&root.join("b/triangle.slang"), "b");
        assert!(super::sources_of(root, &["a".to_owned(), "b".to_owned()]).is_err());
        assert_eq!(
            super::sources_of(root, &["a".to_owned(), "missing".to_owned()])
                .map(|sources| sources.len())
                .ok(),
            Some(1)
        );
        // The sources are read before `slangc` runs: any file stands for it here.
        let settings = settings_of(&["a", "b"], "a/Triangle.slang");
        assert!(matches!(
            sealed(root, &settings, &root.join("data"), false),
            Err(SealError::Sources(_))
        ));
    }

    /// Two sources whose names the system reads as one, an accent written as one character or as
    /// two, are refused on such a system, and make two artifacts on another.
    #[cfg(unix)]
    #[test]
    fn two_sources_the_system_reads_as_one_are_refused() -> Outcome {
        let folder = TestFolder::new("seal-accents");
        let root = folder.path().join("repository");
        write_file(&root.join("a/\u{e9}.slang"), "a");
        write_file(&root.join("b/e\u{301}.slang"), "b");
        let one_name = root.join("a/e\u{301}.slang").exists();
        let tools = TemporaryDirectory::create("seal-accents-tools");
        let settings = settings_of(&["a", "b"], &fake_slangc(&tools, "2026.24")?);
        let result = sealed(&root, &settings, &folder.path().join("data"), false);
        if one_name {
            assert!(matches!(&result, Err(SealError::Sources(_))), "{result:?}");
            assert_eq!(runs(tools.path()), 0);
        } else {
            assert_eq!(passed(result, "two names").artifacts.len(), 2);
        }
        Ok(())
    }

    /// A source written again while it is compiled makes no package: the next seal compiles it.
    #[cfg(unix)]
    #[test]
    fn a_source_changed_during_the_seal_makes_no_package() -> Outcome {
        let folder = TestFolder::new("seal-changed");
        let root = folder.path().join("repository");
        write_file(&root.join("shaders/triangle.slang"), "before");
        let tools = TemporaryDirectory::create("seal-changed-tools");
        let settings = settings_of(&["shaders"], &fake_slangc(&tools, "2026.24")?);
        let program = std::fs::read_to_string(&settings.slangc)?;
        std::fs::write(
            &settings.slangc,
            format!("{program}printf after > \"$1\"\n"),
        )?;
        let data = folder.path().join("data");
        let result = sealed(&root, &settings, &data, false);
        assert!(matches!(&result, Err(SealError::Sources(_))), "{result:?}");
        // What the source holds now is what the compiler writes again: the seal passes.
        let after = passed(sealed(&root, &settings, &data, false), "the second seal");
        assert!(after.resealed);
        assert_eq!(runs(tools.path()), 2);
        Ok(())
    }

    /// The head of a source names the capabilities it needs, each once; a name that is not one
    /// is refused, as is a line that names it past the head of the source.
    #[test]
    fn the_head_of_a_source_names_what_it_needs() {
        assert_eq!(
            super::needs_of(
                "a",
                "// A shader.\n// t3dd-needs: mesh_shader, atomics_64\n\
                 // t3dd-needs: mesh_shader\nshader"
            )
            .ok(),
            Some(vec!["mesh_shader".to_owned(), "atomics_64".to_owned()])
        );
        // The mark of the order of the bytes and the empty lines of the head are skipped.
        assert_eq!(
            super::needs_of(
                "a",
                "\u{feff}\n// A shader.\n\n  // t3dd-needs: mesh_shader\nshader"
            )
            .ok(),
            Some(vec!["mesh_shader".to_owned()])
        );
        assert_eq!(super::needs_of("a", "shader").ok(), Some(Vec::new()));
        for refused in [
            "// t3dd-needs: Mesh",
            "// t3dd-needs: mesh,",
            "// t3dd-needs:",
            // Not read as the mark: refused, never passed over.
            "// t3dd-needs mesh_shader",
            "//t3dd-needs: mesh_shader",
            "/* t3dd-needs: mesh_shader */",
            // Past the head of the source.
            "// A shader.\nshader\n// t3dd-needs: mesh_shader",
        ] {
            assert!(super::needs_of("a", refused).is_err(), "{refused}");
        }
    }
}

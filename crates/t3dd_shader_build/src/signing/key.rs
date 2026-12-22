//! **The key of development of the machine**: a seed of Ed25519 drawn once, at the first call,
//! kept in the folder of data of the person, never in a repository. It cannot be made again:
//! losing it changes the key of the build and refuses every package made before. Its folder is
//! `0700`, its file `0600` on the systems of the Unix family, set when they are made; a folder or
//! a file whose rights are wider is refused, never taken back in silence. Two calls at once share
//! one seed: the file is published whole by one link that never replaces a file, and the call
//! whose link finds a seed there reads it.

use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use ed25519_compact::Seed;
pub use ed25519_compact::{KeyPair, PublicKey, Signature};

use super::SigningError;

// The bytes a refusal says are those of the seed the crate of the signature takes.
const _: () = assert!(super::SEED_BYTES == Seed::BYTES);

/// Fixed (structure): the folder of the key of development, under the folder of data of the
/// person.
pub const KEY_FOLDER: &str =
    t3dd_base::joined_text!(t3dd_user_folders::ENGINE_USER_FOLDER, "/dev-shader-key");

/// Fixed (structure): the file of the seed of the key, in [`KEY_FOLDER`].
pub const SEED_FILE: &str = "seed";

/// Fixed (structure): what is added to the name of a file made beside its place, before it is put
/// there.
const MADE_SUFFIX: &str = "new";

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

/// The count of the files this process makes beside their place, so that two of its threads never
/// draw one name.
static MADE: AtomicU64 = AtomicU64::new(0);

/// The file of the seed of the key under the folder of data `data`.
fn seed_path(data: Option<&Path>) -> Result<PathBuf, SigningError> {
    data.map(|data| data.join(KEY_FOLDER).join(SEED_FILE))
        .ok_or(SigningError::NoDataFolder)
}

/// The key read from the file of the seed `path`: `None` when there is none. With `rights`, a file
/// whose rights are wider than its owner's is refused.
fn read_seed(path: &Path, rights: bool) -> Result<Option<KeyPair>, SigningError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(SigningError::file("read", path)(error)),
    };
    if !metadata.is_file() {
        return Err(SigningError::NotAFile {
            path: path.to_path_buf(),
        });
    }
    if rights {
        refuse_wide_key(path, &metadata)?;
    }
    let bytes = fs::read(path).map_err(SigningError::file("read", path))?;
    let damaged = || SigningError::Damaged {
        path: path.to_path_buf(),
        bytes: bytes.len(),
    };
    let seed = Seed::from_slice(&bytes).map_err(|_| damaged())?;
    KeyPair::try_from_seed(seed)
        .map(Some)
        .map_err(|_| damaged())
}

/// Refuses the key whose seed is `path`, of `metadata`, when the rights of its folder or of its
/// file let the group or the others in.
#[cfg(unix)]
fn refuse_wide_key(path: &Path, metadata: &fs::Metadata) -> Result<(), SigningError> {
    if let Some(folder) = path.parent() {
        let folder_metadata = fs::metadata(folder).map_err(SigningError::file("read", folder))?;
        refuse_wide_rights(folder, &folder_metadata, KEY_FOLDER_MODE)?;
    }
    refuse_wide_rights(path, metadata, SEED_FILE_MODE)
}

/// Refuses the folder of the key or the file of the seed, `path`, whose rights let the group or
/// the others in; `narrowed` are the rights it must have.
#[cfg(unix)]
fn refuse_wide_rights(
    path: &Path,
    metadata: &fs::Metadata,
    narrowed: u32,
) -> Result<(), SigningError> {
    use std::os::unix::fs::PermissionsExt;
    let mode = metadata.permissions().mode();
    if mode & SHARED_RIGHTS != 0 {
        return Err(SigningError::WideRights {
            path: path.to_path_buf(),
            mode: mode & (KEY_FOLDER_MODE | SHARED_RIGHTS),
            narrowed,
        });
    }
    Ok(())
}

/// Windows: the folder of data of the person is hers alone by default, which is not changed here.
#[cfg(not(unix))]
fn refuse_wide_key(_path: &Path, _metadata: &fs::Metadata) -> Result<(), SigningError> {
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
fn make_key_folder(folder: &Path) -> Result<(), SigningError> {
    if let Some(parent) = folder.parent() {
        fs::create_dir_all(parent).map_err(SigningError::file("create directory", parent))?;
    }
    match key_folder_builder().create(folder) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(SigningError::file("create directory", folder)(error)),
    }
}

/// The start of the name of what is made beside the seed `path`, which [`publish_seed`] draws and
/// [`sweep_fresh_seeds`] looks for.
fn fresh_prefix(path: &Path) -> OsString {
    let mut prefix = path.file_name().unwrap_or(OsStr::new(SEED_FILE)).to_owned();
    prefix.push(format!(".{MADE_SUFFIX}-"));
    prefix
}

/// Removes the files a stopped call left beside the seed `path`, once a seed is there: a call that
/// still writes one finds the seed when its link fails, and reads it.
fn sweep_fresh_seeds(path: &Path) {
    let Some(folder) = path.parent() else {
        return;
    };
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let prefix = fresh_prefix(path);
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
fn publish_seed(path: &Path, seed: &Seed) -> Result<(), SigningError> {
    let mut name = fresh_prefix(path);
    name.push(format!(
        "{}-{}",
        std::process::id(),
        MADE.fetch_add(1, Ordering::Relaxed)
    ));
    let fresh = path.with_file_name(name);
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
        .map_err(SigningError::file("write", &fresh))
        .and_then(|()| match fs::hard_link(&fresh, path) {
            Ok(()) => Ok(()),
            // A seed is there: another call linked its own first (or swept this file, which it
            // does only once its seed is there).
            Err(_) if path.is_file() => Ok(()),
            Err(error) => Err(SigningError::file("link", path)(error)),
        });
    // The new file is only the way in: removed whatever happened; one a stopped call left is
    // swept by the next call that finds a seed (`sweep_fresh_seeds`).
    let _removed = fs::remove_file(&fresh).is_ok();
    written
}

/// The key of development of the machine, drawn once, at the first call, by the generator of the
/// system, and kept in the folder of data `data`.
///
/// # Errors
///
/// No folder of data, a seed unreadable, damaged or open to others, a folder or a file that cannot
/// be made.
pub fn machine_key(data: Option<&Path>) -> Result<KeyPair, SigningError> {
    let path = seed_path(data)?;
    let key = match read_seed(&path, true)? {
        Some(key) => key,
        None => {
            make_key_folder(path.parent().unwrap_or(&path))?;
            publish_seed(&path, &Seed::generate())?;
            read_seed(&path, true)?.ok_or(SigningError::NotKept { path: path.clone() })?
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
        .map(|key| public_key_text(&key))
}

/// The text of the public key of `key`: 64 lowercase hexadecimal digits, the text of a content
/// hash, which the readers of a package trust.
pub fn public_key_text(key: &KeyPair) -> String {
    t3dd_collections::ContentHash(*key.pk).to_string()
}

/// The key of delivery whose seed is the file `path`, of the same rights as the key of
/// development: never drawn here.
///
/// # Errors
///
/// No seed there, one unreadable, damaged, or open to others.
#[cfg(feature = "compile")]
pub(crate) fn release_key(path: &Path) -> Result<KeyPair, SigningError> {
    read_seed(path, true)?
        .ok_or_else(|| SigningError::file("read", path)(io::Error::from(io::ErrorKind::NotFound)))
}

/// The signature of `table` by `key`: the one aid of signing of the repository. Deterministic
/// (RFC 8032, no noise): the same table and key give the same signature, so that a package made
/// again from the same sources is the same.
pub fn sign(key: &KeyPair, table: &[u8]) -> Signature {
    key.sk.sign(table, None)
}

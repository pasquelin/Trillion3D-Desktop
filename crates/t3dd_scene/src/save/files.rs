//! The files of a document, read and written only through the storage of the engine
//! (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.13, §3.22.8; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.7): the scene never
//! touches a file itself, so that the same code saves on a disk, in memory and in a browser.
//! Every call here runs in a job of the service family, from the files of its context, never on
//! the thread of a frame.
//!
//! - **Reading** (`read_scene_file`): the bytes, their hash (what a save compares before it
//!   writes), and the interrupted write of the common mechanism that concerns the file, asked
//!   without writing anything (`persist::pending_write`).
//! - **Before writing** (`check_unchanged`): each file must still hold what was read or
//!   written last; a file another tool changed is refused (`command.conflict`) unless the save
//!   says `overwrite`, the other version then going to the common store of copies by the
//!   write itself.
//! - **Writing**: one `replace_files` for every file of a save, by the caller's context
//!   (`PersistCtx::replace_files`, `JobCtx::replace_files`): temporaries synced, the previous
//!   versions kept, a resume record, renames, the folders synced — an old or a new version,
//!   never a file cut.

use t3dd_base::STABLE_ID_TEXT_BYTES;
use t3dd_collections::ContentHash;
use t3dd_command::persist::{
    COPY_PATH_EXTRA_BYTES, PendingWrite, StoragePath, StorageReads, StorageRoot,
    TEMPORARY_NAME_EXTRA_BYTES, pending_write,
};

use crate::document::{DocumentKey, id_text};
use crate::index::SINGLE_FILE_END;
use crate::save::error::SaveError;

/// Fixed (format): the folder of the project where « Play » finds the snapshot of a document,
/// local to the machine and never next to the document (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.22.7).
const PLAY_FOLDER: &str = ".t3dd/local/play";

/// Fixed (standard): the most bytes of one name of a path — a folder or a file — that every
/// system the engine writes on admits: 255 on ext4 and on APFS; NTFS counts 255 UTF-16 units,
/// which 255 bytes of UTF-8 never pass (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.21).
const NAME_MOST_BYTES: usize = 255;

/// Fixed (standard): the most bytes of the path of a file of a document under its root: 1 024,
/// the longest whole path of macOS and iOS, the shortest of the systems — Linux admits 4 096,
/// Windows 32 767 characters by the long paths the standard library writes. A project goes from
/// one system to another, so the shortest holds everywhere (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.21).
const PATH_MOST_BYTES: usize = 1_024;

/// The most bytes the path of a file a save writes may hold under its root: `PATH_MOST_BYTES`,
/// less the room the storage adds to it while it writes — the name of its temporary, beside
/// it, or the path of its kept copy, under the root of the copies — whichever is more.
const WRITTEN_PATH_MOST_BYTES: usize = PATH_MOST_BYTES
    - if TEMPORARY_NAME_EXTRA_BYTES > COPY_PATH_EXTRA_BYTES {
        TEMPORARY_NAME_EXTRA_BYTES
    } else {
        COPY_PATH_EXTRA_BYTES
    };

/// The most bytes the name of a file a save writes may hold: `NAME_MOST_BYTES`, less what the
/// name of its temporary adds. A folder of its path keeps the whole bound: the path of its kept
/// copy takes the name of the file as a folder, never longer.
const WRITTEN_NAME_MOST_BYTES: usize = NAME_MOST_BYTES - TEMPORARY_NAME_EXTRA_BYTES;

/// Refuses a file of a save whose path a system the project may be opened on refuses, as the
/// storage writes it (`scene.path_too_long`): a folder of its path longer than
/// `NAME_MOST_BYTES`, its name longer than `WRITTEN_NAME_MOST_BYTES`, or its path under its
/// root longer than `WRITTEN_PATH_MOST_BYTES` — the temporary written beside it and its kept
/// copy pass then too. A refusal before anything is copied or written, the path named; the
/// part of the root on the disk is the storage's, which says its own refusal.
pub(crate) fn check_path_length(path: &StoragePath) -> Result<(), SaveError> {
    let refused = |most, name| SaveError::PathTooLong {
        path: path.clone(),
        most,
        name,
    };
    if path.relative.len() > WRITTEN_PATH_MOST_BYTES {
        return Err(refused(WRITTEN_PATH_MOST_BYTES, false));
    }
    let (folders, name) = path
        .relative
        .rsplit_once('/')
        .unwrap_or(("", path.relative.as_str()));
    if folders
        .split('/')
        .any(|folder| folder.len() > NAME_MOST_BYTES)
    {
        return Err(refused(NAME_MOST_BYTES, true));
    }
    if name.len() > WRITTEN_NAME_MOST_BYTES {
        return Err(refused(WRITTEN_NAME_MOST_BYTES, true));
    }
    Ok(())
}

/// The bytes `bytes` of the file `path` as text: refused when they are not UTF-8, naming the
/// file and the offset of the first byte that is not (`scene.parse_failed`).
pub(crate) fn text_of<'b>(bytes: &'b [u8], path: &StoragePath) -> Result<&'b str, SaveError> {
    core::str::from_utf8(bytes).map_err(|error| not_text(path, error))
}

/// The bytes `bytes` of the file `path`, owned, as text, refused as `text_of` refuses; nothing
/// copied.
pub(crate) fn into_text(bytes: Vec<u8>, path: &StoragePath) -> Result<String, SaveError> {
    String::from_utf8(bytes).map_err(|error| not_text(path, error.utf8_error()))
}

fn not_text(path: &StoragePath, error: core::str::Utf8Error) -> SaveError {
    SaveError::NotText {
        path: path.clone(),
        offset: u64::try_from(error.valid_up_to()).unwrap_or(u64::MAX),
    }
}

/// A file read for a document.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ReadSceneFile {
    /// Its bytes.
    pub bytes: Vec<u8>,
    /// Their hash: what the next save compares with the file before it writes.
    pub hash: ContentHash,
    /// An interrupted write of the common mechanism that concerns the file, if any: the
    /// opening says it (`scene.save_interrupted`), and the next save completes or undoes it.
    pub pending: Option<PendingWrite>,
}

/// Reads the file at `path`: its bytes, their hash, and the interrupted write that concerns it,
/// without writing anything.
pub fn read_scene_file(
    storage: &mut StorageReads<'_>,
    path: &StoragePath,
) -> Result<ReadSceneFile, SaveError> {
    let pending = pending_write(storage, path)?;
    let bytes = storage.read(path).map_err(|error| error.into_command())?;
    let hash = ContentHash::of(&bytes);
    Ok(ReadSceneFile {
        bytes,
        hash,
        pending,
    })
}

/// One file a save writes.
#[derive(Clone, Copy, Debug)]
pub struct SaveFile<'a> {
    /// Where.
    pub path: &'a StoragePath,
    /// The hash of what was read from it or written to it last; `None` for a file the document
    /// never had (a first save, a save under another path).
    pub known: Option<ContentHash>,
    /// What to write.
    pub bytes: &'a [u8],
}

/// What the disk holds of a file a save writes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum OnDisk {
    /// No file: the save writes it.
    Absent,
    /// The bytes about to be written.
    Written,
    /// Other bytes, and no conflict: what was read or written last, or a file the document never
    /// had.
    Other,
    /// Other bytes than what was read or written last: another tool changed it.
    Changed,
}

/// What the disk holds of `file`: read whole once, compared to its bytes before any hash — the
/// storage of the engine has no call that hashes a file as it reads it (`005-projection-chargement-et-enregistrement.md` A28.21).
pub(crate) fn on_disk(
    storage: &mut StorageReads<'_>,
    file: &SaveFile<'_>,
) -> Result<OnDisk, SaveError> {
    let bytes = match storage.read(file.path) {
        Ok(bytes) => bytes,
        Err(error) if error.not_found => return Ok(OnDisk::Absent),
        Err(error) => return Err(SaveError::Storage(error.into_command())),
    };
    Ok(if bytes == file.bytes {
        OnDisk::Written
    } else if file
        .known
        .is_some_and(|known| ContentHash::of(&bytes) != known)
    {
        OnDisk::Changed
    } else {
        OnDisk::Other
    })
}

/// Refuses the save when a file no longer holds what was read or written last (another tool
/// changed it), unless `overwrite`. A file that holds the bytes about to be written is no
/// conflict, nor a file gone since (the save writes it again), nor one the document never had.
pub fn check_unchanged(
    storage: &mut StorageReads<'_>,
    files: &[SaveFile<'_>],
    overwrite: bool,
) -> Result<(), SaveError> {
    if overwrite {
        return Ok(());
    }
    for file in files.iter().filter(|file| file.known.is_some()) {
        if on_disk(storage, file)? == OnDisk::Changed {
            return Err(SaveError::FileChanged(file.path.clone()));
        }
    }
    Ok(())
}

/// Where « Play » finds the snapshot of the document `key`: in the local folder of the project,
/// never next to the document (`scene.snapshot.write`, docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.22.7).
pub fn play_snapshot_path(key: DocumentKey) -> Option<StoragePath> {
    let mut id = [0_u8; STABLE_ID_TEXT_BYTES];
    let id = id_text(key.0, &mut id);
    StoragePath::new(
        StorageRoot::Project,
        &format!("{PLAY_FOLDER}/{id}{SINGLE_FILE_END}"),
    )
}

//! The files of a document, read and written only through the storage of the engine
//! (docs/design/scene.md §3.13, §3.22.8; `commandes.md` §3.4.1, §3.18.7): the scene never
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
use t3dd_command::persist::{PendingWrite, StorageCalls, StoragePath, StorageRoot, pending_write};

use crate::document::{DocumentKey, id_text};
use crate::index::SINGLE_FILE_END;
use crate::save::error::SaveError;

/// Fixed (format): the folder of the project where « Play » finds the snapshot of a document,
/// local to the machine and never next to the document (docs/design/scene.md §3.22.7).
const PLAY_FOLDER: &str = ".t3dd/local/play";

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
    storage: &mut StorageCalls<'_>,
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
/// storage of the engine has no call that hashes a file as it reads it (amendment 28
/// point 21).
pub(crate) fn on_disk(
    storage: &mut StorageCalls<'_>,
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
    storage: &mut StorageCalls<'_>,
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
/// never next to the document (`scene.snapshot.write`, docs/design/scene.md §3.22.7).
pub fn play_snapshot_path(key: DocumentKey) -> Option<StoragePath> {
    let mut id = [0_u8; STABLE_ID_TEXT_BYTES];
    let id = id_text(key.0, &mut id);
    StoragePath::new(
        StorageRoot::Project,
        &format!("{PLAY_FOLDER}/{id}{SINGLE_FILE_END}"),
    )
}

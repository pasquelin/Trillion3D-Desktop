//! The rescue copy of a scene (`009-editeur`): what the editor writes of a scene with changes not
//! saved while the person works ([`keeping`]) and when it must end, offered at the next launch on the same project. One file a copy,
//! in a folder of the person ([`FOLDER`]), never in the project: a head (the project, the file of
//! the scene, the state of that file), then the text of the scene. Written whole or not at all by
//! the one writing of a file of one writer, a disk without locks comprised. A copy offered is held
//! by a lock while its editor lives: no other editor offers it. On a disk that keeps no lock, it is
//! offered all the same, the person warned that another editor may offer it too. Every reading and
//! writing is off the images, on the thread of the files of the scenes.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use t3dd_base::same_folder;
use t3dd_collections::ContentHash;
use t3dd_command::{NativeFiles, StorageBackend};

use crate::kept_files::{Locking, with_end, write_alone_by};

pub(crate) mod keeping;

/// Fixed (format): the folder of the rescue copies, beside the preferences of the person.
pub(crate) const FOLDER: &str = "rescue";

/// Fixed (format): the end of the name of a rescue copy, after its identity.
const EXTENSION: &str = ".rescue";

/// Fixed (format): the end of the name of the lock of a copy, after the name of the copy.
const LOCK_AFTER: &str = ".held";

/// Fixed (format): the first line of a rescue copy: what it is, and the version of its format.
const FIRST_LINE: &str = "trillion3d-editor-rescue 1";

/// Fixed (format): the most bytes the head of a copy takes, its two paths among them: a copy is
/// read up to the largest scene read and this.
const HEAD_MOST_BYTES: u64 = 64 * 1024;

/// Fixed (format): the line of a copy that holds its head, after its first line and its hash.
const HEAD_LINE: usize = 2;

/// What a file was when a copy was written, or a scene last read or saved: when it was last written, since 1970, and its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamp {
    written: Duration,
    bytes: u64,
}

impl Stamp {
    /// The state of the file at `path` now; none when it cannot be read.
    pub(crate) fn of(path: &Path) -> Option<Self> {
        let about = std::fs::metadata(path).ok()?;
        let written = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(Self {
            written,
            bytes: about.len(),
        })
    }
}

/// What a copy held as it was read: the hash of its bytes, and how many.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Mark {
    hash: ContentHash,
    bytes: u64,
}

impl Mark {
    fn of(bytes: &[u8]) -> Self {
        Self {
            hash: ContentHash::of(bytes),
            bytes: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        }
    }
}

/// The head of a copy: the folder of the project, the file of the scene (none: never saved), and
/// the state of that file as the copy was written.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Head {
    project: PathBuf,
    file: Option<PathBuf>,
    stamp: Option<Stamp>,
}

impl Head {
    /// That of a copy written now, of the scene of `file` in `project`.
    fn of(project: &Path, file: Option<&Path>) -> Self {
        Self {
            project: project.to_path_buf(),
            file: file.map(Path::to_path_buf),
            stamp: file.and_then(Stamp::of),
        }
    }
}

/// The copy of head `head` and text `text`, as its file holds it: its first line, the hash of all
/// that follows, the head on a line, the text.
fn written(head: &Head, text: &str) -> String {
    let stamp = head.stamp.map(|stamp| {
        (
            stamp.written.as_secs(),
            stamp.written.subsec_nanos(),
            stamp.bytes,
        )
    });
    let line = serde_json::json!({
        "project": head.project.to_string_lossy(),
        // A path that is no text is not written: the scene is then saved under a name.
        "file": head.file.as_deref().and_then(Path::to_str),
        "stamp": stamp,
    });
    let hashed = format!("{line}\n{text}");
    let hash = ContentHash::of(hashed.as_bytes());
    format!("{FIRST_LINE}\n{hash}\n{hashed}")
}

/// The head and the text of the copy `bytes`, of `most_bytes` of scene at most, or why it does not
/// read.
fn read(bytes: Vec<u8>, most_bytes: u64) -> Result<(Head, String), String> {
    if too_large(&bytes, most_bytes) {
        return Err("it is larger than editor.scene_file.most_bytes".to_owned());
    }
    let cut = || "it is cut".to_owned();
    let whole = String::from_utf8(bytes).map_err(|error| error.to_string())?;
    let (first, rest) = whole.split_once('\n').ok_or_else(cut)?;
    if first != FIRST_LINE {
        return Err("its format is not known".to_owned());
    }
    let (hash, hashed) = rest.split_once('\n').ok_or_else(cut)?;
    if ContentHash::of(hashed.as_bytes()).to_string() != hash {
        return Err("it does not hold what was written".to_owned());
    }
    let (line, text) = hashed.split_once('\n').ok_or_else(cut)?;
    let head: serde_json::Value = serde_json::from_str(line).map_err(|error| error.to_string())?;
    let path = |name: &str| head[name].as_str().map(PathBuf::from);
    let stamp = || {
        let [seconds, nanoseconds, bytes] = head["stamp"].as_array()?.as_slice() else {
            return None;
        };
        let nanoseconds = u32::try_from(nanoseconds.as_u64()?).ok()?;
        Some(Stamp {
            written: Duration::new(seconds.as_u64()?, nanoseconds),
            bytes: bytes.as_u64()?,
        })
    };
    let read = Head {
        project: path("project").ok_or_else(cut)?,
        file: path("file"),
        stamp: stamp(),
    };
    Ok((read, text.to_owned()))
}

/// The most bytes a copy of `most_bytes` of scene takes, its head comprised.
fn room(most_bytes: u64) -> u64 {
    most_bytes.saturating_add(HEAD_MOST_BYTES)
}

/// Whether the copy `bytes` is larger than `most_bytes` of scene lets it be.
fn too_large(bytes: &[u8], most_bytes: u64) -> bool {
    u64::try_from(bytes.len()).is_ok_and(|bytes| bytes > room(most_bytes))
}

/// The project the copy at `path` names in its head, nothing past the head read; none when the head
/// does not read.
fn project_of(path: &Path) -> Option<PathBuf> {
    let head = bytes_of(path, 0).ok()?;
    let line = head.split(|byte| *byte == b'\n').nth(HEAD_LINE)?;
    let head: serde_json::Value = serde_json::from_slice(line).ok()?;
    head["project"].as_str().map(PathBuf::from)
}

/// The bytes of the copy at `path`, up to `most_bytes` of scene and its head.
fn bytes_of(path: &Path, most_bytes: u64) -> std::io::Result<Vec<u8>> {
    bytes_past(path, room(most_bytes))
}

/// The bytes of the file at `path`, up to one past `most`: one too large is then known as such.
fn bytes_past(path: &Path, most: u64) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(most.saturating_add(1))
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The text of the scene the copy at `path` holds, `most_bytes` at most, or why it has none.
pub(crate) fn text_of(path: &Path, most_bytes: u64) -> Result<String, String> {
    bytes_of(path, most_bytes)
        .map_err(|error| error.to_string())
        .and_then(|bytes| read(bytes, most_bytes))
        .map(|(_, text)| text)
        .map_err(|why| format!("{}: {why}", path.display()))
}

/// Writes at `copy` the rescue copy of the scene of text `text`, of the file `file` in the project
/// `project`, its folder made and synced by the safe writing if need be: whole or not at all,
/// always synced. A copy has one writer, the editor of its session: on a disk that keeps no lock,
/// written anyway, without its lock (`crate::kept_files::write_alone`); how it went.
pub(crate) fn write(
    copy: &Path,
    from: (&Path, Option<&Path>),
    text: &str,
) -> Result<Locking, String> {
    write_by(copy, from, text, |files| files)
}

/// [`write`] on the engine's files, as `disk` gives them (a disk of a test wraps them). The folder
/// is never made here: made before, the safe writing would find it and never sync it, and a cut of
/// the power could take it away with the copy.
fn write_by<D: StorageBackend>(
    copy: &Path,
    (project, file): (&Path, Option<&Path>),
    text: &str,
    disk: impl FnOnce(NativeFiles) -> D,
) -> Result<Locking, String> {
    let bytes = written(&Head::of(project, file), text);
    write_alone_by(copy, bytes.as_bytes(), true, disk)
}

/// [`write`], the copy held from then on by this editor, its lock asked within `bounds`: no other
/// editor offers it while this one lives, and an editor killed lets go of it. Held before it is
/// written, but for the first of a folder that is not there yet. On a disk that keeps no lock, not
/// held ([`Offer::unlocked`]).
pub(crate) fn write_held(
    copy: &Path,
    (project, file): (&Path, Option<&Path>),
    text: &str,
    bounds: Bounds,
) -> Result<(Locking, Offer), String> {
    let hold = || {
        let mut take = |lock: &Path| crate::child::take_lock_where_kept(lock, bounds.lock_tries);
        let taken = Locks::new(bounds, &mut take, &mut std::thread::sleep).of(copy);
        match taken.map_err(|error| error.to_string())? {
            Taken::Held(held) => Ok((Some(held), None)),
            Taken::Unkept(why) => Ok((None, Some(why))),
            Taken::Others => Err("another editor holds it".to_owned()),
        }
    };
    let before = copy
        .parent()
        .is_some_and(Path::is_dir)
        .then(hold)
        .transpose()?;
    let bytes = written(&Head::of(project, file), text);
    let locking = write_alone_by(copy, bytes.as_bytes(), true, |files| files)?;
    let (held, unlocked) = before.map_or_else(hold, Ok)?;
    let offer = Offer {
        copy: copy.to_path_buf(),
        project: project.to_path_buf(),
        file: file.map(Path::to_path_buf),
        changed: false,
        asked: true,
        unlocked,
        mark: Mark::of(bytes.as_bytes()),
        _held: held,
    };
    Ok((locking, offer))
}

/// A copy offered to the person, held by this editor until it is let go.
#[derive(Debug)]
pub(crate) struct Offer {
    /// The file of the copy.
    pub(crate) copy: PathBuf,
    pub(crate) project: PathBuf,
    /// The file of its scene; none for a scene never saved.
    pub(crate) file: Option<PathBuf>,
    /// Whether that file changed, or went, since the copy was written.
    pub(crate) changed: bool,
    /// Whether the person was asked about it.
    pub(crate) asked: bool,
    /// What the system said of its lock, on a disk that keeps none: offered without it, another
    /// editor may offer it at the same time. None when it is held.
    pub(crate) unlocked: Option<String>,
    /// What the copy held as it was read.
    pub(crate) mark: Mark,
    /// Its lock, let go with it; none on a disk that keeps no lock.
    _held: Option<Held>,
}

impl Offer {
    /// Removes the copy, held meanwhile; one offered without its lock, only as it was read
    /// ([`remove_as_read`]).
    pub(crate) fn remove(self) -> Result<(), String> {
        if self.unlocked.is_some() {
            remove_as_read(&self.copy, &self.mark)
        } else {
            remove_copy(&self.copy)
        }
    }

    /// The message of the question about it, in `language`: why it was kept, or that the file of
    /// its scene changed since; then, on a disk that keeps no lock, that another editor open may
    /// offer the same copy.
    pub(crate) fn asked_words(&self, language: crate::labels::Language) -> String {
        use crate::labels::Label;
        let message = if self.changed {
            Label::RescueAskChanged
        } else {
            Label::RescueAskMessage
        };
        let mut words = message.text(language).to_owned();
        if self.unlocked.is_some() {
            words.push_str("\n\n");
            words.push_str(Label::RescueAskUnlocked.text(language));
        }
        words
    }
}

/// Removes the copy at `copy`, read without its lock, if it still holds what it held then (`mark`);
/// one already gone is no error. Changed since, another editor holds it and wrote its own work in
/// it: it is kept, and that is said. The file of the lock a want of locks left goes with it: it
/// guards no copy any more. A writing between the last reading and the removal is not seen: no
/// system removes a file by what it holds.
pub(crate) fn remove_as_read(copy: &Path, mark: &Mark) -> Result<(), String> {
    match bytes_past(copy, mark.bytes) {
        Ok(bytes) if Mark::of(&bytes) == *mark => {}
        Ok(_) => {
            return Err(format!(
                "{}: another editor changed it since it was read: kept",
                copy.display()
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("{}: {error}", copy.display())),
    }
    remove_copy(copy)?;
    remove_lock_left(copy);
    Ok(())
}

/// Removes the file of the lock a want of locks left beside `copy`, gone. One that stays is an empty
/// file no search reads.
fn remove_lock_left(copy: &Path) {
    let _ = std::fs::remove_file(with_end(copy, LOCK_AFTER));
}

/// Removes the copy at `copy`; one already gone is no error.
fn remove_copy(copy: &Path) -> Result<(), String> {
    match std::fs::remove_file(copy) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {error}", copy.display()))
        }
        _ => Ok(()),
    }
}

/// The lock of a copy, taken: its file is removed as it is let go (`crate::child::let_go`).
#[derive(Debug)]
struct Held {
    lock: PathBuf,
    /// There until the drop, which lets it go.
    file: Option<std::fs::File>,
}

impl Held {
    /// The lock of the copy at `copy`, if no other editor holds it, taken by `take_lock`; why, when
    /// the system did not let it be taken, a disk that keeps no lock comprised.
    fn take(copy: &Path, take_lock: &mut TakeLock<'_>) -> std::io::Result<Option<Self>> {
        let lock = with_end(copy, LOCK_AFTER);
        let file = take_lock(&lock)?;
        Ok(file.map(|file| Self {
            lock,
            file: Some(file),
        }))
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(file) = self.file.take() {
            crate::child::let_go(file, &self.lock);
        }
    }
}

/// How the lock of a copy is asked: `crate::child::take_lock_where_kept`, or a disk of a test.
type TakeLock<'a> = dyn FnMut(&Path) -> std::io::Result<Option<std::fs::File>> + 'a;

/// What the lock of a copy came to.
enum Taken {
    Held(Held),
    /// Another editor holds it, or its file cannot be made.
    Others,
    /// The disk keeps no lock: what the system said.
    Unkept(String),
}

/// The locks of the copies of one search, all in one folder, so on one disk.
struct Locks<'a> {
    take: &'a mut TakeLock<'a>,
    /// Waits before a lock is asked again.
    rest: &'a mut dyn FnMut(Duration),
    pause: Duration,
    /// The waits left to the whole search, whatever its copies.
    waits_left: u32,
    /// Whether the disk gave a lock, or held another editor's: it keeps locks.
    kept: bool,
}

impl<'a> Locks<'a> {
    /// Those asked within `bounds`, each taken by `take`, each wait made by `rest`.
    fn new(bounds: Bounds, take: &'a mut TakeLock<'a>, rest: &'a mut dyn FnMut(Duration)) -> Self {
        Self {
            take,
            rest,
            pause: bounds.lock_pause,
            waits_left: bounds.lock_tries.saturating_sub(1),
            kept: false,
        }
    }

    /// The lock of the copy at `copy`. A want of locks that may pass
    /// (`t3dd_base::lock_want_may_pass`) is asked again, after a rest, within the waits left to the
    /// search; past them, the disk is taken for one that keeps no lock. But a disk that already
    /// gave a lock, or held another editor's, keeps them: the want is then told as an error, as the
    /// copy may be another editor's.
    fn of(&mut self, copy: &Path) -> std::io::Result<Taken> {
        loop {
            let error = match Held::take(copy, self.take) {
                Ok(held) => {
                    self.kept = true;
                    return Ok(held.map_or(Taken::Others, Taken::Held));
                }
                Err(error) => error,
            };
            if !t3dd_base::keeps_no_lock(&error) {
                return Err(error);
            }
            if t3dd_base::lock_want_may_pass(&error) && self.waits_left > 0 {
                self.waits_left -= 1;
                (self.rest)(self.pause);
                continue;
            }
            if self.kept {
                return Err(std::io::Error::other(format!(
                    "{error}: the disk keeps locks, and gave none within the takings of this \
                     search (editor.lock_tries_most, editor.lock_pause_ms)"
                )));
            }
            return Ok(Taken::Unkept(error.to_string()));
        }
    }
}

/// The bounds of a search for a copy: the most bytes of the scene of one; the most takings
/// (`editor.lock_tries_most`) of a lock removed under them, one more than the waits of the whole
/// search when the system has none to give; and how long each wait is (`editor.lock_pause_ms`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bounds {
    pub(crate) most_bytes: u64,
    pub(crate) lock_tries: u32,
    pub(crate) lock_pause: Duration,
}

/// What a search for a copy found: the one to offer, and what is to be told: the copies damaged
/// and put aside, or that could not be read, each with why; and why a copy as saved is not removed.
#[derive(Debug, Default)]
pub(crate) struct Found {
    pub(crate) offer: Option<Offer>,
    pub(crate) damaged: Vec<(PathBuf, String)>,
    pub(crate) not_removed: Vec<String>,
}

/// The newest copy of a scene of `project` in `folder` that no other editor holds, within `bounds`,
/// a want of locks that may pass waited for ([`Locks::of`]), off the images. A copy damaged is put
/// aside, never offered; one too large for `bounds` is told and stays; one whose lock the system did
/// not let be taken is told, never offered; one that holds what the file of its scene holds is
/// removed, nothing being lost. On a disk that keeps no lock, a copy is read without its lock, removed as well when nothing is lost, else offered
/// without it ([`Offer::unlocked`]): losing the work is worse than a question asked twice (point 6
/// of the rescue copy, `018-editeur-calibreur-et-document-de-scene.md`).
pub(crate) fn find(folder: &Path, project: &Path, bounds: Bounds) -> Found {
    find_by(
        (folder, project),
        bounds,
        &mut |lock| crate::child::take_lock_where_kept(lock, bounds.lock_tries),
        &mut std::thread::sleep,
    )
}

/// [`find`], each lock taken by `take`, each wait made by `rest`.
fn find_by<'a>(
    (folder, project): (&Path, &Path),
    bounds: Bounds,
    take: &'a mut TakeLock<'a>,
    rest: &'a mut dyn FnMut(Duration),
) -> Found {
    let most_bytes = bounds.most_bytes;
    let mut locks = Locks::new(bounds, take, rest);
    let mut found = Found::default();
    let Ok(entries) = std::fs::read_dir(folder) else {
        return found;
    };
    let mut copies: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_copy(path))
        .filter_map(|path| Some((std::fs::metadata(&path).ok()?.modified().ok()?, path)))
        .collect();
    copies.sort_unstable_by(|one, other| other.cmp(one));
    for (_, copy) in copies {
        // Another project's is left alone, not even held: its own editor may look for it now.
        if project_of(&copy).is_some_and(|of| !same_folder(&of, project)) {
            continue;
        }
        // Held, then read: an editor that just removed it leaves nothing to read.
        let (held, unlocked) = match locks.of(&copy) {
            Ok(Taken::Held(held)) => (Some(held), None),
            Ok(Taken::Others) => continue,
            // Read and offered without it.
            Ok(Taken::Unkept(why)) => (None, Some(why)),
            Err(error) => {
                found.damaged.push((copy, error.to_string()));
                continue;
            }
        };
        let bytes = match bytes_of(&copy, most_bytes) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if held.is_none() {
                    remove_lock_left(&copy);
                }
                continue;
            }
            Err(error) => {
                found.damaged.push((copy, error.to_string()));
                continue;
            }
        };
        let mark = Mark::of(&bytes);
        let large = too_large(&bytes, most_bytes);
        let (head, text) = match read(bytes, most_bytes) {
            Ok(read) => read,
            // Whole, it is offered once the setting lets it be read.
            Err(why) if large => {
                found.damaged.push((copy, why));
                continue;
            }
            Err(why) => {
                let aside = crate::app::put_aside(&copy);
                let renamed = std::fs::rename(&copy, &aside);
                if renamed.is_ok() && held.is_none() {
                    remove_lock_left(&copy);
                }
                let lies = renamed.map_or(copy, |()| aside);
                found.damaged.push((lies, why));
                continue;
            }
        };
        if !same_folder(&head.project, project) {
            continue;
        }
        let as_saved = head.file.as_deref().is_some_and(|file| {
            bytes_of(file, most_bytes)
                .ok()
                .and_then(|saved| String::from_utf8(saved).ok())
                .is_some_and(|saved| same_scene(&saved, &text))
        });
        let offer = Offer {
            changed: head.file.as_deref().and_then(Stamp::of) != head.stamp,
            copy,
            project: project.to_path_buf(),
            file: head.file,
            asked: false,
            unlocked,
            mark,
            _held: held,
        };
        if as_saved {
            found.not_removed.extend(offer.remove().err());
            continue;
        }
        found.offer = Some(offer);
        break;
    }
    found
}

/// Whether the texts `one` and `other` hold the same scene: the same but for the identity of their
/// document, in their heads. A saving into another file gives it one of its own: finished after
/// the editor left, it holds what the copy does under another identity.
fn same_scene(one: &str, other: &str) -> bool {
    around_identity(one) == around_identity(other)
}

/// Fixed (format): how the line of the identity of a document begins in the text of a scene.
const IDENTITY_LINE: &str = "id = ";

/// The text `text` of a scene before and after the line of the identity of its document, in its
/// head: the whole of it, then nothing, when it has none.
fn around_identity(text: &str) -> (&str, &str) {
    let head_end = text.find("\n[").unwrap_or(text.len());
    let mut at = 0;
    for line in text[..head_end].split_inclusive('\n') {
        if line.starts_with(IDENTITY_LINE) {
            return (&text[..at], &text[at + line.len()..]);
        }
        at += line.len();
    }
    (text, "")
}

/// Whether `path` names a rescue copy, not a temporary of its writing.
fn is_copy(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(EXTENSION) && !name.starts_with('.'))
}

/// What a command asks of the copy offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asked {
    /// `by_person`, when the person restores it herself, by the question of the window.
    Restore {
        by_person: bool,
    },
    Remove,
}

/// The rescue copies as the session follows them.
#[derive(Debug, Default)]
pub(crate) struct Rescue {
    /// The folder of the copies; none when the editor writes none (a self-test, a snapshot).
    pub(crate) folder: Option<PathBuf>,
    /// Whether a copy of the project is to be looked for.
    pub(crate) search: bool,
    /// The copy offered to the person, until she restores or removes it.
    pub(crate) offered: Option<Offer>,
    /// What a command asked of it, until the window does it.
    pub(crate) asked: Option<Asked>,
    /// The call the window made as the person chose to restore the copy, until it is applied: no
    /// other call restores it in her name.
    pub(crate) persons_call: Option<t3dd_command::InvocationId>,
    /// The copy of the scene shown: the one it was restored from, or the one written while the
    /// person works ([`keeping`]), kept until that scene has nothing to lose.
    pub(crate) restored: Option<Offer>,
    /// Where the copy of the scene shown is, as the person works.
    pub(crate) keeping: keeping::Keeping,
}

/// The file the copy of a scene is written at in `folder`: `held`, its copy already there, else a
/// new one named by `id`. A copy held without its lock, on a disk that keeps none, is never written
/// over: another editor may have restored it too, and the two writings would lose the work of one.
pub(crate) fn target(folder: &Path, held: Option<&Offer>, id: t3dd_base::StableId) -> PathBuf {
    match held {
        Some(held) if held.unlocked.is_none() => held.copy.clone(),
        _ => folder.join(format!("{id}{EXTENSION}")),
    }
}

impl Rescue {
    /// The copy to ask the person about now: never twice, and not while the scene shown has
    /// changes not saved (`unsaved`), which it would take the place of.
    pub(crate) fn next_to_ask(&mut self, unsaved: bool) -> Option<&Offer> {
        let offer = self.offered.as_mut().filter(|offer| !offer.asked)?;
        if unsaved {
            return None;
        }
        offer.asked = true;
        Some(offer)
    }

    /// The copy the scene shown was restored from, once that scene has nothing to lose: it is to
    /// be removed.
    pub(crate) fn done(&mut self, unsaved: bool) -> Option<Offer> {
        if unsaved {
            return None;
        }
        self.restored.take()
    }
}

#[cfg(test)]
mod tests;

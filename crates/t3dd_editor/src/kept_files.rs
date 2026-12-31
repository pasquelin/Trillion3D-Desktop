//! The files of the person's preferences the editor writes: the projects opened, as they change;
//! the layout and the shortcuts, at the close. All of them on one thread of its own, started at the
//! first: a disk that answers no more holds neither an image nor the close.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime};

use t3dd_command::persist::NoLockKept;
use t3dd_command::{NativeFiles, StorageBackend};

/// Fixed (structure): the name of the thread that writes the files of the preferences.
const WRITER: &str = "preferences-writer";

/// `path` with `end` after its name: a file beside it.
pub(crate) fn with_end(path: &Path, end: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(end);
    PathBuf::from(name)
}

/// Writes `words` in the file at `path`, whole or not at all, by the one writing of a file of one
/// writer ([`write_alone`]). **The one writing** of a file of the person's preferences.
pub(crate) fn write_whole(path: &Path, words: &str, durable: bool) -> Result<(), String> {
    write_alone(path, words.as_bytes(), durable).map(drop)
}

/// How a file of one writer went to the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Locking {
    /// Written beside it under its lock.
    Held,
    /// Written beside it without its lock: the disk keeps none.
    Unheld,
}

/// Writes `bytes` in the file at `path`, whole or not at all, by the editor's one safe writing of
/// a file (`crate::scene_file::write_on`: its folder made if need be, a file beside it, synced
/// when `durable`, renamed over it, its folder synced when `durable`, a folder made synced then
/// too), so that neither a close cut short nor a cut of the power ever leaves half a file, or an
/// empty one. On a disk that keeps no lock (a network share without its service of locks),
/// written anyway, the file beside it without its lock ([`NoLockKept::WrittenUnlocked`]): such a
/// file has one writer, this editor (a file of the preferences, a rescue copy of its session).
/// **The one writing** of a file of one writer; how it went, or why it is not written, which its
/// caller tells with `path`.
pub(crate) fn write_alone(path: &Path, bytes: &[u8], durable: bool) -> Result<Locking, String> {
    write_alone_by(path, bytes, durable, |files| files)
}

/// [`write_alone`] on the engine's files of the folder of `path`, as `disk` gives them (a disk of a
/// test wraps them). The folder is never made here: made before, the safe writing would find it and
/// never sync it, and a cut of the power could take it away with the file.
pub(crate) fn write_alone_by<D: StorageBackend>(
    path: &Path,
    bytes: &[u8],
    durable: bool,
    disk: impl FnOnce(NativeFiles) -> D,
) -> Result<Locking, String> {
    let (files, file) = crate::scene_file::local_file(path)?;
    let options = crate::scene_file::persist_options(durable);
    crate::scene_file::write_on(
        &disk(files),
        &file,
        bytes,
        &options,
        NoLockKept::WrittenUnlocked,
    )
    .map(|written| {
        if written.unlocked {
            Locking::Unheld
        } else {
            Locking::Held
        }
    })
    .map_err(|error| error.to_string())
}

/// What came of a file given to the thread: what it is, where, and whether it is written; none when
/// the disk did not answer in time.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct KeptEnd {
    pub(crate) what: &'static str,
    pub(crate) path: PathBuf,
    pub(crate) written: Option<Result<(), String>>,
}

impl KeptEnd {
    /// What is said of it during the session: nothing of one written.
    pub(crate) fn refused(&self) -> Option<String> {
        let why = self.written.as_ref()?.as_ref().err()?;
        Some(not_kept(self.what, &self.path, why))
    }
}

/// What is said of the file at `path`, what it is, not kept, and why: its path once, before the
/// cause. **The one wording** of it, during the session as at the close.
pub(crate) fn not_kept(what: &str, path: &Path, why: impl std::fmt::Display) -> String {
    format!("{what} not kept in {}: {why}", path.display())
}

/// The words of a file, made on the thread that writes it, from the file there if need be.
type Words = Box<dyn FnOnce(&Path) -> String + Send>;

/// The thread that writes: where the files are given, their words and whether they are durable
/// with them, where what came of each comes back, in their order, and those not answered yet.
#[derive(Debug)]
struct Writer {
    give: Sender<(PathBuf, Words, bool)>,
    came: Receiver<Result<(), String>>,
    waiting: VecDeque<(&'static str, PathBuf)>,
}

/// How the thread writes a file: [`write_whole`], or a disk of a test.
type WriteFile = fn(&Path, &str, bool) -> Result<(), String>;

impl Writer {
    fn start(write: WriteFile) -> std::io::Result<Self> {
        let (give, given) = channel::<(PathBuf, Words, bool)>();
        let (answer, came) = channel();
        std::thread::Builder::new()
            .name(WRITER.to_owned())
            .spawn(move || {
                while let Ok((path, words, durable)) = given.recv() {
                    let written = write(&path, &words(&path), durable);
                    if answer.send(written).is_err() {
                        return;
                    }
                }
            })?;
        Ok(Self {
            give,
            came,
            waiting: VecDeque::new(),
        })
    }

    /// What came of the file given the longest ago, once `written` came back.
    fn ended(&mut self, written: Option<Result<(), String>>) -> Option<KeptEnd> {
        let (what, path) = self.waiting.pop_front()?;
        Some(KeptEnd {
            what,
            path,
            written,
        })
    }
}

/// The files of the preferences given to be written.
#[derive(Debug)]
pub(crate) struct KeptFiles {
    writer: Option<Writer>,
    write: WriteFile,
}

impl Default for KeptFiles {
    fn default() -> Self {
        Self {
            writer: None,
            write: write_whole,
        }
    }
}

impl KeptFiles {
    /// Gives the file at `path` to be written with `words`, off the images (`what` names it), synced
    /// when `durable` (`editor.preferences.durable`).
    pub(crate) fn keep(&mut self, path: &Path, words: String, what: &'static str, durable: bool) {
        self.keep_made(path, Box::new(move |_| words), what, durable);
    }

    /// [`Self::keep`], the words made by `words` on the thread that writes.
    fn keep_made(&mut self, path: &Path, words: Words, what: &'static str, durable: bool) {
        if self.writer.is_none() {
            match Writer::start(self.write) {
                Ok(writer) => self.writer = Some(writer),
                Err(error) => {
                    t3dd_base::say_error!("t3dd-editor: {}", not_kept(what, path, error));
                    return;
                }
            }
        }
        let Some(writer) = self.writer.as_mut() else {
            return;
        };
        while let Ok(written) = writer.came.try_recv() {
            if let Some(refused) = writer.ended(Some(written)).and_then(|end| end.refused()) {
                t3dd_base::say_error!("t3dd-editor: {refused}");
            }
        }
        if writer
            .give
            .send((path.to_path_buf(), words, durable))
            .is_ok()
        {
            writer.waiting.push_back((what, path.to_path_buf()));
        }
    }

    /// At the close: waits for every file given, until `until` at the latest, and gives back what
    /// came of each. The thread is never joined: a silent disk would hold it, and the close.
    pub(crate) fn finish(&mut self, until: Instant) -> Vec<KeptEnd> {
        let mut ends = Vec::new();
        if let Some(mut writer) = self.writer.take() {
            while !writer.waiting.is_empty() {
                let left = until.saturating_duration_since(Instant::now());
                let written = writer.came.recv_timeout(left).ok();
                ends.extend(writer.ended(written));
            }
        }
        ends
    }
}

/// The file of the projects opened ([`crate::session::RECENT_PROJECTS_FILE`]): where it lies, and
/// the projects last given to be written.
#[derive(Debug)]
pub(crate) struct RecentFile {
    path: PathBuf,
    given: Vec<String>,
}

impl RecentFile {
    /// The file at `path`, holding `projects` as read at the opening.
    pub(crate) fn new(path: PathBuf, projects: &[String]) -> Self {
        Self {
            path,
            given: projects.to_vec(),
        }
    }

    /// Gives `files` the file with `projects` when they changed since, synced when `durable`; the
    /// projects another window of the editor wrote there meanwhile stay, `most` in all.
    pub(crate) fn follow(
        &mut self,
        (projects, most): (&[String], usize),
        files: &mut KeptFiles,
        durable: bool,
    ) {
        if self.given == projects {
            return;
        }
        let before = std::mem::replace(&mut self.given, projects.to_vec());
        let now = self.given.clone();
        let words = move |path: &Path| {
            let there = std::fs::read_to_string(path).unwrap_or_default();
            let there = crate::session::recent_projects_read(&there, most).unwrap_or_default();
            crate::session::recent_projects_written(&with_others((&before, now), there, most))
        };
        files.keep_made(&self.path, Box::new(words), "the recent projects", durable);
    }
}

/// The projects opened `now`, `before` the last time, with those `there` that another window of the
/// editor wrote since: after the most recent one, `most` in all. One this window knew and no longer
/// has was taken off the list.
fn with_others(
    (before, mut now): (&[String], Vec<String>),
    mut there: Vec<String>,
    most: usize,
) -> Vec<String> {
    there.retain(|folder| !before.contains(folder) && !now.contains(folder));
    let first = now.len().min(1);
    now.splice(first..first, there);
    now.truncate(most);
    now
}

/// Fixed (format): what the former writing of a file of the preferences named the file it wrote
/// first, beside it: its name, then this. That writing took no lock; a close cut short between its
/// writing and its renaming left it.
const FORMER_WRITING: &str = ".writing";

/// What became of the file the former writing of a file of the preferences may have left beside
/// it ([`remove_former_leftover`]).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Leftover {
    /// There is none.
    None,
    /// It was removed.
    Removed(PathBuf),
    /// It is left: held by a program, changed within the quiet time, or made again meanwhile.
    Left(PathBuf),
    /// The system did not let it be read or removed, and why.
    Failed(PathBuf, String),
}

/// Removes the file the former writing of the file of the preferences at `path` left beside it
/// (`<file>.writing`), if no program writes it any more: no program holds a lock on it, and it is
/// unchanged since `quiet` before `now` (`editor.preferences.leftover_quiet_ms`). That writing took
/// no lock: an editor of that form writing at that instant changed its file within milliseconds,
/// so a file unchanged for `quiet` is no writing in progress. Its date is read on the file held,
/// once it is locked, then the path is checked to name it still; a file made again meanwhile under
/// another number is another's, left. That check cannot see a former editor writing the same file
/// again, unlocked, between the reading of its date and its removal: that one writing is lost, the
/// file of the preference it replaces left whole. On a disk that keeps no lock
/// (`t3dd_base::keeps_no_lock`), its date alone says. Opened to be written, never made nor emptied:
/// a network disk may lock only a file open to be written; a file the person may read but not
/// write is opened to be read, its removal asking only the right to write its folder. At the launch,
/// before the preferences are read.
pub(crate) fn remove_former_leftover(path: &Path, now: SystemTime, quiet: Duration) -> Leftover {
    let left = with_end(path, FORMER_WRITING);
    let mut opening = std::fs::OpenOptions::new();
    opening.read(true);
    t3dd_base::share_lock_file(&mut opening);
    let opened = opening
        .clone()
        .write(true)
        .open(&left)
        .or_else(|error| match error.kind() {
            std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => {
                opening.open(&left)
            }
            _ => Err(error),
        });
    let held = match opened {
        Ok(held) => held,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Leftover::None,
        Err(error) => return Leftover::Failed(left, error.to_string()),
    };
    match held.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => return Leftover::Left(left),
        Err(std::fs::TryLockError::Error(error)) if t3dd_base::keeps_no_lock(&error) => {}
        Err(std::fs::TryLockError::Error(error)) => {
            return Leftover::Failed(left, error.to_string());
        }
    }
    let changed = match held.metadata().and_then(|about| about.modified()) {
        Ok(changed) => changed,
        Err(error) => return Leftover::Failed(left, error.to_string()),
    };
    // A date past `now` less the quiet time, or one the clock cannot reach back to: left.
    if now
        .checked_sub(quiet)
        .is_none_or(|quiet_since| changed > quiet_since)
    {
        return Leftover::Left(left);
    }
    match t3dd_base::still_names(&held, &left) {
        Ok(true) => {}
        Ok(false) => return Leftover::Left(left),
        Err(error) => return Leftover::Failed(left, error.to_string()),
    }
    let mut removed = Ok(());
    t3dd_base::let_go_lock_file(held, &mut || removed = std::fs::remove_file(&left));
    match removed {
        Ok(()) => Leftover::Removed(left),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Leftover::None,
        Err(error) => Leftover::Failed(left, error.to_string()),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use t3dd_command::StoragePath;

    /// A time the disk of a test always has enough of.
    fn later() -> Instant {
        Instant::now() + t3dd_base::test_support::TEST_WAIT_LIMIT
    }

    /// What the disk of a test is asked, in order.
    #[derive(Debug, PartialEq, Eq)]
    pub(crate) enum Asked {
        /// A file written under its lock, synced or not, its folder there or not.
        WrittenLocked {
            name: String,
            synced: bool,
            folder_there: bool,
        },
        /// A file written without a lock, synced or not.
        Written { name: String, synced: bool },
        /// A file renamed onto another.
        Renamed { onto: String },
        /// A folder synced.
        FolderSynced,
        /// The entries of `folder` synced by a writing under its lock: a folder it made, synced in
        /// the one that holds it (seen with the debug assertions only).
        #[cfg(debug_assertions)]
        EntriesSynced { folder: PathBuf },
        /// Any other operation.
        Other,
    }

    /// What a disk of a test was asked, kept by the test once the disk is gone.
    type AskedList = std::sync::Arc<std::sync::Mutex<Vec<Asked>>>;

    /// The editor's files of the folder `folder`, each operation they are asked written down first
    /// in `asked`; a disk that keeps no lock when `keeps_locks` is off, as some network shares.
    pub(crate) struct Watched {
        files: NativeFiles,
        folder: PathBuf,
        keeps_locks: bool,
        asked: AskedList,
    }

    impl Watched {
        fn note(&self, asked: Asked) {
            if let Ok(mut list) = self.asked.lock() {
                list.push(asked);
            }
        }
    }

    /// Writes `words` at `path` by [`write_alone_by`], synced when `durable`, on a disk that keeps
    /// locks or not: how it is written, and what the disk was asked, the other operations left
    /// out.
    fn write_watched(
        path: &Path,
        words: &str,
        durable: bool,
        keeps_locks: bool,
    ) -> (Result<Locking, String>, Vec<Asked>) {
        on_watched(path, keeps_locks, |disk| {
            write_alone_by(path, words.as_bytes(), durable, disk)
        })
    }

    /// How a writing of a test is given its disk: the editor's files wrapped.
    pub(crate) type Disk = Box<dyn FnOnce(NativeFiles) -> Watched>;

    /// Runs `write` on a disk of a test over the folder of `path`, a disk that keeps locks or not:
    /// what `write` gave, and what the disk was asked, the other operations left out.
    pub(crate) fn on_watched<T>(
        path: &Path,
        keeps_locks: bool,
        write: impl FnOnce(Disk) -> T,
    ) -> (T, Vec<Asked>) {
        let asked = AskedList::default();
        let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let noted = asked.clone();
        let written = write(Box::new(move |files| Watched {
            files,
            folder,
            keeps_locks,
            asked: noted,
        }));
        let asked = asked
            .lock()
            .map(|mut list| std::mem::take(&mut *list))
            .unwrap_or_default()
            .into_iter()
            .filter(|asked| *asked != Asked::Other)
            .collect();
        (written, asked)
    }

    impl StorageBackend for Watched {
        fn begin(
            &self,
            op: t3dd_command::StorageOp<'_>,
            wake: t3dd_command::StorageWake,
        ) -> t3dd_command::StorageStart {
            use t3dd_command::StorageOp;
            self.note(match op {
                StorageOp::Write { path, sync, .. } => Asked::Written {
                    name: path.file_name().to_owned(),
                    synced: sync,
                },
                StorageOp::Rename { to, .. } => Asked::Renamed {
                    onto: to.file_name().to_owned(),
                },
                StorageOp::SyncFolder(_) => Asked::FolderSynced,
                _ => Asked::Other,
            });
            self.files.begin(op, wake)
        }

        fn take(&self, ticket: t3dd_command::StorageTicket) -> Option<t3dd_command::StorageResult> {
            self.files.take(ticket)
        }

        fn woken(&self, out: &mut dyn FnMut(t3dd_command::StorageWake)) {
            self.files.woken(out);
        }

        fn answers_at_once(&self) -> bool {
            self.files.answers_at_once()
        }

        fn try_lock(
            &self,
            path: &StoragePath,
        ) -> Result<Option<t3dd_command::persist::StorageLock>, t3dd_command::StorageError>
        {
            self.files.try_lock(path)
        }

        fn write_locked(
            &self,
            path: &StoragePath,
            bytes: &[u8],
            sync: bool,
        ) -> Result<Option<t3dd_command::persist::StorageLock>, t3dd_command::StorageError>
        {
            self.note(Asked::WrittenLocked {
                name: path.file_name().to_owned(),
                synced: sync,
                folder_there: self.folder.is_dir(),
            });
            if !self.keeps_locks {
                return Err(t3dd_command::StorageError {
                    path: path.to_text(),
                    cause: "no locks available".to_owned(),
                    not_found: false,
                    waiting: false,
                    keeps_no_lock: true,
                });
            }
            #[cfg(debug_assertions)]
            let before = t3dd_command::test_support::folders_synced_count();
            let written = self.files.write_locked(path, bytes, sync);
            #[cfg(debug_assertions)]
            for folder in t3dd_command::test_support::folders_synced_since(before) {
                self.note(Asked::EntriesSynced { folder });
            }
            written
        }

        fn create_locked(
            &self,
            path: &StoragePath,
            attempts: u32,
        ) -> Result<t3dd_command::persist::StorageLock, t3dd_command::StorageError> {
            self.files.create_locked(path, attempts)
        }

        fn pending_names(&self) -> Option<&t3dd_command::persist::PendingNames> {
            self.files.pending_names()
        }

        fn holds_root(&self, root: t3dd_command::StorageRoot) -> bool {
            self.files.holds_root(root)
        }

        fn link_out_of_project(
            &self,
            path: &StoragePath,
        ) -> Result<Option<String>, t3dd_command::StorageError> {
            self.files.link_out_of_project(path)
        }
    }

    /// A file of the preferences is written beside, synced, before it replaces the one it
    /// follows, then its folder is synced. The fault: written then renamed without a sync, a cut
    /// of the power could leave it empty.
    #[test]
    fn a_file_of_the_preferences_is_synced_before_it_replaces_the_old_one() {
        let folder = t3dd_base::test_support::TestFolder::new("kept-files-synced");
        let path = folder.path().join("layout");
        assert!(std::fs::write(&path, "old").is_ok());
        let (written, asked) = write_watched(&path, "new", true, true);
        assert_eq!(written, Ok(Locking::Held));
        assert!(std::fs::read_to_string(&path).is_ok_and(|words| words == "new"));
        let [
            Asked::WrittenLocked {
                name: aside,
                synced: true,
                folder_there: true,
            },
            Asked::Renamed { onto },
            Asked::FolderSynced,
        ] = asked.as_slice()
        else {
            panic!("written aside and synced, renamed, folder synced: {asked:?}");
        };
        assert_ne!(aside, "layout", "written beside the file, never in it");
        assert_eq!(onto, "layout");
    }

    /// With `editor.preferences.durable` off, a file of the preferences is still written beside and
    /// renamed over the old one, neither it nor its folder synced. The fault: the sync was fixed in
    /// the code, the person could not turn it off.
    #[test]
    fn the_preferences_are_synced_as_their_setting_says() {
        let folder = t3dd_base::test_support::TestFolder::new("kept-files-not-durable");
        let path = folder.path().join("layout");
        let (written, asked) = write_watched(&path, "quick", false, true);
        assert_eq!(written, Ok(Locking::Held));
        assert!(std::fs::read_to_string(&path).is_ok_and(|words| words == "quick"));
        let [
            Asked::WrittenLocked {
                synced: false,
                folder_there: true,
                ..
            },
            Asked::Renamed { onto },
        ] = asked.as_slice()
        else {
            panic!("written aside, renamed, nothing synced: {asked:?}");
        };
        assert_eq!(onto, "layout");
    }

    /// A file of the preferences in a folder not made yet is given whole, synced, to the safe
    /// writing, which makes the folder and syncs it in the one that holds it. The fault: the
    /// folder made before it, or made without its sync, a cut of the power could take it away with
    /// the file. No folder is synced on Windows, and the engine's files say their syncs with the
    /// debug assertions only.
    #[cfg(all(debug_assertions, not(windows)))]
    #[test]
    fn a_new_folder_of_the_preferences_is_made_by_the_safe_writing() {
        let folder = t3dd_base::test_support::TestFolder::new("kept-files-new-folder");
        let path = folder.path().join("new").join("layout");
        let (written, asked) = write_watched(&path, "words", true, true);
        assert_eq!(written, Ok(Locking::Held));
        assert!(std::fs::read_to_string(&path).is_ok_and(|words| words == "words"));
        let [
            Asked::WrittenLocked {
                synced: true,
                folder_there: false,
                ..
            },
            Asked::EntriesSynced { folder: holder },
            Asked::Renamed { .. },
            Asked::FolderSynced,
        ] = asked.as_slice()
        else {
            panic!(
                "written aside in a folder not there, the folder made synced, renamed: {asked:?}"
            );
        };
        assert_eq!(
            holder,
            folder.path(),
            "the new folder synced in the one that holds it"
        );
    }

    /// On a disk that keeps no lock (a network share without its service of locks), a file of the
    /// preferences is written anyway: beside it without the lock, synced, renamed over the old one,
    /// its folder synced. The fault: the safe writing refused it, and the preferences were never
    /// written there (request 63).
    #[test]
    fn a_file_of_the_preferences_is_written_on_a_disk_without_locks() {
        let folder = t3dd_base::test_support::TestFolder::new("kept-files-no-locks");
        let path = folder.path().join("layout");
        assert!(std::fs::write(&path, "old").is_ok());
        let (written, asked) = write_watched(&path, "new", true, false);
        assert_eq!(written, Ok(Locking::Unheld));
        assert!(std::fs::read_to_string(&path).is_ok_and(|words| words == "new"));
        let [
            Asked::WrittenLocked { name: refused, .. },
            Asked::Written {
                name: aside,
                synced: true,
            },
            Asked::Renamed { onto },
            Asked::FolderSynced,
        ] = asked.as_slice()
        else {
            panic!("lock refused, written aside and synced, renamed, folder synced: {asked:?}");
        };
        assert_eq!(refused, aside, "the same file beside it");
        assert_ne!(aside, "layout", "written beside the file, never in it");
        assert_eq!(onto, "layout");
    }

    /// Each file given is written before the close ends, the projects opened only when they
    /// changed; one refused by the disk, or whose path names no file, is told, its path once. The
    /// faults: a file given was lost with the thread; the message of a file refused said its path
    /// twice.
    #[test]
    fn each_file_given_is_written_or_told_at_the_close() {
        let folder = t3dd_base::test_support::TestFolder::new("kept-files");
        let recent = folder.path().join("deep").join("recent.txt");
        let mut files = KeptFiles::default();
        let projects = ["/a".to_owned()];
        let mut followed = RecentFile::new(recent.clone(), &projects);
        followed.follow((&projects, 4), &mut files, true);
        assert_eq!(files.finish(later()), [], "not changed: not written");
        followed.follow((&["/b".to_owned()], 4), &mut files, true);
        // Its folder is a file: no disk writes it.
        let under_a_file = folder.path().join("a-file").join("layout");
        assert!(std::fs::write(folder.path().join("a-file"), "").is_ok());
        files.keep(&under_a_file, String::new(), "the layout", true);
        let no_name = folder.path().join("..");
        files.keep(&no_name, String::new(), "the shortcuts", true);
        let ends = files.finish(later());
        assert_eq!(ends.len(), 3);
        assert_eq!(ends[0].written, Some(Ok(())));
        assert!(std::fs::read_to_string(&recent).is_ok_and(|words| words.contains("/b")));
        assert_eq!(ends[0].refused(), None, "written: nothing to say");
        for (end, path) in ends[1..].iter().zip([&under_a_file, &no_name]) {
            let said = end.refused().unwrap_or_default();
            let named = path.display().to_string();
            assert_eq!(said.matches(&named).count(), 1, "named once: {said}");
        }
    }

    /// Two windows of the editor open projects: the file keeps those of both, the last opened first,
    /// and one taken off the list does not come back. Fault posed: the list of a window written over
    /// the file → the projects opened in the other are forgotten.
    #[test]
    fn the_recent_projects_of_two_windows_are_kept_together() {
        let folder = t3dd_base::test_support::TestFolder::new("kept-files-two");
        let path = folder.path().join("recent.txt");
        let names =
            |names: &[&str]| -> Vec<String> { names.iter().map(|&name| name.to_owned()).collect() };
        let opened = names(&["/a", "/b"]);
        let (mut one, mut two) = (
            RecentFile::new(path.clone(), &opened),
            RecentFile::new(path.clone(), &opened),
        );
        let mut files = KeptFiles::default();
        let mut follow = |window: &mut RecentFile, projects: &[&str]| {
            window.follow((&names(projects), 4), &mut files, true);
            assert_eq!(files.finish(later()).len(), 1, "written");
            let there = std::fs::read_to_string(&path).unwrap_or_default();
            crate::session::recent_projects_read(&there, 16).unwrap_or_default()
        };
        assert_eq!(follow(&mut two, &["/c", "/a", "/b"]), ["/c", "/a", "/b"]);
        assert_eq!(
            follow(&mut one, &["/d", "/a"]),
            ["/d", "/c", "/a"],
            "/b off"
        );
        assert_eq!(
            follow(&mut one, &["/f", "/e", "/d", "/a"]),
            ["/f", "/c", "/e", "/d"],
            "four in all"
        );
    }

    /// Fixed (structure): what the pipe a silent disk writes into is named, beside the file.
    #[cfg(unix)]
    const PIPE_AFTER: &str = ".pipe";

    /// A disk that answers no more: it writes `words` into a pipe beside `path`, which waits for
    /// a reader.
    #[cfg(unix)]
    fn write_into_pipe(path: &Path, words: &str, _durable: bool) -> Result<(), String> {
        std::fs::write(with_end(path, PIPE_AFTER), words).map_err(|error| error.to_string())
    }

    /// A disk that answers no more holds the close no longer than its limit, and each file not
    /// written is told. The fault: the close joined the thread that writes, for ever. The disk is a
    /// pipe of the system nobody reads (`mkfifo`, a tool of Unix alone).
    #[cfg(unix)]
    #[test]
    fn a_silent_disk_does_not_hold_the_close() {
        let folder = t3dd_base::test_support::TestFolder::new("kept-files-silent");
        let path = folder.path().join("layout");
        let pipe = with_end(&path, PIPE_AFTER);
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.is_ok_and(|made| made.success()), "the pipe is made");
        let mut files = KeptFiles {
            writer: None,
            write: write_into_pipe,
        };
        files.keep(&path, "words".to_owned(), "the layout", true);
        files.keep(
            &folder.path().join("other"),
            String::new(),
            "the shortcuts",
            true,
        );
        let (closed, close) = channel();
        let until = Instant::now() + Duration::from_millis(50);
        std::thread::spawn(move || {
            let _ = closed.send(files.finish(until));
        });
        let ends = close.recv_timeout(t3dd_base::test_support::TEST_WAIT_LIMIT);
        // Read at last, the thread ends, whatever came.
        let _ = std::fs::read(&pipe);
        let Ok(ends) = ends else {
            panic!("the close waited for the disk");
        };
        let told: Vec<_> = ends.iter().map(|end| (end.what, &end.written)).collect();
        assert_eq!(told, [("the layout", &None), ("the shortcuts", &None)]);
    }

    /// The quiet time of a file a cut writing left: the default of its setting
    /// (`editor.preferences.leftover_quiet_ms`).
    fn quiet() -> Duration {
        let quiet = crate::settings::PreferencesSettings::default().leftover_quiet_ms;
        Duration::from_millis(u64::from(quiet))
    }

    /// A file of the preferences in `folder`, and the file its former writing left beside it,
    /// written now; when it was last changed, as the disk says.
    fn left_beside(folder: &t3dd_base::test_support::TestFolder) -> (PathBuf, PathBuf, SystemTime) {
        let path = folder.path().join("layout.txt");
        let left = with_end(&path, FORMER_WRITING);
        let written = std::fs::write(&path, "kept")
            .and_then(|()| std::fs::write(&left, "half"))
            .and_then(|()| std::fs::metadata(&left)?.modified());
        match written {
            Ok(changed) => (path, left, changed),
            Err(error) => panic!("the files of the test are written: {error}"),
        }
    }

    /// The fault (request 64): a file the former writing of a preference left beside it, a close
    /// cut short, stayed on the disk for ever. At the launch, unchanged for the quiet time and held
    /// by no program, it is removed; the file of the preference stays. The clock is the test's:
    /// past the date of the file by the quiet time.
    #[test]
    fn a_file_a_former_writing_left_is_removed_at_the_launch() {
        let folder = t3dd_base::test_support::TestFolder::new("kept-files-leftover");
        let (path, left, changed) = left_beside(&folder);
        let now = changed + quiet() + Duration::from_millis(1);
        assert_eq!(
            remove_former_leftover(&path, now, quiet()),
            Leftover::Removed(left.clone())
        );
        assert!(!left.exists(), "the file a cut writing left stays");
        assert_eq!(std::fs::read_to_string(&path).ok().as_deref(), Some("kept"));
        assert_eq!(remove_former_leftover(&path, now, quiet()), Leftover::None);
    }

    /// A file of that form changed within the quiet time may be an editor's writing it still: it is
    /// left. The clock is the test's: within the quiet time of its date.
    #[test]
    fn a_file_a_writing_changed_lately_is_left() {
        let folder = t3dd_base::test_support::TestFolder::new("kept-files-leftover-late");
        let (path, left, changed) = left_beside(&folder);
        let now = changed + quiet() - Duration::from_millis(1);
        assert_eq!(
            remove_former_leftover(&path, now, quiet()),
            Leftover::Left(left.clone())
        );
        assert!(left.exists(), "a file a writing may still write is removed");
    }

    /// A file of that form a program holds a lock on is left, however old.
    #[test]
    fn a_file_a_program_holds_is_left() {
        let folder = t3dd_base::test_support::TestFolder::new("kept-files-leftover-held");
        let (path, left, changed) = left_beside(&folder);
        let held = std::fs::File::open(&left).and_then(|held| {
            held.try_lock().map_err(std::io::Error::other)?;
            Ok(held)
        });
        assert!(held.is_ok(), "the lock of the test is taken: {held:?}");
        let now = changed + quiet() + Duration::from_millis(1);
        assert_eq!(
            remove_former_leftover(&path, now, quiet()),
            Leftover::Left(left.clone())
        );
        assert!(left.exists(), "a file a program holds is removed");
        drop(held);
    }

    /// The fault: a file of that form the person may read but not write (read alone, or another's
    /// they may read, in their folder) failed to open to be written and stayed for ever, said at
    /// each launch. Opened to be read, it is removed, its folder being the person's.
    #[cfg(unix)]
    #[test]
    fn a_file_a_writing_left_read_alone_is_removed() {
        use std::os::unix::fs::PermissionsExt;
        let folder = t3dd_base::test_support::TestFolder::new("kept-files-leftover-read-alone");
        let (path, left, changed) = left_beside(&folder);
        let read_alone = std::fs::set_permissions(&left, std::fs::Permissions::from_mode(0o444));
        assert!(
            read_alone.is_ok(),
            "the file of the test is made read alone: {read_alone:?}"
        );
        let now = changed + quiet() + Duration::from_millis(1);
        assert_eq!(
            remove_former_leftover(&path, now, quiet()),
            Leftover::Removed(left.clone())
        );
        assert!(!left.exists(), "a file read alone a cut writing left stays");
    }
}

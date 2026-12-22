//! The program of a test image of the calibrator, launched beside the editor
//! (`011-affichage-a-l-ecran-et-latence`, A1.2 D, A1.7; docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.12, step 7).
//!
//! A view of a test image runs the engine's example `p2-image-d-essai` as a child of the editor,
//! one program per launch: a crash costs that view alone (D11). The program makes one image,
//! writes it to a PNG file and ends by itself; it holds no link, so nothing is sent to it while it
//! runs.
//!
//! **The editor never waits on a child** (D3, D13). [`Children::launch`] starts a thread of its
//! own, `t3dd-test-image`, and returns: the thread makes the folder of the launch, spawns the
//! program, reads its end (the end of its standard output, without polling), reaps it, reads its
//! file, decodes the PNG, puts the image in a pane and scales it to the size its pane was last laid
//! at (`ImagePane::prepare`), then hands the pane to the loop and wakes it; a program that could
//! not start comes back the same way, with why. The loop takes what came ([`Children::take`]) with
//! no wait and no allocation, and moves the pane in.
//!
//! **Nothing outlives it.** Each launch writes in a folder of its own under a folder of the
//! editor in the temporary folder of the system, out of the repository; the thread removes it
//! once the image is read, or once the program is stopped. Closing a view, launching it again or
//! closing the editor stops its program: killed while it is not reaped (a lock that the stop, the
//! spawn and the reaping take in turn: a program spawned after its stop is killed at once, and the
//! number of a process reaped, which the system may give again, is never signalled); the editor
//! does not wait for its end. A program left by an editor that crashed ends by itself at the end
//! of its one image: it is never launched with a window. The folder an editor killed or crashed
//! left is removed by the next editor, at its first launch: each editor holds a lock beside its
//! folder while it lives, made before the folder, and a folder whose lock no editor holds is
//! removed with its lock ([`sweep_left`]). A lock an editor killed left alone, its folder not made
//! yet or already removed, goes the same way once it is older than the editor that sweeps.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_controls::widgets::{ImagePane, Look, Rect};
use t3dd_gpu::BackendChoice;

use crate::labels::{Label, Language};

/// Fixed (format): the name of the program of the test image, beside the editor's (both built
/// in the same folder: `cargo build -p p2-image-d-essai`).
pub(crate) const PROGRAM: &str = "p2-image-d-essai";

/// Fixed (format): the name of the file of the test image in the folder of a launch.
const IMAGE_FILE: &str = "test-image.png";

/// Fixed (format): the name of the file the program writes what it says to, in the folder of a
/// launch: the end of it says why it failed.
const SAID_FILE: &str = "program.log";

/// Fixed (format): the name of the thread that waits for a program and reads its image.
const THREAD: &str = "t3dd-test-image";

/// Fixed (format): the folder of the editor's images of test in the temporary folder of the
/// system, followed by the number of its process: two editors never share one.
const FOLDER_PREFIX: &str = "t3dd-editor-test-images-";

/// Fixed (format): what follows [`FOLDER_PREFIX`] in the name of the lock of a folder of images,
/// beside it, before the name of the folder past the prefix.
const LOCK_MARK: &str = "held-";

/// Fixed (format): the most bytes the compression of a PNG file (deflate) makes of one of its
/// bytes. An image that says it holds more than its file times this is refused before anything
/// is allocated for it: a file tampered with or cut never asks the memory for sides it cannot
/// hold.
const MOST_INFLATION: usize = 1032;

/// Where the program of the test image is, and the folder its launches write in.
#[derive(Debug, Clone)]
pub(crate) struct ChildSetup {
    pub(crate) program: PathBuf,
    pub(crate) folder: PathBuf,
}

impl ChildSetup {
    /// The program beside the editor's, and a folder of this process in the temporary folder.
    pub(crate) fn beside_the_editor() -> Self {
        let program = std::env::current_exe()
            .ok()
            .and_then(|editor| editor.parent().map(|folder| folder.join(PROGRAM)))
            .unwrap_or_else(|| PathBuf::from(PROGRAM));
        let folder = std::env::temp_dir().join(format!("{FOLDER_PREFIX}{}", std::process::id()));
        Self { program, folder }
    }
}

/// The lock of the folder of images `folder`, beside it: the prefix, the mark and the name of
/// the folder past the prefix (its whole name when it has none).
fn lock_beside(folder: &Path) -> PathBuf {
    let name = folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let past = name.strip_prefix(FOLDER_PREFIX).unwrap_or(&name);
    folder.with_file_name(format!("{FOLDER_PREFIX}{LOCK_MARK}{past}"))
}

/// The lock at `path`, made and taken, if no other program holds it; taken, it is still the file
/// the path names, as a sweep removes a lock only while it holds it ([`remove_if_free`]); on
/// Windows, as nobody removes a lock while it is open (`t3dd_base::share_lock_file`). Never waits.
/// A lock removed by a sweep between its making and its taking is made again at once, at most
/// `tries_most` times in all (`editor.lock_tries_most`). None when another program holds it, or
/// when it cannot be made. An error when the system cannot say whether the path still names it, or
/// when it was removed under each of its `tries_most` takings: told, never tried without end. A
/// file already there is never emptied: the path, known in advance, may name another's file
/// through a link. On a disk that keeps no lock (some network shares), none too.
pub(crate) fn take_lock(path: &Path, tries_most: u32) -> std::io::Result<Option<std::fs::File>> {
    match take_lock_where_kept(path, tries_most) {
        Err(error) if t3dd_base::keeps_no_lock(&error) => Ok(None),
        taken => taken,
    }
}

/// [`take_lock`], but a disk that keeps no lock is an error that says so
/// (`t3dd_base::keeps_no_lock`), for a caller that tells it rather than take it for another's lock
/// ([`refused`]).
pub(crate) fn take_lock_where_kept(
    path: &Path,
    tries_most: u32,
) -> std::io::Result<Option<std::fs::File>> {
    take_lock_by(path, tries_most, t3dd_base::still_names)
}

/// What a taking of the lock at `path` that the system refused says: none when another program
/// holds it; the error of the system when the disk keeps no lock, as some network shares. Its file
/// is removed then only when this taking `made` it and the error says for good that the disk keeps
/// none. "No locks available" may pass (`t3dd_base::lock_want_may_pass`): another editor may have
/// taken the file since it was made, so it is left, for the next taking.
pub(crate) fn refused(
    path: &Path,
    made: bool,
    refusal: std::fs::TryLockError,
) -> std::io::Result<Option<std::fs::File>> {
    match refusal {
        std::fs::TryLockError::Error(error) if t3dd_base::keeps_no_lock(&error) => {
            if made && !t3dd_base::lock_want_may_pass(&error) {
                // A removal that fails leaves an empty file; the error of the lock says why.
                let _ = std::fs::remove_file(path);
            }
            Err(error)
        }
        _ => Ok(None),
    }
}

/// [`take_lock`], whether the path still names the file taken read by `still_names`
/// (`t3dd_base::still_names`, the one answer of every lock file: by the device and the number of
/// the file on Unix, never by its dates; a test gives a system that fails).
fn take_lock_by(
    path: &Path,
    tries_most: u32,
    still_names: impl Fn(&std::fs::File, &Path) -> std::io::Result<bool>,
) -> std::io::Result<Option<std::fs::File>> {
    for _ in 0..tries_most {
        let mut opening = std::fs::OpenOptions::new();
        opening.read(true).write(true);
        t3dd_base::share_lock_file(&mut opening);
        let opened = opening
            .clone()
            .create_new(true)
            .open(path)
            .map(|held| (held, true))
            .or_else(|_| {
                opening
                    .create(true)
                    .truncate(false)
                    .open(path)
                    .map(|held| (held, false))
            });
        let Ok((held, made)) = opened else {
            return Ok(None);
        };
        if let Err(refusal) = held.try_lock() {
            drop(held);
            return refused(path, made, refusal);
        }
        if still_names(&held, path)? {
            return Ok(Some(held));
        }
    }
    Err(std::io::Error::other(format!(
        "{}: the lock was removed under each of its {tries_most} takings \
         (editor.lock_tries_most)",
        path.display()
    )))
}

/// Whether `path` still names the file `held` (`t3dd_base::still_names`). A path the system cannot
/// read names it no more: a sweep then leaves the lock alone.
fn still_named(held: &std::fs::File, path: &Path) -> bool {
    matches!(t3dd_base::still_names(held, path), Ok(true))
}

/// Lets go of the lock `held` at `path` ([`take_lock`]), its file removed
/// (`t3dd_base::let_go_lock_file`).
pub(crate) fn let_go(held: std::fs::File, path: &Path) {
    t3dd_base::let_go_lock_file(held, &mut || {
        // Left behind, it is an empty file that the next sweep takes.
        let _ = std::fs::remove_file(path);
    });
}

/// Removes `folder` and its lock `lock` if no living program holds the lock, `folder` while it is
/// held, the lock as it is let go ([`let_go`]): a program that made it again and holds it keeps its
/// own ([`take_lock`]). A folder without its lock is no living program's, its lock being made
/// before it: the lock is made and held here, so that no program takes the folder meanwhile.
/// `folder` the lock itself, only the lock goes, if it is there. A lock not taken within
/// `tries_most` takings ([`take_lock`]) is left alone.
pub(crate) fn remove_if_free(folder: &Path, lock: &Path, tries_most: u32) {
    let held = if folder == lock {
        let mut opening = std::fs::OpenOptions::new();
        opening.read(true);
        t3dd_base::share_lock_file(&mut opening);
        opening
            .open(lock)
            .ok()
            .filter(|held| held.try_lock().is_ok() && still_named(held, lock))
    } else {
        take_lock(lock, tries_most).ok().flatten()
    };
    let Some(held) = held else {
        return;
    };
    if folder != lock {
        let _removed = std::fs::remove_dir_all(folder);
    }
    let_go(held, lock);
}

/// Removes, beside `own` (the folder of images of this editor), the folders of images that editors
/// killed or crashed left, with their locks: those whose lock no living editor holds. A lock
/// without its folder is left alone when it is not older than this editor, open since `began`: an
/// editor at its first launch may have made it and not taken it yet, its folder made only after.
/// Older, and held by no one, an editor killed left it: it goes too. Off the images, on the thread
/// of a launch; each lock taken within `tries_most` takings ([`take_lock`]).
fn sweep_left(own: &Path, began: SystemTime, tries_most: u32) {
    let Some(temp) = own.parent() else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(temp) else {
        return;
    };
    for entry in entries.flatten() {
        let found = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Some(past) = name.strip_prefix(FOLDER_PREFIX) else {
            continue;
        };
        let Some(of_lock) = past.strip_prefix(LOCK_MARK) else {
            if found != own {
                remove_if_free(&found, &lock_beside(&found), tries_most);
            }
            continue;
        };
        // A lock: with its folder, it goes with it.
        let folder = found.with_file_name(format!("{FOLDER_PREFIX}{of_lock}"));
        let older = entry
            .metadata()
            .and_then(|about| about.modified())
            .is_ok_and(|made| made < began);
        if folder != own && older && !folder.exists() {
            remove_if_free(&found, &found, tries_most);
        }
    }
}

/// What a launch gives the loop: the view, the launch, and the pane of its image, or why there
/// is none.
pub(crate) struct Delivered {
    pub(crate) view: u32,
    pub(crate) launch: u32,
    pub(crate) image: Result<ImagePane, Failure>,
}

/// What failed in a launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Failed {
    /// Its thread did not start.
    Thread,
    /// Its folder could not be made.
    Folder,
    /// The file of what it says could not be made.
    Journal,
    /// The program did not start: it is not built beside the editor.
    Program,
    /// The program ended with a failure.
    Ended,
    /// Its end could not be read.
    EndUnread,
    /// It was stopped.
    Stopped,
    /// Its file could not be read.
    Unreadable,
    /// Its file is no PNG.
    NotPng,
    /// Its image is not red, green, blue and alpha of eight bits.
    NotRgba,
    /// Its image says it is larger than its file can hold.
    TooLarge,
    /// Its image could not be read or shown.
    Image,
}

impl Failed {
    /// What it says, `{}` where what the system or the program said goes (and, for a program not
    /// built, its name after).
    const fn label(self) -> Label {
        match self {
            Self::Thread => Label::FailedThread,
            Self::Folder => Label::FailedFolder,
            Self::Journal => Label::FailedJournal,
            Self::Program => Label::FailedProgram,
            Self::Ended => Label::FailedEnded,
            Self::EndUnread => Label::FailedEndUnread,
            Self::Stopped => Label::FailedStopped,
            Self::Unreadable => Label::FailedUnreadable,
            Self::NotPng => Label::FailedNotPng,
            Self::NotRgba => Label::FailedNotRgba,
            Self::TooLarge => Label::FailedTooLarge,
            Self::Image => Label::FailedImage,
        }
    }
}

/// Why a launch made no image: what failed, said in the language of the window; what it is about
/// (a path, the status of the program; empty for nothing); and what the system or the program
/// said, as they said it (empty for nothing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) what: Failed,
    pub(crate) about: String,
    pub(crate) said: String,
}

impl Failure {
    /// `what` failed, the system or the program saying `said`.
    fn new(what: Failed, said: impl std::fmt::Display) -> Self {
        Self::about(what, "", said)
    }

    /// `what` failed about `about` (a path, a status), the system or the program saying `said`.
    fn about(what: Failed, about: impl std::fmt::Display, said: impl std::fmt::Display) -> Self {
        Self {
            what,
            about: about.to_string(),
            said: said.to_string(),
        }
    }

    /// What it says in `language`: what it is about, then what was said after the sign of the
    /// language (`Label::SaidAfter`: « : » with its space before in French), each only when there
    /// is one.
    pub(crate) fn words(&self, language: Language) -> String {
        let mut detail = self.about.clone();
        if !self.said.is_empty() {
            if detail.is_empty() {
                detail.push_str(&self.said);
            } else {
                crate::labels::fill(&mut detail, Label::SaidAfter.text(language), &[&self.said]);
            }
        }
        crate::labels::filled(self.what.label().text(language), &[&detail, PROGRAM])
    }
}

/// What the loop and the thread of a launch share: the program until it is reaped (put under the
/// lock by the thread once spawned, taken by it to reap it), whether it is stopped, and the size
/// of the room of its image ([`packed`]), written by the loop, read by the thread without a lock.
struct Shared {
    child: Mutex<Option<Child>>,
    stopped: AtomicBool,
    room: AtomicU64,
}

/// A program running for a view: its view and its launch, and what its thread shares.
struct Run {
    view: u32,
    launch: u32,
    shared: Arc<Shared>,
}

/// The size of a room, its width and its height, in one word.
fn packed(room: Rect) -> u64 {
    let side = |length: i64| u64::from(u32::try_from(length.max(0)).unwrap_or(u32::MAX));
    (side(room.w) << u32::BITS) | side(room.h)
}

/// The room of the size `word` holds ([`packed`]), at the corner.
fn unpacked(word: u64) -> Rect {
    let height = word & u64::from(u32::MAX);
    let width = word >> u32::BITS;
    Rect::new(0, 0, width.cast_signed(), height.cast_signed())
}

impl Shared {
    /// Stops it: killed if it is spawned and not reaped yet, never spawned if it is not yet; the
    /// thread then removes its folder. Never waits.
    fn stop(&self) {
        // Under the lock: the thread spawns and puts the program under it, and reads this first.
        let mut child = self.child.locked();
        self.stopped.store(true, Ordering::Release);
        if let Some(child) = child.as_mut() {
            // A program that ended already is not reaped: killing it does nothing.
            let _ = child.kill();
        }
    }
}

/// The programs of the test images running, and where their images come back.
pub(crate) struct Children {
    setup: ChildSetup,
    runs: Vec<Run>,
    sent: Sender<Delivered>,
    came: Receiver<Delivered>,
    wake: Arc<dyn Fn() + Send + Sync>,
    /// Whether the editor closed: the folder of its images is then removed by the last thread
    /// too, which a launch stopped as the editor closed may have made again.
    closed: Arc<AtomicBool>,
    /// The lock of the folder of its images, held while the editor lives: taken by the first
    /// launch, before any folder is made, then the folders other editors left swept; tried again
    /// by the next launch if it could not be taken.
    held: Arc<Mutex<Option<std::fs::File>>>,
    /// When the editor began to follow its launches: a lock left alone before is no starting
    /// editor's ([`sweep_left`]).
    began: SystemTime,
}

impl Children {
    /// None running; `wake` wakes the loop once an image came.
    pub(crate) fn new(setup: ChildSetup, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (sent, came) = channel();
        Self {
            setup,
            runs: Vec::new(),
            sent,
            came,
            wake,
            closed: Arc::new(AtomicBool::new(false)),
            held: Arc::new(Mutex::new(None)),
            began: SystemTime::now(),
        }
    }

    /// Whether the launch `launch` of the view `view` runs or ran.
    pub(crate) fn launched(&self, view: u32, launch: u32) -> bool {
        self.runs
            .iter()
            .any(|run| run.view == view && run.launch == launch)
    }

    /// The image of the view `view` is shown in a room of the size of `room` now: the program of
    /// the view scales its image to it. A word written, no lock, no allocation.
    pub(crate) fn set_room(&self, view: u32, room: Rect) {
        for run in self.runs.iter().filter(|run| run.view == view) {
            run.shared.room.store(packed(room), Ordering::Relaxed);
        }
    }

    /// Launches the program of the test image on `backend` for the launch `launch` of the view
    /// `view`, a failure quoting at most `said_bytes` of the end of what it said
    /// (`editor.calibrator.said_bytes`, as it stands at this launch), its image to be scaled for
    /// a pane of the size of `pane` (as laid last, or as [`Self::set_room`] says by then) with
    /// `look`; a program of the view still running is stopped first. The lock of the folder of the
    /// images is taken within `lock_tries` takings (`editor.lock_tries_most`, [`take_lock`]).
    /// Returns at once: the program is spawned, and its image read, on a thread of their own; a
    /// program that could not start comes back as what came, with why. Why the thread could not
    /// start, if it could not.
    pub(crate) fn launch(
        &mut self,
        (view, launch): (u32, u32),
        (backend, said_bytes, lock_tries): (BackendChoice, usize, u32),
        (look, pane): (Look, Rect),
    ) -> Result<(), Failure> {
        self.stop_where(|run| run == view);
        let shared = Arc::new(Shared {
            child: Mutex::new(None),
            stopped: AtomicBool::new(false),
            room: AtomicU64::new(packed(pane)),
        });
        let waited = Waited {
            view,
            launch,
            backend,
            shared: Arc::clone(&shared),
            program: self.setup.program.clone(),
            folder: self.setup.folder.join(format!("{view}-{launch}")),
            said_bytes,
            lock_tries,
            sent: self.sent.clone(),
            wake: Arc::clone(&self.wake),
            closed: Arc::clone(&self.closed),
            held: Arc::clone(&self.held),
            began: self.began,
            images: self.setup.folder.clone(),
        };
        // The thread is never joined: it ends with its program, the editor never waits for it.
        let thread = std::thread::Builder::new()
            .name(THREAD.to_owned())
            .spawn(move || waited.run(look));
        // Kept even when its thread did not start: the launch is not asked again at each write,
        // only by a launch asked anew.
        self.runs.push(Run {
            view,
            launch,
            shared,
        });
        thread
            .map(drop)
            .map_err(|error| Failure::new(Failed::Thread, error))
    }

    /// Stops the program of each view `gone` says, if one runs: it is killed, its folder removed
    /// by its thread. Never waits, allocates nothing.
    pub(crate) fn stop_where(&mut self, mut gone: impl FnMut(u32) -> bool) {
        self.runs.retain(|run| {
            if gone(run.view) {
                run.shared.stop();
                false
            } else {
                true
            }
        });
    }

    /// Gives `take` each image or failure that came since, without waiting and without
    /// allocating.
    pub(crate) fn take(&mut self, mut take: impl FnMut(Delivered)) {
        loop {
            match self.came.try_recv() {
                Ok(delivered) => take(delivered),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return,
            }
        }
    }
}

impl Children {
    /// The editor closes: every program it launched is stopped, and the folder of its images is
    /// removed on a thread of its own ([`FolderEnd::wait`]).
    pub(crate) fn end(mut self) -> FolderEnd {
        self.begin_end()
    }

    /// The body of [`Self::end`]: never waits for the disk.
    fn begin_end(&mut self) -> FolderEnd {
        self.closed.store(true, Ordering::Release);
        for run in &self.runs {
            run.shared.stop();
        }
        let (tell, removed) = channel();
        let (folder, held) = (self.setup.folder.clone(), Arc::clone(&self.held));
        // Not started, its end of the way is dropped: what the wait then says.
        let _started = std::thread::Builder::new()
            .name(FOLDER_THREAD.to_owned())
            .spawn(move || {
                let _ = tell.send(remove_own(&folder, &held));
            });
        FolderEnd {
            folder: self.setup.folder.clone(),
            removed,
        }
    }
}

impl Drop for Children {
    /// Let go without an end asked: ended all the same, nothing waited for.
    fn drop(&mut self) {
        if !self.closed.load(Ordering::Acquire) {
            let _left_to_its_thread = self.begin_end();
        }
    }
}

/// Fixed (structure): the name of the thread that removes the folder of the images at the close.
const FOLDER_THREAD: &str = "t3dd-test-image-folder";

/// Removes `folder`, the images of this editor, and its lock `held`: why not, if it stays.
fn remove_own(folder: &Path, held: &Mutex<Option<std::fs::File>>) -> Result<(), String> {
    let removed = std::fs::remove_dir_all(folder);
    // A launch that takes the lock after this lets it go at its end.
    let_go_own(held, folder);
    match removed {
        Err(error) if folder.exists() => Err(error.to_string()),
        _ => Ok(()),
    }
}

/// Lets go of the lock `held` of `folder`, the images of this editor, when it holds it.
fn let_go_own(held: &Mutex<Option<std::fs::File>>, folder: &Path) {
    let lock = held.locked().take();
    if let Some(lock) = lock {
        let_go(lock, &lock_beside(folder));
    }
}

/// The folder of the images of an editor that closes, being removed.
pub(crate) struct FolderEnd {
    folder: PathBuf,
    removed: Receiver<Result<(), String>>,
}

impl FolderEnd {
    /// Waits for the folder to be removed, until `until` at the latest: why it stays, if it does.
    /// A folder left is removed by the first launch of a test image of a later editor
    /// ([`sweep_left`]).
    pub(crate) fn wait(self, until: Instant) -> Result<(), String> {
        let left = until.saturating_duration_since(Instant::now());
        let removed = match self.removed.recv_timeout(left) {
            Ok(removed) => removed,
            Err(RecvTimeoutError::Timeout) => Err(crate::scene_thread::NO_ANSWER.to_owned()),
            Err(RecvTimeoutError::Disconnected) => Err("its thread did not run".to_owned()),
        };
        removed.map_err(|why| format!("{}: {why}", self.folder.display()))
    }
}

/// What the thread of a launch holds.
struct Waited {
    view: u32,
    launch: u32,
    backend: BackendChoice,
    shared: Arc<Shared>,
    program: PathBuf,
    folder: PathBuf,
    said_bytes: usize,
    /// The most takings of a lock (`editor.lock_tries_most`).
    lock_tries: u32,
    sent: Sender<Delivered>,
    wake: Arc<dyn Fn() + Send + Sync>,
    closed: Arc<AtomicBool>,
    held: Arc<Mutex<Option<std::fs::File>>>,
    began: SystemTime,
    /// The folder of the images of the editor, which holds the folder of the launch.
    images: PathBuf,
}

impl Waited {
    /// Spawns the program, waits for its end (the end of its standard output), reaps it, then,
    /// unless it was stopped, reads its image into a pane scaled with `look` for the room of its
    /// view as the loop last laid it, and hands it to the loop; its folder is removed in every
    /// case.
    fn run(self, look: Look) {
        let image = self.made(look);
        let _ = std::fs::remove_dir_all(&self.folder);
        // The editor closed: the folder of its images goes too once empty, which this launch may
        // have made again after the editor removed it. Never while it runs: another launch may
        // be making its own folder in it.
        if self.closed.load(Ordering::Acquire)
            && let Some(images) = self.folder.parent()
        {
            let _ = std::fs::remove_dir(images);
            // Its lock with it, which this launch may have taken after the editor closed.
            if !images.exists() {
                let_go_own(&self.held, images);
            }
        }
        let Some(image) = image else {
            return;
        };
        let delivered = Delivered {
            view: self.view,
            launch: self.launch,
            image,
        };
        if self.sent.send(delivered).is_ok() {
            (self.wake)();
        }
    }

    /// The image of the program, or why there is none; none at all when it was stopped.
    fn made(&self, look: Look) -> Option<Result<ImagePane, Failure>> {
        let output = match self.spawned() {
            Ok(output) => output?,
            Err(why) => return Some(Err(why)),
        };
        // The answer of the program, read to its end and let go: the end of the stream is the end
        // of the program, waited for without polling.
        if let Some(mut output) = output {
            let _ = std::io::copy(&mut output, &mut std::io::sink());
        }
        // Taken under the lock: from now on the stop never signals it, so its number, reaped
        // below, is never signalled again.
        let child = self.shared.child.locked().take();
        let status = child.map(|mut child| child.wait());
        if self.shared.stopped.load(Ordering::Acquire) {
            return None;
        }
        Some(match status {
            Some(Ok(status)) if status.success() => read_image(&self.folder.join(IMAGE_FILE))
                .and_then(|(size, rgba)| {
                    let mut image = ImagePane::new();
                    image
                        .show(size, &rgba)
                        .map_err(|error| Failure::new(Failed::Image, error))?;
                    image.prepare(&look, unpacked(self.shared.room.load(Ordering::Relaxed)));
                    Ok(image)
                }),
            Some(Ok(status)) => Err(Failure::about(
                Failed::Ended,
                status,
                said_tail(&self.folder.join(SAID_FILE), self.said_bytes),
            )),
            Some(Err(error)) => Err(Failure::new(Failed::EndUnread, error)),
            None => Err(Failure::new(Failed::Stopped, "")),
        })
    }

    /// Makes the folder of the launch and spawns the program in it, put under the lock unless it
    /// was stopped by then (killed and reaped at once). Its standard output once it runs; none
    /// when stopped; why it could not start.
    fn spawned(&self) -> Result<Option<Option<std::process::ChildStdout>>, Failure> {
        if self.shared.stopped.load(Ordering::Acquire) {
            return Ok(None);
        }
        // The lock of the folder of the images first, once for the editor (a launch that comes
        // meanwhile waits for it): no moment where a folder of its own is seen without it. Held by
        // another, it is tried again by the next launch; a system that cannot say whether it holds
        // it fails the launch, with why.
        {
            let mut held = self.held.locked();
            if held.is_none() {
                let lock = lock_beside(&self.images);
                *held = take_lock(&lock, self.lock_tries)
                    .map_err(|error| Failure::about(Failed::Folder, lock.display(), error))?;
                if held.is_some() {
                    sweep_left(&self.images, self.began, self.lock_tries);
                }
            }
        }
        let folder = &self.folder;
        std::fs::create_dir_all(folder)
            .map_err(|error| Failure::about(Failed::Folder, folder.display(), error))?;
        let said = std::fs::File::create(folder.join(SAID_FILE))
            .map_err(|error| Failure::new(Failed::Journal, error))?;
        let mut child = Command::new(&self.program)
            .arg("--project")
            .arg(folder)
            .args(["--file", IMAGE_FILE, "--backend", self.backend.as_str()])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(said))
            .spawn()
            .map_err(|error| Failure::about(Failed::Program, self.program.display(), error))?;
        let output = child.stdout.take();
        let mut held = self.shared.child.locked();
        if self.shared.stopped.load(Ordering::Acquire) {
            drop(held);
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        *held = Some(child);
        Ok(Some(output))
    }
}

/// The end of what the program said in `path`, at most `most` bytes, cut at a boundary of
/// a character: only that end is read. The blanks at the end of the file are passed over first, a
/// window at a time, so that they never take the room of the words before them.
fn said_tail(path: &Path, most: usize) -> String {
    let mut said = Vec::with_capacity(most);
    if let Ok(mut file) = std::fs::File::open(path) {
        let mut end = file.seek(SeekFrom::End(0)).unwrap_or(0);
        loop {
            let start = end.saturating_sub(most as u64);
            said.clear();
            let read = file.seek(SeekFrom::Start(start)).is_ok()
                && Read::by_ref(&mut file)
                    .take(end - start)
                    .read_to_end(&mut said)
                    .is_ok();
            let blanks = said
                .iter()
                .rev()
                .take_while(|byte| byte.is_ascii_whitespace())
                .count();
            // Words at the end of the window, nothing more to read, or blanks back to the start.
            if !read || blanks == 0 || start == 0 && blanks == said.len() {
                break;
            }
            end -= blanks as u64;
        }
    }
    let said = String::from_utf8_lossy(&said);
    let said = said.trim_end();
    // A character cut by the start of the end read shows as a sign of replacement: dropped.
    said.trim_start_matches(char::REPLACEMENT_CHARACTER)
        .to_owned()
}

/// The image of the PNG file at `path`: its width and its height, and its pixels, red, green,
/// blue, alpha of eight bits, rows packed top to bottom, as the program of the test image writes
/// them (`t3dd_gpu`, its file of a texture); any other kind of PNG is refused, and so is one whose
/// sides ask more than its file can hold ([`MOST_INFLATION`]), before anything is allocated.
pub(crate) fn read_image(path: &Path) -> Result<((u32, u32), Vec<u8>), Failure> {
    let unreadable = |error| Failure::about(Failed::Unreadable, path.display(), error);
    let file = std::fs::File::open(path).map_err(unreadable)?;
    let length = file.metadata().map_err(unreadable)?.len();
    let decoder = png::Decoder::new(std::io::BufReader::new(file));
    let mut reader = decoder
        .read_info()
        .map_err(|error| Failure::new(Failed::NotPng, error))?;
    let kind = reader.output_color_type();
    if kind != (png::ColorType::Rgba, png::BitDepth::Eight) {
        return Err(Failure::new(Failed::NotRgba, format_args!("{kind:?}")));
    }
    let most = usize::try_from(length)
        .unwrap_or(usize::MAX)
        .saturating_mul(MOST_INFLATION);
    let size = reader
        .output_buffer_size()
        .filter(|size| *size <= most)
        .ok_or_else(|| Failure::new(Failed::TooLarge, ""))?;
    let mut rgba = vec![0; size];
    let frame = reader
        .next_frame(&mut rgba)
        .map_err(|error| Failure::new(Failed::Image, error))?;
    rgba.truncate(frame.buffer_size());
    Ok(((frame.width, frame.height), rgba))
}

#[cfg(test)]
mod tests;

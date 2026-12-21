//! `project.create`: a new game, whose manifest takes the modules a new project takes for
//! its host and its system (`active-by-default`), each with its default mark, and what they
//! require; its main file; its generated list; and, unless `project.vcs.prepare` is off or
//! the command says otherwise, its preparation for git (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/003-core-architecture.md §3.2, §3.6
//! point 5, §3.15).
//!
//! Everything is computed before anything is written: the list is generated from a copy of
//! the new game, then removed. Cargo and the compiler run for the copy from the nearest
//! existing directory of the game, so that they read the toolchain and every level of the
//! configuration the game will read. The copy is made beside the game, at the same depth,
//! so that it meets the workspace around it as the game will. When it cannot be made there
//! (a directory that cannot be written, a workspace around it that does not list it), it is
//! made in the system's temporary directory, under a name drawn from the game's path, a
//! workspace of its own with the whole paths of the engine; once the files are written, the
//! list is then made again on the game itself (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/005-core-t3dd-journal-le-journal-du-moteu.md`, point
//! 21). Each file is created, never written over one that is there, the manifest first. A
//! creation that fails before they are all written leaves nothing in the project, and can be
//! asked again: it removes the files it wrote, as long as they hold what it wrote, and the
//! folders it made, as long as they are empty; the error names those it could not remove. Once
//! they are all written, a failure is a warning.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::Duration;

use t3dd_alloc::AllocatorChoice;
use t3dd_base::{EngineError, HostKind, MessageTemplate};
use t3dd_collections::ContentHash;
use toml_edit::DocumentMut;

use crate::catalog::{CatalogModule, ModuleCatalog, is_package_name};
use crate::changes::plan_marks;
use crate::codes;
use crate::error::{fail, io_failed, path, read_optional_bytes, read_optional_text, text, texts};
use crate::game_manifest::{GameManifest, LOCK_FILE, MANIFEST_FILE, TakenModule};
use crate::generate::{GenerateReport, GeneratedList};
use crate::only_in::OnlyIn;
use crate::programs::RustTools;
use crate::programs::absolute;
use crate::project::{ENGINE_MODULES_FILE, Project};
use crate::settings::ProjectSettings;
use crate::vcs::{
    VcsGenerateReport, VcsSettings, VersionProvider, check_vcs_settings, plan as vcs_plan,
    write_vcs_files,
};
use crate::writer::ProjectWriter;

/// The main file of a new game, relative to its root.
pub const MAIN_FILE: &str = "src/main.rs";

/// What ends the name of the copy of a new game its list is generated from, beside it.
const STAGING_SUFFIX: &str = ".t3dd-creating";

/// What starts the name of the copy of a new game made in the system's temporary directory.
const APART_STAGING_PREFIX: &str = "t3dd-creating-";

/// What ends the name of the file that a running creation holds locked, beside its copy.
const STAGING_LOCK_SUFFIX: &str = ".lock";

/// Fixed (format): the bytes of the hash of a game's path that name its copy apart, a part
/// of the name of that copy: enough that two games never meet there.
const APART_NAME_HASH_BYTES: usize = 8;

/// What makes a manifest a workspace of its own, so that Cargo looks for none around it.
const OWN_WORKSPACE: &str = "\n[workspace]\n";

/// The main file of a new game: it starts the engine with the generated list, in the launch
/// profile of its output: development in a build for development, a shipped game in the
/// outputs "test" and "production".
const MAIN_TEXT: &str = "//! The game.

mod engine_modules;

/// The launch profile of a build for development.
#[cfg(feature = \"t3dd-development\")]
const LAUNCH_PROFILE: t3dd_base::HostProfile = t3dd_base::HostProfile::Development;

/// The launch profile of a shipped game, in the outputs \"test\" and \"production\".
#[cfg(not(feature = \"t3dd-development\"))]
const LAUNCH_PROFILE: t3dd_base::HostProfile = t3dd_base::HostProfile::ShippedGame;

fn main() -> Result<(), t3dd_base::EngineError> {
    let mut engine = t3dd_engine::EngineBuilder::new(t3dd_base::HostKind::Game, LAUNCH_PROFILE)
        .modules(
            engine_modules::PRESENT,
            engine_modules::DIRECTORY,
            engine_modules::MARK,
        )
        .allocator(engine_modules::ENGINE_ALLOCATOR)
        .start()?;
    engine.run()?;
    Ok(())
}
";

/// A project to create.
#[derive(Clone, Debug)]
pub struct NewProject<'a> {
    /// Its directory, which holds no manifest yet; its name is the game's.
    pub path: PathBuf,
    /// The host it is made for.
    pub host: HostKind,
    /// The system it is made for (`cfg(target_os)` names).
    pub platform: String,
    /// The modules it takes; the modules a new project takes for its host and system when
    /// none are given.
    pub modules: Option<Vec<String>>,
    /// Whether it is prepared for git; `project.vcs.prepare` when not said.
    pub vcs: Option<bool>,
    /// The root of the engine's repository.
    pub engine_root: PathBuf,
    /// The catalogue of the engine's modules.
    pub catalog: &'a ModuleCatalog,
    /// The programs of the toolchain.
    pub tools: &'a RustTools,
    /// The target its list is generated for.
    pub target: String,
    /// The allocator it chooses for that target (`memory.allocator`).
    pub allocator: AllocatorChoice,
    /// `project.build_mark.*`, `project.presence.*` and `project.create.*`: a value out of
    /// the range of its declaration is refused before anything is written.
    pub settings: &'a ProjectSettings,
}

/// What `project.create` did.
#[derive(Clone, Debug, PartialEq)]
pub struct CreateReport {
    /// The manifest written.
    pub manifest: PathBuf,
    /// The modules taken, in start order, with their marks.
    pub modules: Vec<(String, OnlyIn)>,
    /// The list generated.
    pub list: GenerateReport,
    /// The preparation for git, when made whole.
    pub vcs: Option<VcsGenerateReport>,
    /// Every file written, in the order written, those of a preparation for git stopped by
    /// an error included.
    pub files: Vec<PathBuf>,
    /// What was not done, with its reason, the project being made: the lock file, the list
    /// made again on the game, the preparation for git, when they failed.
    pub warnings: Vec<EngineError>,
}

static EXISTS_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "a project already exists at {path}",
    &["path"],
    Some("choose an empty directory"),
    None,
);

static FILE_EXISTS_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "{path} is already there: a new project would replace it",
    &["path"],
    Some("choose an empty directory, or move the file away"),
    None,
);

static NAME_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "{name} cannot name a game: a name is ASCII letters, digits, '-' and '_', and does not start with a digit",
    &["name"],
    None,
    None,
);

static VCS_UNAVAILABLE_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the project is made, but not prepared for git: {reason}",
    &["reason"],
    Some("prepare it again once the reason is dealt with"),
    Some("project.vcs.generate"),
);

static VCS_MISSING_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the project is made, but not prepared for git: {reason}",
    &["reason"],
    Some("install git, or name its program in `project.vcs.program`, then prepare the project"),
    Some("project.vcs.generate"),
);

static LEFT_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the project is not made: {reason}; {left} could not be taken back",
    &["reason", "left"],
    Some("remove the files left if they are not yours, then ask again"),
    None,
);

static RUNNING_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "another creation of the game {path} is running",
    &["path"],
    Some("wait for it to end, then ask again"),
    None,
);

static LOCK_HELD_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "another program holds the lock file {path} of the creation",
    &["path"],
    Some(
        "a backup, a synchronization or an antivirus may read it: wait for it to end, then ask again, or raise `project.create.lock_retry_wait_ms`",
    ),
    None,
);

static NOT_LISTED_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the project is made, but its list could not be made again on it, in the workspace {workspace}: {reason}",
    &["workspace", "reason"],
    Some(
        "add the game to the `members` of the workspace {workspace}, then generate the list again",
    ),
    Some("project.module.generate"),
);

static NOT_REGENERATED_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the project is made, but its list could not be made again on it: {reason}",
    &["reason"],
    Some("generate the list again once the reason is dealt with"),
    Some("project.module.generate"),
);

/// Whether a new project made for `host` takes `module`: it is active by default and may
/// live in that host, on the system `platform` (§3.2, §3.6 point 5).
pub(crate) fn in_new_project(module: &CatalogModule, host: HostKind, platform: &str) -> bool {
    module.active_by_default && module.fits(host, platform)
}

/// Why a copy of a new game did not take its place.
enum ClaimError {
    /// The place cannot be written, or its system takes no lock on a file: the copy goes
    /// apart, in the system's temporary directory.
    Unwritable(EngineError),
    /// The creation stops: another one runs, or the lock fails otherwise, or cannot be read.
    Stopped(EngineError),
}

impl ClaimError {
    /// The error, whatever it means for the copy.
    fn into_error(self) -> EngineError {
        match self {
            Self::Unwritable(error) | Self::Stopped(error) => error,
        }
    }
}

/// How a lock file is tried again (`project.create.*`).
#[derive(Clone, Copy)]
struct Again {
    /// How many times, at most.
    tries: u32,
    /// How much longer than the one before each wait lasts.
    wait: Duration,
}

impl Again {
    /// The tries and the waits of `settings`.
    fn of(settings: crate::settings::CreateSettings) -> Self {
        Self {
            tries: settings.lock_reopen_tries,
            wait: Duration::from_millis(u64::from(settings.lock_retry_wait_ms)),
        }
    }

    /// Waits before the try again of rank `rank`, the first being 1: longer at each, so that a
    /// file held for a moment is had soon, and one held longer without a busy loop.
    fn wait_before(self, rank: u32) {
        let wait = self.wait.saturating_mul(rank);
        if !wait.is_zero() {
            std::thread::sleep(wait);
        }
    }
}

/// Removes a lock file by `remove`, again as `again` says while the system refuses it: another
/// program holds it open. Still refused, it stays: the next creation takes it.
#[cfg(any(windows, test))]
fn remove_again(again: Again, remove: &mut dyn FnMut() -> std::io::Result<()>) {
    for rank in 0..=again.tries {
        if rank > 0 {
            again.wait_before(rank);
        }
        match remove() {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {}
            _ => return,
        }
    }
}

/// What opening a lock file gave.
enum Opening {
    /// The lock file, open.
    Open(File),
    /// Refused while a creation that ends removes it, or while another program holds it: it is
    /// opened again. The system's refusal, when it may also mean that the place cannot be written
    /// (an access denied on Windows).
    Removing(Option<std::io::Error>),
}

/// Opens the lock file at `lock_path`, made when missing; on Windows, without letting it be
/// removed while it is open. Refused while a creation that ends removes it, which Windows
/// says by a sharing violation, or by an access denied while the name waits to be removed.
fn open_lock_file(lock_path: &Path) -> Result<Opening, ClaimError> {
    let mut options = File::options();
    options.create(true).write(true).truncate(false);
    share_lock_file(&mut options);
    match options.open(lock_path) {
        Ok(file) => Ok(Opening::Open(file)),
        Err(error) => {
            let code = error.raw_os_error();
            if code.is_some_and(|code| REMOVAL_REFUSALS.contains(&code)) {
                Ok(Opening::Removing(None))
            } else if code.is_some_and(|code| REMOVAL_DENIALS.contains(&code)) {
                Ok(Opening::Removing(Some(error)))
            } else {
                Err(ClaimError::Unwritable(io_failed(
                    "create", lock_path, &error,
                )))
            }
        }
    }
}

/// What a lock file asks of each system, isolated here by system: the errors it reads, how it
/// is shared, how it is let go, and whether a path still names an open file.
mod lock_system {
    /// A lock file on Unix: removed while it may be open, its identity read from its device
    /// and its file number.
    #[cfg(unix)]
    pub(super) mod on_unix {
        use std::fs::File;
        use std::path::Path;

        use t3dd_base::EngineError;

        use crate::error::io_failed;

        /// Fixed (standard): `ENOLCK`, "no locks available", on Linux and Android: a file
        /// system that keeps no lock, such as a network share whose lock service does not
        /// answer.
        #[cfg(any(target_os = "linux", target_os = "android"))]
        const NO_LOCKS_AVAILABLE: i32 = 37;

        /// Fixed (standard): `ENOLCK`, "no locks available", on Apple's systems and the BSDs.
        #[cfg(any(
            target_vendor = "apple",
            target_os = "freebsd",
            target_os = "netbsd",
            target_os = "openbsd",
            target_os = "dragonfly"
        ))]
        const NO_LOCKS_AVAILABLE: i32 = 77;

        /// Fixed (standard): `ENOLCK`, "no locks available", on illumos and Solaris.
        #[cfg(any(target_os = "illumos", target_os = "solaris"))]
        const NO_LOCKS_AVAILABLE: i32 = 46;

        /// The system's errors of a lock that the file system does not keep, beside those
        /// the standard library names unsupported.
        #[cfg(any(
            target_os = "linux",
            target_os = "android",
            target_vendor = "apple",
            target_os = "freebsd",
            target_os = "netbsd",
            target_os = "openbsd",
            target_os = "dragonfly",
            target_os = "illumos",
            target_os = "solaris"
        ))]
        pub(in crate::create) const NO_LOCK_ERRORS: &[i32] = &[NO_LOCKS_AVAILABLE];

        /// The system's errors of a lock that the file system does not keep, beside those
        /// the standard library names unsupported: none known on this system.
        #[cfg(not(any(
            target_os = "linux",
            target_os = "android",
            target_vendor = "apple",
            target_os = "freebsd",
            target_os = "netbsd",
            target_os = "openbsd",
            target_os = "dragonfly",
            target_os = "illumos",
            target_os = "solaris"
        )))]
        pub(in crate::create) const NO_LOCK_ERRORS: &[i32] = &[];

        /// Whether `lock_path` still names `opened`: the same device and the same file
        /// number. A creation that ends removes its lock file before letting it go, so that
        /// the lock a creation took, or was refused, on a file opened just before is not the
        /// place's.
        pub(in crate::create) fn still_named(
            opened: &File,
            lock_path: &Path,
        ) -> Result<bool, EngineError> {
            use std::os::unix::fs::MetadataExt;

            let mine = opened
                .metadata()
                .map_err(|error| io_failed("read", lock_path, &error))?;
            match std::fs::metadata(lock_path) {
                Ok(named) => Ok(named.dev() == mine.dev() && named.ino() == mine.ino()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
                Err(error) => Err(io_failed("read", lock_path, &error)),
            }
        }
    }

    /// A lock file on Windows: opened without letting it be removed, so that it is never
    /// removed while a creation holds it open.
    #[cfg(windows)]
    pub(super) mod on_windows {
        use std::fs::{File, OpenOptions};
        use std::path::Path;

        use t3dd_base::EngineError;

        use super::super::{Again, remove_again};

        /// Fixed (standard): the bit of a sharing mode that lets other handles read
        /// (`FILE_SHARE_READ`).
        pub(in crate::create) const SHARE_READING: u32 = 0x1;

        /// Fixed (standard): the bit of a sharing mode that lets other handles write
        /// (`FILE_SHARE_WRITE`).
        pub(in crate::create) const SHARE_WRITING: u32 = 0x2;

        /// How a lock file is shared: reading and writing, never removal (the bit
        /// `FILE_SHARE_DELETE` is left out), so that it cannot be removed while a creation
        /// holds it open.
        const LOCK_FILE_SHARING: u32 = SHARE_READING | SHARE_WRITING;

        /// Fixed (standard): the error of an opening that the sharing of another handle
        /// refuses (`ERROR_SHARING_VIOLATION`): on a lock file, a creation that ends is
        /// removing it, or another program reads it without letting it be written.
        const SHARING_VIOLATION: i32 = 32;

        /// Fixed (standard): the error of an opening refused (`ERROR_ACCESS_DENIED`): a lock
        /// file waiting to be removed, on a volume that keeps its name until then, or a place
        /// that cannot be written.
        const ACCESS_DENIED: i32 = 5;

        /// Fixed (standard): the error of a call that a file system does not carry out
        /// (`ERROR_INVALID_FUNCTION`): a lock that a network share refuses.
        const INVALID_FUNCTION: i32 = 1;

        /// Fixed (standard): the error of a request that a file system does not support
        /// (`ERROR_NOT_SUPPORTED`).
        const NOT_SUPPORTED: i32 = 50;

        /// The system's errors of a lock that the file system does not keep, beside those
        /// the standard library names unsupported.
        pub(in crate::create) const NO_LOCK_ERRORS: &[i32] = &[INVALID_FUNCTION, NOT_SUPPORTED];

        /// The system's errors of an opening of a lock file that a creation which ends is
        /// removing.
        pub(in crate::create) const REMOVAL_REFUSALS: &[i32] = &[SHARING_VIOLATION];

        /// The system's errors of an opening of a lock file that a creation which ends may
        /// be removing, or that the place refuses: the opening is tried again, and the place
        /// cannot be written when every opening is so refused.
        pub(in crate::create) const REMOVAL_DENIALS: &[i32] = &[ACCESS_DENIED];

        /// Whether a lock file cannot be removed while another creation holds it open: on
        /// Windows it cannot, the sharing of its opening refuses it.
        pub(in crate::create) const REMOVAL_WAITS_FOR_HOLDERS: bool = true;

        /// Sets how a lock file is shared when opened: never its removal.
        pub(in crate::create) fn share_lock_file(options: &mut OpenOptions) {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(LOCK_FILE_SHARING);
        }

        /// Whether `lock_path` still names `opened`: always, a lock file cannot be removed
        /// while it is open.
        pub(in crate::create) fn still_named(
            _opened: &File,
            _lock_path: &Path,
        ) -> Result<bool, EngineError> {
            Ok(true)
        }

        /// Lets go of the lock file `lock` at `lock_path`, then removes it: no handle lets it
        /// be removed while open, this one's included. The removal is refused while another
        /// creation holds it open, or another program (an antivirus reads a new file): it is
        /// tried again as `again` says, then the file stays, theirs.
        pub(in crate::create) fn let_go(lock: File, lock_path: &Path, again: Again) {
            drop(lock);
            remove_again(again, &mut || std::fs::remove_file(lock_path));
        }
    }

    /// A lock file on a system with neither Unix files nor Windows ones, which takes no lock
    /// on a file: the lock answers that it is not supported, the copy goes apart, where the
    /// lock fails the same way and the creation with it.
    #[cfg(not(any(unix, windows)))]
    pub(super) mod elsewhere {
        use std::fs::File;
        use std::path::Path;

        use t3dd_base::EngineError;

        /// The system's errors of a lock that the file system does not keep, beside those
        /// the standard library names unsupported: none known.
        pub(in crate::create) const NO_LOCK_ERRORS: &[i32] = &[];

        /// Whether `lock_path` still names `opened`: always, no creation holds a lock here.
        pub(in crate::create) fn still_named(
            _opened: &File,
            _lock_path: &Path,
        ) -> Result<bool, EngineError> {
            Ok(true)
        }
    }

    /// What Unix and the systems with neither Unix files nor Windows ones share: how a lock file
    /// is opened, refused and let go, written once for both.
    #[cfg(not(windows))]
    pub(super) mod not_on_windows {
        use std::fs::{File, OpenOptions};
        use std::path::Path;

        use super::super::Again;

        /// The system's errors of an opening of a lock file that a creation which ends is
        /// removing: none, a removal frees the name at once and an open file never refuses
        /// it (on Unix; none known elsewhere).
        pub(in crate::create) const REMOVAL_REFUSALS: &[i32] = &[];

        /// The system's errors of an opening of a lock file that a creation which ends may
        /// be removing, or that the place refuses: none, a removal frees the name at once (on
        /// Unix; none known elsewhere).
        pub(in crate::create) const REMOVAL_DENIALS: &[i32] = &[];

        /// Whether a lock file cannot be removed while another creation holds it open: on
        /// Unix it can; elsewhere no creation holds one.
        pub(in crate::create) const REMOVAL_WAITS_FOR_HOLDERS: bool = false;

        /// Sets how a lock file is shared when opened: as every file is.
        pub(in crate::create) fn share_lock_file(_options: &mut OpenOptions) {}

        /// Lets go of the lock file `lock` at `lock_path`. It is removed first, so that a
        /// creation that opens it next meets a new file, never the lock that a passing copy of
        /// this one, held by a child process started at that moment, may still keep. Nothing is
        /// tried again: an open file never refuses its removal here.
        pub(in crate::create) fn let_go(lock: File, lock_path: &Path, _again: Again) {
            // A lock file left behind is the worst that happens; the next creation takes it.
            let _ = std::fs::remove_file(lock_path);
            drop(lock);
        }
    }

    #[cfg(not(any(unix, windows)))]
    pub(super) use elsewhere::*;
    #[cfg(not(windows))]
    pub(super) use not_on_windows::*;
    #[cfg(unix)]
    pub(super) use on_unix::*;
    #[cfg(windows)]
    pub(super) use on_windows::*;
}

use lock_system::{
    NO_LOCK_ERRORS, REMOVAL_DENIALS, REMOVAL_REFUSALS, REMOVAL_WAITS_FOR_HOLDERS, let_go,
    share_lock_file, still_named,
};

/// The refusal of a creation of the copy at `path` while another one runs.
fn creation_running(path: &Path) -> EngineError {
    fail(
        codes::CREATION_RUNNING,
        &RUNNING_TEMPLATE,
        vec![("path", self::path(path))],
    )
}

/// The refusal of a creation whose lock file at `lock_path` another program held at every try.
fn lock_file_held(lock_path: &Path) -> EngineError {
    fail(
        codes::LOCK_FILE_HELD,
        &LOCK_HELD_TEMPLATE,
        vec![("path", path(lock_path))],
    )
}

/// Whether `error`, the failure of a lock, says that the file system keeps no lock: the
/// standard library names it unsupported, or the system says so by one of
/// [`NO_LOCK_ERRORS`].
fn keeps_no_lock(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::Unsupported
        || error
            .raw_os_error()
            .is_some_and(|code| NO_LOCK_ERRORS.contains(&code))
}

/// What the answer `answer` of the lock of the lock file at `lock_path` means: whether the
/// lock is taken, or refused because another creation holds it. A file system that keeps no
/// lock (some network shares, a system without locks) sends the copy apart, to the
/// system's temporary directory; where that one keeps none either, the creation fails
/// there. Any other failure stops the creation.
fn lock_answer(answer: Result<(), TryLockError>, lock_path: &Path) -> Result<bool, ClaimError> {
    match answer {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(error)) if keeps_no_lock(&error) => {
            Err(ClaimError::Unwritable(io_failed("lock", lock_path, &error)))
        }
        Err(TryLockError::Error(error)) => {
            Err(ClaimError::Stopped(io_failed("lock", lock_path, &error)))
        }
    }
}

/// Takes the lock of the lock file at `lock_path`, which reserves the copy at `path`: the
/// file locked, which the path still names. Opens it by `open` and locks it by `try_lock`.
/// Refused while another creation holds it. Opened again, as `again` says: at once when the path
/// no longer names the file opened, after a wait when the opening was refused — on Windows alone,
/// while a creation that ends removes the file, or while another program holds it. Out of tries,
/// the refusal says what was met: files that opened, each no longer named, mean creations of that
/// game that keep starting and ending; no file ever opened, another program that holds it, never
/// taken for a creation; every opening denied (an access denied), a place that cannot be written,
/// and the copy goes apart.
fn hold_place(
    path: &Path,
    lock_path: &Path,
    again: Again,
    open: &mut dyn FnMut(&Path) -> Result<Opening, ClaimError>,
    try_lock: &dyn Fn(&File) -> Result<(), TryLockError>,
) -> Result<File, ClaimError> {
    // The last refusal of an opening, whether every opening so far was denied, and whether one
    // gave a file.
    let mut denied = None;
    let mut only_denied = true;
    let mut opened = false;
    let mut refused = false;
    for rank in 0..=again.tries {
        if refused {
            again.wait_before(rank);
        }
        let file = match open(lock_path)? {
            Opening::Open(file) => file,
            // A creation that ended was removing it, or another program holds it: it is opened
            // again.
            Opening::Removing(refusal) => {
                only_denied &= refusal.is_some();
                denied = refusal;
                refused = true;
                continue;
            }
        };
        (only_denied, opened, refused) = (false, true, false);
        let answer = try_lock(&file);
        // Removed when no other creation can hold it: on a system that never keeps a lock,
        // or on Windows, which refuses to remove a file another one holds open. A failure
        // that may pass (`ENOLCK` on a network share) says nothing of the others.
        let removable = REMOVAL_WAITS_FOR_HOLDERS
            || matches!(
                &answer,
                Err(TryLockError::Error(error)) if error.kind() == std::io::ErrorKind::Unsupported
            );
        let taken = match lock_answer(answer, lock_path) {
            Ok(taken) => taken,
            Err(error) => {
                // A file system that keeps no lock: the file is not left behind.
                if removable && matches!(error, ClaimError::Unwritable(_)) {
                    let_go(file, lock_path, again);
                }
                return Err(error);
            }
        };
        if still_named(&file, lock_path).map_err(ClaimError::Stopped)? {
            return if taken {
                Ok(file)
            } else {
                Err(ClaimError::Stopped(creation_running(path)))
            };
        }
        // Removed meanwhile by a creation that ended: the place is in the file now named.
    }
    match denied {
        // Denied at every opening: a place that cannot be written, more likely than a
        // removal that never ends.
        Some(refusal) if only_denied => Err(ClaimError::Unwritable(io_failed(
            "create", lock_path, &refusal,
        ))),
        _ if opened => Err(ClaimError::Stopped(creation_running(path))),
        _ => Err(ClaimError::Stopped(lock_file_held(lock_path))),
    }
}

/// The place of a copy of a new game, held: a file beside the copy, locked while this lives, tells
/// a creation that runs from a copy left by one that stopped short. A creation holds the place
/// beside its game until the files of the game are written, its copy made apart or not: no other
/// creation of that game works meanwhile.
struct Place {
    lock_path: PathBuf,
    /// Held locked; the system lets it go if the process ends.
    lock: Option<File>,
    again: Again,
}

impl Place {
    /// Takes the place of the copy at `path`. Refused while another creation holds it. The lock
    /// file is opened by `open`, again as `again` says.
    fn take(
        path: &Path,
        again: Again,
        open: &mut dyn FnMut(&Path) -> Result<Opening, ClaimError>,
    ) -> Result<Self, ClaimError> {
        let mut lock_name = path.file_name().map(ToOwned::to_owned).unwrap_or_default();
        lock_name.push(STAGING_LOCK_SUFFIX);
        let lock_path = path.with_file_name(lock_name);
        let lock = hold_place(path, &lock_path, again, open, &File::try_lock)?;
        Ok(Self {
            lock_path,
            lock: Some(lock),
            again,
        })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        if let Some(lock) = self.lock.take() {
            let_go(lock, &self.lock_path, self.again);
        }
    }
}

/// The places a creation holds until the files of its game are written, let go when dropped.
struct HeldPlaces {
    /// The one beside the game; none where nothing can be written beside it.
    _beside: Option<Place>,
    /// The one of a copy made apart.
    _apart: Option<Place>,
}

/// A copy of the new game, in a place held, removed with what it holds when dropped.
struct Staging {
    path: PathBuf,
}

impl Staging {
    /// Writes at `path`, its place held, the copy of a game with the manifest `manifest`, with
    /// its main file. A copy left by a creation that stopped short is removed first.
    fn write(path: PathBuf, manifest: &str) -> Result<Self, ClaimError> {
        let staging = Self { path };
        let unwritable =
            |action, at: &Path, error| ClaimError::Unwritable(io_failed(action, at, &error));
        if staging.path.exists() {
            std::fs::remove_dir_all(&staging.path)
                .map_err(|error| unwritable("remove", &staging.path, error))?;
        }
        std::fs::create_dir(&staging.path)
            .map_err(|error| unwritable("create", &staging.path, error))?;
        for (relative, bytes) in [(MANIFEST_FILE, manifest), (MAIN_FILE, MAIN_TEXT)] {
            let at = staging.path.join(relative);
            if let Some(directory) = at.parent() {
                std::fs::create_dir_all(directory)
                    .map_err(|error| unwritable("create", directory, error))?;
            }
            std::fs::write(&at, bytes).map_err(|error| unwritable("write", &at, error))?;
        }
        Ok(staging)
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        // A copy left behind is the worst that happens; the next creation removes it.
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// The refusal to create a game at `root` when its file `file` is there already.
fn name_taken(root: &Path, file: &str) -> EngineError {
    if file == MANIFEST_FILE {
        fail(
            codes::ALREADY_EXISTS,
            &EXISTS_TEMPLATE,
            vec![("path", path(root))],
        )
    } else {
        fail(
            codes::PROJECT_FILE_EXISTS,
            &FILE_EXISTS_TEMPLATE,
            vec![("path", path(&root.join(file)))],
        )
    }
}

/// Refuses to create a game at `root` when anything has the name of a file of a game there, a
/// broken link included, or when that cannot be read. The files of the preparation for git are not
/// among them: they are completed, never replaced.
fn check_free(root: &Path) -> Result<(), EngineError> {
    for file in [MANIFEST_FILE, MAIN_FILE, ENGINE_MODULES_FILE, LOCK_FILE] {
        let at = root.join(file);
        match std::fs::symlink_metadata(&at) {
            Ok(_) => return Err(name_taken(root, file)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(io_failed("read", &at, &error)),
        }
    }
    Ok(())
}

/// What a creation wrote in the game, to take it back if it fails.
#[derive(Default)]
struct Written<'b> {
    /// The files, with what each holds, in the order written.
    files: Vec<(PathBuf, &'b [u8])>,
    /// The folders made, each after the one that holds it.
    folders: Vec<PathBuf>,
}

impl<'b> Written<'b> {
    /// Creates through `writer` the file `file` of the game at `root` with `bytes`, and the folders
    /// it lacks: refused when the name is taken.
    fn create(
        &mut self,
        writer: &mut dyn ProjectWriter,
        root: &Path,
        file: &str,
        bytes: &'b [u8],
    ) -> Result<(), EngineError> {
        let at = root.join(file);
        if let Some(folder) = at.parent() {
            self.make_folder(folder)
                .map_err(|error| io_failed("create", folder, &error))?;
        }
        if !writer.create_file(&at, bytes)? {
            return Err(name_taken(root, file));
        }
        self.files.push((at, bytes));
        Ok(())
    }

    /// Makes the folder `at` and those above it that are missing, noting each made.
    fn make_folder(&mut self, at: &Path) -> std::io::Result<()> {
        if at.is_dir() {
            return Ok(());
        }
        if let Some(above) = at.parent() {
            self.make_folder(above)?;
        }
        match std::fs::create_dir(at) {
            Ok(()) => self.folders.push(at.to_path_buf()),
            // Made meanwhile by another program: that program's.
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && at.is_dir() => {}
            Err(error) => return Err(error),
        }
        Ok(())
    }

    /// Takes back what was written, the creation stopped by `error`: each file that still holds
    /// what it was given, then each folder made that is empty. The error, which names the files
    /// left when there are some.
    fn take_back(self, error: EngineError) -> EngineError {
        let mut left = Vec::new();
        for (at, bytes) in self.files.iter().rev() {
            let removed = match std::fs::read(at) {
                Ok(held) => held == *bytes && std::fs::remove_file(at).is_ok(),
                Err(error) => error.kind() == std::io::ErrorKind::NotFound,
            };
            if !removed {
                left.push(at.display().to_string());
            }
        }
        for folder in self.folders.iter().rev() {
            // Refused when another program wrote there: the folder stays, with what it holds.
            let _ = std::fs::remove_dir(folder);
        }
        if left.is_empty() {
            return error;
        }
        fail(
            codes::IO_FAILED,
            &LEFT_TEMPLATE,
            vec![("reason", text(error.to_string())), ("left", texts(&left))],
        )
    }
}

/// The nearest directory of `path`, itself included, that exists: where Cargo and the
/// compiler run for a game that does not exist yet.
fn nearest_existing(path: &Path) -> PathBuf {
    path.ancestors()
        .find(|at| at.is_dir())
        .map_or_else(|| path.to_path_buf(), Path::to_path_buf)
}

/// The manifest of the nearest workspace above `root`, if any.
fn workspace_around(root: &Path) -> Option<PathBuf> {
    root.ancestors().skip(1).find_map(|at| {
        let manifest = at.join(MANIFEST_FILE);
        let text = read_optional_text(&manifest).ok()??;
        let document: DocumentMut = text.parse().ok()?;
        document.contains_key("workspace").then_some(manifest)
    })
}

/// The list generated from a copy of the new game; the lock file Cargo wrote there when the
/// game is a workspace of its own; whether the copy was made apart.
struct StagedList {
    list: GeneratedList,
    lock: Option<Vec<u8>>,
    apart: bool,
}

impl NewProject<'_> {
    /// The manifest of the new game `project` named `name`, taking `plan`, its paths to the
    /// engine written by `path_of`; the modules taken.
    fn manifest(
        &self,
        project: &Project<'_>,
        name: &str,
        plan: &std::collections::BTreeMap<String, OnlyIn>,
        path_of: &dyn Fn(&str) -> String,
    ) -> Result<(GameManifest, Vec<TakenModule>), EngineError> {
        let mut manifest =
            GameManifest::new_game(project.manifest_path(), name, self.catalog.edition());
        // The catalogue holds every crate a game names: it refuses to be read without one.
        for engine_crate in self.catalog.engine_crates() {
            manifest.add_dependency(
                &engine_crate.name,
                &path_of(&engine_crate.path),
                OnlyIn::All,
            )?;
        }
        let taken = project.take_planned_with(&mut manifest, plan, path_of)?;
        manifest.turn_on_descriptions(self.catalog)?;
        Ok((manifest, taken))
    }

    /// The list of the new game `project` named `name`, from a copy beside it, or apart
    /// when it cannot be made there, with the manifest `apart_manifest` makes; the lock file
    /// of each copy opened by `open`. With it, the places held: the one beside the game as soon as
    /// it was taken, and the one apart.
    fn staged_list(
        &self,
        project: &Project<'_>,
        name: &str,
        beside_manifest: &str,
        apart_manifest: &dyn Fn() -> Result<String, EngineError>,
        open: &mut dyn FnMut(&Path) -> Result<Opening, ClaimError>,
    ) -> Result<(StagedList, HeldPlaces), EngineError> {
        let root = &project.root;
        let run_from = nearest_existing(root);
        let list_of = |staging: &Staging| {
            Project {
                root: staging.path.clone(),
                run_from: Some(run_from.clone()),
                ..project.clone()
            }
            .generated_list()
        };
        let beside = root.with_file_name(format!(".{name}{STAGING_SUFFIX}"));
        let again = Again::of(project.create_settings());
        // A creation that ended while this one took the place wrote the game: looked at again, the
        // place held.
        let mut take = |path: &Path| {
            let place = Place::take(path, again, &mut *open)?;
            check_free(root).map_err(ClaimError::Stopped)?;
            Ok(place)
        };
        let beside_place = match take(&beside) {
            Ok(place) => Some(place),
            // Beside the game cannot be written: the copy goes apart.
            Err(ClaimError::Unwritable(_)) => None,
            Err(ClaimError::Stopped(error)) => return Err(error),
        };
        let written = beside_place
            .as_ref()
            .map(|_held| Staging::write(beside, beside_manifest));
        match written {
            Some(Ok(staging)) => {
                let manifest = staging.path.join(MANIFEST_FILE);
                // Cargo refuses a package that a workspace around it does not list.
                if let Ok(workspace) = self.tools.workspace_manifest(&manifest) {
                    let own = workspace.canonicalize().ok() == manifest.canonicalize().ok();
                    let list = list_of(&staging)?;
                    let lock = if own {
                        read_optional_bytes(&staging.path.join(LOCK_FILE))?
                    } else {
                        None
                    };
                    let staged = StagedList {
                        list,
                        lock,
                        apart: false,
                    };
                    return Ok((
                        staged,
                        HeldPlaces {
                            _beside: beside_place,
                            _apart: None,
                        },
                    ));
                }
            }
            // Beside the game cannot be written: the copy goes apart, the place beside still held.
            None | Some(Err(ClaimError::Unwritable(_))) => {}
            Some(Err(ClaimError::Stopped(error))) => return Err(error),
        }
        let hash = ContentHash::of(root.as_os_str().as_encoded_bytes());
        let mut apart_name = format!("{APART_STAGING_PREFIX}{name}-");
        for byte in &hash.0[..APART_NAME_HASH_BYTES] {
            apart_name.push_str(&format!("{byte:02x}"));
        }
        let apart = std::env::temp_dir().join(apart_name);
        let apart_place = take(&apart).map_err(ClaimError::into_error)?;
        let staging = Staging::write(apart, &apart_manifest()?).map_err(ClaimError::into_error)?;
        let list = list_of(&staging)?;
        // Apart, the copy is a workspace of its own, which the game may not be: its lock
        // file is not the game's.
        let staged = StagedList {
            list,
            lock: None,
            apart: true,
        };
        Ok((
            staged,
            HeldPlaces {
                _beside: beside_place,
                _apart: Some(apart_place),
            },
        ))
    }

    /// `project.create`: computes the manifest, the main file and the list of the game,
    /// then writes them through `writer`, and prepares the project for git as `settings`
    /// and the request say, through `provider`. Once the files of the game are written, a
    /// failure of the preparation for git is a warning: the project is made.
    pub fn create(
        &self,
        settings: &VcsSettings,
        provider: &dyn VersionProvider,
        writer: &mut dyn ProjectWriter,
    ) -> Result<CreateReport, EngineError> {
        self.create_opening(settings, provider, writer, &mut open_lock_file)
    }

    /// [`NewProject::create`], the lock file of each copy opened by `open`.
    fn create_opening(
        &self,
        settings: &VcsSettings,
        provider: &dyn VersionProvider,
        writer: &mut dyn ProjectWriter,
        open: &mut dyn FnMut(&Path) -> Result<Opening, ClaimError>,
    ) -> Result<CreateReport, EngineError> {
        check_vcs_settings(settings)?;
        let root = absolute(&self.path)?;
        let manifest_path = root.join(MANIFEST_FILE);
        check_free(&root)?;
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !is_package_name(&name) {
            return Err(fail(
                codes::NAME_INVALID,
                &NAME_TEMPLATE,
                vec![("name", text(format!("\"{name}\"")))],
            ));
        }

        let wanted: Vec<(String, OnlyIn)> = match &self.modules {
            Some(names) => names
                .iter()
                .map(|name| {
                    self.catalog
                        .known(name)
                        .map(|module| (module.name.clone(), module.default_only_in))
                })
                .collect::<Result<_, _>>()?,
            None => self
                .catalog
                .modules()
                .iter()
                .filter(|module| in_new_project(module, self.host, &self.platform))
                .map(|module| (module.name.clone(), module.default_only_in))
                .collect(),
        };
        let plan = plan_marks(&wanted, &[], self.catalog)?;

        let mut project = Project::new(
            root.clone(),
            self.engine_root.clone(),
            self.catalog,
            self.tools,
            &self.target,
            self.settings,
        )?;
        project.allocator = self.allocator;
        let (manifest, taken) = self.manifest(&project, &name, &plan, &|crate_path| {
            project.dependency_path(crate_path)
        })?;
        let modules = taken
            .into_iter()
            .map(|module| (module.name, module.only_in))
            .collect();
        let manifest_text = manifest.to_text();
        // The manifest with the whole paths of the engine, made only for a copy apart.
        let apart_text = || -> Result<String, EngineError> {
            let (apart, _) = self.manifest(&project, &name, &plan, &|crate_path| {
                project.whole_dependency_path(crate_path)
            })?;
            Ok(format!("{}{OWN_WORKSPACE}", apart.to_text()))
        };
        let (staged, held) =
            self.staged_list(&project, &name, &manifest_text, &apart_text, open)?;
        // Looked at again just before writing: the list took the time of Cargo, and a place held
        // keeps out neither a program that writes without it, nor a creation that went apart
        // because the folder of the game did not exist yet. One that appears after this look is
        // met by the creation of each file, which never writes over another.
        check_free(&root)?;

        let list_path = project.engine_modules_path();
        let mut written = Written::default();
        for (file, bytes) in [
            (MANIFEST_FILE, manifest_text.as_bytes()),
            (MAIN_FILE, MAIN_TEXT.as_bytes()),
            (ENGINE_MODULES_FILE, staged.list.text.as_bytes()),
        ] {
            if let Err(error) = written.create(writer, &root, file, bytes) {
                return Err(written.take_back(error));
            }
        }
        let mut files: Vec<PathBuf> = written.files.into_iter().map(|(at, _)| at).collect();

        // The files of the game are written: another creation finds them, and from here, a failure
        // is a warning.
        drop(held);
        let mut warnings = Vec::new();
        if let Some(lock) = &staged.lock {
            let at = root.join(LOCK_FILE);
            match writer.create_file(&at, lock) {
                Ok(true) => files.push(at),
                // Written meanwhile by Cargo, which an editor may run on the game.
                Ok(false) => warnings.push(name_taken(&root, LOCK_FILE)),
                Err(error) => warnings.push(error),
            }
        }
        let mut list = GenerateReport {
            path: list_path,
            written: true,
            manifest_written: false,
            list: staged.list,
        };
        // Made apart, the list is made again on the game itself, in its workspace, with
        // its patches and its lock file.
        if staged.apart {
            match project.generate(writer) {
                Ok(again) => list.list = again.list,
                Err(error) => warnings.push(match workspace_around(&root) {
                    Some(workspace) => fail(
                        codes::LIST_NOT_REGENERATED,
                        &NOT_LISTED_TEMPLATE,
                        vec![
                            ("reason", text(error.to_string())),
                            ("workspace", path(&workspace)),
                        ],
                    ),
                    None => fail(
                        codes::LIST_NOT_REGENERATED,
                        &NOT_REGENERATED_TEMPLATE,
                        vec![("reason", text(error.to_string()))],
                    ),
                }),
            }
        }
        let mut vcs = None;
        if self.vcs.unwrap_or(settings.prepare) {
            let mut written = Vec::new();
            let prepared = write_vcs_files(&root, settings, false, writer, &mut written)
                .and_then(|()| provider.prepare(&root, &vcs_plan(settings), false));
            files.extend(written.iter().cloned());
            match prepared {
                Ok(repository) => {
                    vcs = Some(VcsGenerateReport {
                        dry_run: false,
                        files: written,
                        repository,
                    });
                }
                Err(error) if error.code == codes::VCS_PROGRAM_MISSING => warnings.push(fail(
                    codes::VCS_PROGRAM_MISSING,
                    &VCS_MISSING_TEMPLATE,
                    vec![("reason", text(error.to_string()))],
                )),
                Err(error) => warnings.push(fail(
                    codes::VCS_UNAVAILABLE,
                    &VCS_UNAVAILABLE_TEMPLATE,
                    vec![("reason", text(error.to_string()))],
                )),
            }
        }
        Ok(CreateReport {
            manifest: manifest_path,
            modules,
            list,
            vcs,
            files,
            warnings,
        })
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::{Outcome, TestFolder};

    use super::*;
    use crate::test_support::NotingWriter;

    #[test]
    fn the_main_file_names_the_feature_of_development() {
        let named = format!("feature = \"{}\"", crate::only_in::DEVELOPMENT_FEATURE);
        assert_eq!(MAIN_TEXT.matches(&named).count(), 2, "{MAIN_TEXT}");
    }

    /// The tries of the default of `project.create.lock_reopen_tries`.
    const TRIES: u32 = crate::settings::CreateSettings::LOCK_REOPEN_TRIES_DEFAULT;

    /// Those tries, without a wait.
    const AGAIN: Again = Again {
        tries: TRIES,
        wait: Duration::ZERO,
    };

    /// A new, empty directory of the system's temporary directory named after `label`,
    /// removed with what it holds when dropped; the copy of a game there and its lock file.
    fn place(label: &str) -> (TestFolder, PathBuf, PathBuf) {
        let directory = TestFolder::new(&format!("t3dd-project-place-{label}"));
        let copy = directory.path().join(".game.t3dd-creating");
        let lock = directory.path().join(".game.t3dd-creating.lock");
        (directory, copy, lock)
    }

    /// Opens the lock file at `lock`, as a creation does: none while it is being removed.
    fn open(lock: &Path) -> Result<Option<File>, EngineError> {
        match open_lock_file(lock).map_err(ClaimError::into_error)? {
            Opening::Open(file) => Ok(Some(file)),
            Opening::Removing(_) => Ok(None),
        }
    }

    /// Takes the place of the copy `copy`, as a creation does, starting from `first`, a lock
    /// file opened before.
    fn hold(first: Option<File>, copy: &Path, lock: &Path) -> Result<File, EngineError> {
        let mut first = first.map(Opening::Open);
        let mut open = |at: &Path| match first.take() {
            Some(opened) => Ok(opened),
            None => open_lock_file(at),
        };
        hold_place(copy, lock, AGAIN, &mut open, &File::try_lock).map_err(ClaimError::into_error)
    }

    /// The refusal of an opening that an access denied gives on Windows.
    fn denied() -> std::io::Error {
        std::io::Error::from(std::io::ErrorKind::PermissionDenied)
    }

    /// The device and the file number of `file`.
    #[cfg(unix)]
    fn identity(file: &File) -> std::io::Result<(u64, u64)> {
        use std::os::unix::fs::MetadataExt;
        let metadata = file.metadata()?;
        Ok((metadata.dev(), metadata.ino()))
    }

    #[cfg(unix)]
    #[test]
    fn a_lock_taken_on_a_file_removed_meanwhile_is_taken_again_on_the_one_named() -> Outcome {
        let (_place, copy, lock) = place("removed");
        let first = hold(open(&lock)?, &copy, &lock)?;
        // A second creation opens the lock file; the first ends before it takes the lock.
        let opened = open(&lock)?;
        let_go(first, &lock, AGAIN);
        let second = hold(opened, &copy, &lock)?;
        assert!(lock.exists(), "the lock held is no longer at its path");
        let named = std::fs::File::open(&lock)?;
        assert_eq!(identity(&second)?, identity(&named)?);
        // A third cannot hold the same place.
        let third = hold(open(&lock)?, &copy, &lock)
            .err()
            .ok_or("the second creation holds the place")?;
        assert_eq!(third.code, codes::CREATION_RUNNING);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_refusal_by_a_passing_copy_of_a_removed_file_is_not_one() -> Outcome {
        let (_place, copy, lock) = place("passing");
        let first = hold(open(&lock)?, &copy, &lock)?;
        // A child process started at that moment holds a copy of the first creation's lock
        // file, and of its lock, until it starts its own program.
        let passing = first.try_clone()?;
        // A second creation opens the lock file; the first ends before it takes the lock.
        let opened = open(&lock)?;
        let_go(first, &lock, AGAIN);
        let second = hold(opened, &copy, &lock)?;
        let named = std::fs::File::open(&lock)?;
        assert_eq!(identity(&second)?, identity(&named)?);
        drop(passing);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn every_opening_again_is_followed_by_a_try() -> Outcome {
        let (_place, copy, lock) = place("tries");
        // Each opening but the last meets a lock file that a creation which ends removes
        // before the lock is taken.
        let mut openings = 0;
        let mut open = |at: &Path| -> Result<Opening, ClaimError> {
            openings += 1;
            let opened = open_lock_file(at)?;
            if openings <= TRIES {
                let _ = std::fs::remove_file(at);
            }
            Ok(opened)
        };
        let tries = std::cell::Cell::new(0);
        let try_lock = |file: &File| {
            tries.set(tries.get() + 1);
            file.try_lock()
        };
        let held = hold_place(&copy, &lock, AGAIN, &mut open, &try_lock)
            .map_err(ClaimError::into_error)?;
        assert_eq!(openings, TRIES + 1);
        assert_eq!(tries.get(), TRIES + 1);
        let named = std::fs::File::open(&lock)?;
        assert_eq!(identity(&held)?, identity(&named)?);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn the_openings_follow_the_tries_of_the_setting() -> Outcome {
        let (_place, copy, lock) = place("setting");
        for reopen_tries in [1, 3, TRIES] {
            let again = Again {
                tries: reopen_tries,
                ..AGAIN
            };
            // Every opening meets a lock file that a creation which ends removes.
            let mut openings = 0;
            let mut open = |at: &Path| -> Result<Opening, ClaimError> {
                openings += 1;
                let opened = open_lock_file(at)?;
                let _ = std::fs::remove_file(at);
                Ok(opened)
            };
            let refused = hold_place(&copy, &lock, again, &mut open, &File::try_lock)
                .err()
                .map(ClaimError::into_error);
            assert_eq!(
                refused.map(|error| error.code),
                Some(codes::CREATION_RUNNING)
            );
            assert_eq!(openings, reopen_tries + 1);
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn the_tries_of_the_setting_are_those_of_the_creation() -> Outcome {
        let catalog = crate::catalog::tests::sample();
        let tools = RustTools::default();
        let vcs = VcsSettings::default();
        let git = crate::vcs::GitProgram::new(&vcs);
        let (place, _copy, _lock) = place("created");
        for lock_reopen_tries in [2, TRIES, 5] {
            let settings = ProjectSettings {
                create: crate::settings::CreateSettings {
                    lock_reopen_tries,
                    ..crate::settings::CreateSettings::default()
                },
                ..ProjectSettings::default()
            };
            let game = NewProject {
                path: place.path().join("game"),
                host: HostKind::Game,
                platform: String::from("macos"),
                modules: Some(vec![String::from("scene")]),
                vcs: Some(false),
                engine_root: PathBuf::from("engine"),
                catalog: &catalog,
                tools: &tools,
                target: String::from("aarch64-apple-darwin"),
                allocator: AllocatorChoice::Auto,
                settings: &settings,
            };
            // Every opening of the lock file of the copy meets one that a creation which
            // ends removes: the creation stops after the tries of its setting.
            let mut openings = 0;
            let mut open = |at: &Path| -> Result<Opening, ClaimError> {
                openings += 1;
                let opened = open_lock_file(at)?;
                let _ = std::fs::remove_file(at);
                Ok(opened)
            };
            let mut writer = NotingWriter::default();
            let refused = game
                .create_opening(&vcs, &git, &mut writer, &mut open)
                .err();
            assert_eq!(
                refused.map(|error| error.code),
                Some(codes::CREATION_RUNNING)
            );
            assert_eq!(openings, lock_reopen_tries + 1);
            assert!(writer.0.is_empty(), "{:?}", writer.0);
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_lock_file_moved_at_every_opening_stops_the_creation() -> Outcome {
        let (_place, copy, lock) = place("moved");
        // Every opening, the last included, meets a lock file that a creation which ends
        // removes before the lock is taken.
        let mut openings = 0;
        let mut open = |at: &Path| -> Result<Opening, ClaimError> {
            openings += 1;
            let opened = open_lock_file(at)?;
            let _ = std::fs::remove_file(at);
            Ok(opened)
        };
        let tries = std::cell::Cell::new(0);
        let try_lock = |file: &File| {
            tries.set(tries.get() + 1);
            file.try_lock()
        };
        let refused = hold_place(&copy, &lock, AGAIN, &mut open, &try_lock)
            .err()
            .ok_or("creations of the game keep ending")?;
        assert_eq!(openings, TRIES + 1);
        assert_eq!(tries.get(), TRIES + 1);
        match refused {
            ClaimError::Stopped(error) => assert_eq!(error.code, codes::CREATION_RUNNING),
            ClaimError::Unwritable(error) => return Err(Box::new(error)),
        }
        Ok(())
    }

    #[test]
    fn a_lock_file_always_being_removed_stops_the_creation_beside_the_game() -> Outcome {
        let (_place, copy, lock) = place("removing");
        // Each opening meets a lock file a creation which ends is removing.
        let mut openings = 0;
        let mut open = |_: &Path| -> Result<Opening, ClaimError> {
            openings += 1;
            Ok(Opening::Removing(None))
        };
        let refused = hold_place(&copy, &lock, AGAIN, &mut open, &File::try_lock)
            .err()
            .ok_or("the lock file is never opened")?;
        assert_eq!(openings, TRIES + 1);
        // Never taken for a place that cannot be written, which would send the copy apart, nor
        // for a creation that runs: no file ever opened says one does.
        match refused {
            ClaimError::Stopped(error) => assert_eq!(error.code, codes::LOCK_FILE_HELD),
            ClaimError::Unwritable(error) => return Err(Box::new(error)),
        }
        Ok(())
    }

    #[test]
    fn an_opening_denied_once_is_tried_again() -> Outcome {
        let (_place, copy, lock) = place("denied-once");
        // The first opening meets a lock file waiting to be removed, on a volume that keeps
        // its name until then.
        let mut openings = 0;
        let mut open = |at: &Path| -> Result<Opening, ClaimError> {
            openings += 1;
            if openings == 1 {
                Ok(Opening::Removing(Some(denied())))
            } else {
                open_lock_file(at)
            }
        };
        let _held = hold_place(&copy, &lock, AGAIN, &mut open, &File::try_lock)
            .map_err(ClaimError::into_error)?;
        assert_eq!(openings, 2);
        Ok(())
    }

    #[test]
    fn a_place_denied_at_every_opening_cannot_be_written() -> Outcome {
        let (_place, copy, lock) = place("denied");
        let mut openings = 0;
        let mut open = |_: &Path| -> Result<Opening, ClaimError> {
            openings += 1;
            Ok(Opening::Removing(Some(denied())))
        };
        let refused = hold_place(&copy, &lock, AGAIN, &mut open, &File::try_lock)
            .err()
            .ok_or("the lock file is never opened")?;
        assert_eq!(openings, TRIES + 1);
        // A place truly denied sends the copy apart, never says that a creation runs.
        assert!(matches!(refused, ClaimError::Unwritable(_)));
        Ok(())
    }

    /// Openings denied and openings refused by another program, mixed: no file ever opened, and the
    /// place is neither said held by a creation, nor taken for one that cannot be written.
    #[test]
    fn mixed_refusals_never_say_that_a_creation_runs() -> Outcome {
        let (_place, copy, lock) = place("mixed");
        let mut openings = 0;
        let mut open = |_: &Path| -> Result<Opening, ClaimError> {
            openings += 1;
            Ok(Opening::Removing((openings % 2 == 0).then(denied)))
        };
        let refused = hold_place(&copy, &lock, AGAIN, &mut open, &File::try_lock)
            .err()
            .ok_or("the lock file is never opened")?;
        match refused {
            ClaimError::Stopped(error) => {
                assert_eq!(error.code, codes::LOCK_FILE_HELD);
                assert!(
                    error.to_string().contains(&lock.display().to_string()),
                    "{error}"
                );
            }
            ClaimError::Unwritable(error) => return Err(Box::new(error)),
        }
        Ok(())
    }

    /// A lock file refused is opened again after a wait, longer at each try; one whose path names
    /// another file is opened again at once.
    #[test]
    fn a_lock_file_refused_is_waited_for_longer_at_each_try() -> Outcome {
        let (_place, copy, lock) = place("waits");
        let again = Again {
            tries: 4,
            wait: Duration::from_millis(2),
        };
        // Four openings refused, then the file: waits of 2, 4, 6 and 8 milliseconds.
        let mut openings = 0;
        let mut open = |at: &Path| -> Result<Opening, ClaimError> {
            openings += 1;
            if openings <= 4 {
                Ok(Opening::Removing(None))
            } else {
                open_lock_file(at)
            }
        };
        let began = std::time::Instant::now();
        let _held = hold_place(&copy, &lock, again, &mut open, &File::try_lock)
            .map_err(ClaimError::into_error)?;
        assert!(
            began.elapsed() >= Duration::from_millis(20),
            "{:?}",
            began.elapsed()
        );
        Ok(())
    }

    /// The removal of a lock file that another program holds is tried again; a file already gone,
    /// or removed, is not.
    #[test]
    fn a_removal_refused_is_tried_again() {
        let refusals = |refused: u32, kind| {
            let mut removals = 0;
            remove_again(AGAIN, &mut || {
                removals += 1;
                if removals <= refused {
                    Err(std::io::Error::from(kind))
                } else {
                    Ok(())
                }
            });
            removals
        };
        let held = std::io::ErrorKind::PermissionDenied;
        assert_eq!(refusals(0, held), 1);
        assert_eq!(refusals(3, held), 4);
        assert_eq!(refusals(u32::MAX, held), TRIES + 1);
        assert_eq!(refusals(u32::MAX, std::io::ErrorKind::NotFound), 1);
    }

    /// The creation of the game `game` by the tests, from the catalogue and the tools of the
    /// tests, the lock file of each copy opened by `open`.
    fn created_opening(
        game: &Path,
        writer: &mut NotingWriter,
        open: &mut dyn FnMut(&Path) -> Result<Opening, ClaimError>,
    ) -> Result<CreateReport, EngineError> {
        let catalog = crate::catalog::tests::sample();
        let tools = RustTools::default();
        let vcs = VcsSettings::default();
        let git = crate::vcs::GitProgram::new(&vcs);
        NewProject {
            path: game.to_path_buf(),
            host: HostKind::Game,
            platform: String::from("macos"),
            modules: Some(vec![String::from("scene")]),
            vcs: Some(false),
            engine_root: PathBuf::from("engine"),
            catalog: &catalog,
            tools: &tools,
            target: String::from("aarch64-apple-darwin"),
            allocator: AllocatorChoice::Auto,
            settings: &ProjectSettings::default(),
        }
        .create_opening(&vcs, &git, writer, open)
    }

    /// A creation whose copy goes apart keeps the place beside its game: another creation of that
    /// game is refused meanwhile.
    #[test]
    fn a_copy_made_apart_keeps_the_place_beside_the_game() {
        let (place, copy, lock) = place("kept");
        // What is at the place of the copy is no folder: the copy beside cannot be made.
        assert!(std::fs::write(&copy, "").is_ok());
        let mut other = None;
        let mut openings = 0;
        let mut open = |at: &Path| -> Result<Opening, ClaimError> {
            openings += 1;
            if openings == 1 {
                return open_lock_file(at);
            }
            // The creation goes apart: another one tries the place beside the game.
            other = hold_place(&copy, &lock, AGAIN, &mut open_lock_file, &File::try_lock)
                .err()
                .map(|refused| refused.into_error().code);
            Err(ClaimError::Stopped(creation_running(at)))
        };
        let mut writer = NotingWriter::default();
        let ended = created_opening(&place.path().join("game"), &mut writer, &mut open);
        assert!(ended.is_err());
        assert_eq!(openings, 2, "the copy goes apart");
        assert_eq!(other, Some(codes::CREATION_RUNNING));
        assert!(!lock.exists(), "the place is let go at the end");
    }

    /// A creation that ended between the first look at the game and the place taken wrote it: the
    /// next one is refused, and writes nothing over it.
    #[test]
    fn a_game_written_before_the_place_is_taken_is_never_written_over() {
        let (place, _copy, _lock) = place("written");
        let game = place.path().join("game");
        let mut open = |at: &Path| -> Result<Opening, ClaimError> {
            assert!(std::fs::create_dir_all(&game).is_ok());
            assert!(std::fs::write(game.join(MANIFEST_FILE), "").is_ok());
            open_lock_file(at)
        };
        let mut writer = NotingWriter::default();
        let refused = created_opening(&game, &mut writer, &mut open).err();
        assert_eq!(refused.map(|error| error.code), Some(codes::ALREADY_EXISTS));
        assert!(writer.0.is_empty(), "{:?}", writer.0);
    }

    #[test]
    fn a_lock_file_on_a_system_that_keeps_no_lock_is_not_left_behind() -> Outcome {
        let (_place, copy, lock) = place("no-lock");
        let refuse = |_: &File| -> Result<(), TryLockError> {
            Err(TryLockError::Error(std::io::Error::from(
                std::io::ErrorKind::Unsupported,
            )))
        };
        let refused = hold_place(&copy, &lock, AGAIN, &mut open_lock_file, &refuse)
            .err()
            .ok_or("the system keeps no lock")?;
        assert!(matches!(refused, ClaimError::Unwritable(_)));
        assert!(!lock.exists(), "the lock file is left behind");
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_lock_file_that_another_creation_may_hold_is_left_on_a_passing_failure() -> Outcome {
        // A failure that may pass (no lock available for a while, on a network share) says
        // nothing of the file: another creation may hold it.
        for &code in NO_LOCK_ERRORS {
            let (_place, copy, lock) = place(&format!("passing-failure-{code}"));
            let refuse = |_: &File| -> Result<(), TryLockError> {
                Err(TryLockError::Error(std::io::Error::from_raw_os_error(code)))
            };
            let refused = hold_place(&copy, &lock, AGAIN, &mut open_lock_file, &refuse)
                .err()
                .ok_or("no lock available")?;
            assert!(matches!(refused, ClaimError::Unwritable(_)));
            assert!(
                lock.exists(),
                "the lock file of another creation is removed"
            );
        }
        Ok(())
    }

    /// Opens the lock file at `lock` as the system's removal of a file does: with the right
    /// to remove it, sharing everything.
    #[cfg(windows)]
    fn open_as_removal(lock: &Path) -> std::io::Result<File> {
        use std::os::windows::fs::OpenOptionsExt;

        /// The right to remove a file (`DELETE`).
        const REMOVAL_RIGHT: u32 = 0x0001_0000;
        /// The bit of a sharing mode that lets other handles remove (`FILE_SHARE_DELETE`).
        const SHARE_REMOVAL: u32 = 0x4;
        File::options()
            .access_mode(REMOVAL_RIGHT)
            .share_mode(lock_system::SHARE_READING | lock_system::SHARE_WRITING | SHARE_REMOVAL)
            .open(lock)
    }

    #[cfg(windows)]
    #[test]
    fn a_lock_file_held_open_stays_and_is_taken_by_the_one_that_holds_it() -> Outcome {
        let (_place, copy, lock) = place("held-open");
        let first = hold(open(&lock)?, &copy, &lock)?;
        // A second creation opens the lock file; the first ends: its removal is refused.
        let opened = open(&lock)?;
        let_go(first, &lock, AGAIN);
        assert!(lock.exists(), "a lock file held open is never removed");
        let _second = hold(opened, &copy, &lock)?;
        // A third cannot hold the same place.
        let third = hold(open(&lock)?, &copy, &lock)
            .err()
            .ok_or("the second creation holds the place")?;
        assert_eq!(third.code, codes::CREATION_RUNNING);
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn a_lock_file_being_removed_is_opened_again_never_taken_for_unwritable() -> Outcome {
        let (_place, copy, lock) = place("being-removed");
        drop(open(&lock)?);
        // A creation that ends is removing the lock file: an opening is refused.
        let removal = open_as_removal(&lock)?;
        assert!(
            open(&lock)?.is_none(),
            "the opening is refused while removed"
        );
        let refused = Place::take(&copy, AGAIN, &mut open_lock_file)
            .err()
            .ok_or("the lock file is being removed")?;
        match refused {
            ClaimError::Stopped(error) => assert_eq!(error.code, codes::LOCK_FILE_HELD),
            ClaimError::Unwritable(error) => return Err(Box::new(error)),
        }
        drop(removal);
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn a_lock_file_always_denied_on_windows_sends_the_copy_apart() -> Outcome {
        let (_place, copy, lock) = place("read-only");
        drop(open(&lock)?);
        // A lock file that may not be written: every opening is denied.
        let before = std::fs::metadata(&lock)?.permissions();
        let mut read_only = before.clone();
        read_only.set_readonly(true);
        std::fs::set_permissions(&lock, read_only)?;
        let refused = Place::take(&copy, AGAIN, &mut open_lock_file)
            .err()
            .ok_or("the lock file may not be written");
        std::fs::set_permissions(&lock, before)?;
        assert!(matches!(refused?, ClaimError::Unwritable(_)));
        Ok(())
    }

    #[test]
    fn a_system_that_takes_no_lock_sends_the_copy_apart() {
        let lock = Path::new("game.t3dd-creating.lock");
        let unsupported = std::io::Error::from(std::io::ErrorKind::Unsupported);
        assert!(matches!(
            lock_answer(Err(TryLockError::Error(unsupported)), lock),
            Err(ClaimError::Unwritable(_))
        ));
        // The system's own errors of a file system that keeps no lock.
        for &code in NO_LOCK_ERRORS {
            let no_lock = std::io::Error::from_raw_os_error(code);
            assert!(
                matches!(
                    lock_answer(Err(TryLockError::Error(no_lock)), lock),
                    Err(ClaimError::Unwritable(_))
                ),
                "{code}"
            );
        }
        // Any other failure of the lock stops the creation.
        let failed = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(matches!(
            lock_answer(Err(TryLockError::Error(failed)), lock),
            Err(ClaimError::Stopped(_))
        ));
        assert!(matches!(
            lock_answer(Err(TryLockError::WouldBlock), lock),
            Ok(false)
        ));
        assert!(matches!(lock_answer(Ok(()), lock), Ok(true)));
    }

    #[test]
    fn package_names_follow_cargo() {
        for good in ["rally", "space-game", "game_2", "_tools"] {
            assert!(is_package_name(good), "{good}");
        }
        for bad in ["", "2fast", "my game", "jeu-é", "a/b"] {
            assert!(!is_package_name(bad), "{bad}");
        }
    }
}

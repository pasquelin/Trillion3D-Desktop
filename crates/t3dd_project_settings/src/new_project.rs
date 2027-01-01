//! The folder of a new project: its name checked, what it holds, and its creation, whole or not at
//! all (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-core-surface-de-commande.md
//! §9, `project.create`). Written once here for the two that make one: the tool `t3dd` and the
//! editor.
//!
//! Everything is written in a folder of its own beside the project, which then takes the name of the
//! project: a creation cut short leaves no half of a project, and what it left is removed by the next
//! one in the same place. Nothing is ever written in a folder that holds something. It reads and writes the disk: never on the thread of an image.

use std::ffi::OsStr;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use t3dd_base::{EngineError, ErrorCode, SessionSeed, StableId};
use t3dd_settings::PROJECT_FILE;
use t3dd_settings::file::FORMAT;

use crate::codes;
use crate::vcs::VcsSettings;
use crate::vcs_files::{completed, wanted_lines};

/// Fixed (format): the folders of a project, one a kind of document, as the editor names and tints
/// them.
pub const FOLDERS: &[&str] = &[
    "Animations",
    "Audio",
    "Avatars",
    "Controls",
    "Data",
    "Effects",
    "GUI",
    "HLOD",
    "Images",
    "Materials",
    "Models",
    SCENES_FOLDER,
    "Scripts",
    "Sequences",
    "Skyboxes",
];

/// Fixed (format): the folder of the scenes.
const SCENES_FOLDER: &str = "Scenes";

/// Fixed (format): the first scene of a project, from its folder: the one it opens with, until a
/// project says another.
pub const FIRST_SCENE: &str = "Scenes/Main.scene.toml";

/// Fixed (format): the format of a scene, in its first key.
const SCENE_FORMAT: &str = "t3dd.scene.v1";

/// Fixed (format): the empty file that keeps an empty folder in a repository.
const KEPT_FILE: &str = ".keep";

/// Fixed (format): what starts the name of the folder a project is written in before it takes its
/// name; a number drawn ends it, in [`FRESH_DIGITS`] digits.
const FRESH_PREFIX: &str = ".t3dd-new-project-";

/// Fixed (format): the digits of that number, in base sixteen.
const FRESH_DIGITS: usize = 16;

/// Fixed (format): the end of the name of the file beside that folder, locked while the project is
/// written.
const FRESH_LOCK_END: &str = ".lock";

/// Fixed (standard): the longest name of a file, in bytes, on the systems the engine runs on.
const NAME_BYTES_MOST: usize = 255;

/// Fixed (standard): the longest path a program opens without asking more of the system (Windows,
/// `MAX_PATH` less its end).
#[cfg(windows)]
const PATH_MOST: usize = 259;
/// Fixed (standard): see the one of the first system (`PATH_MAX` less its end).
#[cfg(target_vendor = "apple")]
const PATH_MOST: usize = 1023;
/// Fixed (standard): see the one of the first system (`PATH_MAX` less its end).
#[cfg(not(any(windows, target_vendor = "apple")))]
const PATH_MOST: usize = 4095;

/// Fixed (standard): the characters no name of a file holds on Windows; refused everywhere, so that
/// a project goes from a system to another.
const REFUSED_CHARACTERS: &str = "<>:\"/\\|?*";

/// Fixed (standard): the names Windows keeps for its devices, whatever follows them after a point.
const DEVICES: &[&str] = &["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];

/// Fixed (standard): the names Windows keeps with one digit after them.
const NUMBERED_DEVICES: &[&str] = &["COM", "LPT"];

/// Fixed (standard): the digits after them, those above the line comprised.
const DEVICE_DIGITS: &str = "123456789\u{b9}\u{b2}\u{b3}";

/// Fixed (standard): the signs of Unicode that show nothing, or turn the words around them (UAX #9):
/// a name that holds one reads as another. The joiners, which some languages and drawings need, are
/// none of them.
const HIDDEN: &[std::ops::RangeInclusive<char>] = &[
    '\u{ad}'..='\u{ad}',
    '\u{61c}'..='\u{61c}',
    '\u{200b}'..='\u{200b}',
    '\u{200e}'..='\u{200f}',
    '\u{2028}'..='\u{202e}',
    '\u{2060}'..='\u{206f}',
    '\u{feff}'..='\u{feff}',
    '\u{e0000}'..='\u{e007f}',
];

/// Whether `character` cannot be read in a name.
fn is_hidden(character: char) -> bool {
    character.is_control() || HIDDEN.iter().any(|range| range.contains(&character))
}

/// What a new project starts from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StartScene {
    /// A scene without an object.
    #[default]
    Empty,
}

impl StartScene {
    /// Every one, in the order offered.
    pub const ALL: &'static [Self] = &[Self::Empty];

    /// Its name, as a command takes it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Empty => "empty",
        }
    }

    /// The one of `name`; the empty scene when no name is given.
    pub fn named(name: &str) -> Option<Self> {
        if name.is_empty() {
            return Some(Self::default());
        }
        Self::ALL.iter().copied().find(|scene| scene.name() == name)
    }
}

/// Why a name cannot be the one of a project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameFault {
    /// It is empty, or made of spaces.
    Empty,
    /// It holds this character, which a system refuses.
    Character(char),
    /// It holds a character that cannot be read, or that turns the words around it.
    Hidden,
    /// Windows keeps it for a device.
    Reserved,
    /// It starts or ends with a point: hidden on a system, cut on another.
    Point,
    /// It is longer than the name of a file.
    TooLong,
}

impl std::fmt::Display for NameFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => f.write_str("the project has no name"),
            Self::Hidden => f.write_str("the name holds a character that cannot be read"),
            Self::Character(character) => {
                write!(f, "the name holds {character}, which a system refuses")
            }
            Self::Reserved => f.write_str("Windows keeps this name for a device"),
            Self::Point => f.write_str("the name starts or ends with a point"),
            Self::TooLong => write!(f, "the name is longer than {NAME_BYTES_MOST} bytes"),
        }
    }
}

/// `name` without the spaces around it, if it can be the name of a project on every system.
pub fn project_name(name: &str) -> Result<&str, NameFault> {
    let name = name.trim();
    if name.is_empty() {
        return Err(NameFault::Empty);
    }
    if name.chars().any(is_hidden) {
        return Err(NameFault::Hidden);
    }
    let refused = |character: &char| REFUSED_CHARACTERS.contains(*character);
    if let Some(character) = name.chars().find(refused) {
        return Err(NameFault::Character(character));
    }
    if name.starts_with('.') || name.ends_with('.') {
        return Err(NameFault::Point);
    }
    if is_device(name) {
        return Err(NameFault::Reserved);
    }
    if name.len() > NAME_BYTES_MOST {
        return Err(NameFault::TooLong);
    }
    Ok(name)
}

/// Whether Windows keeps `name` for a device: what comes before its first point is one.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let is = |device: &str| stem.eq_ignore_ascii_case(device);
    if DEVICES.iter().any(|device| is(device)) {
        return true;
    }
    let mut start = stem.chars();
    let digit = start.next_back();
    let start = start.as_str();
    digit.is_some_and(|digit| DEVICE_DIGITS.contains(digit))
        && NUMBERED_DEVICES
            .iter()
            .any(|device| start.eq_ignore_ascii_case(device))
}

/// Why a project was not made: nothing of it is left on the disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotCreated {
    /// Its name.
    Name(NameFault),
    /// Something is already there, which is never written over.
    Taken(PathBuf),
    /// The folder that is to hold it is not there, or is no folder.
    NoFolder(PathBuf),
    /// Its path, with the longest of its files, is longer than the system opens.
    TooLong(PathBuf),
    /// The disk has no room left.
    Full,
    /// The system lets no one write there.
    Denied(PathBuf),
    /// Anything else the system says.
    System(String),
}

impl NotCreated {
    /// The code a command is refused with.
    pub const fn code(&self) -> ErrorCode {
        match self {
            Self::Name(_) => codes::NAME_INVALID,
            Self::Taken(_) => codes::ALREADY_EXISTS,
            Self::NoFolder(_) => codes::NO_FOLDER,
            Self::TooLong(_) => codes::PATH_TOO_LONG,
            Self::Full => codes::DISK_FULL,
            Self::Denied(_) => codes::NOT_WRITABLE,
            Self::System(_) => codes::IO_FAILED,
        }
    }

    /// The error of a command that made no project.
    pub fn error(&self) -> EngineError {
        EngineError::new(
            self.code(),
            t3dd_base::message!("no project is made: {why}", why = self.to_string()),
        )
    }
}

impl std::fmt::Display for NotCreated {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Name(fault) => fault.fmt(f),
            Self::Taken(path) => write!(f, "{} is already there and not empty", path.display()),
            Self::NoFolder(path) => write!(f, "there is no folder {}", path.display()),
            Self::TooLong(path) => write!(f, "the path {} is too long", path.display()),
            Self::Full => f.write_str("the disk is full"),
            Self::Denied(path) => write!(f, "nothing can be written in {}", path.display()),
            Self::System(said) => f.write_str(said),
        }
    }
}

impl std::error::Error for NotCreated {}

/// A project to make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewProject {
    /// Its name, that of its folder, checked.
    name: String,
    /// The folder that is to hold it.
    parent: PathBuf,
    /// What it starts from.
    start: StartScene,
}

impl NewProject {
    /// The project `name` in the folder `parent`, starting from `start`. No disk is read: its name
    /// and the length of its path alone are checked.
    pub fn new(name: &str, parent: PathBuf, start: StartScene) -> Result<Self, NotCreated> {
        let name = project_name(name).map_err(NotCreated::Name)?.to_owned();
        let project = Self {
            name,
            parent,
            start,
        };
        project.fits(PATH_MOST)?;
        Ok(project)
    }

    /// Its folder.
    pub fn folder(&self) -> PathBuf {
        self.parent.join(&self.name)
    }

    /// Its files open under paths of `most` at most.
    fn fits(&self, most: usize) -> Result<(), NotCreated> {
        let folder = self.folder();
        let longest = FOLDERS
            .iter()
            .map(|name| name.len() + 1 + KEPT_FILE.len())
            .chain([FIRST_SCENE.len(), PROJECT_FILE.len()])
            .max();
        let whole = path_length(folder.as_os_str()) + 1 + longest.unwrap_or_default();
        if whole > most {
            return Err(NotCreated::TooLong(folder));
        }
        Ok(())
    }

    /// Makes it on the disk, prepared for git as `git` says when given: its folder. A folder of its
    /// name that is there and empty is taken; anything else there is refused.
    pub fn create(&self, git: Option<&VcsSettings>) -> Result<PathBuf, NotCreated> {
        let folder = self.folder();
        if !self.parent.is_dir() {
            return Err(NotCreated::NoFolder(self.parent.clone()));
        }
        clear_stopped(&self.parent);
        free(&folder)?;
        let fresh = Fresh::beside(&folder)?;
        for (file, text) in self.files(git) {
            fresh.write(&file, &text)?;
        }
        fresh.name(&folder)?;
        Ok(folder)
    }

    /// The files it holds, each by its path from its folder, with its text.
    fn files(&self, git: Option<&VcsSettings>) -> Vec<(String, String)> {
        let mut files = Vec::with_capacity(FOLDERS.len());
        match self.start {
            StartScene::Empty => {
                let id = scene_id();
                let scene = format!("format = \"{SCENE_FORMAT}\"\nid = \"{id}\"\n");
                files.push((FIRST_SCENE.to_owned(), scene));
            }
        }
        files.push((PROJECT_FILE.to_owned(), format!("format = \"{FORMAT}\"\n")));
        for name in FOLDERS.iter().filter(|name| **name != SCENES_FOLDER) {
            files.push((format!("{name}/{KEPT_FILE}"), String::new()));
        }
        for (file, head, tail) in git.into_iter().flat_map(wanted_lines) {
            let text = completed(None, &head, &tail);
            files.extend(text.map(|text| (file.to_owned(), text)));
        }
        files
    }
}

/// The identity of a scene written before any session opens it: the first of a seed of its own.
fn scene_id() -> StableId {
    let seed = SessionSeed::from_drawn_bits(t3dd_collections::drawn_bits());
    StableId::from_parts(seed.0, 1)
}

/// The length of `path` as the system counts it.
#[cfg(windows)]
fn path_length(path: &OsStr) -> usize {
    use std::os::windows::ffi::OsStrExt;
    path.encode_wide().count()
}

/// The length of `path` as the system counts it.
#[cfg(not(windows))]
fn path_length(path: &OsStr) -> usize {
    path.len()
}

/// Nothing is at `folder`, or an empty folder; refused otherwise, a link comprised.
fn free(folder: &Path) -> Result<(), NotCreated> {
    let found = match std::fs::symlink_metadata(folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        found => found.map_err(|error| refused(&error, folder))?,
    };
    let empty = found.is_dir()
        && std::fs::read_dir(folder)
            .map_err(|error| refused(&error, folder))?
            .next()
            .is_none();
    if empty {
        Ok(())
    } else {
        Err(NotCreated::Taken(folder.to_path_buf()))
    }
}

/// What the refusal `error` of the system at `at` means to who makes a project.
fn refused(error: &std::io::Error, at: &Path) -> NotCreated {
    match error.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => NotCreated::Full,
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => {
            NotCreated::Denied(at.to_path_buf())
        }
        ErrorKind::InvalidFilename => NotCreated::TooLong(at.to_path_buf()),
        _ => NotCreated::System(format!("{}: {error}", at.display())),
    }
}

/// The name of the folder a project is written in whose lock is named `lock`; none when no such lock
/// has this name.
fn locked_by(lock: &str) -> Option<&str> {
    let folder = lock.strip_suffix(FRESH_LOCK_END)?;
    let number = folder.strip_prefix(FRESH_PREFIX)?;
    let digit = |one: u8| matches!(one, b'0'..=b'9' | b'a'..=b'f');
    (number.len() == FRESH_DIGITS && number.bytes().all(digit)).then_some(folder)
}

/// Removes from `parent` the folders of the creations that stopped short (the program killed, the
/// machine stopped). One is known by the lock beside it, which only this program makes and which no
/// living one holds: a folder without its lock, or whose lock is held, is not touched. What cannot be
/// removed stays for the next time.
fn clear_stopped(parent: &Path) {
    for entry in std::fs::read_dir(parent).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let Some(folder) = name.to_str().and_then(locked_by) else {
            continue;
        };
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let lock = entry.path();
        // Opened to be written, which a lock asks on some disks; nothing is.
        let Ok(held) = std::fs::OpenOptions::new().write(true).open(&lock) else {
            continue;
        };
        if held.try_lock().is_err() {
            continue;
        }
        let gone = match std::fs::remove_dir_all(parent.join(folder)) {
            Ok(()) => true,
            Err(error) => error.kind() == ErrorKind::NotFound,
        };
        if gone {
            let _ = std::fs::remove_file(&lock);
        }
    }
}

/// The folder a project is written in before it takes its name; it goes with what it holds unless
/// it took it.
struct Fresh {
    path: PathBuf,
    /// Whether it took its name.
    named: bool,
    /// The file beside it and its lock, held while it is written: one that stopped short is known by
    /// it ([`clear_stopped`]). None on a disk that keeps no lock: nothing removes such a folder.
    lock: Option<(PathBuf, std::fs::File)>,
}

impl Fresh {
    /// A folder that did not exist, beside `folder`: on the same disk, which a rename needs. Its name
    /// is never given twice: a lock left behind is of no other folder.
    fn beside(folder: &Path) -> Result<Self, NotCreated> {
        let denied = |error: &std::io::Error| refused(error, folder.parent().unwrap_or(folder));
        loop {
            let number = t3dd_collections::drawn_bits();
            let name = format!("{FRESH_PREFIX}{number:0width$x}", width = FRESH_DIGITS);
            let at = folder.with_file_name(format!("{name}{FRESH_LOCK_END}"));
            let file = match std::fs::File::create_new(&at) {
                Ok(file) => file,
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(denied(&error)),
            };
            let lock = match file.try_lock() {
                Ok(()) => Some((at, file)),
                // Taken for one that stopped short before it was locked, and removed.
                Err(std::fs::TryLockError::WouldBlock) => continue,
                Err(std::fs::TryLockError::Error(_)) => {
                    let _ = std::fs::remove_file(&at);
                    None
                }
            };
            let path = folder.with_file_name(name);
            let named = false;
            let Err(error) = std::fs::create_dir(&path) else {
                return Ok(Self { path, named, lock });
            };
            // No folder of this one is there: its lock alone goes.
            if let Some((at, _held)) = lock {
                let _ = std::fs::remove_file(at);
            }
            if error.kind() != ErrorKind::AlreadyExists {
                return Err(denied(&error));
            }
        }
    }

    /// Writes the file `file`, its folders made, with `text`, on the disk before it returns.
    fn write(&self, file: &str, text: &str) -> Result<(), NotCreated> {
        let mut at = self.path.clone();
        at.extend(file.split('/'));
        let written = || -> std::io::Result<()> {
            if let Some(folder) = at.parent() {
                std::fs::create_dir_all(folder)?;
            }
            let mut written = std::fs::File::create_new(&at)?;
            written.write_all(text.as_bytes())?;
            // An empty file has nothing to lose.
            if text.is_empty() {
                Ok(())
            } else {
                written.sync_all()
            }
        };
        written().map_err(|error| refused(&error, &at))
    }

    /// Gives it the name `folder`: in one step, refused when something came there meanwhile.
    fn name(mut self, folder: &Path) -> Result<(), NotCreated> {
        // A folder takes the place of an empty one everywhere but on Windows.
        #[cfg(windows)]
        let emptied = std::fs::remove_dir(folder).is_ok();
        let named = std::fs::rename(&self.path, folder);
        #[cfg(windows)]
        if emptied && named.is_err() {
            let _ = std::fs::create_dir(folder);
        }
        match named {
            Ok(()) => {
                self.named = true;
                Ok(())
            }
            Err(_) if free(folder).is_err() => Err(NotCreated::Taken(folder.to_path_buf())),
            Err(error) => Err(refused(&error, folder)),
        }
    }
}

impl Drop for Fresh {
    fn drop(&mut self) {
        let gone = self.named || std::fs::remove_dir_all(&self.path).is_ok();
        // A folder that could not be removed keeps its lock beside it: the next creation tries again.
        if let Some((at, _held)) = self.lock.take()
            && gone
        {
            let _ = std::fs::remove_file(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::{Outcome, TestFolder};
    use t3dd_settings::SETTINGS_FOLDER;

    use super::*;

    /// The names of what `folder` holds, sorted.
    fn listed(folder: &Path) -> std::io::Result<Vec<String>> {
        let mut names = std::fs::read_dir(folder)?
            .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
            .collect::<std::io::Result<Vec<String>>>()?;
        names.sort();
        Ok(names)
    }

    #[test]
    fn a_name_no_system_takes_is_refused_with_its_reason() {
        for (name, fault) in [
            ("", NameFault::Empty),
            ("  ", NameFault::Empty),
            ("a/b", NameFault::Character('/')),
            ("a:b", NameFault::Character(':')),
            ("a\tb", NameFault::Hidden),
            ("..", NameFault::Point),
            ("../b", NameFault::Character('/')),
            ("..\\b", NameFault::Character('\\')),
            ("C:", NameFault::Character(':')),
            ("a\u{202e}b", NameFault::Hidden),
            ("\u{200b}", NameFault::Hidden),
            ("con", NameFault::Reserved),
            ("Nul.old", NameFault::Reserved),
            ("lpt1", NameFault::Reserved),
            ("COM\u{b2}", NameFault::Reserved),
            (".hidden", NameFault::Point),
            ("end.", NameFault::Point),
            ("end. ", NameFault::Point),
        ] {
            assert_eq!(project_name(name), Err(fault), "{name:?}");
        }
        let long = "a".repeat(NAME_BYTES_MOST + 1);
        assert_eq!(project_name(&long), Err(NameFault::TooLong));
        for name in [
            "Castle",
            "Mon château 2",
            "console",
            "com10",
            "\u{645}\u{6cc}\u{200c}\u{62e}",
            "プロジェクト",
        ] {
            assert_eq!(project_name(name), Ok(name));
        }
        assert_eq!(project_name(" Castle "), Ok("Castle"));
    }

    #[test]
    fn a_path_longer_than_the_system_opens_is_refused_before_the_disk() {
        let parent = PathBuf::from("/games");
        let project = NewProject::new("Castle", parent, StartScene::Empty);
        let folder = PathBuf::from("/games").join("Castle");
        let whole = folder.as_os_str().len() + 1 + FIRST_SCENE.len();
        let project = project.as_ref();
        assert_eq!(project.map(|project| project.fits(whole)), Ok(Ok(())));
        assert_eq!(
            project.map(|project| project.fits(whole - 1)),
            Ok(Err(NotCreated::TooLong(folder)))
        );
    }

    #[test]
    fn a_project_is_made_whole_with_its_scene_and_its_files_for_git() -> Outcome {
        let parent = TestFolder::new("new_project_whole");
        let project = NewProject::new("Castle", parent.path().to_path_buf(), StartScene::Empty)?;
        let folder = project.create(Some(&VcsSettings::default()))?;
        assert_eq!(listed(parent.path())?, ["Castle"], "nothing is left beside");
        let mut held: Vec<&str> = FOLDERS.to_vec();
        held.extend([SETTINGS_FOLDER, ".gitignore", ".gitattributes"]);
        held.sort_unstable();
        assert_eq!(listed(&folder)?, held);
        let settings = std::fs::read_to_string(folder.join(PROJECT_FILE))?;
        assert!(settings.starts_with("format = "), "{settings}");
        let ignored = std::fs::read_to_string(folder.join(".gitignore"))?;
        assert!(ignored.lines().any(|line| line == ".t3dd/"), "{ignored}");
        let first = std::fs::read_to_string(folder.join(FIRST_SCENE))?;
        let other = NewProject::new("Boat", parent.path().to_path_buf(), StartScene::Empty)?;
        let other = other.create(None)?;
        assert!(!other.join(".gitignore").exists());
        let second = std::fs::read_to_string(other.join(FIRST_SCENE))?;
        assert_ne!(first, second, "each scene has its own identity");
        Ok(())
    }

    #[test]
    fn nothing_is_written_where_something_is() -> Outcome {
        let parent = TestFolder::new("new_project_taken");
        let folder = parent.path().join("Castle");
        std::fs::create_dir(&folder)?;
        std::fs::write(folder.join("mine.txt"), "mine")?;
        let project = NewProject::new("Castle", parent.path().to_path_buf(), StartScene::Empty)?;
        assert_eq!(project.create(None), Err(NotCreated::Taken(folder.clone())));
        assert_eq!(listed(&folder)?, ["mine.txt"]);
        // An empty folder of that name is taken.
        std::fs::remove_file(folder.join("mine.txt"))?;
        assert_eq!(project.create(None), Ok(folder.clone()));
        assert_eq!(project.create(None), Err(NotCreated::Taken(folder)));
        assert_eq!(listed(parent.path())?, ["Castle"]);
        let nowhere = parent.path().join("nowhere");
        let lost = NewProject::new("Castle", nowhere.clone(), StartScene::Empty)?;
        assert_eq!(lost.create(None), Err(NotCreated::NoFolder(nowhere)));
        Ok(())
    }

    /// Several creations of one name at once make one project, whole: the others are refused, and
    /// nothing of them stays. Fault posed: the files written in the folder of the project itself → the
    /// files of two creations mixed.
    #[test]
    fn several_creations_of_one_name_make_one_project() -> Outcome {
        /// Fixed (test): the creations at once.
        const AT_ONCE: usize = 8;
        let parent = TestFolder::new("new_project_at_once");
        let project = NewProject::new("Castle", parent.path().to_path_buf(), StartScene::Empty)?;
        let folder = project.folder();
        let start = std::sync::Barrier::new(AT_ONCE);
        let made = std::thread::scope(|scope| {
            let asked: Vec<_> = (0..AT_ONCE)
                .map(|_| {
                    scope.spawn(|| {
                        start.wait();
                        project.create(None)
                    })
                })
                .collect();
            let ends = asked.into_iter().filter_map(|one| one.join().ok());
            ends.collect::<Vec<_>>()
        });
        let taken = Err(NotCreated::Taken(folder.clone()));
        assert_eq!(made.len(), AT_ONCE);
        assert_eq!(made.iter().filter(|end| end.is_ok()).count(), 1, "{made:?}");
        let others = made.iter().filter(|end| **end == taken).count();
        assert_eq!(others, AT_ONCE - 1, "{made:?}");
        assert_eq!(listed(parent.path())?, ["Castle"]);
        assert_eq!(listed(&folder)?.len(), FOLDERS.len() + 1);
        Ok(())
    }

    /// A link at the name of the project is something there, whatever it leads to: nothing is written
    /// where it leads. Fault posed: the link followed → an empty folder elsewhere filled.
    #[cfg(unix)]
    #[test]
    fn a_link_at_the_name_is_never_followed() -> Outcome {
        let parent = TestFolder::new("new_project_link");
        let elsewhere = parent.path().join("elsewhere");
        std::fs::create_dir(&elsewhere)?;
        let folder = parent.path().join("Castle");
        let project = NewProject::new("Castle", parent.path().to_path_buf(), StartScene::Empty)?;
        for leads in [elsewhere.clone(), parent.path().join("nowhere")] {
            std::os::unix::fs::symlink(&leads, &folder)?;
            assert_eq!(project.create(None), Err(NotCreated::Taken(folder.clone())));
            std::fs::remove_file(&folder)?;
        }
        assert_eq!(listed(&elsewhere)?, Vec::<String>::new());
        assert_eq!(listed(parent.path())?, ["elsewhere"]);
        Ok(())
    }

    /// A folder that comes at the name while the files are written is not replaced, and what was
    /// written goes.
    #[test]
    fn a_creation_that_stops_leaves_nothing() -> Outcome {
        let parent = TestFolder::new("new_project_stopped");
        let folder = parent.path().join("Castle");
        let fresh = Fresh::beside(&folder)?;
        fresh.write(FIRST_SCENE, "x")?;
        std::fs::create_dir(&folder)?;
        std::fs::write(folder.join("theirs.txt"), "theirs")?;
        assert_eq!(fresh.name(&folder), Err(NotCreated::Taken(folder.clone())));
        assert_eq!(listed(parent.path())?, ["Castle"]);
        assert_eq!(listed(&folder)?, ["theirs.txt"]);
        Ok(())
    }

    /// The folder of a creation that stopped short goes with its lock at the next creation in the same
    /// place; the one of a creation under way stays, and so does each folder this program did not
    /// make: of a name like it, without a lock, or with a file of a lock that is not its own. Faults
    /// posed: nothing cleared → the folder left stays for ever; the lock not looked at → the project
    /// another editor writes is removed under it.
    #[test]
    fn a_creation_clears_what_one_that_stopped_short_left_and_nothing_else() -> Outcome {
        let parent = TestFolder::new("new_project_left");
        let mut stopped = Fresh::beside(&parent.path().join("Castle"))?;
        stopped.write(FIRST_SCENE, "x")?;
        // The system lets its lock go with the program, which removes nothing itself.
        drop(stopped.lock.take());
        stopped.named = true;
        let under_way = Fresh::beside(&parent.path().join("Boat"))?;
        under_way.write(FIRST_SCENE, "x")?;
        let number = "0".repeat(FRESH_DIGITS);
        let theirs = [
            format!("{FRESH_PREFIX}{number}"),
            format!("{FRESH_PREFIX}notes"),
            format!("{FRESH_PREFIX}notes{FRESH_LOCK_END}"),
        ];
        for name in &theirs {
            std::fs::create_dir(parent.path().join(name))?;
            std::fs::write(parent.path().join(name).join("mine.txt"), "mine")?;
        }
        let project = NewProject::new("Tower", parent.path().to_path_buf(), StartScene::Empty)?;
        project.create(None)?;
        assert!(!stopped.path.exists(), "what was left is gone");
        assert!(under_way.path.join(FIRST_SCENE).exists(), "still written");
        for name in &theirs {
            assert!(parent.path().join(name).join("mine.txt").exists(), "{name}");
        }
        under_way.name(&parent.path().join("Boat"))?;
        let mut left = theirs.to_vec();
        left.extend(["Boat".to_owned(), "Tower".to_owned()]);
        left.sort();
        assert_eq!(listed(parent.path())?, left, "no lock is left");
        Ok(())
    }

    #[test]
    fn what_the_system_refuses_is_said_in_words_of_the_person() {
        let at = Path::new("/games");
        for (kind, said) in [
            (ErrorKind::StorageFull, NotCreated::Full),
            (
                ErrorKind::PermissionDenied,
                NotCreated::Denied(at.to_path_buf()),
            ),
            (
                ErrorKind::InvalidFilename,
                NotCreated::TooLong(at.to_path_buf()),
            ),
        ] {
            assert_eq!(refused(&kind.into(), at), said);
        }
    }
}

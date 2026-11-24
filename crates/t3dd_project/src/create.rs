//! `project.create`: a new game, whose manifest takes the modules a new project takes for
//! its host and its system (`active-by-default`), each with its default mark, and what they
//! require; its main file; its generated list; and, unless `project.vcs.prepare` is off or
//! the command says otherwise, its preparation for git (docs/design/core.md §3.2, §3.6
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
//! list is then made again on the game itself (docs/design/core.md, amendment 14, point
//! 21). A creation that fails before its files are written leaves nothing in the project,
//! and can be asked again. One that fails while they are written, after the manifest, is
//! an error that names those already written, to be removed or put back by
//! `backup.restore` before asking again. Once they are all written, a failure is a warning.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};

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
use crate::vcs::{
    VcsGenerateReport, VcsSettings, VersionProvider, plan as vcs_plan, write_vcs_files,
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

/// The bytes of the hash of a game's path that name its copy apart: enough that two games
/// never meet there.
const APART_NAME_HASH_BYTES: usize = 8;

/// How many times a creation opens its lock file again when the path no longer names the
/// file it opened: each time means that another creation of the same game ended meanwhile,
/// so that running out of tries means creations of that game keep starting and ending.
const LOCK_REOPEN_TRIES: u32 = 8;

/// How a lock file is shared on Windows: read and write (`FILE_SHARE_READ` and
/// `FILE_SHARE_WRITE`), never removal (`FILE_SHARE_DELETE`), so that it cannot be removed
/// while a creation holds it open.
#[cfg(windows)]
const LOCK_FILE_SHARING: u32 = 0x1 | 0x2;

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
    /// `project.build_mark.max_variants`.
    pub max_build_variants: u32,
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

static PART_WRITTEN_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the project is made in part: {written} written, then {reason}",
    &["written", "reason"],
    Some("remove the files written, or put them back with `backup.restore`, then ask again"),
    Some("backup.restore"),
);

static RUNNING_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "another creation of the game {path} is running",
    &["path"],
    Some("wait for it to end, then ask again"),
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

/// Opens the lock file at `lock_path`, made when missing; on Windows, without letting it be
/// removed while it is open.
fn open_lock_file(lock_path: &Path) -> Result<File, EngineError> {
    let mut options = File::options();
    options.create(true).write(true).truncate(false);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(LOCK_FILE_SHARING);
    }
    options
        .open(lock_path)
        .map_err(|error| io_failed("create", lock_path, &error))
}

/// Whether `lock_path` still names `opened`: the same device and the same file number. A
/// creation that ends removes its lock file before letting it go, so that the lock a
/// creation took, or was refused, on a file opened just before is not the place's.
#[cfg(unix)]
fn still_named(opened: &File, lock_path: &Path) -> Result<bool, EngineError> {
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

/// Whether `lock_path` still names `opened`: always on Windows, where a lock file cannot be
/// removed while it is open; a system with neither Unix files nor Windows ones takes no
/// lock on a file, and refuses the creation before.
#[cfg(not(unix))]
fn still_named(_opened: &File, _lock_path: &Path) -> Result<bool, EngineError> {
    Ok(true)
}

/// Lets go of the lock file `lock` at `lock_path`. It is removed first, so that a creation
/// that opens it next meets a new file, never the lock that a passing copy of this one,
/// held by a child process started at that moment, may still keep.
#[cfg(not(windows))]
fn let_go(lock: File, lock_path: &Path) {
    // A lock file left behind is the worst that happens; the next creation takes it.
    let _ = std::fs::remove_file(lock_path);
    drop(lock);
}

/// Lets go of the lock file `lock` at `lock_path`, then removes it: no handle on Windows
/// lets it be removed while open, this one's included. The removal is refused while another
/// creation holds it open: it stays, theirs.
#[cfg(windows)]
fn let_go(lock: File, lock_path: &Path) {
    drop(lock);
    let _ = std::fs::remove_file(lock_path);
}

/// The refusal of a creation of the copy at `path` while another one runs.
fn creation_running(path: &Path) -> EngineError {
    fail(
        codes::CREATION_RUNNING,
        &RUNNING_TEMPLATE,
        vec![("path", self::path(path))],
    )
}

/// Takes the lock of the lock file at `lock_path`, which reserves the copy at `path`,
/// starting from `opened`, the file opened there: the file locked, which the path still
/// names. Refused while another creation holds it; opened again when the path no longer
/// names the file opened, at most [`LOCK_REOPEN_TRIES`] times.
fn hold_place(mut opened: File, path: &Path, lock_path: &Path) -> Result<File, EngineError> {
    for _ in 0..LOCK_REOPEN_TRIES {
        let taken = match opened.try_lock() {
            Ok(()) => true,
            Err(TryLockError::WouldBlock) => false,
            Err(TryLockError::Error(error)) => return Err(io_failed("lock", lock_path, &error)),
        };
        if still_named(&opened, lock_path)? {
            return if taken {
                Ok(opened)
            } else {
                Err(creation_running(path))
            };
        }
        // Removed meanwhile by a creation that ended: the place is in the file now named.
        opened = open_lock_file(lock_path)?;
    }
    Err(creation_running(path))
}

/// A copy of the new game, removed with what it holds when dropped. A file beside it, held
/// locked while the copy lives, tells a creation that runs from a copy left by one that
/// stopped short.
struct Staging {
    path: PathBuf,
    lock_path: PathBuf,
    /// Held locked until the copy is removed; the system lets it go if the process ends.
    lock: Option<File>,
}

impl Staging {
    /// Takes the place `path` for a copy of a game with the manifest `manifest`, and writes
    /// it with its main file. Refused while another creation holds it; a copy left by a
    /// creation that stopped short is removed first.
    fn claim(path: PathBuf, manifest: &str) -> Result<Self, EngineError> {
        let mut lock_name = path.file_name().map(ToOwned::to_owned).unwrap_or_default();
        lock_name.push(STAGING_LOCK_SUFFIX);
        let lock_path = path.with_file_name(lock_name);
        let lock = hold_place(open_lock_file(&lock_path)?, &path, &lock_path)?;
        let staging = Self {
            path,
            lock_path,
            lock: Some(lock),
        };
        if staging.path.exists() {
            std::fs::remove_dir_all(&staging.path)
                .map_err(|error| io_failed("remove", &staging.path, &error))?;
        }
        std::fs::create_dir(&staging.path)
            .map_err(|error| io_failed("create", &staging.path, &error))?;
        for (relative, bytes) in [(MANIFEST_FILE, manifest), (MAIN_FILE, MAIN_TEXT)] {
            let at = staging.path.join(relative);
            if let Some(directory) = at.parent() {
                std::fs::create_dir_all(directory)
                    .map_err(|error| io_failed("create", directory, &error))?;
            }
            std::fs::write(&at, bytes).map_err(|error| io_failed("write", &at, &error))?;
        }
        Ok(staging)
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        // A copy left behind is the worst that happens; the next creation removes it.
        let _ = std::fs::remove_dir_all(&self.path);
        if let Some(lock) = self.lock.take() {
            let_go(lock, &self.lock_path);
        }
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
        let mut manifest = GameManifest::new_game(project.manifest_path(), name);
        // The catalogue holds every crate a game names: it refuses to be read without one.
        for engine_crate in self.catalog.engine_crates() {
            manifest.add_dependency(
                &engine_crate.name,
                &path_of(&engine_crate.path),
                OnlyIn::All,
            )?;
        }
        let taken = project.take_planned_with(&mut manifest, plan, path_of)?;
        Ok((manifest, taken))
    }

    /// The list of the new game `project` named `name`, from a copy beside it, or apart
    /// when it cannot be made there, with the manifest `apart_manifest` makes.
    fn staged_list(
        &self,
        project: &Project<'_>,
        name: &str,
        beside_manifest: &str,
        apart_manifest: &dyn Fn() -> Result<String, EngineError>,
    ) -> Result<StagedList, EngineError> {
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
        match Staging::claim(beside, beside_manifest) {
            Ok(staging) => {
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
                    return Ok(StagedList {
                        list,
                        lock,
                        apart: false,
                    });
                }
            }
            Err(error) if error.code == codes::CREATION_RUNNING => return Err(error),
            // Beside the game cannot be written: the copy goes apart.
            Err(_) => {}
        }
        let hash = ContentHash::of(root.as_os_str().as_encoded_bytes());
        let mut apart_name = format!("{APART_STAGING_PREFIX}{name}-");
        for byte in &hash.0[..APART_NAME_HASH_BYTES] {
            apart_name.push_str(&format!("{byte:02x}"));
        }
        let staging = Staging::claim(std::env::temp_dir().join(apart_name), &apart_manifest()?)?;
        let list = list_of(&staging)?;
        // Apart, the copy is a workspace of its own, which the game may not be: its lock
        // file is not the game's.
        Ok(StagedList {
            list,
            lock: None,
            apart: true,
        })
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
        let root = absolute(&self.path)?;
        let manifest_path = root.join(MANIFEST_FILE);
        if manifest_path.exists() {
            return Err(fail(
                codes::ALREADY_EXISTS,
                &EXISTS_TEMPLATE,
                vec![("path", path(&root))],
            ));
        }
        for file in [MAIN_FILE, ENGINE_MODULES_FILE] {
            let at = root.join(file);
            if at.exists() {
                return Err(fail(
                    codes::PROJECT_FILE_EXISTS,
                    &FILE_EXISTS_TEMPLATE,
                    vec![("path", path(&at))],
                ));
            }
        }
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
        )?;
        project.allocator = self.allocator;
        project.max_build_variants = self.max_build_variants;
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
        let staged = self.staged_list(&project, &name, &manifest_text, &apart_text)?;

        let list_path = project.engine_modules_path();
        let mut files: Vec<PathBuf> = Vec::new();
        for (at, bytes) in [
            (manifest_path.clone(), manifest_text.as_bytes()),
            (root.join(MAIN_FILE), MAIN_TEXT.as_bytes()),
            (list_path.clone(), staged.list.text.as_bytes()),
        ] {
            match writer.replace_file(&at, bytes) {
                Ok(()) => files.push(at),
                // Nothing written yet: nothing to say but the error.
                Err(error) if files.is_empty() => return Err(error),
                Err(error) => {
                    let written: Vec<String> = files
                        .iter()
                        .map(|file| file.display().to_string())
                        .collect();
                    return Err(fail(
                        codes::IO_FAILED,
                        &PART_WRITTEN_TEMPLATE,
                        vec![
                            ("written", texts(&written)),
                            ("reason", text(error.to_string())),
                        ],
                    ));
                }
            }
        }

        // The files of the game are written: from here, a failure is a warning.
        let mut warnings = Vec::new();
        if let Some(lock) = &staged.lock {
            let at = root.join(LOCK_FILE);
            match writer.replace_file(&at, lock) {
                Ok(()) => files.push(at),
                Err(error) => warnings.push(error),
            }
        }
        let mut list = GenerateReport {
            path: list_path,
            written: true,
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
    use super::*;

    #[test]
    fn the_main_file_names_the_feature_of_development() {
        let named = format!("feature = \"{}\"", crate::only_in::DEVELOPMENT_FEATURE);
        assert_eq!(MAIN_TEXT.matches(&named).count(), 2, "{MAIN_TEXT}");
    }

    /// A directory of the system's temporary directory, removed with what it holds when
    /// dropped.
    #[cfg(unix)]
    struct Place(PathBuf);

    #[cfg(unix)]
    impl Place {
        /// A new, empty directory named after `label`; the copy of a game there and its
        /// lock file.
        fn new(label: &str) -> std::io::Result<(Self, PathBuf, PathBuf)> {
            let directory = std::env::temp_dir()
                .join(format!("t3dd-project-place-{label}-{}", std::process::id()));
            if directory.exists() {
                std::fs::remove_dir_all(&directory)?;
            }
            std::fs::create_dir_all(&directory)?;
            let copy = directory.join(".game.t3dd-creating");
            let lock = directory.join(".game.t3dd-creating.lock");
            Ok((Self(directory), copy, lock))
        }
    }

    #[cfg(unix)]
    impl Drop for Place {
        fn drop(&mut self) {
            // Leaving it behind is the worst that happens: nothing to report from a drop.
            let _ = std::fs::remove_dir_all(&self.0);
        }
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
    fn a_lock_taken_on_a_file_removed_meanwhile_is_taken_again_on_the_one_named()
    -> Result<(), Box<dyn std::error::Error>> {
        let (_place, copy, lock) = Place::new("removed")?;
        let first = hold_place(open_lock_file(&lock)?, &copy, &lock)?;
        // A second creation opens the lock file; the first ends before it takes the lock.
        let opened = open_lock_file(&lock)?;
        let_go(first, &lock);
        let second = hold_place(opened, &copy, &lock)?;
        assert!(lock.exists(), "the lock held is no longer at its path");
        let named = std::fs::File::open(&lock)?;
        assert_eq!(identity(&second)?, identity(&named)?);
        // A third cannot hold the same place.
        let third = hold_place(open_lock_file(&lock)?, &copy, &lock)
            .err()
            .ok_or("the second creation holds the place")?;
        assert_eq!(third.code, codes::CREATION_RUNNING);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_refusal_by_a_passing_copy_of_a_removed_file_is_not_one()
    -> Result<(), Box<dyn std::error::Error>> {
        let (_place, copy, lock) = Place::new("passing")?;
        let first = hold_place(open_lock_file(&lock)?, &copy, &lock)?;
        // A child process started at that moment holds a copy of the first creation's lock
        // file, and of its lock, until it starts its own program.
        let passing = first.try_clone()?;
        // A second creation opens the lock file; the first ends before it takes the lock.
        let opened = open_lock_file(&lock)?;
        let_go(first, &lock);
        let second = hold_place(opened, &copy, &lock)?;
        let named = std::fs::File::open(&lock)?;
        assert_eq!(identity(&second)?, identity(&named)?);
        drop(passing);
        Ok(())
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

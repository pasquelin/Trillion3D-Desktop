//! Team work (docs/design/core.md §3.15, DEC-145): `project.create` prepares a project for
//! git, and `project.vcs.generate` does it again on an existing one, changing only what is
//! missing, so that doing it twice changes nothing.
//!
//! - `.gitignore`: what is rebuilt or belongs to one person (`project.vcs.ignore_patterns`);
//! - `.gitattributes`: text kept with LF line ends; the scene documents and the settings
//!   files tied to the merge driver `t3dd`; the heavy files in Git LFS and lockable
//!   (`project.vcs.lfs_patterns`). Text is never locked;
//! - in the local configuration of the repository, the merge driver, which calls
//!   `t3dd merge-driver`; a repository made when there is none; Git LFS installed in it.
//!
//! The version control system is reached through [`VersionProvider`], which git implements
//! first by its program ([`GitProgram`], `project.vcs.program`); other tools come later.
//! Git LFS missing: the rest is done, and the answer says so (`project.vcs_lfs_missing`).
//! All of this is input and output of a tool, never of a running host.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use t3dd_base::{EngineError, MessageTemplate};

use crate::codes;
use crate::error::{fail, path, read_optional_text, text};
use crate::programs::run;
use crate::writer::ProjectWriter;

/// The program of the version control system when none is given: git, found on the search
/// path (`project.vcs.program`).
pub const DEFAULT_VCS_PROGRAM: &str = "git";

/// The default of `project.vcs.prepare`: a project is ready for a team from its creation
/// (decision of the maintainer, DEC-145).
pub const DEFAULT_VCS_PREPARE: bool = true;

/// The default of `project.vcs.lfs_patterns`: the heavy formats that do not merge line by
/// line, never a text. A module adds its own (P4).
pub const DEFAULT_LFS_PATTERNS: [&str; 18] = [
    // Images.
    "*.png", "*.jpg", "*.exr", "*.hdr", "*.tga", "*.psd", "*.ktx2", "*.dds",
    // Sounds.
    "*.wav", "*.flac", "*.ogg", // Videos.
    "*.mp4", "*.mov", // Meshes and binary scenes of other tools.
    "*.fbx", "*.glb", "*.blend", "*.usdc", "*.usdz",
];

/// The default of `project.vcs.ignore_patterns`: the local state of each person, under
/// `.t3dd/` (the editor's state, the schemas written there); the build directory; the
/// temporary files of the writes that lose nothing. The cooking cache (P4) and the caches of
/// shaders and pipelines (P2) join it with their work packages.
pub const DEFAULT_IGNORE_PATTERNS: [&str; 3] = [".t3dd/", "target/", "*.t3dd-writing"];

/// The documents a merge driver of the engine merges: the scenes, as one file or as a
/// directory of parts, and the settings files (docs/design/core.md §3.15).
pub const MERGED_DOCUMENT_PATTERNS: [&str; 3] =
    ["*.scene.toml", "*.scene/**/*.toml", "settings/**/*.toml"];

/// The name of the merge driver of the engine.
pub const MERGE_DRIVER_NAME: &str = "t3dd";

/// What the merge driver runs: the tool, with the ancestor, ours, theirs and the path.
pub const MERGE_DRIVER_COMMAND: &str = "t3dd merge-driver %O %A %B %P";

/// What the merge driver is called in the configuration of the repository.
const MERGE_DRIVER_DESCRIPTION: &str = "scenes and settings of the engine";

/// The file of the ignored paths, at the root of the project.
pub const IGNORE_FILE: &str = ".gitignore";

/// The file of the attributes, at the root of the project.
pub const ATTRIBUTES_FILE: &str = ".gitattributes";

/// The first line of a file this crate writes from nothing.
const WRITTEN_FILE_HEADER: &str =
    "# Written by `t3dd project.vcs.generate`: the lines it does not know are kept.";

/// The attributes of every file: text found by git, kept with LF line ends.
const TEXT_ATTRIBUTES: &str = "* text=auto eol=lf";

/// The attributes of a document of the merge driver, after its pattern.
const MERGED_DOCUMENT_ATTRIBUTES: &str = "eol=lf";

/// The attributes of a heavy file, after its pattern: in Git LFS, never merged as text,
/// lockable.
const LFS_ATTRIBUTES: &str = "filter=lfs diff=lfs merge=lfs -text lockable";

/// The values of the settings of the preparation for git (`project.vcs.*`), declared by the
/// `t3dd` tool with the defaults of this module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VcsSettings {
    /// `project.vcs.prepare`: whether `project.create` prepares the project for git.
    pub prepare: bool,
    /// `project.vcs.program`: the program of git.
    pub program: PathBuf,
    /// `project.vcs.lfs_patterns`: the heavy files, in Git LFS.
    pub lfs_patterns: Vec<String>,
    /// `project.vcs.ignore_patterns`: the paths git ignores.
    pub ignore_patterns: Vec<String>,
}

impl Default for VcsSettings {
    fn default() -> Self {
        Self {
            prepare: DEFAULT_VCS_PREPARE,
            program: PathBuf::from(DEFAULT_VCS_PROGRAM),
            lfs_patterns: DEFAULT_LFS_PATTERNS.map(String::from).into(),
            ignore_patterns: DEFAULT_IGNORE_PATTERNS.map(String::from).into(),
        }
    }
}

/// A merge driver to register in the local configuration of a repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeDriver {
    /// Its name, as `.gitattributes` writes `merge=<name>`.
    pub name: String,
    /// What it is called.
    pub description: String,
    /// What it runs.
    pub command: String,
}

/// What the repository of a project should have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VcsPlan {
    /// The merge drivers to register.
    pub merge_drivers: Vec<MergeDriver>,
    /// Whether the heavy files go to Git LFS, which must then be installed in the
    /// repository.
    pub lfs: bool,
}

/// Where Git LFS stands after a preparation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LfsState {
    /// Not asked by the plan.
    NotWanted,
    /// Installed in the repository by this preparation.
    Installed,
    /// Already installed in the repository.
    AlreadyInstalled,
    /// Not installed on the machine: the heavy files are not yet stored apart.
    Missing,
}

/// What a version provider found in a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VcsStatus {
    /// Whether the project is in a repository.
    pub repository: bool,
    /// Whether Git LFS is installed on the machine.
    pub lfs_available: bool,
    /// Whether Git LFS is installed in the repository.
    pub lfs_in_repository: bool,
    /// The merge drivers registered in the local configuration, by name, with what each
    /// runs.
    pub merge_drivers: Vec<(String, String)>,
}

/// What a version provider did.
#[derive(Clone, Debug, PartialEq)]
pub struct VcsReport {
    /// Whether a repository was made.
    pub repository_created: bool,
    /// The keys of the local configuration set.
    pub configuration_set: Vec<String>,
    /// Git LFS.
    pub lfs: LfsState,
    /// What was not done, with its reason, the rest being done: Git LFS missing.
    pub warnings: Vec<EngineError>,
}

/// A version control system, reached by its program: git first, other tools later.
pub trait VersionProvider {
    /// What the project at `root` has.
    fn status(&self, root: &Path) -> Result<VcsStatus, EngineError>;
    /// Gives the project at `root` what `plan` asks and it lacks; in a dry run, says what it
    /// would do and does nothing. Doing it twice changes nothing the second time.
    fn prepare(&self, root: &Path, plan: &VcsPlan, dry_run: bool)
    -> Result<VcsReport, EngineError>;
}

/// Git, run as the system's program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitProgram {
    /// The program (`project.vcs.program`).
    pub program: PathBuf,
    /// The search path given to the program, and through it to the programs it runs (Git
    /// LFS among them); the tool's own when none.
    pub search_path: Option<OsString>,
}

impl GitProgram {
    /// Git, from the settings.
    pub fn new(settings: &VcsSettings) -> Self {
        Self {
            program: settings.program.clone(),
            search_path: None,
        }
    }

    /// The command of git in `root`.
    fn command(&self, root: &Path) -> Command {
        let mut command = Command::new(&self.program);
        command.current_dir(root);
        if let Some(search_path) = &self.search_path {
            command.env("PATH", search_path);
        }
        command
    }

    /// Runs git with `arguments` in `root`; gives what it printed when it succeeded, and
    /// `None` when it said no. Git missing is an error.
    fn ask(&self, root: &Path, arguments: &[&str]) -> Result<Option<String>, EngineError> {
        let output = self
            .command(root)
            .args(arguments)
            .output()
            .map_err(|error| program_failed(&self.program, arguments, &error.to_string()))?;
        Ok(output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned()))
    }

    /// Runs git with `arguments` in `root`, which must succeed.
    fn act(&self, root: &Path, arguments: &[&str]) -> Result<(), EngineError> {
        let mut command = self.command(root);
        command.args(arguments);
        run(&mut command, &self.program).map(|_| ())
    }
}

/// The keys of the local configuration a preparation reads, in one run of git: those of
/// the merge drivers, and the filter Git LFS sets when it is installed in the repository.
const PREPARED_KEYS: &str = r"^(merge\..*\.(name|driver)|filter\.lfs\.clean)$";

/// The key Git LFS sets in a repository it is installed in.
const LFS_FILTER_KEY: &str = "filter.lfs.clean";

/// The key of the local configuration of the merge driver `name`.
fn driver_key(name: &str, field: &str) -> String {
    format!("merge.{name}.{field}")
}

impl GitProgram {
    /// What the project at `root` has, with the keys of [`PREPARED_KEYS`] its repository
    /// sets, as git lists them: a key set twice is listed twice, the last one counting.
    fn inspect(&self, root: &Path) -> Result<(VcsStatus, Vec<(String, String)>), EngineError> {
        let repository = self
            .ask(root, &["rev-parse", "--is-inside-work-tree"])?
            .is_some_and(|said| said == "true");
        let lfs_available = self.ask(root, &["lfs", "version"])?.is_some();
        let mut configuration = Vec::new();
        if repository
            && let Some(listed) =
                self.ask(root, &["config", "--local", "--get-regexp", PREPARED_KEYS])?
        {
            configuration.extend(listed.lines().map(|line| {
                let (key, value) = line.split_once(' ').unwrap_or((line, ""));
                (key.to_owned(), value.to_owned())
            }));
        }
        let lfs_in_repository = configuration.iter().any(|(key, _)| key == LFS_FILTER_KEY);
        let merge_drivers = configuration
            .iter()
            .filter_map(|(key, command)| {
                let name = key.strip_prefix("merge.")?.strip_suffix(".driver")?;
                Some((name.to_owned(), command.clone()))
            })
            .collect();
        let status = VcsStatus {
            repository,
            lfs_available,
            lfs_in_repository,
            merge_drivers,
        };
        Ok((status, configuration))
    }
}

impl VersionProvider for GitProgram {
    fn status(&self, root: &Path) -> Result<VcsStatus, EngineError> {
        self.inspect(root).map(|(status, _)| status)
    }

    fn prepare(
        &self,
        root: &Path,
        plan: &VcsPlan,
        dry_run: bool,
    ) -> Result<VcsReport, EngineError> {
        let (status, configuration) = self.inspect(root)?;
        let mut report = VcsReport {
            repository_created: !status.repository,
            configuration_set: Vec::new(),
            lfs: LfsState::NotWanted,
            warnings: Vec::new(),
        };
        if !status.repository && !dry_run {
            self.act(root, &["init", "--quiet"])?;
        }
        for driver in &plan.merge_drivers {
            for (field, wanted) in [("name", &driver.description), ("driver", &driver.command)] {
                let key = driver_key(&driver.name, field);
                let current = configuration
                    .iter()
                    .rev()
                    .find(|(known, _)| *known == key)
                    .map(|(_, value)| value);
                if current != Some(wanted) {
                    if !dry_run {
                        self.act(root, &["config", "--local", &key, wanted])?;
                    }
                    report.configuration_set.push(key);
                }
            }
        }
        if plan.lfs {
            report.lfs = if !status.lfs_available {
                report.warnings.push(lfs_missing());
                LfsState::Missing
            } else if status.lfs_in_repository {
                LfsState::AlreadyInstalled
            } else {
                if !dry_run {
                    self.act(root, &["lfs", "install", "--local"])?;
                }
                LfsState::Installed
            };
        }
        Ok(report)
    }
}

static PROGRAM_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "`{program} {arguments}` failed: {reason}",
    &["program", "arguments", "reason"],
    Some("install git, or name its program in `project.vcs.program`"),
    None,
);

/// Git could not run.
fn program_failed(program: &Path, arguments: &[&str], reason: &str) -> EngineError {
    fail(
        codes::PROGRAM_FAILED,
        &PROGRAM_TEMPLATE,
        vec![
            ("program", path(program)),
            ("arguments", text(arguments.join(" "))),
            ("reason", text(reason)),
        ],
    )
}

static LFS_MISSING_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "Git LFS is not installed: the rest is done, but the heavy files are not stored apart and cannot be locked",
    &[],
    Some(
        "install Git LFS (https://git-lfs.com), run `git lfs install`, then prepare the project again",
    ),
    Some("project.vcs.generate"),
);

/// Git LFS is not installed.
fn lfs_missing() -> EngineError {
    fail(codes::VCS_LFS_MISSING, &LFS_MISSING_TEMPLATE, Vec::new())
}

/// The lines each file of the preparation must hold.
fn wanted_lines(settings: &VcsSettings) -> [(&'static str, Vec<String>); 2] {
    let mut attributes = vec![TEXT_ATTRIBUTES.to_owned()];
    attributes.extend(MERGED_DOCUMENT_PATTERNS.iter().map(|pattern| {
        format!("{pattern} merge={MERGE_DRIVER_NAME} {MERGED_DOCUMENT_ATTRIBUTES}")
    }));
    attributes.extend(
        settings
            .lfs_patterns
            .iter()
            .map(|pattern| format!("{pattern} {LFS_ATTRIBUTES}")),
    );
    [
        (IGNORE_FILE, settings.ignore_patterns.clone()),
        (ATTRIBUTES_FILE, attributes),
    ]
}

/// The plan of the repository: the merge driver of the engine, and Git LFS when there are
/// heavy files to put there.
fn plan(settings: &VcsSettings) -> VcsPlan {
    VcsPlan {
        merge_drivers: vec![MergeDriver {
            name: MERGE_DRIVER_NAME.to_owned(),
            description: MERGE_DRIVER_DESCRIPTION.to_owned(),
            command: MERGE_DRIVER_COMMAND.to_owned(),
        }],
        lfs: !settings.lfs_patterns.is_empty(),
    }
}

/// Each of `wanted` the text `current` (none when the file is missing) does not hold as a
/// line, the spaces around a line not counting.
fn lacking<'w>(current: Option<&str>, wanted: &'w [String]) -> impl Iterator<Item = &'w String> {
    wanted.iter().filter(move |line| {
        !current.is_some_and(|text| text.lines().any(|known| known.trim() == line.trim()))
    })
}

/// The text `current` (none when the file is missing) with each of `wanted` it lacks added
/// at its end; none when it lacks nothing.
fn completed(current: Option<&str>, wanted: &[String]) -> Option<String> {
    let missing: Vec<&String> = lacking(current, wanted).collect();
    if missing.is_empty() && current.is_some() {
        return None;
    }
    let mut text = match current {
        Some(text) => text.to_owned(),
        None => format!("{WRITTEN_FILE_HEADER}\n"),
    };
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for line in missing {
        text.push_str(line);
        text.push('\n');
    }
    Some(text)
}

/// What `project.vcs.generate` did, or would do in a dry run.
#[derive(Clone, Debug, PartialEq)]
pub struct VcsGenerateReport {
    /// Whether nothing was written.
    pub dry_run: bool,
    /// The files written or changed.
    pub files: Vec<PathBuf>,
    /// What the version provider did.
    pub repository: VcsReport,
}

impl VcsGenerateReport {
    /// Whether the project lacked nothing.
    pub fn changed_nothing(&self) -> bool {
        self.files.is_empty()
            && !self.repository.repository_created
            && self.repository.configuration_set.is_empty()
            && self.repository.lfs != LfsState::Installed
    }
}

/// `project.vcs.generate`: prepares the project at `root` for git, changing only what it
/// lacks.
pub fn vcs_generate(
    root: &Path,
    settings: &VcsSettings,
    provider: &dyn VersionProvider,
    dry_run: bool,
    writer: &mut dyn ProjectWriter,
) -> Result<VcsGenerateReport, EngineError> {
    let mut files = Vec::new();
    for (file, wanted) in wanted_lines(settings) {
        let at = root.join(file);
        if let Some(text) = completed(read_optional_text(&at)?.as_deref(), &wanted) {
            if !dry_run {
                writer.replace_file(&at, text.as_bytes())?;
            }
            files.push(at);
        }
    }
    let repository = provider.prepare(root, &plan(settings), dry_run)?;
    Ok(VcsGenerateReport {
        dry_run,
        files,
        repository,
    })
}

/// What `project.vcs.status` found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VcsStatusReport {
    /// What the version provider found.
    pub status: VcsStatus,
    /// Whether the merge driver of the engine is registered, running what it should.
    pub merge_driver_registered: bool,
    /// Each line a file of the preparation lacks, as `<file>: <line>`.
    pub missing_lines: Vec<String>,
}

impl VcsStatusReport {
    /// Whether `project.vcs.generate` would change nothing.
    pub fn is_ready(&self) -> bool {
        self.status.repository
            && self.merge_driver_registered
            && self.missing_lines.is_empty()
            && (self.status.lfs_in_repository || !self.status.lfs_available)
    }
}

/// `project.vcs.status`: what the project at `root` has of its preparation for git, and
/// what it lacks.
pub fn vcs_status(
    root: &Path,
    settings: &VcsSettings,
    provider: &dyn VersionProvider,
) -> Result<VcsStatusReport, EngineError> {
    let status = provider.status(root)?;
    let mut missing_lines = Vec::new();
    for (file, wanted) in wanted_lines(settings) {
        let current = read_optional_text(&root.join(file))?;
        missing_lines
            .extend(lacking(current.as_deref(), &wanted).map(|line| format!("{file}: {line}")));
    }
    let merge_driver_registered = status
        .merge_drivers
        .iter()
        .any(|(name, command)| name == MERGE_DRIVER_NAME && command == MERGE_DRIVER_COMMAND);
    Ok(VcsStatusReport {
        status,
        merge_driver_registered,
        missing_lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_gain_only_their_missing_lines() {
        let wanted = vec![String::from("target/"), String::from(".t3dd/")];
        let made = completed(None, &wanted);
        assert_eq!(
            made.as_deref(),
            Some(
                "# Written by `t3dd project.vcs.generate`: the lines it does not know are kept.\ntarget/\n.t3dd/\n"
            )
        );
        assert_eq!(completed(made.as_deref(), &wanted), None);
        assert_eq!(
            completed(Some("/build\n  target/"), &wanted).as_deref(),
            Some("/build\n  target/\n.t3dd/\n")
        );
    }

    #[test]
    fn attributes_tie_documents_to_the_driver_and_heavy_files_to_lfs() {
        let [(ignore, ignored), (attributes, lines)] = wanted_lines(&VcsSettings::default());
        assert_eq!((ignore, attributes), (IGNORE_FILE, ATTRIBUTES_FILE));
        assert!(ignored.iter().any(|line| line == ".t3dd/"));
        assert!(lines.contains(&String::from("* text=auto eol=lf")));
        assert!(lines.contains(&String::from("*.scene.toml merge=t3dd eol=lf")));
        assert!(lines.contains(&String::from(
            "*.png filter=lfs diff=lfs merge=lfs -text lockable"
        )));
        // Text is never locked.
        assert!(
            lines
                .iter()
                .filter(|line| line.contains("lockable"))
                .all(|line| !line.contains(".toml") && !line.contains(".rs"))
        );
    }
}

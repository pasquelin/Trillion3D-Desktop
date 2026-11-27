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

use std::borrow::Cow;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use t3dd_base::{EngineError, MessageTemplate};
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::{CombinationError, SettingList, SettingSetValue, Settings};

use crate::codes;
use crate::error::{fail, path, read_optional_text, text, texts};
use crate::programs::{finished, program_failed};
use crate::settings::name_of;
use crate::writer::ProjectWriter;

/// Fixed (format): the documents a merge driver of the engine merges, wherever they are in
/// the project: the scenes, as one file or as a directory of parts, and the settings files
/// at the root (docs/design/core.md §3.15), the documents of the engine's formats that merge
/// field by field. A pattern of `.gitattributes` with a `/` in it is read from the root;
/// `**/` lets the directory of parts be anywhere.
pub const MERGED_DOCUMENT_PATTERNS: [&str; 3] =
    ["*.scene.toml", "**/*.scene/**/*.toml", "settings/**/*.toml"];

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

/// The first line of a file this crate writes from nothing, after [`COMMENT_MARK`].
const WRITTEN_FILE_HEADER: &str =
    " Written by `t3dd project.vcs.generate`: the lines it does not know are kept.";

/// The attributes of every file: text found by git, kept with LF line ends.
const TEXT_ATTRIBUTES: &str = "* text=auto eol=lf";

/// The attributes of a document of the merge driver, after its pattern.
const MERGED_DOCUMENT_ATTRIBUTES: &str = "eol=lf";

/// The attributes of a heavy file, after its pattern: in Git LFS, never merged as text,
/// lockable.
const LFS_ATTRIBUTES: &str = "filter=lfs diff=lfs merge=lfs -text lockable";

/// The list of patterns `patterns`, as a setting holds it.
fn pattern_list(patterns: &[&str]) -> SettingList<String> {
    let owned: Vec<String> = patterns
        .iter()
        .map(|pattern| (*pattern).to_owned())
        .collect();
    SettingList::of(&owned)
}

/// `project.vcs.lfs_patterns`, as a refusal of the check of the set names it.
const LFS_PATTERNS_SETTING: &[&str] = &[name_of(VcsSettings::LFS_PATTERNS)];

/// `project.vcs.ignore_patterns`, as a refusal of the check of the set names it.
const IGNORE_PATTERNS_SETTING: &[&str] = &[name_of(VcsSettings::IGNORE_PATTERNS)];

/// The form of a heavy pattern, said by its refusals.
const PATTERN_FORM: &str = "each pattern holds on one line, without a control character, and is \
never empty: it is copied into .gitattributes, where a line end would add lines and an empty \
pattern would make the attributes after it a pattern";

/// The form of a path git ignores, said by its refusals: the reason of `.gitignore`.
const IGNORE_PATTERN_FORM: &str = "each path holds on one line, without a control character, and \
is never empty: it is copied into .gitignore, where a line end would add lines and an empty \
line ignores nothing";

/// Whether `pattern` can be written as a pattern of a line: not empty, on one line, without
/// a control character.
fn is_pattern_line(pattern: &str) -> bool {
    !pattern.is_empty() && !pattern.chars().any(char::is_control)
}

/// What starts a comment of `.gitattributes` and of `.gitignore`: a heavy pattern that
/// starts with it is written in the quoted form, which git reads as a pattern
/// (`git check-attr`, git 2.54); a path git ignores that starts with it is refused, since
/// `.gitignore` has no quoted form.
const COMMENT_MARK: char = '#';

/// What escapes a character in a pattern of git: in a quoted pattern of `.gitattributes`,
/// and in a line of `.gitignore`, the last space among them (`gitattributes(5)`,
/// `gitignore(5)`, git 2.54).
const GIT_ESCAPE: char = '\\';

/// What starts a negative pattern, which git ignores in its attributes, quoted or not
/// (`gitattributes(5)`; `git check-attr`, git 2.54).
const NEGATIVE_MARK: char = '!';

/// What starts the definition of a macro of attributes, which git reads so, quoted or not
/// (`gitattributes(5)`; `git check-attr`, git 2.54).
const MACRO_MARK: &str = "[attr]";

/// Why a heavy pattern git would read as something else than a pattern is refused.
const HEAVY_PATTERN_MARKS: &str = "a heavy pattern never starts with ! (a negative pattern, \
which git ignores in its attributes) nor with [attr] (the definition of a macro of \
attributes), even quoted: write \\! or \\[ to mean the character itself";

/// Why a path git ignores that git would read as something else than a pattern is refused:
/// `.gitignore` has no quoted form.
const IGNORE_PATTERN_MARKS: &str = "a path git ignores never starts with # (a comment of \
.gitignore) and never ends with a space (git drops it, and a path of spaces only becomes a \
blank line): write \\# to mean the character itself, and \\ before a last space to keep it";

/// What `.gitignore` drops at the end of a line, unless escaped (`gitignore(5)`, git 2.54):
/// the space that ends a pattern of `.gitattributes`.
const TRAILING_SPACE: char = PATTERN_END;

/// Whether the path git ignores `pattern`, once written, is read by git as written: a
/// pattern of a line that does not start with the mark of a comment and does not end with a
/// space git drops. Git reads the backslashes by pairs: a last space is kept only behind an
/// odd count of them (docs/design/core.md, amendment 24, point 41).
fn is_ignore_pattern(pattern: &str) -> bool {
    is_pattern_line(pattern)
        && !pattern.starts_with(COMMENT_MARK)
        && pattern.strip_suffix(TRAILING_SPACE).is_none_or(|rest| {
            rest.chars()
                .rev()
                .take_while(|character| *character == GIT_ESCAPE)
                .fold(false, |odd, _| !odd)
        })
}

/// Whether the heavy pattern `pattern`, once written, is read by git as a pattern: a pattern
/// of a line that does not start with the mark of a negative pattern or of a macro.
fn is_heavy_pattern(pattern: &str) -> bool {
    is_pattern_line(pattern)
        && !pattern.starts_with(NEGATIVE_MARK)
        && !pattern.starts_with(MACRO_MARK)
}

/// What opens and closes a pattern of `.gitattributes` quoted in the manner of C, as git
/// reads a pattern that starts with it.
const PATTERN_QUOTE: char = '"';

/// What ends a pattern of `.gitattributes`, unless the pattern is quoted.
const PATTERN_END: char = ' ';

/// What separates a key from its value in a line of `git config --get-regexp`
/// (`git-config(1)`, git 2.54): the space that ends a pattern of `.gitattributes`.
const CONFIG_SEPARATOR: char = PATTERN_END;

/// `pattern` as `.gitattributes` reads it: as it is, or, only where git needs it (a space,
/// which ends a pattern, or a double quote or the mark of a comment at its head), between
/// double quotes, the quote and the backslash escaped in the manner of C (git reads a
/// pattern that starts with a double quote so, `gitattributes(5)`, git 2.54;
/// docs/design/core.md, amendment 24, point 40). A backslash or a double quote elsewhere is
/// read as it is: such a pattern is written as before. A pattern holds no control character:
/// none other needs an escape.
fn attribute_pattern(pattern: &str) -> Cow<'_, str> {
    if !pattern.contains(PATTERN_END)
        && !pattern.starts_with(PATTERN_QUOTE)
        && !pattern.starts_with(COMMENT_MARK)
    {
        return Cow::Borrowed(pattern);
    }
    let mut quoted = String::with_capacity(pattern.len());
    quoted.push(PATTERN_QUOTE);
    for character in pattern.chars() {
        if character == PATTERN_QUOTE || character == GIT_ESCAPE {
            quoted.push(GIT_ESCAPE);
        }
        quoted.push(character);
    }
    quoted.push(PATTERN_QUOTE);
    Cow::Owned(quoted)
}

/// The check of the set (REG-6, docs/design/core.md, amendment 24, points 34 (e), 38 (c)
/// and 39 (b)): each pattern of git holds on one line, and is never empty; each is read by
/// git as a pattern.
fn patterns_hold_on_one_line(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    match value_as::<VcsSettings>(set) {
        Some(settings) => settings.pattern_fault().map_or(Ok(()), Err),
        None => Ok(()),
    }
}

static PATTERN_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "{settings}: {reason}",
    &["settings", "reason"],
    Some("write each pattern as git reads a pattern"),
    None,
);

/// The settings of the preparation for git (`project.vcs.*`), declared here (docs/design/core.md
/// §9, amendment 24, point 13); the `t3dd` tool inscribes them.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "project.vcs_settings", version = 1, default)]
#[settings(domain = "project.vcs", group = none, check = patterns_hold_on_one_line)]
pub struct VcsSettings {
    /// Whether `project.create` prepares the project for git, unless the command says
    /// otherwise.
    #[setting(default = true, machine = none,
              origin = "reasoning: decision of the maintainer: a project is ready for a team \
                        from its creation; off for a project that does not use git (DEC-145)",
              sources = "user, session", writer = author)]
    pub prepare: bool,

    /// The program of git: a path, or a name found on the search path.
    #[setting(default = String::from("git"), machine = none,
              origin = "reasoning: the program of the system, found on the search path \
                        (DEC-145)",
              sources = "user, session", writer = author)]
    pub program: String,

    /// The heavy files, kept in Git LFS and lockable: the formats that do not merge line by
    /// line, never a text. A module adds its own (P4).
    #[setting(default = pattern_list(&[
                  // Images.
                  "*.png", "*.jpg", "*.exr", "*.hdr", "*.tga", "*.psd", "*.ktx2", "*.dds",
                  // Sounds.
                  "*.wav", "*.flac", "*.ogg",
                  // Videos.
                  "*.mp4", "*.mov",
                  // Meshes and binary scenes of other tools.
                  "*.fbx", "*.glb", "*.blend", "*.usdc", "*.usdz",
              ]),
              machine = none,
              origin = "reasoning: what does not merge line by line; never a text (DEC-145)",
              sources = "project", writer = author)]
    pub lfs_patterns: SettingList<String>,

    /// The paths git ignores: the local state of each person, under `.t3dd/` (the editor's
    /// state, the schemas written there); the build directory; the temporary files of the
    /// writes that lose nothing. The cooking cache (P4) and the caches of shaders and
    /// pipelines (P2) join it with their work packages.
    #[setting(default = pattern_list(&[".t3dd/", "target/", "*.t3dd-writing"]),
              machine = none,
              origin = "reasoning: what is rebuilt or belongs to one person \
                        (docs/design/core.md, amendment 14, point 8)",
              sources = "project", writer = author)]
    pub ignore_patterns: SettingList<String>,
}

impl VcsSettings {
    /// The first fault of a list of patterns, as the check of the set refuses it: a pattern
    /// empty or of more than one line, or a heavy pattern git would not read as a pattern.
    fn pattern_fault(&self) -> Option<CombinationError> {
        let fault = |patterns: &SettingList<String>, well_formed: fn(&str) -> bool| {
            !patterns
                .values()
                .iter()
                .all(|pattern| pattern.as_text().is_some_and(well_formed))
        };
        let (settings, reason) = if fault(&self.lfs_patterns, is_pattern_line) {
            (LFS_PATTERNS_SETTING, PATTERN_FORM)
        } else if fault(&self.lfs_patterns, is_heavy_pattern) {
            (LFS_PATTERNS_SETTING, HEAVY_PATTERN_MARKS)
        } else if fault(&self.ignore_patterns, is_pattern_line) {
            (IGNORE_PATTERNS_SETTING, IGNORE_PATTERN_FORM)
        } else if fault(&self.ignore_patterns, is_ignore_pattern) {
            (IGNORE_PATTERNS_SETTING, IGNORE_PATTERN_MARKS)
        } else {
            return None;
        };
        Some(CombinationError { settings, reason })
    }

    /// Refuses, as the check of the set does, a pattern of git empty or of more than one line,
    /// or a heavy pattern git would not read as a pattern, for code that hands these values in
    /// without a registry: nothing is written with it.
    pub fn check(&self) -> Result<(), EngineError> {
        match self.pattern_fault() {
            None => Ok(()),
            Some(fault) => Err(fail(
                t3dd_settings::codes::INVALID_COMBINATION,
                &PATTERN_TEMPLATE,
                vec![
                    ("settings", texts(fault.settings)),
                    ("reason", text(fault.reason)),
                ],
            )),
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
    /// On the machine, but it could not install itself in the repository (a hook of another
    /// tool is there).
    NotInstalled,
}

/// What a version provider found in a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VcsStatus {
    /// Whether the project is in a repository: its own, or one that holds it. A project in
    /// no repository gets one (`git init`); a project in a repository that holds it has its
    /// files tracked there, so the merge driver and Git LFS are given to that repository,
    /// where its attributes are read.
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
    /// What the project had before: the one inspection of the repository a preparation
    /// makes, which a dry run gives `project.vcs.status`.
    pub status: VcsStatus,
    /// Whether a repository was made.
    pub repository_created: bool,
    /// The keys of the local configuration set.
    pub configuration_set: Vec<String>,
    /// Git LFS.
    pub lfs: LfsState,
    /// What was not done, with its reason, the rest being done: Git LFS missing, or
    /// unable to install itself in the repository.
    pub warnings: Vec<EngineError>,
}

/// A version control system, reached by its program: git first, other tools later.
pub trait VersionProvider {
    /// What the project at `root` has.
    fn status(&self, root: &Path) -> Result<VcsStatus, EngineError>;
    /// Gives the project at `root` what `plan` asks and it lacks; in a dry run, says what it
    /// would do and does nothing. Doing it twice changes nothing the second time. The
    /// report holds what the project had, read once.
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
            program: PathBuf::from(&settings.program),
            search_path: None,
        }
    }

    /// Git in the project at `root`.
    fn at<'g>(&'g self, root: &'g Path) -> Git<'g> {
        Git {
            program: self,
            root,
        }
    }
}

/// Fixed (standard): the variables of the environment that send git to another repository
/// than the one of the folder it runs in, or change how it reads it: those
/// `git rev-parse --local-env-vars` prints (git 2.54), which git itself clears when it moves
/// to another repository. A hook of another repository, or the tool's own environment, may
/// set them; each run of git here goes without them.
const REPOSITORY_VARIABLES: [&str; 15] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_OBJECT_DIRECTORY",
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_GRAFT_FILE",
    "GIT_INDEX_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_REPLACE_REF_BASE",
    "GIT_PREFIX",
    "GIT_SHALLOW_FILE",
    "GIT_COMMON_DIR",
];

/// Git run in one project.
struct Git<'g> {
    program: &'g GitProgram,
    root: &'g Path,
}

impl Git<'_> {
    /// The command of git in the project.
    fn command(&self) -> Command {
        let mut command = Command::new(&self.program.program);
        command.current_dir(self.root);
        if let Some(search_path) = &self.program.search_path {
            command.env("PATH", search_path);
        }
        for variable in REPOSITORY_VARIABLES {
            command.env_remove(variable);
        }
        command
    }

    /// Runs git with `arguments` to its end. Git not found is an error of its own, which
    /// says to install it or to name its program; a folder of the project that does not
    /// exist, which the system reports the same way, is said as such.
    fn output(&self, arguments: &[&str]) -> Result<(Command, Output), EngineError> {
        let mut command = self.command();
        command.args(arguments);
        match command.output() {
            Ok(output) => Ok((command, output)),
            Err(_) if !self.root.is_dir() => Err(fail(
                codes::IO_FAILED,
                &NO_FOLDER_TEMPLATE,
                vec![("path", path(self.root))],
            )),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(fail(
                codes::VCS_PROGRAM_MISSING,
                &PROGRAM_MISSING_TEMPLATE,
                vec![
                    ("program", path(&self.program.program)),
                    ("reason", text(error.to_string())),
                ],
            )),
            Err(error) => Err(program_failed(
                &command,
                &self.program.program,
                error.to_string(),
            )),
        }
    }

    /// Runs git with `arguments`; gives what it printed when it succeeded, and `None` when
    /// it said no.
    fn ask(&self, arguments: &[&str]) -> Result<Option<String>, EngineError> {
        let (_, output) = self.output(arguments)?;
        Ok(output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned()))
    }

    /// Runs git with `arguments`, which must succeed.
    fn act(&self, arguments: &[&str]) -> Result<(), EngineError> {
        let (command, output) = self.output(arguments)?;
        finished(&command, &self.program.program, output).map(|_| ())
    }

    /// Whether the project is in a repository: its own, or one that holds it and does not
    /// ignore it. A project that the repository around it ignores is in none: it gets its
    /// own (docs/design/core.md, amendment 14, point 18).
    fn is_in_repository(&self) -> Result<bool, EngineError> {
        let Some(top) = self.ask(&["rev-parse", "--show-toplevel"])? else {
            return Ok(false);
        };
        let real = |at: &Path| at.canonicalize().ok();
        if real(Path::new(&top)).is_some_and(|top| Some(top) == real(self.root)) {
            return Ok(true);
        }
        // `check-ignore` says yes, with success, when the folder is ignored.
        Ok(self.ask(&["check-ignore", "--quiet", "."])?.is_none())
    }

    /// What the project has, with the keys of [`PREPARED_KEYS`] its repository sets, as git
    /// lists them: a key set twice is listed twice, the last one counting. Whether Git LFS
    /// is on the machine is asked only when `ask_lfs`.
    fn inspect(&self, ask_lfs: bool) -> Result<(VcsStatus, Vec<(String, String)>), EngineError> {
        let repository = self.is_in_repository()?;
        let lfs_available = ask_lfs && self.ask(&["lfs", "version"])?.is_some();
        let mut configuration = Vec::new();
        if repository
            && let Some(listed) = self.ask(&["config", "--local", "--get-regexp", PREPARED_KEYS])?
        {
            configuration.extend(listed.lines().map(|line| {
                let (key, value) = line.split_once(CONFIG_SEPARATOR).unwrap_or((line, ""));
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

/// The keys of the local configuration a preparation reads, in one run of git: those of
/// the merge drivers, and the filter Git LFS sets when it is installed in the repository.
const PREPARED_KEYS: &str = r"^(merge\..*\.(name|driver)|filter\.lfs\.clean)$";

/// The key Git LFS sets in a repository it is installed in.
const LFS_FILTER_KEY: &str = "filter.lfs.clean";

/// The key of the local configuration of the merge driver `name`.
fn driver_key(name: &str, field: &str) -> String {
    format!("merge.{name}.{field}")
}

impl VersionProvider for GitProgram {
    fn status(&self, root: &Path) -> Result<VcsStatus, EngineError> {
        self.at(root).inspect(true).map(|(status, _)| status)
    }

    fn prepare(
        &self,
        root: &Path,
        plan: &VcsPlan,
        dry_run: bool,
    ) -> Result<VcsReport, EngineError> {
        let git = self.at(root);
        // A dry run is how `project.vcs.status` asks: it says whether Git LFS is installed,
        // heavy files set or not.
        let (status, configuration) = git.inspect(plan.lfs || dry_run)?;
        let mut report = VcsReport {
            repository_created: !status.repository,
            status,
            configuration_set: Vec::new(),
            lfs: LfsState::NotWanted,
            warnings: Vec::new(),
        };
        if report.repository_created && !dry_run {
            git.act(&["init", "--quiet"])?;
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
                        git.act(&["config", "--local", "--replace-all", &key, wanted])?;
                    }
                    report.configuration_set.push(key);
                }
            }
        }
        if plan.lfs {
            report.lfs = if !report.status.lfs_available {
                report.warnings.push(fail(
                    codes::VCS_LFS_MISSING,
                    &LFS_MISSING_TEMPLATE,
                    Vec::new(),
                ));
                LfsState::Missing
            } else if report.status.lfs_in_repository {
                LfsState::AlreadyInstalled
            } else if dry_run {
                LfsState::Installed
            } else {
                match git.act(&["lfs", "install", "--local"]) {
                    Ok(()) => LfsState::Installed,
                    Err(error) => {
                        report.warnings.push(fail(
                            codes::VCS_LFS_INSTALL_FAILED,
                            &LFS_INSTALL_FAILED_TEMPLATE,
                            vec![("reason", text(error.to_string()))],
                        ));
                        LfsState::NotInstalled
                    }
                }
            };
        }
        Ok(report)
    }
}

static NO_FOLDER_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the folder of the project {path} does not exist",
    &["path"],
    Some("create the project first"),
    Some("project.create"),
);

static PROGRAM_MISSING_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "git cannot be started from {program}: {reason}",
    &["program", "reason"],
    Some("install git, or name its program in `project.vcs.program`, then prepare the project"),
    Some("project.vcs.generate"),
);

static LFS_INSTALL_FAILED_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "Git LFS could not install itself in the repository: {reason}; the rest is done",
    &["reason"],
    Some(
        "merge the hooks of the repository with those of Git LFS (`git lfs update --manual`), then prepare the project again",
    ),
    Some("project.vcs.generate"),
);

static LFS_MISSING_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "Git LFS is not installed: the rest is done, but the heavy files are not stored apart and cannot be locked",
    &[],
    Some(
        "install Git LFS (https://git-lfs.com), run `git lfs install`, then prepare the project again",
    ),
    Some("project.vcs.generate"),
);

/// Fixed (structure): the files a preparation for git writes: the ignored paths and the
/// attributes.
const PREPARED_FILES: usize = 2;

/// The lines each file of the preparation must hold: first those that must come before any
/// other (in `.gitattributes`, the last line that matches a file wins, so the line for every
/// file goes first, and a line of the project for some files after it still counts), then
/// the others.
fn wanted_lines(
    settings: &VcsSettings,
) -> [(&'static str, Vec<String>, Vec<String>); PREPARED_FILES] {
    let mut attributes: Vec<String> = MERGED_DOCUMENT_PATTERNS
        .iter()
        .map(|pattern| format!("{pattern} merge={MERGE_DRIVER_NAME} {MERGED_DOCUMENT_ATTRIBUTES}"))
        .collect();
    // Read in place: a typed item would be a copy of each pattern before its line.
    attributes.extend(
        settings
            .lfs_patterns
            .values()
            .iter()
            .filter_map(|pattern| pattern.as_text())
            .map(|pattern| format!("{} {LFS_ATTRIBUTES}", attribute_pattern(pattern))),
    );
    [
        (
            IGNORE_FILE,
            Vec::new(),
            settings.ignore_patterns.iter().collect(),
        ),
        (
            ATTRIBUTES_FILE,
            vec![TEXT_ATTRIBUTES.to_owned()],
            attributes,
        ),
    ]
}

/// The plan of the repository: the merge driver of the engine, and Git LFS when there are
/// heavy files to put there.
pub(crate) fn plan(settings: &VcsSettings) -> VcsPlan {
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

/// The text `current` (none when the file is missing) with each line of `head` it lacks
/// put before its own lines (after its first comments), and each of `tail` it lacks added
/// at its end; none when it lacks nothing.
fn completed(current: Option<&str>, head: &[String], tail: &[String]) -> Option<String> {
    let head_missing: Vec<&String> = lacking(current, head).collect();
    let tail_missing: Vec<&String> = lacking(current, tail).collect();
    if head_missing.is_empty() && tail_missing.is_empty() {
        return None;
    }
    let own = current.unwrap_or_default();
    // The comments the file opens with stay first.
    let opening: usize = own
        .split_inclusive('\n')
        .take_while(|line| line.trim_start().starts_with(COMMENT_MARK))
        .map(str::len)
        .sum();
    let mut text = String::with_capacity(own.len());
    if current.is_none() {
        text.push(COMMENT_MARK);
        text.push_str(WRITTEN_FILE_HEADER);
        text.push('\n');
    }
    text.push_str(&own[..opening]);
    // A file made of comments alone may end without its line end.
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for line in head_missing {
        text.push_str(line);
        text.push('\n');
    }
    text.push_str(&own[opening..]);
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for line in tail_missing {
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

/// Gives the files of the preparation of the project at `root` the lines they lack, through
/// `writer` unless in a dry run; adds to `files` each written, as it is, so that a caller
/// stopped by an error still knows them.
pub(crate) fn write_vcs_files(
    root: &Path,
    settings: &VcsSettings,
    dry_run: bool,
    writer: &mut dyn ProjectWriter,
    files: &mut Vec<PathBuf>,
) -> Result<(), EngineError> {
    for (file, head, tail) in wanted_lines(settings) {
        let at = root.join(file);
        if let Some(text) = completed(read_optional_text(&at)?.as_deref(), &head, &tail) {
            if !dry_run {
                writer.replace_file(&at, text.as_bytes())?;
            }
            files.push(at);
        }
    }
    Ok(())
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
    settings.check()?;
    let mut files = Vec::new();
    write_vcs_files(root, settings, dry_run, writer, &mut files)?;
    let repository = provider.prepare(root, &plan(settings), dry_run)?;
    Ok(VcsGenerateReport {
        dry_run,
        files,
        repository,
    })
}

/// What `project.vcs.status` found.
#[derive(Clone, Debug, PartialEq)]
pub struct VcsStatusReport {
    /// Whether the merge driver of the engine is registered, running what it should.
    pub merge_driver_registered: bool,
    /// Each line a file of the preparation lacks, as `<file>: <line>`.
    pub missing_lines: Vec<String>,
    /// What `project.vcs.generate` would do to the repository, from a dry run, with what
    /// the project has (`would_do.status`): one inspection of the repository.
    pub would_do: VcsReport,
}

impl VcsStatusReport {
    /// Whether `project.vcs.generate` would change nothing.
    pub fn is_ready(&self) -> bool {
        self.missing_lines.is_empty()
            && !self.would_do.repository_created
            && self.would_do.configuration_set.is_empty()
            && self.would_do.lfs != LfsState::Installed
    }
}

/// `project.vcs.status`: what the project at `root` has of its preparation for git, and
/// what it lacks.
pub fn vcs_status(
    root: &Path,
    settings: &VcsSettings,
    provider: &dyn VersionProvider,
) -> Result<VcsStatusReport, EngineError> {
    settings.check()?;
    let would_do = provider.prepare(root, &plan(settings), true)?;
    let mut missing_lines = Vec::new();
    for (file, head, tail) in wanted_lines(settings) {
        let current = read_optional_text(&root.join(file))?;
        missing_lines.extend(
            lacking(current.as_deref(), &head)
                .chain(lacking(current.as_deref(), &tail))
                .map(|line| format!("{file}: {line}")),
        );
    }
    let merge_driver_registered = would_do
        .status
        .merge_drivers
        .iter()
        .any(|(name, command)| name == MERGE_DRIVER_NAME && command == MERGE_DRIVER_COMMAND);
    Ok(VcsStatusReport {
        merge_driver_registered,
        missing_lines,
        would_do,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Notes the files it is asked to write, and writes none.
    #[derive(Default)]
    struct Noting(Vec<PathBuf>);

    impl ProjectWriter for Noting {
        fn replace_file(&mut self, path: &Path, _bytes: &[u8]) -> Result<(), EngineError> {
            self.0.push(path.to_path_buf());
            Ok(())
        }
    }

    /// A version control system that is never there.
    struct Absent;

    impl VersionProvider for Absent {
        fn status(&self, _root: &Path) -> Result<VcsStatus, EngineError> {
            Err(EngineError::new(
                codes::VCS_UNAVAILABLE,
                t3dd_base::message!("no version control system in the tests"),
            ))
        }

        fn prepare(
            &self,
            root: &Path,
            _plan: &VcsPlan,
            _dry_run: bool,
        ) -> Result<VcsReport, EngineError> {
            self.status(root).map(|status| VcsReport {
                status,
                repository_created: false,
                configuration_set: Vec::new(),
                lfs: LfsState::NotWanted,
                warnings: Vec::new(),
            })
        }
    }

    #[test]
    fn a_heavy_pattern_is_written_in_the_form_git_reads() {
        let settings = VcsSettings {
            lfs_patterns: pattern_list(&[
                "*.png",
                "my sketch.psd",
                "say \"hi\".wav",
                "\"quoted\".bin",
                "a\\b.bin",
                "\\!important.txt",
                "x\"y.bin",
            ]),
            ..VcsSettings::default()
        };
        let [_, (_, head, lines)] = wanted_lines(&settings);
        let heavy: Vec<&str> = lines
            .iter()
            .filter_map(|line| line.strip_suffix(LFS_ATTRIBUTES))
            .collect();
        // Between double quotes and escaped only where git needs it: a space, or a double
        // quote at the head; a backslash or a double quote elsewhere is written as it is.
        assert_eq!(
            heavy,
            [
                "*.png ",
                "\"my sketch.psd\" ",
                "\"say \\\"hi\\\".wav\" ",
                "\"\\\"quoted\\\".bin\" ",
                "a\\b.bin ",
                "\\!important.txt ",
                "x\"y.bin "
            ]
        );
        // A line written so before is in the file already: it is not added a second time.
        let before = format!(
            "{head}\n\\!important.txt {LFS_ATTRIBUTES}\n",
            head = head.join("\n")
        );
        let added = completed(Some(&before), &head, &lines).unwrap_or_default();
        assert_eq!(added.matches("important.txt").count(), 1, "{added}");
        // The patterns of today are written as before.
        let [_, (_, _, today)] = wanted_lines(&VcsSettings::default());
        assert!(today.contains(&String::from(
            "*.png filter=lfs diff=lfs merge=lfs -text lockable"
        )));
        // An empty pattern is refused, in either list.
        for settings in [
            VcsSettings {
                lfs_patterns: pattern_list(&["*.png", ""]),
                ..VcsSettings::default()
            },
            VcsSettings {
                ignore_patterns: pattern_list(&[""]),
                ..VcsSettings::default()
            },
        ] {
            assert_eq!(
                settings.check().map_err(|error| error.code),
                Err(t3dd_settings::codes::INVALID_COMBINATION)
            );
        }
    }

    #[test]
    fn a_heavy_pattern_git_would_not_read_as_a_pattern_is_quoted_or_refused() {
        // The mark of a comment: quoted, git reads it as a pattern.
        let comment = VcsSettings {
            lfs_patterns: pattern_list(&["#notes.bin"]),
            ..VcsSettings::default()
        };
        assert!(comment.check().is_ok());
        let [_, (_, _, lines)] = wanted_lines(&comment);
        assert!(lines.contains(&format!("\"#notes.bin\" {LFS_ATTRIBUTES}")));
        // A negative pattern and a macro: git reads them so even quoted, they are refused,
        // saying why and how to mean the character itself.
        for (pattern, said) in [("!draft.bin", "negative"), ("[attr]heavy", "macro")] {
            let refused = VcsSettings {
                lfs_patterns: pattern_list(&["*.png", pattern]),
                ..VcsSettings::default()
            }
            .check()
            .err();
            assert_eq!(
                refused.as_ref().map(|error| error.code),
                Some(t3dd_settings::codes::INVALID_COMBINATION)
            );
            assert!(
                refused.is_some_and(|error| {
                    let text = error.to_string();
                    text.contains(said) && text.contains("project.vcs.lfs_patterns")
                }),
                "{pattern}"
            );
        }
        // Escaped, they are patterns of the character itself, written as they are.
        let escaped = VcsSettings {
            lfs_patterns: pattern_list(&["\\!draft.bin", "\\[attr]heavy"]),
            ..VcsSettings::default()
        };
        assert!(escaped.check().is_ok());
        let [_, (_, _, lines)] = wanted_lines(&escaped);
        assert!(lines.contains(&format!("\\!draft.bin {LFS_ATTRIBUTES}")));
        // The paths git ignores keep their own rules: a negative pattern means something
        // there, and an escaped last space is kept; a comment, a last space git drops and a
        // line of spaces only, which .gitignore cannot quote, are refused. Git reads the
        // backslashes by pairs: behind two, the last space is not escaped; behind three, it is.
        let ignored = VcsSettings {
            ignore_patterns: pattern_list(&["!keep.bin", "\\#notes", "a b\\ ", "a\\\\\\ "]),
            ..VcsSettings::default()
        };
        assert!(ignored.check().is_ok());
        for pattern in ["#notes", "   ", "a b ", "a\\\\ "] {
            let refused = VcsSettings {
                ignore_patterns: pattern_list(&[pattern]),
                ..VcsSettings::default()
            }
            .check()
            .err();
            assert!(
                refused.is_some_and(|error| {
                    let text = error.to_string();
                    text.contains("comment") && text.contains("project.vcs.ignore_patterns")
                }),
                "{pattern:?}"
            );
        }
        // An empty path is refused with the reason of .gitignore, not that of the attributes.
        let empty = VcsSettings {
            ignore_patterns: pattern_list(&[""]),
            ..VcsSettings::default()
        }
        .check()
        .err();
        assert!(empty.is_some_and(|error| {
            let text = error.to_string();
            text.contains(".gitignore") && !text.contains("attributes")
        }));
    }

    #[test]
    fn a_pattern_of_more_than_one_line_is_refused_and_nothing_written() {
        assert!(VcsSettings::default().check().is_ok());
        let heavy = VcsSettings {
            lfs_patterns: pattern_list(&["*.png", "*.rs merge=binary\n*.toml"]),
            ..VcsSettings::default()
        };
        let ignored = VcsSettings {
            ignore_patterns: pattern_list(&["target/\r"]),
            ..VcsSettings::default()
        };
        for (settings, named) in [
            (&heavy, "project.vcs.lfs_patterns"),
            (&ignored, "project.vcs.ignore_patterns"),
        ] {
            // The check of the set refuses it at the write of the setting.
            let fault = patterns_hold_on_one_line(settings).err();
            assert_eq!(fault.map(|fault| fault.settings), Some(&[named][..]));
            // Without a registry, the preparation refuses it before writing anything.
            let mut writer = Noting::default();
            let refused =
                vcs_generate(Path::new("game"), settings, &Absent, false, &mut writer).err();
            assert_eq!(
                refused.as_ref().map(|error| error.code),
                Some(t3dd_settings::codes::INVALID_COMBINATION)
            );
            assert!(refused.is_some_and(|error| error.to_string().contains(named)));
            assert!(writer.0.is_empty(), "{:?}", writer.0);
            assert_eq!(
                vcs_status(Path::new("game"), settings, &Absent).map_err(|error| error.code),
                Err(t3dd_settings::codes::INVALID_COMBINATION)
            );
        }
    }

    #[test]
    fn files_gain_only_their_missing_lines() {
        let wanted = vec![String::from("target/"), String::from(".t3dd/")];
        let made = completed(None, &[], &wanted);
        assert_eq!(
            made.as_deref(),
            Some(
                "# Written by `t3dd project.vcs.generate`: the lines it does not know are kept.\ntarget/\n.t3dd/\n"
            )
        );
        assert_eq!(completed(made.as_deref(), &[], &wanted), None);
        assert_eq!(
            completed(Some("/build\n  target/"), &[], &wanted).as_deref(),
            Some("/build\n  target/\n.t3dd/\n")
        );
        // Nothing wanted, nothing written.
        assert_eq!(completed(None, &[], &[]), None);
    }

    #[test]
    fn a_file_of_comments_alone_keeps_its_last_line() {
        let head = vec![String::from("* text=auto eol=lf")];
        assert_eq!(
            completed(Some("# ours"), &head, &[]).as_deref(),
            Some("# ours\n* text=auto eol=lf\n")
        );
    }

    #[test]
    fn the_line_for_every_file_goes_first() {
        let head = vec![String::from("* text=auto eol=lf")];
        let tail = vec![String::from("*.png -text")];
        let written = completed(Some("# ours\n*.bat eol=crlf\n"), &head, &tail);
        assert_eq!(
            written.as_deref(),
            Some("# ours\n* text=auto eol=lf\n*.bat eol=crlf\n*.png -text\n")
        );
    }

    #[test]
    fn attributes_tie_documents_to_the_driver_and_heavy_files_to_lfs() {
        let [(ignore, _, ignored), (attributes, head, lines)] =
            wanted_lines(&VcsSettings::default());
        assert_eq!((ignore, attributes), (IGNORE_FILE, ATTRIBUTES_FILE));
        assert_eq!(head, ["* text=auto eol=lf"]);
        assert!(ignored.iter().any(|line| line == ".t3dd/"));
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

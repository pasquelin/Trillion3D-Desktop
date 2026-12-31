//! `dev.shipped_build.check`: no test and no aid of the tests in a shipped program, the test
//! pattern excepted (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `045-preuve-que-test-support-n-entre-jamais-dans-le-livre.md`). Two proofs, for each program of the
//! workspace that is not of the tooling (`tool` in `tools/hors-livre.tsv`), each read alone, as a
//! program is shipped:
//!
//! - the graph Cargo resolves for its build, normal and build dependencies only, every target,
//!   holds no option of the tests the list names, but for its exceptions: what the build turns on,
//!   after the unification of the features, not what one manifest writes;
//! - its own analysis in the release profile, `cargo check --locked --release --package
//!   <program>`, in a build directory of its own, reads no file of a module of aids the list
//!   names: the files the compiler read for each unit of the program, as the file of dependencies
//!   beside the metadata of each unit lists them. The release profile sets the debug assertions,
//!   the features are those of the program alone, the target that of the machine, and every `cfg`
//!   is resolved before any code is made: the files read are those of the shipped build, without
//!   making code nor linking. An aid inlined or renamed still sits in a file listed. The build of
//!   the whole workspace is not read: Cargo joins there the features of every member, so that an
//!   exception of the test pattern would enter the editor. The symbols are not read: the release
//!   profile strips them (`strip = "symbols"`, DEC-067).

use std::collections::BTreeSet;
use std::fs;
use std::io::BufRead;
use std::path::{Component, Path, PathBuf};

use t3dd_settings::SettingRef;

use crate::build_time::builder::{BUILD_SCRIPT_KIND, MESSAGE_FORMAT, MESSAGES, artifact_of};
use crate::crate_graph::test_options::TestOptionList;
use crate::error::{Error, Result};
use crate::process;
use crate::settings::ShippedBuildSettings;
use crate::words::{CARGO_MESSAGES, action};
use crate::workspace::{BINARY_KIND, Member, PROC_MACRO_KIND, Workspace};

/// The extension of the metadata a unit's analysis makes, beside which its file of dependencies
/// lies.
const METADATA_EXTENSION: &str = "rmeta";

/// What starts the name of a file of metadata, and not that of its file of dependencies.
const METADATA_PREFIX: &str = "lib";

/// The kinds of a unit whose code never enters the program: a build script, a procedural macro,
/// run while building: their own files are not read. A library that only they take is read all
/// the same, and an aid in it refused, a refusal on the side of caution (`045-preuve-que-test-support-n-entre-jamais-dans-le-livre.md` point 5):
/// only `--unit-graph`, unstable, says which units a build script or a procedural macro alone
/// takes.
const BUILD_TIME_KINDS: &[&str] = &[BUILD_SCRIPT_KIND, PROC_MACRO_KIND];

/// What separates, in the format given to `cargo tree`, a package from its features, and the
/// features from the ` (*)` Cargo writes after a package already shown.
const TREE_COLUMN: char = '\t';

/// The format of a line of `cargo tree`: the package, then its features joined by commas.
const TREE_FORMAT: &str = "{p}\t{f}\t";

/// What separates the features of a package in a line of `cargo tree`.
const FEATURE_SEPARATOR: char = ',';

/// The extension of the file of dependencies the compiler writes beside the metadata of a unit.
const DEPENDENCY_FILE_EXTENSION: &str = "d";

/// What separates, in the file of dependencies, the program from the files it was built from:
/// a colon then a space, which a path of Windows (`C:\…`) never writes.
const RULE_SEPARATOR: &str = ": ";

/// What escapes a space within a path, in the file of dependencies.
const ESCAPED_SPACE: &str = "\\ ";

/// One option of the tests found in the graph of a shipped program.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct OptionFound {
    /// The program.
    pub program: String,
    /// The crate whose option is on.
    pub package: String,
    /// The option.
    pub feature: String,
}

/// One file of a module of aids compiled into a shipped program.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileFound {
    /// The program.
    pub program: String,
    /// The file, relative to the root of the workspace; whole when it lies outside it, in a
    /// target or build directory set apart.
    pub file: String,
    /// The module of aids it belongs to.
    pub module: String,
}

/// One executable of a shipped program its build by default does not make: it asks features.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SkippedTarget {
    /// The program.
    pub program: String,
    /// The executable.
    pub target: String,
    /// The features it asks.
    pub required_features: Vec<String>,
}

/// What the check found.
#[derive(Debug, Default)]
pub struct ShippedReport {
    /// The shipped programs read, by crate.
    pub programs: Vec<String>,
    /// The executables their builds by default do not make, not read.
    pub skipped: Vec<SkippedTarget>,
    /// The options of the tests on in their graphs.
    pub options: Vec<OptionFound>,
    /// The files of modules of aids compiled into them.
    pub files: Vec<FileFound>,
}

impl ShippedReport {
    /// Whether no shipped program holds anything of the tests.
    pub fn passed(&self) -> bool {
        self.options.is_empty() && self.files.is_empty()
    }
}

/// The folder of a member, relative to the root of the workspace.
#[derive(Debug)]
struct MemberFolder {
    package: String,
    folder: PathBuf,
}

/// Where the files a build reads are told: the folders of the members, relative to the root of
/// the workspace, and its target and build directories, whole, wherever they lie.
#[derive(Debug)]
struct Places {
    members: Vec<MemberFolder>,
    built: Vec<PathBuf>,
}

/// A unit the analysis of a program read: its package's manifest, its target's name and kinds,
/// and its files of dependencies.
#[derive(Debug, PartialEq, Eq)]
struct Unit {
    manifest: PathBuf,
    target: String,
    kinds: Vec<String>,
    dependency_files: Vec<PathBuf>,
}

/// The key of development of this machine, found in the variable of the build key of the
/// shaders: a shipped build made with it would trust every package this machine signs.
#[derive(Debug, PartialEq, Eq)]
pub struct DevelopmentKey;

/// Refuses `variable`, the value of `T3DD_GPU_SHADER_TRUST_KEY` the analysis would build with,
/// when it is the public key of development of the machine whose folder of data is `data_dir`
/// (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md`, point 7): read from its seed, never drawn; no
/// variable, no seed, or another key (that of the project) passes. Given both values, so that no
/// test touches the environment of its process.
pub fn development_key_in_build(
    variable: Option<&str>,
    data_dir: Option<&Path>,
) -> std::result::Result<(), DevelopmentKey> {
    let Some(variable) = variable else {
        return Ok(());
    };
    match crate::test_shaders::development_public_key(data_dir) {
        Some(key) if variable.trim().eq_ignore_ascii_case(&key) => Err(DevelopmentKey),
        _ => Ok(()),
    }
}

/// Checks the shipped programs of the workspace at `root`: for each, its graph, then its own
/// analysis in the release profile, in the build directory `folder` under the target directory
/// (the setting `dev.shipped_build.target_dir`).
pub fn check(root: &Path, folder: &str) -> Result<ShippedReport> {
    let list = TestOptionList::read(root)?;
    let workspace = Workspace::load(root)?;
    // The folders of the members, relative to the root, each with its member, and the target
    // and build directories, under the root or not (`CARGO_TARGET_DIR`, `build.build-dir`): a
    // file of aids is told under the root or under them, never by a folder above them.
    let places = Places {
        members: workspace
            .members()
            .iter()
            .filter_map(|member| {
                let folder = member
                    .directory()
                    .strip_prefix(&workspace.root)
                    .ok()?
                    .to_path_buf();
                Some(MemberFolder {
                    package: member.name.clone(),
                    folder,
                })
            })
            .collect(),
        built: [&workspace.target_directory, &workspace.build_directory]
            .into_iter()
            .filter(|directory| **directory != workspace.root)
            .cloned()
            .collect(),
    };
    let programs: Vec<&Member> = workspace
        .members()
        .iter()
        .filter(|member| !list.is_tool(&member.name) && member.programs().next().is_some())
        .collect();
    let target_directory = folder_under_target(
        &workspace.target_directory,
        folder,
        ShippedBuildSettings::TARGET_DIR,
    )?;
    let mut report = ShippedReport::default();
    for program in &programs {
        let name = program.name.as_str();
        let graph = process::capture(process::cargo().current_dir(root).args([
            "tree",
            "--locked",
            "--package",
            name,
            "--edges",
            "normal,build",
            "--target",
            "all",
            "--prefix",
            "none",
            "--format",
            TREE_FORMAT,
        ]))?;
        report
            .options
            .extend(options_in_graph(name, &graph, &list)?);
        let units = check_program(root, &target_directory, name)?;
        let mut read_one = false;
        for target in program.programs() {
            let read = units.iter().any(|unit| {
                unit.manifest == program.manifest
                    && unit.target == target.name
                    && unit.kinds.iter().any(|kind| kind == BINARY_KIND)
            });
            if read {
                read_one = true;
                continue;
            }
            if target.required_features.is_empty() {
                return Err(Error::Failed {
                    message: format!(
                        "the analysis of `{name}` in the release profile read no program `{}`: \
                         nothing could be read of it",
                        target.name
                    ),
                });
            }
            report.skipped.push(SkippedTarget {
                program: name.to_owned(),
                target: target.name.clone(),
                required_features: target.required_features.clone(),
            });
        }
        if read_one {
            report.programs.push(name.to_owned());
        }
        for dependencies in dependency_files(name, &units)? {
            let text =
                fs::read_to_string(dependencies).map_err(Error::io(action::READ, dependencies))?;
            report.files.extend(files_of_aids(
                name,
                &text,
                dependencies,
                &workspace.root,
                &places,
                &list,
            )?);
        }
    }
    ensure_read(programs.len(), &report)?;
    // The options of a program are each found once (`options_in_graph`); a file, once for each
    // file of dependencies that names it.
    report.options.sort();
    report.files.sort();
    report.files.dedup();
    report.skipped.sort();
    Ok(report)
}

/// Fails when the workspace has `shipped` programs and `report` read none, each skipped as it
/// asks features: the check never passes on what it did not read.
fn ensure_read(shipped: usize, report: &ShippedReport) -> Result<()> {
    if shipped > 0 && report.programs.is_empty() {
        return Err(Error::Failed {
            message: format!(
                "none of the {shipped} shipped programs was read: each executable asks features \
                 its build by default does not turn on (`skipped`), nothing could be read of them"
            ),
        });
    }
    Ok(())
}

/// The options of the tests on in the graph `graph` of `program`, as `cargo tree` writes it with
/// [`TREE_FORMAT`], but those an exception of `list` admits: one whose crate that asks is in the
/// graph too. A graph that does not hold `program` is an error: it was not read.
fn options_in_graph(program: &str, graph: &str, list: &TestOptionList) -> Result<Vec<OptionFound>> {
    let lines: Vec<(&str, &str)> = graph
        .lines()
        .filter_map(|line| {
            let mut columns = line.split(TREE_COLUMN);
            let name = columns.next()?.split_whitespace().next()?;
            Some((name, columns.next()?))
        })
        .collect();
    let in_graph: BTreeSet<&str> = lines.iter().map(|(name, _)| *name).collect();
    if !in_graph.contains(program) {
        return Err(Error::Failed {
            message: format!(
                "the graph `cargo tree` gave for `{program}` does not hold it: nothing could be \
                 read of it"
            ),
        });
    }
    let mut found = BTreeSet::new();
    for (package, features) in &lines {
        for feature in features.split(FEATURE_SEPARATOR) {
            if list.is_test_option(package, feature)
                && !list.admits(package, feature, |asker| in_graph.contains(asker))
            {
                found.insert(OptionFound {
                    program: program.to_owned(),
                    package: (*package).to_owned(),
                    feature: feature.to_owned(),
                });
            }
        }
    }
    Ok(found.into_iter().collect())
}

/// The files of dependencies of the units of the analysis of `program`, `units`, but those of the
/// build scripts and of the procedural macros. A unit of the program with no file of
/// dependencies is an error: it would read nothing, and the check never passes on what it did not
/// read.
fn dependency_files<'u>(program: &str, units: &'u [Unit]) -> Result<Vec<&'u Path>> {
    let mut files = Vec::new();
    for unit in units.iter().filter(|unit| {
        !unit
            .kinds
            .iter()
            .any(|kind| BUILD_TIME_KINDS.contains(&kind.as_str()))
    }) {
        if unit.dependency_files.is_empty() {
            return Err(Error::Failed {
                message: format!(
                    "the analysis of `{program}` in the release profile gave no file of metadata \
                     for the unit `{}` of `{}`: no file of dependencies lies beside one, nothing \
                     could be read of it",
                    unit.target,
                    unit.manifest.display()
                ),
            });
        }
        files.extend(unit.dependency_files.iter().map(PathBuf::as_path));
    }
    Ok(files)
}

/// The folder `folder`, the value of the setting `setting`, under the target directory `target`:
/// folder names only, so that it stays under the target directory, which `cargo clean` empties
/// and where a file a build script made is told as such ([`Places`]); `..`, an absolute path, a
/// root or nothing at all is refused. The one reading of a folder of the tooling under the target
/// directory: the build directory of the analysis (`dev.shipped_build.target_dir`), the package
/// of the test shaders (`dev.test_shaders.target_dir`).
pub fn folder_under_target(target: &Path, folder: &str, setting: SettingRef) -> Result<PathBuf> {
    let relative = Path::new(folder);
    let mut components = relative.components().peekable();
    let named = components.peek().is_some()
        && components.all(|component| matches!(component, Component::Normal(_)));
    if !named {
        return Err(Error::Failed {
            message: format!(
                "the setting `{}` is `{folder}`: it names a folder under the target directory \
                 by folder names only, never `..`, an absolute path or nothing",
                setting.name()
            ),
        });
    }
    Ok(target.join(relative))
}

/// Analyses `program` alone in the release profile, as it is shipped, in the build directory
/// `target_directory`, so that what is already analysed is taken again: each unit it read.
fn check_program(root: &Path, target_directory: &Path, program: &str) -> Result<Vec<Unit>> {
    let mut command = process::cargo();
    command
        .current_dir(root)
        .args([
            "check",
            "--locked",
            "--release",
            "--package",
            program,
            MESSAGE_FORMAT,
            "--target-dir",
        ])
        .arg(target_directory);
    let (units, status) = process::run_reading(&mut command, read_units)?;
    if !status.success() {
        return Err(Error::Failed {
            message: format!(
                "`{}` failed, as Cargo says above",
                process::describe(&command)
            ),
        });
    }
    Ok(units)
}

/// Reads the messages of Cargo, one JSON object a line: each unit analysed or taken again, with
/// the file of dependencies beside each file of metadata it names (`lib<name>-<hash>.rmeta`,
/// beside `<name>-<hash>.d`). A line that is not a message, or a message of a unit that lacks a
/// member, is an error: a unit skipped would leave its files unread.
fn read_units(lines: impl BufRead) -> Result<Vec<Unit>> {
    let mut units = Vec::new();
    for line in lines.lines() {
        let line = line.map_err(Error::io(action::READ, CARGO_MESSAGES))?;
        if line.trim().is_empty() {
            continue;
        }
        let message = MESSAGES.parse(&line)?;
        let Some(artifact) = artifact_of(&message)? else {
            continue;
        };
        units.push(Unit {
            manifest: PathBuf::from(artifact.manifest),
            target: artifact.target.to_owned(),
            kinds: artifact.kinds.into_iter().map(str::to_owned).collect(),
            dependency_files: artifact
                .files
                .into_iter()
                .filter_map(|file| dependency_file(Path::new(file)))
                .collect(),
        });
    }
    Ok(units)
}

/// The file of dependencies beside the file of metadata `file`; `None` for a file that is not of
/// metadata.
fn dependency_file(file: &Path) -> Option<PathBuf> {
    if file.extension()? != METADATA_EXTENSION {
        return None;
    }
    let stem = file.file_stem()?.to_str()?;
    let stem = stem.strip_prefix(METADATA_PREFIX).unwrap_or(stem);
    Some(
        file.with_file_name(stem)
            .with_extension(DEPENDENCY_FILE_EXTENSION),
    )
}

/// The files of modules of aids of `list` that the file of dependencies `text`, read at `path`,
/// of `program` names. A path the compiler was given relative is relative to `root`, where Cargo
/// runs it for the members. A file under the target or the build directory, `places`, under the
/// root or not, is read as a file a build script made ([`TestOptionList::module_of_built`]);
/// every other file under the root, wherever it lies (a `src/`, a `build/` or a folder beside the
/// sources): a file under the folder of a member as a module of that member, its path taken from
/// that folder; any other as a module of no member ([`TestOptionList::module_of_no_member`]). A
/// folder above the root or above a build directory is never read as a module. A text with no
/// rule, or a rule with no source, is an error: it was not read.
fn files_of_aids(
    program: &str,
    text: &str,
    path: &Path,
    root: &Path,
    places: &Places,
    list: &TestOptionList,
) -> Result<Vec<FileFound>> {
    let unread = || Error::Failed {
        message: format!(
            "`{}` names no file `{program}` was built from: nothing could be read of it",
            path.display()
        ),
    };
    let (_, rule) = text
        .lines()
        .next()
        .and_then(|rule| rule.split_once(RULE_SEPARATOR))
        .ok_or_else(unread)?;
    // A space escaped stays within its path: each is replaced by a byte no path holds, the paths
    // split on the spaces left, and the byte turned back into a space.
    let held = rule.replace(ESCAPED_SPACE, "\0");
    let files: Vec<PathBuf> = held
        .split(' ')
        .filter(|source| !source.is_empty())
        .map(|source| PathBuf::from(source.replace('\0', " ")))
        .collect();
    if files.is_empty() {
        return Err(unread());
    }
    Ok(files
        .iter()
        .filter_map(|file| {
            let absolute = root.join(file);
            let made = places
                .built
                .iter()
                .find_map(|directory| absolute.strip_prefix(directory).ok());
            let relative = absolute.strip_prefix(root).ok();
            let module = match (made, relative) {
                (Some(made), _) => list.module_of_built(made),
                (None, Some(relative)) => match places
                    .members
                    .iter()
                    .filter(|member| relative.starts_with(&member.folder))
                    .max_by_key(|member| member.folder.components().count())
                {
                    Some(member) => {
                        list.module_of(&member.package, relative.strip_prefix(&member.folder).ok()?)
                    }
                    None => list.module_of_no_member(relative),
                },
                (None, None) => None,
            }?;
            Some(FileFound {
                program: program.to_owned(),
                file: relative.unwrap_or(&absolute).display().to_string(),
                module: module.to_owned(),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The key of development of the machine, read from a seed of a folder of data of the test,
    /// is refused; another key, or none, passes; without a seed nothing is compared, and nothing
    /// is drawn. Fault posed: the comparison taken away, the key of development passes.
    #[test]
    fn shipped_build_refuses_the_development_key() -> Result<()> {
        let folder = t3dd_base::test_support::TestFolder::new("shipped-key");
        let data = folder.path();
        let other = "a".repeat(64);
        assert_eq!(development_key_in_build(Some(&other), Some(data)), Ok(()));
        assert_eq!(
            crate::test_shaders::development_public_key(Some(data)),
            None,
            "the check never draws the key"
        );
        let key = crate::test_shaders::machine_key(Some(data))?;
        let public = crate::test_shaders::hex(key.pk.as_ref());
        assert_eq!(
            development_key_in_build(Some(&public), Some(data)),
            Err(DevelopmentKey)
        );
        assert_eq!(
            development_key_in_build(Some(&public.to_uppercase()), Some(data)),
            Err(DevelopmentKey)
        );
        assert_eq!(development_key_in_build(Some(&other), Some(data)), Ok(()));
        assert_eq!(development_key_in_build(None, Some(data)), Ok(()));
        assert_eq!(development_key_in_build(Some(&public), None), Ok(()));
        Ok(())
    }

    fn list() -> TestOptionList {
        let text = "option\t*/test-support\ta\noption\towner/probe\tb\n\
                    module\t*/test_support\tc\nmodule\towner/built\te\n\
                    allowed\tpattern>owner/probe\td\n";
        match TestOptionList::parse(text, Path::new("tools/list.tsv")) {
            Ok(list) => list,
            Err(error) => panic!("{error}"),
        }
    }

    #[test]
    fn an_option_of_the_tests_in_a_graph_is_found() -> Result<()> {
        let graph = "editor v0.0.0 (/w/editor)\t\t\n\
                     owner v0.0.0 (/w/owner)\tplain,test-support\t\n\
                     owner v0.0.0 (/w/owner)\tplain,test-support\t (*)\n\
                     serde v1.0.0\tdefault,std\t\n";
        let found = options_in_graph("editor", graph, &list())?;
        assert_eq!(
            found,
            [OptionFound {
                program: "editor".to_owned(),
                package: "owner".to_owned(),
                feature: "test-support".to_owned(),
            }]
        );
        let clean = "editor v0.0.0\t\t\nowner v0.0.0 (/w/owner)\tplain\t\n";
        assert_eq!(options_in_graph("editor", clean, &list())?, []);
        Ok(())
    }

    #[test]
    fn a_graph_without_its_program_is_an_error() {
        for graph in ["", "owner v0.0.0 (/w/owner)\tplain\t\n"] {
            assert!(
                matches!(
                    options_in_graph("editor", graph, &list()),
                    Err(Error::Failed { .. })
                ),
                "{graph:?}"
            );
        }
    }

    #[test]
    fn an_exception_holds_only_with_its_asker_in_the_graph() -> Result<()> {
        let with = "game v0.0.0\t\t\npattern v0.0.0\t\t\nowner v0.0.0\tprobe\t\n";
        assert_eq!(options_in_graph("game", with, &list())?, []);
        let without = "game v0.0.0\t\t\nowner v0.0.0\tprobe\t\n";
        assert_eq!(options_in_graph("game", without, &list())?.len(), 1);
        Ok(())
    }

    fn places(built: &[&Path]) -> Places {
        Places {
            members: [("a", "crates/a"), ("spaced", "my folder")]
                .into_iter()
                .map(|(package, folder)| MemberFolder {
                    package: package.to_owned(),
                    folder: PathBuf::from(folder),
                })
                .collect(),
            built: built
                .iter()
                .map(|directory| directory.to_path_buf())
                .collect(),
        }
    }

    fn files_built(text: &str, root: &str, built: &[&Path]) -> Result<Vec<FileFound>> {
        files_of_aids(
            "editor",
            text,
            Path::new("editor.d"),
            Path::new(root),
            &places(built),
            &list(),
        )
    }

    fn files(text: &str, root: &str) -> Result<Vec<FileFound>> {
        files_built(
            text,
            root,
            &[&Path::new(root).join(crate::workspace::DEFAULT_BUILD_FOLDER)],
        )
    }

    /// Each file found, with the module it belongs to.
    fn files_and_modules(found: &[FileFound]) -> Vec<(&str, &str)> {
        found
            .iter()
            .map(|found| (found.file.as_str(), found.module.as_str()))
            .collect()
    }

    #[test]
    fn a_file_of_aids_in_a_build_is_found() -> Result<()> {
        let text = "/w/target/release/editor: /w/crates/a/src/lib.rs \
                    /w/crates/a/src/test_support.rs /w/my\\ folder/src/test_support/aids.rs\n\n\
                    /w/crates/a/src/lib.rs:\n";
        let found = files(text, "/w")?;
        let named: Vec<&str> = found.iter().map(|found| found.file.as_str()).collect();
        assert_eq!(
            named,
            [
                "crates/a/src/test_support.rs",
                "my folder/src/test_support/aids.rs"
            ]
        );
        assert!(found.iter().all(|found| found.module == "test_support"));
        assert_eq!(
            files("/w/target/release/editor: /w/crates/a/src/lib.rs\n", "/w")?,
            []
        );
        // A path of Windows: its drive is no separator.
        let windows = "C:\\w\\target\\release\\editor.exe: C:\\w\\crates\\a\\src\\lib.rs\n";
        assert_eq!(files(windows, "C:\\w")?, []);
        Ok(())
    }

    /// A folder above the root that bears the name of a module of aids tells nothing; every file
    /// under the root that bears one is told: in a folder of a member beside its sources, in a
    /// folder beside the members, in the build directory (a file a build script made), the last
    /// two whatever crate the module belongs to.
    #[test]
    fn a_file_under_the_root_is_told_wherever_it_lies() -> Result<()> {
        let root = "/x/test_support/w";
        let above = "/x/test_support/w/target/release/editor: \
                     /x/test_support/w/crates/a/src/lib.rs /other/test_support.rs\n";
        assert_eq!(files(above, root)?, []);
        let under = "/x/test_support/w/target/release/editor: \
                     /x/test_support/w/crates/a/src/test_support.rs \
                     /x/test_support/w/crates/a/build/test_support.rs \
                     /x/test_support/w/beside/test_support/aids.rs \
                     /x/test_support/w/target/release/build/a-1/out/test_support.rs \
                     /x/test_support/w/target/release/build/a-1/out/probe/built.rs \
                     /x/test_support/w/crates/a/src/probe/built.rs \
                     /x/test_support/w/my\\ folder/src/probe/built.rs\n";
        let found = files(under, root)?;
        assert_eq!(
            files_and_modules(&found),
            [
                ("crates/a/src/test_support.rs", "test_support"),
                ("crates/a/build/test_support.rs", "test_support"),
                ("beside/test_support/aids.rs", "test_support"),
                (
                    "target/release/build/a-1/out/test_support.rs",
                    "test_support"
                ),
            ]
        );
        Ok(())
    }

    /// A target or build directory outside the root (`CARGO_TARGET_DIR`, `build.build-dir`) is
    /// read as the one under it: what a build script wrote under `out`, by the lines of every
    /// crate, the folders of the layout of Cargo above never.
    #[test]
    fn a_build_directory_outside_the_root_is_read() -> Result<()> {
        let text = "/elsewhere/build/release/editor: /w/crates/a/src/lib.rs \
                    /elsewhere/build/release/build/test_support/1/out/plain.rs \
                    /elsewhere/build/release/build/a/1/out/test_support.rs \
                    /apart/target/release/build/a/2/out/conformance/x.rs \
                    /other/test_support.rs\n";
        let found = files_built(
            text,
            "/w",
            &[Path::new("/apart/target"), Path::new("/elsewhere/build")],
        )?;
        assert_eq!(
            files_and_modules(&found),
            [(
                "/elsewhere/build/release/build/a/1/out/test_support.rs",
                "test_support"
            )]
        );
        Ok(())
    }

    /// Shipped programs of which none was read, each asking features, fail the check.
    #[test]
    fn shipped_programs_none_read_are_an_error() {
        let mut report = ShippedReport::default();
        report.skipped.push(SkippedTarget {
            program: "editor".to_owned(),
            target: "editor".to_owned(),
            required_features: vec!["extra".to_owned()],
        });
        assert!(matches!(ensure_read(1, &report), Err(Error::Failed { .. })));
        assert!(ensure_read(0, &report).is_ok());
        report.programs.push("editor".to_owned());
        assert!(ensure_read(1, &report).is_ok());
    }

    /// A unit of the program with no file of metadata is an error; a build script or a
    /// procedural macro has none to read.
    #[test]
    fn a_unit_without_a_file_of_dependencies_is_an_error() -> Result<()> {
        let unit = |kind: &str, dependency_files: Vec<PathBuf>| Unit {
            manifest: PathBuf::from("/w/crates/a/Cargo.toml"),
            target: "a".to_owned(),
            kinds: vec![kind.to_owned()],
            dependency_files,
        };
        let read = [
            unit("lib", vec![PathBuf::from("/w/a-1.d")]),
            unit(BUILD_SCRIPT_KIND, Vec::new()),
            unit(PROC_MACRO_KIND, Vec::new()),
        ];
        assert_eq!(dependency_files("editor", &read)?, [Path::new("/w/a-1.d")]);
        let unread = [
            unit("lib", vec![PathBuf::from("/w/a-1.d")]),
            unit(BINARY_KIND, Vec::new()),
        ];
        assert!(matches!(
            dependency_files("editor", &unread),
            Err(Error::Failed { .. })
        ));
        Ok(())
    }

    /// The file of dependencies lies beside the metadata of each unit, and a path the compiler
    /// was given relative is read under the root.
    #[test]
    fn the_units_of_an_analysis_are_read() -> Result<()> {
        let messages = concat!(
            r#"{"reason":"compiler-artifact","manifest_path":"/w/crates/a/Cargo.toml","#,
            r#""package_id":"path+file:///w/crates/a#0.1.0","#,
            r#""target":{"name":"a","kind":["lib"]},"#,
            r#""filenames":["/w/target/shipped-check/release/build/a/1/out/liba-1.rmeta"]}"#,
            "\n",
            r#"{"reason":"compiler-artifact","manifest_path":"/w/editor/Cargo.toml","#,
            r#""package_id":"path+file:///w/editor#0.1.0","#,
            r#""target":{"name":"editor","kind":["bin"]},"#,
            r#""filenames":["/w/target/shipped-check/release/deps/libeditor-2.rmeta"]}"#,
            "\n",
            r#"{"reason":"build-finished","success":true}"#,
            "\n\n"
        );
        let units = read_units(messages.as_bytes())?;
        assert_eq!(
            units,
            [
                Unit {
                    manifest: PathBuf::from("/w/crates/a/Cargo.toml"),
                    target: "a".to_owned(),
                    kinds: vec!["lib".to_owned()],
                    dependency_files: vec![PathBuf::from(
                        "/w/target/shipped-check/release/build/a/1/out/a-1.d"
                    )],
                },
                Unit {
                    manifest: PathBuf::from("/w/editor/Cargo.toml"),
                    target: "editor".to_owned(),
                    kinds: vec![BINARY_KIND.to_owned()],
                    dependency_files: vec![PathBuf::from(
                        "/w/target/shipped-check/release/deps/editor-2.d"
                    )],
                },
            ]
        );
        assert_eq!(dependency_file(Path::new("/w/libproc.dylib")), None);
        let relative = "/w/target/shipped-check/release/build/a/1/out/a-1.d: \
                        crates/a/src/lib.rs crates/a/src/test_support.rs\n";
        assert_eq!(files(relative, "/w")?.len(), 1);
        Ok(())
    }

    /// A line that is not a message, or a message of a unit that lacks a member or holds one of
    /// another type, is an error: a unit skipped would leave its files unread.
    #[test]
    fn a_message_unread_is_an_error() {
        let unit = concat!(
            r#"{"reason":"compiler-artifact","manifest_path":"/w/a/Cargo.toml","#,
            r#""package_id":"path+file:///w/a#0.1.0","#,
            r#""target":{"name":"a","kind":["lib"]},"filenames":["/w/liba-1.rmeta"]}"#
        );
        assert!(read_units(unit.as_bytes()).is_ok());
        assert!(matches!(
            read_units("not a message\n".as_bytes()),
            Err(Error::Json { .. })
        ));
        for (whole, broken) in [
            (r#""manifest_path":"/w/a/Cargo.toml","#, ""),
            (r#""name":"a","#, ""),
            (r#""kind":["lib"]"#, r#""kind":[1]"#),
            (
                r#""filenames":["/w/liba-1.rmeta"]"#,
                r#""filenames":"/w/liba-1.rmeta""#,
            ),
        ] {
            let message = unit.replacen(whole, broken, 1);
            assert!(
                matches!(
                    read_units(message.as_bytes()),
                    Err(Error::UnexpectedShape { .. })
                ),
                "{message}"
            );
        }
    }

    /// The build directory of the analysis stays under the target directory: folder names
    /// only.
    #[test]
    fn the_build_directory_of_the_analysis_stays_under_the_target() -> Result<()> {
        let target = Path::new("/w/target");
        assert_eq!(
            folder_under_target(target, "shipped-check", ShippedBuildSettings::TARGET_DIR)?,
            Path::new("/w/target/shipped-check")
        );
        assert_eq!(
            folder_under_target(target, "checks/shipped", ShippedBuildSettings::TARGET_DIR)?,
            Path::new("/w/target/checks/shipped")
        );
        for folder in ["", ".", "..", "../elsewhere", "a/../../b", "/tmp/shipped"] {
            assert!(
                matches!(
                    folder_under_target(target, folder, ShippedBuildSettings::TARGET_DIR),
                    Err(Error::Failed { .. })
                ),
                "{folder:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn a_file_of_dependencies_unread_is_an_error() {
        for text in ["", "\n", "no rule here\n", "/w/target/release/editor: \n"] {
            assert!(
                matches!(files(text, "/w"), Err(Error::Failed { .. })),
                "{text:?}"
            );
        }
    }
}

//! `dev.conformity.check`, `dev.crate_map.generate` and `dev.spec_index.generate`: the check of
//! the rules of the project and the two generators of development documents, whose logic lives
//! in the conformity package (`conformity_check`, docs/specs/P1/008-modules-et-build/001-workspace-sommaire-et-validation.md §15.7), which depends
//! on nothing of the engine; the step `conformity` of `tools/check.sh` runs its binary.

use std::fs;
use std::path::Path;

use conformity_check::{Finding, Report, Section};
use t3dd_command::{command_args, command_result, command_set};

use crate::error::{Error, Result};
use crate::words::action;

/// The arguments of `dev.conformity.check`.
#[command_args]
#[reflect(name = "dev.conformity_check_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConformityArgs {
    /// The sections to check, by name (`provenance`, `languages`, `documentation`,
    /// `structure`, `gate`, `vocabulary`, `clean-code`) or by number (1 to 7); every section
    /// when empty.
    pub sections: Vec<String>,
    /// How many threads read the files (the setting `dev.conformity.threads`): one per core
    /// the machine has when 0; 1 while a bench holds the machine. The value of the project, or
    /// the default of the setting, when absent.
    pub threads: Option<u32>,
    /// How many files a thread takes at a time (the setting `dev.conformity.files_per_batch`),
    /// at least 1. The value of the project, or the default of the setting, when absent.
    pub files_per_batch: Option<u32>,
    /// How many letters, digits or `_` a name needs before `.h` to be read as a C header (the
    /// setting `dev.conformity.header_stem_chars`, which no project file gives). The default of
    /// the setting, the one the step `conformity` of `tools/check.sh` takes, when absent.
    pub header_stem_chars: Option<u32>,
}

impl ConformityArgs {
    /// The settings of the check these arguments and the settings of the repository at `root`
    /// give.
    fn settings(
        &self,
        root: &Path,
    ) -> std::result::Result<conformity_check::Settings, t3dd_command::CommandError> {
        use crate::settings::ConformitySettings;
        let mut session = crate::settings::Session::new();
        session.give(ConformitySettings::THREADS, self.threads);
        session.give(ConformitySettings::FILES_PER_BATCH, self.files_per_batch);
        session.give(
            ConformitySettings::HEADER_STEM_CHARS,
            self.header_stem_chars,
        );
        let held: ConformitySettings = crate::settings::resolve(root, &session)?.set();
        held.check_settings()
            .map_err(|error| crate::commands::command_error(&error, commands::READ_FAILED))
    }
}

/// One thing the check found.
#[command_result]
#[reflect(name = "dev.conformity_finding", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FindingEntry {
    /// The section, by name.
    #[reflect(trusted)]
    pub section: String,
    /// Its stable identifier (`docs/help/en/tools/workspace-tools.md`).
    #[reflect(trusted)]
    pub kind: String,
    /// The file, relative to the root of the repository; empty when about no file.
    #[reflect(untrusted)]
    pub file: String,
    /// The line, from 1; 0 when the finding has no line.
    pub line: u32,
    /// What is wrong, for a person.
    #[reflect(untrusted)]
    pub message: String,
}

/// What `dev.conformity.check` found.
#[command_result]
#[reflect(name = "dev.conformity_report", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConformityReport {
    /// Whether the repository conforms: no error, warnings allowed.
    pub passed: bool,
    /// The sections checked, by name, in their order.
    #[reflect(trusted)]
    pub sections: Vec<String>,
    /// The files the repository lists.
    pub files: u32,
    /// The threads that read them: the argument `threads`, or one per core, never more than
    /// the batches of files.
    pub threads: u32,
    /// The errors.
    pub errors: Vec<FindingEntry>,
    /// The warnings, to check by hand.
    pub warnings: Vec<FindingEntry>,
}

impl ConformityReport {
    /// The result of `report`.
    fn of(report: &Report) -> Self {
        Self {
            passed: report.passed(),
            sections: report
                .sections
                .iter()
                .map(|section| section.name().to_owned())
                .collect(),
            files: t3dd_base::saturated_u32(report.files),
            threads: t3dd_base::saturated_u32(report.threads),
            errors: report.errors().map(entry).collect(),
            warnings: report.warnings().map(entry).collect(),
        }
    }
}

/// The entry of one finding.
fn entry(finding: &Finding) -> FindingEntry {
    FindingEntry {
        section: finding.section.name().to_owned(),
        kind: finding.kind.to_owned(),
        file: finding.file.clone(),
        line: finding.line,
        message: finding.message.clone(),
    }
}

/// The files a generator wrote.
#[command_result]
#[reflect(name = "dev.generated_files", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GeneratedFiles {
    /// The files written, relative to the root of the repository.
    #[reflect(untrusted)]
    pub written: Vec<String>,
    /// The files already as the generator writes them, left untouched.
    #[reflect(untrusted)]
    pub unchanged: Vec<String>,
}

/// The sections `names` choose; every section when empty. A name no section has is refused.
fn chosen_sections(names: &[String]) -> Result<Vec<Section>> {
    names
        .iter()
        .map(|name| {
            Section::named(name).ok_or_else(|| {
                Error::Usage(format!(
                    "`{name}` is not a section of the conformity check: {}",
                    joined_names(Section::ALL)
                ))
            })
        })
        .collect()
}

/// The names of `sections`, in their order, joined by commas.
fn joined_names(sections: &[Section]) -> String {
    sections
        .iter()
        .map(|section| section.name())
        .collect::<Vec<_>>()
        .join(", ")
}

/// An error of the conformity package as a failure of the tool.
fn failed(error: &dyn std::fmt::Display) -> Error {
    Error::Failed {
        message: error.to_string(),
    }
}

/// Writes each file of `files` (relative to `root`, with its text) that differs from what it
/// holds: a temporary file beside it, then renamed over it, so that a file is never left half
/// written; the version it replaces stays in the history of git. Gives what it wrote and what
/// it left.
fn write_generated(root: &Path, files: &[(&str, String)]) -> Result<GeneratedFiles> {
    let mut answer = GeneratedFiles::default();
    for (path, text) in files {
        let target = root.join(path);
        if fs::read(&target).is_ok_and(|held| held == text.as_bytes()) {
            answer.unchanged.push((*path).to_owned());
            continue;
        }
        let temporary = target.with_extension(TEMPORARY_EXTENSION);
        let replaced = fs::write(&temporary, text)
            .map_err(Error::io(action::WRITE, &temporary))
            .and_then(|()| {
                fs::rename(&temporary, &target).map_err(Error::io(action::RENAME, &target))
            });
        if let Err(error) = replaced {
            // Nothing is left behind when the write or the rename fails.
            let _removed = fs::remove_file(&temporary).is_ok();
            return Err(error);
        }
        answer.written.push((*path).to_owned());
    }
    Ok(answer)
}

/// The extension of the temporary file a generator writes before it renames it.
const TEMPORARY_EXTENSION: &str = "md.t3dd-new";

/// `unchanged` when a generator wrote nothing.
fn applied(result: &GeneratedFiles) -> t3dd_command::Applied {
    if result.written.is_empty() {
        t3dd_command::Applied::Unchanged
    } else {
        t3dd_command::Applied::Done
    }
}

/// The commands of the conformity check and of the generators.
#[command_set]
pub mod commands {
    use t3dd_command::{
        Applied, CommandError, HandlerResult, NoArgs, ObserveCtx, PersistCtx, Plan,
    };

    use super::{
        ConformityArgs, ConformityReport, GeneratedFiles, applied, chosen_sections, failed,
        joined_names, write_generated,
    };
    use crate::commands::{command_error, start_root};
    use crate::settings::PROJECT_FILE_INVALID;

    t3dd_base::error_code!(
        /// The repository breaks a rule of the project: the result lists each error.
        pub VIOLATIONS = "dev.conformity.violations"
    );
    t3dd_base::error_code!(
        /// The check could not list the files of the repository, or stopped on a defect of the
        /// tool on a file it left unchecked (a `check-defect` in the result).
        pub READ_FAILED = "dev.conformity.read_failed"
    );
    t3dd_base::error_code!(
        /// The map of the crates could not be made or written.
        pub CRATE_MAP_FAILED = "dev.crate_map.generate_failed"
    );
    t3dd_base::error_code!(
        /// The index or the head of the specs could not be made or written.
        pub SPEC_INDEX_FAILED = "dev.spec_index.generate_failed"
    );

    /// Check the repository against the rules of the project.
    ///
    /// Seven sections: provenance (no C, C++ or file of the studied engine, no symbolic link git
    /// follows), languages (Rust, and Slang for shaders), documentation (no C++ nor path of the
    /// studied engine in `docs/`, no local path in any file), structure (the required sections
    /// of the specs, designs and studies), the validation gate (no code in a crate without a
    /// validated design), the vocabulary (no name of the studied engine in the engine), clean
    /// code (no `unsafe`, nothing that gets around the compiler, the workspace's lints in every
    /// member). Reads the files git lists; compiles nothing. Fails with
    /// `dev.conformity.violations`, each error in the result with its identifier, file and
    /// line; with `dev.conformity.read_failed` when the check cannot list the files, or stops
    /// on a defect of the tool (a `check-defect` in the result).
    #[command(name = "dev.conformity.check", effect = observe, phase = immediate,
              scope = global, idempotent, errors(VIOLATIONS, READ_FAILED, PROJECT_FILE_INVALID),
              example(args = r#"{"sections": ["vocabulary", "7"]}"#))]
    pub fn check(
        args: &ConformityArgs,
        result: &mut ConformityReport,
        _ctx: &ObserveCtx<'_>,
    ) -> HandlerResult {
        let sections =
            chosen_sections(&args.sections).map_err(|error| command_error(&error, READ_FAILED))?;
        let root = start_root()?;
        let settings = args.settings(&root)?;
        let report = conformity_check::check_with(&root, &sections, &settings)
            .map_err(|error| command_error(&failed(&error), READ_FAILED))?;
        *result = ConformityReport::of(&report);
        verdict(&report)
    }

    /// What the command answers for `report`, once its result is filled: a check that stopped
    /// on a defect of the tool is a failure of the tool, which left files unchecked, never a
    /// fault of the repository.
    pub(crate) fn verdict(report: &conformity_check::Report) -> HandlerResult {
        if report.defective() {
            Err(CommandError::new(
                READ_FAILED,
                t3dd_base::message!("the check stopped on a defect of the tool: files are left unchecked"; hint = "the result names each file, as a check-defect"),
            ))
        } else if report.passed() {
            Ok(Applied::Done)
        } else {
            Err(CommandError::new(
                VIOLATIONS,
                t3dd_base::message!("the repository breaks a rule of the project"; hint = "the result lists each error"),
            ))
        }
    }

    /// What `dev.conformity.check` would do: a section the call refuses is refused here.
    #[plan]
    pub fn check_plan(args: &ConformityArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let sections =
            chosen_sections(&args.sections).map_err(|error| command_error(&error, READ_FAILED))?;
        args.settings(&start_root()?)?;
        Ok(Plan {
            summary: if sections.is_empty() {
                "reads the files git lists and checks every section; changes nothing".to_owned()
            } else {
                format!(
                    "reads the files git lists and checks {}; changes nothing",
                    joined_names(&sections)
                )
            },
            ..Plan::default()
        })
    }

    /// Write the map of the crates, `docs/regles/crates.md`, from `tools/crates.tsv`.
    ///
    /// The map lists the crates by layer, then by work package, with their design and their
    /// role; its fixed text is the template of the conformity package. The file is written
    /// only when it differs: the command answers `unchanged` otherwise.
    #[command(name = "dev.crate_map.generate", effect = persist, phase = immediate,
              scope = global, idempotent, errors(CRATE_MAP_FAILED), example(args = "{}"))]
    pub fn crate_map(
        _args: &NoArgs,
        result: &mut GeneratedFiles,
        _ctx: &mut PersistCtx<'_>,
    ) -> HandlerResult {
        let root = start_root()?;
        let text = conformity_check::crate_map::generate(&root)
            .map_err(|error| command_error(&failed(&error), CRATE_MAP_FAILED))?;
        *result = write_generated(&root, &[(conformity_check::crate_map::CRATE_MAP, text)])
            .map_err(|error| command_error(&error, CRATE_MAP_FAILED))?;
        Ok(applied(result))
    }

    /// What `dev.crate_map.generate` would do.
    #[plan]
    pub fn crate_map_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: format!(
                "writes {} from {} when it differs",
                conformity_check::crate_map::CRATE_MAP,
                conformity_check::crate_map::CRATE_TABLE
            ),
            ..Plan::default()
        })
    }

    /// Write the index of the studies and the head of the specs of P1 from the studies.
    ///
    /// The files are `docs/specs/000-etudes/index-des-etudes.md` and `docs/specs/000-etudes/001-core/etude-reference.md` (the head only when its file exists). The index counts, per
    /// spec, its defects, the serious ones, its requirements, its questions, its assertions to
    /// check and its words, and the defects that cite each default D1 to D16; the head gathers
    /// the serious defects of the specs of P1. Each file is written only when it differs: the
    /// command answers `unchanged` when neither does.
    #[command(name = "dev.spec_index.generate", effect = persist, phase = immediate,
              scope = global, idempotent, errors(SPEC_INDEX_FAILED), example(args = "{}"))]
    pub fn spec_index(
        _args: &NoArgs,
        result: &mut GeneratedFiles,
        _ctx: &mut PersistCtx<'_>,
    ) -> HandlerResult {
        let root = start_root()?;
        let files = conformity_check::spec_index::generate(&root)
            .map_err(|error| command_error(&failed(&error), SPEC_INDEX_FAILED))?;
        *result = write_generated(&root, &files)
            .map_err(|error| command_error(&error, SPEC_INDEX_FAILED))?;
        Ok(applied(result))
    }

    /// What `dev.spec_index.generate` would do.
    #[plan]
    pub fn spec_index_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: format!(
                "writes {} and {} from the specs when they differ",
                conformity_check::spec_index::SPEC_INDEX,
                conformity_check::spec_index::SPEC_HEAD
            ),
            ..Plan::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{TEMPORARY_EXTENSION, failed, write_generated};
    use crate::error::Result;
    use crate::test_support::TemporaryDirectory;

    /// Whether a temporary file of a generator is left in the folder `folder` of `directory`.
    fn temporary_left(directory: &TemporaryDirectory, folder: &str) -> Result<bool> {
        let entries = std::fs::read_dir(directory.path().join(folder)).map_err(
            crate::error::Error::io(crate::words::action::READ, directory.path()),
        )?;
        Ok(entries.flatten().any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .ends_with(TEMPORARY_EXTENSION)
        }))
    }

    /// The two generators, written by the writer of the commands: written when the content
    /// changes, `unchanged` when it does not, and no temporary file left, even when the write
    /// or the rename fails (review of LT4, zone D).
    #[test]
    fn the_generated_files_are_written_only_when_they_change() -> Result<()> {
        // The root of the repository this tool lies in: the generators read its files.
        let root = bench_runner::test_support::repository_root();
        let map = conformity_check::crate_map::generate(root).map_err(|error| failed(&error))?;
        let mut files = vec![(conformity_check::crate_map::CRATE_MAP, map)];
        files.extend(conformity_check::spec_index::generate(root).map_err(|error| failed(&error))?);
        let directory = TemporaryDirectory::create("generated");
        for (path, _) in &files {
            directory.write(path, "former\n");
        }
        let first = write_generated(directory.path(), &files)?;
        assert_eq!(first.written.len(), files.len());
        assert!(first.unchanged.is_empty());
        let second = write_generated(directory.path(), &files)?;
        assert!(second.written.is_empty());
        assert_eq!(second.unchanged.len(), files.len());
        for (path, text) in &files {
            assert_eq!(&directory.read(path)?, text);
        }
        assert!(!temporary_left(&directory, "docs/specs")?);
        // A write that cannot be made (no folder), or a rename over a folder, leaves nothing.
        assert!(write_generated(directory.path(), &[("absent/a.md", "x".to_owned())]).is_err());
        std::fs::create_dir_all(directory.path().join("docs/folder.md/inner")).map_err(
            crate::error::Error::io(crate::words::action::CREATE, directory.path()),
        )?;
        assert!(write_generated(directory.path(), &[("docs/folder.md", "x".to_owned())]).is_err());
        assert!(!temporary_left(&directory, "docs")?);
        Ok(())
    }

    /// A check that stopped on a defect of the tool is a failure of the tool, not a fault of
    /// the repository (review of LT4, zone D, F2).
    #[test]
    fn a_defect_of_the_tool_is_no_violation() {
        let defect = conformity_check::Finding {
            section: conformity_check::Section::Gate,
            severity: conformity_check::Severity::Error,
            kind: conformity_check::CHECK_DEFECT,
            file: "a.rs".to_owned(),
            line: 0,
            message: "stopped".to_owned(),
        };
        let report = conformity_check::Report {
            sections: vec![conformity_check::Section::Gate],
            files: 1,
            findings: vec![defect],
            fingerprints: Vec::new(),
            threads: 1,
        };
        let code = super::commands::verdict(&report)
            .err()
            .map(|error| error.code());
        assert_eq!(code, Some(super::commands::READ_FAILED));
    }
}

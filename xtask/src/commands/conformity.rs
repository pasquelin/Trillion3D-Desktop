//! `dev.conformity.check`, `dev.crate_map.generate` and `dev.spec_index.generate`: the check of
//! the rules of the project and the two generators of development documents, whose logic lives
//! in the conformity package (`conformity_check`, docs/design/workspace.md §15.7), which depends
//! on nothing of the engine; the step `conformity` of `tools/check.sh` runs its binary.

use std::fs;
use std::path::Path;

use conformity_check::{Finding, Report, Section};
use t3dd_command::{command_args, command_result, command_set};

use crate::error::{Error, Result};

/// The arguments of `dev.conformity.check`.
#[command_args]
#[reflect(name = "dev.conformity_check_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConformityArgs {
    /// The sections to check, by name (`provenance`, `languages`, `documentation`,
    /// `structure`, `gate`, `vocabulary`, `clean-code`) or by number (1 to 7); every section
    /// when empty.
    pub sections: Vec<String>,
}

/// One thing the check found.
#[command_result]
#[reflect(name = "dev.conformity_finding", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FindingEntry {
    /// The section, by name.
    #[reflect(trusted)]
    pub section: String,
    /// Its stable identifier (`docs/manual/workspace-tools.md`).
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
            files: u32::try_from(report.files).unwrap_or(u32::MAX),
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
                    Section::ALL
                        .iter()
                        .map(|section| section.name())
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
            })
        })
        .collect()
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
        if let Err(error) = fs::write(&temporary, text) {
            // A write that fails on the way leaves nothing behind either.
            let _removed = fs::remove_file(&temporary).is_ok();
            return Err(Error::io("write", &temporary)(error));
        }
        if let Err(error) = fs::rename(&temporary, &target) {
            // Nothing is left behind when the rename fails.
            let _removed = fs::remove_file(&temporary).is_ok();
            return Err(Error::io("rename", &target)(error));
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

/// The generator's error as an error of the tool.
fn generate_error(error: &conformity_check::crate_map::GenerateError) -> Error {
    Error::Failed {
        message: error.to_string(),
    }
}

/// The commands of the conformity check and of the generators.
#[command_set]
pub mod commands {
    use t3dd_command::{
        Applied, CommandError, HandlerResult, NoArgs, ObserveCtx, PersistCtx, Plan,
    };

    use super::{
        ConformityArgs, ConformityReport, GeneratedFiles, applied, chosen_sections, generate_error,
        write_generated,
    };
    use crate::commands::{command_error, start_root};
    use crate::error::Error;

    t3dd_base::error_code!(
        /// The repository breaks a rule of the project: the result lists each error.
        pub VIOLATIONS = "dev.conformity.violations"
    );
    t3dd_base::error_code!(
        /// The check could not list the files of the repository.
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
    /// line.
    #[command(name = "dev.conformity.check", effect = observe, phase = immediate,
              scope = global, idempotent, errors(VIOLATIONS, READ_FAILED),
              example(args = r#"{"sections": ["vocabulary", "7"]}"#))]
    pub fn check(
        args: &ConformityArgs,
        result: &mut ConformityReport,
        _ctx: &ObserveCtx<'_>,
    ) -> HandlerResult {
        let sections =
            chosen_sections(&args.sections).map_err(|error| command_error(&error, READ_FAILED))?;
        let root = start_root()?;
        let report = conformity_check::check(&root, &sections).map_err(|error| {
            command_error(
                &Error::Failed {
                    message: error.to_string(),
                },
                READ_FAILED,
            )
        })?;
        *result = ConformityReport::of(&report);
        if result.passed {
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
        Ok(Plan {
            summary: if sections.is_empty() {
                "reads the files git lists and checks every section; changes nothing".to_owned()
            } else {
                format!(
                    "reads the files git lists and checks {}; changes nothing",
                    sections
                        .iter()
                        .map(|section| section.name())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            },
            ..Plan::default()
        })
    }

    /// Write the map of the crates, `docs/architecture/crates.md`, from `tools/crates.tsv`.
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
            .map_err(|error| command_error(&generate_error(&error), CRATE_MAP_FAILED))?;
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

    /// Write the index of the specs and the head of the specs of P1 from the specs.
    ///
    /// The files are `docs/specs/README.md` and `docs/specs/core.md`. The index counts, per spec, its defects, the serious ones, its requirements, its
    /// questions, its assertions to check and its words, and the defects that cite each default
    /// D1 to D16; the head gathers the serious defects of the specs of P1. Each file is written
    /// only when it differs: the command answers `unchanged` when neither does.
    #[command(name = "dev.spec_index.generate", effect = persist, phase = immediate,
              scope = global, idempotent, errors(SPEC_INDEX_FAILED), example(args = "{}"))]
    pub fn spec_index(
        _args: &NoArgs,
        result: &mut GeneratedFiles,
        _ctx: &mut PersistCtx<'_>,
    ) -> HandlerResult {
        let root = start_root()?;
        let files = conformity_check::spec_index::generate(&root)
            .map_err(|error| command_error(&generate_error(&error), SPEC_INDEX_FAILED))?;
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

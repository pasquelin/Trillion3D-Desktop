//! `dev.test_shaders.generate`: the test shaders compiled, their table signed by the key of
//! development of the machine, the package written under the target directory
//! (`crate::test_shaders`; docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md`).

use t3dd_command::{command_args, command_result, command_set};

use crate::settings::{Session, TestShadersSettings};
use crate::test_shaders::{Sealed, SealedArtifact};

/// The arguments of `dev.test_shaders.generate`: whether to make the package again, and the
/// session of its settings, for a trial by hand; the checks pass none.
#[command_args]
#[reflect(name = "dev.test_shaders_generate_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SealArgs {
    /// Make the package again even when nothing changed.
    pub force: bool,
    /// The sources of the test shaders, relative to the root of the repository, each a folder
    /// or a `.slang` file (the setting `dev.test_shaders.sources`): the value of the project, or
    /// the default of the setting, when absent.
    #[reflect(path)]
    pub sources: Option<Vec<String>>,
    /// The folder of the package under the target directory (the setting
    /// `dev.test_shaders.target_dir`): the value of the project, or the default of the setting,
    /// when absent.
    #[reflect(path)]
    pub target_dir: Option<String>,
    /// The path of `slangc` (the setting `dev.test_shaders.slangc`): the value of the project, or
    /// the default of the setting, when absent.
    #[reflect(path)]
    pub slangc: Option<String>,
}

impl SealArgs {
    /// The values these arguments give the settings.
    fn session(&self) -> Session {
        let mut session = Session::new();
        session.give(
            TestShadersSettings::SOURCES,
            self.sources.as_deref().map(t3dd_settings::SettingList::of),
        );
        session.give(TestShadersSettings::TARGET_DIR, self.target_dir.clone());
        session.give(TestShadersSettings::SLANGC, self.slangc.clone());
        session
    }
}

/// One artifact of the package.
#[command_result]
#[reflect(name = "dev.test_shaders_artifact", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArtifactEntry {
    /// Its source, relative to the root of the repository.
    #[reflect(untrusted)]
    pub source: String,
    /// The bytes of its `metallib`.
    #[reflect(unit = "bytes")]
    pub bytes: u64,
    /// The BLAKE3 hash of its `metallib`, in hexadecimal.
    #[reflect(trusted)]
    pub hash: String,
}

impl ArtifactEntry {
    /// The entry of `artifact`.
    fn of(artifact: SealedArtifact) -> Self {
        Self {
            source: artifact.source,
            bytes: artifact.bytes,
            hash: artifact.hash,
        }
    }
}

/// What `dev.test_shaders.generate` did.
#[command_result]
#[reflect(name = "dev.test_shaders_sealed", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SealResult {
    /// Why nothing was compiled: `not_apple`, the system has no Metal; `no_slangc`, `slangc`
    /// was not found. Absent when the package is made.
    #[reflect(trusted)]
    pub skipped: Option<String>,
    /// The folder of the package, whole.
    #[reflect(untrusted)]
    pub package_dir: String,
    /// The public key of development of the machine, 64 hexadecimal digits; empty only on a
    /// system without Metal where it could not be drawn, which signs nothing.
    #[reflect(trusted)]
    pub trust_key: String,
    /// The path of `slangc` and its version, as `slangc -v` writes it; absent when it was not
    /// run.
    #[reflect(untrusted)]
    pub slangc: Option<String>,
    /// Whether the package was made again.
    pub resealed: bool,
    /// The artifacts, by source: none when there is no source yet.
    pub artifacts: Vec<ArtifactEntry>,
    /// The two lines `export` a launch of the tests by hand takes again, one text, which
    /// `tools/check.sh` evaluates; when nothing was compiled, a third, a comment, `# skipped:
    /// <reason>`, which the script reads.
    #[reflect(untrusted)]
    pub shell_exports: String,
}

impl SealResult {
    /// The result of `sealed`.
    fn of(sealed: Sealed) -> Self {
        let shell_exports = crate::test_shaders::shell_exports(&sealed);
        Self {
            skipped: sealed.skipped.map(|skipped| skipped.name().to_owned()),
            package_dir: sealed.package_dir.to_string_lossy().into_owned(),
            trust_key: sealed.trust_key,
            slangc: sealed
                .slangc
                .map(|slangc| format!("{} {}", slangc.path.display(), slangc.version)),
            resealed: sealed.resealed,
            artifacts: sealed
                .artifacts
                .into_iter()
                .map(ArtifactEntry::of)
                .collect(),
            shell_exports,
        }
    }
}

/// The command of the seal of the test shaders.
#[command_set]
pub mod commands {
    use std::env;
    use std::io::{self, Write};

    use t3dd_command::{CommandError, ObserveCtx, PersistCtx, Plan};

    use super::{SealArgs, SealResult};
    use crate::commands::events::{self, topics};
    use crate::commands::{command_error, start_root, surroundings};
    use crate::settings::{self, PROJECT_FILE_INVALID, TestShadersSettings};
    use crate::test_shaders::{self, SealError, SealRequest};
    use crate::workspace::Workspace;

    t3dd_base::error_code!(
        /// A compiler refused a source, `slangc` could not say its version, or `xcrun` is not found:
        /// the message names the source or the program.
        pub COMPILE_FAILED = "dev.test_shaders.compile_failed"
    );
    t3dd_base::error_code!(
        /// The file of the key of development is unreadable, damaged, or its rights are wider
        /// than its owner's; or it could not be made. Never taken back in silence.
        pub KEY_UNREADABLE = "dev.test_shaders.key_unreadable"
    );
    t3dd_base::error_code!(
        /// The package could not be written, or its lock not taken.
        pub WRITE_FAILED = "dev.test_shaders.write_failed"
    );
    t3dd_base::error_code!(
        /// The setting `dev.test_shaders.target_dir` names no folder under the target directory:
        /// `..`, an absolute path, or nothing.
        pub TARGET_DIR_REFUSED = "dev.test_shaders.target_dir_refused"
    );
    t3dd_base::error_code!(
        /// A source could not be read, two make one artifact, or a line `// t3dd-needs:` of its
        /// head is refused: the message names the source.
        pub SOURCES_INVALID = "dev.test_shaders.sources_invalid"
    );
    t3dd_base::error_code!(
        /// The `slangc` the setting `dev.test_shaders.slangc` or the variable `T3DD_SLANGC` names
        /// is not a file.
        pub SLANGC_MISSING = "dev.test_shaders.slangc_missing"
    );
    t3dd_base::error_code!(
        /// The workspace, and its target directory, could not be read from Cargo.
        pub WORKSPACE_UNREADABLE = "dev.test_shaders.workspace_unreadable"
    );

    /// The root of the repository, the settings `args` resolve and the workspace.
    fn asked(
        args: &SealArgs,
    ) -> Result<(std::path::PathBuf, TestShadersSettings, Workspace), CommandError> {
        let root = start_root()?;
        let held: TestShadersSettings = settings::resolve(&root, &args.session())?.set();
        let workspace =
            Workspace::load(&root).map_err(|error| command_error(&error, WORKSPACE_UNREADABLE))?;
        Ok((root, held, workspace))
    }

    /// Seal the test shaders: compile them, sign their table, write their package.
    ///
    /// The table is signed with the key of development of the machine; the package is written
    /// under the target directory.
    ///
    /// Draws the key of development of the machine at its first call, kept in the folder of data
    /// of the person (`t3dd/dev-shader-key/seed`, `0600` in a folder `0700`). On a system with
    /// Metal and with `slangc` (the setting `dev.test_shaders.slangc`, then `T3DD_SLANGC`, each
    /// relative to the root of the repository, then the `PATH`), compiles each source of
    /// `dev.test_shaders.sources` as the engine does by default (`slangc` to a text of Metal, then
    /// `xcrun metal`), writes the table of their BLAKE3 hashes and of what each needs, signed, in the folder of
    /// `dev.test_shaders.target_dir` under the target directory; made again only when a source,
    /// the version of `slangc` or the key changed, or with `force`. Without Metal or without
    /// `slangc` found it compiles nothing and says why (`skipped`); without Metal, a key that
    /// cannot be drawn is said, never a failure. Answers the public key and the folder, and the
    /// two lines `export` that give them to the tests. Fails with
    /// `dev.test_shaders.compile_failed` when a compiler refuses a source or `xcrun` is not found,
    /// `dev.test_shaders.key_unreadable` when the folder or the file of the key is unreadable,
    /// damaged or open to others, `dev.test_shaders.write_failed` when the package cannot be
    /// written, `dev.test_shaders.target_dir_refused` when `dev.test_shaders.target_dir` names
    /// no folder under the target directory, `dev.test_shaders.sources_invalid` when a source
    /// cannot be read or is refused,
    /// `dev.test_shaders.slangc_missing` when the `slangc` named is not a file,
    /// `dev.test_shaders.workspace_unreadable` when Cargo does not give the workspace,
    /// `dev.settings.project_file_invalid` when the project file does not read. Its event,
    /// `dev.test_shaders.sealed`.
    #[command(name = "dev.test_shaders.generate", effect = persist, phase = immediate,
              scope = global,
              errors(COMPILE_FAILED, KEY_UNREADABLE, WRITE_FAILED, TARGET_DIR_REFUSED,
                     SOURCES_INVALID, SLANGC_MISSING, WORKSPACE_UNREADABLE, PROJECT_FILE_INVALID),
              example(args = r#"{"force": false}"#))]
    pub fn generate(args: &SealArgs, ctx: &mut PersistCtx<'_>) -> Result<SealResult, CommandError> {
        let (root, held, workspace) = asked(args)?;
        let around = surroundings();
        let request = SealRequest {
            root: &root,
            target_directory: &workspace.target_directory,
            settings: &held,
            slangc_variable: env::var_os(test_shaders::SLANGC_VARIABLE),
            search_path: env::var_os("PATH"),
            data_folder: around.data_folder.as_deref(),
            metal: test_shaders::host_has_metal(),
            force: args.force,
        };
        let sealed = test_shaders::seal(&request).map_err(|failure| match failure {
            SealError::Compile(error) => command_error(&error, COMPILE_FAILED),
            SealError::Key(error) => command_error(&error, KEY_UNREADABLE),
            SealError::Write(error) => command_error(&error, WRITE_FAILED),
            SealError::TargetDir(error) => command_error(&error, TARGET_DIR_REFUSED),
            SealError::Sources(error) => command_error(&error, SOURCES_INVALID),
            SealError::Slangc(error) => command_error(&error, SLANGC_MISSING),
        })?;
        // Nothing can be done if the error stream itself is closed.
        if let Some(failure) = &sealed.key_failure {
            let _said = writeln!(
                io::stderr(),
                "dev.test_shaders.generate: no key of development on this system without Metal, \
                 where nothing is signed: {failure}"
            )
            .is_ok();
        }
        if sealed.skipped.is_none() && sealed.artifacts.is_empty() {
            let _said = writeln!(
                io::stderr(),
                "dev.test_shaders.generate: no source of test shaders in {}: the package holds \
                 none",
                settings::texts(&held.sources).join(", ")
            )
            .is_ok();
        }
        let [year, release, patch] = sealed
            .slangc
            .as_ref()
            .map_or([0; test_shaders::VERSION_NUMBERS], |slangc| {
                test_shaders::version_numbers(&slangc.version)
            });
        let site = ctx.site();
        events::announce(
            site.registry(),
            site.invocation(),
            &topics::TEST_SHADERS_SEALED,
            [
                events::word(sealed.artifacts.len()),
                u64::from(sealed.resealed),
                year,
                release,
                patch,
                sealed.skipped.map_or(0, test_shaders::Skipped::event_word),
            ],
        );
        Ok(SealResult::of(sealed))
    }

    /// What `dev.test_shaders.generate` would do.
    #[plan]
    pub fn generate_plan(args: &SealArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let (root, held, workspace) = asked(args)?;
        let package = test_shaders::package_dir(&workspace.target_directory, &held)
            .map_err(|error| command_error(&error, TARGET_DIR_REFUSED))?;
        // The paths only: a dry run reads no source.
        let sources = test_shaders::listed_sources(&root, &settings::texts(&held.sources))
            .map_err(|error| command_error(&error, SOURCES_INVALID))?;
        let shown: Vec<&str> = sources.iter().map(|(shown, _, _)| shown.as_str()).collect();
        let key = if test_shaders::development_public_key(surroundings().data_folder.as_deref())
            .is_some()
        {
            "the key of development of the machine exists"
        } else {
            "the key of development of the machine would be drawn"
        };
        Ok(Plan {
            summary: format!(
                "would compile {} with slangc, on a system with Metal, into {}; {key}; writes \
                 nothing now",
                if shown.is_empty() {
                    "no source (none yet)".to_owned()
                } else {
                    shown.join(", ")
                },
                package.display()
            ),
            ..Plan::default()
        })
    }
}

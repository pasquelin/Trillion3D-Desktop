//! `dev.features.list` and `dev.target.check` (`crate::features`).

use t3dd_command::{command_args, command_result, command_set};

use crate::features::{RefusedCall, Selection, TargetReport};

/// The arguments of `dev.features.list`.
#[command_args]
#[reflect(name = "dev.features_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FeaturesListArgs {
    /// The system, among the platforms the marks of features name; this one when absent.
    pub platform: Option<String>,
}

/// The features permitted on a system.
#[command_result]
#[reflect(name = "dev.features_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FeaturesList {
    /// The system.
    #[reflect(trusted)]
    pub platform: String,
    /// The features permitted, as `<crate>/<feature>`.
    #[reflect(untrusted)]
    pub features: Vec<String>,
    /// The one argument of Cargo that turns them on, `--features=…`; empty when there is none.
    #[reflect(untrusted)]
    pub argument: String,
}

/// The selections of `dev.target.check`.
#[command_args]
#[reflect(name = "dev.target_selection", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TargetSelection {
    /// The crates of `kind = "socle"`, for an iOS and an Android target, without linking.
    #[default]
    #[reflect(rename = "socle")]
    Foundation,
    /// The crates of the engine that carry code of Apple's phone and tablet systems, with their
    /// tests, for `aarch64-apple-ios`, then analysed.
    AppleMobile,
    /// The crates marked `web-target = true`, for `wasm32-unknown-unknown`, then analysed.
    Web,
}

impl TargetSelection {
    /// The selection the tool compiles.
    fn to_selection(self) -> Selection {
        match self {
            Self::Foundation => Selection::Foundation,
            Self::AppleMobile => Selection::AppleMobile,
            Self::Web => Selection::Web,
        }
    }
}

/// The arguments of `dev.target.check`.
#[command_args]
#[reflect(name = "dev.target_check_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TargetCheckArgs {
    /// The selection: `socle`, `apple_mobile` or `web`; required.
    pub selection: Option<TargetSelection>,
}

/// A call the analysis for the web refused.
#[command_result]
#[reflect(name = "dev.refused_call", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RefusedCallEntry {
    /// The file, as the compiler names it.
    #[reflect(untrusted)]
    pub file: String,
    /// The line, from 1.
    pub line: u32,
    /// The lint that refused it.
    #[reflect(trusted)]
    pub lint: String,
}

/// What `dev.target.check` did for one target.
#[command_result]
#[reflect(name = "dev.target_outcome", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TargetEntry {
    /// The target.
    #[reflect(trusted)]
    pub target: String,
    /// The step that failed, `check` or `clippy`; absent when none did.
    #[reflect(trusted)]
    pub failed_step: Option<String>,
    /// The options turned on in the pass that failed first, `<crate>/<option>`; empty when
    /// none failed or when the pass with the default options did.
    #[reflect(untrusted)]
    pub failed_options: Vec<String>,
    /// The crates a step refused.
    #[reflect(untrusted)]
    pub refused_crates: Vec<String>,
    /// The calls the analysis for the web refused.
    pub refused_calls: Vec<RefusedCallEntry>,
}

/// What `dev.target.check` did.
#[command_result]
#[reflect(name = "dev.target_check_report", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TargetCheckReport {
    /// The crates selected; none means nothing to compile, and the check passes.
    #[reflect(untrusted)]
    pub crates: Vec<String>,
    /// Each target compiled for, with what it refused.
    pub targets: Vec<TargetEntry>,
}

impl TargetCheckReport {
    /// The report of `report`.
    fn of(report: TargetReport) -> Self {
        let call = |call: RefusedCall| RefusedCallEntry {
            file: call.file,
            line: t3dd_base::noise::saturated_u32_of(call.line),
            lint: call.lint,
        };
        Self {
            crates: report.crates,
            targets: report
                .targets
                .into_iter()
                .map(|outcome| TargetEntry {
                    target: outcome.target.to_owned(),
                    failed_step: outcome.failed_step.map(|step| step.label().to_owned()),
                    failed_options: outcome.failed_options,
                    refused_crates: outcome.refused_crates,
                    refused_calls: outcome.refused_calls.into_iter().map(call).collect(),
                })
                .collect(),
        }
    }
}

/// The commands of the features and the targets.
#[command_set]
pub mod commands {
    use std::io;

    use t3dd_command::{CommandError, ControlCtx, HandlerResult, ObserveCtx, Plan};

    use super::{
        FeaturesList, FeaturesListArgs, TargetCheckArgs, TargetCheckReport, TargetSelection,
    };
    use crate::commands::{command_error, start_directory};
    use crate::crate_graph::platform_features::PLATFORMS;
    use crate::error::Error;
    use crate::features::{check_targets, current_platform, features_argument, permitted_features};

    t3dd_base::error_code!(
        /// The features could not be read.
        pub LIST_FAILED = "dev.features.list_failed"
    );
    t3dd_base::error_code!(
        /// A step refused the selection: the result says which, with what it refused.
        pub STEP_FAILED = "dev.target.step_failed"
    );

    /// List the features permitted on a system, as one argument of Cargo.
    ///
    /// Every feature of the workspace, but those a manifest ties to other systems (DEC-117) and
    /// those that turn such a feature on: what the steps of `tools/check.sh` pass in place of
    /// `--all-features`. Runs `cargo metadata`.
    #[command(name = "dev.features.list", effect = control, phase = immediate, scope = global,
              idempotent, errors(LIST_FAILED), example(args = r#"{"platform": "linux"}"#))]
    pub fn list(
        args: &FeaturesListArgs,
        _ctx: &mut ControlCtx<'_>,
    ) -> Result<FeaturesList, CommandError> {
        let platform = platform_of(args)?;
        let start = start_directory()?;
        let features = permitted_features(&start, &platform)
            .map_err(|error| command_error(&error, LIST_FAILED))?;
        Ok(FeaturesList {
            argument: features_argument(&features),
            platform,
            features,
        })
    }

    /// The system the features are listed for: the one named, among the platforms the marks
    /// of features name, or this one. What the call and its dry run refuse alike.
    fn platform_of(args: &FeaturesListArgs) -> Result<String, CommandError> {
        match &args.platform {
            Some(platform) if PLATFORMS.contains(&platform.as_str()) => Ok(platform.clone()),
            Some(platform) => Err(command_error(
                &Error::Usage(format!(
                    "unknown platform `{platform}`: choose among {}",
                    PLATFORMS.join(", ")
                )),
                LIST_FAILED,
            )),
            None => current_platform().map(str::to_owned).map_err(|error| {
                // This call takes a platform: it says so after the common text.
                let error = match error {
                    Error::Usage(message) => {
                        Error::Usage(format!("{message}; name one with `platform`"))
                    }
                    other => other,
                };
                command_error(&error, LIST_FAILED)
            }),
        }
    }

    /// What `dev.features.list` would do.
    #[plan]
    pub fn list_plan(args: &FeaturesListArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let platform = platform_of(args)?;
        Ok(Plan {
            summary: format!(
                "reads the manifests with `cargo metadata` for the platform {platform}; changes \
                 nothing"
            ),
            ..Plan::default()
        })
    }

    /// Compile a selection of crates for the targets this machine does not run.
    ///
    /// `socle`: the crates of `kind = "socle"` for an iOS and an Android target, without
    /// linking (the C compiler and archiver of the Android kit named by
    /// `CC_aarch64_linux_android` and `AR_aarch64_linux_android`). `apple_mobile`: the crates
    /// of the engine that carry code of Apple's phone and tablet systems (the Metal layer and
    /// the external entry point among them), every target of each, for `aarch64-apple-ios`, then
    /// analysed with the workspace's lints; then, the same way, those with options of their own
    /// behind which such code sits, with them on (`failed_options` says when that pass failed
    /// first); Cargo goes on past a crate that fails, and every crate refused is named.
    /// `web`: the crates marked `web-target = true` for `wasm32-unknown-unknown`, then analysed
    /// with `tools/clippy-web/clippy.toml`. A target not installed is refused (`unavailable`,
    /// `details.reason` = `target_missing`), as a missing compiler of the kit
    /// (`c_compiler_missing`), before anything is compiled; the tooling installs no target (the
    /// CI does; on another machine, only an agreed one, by `rustup target add`). A selection of
    /// no crate passes. A step that
    /// refuses fails the command with `dev.target.step_failed`, the crates and the calls it
    /// refused in the result.
    #[command(name = "dev.target.check", effect = control, phase = immediate, scope = global,
              idempotent, errors(STEP_FAILED), example(args = r#"{"selection": "web"}"#))]
    pub fn check(
        args: &TargetCheckArgs,
        result: &mut TargetCheckReport,
        _ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let selection = selection_of(args)?.to_selection();
        let start = start_directory()?;
        let report = check_targets(&start, selection, &mut io::stderr())
            .map_err(|error| command_error(&error, STEP_FAILED))?;
        let failed = report.failed();
        *result = TargetCheckReport::of(report);
        if failed {
            Err(CommandError::new(
                STEP_FAILED,
                t3dd_base::message!("a step refused the selection"; hint = "the result names, per target, the step, the options of its pass, the crates and the calls refused"),
            ))
        } else {
            Ok(t3dd_command::Applied::Done)
        }
    }

    /// The selection asked for, which must be given: what the call and its dry run refuse
    /// alike.
    fn selection_of(args: &TargetCheckArgs) -> Result<TargetSelection, CommandError> {
        args.selection.ok_or_else(|| {
            command_error(
                &Error::Usage(
                    "`selection` is `socle`, `apple_mobile` or `web`, and must be given".to_owned(),
                ),
                STEP_FAILED,
            )
        })
    }

    /// What `dev.target.check` would do.
    #[plan]
    pub fn check_plan(args: &TargetCheckArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let (selection, analysis) = match selection_of(args)? {
            TargetSelection::Web => ("web", ", then analyses it with `cargo clippy`"),
            TargetSelection::AppleMobile => (
                "apple_mobile",
                ", with every target of each crate, then analyses it with `cargo clippy`; then \
                 the same for the crates with options of their own, with them on",
            ),
            TargetSelection::Foundation => ("socle", ""),
        };
        Ok(Plan {
            summary: format!(
                "compiles the {selection} selection for its targets with `cargo check`{analysis}; \
                 changes nothing in the workspace"
            ),
            ..Plan::default()
        })
    }
}

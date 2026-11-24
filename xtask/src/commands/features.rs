//! `dev.features.list` and `dev.target.check` (`crate::features`).

use t3dd_command::{command_args, command_result, command_set};

use crate::features::{RefusedCall, TargetReport};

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
    Socle,
    /// The crates marked `web-target = true`, for `wasm32-unknown-unknown`, then analysed.
    Web,
}

/// The arguments of `dev.target.check`.
#[command_args]
#[reflect(name = "dev.target_check_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TargetCheckArgs {
    /// The selection: `socle` or `web`; required.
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

/// What `dev.target.check` did.
#[command_result]
#[reflect(name = "dev.target_check_report", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TargetCheckReport {
    /// The targets compiled for.
    #[reflect(trusted)]
    pub targets: Vec<String>,
    /// The crates selected; none means nothing to compile, and the check passes.
    #[reflect(untrusted)]
    pub crates: Vec<String>,
    /// The step that failed, `check` or `clippy`; absent when none did.
    #[reflect(trusted)]
    pub failed_step: Option<String>,
    /// The crates a step refused.
    #[reflect(untrusted)]
    pub refused_crates: Vec<String>,
    /// The calls the analysis for the web refused.
    pub refused_calls: Vec<RefusedCallEntry>,
}

impl TargetCheckReport {
    /// The report of `report`.
    fn of(report: &TargetReport) -> Self {
        let call = |call: &RefusedCall| RefusedCallEntry {
            file: call.file.clone(),
            line: u32::try_from(call.line).unwrap_or(u32::MAX),
            lint: call.lint.clone(),
        };
        Self {
            targets: report
                .targets
                .iter()
                .map(|target| (*target).to_owned())
                .collect(),
            crates: report.crates.clone(),
            failed_step: report.failed_step.map(|step| step.label().to_owned()),
            refused_crates: report.refused_crates.clone(),
            refused_calls: report.refused_calls.iter().map(call).collect(),
        }
    }
}

/// The commands of the features and the targets.
#[command_set]
pub mod commands {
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
        let platform = match &args.platform {
            Some(platform) if PLATFORMS.contains(&platform.as_str()) => platform.clone(),
            Some(platform) => {
                return Err(command_error(
                    &Error::Usage(format!(
                        "unknown platform `{platform}`: choose among {}",
                        PLATFORMS.join(", ")
                    )),
                    LIST_FAILED,
                ));
            }
            None => current_platform().map(str::to_owned).ok_or_else(|| {
                command_error(
                    &Error::Usage(format!(
                        "this system is none of {}: name one with `platform`",
                        PLATFORMS.join(", ")
                    )),
                    LIST_FAILED,
                )
            })?,
        };
        let features = start_directory()
            .and_then(|start| permitted_features(&start, &platform))
            .map_err(|error| command_error(&error, LIST_FAILED))?;
        Ok(FeaturesList {
            argument: features_argument(&features),
            platform,
            features,
        })
    }

    /// What `dev.features.list` would do.
    #[plan]
    pub fn list_plan(
        _args: &FeaturesListArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: "reads the manifests with `cargo metadata`; changes nothing".to_owned(),
            ..Plan::default()
        })
    }

    /// Compile a selection of crates for the targets this machine does not run.
    ///
    /// `socle`: the crates of `kind = "socle"` for an iOS and an Android target, without
    /// linking (the C compiler and archiver of the Android kit named by
    /// `CC_aarch64_linux_android` and `AR_aarch64_linux_android`). `web`: the crates marked
    /// `web-target = true` for `wasm32-unknown-unknown`, then analysed with
    /// `tools/clippy-web/clippy.toml`. A target not installed is refused (`unavailable`,
    /// `details.reason` = `target_missing`), as a missing compiler of the kit
    /// (`c_compiler_missing`), before anything is compiled; the targets are installed by the
    /// CI only. A selection of no crate passes. A step that refuses fails the command with
    /// `dev.target.step_failed`, the crates and the calls it refused in the result.
    #[command(name = "dev.target.check", effect = control, phase = immediate, scope = global,
              idempotent, errors(STEP_FAILED), example(args = r#"{"selection": "web"}"#))]
    pub fn check(
        args: &TargetCheckArgs,
        result: &mut TargetCheckReport,
        _ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let web = match args.selection {
            Some(TargetSelection::Socle) => false,
            Some(TargetSelection::Web) => true,
            None => {
                return Err(command_error(
                    &Error::Usage("`selection` is `socle` or `web`, and must be given".to_owned()),
                    STEP_FAILED,
                ));
            }
        };
        let report = start_directory()
            .and_then(|start| check_targets(&start, web))
            .map_err(|error| command_error(&error, STEP_FAILED))?;
        *result = TargetCheckReport::of(&report);
        match report.failed_step {
            None => Ok(t3dd_command::Applied::Done),
            Some(_) => Err(CommandError::new(
                STEP_FAILED,
                t3dd_base::message!("a step refused the selection"; hint = "the result names the step, the crates and the calls refused"),
            )),
        }
    }

    /// What `dev.target.check` would do.
    #[plan]
    pub fn check_plan(args: &TargetCheckArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: format!(
                "compiles the {} selection for its targets with `cargo check`{}; changes nothing \
                 in the workspace",
                match args.selection {
                    Some(TargetSelection::Web) => "web",
                    Some(TargetSelection::Socle) => "socle",
                    None => "unnamed",
                },
                if args.selection == Some(TargetSelection::Web) {
                    ", then analyses it with `cargo clippy`"
                } else {
                    ""
                }
            ),
            ..Plan::default()
        })
    }
}

//! `dev.notification_bundle.create` and `dev.notification_bundle.clear` (`crate::notification_bundle`).

use t3dd_command::{command_args, command_result, command_set};

/// The arguments of `dev.notification_bundle.create`.
#[command_args]
#[reflect(name = "dev.notification_bundle_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BundleArgs {
    /// Whether the editor is built in its profile of delivery.
    pub release: bool,
}

/// The bundle a command made or removed.
#[command_result]
#[reflect(name = "dev.notification_bundle", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BundleResult {
    /// The bundle; empty when there was none.
    #[reflect(untrusted)]
    pub bundle: String,
    /// The line that opens it, for a person to run: macOS then asks them to allow its notifications.
    /// Empty when it was removed.
    #[reflect(untrusted)]
    pub open: String,
    /// How long it took to write the bundle, sign it and check it, in milliseconds; 0 when it did not
    /// change, or was removed.
    pub took_ms: u64,
}

/// The commands of the bundle of the notifications.
#[command_set]
pub mod commands {
    use std::ffi::OsStr;
    use std::path::{Path, PathBuf};

    use t3dd_command::{
        Applied, CommandError, HandlerResult, NoArgs, ObserveCtx, PersistCtx, Plan,
    };

    use super::{BundleArgs, BundleResult};
    use crate::commands::{command_error, start_root};
    use crate::error::Error;
    use crate::notification_bundle;
    use crate::process::command_line;
    use crate::workspace::Workspace;

    t3dd_base::error_code!(
        /// The bundle could not be made, signed or removed.
        pub BUNDLE_FAILED = "dev.notification_bundle.failed"
    );

    /// The root of the repository and its target directory; refused on a system without bundles.
    fn places() -> Result<(PathBuf, PathBuf), CommandError> {
        if !cfg!(target_os = "macos") {
            let error = Error::Refused {
                message: "only macOS asks a program for a bundle to show its notifications"
                    .to_owned(),
            };
            return Err(command_error(&error, BUNDLE_FAILED));
        }
        let root = start_root()?;
        let workspace =
            Workspace::load(&root).map_err(|error| command_error(&error, BUNDLE_FAILED))?;
        Ok((root, workspace.target_directory))
    }

    fn text(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    /// Put the editor in a bundle signed on this machine, for the notifications of macOS.
    ///
    /// Close the editor opened from the bundle first, or macOS brings the old one back in front.
    /// Builds the editor, has it write its bundle in the folder `notification-bundle` of the target
    /// directory, signs it without an identity and checks the signature. Never opens it, installs
    /// nothing. Answers `unchanged` when the content of the editor did not change: a bundle signed again may have to be
    /// allowed again. macOS alone.
    #[command(name = "dev.notification_bundle.create", effect = persist, phase = immediate,
              scope = global, idempotent, errors(BUNDLE_FAILED),
              example(args = r#"{"release": true}"#))]
    pub fn create(
        args: &BundleArgs,
        result: &mut BundleResult,
        _ctx: &mut PersistCtx<'_>,
    ) -> HandlerResult {
        let (root, target) = places()?;
        let made = notification_bundle::build(&root, &target, args.release)
            .and_then(|program| {
                notification_bundle::create(&program, &notification_bundle::folder(&target))
            })
            .map_err(|error| command_error(&error, BUNDLE_FAILED))?;
        result.bundle = text(&made.bundle);
        result.open = command_line(OsStr::new("open"), [made.bundle.as_os_str()]);
        result.took_ms = u64::try_from(made.took.as_millis()).unwrap_or(u64::MAX);
        Ok(if made.changed {
            Applied::Done
        } else {
            Applied::Unchanged
        })
    }

    /// What `dev.notification_bundle.create` would do.
    #[plan]
    pub fn create_plan(_args: &BundleArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let (_, target) = places()?;
        let folder = notification_bundle::folder(&target);
        Ok(Plan {
            summary: format!(
                "builds the editor, then makes and signs its bundle in {} if the editor changed",
                folder.display()
            ),
            ..Plan::default()
        })
    }

    /// Remove the bundle of the notifications of development.
    ///
    /// Removes the folder `notification-bundle` of the target directory, and nothing else: what the
    /// person allowed stays in the settings of the system, page Notifications. Close the editor opened
    /// from it first. macOS alone.
    #[command(name = "dev.notification_bundle.clear", effect = persist, phase = immediate,
              scope = global, idempotent, errors(BUNDLE_FAILED), example(args = "{}"))]
    pub fn clear(
        _args: &NoArgs,
        result: &mut BundleResult,
        _ctx: &mut PersistCtx<'_>,
    ) -> HandlerResult {
        let (_, target) = places()?;
        let folder = notification_bundle::folder(&target);
        let bundle = notification_bundle::bundle_in(&folder)
            .map_err(|error| command_error(&error, BUNDLE_FAILED))?;
        result.bundle = bundle.as_deref().map(text).unwrap_or_default();
        let removed = notification_bundle::clear(&folder)
            .map_err(|error| command_error(&error, BUNDLE_FAILED))?;
        Ok(if removed {
            Applied::Done
        } else {
            Applied::Unchanged
        })
    }

    /// What `dev.notification_bundle.clear` would remove.
    #[plan]
    pub fn clear_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let (_, target) = places()?;
        let folder = notification_bundle::folder(&target);
        Ok(Plan {
            summary: format!("removes {}, if it exists", folder.display()),
            ..Plan::default()
        })
    }
}

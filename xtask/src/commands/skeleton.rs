//! `dev.crate_skeleton.create` (`crate::crate_skeleton`).

use t3dd_command::{command_args, command_result, command_set};

/// The arguments of `dev.crate_skeleton.create`.
#[command_args]
#[reflect(name = "dev.crate_skeleton_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SkeletonArgs {
    /// The crate to make, a name of `tools/crates.tsv`; every crate of the table not made yet
    /// when absent.
    #[reflect(rename = "crate")]
    pub name: Option<String>,
}

/// The crates `dev.crate_skeleton.create` made.
#[command_result]
#[reflect(name = "dev.crate_skeleton", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SkeletonResult {
    /// The crates made, in the order of the table.
    #[reflect(untrusted)]
    pub created: Vec<String>,
}

/// The command of the skeletons of crates.
#[command_set]
pub mod commands {
    use t3dd_command::{Applied, CommandError, HandlerResult, ObserveCtx, PersistCtx, Plan};

    use super::{SkeletonArgs, SkeletonResult};
    use crate::commands::{command_error, start_root};
    use conformity_check::crate_map::CRATE_TABLE;

    use crate::crate_skeleton;

    t3dd_base::error_code!(
        /// A crate could not be made.
        pub CREATE_FAILED = "dev.crate_skeleton.create_failed"
    );

    /// Make the crates of `tools/crates.tsv` that do not exist yet, empty.
    ///
    /// Each crate made has a manifest that names its work package, its layer and its design,
    /// and a library that says it is empty until its design is validated. A crate whose
    /// manifest exists is never touched: the command is safe to run again, and answers
    /// `unchanged` when it made nothing.
    #[command(name = "dev.crate_skeleton.create", effect = persist, phase = immediate,
              scope = global, idempotent, errors(CREATE_FAILED),
              example(args = r#"{"crate": "t3dd_sky"}"#))]
    pub fn create(
        args: &SkeletonArgs,
        result: &mut SkeletonResult,
        _ctx: &mut PersistCtx<'_>,
    ) -> HandlerResult {
        let root = start_root()?;
        result.created = crate_skeleton::create(&root, args.name.as_deref())
            .map_err(|error| command_error(&error, CREATE_FAILED))?;
        Ok(if result.created.is_empty() {
            Applied::Unchanged
        } else {
            Applied::Done
        })
    }

    /// What `dev.crate_skeleton.create` would do.
    #[plan]
    pub fn create_plan(args: &SkeletonArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        // A crate the table does not hold is refused here as by the run.
        let root = start_root()?;
        crate_skeleton::table_of(&root, args.name.as_deref())
            .map_err(|error| command_error(&error, CREATE_FAILED))?;
        Ok(Plan {
            summary: match &args.name {
                Some(name) => {
                    format!("makes the crate {name} of {CRATE_TABLE} if it does not exist")
                }
                None => format!("makes every crate of {CRATE_TABLE} that does not exist"),
            },
            ..Plan::default()
        })
    }
}

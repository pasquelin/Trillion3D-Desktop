//! The set of the commands of the merge (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/009-surface-de-commande.md §9), which the module `scene` declares with its
//! others.

/// `scene.merge`, on files, in a job; `scene.conflict.list` and `scene.conflict.set`, on a
/// document edited in the track of the call.
#[t3dd_command::command_set(module = "scene")]
pub mod commands {
    use t3dd_base::ErrorCode;
    use t3dd_command::{
        CommandError, ControlCtx, EditCtx, Effect, JobCtx, JobStep, ObserveCtx, Plan, Prepared,
    };

    use crate::merge::apply::{list_conflicts, set_conflict};
    use crate::merge::codes::{
        CONFLICT_NOT_APPLICABLE, CONFLICT_NOT_FOUND, MERGE_FORMATS_DIFFER, MERGE_TOO_MANY_CONFLICTS,
    };
    use crate::merge::forms::{
        ConflictListArgs, ConflictListResult, ConflictSetArgs, ConflictSetResult, MergeArgs,
        MergeResult,
    };
    use crate::merge::job::{merge_prepare, merge_run};
    use crate::project::codes::WRONG_TRACK;

    /// What a merge refuses.
    const MERGE_ERRORS: &[&ErrorCode] = &[
        &MERGE_FORMATS_DIFFER,
        &MERGE_TOO_MANY_CONFLICTS,
        &crate::format::codes::PARSE_FAILED,
        &crate::format::codes::FORMAT_UNKNOWN,
        &crate::format::codes::FORMAT_TOO_NEW,
        &crate::save::codes::PATH_TOO_LONG,
        &t3dd_command::codes::WRITE_TORN,
    ];

    /// Merge two versions of a document, field by field, from the one both started from.
    ///
    /// What one version alone changed is taken; where both changed the same thing differently,
    /// ours stays and the conflict is listed, and kept in the document (`scene.conflict.list`,
    /// `scene.conflict.set`). The document is written to `out` when given, its previous version
    /// kept; nothing is written otherwise.
    #[command(name = "scene.merge", effect = persist, phase = background,
              scope = global, priority = interactive,
              prepared_at_boundary = scene_merge_prepare, checked_by = scene_merge_check,
              example(args = r#"{"base":"project:base.scene.toml","ours":"project:ours.scene.toml","theirs":"project:theirs.scene.toml"}"#),
              errors = MERGE_ERRORS)]
    fn scene_merge(
        _args: &MergeArgs,
        result: &mut MergeResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        merge_run(result, ctx)
    }

    /// What is merged, and where it is written.
    #[plan]
    fn scene_merge_plan(args: &MergeArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: format!(
                "merges {} and {} from {}",
                args.ours, args.theirs, args.base
            ),
            changes: args.out.iter().map(|out| format!("writes {out}")).collect(),
            starts_job: true,
            ..Plan::default()
        })
    }

    fn scene_merge_prepare(
        args: &MergeArgs,
        _result: &mut MergeResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        merge_prepare(args, ctx)
    }

    /// Without `out`, the merge only reads.
    fn scene_merge_check(
        _registry: &t3dd_command::Registry,
        args: &MergeArgs,
        grants: t3dd_command::Grants,
    ) -> Result<bool, CommandError> {
        let effect = if args.out.is_some() {
            Effect::Persist
        } else {
            Effect::Observe
        };
        grants.admits(effect).ok_or_else(|| {
            CommandError::new(
                t3dd_command::codes::PERMISSION_DENIED,
                t3dd_base::message!(
                    "this session is not granted the class {class} this call needs",
                    class = effect.as_str()
                ),
            )
        })
    }

    /// The conflicts of a merge a document keeps: a page, and how many in all.
    #[command(name = "scene.conflict.list", effect = observe, idempotent,
              example(args = r#"{"document":"1v1"}"#),
              errors(WRONG_TRACK))]
    fn conflict_list(
        args: &ConflictListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ConflictListResult, CommandError> {
        list_conflicts(args, ctx)
    }

    /// Settle a conflict of a merge: a version, or a value given, is put where it lies.
    ///
    /// The conflict leaves the document. One step of undo brings both back.
    #[command(name = "scene.conflict.set", effect = edit, undo = step,
              takes_several_boundaries = false,
              example(args = r#"{"document":"1v1","conflict":"8f14e45fceea167a","pick":"theirs"}"#),
              example(args = r#"{"document":"1v1","conflict":"8f14e45fceea167a","value":"2.5"}"#),
              errors(CONFLICT_NOT_FOUND, CONFLICT_NOT_APPLICABLE, WRONG_TRACK))]
    fn conflict_set(
        args: &ConflictSetArgs,
        ctx: &mut EditCtx<'_>,
    ) -> Result<ConflictSetResult, CommandError> {
        set_conflict(args, ctx, "scene.conflict.set")
    }

    /// What would be put where the conflict lies.
    #[plan]
    fn conflict_set_plan(
        args: &ConflictSetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        crate::merge::apply::plan_conflict(args, ctx)
    }
}

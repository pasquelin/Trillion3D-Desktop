//! `scene.merge`: what its preparation takes at the boundary, and its job.

use t3dd_command::persist::StoragePath;
use t3dd_command::{CommandError, ControlCtx, JobCtx, JobStep, Prepared};
use t3dd_reflect::value_as;
use t3dd_settings::commands::SettingsService;

use crate::merge::files::{MergeDocuments, MergeHost, merge_documents};
use crate::merge::forms::{MergeArgs, MergeResult};
use crate::settings::SceneMergeSettings;

/// What the preparation hands to the job.
struct MergeWork {
    documents: MergeDocuments,
    migrate: bool,
}

/// The paths and the setting of the moment.
pub(crate) fn merge_prepare(
    args: &MergeArgs,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    if args.migrate {
        // Refused now rather than by the job.
        MergeHost::of(ctx.registry())?;
    }
    // A host without the settings service runs on the defaults of the declaration.
    let settings = ctx
        .with_module_state::<SettingsService, _>(|service| {
            service
                .registry()
                .current(SceneMergeSettings::DECL, None)
                .and_then(|set| value_as::<SceneMergeSettings>(set))
                .cloned()
        })
        .ok()
        .flatten()
        .unwrap_or_default();
    let documents = MergeDocuments {
        versions: [
            path_of(&args.base)?,
            path_of(&args.ours)?,
            path_of(&args.theirs)?,
        ],
        out: args.out.as_deref().map(path_of).transpose()?,
        max_conflicts: settings.max_conflicts,
    };
    Ok(Prepared::Job(Box::new(MergeWork {
        documents,
        migrate: args.migrate,
    })))
}

fn path_of(text: &str) -> Result<StoragePath, CommandError> {
    StoragePath::parse(text).ok_or_else(|| {
        CommandError::new(
            t3dd_command::codes::INVALID_ARGUMENTS,
            t3dd_base::message!(
                "a path is `root:path`, as `project:scenes/hall.scene.toml`: this one is not"
            ),
        )
    })
}

/// The job: the documents read, merged and, with `out`, written.
pub(crate) fn merge_run(
    result: &mut MergeResult,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let registry = ctx.registry();
    let (documents, migrate) = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<MergeWork>())
        .map(|work| (work.documents.clone(), work.migrate))
        .ok_or_else(|| {
            CommandError::new(
                t3dd_command::codes::INTERNAL,
                t3dd_base::message!("the job of the merge was handed no work"),
            )
        })?;
    let host = migrate.then(|| MergeHost::of(registry)).transpose()?;
    let done = merge_documents(ctx, &documents, host)?;
    if !done.stale.is_empty() {
        let stale: Vec<&StoragePath> = done.stale.iter().collect();
        ctx.remove_files(&stale)?;
    }
    result.conflicts = done.report.conflicts.iter().map(Into::into).collect();
    result.merged = done.report.merged;
    result.written = documents
        .out
        .filter(|_| !ctx.dry_run())
        .map(|out| out.to_text());
    Ok(JobStep::Done)
}

//! The commands `shader_build.*`
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/006-surface-de-commande.md`
//! §9). A program gives them its folders and its settings by [`BuildHost::serve`], once, and takes
//! [`COMMAND_SETS`].
//!
//! Every command that reads or writes a file is a background job: none holds a frame. The build
//! itself sleeps while its compilers run, and the end of one takes it again.

mod host;
#[cfg(feature = "signing")]
mod key;
mod status;
mod views;

use std::sync::Arc;

use t3dd_base::{TickIndex, TrackId};
use t3dd_command::{
    CommandError, EVENT_PAYLOAD_WORDS, FileWrite, InvocationId, JobCtx, JobId, Registry,
    StoragePath, StorageRoot,
};

pub use host::BuildHost;

use host::{JobWaker, Serving, refusal, refusal_text, serving};
use views::{
    AxisRow, BlockedRow, BuildResult, CacheFreed, CacheStatus, CheckResult, ExportArgs,
    ExportedFile, ExportedFiles, GenerateArgs, GeneratedFiles, PackageRow, RunArgs, SourceList,
    SourceRow, StatusResult, VariantList, VariantsArgs,
};

use crate::BuildJob;
use crate::codes::{CHECK_FAILED, COMPILE_FAILED, FILE_EXISTS, UNKNOWN_VARIANT};
use crate::job_cache::JobCache;
use crate::request::{
    BlockedApi, BuildGoal, BuildProfile, BuildProgress, BuildReport, BuildRequest,
};
use crate::variants::{axis_costs, check_budgets, plan};

/// Fixed (format): the whole of a job, in thousandths, as its progress is said.
const WHOLE: u32 = 1_000;

/// The sets of commands of the build, for the program that hosts it.
#[cfg(feature = "signing")]
pub const COMMAND_SETS: &[&t3dd_command::CommandSet] = &[&shader_build::SET, &key::shader_key::SET];

/// The sets of commands of the build, for the program that hosts it: one that holds no key.
#[cfg(not(feature = "signing"))]
pub const COMMAND_SETS: &[&t3dd_command::CommandSet] = &[&shader_build::SET];

/// Emits the event `topic`, its first words `fields`.
fn announce<const N: usize>(registry: &Registry, topic: &str, fields: [u64; N]) {
    let mut words = [0; EVENT_PAYLOAD_WORDS];
    for (word, field) in words.iter_mut().zip(fields) {
        *word = field;
    }
    if let Some(id) = registry.topic(topic) {
        registry.emit(id, TrackId::MAIN, TickIndex(0), InvocationId::NONE, words);
    }
}

/// The number of a job as an event says it.
fn job_word(job: JobId) -> u64 {
    job.raw().to_word()
}

/// A build a command runs: the build, then what it made, kept while its files are written.
struct Running {
    serving: &'static Serving,
    job: BuildJob,
    made: Option<Arc<BuildReport>>,
}

impl Drop for Running {
    /// The place of the build is given back however its command ended, a cancellation included.
    fn drop(&mut self) {
        self.serving.end();
    }
}

/// One step of the command that runs the build `request` gives: the report once every job ended,
/// `None` while compilers run, the command then asleep. With `tells`, each compiler stopped at its
/// deadline is said by an event.
fn step(
    ctx: &mut JobCtx<'_>,
    tells: bool,
    request: impl FnOnce(&'static Serving) -> Result<BuildRequest, CommandError>,
) -> Result<Option<Arc<BuildReport>>, CommandError> {
    let id = ctx.job();
    let registry = ctx.registry();
    let running = ctx.state(|_| {
        let serving = serving().map_err(|error| refusal(&error))?;
        let request = request(serving)?;
        serving.begin(id).map_err(|error| refusal(&error))?;
        let waker = JobWaker {
            registry: serving.host.registry.clone(),
            job: id,
        };
        match BuildJob::start(&request, Box::new(waker)) {
            Ok(job) => Ok(Running {
                serving,
                job,
                made: None,
            }),
            Err(error) => {
                serving.end();
                Err(refusal(&error))
            }
        }
    })?;
    if let Some(made) = &running.made {
        return Ok(Some(Arc::clone(made)));
    }
    let progress = running.job.advance();
    let counts = running.job.counts();
    running.serving.progressed(counts);
    match progress {
        BuildProgress::Running { done, total } => {
            let permille = u64::from(done) * u64::from(WHOLE) / u64::from(total.max(1));
            ctx.progress(u32::try_from(permille).unwrap_or(WHOLE), 0);
            // An end that came since the reading above takes the job again at once.
            ctx.sleep();
            Ok(None)
        }
        BuildProgress::Finished(report) => {
            if tells {
                for _late in report.timed_out() {
                    announce(registry, TIMED_OUT_TOPIC, [job_word(id)]);
                }
            }
            if !report.failures.is_empty() {
                return Err(refusal_text(COMPILE_FAILED, &failures_text(&report)));
            }
            let report = Arc::new(report);
            running.made = Some(Arc::clone(&report));
            Ok(Some(report))
        }
        BuildProgress::Failed(error) => Err(refusal(&error)),
    }
}

/// Fixed (format): the topics of the build.
const FINISHED_TOPIC: &str = "shader_build.finished";
const FAILED_TOPIC: &str = "shader_build.failed";
const TIMED_OUT_TOPIC: &str = "shader_build.job_timed_out";

/// Every failure of `report`, one per line.
fn failures_text(report: &BuildReport) -> String {
    let lines: Vec<String> = report.failures.iter().map(ToString::to_string).collect();
    lines.join("\n")
}

/// The logical path of `relative`, under the root of the project.
fn project_path(relative: &str) -> Result<StoragePath, CommandError> {
    StoragePath::new(StorageRoot::Project, relative)
        .ok_or_else(|| refusal_text(COMPILE_FAILED, &format!("`{relative}` is not a path")))
}

/// Writes `files`, each a path of the project and its bytes, together.
fn write_files(ctx: &mut JobCtx<'_>, files: &[(StoragePath, &[u8])]) -> Result<(), CommandError> {
    let writes: Vec<FileWrite<'_>> = files
        .iter()
        .map(|(path, bytes)| FileWrite { path, bytes })
        .collect();
    if writes.is_empty() {
        return Ok(());
    }
    ctx.replace_files(&writes).map(drop)
}

fn bytes_of(length: usize) -> u64 {
    u64::try_from(length).unwrap_or(u64::MAX)
}

/// The profile of the word `word`: development when it says none.
fn profile_of(word: &str) -> Result<BuildProfile, CommandError> {
    if word.is_empty() {
        return Ok(BuildProfile::Dev);
    }
    BuildProfile::named(word).ok_or_else(|| {
        refusal_text(
            t3dd_command::codes::INVALID_ARGUMENTS,
            &format!("`{word}` is not a profile: dev, release"),
        )
    })
}

/// The build `shader_build.run` asks.
fn run_request(args: &RunArgs, serving: &Serving) -> Result<BuildRequest, CommandError> {
    let profile = profile_of(&args.profile)?;
    let options = serving.options().map_err(|error| refusal(&error))?;
    let (apis, blocked) = serving
        .apis(&args.apis, &options)
        .map_err(|error| refusal(&error))?;
    if apis.is_empty() {
        let why: Vec<&str> = blocked.iter().map(|held| held.why.as_str()).collect();
        return Err(refusal_text(crate::codes::API_BLOCKED, &why.join("\n")));
    }
    let mut request = serving.request(apis, profile, BuildGoal::Packages, options);
    request.leaves_apis = args.apis.is_empty();
    request.first.clone_from(&args.sources);
    Ok(request)
}

/// The rows of the APIs whose chain does not run here, one per API: those a program misses for, then
/// `left`, whose programs are there and do not answer.
fn blocked_rows(serving: &Serving, left: &[BlockedApi]) -> Result<Vec<BlockedRow>, CommandError> {
    let options = serving.options().map_err(|error| refusal(&error))?;
    let blocked = Serving::blocked(&options);
    let mut rows: Vec<BlockedRow> = Vec::with_capacity(blocked.len() + left.len());
    for held in blocked.iter().chain(left) {
        let api = held.api.as_str();
        if rows.iter().all(|row| row.api != api) {
            rows.push(BlockedRow {
                api: api.to_owned(),
                why: held.why.clone(),
            });
        }
    }
    Ok(rows)
}

/// The sources of `report`, as an answer gives them.
fn source_rows(report: &BuildReport) -> Vec<views::BuiltSource> {
    report
        .sources
        .iter()
        .map(|source| views::BuiltSource {
            source: source.source.clone(),
            programs: source.programs,
            pipelines: source.pipelines,
            cache_hits: source.cache_hits,
            compiled: source.compiled,
            compile_ms: u64::try_from(source.duration.as_millis()).unwrap_or(u64::MAX),
        })
        .collect()
}

/// The values of the axes `values`, each `axis=value`, of the recipe `name`, packed: the rank of
/// its manifest, its own, and the word.
fn variant_of(
    serving: &Serving,
    name: &str,
    values: &[String],
) -> Result<(usize, usize, u64), CommandError> {
    let unknown = |what: String| refusal_text(UNKNOWN_VARIANT, &what);
    let manifests = serving.read_manifests().map_err(|error| refusal(&error))?;
    let (manifest, recipe) = manifests
        .iter()
        .enumerate()
        .find_map(|(rank, manifest)| {
            let recipe = manifest
                .recipes
                .iter()
                .position(|recipe| recipe.name == name)?;
            Some((rank, recipe))
        })
        .ok_or_else(|| unknown(format!("no manifest declares the recipe `{name}`")))?;
    let owner = &manifests[manifest];
    // Before its variants are listed: their count has no other bound.
    let budgets = serving.options().map_err(|error| refusal(&error))?.budgets;
    check_budgets(owner, budgets).map_err(|error| refusal(&error))?;
    let plan = plan(&owner.recipes[recipe], &owner.shown).map_err(|error| refusal(&error))?;
    let mut word = 0_u64;
    let mut given = std::collections::BTreeSet::new();
    for value in values {
        let (axis, value) = value
            .split_once('=')
            .and_then(|(axis, value)| Some((axis, value.parse::<u32>().ok()?)))
            .ok_or_else(|| unknown(format!("`{value}` is not `axis=value`")))?;
        let held = plan
            .axes
            .iter()
            .find(|held| held.name == axis && value < held.values)
            .ok_or_else(|| {
                let known: Vec<String> = plan
                    .axes
                    .iter()
                    .map(|held| format!("{} (0 to {})", held.name, held.values - 1))
                    .collect();
                unknown(format!(
                    "`{axis}={value}` is not a value of `{name}`: {}",
                    known.join(", ")
                ))
            })?;
        if !given.insert(axis) {
            return Err(unknown(format!("`{axis}` is given two values")));
        }
        word |= u64::from(value) << held.first_bit;
    }
    Ok((manifest, recipe, word))
}

/// The path of the file of the entry point `entry` when a variant has several: `cover.spv` gives
/// `cover.paint.spv`.
fn path_of_entry(path: &str, entry: &str) -> String {
    let (folder, file) = path.rsplit_once('/').unwrap_or(("", path));
    let named = match file.rsplit_once('.') {
        Some((stem, extension)) => format!("{stem}.{entry}.{extension}"),
        None => format!("{file}.{entry}"),
    };
    if folder.is_empty() {
        named
    } else {
        format!("{folder}/{named}")
    }
}

/// What the check of the project found, one line each.
pub(crate) fn findings(report: &BuildReport) -> Vec<String> {
    report
        .failures
        .iter()
        .map(ToString::to_string)
        .chain(
            report
                .generated
                .iter()
                .filter(|generated| !generated.current)
                .map(|generated| {
                    format!(
                        "{}: out of date: run `shader_build.bindings.generate`",
                        generated.shown
                    )
                }),
        )
        .collect()
}

/// Keeps the cache under its bound, once a build ended.
fn trim(serving: &Serving) -> Result<u64, CommandError> {
    let cache: JobCache = serving.cache().map_err(|error| refusal(&error))?;
    let work_keep = serving.settings().job_cache.work_keep();
    Ok(cache.trim(serving.cache_bytes_most(), work_keep))
}

/// The commands of the build.
#[t3dd_command::command_set]
pub mod shader_build {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, EditCtx, JobCtx, JobState, JobStep, NoArgs, NoResult,
        ObserveCtx, Plan, Prepared, StoragePath,
    };

    use super::{
        AxisRow, BuildGoal, BuildProfile, BuildResult, CHECK_FAILED, CacheFreed, CacheStatus,
        CheckResult, ExportArgs, ExportedFile, ExportedFiles, FAILED_TOPIC, FILE_EXISTS,
        FINISHED_TOPIC, GenerateArgs, GeneratedFiles, PackageRow, RunArgs, SourceList, SourceRow,
        StatusResult, UNKNOWN_VARIANT, VariantList, VariantsArgs, announce, axis_costs,
        blocked_rows, bytes_of, findings, job_word, path_of_entry, profile_of, project_path,
        refusal, refusal_text, run_request, serving, source_rows, step, trim, variant_of,
        write_files,
    };
    use crate::commands::host::package_file;
    use crate::commands::status;

    /// Compile the shaders of the project and write their sealed packages.
    ///
    /// Each entry point is compiled by a process of its own, validated, then sealed by the key of
    /// the profile: the key of development of the machine, or the key of delivery
    /// (`shader_build.key.release_seed`). A result already in the cache of the jobs is taken from
    /// it. Without `apis`, a package is written for each API of the setting `shader_build.apis` whose
    /// compilers are here and answer, and `blocked` says the APIs whose compilers are missing or
    /// silent. `sources` are compiled first; a package is always whole. When a job fails, no package
    /// is written, and the refusal says each failure with its file and line.
    #[command(
        name = "shader_build.run",
        effect = persist,
        undone_by = t3dd_command::BACKUP_RESTORE,
        phase = background,
        scope = global,
        prepared_at_boundary = build_run_prepare,
        applied_at_boundary = build_run_apply,
        example(args = r#"{"profile": "dev"}"#),
    )]
    pub(crate) fn shader_build_run(
        args: &RunArgs,
        out: &mut BuildResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        if ctx.is_cancelled() {
            return Ok(JobStep::Continue);
        }
        let Some(report) = step(ctx, true, |serving| run_request(args, serving))? else {
            return Ok(JobStep::Continue);
        };
        let profile = profile_of(&args.profile)?;
        let files = report
            .packages
            .iter()
            .map(|package| {
                let path = project_path(&package_file(profile, package.api))?;
                Ok((path, package.bytes.as_slice()))
            })
            .collect::<Result<Vec<_>, CommandError>>()?;
        let serving = serving().map_err(|error| refusal(&error))?;
        write_files(ctx, &files)?;
        out.packages = report
            .packages
            .iter()
            .map(|package| PackageRow {
                api: package.api.as_str().to_owned(),
                path: package_file(profile, package.api),
                bytes: bytes_of(package.bytes.len()),
            })
            .collect();
        out.sources = source_rows(&report);
        out.axes = report.axes.iter().map(AxisRow::of).collect();
        out.blocked = blocked_rows(serving, &report.blocked)?;
        if !ctx.dry_run() {
            trim(serving)?;
        }
        announce(
            ctx.registry(),
            FINISHED_TOPIC,
            [
                job_word(ctx.job()),
                bytes_of(report.packages.len()),
                report
                    .sources
                    .iter()
                    .map(|row| u64::from(row.compiled))
                    .sum(),
                report
                    .sources
                    .iter()
                    .map(|row| u64::from(row.cache_hits))
                    .sum(),
            ],
        );
        Ok(JobStep::Done)
    }

    /// The preparation of `shader_build.run`: it takes nothing, and makes the end below applied
    /// however the job ends. A dry run answers its plan alone: nothing is compiled.
    fn build_run_prepare(
        _args: &RunArgs,
        _out: &mut BuildResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        Ok(if ctx.site().dry_run() {
            Prepared::Answered(Applied::Done)
        } else {
            Prepared::Job(Box::new(()))
        })
    }

    /// The end of `shader_build.run`, applied once for each job: one that ended without its
    /// packages is said here and only here, whether it was refused, failed, or was cancelled, its
    /// first step run or not.
    fn build_run_apply(
        _args: &RunArgs,
        _out: &mut BuildResult,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        if ctx.job_outcome() != JobState::Finished {
            // No place for its job: it has no number.
            let job = ctx.job().map_or(0, job_word);
            announce(ctx.site().registry(), FAILED_TOPIC, [job]);
        }
        Ok(JobStep::Done)
    }

    /// What `shader_build.run` would write.
    #[plan]
    fn shader_build_run_plan(args: &RunArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let serving = serving().map_err(|error| refusal(&error))?;
        let request = run_request(args, serving)?;
        Ok(Plan {
            summary: format!(
                "compile the shaders of {} manifests and write {} sealed packages",
                request.manifests.len(),
                request.apis.len()
            ),
            changes: request
                .apis
                .iter()
                .map(|api| package_file(request.profile, *api))
                .collect(),
            starts_job: true,
            ..Plan::default()
        })
    }

    /// Stop the build that runs, each compiler with every process it launched.
    ///
    /// Nothing is written. With no build running, nothing changes.
    #[command(
        name = "shader_build.cancel",
        effect = control,
        scope = global,
        example(args = "{}"),
    )]
    fn shader_build_cancel(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let serving = serving().map_err(|error| refusal(&error))?;
        if let Some(running) = serving.running() {
            // Its job says its end, when a build of packages is what was stopped.
            ctx.site().registry().cancel_job(running.job)?;
        }
        Ok(NoResult::default())
    }

    /// What `shader_build.cancel` would stop.
    #[plan]
    fn shader_build_cancel_plan(
        _args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let running = serving().map_err(|error| refusal(&error))?.running();
        Ok(Plan {
            summary: running.map_or_else(
                || "no build runs".to_owned(),
                |running| {
                    format!(
                        "stop the build at {} of {} jobs",
                        running.done, running.total
                    )
                },
            ),
            ..Plan::default()
        })
    }

    /// Check the shaders of the project without writing a file of it.
    ///
    /// Every program is compiled again and compared with the cache of the jobs, the budgets are
    /// reckoned, and each generated Rust text is compared with what its sources give today. The
    /// programs are those of a delivery, for the APIs of the setting `shader_build.apis`. The refusal
    /// says every finding, one per line. Only the cache of the jobs is written, which can be made
    /// again.
    #[command(
        name = "shader_build.check",
        effect = observe,
        phase = background,
        scope = global,
        example(args = "{}"),
    )]
    pub(crate) fn shader_build_check(
        _args: &NoArgs,
        out: &mut CheckResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        if ctx.is_cancelled() {
            return Ok(JobStep::Continue);
        }
        let report = step(ctx, false, |serving| {
            let options = serving.options().map_err(|error| refusal(&error))?;
            let (apis, _) = serving
                .apis(&[], &options)
                .map_err(|error| refusal(&error))?;
            let mut request =
                serving.request(apis, BuildProfile::Release, BuildGoal::Check, options);
            request.leaves_apis = true;
            Ok(request)
        })?;
        let Some(report) = report else {
            return Ok(JobStep::Continue);
        };
        let found = findings(&report);
        if !found.is_empty() {
            return Err(refusal_text(CHECK_FAILED, &found.join("\n")));
        }
        out.sources = source_rows(&report);
        out.generated = report
            .generated
            .iter()
            .map(|generated| generated.shown.clone())
            .collect();
        let serving = serving().map_err(|error| refusal(&error))?;
        out.blocked = blocked_rows(serving, &report.blocked)?;
        Ok(JobStep::Done)
    }

    /// Say the compilers found and their versions, the APIs blocked, the cache and the build that
    /// runs.
    #[command(
        name = "shader_build.status",
        effect = observe,
        phase = background,
        scope = global,
        example(args = "{}"),
    )]
    pub(crate) fn shader_build_status(
        _args: &NoArgs,
        out: &mut StatusResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        if ctx.is_cancelled() {
            return Ok(JobStep::Continue);
        }
        let Some(tools) = status::step(ctx)? else {
            return Ok(JobStep::Continue);
        };
        let serving = serving().map_err(|error| refusal(&error))?;
        out.blocked = blocked_rows(serving, &status::silent_apis(serving, &tools)?)?;
        out.tools = tools;
        let size = serving.cache().map_err(|error| refusal(&error))?.size();
        out.cache_entries = size.entries;
        out.cache_bytes = size.bytes;
        if let Some(running) = serving.running() {
            out.running = true;
            (out.jobs_done, out.jobs) = (running.done, running.total);
        }
        Ok(JobStep::Done)
    }

    /// List the sources of the shaders, with their language and the recipes that take them.
    #[command(
        name = "shader_build.source.list",
        effect = observe,
        phase = background,
        scope = global,
        example(args = "{}"),
    )]
    pub(crate) fn shader_build_source_list(
        _args: &NoArgs,
        out: &mut SourceList,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let serving = serving().map_err(|error| refusal(&error))?;
        let language = serving.settings().language;
        out.sources.clear();
        for manifest in serving.read_manifests().map_err(|error| refusal(&error))? {
            let mut sources: Vec<&str> = manifest.sources().collect();
            sources.sort_unstable();
            sources.dedup();
            for source in sources {
                let shown = manifest.shown_source(source);
                let language = language.of(&shown).map_err(|line| {
                    refusal_text(
                        crate::codes::LANGUAGE_BLOCKED,
                        &format!("`{line}` of `shader_build.language.per_source` does not read"),
                    )
                })?;
                out.sources.push(SourceRow {
                    language: language.as_str().to_owned(),
                    recipes: manifest
                        .recipes
                        .iter()
                        .filter(|recipe| recipe.takes(source))
                        .map(|recipe| recipe.name.clone())
                        .collect(),
                    source: shown,
                });
            }
        }
        Ok(JobStep::Done)
    }

    /// Say what each axis of the recipes costs in programs and pipelines.
    ///
    /// An axis the last package written did not have is said `added`. Nothing is compiled.
    #[command(
        name = "shader_build.variants.list",
        effect = observe,
        phase = background,
        scope = global,
        example(args = "{}"),
    )]
    pub(crate) fn shader_build_variants_list(
        args: &VariantsArgs,
        out: &mut VariantList,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let serving = serving().map_err(|error| refusal(&error))?;
        out.axes.clear();
        let last = serving.last_axes();
        let mut known = args.source.is_empty();
        for manifest in serving.read_manifests().map_err(|error| refusal(&error))? {
            for recipe in &manifest.recipes {
                if !args.source.is_empty()
                    && !recipe
                        .entries
                        .iter()
                        .any(|entry| args.source == manifest.shown_source(&entry.source))
                {
                    continue;
                }
                known = true;
                let last = last.get(&recipe.name).map(Vec::as_slice);
                out.axes
                    .extend(axis_costs(recipe, last).iter().map(AxisRow::of));
            }
        }
        if !known {
            return Err(refusal_text(
                UNKNOWN_VARIANT,
                &format!("no recipe takes the source `{}`", args.source),
            ));
        }
        Ok(JobStep::Done)
    }

    /// Write the Rust side of the structures the shaders share, and of the recipes.
    ///
    /// One text per crate that has a manifest, `src/shaders/generated.rs`, kept beside its owner
    /// in the repository. Without `source`, every text that is out of date; with it, that of the
    /// manifest that names the source.
    #[command(
        name = "shader_build.bindings.generate",
        effect = persist,
        undone_by = t3dd_command::BACKUP_RESTORE,
        phase = background,
        scope = global,
        example(args = "{}"),
    )]
    pub(crate) fn shader_build_bindings_generate(
        args: &GenerateArgs,
        out: &mut GeneratedFiles,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        if ctx.is_cancelled() {
            return Ok(JobStep::Continue);
        }
        let report = step(ctx, false, |serving| {
            let options = serving.options().map_err(|error| refusal(&error))?;
            let mut request = serving.request(
                Vec::new(),
                BuildProfile::Release,
                BuildGoal::Bindings,
                options,
            );
            if !args.source.is_empty() {
                let manifests = serving.read_manifests().map_err(|error| refusal(&error))?;
                let named = manifests.iter().find(|manifest| {
                    let mut structures = manifest.structures.iter();
                    structures.any(|held| args.source == manifest.shown_source(&held.source))
                });
                let shown = named
                    .map(|manifest| manifest.shown.clone())
                    .ok_or_else(|| {
                        refusal_text(
                            UNKNOWN_VARIANT,
                            &format!("no manifest shares a structure of `{}`", args.source),
                        )
                    })?;
                request.manifests.retain(|file| file.shown == shown);
            }
            Ok(request)
        })?;
        let Some(report) = report else {
            return Ok(JobStep::Continue);
        };
        let files = report
            .generated
            .iter()
            .filter(|generated| !generated.current)
            .map(|generated| {
                Ok((
                    project_path(generated.shown.trim_start_matches("./"))?,
                    generated.text.as_bytes(),
                ))
            })
            .collect::<Result<Vec<_>, CommandError>>()?;
        write_files(ctx, &files)?;
        out.written = files.iter().map(|(path, _)| path.to_text()).collect();
        Ok(JobStep::Done)
    }

    /// What `shader_build.bindings.generate` would write.
    #[plan]
    fn shader_build_bindings_generate_plan(
        _args: &GenerateArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let serving = serving().map_err(|error| refusal(&error))?;
        let manifests = serving.manifests().len();
        Ok(Plan {
            summary: format!(
                "read the structures of {manifests} manifests and write the generated texts that \
                 are out of date"
            ),
            starts_job: true,
            ..Plan::default()
        })
    }

    /// The scopes of a write at the path given: its class, and a person for a file of settings.
    fn artifact_export_check(
        registry: &t3dd_command::Registry,
        args: &ExportArgs,
        grants: t3dd_command::Grants,
    ) -> Result<bool, CommandError> {
        t3dd_command::write_waits_at(registry, t3dd_command::Effect::Persist, &args.path, grants)
    }

    /// Write the compiled bytes of one variant of a recipe to a file.
    ///
    /// `values` gives its axes, each `axis=value`; an axis left out is 0. A variant of several
    /// entry points writes one file each, the name of the entry point before the extension. A file
    /// that exists is refused, unless `replace` is true.
    #[command(
        name = "shader_build.artifact.export",
        effect = persist,
        checked_by = artifact_export_check,
        undone_by = t3dd_command::BACKUP_RESTORE,
        phase = background,
        scope = global,
        example(args = r#"{"recipe": "screen.cover", "values": ["profile=1"], "api": "vulkan", "path": "project:cover.spv"}"#),
    )]
    pub(crate) fn shader_build_artifact_export(
        args: &ExportArgs,
        out: &mut ExportedFiles,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        if ctx.is_cancelled() {
            return Ok(JobStep::Continue);
        }
        let not_a_path = || {
            refusal_text(
                t3dd_command::codes::INVALID_ARGUMENTS,
                &format!("`{}` is not a path `root:relative`", args.path),
            )
        };
        let asked = StoragePath::parse(&args.path).ok_or_else(not_a_path)?;
        let report = step(ctx, false, |serving| {
            let options = serving.options().map_err(|error| refusal(&error))?;
            let (apis, _) = serving
                .apis(core::slice::from_ref(&args.api), &options)
                .map_err(|error| refusal(&error))?;
            let (manifest, recipe, values) = variant_of(serving, &args.recipe, &args.values)?;
            Ok(serving.request(
                apis,
                BuildProfile::Dev,
                BuildGoal::Variant {
                    manifest,
                    recipe,
                    values,
                },
                options,
            ))
        })?;
        let Some(report) = report else {
            return Ok(JobStep::Continue);
        };
        let several = report.artifacts.len() > 1;
        let mut files = Vec::with_capacity(report.artifacts.len());
        for artifact in &report.artifacts {
            let path = if several {
                let relative = path_of_entry(&asked.relative, &artifact.entry);
                StoragePath::new(asked.root, &relative).ok_or_else(not_a_path)?
            } else {
                asked.clone()
            };
            files.push((path, artifact.bytes.as_slice()));
        }
        if !args.replace {
            for (path, _) in &files {
                let exists = ctx
                    .files()
                    .exists(path)
                    .map_err(t3dd_command::StorageError::into_command)?;
                if exists {
                    return Err(refusal_text(
                        FILE_EXISTS,
                        &format!("`{}` exists: give `replace` to replace it", path.to_text()),
                    ));
                }
            }
        }
        write_files(ctx, &files)?;
        out.files = files
            .iter()
            .map(|(path, bytes)| ExportedFile {
                path: path.to_text(),
                bytes: bytes_of(bytes.len()),
            })
            .collect();
        Ok(JobStep::Done)
    }

    /// What `shader_build.artifact.export` would write.
    #[plan]
    fn shader_build_artifact_export_plan(
        args: &ExportArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: format!(
                "compile one variant of `{}` for `{}` and write its bytes to {}",
                args.recipe, args.api, args.path
            ),
            changes: vec![args.path.clone()],
            starts_job: true,
            ..Plan::default()
        })
    }

    /// Say how much the cache of the jobs holds.
    #[command(
        name = "shader_build.job_cache.status",
        effect = observe,
        phase = background,
        scope = global,
        example(args = "{}"),
    )]
    pub(crate) fn shader_build_job_cache_status(
        _args: &NoArgs,
        out: &mut CacheStatus,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let serving = serving().map_err(|error| refusal(&error))?;
        let size = serving.cache().map_err(|error| refusal(&error))?.size();
        out.entries = size.entries;
        out.bytes = size.bytes;
        out.max_bytes = serving.cache_bytes_most();
        out.folder = serving
            .cache_dir(&serving.settings())
            .map_err(|error| refusal(&error))?
            .to_string_lossy()
            .into_owned();
        Ok(JobStep::Done)
    }

    /// Bring the cache of the jobs back under its bound, the oldest results first.
    ///
    /// The bound is `shader_build.job_cache.max_bytes`. A result removed is compiled again when it
    /// is needed.
    #[command(
        name = "shader_build.job_cache.trim",
        effect = persist,
        phase = background,
        scope = global,
        example(args = "{}"),
    )]
    pub(crate) fn shader_build_job_cache_trim(
        _args: &NoArgs,
        out: &mut CacheFreed,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        if !ctx.dry_run() {
            out.freed_bytes = trim(serving().map_err(|error| refusal(&error))?)?;
        }
        Ok(JobStep::Done)
    }

    /// What `shader_build.job_cache.trim` would remove.
    #[plan]
    fn shader_build_job_cache_trim_plan(
        _args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let serving = serving().map_err(|error| refusal(&error))?;
        let held = serving.cache().map_err(|error| refusal(&error))?.size();
        let most = serving.cache_bytes_most();
        Ok(Plan {
            summary: format!("bring the cache of the jobs back to {most} bytes"),
            bytes_given_back: held.bytes.saturating_sub(most),
            starts_job: true,
            ..Plan::default()
        })
    }

    /// Empty the cache of the jobs; cannot be undone.
    ///
    /// The next build compiles everything again. Refused while a build runs.
    #[command(
        name = "shader_build.job_cache.clear",
        effect = destroy,
        no_way_back(reason = "the results kept, which the next builds compile again"),
        phase = background,
        scope = global,
        example(args = "{}"),
    )]
    pub(crate) fn shader_build_job_cache_clear(
        _args: &NoArgs,
        out: &mut CacheFreed,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let serving = serving().map_err(|error| refusal(&error))?;
        if serving.running().is_some() {
            return Err(refusal_text(
                crate::codes::ALREADY_RUNNING,
                "a build runs and reads the cache: wait for its end, or stop it with \
                 `shader_build.cancel`",
            ));
        }
        if !ctx.dry_run() {
            let cache = serving.cache().map_err(|error| refusal(&error))?;
            out.freed_bytes = cache.trim(0, serving.settings().job_cache.work_keep());
        }
        Ok(JobStep::Done)
    }

    /// What `shader_build.job_cache.clear` would remove.
    #[plan]
    fn shader_build_job_cache_clear_plan(
        _args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let serving = serving().map_err(|error| refusal(&error))?;
        let held = serving.cache().map_err(|error| refusal(&error))?.size();
        Ok(Plan {
            summary: format!(
                "the {} results of the cache would be removed and compiled again when needed; \
                 this cannot be undone",
                held.entries
            ),
            bytes_removed: held.bytes,
            starts_job: true,
            ..Plan::default()
        })
    }

    /// A build ended with its packages written.
    ///
    /// Its words: `{job, packages, compiled, cache_hits, 0, 0}`, `job` the number of the job.
    #[event_topic(name = "shader_build.finished")]
    pub type Finished;

    /// A build was refused, failed or was cancelled: nothing was written.
    ///
    /// Its words: `{job, 0, 0, 0, 0, 0}`, `job` the number of the job, whose end says why;
    /// 0 when no place was left for a job. Said once for each `shader_build.run` that ends without
    /// its packages, cancelled before its first step included.
    #[event_topic(name = "shader_build.failed")]
    pub type Failed;

    /// A compiler passed `shader_build.job.deadline_ms`: it was stopped with all it launched.
    ///
    /// Its words: `{job, 0, 0, 0, 0, 0}`, `job` the number of the job of the build.
    #[event_topic(name = "shader_build.job_timed_out")]
    pub type JobTimedOut;
}

//! The commands of the foundation that this crate owns (docs/design/commandes.md §9.1):
//! the domains `command`, `session`, `script`, `job`, `event`, `confirmation`, `history`,
//! `gesture`, `backup`, `persist` and `play`. Declared by hand, as the macros would write
//! them; the facade adds `CORE_SET` to the registry at its step `declare`.

use core::sync::atomic::AtomicU32;

use t3dd_base::{PlayerId, TrackId};
use t3dd_reflect::{FieldFlags, NumericRange, Reflect, Reflected, value_as, value_as_mut};

use crate::codes;
use crate::context::{ControlCtx, EditCtx, ObserveCtx, PersistCtx};
use crate::decl::{
    Applied, CommandDecl, CommandSet, Entry, Example, HandlerResult, Phase, Plan, TopicDecl,
};
use crate::envelope::Status;
use crate::error::{CommandError, built};
use crate::gate::MAIN_TRACK;
use crate::history::{OpenDocuments, UndoRequest, selective_blocked, unknown_document};
use crate::ids::{DocumentId, JobId, StepNumber};
use crate::persist::{self, StoragePath};
use crate::play::{PlayerKnown, PlayerTable};
use crate::reflected::{reflected_choice, reflected_struct};
use crate::registry::Registry;
use crate::settings::LiveSettings;

/// The range of a counter given in arguments (an event, a step, a batch, a gesture): it
/// never passes 2⁵³, so it is a JSON number, as the schema says.
pub(crate) const COUNTER_RANGE: NumericRange = NumericRange::Unsigned {
    min: 0,
    max: 1 << 53,
};

/// The arguments as their type.
fn args<T: Reflect>(args: &dyn Reflect) -> Result<&T, CommandError> {
    value_as::<T>(args).ok_or_else(crate::gate::internal)
}

/// The result as its type.
fn result<T: Reflect>(result: &mut dyn Reflect) -> Result<&mut T, CommandError> {
    value_as_mut::<T>(result).ok_or_else(crate::gate::internal)
}

/// The track named by a number, or the main one.
fn track_of(track: Option<u32>) -> TrackId {
    track
        .and_then(|track| u16::try_from(track).ok())
        .map_or(MAIN_TRACK, TrackId::from_raw)
}

/// The size of a page asked: `default` when 0, at most `max`.
fn page_limit(asked: u32, default: &AtomicU32, max: &AtomicU32) -> u32 {
    match asked {
        0 => LiveSettings::get(default),
        asked => asked.min(LiveSettings::get(max)),
    }
}

reflected_struct! {
    /// No argument.
    pub struct NoArgs = "command.no_args" {}
}

reflected_struct! {
    /// No result beyond the status.
    pub struct NoResult = "command.no_result" {}
}

reflected_struct! {
    /// The arguments of `command.list`.
    pub struct ListArgs = "command.list_args" {
        /// Only the commands of this domain.
        pub domain: Option<String>,
        /// Only the commands of this module.
        pub module: Option<String>,
        /// Only the commands of this class of effect.
        pub effect: Option<String>,
        /// Only the commands available now.
        pub available_only: bool,
        /// The rank to start at, from a previous page.
        pub cursor: u32,
        /// The size of the page; `command.list_limit` when 0, at most `command.list_limit_max`.
        pub limit: u32,
    }
}

reflected_struct! {
    /// One entry of the index.
    pub struct IndexEntry = "command.index_entry" {
        /// The name.
        pub name: String [.with_flags(FieldFlags::TRUSTED)],
        /// One line.
        pub summary: String [.with_flags(FieldFlags::TRUSTED)],
        /// The class of effect.
        pub effect: String [.with_flags(FieldFlags::TRUSTED)],
        /// When it is applied.
        pub phase: String [.with_flags(FieldFlags::TRUSTED)],
        /// Its module; empty for the foundation.
        pub module: String [.with_flags(FieldFlags::TRUSTED)],
        /// Whether it is available now.
        pub available: bool,
        /// Why it is not: the code and the message its call would answer.
        pub reason: String [.with_flags(FieldFlags::TRUSTED)],
    }
}

reflected_struct! {
    /// A page of the index.
    pub struct ListResult = "command.list_result" {
        /// The entries.
        pub commands: Vec<IndexEntry>,
        /// The cursor of the next page; 0 at the end.
        pub next_cursor: u32,
    }
}

fn command_list(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let args = args::<ListArgs>(raw)?;
    let ctx: &ObserveCtx<'_> = ctx;
    let registry = ctx.registry();
    let limit = page_limit(
        args.limit,
        &registry.live.list_limit,
        &registry.live.list_limit_max,
    );
    // The greying reads the availability the gate reads: the same function, the same code,
    // the same reason. Asked only of the commands the filters keep.
    let unavailable = |decl: &CommandDecl, module: &str| {
        if !module.is_empty() && registry.module_on(module) == Some(false) {
            Some(format!(
                "{}: the module {module} is off",
                codes::MODULE_OFF.as_str()
            ))
        } else {
            decl.available
                .and_then(|available| available(ctx).err())
                .map(|error| format!("{}: {}", error.code().as_str(), error.0))
        }
    };
    let mut page = ListResult::default();
    let mut rank = 0_u32;
    for (id, command) in registry.commands.iter().enumerate() {
        let decl = command.decl;
        let module = registry
            .module_of(crate::decl::CommandId(
                u32::try_from(id).unwrap_or(u32::MAX),
            ))
            .unwrap_or_default();
        let keep = args
            .domain
            .as_deref()
            .is_none_or(|domain| crate::grammar::domain_of(decl.name) == domain)
            && args.module.as_deref().is_none_or(|wanted| wanted == module)
            && args
                .effect
                .as_deref()
                .is_none_or(|effect| effect == decl.effect().as_str());
        if !keep || (args.available_only && unavailable(decl, module).is_some()) {
            continue;
        }
        rank += 1;
        if rank <= args.cursor {
            continue;
        }
        if u32::try_from(page.commands.len()).unwrap_or(u32::MAX) >= limit {
            page.next_cursor = rank - 1;
            break;
        }
        let unavailable = if args.available_only {
            None
        } else {
            unavailable(decl, module)
        };
        page.commands.push(IndexEntry {
            name: decl.name.to_owned(),
            summary: if registry.catalog.texts {
                decl.summary.to_owned()
            } else {
                String::new()
            },
            effect: decl.effect().as_str().to_owned(),
            phase: decl.phase.as_str().to_owned(),
            module: module.to_owned(),
            available: unavailable.is_none(),
            reason: unavailable.unwrap_or_default(),
        });
    }
    *result::<ListResult>(out)? = page;
    Ok(Applied::Done)
}

reflected_struct! {
    /// The arguments of `command.search`.
    pub struct SearchArgs = "command.search_args" {
        /// What the command does, in common words.
        pub query: String [.with_length(1, 1024)],
        /// The hits at most; `command.list_limit` when 0.
        pub limit: u32,
    }
}

reflected_struct! {
    /// One hit.
    pub struct SearchHit = "command.search_hit" {
        /// The name.
        pub name: String [.with_flags(FieldFlags::TRUSTED)],
        /// One line.
        pub summary: String [.with_flags(FieldFlags::TRUSTED)],
        /// Its score.
        pub score: f64,
    }
}

reflected_struct! {
    /// The hits, best first.
    pub struct SearchResult = "command.search_result" {
        /// The hits.
        pub hits: Vec<SearchHit>,
    }
}

fn command_search(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let args = args::<SearchArgs>(raw)?;
    let registry = ctx.registry();
    let limit = page_limit(
        args.limit,
        &registry.live.list_limit,
        &registry.live.list_limit_max,
    );
    let hits = registry
        .search
        .search(&args.query, usize::try_from(limit).unwrap_or(usize::MAX));
    let page = result::<SearchResult>(out)?;
    for hit in hits {
        if let Some(command) = registry.commands.get(hit.rank) {
            page.hits.push(SearchHit {
                name: command.decl.name.to_owned(),
                summary: command.decl.summary.to_owned(),
                score: hit.score,
            });
        }
    }
    Ok(Applied::Done)
}

reflected_struct! {
    /// A name of a command.
    pub struct NameArgs = "command.name_args" {
        /// The name.
        pub name: String [.with_length(1, 64)],
    }
}

reflected_struct! {
    /// A text in JSON made by the registry: a description, a catalogue, a script.
    pub struct JsonText = "command.json_text" {
        /// The JSON.
        pub json: String [.with_flags(FieldFlags::TRUSTED)],
    }
}

fn command_describe(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let args = args::<NameArgs>(raw)?;
    let bytes = ctx.registry().describe(&args.name)?;
    result::<JsonText>(out)?.json = String::from_utf8_lossy(bytes).into_owned();
    Ok(Applied::Done)
}

reflected_choice! {
    /// The form of the catalogue.
    pub enum CatalogFormat = "command.catalog_format" {
        /// The compact index.
        Index = "index",
        /// Every description.
        Full = "full",
    }
}

reflected_struct! {
    /// The arguments of `command.get_catalog`.
    pub struct CatalogArgs = "command.catalog_args" {
        /// The form.
        pub format: CatalogFormat,
        /// Only the fingerprint.
        pub fingerprint_only: bool,
    }
}

reflected_struct! {
    /// The catalogue and what it is.
    pub struct CatalogResult = "command.catalog_result" {
        /// The fingerprint.
        pub fingerprint: String [.with_flags(FieldFlags::TRUSTED)],
        /// The level of API.
        pub api_level: u32,
        /// `present` or `absent`.
        pub texts: String [.with_flags(FieldFlags::TRUSTED)],
        /// The modules present.
        pub modules: Vec<String> [.with_flags(FieldFlags::TRUSTED)],
        /// The catalogue, JSON; empty when only the fingerprint was asked.
        pub catalog: String [.with_flags(FieldFlags::TRUSTED)],
    }
}

fn command_get_catalog(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let args = args::<CatalogArgs>(raw)?;
    let registry = ctx.registry();
    let catalog = registry.catalog();
    let page = result::<CatalogResult>(out)?;
    page.fingerprint = catalog.fingerprint.to_string();
    page.api_level = crate::catalog::API_LEVEL;
    page.texts = if catalog.texts { "present" } else { "absent" }.to_owned();
    page.modules = registry.modules().map(str::to_owned).collect();
    if !args.fingerprint_only {
        let bytes = match args.format {
            CatalogFormat::Index => &catalog.index,
            CatalogFormat::Full => &catalog.full,
        };
        page.catalog = String::from_utf8_lossy(bytes).into_owned();
    }
    Ok(Applied::Done)
}

reflected_struct! {
    /// What `command.status` counts.
    pub struct StatusResult = "command.status_result" {
        /// How many times the catalogue was built: once.
        pub catalog_builds: u64,
        /// Calls left for a later boundary by the budget.
        pub deferred_by_budget: u64,
        /// Commands that passed the budget alone.
        pub slow_commands: u64,
        /// Calls refused with `busy`.
        pub busy_refusals: u64,
        /// Envelopes waiting in the outbound queue.
        pub outbound: u64,
        /// Confirmations waiting.
        pub confirmations: u64,
    }
}

fn command_status(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    use core::sync::atomic::Ordering;
    let registry = ctx.registry();
    let now = registry.clock.now().0;
    let page = result::<StatusResult>(out)?;
    page.catalog_builds = registry.catalog_builds();
    page.deferred_by_budget = registry.counters.deferred_by_budget.load(Ordering::Relaxed);
    page.slow_commands = registry.counters.slow_commands.load(Ordering::Relaxed);
    page.busy_refusals = registry.counters.busy_refusals.load(Ordering::Relaxed);
    page.outbound = u64::try_from(registry.outbound.len()).unwrap_or(u64::MAX);
    page.confirmations = u64::try_from(registry.confirmations.count(now)).unwrap_or(u64::MAX);
    Ok(Applied::Done)
}

reflected_struct! {
    /// One time base.
    pub struct TimeBaseEntry = "command.time_base_entry" {
        /// Its name.
        pub name: String [.with_flags(FieldFlags::TRUSTED)],
        /// The rate of its instants.
        pub rate: String [.with_flags(FieldFlags::TRUSTED)],
        /// Whether it is a source of time codes.
        pub timecode: bool,
    }
}

reflected_struct! {
    /// The time bases registered.
    pub struct TimeBaseList = "command.time_base_list" {
        /// The bases.
        pub bases: Vec<TimeBaseEntry>,
    }
}

fn command_time_base_list(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let registry = ctx.registry();
    let page = result::<TimeBaseList>(out)?;
    for base in registry.time_bases() {
        page.bases.push(TimeBaseEntry {
            name: base.name().0.as_str().to_owned(),
            rate: base.rate().to_string(),
            timecode: base.timecode_format().is_some(),
        });
    }
    Ok(Applied::Done)
}

reflected_struct! {
    /// What the host says of itself.
    pub struct SessionInfo = "session.info_result" {
        /// The kind of host.
        pub host: String [.with_flags(FieldFlags::TRUSTED)],
        /// Its profile.
        pub profile: String [.with_flags(FieldFlags::TRUSTED)],
        /// The output of its preparation: `development`, `test` or `production`.
        pub output: String [.with_flags(FieldFlags::TRUSTED)],
        /// Its capabilities.
        pub capabilities: Vec<String> [.with_flags(FieldFlags::TRUSTED)],
        /// The level of API.
        pub api_level: u32,
        /// The fingerprint of the catalogue.
        pub catalog: String [.with_flags(FieldFlags::TRUSTED)],
        /// The generation of the catalogue.
        pub generation: u64,
        /// The conventions of the arguments.
        pub conventions: Vec<String> [.with_flags(FieldFlags::TRUSTED)],
    }
}

/// The conventions of the data of the arguments, as `session.info` gives them.
const CONVENTIONS: &[&str] = &[
    "lengths in meters",
    "durations in seconds, or milliseconds when the name ends in _ms",
    "angles in degrees",
    "64-bit integers past 2^53 as decimal texts",
];

fn session_info(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let registry = ctx.registry();
    let host = registry.host();
    let page = result::<SessionInfo>(out)?;
    page.host = host.kind.as_str().to_owned();
    page.profile = host.profile.as_str().to_owned();
    page.output = host.output.as_str().to_owned();
    page.capabilities = host.capabilities.names().map(str::to_owned).collect();
    page.api_level = crate::catalog::API_LEVEL;
    page.catalog = registry.fingerprint().to_string();
    page.generation = registry.generation();
    page.conventions = CONVENTIONS.iter().map(|text| (*text).to_owned()).collect();
    Ok(Applied::Done)
}

reflected_struct! {
    /// The arguments of `session.list_calls`.
    pub struct CallsArgs = "session.calls_args" {
        /// The track; the main one when absent.
        pub track: Option<u32> [.with_range(NumericRange::Unsigned { min: 0, max: 65_535 })],
        /// The calls after this number of the record (`next` of a previous page).
        pub from: Option<u64> [.with_range(COUNTER_RANGE)],
        /// The size of the page; `command.list_limit` when 0, at most `command.list_limit_max`.
        pub limit: u32,
    }
}

reflected_struct! {
    /// One applied call.
    pub struct CallEntry = "session.call_entry" {
        /// Its number.
        pub invocation: String [.with_flags(FieldFlags::TRUSTED)],
        /// The command.
        pub name: String [.with_flags(FieldFlags::TRUSTED)],
        /// The step.
        pub tick: u64,
        /// Its rank at that step.
        pub rank: u32,
        /// Its status.
        pub status: String [.with_flags(FieldFlags::TRUSTED)],
    }
}

reflected_struct! {
    /// The calls applied.
    pub struct CallList = "session.call_list" {
        /// The calls.
        pub calls: Vec<CallEntry>,
        /// The number to read after for the next page: `from` of the next call.
        pub next: u64 [.with_range(COUNTER_RANGE)],
        /// The calls the ring of the record lost before this page could read them.
        pub missed: u64 [.with_range(COUNTER_RANGE)],
    }
}

fn session_list_calls(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let args = args::<CallsArgs>(raw)?;
    let track = track_of(args.track);
    let registry = ctx.registry();
    let limit = page_limit(
        args.limit,
        &registry.live.list_limit,
        &registry.live.list_limit_max,
    );
    // Read in place in the ring of the record, one page: never a copy of the ring.
    let read = registry.calls_page(
        track,
        args.from.unwrap_or(0),
        usize::try_from(limit).unwrap_or(usize::MAX),
    );
    let page = result::<CallList>(out)?;
    page.next = read.next;
    page.missed = read.missed;
    for call in read.calls {
        page.calls.push(CallEntry {
            invocation: call.invocation().to_string(),
            name: registry
                .decl(crate::decl::CommandId(call.command))
                .map_or_else(String::new, |decl| decl.name.to_owned()),
            tick: call.tick,
            rank: call.rank,
            // The record keeps the status by its rank in `Status`.
            status: [Status::Done, Status::Unchanged, Status::Failed]
                .get(usize::from(call.status))
                .map_or(Status::Pending, |status| *status)
                .as_str()
                .to_owned(),
        });
    }
    Ok(Applied::Done)
}

reflected_struct! {
    /// A script, given whole.
    pub struct ScriptArgs = "script.args" {
        /// The script, `t3dd.script.v1`.
        pub script: String,
    }
}

reflected_struct! {
    /// The errors of a script, by line.
    pub struct ScriptErrors = "script.errors" {
        /// One line per error: its number, its code, its message.
        pub errors: Vec<String> [.with_flags(FieldFlags::UNTRUSTED)],
    }
}

fn script_validate(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let script = crate::record::Script::parse(&args::<ScriptArgs>(raw)?.script)?;
    let errors = ctx.registry().validate_script(&script);
    result::<ScriptErrors>(out)?.errors = errors
        .into_iter()
        .map(|(line, error)| format!("{line}: {error}"))
        .collect();
    Ok(Applied::Done)
}

reflected_struct! {
    /// A job.
    pub struct JobArgs = "job.args" {
        /// The job, `<index>v<generation>`, or a checkpoint `<command>/<file>` to resume.
        pub id: String [.with_length(1, 256)],
        /// How long to wait, in milliseconds, at most `job.wait_max_ms`.
        pub wait_ms: u32,
    }
}

reflected_struct! {
    /// What a job is.
    pub struct JobReport = "job.report" {
        /// The job.
        pub id: String [.with_flags(FieldFlags::TRUSTED)],
        /// Its command.
        pub command: String [.with_flags(FieldFlags::TRUSTED)],
        /// `running`, `paused`, `finished`, `failed`, `cancelled`.
        pub state: String [.with_flags(FieldFlags::TRUSTED)],
        /// Its progress, in thousandths.
        pub progress_permille: u32,
        /// Its stage.
        pub stage: u32,
        /// The code of its error, when failed.
        pub error: String [.with_flags(FieldFlags::TRUSTED)],
        /// Its final envelope, JSON, when over.
        pub result: String [.with_flags(FieldFlags::UNTRUSTED)],
        /// For `job.cancel`: whether the job stopped (`false`: it had ended, or its end
        /// was already posted).
        pub stopped: bool,
    }
}

fn job_id(text: &str) -> Result<JobId, CommandError> {
    JobId::parse(text).map_err(|_| crate::jobs::unknown_job())
}

fn job_status(raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut ObserveCtx<'_>) -> HandlerResult {
    let id = job_id(&args::<JobArgs>(raw)?.id)?;
    let registry = ctx.registry();
    registry.job_info(id).ok_or_else(crate::jobs::unknown_job)?;
    *result::<JobReport>(out)? = registry.job_report(id);
    Ok(Applied::Done)
}

fn job_wait(raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut ObserveCtx<'_>) -> HandlerResult {
    let args = args::<JobArgs>(raw)?;
    let id = job_id(&args.id)?;
    let registry = ctx.site.registry;
    let info = registry.job_info(id).ok_or_else(crate::jobs::unknown_job)?;
    *result::<JobReport>(out)? = registry.job_report(id);
    if !info.state.is_over()
        && let (Some(deadline), Some(source)) = (
            registry.wait_deadline(args.wait_ms),
            ctx.site.source.as_deref_mut(),
        )
    {
        // One answer, under this call's invocation: the report once the job ends or at the
        // deadline.
        let invocation = ctx.site.invocation;
        let on = crate::jobs::WaitOn::Job {
            job: id,
            report: true,
        };
        if !registry.register_wait(source, invocation, deadline, on) {
            return Err(registry.busy());
        }
        return Ok(Applied::Pending);
    }
    Ok(Applied::Done)
}

fn job_cancel(raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut ControlCtx<'_>) -> HandlerResult {
    let id = job_id(&args::<JobArgs>(raw)?.id)?;
    let registry = ctx.registry();
    let stopped = registry.cancel_job(id)?;
    *result::<JobReport>(out)? = JobReport {
        stopped,
        ..registry.job_report(id)
    };
    Ok(if stopped {
        Applied::Done
    } else {
        Applied::Unchanged
    })
}

fn job_pause(raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut ControlCtx<'_>) -> HandlerResult {
    let id = job_id(&args::<JobArgs>(raw)?.id)?;
    let registry = ctx.registry();
    registry.pause_job(id)?;
    *result::<JobReport>(out)? = registry.job_report(id);
    Ok(Applied::Done)
}

fn job_resume(raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut ControlCtx<'_>) -> HandlerResult {
    let text = &args::<JobArgs>(raw)?.id;
    let registry = ctx.site.registry;
    if let Ok(id) = JobId::parse(text) {
        registry.resume_job(id)?;
        *result::<JobReport>(out)? = registry.job_report(id);
        return Ok(Applied::Done);
    }
    // `<token>/<command>/<name>.ckpt`, refused before any file otherwise.
    let path = registry.checkpoint_asked(text)?;
    // The job resumed is the caller's (its origin, its author, its scopes) under an
    // invocation of its own, drawn on the caller's thread before the files are reached and
    // kept when this call goes on as a job: its end answers the caller.
    let mut caller = match ctx.site.spawned.take() {
        Some(caller) => caller,
        None => {
            let source = ctx.site.source.as_deref_mut().ok_or_else(no_source)?;
            let (origin, author, grants) = (source.origin, source.author, source.grants);
            crate::envelope::SpawnedCall {
                invocation: registry.job_invocation(Some(source)),
                origin,
                author,
                grants,
                resume: crate::envelope::ResumeStep::Start,
                marked: None,
                giving_back: None,
            }
        }
    };
    let mut envelope =
        crate::envelope::Envelope::new(caller.invocation, MAIN_TRACK, caller.origin, caller.author);
    envelope.grants = caller.grants;
    let resumed = match ctx.site.files() {
        Ok(mut files) => registry.resume_checkpoint(&mut files, &path, &mut envelope, &mut caller),
        Err(error) => Err(error),
    };
    // Where the resume stands, kept for the next run of this call (and for the job this
    // call goes on as, when it reaches its files there).
    ctx.site.spawned = Some(caller);
    resumed?;
    // What the resume says of itself (a point it could not erase) goes with the call.
    for code in envelope.warnings.codes() {
        ctx.site.warn(*code);
    }
    if let Some(error) = envelope.error {
        return Err(error);
    }
    if let Some(id) = envelope.job {
        *result::<JobReport>(out)? = registry.job_report(id);
    }
    Ok(Applied::Pending)
}

reflected_struct! {
    /// The arguments of `job.list`.
    pub struct JobListArgs = "job.list_args" {
        /// The checkpoints found on the disk instead of the jobs of the process.
        pub resumable: bool,
        /// Only the jobs in this state (`running`, `paused`, `finishing`, `finished`,
        /// `failed`, `cancelled`; for checkpoints, `resumable` or `stale`).
        pub state: Option<String> [.with_length(1, 16)],
        /// The rank to start at, from a previous page.
        pub cursor: u32,
    }
}

reflected_struct! {
    /// The jobs, or the checkpoints.
    pub struct JobList = "job.list" {
        /// One line per job or checkpoint; a page of at most `command.list_limit`.
        pub jobs: Vec<JobReport>,
        /// The cursor of the next page; 0 at the end.
        pub next_cursor: u32,
    }
}

fn job_list(raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut ObserveCtx<'_>) -> HandlerResult {
    let args = args::<JobListArgs>(raw)?;
    let resumable = args.resumable;
    let registry = ctx.site.registry;
    // The files first: on a thread of a frame, the call goes on as a job.
    let checkpoints = if resumable {
        registry.checkpoints(&mut ctx.site().files()?)?
    } else {
        Vec::new()
    };
    let reports = registry
        .jobs
        .listed()
        .filter(|_| !resumable)
        .map(|id| registry.job_report(id))
        .chain(checkpoints.into_iter().map(|checkpoint| {
            JobReport {
                id: checkpoint.path.relative.clone(),
                command: checkpoint.command,
                state: if checkpoint.stale {
                    "stale"
                } else {
                    "resumable"
                }
                .to_owned(),
                stage: checkpoint.stage,
                ..JobReport::default()
            }
        }))
        .filter(|report| {
            args.state
                .as_deref()
                .is_none_or(|state| report.state == state)
        });
    let limit = usize::try_from(LiveSettings::get(&registry.live.list_limit)).unwrap_or(0);
    let start = usize::try_from(args.cursor).unwrap_or(usize::MAX);
    let page = result::<JobList>(out)?;
    for (rank, report) in reports.enumerate().skip(start) {
        if page.jobs.len() >= limit {
            page.next_cursor = u32::try_from(rank).unwrap_or(u32::MAX);
            break;
        }
        page.jobs.push(report);
    }
    Ok(Applied::Done)
}

reflected_struct! {
    /// One topic.
    pub struct TopicEntry = "event.topic_entry" {
        /// Its name.
        pub name: String [.with_flags(FieldFlags::TRUSTED)],
        /// One line.
        pub summary: String [.with_flags(FieldFlags::TRUSTED)],
        /// Its subscribers.
        pub subscribers: u32,
    }
}

reflected_struct! {
    /// The topics.
    pub struct TopicList = "event.topic_list" {
        /// The topics.
        pub topics: Vec<TopicEntry>,
    }
}

fn event_list_topics(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let page = result::<TopicList>(out)?;
    for (decl, subscribers) in ctx.registry().topic_decls() {
        page.topics.push(TopicEntry {
            name: decl.name.to_owned(),
            summary: decl.summary.to_owned(),
            subscribers,
        });
    }
    Ok(Applied::Done)
}

reflected_struct! {
    /// The arguments of `event.read`, `event.subscribe`, `event.unsubscribe`.
    pub struct EventArgs = "event.args" {
        /// The topics.
        pub topics: Vec<String>,
        /// The number to read after.
        pub after: u64 [.with_range(COUNTER_RANGE)],
        /// The events at most; `event.read_limit` when 0.
        pub limit: u32,
        /// Read a subscription of this connection from where it read last, instead of
        /// `topics` after `after`.
        pub subscription: Option<u64> [.with_range(COUNTER_RANGE)],
        /// How long to wait for an event, in milliseconds, at most `event.read_wait_max_ms`.
        pub wait_ms: u32,
    }
}

reflected_struct! {
    /// One event.
    pub struct EventEntry = "event.entry" {
        /// Its global number.
        pub seq: u64,
        /// Its topic.
        pub topic: String [.with_flags(FieldFlags::TRUSTED)],
        /// Its track.
        pub track: u32,
        /// Its step.
        pub tick: u64,
        /// Its payload, as words.
        pub payload: Vec<u64>,
    }
}

reflected_struct! {
    /// What a read found.
    pub struct EventPage = "event.page" {
        /// The events.
        pub events: Vec<EventEntry>,
        /// The number to read after next time.
        pub last: u64 [.with_range(COUNTER_RANGE)],
        /// One line per gap: the topic and the events lost.
        pub gaps: Vec<String> [.with_flags(FieldFlags::TRUSTED)],
    }
}

fn topics_of(
    registry: &Registry,
    names: &[String],
) -> Result<Vec<crate::events::TopicId>, CommandError> {
    names
        .iter()
        .map(|name| {
            registry
                .topic(name)
                .ok_or_else(|| built(codes::NOT_FOUND, format!("no topic {name}")))
        })
        .collect()
}

fn event_read(raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut ObserveCtx<'_>) -> HandlerResult {
    let args = args::<EventArgs>(raw)?;
    let registry = ctx.site.registry;
    let limit = usize::try_from(page_limit(
        args.limit,
        &registry.live.event_read_limit,
        &registry.live.event_read_limit_max,
    ))
    .unwrap_or(usize::MAX);
    if let Some(subscription) = args.subscription {
        let source = ctx.site.source.as_deref().ok_or_else(no_source)?;
        let read = registry.read_subscription(
            source.id(),
            crate::events::SubscriptionId(subscription),
            limit,
        )?;
        *result::<EventPage>(out)? = event_page(registry, read);
        return Ok(Applied::Done);
    }
    let topics = topics_of(registry, &args.topics)?;
    let read = registry.read_events(&topics, args.after, limit);
    // Nothing yet: a bounded wait (`event.read_wait_max_ms`), answered by the endpoint as
    // soon as an event comes, never a blocked thread.
    if read.events.is_empty()
        && read.gaps.is_empty()
        && let Some(deadline) = registry.event_wait_deadline(args.wait_ms)
        && let Some(source) = ctx.site.source.as_deref_mut()
    {
        let invocation = ctx.site.invocation;
        let on = crate::jobs::WaitOn::Events {
            topics,
            after: args.after,
            limit,
        };
        if !registry.register_wait(source, invocation, deadline, on) {
            return Err(registry.busy());
        }
        return Ok(Applied::Pending);
    }
    *result::<EventPage>(out)? = event_page(registry, read);
    Ok(Applied::Done)
}

/// A page of events, as `event.read` answers it.
pub(crate) fn event_page(registry: &Registry, read: crate::events::EventsRead) -> EventPage {
    let name = |topic: u16| {
        registry
            .events
            .topics
            .get(usize::from(topic))
            .map_or("", |topic| topic.decl.name)
    };
    EventPage {
        last: read.last,
        events: read
            .events
            .into_iter()
            .map(|record| EventEntry {
                seq: record.seq,
                topic: name(record.topic).to_owned(),
                track: u32::from(record.track),
                tick: record.tick,
                payload: record.payload.to_vec(),
            })
            .collect(),
        gaps: read
            .gaps
            .iter()
            .map(|(topic, lost)| format!("{}: {lost}", name(*topic)))
            .collect(),
    }
}

/// The refusal of a call that needs its connection and has none (a batch, a script, a
/// system).
fn no_source() -> CommandError {
    built(
        codes::UNAVAILABLE,
        "this command is bound to its connection; a batch, a script or a system has none"
            .to_owned(),
    )
}

reflected_struct! {
    /// A subscription.
    pub struct SubscriptionResult = "event.subscription" {
        /// Its number, for `event.read` and `event.unsubscribe`.
        pub subscription: u64 [.with_range(COUNTER_RANGE)],
    }
}

reflected_struct! {
    /// The arguments of `event.unsubscribe`.
    pub struct UnsubscribeArgs = "event.unsubscribe_args" {
        /// The subscription.
        pub subscription: u64 [.with_range(COUNTER_RANGE)],
    }
}

fn event_subscribe(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    let registry = ctx.site.registry;
    let topics = topics_of(registry, &args::<EventArgs>(raw)?.topics)?;
    // Bound to its connection, which gives it back at its end.
    let source = ctx.site.source.as_deref_mut().ok_or_else(no_source)?;
    let subscription = registry.subscribe(source.id(), &topics).ok_or_else(|| {
        CommandError::new(
            codes::LIMIT_EXCEEDED,
            t3dd_base::message!("too many subscriptions on this topic"),
        )
    })?;
    source.subscriptions.push(subscription);
    result::<SubscriptionResult>(out)?.subscription = subscription.0;
    Ok(Applied::Done)
}

fn event_unsubscribe(
    raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    let registry = ctx.site.registry;
    let id = crate::events::SubscriptionId(args::<UnsubscribeArgs>(raw)?.subscription);
    let source = ctx.site.source.as_deref_mut().ok_or_else(no_source)?;
    // The table of the registry refuses another connection's number.
    registry.unsubscribe(source.id(), id)?;
    source.subscriptions.retain(|kept| *kept != id);
    Ok(Applied::Done)
}

reflected_struct! {
    /// A token of confirmation.
    pub struct TokenArgs = "confirmation.token_args" {
        /// The token, hexadecimal.
        pub token: String [.with_length(1, 32)],
    }
}

reflected_struct! {
    /// The confirmations waiting.
    pub struct ConfirmationList = "confirmation.list" {
        /// The calls waiting.
        pub confirmations: Vec<ConfirmationEntry>,
    }
}

reflected_struct! {
    /// A call waiting for a person.
    pub struct ConfirmationEntry = "confirmation.entry" {
        /// Its token, hexadecimal.
        pub token: String [.with_flags(FieldFlags::TRUSTED)],
        /// Its command.
        pub command: String [.with_flags(FieldFlags::TRUSTED)],
        /// What it would do.
        pub plan: String [.with_flags(FieldFlags::UNTRUSTED)],
    }
}

fn confirmation_list(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let registry = ctx.registry();
    result::<ConfirmationList>(out)?.confirmations = registry
        .confirmations
        .waiting(registry.clock.now().0)
        .into_iter()
        .map(|parked| ConfirmationEntry {
            token: format!("{:x}", parked.token),
            command: parked
                .command
                .and_then(|id| registry.decl(id))
                .map_or_else(String::new, |decl| decl.name.to_owned()),
            plan: parked.plan,
        })
        .collect();
    Ok(Applied::Done)
}

fn token_of(ctx: &ControlCtx<'_>, raw: &dyn Reflect) -> Result<u64, CommandError> {
    // A person approves, by the source of the call: no source (a batch, a script, a system)
    // never approves.
    let approve = ctx
        .site
        .source
        .as_deref()
        .is_some_and(|source| source.grants().approve());
    if !approve {
        return Err(built(
            codes::PERMISSION_DENIED,
            "only a person approves: this session has no scope approve".to_owned(),
        ));
    }
    let text = &args::<TokenArgs>(raw)?.token;
    u64::from_str_radix(text, 16)
        .map_err(|_| built(codes::INVALID_ARGUMENTS, format!("not a token: {text}")))
}

fn confirmation_approve(
    raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    let token = token_of(ctx, raw)?;
    ctx.registry().approve(token)?;
    Ok(Applied::Done)
}

fn confirmation_reject(
    raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    let token = token_of(ctx, raw)?;
    ctx.registry().reject(token)?;
    Ok(Applied::Done)
}

reflected_struct! {
    /// The arguments of `history.*`.
    pub struct HistoryArgs = "history.args" {
        /// The document, by its session handle.
        pub document: String [.with_length(1, 32)],
        /// A step: with `cascade`, undo down to it; alone, the selective path (blocked).
        pub step: Option<u64> [.with_range(COUNTER_RANGE)],
        /// Undo every step down to `step`.
        pub cascade: bool,
        /// Undo the steps of this author: blocked until the reading of the patents.
        pub author: Option<String>,
        /// Undo a group in every document: a batch (the `group` its result gave) or a
        /// gesture; its kind is read in the history.
        pub group: Option<u64> [.with_range(COUNTER_RANGE)],
        /// `history.list`: the rank to start at, from a previous page.
        pub cursor: u32,
        /// `history.list`: the size of the page; `command.list_limit` when 0, at most
        /// `command.list_limit_max`.
        pub limit: u32,
    }
}

reflected_struct! {
    /// One step of a history.
    pub struct StepEntry = "history.step_entry" {
        /// Its number.
        pub step: u64 [.with_range(COUNTER_RANGE)],
        /// The outermost command.
        pub command: String [.with_flags(FieldFlags::TRUSTED)],
        /// Its revision.
        pub revision: u64,
        /// Its bytes.
        pub bytes: u64,
        /// Whether it is applied (undone otherwise, so redoable).
        pub applied: bool,
    }
}

reflected_struct! {
    /// The steps of a document, or what an undo did.
    pub struct HistoryPage = "history.page" {
        /// The steps.
        pub steps: Vec<StepEntry>,
        /// The revision after.
        pub revision: u64,
        /// The bytes set aside or put back.
        pub bytes: u64,
        /// `history.list`: the cursor of the next page; 0 at the end.
        pub next_cursor: u32,
    }
}

fn document_of(text: &str) -> Result<DocumentId, CommandError> {
    DocumentId::parse(text).map_err(|_| unknown_document())
}

/// Writes into `out` the steps of the document of `raw`, every one or only `wanted`.
fn history_steps(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
    wanted: Option<u64>,
) -> Result<(), CommandError> {
    let args = args::<HistoryArgs>(raw)?;
    let document = document_of(&args.document)?;
    let registry = ctx.registry();
    let limit = usize::try_from(page_limit(
        args.limit,
        &registry.live.list_limit,
        &registry.live.list_limit_max,
    ))
    .unwrap_or(usize::MAX);
    let cursor = usize::try_from(args.cursor).unwrap_or(usize::MAX);
    let steps = ctx
        .site
        .steps
        .as_deref_mut()
        .and_then(|steps| steps.store())
        .ok_or_else(unknown_document)?;
    let (list, applied) = steps.steps(document).ok_or_else(unknown_document)?;
    let page = result::<HistoryPage>(out)?;
    for (rank, step) in list.iter().enumerate() {
        if let Some(wanted) = wanted {
            if step.number.0 != wanted {
                continue;
            }
        } else if rank < cursor {
            continue;
        } else if page.steps.len() >= limit {
            page.next_cursor = u32::try_from(rank).unwrap_or(u32::MAX);
            break;
        }
        page.steps.push(StepEntry {
            step: step.number.0,
            command: step.label.to_owned(),
            revision: step.revision.0,
            bytes: u64::try_from(step.entry.bytes()).unwrap_or(u64::MAX),
            applied: rank < applied,
        });
    }
    Ok(())
}

fn history_list(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    history_steps(raw, out, ctx, None)?;
    Ok(Applied::Done)
}

fn history_get(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let wanted = args::<HistoryArgs>(raw)?
        .step
        .ok_or_else(crate::history::unknown_step)?;
    history_steps(raw, out, ctx, Some(wanted))?;
    if result::<HistoryPage>(out)?.steps.is_empty() {
        return Err(crate::history::unknown_step());
    }
    Ok(Applied::Done)
}

fn history_edit(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut EditCtx<'_>,
    nothing: t3dd_base::ErrorCode,
    act: fn(
        &mut crate::history::HistoryStore,
        DocumentId,
        &HistoryArgs,
        &mut OpenDocuments,
        t3dd_base::TickIndex,
    ) -> Result<crate::history::HistoryOutcome, CommandError>,
) -> HandlerResult {
    let args = args::<HistoryArgs>(raw)?;
    let document = document_of(&args.document)?;
    let tick = ctx.site.tick;
    let EditCtx { world, steps, .. } = ctx;
    let store = steps.store().ok_or_else(unknown_document)?;
    let outcome =
        crate::context::with_resource_mut::<OpenDocuments, _>(&mut **world, |documents| {
            act(store, document, args, documents, tick)
        })??;
    if outcome.unfinished {
        // An entry goes on over several boundaries: the call runs again at the next one,
        // still one step; its result is written by the run that ends it.
        ctx.again();
        return Ok(Applied::Done);
    }
    if !outcome.steps.is_empty() {
        ctx.site.registry.history_changed(
            ctx.site.track,
            tick,
            ctx.scope.invocation,
            &outcome.steps,
            outcome.revision,
        );
    }
    let page = result::<HistoryPage>(out)?;
    page.revision = outcome.revision.0;
    page.bytes = outcome.bytes;
    page.steps = outcome
        .steps
        .iter()
        .map(|(_, step)| StepEntry {
            step: step.0,
            ..StepEntry::default()
        })
        .collect();
    if outcome.steps.is_empty() {
        ctx.site.warn(nothing);
        return Ok(Applied::Unchanged);
    }
    Ok(Applied::Done)
}

fn undo_request(
    args: &HistoryArgs,
    store: &crate::history::HistoryStore,
) -> Result<UndoRequest, CommandError> {
    if args.author.is_some() {
        return Err(selective_blocked());
    }
    Ok(match (args.group, args.step, args.cascade) {
        (Some(group), _, _) => UndoRequest::Group(
            store
                .group_numbered(group)
                .ok_or_else(crate::history::unknown_step)?,
        ),
        (None, Some(step), true) => UndoRequest::Cascade(StepNumber(step)),
        (None, Some(step), false) => UndoRequest::Selective(StepNumber(step)),
        (None, None, _) => UndoRequest::Last,
    })
}

fn history_undo(raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut EditCtx<'_>) -> HandlerResult {
    history_edit(
        raw,
        out,
        ctx,
        codes::NOTHING_TO_UNDO,
        |store, document, args, documents, tick| {
            let request = undo_request(args, store)?;
            store.undo(document, request, documents, tick)
        },
    )
}

fn history_redo(raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut EditCtx<'_>) -> HandlerResult {
    history_edit(
        raw,
        out,
        ctx,
        codes::NOTHING_TO_REDO,
        |store, document, _, documents, tick| store.redo(document, documents, tick),
    )
}

fn history_clear(raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut EditCtx<'_>) -> HandlerResult {
    history_edit(
        raw,
        out,
        ctx,
        codes::NOTHING_TO_CLEAR,
        |store, document, _, _, _| store.clear(document),
    )
}

fn history_restore(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut EditCtx<'_>,
) -> HandlerResult {
    history_edit(
        raw,
        out,
        ctx,
        codes::NOTHING_TO_RESTORE,
        |store, document, _, _, _| store.restore(document),
    )
}

reflected_struct! {
    /// The arguments of `gesture.open` and `gesture.close`.
    pub struct GestureArgs = "gesture.args" {
        /// The label of the gesture (`gesture.open`).
        pub label: String [.with_length(0, 64)],
        /// The document (`gesture.open`).
        pub document: Option<String>,
        /// The gesture (`gesture.close`).
        pub id: u64 [.with_range(COUNTER_RANGE)],
    }
}

reflected_struct! {
    /// The gestures open.
    pub struct GestureList = "gesture.list" {
        /// One line per gesture: its number, its document, its label.
        pub gestures: Vec<String> [.with_flags(FieldFlags::UNTRUSTED)],
        /// The gesture opened.
        pub opened: u64,
    }
}

fn gesture_open(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    let args = args::<GestureArgs>(raw)?;
    let document = args.document.as_deref().map(document_of).transpose()?;
    let registry = ctx.site.registry;
    let now = registry.clock.now().0;
    let max_open = LiveSettings::get(&registry.live.gesture_max_open);
    // In the name of the caller: its edits join the gesture until it closes.
    let source = ctx.site.invocation.source;
    let gestures = ctx
        .site
        .gestures
        .as_deref_mut()
        .ok_or_else(crate::context::no_world)?;
    let id = gestures
        .open(
            document,
            source,
            std::borrow::Cow::Owned(args.label.clone()),
            (now, max_open),
            true,
            &registry.counters.groups,
        )
        .ok_or_else(|| {
            CommandError::new(
                codes::LIMIT_EXCEEDED,
                t3dd_base::message!("too many gestures are open on this track"),
            )
        })?;
    result::<GestureList>(out)?.opened = id.0;
    Ok(Applied::Done)
}

fn gesture_close(
    raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    let id = crate::ids::GestureId(args::<GestureArgs>(raw)?.id);
    let gestures = ctx
        .site
        .gestures
        .as_deref_mut()
        .ok_or_else(crate::context::no_world)?;
    if !gestures.close(id) {
        return Ok(Applied::Unchanged);
    }
    emit_at(
        &ctx.site,
        crate::events::CoreTopic::GestureClosed,
        [id.0, crate::boundary::GESTURE_CLOSED, 0],
    );
    Ok(Applied::Done)
}

/// Emits a topic of the core at the track, step and invocation of the call.
fn emit_at(site: &crate::context::CallSite<'_>, topic: crate::events::CoreTopic, words: [u64; 3]) {
    site.registry
        .emit_core(topic, site.track, site.tick, site.invocation, words);
}

/// Emits `play.player.added` or `play.player.removed` for `player` on the call's track.
fn emit_player(
    site: &crate::context::CallSite<'_>,
    topic: crate::events::CoreTopic,
    player: PlayerId,
) {
    emit_at(
        site,
        topic,
        [
            u64::from(site.track.to_raw()),
            u64::from(player.to_raw()),
            0,
        ],
    );
}

reflected_struct! {
    /// The arguments of `gesture.list`.
    pub struct GestureListArgs = "gesture.list_args" {
        /// Only the gestures on this document.
        pub document: Option<String> [.with_length(1, 32)],
        /// The track; the main one when absent.
        pub track: Option<u32> [.with_range(NumericRange::Unsigned { min: 0, max: 65_535 })],
    }
}

/// `gesture.list`: read at once, from what node 1 of the track published.
fn gesture_list(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let args = args::<GestureListArgs>(raw)?;
    let document = args.document.as_deref().map(document_of).transpose()?;
    let track = track_of(args.track);
    let registry = ctx.registry();
    let inbound = registry
        .track(track)
        .ok_or_else(|| crate::gate::unknown_track(track))?;
    let now = registry.clock.now().0;
    result::<GestureList>(out)?.gestures = inbound
        .gestures
        .read()
        .filter(|gesture| document.is_none_or(|wanted| gesture.document == Some(wanted)))
        .map(|gesture| {
            format!(
                "{} {} {} {}ms {}",
                gesture.id.0,
                gesture
                    .document
                    .map_or_else(|| "-".to_owned(), |document| document.to_string()),
                gesture.source,
                now.saturating_sub(gesture.opened_ns) / crate::settings::NS_PER_MS,
                gesture
                    .command
                    .and_then(|id| registry.decl(id))
                    .map_or("gesture.open", |decl| decl.name),
            )
        })
        .collect();
    Ok(Applied::Done)
}

reflected_struct! {
    /// A logical path and a kept copy.
    pub struct BackupArgs = "backup.args" {
        /// The path, `root:relative`.
        pub path: String [.with_length(1, 4096).with_flags(FieldFlags::PATH)],
        /// The copy, 1 for the most recent; 0 for the most recent too.
        pub copy: u32,
    }
}

reflected_struct! {
    /// The kept copies of a path, newest first.
    pub struct BackupList = "backup.list" {
        /// The copies.
        pub copies: Vec<String> [.with_flags(FieldFlags::UNTRUSTED)],
    }
}

fn path_of(text: &str) -> Result<StoragePath, CommandError> {
    StoragePath::parse(text).ok_or_else(|| {
        built(
            codes::INVALID_ARGUMENTS,
            format!("not a logical path `root:relative`: {text}"),
        )
    })
}

/// The kept copies of `path`, newest first.
fn copies_newest_first(
    storage: &mut persist::StorageCalls<'_>,
    path: &StoragePath,
) -> Result<Vec<StoragePath>, CommandError> {
    let mut copies = persist::copies_of(storage, path)?;
    copies.reverse();
    Ok(copies)
}

fn backup_list(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let path = path_of(&args::<BackupArgs>(raw)?.path)?;
    let copies = copies_newest_first(&mut ctx.site().files()?, &path)?;
    result::<BackupList>(out)?.copies = copies.iter().map(StoragePath::to_text).collect();
    Ok(Applied::Done)
}

fn backup_restore(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut PersistCtx<'_>,
) -> HandlerResult {
    let args = args::<BackupArgs>(raw)?;
    let path = path_of(&args.path)?;
    let copies = copies_newest_first(&mut ctx.files()?, &path)?;
    let rank = usize::try_from(args.copy.max(1) - 1).unwrap_or(usize::MAX);
    let copy = copies.get(rank).ok_or_else(|| {
        CommandError::new(
            codes::UNKNOWN_COPY,
            t3dd_base::message!("no kept copy of that number"; hint_command = "backup.list"),
        )
    })?;
    let bytes = ctx.files()?.read(copy).map_err(persist::io)?;
    ctx.replace_file(&path, &bytes)?;
    result::<BackupList>(out)?.copies = vec![copy.to_text()];
    Ok(Applied::Done)
}

reflected_struct! {
    /// The arguments of `persist.pending.resume`.
    pub struct PendingArgs = "persist.pending_args" {
        /// The batch; every one when absent.
        pub batch: Option<String>,
        /// Keep the disk as it is and remove the record.
        pub accept: bool,
    }
}

reflected_struct! {
    /// The interrupted writes, or what their resume did.
    pub struct PendingList = "persist.pending_list" {
        /// One line per batch: its name, its files, and what was done.
        pub writes: Vec<String> [.with_flags(FieldFlags::UNTRUSTED)],
    }
}

fn pending_list(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    result::<PendingList>(out)?.writes = persist::pending_list(&mut ctx.site().files()?)?
        .into_iter()
        .map(|write| {
            let files: Vec<String> = write.files.iter().map(StoragePath::to_text).collect();
            format!("{} {}", write.batch, files.join(" "))
        })
        .collect();
    Ok(Applied::Done)
}

fn pending_resume(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut PersistCtx<'_>,
) -> HandlerResult {
    let args = args::<PendingArgs>(raw)?;
    let registry = ctx.site.registry;
    let outcomes = persist::resume(
        &mut ctx.files()?,
        args.batch.as_deref(),
        args.accept,
        &registry.persist_options(),
    )?;
    // A report for every batch, the torn ones said by their line and a warning.
    if outcomes
        .iter()
        .any(|outcome| outcome.kind == persist::ResumeKind::Torn)
    {
        ctx.site.warn(codes::WRITE_TORN);
    }
    for outcome in &outcomes {
        ctx.site.registry.write_resumed(
            ctx.site.track,
            ctx.site.tick,
            ctx.site.invocation,
            outcome,
        );
    }
    result::<PendingList>(out)?.writes = outcomes
        .iter()
        .map(|outcome| format!("{} {}", outcome.batch, outcome.kind.as_str()))
        .collect();
    Ok(if outcomes.is_empty() {
        Applied::Unchanged
    } else {
        Applied::Done
    })
}

reflected_struct! {
    /// The arguments of `play.*`.
    pub struct PlayArgs = "play.args" {
        /// The player.
        pub player: u32,
        /// The track; the main one when absent.
        pub track: Option<u32> [.with_range(NumericRange::Unsigned { min: 0, max: 65_535 })],
    }
}

reflected_struct! {
    /// One player.
    pub struct PlayerEntry = "play.player_entry" {
        /// Its identity.
        pub player: u32,
        /// Whether it plays on this machine.
        pub local: bool,
        /// Whether it was removed.
        pub removed: bool,
        /// Actions applied.
        pub accepted: u64,
        /// Duplicates refused.
        pub duplicates: u64,
        /// Numbers older than the window.
        pub stale: u64,
        /// Refusals by quota.
        pub rate_limited: u64,
        /// Late actions.
        pub late: u64,
    }
}

reflected_struct! {
    /// The players of a world, or the player bound.
    pub struct PlayerList = "play.player_list" {
        /// The players.
        pub players: Vec<PlayerEntry>,
        /// The player added or bound.
        pub player: u32,
        /// Whether the player bound was removed.
        pub removed: bool,
    }
}

fn play_player_list(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let players = ctx.with_module_state::<PlayerTable, _>(|table| {
        table
            .rows()
            .iter()
            .map(|row| PlayerEntry {
                player: row.id.to_raw(),
                local: row.local,
                removed: row.removed,
                accepted: row.accepted,
                duplicates: row.duplicates,
                stale: row.stale,
                rate_limited: row.rate_limited,
                late: row.late,
            })
            .collect::<Vec<_>>()
    })?;
    result::<PlayerList>(out)?.players = players;
    Ok(Applied::Done)
}

fn play_player_add(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    let added = ctx.with_module_state::<PlayerTable, _>(|table| table.add(true))?;
    let player = added.ok_or_else(|| {
        CommandError::new(
            codes::TOO_MANY_PLAYERS,
            t3dd_base::message!("the table of players of this world is full"),
        )
    })?;
    result::<PlayerList>(out)?.player = player.to_raw();
    emit_player(&ctx.site, crate::events::CoreTopic::PlayerAdded, player);
    Ok(Applied::Done)
}

fn play_player_remove(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    let player = PlayerId::from_raw(args::<PlayArgs>(raw)?.player);
    let removed = ctx.with_module_state::<PlayerTable, _>(|table| table.remove(player))?;
    result::<PlayerList>(out)?.player = player.to_raw();
    if !removed {
        return Ok(Applied::Unchanged);
    }
    emit_player(&ctx.site, crate::events::CoreTopic::PlayerRemoved, player);
    Ok(Applied::Done)
}

fn play_binding_set(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    let args = args::<PlayArgs>(raw)?;
    let track = track_of(args.track);
    let player = PlayerId::from_raw(args.player);
    let registry = ctx.site.registry;
    let known = registry
        .track(track)
        .map_or(PlayerKnown::Unknown, |inbound| {
            inbound.players.knows(player)
        });
    if known != PlayerKnown::Known {
        return Err(CommandError::new(
            codes::UNKNOWN_PLAYER,
            t3dd_base::message!("the published list of players does not know that player"; hint_command = "play.player.list"),
        ));
    }
    let source = ctx.site.source.as_deref_mut().ok_or_else(|| {
        built(
            codes::UNAVAILABLE,
            "a binding belongs to the source that calls".to_owned(),
        )
    })?;
    result::<PlayerList>(out)?.player = player.to_raw();
    if source.bindings.player(track) == player {
        return Ok(Applied::Unchanged);
    }
    source.bindings.set(track, player);
    Ok(Applied::Done)
}

fn play_binding_get(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let track = track_of(args::<PlayArgs>(raw)?.track);
    let registry = ctx.site.registry;
    let player = ctx
        .site
        .source
        .as_deref()
        .map_or(PlayerId::FIRST_LOCAL, |source| {
            source.bindings.player(track)
        });
    let removed = registry
        .track(track)
        .is_some_and(|inbound| inbound.players.knows(player) == PlayerKnown::Removed);
    let page = result::<PlayerList>(out)?;
    page.player = player.to_raw();
    page.removed = removed;
    Ok(Applied::Done)
}

/// The plan of a command whose effect is described by its name: what it would change.
fn plan_by_name(raw: &dyn Reflect, _ctx: &mut ObserveCtx<'_>) -> Result<Plan, CommandError> {
    Ok(Plan {
        summary: "the command would apply as asked".to_owned(),
        changes: vec![serde_json::to_string(&t3dd_reflect::ValueToSerde(raw)).unwrap_or_default()],
        ..Plan::default()
    })
}

/// The plan of a write of files: what would be written.
fn plan_persist(raw: &dyn Reflect, ctx: &mut ObserveCtx<'_>) -> Result<Plan, CommandError> {
    let mut plan = plan_by_name(raw, ctx)?;
    plan.summary = "files would be written, their previous versions kept".to_owned();
    Ok(plan)
}

const EMPTY: &[Example] = &[Example {
    args: "{}",
    result: None,
}];

macro_rules! desc {
    ($ty:ty) => {
        <$ty as Reflected>::TYPE_DESC
    };
}

static COMMAND_LIST: CommandDecl = CommandDecl::new(
    "command.list",
    "List the commands, a page of the index: name, summary, class, phase, module, availability.",
    desc!(ListArgs),
    desc!(ListResult),
    Entry::Observe(command_list),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"domain\":\"job\"}",
    result: None,
}])
.idempotent();
static COMMAND_SEARCH: CommandDecl = CommandDecl::new(
    "command.search",
    "Find commands by what they do, in common English words; best first.",
    desc!(SearchArgs),
    desc!(SearchResult),
    Entry::Observe(command_search),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"query\":\"undo the last edit\"}",
    result: None,
}]);
static COMMAND_DESCRIBE: CommandDecl = CommandDecl::new(
    "command.describe",
    "Describe a command: schemas, details, examples, errors, class, phase, undo.",
    desc!(NameArgs),
    desc!(JsonText),
    Entry::Observe(command_describe),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"name\":\"command.list\"}",
    result: None,
}]);
static COMMAND_GET_CATALOG: CommandDecl = CommandDecl::new(
    "command.get_catalog",
    "Give the catalogue, index or full, with its fingerprint and its level of texts.",
    desc!(CatalogArgs),
    desc!(CatalogResult),
    Entry::Observe(command_get_catalog),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"format\":\"index\",\"fingerprint_only\":true}",
    result: None,
}]);
static COMMAND_STATUS: CommandDecl = CommandDecl::new(
    "command.status",
    "Count the queues, the deferred and slow commands, the builds of the catalogue.",
    desc!(NoArgs),
    desc!(StatusResult),
    Entry::Observe(command_status),
)
.phase(Phase::Immediate)
.examples(EMPTY);
static COMMAND_TIME_BASE_LIST: CommandDecl = CommandDecl::new(
    "command.time_base.list",
    "List the time bases registered: sequences, audio clocks, sources of time codes.",
    desc!(NoArgs),
    desc!(TimeBaseList),
    Entry::Observe(command_time_base_list),
)
.phase(Phase::Immediate)
.examples(EMPTY);
static SESSION_INFO: CommandDecl = CommandDecl::new(
    "session.info",
    "Say what the host is: kind, output, capabilities, level of API, catalogue.",
    desc!(NoArgs),
    desc!(SessionInfo),
    Entry::Observe(session_info),
)
.phase(Phase::Immediate)
.examples(EMPTY);
static SESSION_LIST_CALLS: CommandDecl = CommandDecl::new(
    "session.list_calls",
    "List the calls applied on a track, in their total order.",
    desc!(CallsArgs),
    desc!(CallList),
    Entry::Observe(session_list_calls),
)
.phase(Phase::Immediate)
.examples(EMPTY);
static SESSION_EXPORT_SCRIPT: CommandDecl = CommandDecl::new(
    "session.export_script",
    "Export the calls of this source as a script that replays them, or write it to a path.",
    desc!(crate::scripts::ExportArgs),
    desc!(crate::scripts::ExportResult),
    Entry::Observe(crate::scripts::export_script),
)
.phase(Phase::Immediate)
.examples(EMPTY)
.checked_by(crate::scripts::check_export);
static SCRIPT_RUN: CommandDecl = CommandDecl::new(
    "script.run",
    "Replay a script in a job: its calls at their recorded step or as soon as possible; a report.",
    desc!(crate::scripts::ScriptRunArgs),
    desc!(crate::scripts::ScriptReport),
    Entry::Background {
        effect: crate::decl::Effect::Edit,
        run: crate::scripts::script_run,
    },
)
.job(
    crate::decl::JobPriority::Background,
    crate::decl::Resumable::None,
)
.examples(&[Example {
    args: "{\"script\":\"t3dd.script.v1\\n\",\"timing\":\"asap\"}",
    result: None,
}])
.plan(plan_by_name)
.errors(&[&codes::CHECKPOINT_MISMATCH])
.checked_by(crate::scripts::check_script);
static COMMAND_CALL: CommandDecl = CommandDecl::new(
    crate::batch::CALL_BY_NAME,
    "Call a command by its name, with its arguments: the envelope of that command.",
    desc!(crate::batch::CallByNameArgs),
    desc!(NoResult),
    Entry::Observe(call_by_name_unwrapped),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"name\":\"command.list\",\"args\":{}}",
    result: None,
}])
.checked_by(check_call_by_name);
static COMMAND_RUN_BATCH: CommandDecl = CommandDecl::new(
    crate::batch::RUN_BATCH,
    "Apply several calls at one boundary, in order, all or nothing when atomic; one result.",
    desc!(crate::batch::BatchArgs),
    desc!(crate::batch::BatchResult),
    Entry::Edit(crate::batch::run_batch),
)
.examples(&[Example {
    args: "{\"steps\":[{\"name\":\"command.list\",\"args\":{}}],\"atomic\":true}",
    result: None,
}])
.plan(plan_by_name)
.errors(&[&codes::REF_DANGLING, &codes::LIMIT_EXCEEDED])
.checked_by(crate::batch::check_batch);
static SCRIPT_VALIDATE: CommandDecl = CommandDecl::new(
    "script.validate",
    "Check a script before running it: names, modules, arguments, by line.",
    desc!(ScriptArgs),
    desc!(ScriptErrors),
    Entry::Observe(script_validate),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"script\":\"\"}",
    result: None,
}]);
static JOB_STATUS: CommandDecl = CommandDecl::new(
    "job.status",
    "Read the state, the progress and, once over, the result of a job.",
    desc!(JobArgs),
    desc!(JobReport),
    Entry::Observe(job_status),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"id\":\"0v1\"}",
    result: None,
}]);
static JOB_WAIT: CommandDecl = CommandDecl::new(
    "job.wait",
    "Wait a bounded time for a job; answers running with its progress, never blocks.",
    desc!(JobArgs),
    desc!(JobReport),
    Entry::Observe(job_wait),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"id\":\"0v1\",\"wait_ms\":500}",
    result: None,
}]);
static JOB_CANCEL: CommandDecl = CommandDecl::new(
    "job.cancel",
    "Stop a job; says whether it stopped or had already ended.",
    desc!(JobArgs),
    desc!(JobReport),
    Entry::Control(job_cancel),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"id\":\"0v1\"}",
    result: None,
}])
.plan(plan_by_name);
static JOB_PAUSE: CommandDecl = CommandDecl::new(
    "job.pause",
    "Pause a resumable job: it keeps its progress.",
    desc!(JobArgs),
    desc!(JobReport),
    Entry::Control(job_pause),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"id\":\"0v1\"}",
    result: None,
}])
.plan(plan_by_name);
static JOB_RESUME: CommandDecl = CommandDecl::new(
    "job.resume",
    "Resume a paused job, or a job from its checkpoint after a relaunch.",
    desc!(JobArgs),
    desc!(JobReport),
    Entry::Control(job_resume),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"id\":\"0v1\"}",
    result: None,
}])
.plan(plan_by_name);
static JOB_LIST: CommandDecl = CommandDecl::new(
    "job.list",
    "List the jobs of the process, by state and page; or the checkpoints found on the disk.",
    desc!(JobListArgs),
    desc!(JobList),
    Entry::Observe(job_list),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"resumable\":true}",
    result: None,
}]);
static EVENT_LIST_TOPICS: CommandDecl = CommandDecl::new(
    "event.list_topics",
    "List the topics of events, their payloads and their subscribers.",
    desc!(NoArgs),
    desc!(TopicList),
    Entry::Observe(event_list_topics),
)
.phase(Phase::Immediate)
.examples(EMPTY);
static EVENT_READ: CommandDecl = CommandDecl::new(
    "event.read",
    "Read the events of topics after a number; gaps are said, never silent.",
    desc!(EventArgs),
    desc!(EventPage),
    Entry::Observe(event_read),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"topics\":[\"job.finished\"]}",
    result: None,
}]);
static EVENT_SUBSCRIBE: CommandDecl = CommandDecl::new(
    "event.subscribe",
    "Subscribe to topics: their events are kept for the readers.",
    desc!(EventArgs),
    desc!(SubscriptionResult),
    Entry::Control(event_subscribe),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"topics\":[\"job.finished\"]}",
    result: None,
}])
.plan(plan_by_name);
static EVENT_UNSUBSCRIBE: CommandDecl = CommandDecl::new(
    "event.unsubscribe",
    "End a subscription to topics.",
    desc!(UnsubscribeArgs),
    desc!(NoResult),
    Entry::Control(event_unsubscribe),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"subscription\":1}",
    result: None,
}])
.plan(plan_by_name);
static CONFIRMATION_LIST: CommandDecl = CommandDecl::new(
    "confirmation.list",
    "List the confirmations that wait for a person.",
    desc!(NoArgs),
    desc!(ConfirmationList),
    Entry::Observe(confirmation_list),
)
.phase(Phase::Immediate)
.examples(EMPTY);
static CONFIRMATION_APPROVE: CommandDecl = CommandDecl::new(
    "confirmation.approve",
    "Approve a command that waits for a person; needs the scope approve.",
    desc!(TokenArgs),
    desc!(NoResult),
    Entry::Control(confirmation_approve),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"token\":\"100000001\"}",
    result: None,
}])
.plan(plan_by_name);
static CONFIRMATION_REJECT: CommandDecl = CommandDecl::new(
    "confirmation.reject",
    "Refuse a command that waits for a person; its caller gets cancelled.",
    desc!(TokenArgs),
    desc!(NoResult),
    Entry::Control(confirmation_reject),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"token\":\"100000001\"}",
    result: None,
}])
.plan(plan_by_name);
static HISTORY_LIST: CommandDecl = CommandDecl::new(
    "history.list",
    "List the steps of the history of a document, applied or undone.",
    desc!(HistoryArgs),
    desc!(HistoryPage),
    Entry::Observe(history_list),
)
.examples(&[Example {
    args: "{\"document\":\"0v1\"}",
    result: None,
}]);
static HISTORY_GET: CommandDecl = CommandDecl::new(
    "history.get",
    "Give one step of the history of a document.",
    desc!(HistoryArgs),
    desc!(HistoryPage),
    Entry::Observe(history_get),
)
.examples(&[Example {
    args: "{\"document\":\"0v1\",\"step\":1}",
    result: None,
}]);
static HISTORY_UNDO: CommandDecl = CommandDecl::new(
    "history.undo",
    "Undo the last step of a document, or down to a step with cascade.",
    desc!(HistoryArgs),
    desc!(HistoryPage),
    Entry::Edit(history_undo),
)
.examples(&[Example {
    args: "{\"document\":\"0v1\"}",
    result: None,
}])
.plan(plan_by_name)
.errors(&[
    &codes::SELECTIVE_UNDO_BLOCKED,
    &codes::NOTHING_TO_UNDO,
    &codes::UNKNOWN_STEP,
    &codes::STEP_FAILED,
]);
static HISTORY_REDO: CommandDecl = CommandDecl::new(
    "history.redo",
    "Redo the last undone step of a document.",
    desc!(HistoryArgs),
    desc!(HistoryPage),
    Entry::Edit(history_redo),
)
.examples(&[Example {
    args: "{\"document\":\"0v1\"}",
    result: None,
}])
.plan(plan_by_name)
.errors(&[&codes::NOTHING_TO_REDO, &codes::STEP_FAILED]);
static HISTORY_CLEAR: CommandDecl = CommandDecl::new(
    "history.clear",
    "Set the steps of a document aside; history.restore puts them back.",
    desc!(HistoryArgs),
    desc!(HistoryPage),
    Entry::Edit(history_clear),
)
.examples(&[Example {
    args: "{\"document\":\"0v1\"}",
    result: None,
}])
.plan(plan_by_name)
.undo(crate::decl::UndoKind::Recoverable)
.errors(&[&codes::NOTHING_TO_CLEAR]);
static HISTORY_RESTORE: CommandDecl = CommandDecl::new(
    "history.restore",
    "Put the steps set aside back under the steps done since.",
    desc!(HistoryArgs),
    desc!(HistoryPage),
    Entry::Edit(history_restore),
)
.examples(&[Example {
    args: "{\"document\":\"0v1\"}",
    result: None,
}])
.plan(plan_by_name)
.errors(&[&codes::NOTHING_TO_RESTORE]);
static GESTURE_LIST: CommandDecl = CommandDecl::new(
    "gesture.list",
    "List the gestures open on a track: number, document, source, age, command.",
    desc!(GestureListArgs),
    desc!(GestureList),
    Entry::Observe(gesture_list),
)
.phase(Phase::Immediate)
.examples(EMPTY);
static GESTURE_OPEN: CommandDecl = CommandDecl::new(
    "gesture.open",
    "Open a gesture: the edits of its source until it closes make one step.",
    desc!(GestureArgs),
    desc!(GestureList),
    Entry::Control(gesture_open),
)
.examples(&[Example {
    args: "{\"label\":\"drag\"}",
    result: None,
}])
.plan(plan_by_name);
static GESTURE_CLOSE: CommandDecl = CommandDecl::new(
    "gesture.close",
    "Close a gesture.",
    desc!(GestureArgs),
    desc!(GestureList),
    Entry::Control(gesture_close),
)
.examples(&[Example {
    args: "{\"id\":1}",
    result: None,
}])
.plan(plan_by_name);
static BACKUP_LIST: CommandDecl = CommandDecl::new(
    "backup.list",
    "List the kept copies of a file, newest first.",
    desc!(BackupArgs),
    desc!(BackupList),
    Entry::Observe(backup_list),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"path\":\"project:scenes/a.toml\"}",
    result: None,
}]);
static BACKUP_RESTORE: CommandDecl = CommandDecl::new(
    "backup.restore",
    "Put a kept copy back; the version it replaces is kept in turn.",
    desc!(BackupArgs),
    desc!(BackupList),
    Entry::Persist(backup_restore),
)
.examples(&[Example {
    args: "{\"path\":\"project:scenes/a.toml\",\"copy\":1}",
    result: None,
}])
.plan(plan_persist)
.undo(crate::decl::UndoKind::Recoverable)
.errors(&[&codes::UNKNOWN_COPY]);
static PERSIST_PENDING_LIST: CommandDecl = CommandDecl::new(
    "persist.pending.list",
    "List the interrupted writes and what their resume would do.",
    desc!(NoArgs),
    desc!(PendingList),
    Entry::Observe(pending_list),
)
.phase(Phase::Immediate)
.examples(EMPTY);
static PERSIST_PENDING_RESUME: CommandDecl = CommandDecl::new(
    "persist.pending.resume",
    "Complete or roll back the interrupted writes, or keep the disk with accept.",
    desc!(PendingArgs),
    desc!(PendingList),
    Entry::Persist(pending_resume),
)
.examples(EMPTY)
.plan(plan_persist)
.undo(crate::decl::UndoKind::Recoverable)
.errors(&[&codes::WRITE_TORN]);
static PLAY_PLAYER_LIST: CommandDecl = CommandDecl::new(
    "play.player.list",
    "List the players of the world of a track and their counters.",
    desc!(PlayArgs),
    desc!(PlayerList),
    Entry::Observe(play_player_list),
)
.examples(EMPTY);
static PLAY_PLAYER_ADD: CommandDecl = CommandDecl::new(
    "play.player.add",
    "Add a local player to the world of a track: the next number, never reused.",
    desc!(PlayArgs),
    desc!(PlayerList),
    Entry::Control(play_player_add),
)
.examples(EMPTY)
.plan(plan_by_name)
.errors(&[&codes::TOO_MANY_PLAYERS]);
static PLAY_PLAYER_REMOVE: CommandDecl = CommandDecl::new(
    "play.player.remove",
    "Remove a player; its actions still dated are refused.",
    desc!(PlayArgs),
    desc!(PlayerList),
    Entry::Control(play_player_remove),
)
.examples(&[Example {
    args: "{\"player\":1}",
    result: None,
}])
.plan(plan_by_name);
static PLAY_BINDING_SET: CommandDecl = CommandDecl::new(
    "play.binding.set",
    "Bind the calling source to a player for its game actions on a track.",
    desc!(PlayArgs),
    desc!(PlayerList),
    Entry::Control(play_binding_set),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"player\":0}",
    result: None,
}])
.plan(plan_by_name)
.errors(&[&codes::UNKNOWN_PLAYER]);
static PLAY_BINDING_GET: CommandDecl = CommandDecl::new(
    "play.binding.get",
    "Say the player the calling source is bound to, and whether it was removed.",
    desc!(PlayArgs),
    desc!(PlayerList),
    Entry::Observe(play_binding_get),
)
.phase(Phase::Immediate)
.examples(EMPTY);

reflected_struct! {
    /// The payload of an event of the foundation: words, read by the command its topic
    /// names.
    pub struct WordsPayload = "event.words_payload" {
        /// The words.
        pub words: Vec<u64>,
    }
}

macro_rules! topic {
    ($name:ident, $text:literal, $summary:literal) => {
        static $name: TopicDecl = TopicDecl {
            name: $text,
            summary: $summary,
            payload: desc!(WordsPayload),
        };
    };
}

topic!(
    JOB_PROGRESS,
    "job.progress",
    "A job moved forward: its ratio and its stage."
);
topic!(JOB_FINISHED, "job.finished", "A job ended.");
topic!(
    HISTORY_CHANGED,
    "history.changed",
    "The history of a document changed."
);
topic!(
    HISTORY_TRIMMED,
    "history.trimmed",
    "Old steps left under the bound."
);
topic!(
    CATALOG_CHANGED,
    "command.catalog_changed",
    "The catalogue changed: a reload."
);
topic!(COMMAND_APPLIED, "command.applied", "A command was applied.");
topic!(
    CONFIRMATION_REQUESTED,
    "confirmation.requested",
    "A command waits for a person."
);
topic!(
    CONFIRMATION_RESOLVED,
    "confirmation.resolved",
    "A confirmation was approved or refused."
);
topic!(
    GESTURE_CLOSED,
    "gesture.closed",
    "A gesture closed, and why."
);
topic!(
    WRITE_RESUMED,
    "persist.write_resumed",
    "An interrupted write was completed or rolled back."
);
topic!(
    PLAYER_ADDED,
    "play.player.added",
    "A player entered a world."
);
topic!(
    PLAYER_REMOVED,
    "play.player.removed",
    "A player left a world."
);
topic!(
    EVENT_GAP,
    "event.gap",
    "Events were lost before they could be read."
);

/// The commands and topics of the foundation this crate owns.
pub static CORE_SET: CommandSet = CommandSet {
    module: None,
    commands: &[
        &COMMAND_LIST,
        &COMMAND_SEARCH,
        &COMMAND_DESCRIBE,
        &COMMAND_GET_CATALOG,
        &COMMAND_STATUS,
        &COMMAND_TIME_BASE_LIST,
        &SESSION_INFO,
        &SESSION_LIST_CALLS,
        &SESSION_EXPORT_SCRIPT,
        &SCRIPT_VALIDATE,
        &SCRIPT_RUN,
        &COMMAND_CALL,
        &COMMAND_RUN_BATCH,
        &JOB_STATUS,
        &JOB_WAIT,
        &JOB_CANCEL,
        &JOB_PAUSE,
        &JOB_RESUME,
        &JOB_LIST,
        &EVENT_LIST_TOPICS,
        &EVENT_READ,
        &EVENT_SUBSCRIBE,
        &EVENT_UNSUBSCRIBE,
        &CONFIRMATION_LIST,
        &CONFIRMATION_APPROVE,
        &CONFIRMATION_REJECT,
        &HISTORY_LIST,
        &HISTORY_GET,
        &HISTORY_UNDO,
        &HISTORY_REDO,
        &HISTORY_CLEAR,
        &HISTORY_RESTORE,
        &GESTURE_LIST,
        &GESTURE_OPEN,
        &GESTURE_CLOSE,
        &BACKUP_LIST,
        &BACKUP_RESTORE,
        &PERSIST_PENDING_LIST,
        &PERSIST_PENDING_RESUME,
        &PLAY_PLAYER_LIST,
        &PLAY_PLAYER_ADD,
        &PLAY_PLAYER_REMOVE,
        &PLAY_BINDING_SET,
        &PLAY_BINDING_GET,
    ],
    topics: &[
        &JOB_PROGRESS,
        &JOB_FINISHED,
        &HISTORY_CHANGED,
        &HISTORY_TRIMMED,
        &CATALOG_CHANGED,
        &COMMAND_APPLIED,
        &CONFIRMATION_REQUESTED,
        &CONFIRMATION_RESOLVED,
        &GESTURE_CLOSED,
        &WRITE_RESUMED,
        &PLAYER_ADDED,
        &PLAYER_REMOVED,
        &EVENT_GAP,
    ],
};

/// `command.call` never reaches a handler: the gate unwraps it.
fn call_by_name_unwrapped(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    _ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    Err(crate::gate::internal())
}

/// `command.call` takes the scopes of the command it names, checked when the gate runs it.
fn check_call_by_name(
    _registry: &Registry,
    _raw: &dyn Reflect,
    _grants: crate::endpoint::Grants,
) -> Result<bool, CommandError> {
    Ok(false)
}

/// The names of the reads that node 1 plays, not node 2: they read the history, which node 1
/// holds.
pub(crate) const NODE1_READS: [&str; 2] = ["history.list", "history.get"];

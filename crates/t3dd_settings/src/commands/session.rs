//! The writes of the session and of the user source, at node S2, in the pass of the service
//! batch (`docs/design/reglages.md` §3.8, §9, amendment 16, points 5, 7 and 9): a write is
//! validated, posed and resolved, and answers at once with the state read back; the version
//! goes out once, at the end of the pass. A dry run asks the registry the same question
//! without posing anything (`try_write`, `try_clear`).
//!
//! A write of the user source marks the file of its profile to write, `setting.user_save_delay_ms`
//! later; a replayed call marks nothing (`docs/design/frame.md`, amendment 7, point 7).

use t3dd_base::ErrorCode;
use t3dd_command::{CommandError, InvocationId, ObserveCtx, Plan};

use crate::address::split_address;
use crate::codes;
use crate::commands::admin_writes::MarkedTargets;
use crate::commands::answer::{
    ValueTexts, failure, named_keys, nothing_named, position_text, read_value, refusal_error,
    reload_text, target_text,
};
use crate::commands::forms::{
    Cleared, FactArg, FactsResult, NamesArgs, SetArgs, SettingState, Written,
};
use crate::commands::observe::{derived_reads_of, limit_texts, states_of, target_of};
use crate::commands::service::SettingsService;
use crate::decl::{DefaultRule, Source, TakesEffect};
use crate::fact::FactSet;
use crate::file::read_command_line;
use crate::registry::SettingsRegistry;
use crate::registry::types::{
    ClearOutcome, ClearRequest, ClearWhat, ReplyOutcome, SettingTarget, SettingsEntry,
    WriteOutcome, WriteRequest, WriteStatus,
};

/// The request of a write of `value` (as text) to `target` in `source`.
pub(crate) fn write_request(
    registry: &SettingsRegistry,
    target: &str,
    value: &str,
    source: Source,
) -> Result<WriteRequest, CommandError> {
    let value = read_value(
        registry.decl_index(),
        registry.registry_settings(),
        target,
        value,
    )?;
    Ok(WriteRequest {
        target: SettingTarget::Name(Box::from(target)),
        value,
        source,
        dry_run: false,
    })
}

/// The state a write reads back, and the version it goes out in: the row `setting.get` gives
/// for the context written (its target, its limit, what its rule reads), with the value, the
/// position and the wait the write gives (a dry run's, which poses nothing, included).
pub(crate) fn written(
    registry: &SettingsRegistry,
    target: &str,
    outcome: &WriteOutcome,
) -> Written {
    let mut texts = ValueTexts::new(registry.decl_index());
    let key = outcome.key;
    // The context written, its limit and what its rule reads, as `setting.get` gives them,
    // read directly: no provenance of every context is built for one row.
    let ctx = split_address(target)
        .ok()
        .and_then(|(_, address)| registry.context_of(address))
        .map(|ctx| registry.ctx_for(key, ctx));
    let limit = registry.limit_of(key).map_or_else(Vec::new, |limit| {
        limit_texts(&mut texts, key, limit.min.as_ref(), limit.max.as_ref())
    });
    let derived_reads = match registry.info(key).map(|info| &info.decl.default) {
        Some(DefaultRule::Derived { reads, .. }) => derived_reads_of(reads),
        _ => Vec::new(),
    };
    Written {
        state: SettingState {
            name: String::from(registry.name(key)),
            target: target_text(ctx.and_then(|ctx| registry.target_of(ctx))),
            value: texts.value(key, &outcome.value),
            running: outcome
                .running
                .as_ref()
                .map(|value| texts.value(key, value)),
            waits_for: outcome.pending.map(reload_text),
            position: position_text(registry, outcome.position),
            limit,
            clamped: outcome.clamped,
            derived_reads,
            module_on: !outcome.module_off,
        },
        version: outcome.version,
        masked_by: outcome.masked_by.as_ref().map(|(position, value)| {
            format!(
                "{}: {}",
                position_text(registry, *position),
                texts.value(key, value)
            )
        }),
        refused: outcome
            .refused
            .iter()
            .map(|line| crate::commands::files::refused_line(registry.decl_index(), line))
            .collect(),
    }
}

/// The typed warnings of a write (`docs/design/reglages.md` §3.8).
pub(crate) fn warnings_of(outcome: &WriteOutcome) -> impl Iterator<Item = ErrorCode> {
    [
        (outcome.masked_by.is_some(), codes::warnings::MASKED),
        (outcome.pending.is_some(), codes::warnings::PENDING_RELOAD),
        (outcome.module_off, codes::warnings::MODULE_OFF),
        (outcome.lost_at_close, codes::warnings::LOST_AT_CLOSE),
        (outcome.clamped, codes::warnings::CLAMPED),
    ]
    .into_iter()
    .filter_map(|(said, code)| said.then_some(code))
}

/// A write of `args` to `source`, in the pass: the outcome, or the refusal.
pub(crate) fn write(
    service: &mut SettingsService,
    call: InvocationId,
    args: &SetArgs,
    source: Source,
) -> Result<WriteOutcome, CommandError> {
    let request = write_request(service.registry(), &args.name, &args.value, source)?;
    match service.apply_call(call, SettingsEntry::Write(request)) {
        ReplyOutcome::Written(Ok(outcome)) => Ok(outcome),
        ReplyOutcome::Written(Err(refusal)) => {
            Err(refusal_error(service.registry(), &args.name, &refusal))
        }
        _ => Err(internal()),
    }
}

/// What a write of `args` to `source` would do, nothing posed: the verdict of the registry.
pub(crate) fn try_write(
    registry: &SettingsRegistry,
    args: &SetArgs,
    source: Source,
) -> Result<WriteOutcome, CommandError> {
    let request = write_request(registry, &args.name, &args.value, source)?;
    registry
        .try_write(&request)
        .map_err(|refusal| refusal_error(registry, &args.name, &refusal))
}

/// The plan of a write: the value before and after, the consumers told, what they redo, the
/// reload awaited (`docs/design/reglages.md` §3.8, the dry run).
pub(crate) fn write_plan(
    registry: &SettingsRegistry,
    args: &SetArgs,
    source: Source,
) -> Result<Plan, CommandError> {
    let outcome = try_write(registry, args, source)?;
    let (key, address) = target_of(registry, &args.name)?;
    let mut texts = ValueTexts::new(registry.decl_index());
    let before = registry
        .effective(key, address)
        .map_or_else(String::new, |value| texts.value(key, value));
    let after = texts.value(key, &outcome.value);
    let mut changes = Vec::new();
    let changes_field = outcome.status == WriteStatus::Done && outcome.masked_by.is_none();
    if let Some(info) = registry.info(key).filter(|_| changes_field) {
        let set = registry
            .sets
            .get(info.set)
            .map_or("", |state| state.decl.type_name);
        changes.push(format!(
            "{set}: the field of {} changes",
            registry.name(key)
        ));
        changes.extend(
            info.decl
                .rebuilds
                .iter()
                .map(|rebuilt| format!("redone: {rebuilt}")),
        );
        if let TakesEffect::Reload { target, .. } = info.decl.takes_effect {
            changes.push(format!(
                "waits for the reload of the {}",
                reload_text(target)
            ));
        }
    }
    if let Some((position, _)) = &outcome.masked_by {
        changes.push(format!(
            "masked by the {}",
            position_text(registry, *position)
        ));
    }
    let summary = match outcome.status {
        WriteStatus::Unchanged => format!("{}: stays {before}", args.name),
        WriteStatus::Done => format!("{}: {before} to {after}", args.name),
    };
    Ok(Plan {
        summary,
        changes,
        ..Plan::default()
    })
}

/// Fixed (text): how a plan says that a call writes settings marked `admin`.
const MARKED_ADMIN: &str = "marked admin, a person confirms it without the scope admin";

/// The plan of a write of the service: the one `planned` makes with the service the lot lends
/// at S2 (a dry run); at the gate, where no service is lent (a call parked for a person), the
/// one `unlent` makes of the arguments alone. Then the settings marked `admin` it touches.
pub(crate) fn plan_of_write(
    ctx: &ObserveCtx<'_>,
    targets: MarkedTargets<'_>,
    planned: impl FnOnce(&SettingsService) -> Result<Plan, CommandError>,
    unlent: impl FnOnce() -> String,
) -> Result<Plan, CommandError> {
    let mut plan = match ctx.with_module_state::<SettingsService, _>(planned) {
        Ok(plan) => plan?,
        Err(_) => Plan {
            summary: unlent(),
            ..Plan::default()
        },
    };
    mark_plan(&mut plan, ctx.registry(), targets);
    Ok(plan)
}

/// What the plan of a write marked `admin` says beside its summary: each setting marked
/// `admin` it touches (for a fact, those whose default reads it), with the first sentence of
/// its description, what it decides; so that the person who confirms decides on them, and a
/// caller can leave them out. Nothing for a write that touches none.
pub(crate) fn mark_plan(
    plan: &mut Plan,
    commands: &t3dd_command::Registry,
    targets: MarkedTargets<'_>,
) {
    let Ok(catalog) = crate::commands::answer::catalog(commands) else {
        return;
    };
    let search = crate::commands::answer::search(commands).ok();
    let covered: Vec<String> = targets
        .covered(catalog)
        .into_iter()
        .map(|name| {
            let what = match (catalog.index().lookup(name), search) {
                (crate::index::Lookup::Found { key, .. }, Some(search)) => {
                    crate::commands::catalog::first_sentence(search.description_of(key))
                }
                _ => String::new(),
            };
            if what.is_empty() {
                String::from(name)
            } else {
                format!("{name} ({what})")
            }
        })
        .collect();
    if !covered.is_empty() {
        plan.summary
            .push_str(&format!("; {MARKED_ADMIN}: {}", covered.join("; ")));
    }
}

/// The clears `args` asks of `source`, in order: one per name, or the prefix, or all. A name
/// the prefix or `all` covers leaves the requests: it is checked here, its address too; the
/// caller checks the requests it gets before it poses one. A wrong name refuses the call
/// before anything is cleared, each name checked once.
pub(crate) fn clear_requests(
    registry: &SettingsRegistry,
    args: &NamesArgs,
    source: Source,
) -> Result<Vec<ClearRequest>, CommandError> {
    // A name given twice is one clear, checked once: each name is taken at its first place.
    let mut requests: Vec<ClearRequest> = args
        .names
        .iter()
        .enumerate()
        .filter(|(at, name)| !args.names[..*at].contains(name))
        .map(|(_, name)| ClearRequest {
            what: ClearWhat::One(SettingTarget::Name(Box::from(name.as_str()))),
            source,
        })
        .collect();
    if args.all {
        // Every entry: the names and the prefix say nothing more. The names leave the
        // requests, so they are checked here, the caller never seeing them.
        try_clears(registry, &requests, |_, _| {})?;
        requests.clear();
        requests.push(ClearRequest {
            what: ClearWhat::All,
            source,
        });
        return Ok(requests);
    }
    if let Some(prefix) = &args.prefix {
        // A name under the prefix, common or addressed, is cleared by it in every context: it
        // is not counted twice. It leaves the requests, so it is checked here, in place; the
        // caller checks the others.
        let covered = |request: &ClearRequest| match &request.what {
            ClearWhat::One(SettingTarget::Name(name)) => {
                let bare = name.split_once('@').map_or(&**name, |(bare, _)| bare);
                bare.starts_with(prefix.as_str())
            }
            _ => false,
        };
        for request in &requests {
            if covered(request) {
                try_clears(registry, core::slice::from_ref(request), |_, _| {})?;
            }
        }
        requests.retain(|request| !covered(request));
        requests.push(ClearRequest {
            what: ClearWhat::Prefix(Box::from(prefix.as_str())),
            source,
        });
    }
    if requests.is_empty() {
        return Err(nothing_named());
    }
    Ok(requests)
}

/// The name a clear speaks of, for its refusal.
fn clear_name(request: &ClearRequest) -> &str {
    match &request.what {
        ClearWhat::One(SettingTarget::Name(name)) | ClearWhat::Prefix(name) => name,
        ClearWhat::One(SettingTarget::Ref(..)) | ClearWhat::All => "all",
    }
}

/// The clears of `args` in `source`, in the pass, and the values that show again: all or
/// nothing, every clear checked by the registry before one is posed (`docs/design/reglages.md`,
/// amendment 18, point 5).
pub(crate) fn clear(
    service: &mut SettingsService,
    call: InvocationId,
    args: &NamesArgs,
    source: Source,
) -> Result<Cleared, CommandError> {
    let requests = clear_requests(service.registry(), args, source)?;
    try_clears(service.registry(), &requests, |_, _| {})?;
    let mut removed = 0;
    let mut refused = Vec::new();
    for request in requests {
        let name = String::from(clear_name(&request));
        match service.apply_call(call, SettingsEntry::Clear(request)) {
            ReplyOutcome::Cleared(Ok(ClearOutcome {
                removed: count,
                refused: lines,
            })) => {
                removed += count;
                let index = service.registry().decl_index();
                refused.extend(
                    lines
                        .iter()
                        .map(|line| crate::commands::files::refused_line(index, line)),
                );
            }
            ReplyOutcome::Cleared(Err(refusal)) => {
                return Err(refusal_error(service.registry(), &name, &refusal));
            }
            _ => return Err(internal()),
        }
    }
    let registry = service.registry();
    let mut texts = ValueTexts::new(registry.decl_index());
    let mut states = Vec::new();
    for name in &args.names {
        let (key, address) = target_of(registry, name)?;
        states_of(registry, &mut texts, key, address, name, &mut states)?;
    }
    Ok(Cleared {
        removed,
        states,
        refused,
    })
}

/// The entries each of `requests` would remove, nothing removed, the first refusal answered:
/// `each` is called with the name a clear speaks of and its count; the whole count is
/// answered.
fn try_clears(
    registry: &SettingsRegistry,
    requests: &[ClearRequest],
    mut each: impl FnMut(&str, u32),
) -> Result<u32, CommandError> {
    let mut removed = 0_u32;
    for request in requests {
        let count = registry
            .try_clear(request)
            .map_err(|refusal| refusal_error(registry, clear_name(request), &refusal))?
            .removed;
        each(clear_name(request), count);
        removed = removed.saturating_add(count);
    }
    Ok(removed)
}

/// The entries the clears of `args` would remove from `source`, nothing removed.
pub(crate) fn clear_count(
    registry: &SettingsRegistry,
    args: &NamesArgs,
    source: Source,
) -> Result<u32, CommandError> {
    try_clears(
        registry,
        &clear_requests(registry, args, source)?,
        |_, _| {},
    )
}

/// The plan of the clears of `args` in `source`: the entries each would remove.
pub(crate) fn clear_plan(
    registry: &SettingsRegistry,
    args: &NamesArgs,
    source: Source,
) -> Result<Plan, CommandError> {
    let mut changes = Vec::new();
    let removed = try_clears(
        registry,
        &clear_requests(registry, args, source)?,
        |name, count| {
            changes.push(format!("{name}: {count} entries removed"));
        },
    )?;
    Ok(Plan {
        summary: format!("{removed} entries removed from the {}", source.as_str()),
        changes,
        ..Plan::default()
    })
}

/// The facts `facts` read as on the command line (`--fact name=value`).
pub(crate) fn facts_of(
    registry: &SettingsRegistry,
    facts: &[FactArg],
) -> Result<FactSet, CommandError> {
    let arguments: Vec<String> = facts
        .iter()
        .map(|fact| format!("--fact={}={}", fact.name, fact.value))
        .collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let read = read_command_line(
        &arguments,
        registry.decl_index(),
        registry.registry_settings(),
    );
    if let Some(error) = read.errors.into_iter().next() {
        return Err(failure(error.code, String::from(error.message)));
    }
    let mut set = FactSet::new();
    for (name, value) in read.facts {
        set.set(&name, value);
    }
    Ok(set)
}

/// Refuses a simulation of the facts in a shipped game: the facts of the player's machine are
/// never replaced there (development only).
fn development_only(registry: &SettingsRegistry) -> Result<(), CommandError> {
    if crate::commands::answer::shipped(registry) {
        return Err(failure(
            t3dd_command::codes::UNSUPPORTED_IN_MODE,
            String::from(
                "a shipped game reads the facts of its machine; they are simulated in development only",
            ),
        ));
    }
    Ok(())
}

/// What the facts given did.
fn facts_result(outcome: ReplyOutcome) -> Result<FactsResult, CommandError> {
    match outcome {
        ReplyOutcome::Facts(facts) => Ok(FactsResult {
            applied: facts.applied,
            waiting: facts.waiting,
            unknown: facts
                .unknown
                .iter()
                .map(|name| String::from(&**name))
                .collect(),
        }),
        _ => Err(internal()),
    }
}

/// `setting.fact.simulate`: `facts` replace those of the machine for the session.
pub(crate) fn simulate_facts(
    service: &mut SettingsService,
    call: InvocationId,
    facts: &[FactArg],
) -> Result<FactsResult, CommandError> {
    development_only(service.registry())?;
    let set = facts_of(service.registry(), facts)?;
    facts_result(service.simulate_facts(call, set))
}

/// The plan of `setting.fact.simulate`: the facts replaced, the settings that read them.
pub(crate) fn simulate_plan(
    registry: &SettingsRegistry,
    facts: &[FactArg],
) -> Result<Plan, CommandError> {
    development_only(registry)?;
    let set = facts_of(registry, facts)?;
    Ok(facts_plan(registry, set.iter().map(|(name, _)| name)))
}

/// `setting.fact.clear`: the simulated facts `names` (all when empty) take back the values of
/// the machine.
pub(crate) fn clear_facts(
    service: &mut SettingsService,
    call: InvocationId,
    names: &[String],
) -> Result<FactsResult, CommandError> {
    facts_result(service.clear_simulated(call, names))
}

/// The plan of `setting.fact.clear`.
pub(crate) fn clear_facts_plan(service: &SettingsService, names: &[String]) -> Plan {
    let given = service
        .simulated_facts()
        .iter()
        .map(|(name, _)| &**name)
        .filter(|name| names.is_empty() || names.iter().any(|wanted| wanted == name));
    facts_plan(service.registry(), given)
}

/// The plan of facts that change: each, and the settings whose rule reads it.
fn facts_plan<'n>(registry: &SettingsRegistry, names: impl Iterator<Item = &'n str>) -> Plan {
    let mut changes = Vec::new();
    let mut given = 0_usize;
    for name in names {
        given += 1;
        changes.push(format!("fact {name}"));
        changes.extend(
            registry
                .fact_readers
                .iter()
                .filter(|(read, _)| crate::fact::name_matches(read, name))
                .map(|(_, key)| format!("reads it: {}", registry.name(*key))),
        );
    }
    Plan {
        summary: format!("{given} facts given"),
        changes,
        ..Plan::default()
    }
}

/// The keys of the session entries `args` names: by name, by prefix, or all, among those the
/// session holds in common.
pub(crate) fn session_keys(
    registry: &SettingsRegistry,
    args: &crate::commands::forms::SaveArgs,
) -> Result<Vec<crate::index::SettingKey>, CommandError> {
    if args.names.is_empty() && args.prefix.is_none() && !args.all {
        return Err(nothing_named());
    }
    let named = if args.all {
        (0..registry.len())
            .filter_map(crate::registry::key_at)
            .collect()
    } else {
        named_keys(registry, &args.names, args.prefix.as_deref())?
    };
    Ok(named
        .into_iter()
        .filter(|key| {
            registry
                .session
                .get(key.index())
                .is_some_and(Option::is_some)
        })
        .collect())
}

/// An answer the registry did not give: a fault of the engine, never of the caller.
pub(crate) fn internal() -> CommandError {
    failure(
        t3dd_command::codes::INTERNAL,
        String::from("the registry answered another kind of entry"),
    )
}

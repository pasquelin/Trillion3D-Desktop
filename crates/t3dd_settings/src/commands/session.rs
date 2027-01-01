//! The writes of the session and of the user source, at node S2, in the pass of the service
//! batch (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8, §9, `001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md`, points 5, 7 and 9): a write is
//! validated, posed and resolved, and answers at once with the state read back; the version
//! goes out once, at the end of the pass. A dry run asks the registry the same question
//! without posing anything (`try_write`, `try_clear`).
//!
//! A write of the user source marks the file of its profile to write, `setting.user_save_delay_ms`
//! later; a replayed call marks nothing (`002-boucle-d-image` A7.7).

use std::collections::HashSet;

use t3dd_alloc::MemoryPressure;
use t3dd_base::ErrorCode;
use t3dd_command::{CommandError, InvocationId, ObserveCtx, Plan};

use crate::address::split_address;
use crate::codes;
use crate::commands::admin_writes::MarkedTargets;
use crate::commands::answer::{
    ValueTexts, argument_failure, failure, named_keys, nothing_named, position_text,
    push_reload_target_effect, read_value, refusal_error, reload_target_effect_len, reload_text,
    target_text,
};
use crate::commands::catalog::SettingsCatalog;
use crate::commands::former::Former;
use crate::commands::forms::{
    Cleared, FactArg, FactsResult, NamedValue, NamesArgs, SaveArgs, SetArgs, SettingState, Written,
};
use crate::commands::observe::{
    Aim, Said, derived_reads_of, limit_texts, outweighing_lines, outweighing_texts, states_of,
    target_of, written_states_of,
};
use crate::commands::search::SettingsSearch;
use crate::commands::service::SettingsService;
use crate::decl::{DefaultRule, ReloadTarget, Source, TakesEffect};
use crate::fact::{FactSet, FactValue, fact_names};
use crate::file::read_command_line;
use crate::index::{Lookup, SettingKey};
use crate::registry::SettingsRegistry;
use crate::registry::types::{
    Candidate, ClearOutcome, ClearRequest, ClearWhat, Outweighing, Position, ProvenanceRow,
    ReplyOutcome, SettingTarget, SettingsEntry, WriteOutcome, WriteRequest, WriteStatus,
};
use crate::source::EntryValue;
use crate::value::SettingValue;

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
    // What the other settings of its set do to the value read back (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`).
    let outweighing = ctx.map_or_else(Outweighing::default, |ctx| {
        registry.outweighing(key, ctx, &outcome.value)
    });
    let (outweighed_by, outweighs) = outweighing_texts(registry, &mut texts, &outweighing);
    // A stronger position names what masks the value; otherwise, the setting that acts in its
    // place.
    let masked_by = match &outcome.masked_by {
        Some((position, value)) => Some(format!(
            "{}: {}",
            position_text(registry, key, *position),
            texts.value(key, value)
        )),
        None => outweighed_by.clone(),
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
            position: position_text(registry, key, outcome.position),
            limit,
            clamped: outcome.clamped,
            derived_reads,
            module_on: !outcome.module_off,
            outweighed_by,
            outweighs,
        },
        version: outcome.version,
        masked_by,
        refused: outcome
            .refused
            .iter()
            .map(|line| crate::commands::files::refused_line(registry.decl_index(), line))
            .collect(),
    }
}

/// The typed warnings of a write (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8), `state` the state it reads
/// back: masked by a stronger position or by another setting of its set, and acting in place
/// of another (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`).
pub(crate) fn warnings_of(
    outcome: &WriteOutcome,
    state: &SettingState,
) -> impl Iterator<Item = ErrorCode> {
    Said::of(state, outcome.masked_by.is_some()).codes().chain(
        [
            (outcome.pending.is_some(), codes::warnings::PENDING_RELOAD),
            (outcome.module_off, codes::warnings::MODULE_OFF),
            (outcome.lost_at_close, codes::warnings::LOST_AT_CLOSE),
            (outcome.clamped, codes::warnings::CLAMPED),
        ]
        .into_iter()
        .filter_map(|(said, code)| said.then_some(code)),
    )
}

/// A write of `args` to `source`, in the pass: the outcome, or the refusal.
pub(crate) fn write(
    service: &mut SettingsService,
    call: InvocationId,
    commands: &t3dd_command::Registry,
    args: &SetArgs,
    source: Source,
) -> Result<WriteOutcome, CommandError> {
    let request = write_request(service.registry(), &args.name, &args.value, source)?;
    match service.apply_call(call, commands, SettingsEntry::Write(request)) {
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
/// reload awaited (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8, the dry run).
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
            changes.push(waits_for_line(target));
        }
    }
    match &outcome.masked_by {
        Some((position, _)) => changes.push(masked_line(registry, key, *position)),
        None => changes.extend(left_lines(
            registry,
            &mut texts,
            (key, address),
            &outcome.value,
        )),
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

/// What a value written to a file of the author leaves, for the lines of a plan.
enum Left {
    /// A stronger position than the file keeps its value.
    Masked(Position),
    /// The common value of the setting once written.
    Leaves(SettingValue),
}

/// What the plan of a write of `given` in the file of the author `source` says of the values it
/// leaves (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8, `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md` and `001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`), nothing posed, in the order of
/// the call: each masked by a stronger position than the file, or else outweighed by another
/// setting of its set, or outweighing one, the values written judged together, each set posed
/// once. A setting named twice is written once, with its last value: only that one is said.
/// Nothing for a value the call refuses (a name with an address among them, which a file of the
/// author never holds): its refusal says it.
pub(crate) fn file_write_lines(
    registry: &SettingsRegistry,
    texts: &mut ValueTexts<'_>,
    given: GivenValues<'_>,
    source: Source,
) -> Vec<String> {
    // One value, the common case: judged alone, nothing gathered.
    if let GivenValues::One { name, value } = given {
        let Some(key) = common_key(registry, name) else {
            return Vec::new();
        };
        return match left_of(registry, key, (name, value), source) {
            Some(Left::Masked(position)) => vec![masked_line(registry, key, position)],
            Some(Left::Leaves(after)) => {
                left_lines(registry, texts, (key, crate::Address::Common), &after)
            }
            None => Vec::new(),
        };
    }
    // Each setting named with its common value, a file of the author holding no other; the
    // last value of each, in the order of the call, before anything is judged: the plan never
    // poses a value the write does not leave.
    let mut named: Vec<(SettingKey, &str, &str)> = given
        .pairs()
        .filter_map(|(name, value)| Some((common_key(registry, name)?, name, value)))
        .collect();
    let mut seen = HashSet::with_capacity(named.len());
    named.reverse();
    named.retain(|(key, _, _)| seen.insert(*key));
    named.reverse();
    let left: Vec<(SettingKey, Left)> = named
        .into_iter()
        .filter_map(|(key, name, value)| {
            Some((key, left_of(registry, key, (name, value), source)?))
        })
        .collect();
    // The values that act once written, standing together in their sets.
    let posed: Vec<(SettingKey, &SettingValue)> = left
        .iter()
        .filter_map(|(key, left)| match left {
            Left::Leaves(value) => Some((*key, value)),
            Left::Masked(_) => None,
        })
        .collect();
    let mut outweighed = registry
        .outweighing_together(crate::registry::Ctx::Common, &posed)
        .into_iter();
    let mut lines = Vec::new();
    for (key, left) in &left {
        match left {
            Left::Masked(position) => lines.push(masked_line(registry, *key, *position)),
            Left::Leaves(..) => {
                if let Some(outweighing) = outweighed.next() {
                    lines.extend(outweighing_lines(registry, texts, &outweighing));
                }
            }
        }
    }
    lines
}

/// The setting `name` names with its common value, the only one a file of the author holds;
/// none for a name refused or an address (`target_of`, the one rule of the address).
fn common_key(registry: &SettingsRegistry, name: &str) -> Option<SettingKey> {
    let (key, address) = target_of(registry, name).ok()?;
    (address == crate::Address::Common).then_some(key)
}

/// What a write of `value` to `name` (the setting `key`) in the file of the author `source`
/// leaves: masked by a stronger position than the file, or the value once written; none for a
/// value its kind refuses.
fn left_of(
    registry: &SettingsRegistry,
    key: SettingKey,
    (name, value): (&str, &str),
    source: Source,
) -> Option<Left> {
    let row = first_row(registry, key, crate::Address::Common)?;
    if let Some(stronger) = stronger_than(&row, source, |_| false) {
        return Some(Left::Masked(stronger.position));
    }
    Some(Left::Leaves(written_in_file(
        registry,
        (key, &row),
        (name, value),
        source,
    )?))
}

/// The start of the line of a plan that says a stronger position masks the value written: the
/// position follows it, as the provenance writes it. Public for a client of the dry run until the
/// plan carries the masking position in a form of its own (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/228-reglages-decision-050-le-masque-dun-essai-a-blanc-la-version-de-ce.md`),
/// then private again.
pub const MASKED_PLAN: &str = "masked by the ";

/// The line of a plan that says a stronger position masks the value written.
fn masked_line(registry: &SettingsRegistry, key: SettingKey, position: Position) -> String {
    format!("{MASKED_PLAN}{}", position_text(registry, key, position))
}

/// The lines of a plan that say what other settings of its set do to `value`, the value of
/// `key` at `address` the call leaves, masked by nothing stronger (`outweighing_lines`); none
/// for an address that names no live context.
fn left_lines(
    registry: &SettingsRegistry,
    texts: &mut ValueTexts<'_>,
    (key, address): (SettingKey, crate::Address),
    value: &SettingValue,
) -> Vec<String> {
    registry.context_of(address).map_or_else(Vec::new, |ctx| {
        let outweighing = registry.outweighing(key, registry.ctx_for(key, ctx), value);
        outweighing_lines(registry, texts, &outweighing)
    })
}

/// The first row of the provenance of `key` at `address`: that of the address itself.
fn first_row(
    registry: &SettingsRegistry,
    key: SettingKey,
    address: crate::Address,
) -> Option<ProvenanceRow> {
    registry.provenance(key, address)?.rows.into_iter().next()
}

/// Fixed (text): how a plan says that a call writes settings marked `admin`.
const MARKED_ADMIN: &str = "marked admin, a person confirms it without the scope admin";

/// The plan of a write of the service: the one `planned` makes with the service the lot lends
/// at S2 (a dry run); at the gate, where no service is lent (a call parked for a person), the
/// one `unlent` makes of the arguments alone. Then the settings marked `admin` it touches, and
/// what `change` does to each.
pub(crate) fn plan_of_write(
    ctx: &ObserveCtx<'_>,
    (targets, change): (MarkedTargets<'_>, MarkedChange<'_>),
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
    mark_plan(&mut plan, ctx, targets, change);
    Ok(plan)
}

/// The values a write gives by name, as the call gives them.
#[derive(Clone, Copy)]
pub(crate) enum GivenValues<'a> {
    /// One setting and its value.
    One {
        /// The setting, with its address when it has one.
        name: &'a str,
        /// Its value, as on the command line.
        value: &'a str,
    },
    /// Settings and their values.
    Many(&'a [NamedValue]),
}

impl<'a> GivenValues<'a> {
    /// Each name and its value.
    pub(crate) fn pairs(self) -> impl Iterator<Item = (&'a str, &'a str)> {
        let (one, many) = match self {
            Self::One { name, value } => (Some((name, value)), &[][..]),
            Self::Many(values) => (None, values),
        };
        one.into_iter().chain(
            many.iter()
                .map(|given| (given.name.as_str(), given.value.as_str())),
        )
    }
}

/// The setting a write of `value` to `name` in `source` names, and what it does to it, for a
/// plan.
pub(crate) fn one_write<'a>(
    name: &'a str,
    value: &'a str,
    source: Source,
) -> (MarkedTargets<'a>, MarkedChange<'a>) {
    let values = GivenValues::One { name, value };
    (
        MarkedTargets::Name(name),
        MarkedChange::Write { source, values },
    )
}

/// The settings a write of `values` in `source` names, and what it does to them, for a plan.
pub(crate) fn many_writes(
    values: &[NamedValue],
    source: Source,
) -> (MarkedTargets<'_>, MarkedChange<'_>) {
    (
        MarkedTargets::Values(values),
        MarkedChange::Write {
            source,
            values: GivenValues::Many(values),
        },
    )
}

/// What a clear names, for a plan.
pub(crate) fn names_text(args: &NamesArgs) -> String {
    if args.all {
        return String::from("every value");
    }
    let mut parts = args.names.clone();
    if let Some(prefix) = &args.prefix {
        parts.push(format!("{prefix}*"));
    }
    parts.join(", ")
}

/// What a write does to the settings marked `admin` it covers, which its plan says with the
/// value before and after (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.2).
#[derive(Clone, Copy)]
pub(crate) enum MarkedChange<'a> {
    /// Values written by name in a source.
    Write {
        /// The source the command writes.
        source: Source,
        /// The values given.
        values: GivenValues<'a>,
    },
    /// The entries of a source removed.
    Clear(Source),
    /// Values of the session moved to a file.
    Save(&'a SaveArgs),
    /// Facts given in place of the machine's.
    Facts(&'a [FactArg]),
    /// Simulated facts given back to the machine, by name; all when none is named.
    FactsBack(&'a [String]),
    /// No value to say: no setting marked `admin` takes a value from the platform source.
    Named,
}

/// What the plan of a write marked `admin` says beside its summary: each setting marked
/// `admin` it touches (for a fact, those whose default reads it), with the first sentence of
/// its description, what it decides; so that the person who confirms decides on them, and a
/// caller can leave them out. With the service the lot lends (a dry run, at S2), one more line
/// for each: its value before and after `change`, nothing posed. Nothing for a write that
/// touches none. The envelope of [`marked_plan`]: it reads the context, the service lent or
/// not, and the facts a change of the facts gives.
pub(crate) fn mark_plan(
    plan: &mut Plan,
    ctx: &ObserveCtx<'_>,
    targets: MarkedTargets<'_>,
    change: MarkedChange<'_>,
) {
    let commands = ctx.registry();
    let Ok(catalog) = crate::commands::answer::catalog(commands) else {
        return;
    };
    let covered = targets.covered(catalog);
    if covered.is_empty() {
        return;
    }
    let search = crate::commands::answer::search(commands).ok();
    let lent = ctx.with_module_state::<SettingsService, _>(|service| {
        let registry = service.registry();
        let mut texts = ValueTexts::new(registry.decl_index());
        marked_plan(
            plan,
            &covered,
            (catalog, search),
            Some((registry, &mut texts)),
            (change, || facts_after(service, change)),
        );
    });
    // At the gate no service is lent: the names alone.
    if lent.is_err() {
        marked_plan(plan, &covered, (catalog, search), None, (change, || None));
    }
}

/// What the plan of a write says of the settings marked `admin` it touches, `covered` (never
/// empty), read on the catalogue, the search and, when one is given, the registry
/// (`001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`, point 4): their names and what each decides, then,
/// with the registry, the value of each before and after `change`. `facts`: those after a change
/// of the facts.
pub(crate) fn marked_plan(
    plan: &mut Plan,
    covered: &[&str],
    (catalog, search): (&SettingsCatalog, Option<&SettingsSearch>),
    lent: Option<(&SettingsRegistry, &mut ValueTexts<'_>)>,
    (change, facts): (MarkedChange<'_>, impl FnOnce() -> Option<FactSet>),
) {
    let named: Vec<String> = covered
        .iter()
        .map(|&name| {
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
    plan.summary
        .push_str(&format!("; {MARKED_ADMIN}: {}", named.join("; ")));
    if matches!(change, MarkedChange::Named) {
        return;
    }
    let Some((registry, texts)) = lent else {
        return;
    };
    // The facts after the call, made once for every setting it covers.
    let facts = facts();
    for &name in covered {
        plan.changes.extend(before_and_after(
            registry,
            texts,
            name,
            change,
            facts.as_ref(),
        ));
    }
}

/// The facts of the registry once `change` gives facts in place of the machine's, or gives
/// simulated facts back; none for another change, or for facts the call refuses.
fn facts_after(service: &SettingsService, change: MarkedChange<'_>) -> Option<FactSet> {
    let registry = service.registry();
    match change {
        MarkedChange::Facts(given) => {
            let given = facts_of(registry, given).ok()?;
            let mut facts = registry.facts().clone();
            for (name, value) in given.iter() {
                facts.set(name, value.clone());
            }
            Some(facts)
        }
        MarkedChange::FactsBack(names) => {
            let mut facts = registry.facts().clone();
            for (fact, real) in service.simulated_facts() {
                if names.is_empty() || names.iter().any(|wanted| **wanted == **fact) {
                    facts.set(fact, real.clone());
                }
            }
            Some(facts)
        }
        _ => None,
    }
}

/// The value before and after `change` of the setting marked `admin` `name`, as text: what
/// the effective value is, and what it would be, nothing posed; `stays` when the call leaves
/// it as it is. One line per value a write gives it; none for a change with no value to say.
/// `facts`: those after a change of the facts (`facts_after`).
fn before_and_after(
    registry: &SettingsRegistry,
    texts: &mut ValueTexts<'_>,
    name: &str,
    change: MarkedChange<'_>,
    facts: Option<&FactSet>,
) -> Vec<String> {
    let Lookup::Found { key, .. } = registry.decl_index().lookup(name) else {
        return Vec::new();
    };
    let mut line = |target: &str, before: &SettingValue, after: Option<SettingValue>| {
        let before_text = texts.value(key, before);
        match after.filter(|after| after != before) {
            Some(after) => format!("{target}: {before_text} to {}", texts.value(key, &after)),
            None => format!("{target}: stays {before_text}"),
        }
    };
    if let MarkedChange::Write { source, values } = change {
        // Each value given to it, at the address given: the verdict of the registry.
        return values
            .pairs()
            .filter_map(|(given, value)| {
                let (bare, address) = split_address(given).ok()?;
                if !matches!(
                    registry.decl_index().lookup(bare),
                    Lookup::Found { key: held, .. } if held == key
                ) {
                    return None;
                }
                let before = registry.effective(key, address)?;
                let after = match source {
                    // The registry poses no entry of a file of the author: resolved here.
                    Source::Project | Source::AllProjects => first_row(registry, key, address)
                        .and_then(|row| {
                            written_in_file(registry, (key, &row), (given, value), source)
                        }),
                    _ => write_request(registry, given, value, source)
                        .ok()
                        .and_then(|request| registry.try_write(&request).ok())
                        .map(|outcome| outcome.value),
                };
                Some(line(given, before, after))
            })
            .collect();
    }
    let Some(row) = first_row(registry, key, crate::Address::Common) else {
        return Vec::new();
    };
    let after = match change {
        MarkedChange::Write { .. } | MarkedChange::Named => return Vec::new(),
        // What comes back when the source cleared gives the value; otherwise it stays.
        MarkedChange::Clear(source) => match row.position {
            Position::Direct { source: holder, .. } if holder == source => {
                row.would_return.map(|candidate| candidate.value)
            }
            _ => None,
        },
        MarkedChange::Save(args) => saved_value(&row, args),
        MarkedChange::Facts(_) | MarkedChange::FactsBack(_) => ruled(registry, key, &row, facts),
    };
    vec![line(name, &row.effective, after)]
}

/// The value `setting.save` leaves: the entry of the session moved to the file `args.to`, the
/// sources resolved as the call leaves them: a stronger source than that file keeps its value,
/// otherwise the value moved wins. None when it stays: kept in the session too, or no entry of
/// the session to move.
fn saved_value(row: &ProvenanceRow, args: &SaveArgs) -> Option<SettingValue> {
    if args.keep_in_session {
        return None;
    }
    let to = args.to.source();
    let of_session = |candidate: &&Candidate| {
        matches!(
            candidate.position,
            Position::Direct {
                source: Source::Session,
                addressed: false,
                ..
            }
        )
    };
    let moved = row.candidates.iter().find(of_session)?;
    let stronger = stronger_than(row, to, |candidate| of_session(&candidate));
    Some(stronger.unwrap_or(moved).value.clone())
}

/// The value a write of `value` to `given` in the file of the author `source` leaves, the
/// sources resolved as the call leaves them: a stronger source than that file keeps its value,
/// otherwise the value given, read as its kind reads it (`auto`: what the rule of its default
/// gives on the facts of the registry). None for a value its kind refuses, which the call
/// refuses too.
fn written_in_file(
    registry: &SettingsRegistry,
    (key, row): (SettingKey, &ProvenanceRow),
    (given, value): (&str, &str),
    source: Source,
) -> Option<SettingValue> {
    let entry = read_value(
        registry.decl_index(),
        registry.registry_settings(),
        given,
        value,
    )
    .ok()?;
    if let Some(stronger) = stronger_than(row, source, |_| false) {
        return Some(stronger.value.clone());
    }
    match entry {
        EntryValue::Value(value) => Some(value),
        EntryValue::Auto => registry.auto_on_facts(key, registry.facts()),
    }
}

/// The strongest candidate of `row` above the source `source`, those `aside` says aside.
fn stronger_than(
    row: &ProvenanceRow,
    source: Source,
    aside: impl Fn(&Candidate) -> bool,
) -> Option<&Candidate> {
    row.candidates
        .iter()
        .filter(|candidate| !aside(candidate))
        .find(|candidate| candidate.position.source() > source)
}

/// The value the derived default of `key` gives on `facts` (`facts_after`), when its rule gives
/// the winning value (the default, or `auto`). None when a source holds that value, or without
/// facts: it stays.
fn ruled(
    registry: &SettingsRegistry,
    key: SettingKey,
    row: &ProvenanceRow,
    facts: Option<&FactSet>,
) -> Option<SettingValue> {
    if !row.position.by_rule() {
        return None;
    }
    registry.auto_on_facts(key, facts?)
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
                crate::address::bare_name(name).starts_with(prefix.as_str())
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

/// Clears the entry of the setting named `name` from `source`, in one call: what was removed
/// and refused, or `None` when the registry refused the clear itself or answered with no clear.
pub(crate) fn clear_one(
    service: &mut SettingsService,
    call: InvocationId,
    commands: &t3dd_command::Registry,
    name: Box<str>,
    source: Source,
) -> Option<ClearOutcome> {
    let request = ClearRequest {
        what: ClearWhat::One(SettingTarget::Name(name)),
        source,
    };
    match service.apply_call(call, commands, SettingsEntry::Clear(request)) {
        ReplyOutcome::Cleared(Ok(cleared)) => Some(cleared),
        _ => None,
    }
}

/// The clears of `args` in `source`, in the pass, and the values that show again: all or
/// nothing, every clear checked by the registry before one is posed; each entry removed is read in
/// `former` before it goes (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
/// `001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`, point 5).
pub(crate) fn clear(
    service: &mut SettingsService,
    call: InvocationId,
    commands: &t3dd_command::Registry,
    args: &NamesArgs,
    former: &mut Former,
) -> Result<(Cleared, Said), CommandError> {
    let source = former.source();
    let requests = clear_requests(service.registry(), args, source)?;
    try_clears(service.registry(), &requests, |_, _| {})?;
    // The settings the clear removes an entry of, read before it: what it says is said of them
    // alone (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`). Each request names each key once; two
    // requests may meet (a name and its former name), found by a set, never by a walk.
    let mut cleared: Vec<(SettingKey, crate::Address)> = Vec::new();
    let mut seen: HashSet<(SettingKey, crate::Address)> = HashSet::new();
    for request in &requests {
        let reached = service.registry().cleared_keys(request);
        cleared.extend(reached.into_iter().filter(|held| seen.insert(*held)));
    }
    for &(key, address) in &cleared {
        former.keep(service.registry(), key, address);
    }
    let mut removed = 0;
    let mut refused = Vec::new();
    // The settings whose lines the judgment of the clear refused: nothing more said of them.
    let mut refused_keys: HashSet<SettingKey> = HashSet::new();
    for request in requests {
        let name = String::from(clear_name(&request));
        match service.apply_call(call, commands, SettingsEntry::Clear(request)) {
            ReplyOutcome::Cleared(Ok(ClearOutcome {
                removed: count,
                refused: lines,
            })) => {
                removed += count;
                refused_keys.extend(lines.iter().filter_map(|(_, _, error)| error.key));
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
    let mut said = Said::default();
    let aim = Aim::Cleared(Position::direct(source, false));
    // The names in their order, then the keys the prefix alone reaches; each row read once. A
    // name the clear held nothing of still reads back, and says nothing.
    let mut read: HashSet<(SettingKey, crate::Address)> = HashSet::new();
    for name in &args.names {
        let target = target_of(registry, name)?;
        if !read.insert(target) {
            continue;
        }
        if seen.contains(&target) {
            let of_key = written_states_of(registry, &mut texts, target, aim, &mut states)?;
            if !refused_keys.contains(&target.0) {
                said = said.and(of_key);
            }
        } else {
            states_of(registry, &mut texts, target.0, target.1, name, &mut states)?;
        }
    }
    for held in cleared.into_iter().filter(|held| read.insert(*held)) {
        let of_key = written_states_of(registry, &mut texts, held, aim, &mut states)?;
        if !refused_keys.contains(&held.0) {
            said = said.and(of_key);
        }
    }
    Ok((
        Cleared {
            removed,
            states,
            refused,
        },
        said,
    ))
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
        return Err(argument_failure(error));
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

/// The level the simulated fact `memory.pressure` names in `facts`, when they hold it: refused
/// when it is no level, since the trims and the settings then see one value.
fn simulated_level(facts: &FactSet) -> Result<Option<MemoryPressure>, CommandError> {
    let Some((_, value)) = facts.members(fact_names::MEMORY_PRESSURE).next() else {
        return Ok(None);
    };
    MemoryPressure::ALL
        .into_iter()
        .find(|level| matches!(value, FactValue::Text(text) if **text == *level.as_str()))
        .map(Some)
        .ok_or_else(|| {
            failure(
                codes::ARGUMENT_INVALID,
                format!(
                    "`{}` takes {}",
                    fact_names::MEMORY_PRESSURE,
                    MemoryPressure::ALL.map(MemoryPressure::as_str).join(", ")
                ),
            )
        })
}

/// `setting.fact.simulate`, and `memory.pressure.simulate`, its alias on the fact
/// `memory.pressure`: `facts` replace those of the machine for the session, in development only.
/// The level of `memory.pressure` lands in the one simulated value of `t3dd_alloc`, which the
/// trims read.
///
/// # Errors
///
/// `command.unsupported_in_mode` in a shipped game; the refusal of a fact that does not read.
pub fn simulate_facts(
    service: &mut SettingsService,
    call: InvocationId,
    commands: &t3dd_command::Registry,
    facts: &[FactArg],
) -> Result<FactsResult, CommandError> {
    development_only(service.registry())?;
    let set = facts_of(service.registry(), facts)?;
    let level = simulated_level(&set)?;
    let result = facts_result(service.simulate_facts(call, commands, set))?;
    Ok(match level {
        Some(_) => put_simulated_pressure(level, result),
        None => result,
    })
}

/// Puts `level` in the one simulated pressure. A fact equal to the one read applies nothing in
/// the settings, yet the simulation changed what the trims see: it then counts in `result`.
fn put_simulated_pressure(level: Option<MemoryPressure>, mut result: FactsResult) -> FactsResult {
    let (_read, before) = t3dd_alloc::pressure_parts();
    t3dd_alloc::simulate_pressure(level);
    if before != level && result.applied == 0 && result.waiting == 0 {
        result.applied = 1;
    }
    result
}

/// The plan of `simulate_facts`: the facts replaced and the settings that read them.
///
/// # Errors
///
/// Those of `simulate_facts`.
pub fn simulate_facts_plan(ctx: &ObserveCtx<'_>, facts: &[FactArg]) -> Result<Plan, CommandError> {
    plan_of_write(
        ctx,
        (MarkedTargets::Facts(facts), MarkedChange::Facts(facts)),
        |service| simulate_plan(service.registry(), facts),
        || {
            let facts: Vec<&str> = facts.iter().map(|fact| fact.name.as_str()).collect();
            format!("facts simulated: {}", facts.join(", "))
        },
    )
}

/// The plan of `clear_facts`: the facts given back and the settings that read them.
///
/// # Errors
///
/// The refusal of the marks of the plan.
pub fn clear_facts_plan(ctx: &ObserveCtx<'_>, names: &[String]) -> Result<Plan, CommandError> {
    plan_of_write(
        ctx,
        (
            MarkedTargets::FactNames(names),
            MarkedChange::FactsBack(names),
        ),
        |service| Ok(clear_plan_of(service, names)),
        || match names {
            [] => String::from("every simulated fact given back to the machine"),
            names => format!("facts given back to the machine: {}", names.join(", ")),
        },
    )
}

/// The plan of `setting.fact.simulate`: the facts replaced, the settings that read them.
pub(crate) fn simulate_plan(
    registry: &SettingsRegistry,
    facts: &[FactArg],
) -> Result<Plan, CommandError> {
    development_only(registry)?;
    let set = facts_of(registry, facts)?;
    // The plan refuses the level that `simulate_facts` refuses.
    simulated_level(&set)?;
    Ok(facts_plan(registry, set.iter().map(|(name, _)| name)))
}

/// `setting.fact.clear`, and `memory.pressure.simulate` with `none`: the simulated facts `names`
/// (all when empty) take back the values of the machine; the pressure is the one read again.
///
/// # Errors
///
/// The refusal of the settings service.
pub fn clear_facts(
    service: &mut SettingsService,
    call: InvocationId,
    commands: &t3dd_command::Registry,
    names: &[String],
) -> Result<FactsResult, CommandError> {
    let result = facts_result(service.clear_simulated(call, commands, names))?;
    let held = service.simulated_facts();
    if !held
        .iter()
        .any(|(name, _)| **name == *fact_names::MEMORY_PRESSURE)
    {
        return Ok(put_simulated_pressure(None, result));
    }
    Ok(result)
}

/// The plan of `setting.fact.clear`.
pub(crate) fn clear_plan_of(service: &SettingsService, names: &[String]) -> Plan {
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

/// The line of the plan of a session for a value that waits for `target` to reload, in the words
/// of the answers: `waits for the reload of the delay window`, `waits for the restart of the
/// program`. One allocation, of the final length.
fn waits_for_line(target: ReloadTarget) -> String {
    const WAITS_FOR_THE: &str = "waits for the ";
    let mut line = String::with_capacity(WAITS_FOR_THE.len() + reload_target_effect_len(target));
    line.push_str(WAITS_FOR_THE);
    push_reload_target_effect(&mut line, target);
    line
}

#[cfg(test)]
mod waits_for_tests {
    use super::waits_for_line;
    use crate::decl::ReloadTarget;

    /// The plan of a session says what reloads as the answers and the manual say it: a resource
    /// by its name in words, the host by the restart of the program; the line is held whole in
    /// the room it was given.
    #[test]
    fn the_plan_says_what_reloads_in_the_words_of_the_answers() {
        let resource = waits_for_line(ReloadTarget::Resource("delay_window"));
        assert_eq!(resource, "waits for the reload of the delay window");
        assert_eq!(resource.capacity(), resource.len());
        let host = waits_for_line(ReloadTarget::Host);
        assert_eq!(host, "waits for the restart of the program");
        assert_eq!(host.capacity(), host.len());
    }
}

//! The reads of the commands `setting.*` that run at node S2, on the service the lot lends
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/171-reglages-surface-de-commande.md` §9, `001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md`, point 6): after everything the pass posed
//! before them in the order of the main track, a coherent state, read without a copy.
//!
//! Each read builds its answer and nothing else: no list of the registry is made for it, no
//! value of the registry is changed.

use t3dd_base::{ErrorCode, NameKey, TrackId};
use t3dd_command::CommandError;

use crate::address::{Address, TrackName, split_address};
use crate::codes;
use crate::commands::answer::{
    ValueTexts, effect_text, failure, kind_text, limit_origin_text, position_text, refusal_error,
    reload_text, target_text,
};
use crate::commands::catalog::{SettingsCatalog, schema_words};
use crate::commands::forms::{
    CandidateRow, CheckResult, Description, DiffResult, Difference, FactList, FactRow, FileList,
    FileRow, FileState, Finding, FingerprintArgs, FingerprintResult, GetArgs, GetResult, ListArgs,
    ListResult, NameArgs, PendingResult, PendingRow, PlatformList, PlatformRow, ProfileArgs,
    ProfileDiffArgs, ProfileList, ProfileListArgs, ProfileRow, ProfileValue, ProvenanceOut,
    ProvenanceResult, SelectorList, SelectorRow, SettingRow, SettingState, UserList, UserRow,
    WinningSource,
};
use crate::commands::search::{NameOrder, SettingsSearch};
use crate::commands::service::SettingsService;
use crate::decl::{FactLimit, GroupName, Selects, Source, TakesEffect, Writer};
use crate::index::{Lookup, SettingKey};
use crate::registry::ProfileCompiler;
use crate::registry::device::{DeviceLimit, LimitOrigin};
use crate::registry::profiles::{CompiledProfile, file_path, profile_sources, written_rank};
use crate::registry::types::{
    Candidate, Outweighing, Position, Provenance, ProvenanceRow, Refusal,
};
use crate::registry::{ContextName, Ctx, SettingsRegistry};
use crate::source::{
    ConditionTest, EntryValue, FileLayer, ProfileDef, SourceSnapshot, ValueOrigin,
};
use crate::value::SettingValue;

/// The key of the setting `name` (without its address), or the refusal the registry gives.
pub(crate) fn key_named(
    registry: &SettingsRegistry,
    name: &str,
) -> Result<SettingKey, CommandError> {
    match registry.decl_index().lookup(name) {
        Lookup::Found { key, .. } => Ok(key),
        Lookup::ModuleAbsent(module) => Err(refusal_error(
            registry,
            name,
            &Refusal::ModuleAbsent { module },
        )),
        Lookup::Unknown => Err(refusal_error(registry, name, &registry.unknown(name))),
    }
}

/// The key and the address `target` names (`name`, `name@world`…).
pub(crate) fn target_of(
    registry: &SettingsRegistry,
    target: &str,
) -> Result<(SettingKey, Address), CommandError> {
    let (name, address) = split_address(target).map_err(|_| {
        let refusal = registry
            .address_refusal(target)
            .unwrap_or_else(|| registry.unknown(target));
        refusal_error(registry, target, &refusal)
    })?;
    Ok((key_named(registry, name)?, address))
}

/// The unit of a setting, as the manual writes it.
fn unit_of(registry: &SettingsRegistry, key: SettingKey) -> String {
    registry
        .field_desc(key)
        .and_then(|leaf| leaf.unit)
        .map_or_else(String::new, |unit| unit.to_string())
}

/// The state of a row of the provenance.
pub(crate) fn state_of(
    registry: &SettingsRegistry,
    texts: &mut ValueTexts<'_>,
    key: SettingKey,
    row: &ProvenanceRow,
) -> SettingState {
    let (running, waits_for) = match &row.pending {
        Some((running, target)) => (Some(texts.value(key, running)), Some(reload_text(*target))),
        None => (None, None),
    };
    let limit = row
        .limit
        .as_ref()
        .map_or_else(Vec::new, |limit| limit_texts(registry, texts, key, limit));
    let (outweighed_by, outweighs) = outweighing_texts(registry, texts, &row.outweighing);
    SettingState {
        name: String::from(registry.name(key)),
        target: target_text(row.target),
        value: texts.value(key, &row.effective),
        running,
        waits_for,
        position: position_text(registry, key, row.position),
        limit,
        clamped: row.clamped,
        derived_reads: derived_reads_of(row.derived_reads),
        module_on: row.module_on,
        outweighed_by,
        outweighs,
    }
}

/// What other settings of its set do to a setting, as its state says it (`<name>: <value>`):
/// the one whose value acts in its place, and those it acts in place of
/// (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`). Nothing is allocated when nothing is outweighed.
pub(crate) fn outweighing_texts(
    registry: &SettingsRegistry,
    texts: &mut ValueTexts<'_>,
    outweighing: &Outweighing,
) -> (Option<String>, Vec<String>) {
    let by = outweighing
        .by
        .as_ref()
        .map(|by| outweighing_text(registry, texts, "", by));
    let over = outweighing
        .over
        .iter()
        .map(|over| outweighing_text(registry, texts, "", over))
        .collect();
    (by, over)
}

/// The lines of a plan that say what other settings of its set would do to a value
/// (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`): `outweighed by <name>: <value>`, then one
/// `outweighs <name>: <value>` per setting it would act in place of.
pub(crate) fn outweighing_lines(
    registry: &SettingsRegistry,
    texts: &mut ValueTexts<'_>,
    outweighing: &Outweighing,
) -> Vec<String> {
    let mut lines =
        Vec::with_capacity(usize::from(outweighing.by.is_some()) + outweighing.over.len());
    if let Some(by) = &outweighing.by {
        lines.push(outweighing_text(registry, texts, "outweighed by ", by));
    }
    for over in &outweighing.over {
        lines.push(outweighing_text(registry, texts, "outweighs ", over));
    }
    lines
}

/// One setting of an outweighing, `<lead><name>: <value>`: the one writing of its text, for a
/// state and for a plan.
fn outweighing_text(
    registry: &SettingsRegistry,
    texts: &mut ValueTexts<'_>,
    lead: &str,
    (key, value): &(SettingKey, SettingValue),
) -> String {
    format!(
        "{lead}{}: {}",
        registry.name(*key),
        texts.value(*key, value)
    )
}

/// What `setting.masked` and `setting.outweighs` say of a write or a clear
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8, `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`), read on the states it reads back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Said {
    /// `setting.masked`: a value read back masked by a stronger position or outweighed by
    /// another setting of its set.
    pub(crate) masked: bool,
    /// `setting.outweighs`: a value read back that acts in place of another setting.
    pub(crate) outweighs: bool,
}

impl Said {
    /// What a state read back says, `masked` when a stronger position masks the value written:
    /// masked by that position or by another setting of its set; acting in place of another
    /// setting only when the value written acts, masked by nothing stronger — otherwise the
    /// warning would name a setting the write did not touch. The one rule of the warnings of
    /// every write and clear.
    pub(crate) fn of(state: &SettingState, masked: bool) -> Self {
        Self {
            masked: masked || state.outweighed_by.is_some(),
            outweighs: !masked && !state.outweighs.is_empty(),
        }
    }

    /// What two reads say together.
    #[must_use]
    pub(crate) fn and(self, other: Self) -> Self {
        Self {
            masked: self.masked || other.masked,
            outweighs: self.outweighs || other.outweighs,
        }
    }

    /// The warnings said, `setting.masked` then `setting.outweighs`.
    pub(crate) fn codes(self) -> impl Iterator<Item = ErrorCode> {
        [
            (self.masked, codes::warnings::MASKED),
            (self.outweighs, codes::warnings::OUTWEIGHS),
        ]
        .into_iter()
        .filter_map(|(said, code)| said.then_some(code))
    }
}

/// What a write or a clear of a source fills, for the judgment of what its answer says
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8, `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Aim {
    /// A value posed at this position: a direct entry of the project, of a platform that
    /// applies, of the user source, of the session.
    Direct(Position),
    /// A value of the profile `profile` of `selector`: a file of profiles of the author.
    #[cfg(feature = "author-files")]
    Profile {
        /// The selector.
        selector: SettingKey,
        /// The profile.
        profile: NameKey,
    },
    /// The profile of `Profile` as the registry stands (`Aim::resolved`): the places
    /// `Position::Profile { source, selector }` of each source in `sources` whose choice of the
    /// selector is that profile or one that extends it.
    #[cfg(feature = "author-files")]
    Profiles {
        /// The selector.
        selector: SettingKey,
        /// The sources whose choice reaches the profile.
        sources: crate::decl::SourceSet,
    },
    /// A profile some source chooses, by a choice a stronger one masks: the value written is
    /// masked whatever its key (`Aim::resolved`).
    #[cfg(feature = "author-files")]
    ChoiceMasked,
    /// A value of the platform `0`, placed by its rank as the registry stands when the write
    /// ends (`Aim::resolved`): its order or the facts may change while the file is written.
    #[cfg(feature = "author-files")]
    Platform(NameKey),
    /// Entries of the platform `0` removed, placed likewise (`Aim::resolved`).
    #[cfg(feature = "author-files")]
    PlatformCleared(NameKey),
    /// Entries removed at this position: what shows again, judged when it comes from this
    /// position or one under it (a platform by its rank).
    Cleared(Position),
    /// Nothing the judgment can place (a platform that does not apply, the values of a profile
    /// removed): the answer says nothing more.
    #[default]
    Unplaced,
}

impl Aim {
    /// The aim as the registry stands, for `key` at `address`: a profile is placed in each source
    /// whose choice of its selector, read at that address, is that profile or one that extends
    /// it; chosen by none, it fills no place; masked when only a losing choice reaches it, or
    /// when the winning choice reaches it through a closer profile that gives `key` itself.
    #[cfg(feature = "author-files")]
    pub(crate) fn resolved(
        self,
        registry: &SettingsRegistry,
        (key, address): (SettingKey, Address),
    ) -> Self {
        match self {
            Self::Profile { selector, profile } => {
                match choosing_sources(registry, (selector, profile), (key, address)) {
                    Reached::Winning(sources) => Self::Profiles { selector, sources },
                    Reached::Losing => Self::ChoiceMasked,
                    Reached::Nowhere => Self::Unplaced,
                }
            }
            // A platform that applies no more fills no place.
            Self::Platform(platform) => registry
                .posed_in(Source::Platform, Some(platform))
                .map_or(Self::Unplaced, Self::Direct),
            Self::PlatformCleared(platform) => registry
                .posed_in(Source::Platform, Some(platform))
                .map_or(Self::Unplaced, Self::Cleared),
            aim => aim,
        }
    }

    /// The aim as the registry stands: without the files of the author, no profile to choose.
    #[cfg(not(feature = "author-files"))]
    pub(crate) fn resolved(
        self,
        _registry: &SettingsRegistry,
        _written: (SettingKey, Address),
    ) -> Self {
        self
    }

    /// Whether the value at `position` is one of the entry a write of this aim, resolved, poses;
    /// never for an aim that removes, or that fills no place.
    pub(crate) fn is_filled_by(self, position: Position) -> bool {
        match self {
            Self::Direct(aimed) => same_place(position, aimed),
            #[cfg(feature = "author-files")]
            Self::Profiles { selector, sources } => matches!(
                position,
                Position::Profile { selector: held, source } if held == selector && sources.contains(source)
            ),
            _ => false,
        }
    }
}

/// Whether two positions are the same place of a resolution: a direct entry by its source,
/// its address and its platform, `auto` or not; any other by itself.
fn same_place(held: Position, aimed: Position) -> bool {
    match (held, aimed) {
        (
            Position::Direct {
                source,
                addressed,
                platform,
                ..
            },
            Position::Direct {
                source: aimed_source,
                addressed: aimed_addressed,
                platform: aimed_platform,
                ..
            },
        ) => source == aimed_source && addressed == aimed_addressed && platform == aimed_platform,
        _ => held == aimed,
    }
}

/// How the choices of a selector reach a profile, for one key.
#[cfg(feature = "author-files")]
enum Reached {
    /// The winning choice reaches it, and gives the key from it: the sources whose choice reaches
    /// it.
    Winning(crate::decl::SourceSet),
    /// Only a losing choice reaches it, or the winning one through a closer profile that gives
    /// the key itself.
    Losing,
    /// No choice reaches it.
    Nowhere,
}

/// How the choices of `selector` reach the profile `profile` for `key` — the profile itself, or
/// one that extends it, the chain of `extends` followed (each candidate of the value of the
/// selector at `address`, its default included).
#[cfg(feature = "author-files")]
fn choosing_sources(
    registry: &SettingsRegistry,
    (selector, profile): (SettingKey, NameKey),
    (key, address): (SettingKey, Address),
) -> Reached {
    let Some(selects) = registry.info(selector).and_then(|info| info.decl.selects) else {
        return Reached::Nowhere;
    };
    let Some(row) = registry
        .provenance(selector, address)
        .and_then(|provenance| provenance.rows.into_iter().next())
    else {
        return Reached::Nowhere;
    };
    // A chain is followed at most once per profile the registry holds: a cycle ends there.
    let held = registry.project.profiles.len()
        + registry
            .profile_files
            .iter()
            .map(|(_, snapshot)| snapshot.profiles.len())
            .sum::<usize>();
    let mut sources = crate::decl::SourceSet::NONE;
    let mut winning = None;
    for candidate in &row.candidates {
        let chosen = match (selects, &candidate.value) {
            (Selects::Group(_), SettingValue::Name(name)) => Some(name.text()),
            (Selects::Free(name), SettingValue::Bool(true)) => Some(name),
            _ => None,
        };
        let Some(closer) =
            chosen.and_then(|chosen| reaches(registry, (selector, chosen, profile), key, held))
        else {
            continue;
        };
        sources = sources.with(candidate.position.source());
        if candidate.position == row.position {
            winning = Some(closer);
        }
    }
    match winning {
        Some(false) => Reached::Winning(sources),
        Some(true) => Reached::Losing,
        None if sources.is_empty() => Reached::Nowhere,
        None => Reached::Losing,
    }
}

/// Whether the profile `chosen` of `selector` is `profile` or extends it, its chain of
/// `extends` followed at most `held` steps: `None` when it does not reach it; `Some(true)` when
/// a profile of the chain before it gives `key` itself, `Some(false)` otherwise.
#[cfg(feature = "author-files")]
fn reaches(
    registry: &SettingsRegistry,
    (selector, chosen, profile): (SettingKey, &str, NameKey),
    key: SettingKey,
    held: usize,
) -> Option<bool> {
    let mut name = NameKey::new(chosen).ok();
    let mut closer = false;
    for _ in 0..=held {
        let at = name?;
        if at == profile {
            return Some(closer);
        }
        let def =
            crate::commands::project::profile_def(registry, selector, at).map(|(def, _, _)| def);
        closer |= def.is_some_and(|def| def.values.iter().any(|entry| entry.key == key));
        name = def.and_then(|def| def.extends);
    }
    None
}

/// Whether the position `held` is `cleared` or under it: a weaker source, or, between two
/// platforms, one the order puts at or under the rank of the other.
fn at_or_under(held: Position, cleared: Position) -> bool {
    match (held, cleared) {
        (
            Position::Direct {
                source: Source::Platform,
                platform: held,
                ..
            },
            Position::Direct {
                source: Source::Platform,
                platform: cleared,
                ..
            },
        ) => held <= cleared,
        _ => held.source() <= cleared.source(),
    }
}

/// What `aim` is in `row`: `Some(false)` when its value is the one that wins, `Some(true)` when
/// a stronger position masks the value it holds, `None` when the judgment has nothing to say —
/// the source holds no value there (a platform whose conditions do not hold, a profile not
/// chosen), or, for a clear, a stronger source than the one cleared gives the value.
fn judged(row: &ProvenanceRow, aim: Aim) -> Option<bool> {
    // The value `fills` places: the one that wins, or one a stronger position masks.
    let placed = || {
        if aim.is_filled_by(row.position) {
            Some(false)
        } else {
            row.candidates
                .iter()
                .any(|candidate| aim.is_filled_by(candidate.position))
                .then_some(true)
        }
    };
    match aim {
        Aim::Unplaced => None,
        Aim::Cleared(cleared) => at_or_under(row.position, cleared).then_some(false),
        Aim::Direct(_) => placed(),
        #[cfg(feature = "author-files")]
        Aim::Profiles { .. } => placed(),
        #[cfg(feature = "author-files")]
        Aim::ChoiceMasked => Some(true),
        // Resolved before it is judged (`Aim::resolved`).
        #[cfg(feature = "author-files")]
        Aim::Profile { .. } => None,
        #[cfg(feature = "author-files")]
        Aim::Platform(_) | Aim::PlatformCleared(_) => None,
    }
}

/// The states of `key` at `address` a write or a clear reads back, pushed to `out`, and what
/// they say (`Said`), judged on the row of the address written alone, as `setting.set` is
/// (`judged`): masked by a stronger position, outweighed or outweighing; nothing when the
/// judgment has nothing to say.
pub(crate) fn written_states_of(
    registry: &SettingsRegistry,
    texts: &mut ValueTexts<'_>,
    (key, address): (SettingKey, Address),
    aim: Aim,
    out: &mut Vec<SettingState>,
) -> Result<Said, CommandError> {
    let provenance = provenance_of(registry, key, address, registry.name(key))?;
    let aim = aim.resolved(registry, (key, address));
    let mut said = Said::default();
    // Its first row is that of the address written.
    for (at, row) in provenance.rows.iter().enumerate() {
        let state = state_of(registry, texts, key, row);
        if at == 0
            && let Some(masked) = judged(row, aim)
        {
            said = Said::of(&state, masked);
        }
        out.push(state);
    }
    Ok(said)
}

/// What a write of `key` at `address` says (`Said`), judged on the row of that address alone,
/// as `written_states_of` judges it, with no state read back but that row's.
pub(crate) fn written_said(
    registry: &SettingsRegistry,
    texts: &mut ValueTexts<'_>,
    (key, address): (SettingKey, Address),
    aim: Aim,
) -> Said {
    let aim = aim.resolved(registry, (key, address));
    registry
        .provenance(key, address)
        .and_then(|provenance| provenance.rows.into_iter().next())
        .and_then(|row| {
            let masked = judged(&row, aim)?;
            Some(Said::of(&state_of(registry, texts, key, &row), masked))
        })
        .unwrap_or_default()
}

/// The word of the least side of a limit of the device, in the answers.
pub(crate) const LIMIT_MIN: &str = "min";
/// The word of the greatest side of a limit of the device.
pub(crate) const LIMIT_MAX: &str = "max";

/// The sides of a limit of the device, each with where it comes from, as `setting.get` says
/// them: `max 17179869184 (fact memory.allowed_bytes)`, `min 1024 (platform low_end, line 12)`.
/// A side the device does not bound is left out.
pub(crate) fn limit_texts(
    registry: &SettingsRegistry,
    texts: &mut ValueTexts<'_>,
    key: SettingKey,
    limit: &DeviceLimit,
) -> Vec<String> {
    [(LIMIT_MIN, &limit.min), (LIMIT_MAX, &limit.max)]
        .into_iter()
        .filter_map(|(word, side)| {
            let (bound, origin) = side.as_ref()?;
            Some(format!(
                "{word} {} ({})",
                texts.value(key, bound),
                limit_origin_text(Some(registry), origin)
            ))
        })
        .collect()
}

/// The least and the greatest values of the limit `limit` of a [`SettingState`], without where
/// they come from; empty for a side the device does not bound.
pub fn limit_bounds(limit: &[String]) -> (&str, &str) {
    let bound = |word: &str| {
        limit
            .iter()
            .filter_map(|side| side.strip_prefix(word)?.trim_start().split(" (").next())
            .next()
            .unwrap_or_default()
    };
    (bound(LIMIT_MIN), bound(LIMIT_MAX))
}

/// The facts a declaration limits a setting by: `max: memory.allowed_bytes`.
fn fact_limit_texts(limit: &FactLimit) -> Vec<String> {
    [(LIMIT_MIN, limit.min), (LIMIT_MAX, limit.max)]
        .into_iter()
        .filter_map(|(word, fact)| fact.map(|fact| format!("{word}: {fact}")))
        .collect()
}

/// What the rule of a derived default reads, as `setting.get` says it.
pub(crate) fn derived_reads_of(reads: &[&str]) -> Vec<String> {
    reads.iter().map(|read| String::from(*read)).collect()
}

/// The states of `key` at `address`: the common value and one per world, output or profile of
/// its scope for the common address; that of the context named otherwise.
pub(crate) fn states_of(
    registry: &SettingsRegistry,
    texts: &mut ValueTexts<'_>,
    key: SettingKey,
    address: Address,
    target: &str,
    out: &mut Vec<SettingState>,
) -> Result<(), CommandError> {
    for row in &provenance_of(registry, key, address, target)?.rows {
        out.push(state_of(registry, texts, key, row));
    }
    Ok(())
}

/// The provenance of `key` at `address`, or the refusal of an address that names no live
/// context, `target` as the call named it.
fn provenance_of(
    registry: &SettingsRegistry,
    key: SettingKey,
    address: Address,
    target: &str,
) -> Result<Provenance, CommandError> {
    registry
        .provenance(key, address)
        .ok_or_else(|| refusal_error(registry, target, &unknown_context(address)))
}

/// The refusal of an address that names no live world, output or profile.
fn unknown_context(address: Address) -> Refusal {
    match address {
        Address::Track(_) => Refusal::UnknownTrack,
        Address::Output(_) => Refusal::UnknownOutput,
        Address::User(_) => Refusal::UnknownUser,
        Address::Common => Refusal::Unknown {
            suggestions: Default::default(),
        },
    }
}

/// `setting.list`: a page of the settings of `registry`, in the order of their names (`order`,
/// made once), with their effective value and the source that gives it; `page_size` rows when the
/// call gives no `limit`. What the host answers (the registry of its service, its search's order,
/// `setting.list_page_size`) and what a tool answers on a registry it froze
/// (`001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`, point 2).
pub fn settings_page(
    registry: &SettingsRegistry,
    order: &NameOrder,
    args: &ListArgs,
    page_size: u32,
) -> Result<ListResult, CommandError> {
    let index = registry.decl_index();
    debug_assert_eq!(
        order.declared(),
        index.len(),
        "the order of the names of another registry"
    );
    // The source whose values alone are listed: named, and, for the file for all the projects,
    // a source this host has (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, point 8).
    let winning = args.winning_source.map(WinningSource::source);
    if winning == Some(Source::AllProjects) {
        crate::commands::edit::all_projects_place(registry)?;
    }
    // The order of the names frozen once: the page starts after the cursor, found by halves,
    // and stops past the prefix.
    let keys = page_keys(
        registry,
        order,
        args.prefix.as_deref(),
        args.cursor.as_deref(),
    )
    .filter(|key| {
        args.module
            .as_deref()
            .is_none_or(|module| index.module(*key).is_some_and(|held| held.0 == module))
            && args.group.as_deref().is_none_or(|group| {
                registry.info(*key).is_some_and(
                    |info| matches!(info.group, GroupName::Named(held) if held == group),
                )
            })
            && (!args.pending_only || registry.pending.iter().any(|held| held.key == *key))
    });
    let limit = match args.limit {
        0 => page_size,
        limit => limit,
    };
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let mut texts = ValueTexts::new(index);
    let mut rows = Vec::new();
    let mut released = Vec::new();
    let mut next = None;
    for key in keys {
        let Some(resolved) = registry.resolved_at(key, Ctx::Common) else {
            continue;
        };
        if winning.is_some_and(|source| resolved.position.source() != source) {
            continue;
        }
        // A value at the position of its default is its default: nothing to compute.
        if args.changed_only
            && (matches!(resolved.position, Position::Default { .. })
                || registry.derive(key, Ctx::Common, &mut released).0 == resolved.value)
        {
            continue;
        }
        if rows.len() == limit {
            next = rows.last().map(|row: &SettingRow| row.name.clone());
            break;
        }
        let info = registry.info(key);
        rows.push(SettingRow {
            name: String::from(registry.name(key)),
            kind: info.map_or_else(String::new, |info| kind_text(info.kind)),
            value: texts.value(key, &resolved.value),
            source: position_text(registry, key, resolved.position),
            unit: unit_of(registry, key),
            module_on: info.is_none_or(|info| registry.module_on(info.set)),
            pending: registry.pending.iter().any(|held| held.key == key),
        });
    }
    Ok(ListResult { rows, next })
}

/// The keys of `order` (every key, in the order of the names) after `cursor` and under
/// `prefix`: the start found by halves, the walk stopped past the prefix.
fn page_keys<'k>(
    registry: &'k SettingsRegistry,
    order: &'k NameOrder,
    prefix: Option<&'k str>,
    cursor: Option<&'k str>,
) -> impl Iterator<Item = SettingKey> + 'k {
    let by_name = order.keys();
    let after_cursor = cursor.map_or(0, |cursor| {
        by_name.partition_point(|key| registry.name(*key) <= cursor)
    });
    let at_prefix = prefix.map_or(0, |prefix| {
        by_name.partition_point(|key| registry.name(*key) < prefix)
    });
    by_name
        .get(after_cursor.max(at_prefix)..)
        .unwrap_or_default()
        .iter()
        .copied()
        .take_while(move |key| prefix.is_none_or(|prefix| registry.name(*key).starts_with(prefix)))
}

/// `setting.describe`: the declaration of a setting, and what applies to it on this device.
pub(crate) fn describe(
    service: &SettingsService,
    search: &SettingsSearch,
    catalog: &SettingsCatalog,
    args: &NameArgs,
) -> Result<Description, CommandError> {
    let registry = service.registry();
    let key = key_named(registry, &args.name)?;
    let info = registry
        .info(key)
        .ok_or_else(|| refusal_error(registry, &args.name, &registry.unknown(&args.name)))?;
    let decl = info.decl;
    let schema: serde_json::Value =
        serde_json::from_str(catalog.schema_of(key)).unwrap_or_default();
    let text = |field: &str| {
        schema
            .get(field)
            .and_then(serde_json::Value::as_str)
            .map(String::from)
            .unwrap_or_default()
    };
    let mut texts = ValueTexts::new(registry.decl_index());
    let limit = registry.limit_of(key);
    let (least, greatest) = limit.map_or((None, None), |limit| {
        (limit.min.as_ref(), limit.max.as_ref())
    });
    let from = |side: Option<&(SettingValue, LimitOrigin)>| {
        side.map(|(_, origin)| limit_origin_text(Some(registry), origin))
    };
    // What the declaration says, and that the machine does not say it: such a fact bounds nothing.
    let fact_limits = registry
        .decl_index()
        .fact_limit(key)
        .map_or_else(Vec::new, fact_limit_texts);
    let facts_missing = registry
        .decl_index()
        .fact_limit(key)
        .into_iter()
        .flat_map(|limit| limit.min.into_iter().chain(limit.max))
        .filter(|fact| registry.facts.get(fact).as_number().is_none())
        .map(String::from)
        .collect();
    Ok(Description {
        name: String::from(registry.name(key)),
        kind: kind_text(info.kind),
        schema: String::from(catalog.schema_of(key)),
        default: schema
            .get(schema_words::DEFAULT)
            .map(ToString::to_string)
            .unwrap_or_default(),
        default_origin: text(schema_words::DEFAULT_ORIGIN),
        default_reads: match decl.default {
            crate::decl::DefaultRule::Derived { reads, .. } => {
                reads.iter().map(|read| String::from(*read)).collect()
            }
            _ => Vec::new(),
        },
        limit_min: least.map(|(value, _)| texts.value(key, value)),
        limit_max: greatest.map(|(value, _)| texts.value(key, value)),
        limit_min_from: from(least),
        limit_max_from: from(greatest),
        fact_limits,
        fact_limits_missing: facts_missing,
        unit: unit_of(registry, key),
        description: String::from(search.description_of(key)),
        sources: decl
            .sources
            .members()
            .map(|source| String::from(source.as_str()))
            .collect(),
        writer: String::from(match decl.writer {
            Writer::Author => "author",
            Writer::Player => "player",
        }),
        scope: String::from(decl.scope.as_str()),
        admin: decl.admin,
        takes_effect: effect_text(decl.takes_effect),
        reason: match decl.takes_effect {
            TakesEffect::NextBoundary => String::new(),
            TakesEffect::Reload { reason, .. } | TakesEffect::Build { reason } => {
                String::from(reason)
            }
        },
        group: String::from(match info.group {
            GroupName::None => "none",
            GroupName::Named(group) => group,
        }),
        rebuilds: decl
            .rebuilds
            .iter()
            .map(|item| String::from(*item))
            .collect(),
        module: registry
            .decl_index()
            .module(key)
            .map_or_else(String::new, |module| String::from(module.0)),
        default_module: registry
            .decl_index()
            .key_default(key)
            .map_or_else(String::new, |default| String::from(default.module.0)),
        module_on: registry.module_on(info.set),
        since: decl.since.map(String::from),
        renamed_from: decl
            .renamed_from
            .iter()
            .map(|name| String::from(*name))
            .collect(),
    })
}

/// `setting.get`: the state of the settings named, or under a prefix: for a setting of a scope
/// without an address, the common value then one per world, output or profile.
pub(crate) fn get(
    service: &SettingsService,
    order: &NameOrder,
    args: &GetArgs,
) -> Result<GetResult, CommandError> {
    get_in(
        service.registry(),
        order,
        args,
        service.file_settings().list_page_size,
    )
}

/// The states of the settings `args` names, in `registry` (the registry of the service, or one
/// frozen for a preview on another device), whose keys in the order of their names are
/// `order`: each name given, then the settings under the prefix, a page at a time
/// (`limit`, `page_size` when 0, after `cursor`), a name given not repeated.
pub(crate) fn get_in(
    registry: &SettingsRegistry,
    order: &NameOrder,
    args: &GetArgs,
    page_size: u32,
) -> Result<GetResult, CommandError> {
    if args.names.is_empty() && args.prefix.is_none() {
        return Err(failure(
            t3dd_command::codes::INVALID_ARGUMENTS,
            String::from("name the settings: `names` or `prefix`"),
        ));
    }
    let mut texts = ValueTexts::new(registry.decl_index());
    let mut states = Vec::new();
    // A setting named without an address is given whole: the prefix skips it. One named with
    // an address gives the row of its context: the prefix gives its other rows, that one left
    // out. Each row comes once.
    let mut given = Vec::with_capacity(args.names.len());
    // Each row named, by its place: the prefix only adds rows after them, and only those leave.
    let mut given_rows: Vec<(SettingKey, usize)> = Vec::new();
    for target in &args.names {
        let (key, address) = target_of(registry, target)?;
        let from = states.len();
        states_of(registry, &mut texts, key, address, target, &mut states)?;
        match address {
            Address::Common => given.push(key),
            _ => given_rows.extend((from..states.len()).map(|row| (key, row))),
        }
    }
    let mut next = None;
    if let Some(prefix) = args.prefix.as_deref() {
        let limit = match args.limit {
            0 => page_size,
            limit => limit,
        };
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let keys = page_keys(registry, order, Some(prefix), args.cursor.as_deref())
            .filter(|key| !given.contains(key));
        let mut last = None;
        for (taken, key) in keys.enumerate() {
            if taken == limit {
                // The cursor names the last setting answered, as `setting.list`'s does.
                next = last.map(|key| String::from(registry.name(key)));
                break;
            }
            let from = states.len();
            states_of(
                registry,
                &mut texts,
                key,
                Address::Common,
                registry.name(key),
                &mut states,
            )?;
            // The rows of the contexts named already leave the page, in one pass.
            if given_rows.iter().any(|(held, _)| *held == key) {
                let mut kept = from;
                for at in from..states.len() {
                    let named = given_rows.iter().any(|(held, row)| {
                        *held == key && states[*row].target == states[at].target
                    });
                    if !named {
                        states.swap(kept, at);
                        kept += 1;
                    }
                }
                states.truncate(kept);
            }
            last = Some(key);
        }
    }
    Ok(GetResult { states, next })
}

/// The text of where a value was posed.
pub(crate) fn origin_text(origin: ValueOrigin) -> String {
    match origin {
        ValueOrigin::Code => String::from("code"),
        ValueOrigin::File(at) => format!("line {}, column {}", at.line, at.column),
        ValueOrigin::Invocation(word) => {
            let call = crate::commands::service::invocation_of(word);
            format!("call {} of source {}", call.seq, call.source.number)
        }
        ValueOrigin::Argument(rank) => format!("argument {rank} of the command line"),
    }
}

/// A candidate of a resolution. The default of a key that its module gives says that module
/// for its origin.
fn candidate_row(
    registry: &SettingsRegistry,
    texts: &mut ValueTexts<'_>,
    key: SettingKey,
    candidate: &Candidate,
) -> CandidateRow {
    let given = match candidate.position {
        Position::Default { .. } => registry.decl_index().key_default(key),
        _ => None,
    };
    CandidateRow {
        position: position_text(registry, key, candidate.position),
        value: texts.value(key, &candidate.value),
        origin: given.map_or_else(
            || origin_text(candidate.origin),
            |default| format!("module {}", default.module.0),
        ),
        masked: candidate.masked,
    }
}

/// `setting.source.list`: the full provenance of a setting of `registry`, every candidate of each
/// row. What the host answers on the registry of its service, and a tool on a registry it froze
/// (`001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`, point 3).
pub fn setting_provenance(
    registry: &SettingsRegistry,
    args: &NameArgs,
) -> Result<ProvenanceResult, CommandError> {
    let (key, address) = target_of(registry, &args.name)?;
    let provenance = registry
        .provenance(key, address)
        .ok_or_else(|| refusal_error(registry, &args.name, &unknown_context(address)))?;
    let mut texts = ValueTexts::new(registry.decl_index());
    let rows = provenance
        .rows
        .iter()
        .map(|row| ProvenanceOut {
            state: state_of(registry, &mut texts, key, row),
            candidates: row
                .candidates
                .iter()
                .map(|candidate| candidate_row(registry, &mut texts, key, candidate))
                .collect(),
            would_return: row
                .would_return
                .as_ref()
                .map(|candidate| candidate_row(registry, &mut texts, key, candidate)),
        })
        .collect();
    Ok(ProvenanceResult { rows })
}

/// `setting.pending.list`: the values that wait for their target to reload.
pub(crate) fn pending_list(service: &SettingsService) -> PendingResult {
    let registry = service.registry();
    let mut texts = ValueTexts::new(registry.decl_index());
    let rows = registry
        .pending
        .iter()
        .map(|pending| PendingRow {
            name: String::from(registry.name(pending.key)),
            target: target_text(registry.target_of(pending.ctx)),
            waits_for: reload_text(pending.target),
            running: texts.value(pending.key, &pending.running),
            waiting: registry
                .resolved_at(pending.key, pending.ctx)
                .map_or_else(String::new, |resolved| {
                    texts.value(pending.key, &resolved.value)
                }),
        })
        .collect();
    PendingResult { rows }
}

/// A writing of a profile: its definition, its file, its layer.
type ProfileWriting<'r> = (&'r ProfileDef, &'r str, FileLayer);

/// Every profile definition of the files of the author, with its file, in the order of the
/// rule the compiler keeps them by (`written_rank`, `001-socle-du-moteur-et-reglages/226-reglages-decision-048-une-edition-ecrit-dans-la-table-que-le-fichie.md`):
/// for one selector and name, the writing kept comes first, so that a search finds it. The
/// files are borrowed: only the rows answered copy theirs.
fn profile_defs(registry: &SettingsRegistry) -> Vec<ProfileWriting<'_>> {
    let mut defs: Vec<ProfileWriting<'_>> = profile_sources(registry)
        .flat_map(|(layer, snapshot)| {
            let file = file_path(snapshot);
            snapshot.profiles.iter().map(move |def| (def, file, layer))
        })
        .collect();
    defs.sort_by_key(|&(def, file, layer)| {
        (
            def.selector,
            def.name.as_str(),
            written_rank(layer, file, def.at),
        )
    });
    defs
}

/// The compiled profile `name` of the selector `selector`: its values, its parents resolved.
fn compiled(
    registry: &SettingsRegistry,
    selector: SettingKey,
    name: NameKey,
) -> Option<&CompiledProfile> {
    match registry.info(selector)?.decl.selects? {
        // Looked up, never interned: a name of a caller that no table holds is the name of
        // no profile, and nothing is kept of it.
        Selects::Group(_) => registry
            .book
            .find(selector, t3dd_collections::find_name(name.as_str())?),
        // A free selector has one profile, of its own name: any other name is none.
        Selects::Free(free) if free == name.as_str() => registry.book.free(selector),
        Selects::Free(_) => None,
    }
}

/// The row of a profile definition.
fn profile_row(registry: &SettingsRegistry, def: &ProfileDef, file: &str) -> ProfileRow {
    ProfileRow {
        selector: String::from(registry.name(def.selector)),
        profile: String::from(def.name.as_str()),
        file: String::from(file),
        extends: def.extends.map(|parent| String::from(parent.as_str())),
        after: def
            .after
            .iter()
            .map(|name| String::from(name.as_str()))
            .collect(),
        line: def.at.line,
        values: Vec::new(),
    }
}

/// `setting.profile.list`: the profiles, by selector and name, with their file and parents.
pub(crate) fn profile_list(
    service: &SettingsService,
    args: &ProfileListArgs,
) -> Result<ProfileList, CommandError> {
    let registry = service.registry();
    let only = args
        .selector
        .as_deref()
        .map(|name| key_named(registry, name))
        .transpose()?;
    let mut profiles: Vec<ProfileRow> = profile_defs(registry)
        .into_iter()
        .filter(|(def, _, _)| only.is_none_or(|selector| def.selector == selector))
        .map(|(def, file, _)| profile_row(registry, def, file))
        .collect();
    profiles.sort_by(|a, b| (&a.selector, &a.profile).cmp(&(&b.selector, &b.profile)));
    Ok(ProfileList { profiles })
}

/// The values of the profile `name` of `selector`, its parents resolved, as text; the origin of
/// each names the file it is written in, a value inherited from a profile of another file
/// included.
fn profile_values(
    registry: &SettingsRegistry,
    texts: &mut ValueTexts<'_>,
    selector: SettingKey,
    name: NameKey,
) -> Vec<ProfileValue> {
    compiled(registry, selector, name).map_or_else(Vec::new, |profile| {
        profile
            .values
            .iter()
            .map(|(key, entry)| {
                // The file the compiler took the value from, its parents' and the files of the
                // project and of the engine told apart: never found again by its line alone.
                let origin = match (entry.origin, profile.files.get(entry.file)) {
                    (ValueOrigin::File(at), Some((file, _))) if !file.is_empty() => {
                        format!("{file}, line {}, column {}", at.line, at.column)
                    }
                    (other, _) => origin_text(other),
                };
                ProfileValue {
                    name: String::from(registry.name(*key)),
                    value: texts.entry(*key, &entry.value),
                    origin,
                }
            })
            .collect()
    })
}

/// The name and the value, as text, of each value of the profile `name` of `selector`, its
/// parents resolved: what a comparison reads, no origin made.
fn profile_pairs(
    registry: &SettingsRegistry,
    texts: &mut ValueTexts<'_>,
    selector: SettingKey,
    name: NameKey,
) -> Vec<(String, String)> {
    compiled(registry, selector, name).map_or_else(Vec::new, |profile| {
        profile
            .values
            .iter()
            .map(|(key, entry)| {
                (
                    String::from(registry.name(*key)),
                    texts.entry(*key, &entry.value),
                )
            })
            .collect()
    })
}

/// The refusal of a profile no file declares for `selector`.
pub(crate) fn unknown_profile(selector: &str, profile: &str) -> CommandError {
    failure(
        crate::codes::PROFILE_UNKNOWN,
        format!(
            "{selector}: no profile {profile} of this selector; setting.profile.list lists them"
        ),
    )
}

/// The selector and the name of a profile named by a call.
fn profile_named(
    registry: &SettingsRegistry,
    selector: &str,
    profile: &str,
) -> Result<(SettingKey, NameKey), CommandError> {
    let key = key_named(registry, selector)?;
    if registry
        .info(key)
        .and_then(|info| info.decl.selects)
        .is_none()
    {
        return Err(failure(
            crate::codes::PROFILE_UNKNOWN,
            format!("{selector}: not a selector; setting.selector.list lists them"),
        ));
    }
    let name = NameKey::new(profile).map_err(|_| {
        failure(
            t3dd_command::codes::INVALID_ARGUMENTS,
            format!("{profile}: a profile is named `[a-z][a-z0-9_]*`"),
        )
    })?;
    Ok((key, name))
}

/// `setting.profile.describe`: the values a profile poses, its parents resolved, its file and
/// its lines.
pub(crate) fn profile_describe(
    service: &SettingsService,
    args: &ProfileArgs,
) -> Result<ProfileRow, CommandError> {
    let registry = service.registry();
    let (selector, name) = profile_named(registry, &args.selector, &args.profile)?;
    let defs = profile_defs(registry);
    let (def, file, _) = defs
        .iter()
        .find(|(def, _, _)| def.selector == selector && def.name == name)
        .ok_or_else(|| unknown_profile(&args.selector, &args.profile))?;
    let mut row = profile_row(registry, def, file);
    let mut texts = ValueTexts::new(registry.decl_index());
    row.values = profile_values(registry, &mut texts, selector, name);
    Ok(row)
}

/// `setting.profile.diff`: the settings whose value differs between two profiles of one
/// selector, their parents resolved.
pub(crate) fn profile_diff(
    service: &SettingsService,
    args: &ProfileDiffArgs,
) -> Result<DiffResult, CommandError> {
    let registry = service.registry();
    let (selector, a) = profile_named(registry, &args.selector, &args.a)?;
    let (_, b) = profile_named(registry, &args.selector, &args.b)?;
    // Both must be declared: a profile no file declares is refused, never compared as empty.
    let defs = profile_defs(registry);
    for (name, text) in [(a, &args.a), (b, &args.b)] {
        if !defs
            .iter()
            .any(|(def, _, _)| def.selector == selector && def.name == name)
        {
            return Err(unknown_profile(&args.selector, text));
        }
    }
    let mut texts = ValueTexts::new(registry.decl_index());
    let left = profile_pairs(registry, &mut texts, selector, a);
    let right = profile_pairs(registry, &mut texts, selector, b);
    Ok(DiffResult {
        differences: differences(left, right),
        refused: Vec::new(),
    })
}

/// The names whose value differs between two lists of values, each sorted by name.
pub(crate) fn differences(
    a: impl IntoIterator<Item = (String, String)>,
    b: impl IntoIterator<Item = (String, String)>,
) -> Vec<Difference> {
    let mut a: Vec<(String, String)> = a.into_iter().collect();
    let mut b: Vec<(String, String)> = b.into_iter().collect();
    a.sort();
    b.sort();
    let (mut left, mut right) = (a.into_iter().peekable(), b.into_iter().peekable());
    let mut out = Vec::new();
    loop {
        let order = match (left.peek(), right.peek()) {
            (None, None) => return out,
            (Some(_), None) => core::cmp::Ordering::Less,
            (None, Some(_)) => core::cmp::Ordering::Greater,
            (Some((a, _)), Some((b, _))) => a.cmp(b),
        };
        match order {
            core::cmp::Ordering::Less => {
                if let Some((name, value)) = left.next() {
                    out.push(Difference {
                        name,
                        a: Some(value),
                        b: None,
                    });
                }
            }
            core::cmp::Ordering::Greater => {
                if let Some((name, value)) = right.next() {
                    out.push(Difference {
                        name,
                        a: None,
                        b: Some(value),
                    });
                }
            }
            core::cmp::Ordering::Equal => {
                if let (Some((name, a)), Some((_, b))) = (left.next(), right.next())
                    && a != b
                {
                    out.push(Difference {
                        name,
                        a: Some(a),
                        b: Some(b),
                    });
                }
            }
        }
    }
}

/// What `setting.profile.check` carries from S2 to its job: a copy of the form of the profiles
/// (the compiler), the source of the project and the settings of the registry. The compilation
/// costs, and S2 is on the path of the boundary: it runs in the job, never at S2
/// (`001-socle-du-moteur-et-reglages/192-reglages-decision-017-validation.md`, point 6).
pub(crate) struct ProfileCheckWork {
    compiler: ProfileCompiler,
}

/// `setting.profile.check`, prepared at S2: the copies the job compiles.
pub(crate) fn profile_check_work(service: &SettingsService) -> ProfileCheckWork {
    let registry = service.registry();
    // The copy of the form of the files the compiler makes, and nothing more: the job compiles
    // it again as it is.
    let mut compiler = registry.profile_compiler();
    // The settings of the registry copied once, into the compiler.
    compiler.hold_own(registry.registry_settings().clone());
    ProfileCheckWork { compiler }
}

/// The job of `setting.profile.check`: what the compilation of the profiles says (overlaps,
/// cycles, absent parents, depth, writes outside their group, profiles of the project that
/// replace those of the engine), compiled again from the files the registry holds, on the
/// copies made at S2.
pub(crate) fn profile_check(work: &mut ProfileCheckWork) -> CheckResult {
    let shape = work.compiler.compile_held();
    let findings = shape.notes().iter().map(Finding::of_note).collect();
    CheckResult { findings }
}

/// `setting.selector.list`: the selectors, their profiles, the profile chosen and the source of
/// the choice, the worlds, outputs or profiles that choose another one, and the groups that
/// depart from the profile their level chooses for them.
pub(crate) fn selector_list(service: &SettingsService) -> SelectorList {
    let registry = service.registry();
    let defs = profile_defs(registry);
    let mut texts = ValueTexts::new(registry.decl_index());
    let mut released = Vec::new();
    let mut departing_groups = Vec::new();
    let mut selectors: Vec<SelectorRow> = (0..registry.len())
        .filter_map(crate::registry::key_at)
        .filter_map(|key| {
            let info = registry.info(key)?;
            let chooses = match info.decl.selects? {
                Selects::Group(group) => format!("group {group}"),
                Selects::Free(name) => format!("free profile {name}"),
            };
            let common = registry.resolved_at(key, Ctx::Common)?;
            let mut profiles: Vec<String> = defs
                .iter()
                .filter(|(def, _, _)| def.selector == key)
                .map(|(def, _, _)| String::from(def.name.as_str()))
                .collect();
            profiles.sort();
            profiles.dedup();
            let departing = registry
                .contexts_of_scope(info.decl.scope)
                .filter(|ctx| {
                    registry
                        .resolved_at(key, *ctx)
                        .is_some_and(|resolved| resolved.value != common.value)
                })
                .map(|ctx| target_text(registry.target_of(ctx)))
                .collect();
            // What the level of its group chooses for it: `auto`, its derived default. The
            // values a rule leaves go between two selectors.
            let level = match registry.level_choice(key) {
                Some(EntryValue::Value(value)) => Some(value.clone()),
                Some(EntryValue::Auto) => Some(registry.derive(key, Ctx::Common, &mut released).0),
                None => None,
            };
            released.clear();
            let name = String::from(registry.name(key));
            if matches!(info.decl.selects, Some(Selects::Group(_)))
                && level.as_ref().is_some_and(|level| *level != common.value)
            {
                departing_groups.push(name.clone());
            }
            Some(SelectorRow {
                name,
                chooses,
                profiles,
                chosen: texts.value(key, &common.value),
                source: position_text(registry, key, common.position),
                departing,
                level_chooses: level.map_or_else(String::new, |level| texts.value(key, &level)),
            })
        })
        .collect();
    selectors.sort_by(|a, b| a.name.cmp(&b.name));
    departing_groups.sort();
    SelectorList {
        selectors,
        departing_groups,
    }
}

/// The text of a condition of a platform file.
fn condition_text(fact: &str, test: &ConditionTest) -> String {
    match test {
        ConditionTest::Equals(value) => format!("{fact} = {value}"),
        ConditionTest::Within { min, max } => format!(
            "{fact} in {} ..= {}",
            min.map_or_else(|| String::from("-"), |min| min.to_string()),
            max.map_or_else(|| String::from("-"), |max| max.to_string())
        ),
    }
}

/// `setting.platform.list`: the platform files, in the order of the project, whether their
/// conditions hold on this machine and why, and their limits.
pub(crate) fn platform_list(service: &SettingsService) -> PlatformList {
    let registry = service.registry();
    let mut texts = ValueTexts::new(registry.decl_index());
    let mut platforms: Vec<PlatformRow> = registry
        .platforms
        .iter()
        // One removed leaves an empty source, which the project does not name any more.
        .filter(|platform| platform.snapshot.origin.is_some() || platform.rank.is_some())
        .map(|platform| PlatformRow {
            platform: String::from(platform.name.as_str()),
            file: platform
                .snapshot
                .origin
                .as_ref()
                .map_or_else(String::new, |origin| String::from(&*origin.path)),
            rank: platform.rank.map(u32::from),
            applies: platform.applies,
            reasons: platform
                .snapshot
                .conditions
                .iter()
                .map(|condition| {
                    format!(
                        "{}; this machine: {}",
                        condition_text(&condition.fact, &condition.test),
                        registry.facts().get(&condition.fact)
                    )
                })
                .collect(),
            limits: platform
                .snapshot
                .limits
                .iter()
                .map(|limit| {
                    format!(
                        "{}: {} ..= {}",
                        registry.name(limit.key),
                        limit
                            .min
                            .as_ref()
                            .map_or_else(|| String::from("-"), |min| texts.value(limit.key, min)),
                        limit
                            .max
                            .as_ref()
                            .map_or_else(|| String::from("-"), |max| texts.value(limit.key, max)),
                    )
                })
                .collect(),
        })
        .collect();
    platforms.sort_by(|a, b| {
        (a.rank.is_none(), a.rank, &a.platform).cmp(&(b.rank.is_none(), b.rank, &b.platform))
    });
    PlatformList { platforms }
}

/// `setting.fact.list`: the facts the registry holds, their provider, whether they change while
/// running, and whether a call simulates them.
pub(crate) fn fact_list(service: &SettingsService) -> FactList {
    let registry = service.registry();
    let mut facts: Vec<FactRow> = registry
        .facts()
        .iter()
        .map(|(name, value)| {
            let known = crate::fact::known_fact(name);
            FactRow {
                name: String::from(name),
                value: crate::file::fact_text(value),
                provider: known.map_or_else(String::new, |fact| String::from(fact.provider)),
                changes: known.is_some_and(|fact| fact.changes),
                simulated: service
                    .simulated_facts()
                    .iter()
                    .any(|(held, _)| &**held == name),
            }
        })
        .collect();
    facts.sort_by(|a, b| a.name.cmp(&b.name));
    FactList { facts }
}

/// The row of a file the registry read.
fn file_row(source: &str, snapshot: &SourceSnapshot) -> Option<FileRow> {
    let entries = snapshot.values.len() + snapshot.profiles.len() + snapshot.limits.len();
    Some(origin_row(source, snapshot.origin.as_ref()?, entries))
}

/// The row of a file read from `origin`, which gave `entries` entries.
fn origin_row(source: &str, origin: &crate::source::FileOrigin, entries: usize) -> FileRow {
    FileRow {
        source: String::from(source),
        path: String::from(&*origin.path),
        format: String::from(format_word(&origin.path, origin.layer)),
        fingerprint: origin.content.to_string(),
        entries: t3dd_base::saturated_u32(entries),
        state: FileState::Read,
        errors: Vec::new(),
    }
}

/// The word of the format of the file at `path` that feeds `layer`, on its row.
fn format_word(path: &str, layer: crate::source::FileLayer) -> &'static str {
    match crate::commands::files::file_format(path, layer) {
        Ok(crate::file::SettingsFileFormat::Json) => t3dd_base::JSON_EXTENSION_NAME,
        _ => crate::file::AUTHOR_EXTENSION_NAME,
    }
}

/// The row of the file for all the projects, where this host has that source: read, with the
/// faults of its reading, or absent, at the place its first write makes it
/// (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, point 8). None where the source does not exist.
fn all_projects_row(registry: &SettingsRegistry) -> Option<FileRow> {
    let source = Source::AllProjects.as_str();
    if let Some(mut row) = file_row(source, &registry.all_projects) {
        if registry.all_projects_unreadable {
            row.state = FileState::Unreadable;
        }
        // Each fault on its line: the faults of its reading, its lists past the cap, its lines a
        // check of a set took out; then each further fault of the same sort.
        for error in &registry.all_projects_errors {
            let mut said = |at: crate::source::FilePosition, message: &str| {
                row.errors.push(format!(
                    "line {}, column {}: {}: {message}",
                    at.line, at.column, error.code
                ));
            };
            said(error.at, &error.message);
            error.write_further(&mut said);
        }
        return Some(row);
    }
    let path = crate::commands::edit::all_projects_place(registry)
        .ok()?
        .to_text();
    Some(FileRow {
        source: String::from(source),
        format: String::from(format_word(&path, crate::source::FileLayer::AllProjects)),
        path,
        fingerprint: String::new(),
        entries: 0,
        state: FileState::Absent,
        errors: Vec::new(),
    })
}

/// `setting.file.list`: the files the registry read, each with its source, its path and the
/// hash of its content as read. Whether a file changed on the disk since is read by
/// `setting.file.check {path}`, in a job: a read of the disk never runs at S2.
pub(crate) fn file_list(service: &SettingsService) -> FileList {
    let registry = service.registry();
    let mut files = Vec::new();
    files.extend(all_projects_row(registry));
    files.extend(file_row(Source::Project.as_str(), &registry.project));
    for platform in &registry.platforms {
        files.extend(file_row(Source::Platform.as_str(), &platform.snapshot));
    }
    for (_, snapshot) in &registry.profile_files {
        files.extend(file_row("profiles", snapshot));
    }
    // The file of the user: its values are in the registry, its origin kept beside them.
    if let Some(origin) = &registry.user_origin {
        let entries = registry.user.iter().filter(|entry| entry.is_some()).count();
        files.push(origin_row(Source::User.as_str(), origin, entries));
    }
    for context in &registry.users {
        files.extend(file_row(Source::User.as_str(), &context.own));
    }
    FileList { files }
}

/// `setting.get_fingerprint`: the fingerprint of the `simulation` settings of a world and
/// their names (DEC-136).
pub(crate) fn fingerprint(
    service: &SettingsService,
    args: &FingerprintArgs,
) -> Result<FingerprintResult, CommandError> {
    let registry = service.registry();
    let track = args
        .track
        .and_then(|track| u16::try_from(track).ok())
        .map_or(TrackId::MAIN, TrackId::from_raw);
    let fingerprint = registry.simulation_fingerprint(track).ok_or_else(|| {
        refusal_error(
            registry,
            &Address::Track(TrackName::Id(track)).to_string(),
            &Refusal::UnknownTrack,
        )
    })?;
    let mut names: Vec<String> = (0..registry.len())
        .filter_map(crate::registry::key_at)
        .filter(|key| registry.info(*key).is_some_and(|info| info.decl.simulation))
        .map(|key| String::from(registry.name(key)))
        .collect();
    names.sort();
    Ok(FingerprintResult {
        fingerprint: fingerprint.to_string(),
        names,
    })
}

/// `setting.user.list`: the user profiles alive, their file and whether it waits to be written.
pub(crate) fn user_list(service: &SettingsService) -> UserList {
    let registry = service.registry();
    let mut profiles: Vec<UserRow> = registry
        .users
        .iter()
        .filter_map(|context| {
            let ContextName::User(id) = context.name else {
                return None;
            };
            Some(UserRow {
                profile: String::from(id.0.as_str()),
                file: context
                    .own
                    .origin
                    .as_ref()
                    .map_or_else(String::new, |origin| String::from(&*origin.path)),
                to_write: service
                    .user_saves()
                    .iter()
                    .any(|save| save.profile == Some(id)),
            })
        })
        .collect();
    profiles.sort_by(|a, b| a.profile.cmp(&b.profile));
    UserList { profiles }
}

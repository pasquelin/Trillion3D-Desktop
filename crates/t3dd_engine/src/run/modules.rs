//! The host of the modules at the start of a host given modules (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md` §3.7
//! steps 3 and 4, amendment 28 points 2 (b) and 7, amendment 29 point 2, amendment 63): born
//! before the sets of the engine are inscribed, so that the keys of the families of its modules
//! are declared once with them; its own sets and keys inscribed just after them, before the command
//! line is read. A host without a track that declares its modules only lets their host go once
//! their sets are inscribed, only their `stop_wait` pairs kept for the check after the freeze; a
//! host with a conductor, once the registry is frozen, checks the unit of each `stop_wait` and
//! makes its host born a second time when a value it reads at its birth is resolved otherwise.

use std::num::NonZeroUsize;

use t3dd_base::{EngineError, HostProfile, ModuleName, MonotonicClock, NanoDuration};
use t3dd_module::{ModuleHost, ModuleHostValues, ModuleStateSettings};
use t3dd_reflect::{NumericRange, Unit, desc_of};
use t3dd_settings::{DeclaredKey, Lookup, SettingSetDecl, SettingsBuilder, SettingsRegistry};
use t3dd_tasks::TaskSettings;

use crate::boot::ModuleList;
use crate::boot::error;
use crate::settings::foundation::{EngineSettings, ModuleSettings};
use crate::settings::{inscribe, resolved};

/// The module the sets of the host of the modules are inscribed for: the domain of its set.
const HOST_OF_THE_MODULES: ModuleName = ModuleName(ModuleStateSettings::DECL.domain);

/// The values of the settings the host of the modules reads at its birth, as the registry
/// resolves them, or as their declarations give them before the freeze.
#[derive(Clone, Copy, PartialEq, Debug)]
struct BirthReads {
    history_records: u32,
    switch_requests_per_module: u32,
    switch_outcomes_kept: u32,
    blocked_reasons_kept: u32,
    background_per_module: u32,
}

/// The values of the host of the modules, from the sets that give them.
fn host_values(
    module: &ModuleSettings,
    engine: &EngineSettings,
    state: &ModuleStateSettings,
    max_dedicated_threads: u32,
) -> Result<(ModuleHostValues, BirthReads), EngineError> {
    let count = |name: &str, value: u32| {
        usize::try_from(value)
            .ok()
            .and_then(NonZeroUsize::new)
            .ok_or_else(|| error::part("the host of the modules", &format!("{name} is zero")))
    };
    let values = ModuleHostValues {
        history_records: count(ModuleSettings::HISTORY_RECORDS_NAME, module.history_records)?,
        install_budget_fraction: module.install_budget_fraction,
        prepare_warn: NanoDuration::from_millis(u64::from(engine.module_prepare_warn_ms)),
        max_dedicated_threads: usize::try_from(max_dedicated_threads).unwrap_or(usize::MAX),
        switch_requests_per_module: state.switch_requests_per_module,
        switch_outcomes_kept: count(
            ModuleStateSettings::SWITCH_OUTCOMES_KEPT_NAME,
            state.switch_outcomes_kept,
        )?,
        blocked_reasons_kept: usize::try_from(state.blocked_reasons_kept).unwrap_or(usize::MAX),
        background_per_module: count(
            ModuleSettings::BACKGROUND_PER_MODULE_NAME,
            module.background_per_module,
        )?,
    };
    let reads = BirthReads {
        history_records: module.history_records,
        switch_requests_per_module: state.switch_requests_per_module,
        switch_outcomes_kept: state.switch_outcomes_kept,
        blocked_reasons_kept: state.blocked_reasons_kept,
        background_per_module: module.background_per_module,
    };
    Ok((values, reads))
}

/// The host of the modules born before the freeze, with what its birth read.
pub(crate) struct DeclaredModules {
    host: ModuleHost,
    reads: BirthReads,
}

impl DeclaredModules {
    /// The keys of the families of systems of the modules, each with its default: what
    /// `inscribe_every_set` declares `frame_families` with.
    pub(crate) fn family_budget_keys(&self) -> Vec<DeclaredKey> {
        self.host.family_budget_keys()
    }

    /// The setting each module names as the time its threads may take to end (`stop_wait`), with
    /// its module: what `check_stop_waits` reads after the freeze, without the host.
    pub(crate) fn stop_waits(&self) -> impl Iterator<Item = (ModuleName, &'static str)> + '_ {
        self.host
            .declarations()
            .filter_map(|(module, declared)| Some((module, declared.stop_wait_setting()?)))
    }

    /// The host of the modules born before the freeze.
    pub(crate) fn host(&self) -> &ModuleHost {
        &self.host
    }

    /// The modules present, the sets of settings and the lists of codes they declare, in the order
    /// of the start: what a host that only declares them keeps for its program, which reads and
    /// follows those values and answers with those codes (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 110).
    pub(crate) fn settings_held(&self) -> crate::host::DeclaredSettings {
        let mut held = crate::host::DeclaredSettings::default();
        for (module, declared) in self.host.declarations() {
            held.modules.push(module);
            held.sets.extend_from_slice(declared.setting_sets());
            held.codes.push((module, declared.code_lists().to_vec()));
        }
        held
    }

    /// The channels of the journal the modules declared, each with its module and its default
    /// level.
    pub(crate) fn journal_channels(&self) -> Vec<t3dd_journal::ChannelDeclaration> {
        let mut channels = Vec::new();
        for (module, declared) in self.host.declarations() {
            declared.journal_channels_of(module, &mut channels);
        }
        channels
    }
}

/// The lowest value `module.switch_requests_per_module` admits, read from the bounds of its
/// field: the birth before the freeze takes it, so that it never refuses a reserve the resolved
/// value would admit. The declared default when the field carries no bound.
fn fewest_switch_requests() -> u32 {
    let declared = ModuleStateSettings::default().switch_requests_per_module;
    ModuleStateSettings::SWITCH_REQUESTS_PER_MODULE
        .decl()
        .and_then(|setting| setting.path.first())
        .and_then(|&field| {
            desc_of::<ModuleStateSettings>()
                .fields
                .get(usize::try_from(field).ok()?)
        })
        .and_then(|field| match field.range {
            Some(NumericRange::Unsigned { min, .. }) => u32::try_from(min).ok(),
            _ => None,
        })
        .unwrap_or(declared)
}

/// The first half of couture A, before the sets of the engine are inscribed: the host of the
/// modules born on the declared defaults of the settings it reads at its birth —
/// `module.switch_requests_per_module` at the lowest of its range —. `declare` is pure and brief.
///
/// # Errors
///
/// The birth of the host refused: a requirement unknown or in a loop, a `declare` that failed,
/// a name declared twice, the reserve too large.
pub(crate) fn born_before_freeze(
    modules: ModuleList,
    clock: MonotonicClock,
) -> Result<DeclaredModules, EngineError> {
    let state = ModuleStateSettings {
        switch_requests_per_module: fewest_switch_requests(),
        ..ModuleStateSettings::default()
    };
    let (values, reads) = host_values(
        &ModuleSettings::default(),
        &EngineSettings::default(),
        &state,
        TaskSettings::default().max_dedicated_threads,
    )?;
    let host = ModuleHost::declare(modules.present, modules.directory, values, clock)?;
    Ok(DeclaredModules { host, reads })
}

/// The second half of couture A, just after the sets of the engine are inscribed and before the
/// command line is read, so that a `--set` of a key of a module is known: `ModuleStateSettings`
/// and its keys (`module.*.initial_state`, one per module present, its default from its manifest
/// for `profile`), the sets of keys each module declares, then the sets of each module, in the
/// order of the start.
///
/// # Errors
///
/// A set of a module refused by the registry.
pub(crate) fn inscribe_modules(
    builder: &mut SettingsBuilder,
    declared: &DeclaredModules,
    profile: HostProfile,
) -> Result<(), EngineError> {
    let host = &declared.host;
    if let Some(keys) = keyed_by(ModuleStateSettings::DECL) {
        builder.declare_keys(keys, &host.initial_state_keys(profile));
    }
    for (_, declarations) in host.declarations() {
        for keyed in declarations.keyed_sets() {
            builder.declare_keys(keyed.name, &keyed.keys);
        }
    }
    inscribe(builder, HOST_OF_THE_MODULES, ModuleStateSettings::DECL)?;
    for (module, declarations) in host.declarations() {
        for set in declarations.setting_sets() {
            inscribe(builder, module, set)?;
        }
    }
    Ok(())
}

/// The name of the set of keys the settings per key of `set` read; none for a set without one.
fn keyed_by(set: &'static SettingSetDecl) -> Option<&'static str> {
    set.settings.iter().find_map(|setting| setting.keys)
}

/// After the freeze of the registry of settings: the unit of the setting each module names as
/// the time its threads may take to end (`stop_wait`) checked, in milliseconds; then the host
/// born a second time on the resolved values when a value it read at its birth is resolved
/// otherwise — `declare` is pure and brief, and nothing was prepared —, else kept and given the
/// resolved values.
///
/// # Errors
///
/// `module.stop_wait_unknown`: a `stop_wait` that names a setting not in milliseconds; the second
/// birth refused.
pub(crate) fn born_on_resolved(
    declared: DeclaredModules,
    modules: ModuleList,
    registry: &SettingsRegistry,
    clock: MonotonicClock,
) -> Result<ModuleHost, EngineError> {
    check_stop_waits(declared.stop_waits(), registry)?;
    let (values, reads) = host_values(
        &resolved::<ModuleSettings>(registry, ModuleSettings::DECL),
        &resolved::<EngineSettings>(registry, EngineSettings::DECL),
        &resolved::<ModuleStateSettings>(registry, ModuleStateSettings::DECL),
        resolved::<TaskSettings>(registry, TaskSettings::DECL).max_dedicated_threads,
    )?;
    if reads == declared.reads {
        let mut host = declared.host;
        host.values_changed(values);
        return Ok(host);
    }
    drop(declared);
    ModuleHost::declare(modules.present, modules.directory, values, clock)
}

/// After the freeze of the registry of settings, for every host given modules — run or only
/// declared —: the unit of the setting each module names as the time its threads may take to end
/// (`stop_wait`), each in `waits` with its module, checked in milliseconds.
///
/// # Errors
///
/// `module.stop_wait_unknown`: a `stop_wait` that names a setting not in milliseconds.
pub(crate) fn check_stop_waits(
    waits: impl IntoIterator<Item = (ModuleName, &'static str)>,
    registry: &SettingsRegistry,
) -> Result<(), EngineError> {
    for (module, setting) in waits {
        check_stop_wait_unit(registry, module, setting)?;
    }
    Ok(())
}

/// Refuses a `stop_wait` of `module` whose setting is not in milliseconds: the unit lives in the
/// reflection of its set, which the registry holds. The host refused already a setting none of
/// the sets of the module declares.
fn check_stop_wait_unit(
    registry: &SettingsRegistry,
    module: ModuleName,
    setting: &str,
) -> Result<(), EngineError> {
    let unit = match registry.decl_index().lookup(setting) {
        Lookup::Found { key, .. } => registry.field_desc(key).and_then(|leaf| leaf.unit),
        Lookup::ModuleAbsent(_) | Lookup::Unknown => None,
    };
    if unit == Some(Unit::Millisecond) {
        return Ok(());
    }
    Err(EngineError::new(
        t3dd_module::codes::STOP_WAIT_UNKNOWN,
        t3dd_base::message!(
            "the module {module} names {setting} as the time its threads may take to end, a setting that is not in milliseconds",
            module = module.0,
            setting = setting;
            hint = "name one of the module's own settings, in milliseconds"
        ),
    ))
}

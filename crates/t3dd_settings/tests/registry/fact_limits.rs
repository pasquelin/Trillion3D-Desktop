//! A bound that is a fact of the machine is a limit of the device
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md`,
//! point 13): what it does to a write, to a value read, to a fact that moves. The hour is given
//! to the registry, never waited for.

use t3dd_base::{HostProfile, ModuleName, Nanos};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    Address, Cause, CommandLineSetting, ConditionTest, DeviceLimit, EntryValue, FactLimitFault,
    FactSet, FactValue, FileCondition, FileLayer, FileLimit, LimitOrigin, Note, PROJECT_FILE,
    ParsedSettingsFile, Refusal, RegistrySettings, SettingSetValue, SettingValue, Settings,
    SettingsBatch, SettingsBuilder, SettingsEntry, SettingsError, SettingsRegistry, Source,
    VersionOut, codes, fact_names,
};

use crate::resolution::profile;
use crate::{
    builder, dry_runs, entry, file, file_origin, freeze, frozen, key, position, run, set, value,
    write,
};
use t3dd_base::test_support::{allocations_of, name_key};
use t3dd_settings::test_support::memory_facts;

/// Settings a fact of the machine limits, as the memory of the engine is.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "pool.settings", version = 1, default)]
#[settings(domain = "pool", group = "shadow_budget")]
struct PoolSettings {
    /// A budget under the memory allowed.
    #[reflect(range(64..=1_000_000), unit = "bytes")]
    #[setting(default = 100, machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = author,
              fact_limit(max = "memory.allowed_bytes"))]
    budget_bytes: u64,
    /// A count under a share of a processor, and over the units allowed.
    #[reflect(range(1..=64), unit = "count(units)")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author,
              fact_limit(min = "cpu.allowed_units", max = "cpu.quota"))]
    units: u32,
    /// A budget that may be empty, a real of simple precision.
    #[reflect(range(0.0..=64.0), unit = "ratio")]
    #[setting(default = 0.5, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author, fact_limit(max = "cpu.quota"))]
    share: f32,
}

const BUDGET: &str = PoolSettings::BUDGET_BYTES_NAME;

/// A builder of every test set and of [`PoolSettings`].
fn pool_builder() -> SettingsBuilder {
    let mut second = builder(HostProfile::Development);
    if let Err(error) = second.add_set(ModuleName("pool"), PoolSettings::DECL) {
        panic!("the set is declared: {error}");
    }
    second
}

/// The registry of [`pool_builder`] on a machine of `bytes` of memory allowed.
fn pool_of(bytes: u64) -> SettingsRegistry {
    let mut second = pool_builder();
    second.add_facts(memory_facts(bytes));
    freeze(second)
}

/// A file of the project that gives `bytes` to the budget.
fn project_of(second: &SettingsBuilder, bytes: u64) -> ParsedSettingsFile {
    file(
        second.decl_index(),
        FileLayer::Project,
        PROJECT_FILE,
        &[(BUDGET, SettingValue::Unsigned(bytes))],
    )
}

/// The notes of `notes` that say a value brought within a limit, by their text.
fn clamps(notes: &[Note]) -> Vec<&str> {
    notes
        .iter()
        .filter(|note| note.code == codes::warnings::CLAMPED)
        .map(|note| &*note.message)
        .collect()
}

/// The origin of the memory allowed, `bytes` read.
fn memory_origin(bytes: u64) -> LimitOrigin {
    LimitOrigin::Fact {
        name: fact_names::MEMORY_ALLOWED_BYTES,
        value: SettingValue::Unsigned(bytes),
    }
}

/// Applies `facts` at `now`, what the batch said given back.
fn facts_at(registry: &mut SettingsRegistry, facts: FactSet, now: u64) -> VersionOut {
    run(registry, vec![SettingsEntry::Facts(facts)], now).2
}

/// Fault caught: a bound of the machine the write passes over, or a refusal that names the
/// declared bound in place of the fact.
#[test]
fn a_write_past_a_fact_limit_is_refused_with_the_fact() {
    let mut registry = pool_of(1_000);
    let refused = write(&mut registry, BUDGET, SettingValue::Unsigned(1_001));
    assert_eq!(
        refused,
        Err(Refusal::BeyondDeviceLimit {
            min: Some(SettingValue::Unsigned(64)),
            max: Some(SettingValue::Unsigned(1_000)),
            origin: memory_origin(1_000),
            value: SettingValue::Unsigned(1_001),
        })
    );
    assert_eq!(
        refused.err().and_then(|refusal| refusal.code()),
        Some(codes::BEYOND_DEVICE_LIMIT)
    );
    assert_eq!(value(&registry, BUDGET), SettingValue::Unsigned(100));
    // The bound itself is admitted.
    assert!(write(&mut registry, BUDGET, SettingValue::Unsigned(1_000)).is_ok());
}

/// Fault caught: a dry run that admits what the write refuses.
#[test]
fn a_dry_run_past_a_fact_limit_gives_the_same_verdict() {
    let mut registry = pool_of(1_000);
    let past = SettingValue::Unsigned(1_001);
    let tried = dry_runs(&mut registry, Source::Session, BUDGET, past.clone());
    let written = write(&mut registry, BUDGET, past);
    assert!(written.is_err());
    for verdict in tried {
        assert_eq!(verdict, written);
    }
}

/// Fault caught: a start that takes an argument past what the machine allows.
#[test]
fn a_command_line_value_past_a_fact_limit_stops_the_freeze() {
    let started = |bytes: u64| {
        let mut second = pool_builder();
        second.add_facts(memory_facts(1_000));
        second.add_command_line(&[CommandLineSetting {
            target: Box::from(BUDGET),
            value: EntryValue::Value(SettingValue::Unsigned(bytes)),
            argument: 3,
        }]);
        second.freeze()
    };
    let Err(error) = started(1_001) else {
        panic!("the start refuses the argument");
    };
    assert_eq!(error.code(), Some(codes::BEYOND_DEVICE_LIMIT));
    let said = error.to_string();
    assert!(
        said.contains(
            "1001 is past what this machine allows: memory.allowed_bytes is 1000 here; it \
             admits 64 to 1000 (setting.fact.list)"
        ),
        "{said}"
    );
    assert!(matches!(
        error,
        SettingsError::CommandLine { argument: 3, .. }
    ));
    assert!(started(1_000).is_ok());
}

/// Fault caught: a value of a file refused, or dropped, for what one machine allows.
#[test]
fn a_file_value_past_a_fact_limit_is_kept_and_brought_within() {
    let mut second = pool_builder();
    second.add_facts(memory_facts(1_000));
    let project = project_of(&second, 5_000);
    second.add_source_file(project);
    let (registry, report) = frozen(second);
    assert_eq!(value(&registry, BUDGET), SettingValue::Unsigned(1_000));
    assert!(report.file_errors.is_empty(), "{:?}", report.file_errors);
    assert_eq!(
        clamps(&report.notes),
        [
            "pool.budget_bytes: 5000 is brought to 1000 (fact memory.allowed_bytes); its source \
          keeps it"
        ]
    );
    let Some(provenance) = registry.provenance(key(&registry, BUDGET), Address::Common) else {
        panic!("a provenance");
    };
    let row = &provenance.rows[0];
    assert!(row.clamped);
    assert_eq!(row.candidates[0].value, SettingValue::Unsigned(5_000));
    assert_eq!(
        row.limit,
        Some(DeviceLimit {
            min: None,
            max: Some((SettingValue::Unsigned(1_000), memory_origin(1_000))),
        })
    );
}

/// Fault caught: the policy of the profiles read for a platform alone.
#[test]
fn a_profile_value_past_a_fact_limit_follows_the_policy() {
    for (refuse, expected) in [(false, 1_000), (true, 100)] {
        let mut second = pool_builder();
        second.add_facts(memory_facts(1_000));
        let mut engine =
            ParsedSettingsFile::new(file_origin(FileLayer::EngineProfiles, "engine/pool.toml"));
        engine.profiles = vec![profile(
            second.decl_index(),
            "render.shadow_budget",
            "high",
            None,
            &[(BUDGET, SettingValue::Unsigned(5_000))],
        )];
        let mut project = ParsedSettingsFile::new(file_origin(FileLayer::Project, PROJECT_FILE));
        if refuse {
            project.values.push(entry(
                second.decl_index(),
                RegistrySettings::PROFILE_LIMIT_POLICY_NAME,
                SettingValue::Choice(1),
                0,
            ));
        }
        second.add_source_file(engine);
        second.add_source_file(project);
        assert_eq!(
            value(&freeze(second), BUDGET),
            SettingValue::Unsigned(expected),
            "refuse: {refuse}"
        );
    }
}

/// Fault caught: a fall that waits, a passage not said, or said at each batch while it lasts.
#[test]
fn a_fact_that_falls_brings_the_value_down_at_once_and_says_it() {
    let mut registry = pool_of(1_000);
    assert!(write(&mut registry, BUDGET, SettingValue::Unsigned(900)).is_ok());
    let out = facts_at(&mut registry, memory_facts(800), 0);
    assert_eq!(value(&registry, BUDGET), SettingValue::Unsigned(800));
    let changed: Vec<_> = out
        .events
        .iter()
        .filter(|event| event.key == key(&registry, BUDGET))
        .map(|event| event.cause)
        .collect();
    assert_eq!(changed, [Cause::Fact]);
    assert_eq!(
        clamps(&out.notes),
        [
            "pool.budget_bytes: 900 is brought to 800 (fact memory.allowed_bytes); its source keeps \
          it"
        ]
    );
    // It falls again, the value brought within already: nothing more to say.
    let out = facts_at(&mut registry, memory_facts(700), 0);
    assert_eq!(value(&registry, BUDGET), SettingValue::Unsigned(700));
    assert!(clamps(&out.notes).is_empty(), "{:?}", out.notes);
}

/// Fault caught: the value written lost at the fall, or given back before the wait.
#[test]
fn a_fact_that_rises_gives_the_value_back_after_the_settle_time() {
    let mut registry = pool_of(1_000);
    assert!(write(&mut registry, BUDGET, SettingValue::Unsigned(900)).is_ok());
    facts_at(&mut registry, memory_facts(800), 0);
    facts_at(&mut registry, memory_facts(2_000), 1_000);
    assert_eq!(value(&registry, BUDGET), SettingValue::Unsigned(800));
    let Some(due) = registry.next_fact_due() else {
        panic!("the rise waits");
    };
    run(&mut registry, vec![], due.0 - 1);
    assert_eq!(value(&registry, BUDGET), SettingValue::Unsigned(800));
    run(&mut registry, vec![], due.0);
    assert_eq!(value(&registry, BUDGET), SettingValue::Unsigned(900));
    assert!(write(&mut registry, BUDGET, SettingValue::Unsigned(2_000)).is_ok());
}

/// Fault caught: a fact not read taken for zero, or for a bound never to come.
#[test]
fn an_absent_fact_bounds_nothing_until_it_comes() {
    let mut registry = freeze(pool_builder());
    assert!(write(&mut registry, BUDGET, SettingValue::Unsigned(1_000_000)).is_ok());
    // A fact that is no number bounds nothing either.
    let text = FactSet::new().with(
        fact_names::MEMORY_ALLOWED_BYTES,
        FactValue::Text(Box::from("much")),
    );
    facts_at(&mut registry, text, 0);
    assert_eq!(value(&registry, BUDGET), SettingValue::Unsigned(1_000_000));
    facts_at(&mut registry, memory_facts(1_000), 0);
    assert_eq!(value(&registry, BUDGET), SettingValue::Unsigned(1_000));
    assert!(write(&mut registry, BUDGET, SettingValue::Unsigned(1_001)).is_err());
}

/// A platform `handheld` that limits the budget to `min` at least, when `condition` holds.
fn handheld(
    second: &mut SettingsBuilder,
    (min, max): (Option<u64>, Option<u64>),
    condition: Option<FileCondition>,
) {
    let mut project = project_of(second, 500);
    project.platform_order = Some(vec![name_key("handheld")]);
    let mut platform = ParsedSettingsFile::new(file_origin(
        FileLayer::Platform(name_key("handheld")),
        "settings/platforms/handheld.toml",
    ));
    platform.limits = vec![FileLimit {
        key: key(second.decl_index(), BUDGET),
        min: min.map(SettingValue::Unsigned),
        max: max.map(SettingValue::Unsigned),
        at: position(6),
    }];
    platform.conditions = condition.into_iter().collect();
    second.add_source_file(project);
    second.add_source_file(platform);
}

/// Fault caught: one origin kept for the two sides, the last merged naming both refusals.
#[test]
fn a_fact_limit_and_a_platform_limit_keep_each_their_origin() {
    let mut second = pool_builder();
    second.add_facts(memory_facts(1_000));
    handheld(&mut second, (Some(200), Some(5_000)), None);
    let mut registry = freeze(second);
    let mut origin_of =
        |bytes: u64| match write(&mut registry, BUDGET, SettingValue::Unsigned(bytes)) {
            Err(Refusal::BeyondDeviceLimit {
                min, max, origin, ..
            }) => {
                assert_eq!(
                    (min, max),
                    (
                        Some(SettingValue::Unsigned(200)),
                        Some(SettingValue::Unsigned(1_000))
                    )
                );
                origin
            }
            other => panic!("refused past the limit: {other:?}"),
        };
    assert_eq!(
        origin_of(199),
        LimitOrigin::Platform {
            platform: 0,
            at: position(6)
        }
    );
    assert_eq!(origin_of(1_001), memory_origin(1_000));
}

/// Fault caught: a file that asks for more than the machine has, obeyed past the memory allowed, or
/// that leaves no value a write may take.
#[test]
fn a_platform_limit_past_a_fact_limit_gives_way_to_it() {
    let mut second = pool_builder();
    second.add_facts(memory_facts(300));
    handheld(&mut second, (Some(1_000), None), None);
    let (mut registry, _) = frozen(second);
    let held = SettingValue::Unsigned(300);
    assert_eq!(value(&registry, BUDGET), held);
    assert!(write(&mut registry, BUDGET, held).is_ok());
    for past in [299, 301] {
        let refused = write(&mut registry, BUDGET, SettingValue::Unsigned(past));
        assert!(
            matches!(&refused, Err(Refusal::BeyondDeviceLimit { origin, .. }) if *origin == memory_origin(300)),
            "{refused:?}"
        );
    }
}

/// Fault caught: a fact under the declared range that leaves no value, or one over it that
/// widens it; a real fact rounded past itself.
#[test]
fn a_fact_below_the_declared_range_never_empties_it() {
    let mut registry = pool_of(10);
    assert_eq!(value(&registry, BUDGET), SettingValue::Unsigned(64));
    assert!(write(&mut registry, BUDGET, SettingValue::Unsigned(64)).is_ok());
    assert!(write(&mut registry, BUDGET, SettingValue::Unsigned(65)).is_err());
    let mut wide = pool_of(u64::MAX);
    assert!(matches!(
        write(&mut wide, BUDGET, SettingValue::Unsigned(1_000_001)),
        Err(Refusal::OutOfRange { .. })
    ));
    // A real is rounded inward: a quota of 3.7 processors admits 3 units, and a share of simple
    // precision at most itself.
    let mut second = pool_builder();
    second.add_facts(FactSet::new().with(fact_names::CPU_QUOTA, FactValue::Float(3.7)));
    let mut registry = freeze(second);
    assert!(write(&mut registry, "pool.units", SettingValue::Unsigned(3)).is_ok());
    assert!(write(&mut registry, "pool.units", SettingValue::Unsigned(4)).is_err());
    let Some(provenance) = registry.provenance(key(&registry, "pool.share"), Address::Common)
    else {
        panic!("a provenance");
    };
    let Some(DeviceLimit {
        max: Some((SettingValue::Float(most), _)),
        ..
    }) = provenance.rows[0].limit
    else {
        panic!("the share has its limit: {provenance:?}");
    };
    assert!(most <= 3.7 && most > 3.699, "{most}");
    // The least side: 3 units allowed, at least 3.
    let mut second = pool_builder();
    second.add_facts(FactSet::new().with(fact_names::CPU_ALLOWED_UNITS, FactValue::Unsigned(3)));
    assert_eq!(
        value(&freeze(second), "pool.units"),
        SettingValue::Unsigned(3)
    );
}

/// A limit by a fact no machine gives.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "stray.settings", version = 1, default)]
#[settings(domain = "stray", group = none)]
struct StraySettings {
    /// A budget.
    #[reflect(range(1..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test", sources = "project",
              writer = author, fact_limit(max = "memory.made_up"))]
    budget: u32,
}

/// A limit on what is not a number.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "flag.settings", version = 1, default)]
#[settings(domain = "flag", group = none)]
struct FlagSettings {
    /// A switch.
    #[setting(default = true, machine = none, origin = "reasoning: a test", sources = "project",
              writer = author, fact_limit(min = "memory.allowed_bytes"))]
    on: bool,
}

/// Fault caught: a limit that bounds nothing on any machine, taken without a word.
#[test]
fn a_fact_limit_on_an_unknown_fact_or_a_non_number_is_refused_at_freeze() {
    for (module, decl, setting, fact, fault) in [
        (
            "stray",
            StraySettings::DECL,
            "stray.budget",
            "memory.made_up",
            FactLimitFault::UnknownFact,
        ),
        (
            "flag",
            FlagSettings::DECL,
            "flag.on",
            fact_names::MEMORY_ALLOWED_BYTES,
            FactLimitFault::NotANumber,
        ),
    ] {
        let mut second = builder(HostProfile::Development);
        assert_eq!(second.add_set(ModuleName(module), decl), Ok(()));
        assert_eq!(
            second.freeze().err(),
            Some(SettingsError::BadFactLimit {
                setting,
                fact,
                fault
            })
        );
    }
}

/// Fault caught: a limit table made again on the heap at each fact.
#[test]
fn a_fact_change_that_moves_a_limit_allocates_nothing() {
    let mut registry = pool_of(1_000_000);
    let mut batch = SettingsBatch::new();
    let mut out = VersionOut::new();
    let mut counted = 0;
    // The first rounds give the buffers their size.
    for round in 1..=6_u64 {
        batch.now = Nanos(round);
        batch.push(
            round,
            SettingsEntry::Facts(memory_facts(1_000_000 - round * 1_000)),
        );
        counted = allocations_of!(|| {
            registry.apply_batch(&mut batch, &mut out);
        });
        out.free_released();
    }
    assert_eq!(counted, 0, "a limit that moves allocates");
    let most = SettingValue::Unsigned(994_000);
    assert!(write(&mut registry, BUDGET, most).is_ok());
    assert!(write(&mut registry, BUDGET, SettingValue::Unsigned(994_001)).is_err());
}

/// Fault caught: the note kept for the facts, or for the freeze.
#[test]
fn a_platform_limit_that_starts_to_apply_says_the_clamp() {
    let mut second = pool_builder();
    let pressure = |level: &str| {
        FactSet::new().with(
            fact_names::MEMORY_PRESSURE,
            FactValue::Text(Box::from(level)),
        )
    };
    second.add_facts(pressure("normal"));
    handheld(
        &mut second,
        (None, Some(300)),
        Some(FileCondition {
            fact: Box::from(fact_names::MEMORY_PRESSURE),
            test: ConditionTest::Equals(FactValue::Text(Box::from("critical"))),
            at: position(0),
        }),
    );
    let (mut registry, report) = frozen(second);
    assert!(clamps(&report.notes).is_empty());
    let out = facts_at(&mut registry, pressure("critical"), 0);
    assert_eq!(value(&registry, BUDGET), SettingValue::Unsigned(300));
    assert_eq!(
        clamps(&out.notes),
        [
            "pool.budget_bytes: 500 is brought to 300 (platform handheld, line 7); its source keeps \
          it"
        ]
    );
    // While it lasts, a batch says nothing of it.
    let (_, _, out) = run(
        &mut registry,
        vec![set("pool.units", SettingValue::Unsigned(5))],
        0,
    );
    assert!(clamps(&out.notes).is_empty(), "{:?}", out.notes);
}

/// Fault caught: a declaration whose limit the set does not give, or gives for another field.
#[test]
fn fact_limit_is_declared_by_the_derivation() {
    let limits = PoolSettings::DECL_FACT_LIMITS;
    let held: Vec<_> = limits
        .iter()
        .map(|limit| (limit.field, limit.min, limit.max))
        .collect();
    assert_eq!(
        held,
        [
            (
                PoolSettings::BUDGET_BYTES.field,
                None,
                Some(fact_names::MEMORY_ALLOWED_BYTES)
            ),
            (
                PoolSettings::UNITS.field,
                Some(fact_names::CPU_ALLOWED_UNITS),
                Some(fact_names::CPU_QUOTA)
            ),
            (PoolSettings::SHARE.field, None, Some(fact_names::CPU_QUOTA)),
        ]
    );
    assert_eq!(PoolSettings::default().fact_limits(), limits);
    let registry = pool_of(1_000);
    let index = registry.decl_index();
    assert_eq!(index.fact_limit(key(index, BUDGET)), limits.first());
    assert_eq!(index.fact_limit(key(index, "shadow.cascades")), None);
}

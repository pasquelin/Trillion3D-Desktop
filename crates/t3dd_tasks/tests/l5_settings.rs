//! The settings `task.*` (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/010-ordonnanceur-surface-de-commande.md §9, lot L5): every set enters a
//! registry and freezes, its defaults are those the scheduler runs with, its derived defaults
//! follow the facts, its combinations are checked, and what the facade passes the scheduler is
//! an author's value or the scheduler's rule.

/// The bound of time of the tests of lot L5, alone: this program needs nothing else of
/// `l5_common`.
#[path = "l5_common/bound.rs"]
mod bound;
/// The ratio of one level.
#[path = "../../t3dd_topology/src/fixture/values/levels.rs"]
mod topology_levels;
/// The probe and the measure of the ratio of the levels.
#[path = "../../t3dd_topology/src/fixture/values/probe.rs"]
mod topology_probe;
/// The values of the tests of the topology, which the crate under the scheduler writes once,
/// in one folder, and this program keeps equal to the declarations: the rule of the workers.
#[path = "../../t3dd_topology/src/fixture/values/workers.rs"]
mod topology_workers;

use t3dd_base::{HostKind, HostProfile, NanoDuration};
use t3dd_reflect::{NumericRange, Reflected};
use t3dd_settings::PROJECT_FILE;
use t3dd_settings::test_support::{
    effective_value as value, file_origin, file_with_values, named_write,
};
use t3dd_settings::{
    CombinationError, EntryValue, FactSet, FactValue, FileLayer, Lookup, ParsedSettingsFile,
    SettingSetDecl, SettingSetValue, SettingType, SettingValue, SettingsBuilder, SettingsRegistry,
};
use t3dd_tasks::{
    Count, ProbeValue, SchedulerConfig, ServiceClass, ServiceHelps, TaskPerfHintSettings,
    TaskRuleSettings, TaskSettingSets, TaskSettings, TaskThrottleSettings, TaskTopologySettings,
    ThrottleConfig, declare_sets, probe_age_rule_ms, service_class_rule,
};
use t3dd_topology::{
    CpuTopology, LevelDescription, SystemKind, TopologyDescription, WorkerRules, plan_workers,
};

/// A registry of `profile` with every set `task.*` and `facts`.
fn registry(profile: HostProfile, facts: FactSet) -> SettingsRegistry {
    registry_with(profile, facts, &[])
}

/// A registry of `profile` with every set `task.*`, `facts`, and `values` in the settings file
/// of a platform the project lists: where `task.topology.reread_interval_ms` may be posed.
fn registry_with(
    profile: HostProfile,
    facts: FactSet,
    values: &[(&str, SettingValue)],
) -> SettingsRegistry {
    registry_and_report_with(profile, facts, values).0
}

/// The registry of `registry_with` and the report of its freeze: the lines of the files its
/// checks refused.
fn registry_and_report_with(
    profile: HostProfile,
    facts: FactSet,
    values: &[(&str, SettingValue)],
) -> (SettingsRegistry, t3dd_settings::FreezeReport) {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, profile);
    if let Err(error) = declare_sets(&mut builder) {
        panic!("the sets of the domain `task` are taken: {error}");
    }
    builder.add_facts(facts);
    if !values.is_empty() {
        let platform = t3dd_base::test_support::name_key("test");
        let mut project = ParsedSettingsFile::new(file_origin(FileLayer::Project, PROJECT_FILE));
        project.platform_order = Some(vec![platform]);
        let file = file_with_values(
            builder.decl_index(),
            file_origin(
                FileLayer::Platform(platform),
                "settings/platforms/test.toml",
            ),
            values,
        );
        builder.add_source_file(project);
        builder.add_source_file(file);
    }
    match builder.freeze() {
        Ok(frozen) => frozen,
        Err(error) => panic!("the registry freezes: {error}"),
    }
}

/// Whether `name` is declared in `registry`.
fn declared(registry: &SettingsRegistry, name: &str) -> bool {
    matches!(registry.decl_index().lookup(name), Lookup::Found { .. })
}

/// The facts of a machine of two levels, 8 and 4 cores, among the synthetic ones.
fn reference_facts() -> FactSet {
    t3dd_settings::test_support::synthetic_facts("the machine of measure")
}

#[test]
fn every_task_set_enters_the_registry() {
    let registry = registry(HostProfile::Development, reference_facts());
    for name in [
        TaskSettings::FRAME_WORKERS_NAME,
        TaskSettings::PERF_HINT_NAME,
        TaskPerfHintSettings::QUEUE_SLOTS_NAME,
        t3dd_tasks::TaskServiceSettings::MAX_BLOCKING_NAME,
        t3dd_tasks::TaskSpinRatioSettings::SERVICE_NAME,
        t3dd_tasks::TaskDedicatedStackSettings::LINK_NAME,
        t3dd_tasks::TaskDedicatedClassSettings::PERIPHERAL_CLOCK_NAME,
        t3dd_tasks::GraphTableSettings::LIMIT_NAME,
        t3dd_tasks::TaskPortsSettings::MAX_NAME,
        TaskThrottleSettings::RELEASE_FACTOR_NAME,
        TaskTopologySettings::REREAD_INTERVAL_MS_NAME,
        t3dd_tasks::TaskEditorSettings::CLASS_WHILE_PLAYING_NAME,
        t3dd_tasks::TaskPanicSettings::ON_SYSTEM_NAME,
        t3dd_tasks::TaskTestSettings::SHUFFLE_SEED_NAME,
        TaskSettings::JOB_SLOTS_NAME,
        TaskSettings::MAX_LANES_NAME,
        TaskSettings::MAX_LANE_CAPACITY_NAME,
        TaskSettings::BOXED_TASK_SLOTS_NAME,
    ] {
        assert!(declared(&registry, name), "{name} is declared");
    }
    // The cache of the graphs is no setting (`001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md` point 5).
    assert!(!declared(&registry, "task.graph_cache_entries"));
}

#[test]
fn derived_defaults_follow_the_rule_of_the_workers() {
    let measure = registry(HostProfile::Development, reference_facts());
    let plan = plan_workers(&eight_and_four(), 0, &TaskRuleSettings::default().rules());
    assert_eq!(
        value(&measure, TaskSettings::FRAME_WORKERS_NAME),
        SettingValue::Unsigned(u64::from(plan.frame))
    );
    assert_eq!(
        value(&measure, TaskSettings::SERVICE_WORKERS_NAME),
        SettingValue::Unsigned(u64::from(plan.service))
    );
    assert_eq!(
        value(&measure, TaskSettings::MAX_PARTICIPANTS_NAME),
        SettingValue::Unsigned(12)
    );
    // Two levels: the service sleeps at once there.
    assert_eq!(
        value(&measure, t3dd_tasks::TaskSpinRatioSettings::SERVICE_NAME),
        SettingValue::Float(0.0)
    );
    // Two levels, without their capacity: the service goes below the default class, and does
    // not help the frame — the rules the scheduler applies, written once.
    // The class of the service is the one the scheduler poses: the same rule, per system.
    for (os, system) in [
        ("macos", SystemKind::MacOs),
        ("linux", SystemKind::Linux),
        ("windows", SystemKind::Windows),
    ] {
        let on = registry(
            HostProfile::Development,
            reference_facts().with(t3dd_settings::fact_names::OS, FactValue::Text(os.into())),
        );
        assert_eq!(
            ServiceClass::from_value(&value(&on, TaskSettings::SERVICE_CLASS_NAME))
                .map(ServiceClass::class),
            Ok(service_class_rule(system, 2)),
            "{os}"
        );
    }
    assert_eq!(
        value(&measure, TaskSettings::SERVICE_HELPS_FRAME_NAME),
        ServiceHelps::Never.to_value()
    );
    // Levels without capacity and no measure: no ratio, no factor, no threshold of return.
    let unmeasured = registry(
        HostProfile::Development,
        reference_facts().with(
            t3dd_settings::fact_names::CPU_LEVEL_RATIO,
            FactValue::Absent,
        ),
    );
    assert_eq!(
        value(&unmeasured, TaskThrottleSettings::LEVEL_RATIO_NAME),
        SettingValue::Empty
    );
    assert_eq!(
        value(&unmeasured, TaskThrottleSettings::SLOWDOWN_FACTOR_NAME),
        SettingValue::Empty
    );
    assert_eq!(
        value(&unmeasured, TaskThrottleSettings::RELEASE_FACTOR_NAME),
        SettingValue::Empty
    );
    // Ten intervals of rereading.
    assert_eq!(
        value(&measure, TaskThrottleSettings::MAX_PROBE_AGE_MS_NAME),
        SettingValue::Unsigned(20_000)
    );
}

#[test]
fn a_measured_ratio_gives_the_factor_and_its_return() {
    let facts = reference_facts().with(
        t3dd_settings::fact_names::CPU_LEVEL_RATIO,
        FactValue::Float(1.36),
    );
    let registry = registry(HostProfile::Development, facts);
    assert_eq!(
        value(&registry, TaskThrottleSettings::LEVEL_RATIO_NAME),
        SettingValue::Float(1.36)
    );
    let SettingValue::Float(factor) = value(&registry, TaskThrottleSettings::SLOWDOWN_FACTOR_NAME)
    else {
        panic!("a factor");
    };
    assert!((factor - 1.36 * 1.25).abs() < 1e-9, "{factor}");
    let SettingValue::Float(release) = value(&registry, TaskThrottleSettings::RELEASE_FACTOR_NAME)
    else {
        panic!("a threshold of return");
    };
    assert!(
        release > 1.0 && release < factor,
        "{release} under {factor}"
    );
}

#[test]
fn node_timing_follows_the_host() {
    let development = registry(HostProfile::Development, FactSet::new());
    assert_eq!(
        value(&development, TaskSettings::NODE_TIMING_NAME),
        SettingValue::Bool(true)
    );
    let shipped = registry(HostProfile::ShippedGame, FactSet::new());
    assert_eq!(
        value(&shipped, TaskSettings::NODE_TIMING_NAME),
        SettingValue::Bool(false)
    );
}

/// What the check of `decl` says of `set`: the registry calls it on every value it takes,
/// from a file or from a command.
fn check(decl: &SettingSetDecl, set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    match decl.check {
        Some(check) => check(set),
        None => panic!("{} checks its combinations", decl.type_name),
    }
}

#[test]
fn release_not_below_slowdown_refused() {
    // Both present: a threshold of return at or above the factor is refused, naming both.
    let mut throttle = TaskThrottleSettings {
        slowdown_factor: Some(2.5),
        release_factor: Some(2.5),
        ..TaskThrottleSettings::default()
    };
    let Err(error) = check(TaskThrottleSettings::DECL, &throttle) else {
        panic!("refused");
    };
    assert!(
        error
            .settings
            .contains(&TaskThrottleSettings::SLOWDOWN_FACTOR_NAME)
    );
    assert!(
        error
            .settings
            .contains(&TaskThrottleSettings::RELEASE_FACTOR_NAME)
    );
    throttle.release_factor = Some(1.75);
    assert!(check(TaskThrottleSettings::DECL, &throttle).is_ok());
    // The check applies to two values present only: a blocked probe has neither.
    throttle.slowdown_factor = None;
    throttle.release_factor = Some(3.0);
    assert!(check(TaskThrottleSettings::DECL, &throttle).is_ok());
    // An interrupted loop lasts strictly more than the duration expected.
    throttle.level_interrupt_factor = 1.0;
    assert!(check(TaskThrottleSettings::DECL, &throttle).is_err());
    // The registry derives the threshold of return under the factor it derives.
    let facts = reference_facts().with(
        t3dd_settings::fact_names::CPU_LEVEL_RATIO,
        FactValue::Float(2.0),
    );
    let registry = registry(HostProfile::Development, facts);
    assert_eq!(
        value(&registry, TaskThrottleSettings::SLOWDOWN_FACTOR_NAME),
        SettingValue::Float(2.5)
    );
    assert_eq!(
        value(&registry, TaskThrottleSettings::RELEASE_FACTOR_NAME),
        SettingValue::Float(1.75)
    );
}

#[test]
fn an_interval_of_rereading_is_zero_or_long_enough() {
    let mut topology = TaskTopologySettings {
        reread_interval_ms: 100,
        ..TaskTopologySettings::default()
    };
    assert!(check(TaskTopologySettings::DECL, &topology).is_err());
    topology.reread_interval_ms = 0;
    assert!(check(TaskTopologySettings::DECL, &topology).is_ok());
    let mut task = TaskSettings {
        local_queue_slots: 300,
        ..TaskSettings::default()
    };
    assert!(check(TaskSettings::DECL, &task).is_err());
    task.local_queue_slots = 512;
    assert!(check(TaskSettings::DECL, &task).is_ok());
}

#[test]
fn an_authored_value_reaches_the_scheduler_and_a_rule_does_not() {
    let mut sets = TaskSettingSets::default();
    sets.task.frame_workers = 3;
    sets.task.service_workers = 2;
    sets.throttle.level_ratio = Some(1.5);
    sets.throttle.release_factor = None;
    sets.throttle.probe_iterations = Some(4_096);
    let mut config = SchedulerConfig::default();
    sets.apply_to(&mut config, &|name| {
        matches!(
            name,
            TaskSettings::FRAME_WORKERS_NAME
                | TaskThrottleSettings::LEVEL_RATIO_NAME
                | TaskThrottleSettings::RELEASE_FACTOR_NAME
        )
    });
    assert_eq!(config.frame_workers, Count::Set(3));
    // Not authored: the scheduler's rule, whatever the set holds.
    assert_eq!(config.service_workers, Count::Auto);
    assert_eq!(config.throttle.level_ratio, ProbeValue::Set(1.5));
    assert_eq!(config.throttle.slowdown_factor, ProbeValue::Rule);
    // Posed empty: the probe has no threshold of return, and no rule gives it one.
    assert_eq!(config.throttle.release_factor, ProbeValue::Empty);
    assert_eq!(ProbeValue::Empty.or_rule(|| Some(1.2)), None);
    // A length of the loop given: the calibration takes it as it is.
    assert_eq!(
        (
            config.throttle.least_iterations,
            config.throttle.most_iterations
        ),
        (4_096, 4_096)
    );
}

/// The class of the editor while a child game plays is declared for development only; what
/// it does to the frame workers is `editor_lowers_its_class_while_child_plays`
/// (`tests/l5_commands.rs`), on real workers.
#[test]
fn editor_class_while_playing_is_absent_from_a_shipped_game() {
    let shipped = registry(HostProfile::ShippedGame, FactSet::new());
    assert!(!declared(
        &shipped,
        t3dd_tasks::TaskEditorSettings::CLASS_WHILE_PLAYING_NAME
    ));
    let development = registry(HostProfile::Development, FactSet::new());
    assert!(declared(
        &development,
        t3dd_tasks::TaskEditorSettings::CLASS_WHILE_PLAYING_NAME
    ));
}

#[test]
fn every_set_derives_its_default_once() {
    // The `Default` of a set holds what its rules give on a machine that tells nothing.
    let task = TaskSettings::default();
    assert_eq!(task.frame_workers, 1);
    assert!(TaskThrottleSettings::default().level_ratio.is_none());
}

#[test]
fn the_age_of_the_probe_stays_within_its_bounds() {
    // `task.topology.reread_interval_ms = 0` stops the probe, 600 000 is its longest: the rule
    // of ten intervals stays within the bounds of the setting at both ends, and what the
    // scheduler applies is what `setting.get` shows — one rule for both.
    let ms = |value: u64| NanoDuration(value * 1_000_000);
    let bounds = TaskThrottleSettings::MAX_PROBE_AGE_MS_RANGE;
    let (least, most) = (u64::from(*bounds.start()), u64::from(*bounds.end()));
    for (interval, age) in [(0, least), (2_000, 20_000), (600_000, most)] {
        // What `setting.get` shows: the derived default of the registry.
        let registry = registry_with(
            HostProfile::Development,
            reference_facts(),
            &[(
                TaskTopologySettings::REREAD_INTERVAL_MS_NAME,
                SettingValue::Unsigned(interval),
            )],
        );
        assert_eq!(
            value(&registry, TaskThrottleSettings::MAX_PROBE_AGE_MS_NAME),
            SettingValue::Unsigned(age),
            "{interval}"
        );
        // What the scheduler applies.
        let throttle = ThrottleConfig {
            interval: ms(interval),
            ..SchedulerConfig::default().throttle
        };
        assert_eq!(throttle.probe_age_limit(), ms(age), "{interval}");
    }
    // The bounds the rule keeps to are those the setting declares.
    let declared = TaskThrottleSettings::TYPE_DESC
        .fields
        .iter()
        .find(|field| field.name == "max_probe_age_ms")
        .and_then(|field| field.range);
    assert_eq!(
        declared,
        Some(NumericRange::Unsigned {
            min: least,
            max: most
        })
    );
    assert_eq!(probe_age_rule_ms(2_000, 10), 20_000);
    // More intervals, an older probe: `task.throttle.max_probe_age_intervals`.
    assert_eq!(probe_age_rule_ms(2_000, 20), 40_000);
}

/// The machine of the test of the derived numbers: 8 fast cores and 4 slow ones.
fn eight_and_four() -> CpuTopology {
    CpuTopology::given_levels(&[("performance", 8), ("efficiency", 4)])
        .unwrap_or_else(|error| panic!("{error}"))
}

/// `task.rule.*` (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md` point 4): the derived numbers of workers read them, and the
/// scheduler receives them.
#[test]
fn the_values_of_the_rule_change_the_numbers_of_workers() {
    let topology = eight_and_four();
    let defaults = TaskRuleSettings::default().rules();
    let wide = t3dd_topology::WorkerRules {
        frame_min_share: 1.0,
        ..defaults
    };
    let (before, after) = (
        plan_workers(&topology, 0, &defaults),
        plan_workers(&topology, 0, &wide),
    );
    assert_ne!(before.frame, after.frame, "the share moves the rule");
    let authored = registry_with(
        HostProfile::Development,
        reference_facts(),
        &[(
            TaskRuleSettings::FRAME_MIN_SHARE_NAME,
            SettingValue::Float(1.0),
        )],
    );
    assert_eq!(
        value(&authored, TaskSettings::FRAME_WORKERS_NAME),
        SettingValue::Unsigned(u64::from(after.frame))
    );
    let mut sets = TaskSettingSets::default();
    sets.rule.frame_min_share = 1.0;
    sets.rule.count_hardware_threads = true;
    let mut config = SchedulerConfig::default();
    sets.apply_to(&mut config, &|_| false);
    assert_eq!(config.worker_rules.frame_min_share, 1.0);
    assert!(config.worker_rules.count_hardware_threads);
}

/// The three other shares of `task.rule.*` (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md` point 16 (j)): each, at a value other
/// than its default, changes what the rule gives, and the derived default that reads it.
#[test]
fn the_shares_of_the_rule_change_what_it_gives() {
    let topology = eight_and_four();
    let defaults = TaskRuleSettings::default().rules();
    let plan = |rules: &t3dd_topology::WorkerRules| plan_workers(&topology, 0, rules);
    let before = plan(&defaults);
    // More units for the background: more workers of service.
    let service = plan(&t3dd_topology::WorkerRules {
        service_min_share: *TaskRuleSettings::SERVICE_MIN_SHARE_RANGE.end(),
        ..defaults
    });
    assert!(service.service > before.service, "{service:?}");
    let authored = registry_with(
        HostProfile::Development,
        reference_facts(),
        &[(
            TaskRuleSettings::SERVICE_MIN_SHARE_NAME,
            SettingValue::Float(*TaskRuleSettings::SERVICE_MIN_SHARE_RANGE.end()),
        )],
    );
    assert_eq!(
        value(&authored, TaskSettings::SERVICE_WORKERS_NAME),
        SettingValue::Unsigned(u64::from(service.service))
    );
    // Every worker of service may block.
    let blocking = plan(&t3dd_topology::WorkerRules {
        blocking_share: *TaskRuleSettings::BLOCKING_SHARE_RANGE.end(),
        ..defaults
    });
    assert!(blocking.blocking > before.blocking, "{blocking:?}");
    // Read only where the capacities are given: a slow level of half the fastest is fast
    // under a share of four tenths, not under the default.
    let mut described = TopologyDescription::of_levels(
        vec![
            LevelDescription::cores("performance", 8),
            LevelDescription::cores("efficiency", 4),
        ],
        0,
        0,
    );
    if let [fast, slow] = &mut described.levels[..] {
        fast.capacity = Some(1.0);
        slow.capacity = Some(0.5);
    }
    let measured = match CpuTopology::from_description(&described) {
        Ok(topology) => topology,
        Err(error) => panic!("{error}"),
    };
    let fast = |share: f64| {
        plan_workers(
            &measured,
            0,
            &t3dd_topology::WorkerRules {
                fast_level_min_capacity: share,
                ..defaults
            },
        )
        .fast_units
    };
    assert!(fast(0.4) > fast(defaults.fast_level_min_capacity));
}

/// `task.job_slots.*`, `task.global_queue_slots.*`, `task.fixed_task_slots.*` (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`
/// point 4): the derived places of each reserve read its rule, and the scheduler receives it.
#[test]
fn the_rules_of_the_reserves_change_their_places() {
    let defaults = registry(HostProfile::Development, reference_facts());
    for (reserve, least) in [
        (TaskSettings::JOB_SLOTS_NAME, 1_024_u64),
        (TaskSettings::GLOBAL_QUEUE_SLOTS_NAME, 2_048),
        (TaskSettings::FIXED_TASK_SLOTS_NAME, 8_192),
    ] {
        let name = format!("{reserve}.least");
        let authored = registry_with(
            HostProfile::Development,
            reference_facts(),
            &[(name.as_str(), SettingValue::Unsigned(least))],
        );
        assert_ne!(value(&defaults, reserve), SettingValue::Unsigned(least));
        assert_eq!(
            value(&authored, reserve),
            SettingValue::Unsigned(least),
            "{reserve}"
        );
    }
    // Per participant the reserves count (the participants and the attached threads), past
    // the least.
    let per = registry_with(
        HostProfile::Development,
        reference_facts(),
        &[(
            t3dd_tasks::TaskFixedTaskSlotsSettings::PER_PARTICIPANT_NAME,
            SettingValue::Unsigned(1_000),
        )],
    );
    assert_eq!(
        count_of(&per, TaskSettings::FIXED_TASK_SLOTS_NAME),
        1_000 * reserved(&per)
    );
    let mut sets = TaskSettingSets::default();
    sets.job_slots.least = 1_024;
    sets.global_queue_slots.per_participant = 32;
    sets.fixed_task_slots.least = 8_192;
    let mut config = SchedulerConfig::default();
    sets.apply_to(&mut config, &|_| false);
    assert_eq!(config.jobs.job_slots_rule.least, 1_024);
    assert_eq!(config.global_queue_rule.per_participant, 32);
    assert_eq!(config.fixed_task_rule.least, 8_192);
}

/// The settings of `001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md` point 4 that the scheduler reads as they are: each reaches
/// its configuration.
#[test]
fn the_new_settings_reach_the_scheduler() {
    let mut sets = TaskSettingSets::default();
    sets.task.spins_before_yield = 8;
    sets.spin_calibration.max_ms = 5;
    sets.perf_hint.wake_fill_fraction = 0.25;
    sets.topology.same_level_ratio = 0.8;
    sets.noise.iqrs = 3.0;
    sets.noise.clock_steps = 3.0;
    sets.throttle.calibration_runs = 7;
    sets.throttle.max_probe_age_intervals = 20;
    let mut config = SchedulerConfig::default();
    sets.apply_to(&mut config, &|_| false);
    assert_eq!(config.spins_before_yield, 8);
    assert_eq!(config.spin_calibration_max, NanoDuration(5_000_000));
    assert_eq!(config.perf_hint_wake_fill_fraction, 0.25);
    assert_eq!(config.same_level_ratio, 0.8);
    assert_eq!(config.throttle.noise.iqrs, 3.0);
    assert_eq!(config.throttle.noise.clock_steps, 3.0);
    assert_eq!(config.throttle.calibration_runs, 7);
    assert_eq!(config.throttle.max_probe_age_intervals, 20);
    // The age of the probe follows the intervals asked, without an age authored.
    assert_eq!(
        config.throttle.probe_age_limit(),
        NanoDuration(20 * u64::from(sets.topology.reread_interval_ms) * t3dd_base::NS_PER_MS)
    );
    // What `setting.get` shows follows them too.
    let authored = registry_with(
        HostProfile::Development,
        reference_facts(),
        &[(
            TaskThrottleSettings::MAX_PROBE_AGE_INTERVALS_NAME,
            SettingValue::Unsigned(20),
        )],
    );
    let interval = match value(&authored, TaskTopologySettings::REREAD_INTERVAL_MS_NAME) {
        SettingValue::Unsigned(interval) => interval,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        value(&authored, TaskThrottleSettings::MAX_PROBE_AGE_MS_NAME),
        SettingValue::Unsigned(interval * 20)
    );
}

/// The combinations of the new settings that cannot run are refused.
#[test]
fn the_combinations_of_the_new_settings_are_checked() {
    // The fewest places of the queue its setting admits: a part of it under one place is
    // refused, one place exactly is taken.
    let places = *TaskPerfHintSettings::QUEUE_SLOTS_RANGE.start();
    let one_place = 1.0 / f64::from(places);
    let mut hint = TaskPerfHintSettings {
        queue_slots: places,
        wake_fill_fraction: one_place / 2.0,
    };
    assert!(check(TaskPerfHintSettings::DECL, &hint).is_err());
    hint.wake_fill_fraction = one_place;
    assert!(check(TaskPerfHintSettings::DECL, &hint).is_ok());
    // One place exactly, a hair under one in reals: taken, as the engine takes it after the
    // tolerance of its rounding (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md` point 19 (e)).
    let edge = TaskPerfHintSettings {
        queue_slots: 49,
        wake_fill_fraction: 1.0 / 49.0,
    };
    assert!(edge.wake_fill_fraction * f64::from(edge.queue_slots) < 1.0);
    assert!(check(TaskPerfHintSettings::DECL, &edge).is_ok());
    let mut throttle = TaskThrottleSettings {
        calibration_runs: 4,
        ..TaskThrottleSettings::default()
    };
    assert!(check(TaskThrottleSettings::DECL, &throttle).is_err());
    throttle.calibration_runs = 3;
    assert!(check(TaskThrottleSettings::DECL, &throttle).is_ok());
}

/// `001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md` point 22 (d): the one table of the values of the tests of `t3dd_topology`,
/// which cannot read the declarations above it, is the declared defaults and bounds.
#[test]
fn the_values_of_the_tests_of_the_topology_are_the_defaults() {
    assert_eq!(
        topology_workers::DESIGN_RULES,
        TaskRuleSettings::default().rules()
    );
    assert_eq!(
        topology_levels::SAME_LEVEL_RATIO,
        TaskTopologySettings::SAME_LEVEL_RATIO_DEFAULT
    );
    type Throttle = TaskThrottleSettings;
    assert_eq!(
        topology_probe::CALIBRATION_RUNS,
        Throttle::CALIBRATION_RUNS_DEFAULT
    );
    assert_eq!(
        topology_probe::MIN_RESOLUTION_MULTIPLE,
        Throttle::MIN_RESOLUTION_MULTIPLE_DEFAULT
    );
    assert_eq!(
        topology_probe::LEAST_ITERATIONS..=topology_probe::MOST_ITERATIONS,
        Throttle::PROBE_ITERATIONS_RANGE
    );
    assert_eq!(
        topology_probe::FACTOR_MARGIN,
        Throttle::FACTOR_MARGIN_DEFAULT
    );
    assert_eq!(
        topology_probe::LEVEL_INTERRUPT_FACTOR,
        Throttle::LEVEL_INTERRUPT_FACTOR_DEFAULT
    );
    assert_eq!(
        topology_probe::LEVEL_LEAST_DURATIONS,
        Throttle::LEVEL_LEAST_DURATIONS_DEFAULT
    );
    assert_eq!(
        topology_probe::LEVEL_CALIBRATION_MS,
        Throttle::LEVEL_CALIBRATION_MS_DEFAULT
    );
}

/// The facts of a machine of one level of `units` units.
fn machine_of(units: u32) -> FactSet {
    let name = t3dd_base::test_support::name_key("performance");
    FactSet::new().with(
        t3dd_settings::fact_names::CPU_LEVELS,
        FactValue::Levels(Box::new([t3dd_settings::CpuLevel {
            name,
            available: units,
            max: units,
            l1d_bytes: 0,
            l2_bytes: 0,
            cores_per_l2: 0,
            threads_per_core: 0,
            available_cores: 0,
            frame_workers: 0,
        }])),
    )
}

/// No rule of `task.*` reads `CpuLevel::frame_workers`: a fact pushed again where only the frame
/// workers of its levels change gives every setting of the domain the same value, so it never
/// starts the plan of the workers again (`001-socle-du-moteur-et-reglages/217-reglages-decision-038-les-workers-de-frame-de-chaque-niveau-de-curs.md` point 1).
#[test]
fn frame_workers_change_no_task_setting() {
    let with_frame_workers = |frame_workers: u32| {
        let FactValue::Levels(levels) = machine_of(8)
            .get(t3dd_settings::fact_names::CPU_LEVELS)
            .clone()
        else {
            panic!("the machine has levels");
        };
        let mut levels = levels.into_vec();
        for level in &mut levels {
            level.frame_workers = frame_workers;
        }
        let facts = FactSet::new().with(
            t3dd_settings::fact_names::CPU_LEVELS,
            FactValue::Levels(levels.into_boxed_slice()),
        );
        registry(HostProfile::Development, facts)
    };
    let (none, some) = (with_frame_workers(0), with_frame_workers(6));
    assert_eq!(none.len(), some.len());
    assert!(!none.is_empty());
    for at in 0..none.len() {
        let key = t3dd_settings::SettingKey(u32::try_from(at).unwrap_or(u32::MAX));
        let name = none.name(key);
        assert_eq!(value(&none, name), value(&some, name), "{name}");
    }
}

/// The effective common value of `name`, a count.
fn count_of(registry: &SettingsRegistry, name: &str) -> u64 {
    match value(registry, name) {
        SettingValue::Unsigned(count) => count,
        other => panic!("{name}: {other:?}"),
    }
}

/// `task.max_participants` reads `task.frame_workers` (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md` point 19 (d)): frame
/// workers written past the units of the machine are taken, the participants rising to one
/// more than them; here, only two values written in disagreement are refused (frame workers
/// written past the most places less the service retained are refused alone, point 22 (g)).
#[test]
fn written_frame_workers_raise_the_participants() {
    for (facts, units) in [(machine_of(4), 4), (FactSet::new(), 0)] {
        let written = units + 4;
        let registry = registry_with(
            HostProfile::Development,
            facts,
            &[(
                TaskSettings::FRAME_WORKERS_NAME,
                SettingValue::Unsigned(written),
            )],
        );
        assert_eq!(
            count_of(&registry, TaskSettings::FRAME_WORKERS_NAME),
            written,
            "{units}"
        );
        assert_eq!(
            count_of(&registry, TaskSettings::MAX_PARTICIPANTS_NAME),
            written + 1,
            "{units}"
        );
    }
    // Both written, in disagreement: never more frame workers than the participants leave.
    let registry = registry_with(
        HostProfile::Development,
        machine_of(4),
        &[
            (TaskSettings::FRAME_WORKERS_NAME, SettingValue::Unsigned(8)),
            (
                TaskSettings::MAX_PARTICIPANTS_NAME,
                SettingValue::Unsigned(8),
            ),
        ],
    );
    let (frame, participants) = (
        count_of(&registry, TaskSettings::FRAME_WORKERS_NAME),
        count_of(&registry, TaskSettings::MAX_PARTICIPANTS_NAME),
    );
    // The registry takes off the line of `task.max_participants`, which falls back to its
    // rule: one more than the frame workers written (zone 2 T2 of the second review).
    assert_eq!((frame, participants), (8, 9));
}

/// `001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md` point 22 (g): on a machine past the most places of participant, a service
/// count written alone, more than the rule gives, is taken: the frame workers of the rule
/// leave it their places.
#[test]
fn a_written_service_past_the_most_places_is_taken() {
    let (units, written) = (8_192, 1_024);
    let most = u64::from(*TaskSettings::MAX_PARTICIPANTS_RANGE.end());
    let rule = count_of(
        &registry(HostProfile::Development, machine_of(units)),
        TaskSettings::SERVICE_WORKERS_NAME,
    );
    assert!(written > rule, "{rule}");
    let registry = registry_with(
        HostProfile::Development,
        machine_of(units),
        &[(
            TaskSettings::SERVICE_WORKERS_NAME,
            SettingValue::Unsigned(written),
        )],
    );
    let (frame, service, participants) = (
        count_of(&registry, TaskSettings::FRAME_WORKERS_NAME),
        count_of(&registry, TaskSettings::SERVICE_WORKERS_NAME),
        count_of(&registry, TaskSettings::MAX_PARTICIPANTS_NAME),
    );
    assert_eq!(service, written);
    assert_eq!(frame + service, most);
    assert_eq!(participants, most);
}

/// `001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md` point 22 (g), its last sentence: the service does not yield to frame workers
/// written; past the most places less the service retained, the registry refuses them, the
/// three keys named, and the frame workers fall back to their rule.
#[test]
fn frame_workers_written_past_the_places_left_are_refused() {
    let (units, written) = (8_192, 3_700);
    let most = u64::from(*TaskSettings::MAX_PARTICIPANTS_RANGE.end());
    let rule = registry(HostProfile::Development, machine_of(units));
    let service = count_of(&rule, TaskSettings::SERVICE_WORKERS_NAME);
    assert!(written + service > most, "{service}");
    let (registry, report) = registry_and_report_with(
        HostProfile::Development,
        machine_of(units),
        &[(
            TaskSettings::FRAME_WORKERS_NAME,
            SettingValue::Unsigned(written),
        )],
    );
    let Some((_, _, refused)) = report.file_errors.first() else {
        panic!("frame workers past the places left were taken");
    };
    for key in [
        TaskSettings::FRAME_WORKERS_NAME,
        TaskSettings::SERVICE_WORKERS_NAME,
        TaskSettings::MAX_PARTICIPANTS_NAME,
    ] {
        assert!(refused.message.contains(key), "{}", refused.message);
    }
    assert_eq!(
        count_of(&registry, TaskSettings::FRAME_WORKERS_NAME),
        count_of(&rule, TaskSettings::FRAME_WORKERS_NAME)
    );
}

/// Without a registry, a combination one side of which is left to its rule is judged once
/// the rules are resolved, by the functions of the registry (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md` point 19 (d)): the
/// start refuses what the registry would refuse.
#[test]
fn a_combination_left_to_a_rule_is_judged_at_start() {
    let refused_naming = |config: &SchedulerConfig, name: &str| match t3dd_tasks::Scheduler::start(
        config,
        &eight_and_four(),
    ) {
        Err(t3dd_tasks::TaskError::SettingsRefused { settings, .. }) => {
            assert!(settings.contains(&name), "{settings:?}");
        }
        Err(error) => panic!("{name}: {error}"),
        Ok(_) => panic!("{name}: started"),
    };
    // The frame workers of the rule against the fewest participants written.
    let config = SchedulerConfig {
        max_participants: Count::Set(*TaskSettings::MAX_PARTICIPANTS_RANGE.start()),
        ..SchedulerConfig::default()
    };
    refused_naming(&config, TaskSettings::MAX_PARTICIPANTS_NAME);
    // The factor of the rule against a threshold of return written above it.
    let mut config = SchedulerConfig::default();
    config.throttle.level_ratio = ProbeValue::Set(2.0);
    config.throttle.release_factor = ProbeValue::Set(3.0);
    refused_naming(&config, TaskThrottleSettings::RELEASE_FACTOR_NAME);
    // The workers of service of the rule past the places written, the frame workers leaving
    // one (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md` point 22 (g)): refused, not raised.
    let plan = plan_workers(&eight_and_four(), 0, &TaskRuleSettings::default().rules());
    let config = SchedulerConfig {
        frame_workers: Count::Set(1),
        max_participants: Count::Set(plan.service),
        ..SchedulerConfig::default()
    };
    refused_naming(&config, TaskSettings::SERVICE_WORKERS_NAME);
}

/// On a machine that tells nothing of its cores, the registry at its defaults passes the
/// checks of its sets (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md` point 18 (b)): the least machine, one frame worker and
/// two participants.
#[test]
fn the_defaults_on_a_mute_machine_pass_the_checks() {
    let registry = registry(HostProfile::Development, FactSet::new());
    let (frame, participants) = (
        count_of(&registry, TaskSettings::FRAME_WORKERS_NAME),
        count_of(&registry, TaskSettings::MAX_PARTICIPANTS_NAME),
    );
    assert_eq!((frame, participants), (1, 2));
    let task = TaskSettings {
        frame_workers: t3dd_base::saturated_u32_of(frame),
        max_participants: t3dd_base::saturated_u32_of(participants),
        ..TaskSettings::default()
    };
    assert!(check(TaskSettings::DECL, &task).is_ok());
}

/// A derived reserve stays within the range of its setting (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md` point 19 (c)): at
/// the top, the most places the setting admits; the least of the global queues starts at the
/// floor of the queues; and the places per participant move the places derived.
#[test]
fn a_derived_reserve_stays_within_its_range() {
    // Five hundred and twelve units: the most places per participant pass every top.
    let most =
        |range: core::ops::RangeInclusive<u32>| SettingValue::Unsigned(u64::from(*range.end()));
    let wide = registry_with(
        HostProfile::Development,
        machine_of(512),
        &[
            (
                t3dd_tasks::TaskGlobalQueueSlotsSettings::PER_PARTICIPANT_NAME,
                most(t3dd_tasks::TaskGlobalQueueSlotsSettings::PER_PARTICIPANT_RANGE),
            ),
            (
                t3dd_tasks::TaskJobSlotsSettings::PER_PARTICIPANT_NAME,
                most(t3dd_tasks::TaskJobSlotsSettings::PER_PARTICIPANT_RANGE),
            ),
        ],
    );
    for (name, range) in [
        (
            TaskSettings::GLOBAL_QUEUE_SLOTS_NAME,
            TaskSettings::GLOBAL_QUEUE_SLOTS_RANGE,
        ),
        (
            TaskSettings::BOXED_TASK_SLOTS_NAME,
            TaskSettings::BOXED_TASK_SLOTS_RANGE,
        ),
        (TaskSettings::JOB_SLOTS_NAME, TaskSettings::JOB_SLOTS_RANGE),
    ] {
        assert_eq!(value(&wide, name), most(range), "{name}");
    }
    // The least of the global queues: its range starts at the floor of the queues.
    let least = t3dd_tasks::TaskGlobalQueueSlotsSettings::TYPE_DESC
        .fields
        .iter()
        .find(|field| field.name == "least")
        .and_then(|field| field.range);
    assert_eq!(
        least,
        Some(NumericRange::Unsigned {
            min: u64::from(*TaskSettings::GLOBAL_QUEUE_SLOTS_RANGE.start()),
            max: u64::from(*TaskSettings::GLOBAL_QUEUE_SLOTS_RANGE.end()),
        })
    );
    // Per participant the reserves count, past the least: a thousand places each.
    for (rule, reserve) in [
        (
            t3dd_tasks::TaskGlobalQueueSlotsSettings::PER_PARTICIPANT_NAME,
            TaskSettings::GLOBAL_QUEUE_SLOTS_NAME,
        ),
        (
            t3dd_tasks::TaskJobSlotsSettings::PER_PARTICIPANT_NAME,
            TaskSettings::JOB_SLOTS_NAME,
        ),
    ] {
        let per = registry_with(
            HostProfile::Development,
            reference_facts(),
            &[(rule, SettingValue::Unsigned(1_000))],
        );
        assert_eq!(count_of(&per, reserve), 1_000 * reserved(&per), "{rule}");
    }
}

/// The participants the reserves of `registry` count: `task.max_participants`,
/// `task.attached_participants_max` and the places kept (the conductor's player, the
/// timekeeper), as the scheduler counts them.
fn reserved(registry: &SettingsRegistry) -> u64 {
    count_of(registry, TaskSettings::MAX_PARTICIPANTS_NAME)
        + count_of(registry, TaskSettings::ATTACHED_PARTICIPANTS_MAX_NAME)
        + u64::from(t3dd_tasks::KEPT_PLACES)
}

/// Zone 2 T1 of the second review: a write of `task.max_participants` while the registry
/// lives moves the reserves it shows, at once, by the count of the scheduler.
#[test]
fn a_write_of_the_participants_moves_the_reserves_shown() {
    use t3dd_base::Nanos;
    use t3dd_settings::{ReplyOutcome, Source, VersionOut};

    let per = 1_000;
    let mut registry = registry_with(
        HostProfile::Development,
        reference_facts(),
        &[(
            t3dd_tasks::TaskGlobalQueueSlotsSettings::PER_PARTICIPANT_NAME,
            SettingValue::Unsigned(per),
        )],
    );
    let before = count_of(&registry, TaskSettings::GLOBAL_QUEUE_SLOTS_NAME);
    assert_eq!(before, per * reserved(&registry));
    let written = count_of(&registry, TaskSettings::MAX_PARTICIPANTS_NAME) * 2;
    let mut out = VersionOut::new();
    registry.open_pass(Nanos(1), false, &mut out);
    let outcome = registry.apply_entry(
        1,
        named_write(
            Source::Session,
            TaskSettings::MAX_PARTICIPANTS_NAME,
            EntryValue::Value(SettingValue::Unsigned(written)),
        ),
        &mut out,
    );
    assert!(
        matches!(outcome, ReplyOutcome::Written(Ok(_))),
        "{outcome:?}"
    );
    let _ = registry.close_pass(&mut out);
    assert_eq!(
        count_of(&registry, TaskSettings::MAX_PARTICIPANTS_NAME),
        written
    );
    let after = count_of(&registry, TaskSettings::GLOBAL_QUEUE_SLOTS_NAME);
    assert_eq!(after, per * reserved(&registry));
    assert!(after > before, "{before} then {after}");
}

/// `001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md` point 20 (b): on a machine whose levels sum past `task.max_participants`,
/// the registry and the scheduler give the reserves the same places, counted on the
/// participants of the scheduler and its attached threads.
#[test]
fn the_registry_and_the_scheduler_reserve_the_same_places() {
    let units: u16 = 64;
    let participants: u32 = 8;
    let per: u32 = 1_000;
    let registry = registry_with(
        HostProfile::Development,
        machine_of(u32::from(units)),
        &[
            (TaskSettings::FRAME_WORKERS_NAME, SettingValue::Unsigned(1)),
            (
                TaskSettings::SERVICE_WORKERS_NAME,
                SettingValue::Unsigned(1),
            ),
            (
                TaskSettings::MAX_PARTICIPANTS_NAME,
                SettingValue::Unsigned(u64::from(participants)),
            ),
            (
                t3dd_tasks::TaskGlobalQueueSlotsSettings::PER_PARTICIPANT_NAME,
                SettingValue::Unsigned(u64::from(per)),
            ),
            (
                t3dd_tasks::TaskJobSlotsSettings::PER_PARTICIPANT_NAME,
                SettingValue::Unsigned(u64::from(per)),
            ),
        ],
    );
    assert!(
        u64::from(units) > reserved(&registry),
        "the levels sum past the participants"
    );
    let mut config = SchedulerConfig {
        frame_workers: Count::Set(1),
        service_workers: Count::Set(1),
        max_participants: Count::Set(participants),
        ..SchedulerConfig::default()
    };
    config.throttle.probe = false;
    config.global_queue_rule.per_participant = per;
    config.jobs.job_slots_rule.per_participant = per;
    let machine = match CpuTopology::from_description(&TopologyDescription::of_levels(
        vec![LevelDescription::cores("performance", units)],
        0,
        0,
    )) {
        Ok(machine) => machine,
        Err(error) => panic!("{error}"),
    };
    // The start, the reading and the stop of the scheduler, under the bound of the tests.
    let status = bound::within(
        move || match t3dd_tasks::Scheduler::start(&config, &machine) {
            Ok(scheduler) => scheduler.status(),
            Err(error) => panic!("{error}"),
        },
    );
    assert_eq!(
        u64::try_from(status.global_queue_slots).ok(),
        Some(count_of(&registry, TaskSettings::GLOBAL_QUEUE_SLOTS_NAME))
    );
    assert_eq!(
        u64::from(status.jobs.stepped_places),
        count_of(&registry, TaskSettings::JOB_SLOTS_NAME)
    );
}

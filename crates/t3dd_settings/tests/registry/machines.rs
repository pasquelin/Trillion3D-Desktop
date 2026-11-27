//! The facts of the machine (DEC-105): every default resolves within its bounds on every
//! synthetic machine; a fact that changes resolves again what reads it, and only that; a
//! cycle through a derived fact is refused.

use t3dd_base::{HostKind, HostProfile, ModuleName};
use t3dd_settings::{
    FactSet, FactValue, FactsOutcome, ReplyOutcome, SettingValue, SettingsBuilder, SettingsEntry,
    SettingsError, codes,
};

use crate::sets::base;
use crate::{registry_with, run, value};

#[test]
fn a_fact_that_gives_means_back_waits() {
    let mut registry =
        registry_with(FactSet::new().with("memory.allowed_bytes", FactValue::Unsigned(4 << 30)));
    assert_eq!(
        value(&registry, "shadow.atlas_size"),
        SettingValue::Unsigned(4_096)
    );
    // Less memory applies at once.
    let less = FactSet::new().with("memory.allowed_bytes", FactValue::Unsigned(1 << 30));
    let (replies, _, _) = run(&mut registry, vec![SettingsEntry::Facts(less)], 0);
    assert!(matches!(
        &replies[..],
        [ReplyOutcome::Facts(FactsOutcome {
            applied: 1,
            waiting: 0,
            ..
        })]
    ));
    assert_eq!(
        value(&registry, "shadow.atlas_size"),
        SettingValue::Unsigned(1_024)
    );
    // More memory waits `setting.fact_settle_ms`.
    let more = FactSet::new().with("memory.allowed_bytes", FactValue::Unsigned(8 << 30));
    let (replies, _, _) = run(&mut registry, vec![SettingsEntry::Facts(more)], 1_000);
    assert!(matches!(
        &replies[..],
        [ReplyOutcome::Facts(FactsOutcome {
            applied: 0,
            waiting: 1,
            ..
        })]
    ));
    assert_eq!(
        value(&registry, "shadow.atlas_size"),
        SettingValue::Unsigned(1_024)
    );
    let Some(due) = registry.next_fact_due() else {
        panic!("a fact waits");
    };
    run(&mut registry, vec![], due.0 - 1);
    assert_eq!(
        value(&registry, "shadow.atlas_size"),
        SettingValue::Unsigned(1_024)
    );
    run(&mut registry, vec![], due.0);
    assert_eq!(
        value(&registry, "shadow.atlas_size"),
        SettingValue::Unsigned(8_192)
    );
    assert_eq!(registry.next_fact_due(), None);
}

/// A setting whose rule reads the derived fact `cpu.throttled`.
fn reads_throttled(view: &t3dd_settings::FactView<'_>) -> SettingValue {
    SettingValue::Float(if view.boolean("cpu.throttled") == Some(true) {
        2.0
    } else {
        1.0
    })
}

#[derive(Clone, Debug, PartialEq, Default)]
struct CycleSettings {
    factor: f64,
}

const CYCLE_FIELDS: &[t3dd_reflect::FieldDesc] = &[t3dd_reflect::FieldDesc::of::<f64>("factor")
    .with_range(t3dd_reflect::NumericRange::Float {
        min: 0.0,
        max: 10.0,
    })
    .with_unit(t3dd_reflect::Unit::Ratio)];

static CYCLE_SET: t3dd_settings::SettingSetDecl = t3dd_settings::SettingSetDecl {
    domain: "cyc",
    type_name: "cyc.settings",
    group: t3dd_settings::GroupName::None,
    settings: &[t3dd_settings::SettingDecl {
        default: t3dd_settings::DefaultRule::Derived {
            rule: reads_throttled,
            reads: &["cpu.throttled"],
        },
        machine: t3dd_settings::MachineRule::Unstated,
        ..base("cyc.factor", &[0])
    }],
    new_default: |_| Box::new(CycleSettings::default()),
    check: None,
};

crate::sets::settings_set!(CycleSettings, CYCLE_SET, "cyc.settings", CYCLE_FIELDS, [
    0 => factor,
]);

#[test]
fn derived_fact_cycle_refused() {
    let cyclic = |reads: &'static [&'static str]| {
        let mut second = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        assert!(second.add_set(ModuleName("cyc"), &CYCLE_SET).is_ok());
        second.declare_derived_fact("cpu.throttled", reads);
        second.freeze()
    };
    let Err(SettingsError::FactCycle(names)) = cyclic(&["cyc.factor"]) else {
        panic!("a cycle is refused");
    };
    assert!(
        names.contains(&"cpu.throttled") && names.contains(&"cyc.factor"),
        "{names:?}"
    );
    assert_eq!(
        SettingsError::FactCycle(names).code(),
        Some(codes::FACT_CYCLE)
    );
    // A derived fact that reads another setting is no cycle.
    assert!(cyclic(&["setting.fact_settle_ms"]).is_ok());
}

/// The base of the throttle: the limit, doubled.
fn twice_limit(view: &t3dd_settings::FactView<'_>) -> SettingValue {
    SettingValue::Float(
        view.setting("thr.limit")
            .and_then(SettingValue::as_float)
            .unwrap_or(1.0)
            * 2.0,
    )
}

#[derive(Clone, Debug, PartialEq, Default)]
struct ThrottleLoop {
    base: f64,
    limit: f64,
    free: f64,
}

const THROTTLE_LOOP_FIELDS: &[t3dd_reflect::FieldDesc] = &[
    t3dd_reflect::FieldDesc::of::<f64>("base").with_unit(t3dd_reflect::Unit::Ratio),
    t3dd_reflect::FieldDesc::of::<f64>("limit").with_unit(t3dd_reflect::Unit::Ratio),
    t3dd_reflect::FieldDesc::of::<f64>("free").with_unit(t3dd_reflect::Unit::Ratio),
];

/// `thr.base` reads `thr.limit`, which reads the derived fact `cpu.throttled`; `thr.free`
/// reads nothing.
static THROTTLE_LOOP_SET: t3dd_settings::SettingSetDecl = t3dd_settings::SettingSetDecl {
    domain: "thr",
    type_name: "thr.settings",
    group: t3dd_settings::GroupName::None,
    settings: &[
        t3dd_settings::SettingDecl {
            default: t3dd_settings::DefaultRule::Derived {
                rule: twice_limit,
                reads: &["thr.limit"],
            },
            ..base("thr.base", &[0])
        },
        t3dd_settings::SettingDecl {
            default: t3dd_settings::DefaultRule::Derived {
                rule: reads_throttled,
                reads: &["cpu.throttled"],
            },
            machine: t3dd_settings::MachineRule::Unstated,
            ..base("thr.limit", &[1])
        },
        base("thr.free", &[2]),
    ],
    new_default: |_| Box::new(ThrottleLoop::default()),
    check: None,
};

crate::sets::settings_set!(
    ThrottleLoop,
    THROTTLE_LOOP_SET,
    "thr.settings",
    THROTTLE_LOOP_FIELDS,
    [0 => base, 1 => limit, 2 => free,]
);

#[test]
fn a_cycle_through_a_fact_is_followed_through_what_settings_read() {
    let freeze_with = |reads: &'static [&'static str]| {
        let mut second = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        assert!(
            second
                .add_set(ModuleName("thr"), &THROTTLE_LOOP_SET)
                .is_ok()
        );
        second.declare_derived_fact("cpu.throttled", reads);
        second.freeze()
    };
    // The fact reads the family `thr.*`, of which `thr.limit` reads the fact.
    assert!(matches!(
        freeze_with(&["thr.*"]),
        Err(SettingsError::FactCycle(_))
    ));
    // The fact reads `thr.base`, which reads `thr.limit`, which reads the fact: the path is
    // named.
    let Err(SettingsError::FactCycle(names)) = freeze_with(&["thr.base"]) else {
        panic!("a cycle through what the settings read");
    };
    assert_eq!(
        names,
        ["cpu.throttled", "thr.base", "thr.limit", "cpu.throttled"]
    );
    // A fact that reads a setting reading nothing makes no cycle.
    assert!(freeze_with(&["thr.free"]).is_ok());
}

/// The scale of the text the system asks for.
fn followed_scale(view: &t3dd_settings::FactView<'_>) -> SettingValue {
    SettingValue::Float(view.float("platform.a11y.text_scale").unwrap_or(1.0))
}

#[derive(Clone, Debug, PartialEq, Default)]
struct PlatformFollow {
    x: f64,
    follow: f64,
}

const PLATFORM_FOLLOW_FIELDS: &[t3dd_reflect::FieldDesc] = &[
    t3dd_reflect::FieldDesc::of::<f64>("x").with_unit(t3dd_reflect::Unit::Ratio),
    t3dd_reflect::FieldDesc::of::<f64>("follow").with_unit(t3dd_reflect::Unit::Ratio),
];

/// `platform.follow` reads the family `platform.*`, which holds the setting `platform.x`
/// and the facts `platform.a11y.*`.
static PLATFORM_FOLLOW_SET: t3dd_settings::SettingSetDecl = t3dd_settings::SettingSetDecl {
    domain: "platform",
    type_name: "platform.settings",
    group: t3dd_settings::GroupName::None,
    settings: &[
        base("platform.x", &[0]),
        t3dd_settings::SettingDecl {
            default: t3dd_settings::DefaultRule::Derived {
                rule: followed_scale,
                reads: &["platform.*"],
            },
            machine: t3dd_settings::MachineRule::Unstated,
            ..base("platform.follow", &[1])
        },
    ],
    new_default: |_| Box::new(PlatformFollow::default()),
    check: None,
};

crate::sets::settings_set!(
    PlatformFollow,
    PLATFORM_FOLLOW_SET,
    "platform.settings",
    PLATFORM_FOLLOW_FIELDS,
    [0 => x, 1 => follow,]
);

#[test]
fn a_family_that_holds_a_setting_still_follows_its_facts() {
    let mut second = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    assert!(
        second
            .add_set(ModuleName("platform"), &PLATFORM_FOLLOW_SET)
            .is_ok()
    );
    second.add_facts(FactSet::new().with("platform.a11y.text_scale", FactValue::Float(1.5)));
    let mut registry = match second.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry freezes: {error}"),
    };
    assert_eq!(
        value(&registry, "platform.follow"),
        SettingValue::Float(1.5)
    );
    let larger = FactSet::new().with("platform.a11y.text_scale", FactValue::Float(2.0));
    run(&mut registry, vec![SettingsEntry::Facts(larger)], 0);
    assert_eq!(
        value(&registry, "platform.follow"),
        SettingValue::Float(2.0)
    );
}

/// What reads the table of the synthetic machines, a check of the author built with its files.
#[cfg(feature = "author-files")]
mod on_the_table {
    use t3dd_base::{HostProfile, TrackId};
    use t3dd_reflect::{Reflect, check_bounds, resolve};
    use t3dd_settings::{
        Address, FactSet, FactValue, ReplyOutcome, SettingValue, SettingsEntry, SettingsRegistry,
        TrackName, UserProfileId, codes, synthetic_machines,
    };

    use crate::sets::key as name_key;
    use crate::{all_values, builder, registry_with, run, value};

    /// Every field of every set of `registry` within its bounds.
    fn all_within_bounds(registry: &SettingsRegistry, machine: &str) {
        for (_, set) in crate::sets::ALL_SETS
            .iter()
            .chain(&[("setting", t3dd_settings::RegistrySettings::DECL)])
        {
            let Some(current) = registry.current(set, None) else {
                panic!("{} is present", set.type_name);
            };
            let reflected: &dyn Reflect = current;
            for (rank, field) in reflected.type_desc().fields.iter().enumerate() {
                let mut path = t3dd_base::FieldPath::EMPTY;
                assert!(path.push(u32::try_from(rank).unwrap_or(u32::MAX)).is_ok());
                let Ok(leaf) = resolve(reflected, &path) else {
                    panic!("{} has its field {rank}", set.type_name);
                };
                assert_eq!(
                    check_bounds(field, leaf),
                    Ok(()),
                    "{machine}: {}.{}",
                    set.type_name,
                    field.name
                );
            }
        }
    }

    #[test]
    fn resolves_on_synthetic_machines() {
        for machine in synthetic_machines() {
            for profile in [HostProfile::Development, HostProfile::ShippedGame] {
                let mut second = builder(profile);
                second.add_facts(machine.facts.clone());
                let (registry, report) = match second.freeze() {
                    Ok(frozen) => frozen,
                    Err(error) => panic!("{}: {error}", machine.name),
                };
                assert!(
                    !report
                        .notes
                        .iter()
                        .any(|note| note.code == codes::warnings::DERIVED_OUT_OF_BOUNDS),
                    "{}: {:?}",
                    machine.name,
                    report.notes
                );
                all_within_bounds(&registry, machine.name);
            }
        }
    }

    #[test]
    fn audio_block_follows_the_device() {
        for (machine, expected) in [
            ("one core", 32),
            ("four cores, one level", 480),
            ("two cores", 128),
        ] {
            let Some(found) = synthetic_machines()
                .into_iter()
                .find(|candidate| candidate.name == machine)
            else {
                panic!("the machine {machine}");
            };
            let registry = registry_with(found.facts);
            assert_eq!(
                value(&registry, "audio.block.start_frames"),
                SettingValue::Unsigned(expected)
            );
        }
    }

    #[test]
    fn unknown_machine_gets_rules() {
        let Some(unknown) = synthetic_machines()
            .into_iter()
            .find(|candidate| candidate.name == "unknown system")
        else {
            panic!("the unknown system");
        };
        let registry = registry_with(unknown.facts);
        // Its rules take their named fallbacks, never an empty profile.
        assert_eq!(
            value(&registry, "shadow.atlas_size"),
            SettingValue::Unsigned(2_048)
        );
        assert_eq!(
            value(&registry, "audio.block.start_frames"),
            SettingValue::Unsigned(512)
        );
    }

    /// The facts of the machine named `name`.
    fn facts_of(name: &str) -> FactSet {
        match synthetic_machines()
            .into_iter()
            .find(|candidate| candidate.name == name)
        {
            Some(machine) => machine.facts,
            None => panic!("the machine {name}"),
        }
    }

    #[test]
    fn fact_change_equals_direct_start() {
        let pairs = [
            ("two cores", "64 cores"),
            ("64 cores", "little memory"),
            ("the machine of measure", "narrow container"),
        ];
        // A world, an output and a user profile, born before the change in the one and after
        // the start in the other: their values must match too.
        let born = |registry: &mut SettingsRegistry| {
            registry.track_born(TrackId::from_raw(0), None, None);
            registry.output_born(name_key("main"));
            registry.user_born(UserProfileId(name_key("player")), None);
        };
        let addresses = [
            Address::Common,
            Address::Track(TrackName::Id(TrackId::from_raw(0))),
            Address::Output(name_key("main")),
            Address::User(UserProfileId(name_key("player"))),
        ];
        for (from, to) in pairs {
            let mut moved = registry_with(facts_of(from));
            born(&mut moved);
            // Far past the wait of the facts that give means back.
            let (replies, _, _) = run(&mut moved, vec![SettingsEntry::Facts(facts_of(to))], 0);
            assert!(matches!(&replies[..], [ReplyOutcome::Facts(_)]));
            run(&mut moved, vec![], 1_000_000_000_000);
            let mut direct = registry_with(facts_of(to));
            born(&mut direct);
            for address in addresses {
                assert_eq!(
                    all_values(&moved, address),
                    all_values(&direct, address),
                    "{from} -> {to}, {address:?}"
                );
            }
        }
    }

    #[test]
    fn fact_change_reresolves_only_affected() {
        let mut registry = registry_with(facts_of("two cores"));
        let less = FactSet::new().with("memory.allowed_bytes", FactValue::Unsigned(1 << 30));
        let (_, version, out) = run(&mut registry, vec![SettingsEntry::Facts(less)], 0);
        let changed: Vec<&str> = out
            .events
            .iter()
            .map(|event| registry.name(event.key))
            .collect();
        assert_eq!(changed, ["shadow.atlas_size"]);
        // The atlas waits for the reload of its module: nothing is published yet.
        assert!(version.is_none());
        // An unknown fact is said.
        let unknown = FactSet::new().with("cpu.made_up", FactValue::Bool(true));
        let (replies, _, _) = run(&mut registry, vec![SettingsEntry::Facts(unknown)], 0);
        assert!(
            matches!(&replies[..], [ReplyOutcome::Facts(outcome)] if outcome.unknown.len() == 1)
        );
    }
}

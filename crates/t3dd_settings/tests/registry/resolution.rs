//! Resolution and provenance: seven sources in a fixed order, the profiles chosen in each, the
//! platforms in the order the project writes, the limits of the device.

use t3dd_base::HostProfile;
use t3dd_settings::PROJECT_FILE;
use t3dd_settings::{
    Address, ClearRequest, ClearWhat, ConditionTest, DeclIndex, EntryValue, FactValue,
    FileCondition, FileLayer, FileLimit, LimitOrigin, Note, ParsedSettingsFile, Position,
    ProfileDef, ReplyOutcome, SettingTarget, SettingValue, SettingsBuilder, SettingsEntry,
    SettingsRegistry, Source, codes,
};

use crate::{
    builder, entry, file, file_origin, freeze, frozen, key, names, position, prepared, run,
    swap_in, value, write, write_in,
};
use t3dd_base::test_support::name_key;
use t3dd_settings::test_support::{interned, memory_facts};

/// A profile of `selector`.
pub(crate) fn profile(
    registry: &DeclIndex,
    selector: &str,
    profile: &str,
    extends: Option<&str>,
    values: &[(&str, SettingValue)],
) -> ProfileDef {
    ProfileDef {
        selector: key(registry, selector),
        name: name_key(profile),
        extends: extends.map(name_key),
        after: Vec::new(),
        values: values
            .iter()
            .enumerate()
            .map(|(line, (setting, value))| entry(registry, setting, value.clone(), line))
            .collect(),
        at: position(0),
        inline: None,
    }
}

/// The three profiles of the shadow budget, in a file of the engine.
fn shadow_profiles(registry: &DeclIndex) -> ParsedSettingsFile {
    let mut parsed =
        ParsedSettingsFile::new(file_origin(FileLayer::EngineProfiles, "engine/shadow.toml"));
    parsed.profiles = vec![
        profile(
            registry,
            "render.shadow_budget",
            "low",
            None,
            &[
                ("shadow.softness", SettingValue::Float(0.125)),
                ("shadow.cascades", SettingValue::Unsigned(2)),
            ],
        ),
        profile(
            registry,
            "render.shadow_budget",
            "mid",
            None,
            &[("shadow.softness", SettingValue::Float(0.5))],
        ),
        profile(
            registry,
            "render.shadow_budget",
            "high",
            Some("mid"),
            &[("shadow.cascades", SettingValue::Unsigned(8))],
        ),
        profile(
            registry,
            "render.level",
            "low",
            None,
            &[("render.shadow_budget", SettingValue::Name(interned("low")))],
        ),
        profile(
            registry,
            "render.level",
            "high",
            None,
            &[("render.shadow_budget", SettingValue::Name(interned("high")))],
        ),
    ];
    parsed
}

/// A registry with the profiles of the engine and `files` of the project.
fn with_profiles(
    files: impl Fn(&DeclIndex) -> Vec<ParsedSettingsFile>,
) -> (SettingsRegistry, Vec<Note>) {
    // The index of the names gives the keys the files name; the registry takes them.
    let probe = names();
    let mut second = builder(HostProfile::Development);
    second.add_source_file(shadow_profiles(&probe));
    for parsed in files(&probe) {
        second.add_source_file(parsed);
    }
    let (registry, report) = frozen(second);
    (registry, report.notes)
}

#[test]
fn starts_without_any_file() {
    let registry = freeze(builder(HostProfile::Development));
    assert_eq!(
        value(&registry, "shadow.cascades"),
        SettingValue::Unsigned(4)
    );
    assert_eq!(
        value(&registry, "frame.time_scale"),
        SettingValue::Float(1.0)
    );
    // No fact: the rule takes its named fallback.
    assert_eq!(
        value(&registry, "shadow.atlas_size"),
        SettingValue::Unsigned(2_048)
    );
    assert_eq!(
        registry.position(key(&registry, "shadow.cascades"), Address::Common),
        Some(Position::Default { derived: false })
    );
}

#[test]
fn six_sources_from_the_weakest_to_the_strongest() {
    let probe = names();
    let mut project = file(
        &probe,
        FileLayer::Project,
        PROJECT_FILE,
        &[("shadow.softness", SettingValue::Float(0.25))],
    );
    project.platform_order = Some(vec![name_key("big")]);
    let platform = file(
        &probe,
        FileLayer::Platform(name_key("big")),
        "settings/platforms/big.toml",
        &[("shadow.softness", SettingValue::Float(0.375))],
    );
    let user = file(
        &probe,
        FileLayer::User,
        "settings.json",
        &[("shadow.softness", SettingValue::Float(0.625))],
    );
    let mut second = builder(HostProfile::Development);
    for parsed in [project, platform, user] {
        second.add_source_file(parsed);
    }
    let mut registry = freeze(second);
    let softness = key(&registry, "shadow.softness");
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.625)
    );
    assert_eq!(
        registry
            .position(softness, Address::Common)
            .map(|position| position.source()),
        Some(Source::User)
    );
    // The session beats them all; clearing it shows what was under.
    assert!(write(&mut registry, "shadow.softness", SettingValue::Float(0.75)).is_ok());
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.75)
    );
    let clear = |what| {
        SettingsEntry::Clear(ClearRequest {
            what,
            source: Source::Session,
        })
    };
    run(
        &mut registry,
        vec![clear(ClearWhat::One(SettingTarget::Name(Box::from(
            "shadow.softness",
        ))))],
        0,
    );
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.625)
    );
    run(
        &mut registry,
        vec![SettingsEntry::Clear(ClearRequest {
            what: ClearWhat::All,
            source: Source::User,
        })],
        0,
    );
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.375)
    );
    assert_eq!(
        registry
            .position(softness, Address::Common)
            .map(|position| position.source()),
        Some(Source::Platform)
    );
}

#[test]
fn source_list_shows_what_comes_back() {
    let probe = names();
    let project = file(
        &probe,
        FileLayer::Project,
        PROJECT_FILE,
        &[("shadow.softness", SettingValue::Float(0.25))],
    );
    let mut second = builder(HostProfile::Development);
    second.add_source_file(project);
    let mut registry = freeze(second);
    assert!(write(&mut registry, "shadow.softness", SettingValue::Float(0.75)).is_ok());
    let Some(provenance) = registry.provenance(key(&registry, "shadow.softness"), Address::Common)
    else {
        panic!("a provenance");
    };
    let [row] = provenance.rows.as_slice() else {
        panic!("one row for a global setting");
    };
    assert_eq!(row.effective, SettingValue::Float(0.75));
    let sources: Vec<Source> = row
        .candidates
        .iter()
        .map(|candidate| candidate.position.source())
        .collect();
    assert_eq!(
        sources,
        [Source::Session, Source::Project, Source::Declared]
    );
    assert_eq!(
        row.candidates
            .iter()
            .map(|candidate| candidate.masked)
            .collect::<Vec<_>>(),
        [false, true, true]
    );
    let Some(back) = &row.would_return else {
        panic!("something comes back");
    };
    assert_eq!(
        (back.position.source(), &back.value),
        (Source::Project, &SettingValue::Float(0.25))
    );
}

#[test]
fn same_inputs_same_result() {
    let probe = names();
    let make = |reverse: bool| {
        let mut project = file(
            &probe,
            FileLayer::Project,
            PROJECT_FILE,
            &[("shadow.softness", SettingValue::Float(0.25))],
        );
        project.platform_order = Some(vec![name_key("a"), name_key("b")]);
        let mut files = vec![
            project,
            file(
                &probe,
                FileLayer::Platform(name_key("a")),
                "settings/platforms/a.toml",
                &[
                    ("shadow.softness", SettingValue::Float(0.375)),
                    ("frame.time_scale", SettingValue::Float(2.0)),
                ],
            ),
            file(
                &probe,
                FileLayer::Platform(name_key("b")),
                "settings/platforms/b.toml",
                &[("shadow.softness", SettingValue::Float(0.5))],
            ),
            shadow_profiles(&probe),
        ];
        if reverse {
            files.reverse();
        }
        let mut second = builder(HostProfile::Development);
        for parsed in files {
            second.add_source_file(parsed);
        }
        freeze(second)
    };
    let (first, second) = (make(false), make(true));
    assert_eq!(first.len(), second.len());
    for at in 0..first.len() {
        let Ok(number) = u32::try_from(at) else {
            continue;
        };
        let key = t3dd_settings::SettingKey(number);
        assert_eq!(
            first.effective(key, Address::Common),
            second.effective(key, Address::Common),
            "{}",
            first.name(key)
        );
        assert_eq!(
            first.position(key, Address::Common),
            second.position(key, Address::Common),
            "{}",
            first.name(key)
        );
    }
    assert_eq!(value(&first, "shadow.softness"), SettingValue::Float(0.5));
}

#[test]
fn platform_order_is_written_order() {
    let probe = names();
    let make = |order: [&str; 2]| {
        let mut project = ParsedSettingsFile::new(file_origin(FileLayer::Project, PROJECT_FILE));
        project.platform_order = Some(order.iter().map(|platform| name_key(platform)).collect());
        let mut second = builder(HostProfile::Development);
        second.add_source_file(project);
        second.add_source_file(file(
            &probe,
            FileLayer::Platform(name_key("a")),
            "a.toml",
            &[("shadow.softness", SettingValue::Float(0.25))],
        ));
        second.add_source_file(file(
            &probe,
            FileLayer::Platform(name_key("b")),
            "b.toml",
            &[("shadow.softness", SettingValue::Float(0.75))],
        ));
        freeze(second)
    };
    assert_eq!(
        value(&make(["a", "b"]), "shadow.softness"),
        SettingValue::Float(0.75)
    );
    assert_eq!(
        value(&make(["b", "a"]), "shadow.softness"),
        SettingValue::Float(0.25)
    );
}

#[test]
fn a_platform_applies_when_its_conditions_hold() {
    let probe = names();
    let mut project = ParsedSettingsFile::new(file_origin(FileLayer::Project, PROJECT_FILE));
    project.platform_order = Some(vec![name_key("small")]);
    let mut small = file(
        &probe,
        FileLayer::Platform(name_key("small")),
        "small.toml",
        &[("shadow.softness", SettingValue::Float(0.25))],
    );
    small.conditions = vec![FileCondition {
        fact: Box::from(t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES),
        test: ConditionTest::Within {
            min: None,
            max: Some(8.0 * 1_073_741_824.0),
        },
        at: position(0),
    }];
    let make = |bytes: u64| {
        let mut second = builder(HostProfile::Development);
        second.add_source_file(project.clone());
        second.add_source_file(small.clone());
        second.add_facts(memory_facts(bytes));
        freeze(second)
    };
    assert_eq!(
        value(&make(4 << 30), "shadow.softness"),
        SettingValue::Float(0.25)
    );
    assert_eq!(
        value(&make(64 << 30), "shadow.softness"),
        SettingValue::Float(0.5)
    );
}

#[test]
fn name_only_platform_reported() {
    // A platform whose conditions only name a machine (its model) is said at the freeze, by
    // its name; one that describes the machine (its memory) is not.
    let probe = names();
    let mut project = ParsedSettingsFile::new(file_origin(FileLayer::Project, PROJECT_FILE));
    project.platform_order = Some(vec![name_key("named"), name_key("described")]);
    let platform = |name: &str, fact: &str, test: ConditionTest| {
        let mut parsed = file(
            &probe,
            FileLayer::Platform(name_key(name)),
            &format!("{name}.toml"),
            &[("shadow.softness", SettingValue::Float(0.25))],
        );
        parsed.conditions = vec![FileCondition {
            fact: Box::from(fact),
            test,
            at: position(0),
        }];
        parsed
    };
    let mut second = builder(HostProfile::Development);
    second.add_source_file(project);
    second.add_source_file(platform(
        "named",
        t3dd_settings::fact_names::CPU_MODEL,
        ConditionTest::Equals(FactValue::Text(Box::from("a chip"))),
    ));
    second.add_source_file(platform(
        "described",
        t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES,
        ConditionTest::Within {
            min: Some(1.0),
            max: None,
        },
    ));
    let (_, report) = frozen(second);
    let named: Vec<&str> = report
        .notes
        .iter()
        .filter(|note| note.code == codes::warnings::PLATFORM_MATCHES_BY_NAME_ONLY)
        .map(|note| &*note.message)
        .collect();
    assert_eq!(named, ["named"]);
}

#[test]
fn profiles_follow_their_selectors() {
    let (mut registry, notes) = with_profiles(|_| Vec::new());
    assert!(notes.is_empty(), "{notes:?}");
    // The default of `render.level` is `high`: its profile chooses `high` for the shadows,
    // whose parent `mid` gives the softness.
    assert_eq!(
        value(&registry, "render.shadow_budget"),
        SettingValue::Name(interned("high"))
    );
    assert_eq!(
        value(&registry, "shadow.cascades"),
        SettingValue::Unsigned(8)
    );
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.5)
    );
    // The player chooses the low level: the group follows.
    assert!(
        write(
            &mut registry,
            "render.level",
            SettingValue::Name(interned("low"))
        )
        .is_ok()
    );
    assert_eq!(
        value(&registry, "render.shadow_budget"),
        SettingValue::Name(interned("low"))
    );
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.125)
    );
    assert_eq!(
        value(&registry, "shadow.cascades"),
        SettingValue::Unsigned(2)
    );
    // A group raised on its own keeps its choice over the level.
    assert!(
        write(
            &mut registry,
            "render.shadow_budget",
            SettingValue::Name(interned("mid"))
        )
        .is_ok()
    );
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.5)
    );
    assert_eq!(
        value(&registry, "shadow.cascades"),
        SettingValue::Unsigned(4)
    );
    // A profile that does not exist is refused.
    let refused = write(
        &mut registry,
        "render.shadow_budget",
        SettingValue::Name(interned("ultra")),
    );
    assert!(
        matches!(refused, Err(t3dd_settings::Refusal::ProfileUnknown)),
        "{refused:?}"
    );
}

#[test]
fn selecting_level_keeps_direct_values() {
    let (mut registry, _) = with_profiles(|probe| {
        vec![file(
            probe,
            FileLayer::Project,
            PROJECT_FILE,
            &[
                ("shadow.softness", SettingValue::Float(0.25)),
                ("render.shadow_budget", SettingValue::Name(interned("low"))),
            ],
        )]
    });
    // The project chooses `low`: its cascades apply; a value posed by hand in the project
    // beats the softness of the profile chosen there.
    assert_eq!(
        value(&registry, "shadow.cascades"),
        SettingValue::Unsigned(2)
    );
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.25)
    );
    assert_eq!(
        registry
            .position(key(&registry, "shadow.softness"), Address::Common)
            .map(|position| position.source()),
        Some(Source::Project)
    );
    // A level chosen by the player, in a stronger source, beats it.
    let user = write_in(
        Source::User,
        "render.shadow_budget",
        EntryValue::Value(SettingValue::Name(interned("low"))),
    );
    run(&mut registry, vec![user], 0);
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.125)
    );
    let position = registry.position(key(&registry, "shadow.softness"), Address::Common);
    assert_eq!(
        position,
        Some(Position::Profile {
            source: Source::User,
            selector: key(&registry, "render.shadow_budget")
        })
    );
    // A value by hand in the same source beats the level chosen there.
    let user = write_in(
        Source::User,
        "shadow.softness",
        EntryValue::Value(SettingValue::Float(0.875)),
    );
    run(&mut registry, vec![user], 0);
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.875)
    );
}

#[test]
fn profile_writes_outside_group_refused() {
    let (registry, notes) = with_profiles(|probe| {
        let mut parsed = ParsedSettingsFile::new(file_origin(
            FileLayer::ProjectProfiles,
            "settings/profiles/wrong.toml",
        ));
        parsed.profiles = vec![profile(
            probe,
            "render.shadow_budget",
            "wide",
            None,
            &[
                ("frame.time_scale", SettingValue::Float(2.0)),
                ("shadow.softness", SettingValue::Float(0.25)),
            ],
        )];
        vec![parsed]
    });
    assert!(
        notes
            .iter()
            .any(|note| note.code == codes::PROFILE_OUTSIDE_GROUP)
    );
    // The value of its group stays in the profile.
    let mut registry = registry;
    assert!(
        write(
            &mut registry,
            "render.shadow_budget",
            SettingValue::Name(interned("wide"))
        )
        .is_ok()
    );
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.25)
    );
    assert_eq!(
        value(&registry, "frame.time_scale"),
        SettingValue::Float(1.0)
    );
}

#[test]
fn profile_cycle_refused() {
    let (_, notes) = with_profiles(|probe| {
        let mut parsed = ParsedSettingsFile::new(file_origin(
            FileLayer::ProjectProfiles,
            "settings/profiles/cycle.toml",
        ));
        parsed.profiles = vec![
            profile(probe, "render.shadow_budget", "one", Some("two"), &[]),
            profile(probe, "render.shadow_budget", "two", Some("one"), &[]),
        ];
        vec![parsed]
    });
    assert!(
        notes.iter().any(|note| note.code == codes::PROFILE_CYCLE),
        "{notes:?}"
    );
}

#[test]
fn profile_unknown_parent_refused() {
    let (_, notes) = with_profiles(|probe| {
        let mut parsed = ParsedSettingsFile::new(file_origin(
            FileLayer::ProjectProfiles,
            "settings/profiles/orphan.toml",
        ));
        parsed.profiles = vec![profile(
            probe,
            "render.shadow_budget",
            "orphan",
            Some("nowhere"),
            &[],
        )];
        vec![parsed]
    });
    assert!(
        notes.iter().any(|note| note.code == codes::PROFILE_UNKNOWN),
        "{notes:?}"
    );
}

#[test]
fn profile_too_deep_refused() {
    let (_, notes) = with_profiles(|probe| {
        let mut parsed = ParsedSettingsFile::new(file_origin(
            FileLayer::ProjectProfiles,
            "settings/profiles/deep.toml",
        ));
        let names = ["d0", "d1", "d2", "d3", "d4", "d5", "d6", "d7", "d8", "d9"];
        parsed.profiles = names
            .iter()
            .enumerate()
            .map(|(at, profile_name)| {
                profile(
                    probe,
                    "render.shadow_budget",
                    profile_name,
                    names.get(at + 1).copied(),
                    &[],
                )
            })
            .collect();
        vec![parsed]
    });
    assert!(
        notes
            .iter()
            .any(|note| note.code == codes::PROFILE_TOO_DEEP),
        "{notes:?}"
    );
}

#[test]
fn project_profile_replaces_the_engine_one() {
    let (registry, notes) = with_profiles(|probe| {
        let mut parsed = ParsedSettingsFile::new(file_origin(
            FileLayer::ProjectProfiles,
            "settings/profiles/shadow.toml",
        ));
        parsed.profiles = vec![profile(
            probe,
            "render.shadow_budget",
            "high",
            None,
            &[("shadow.softness", SettingValue::Float(0.875))],
        )];
        vec![parsed]
    });
    assert!(
        notes
            .iter()
            .any(|note| note.code == codes::warnings::PROFILE_REPLACED),
        "{notes:?}"
    );
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.875)
    );
}

#[test]
fn profile_overlap_refused_unless_ordered() {
    let free = |probe: &DeclIndex, after: bool| {
        let mut parsed = ParsedSettingsFile::new(file_origin(
            FileLayer::ProjectProfiles,
            "settings/profiles/free.toml",
        ));
        let mut demo = profile(
            probe,
            "render.demo",
            "demo",
            None,
            &[("frame.time_scale", SettingValue::Float(0.5))],
        );
        if after {
            demo.after = vec![name_key("bench")];
        }
        let bench = profile(
            probe,
            "render.bench",
            "bench",
            None,
            &[("frame.time_scale", SettingValue::Float(4.0))],
        );
        parsed.profiles = vec![demo, bench];
        parsed
    };
    let (_, notes) = with_profiles(|probe| vec![free(probe, false)]);
    assert!(
        notes.iter().any(|note| note.code == codes::PROFILE_OVERLAP),
        "{notes:?}"
    );
    let (mut registry, notes) = with_profiles(|probe| vec![free(probe, true)]);
    assert!(
        !notes.iter().any(|note| note.code == codes::PROFILE_OVERLAP),
        "{notes:?}"
    );
    assert!(write(&mut registry, "render.bench", SettingValue::Bool(true)).is_ok());
    assert_eq!(
        value(&registry, "frame.time_scale"),
        SettingValue::Float(4.0)
    );
    // `demo` comes after `bench`: on the setting both set, it wins.
    assert!(write(&mut registry, "render.demo", SettingValue::Bool(true)).is_ok());
    assert_eq!(
        value(&registry, "frame.time_scale"),
        SettingValue::Float(0.5)
    );
    assert!(write(&mut registry, "render.demo", SettingValue::Bool(false)).is_ok());
    assert_eq!(
        value(&registry, "frame.time_scale"),
        SettingValue::Float(4.0)
    );
}

/// A registry with one platform that applies and bounds the cascades and the softness.
fn limited(policy_refuse: bool) -> SettingsRegistry {
    limited_with(policy_refuse, |_, _| {}).0
}

/// A registry with one platform that bounds the cascades and the softness, the policy
/// `refuse` in the project or not, and what `more` adds; its notes of the freeze.
fn limited_with(
    policy_refuse: bool,
    more: impl FnOnce(&DeclIndex, &mut SettingsBuilder),
) -> (SettingsRegistry, Vec<Note>) {
    let probe = names();
    let mut project = ParsedSettingsFile::new(file_origin(FileLayer::Project, PROJECT_FILE));
    project.platform_order = Some(vec![name_key("handheld")]);
    if policy_refuse {
        project.values.push(entry(
            &probe,
            t3dd_settings::RegistrySettings::PROFILE_LIMIT_POLICY_NAME,
            SettingValue::Choice(1),
            0,
        ));
    }
    let mut platform = ParsedSettingsFile::new(file_origin(
        FileLayer::Platform(name_key("handheld")),
        "settings/platforms/handheld.toml",
    ));
    platform.limits = vec![
        FileLimit {
            key: key(&probe, "shadow.cascades"),
            min: None,
            max: Some(SettingValue::Unsigned(3)),
            at: position(6),
        },
        FileLimit {
            key: key(&probe, "shadow.softness"),
            min: Some(SettingValue::Float(0.25)),
            max: None,
            at: position(7),
        },
    ];
    let mut second = builder(HostProfile::Development);
    second.add_source_file(shadow_profiles(&probe));
    second.add_source_file(project);
    second.add_source_file(platform);
    more(&probe, &mut second);
    let (registry, report) = frozen(second);
    (registry, report.notes)
}

#[test]
fn beyond_device_limit_refused_names_file() {
    let mut registry = limited(false);
    let refused = write(&mut registry, "shadow.cascades", SettingValue::Unsigned(5));
    let Err(t3dd_settings::Refusal::BeyondDeviceLimit {
        max,
        origin: LimitOrigin::Platform { at, .. },
        ..
    }) = refused
    else {
        panic!("refused beyond the limit: {refused:?}");
    };
    assert_eq!((max, at.line), (Some(SettingValue::Unsigned(3)), 7));
    assert!(write(&mut registry, "shadow.cascades", SettingValue::Unsigned(2)).is_ok());
}

#[test]
fn profile_value_clamped_with_warning() {
    let (registry, notes) = limited_with(false, |_, _| {});
    // The profile `high` gives 8 cascades; the device bounds them at 3, and says so.
    assert_eq!(
        value(&registry, "shadow.cascades"),
        SettingValue::Unsigned(3)
    );
    let cascades = key(&registry, "shadow.cascades");
    assert!(
        notes
            .iter()
            .any(|note| note.code == codes::warnings::CLAMPED && note.key == Some(cascades)),
        "{notes:?}"
    );
    let Some(provenance) = registry.provenance(cascades, Address::Common) else {
        panic!("a provenance");
    };
    assert!(!provenance.rows.is_empty());
    assert!(provenance.rows.iter().all(|row| row.clamped));
    // With the policy `refuse`, the value of the profile does not apply: the default does.
    let registry = limited(true);
    assert_eq!(
        value(&registry, "shadow.cascades"),
        SettingValue::Unsigned(3)
    );
    let position = registry.position(key(&registry, "shadow.cascades"), Address::Common);
    assert_eq!(position, Some(Position::Default { derived: false }));
}

#[test]
fn reload_of_a_file_applies_without_restart() {
    let mut registry = freeze(builder(HostProfile::Development));
    let index = registry.decl_index().clone();
    let parsed = file(
        &index,
        FileLayer::Project,
        PROJECT_FILE,
        &[("shadow.softness", SettingValue::Float(0.25))],
    );
    let (replies, version, _) = run(
        &mut registry,
        vec![SettingsEntry::SwapSource(prepared(parsed))],
        0,
    );
    assert!(
        matches!(&replies[..], [ReplyOutcome::Swapped(swap)] if swap.changed == 1 && swap.errors.is_empty())
    );
    assert!(version.is_some());
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.25)
    );
}

#[test]
fn file_value_refused_by_its_set_check() {
    // The check of the throttle wants the release under the slowdown. A file that sets both,
    // the release past the slowdown: its line is refused at its place, the next source (the
    // default) decides; the other line applies.
    let probe = names();
    let lines = [
        ("task.throttle.slowdown_factor", SettingValue::Float(2.0)),
        ("task.throttle.release_factor", SettingValue::Float(3.0)),
    ];
    let mut start = builder(HostProfile::Development);
    start.add_source_file(file(&probe, FileLayer::Project, PROJECT_FILE, &lines));
    let (mut registry, report) = frozen(start);
    let refused: Vec<(&str, t3dd_base::ErrorCode, u32)> = report
        .file_errors
        .iter()
        .map(|(path, _, error)| (&**path, error.code, error.at.line))
        .collect();
    assert_eq!(refused, [(PROJECT_FILE, codes::INVALID_COMBINATION, 2)]);
    assert_eq!(
        value(&registry, "task.throttle.slowdown_factor"),
        SettingValue::Float(2.0)
    );
    assert_eq!(
        value(&registry, "task.throttle.release_factor"),
        SettingValue::Float(1.1)
    );
    // The same file read again while the registry runs: refused the same, at its place.
    let index = registry.decl_index().clone();
    let again = file(&index, FileLayer::Project, PROJECT_FILE, &lines);
    assert_eq!(
        swap_in(&mut registry, again),
        [(codes::INVALID_COMBINATION, 2)]
    );
    assert_eq!(
        value(&registry, "task.throttle.release_factor"),
        SettingValue::Float(1.1)
    );
    // Two lines that hold together pass, judged together.
    let together = file(
        &index,
        FileLayer::Project,
        PROJECT_FILE,
        &[
            ("task.throttle.slowdown_factor", SettingValue::Float(10.0)),
            ("task.throttle.release_factor", SettingValue::Float(5.0)),
        ],
    );
    assert_eq!(swap_in(&mut registry, together), []);
    assert_eq!(
        value(&registry, "task.throttle.release_factor"),
        SettingValue::Float(5.0)
    );
}

#[test]
fn profile_value_refused_by_its_set_check() {
    // The free profile `bench` asks a release past the slowdown: off, it gives nothing and
    // nothing is judged; turned on by the session, the choice is the cause and is refused
    // (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    // point 47 (a), (b)): the write answers the refusal, which names the selector, its profile, the
    // settings in cause and why; the selector stays off, and the value stays in its profile.
    let probe = names();
    let mut parsed = ParsedSettingsFile::new(file_origin(
        FileLayer::ProjectProfiles,
        "settings/profiles/bench.toml",
    ));
    parsed.profiles = vec![profile(
        &probe,
        "render.bench",
        "bench",
        None,
        &[("task.throttle.release_factor", SettingValue::Float(5.0))],
    )];
    let mut start = builder(HostProfile::Development);
    start.add_source_file(parsed);
    let (mut registry, report) = frozen(start);
    assert!(report.file_errors.is_empty(), "{:?}", report.file_errors);
    assert!(
        !report
            .notes
            .iter()
            .any(|note| note.code == codes::INVALID_COMBINATION),
        "{:?}",
        report.notes
    );
    let (replies, _, out) = run(
        &mut registry,
        vec![crate::set("render.bench", SettingValue::Bool(true))],
        0,
    );
    let (path, error) = crate::the_one_line_judged(&replies);
    // The line of a write is in no file.
    assert_eq!(path, "");
    assert_eq!(error.code, codes::INVALID_COMBINATION);
    for said in [
        "render.bench: the free profile bench it chooses breaks the check of task.throttle",
        "the release factor must stay under the slowdown factor",
        "in cause: task.throttle.slowdown_factor from default, \
         task.throttle.release_factor from the free profile bench",
    ] {
        assert!(error.message.contains(said), "{said}: {}", error.message);
    }
    assert!(
        !out.notes
            .iter()
            .any(|note| note.code == codes::INVALID_COMBINATION),
        "{:?}",
        out.notes
    );
    assert_eq!(value(&registry, "render.bench"), SettingValue::Bool(false));
    assert_eq!(
        value(&registry, "task.throttle.release_factor"),
        SettingValue::Float(1.1)
    );
    // The profile keeps its value: with a slowdown of 10, the choice passes and gives it.
    let (replies, _, _) = run(
        &mut registry,
        vec![
            crate::set("task.throttle.slowdown_factor", SettingValue::Float(10.0)),
            crate::set("render.bench", SettingValue::Bool(true)),
        ],
        0,
    );
    assert!(
        replies
            .iter()
            .all(|reply| matches!(reply, ReplyOutcome::Written(Ok(_)))),
        "{replies:?}"
    );
    assert_eq!(
        value(&registry, "task.throttle.release_factor"),
        SettingValue::Float(5.0)
    );
}

#[test]
fn command_line_beats_reloaded_file() {
    // The command line writes into the session: a file of the project read again later gives
    // its value below it, and the value of the command line stays.
    let mut start = builder(HostProfile::Development);
    start.add_command_line(&[t3dd_settings::CommandLineSetting {
        target: Box::from("shadow.softness"),
        value: EntryValue::Value(SettingValue::Float(0.75)),
        argument: 0,
    }]);
    let mut registry = freeze(start);
    let index = registry.decl_index().clone();
    let parsed = file(
        &index,
        FileLayer::Project,
        PROJECT_FILE,
        &[("shadow.softness", SettingValue::Float(0.25))],
    );
    // The file is taken whole: no line of it refused.
    assert_eq!(swap_in(&mut registry, parsed), []);
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.75)
    );
    // The session cleared, the value of the file read again shows.
    run(
        &mut registry,
        vec![SettingsEntry::Clear(ClearRequest {
            what: ClearWhat::One(SettingTarget::Name(Box::from("shadow.softness"))),
            source: Source::Session,
        })],
        0,
    );
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.25)
    );
}

/// A file of the project with the free profile `bench`, which asks 8 cascades.
fn bench_profile(probe: &DeclIndex) -> ParsedSettingsFile {
    let mut parsed = ParsedSettingsFile::new(file_origin(
        FileLayer::ProjectProfiles,
        "settings/profiles/bench.toml",
    ));
    parsed.profiles = vec![profile(
        probe,
        "render.bench",
        "bench",
        None,
        &[("shadow.cascades", SettingValue::Unsigned(8))],
    )];
    parsed
}

#[test]
fn a_free_profile_refused_lets_the_group_profile_give() {
    let (mut registry, _) = limited_with(true, |probe, second| {
        second.add_source_file(bench_profile(probe));
    });
    run(
        &mut registry,
        vec![
            crate::set("render.bench", SettingValue::Bool(true)),
            crate::set("render.shadow_budget", SettingValue::Name(interned("low"))),
        ],
        0,
    );
    // `bench` asks 8 cascades, beyond the device: under `refuse` it is passed over, and the
    // profile `low` of the group, chosen in the same source, gives its 2.
    let cascades = key(&registry, "shadow.cascades");
    assert_eq!(
        value(&registry, "shadow.cascades"),
        SettingValue::Unsigned(2)
    );
    let budget = key(&registry, "render.shadow_budget");
    assert_eq!(
        registry.position(cascades, Address::Common),
        Some(Position::Profile {
            source: Source::Session,
            selector: budget
        })
    );
    // The provenance shows both profiles.
    let Some(provenance) = registry.provenance(cascades, Address::Common) else {
        panic!("a provenance");
    };
    let profiles = provenance.rows[0]
        .candidates
        .iter()
        .filter(|candidate| matches!(candidate.position, Position::Profile { .. }))
        .count();
    assert!(profiles >= 2, "{provenance:?}");
}

#[test]
fn what_comes_back_is_what_the_resolution_admits() {
    let (mut registry, _) = limited_with(true, |probe, second| {
        second.add_source_file(bench_profile(probe));
    });
    run(
        &mut registry,
        vec![
            crate::set("render.bench", SettingValue::Bool(true)),
            crate::set("shadow.cascades", SettingValue::Unsigned(2)),
        ],
        0,
    );
    let cascades = key(&registry, "shadow.cascades");
    let Some(provenance) = registry.provenance(cascades, Address::Common) else {
        panic!("a provenance");
    };
    // Under the session value, `bench` is beyond the device and refused: what would come
    // back is the next position the resolution takes, never `bench`.
    let Some(back) = &provenance.rows[0].would_return else {
        panic!("something comes back");
    };
    assert_eq!(
        back.position,
        Position::Default { derived: false },
        "{back:?}"
    );
}

#[test]
fn the_command_line_chooses_a_profile_at_the_start() {
    let probe = names();
    let mut second = builder(HostProfile::Development);
    second.add_source_file(bench_profile(&probe));
    second.add_command_line(&[t3dd_settings::CommandLineSetting {
        target: Box::from("render.bench"),
        value: EntryValue::Value(SettingValue::Bool(true)),
        argument: 1,
    }]);
    let registry = freeze(second);
    assert_eq!(
        value(&registry, "shadow.cascades"),
        SettingValue::Unsigned(8)
    );
}

#[test]
fn the_command_line_sets_the_policy_of_the_limits() {
    let (registry, _) = limited_with(false, |_, second| {
        second.add_command_line(&[t3dd_settings::CommandLineSetting {
            target: Box::from(t3dd_settings::RegistrySettings::PROFILE_LIMIT_POLICY_NAME),
            value: EntryValue::Value(SettingValue::Choice(1)),
            argument: 1,
        }]);
    });
    // Under `refuse`, the 8 cascades of `high` are passed over: the default gives them.
    assert_eq!(
        registry.position(key(&registry, "shadow.cascades"), Address::Common),
        Some(Position::Default { derived: false })
    );
}

#[test]
fn lines_moved_only_update_the_places() {
    let (mut registry, _) = with_profiles(|_| Vec::new());
    let probe = names();
    let held = t3dd_settings::prepare_source(
        &t3dd_settings::SourceSnapshot::default(),
        shadow_profiles(&probe),
    )
    .snapshot;
    let mut moved = shadow_profiles(&probe);
    for def in &mut moved.profiles {
        def.at.line += 10;
        for entry in &mut def.values {
            entry.at.line += 10;
        }
    }
    let mut prepared = t3dd_settings::prepare_source(&held, moved);
    assert!(prepared.moved && !prepared.shape_changed && prepared.changed.is_empty());
    // Without its shape compiled off the frame, the swap says so and keeps the profiles.
    let origin_of_winner = |registry: &SettingsRegistry| {
        registry
            .provenance(key(registry, "shadow.cascades"), Address::Common)
            .and_then(|provenance| {
                provenance.rows[0]
                    .candidates
                    .iter()
                    .find(|candidate| !candidate.masked)
                    .map(|candidate| {
                        (
                            candidate.position,
                            candidate.value.clone(),
                            candidate.origin,
                        )
                    })
            })
    };
    let before = origin_of_winner(&registry);
    let (replies, _, _) = run(
        &mut registry,
        vec![SettingsEntry::SwapSource(Box::new(prepared.clone()))],
        0,
    );
    assert!(matches!(
        &replies[..],
        [ReplyOutcome::Swapped(swap)]
            if swap.errors.iter().any(|error| error.code == codes::SHAPE_NOT_COMPILED)
    ));
    assert_eq!(origin_of_winner(&registry), before);
    // Compiled by the task that reads the files: the places are read again.
    registry
        .profile_compiler()
        .compile(&mut prepared, registry.registry_settings());
    assert!(prepared.shape.is_some());
    let (replies, version, out) = run(
        &mut registry,
        vec![SettingsEntry::SwapSource(Box::new(prepared))],
        0,
    );
    assert!(
        matches!(&replies[..], [ReplyOutcome::Swapped(swap)] if swap.changed == 0 && swap.errors.is_empty())
    );
    assert!(version.is_none() && out.notes.is_empty());
    // The provenance gives the new place of the value of the profile.
    let Some(provenance) = registry.provenance(key(&registry, "shadow.cascades"), Address::Common)
    else {
        panic!("a provenance");
    };
    let row = &provenance.rows[0];
    let Some(winner) = row.candidates.iter().find(|candidate| !candidate.masked) else {
        panic!("a position wins");
    };
    assert!(
        matches!(winner.origin, t3dd_settings::ValueOrigin::File(at) if at.line > 10),
        "{winner:?}"
    );
}

#[test]
fn the_depth_of_profiles_given_at_each_compilation_applies() {
    let (mut registry, _) = with_profiles(|_| Vec::new());
    let probe = names();
    let mut compiler = registry.profile_compiler();
    // A chain of three profiles: within the depth of 8, beyond a depth of 1.
    let chain = |depth_one: bool| {
        let mut parsed = ParsedSettingsFile::new(file_origin(
            FileLayer::ProjectProfiles,
            "settings/profiles/chain.toml",
        ));
        parsed.profiles = vec![
            profile(&probe, "render.shadow_budget", "c0", Some("c1"), &[]),
            profile(&probe, "render.shadow_budget", "c1", Some("c2"), &[]),
            profile(
                &probe,
                "render.shadow_budget",
                "c2",
                None,
                &[(
                    "shadow.softness",
                    SettingValue::Float(if depth_one { 0.25 } else { 0.75 }),
                )],
            ),
        ];
        parsed
    };
    let mut held = t3dd_settings::SourceSnapshot::default();
    let compiled_notes = |registry: &mut SettingsRegistry,
                          compiler: &mut t3dd_settings::ProfileCompiler,
                          held: &mut t3dd_settings::SourceSnapshot,
                          depth_one: bool| {
        let mut prepared = t3dd_settings::prepare_source(held, chain(depth_one));
        compiler.compile(&mut prepared, registry.registry_settings());
        *held = prepared.snapshot.clone();
        let notes: Vec<_> = prepared
            .shape
            .as_ref()
            .map(|shape| shape.notes().to_vec())
            .unwrap_or_default();
        run(
            registry,
            vec![SettingsEntry::SwapSource(Box::new(prepared))],
            0,
        );
        notes
    };
    let notes = compiled_notes(&mut registry, &mut compiler, &mut held, false);
    assert!(
        !notes
            .iter()
            .any(|note| note.code == codes::PROFILE_TOO_DEEP),
        "{notes:?}"
    );
    // The file of the project lowers the depth: the next compilation reads it.
    let project = file(
        &probe,
        FileLayer::Project,
        PROJECT_FILE,
        &[(
            t3dd_settings::RegistrySettings::MAX_PROFILE_DEPTH_NAME,
            SettingValue::Unsigned(1),
        )],
    );
    let mut project =
        t3dd_settings::prepare_source(&t3dd_settings::SourceSnapshot::default(), project);
    compiler.compile(&mut project, registry.registry_settings());
    run(
        &mut registry,
        vec![SettingsEntry::SwapSource(Box::new(project))],
        0,
    );
    assert_eq!(
        value(
            &registry,
            t3dd_settings::RegistrySettings::MAX_PROFILE_DEPTH_NAME
        ),
        SettingValue::Unsigned(1)
    );
    // It takes effect once the files of settings reload.
    let reload = SettingsEntry::Reloaded(t3dd_settings::Reloaded {
        target: t3dd_settings::ReloadTarget::Resource("settings_files"),
        module: None,
        track: None,
    });
    run(&mut registry, vec![reload], 0);
    assert_eq!(registry.registry_settings().max_profile_depth, 1);
    let notes = compiled_notes(&mut registry, &mut compiler, &mut held, true);
    assert!(
        notes
            .iter()
            .any(|note| note.code == codes::PROFILE_TOO_DEEP),
        "{notes:?}"
    );
}

#[test]
fn limits_that_only_moved_resolve_nothing_again() {
    let (mut registry, _) = limited_with(false, |_, _| {});
    let probe = names();
    let platform = |shift: u32| {
        let mut parsed = ParsedSettingsFile::new(file_origin(
            FileLayer::Platform(name_key("handheld")),
            "settings/platforms/handheld.toml",
        ));
        parsed.limits = vec![
            FileLimit {
                key: key(&probe, "shadow.cascades"),
                min: None,
                max: Some(SettingValue::Unsigned(3)),
                at: position(6 + usize::try_from(shift).unwrap_or_default()),
            },
            FileLimit {
                key: key(&probe, "shadow.softness"),
                min: Some(SettingValue::Float(0.25)),
                max: None,
                at: position(7 + usize::try_from(shift).unwrap_or_default()),
            },
        ];
        parsed
    };
    let held =
        t3dd_settings::prepare_source(&t3dd_settings::SourceSnapshot::default(), platform(0))
            .snapshot;
    // An empty line inserted above the limits: read again, nothing resolves again.
    let mut prepared = t3dd_settings::prepare_source(&held, platform(1));
    assert!(prepared.moved && !prepared.shape_changed);
    registry
        .profile_compiler()
        .compile(&mut prepared, registry.registry_settings());
    let (_, version, out) = run(
        &mut registry,
        vec![SettingsEntry::SwapSource(Box::new(prepared))],
        0,
    );
    assert!(
        version.is_none() && out.events.is_empty(),
        "{:?}",
        out.events
    );
    let refused = write(&mut registry, "shadow.cascades", SettingValue::Unsigned(5));
    let Err(t3dd_settings::Refusal::BeyondDeviceLimit {
        origin: LimitOrigin::Platform { at, .. },
        ..
    }) = refused
    else {
        panic!("refused beyond the limit: {refused:?}");
    };
    assert_eq!(at.line, 8);
}

#[test]
fn an_argument_for_an_output_beyond_the_device_fails_the_freeze() {
    let probe = names();
    let mut project = ParsedSettingsFile::new(file_origin(FileLayer::Project, PROJECT_FILE));
    project.platform_order = Some(vec![name_key("handheld")]);
    let mut platform = ParsedSettingsFile::new(file_origin(
        FileLayer::Platform(name_key("handheld")),
        "settings/platforms/handheld.toml",
    ));
    platform.limits = vec![FileLimit {
        key: key(&probe, "frame.output.rate_hz"),
        min: None,
        max: Some(SettingValue::Rate(t3dd_base::Rate::new_const(60, 1))),
        at: position(2),
    }];
    let mut second = builder(HostProfile::Development);
    second.add_source_file(project);
    second.add_source_file(platform);
    // An argument for an output not born yet: checked at the end of the freeze too.
    second.add_command_line(&[t3dd_settings::CommandLineSetting {
        target: Box::from("frame.output.rate_hz@output:wall"),
        value: EntryValue::Value(SettingValue::Unsigned(120)),
        argument: 4,
    }]);
    let Err(t3dd_settings::SettingsError::CommandLine {
        argument, refusal, ..
    }) = second.freeze()
    else {
        panic!("an output beyond the device is refused at the start");
    };
    assert_eq!(argument, 4);
    assert!(
        matches!(*refusal, t3dd_settings::Refusal::BeyondDeviceLimit { .. }),
        "{refusal:?}"
    );
}

#[test]
fn a_second_file_of_the_project_is_set_aside_with_a_note() {
    let probe = names();
    let first = file(
        &probe,
        FileLayer::Project,
        "settings/a.toml",
        &[("shadow.softness", SettingValue::Float(0.25))],
    );
    let second = file(
        &probe,
        FileLayer::Project,
        "settings/b.toml",
        &[("shadow.softness", SettingValue::Float(0.75))],
    );
    let mut builder = builder(HostProfile::Development);
    // Added in the reverse order: the order of the paths decides, not the order of the calls.
    builder.add_source_file(second);
    builder.add_source_file(first);
    let (registry, report) = frozen(builder);
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.25)
    );
    let set_aside: Vec<&Note> = report
        .notes
        .iter()
        .filter(|note| note.code == codes::FILE_INVALID)
        .collect();
    assert_eq!(set_aside.len(), 1, "{:?}", report.notes);
    assert!(set_aside[0].message.contains("settings/b.toml"));
}

#[test]
fn a_limit_given_twice_in_one_file_is_an_error_and_the_first_holds() {
    let probe = names();
    let mut platform = ParsedSettingsFile::new(file_origin(
        FileLayer::Platform(name_key("handheld")),
        "settings/platforms/handheld.toml",
    ));
    let cascades = key(&probe, "shadow.cascades");
    platform.limits = vec![
        FileLimit {
            key: cascades,
            min: None,
            max: Some(SettingValue::Unsigned(3)),
            at: position(6),
        },
        FileLimit {
            key: cascades,
            min: None,
            max: Some(SettingValue::Unsigned(1)),
            at: position(7),
        },
    ];
    let prepared = prepared(platform);
    assert_eq!(prepared.snapshot.limits.len(), 1);
    assert_eq!(
        prepared.snapshot.limits[0].max,
        Some(SettingValue::Unsigned(3))
    );
    assert_eq!(prepared.errors.len(), 1, "{:?}", prepared.errors);
    assert_eq!(prepared.errors[0].code, codes::FILE_INVALID);
}

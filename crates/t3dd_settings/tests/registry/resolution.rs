//! Resolution and provenance: six sources in a fixed order, the profiles chosen in each, the
//! platforms in the order the project writes, the limits of the device.

use t3dd_base::HostProfile;
use t3dd_settings::{
    Address, ClearRequest, ClearWhat, ConditionTest, EntryValue, FactSet, FactValue, FileCondition,
    FileLayer, FileLimit, Note, ParsedSettingsFile, Position, ProfileDef, ReplyOutcome,
    SettingTarget, SettingValue, SettingsEntry, SettingsRegistry, Source, codes,
};

use crate::sets::{key as name_key, name};
use crate::{builder, entry, file, freeze, key, origin, position, prepared, run, value, write};

/// A profile of `selector`.
fn profile(
    registry: &SettingsRegistry,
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
    }
}

/// The three profiles of the shadow budget, in a file of the engine.
fn shadow_profiles(registry: &SettingsRegistry) -> ParsedSettingsFile {
    let mut parsed =
        ParsedSettingsFile::new(origin(FileLayer::EngineProfiles, "engine/shadow.toml"));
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
            &[("render.shadow_budget", SettingValue::Name(name("low")))],
        ),
        profile(
            registry,
            "render.level",
            "high",
            None,
            &[("render.shadow_budget", SettingValue::Name(name("high")))],
        ),
    ];
    parsed
}

/// A registry with the profiles of the engine and `files` of the project.
fn with_profiles(
    files: impl Fn(&SettingsRegistry) -> Vec<ParsedSettingsFile>,
) -> (SettingsRegistry, Vec<Note>) {
    // A first registry gives the keys the files name; the second takes the files.
    let probe = freeze(builder(HostProfile::Development));
    let mut second = builder(HostProfile::Development);
    second.add_source_file(shadow_profiles(&probe));
    for parsed in files(&probe) {
        second.add_source_file(parsed);
    }
    match second.freeze() {
        Ok((registry, report)) => (registry, report.notes),
        Err(error) => panic!("the registry freezes: {error}"),
    }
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
    let probe = freeze(builder(HostProfile::Development));
    let index = probe.decl_index();
    let mut project = file(
        index,
        FileLayer::Project,
        "settings/project.toml",
        &[("shadow.softness", SettingValue::Float(0.25))],
    );
    project.platform_order = Some(vec![name_key("big")]);
    let platform = file(
        index,
        FileLayer::Platform(name_key("big")),
        "settings/platforms/big.toml",
        &[("shadow.softness", SettingValue::Float(0.375))],
    );
    let user = file(
        index,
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
    let probe = freeze(builder(HostProfile::Development));
    let project = file(
        probe.decl_index(),
        FileLayer::Project,
        "settings/project.toml",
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
    let probe = freeze(builder(HostProfile::Development));
    let index = probe.decl_index();
    let make = |reverse: bool| {
        let mut project = file(
            index,
            FileLayer::Project,
            "settings/project.toml",
            &[("shadow.softness", SettingValue::Float(0.25))],
        );
        project.platform_order = Some(vec![name_key("a"), name_key("b")]);
        let mut files = vec![
            project,
            file(
                index,
                FileLayer::Platform(name_key("a")),
                "settings/platforms/a.toml",
                &[
                    ("shadow.softness", SettingValue::Float(0.375)),
                    ("frame.time_scale", SettingValue::Float(2.0)),
                ],
            ),
            file(
                index,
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
    let probe = freeze(builder(HostProfile::Development));
    let index = probe.decl_index();
    let make = |order: [&str; 2]| {
        let mut project =
            ParsedSettingsFile::new(origin(FileLayer::Project, "settings/project.toml"));
        project.platform_order = Some(order.iter().map(|platform| name_key(platform)).collect());
        let mut second = builder(HostProfile::Development);
        second.add_source_file(project);
        second.add_source_file(file(
            index,
            FileLayer::Platform(name_key("a")),
            "a.toml",
            &[("shadow.softness", SettingValue::Float(0.25))],
        ));
        second.add_source_file(file(
            index,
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
    let probe = freeze(builder(HostProfile::Development));
    let mut project = ParsedSettingsFile::new(origin(FileLayer::Project, "settings/project.toml"));
    project.platform_order = Some(vec![name_key("small")]);
    let mut small = file(
        probe.decl_index(),
        FileLayer::Platform(name_key("small")),
        "small.toml",
        &[("shadow.softness", SettingValue::Float(0.25))],
    );
    small.conditions = vec![FileCondition {
        fact: Box::from("memory.allowed_bytes"),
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
        second.add_facts(FactSet::new().with("memory.allowed_bytes", FactValue::Unsigned(bytes)));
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
fn profiles_follow_their_selectors() {
    let (mut registry, notes) = with_profiles(|_| Vec::new());
    assert!(notes.is_empty(), "{notes:?}");
    // The default of `render.level` is `high`: its profile chooses `high` for the shadows,
    // whose parent `mid` gives the softness.
    assert_eq!(
        value(&registry, "render.shadow_budget"),
        SettingValue::Name(name("high"))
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
            SettingValue::Name(name("low"))
        )
        .is_ok()
    );
    assert_eq!(
        value(&registry, "render.shadow_budget"),
        SettingValue::Name(name("low"))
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
            SettingValue::Name(name("mid"))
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
        SettingValue::Name(name("ultra")),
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
            probe.decl_index(),
            FileLayer::Project,
            "settings/project.toml",
            &[("shadow.softness", SettingValue::Float(0.25))],
        )]
    });
    // A value posed by hand in the project beats a profile chosen in the project.
    let (selected, _, _) = run(&mut registry, vec![], 0);
    assert!(selected.is_empty());
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.25)
    );
    // A level chosen by the player, in a stronger source, beats it.
    let user = SettingsEntry::Write(t3dd_settings::WriteRequest {
        target: SettingTarget::Name(Box::from("render.shadow_budget")),
        value: EntryValue::Value(SettingValue::Name(name("low"))),
        source: Source::User,
        dry_run: false,
    });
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
    let user = SettingsEntry::Write(t3dd_settings::WriteRequest {
        target: SettingTarget::Name(Box::from("shadow.softness")),
        value: EntryValue::Value(SettingValue::Float(0.875)),
        source: Source::User,
        dry_run: false,
    });
    run(&mut registry, vec![user], 0);
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.875)
    );
}

#[test]
fn profile_writes_outside_group_refused() {
    let (registry, notes) = with_profiles(|probe| {
        let mut parsed = ParsedSettingsFile::new(origin(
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
            SettingValue::Name(name("wide"))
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
        let mut parsed = ParsedSettingsFile::new(origin(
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
        let mut parsed = ParsedSettingsFile::new(origin(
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
        let mut parsed = ParsedSettingsFile::new(origin(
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
        let mut parsed = ParsedSettingsFile::new(origin(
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
    let free = |probe: &SettingsRegistry, after: bool| {
        let mut parsed = ParsedSettingsFile::new(origin(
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
    let probe = freeze(builder(HostProfile::Development));
    let mut project = ParsedSettingsFile::new(origin(FileLayer::Project, "settings/project.toml"));
    project.platform_order = Some(vec![name_key("handheld")]);
    if policy_refuse {
        project.values.push(entry(
            &probe,
            "setting.profile_limit_policy",
            SettingValue::Choice(1),
            0,
        ));
    }
    let mut platform = ParsedSettingsFile::new(origin(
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
    freeze(second)
}

#[test]
fn beyond_device_limit_refused_names_file() {
    let mut registry = limited(false);
    let refused = write(&mut registry, "shadow.cascades", SettingValue::Unsigned(5));
    let Err(t3dd_settings::Refusal::BeyondDeviceLimit { max, at, .. }) = refused else {
        panic!("refused beyond the limit: {refused:?}");
    };
    assert_eq!((max, at.line), (Some(SettingValue::Unsigned(3)), 7));
    assert!(write(&mut registry, "shadow.cascades", SettingValue::Unsigned(2)).is_ok());
}

#[test]
fn profile_value_clamped_with_warning() {
    let registry = limited(false);
    // The profile `high` gives 8 cascades; the device bounds them at 3, and says so.
    assert_eq!(
        value(&registry, "shadow.cascades"),
        SettingValue::Unsigned(3)
    );
    let Some(provenance) = registry.provenance(key(&registry, "shadow.cascades"), Address::Common)
    else {
        panic!("a provenance");
    };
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
        "settings/project.toml",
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

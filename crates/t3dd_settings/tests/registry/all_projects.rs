//! The source for all the projects of the person (shown « Global », `all_projects`) in the
//! registry (`docs/design/reglages.md`, amendment 26, points 2, 3, 5, 7 and 12): the seventh
//! source, under the project and over the default, its values then the profiles it chooses;
//! refused at the freeze and at a swap by a host that is not of development; never admitted by
//! a setting of the simulation, of the registry or of the tooling.

use t3dd_base::HostProfile;
use t3dd_reflect::Reflect;
use t3dd_settings::{
    Address, ClearRequest, ClearWhat, FactSet, FileLayer, ParsedSettingsFile, Position, SettingRef,
    SettingTarget, SettingValue, Settings, SettingsBatch, SettingsEntry, Source, SourceSnapshot,
    VersionOut, codes, prepare_source,
};

use crate::resolution::profile;
use crate::sets::SHADOW_SET;
use crate::{builder, file, file_origin, freeze, key, names, swap_in, value};
use t3dd_settings::test_support::{interned, session_write};

/// The path of the file for all the projects in the tests.
const GLOBAL: &str =
    t3dd_base::joined_text!("user:", t3dd_settings::commands::ALL_PROJECTS_FILE_PATH);
/// The path of the file of the project.
const PROJECT: &str = t3dd_base::joined_text!("project:", t3dd_settings::PROJECT_FILE);

/// The profiles of the shadow budget, in a file of the engine: `low` gives two cascades and a
/// soft edge.
fn budget_profiles(probe: &t3dd_settings::DeclIndex) -> ParsedSettingsFile {
    let mut parsed =
        ParsedSettingsFile::new(file_origin(FileLayer::EngineProfiles, "engine/shadow.toml"));
    parsed.profiles = vec![
        profile(
            probe,
            "render.shadow_budget",
            "low",
            None,
            &[
                ("shadow.cascades", SettingValue::Unsigned(2)),
                ("shadow.softness", SettingValue::Float(0.125)),
            ],
        ),
        profile(
            probe,
            "render.shadow_budget",
            "mid",
            None,
            &[("shadow.cascades", SettingValue::Unsigned(5))],
        ),
    ];
    parsed
}

/// A registry of `profile` with `files`, made by `files` from the index of the names.
fn registry_of(
    profile: HostProfile,
    files: impl Fn(&t3dd_settings::DeclIndex) -> Vec<ParsedSettingsFile>,
) -> t3dd_settings::SettingsRegistry {
    let probe = names();
    let mut second = builder(profile);
    for parsed in files(&probe) {
        second.add_source_file(parsed);
    }
    freeze(second)
}

/// The source of the position that gives `name`.
fn source_of(registry: &t3dd_settings::SettingsRegistry, name: &str) -> Option<Source> {
    registry
        .position(key(registry, name), Address::Common)
        .map(|position| position.source())
}

/// The declaration of `setting`, or the test fails.
fn declared(setting: SettingRef) -> &'static t3dd_settings::SettingDecl {
    match setting.decl() {
        Some(decl) => decl,
        None => panic!("a declaration"),
    }
}

/// The seven sources keep the order of the six, the one for all the projects between the default
/// and the project: the order is a constant (EX-22). Faults seen failing: `AllProjects` placed
/// elsewhere; two of the six swapped.
#[test]
fn the_seven_sources_keep_the_order_of_the_six() {
    assert_eq!(
        Source::ALL,
        [
            Source::Declared,
            Source::AllProjects,
            Source::Project,
            Source::Platform,
            Source::Scene,
            Source::User,
            Source::Session,
        ]
    );
    assert!(Source::ALL.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(Source::AllProjects.as_str(), "all_projects");
}

/// A value at each level: the project wins; the project taken away, the value for all the
/// projects shows; that one taken away, the default. Faults seen failing: the file for all the
/// projects ranked over the project; a removal that skips a level.
#[test]
fn all_projects_is_under_project_and_over_default() {
    let probe = names();
    let global = || {
        file(
            &probe,
            FileLayer::AllProjects,
            GLOBAL,
            &[("shadow.softness", SettingValue::Float(0.75))],
        )
    };
    let project = || {
        file(
            &probe,
            FileLayer::Project,
            PROJECT,
            &[("shadow.softness", SettingValue::Float(0.25))],
        )
    };
    let mut registry = registry_of(HostProfile::Development, |_| vec![global(), project()]);
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.25)
    );
    assert_eq!(
        source_of(&registry, "shadow.softness"),
        Some(Source::Project)
    );
    let empty_project = file(&probe, FileLayer::Project, PROJECT, &[]);
    let mut held = prepare_source(&SourceSnapshot::default(), project()).snapshot;
    crate::swap_held(&mut registry, &mut held, empty_project);
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.75)
    );
    assert_eq!(
        source_of(&registry, "shadow.softness"),
        Some(Source::AllProjects)
    );
    let mut held = prepare_source(&SourceSnapshot::default(), global()).snapshot;
    crate::swap_held(
        &mut registry,
        &mut held,
        file(&probe, FileLayer::AllProjects, GLOBAL, &[]),
    );
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.5)
    );
    assert_eq!(
        source_of(&registry, "shadow.softness"),
        Some(Source::Declared)
    );
}

/// The project beats the file for all the projects whole, profiles included: a profile the
/// project chooses gives its value even where the file for all the projects poses one
/// directly, which the provenance then shows masked. Fault seen failing: the positions of the
/// file for all the projects ranked over the profiles the project chooses.
#[test]
fn a_profile_chosen_by_the_project_beats_an_all_projects_value() {
    let registry = registry_of(HostProfile::Development, |probe| {
        vec![
            budget_profiles(probe),
            file(
                probe,
                FileLayer::AllProjects,
                GLOBAL,
                &[("shadow.softness", SettingValue::Float(0.875))],
            ),
            file(
                probe,
                FileLayer::Project,
                PROJECT,
                &[("render.shadow_budget", SettingValue::Name(interned("low")))],
            ),
        ]
    });
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.125)
    );
    let softness = key(&registry, "shadow.softness");
    assert_eq!(
        registry.position(softness, Address::Common),
        Some(Position::Profile {
            source: Source::Project,
            selector: key(&registry, "render.shadow_budget"),
        })
    );
    let Some(provenance) = registry.provenance(softness, Address::Common) else {
        panic!("a provenance");
    };
    let global = provenance.rows[0]
        .candidates
        .iter()
        .find(|candidate| candidate.position.source() == Source::AllProjects);
    assert!(
        global.is_some_and(|candidate| candidate.masked),
        "{provenance:?}"
    );
}

/// A profile the file for all the projects chooses gives its values where neither the project
/// nor a stronger source chooses nor poses; a value of the project beats it. Fault seen
/// failing: the `[select]` of the file for all the projects passed by.
#[test]
fn a_profile_chosen_in_all_projects_applies_under_the_project() {
    let registry = registry_of(HostProfile::Development, |probe| {
        vec![
            budget_profiles(probe),
            file(
                probe,
                FileLayer::AllProjects,
                GLOBAL,
                &[("render.shadow_budget", SettingValue::Name(interned("low")))],
            ),
            file(
                probe,
                FileLayer::Project,
                PROJECT,
                &[("shadow.softness", SettingValue::Float(0.25))],
            ),
        ]
    });
    assert_eq!(
        value(&registry, "shadow.cascades"),
        SettingValue::Unsigned(2)
    );
    assert_eq!(
        registry.position(key(&registry, "shadow.cascades"), Address::Common),
        Some(Position::Profile {
            source: Source::AllProjects,
            selector: key(&registry, "render.shadow_budget"),
        })
    );
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.25)
    );
}

/// A headless host or a shipped game given a file for all the projects refuses its freeze,
/// with the code of the source absent and the profile named: nothing of it is posed. Fault
/// seen failing: the check of the freeze taken out, its value posed.
#[test]
fn the_freeze_refuses_an_all_projects_source_outside_development() {
    let probe = names();
    for profile in [HostProfile::Headless, HostProfile::ShippedGame] {
        let mut second = builder(profile);
        second.add_source_file(file(
            &probe,
            FileLayer::AllProjects,
            GLOBAL,
            &[("shadow.softness", SettingValue::Float(0.75))],
        ));
        match second.freeze() {
            Ok(_) => panic!("{profile}: the freeze refuses the file for all the projects"),
            Err(error) => {
                assert_eq!(error.code(), Some(codes::ALL_PROJECTS_ABSENT));
                assert!(error.to_string().contains(profile.as_str()), "{error}");
            }
        }
    }
}

/// A source of the file for all the projects handed after the freeze of a headless host is
/// not swapped in: refused, nothing changed. Fault seen failing: the check of the swap taken
/// out, its value posed.
#[test]
fn the_swap_refuses_an_all_projects_source_outside_development() {
    let probe = names();
    let mut registry = freeze(builder(HostProfile::Headless));
    let errors = swap_in(
        &mut registry,
        file(
            &probe,
            FileLayer::AllProjects,
            GLOBAL,
            &[("shadow.softness", SettingValue::Float(0.75))],
        ),
    );
    assert_eq!(errors, [(codes::ALL_PROJECTS_ABSENT, 1)]);
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.5)
    );
}

/// A setting of the simulation, per world, as the derivation declares it: it admits the project,
/// never the file for all the projects.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gravity.settings", version = 1, default)]
#[settings(domain = "gravity", group = none)]
pub struct GravitySettings {
    /// Whether the worlds fall.
    #[setting(default = true, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, session", writer = author, simulation)]
    pub on: bool,
}

/// A line of a setting of the simulation in the file for all the projects is refused at its
/// place, the rest of the file posed. Fault seen failing: the rule of the derivation giving the
/// simulation setting the source `all_projects`.
#[test]
fn simulation_setting_refuses_all_projects() {
    assert!(
        !declared(GravitySettings::ON)
            .sources
            .contains(Source::AllProjects)
    );
    let mut second = builder(HostProfile::Development);
    if let Err(error) = second.add_set(t3dd_base::ModuleName("gravity"), GravitySettings::DECL) {
        panic!("the gravity is declared: {error}");
    }
    let probe = second.decl_index().clone();
    second.add_source_file(file(
        &probe,
        FileLayer::AllProjects,
        GLOBAL,
        &[
            ("shadow.softness", SettingValue::Float(0.75)),
            ("gravity.on", SettingValue::Bool(false)),
        ],
    ));
    let (registry, report) = match second.freeze() {
        Ok(frozen) => frozen,
        Err(error) => panic!("the registry freezes: {error}"),
    };
    let refused: Vec<_> = report
        .file_errors
        .iter()
        .map(|(path, _, error)| (&**path, error.code, error.at.line))
        .collect();
    assert_eq!(refused, [(GLOBAL, codes::SOURCE_NOT_ALLOWED, 2)]);
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.75)
    );
    assert_eq!(value(&registry, "gravity.on"), SettingValue::Bool(true));
}

/// Preferences of the editor, of the look of the controls, and a setting of a module, as the
/// derivation declares them.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "editor.ruler_settings", version = 1, default)]
#[settings(domain = "editor.ruler", group = none)]
pub struct RulerSettings {
    /// Whether the ruler shows.
    #[setting(default = true, machine = none, origin = "reasoning: a test",
              sources = "user, session", writer = player)]
    pub shown: bool,
}

/// The look of the controls.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "controls.look.test_settings", version = 1, default)]
#[settings(domain = "controls.look", group = none)]
pub struct LookSettings {
    /// Whether the corners are round.
    #[setting(default = true, machine = none, origin = "reasoning: a test",
              sources = "user, session", writer = player)]
    pub round: bool,
}

/// A setting of a module, and one of the tooling.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "fog.settings", version = 1, default)]
#[settings(domain = "fog", group = none)]
pub struct FogSettings {
    /// Whether the fog shows.
    #[setting(default = true, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub shown: bool,
}

/// A setting of the tooling.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "dev.check_settings", version = 1, default)]
#[settings(domain = "dev.check", group = none)]
pub struct CheckSettings {
    /// Whether the check runs.
    #[setting(default = true, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub on: bool,
}

/// The rule of the derivation: a setting that admits the project admits the file for all the
/// projects, and so do the preferences of the editor (`editor.*`, `controls.look.*`), which
/// admit no project. Fault seen failing: one of the three left without it.
#[test]
fn the_default_rule_admits_all_projects_where_project_is() {
    for decl in [
        declared(FogSettings::SHOWN),
        declared(RulerSettings::SHOWN),
        declared(LookSettings::ROUND),
    ] {
        assert!(
            decl.sources.contains(Source::AllProjects),
            "{}: {}",
            decl.name,
            decl.sources
        );
    }
}

/// The settings of the registry itself and those of the tooling never admit the file for all
/// the projects, those that admit the project included: the cap of every list stays of the
/// project alone (amendment 25), and the schema does not publish it for them. Fault seen
/// failing: the rule of the derivation touching them.
#[test]
fn the_registry_and_tooling_settings_never_admit_all_projects() {
    use t3dd_settings::commands::FileSettings;
    for decl in [
        declared(t3dd_settings::RegistrySettings::MAX_LIST_ITEMS),
        declared(FileSettings::FILE_MAX_BYTES),
        declared(FileSettings::STRICT_FILES),
        declared(FileSettings::ALL_PROJECTS_FILE),
        declared(CheckSettings::ON),
    ] {
        assert!(
            !decl.sources.contains(Source::AllProjects),
            "{}: {}",
            decl.name,
            decl.sources
        );
    }
    assert!(
        declared(CheckSettings::ON)
            .sources
            .contains(Source::Project)
    );
}

/// A bound of the reading of the files written in the file for all the projects is refused at
/// its place, and the bounds before the freeze stay those of the default: the file of a person
/// never decides how the files are read. Fault seen failing: the value before the freeze taking
/// the line of the file for all the projects.
#[test]
fn the_reading_bounds_never_come_from_the_all_projects_file() {
    let mut start = builder(HostProfile::Development);
    if let Err(error) = t3dd_settings::commands::declare_sets(&mut start) {
        panic!("the sets of the files: {error}");
    }
    let probe = start.decl_index().clone();
    let global = file(
        &probe,
        FileLayer::AllProjects,
        GLOBAL,
        &[(
            t3dd_settings::commands::FileSettings::FILE_MAX_BYTES_NAME,
            SettingValue::Unsigned(1 << 20),
        )],
    );
    let before = t3dd_settings::value_before_freeze(
        &probe,
        core::slice::from_ref(&global),
        &[],
        &FactSet::new(),
        t3dd_settings::commands::FileSettings::FILE_MAX_BYTES_NAME,
    );
    assert_eq!(
        before,
        Some(SettingValue::Unsigned(u64::from(
            t3dd_settings::commands::FileSettings::FILE_MAX_BYTES_DEFAULT
        )))
    );
    start.add_source_file(global);
    let (_, report) = match start.freeze() {
        Ok(frozen) => frozen,
        Err(error) => panic!("the registry freezes: {error}"),
    };
    assert!(
        report
            .file_errors
            .iter()
            .any(|(path, _, error)| &**path == GLOBAL
                && error.code == codes::SOURCE_NOT_ALLOWED
                && error.at.line == 1),
        "{:?}",
        report.file_errors
    );
}

/// A resolution that walks down to the positions of the file for all the projects, its value
/// and the profile it chooses, allocates nothing in a steady state: a value of the session
/// written then cleared, over and over. Fault seen failing: an allocation in the walk.
#[test]
fn a_resolution_through_the_fourteen_positions_allocates_nothing() {
    let mut registry = registry_of(HostProfile::Development, |probe| {
        vec![
            budget_profiles(probe),
            file(
                probe,
                FileLayer::AllProjects,
                GLOBAL,
                &[
                    ("shadow.softness", SettingValue::Float(0.875)),
                    ("render.shadow_budget", SettingValue::Name(interned("low"))),
                ],
            ),
        ]
    });
    let softness = SettingRef {
        set: &SHADOW_SET,
        field: t3dd_settings::FieldIndex(2),
    };
    let cascades = SettingRef {
        set: &SHADOW_SET,
        field: t3dd_settings::FieldIndex(1),
    };
    let clear = |reference| {
        SettingsEntry::Clear(ClearRequest {
            what: ClearWhat::One(SettingTarget::Ref(reference, Address::Common)),
            source: Source::Session,
        })
    };
    let mut batch = SettingsBatch::new();
    let mut out = VersionOut::new();
    for round in 0..32_u64 {
        let value = f64::from(u8::try_from(round % 4).unwrap_or_default()) / 8.0;
        batch.push(
            round,
            session_write(softness, Address::Common, SettingValue::Float(value)),
        );
        batch.push(
            round,
            session_write(cascades, Address::Common, SettingValue::Unsigned(7)),
        );
        batch.push(round, clear(softness));
        batch.push(round, clear(cascades));
        let mut version = None;
        let task = allocation_counter::measure(|| {
            version = registry.apply_batch(&mut batch, &mut out);
        });
        if let Some(version) = version {
            batch.give_back_version(version);
        }
        out.free_released();
        if round >= 4 {
            assert_eq!(
                (task.count_total, task.count_current),
                (0, 0),
                "round {round}: the task allocates and frees nothing"
            );
        }
    }
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.875)
    );
    assert_eq!(
        value(&registry, "shadow.cascades"),
        SettingValue::Unsigned(2)
    );
}

/// A set written by hand that gives a setting of the simulation the source for all the projects:
/// the rule of the derivation holds at the freeze too.
static WIND_SET: t3dd_settings::SettingSetDecl = t3dd_settings::SettingSetDecl {
    domain: "wind",
    type_name: "wind.settings",
    group: t3dd_settings::GroupName::None,
    settings: &[t3dd_settings::SettingDecl {
        scope: t3dd_settings::Scope::Track,
        simulation: true,
        ..crate::sets::base("wind.gust", &[0])
    }],
    new_default: |_| Box::new(GravitySettings { on: true }),
    check: None,
    outweighs: None,
};

/// A declaration written by hand that gives a setting of the simulation the source for all the
/// projects is refused when its set is added, the code `setting.source_not_allowed`. Fault seen
/// failing: the rule held by the derivation alone, the set added.
#[test]
fn a_hand_written_simulation_setting_never_takes_all_projects() {
    let mut start = builder(HostProfile::Development);
    match start.add_set(t3dd_base::ModuleName("wind"), &WIND_SET) {
        Ok(()) => panic!("the set is refused"),
        Err(error) => {
            assert_eq!(error.code(), Some(codes::SOURCE_NOT_ALLOWED));
            assert!(error.to_string().contains("wind.gust"), "{error}");
        }
    }
}

/// A set written by hand whose setting takes the file for all the projects alone.
static ALONE_SET: t3dd_settings::SettingSetDecl = t3dd_settings::SettingSetDecl {
    domain: "alone",
    type_name: "alone.settings",
    group: t3dd_settings::GroupName::None,
    settings: &[t3dd_settings::SettingDecl {
        sources: t3dd_settings::SourceSet::of(&[Source::AllProjects]),
        ..crate::sets::base("alone.gust", &[0])
    }],
    new_default: |_| Box::new(GravitySettings { on: true }),
    check: None,
    outweighs: None,
};

/// A declaration written by hand whose one source is the file for all the projects is refused
/// when its set is added: a shipped game, the CI and a server would never read a value of it.
/// Fault seen failing: the rule held by the derivation alone, the set added.
#[test]
fn a_hand_written_setting_never_takes_all_projects_alone() {
    let mut start = builder(HostProfile::Development);
    match start.add_set(t3dd_base::ModuleName("alone"), &ALONE_SET) {
        Ok(()) => panic!("the set is refused"),
        Err(error) => {
            assert_eq!(error.code(), Some(codes::SOURCE_NOT_ALLOWED));
            assert!(error.to_string().contains("alone.gust"), "{error}");
        }
    }
}

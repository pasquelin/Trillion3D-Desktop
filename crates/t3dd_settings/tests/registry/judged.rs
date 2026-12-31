//! The judgment of a set with a check, on its resolved structure
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md`
//! §3.8, step 7;
//! `001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
//! points 35, 38 and 40): the lines of a file judged together in the context of the file, a line
//! the session masks judging nothing, the line that leaves chosen among the settings the refusal
//! names, the source that arrives first, then the strongest, the last written in it; and every
//! change that touches such a set judged: a source that arrives, changes, loses a line or goes, a
//! platform that starts or stops applying, a selector that changes its profile, a birth.

use t3dd_base::{HostProfile, ModuleName, TrackId};
use t3dd_reflect::{FieldDesc, NumericRange, Reflect, Unit};
use t3dd_settings::PROJECT_FILE;
use t3dd_settings::{
    Address, CombinationError, DeclIndex, FieldIndex, FileLayer, GroupName, ParsedSettingsFile,
    ProfileDef, ReplyOutcome, Scope, SettingDecl, SettingSetDecl, SettingSetValue, SettingValue,
    Settings, SettingsBuilder, SettingsEntry, SettingsRegistry, Source, SourceSet, SourceSnapshot,
    VersionOut, codes, prepare_source,
};

use crate::sets::{base, settings_set};
use crate::{
    builder, file, file_at, file_origin, freeze, frozen, frozen_refusing, in_world, key,
    noted_refusals, position, prepared, refusals, run, set, swap_errors, swap_held, swap_in,
    swap_refused, under, value,
};
use t3dd_base::test_support::name_key;
use t3dd_settings::test_support::{interned, memory_facts, user_profile};

/// The two float bounds of a pair, its first two fields, ordered.
fn ordered(
    set: &dyn SettingSetValue,
    names: &'static [&'static str],
) -> Result<(), CombinationError> {
    under(
        set.read(FieldIndex(0)).as_float(),
        set.read(FieldIndex(1)).as_float(),
        names,
    )
}

/// The check of the pair of the levels of rendering.
fn pair_ordered(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    ordered(set, &["pair.low", "pair.high"])
}

/// The check of the pair per world.
fn lane_ordered(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    ordered(set, &["lane.low", "lane.high"])
}

/// A pair of bounds in the group of the levels of rendering, or per world.
#[derive(Clone, Debug, PartialEq)]
pub struct PairSettings {
    pub low: f64,
    pub high: f64,
}

impl Default for PairSettings {
    fn default() -> Self {
        Self {
            low: 1.0,
            high: 2.0,
        }
    }
}

const PAIR_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<f64>("low")
        .with_range(NumericRange::Float {
            min: 0.0,
            max: 50.0,
        })
        .with_unit(Unit::Ratio),
    FieldDesc::of::<f64>("high")
        .with_range(NumericRange::Float {
            min: 0.0,
            max: 50.0,
        })
        .with_unit(Unit::Ratio),
];

/// The pair the levels of rendering set.
pub static PAIR_SET: SettingSetDecl = SettingSetDecl {
    domain: "pair",
    type_name: "pair.settings",
    group: GroupName::Named("render_level"),
    settings: &[base("pair.low", &[0]), base("pair.high", &[1])],
    new_default: |_| Box::new(PairSettings::default()),
    check: Some(pair_ordered),
    outweighs: None,
};

settings_set!(PairSettings, PAIR_SET, "pair.settings", PAIR_FIELDS, [
    0 => low,
    1 => high,
]);

/// The same pair, per world.
#[derive(Clone, Debug, PartialEq)]
pub struct LaneSettings {
    pub low: f64,
    pub high: f64,
}

impl Default for LaneSettings {
    fn default() -> Self {
        let PairSettings { low, high } = PairSettings::default();
        Self { low, high }
    }
}

/// What a world's pair is written by: its scene, the project, the session.
const LANE_SOURCES: SourceSet = SourceSet::of(&[Source::Project, Source::Scene, Source::Session]);

/// The pair per world.
pub static LANE_SET: SettingSetDecl = SettingSetDecl {
    domain: "lane",
    type_name: "lane.settings",
    group: GroupName::None,
    settings: &[
        SettingDecl {
            scope: Scope::Track,
            sources: LANE_SOURCES,
            ..base("lane.low", &[0])
        },
        SettingDecl {
            scope: Scope::Track,
            sources: LANE_SOURCES,
            ..base("lane.high", &[1])
        },
    ],
    new_default: |_| Box::new(LaneSettings::default()),
    check: Some(lane_ordered),
    outweighs: None,
};

settings_set!(LaneSettings, LANE_SET, "lane.settings", PAIR_FIELDS, [
    0 => low,
    1 => high,
]);

/// A builder with every test set, and the two pairs.
fn judged_builder() -> SettingsBuilder {
    let mut start = builder(HostProfile::Development);
    for (module, set) in [("pair", &PAIR_SET), ("lane", &LANE_SET)] {
        if let Err(error) = start.add_set(ModuleName(module), set) {
            panic!("the set of {module} is declared: {error}");
        }
    }
    start
}

/// The index of the names of `judged_builder`.
fn judged_names() -> DeclIndex {
    judged_builder().decl_index().clone()
}

/// Swaps in a file of the project with `lines`; its errors.
fn swap_project(
    registry: &mut SettingsRegistry,
    lines: &[(&str, SettingValue)],
) -> Vec<(t3dd_base::ErrorCode, u32)> {
    let parsed = file(
        registry.decl_index(),
        FileLayer::Project,
        PROJECT_FILE,
        lines,
    );
    swap_in(registry, parsed)
}

/// The throttle, by its two factors.
const SLOWDOWN: &str = "task.throttle.slowdown_factor";
const RELEASE: &str = "task.throttle.release_factor";

#[test]
fn a_coherent_file_in_the_unfavourable_order_passes() {
    // The release comes before the slowdown it stays under: judged together, both pass, at
    // the freeze as while the registry runs, over a former version that held them lower.
    let probe = judged_names();
    let lines = [
        (RELEASE, SettingValue::Float(2.5)),
        (SLOWDOWN, SettingValue::Float(3.0)),
    ];
    let mut start = judged_builder();
    start.add_source_file(file(&probe, FileLayer::Project, PROJECT_FILE, &lines));
    let (mut registry, report) = frozen(start);
    assert!(report.file_errors.is_empty(), "{:?}", report.file_errors);
    let lower = [
        (SLOWDOWN, SettingValue::Float(2.0)),
        (RELEASE, SettingValue::Float(1.5)),
    ];
    assert_eq!(swap_project(&mut registry, &lower), []);
    assert_eq!(swap_project(&mut registry, &lines), []);
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(2.5));
    assert_eq!(value(&registry, SLOWDOWN), SettingValue::Float(3.0));
}

#[test]
fn a_line_the_session_masks_judges_nothing() {
    // The session holds the slowdown at 4: the file's slowdown of 2 gives nothing, and its
    // release of 3, under the slowdown in effect, passes; at the freeze too.
    let probe = judged_names();
    let lines = [
        (SLOWDOWN, SettingValue::Float(2.0)),
        (RELEASE, SettingValue::Float(3.0)),
    ];
    let mut start = judged_builder();
    start.add_command_line(&[t3dd_settings::CommandLineSetting {
        target: Box::from(SLOWDOWN),
        value: t3dd_settings::EntryValue::Value(SettingValue::Float(4.0)),
        argument: 0,
    }]);
    start.add_source_file(file(&probe, FileLayer::Project, PROJECT_FILE, &lines));
    let (mut registry, report) = frozen(start);
    assert!(report.file_errors.is_empty(), "{:?}", report.file_errors);
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(3.0));
    // Read again while the registry runs, under a value of the session written then.
    run(
        &mut registry,
        vec![set(SLOWDOWN, SettingValue::Float(4.5))],
        0,
    );
    assert_eq!(swap_project(&mut registry, &lines), []);
    assert_eq!(value(&registry, SLOWDOWN), SettingValue::Float(4.5));
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(3.0));
}

#[test]
fn a_combination_a_removed_line_leaves_false_is_refused() {
    // The former version held the slowdown at 5; the new one poses only a release of 4: the
    // slowdown goes back to its default, under 4, and the release is refused at its line.
    let mut registry = freeze(judged_builder());
    // Each version compared to the one before, as the reader of the files prepares it.
    let mut held = SourceSnapshot::default();
    assert_eq!(
        swap_after(
            &mut registry,
            &mut held,
            PROJECT,
            &[(SLOWDOWN, SettingValue::Float(5.0))]
        ),
        []
    );
    assert_eq!(
        swap_after(
            &mut registry,
            &mut held,
            PROJECT,
            &[(RELEASE, SettingValue::Float(4.0))]
        ),
        [(codes::INVALID_COMBINATION, 1)]
    );
    assert_eq!(value(&registry, SLOWDOWN), SettingValue::Float(1.25));
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(1.1));
}

/// A profile of `selector` with `values`, each on its own line.
fn level_profile(probe: &DeclIndex, profile: &str, values: &[(&str, SettingValue)]) -> ProfileDef {
    crate::resolution::profile(probe, "render.level", profile, None, values)
}

#[test]
fn a_profile_not_chosen_keeps_its_coherent_values() {
    // `ultra` is not the level chosen (`high` is): judged where its selector would choose it,
    // with its own values together, it keeps both, and gives them once chosen.
    let probe = judged_names();
    let mut parsed =
        ParsedSettingsFile::new(file_origin(FileLayer::EngineProfiles, "engine/levels.toml"));
    parsed.profiles = vec![
        level_profile(
            &probe,
            "high",
            &[
                ("pair.low", SettingValue::Float(1.2)),
                ("pair.high", SettingValue::Float(1.5)),
            ],
        ),
        level_profile(
            &probe,
            "ultra",
            &[
                ("pair.low", SettingValue::Float(5.0)),
                ("pair.high", SettingValue::Float(6.0)),
            ],
        ),
    ];
    let mut start = judged_builder();
    start.add_source_file(parsed);
    let (mut registry, report) = frozen(start);
    let refused: Vec<&str> = report
        .notes
        .iter()
        .filter(|note| note.code == codes::INVALID_COMBINATION)
        .map(|note| &*note.message)
        .collect();
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(value(&registry, "pair.low"), SettingValue::Float(1.2));
    run(
        &mut registry,
        vec![set("render.level", SettingValue::Name(interned("ultra")))],
        0,
    );
    assert_eq!(value(&registry, "pair.low"), SettingValue::Float(5.0));
    assert_eq!(value(&registry, "pair.high"), SettingValue::Float(6.0));
}

/// A file of the scene of `track` with `lines`.
fn scene(probe: &DeclIndex, track: TrackId, lines: &[(&str, SettingValue)]) -> ParsedSettingsFile {
    file(probe, FileLayer::Scene(track), "scenes/main.toml", lines)
}

#[test]
fn a_line_of_a_scene_is_judged_in_its_world() {
    // The world `main` holds a high bound of 5 of its own: its scene's low bound of 4 passes,
    // judged in that world and not against the common high bound of 2; a low bound of 6
    // does not.
    let mut registry = freeze(judged_builder());
    let probe = registry.decl_index().clone();
    let main = TrackId::MAIN;
    registry.track_born(main, Some(name_key("main")), None);
    run(
        &mut registry,
        vec![set("lane.high@main", SettingValue::Float(5.0))],
        0,
    );
    let swap = |registry: &mut SettingsRegistry, lines: &[(&str, SettingValue)]| {
        swap_in(registry, scene(&probe, main, lines))
    };
    assert_eq!(
        swap(&mut registry, &[("lane.low", SettingValue::Float(4.0))]),
        []
    );
    assert_eq!(
        in_world(&registry, "lane.low", "main"),
        SettingValue::Float(4.0)
    );
    assert_eq!(
        swap(&mut registry, &[("lane.low", SettingValue::Float(6.0))]),
        [(codes::INVALID_COMBINATION, 1)]
    );
    assert_eq!(
        in_world(&registry, "lane.low", "main"),
        SettingValue::Float(1.0)
    );
    // A world born with its scene: its lines judged together, in that world.
    let second = TrackId::from_raw(1);
    let born = scene(
        &probe,
        second,
        &[
            ("lane.low", SettingValue::Float(2.5)),
            ("lane.high", SettingValue::Float(3.0)),
        ],
    );
    registry.track_born(second, Some(name_key("second")), Some(*prepared(born)));
    assert_eq!(
        in_world(&registry, "lane.low", "second"),
        SettingValue::Float(2.5)
    );
    assert_eq!(
        in_world(&registry, "lane.high", "second"),
        SettingValue::Float(3.0)
    );
}

// ----- the rule of `194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 40

/// Three counts and two constraints: the low under the high, the middle a power of two.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "trio.settings", version = 1, default)]
#[settings(domain = "trio", group = none, check = trio_valid)]
pub struct TrioSettings {
    /// The low bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player)]
    pub low: u32,
    /// The middle, a power of two.
    #[reflect(range(1..=64), unit = "none")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player)]
    pub mid: u32,
    /// The high bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 8, machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player)]
    pub high: u32,
}

/// The two constraints of the trio, each naming its own settings.
fn trio_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let read = |setting: t3dd_settings::SettingRef| set.read(setting.field).as_unsigned();
    let (low, mid, high) = (
        read(TrioSettings::LOW),
        read(TrioSettings::MID),
        read(TrioSettings::HIGH),
    );
    under(low, high, &["trio.low", "trio.high"])?;
    match mid {
        Some(mid) if !mid.is_power_of_two() => Err(CombinationError {
            settings: &["trio.mid"],
            reason: "the middle must be a power of two",
        }),
        _ => Ok(()),
    }
}

/// A set whose defaults break its own check: a fault of its declaration.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "flawed.settings", version = 1, default)]
#[settings(domain = "flawed", group = none, check = flawed_valid)]
pub struct FlawedSettings {
    /// The low bound, above the high one by default.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 5, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub low: u32,
    /// The high bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub high: u32,
    /// A field the check does not name.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 0, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub other: u32,
}

/// The check of the flawed set.
fn flawed_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(FlawedSettings::LOW.field).as_unsigned(),
        set.read(FlawedSettings::HIGH.field).as_unsigned(),
        &["flawed.low", "flawed.high"],
    )
}

/// A pair per user profile.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "seat.settings", version = 1, default)]
#[settings(domain = "seat", group = none, check = seat_valid)]
pub struct SeatSettings {
    /// The low bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test", scope = user,
              sources = "user, session", writer = player)]
    pub low: u32,
    /// The high bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test", scope = user,
              sources = "user, session", writer = player)]
    pub high: u32,
}

/// The check of the pair per user profile.
fn seat_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(SeatSettings::LOW.field).as_unsigned(),
        set.read(SeatSettings::HIGH.field).as_unsigned(),
        &["seat.low", "seat.high"],
    )
}

/// The kinds of the gates, a setting per key.
const GATE_KINDS: &str = "gate_kinds";

/// The names of the kinds of the gates.
const GATE_KEYS: [&str; 2] = ["sun", "spot"];

/// A level per kind of gate, per world, under a cap.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gate.settings", version = 1, default)]
#[settings(domain = "gate", group = none, check = gate_valid)]
pub struct GateSettings {
    /// A level per kind.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = player, keys = "gate_kinds")]
    pub level: t3dd_settings::KeyedSetting<u32>,
    /// The cap of every level.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = player)]
    pub cap: u32,
}

/// Every level under the cap.
fn gate_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let cap = set.read(GateSettings::CAP.field).as_unsigned();
    let over = (0..GATE_KEYS.len()).any(|slot| {
        set.read_keyed(GateSettings::LEVEL.field, slot)
            .as_unsigned()
            .zip(cap)
            .is_some_and(|(level, cap)| level > cap)
    });
    if over {
        return Err(CombinationError {
            settings: &["gate.level.*", "gate.cap"],
            reason: "every level stays under the cap",
        });
    }
    Ok(())
}

/// A builder with every test set, the two pairs, the trio, the pair per user and the gates.
fn rule_builder() -> SettingsBuilder {
    let mut start = judged_builder();
    start.declare_keys(
        GATE_KINDS,
        &GATE_KEYS
            .map(name_key)
            .map(t3dd_settings::DeclaredKey::from),
    );
    for (module, set) in [
        ("trio", TrioSettings::DECL),
        ("seat", SeatSettings::DECL),
        ("gate", GateSettings::DECL),
    ] {
        if let Err(error) = start.add_set(ModuleName(module), set) {
            panic!("the set of {module} is declared: {error}");
        }
    }
    start
}

/// The index of the names of `rule_builder`, built once for every test.
fn rule_names() -> &'static DeclIndex {
    static NAMES: std::sync::LazyLock<DeclIndex> =
        std::sync::LazyLock::new(|| rule_builder().decl_index().clone());
    &NAMES
}

/// A swap of `layer` at `path` compared to `held`, the version before, which it then holds.
fn swap_after(
    registry: &mut SettingsRegistry,
    held: &mut SourceSnapshot,
    (layer, path): (FileLayer, &str),
    lines: &[(&str, SettingValue)],
) -> Vec<(t3dd_base::ErrorCode, u32)> {
    let parsed = file(registry.decl_index(), layer, path, lines);
    swap_errors(&swap_held(registry, held, parsed))
}

/// The project, compared to the version before.
const PROJECT: (FileLayer, &str) = (FileLayer::Project, PROJECT_FILE);

#[test]
fn an_unchanged_line_refused_after_another_goes() {
    // Version 1 holds both lines; version 2 drops the slowdown and keeps the release as it
    // was: the release, unchanged, is refused and no longer counts.
    let mut registry = freeze(rule_builder());
    let mut held = SourceSnapshot::default();
    let both = [
        (SLOWDOWN, SettingValue::Float(5.0)),
        (RELEASE, SettingValue::Float(4.0)),
    ];
    assert_eq!(swap_after(&mut registry, &mut held, PROJECT, &both), []);
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(4.0));
    assert_eq!(
        swap_after(
            &mut registry,
            &mut held,
            PROJECT,
            &[(RELEASE, SettingValue::Float(4.0))]
        ),
        [(codes::INVALID_COMBINATION, 1)]
    );
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(1.1));
    assert_eq!(value(&registry, SLOWDOWN), SettingValue::Float(1.25));
    // The same for a scene of a world.
    let main = TrackId::MAIN;
    registry.track_born(main, Some(name_key("main")), None);
    let mut scene_held = SourceSnapshot::default();
    let place = (FileLayer::Scene(main), "scenes/main.toml");
    let lines = [
        ("lane.high", SettingValue::Float(5.0)),
        ("lane.low", SettingValue::Float(4.0)),
    ];
    assert_eq!(
        swap_after(&mut registry, &mut scene_held, place, &lines),
        []
    );
    assert_eq!(
        swap_after(
            &mut registry,
            &mut scene_held,
            place,
            &[("lane.low", SettingValue::Float(4.0))]
        ),
        [(codes::INVALID_COMBINATION, 1)]
    );
    assert_eq!(
        in_world(&registry, "lane.low", "main"),
        SettingValue::Float(1.0)
    );
}

#[test]
fn faulty_lines_against_the_order_of_keys() {
    // The release comes first, the slowdown under it second: the last written leaves, the
    // slowdown, never the line of the greater key; the same at the freeze and while the
    // registry runs, for the project and for the file of the player.
    let lines = [
        (RELEASE, SettingValue::Float(1.2)),
        (SLOWDOWN, SettingValue::Float(1.15)),
    ];
    for (layer, path) in [PROJECT, (FileLayer::User, "settings.json")] {
        let mut start = rule_builder();
        start.add_source_file(file(rule_names(), layer, path, &lines));
        let mut registry = frozen_refusing(start, (path, 2));
        assert_eq!(value(&registry, SLOWDOWN), SettingValue::Float(1.25));
        assert_eq!(value(&registry, RELEASE), SettingValue::Float(1.2));
        let mut held = SourceSnapshot::default();
        assert_eq!(
            swap_after(&mut registry, &mut held, (layer, path), &lines),
            [(codes::INVALID_COMBINATION, 2)]
        );
        assert_eq!(value(&registry, SLOWDOWN), SettingValue::Float(1.25));
        assert_eq!(value(&registry, RELEASE), SettingValue::Float(1.2));
    }
}

#[test]
fn only_a_named_line_goes() {
    // (a) The check of the throttle names the release and the slowdown: the workers, written
    // last, stay.
    let mut registry = freeze(rule_builder());
    let mut held = SourceSnapshot::default();
    let throttle = [
        (SLOWDOWN, SettingValue::Float(2.0)),
        (RELEASE, SettingValue::Float(3.0)),
        ("task.service_workers", SettingValue::Unsigned(4)),
    ];
    assert_eq!(
        swap_after(&mut registry, &mut held, PROJECT, &throttle),
        [(codes::INVALID_COMBINATION, 2)]
    );
    assert_eq!(
        value(&registry, "task.service_workers"),
        SettingValue::Unsigned(4)
    );
    assert_eq!(value(&registry, SLOWDOWN), SettingValue::Float(2.0));
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(1.1));
    // (b) Two constraints: the middle, not a power of two, leaves; the high bound written
    // after it is right, and stays.
    let trio = [
        ("trio.low", SettingValue::Unsigned(1)),
        ("trio.mid", SettingValue::Unsigned(48)),
        ("trio.high", SettingValue::Unsigned(5)),
    ];
    assert_eq!(
        swap_after(&mut registry, &mut held, PROJECT, &trio),
        [(codes::INVALID_COMBINATION, 2)]
    );
    assert_eq!(value(&registry, "trio.mid"), SettingValue::Unsigned(4));
    assert_eq!(value(&registry, "trio.high"), SettingValue::Unsigned(5));
    // (c) The defaults alone break the check: the line of a field it does not name stays,
    // and the freeze says the fault of the declaration.
    let mut start = rule_builder();
    if let Err(error) = start.add_set(ModuleName("flawed"), FlawedSettings::DECL) {
        panic!("the flawed set is declared: {error}");
    }
    let probe = start.decl_index().clone();
    start.add_source_file(file(
        &probe,
        FileLayer::Project,
        PROJECT_FILE,
        &[("flawed.other", SettingValue::Unsigned(3))],
    ));
    let (registry, report) = frozen(start);
    assert!(report.file_errors.is_empty(), "{:?}", report.file_errors);
    assert_eq!(value(&registry, "flawed.other"), SettingValue::Unsigned(3));
    assert!(
        report
            .notes
            .iter()
            .any(|note| note.code == codes::INVALID_COMBINATION
                && note.message.starts_with("flawed.settings")),
        "{:?}",
        report.notes
    );
}

#[test]
fn an_incoherent_project_leaves_a_right_player_line() {
    // The project breaks the trio by itself; the player's middle is right: only the line of
    // the project leaves.
    let probe = rule_names();
    let mut start = rule_builder();
    start.add_source_file(file(
        probe,
        FileLayer::Project,
        PROJECT_FILE,
        &[
            ("trio.low", SettingValue::Unsigned(6)),
            ("trio.high", SettingValue::Unsigned(5)),
        ],
    ));
    start.add_source_file(file(
        probe,
        FileLayer::User,
        "settings.json",
        &[("trio.mid", SettingValue::Unsigned(16))],
    ));
    let registry = frozen_refusing(start, (PROJECT_FILE, 2));
    assert_right_player_line(&registry);
}

/// The trio after a project that breaks it by itself: the player's middle of 16 stays, the
/// project's low bound of 6 too, and its high bound of 5 leaves (8).
#[track_caller]
fn assert_right_player_line(registry: &SettingsRegistry) {
    assert_eq!(value(registry, "trio.mid"), SettingValue::Unsigned(16));
    assert_eq!(value(registry, "trio.low"), SettingValue::Unsigned(6));
    assert_eq!(value(registry, "trio.high"), SettingValue::Unsigned(8));
}

/// A project that orders the platforms `order`.
fn ordered_project(order: &[&str], lines: &[(&str, SettingValue)]) -> ParsedSettingsFile {
    let mut project = file(rule_names(), FileLayer::Project, PROJECT_FILE, lines);
    project.platform_order = Some(order.iter().map(|name| name_key(name)).collect());
    project
}

/// A platform `name` with `lines`, under `conditions`.
fn platform(
    name: &str,
    conditions: Vec<t3dd_settings::FileCondition>,
    lines: &[(&str, SettingValue)],
) -> ParsedSettingsFile {
    let mut parsed = file(
        rule_names(),
        FileLayer::Platform(name_key(name)),
        &format!("settings/platforms/{name}.toml"),
        lines,
    );
    parsed.conditions = conditions;
    parsed
}

/// A condition on the memory the process may use: at least `least` bytes.
fn memory_at_least(least: f64) -> Vec<t3dd_settings::FileCondition> {
    vec![t3dd_settings::FileCondition {
        fact: Box::from(t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES),
        test: t3dd_settings::ConditionTest::Within {
            min: Some(least),
            max: None,
        },
        at: position(0),
    }]
}

/// The two lines of the platform `fast` that break the throttle.
const FAST_LINES: [(&str, SettingValue); 2] = [
    (SLOWDOWN, SettingValue::Float(2.0)),
    (RELEASE, SettingValue::Float(3.0)),
];

/// The bytes of memory from which `fast` applies, and the bytes under it and above it.
const THRESHOLD: f64 = 1_073_741_824.0;
const LITTLE: u64 = 1 << 29;
const PLENTY: u64 = 1 << 31;

/// Swaps in `parsed` compared to `held`, the version the reader of the files holds, its
/// profiles compiled off the frame as that reader does; the errors of its swap.
fn swap_compiled(
    registry: &mut SettingsRegistry,
    held: &SourceSnapshot,
    parsed: ParsedSettingsFile,
) -> Vec<(t3dd_base::ErrorCode, u32)> {
    let mut fresh = prepare_source(held, parsed);
    registry
        .profile_compiler()
        .compile(&mut fresh, registry.registry_settings());
    let (replies, _, _) = run(
        registry,
        vec![SettingsEntry::SwapSource(Box::new(fresh))],
        0,
    );
    swap_errors(&replies)
}

#[test]
fn a_platform_that_starts_or_stops_applying_is_judged() {
    // (a) A file of a platform new while the registry runs, compiled off the frame.
    let mut start = rule_builder();
    start.add_source_file(ordered_project(&["fast"], &[]));
    let mut registry = freeze(start);
    assert_eq!(
        swap_compiled(
            &mut registry,
            &SourceSnapshot::default(),
            platform("fast", Vec::new(), &FAST_LINES)
        ),
        [(codes::INVALID_COMBINATION, 2)]
    );
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(1.1));
    // (b) Its conditions become true with a new version of its file, its lines unchanged:
    // compared to the version held, no line arrives, and the strongest, the last written,
    // leaves, though it did not change.
    let mut start = rule_builder();
    start.add_source_file(ordered_project(&["fast"], &[]));
    let first = platform("fast", memory_at_least(THRESHOLD), &FAST_LINES);
    let held = prepare_source(&SourceSnapshot::default(), first.clone()).snapshot;
    start.add_source_file(first);
    start.add_facts(memory_facts(LITTLE));
    let mut registry = freeze(start);
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(1.1));
    assert_eq!(
        swap_compiled(
            &mut registry,
            &held,
            platform("fast", memory_at_least(THRESHOLD / 4.0), &FAST_LINES)
        ),
        [(codes::INVALID_COMBINATION, 2)]
    );
    assert_eq!(value(&registry, SLOWDOWN), SettingValue::Float(2.0));
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(1.1));
    // (c) A fact that changes while the registry runs: more memory, which waits its delay.
    let mut start = rule_builder();
    start.add_source_file(ordered_project(&["fast"], &[]));
    start.add_source_file(platform("fast", memory_at_least(THRESHOLD), &FAST_LINES));
    start.add_facts(memory_facts(LITTLE));
    let mut registry = freeze(start);
    run(
        &mut registry,
        vec![SettingsEntry::Facts(memory_facts(PLENTY))],
        0,
    );
    let Some(due) = registry.next_fact_due() else {
        panic!("more memory waits");
    };
    let (_, _, out) = run(&mut registry, vec![], due.0);
    let noted = noted_refusals(&out);
    assert_eq!(noted.len(), 1, "{noted:?}");
    assert!(
        noted[0].starts_with(
            "settings/platforms/fast.toml (line 2, column 1): task.throttle.release_factor"
        ),
        "{noted:?}"
    );
    assert_eq!(value(&registry, SLOWDOWN), SettingValue::Float(2.0));
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(1.1));
    // (d) A platform that stops applying: the release of the project held under its
    // slowdown leaves with it.
    let mut start = rule_builder();
    start.add_source_file(ordered_project(
        &["fast"],
        &[(RELEASE, SettingValue::Float(3.0))],
    ));
    start.add_source_file(platform(
        "fast",
        memory_at_least(THRESHOLD),
        &[(SLOWDOWN, SettingValue::Float(4.0))],
    ));
    start.add_facts(memory_facts(PLENTY));
    let mut registry = freeze(start);
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(3.0));
    let (_, _, out) = run(
        &mut registry,
        vec![SettingsEntry::Facts(memory_facts(LITTLE))],
        0,
    );
    let noted = noted_refusals(&out);
    assert_eq!(noted.len(), 1, "{noted:?}");
    assert!(
        noted[0].starts_with(&format!(
            "{} (line 1, column 1): task.throttle.release_factor",
            t3dd_settings::PROJECT_FILE
        )),
        "{noted:?}"
    );
    assert_eq!(value(&registry, SLOWDOWN), SettingValue::Float(1.25));
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(1.1));
}

#[test]
fn platforms_judged_by_their_strength_not_their_names() {
    // `alpha`, last of the order, is the strongest, though `zeta` comes after it by its name:
    // its line leaves.
    let mut start = rule_builder();
    start.add_source_file(ordered_project(&["zeta", "alpha"], &[]));
    start.add_source_file(platform(
        "zeta",
        Vec::new(),
        &[(SLOWDOWN, SettingValue::Float(2.0))],
    ));
    start.add_source_file(platform(
        "alpha",
        Vec::new(),
        &[(RELEASE, SettingValue::Float(3.0))],
    ));
    let (registry, report) = frozen(start);
    assert_eq!(
        refusals(&report.file_errors),
        [(
            String::from("settings/platforms/alpha.toml"),
            codes::INVALID_COMBINATION,
            1,
            1
        )]
    );
    assert_eq!(value(&registry, SLOWDOWN), SettingValue::Float(2.0));
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(1.1));
}

#[test]
fn a_session_import_keeps_the_session_value_of_a_refused_line() {
    // The session holds a release of 1.2; an import poses 5.0 and a slowdown of 1.15, both
    // refused: the release of the session stays, and the slowdown keeps its default.
    let mut registry = freeze(rule_builder());
    run(
        &mut registry,
        vec![set(RELEASE, SettingValue::Float(1.2))],
        0,
    );
    let import = file(
        registry.decl_index(),
        FileLayer::Session,
        "import.toml",
        &[
            (RELEASE, SettingValue::Float(5.0)),
            (SLOWDOWN, SettingValue::Float(1.15)),
        ],
    );
    assert_eq!(
        swap_in(&mut registry, import),
        [
            (codes::INVALID_COMBINATION, 1),
            (codes::INVALID_COMBINATION, 2)
        ]
    );
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(1.2));
    assert_eq!(value(&registry, SLOWDOWN), SettingValue::Float(1.25));
}

/// The profiles of the engine of the levels: `high`, chosen by default, and `ultra`.
fn levels() -> ParsedSettingsFile {
    let probe = rule_names();
    let mut parsed =
        ParsedSettingsFile::new(file_origin(FileLayer::EngineProfiles, "engine/levels.toml"));
    parsed.profiles = vec![
        level_profile(probe, "high", &[("pair.high", SettingValue::Float(1.5))]),
        level_profile(probe, "ultra", &[("pair.high", SettingValue::Float(6.0))]),
    ];
    parsed
}

#[test]
fn a_selector_posed_in_the_same_source() {
    // The project chooses `ultra` and a low bound that only `ultra` admits: judged with the
    // level it chooses, the low bound stays, at the freeze as when the file is read again.
    let lines = [
        ("render.level", SettingValue::Name(interned("ultra"))),
        ("pair.low", SettingValue::Float(4.0)),
    ];
    let mut start = rule_builder();
    start.add_source_file(levels());
    start.add_source_file(file(rule_names(), FileLayer::Project, PROJECT_FILE, &lines));
    let (registry, report) = frozen(start);
    assert!(report.file_errors.is_empty(), "{:?}", report.file_errors);
    assert_eq!(value(&registry, "pair.low"), SettingValue::Float(4.0));
    assert_eq!(value(&registry, "pair.high"), SettingValue::Float(6.0));
    let mut start = rule_builder();
    start.add_source_file(levels());
    let mut registry = freeze(start);
    assert_eq!(swap_project(&mut registry, &lines), []);
    assert_eq!(value(&registry, "pair.low"), SettingValue::Float(4.0));
    assert_eq!(value(&registry, "pair.high"), SettingValue::Float(6.0));
}

#[test]
fn a_birth_gives_its_refusal() {
    // A world born with a scene whose low bound passes the common high bound: the birth
    // answers the refusal, and the line does not count.
    let mut registry = freeze(rule_builder());
    let second = TrackId::from_raw(1);
    let born = scene(
        registry.decl_index(),
        second,
        &[("lane.low", SettingValue::Float(6.0))],
    );
    let copies = registry.track_born(second, Some(name_key("second")), Some(*prepared(born)));
    assert_eq!(
        crate::copy_refusals(copies.refused()),
        [(
            String::from("scenes/main.toml"),
            codes::INVALID_COMBINATION,
            1,
            1
        )]
    );
    assert_eq!(
        in_world(&registry, "lane.low", "second"),
        SettingValue::Float(1.0)
    );
    // A user profile born with its file, likewise.
    let person = user_profile("p1");
    let own = file(
        registry.decl_index(),
        FileLayer::UserProfile(person),
        "users/p1.json",
        &[("seat.low", SettingValue::Unsigned(9))],
    );
    let copies = registry.user_born(person, Some(*prepared(own)));
    assert_eq!(
        crate::copy_refusals(copies.refused()),
        [(
            String::from("users/p1.json"),
            codes::INVALID_COMBINATION,
            1,
            1
        )]
    );
    assert_eq!(
        registry
            .effective(key(&registry, "seat.low"), Address::User(person))
            .cloned(),
        Some(SettingValue::Unsigned(1))
    );
    // A birth that refuses nothing has nothing to say.
    let third = TrackId::from_raw(2);
    assert!(
        registry
            .track_born(third, Some(name_key("third")), None)
            .refused()
            .is_empty()
    );
}

#[test]
fn a_birth_gives_the_lines_its_file_refuses_at_its_reading() {
    // A scene whose low bound is out of its range (line 1) and whose second line poses a
    // setting that is not per world (line 2): the birth answers both refusals, at their place
    // in their file, as a reload of the same scene does, the journal says them, and neither
    // line counts.
    let mut registry = freeze(rule_builder());
    let second = TrackId::from_raw(1);
    let path = "scenes/refused_at_birth.toml";
    let born = file(
        registry.decl_index(),
        FileLayer::Scene(second),
        path,
        &[
            ("lane.low", SettingValue::Float(99.0)),
            ("pair.low", SettingValue::Float(1.5)),
        ],
    );
    let copies = registry.track_born(second, Some(name_key("second")), Some(*prepared(born)));
    // Said in the order the registry checks the settings, not that of the file: compared by
    // line.
    let mut said = crate::copy_refusals(copies.refused());
    said.sort_by_key(|(_, _, line, _)| *line);
    assert_eq!(
        said,
        [
            (String::from(path), codes::OUT_OF_RANGE, 1, 1),
            (String::from(path), codes::NOT_PER_TRACK, 2, 1),
        ]
    );
    // The one writing of the refusals of a birth says each at its place in its file.
    t3dd_journal::drain();
    let before = t3dd_journal::newest_sequence();
    copies.journal_refused();
    t3dd_journal::test_support::settle();
    let (journal, _) =
        t3dd_journal::test_support::messages_after(before, Some(t3dd_settings::CHANNEL));
    for line in [
        format!("setting.out_of_range: {path}:1:1: lane.low"),
        format!("setting.not_per_track: {path}:2:1: pair.low"),
    ] {
        assert_eq!(
            journal.iter().filter(|said| **said == line).count(),
            1,
            "{line} in {:?}",
            journal
        );
    }
    assert_eq!(
        in_world(&registry, "lane.low", "second"),
        SettingValue::Float(1.0)
    );
    assert_eq!(value(&registry, "pair.low"), SettingValue::Float(1.0));
    // A user profile born with a file that poses a setting per world: refused, and said.
    let person = user_profile("p1");
    let own = file(
        registry.decl_index(),
        FileLayer::UserProfile(person),
        "users/p1.json",
        &[("lane.low", SettingValue::Float(1.5))],
    );
    let copies = registry.user_born(person, Some(*prepared(own)));
    assert_eq!(
        crate::copy_refusals(copies.refused()),
        [(String::from("users/p1.json"), codes::NOT_PER_USER, 1, 1)]
    );
    // A scene refused both at its check (its high bound out of its range, line 2) and by the
    // judgment of its set (its low bound above the common high bound, line 1): the line its
    // check refused comes first, then the one the judgment takes out.
    let fourth = TrackId::from_raw(3);
    let both = file(
        registry.decl_index(),
        FileLayer::Scene(fourth),
        path,
        &[
            ("lane.low", SettingValue::Float(6.0)),
            ("lane.high", SettingValue::Float(99.0)),
        ],
    );
    let copies = registry.track_born(fourth, Some(name_key("fourth")), Some(*prepared(both)));
    assert_eq!(
        crate::copy_refusals(copies.refused()),
        [
            (String::from(path), codes::OUT_OF_RANGE, 2, 1),
            (String::from(path), codes::INVALID_COMBINATION, 1, 1),
        ]
    );
    assert_eq!(
        in_world(&registry, "lane.low", "fourth"),
        SettingValue::Float(1.0)
    );
    // A birth whose file refuses nothing has nothing to say.
    let third = TrackId::from_raw(2);
    let clean = scene(
        registry.decl_index(),
        third,
        &[("lane.low", SettingValue::Float(1.5))],
    );
    assert!(
        registry
            .track_born(third, Some(name_key("third")), Some(*prepared(clean)))
            .refused()
            .is_empty()
    );
}

#[test]
fn a_source_that_goes_or_a_selector_that_changes_is_judged() {
    // The session holds the slowdown at 4, the project a release of 3 under it; the session
    // cleared, the release of the project leaves, said in the answer of the clear with its file and
    // its place
    // (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    // point 47 (c)).
    let mut registry = freeze(rule_builder());
    run(
        &mut registry,
        vec![set(SLOWDOWN, SettingValue::Float(4.0))],
        0,
    );
    assert_eq!(
        swap_project(&mut registry, &[(RELEASE, SettingValue::Float(3.0))]),
        []
    );
    let out = clear_refusing_the_project(&mut registry, SLOWDOWN);
    assert!(noted_refusals(&out).is_empty(), "{:?}", out.notes);
    assert_eq!(value(&registry, SLOWDOWN), SettingValue::Float(1.25));
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(1.1));
    // The project poses a low bound of 4 under `ultra`; the session then chooses `high`, whose
    // high bound is 1.5: the choice is the cause and is refused
    // (`194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 47 (a), (b)); `ultra`
    // stays, and so do the project's low bound and `ultra`'s high bound.
    let mut registry = ultra_chosen();
    let mut held = SourceSnapshot::default();
    assert_eq!(
        swap_after(
            &mut registry,
            &mut held,
            PROJECT,
            &[("pair.low", SettingValue::Float(4.0))]
        ),
        []
    );
    let (replies, _, out) = run(
        &mut registry,
        vec![set("render.level", SettingValue::Name(interned("high")))],
        0,
    );
    let (path, error) = crate::the_one_line_judged(&replies);
    assert_eq!(path, "");
    assert_eq!(
        &*error.message,
        "render.level: the profile high it chooses breaks the check of pair.settings: the low \
         bound must stay under the high bound; in cause: pair.low from project, pair.high from \
         the profile high"
    );
    assert!(noted_refusals(&out).is_empty(), "{:?}", out.notes);
    assert_ultra_kept(&registry);
    // The values of `high` stayed in the book: the project read again without its low bound,
    // the choice passes and gives them.
    assert_eq!(swap_after(&mut registry, &mut held, PROJECT, &[]), []);
    let (replies, _, _) = run(
        &mut registry,
        vec![set("render.level", SettingValue::Name(interned("high")))],
        0,
    );
    assert!(
        matches!(&replies[..], [ReplyOutcome::Written(Ok(_))]),
        "{replies:?}"
    );
    assert_eq!(value(&registry, "pair.high"), SettingValue::Float(1.5));
}

/// A clear of `name` in the session.
fn clear_session(name: &str) -> SettingsEntry {
    SettingsEntry::Clear(t3dd_settings::ClearRequest {
        what: t3dd_settings::ClearWhat::One(t3dd_settings::SettingTarget::Name(Box::from(name))),
        source: Source::Session,
    })
}

/// Clears `name` in the session: the clear answers, and the first line of the project leaves,
/// said in its answer. What the version carries.
#[track_caller]
fn clear_refusing_the_project(registry: &mut SettingsRegistry, name: &str) -> VersionOut {
    let (replies, _, out) = run(registry, vec![clear_session(name)], 0);
    let [ReplyOutcome::Cleared(Ok(cleared))] = &replies[..] else {
        panic!("the clear answers: {replies:?}");
    };
    assert_eq!(
        refusals(&cleared.refused),
        [(String::from(PROJECT_FILE), codes::INVALID_COMBINATION, 1, 1)]
    );
    out
}

/// A registry with the levels, `ultra` chosen in the session.
#[track_caller]
fn ultra_chosen() -> SettingsRegistry {
    let mut start = rule_builder();
    start.add_source_file(levels());
    let mut registry = freeze(start);
    run(
        &mut registry,
        vec![set("render.level", SettingValue::Name(interned("ultra")))],
        0,
    );
    registry
}

/// `ultra` stays, and so do the project's low bound of 4 and `ultra`'s high bound of 6.
#[track_caller]
fn assert_ultra_kept(registry: &SettingsRegistry) {
    assert_eq!(
        value(registry, "render.level"),
        SettingValue::Name(interned("ultra"))
    );
    assert_eq!(value(registry, "pair.low"), SettingValue::Float(4.0));
    assert_eq!(value(registry, "pair.high"), SettingValue::Float(6.0));
}

#[test]
fn a_keyed_line_is_judged_in_its_world_and_not_when_masked() {
    // A level of a gate past the cap in the scene of a world is refused there; masked by the
    // session, the same line is not judged.
    let mut registry = freeze(rule_builder());
    let probe = rule_names();
    let main = TrackId::MAIN;
    registry.track_born(main, Some(name_key("main")), None);
    let line = [("gate.level.sun", SettingValue::Unsigned(9))];
    assert_eq!(
        swap_in(&mut registry, scene(probe, main, &line)),
        [(codes::INVALID_COMBINATION, 1)]
    );
    assert_eq!(
        in_world(&registry, "gate.level.sun", "main"),
        SettingValue::Unsigned(2)
    );
    run(
        &mut registry,
        vec![set("gate.level.sun", SettingValue::Unsigned(3))],
        0,
    );
    assert_eq!(swap_in(&mut registry, scene(probe, main, &line)), []);
    assert_eq!(
        in_world(&registry, "gate.level.sun", "main"),
        SettingValue::Unsigned(3)
    );
}

// ----- where a refusal is said, and what leaves
// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
// point 47) -------

#[test]
fn a_selector_a_file_brings_leaves_and_the_former_profile_stays() {
    // The player holds a low bound of 4; the project chooses `ultra` at the freeze, whose high
    // bound of 6 holds it; read again, the project chooses `high`: its line of the level leaves,
    // said in the answer of the swap with its file and its place, and `ultra` stays; the line
    // of the player, stronger than the profile, stays too
    // (`194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 47 (a), (c)).
    let mut start = rule_builder();
    start.add_source_file(levels());
    start.add_source_file(file(
        rule_names(),
        FileLayer::User,
        "settings.json",
        &[("pair.low", SettingValue::Float(4.0))],
    ));
    let first = file(
        rule_names(),
        FileLayer::Project,
        PROJECT_FILE,
        &[("render.level", SettingValue::Name(interned("ultra")))],
    );
    let mut held = prepare_source(&SourceSnapshot::default(), first.clone()).snapshot;
    start.add_source_file(first);
    let mut registry = freeze(start);
    assert_eq!(value(&registry, "pair.high"), SettingValue::Float(6.0));
    let parsed = file_at(
        registry.decl_index(),
        PROJECT,
        &[("render.level", SettingValue::Name(interned("high")), 1, 3)],
    );
    assert_eq!(
        swap_refused(&swap_held(&mut registry, &mut held, parsed)),
        [(String::from(PROJECT_FILE), codes::INVALID_COMBINATION, 1, 3)]
    );
    assert_ultra_kept(&registry);
}

#[test]
fn without_a_selector_that_arrives_the_general_rule_holds() {
    // The session holds `ultra`, the project a low bound of 4; the session cleared, `high`
    // comes back by default: no selector arrives, and the line of the project leaves, said in
    // the answer of the clear (`194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`
    // point 47 (a), (c)).
    let mut registry = ultra_chosen();
    let mut held = SourceSnapshot::default();
    let low = [("pair.low", SettingValue::Float(4.0))];
    assert_eq!(swap_after(&mut registry, &mut held, PROJECT, &low), []);
    clear_refusing_the_project(&mut registry, "render.level");
    assert_eq!(value(&registry, "pair.low"), SettingValue::Float(1.0));
    assert_eq!(value(&registry, "pair.high"), SettingValue::Float(1.5));
    // The same at the freeze, the profile of the default chosen.
    let mut start = rule_builder();
    start.add_source_file(levels());
    start.add_source_file(file(rule_names(), FileLayer::Project, PROJECT_FILE, &low));
    let registry = frozen_refusing(start, (PROJECT_FILE, 1));
    assert_eq!(value(&registry, "pair.low"), SettingValue::Float(1.0));
}

#[test]
fn a_line_of_another_file_names_its_own_file() {
    // The player poses a release of 3 at line 12, column 3; the project a slowdown of 4; the
    // project read again without its slowdown: the line of the player leaves, and the answer
    // of the swap of the project names the player's file, its line and its column
    // (`194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 47 (c)).
    let mut start = rule_builder();
    start.add_source_file(file_at(
        rule_names(),
        (FileLayer::User, "settings.json"),
        &[(RELEASE, SettingValue::Float(3.0), 12, 3)],
    ));
    let first = file(
        rule_names(),
        FileLayer::Project,
        PROJECT_FILE,
        &[(SLOWDOWN, SettingValue::Float(4.0))],
    );
    let mut held = prepare_source(&SourceSnapshot::default(), first.clone()).snapshot;
    start.add_source_file(first);
    let mut registry = freeze(start);
    let parsed = file(registry.decl_index(), FileLayer::Project, PROJECT.1, &[]);
    let replies = swap_held(&mut registry, &mut held, parsed);
    let [ReplyOutcome::Swapped(swap)] = &replies[..] else {
        panic!("one swap: {replies:?}");
    };
    assert!(swap.errors.is_empty(), "{:?}", swap.errors);
    assert_eq!(
        refusals(&swap.refused),
        [(
            String::from("settings.json"),
            codes::INVALID_COMBINATION,
            12,
            3
        )]
    );
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(1.1));
}

#[test]
fn a_value_of_a_profile_refused_at_the_freeze_names_the_file_of_its_profile() {
    // The player chooses `ultra`, whose high bound of 6 is under the project's low bound of 7:
    // the value of the profile, stronger, leaves first, named by the file of its profile and
    // its place, never by its selector
    // (`194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 47 (c)); then the line
    // of the project.
    let mut start = rule_builder();
    start.add_source_file(levels());
    start.add_source_file(file(
        rule_names(),
        FileLayer::User,
        "settings.json",
        &[("render.level", SettingValue::Name(interned("ultra")))],
    ));
    start.add_source_file(file(
        rule_names(),
        FileLayer::Project,
        PROJECT_FILE,
        &[("pair.low", SettingValue::Float(7.0))],
    ));
    let (registry, report) = frozen(start);
    assert_eq!(
        refusals(&report.file_errors),
        [
            (
                String::from("engine/levels.toml"),
                codes::INVALID_COMBINATION,
                1,
                1
            ),
            (String::from(PROJECT_FILE), codes::INVALID_COMBINATION, 1, 1)
        ]
    );
    assert_eq!(value(&registry, "pair.low"), SettingValue::Float(1.0));
    assert_eq!(value(&registry, "pair.high"), SettingValue::Float(2.0));
}

#[test]
fn a_common_line_refused_in_one_world_says_where() {
    // The world `main` holds a high bound of 1.2 in the session; the project, read again with a
    // low bound of 1.5, right in common where the high bound is 2, is wrong in `main`: its line
    // leaves everywhere, and the refusal names the world
    // (`194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 47 (f)).
    let mut registry = freeze(rule_builder());
    let main = TrackId::MAIN;
    registry.track_born(main, Some(name_key("main")), None);
    registry.track_born(TrackId::from_raw(1), Some(name_key("second")), None);
    run(
        &mut registry,
        vec![set("lane.high@main", SettingValue::Float(1.2))],
        0,
    );
    let parsed = file(
        registry.decl_index(),
        FileLayer::Project,
        PROJECT.1,
        &[("lane.low", SettingValue::Float(1.5))],
    );
    let replies = swap_held(&mut registry, &mut SourceSnapshot::default(), parsed);
    let [ReplyOutcome::Swapped(swap)] = &replies[..] else {
        panic!("one swap: {replies:?}");
    };
    let [(path, _, error)] = &swap.refused[..] else {
        panic!("one line refused: {:?}", swap.refused);
    };
    assert_eq!(&**path, PROJECT_FILE);
    assert!(
        error.message.ends_with("; refused in the world main"),
        "{}",
        error.message
    );
    assert_eq!(value(&registry, "lane.low"), SettingValue::Float(1.0));
    assert_eq!(
        in_world(&registry, "lane.low", "main"),
        SettingValue::Float(1.0)
    );
    assert_eq!(
        in_world(&registry, "lane.low", "second"),
        SettingValue::Float(1.0)
    );
}

#[test]
fn a_refusal_says_the_others_in_cause_and_their_sources() {
    // The release of the project over the slowdown of the session: the refusal names the line
    // that leaves, the reason, and each other setting in cause with its source
    // (`194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 40 (d)).
    let mut registry = freeze(rule_builder());
    run(
        &mut registry,
        vec![set(SLOWDOWN, SettingValue::Float(2.0))],
        0,
    );
    let release = file(
        registry.decl_index(),
        FileLayer::Project,
        PROJECT.1,
        &[(RELEASE, SettingValue::Float(3.0))],
    );
    let (replies, _, _) = run(
        &mut registry,
        vec![SettingsEntry::SwapSource(prepared(release))],
        0,
    );
    let [ReplyOutcome::Swapped(swap)] = &replies[..] else {
        panic!("one swap: {replies:?}");
    };
    let [(_, _, error)] = &swap.refused[..] else {
        panic!("one line refused: {:?}", swap.refused);
    };
    assert_eq!(
        &*error.message,
        "task.throttle.release_factor: the release factor must stay under the slowdown factor; \
         in cause: task.throttle.slowdown_factor from session"
    );
}

#[test]
fn an_incoherent_project_read_while_running_leaves_a_right_player_line() {
    // The fourth case of the list of
    // `194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 40 (h), while the
    // registry runs: the project read again breaks the trio by itself; the player's middle stays.
    let mut start = rule_builder();
    start.add_source_file(file(
        rule_names(),
        FileLayer::User,
        "settings.json",
        &[("trio.mid", SettingValue::Unsigned(16))],
    ));
    let mut registry = freeze(start);
    let mut held = SourceSnapshot::default();
    assert_eq!(
        swap_after(
            &mut registry,
            &mut held,
            PROJECT,
            &[
                ("trio.low", SettingValue::Unsigned(6)),
                ("trio.high", SettingValue::Unsigned(5)),
            ]
        ),
        [(codes::INVALID_COMBINATION, 2)]
    );
    assert_right_player_line(&registry);
}

#[test]
fn a_file_that_goes_is_judged() {
    // The player held a slowdown of 4, the project a release of 3 under it; the file of the
    // player removed, the release of the project leaves
    // (`194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 40 (b)).
    let mut start = rule_builder();
    let player = file(
        rule_names(),
        FileLayer::User,
        "settings.json",
        &[(SLOWDOWN, SettingValue::Float(4.0))],
    );
    let mut held = prepare_source(&SourceSnapshot::default(), player.clone()).snapshot;
    start.add_source_file(player);
    start.add_source_file(file(
        rule_names(),
        FileLayer::Project,
        PROJECT_FILE,
        &[(RELEASE, SettingValue::Float(3.0))],
    ));
    let mut registry = freeze(start);
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(3.0));
    let gone = ParsedSettingsFile::new(file_origin(FileLayer::User, "settings.json"));
    assert_eq!(
        swap_refused(&swap_held(&mut registry, &mut held, gone)),
        [(String::from(PROJECT_FILE), codes::INVALID_COMBINATION, 1, 1)]
    );
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(1.1));
}

#[test]
fn a_dry_run_of_a_common_value_is_judged_in_each_world() {
    // The scene of `main` holds a high bound of 1.5; a common low bound of 1.8 passes the
    // common pair (under 2) but not that of `main`. The series judges it in each world that
    // holds a copy of the pair, and refuses it; its dry run answers the same, outside the task and
    // inside a pass
    // (`001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    // point 58 (b)).
    let mut registry = freeze(judged_builder());
    let probe = registry.decl_index().clone();
    let main = TrackId::MAIN;
    let lines = [("lane.high", SettingValue::Float(1.5))];
    let born = registry.track_born(
        main,
        Some(name_key("main")),
        Some(*prepared(scene(&probe, main, &lines))),
    );
    assert!(born.refused().is_empty(), "{:?}", born.refused());
    for tried in crate::dry_runs(
        &mut registry,
        Source::Session,
        "lane.low",
        SettingValue::Float(1.8),
    ) {
        let Err(t3dd_settings::Refusal::InvalidCombination { error }) = tried else {
            panic!("refused in main: {tried:?}");
        };
        assert!(error.settings.contains(&"lane.low"), "{error:?}");
    }
    let (replies, _, _) = run(
        &mut registry,
        vec![set("lane.low", SettingValue::Float(1.8))],
        0,
    );
    crate::assert_judged(&replies);
}

#[test]
fn an_argument_aimed_at_a_world_not_born_is_judged_in_that_world() {
    // A low bound of 4 for the world `preview`: above the common high bound of 2, but under
    // the high bound of 5 its scene brings. The freeze holds it; the birth judges it there.
    let mut start = judged_builder();
    start.add_command_line(&[t3dd_settings::CommandLineSetting {
        target: Box::from("lane.low@preview"),
        value: t3dd_settings::EntryValue::Value(SettingValue::Float(4.0)),
        argument: 1,
    }]);
    let mut registry = freeze(start);
    let probe = registry.decl_index().clone();
    let preview = TrackId::from_raw(3);
    let born = scene(&probe, preview, &[("lane.high", SettingValue::Float(5.0))]);
    registry.track_born(preview, Some(name_key("preview")), Some(*prepared(born)));
    assert_eq!(
        in_world(&registry, "lane.low", "preview"),
        SettingValue::Float(4.0)
    );
    assert_eq!(value(&registry, "lane.low"), SettingValue::Float(1.0));
}

/// A check that stops on a fault of its module past a value of 10.
fn faulty_check(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let value = set.read(FieldIndex(0)).as_float().unwrap_or_default();
    assert!(value <= 10.0, "a fault of the module");
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct FaultySettings {
    pub low: f64,
    pub high: f64,
}

static FAULTY_SET: SettingSetDecl = SettingSetDecl {
    domain: "faulty",
    type_name: "faulty.settings",
    group: GroupName::None,
    settings: &[base("faulty.low", &[0]), base("faulty.high", &[1])],
    new_default: |_| Box::new(FaultySettings::default()),
    check: Some(faulty_check),
    outweighs: None,
};

settings_set!(FaultySettings, FAULTY_SET, "faulty.settings", PAIR_FIELDS, [
    0 => low,
    1 => high,
]);

#[test]
fn a_check_that_stops_on_a_fault_refuses_and_leaves_the_running_values() {
    let mut start = builder(HostProfile::Development);
    if let Err(error) = start.add_set(ModuleName("faulty"), &FAULTY_SET) {
        panic!("the set is declared: {error}");
    }
    let mut registry = freeze(start);
    assert!(
        crate::write(&mut registry, "faulty.low", SettingValue::Float(20.0)).is_err(),
        "a check that stops refuses"
    );
    // The value tried is not left in the reference: the running one stays.
    let Some(current) = registry.current(&FAULTY_SET, None) else {
        panic!("the set");
    };
    assert_eq!(current.read(FieldIndex(0)), SettingValue::Float(0.0));
    assert_eq!(value(&registry, "faulty.low"), SettingValue::Float(0.0));
}

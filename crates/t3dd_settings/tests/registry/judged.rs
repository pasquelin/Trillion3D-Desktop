//! A source judged whole by the check of its sets, on the structure it gives
//! (`docs/design/reglages.md` §3.8, step 7; amendment 19, points 35 and 38): the lines of a
//! file posed together, in the context of the file, a line the session masks judging nothing,
//! a profile judged where its selector chooses it, a line a file no longer poses gone.

use t3dd_base::{HostProfile, ModuleName, TrackId};
use t3dd_reflect::{FieldDesc, NumericRange, Unit};
use t3dd_settings::{
    Address, CombinationError, DeclIndex, FieldIndex, FileLayer, GroupName, ParsedSettingsFile,
    ProfileDef, ReplyOutcome, Scope, SettingDecl, SettingSetDecl, SettingSetValue, SettingValue,
    SettingsBuilder, SettingsEntry, SettingsRegistry, Source, SourceSet, SourceSnapshot, TrackName,
    codes, prepare_source,
};

use crate::sets::{base, key as name_key, name, settings_set};
use crate::{builder, entry, file, freeze, key, origin, position, prepared, run, set, value};

/// Two bounds that must stay ordered: the low one under the high one.
fn ordered(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let low = set.read(FieldIndex(0)).as_float();
    let high = set.read(FieldIndex(1)).as_float();
    match (low, high) {
        (Some(low), Some(high)) if low >= high => Err(CombinationError {
            settings: &["low", "high"],
            reason: "the low bound must stay under the high bound",
        }),
        _ => Ok(()),
    }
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
    check: Some(ordered),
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
    check: Some(ordered),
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

/// The errors of the one swap of `replies`: code and line.
fn swap_errors(replies: &[ReplyOutcome]) -> Vec<(t3dd_base::ErrorCode, u32)> {
    let [ReplyOutcome::Swapped(swap)] = replies else {
        panic!("one swap: {replies:?}");
    };
    swap.errors
        .iter()
        .map(|error| (error.code, error.at.line))
        .collect()
}

/// Swaps in a file of the project with `lines`; its errors.
fn swap_project(
    registry: &mut SettingsRegistry,
    lines: &[(&str, SettingValue)],
) -> Vec<(t3dd_base::ErrorCode, u32)> {
    let index = registry.decl_index().clone();
    let parsed = file(&index, FileLayer::Project, "settings/project.toml", lines);
    let (replies, _, _) = run(
        registry,
        vec![SettingsEntry::SwapSource(prepared(parsed))],
        0,
    );
    swap_errors(&replies)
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
    start.add_source_file(file(
        &probe,
        FileLayer::Project,
        "settings/project.toml",
        &lines,
    ));
    let Ok((mut registry, report)) = start.freeze() else {
        panic!("the registry freezes");
    };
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
    start.add_source_file(file(
        &probe,
        FileLayer::Project,
        "settings/project.toml",
        &lines,
    ));
    let Ok((mut registry, report)) = start.freeze() else {
        panic!("the registry freezes");
    };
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
    let index = registry.decl_index().clone();
    // Each version compared to the one before, as the reader of the files prepares it.
    let mut held = SourceSnapshot::default();
    let mut swap = |registry: &mut SettingsRegistry, lines: &[(&str, SettingValue)]| {
        let parsed = file(&index, FileLayer::Project, "settings/project.toml", lines);
        let prepared = prepare_source(&held, parsed);
        held.clone_from(&prepared.snapshot);
        let (replies, _, _) = run(
            registry,
            vec![SettingsEntry::SwapSource(Box::new(prepared))],
            0,
        );
        swap_errors(&replies)
    };
    assert_eq!(
        swap(&mut registry, &[(SLOWDOWN, SettingValue::Float(5.0))]),
        []
    );
    assert_eq!(
        swap(&mut registry, &[(RELEASE, SettingValue::Float(4.0))]),
        [(codes::INVALID_COMBINATION, 1)]
    );
    assert_eq!(value(&registry, SLOWDOWN), SettingValue::Float(1.25));
    assert_eq!(value(&registry, RELEASE), SettingValue::Float(1.1));
}

/// A profile of `selector` with `values`, each on its own line.
fn level_profile(probe: &DeclIndex, profile: &str, values: &[(&str, SettingValue)]) -> ProfileDef {
    ProfileDef {
        selector: key(probe, "render.level"),
        name: name_key(profile),
        extends: None,
        after: Vec::new(),
        values: values
            .iter()
            .enumerate()
            .map(|(line, (setting, value))| entry(probe, setting, value.clone(), line))
            .collect(),
        at: position(0),
    }
}

#[test]
fn a_profile_not_chosen_keeps_its_coherent_values() {
    // `ultra` is not the level chosen (`high` is): judged where its selector would choose it,
    // with its own values together, it keeps both, and gives them once chosen.
    let probe = judged_names();
    let mut parsed =
        ParsedSettingsFile::new(origin(FileLayer::EngineProfiles, "engine/levels.toml"));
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
    let Ok((mut registry, report)) = start.freeze() else {
        panic!("the registry freezes");
    };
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
        vec![set("render.level", SettingValue::Name(name("ultra")))],
        0,
    );
    assert_eq!(value(&registry, "pair.low"), SettingValue::Float(5.0));
    assert_eq!(value(&registry, "pair.high"), SettingValue::Float(6.0));
}

/// The value of `name` in the world `world`.
fn in_world(registry: &SettingsRegistry, name: &str, world: &str) -> SettingValue {
    let address = Address::Track(TrackName::Named(name_key(world)));
    registry
        .effective(key(registry, name), address)
        .cloned()
        .unwrap_or_else(|| panic!("{name} has a value in {world}"))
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
    let main = TrackId::from_raw(0);
    registry.track_born(main, Some(name_key("main")), None);
    run(
        &mut registry,
        vec![set("lane.high@main", SettingValue::Float(5.0))],
        0,
    );
    let swap = |registry: &mut SettingsRegistry, lines: &[(&str, SettingValue)]| {
        let parsed = scene(&probe, main, lines);
        let (replies, _, _) = run(
            registry,
            vec![SettingsEntry::SwapSource(prepared(parsed))],
            0,
        );
        swap_errors(&replies)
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

//! The judgment out of a pass, by the path of a pass (`docs/design/reglages.md`, amendment 19,
//! point 47 (d), (e)): at the freeze and at a birth, a line that leaves resolves again only
//! what it reaches, and a set a new value of another set makes false is judged again; a set
//! is judged once per context it holds in; a birth without a line of its own judges nothing.

use core::sync::atomic::{AtomicUsize, Ordering};

use t3dd_base::{HostProfile, ModuleName, TrackId};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    CombinationError, FactView, FileLayer, ParsedSettingsFile, ProfileDef, SettingSetDecl,
    SettingSetValue, SettingValue, Settings, SettingsBuilder, SettingsRegistry, codes,
};

use crate::sets::{key as name_key, name};
use crate::{builder, entry, file, freeze, key, origin, position, prepared, run, set, value};

/// `low` under `high`, the refusal naming `settings`.
fn under(
    low: Option<u64>,
    high: Option<u64>,
    settings: &'static [&'static str],
) -> Result<(), CombinationError> {
    match (low, high) {
        (Some(low), Some(high)) if low >= high => Err(CombinationError {
            settings,
            reason: "the first stays under the second",
        }),
        _ => Ok(()),
    }
}

/// The first set: `x` under `y`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ax.settings", version = 1, default)]
#[settings(domain = "ax", group = none, check = ax_valid)]
pub struct AxSettings {
    /// What the second set's base reads.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 5, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub x: u32,
    /// Its bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 10, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub y: u32,
}

/// The check of the first set.
fn ax_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(AxSettings::X.field).as_unsigned(),
        set.read(AxSettings::Y.field).as_unsigned(),
        &["ax.x", "ax.y"],
    )
}

/// The base of the second set: the less `ax.x`, the more.
fn base_of_x(view: &FactView<'_>) -> SettingValue {
    let x = view
        .setting("ax.x")
        .and_then(SettingValue::as_unsigned)
        .unwrap_or_default();
    SettingValue::Unsigned(BASE_SPAN.saturating_sub(2 * x))
}

/// What the base starts from, before `ax.x` lowers it.
const BASE_SPAN: u64 = 20;

/// The second set, declared after the first and judged before it: its base, derived from
/// `ax.x`, under its top.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "bx.settings", version = 1, default)]
#[settings(domain = "bx", group = none, check = bx_valid)]
pub struct BxSettings {
    /// A rule on `ax.x`.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(base_of_x, reads = ["ax.x"]), origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub base: u32,
    /// Its bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 12, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub top: u32,
}

/// The check of the second set.
fn bx_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(BxSettings::BASE.field).as_unsigned(),
        set.read(BxSettings::TOP.field).as_unsigned(),
        &["bx.base", "bx.top"],
    )
}

/// A builder with the test sets and `sets`, by their module.
fn with(sets: &[(&'static str, &'static SettingSetDecl)]) -> SettingsBuilder {
    let mut start = builder(HostProfile::Development);
    for (module, set) in sets {
        if let Err(error) = start.add_set(ModuleName(module), set) {
            panic!("the set of {module} is declared: {error}");
        }
    }
    start
}

/// The two sets that hold together by the base.
fn held_together() -> SettingsBuilder {
    with(&[("ax", AxSettings::DECL), ("bx", BxSettings::DECL)])
}

/// The project that breaks the first set by `ax.x`, its second line, whose top suits the base
/// that `ax.x` gives and not the base of its default.
fn breaking_project(registry_index: &t3dd_settings::DeclIndex) -> ParsedSettingsFile {
    file(
        registry_index,
        FileLayer::Project,
        "settings/project.toml",
        &[
            ("ax.y", SettingValue::Unsigned(6)),
            ("ax.x", SettingValue::Unsigned(6)),
            ("bx.top", SettingValue::Unsigned(9)),
        ],
    )
}

/// Whether both checks pass on the values of `registry` in `address`.
fn both_pass(registry: &SettingsRegistry, address: t3dd_settings::Address) -> bool {
    let read = |name: &str| {
        registry
            .effective(key(registry, name), address)
            .and_then(SettingValue::as_unsigned)
    };
    under(read("ax.x"), read("ax.y"), &[]).is_ok()
        && under(read("bx.base"), read("bx.top"), &[]).is_ok()
}

#[test]
fn a_set_another_set_makes_false_is_judged_again_at_the_freeze() {
    // The second set passes with `ax.x` at 6; the first refuses `ax.x`, which goes back to 5;
    // the base of the second becomes 10, over its top of 9: its top leaves too.
    let mut start = held_together();
    let probe = start.decl_index().clone();
    start.add_source_file(breaking_project(&probe));
    let Ok((registry, report)) = start.freeze() else {
        panic!("the registry freezes");
    };
    let refused: Vec<(&str, t3dd_base::ErrorCode, u32)> = report
        .file_errors
        .iter()
        .map(|(path, error)| (&**path, error.code, error.at.line))
        .collect();
    assert_eq!(
        refused,
        [
            ("settings/project.toml", codes::INVALID_COMBINATION, 2),
            ("settings/project.toml", codes::INVALID_COMBINATION, 3)
        ]
    );
    assert_eq!(value(&registry, "bx.base"), SettingValue::Unsigned(10));
    assert_eq!(value(&registry, "bx.top"), SettingValue::Unsigned(12));
    assert!(both_pass(&registry, t3dd_settings::Address::Common));
}

#[test]
fn a_set_another_set_makes_false_is_judged_again_while_running() {
    // The same file read while the registry runs: the same two refusals, the same values.
    let mut registry = freeze(held_together());
    let probe = registry.decl_index().clone();
    let (replies, _, _) = run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::SwapSource(prepared(
            breaking_project(&probe),
        ))],
        0,
    );
    assert_eq!(
        crate::swap_refused(&replies),
        [
            (
                String::from("settings/project.toml"),
                codes::INVALID_COMBINATION,
                2,
                1
            ),
            (
                String::from("settings/project.toml"),
                codes::INVALID_COMBINATION,
                3,
                1
            )
        ]
    );
    assert!(both_pass(&registry, t3dd_settings::Address::Common));
}

/// The first set, per world.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "aw.settings", version = 1, default)]
#[settings(domain = "aw", group = none, check = aw_valid)]
pub struct AwSettings {
    /// What the second set's base reads.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 5, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = player)]
    pub x: u32,
    /// Its bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 10, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = player)]
    pub y: u32,
}

/// The check of the first set per world.
fn aw_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(AwSettings::X.field).as_unsigned(),
        set.read(AwSettings::Y.field).as_unsigned(),
        &["aw.x", "aw.y"],
    )
}

/// The base of the second set per world.
fn base_of_world_x(view: &FactView<'_>) -> SettingValue {
    let x = view
        .setting("aw.x")
        .and_then(SettingValue::as_unsigned)
        .unwrap_or_default();
    SettingValue::Unsigned(BASE_SPAN.saturating_sub(2 * x))
}

/// The second set per world.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "bw.settings", version = 1, default)]
#[settings(domain = "bw", group = none, check = bw_valid)]
pub struct BwSettings {
    /// A rule on `aw.x`.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(base_of_world_x, reads = ["aw.x"]), scope = track,
              origin = "reasoning: a test", sources = "project, scene, session", writer = player)]
    pub base: u32,
    /// Its bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 12, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = player)]
    pub top: u32,
}

/// The check of the second set per world, counted: a birth without a line of its own judges
/// nothing.
fn bw_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    BW_CHECKS.fetch_add(1, Ordering::Relaxed);
    under(
        set.read(BwSettings::BASE.field).as_unsigned(),
        set.read(BwSettings::TOP.field).as_unsigned(),
        &["bw.base", "bw.top"],
    )
}

/// The calls of `bw_valid`.
static BW_CHECKS: AtomicUsize = AtomicUsize::new(0);

#[test]
fn a_birth_judges_again_what_a_line_that_leaves_makes_false() {
    // A world born with the same lines in its scene: two refusals, from its scene file, and
    // its values pass both checks.
    let mut registry = freeze(with(&[("aw", AwSettings::DECL), ("bw", BwSettings::DECL)]));
    let world = TrackId::from_raw(0);
    let scene = file(
        registry.decl_index(),
        FileLayer::Scene(world),
        "scenes/main.toml",
        &[
            ("aw.y", SettingValue::Unsigned(6)),
            ("aw.x", SettingValue::Unsigned(6)),
            ("bw.top", SettingValue::Unsigned(9)),
        ],
    );
    let copies = registry.track_born(world, Some(name_key("main")), Some(*prepared(scene)));
    let refused: Vec<(&str, t3dd_base::ErrorCode, u32)> = copies
        .refused()
        .iter()
        .map(|(path, error)| (&**path, error.code, error.at.line))
        .collect();
    assert_eq!(
        refused,
        [
            ("scenes/main.toml", codes::INVALID_COMBINATION, 2),
            ("scenes/main.toml", codes::INVALID_COMBINATION, 3)
        ]
    );
    let address = t3dd_settings::Address::Track(t3dd_settings::TrackName::Named(name_key("main")));
    let read = |name: &str| {
        registry
            .effective(key(&registry, name), address)
            .and_then(SettingValue::as_unsigned)
    };
    assert_eq!(read("bw.base"), Some(10));
    assert_eq!(read("bw.top"), Some(12));
    assert!(under(read("aw.x"), read("aw.y"), &[]).is_ok());
    // A world born without a line of its own judges nothing: its structure is the common one.
    let before = BW_CHECKS.load(Ordering::Relaxed);
    let copies = registry.track_born(TrackId::from_raw(1), Some(name_key("plain")), None);
    assert!(copies.refused().is_empty());
    assert_eq!(BW_CHECKS.load(Ordering::Relaxed), before);
}

/// The set a profile holds together: a mode chosen by a selector, and a count under a cap.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "am.settings", version = 1, default)]
#[settings(domain = "am", group = none, check = am_valid)]
pub struct AmSettings {
    /// The count.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub count: u32,
    /// The mode, which chooses the cap of the second set.
    #[setting(default = interned("slow"), machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player, selects = group("am_mode"))]
    pub mode: t3dd_collections::NameId,
}

/// The name `text`, interned.
fn interned(text: &str) -> t3dd_collections::NameId {
    name(text)
}

/// The mode `fast` admits a count of 3 at most.
fn am_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let fast = set.read(AmSettings::MODE.field) == SettingValue::Name(name("fast"));
    let count = set.read(AmSettings::COUNT.field).as_unsigned();
    if fast && count.is_some_and(|count| count > FAST_MOST) {
        return Err(CombinationError {
            settings: &["am.count", "am.mode"],
            reason: "the mode fast holds a small count",
        });
    }
    Ok(())
}

/// The greatest count of the mode `fast`.
const FAST_MOST: u64 = 3;

/// The second set, whose cap a mode gives.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "bm.settings", version = 1, default)]
#[settings(domain = "bm", group = "am_mode", check = bm_valid)]
pub struct BmSettings {
    /// The base, under the cap.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub base: u32,
    /// The cap a mode gives.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub cap: u32,
}

/// The check of the second set.
fn bm_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(BmSettings::BASE.field).as_unsigned(),
        set.read(BmSettings::CAP.field).as_unsigned(),
        &["bm.base", "bm.cap"],
    )
}

/// The profiles of the modes: `fast` gives a wide cap, `slow` a narrow one.
fn modes(index: &t3dd_settings::DeclIndex) -> ParsedSettingsFile {
    let mut parsed =
        ParsedSettingsFile::new(origin(FileLayer::EngineProfiles, "engine/modes.toml"));
    let profile = |profile: &str, cap: u64| ProfileDef {
        selector: key(index, "am.mode"),
        name: name_key(profile),
        extends: None,
        after: Vec::new(),
        values: vec![entry(index, "bm.cap", SettingValue::Unsigned(cap), 0)],
        at: position(0),
    };
    parsed.profiles = vec![profile("fast", 20), profile("slow", 5)];
    parsed
}

#[test]
fn a_profile_another_set_chooses_is_judged_again_at_the_freeze() {
    // The project writes a count of 4 then the mode `fast`, which refuses it: the mode, written
    // last, leaves; `slow` gives a cap of 5, under the base of 8 of the project: the base
    // leaves too.
    let mut start = with(&[("am", AmSettings::DECL), ("bm", BmSettings::DECL)]);
    let probe = start.decl_index().clone();
    start.add_source_file(modes(&probe));
    start.add_source_file(file(
        &probe,
        FileLayer::Project,
        "settings/project.toml",
        &[
            ("am.count", SettingValue::Unsigned(4)),
            ("am.mode", SettingValue::Name(name("fast"))),
            ("bm.base", SettingValue::Unsigned(8)),
        ],
    ));
    let Ok((registry, report)) = start.freeze() else {
        panic!("the registry freezes");
    };
    let refused: Vec<(&str, u32)> = report
        .file_errors
        .iter()
        .map(|(path, error)| (&**path, error.at.line))
        .collect();
    assert_eq!(
        refused,
        [("settings/project.toml", 2), ("settings/project.toml", 3)]
    );
    assert_eq!(value(&registry, "bm.cap"), SettingValue::Unsigned(5));
    assert_eq!(value(&registry, "bm.base"), SettingValue::Unsigned(2));
}

/// A setting no check reads, whose rule counts its calls: what a line that leaves at the
/// freeze resolves again.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "aside.settings", version = 1, default)]
#[settings(domain = "aside", group = none)]
pub struct AsideSettings {
    /// A rule that counts.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(counted_rule, reads = ["memory.allowed_bytes"]),
              origin = "fact: memory.allowed_bytes", sources = "project, session",
              writer = player)]
    pub counted: u32,
}

/// The calls of `counted_rule`.
static ASIDE_RULES: AtomicUsize = AtomicUsize::new(0);

/// A rule that counts its calls.
fn counted_rule(_view: &FactView<'_>) -> SettingValue {
    ASIDE_RULES.fetch_add(1, Ordering::Relaxed);
    SettingValue::Unsigned(1)
}

/// The calls of `counted_rule` the freeze of `lines` in the project makes, and the lines it
/// refused.
fn rules_at_freeze(lines: &[(&str, SettingValue)]) -> (usize, usize) {
    let mut start = with(&[("aside", AsideSettings::DECL)]);
    let probe = start.decl_index().clone();
    start.add_source_file(file(
        &probe,
        FileLayer::Project,
        "settings/project.toml",
        lines,
    ));
    let before = ASIDE_RULES.load(Ordering::Relaxed);
    let Ok((_, report)) = start.freeze() else {
        panic!("the registry freezes");
    };
    (
        ASIDE_RULES.load(Ordering::Relaxed) - before,
        report.file_errors.len(),
    )
}

#[test]
fn a_line_that_leaves_at_the_freeze_resolves_only_what_it_reaches() {
    // A line of the throttle refused at the freeze resolves again no setting it does not
    // reach: the rule of an unrelated setting runs as often as for a file that passes.
    let (coherent, none) =
        rules_at_freeze(&[("task.throttle.slowdown_factor", SettingValue::Float(4.0))]);
    let (refused, one) =
        rules_at_freeze(&[("task.throttle.release_factor", SettingValue::Float(2.0))]);
    assert_eq!((none, one), (0, 1));
    assert_eq!(refused, coherent);
}

/// A pair per world whose check counts its calls, by the context it runs in.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "cw.settings", version = 1, default)]
#[settings(domain = "cw", group = none, check = cw_valid)]
pub struct CwSettings {
    /// The low bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = player)]
    pub low: u32,
    /// The high bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 8, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = player)]
    pub high: u32,
}

/// The calls of `cw_valid`.
static CW_CHECKS: AtomicUsize = AtomicUsize::new(0);

/// The check of the pair per world, counted.
fn cw_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    CW_CHECKS.fetch_add(1, Ordering::Relaxed);
    under(
        set.read(CwSettings::LOW.field).as_unsigned(),
        set.read(CwSettings::HIGH.field).as_unsigned(),
        &["cw.low", "cw.high"],
    )
}

#[test]
fn a_common_change_judges_a_set_once_per_context() {
    // Three worlds live: a common write of both bounds judges the set four times, in common
    // and in each world, never twice in one.
    let mut registry = freeze(with(&[("cw", CwSettings::DECL)]));
    let worlds = 3;
    for at in 0..worlds {
        let number = u16::try_from(at).unwrap_or_default();
        registry.track_born(TrackId::from_raw(number), None, None);
    }
    let before = CW_CHECKS.load(Ordering::Relaxed);
    let project = file(
        registry.decl_index(),
        FileLayer::Project,
        "settings/project.toml",
        &[
            ("cw.low", SettingValue::Unsigned(2)),
            ("cw.high", SettingValue::Unsigned(9)),
        ],
    );
    let (replies, _, _) = run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::SwapSource(prepared(project))],
        0,
    );
    assert_eq!(crate::swap_refused(&replies), []);
    assert_eq!(CW_CHECKS.load(Ordering::Relaxed) - before, worlds + 1);
    // A write of one world judges the set in that world alone: the check of its admission,
    // then its judgment, once.
    let before = CW_CHECKS.load(Ordering::Relaxed);
    let (replies, _, _) = run(
        &mut registry,
        vec![set("cw.low@0", SettingValue::Unsigned(3))],
        0,
    );
    assert!(
        matches!(&replies[..], [t3dd_settings::ReplyOutcome::Written(Ok(_))]),
        "{replies:?}"
    );
    assert_eq!(CW_CHECKS.load(Ordering::Relaxed) - before, 2);
}

// ----- a write, an authority, a check that names no field ------------------------------------

/// A base its rule takes from the setting written: twice `dx.x`.
fn twice_x(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(
        2 * view
            .setting("dx.x")
            .and_then(SettingValue::as_unsigned)
            .unwrap_or_default(),
    )
}

/// A count, a base derived from it, and a top over the base.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "dx.settings", version = 1, default)]
#[settings(domain = "dx", group = none, check = dx_valid)]
pub struct DxSettings {
    /// The count written.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub x: u32,
    /// Twice the count.
    #[reflect(range(0..=128), unit = "none")]
    #[setting(default = derived(twice_x, reads = ["dx.x"]), origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub base: u32,
    /// The top.
    #[reflect(range(0..=128), unit = "none")]
    #[setting(default = 10, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub top: u32,
}

/// The base under the top; the count is in cause, since the base follows it.
fn dx_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(DxSettings::BASE.field).as_unsigned(),
        set.read(DxSettings::TOP.field).as_unsigned(),
        &["dx.x", "dx.base", "dx.top"],
    )
}

#[test]
fn a_write_whose_line_leaves_did_not_take() {
    // A count of 6 passes the check of its admission, the base still at 4; resolved, the base
    // is 12, over the top: the line written leaves, and the write answers the refusal, never
    // `Done` (point 47 (b)). A count of 3 passes.
    let mut registry = freeze(with(&[("dx", DxSettings::DECL)]));
    let (replies, _, _) = run(
        &mut registry,
        vec![set("dx.x", SettingValue::Unsigned(6))],
        0,
    );
    let [t3dd_settings::ReplyOutcome::Written(Err(t3dd_settings::Refusal::Judged { refused }))] =
        &replies[..]
    else {
        panic!("the write is refused: {replies:?}");
    };
    assert_eq!(
        crate::refusals(refused),
        [(String::new(), codes::INVALID_COMBINATION, 0, 0)]
    );
    assert!(refused[0].1.message.starts_with("dx.x: "), "{refused:?}");
    assert_eq!(value(&registry, "dx.x"), SettingValue::Unsigned(2));
    assert_eq!(value(&registry, "dx.base"), SettingValue::Unsigned(4));
    let (replies, _, _) = run(
        &mut registry,
        vec![set("dx.x", SettingValue::Unsigned(3))],
        0,
    );
    let [t3dd_settings::ReplyOutcome::Written(Ok(written))] = &replies[..] else {
        panic!("the write passes: {replies:?}");
    };
    assert_eq!(written.status, t3dd_settings::WriteStatus::Done);
    assert!(written.version.is_some());
    assert!(written.refused.is_empty());
    assert_eq!(value(&registry, "dx.base"), SettingValue::Unsigned(6));
}

#[test]
fn a_derived_default_is_judged_on_the_structure_that_comes() {
    // A file that poses the count and the top together: the base its rule gives with that
    // count lies under that top, and both stay; the same count without the top is refused
    // (point 40 (a)).
    let mut registry = freeze(with(&[("dx", DxSettings::DECL)]));
    let mut held = t3dd_settings::SourceSnapshot::default();
    let mut swap = |registry: &mut SettingsRegistry, lines: &[(&str, SettingValue)]| {
        let parsed = file(
            registry.decl_index(),
            FileLayer::Project,
            "settings/project.toml",
            lines,
        );
        let prepared = t3dd_settings::prepare_source(&held, parsed);
        held.clone_from(&prepared.snapshot);
        let (replies, _, _) = run(
            registry,
            vec![t3dd_settings::SettingsEntry::SwapSource(Box::new(prepared))],
            0,
        );
        crate::swap_refused(&replies)
    };
    assert_eq!(
        swap(
            &mut registry,
            &[
                ("dx.x", SettingValue::Unsigned(6)),
                ("dx.top", SettingValue::Unsigned(20)),
            ]
        ),
        []
    );
    assert_eq!(value(&registry, "dx.base"), SettingValue::Unsigned(12));
    assert_eq!(
        swap(&mut registry, &[("dx.x", SettingValue::Unsigned(6))]),
        [(
            String::from("settings/project.toml"),
            codes::INVALID_COMBINATION,
            1,
            1
        )]
    );
    assert_eq!(value(&registry, "dx.base"), SettingValue::Unsigned(4));
}

/// A pair whose low bound waits for the reload of its module.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "rx.settings", version = 1, default)]
#[settings(domain = "rx", group = none, check = rx_valid)]
pub struct RxSettings {
    /// The low bound, taken at the reload.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player,
              takes_effect = reload(module, reason = "a test of a value that waits"))]
    pub low: u32,
    /// The high bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub high: u32,
}

/// The check of the pair that waits.
fn rx_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(RxSettings::LOW.field).as_unsigned(),
        set.read(RxSettings::HIGH.field).as_unsigned(),
        &["rx.low", "rx.high"],
    )
}

#[test]
fn a_write_against_a_value_that_waits_is_refused() {
    // The low bound of 3 waits for its reload; the running one is 1. A high bound of 2 passes
    // the check of its admission, on the running values; judged on the resolved ones, it
    // leaves, and the write answers the refusal (point 47 (b)).
    let mut registry = freeze(with(&[("rx", RxSettings::DECL)]));
    let (replies, _, _) = run(
        &mut registry,
        vec![set("rx.low", SettingValue::Unsigned(3))],
        0,
    );
    let [t3dd_settings::ReplyOutcome::Written(Ok(written))] = &replies[..] else {
        panic!("the low bound is written: {replies:?}");
    };
    assert!(written.pending.is_some(), "{written:?}");
    let (replies, _, _) = run(
        &mut registry,
        vec![set("rx.high", SettingValue::Unsigned(2))],
        0,
    );
    assert!(
        matches!(
            &replies[..],
            [t3dd_settings::ReplyOutcome::Written(Err(
                t3dd_settings::Refusal::Judged { .. }
            ))]
        ),
        "{replies:?}"
    );
    assert_eq!(value(&registry, "rx.high"), SettingValue::Unsigned(4));
}

/// A pace an authority imposes on a world, under a cap of the world.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "pace.settings", version = 1, default)]
#[settings(domain = "pace", group = none, check = pace_valid)]
pub struct PaceSettings {
    /// The pace, a value of the simulation.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = author, simulation)]
    pub rate: u32,
    /// The cap.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = player)]
    pub cap: u32,
}

/// The pace under the cap.
fn pace_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(PaceSettings::RATE.field).as_unsigned(),
        set.read(PaceSettings::CAP.field).as_unsigned(),
        &["pace.rate", "pace.cap"],
    )
}

/// A registry with the pace and a world `main` whose session caps it at 6.
fn capped() -> SettingsRegistry {
    let mut registry = freeze(with(&[("pace", PaceSettings::DECL)]));
    registry.track_born(TrackId::from_raw(0), Some(name_key("main")), None);
    run(
        &mut registry,
        vec![set("pace.cap@main", SettingValue::Unsigned(6))],
        0,
    );
    registry
}

/// Imposes a pace of 7 on `main`, over its cap, to apply at the next drain.
fn impose_over_the_cap(registry: &mut SettingsRegistry) {
    let mut values = t3dd_settings::ImposedValues::new(TrackId::from_raw(1));
    values.push(key(registry, "pace.rate"), SettingValue::Unsigned(7));
    if let Err(error) = registry.impose(TrackId::from_raw(0), &values, t3dd_base::TickIndex(0)) {
        panic!("imposed: {error}");
    }
}

/// The refusals `out` notes.
fn noted(out: &t3dd_settings::VersionOut) -> Vec<&str> {
    out.notes
        .iter()
        .filter(|note| note.code == codes::INVALID_COMBINATION)
        .map(|note| &*note.message)
        .collect()
}

#[test]
fn a_refusal_for_values_imposed_is_said_in_their_series() {
    // The pace imposed breaks the cap of the session in the world: its line leaves, said in
    // the notes of the series that applied the values, never later, never by a world born
    // after (point 47 (c)).
    let mut registry = capped();
    impose_over_the_cap(&mut registry);
    let (_, _, out) = run(&mut registry, vec![], 0);
    let said = noted(&out);
    assert_eq!(
        said,
        [
            "pace.cap: the first stays under the second; in cause: pace.rate imposed by its \
          authority"
        ]
    );
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert!(noted(&out).is_empty(), "{:?}", out.notes);
    let copies = registry.track_born(TrackId::from_raw(2), Some(name_key("later")), None);
    assert!(copies.refused().is_empty(), "{:?}", copies.refused());
}

#[test]
fn a_refusal_for_values_imposed_is_no_refusal_of_the_swap_after_them() {
    // Imposed in an open pass, the values apply before the next entry, a swap of the project
    // that does not touch them: the refusal is a note of the pass, not of the swap.
    let mut registry = capped();
    let mut out = t3dd_settings::VersionOut::new();
    registry.open_pass(t3dd_base::Nanos(0), true, &mut out);
    impose_over_the_cap(&mut registry);
    let unrelated = file(
        registry.decl_index(),
        FileLayer::Project,
        "settings/project.toml",
        &[("task.throttle.slowdown_factor", SettingValue::Float(2.0))],
    );
    let reply = registry.apply_entry(
        1,
        t3dd_settings::SettingsEntry::SwapSource(prepared(unrelated)),
        &mut out,
    );
    let t3dd_settings::ReplyOutcome::Swapped(swap) = reply else {
        panic!("one swap: {reply:?}");
    };
    assert!(swap.errors.is_empty(), "{:?}", swap.errors);
    assert!(swap.refused.is_empty(), "{:?}", swap.refused);
    assert_eq!(noted(&out).len(), 1, "{:?}", out.notes);
    registry.close_pass(&mut out);
    assert_eq!(noted(&out).len(), 1, "{:?}", out.notes);
}

/// A pair whose check names its settings by short names, a fault of its declaration.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "sx.settings", version = 1, default)]
#[settings(domain = "sx", group = none, check = sx_valid)]
pub struct SxSettings {
    /// The first.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub a: u32,
    /// The second.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub b: u32,
}

/// The check, which names `a` and `b` alone.
fn sx_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(SxSettings::A.field).as_unsigned(),
        set.read(SxSettings::B.field).as_unsigned(),
        &["a", "b"],
    )
}

#[test]
fn a_check_that_names_no_field_lets_every_field_leave() {
    // No name the check gives is a field: every field of the set is in cause, and the last
    // written leaves (point 40 (c)); the coverage says the fault of the declaration (43 (b)).
    let mut start = with(&[("sx", SxSettings::DECL)]);
    let probe = start.decl_index().clone();
    start.add_source_file(file(
        &probe,
        FileLayer::Project,
        "settings/project.toml",
        &[
            ("sx.a", SettingValue::Unsigned(3)),
            ("sx.b", SettingValue::Unsigned(2)),
        ],
    ));
    let Ok((registry, report)) = start.freeze() else {
        panic!("the registry freezes");
    };
    let lines: Vec<u32> = report
        .file_errors
        .iter()
        .map(|(_, error)| error.at.line)
        .collect();
    assert_eq!(lines, [2]);
    assert_eq!(value(&registry, "sx.a"), SettingValue::Unsigned(3));
    assert_eq!(value(&registry, "sx.b"), SettingValue::Unsigned(4));
    let coverage = t3dd_settings::commands::SettingsSearch::coverage_of(&registry);
    assert!(
        coverage
            .incomplete
            .iter()
            .any(|row| row.name == "sx.settings"),
        "{:?}",
        coverage.incomplete
    );
}

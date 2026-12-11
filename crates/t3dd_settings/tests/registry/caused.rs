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

use crate::{
    builder, entry, file, file_origin, freeze, in_world, key, noted_refusals, position, prepared,
    refusals, run, set, swap_held, under, value, write_in,
};
use t3dd_settings::test_support::{interned, memory_facts, name_key};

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
    assert_eq!(
        refusals(&report.file_errors),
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
    assert_eq!(value(&registry, "bx.base"), SettingValue::Unsigned(10));
    assert_eq!(
        value(&registry, "bx.top"),
        SettingValue::Unsigned(u64::from(BxSettings::TOP_DEFAULT))
    );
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
    BW_CHECKS.with(|count| count.set(count.get() + 1));
    under(
        set.read(BwSettings::BASE.field).as_unsigned(),
        set.read(BwSettings::TOP.field).as_unsigned(),
        &["bw.base", "bw.top"],
    )
}

thread_local! {
    /// The calls of `bw_valid`, counted per thread: another test that judges this set, on its
    /// own thread, adds nothing.
    static BW_CHECKS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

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
    assert_eq!(
        refusals(copies.refused()),
        [
            (
                String::from("scenes/main.toml"),
                codes::INVALID_COMBINATION,
                2,
                1
            ),
            (
                String::from("scenes/main.toml"),
                codes::INVALID_COMBINATION,
                3,
                1
            )
        ]
    );
    let read = |name: &str| in_world(&registry, name, "main").as_unsigned();
    assert_eq!(read("bw.base"), Some(10));
    assert_eq!(read("bw.top"), Some(u64::from(BwSettings::TOP_DEFAULT)));
    assert!(under(read("aw.x"), read("aw.y"), &[]).is_ok());
    // A world born without a line of its own judges nothing: its structure is the common one.
    let before = BW_CHECKS.with(core::cell::Cell::get);
    let copies = registry.track_born(TrackId::from_raw(1), Some(name_key("plain")), None);
    assert!(copies.refused().is_empty());
    assert_eq!(BW_CHECKS.with(core::cell::Cell::get), before);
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

/// The mode `fast` admits a count of 3 at most.
fn am_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let fast = set.read(AmSettings::MODE.field) == SettingValue::Name(interned("fast"));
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
        ParsedSettingsFile::new(file_origin(FileLayer::EngineProfiles, "engine/modes.toml"));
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
            ("am.mode", SettingValue::Name(interned("fast"))),
            ("bm.base", SettingValue::Unsigned(8)),
        ],
    ));
    let Ok((registry, report)) = start.freeze() else {
        panic!("the registry freezes");
    };
    assert_eq!(
        refusals(&report.file_errors),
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
    assert_eq!(value(&registry, "bm.cap"), SettingValue::Unsigned(5));
    assert_eq!(
        value(&registry, "bm.base"),
        SettingValue::Unsigned(u64::from(BmSettings::BASE_DEFAULT))
    );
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
    assert!(coherent > 0, "the rule runs at the freeze");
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
    let worlds: u16 = 3;
    for number in 0..worlds {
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
    assert_eq!(
        CW_CHECKS.load(Ordering::Relaxed) - before,
        usize::from(worlds) + 1
    );
    // A write of one world judges the set in that world alone, once: its judgment is its one
    // check, none at its admission (`docs/design/reglages.md`, amendment 19, point 55 (a)).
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
    assert_eq!(CW_CHECKS.load(Ordering::Relaxed) - before, 1);
}

// ----- a write, an authority, a check that names no field ------------------------------------

/// How many times its count a base derived from it holds.
const TWICE: u64 = 2;

/// The base a count gives.
fn twice(count: u32) -> u64 {
    TWICE * u64::from(count)
}

/// Twice the setting `name`, as a rule reads it.
fn twice_setting(view: &FactView<'_>, name: &str) -> SettingValue {
    SettingValue::Unsigned(
        TWICE
            * view
                .setting(name)
                .and_then(SettingValue::as_unsigned)
                .unwrap_or_default(),
    )
}

/// A base its rule takes from the setting written: twice `dx.x`.
fn twice_x(view: &FactView<'_>) -> SettingValue {
    twice_setting(view, "dx.x")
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
fn a_dry_run_of_an_auto_is_judged_as_its_value() {
    // The base is 4 and the count 6, both of the session; `auto` would give the base the
    // value of its rule, 12, over the top of 10. The write refuses it; its dry run too, outside
    // the task and inside a pass (`docs/design/reglages.md`, amendment 19, point 58 (a)).
    let mut registry = freeze(with(&[("dx", DxSettings::DECL)]));
    for (name, held) in [("dx.base", 4), ("dx.x", 6)] {
        let (replies, _, _) = run(
            &mut registry,
            vec![set(name, SettingValue::Unsigned(held))],
            0,
        );
        assert!(
            matches!(&replies[..], [t3dd_settings::ReplyOutcome::Written(Ok(_))]),
            "{name}: {replies:?}"
        );
    }
    let auto = t3dd_settings::WriteRequest {
        target: t3dd_settings::SettingTarget::Name(Box::from("dx.base")),
        value: t3dd_settings::EntryValue::Auto,
        source: t3dd_settings::Source::Session,
        dry_run: true,
    };
    let outside = registry.try_write(&auto);
    let (replies, _, _) = run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::Write(auto.clone())],
        0,
    );
    let [t3dd_settings::ReplyOutcome::Written(inside)] = &replies[..] else {
        panic!("a dry run answers a write: {replies:?}");
    };
    for tried in [&outside, inside] {
        let Err(t3dd_settings::Refusal::InvalidCombination { error }) = tried else {
            panic!("the rule gives a base over the top: {tried:?}");
        };
        assert!(error.settings.contains(&"dx.base"), "{error:?}");
    }
    let (replies, _, _) = run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::Write(
            t3dd_settings::WriteRequest {
                dry_run: false,
                ..auto
            },
        )],
        0,
    );
    assert!(
        matches!(
            &replies[..],
            [t3dd_settings::ReplyOutcome::Written(Err(
                t3dd_settings::Refusal::Judged { .. }
            ))]
        ),
        "the write is refused as its dry run: {replies:?}"
    );
    assert_eq!(value(&registry, "dx.base"), SettingValue::Unsigned(4));
}

/// A count, a base derived from it, and a top that waits for the reload of its module.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "qx.settings", version = 1, default)]
#[settings(domain = "qx", group = none, check = qx_valid)]
pub struct QxSettings {
    /// The count written.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player)]
    pub x: u32,
    /// Twice the count.
    #[reflect(range(0..=128), unit = "none")]
    #[setting(default = derived(twice_qx, reads = ["qx.x"]), origin = "reasoning: a test",
              sources = "project, user, session", writer = player)]
    pub base: u32,
    /// The top, taken at the reload.
    #[reflect(range(0..=128), unit = "none")]
    #[setting(default = 10, machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player,
              takes_effect = reload(module, reason = "a test of a value that waits"))]
    pub top: u32,
}

/// Twice the count of `qx`.
fn twice_qx(view: &FactView<'_>) -> SettingValue {
    twice_setting(view, "qx.x")
}

/// The base under the top.
fn qx_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(QxSettings::BASE.field).as_unsigned(),
        set.read(QxSettings::TOP.field).as_unsigned(),
        &["qx.x", "qx.base", "qx.top"],
    )
}

/// A registry with `qx`, whose top of 3 runs and a top of 10 waits for its reload, the base
/// of 2 and the count of 3 posed by the session.
fn qx_waiting() -> SettingsRegistry {
    let mut registry = freeze(with(&[("qx", QxSettings::DECL)]));
    let reload = || {
        t3dd_settings::SettingsEntry::Reloaded(t3dd_settings::Reloaded {
            target: t3dd_settings::ReloadTarget::Module,
            module: Some(ModuleName("qx")),
            track: None,
        })
    };
    let (replies, _, _) = run(
        &mut registry,
        vec![set("qx.top", SettingValue::Unsigned(3)), reload()],
        0,
    );
    assert!(
        matches!(
            &replies[..],
            [
                t3dd_settings::ReplyOutcome::Written(Ok(_)),
                t3dd_settings::ReplyOutcome::Reloaded { applied: 1 },
            ]
        ),
        "{replies:?}"
    );
    for (name, held) in [("qx.top", 10), ("qx.base", 2), ("qx.x", 3)] {
        let (replies, _, _) = run(
            &mut registry,
            vec![set(name, SettingValue::Unsigned(held))],
            0,
        );
        assert!(
            matches!(&replies[..], [t3dd_settings::ReplyOutcome::Written(Ok(_))]),
            "{name}: {replies:?}"
        );
    }
    registry
}

/// The dry runs of `auto` for the base of `qx` written in `source`: outside the task, then in a
/// pass.
fn qx_auto_dry_runs(
    registry: &mut SettingsRegistry,
    source: t3dd_settings::Source,
) -> [Result<t3dd_settings::WriteOutcome, t3dd_settings::Refusal>; 2] {
    let auto = t3dd_settings::WriteRequest {
        target: t3dd_settings::SettingTarget::Name(Box::from("qx.base")),
        value: t3dd_settings::EntryValue::Auto,
        source,
        dry_run: true,
    };
    let outside = registry.try_write(&auto);
    let (replies, _, _) = run(registry, vec![t3dd_settings::SettingsEntry::Write(auto)], 0);
    match replies.into_iter().next() {
        Some(t3dd_settings::ReplyOutcome::Written(inside)) => [outside, inside],
        other => panic!("a dry run answers a write: {other:?}"),
    }
}

#[test]
fn a_dry_run_of_an_auto_right_on_the_resolved_values_is_admitted() {
    // `auto` gives the base 6: over the top of 3 that runs, under the top of 10 that waits. The
    // write is judged on the resolved values and admitted; its dry run too, outside the task
    // and inside a pass (`docs/design/reglages.md`, amendment 19, point 58 (a)).
    let mut registry = qx_waiting();
    for tried in qx_auto_dry_runs(&mut registry, t3dd_settings::Source::Session) {
        let Ok(outcome) = tried else {
            panic!("admitted: {tried:?}");
        };
        assert_eq!(outcome.status, t3dd_settings::WriteStatus::Done);
        assert_eq!(outcome.value, SettingValue::Unsigned(6));
        assert!(outcome.masked_by.is_none(), "{outcome:?}");
    }
    let (replies, _, _) = run(
        &mut registry,
        vec![write_in(
            t3dd_settings::Source::Session,
            "qx.base",
            t3dd_settings::EntryValue::Auto,
        )],
        0,
    );
    let [t3dd_settings::ReplyOutcome::Written(Ok(written))] = &replies[..] else {
        panic!("the write is admitted as its dry run: {replies:?}");
    };
    assert!(written.refused.is_empty(), "{written:?}");
    assert_eq!(value(&registry, "qx.base"), SettingValue::Unsigned(6));
}

#[test]
fn a_dry_run_of_a_masked_auto_is_done_and_masked() {
    // The player's `auto` for the base would give it 6, over the top of 3 that runs; the base
    // of 2 of the session masks it. The write is answered done and masked by the session; its
    // dry run too, outside the task and inside a pass, as the write (`docs/design/reglages.md`,
    // amendment 19, point 58 (a)).
    let mut registry = qx_waiting();
    for tried in qx_auto_dry_runs(&mut registry, t3dd_settings::Source::User) {
        let Ok(outcome) = tried else {
            panic!("done, masked: {tried:?}");
        };
        assert_eq!(outcome.status, t3dd_settings::WriteStatus::Done);
        let Some((position, masking)) = &outcome.masked_by else {
            panic!("masked: {outcome:?}");
        };
        assert_eq!(
            (position.source(), masking),
            (t3dd_settings::Source::Session, &SettingValue::Unsigned(2))
        );
    }
    let (replies, _, _) = run(
        &mut registry,
        vec![write_in(
            t3dd_settings::Source::User,
            "qx.base",
            t3dd_settings::EntryValue::Auto,
        )],
        0,
    );
    let [t3dd_settings::ReplyOutcome::Written(Ok(written))] = &replies[..] else {
        panic!("the write is done as its dry run: {replies:?}");
    };
    assert!(written.masked_by.is_some(), "{written:?}");
}

/// A cap common to every world, and a rate per world under it.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gx.settings", version = 1, default)]
#[settings(domain = "gx", group = none, check = gx_valid)]
pub struct GxSettings {
    /// The cap, one value for every world.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 8, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub cap: u32,
    /// The rate of each world.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = player)]
    pub rate: u32,
}

/// The rate under the cap.
fn gx_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(GxSettings::RATE.field).as_unsigned(),
        set.read(GxSettings::CAP.field).as_unsigned(),
        &["gx.rate", "gx.cap"],
    )
}

#[test]
fn a_dry_run_of_a_global_field_is_judged_in_each_world() {
    // The scene of `main` gives its rate 5. A cap of 4, a field common to every world, is
    // right in common (over the rate of 1) but not in `main`: the write is refused, and its
    // dry run too, outside the task and inside a pass, judged in `main` with its own rate; a
    // cap of 6 is admitted by both (`docs/design/reglages.md`, amendment 19, points 57 (a) and
    // 58 (b)).
    let mut registry = freeze(with(&[("gx", GxSettings::DECL)]));
    let main = TrackId::from_raw(0);
    let scene = file(
        registry.decl_index(),
        FileLayer::Scene(main),
        "scenes/main.toml",
        &[("gx.rate", SettingValue::Unsigned(5))],
    );
    let born = registry.track_born(main, Some(name_key("main")), Some(*prepared(scene)));
    assert!(born.refused().is_empty(), "{:?}", born.refused());
    for tried in crate::dry_runs(
        &mut registry,
        t3dd_settings::Source::Session,
        "gx.cap",
        SettingValue::Unsigned(4),
    ) {
        let Err(t3dd_settings::Refusal::InvalidCombination { error }) = tried else {
            panic!("refused in main: {tried:?}");
        };
        assert!(error.settings.contains(&"gx.cap"), "{error:?}");
    }
    let (replies, _, _) = run(
        &mut registry,
        vec![set("gx.cap", SettingValue::Unsigned(4))],
        0,
    );
    assert!(
        matches!(
            &replies[..],
            [t3dd_settings::ReplyOutcome::Written(Err(
                t3dd_settings::Refusal::Judged { .. }
            ))]
        ),
        "the write is refused as its dry run: {replies:?}"
    );
    for tried in crate::dry_runs(
        &mut registry,
        t3dd_settings::Source::Session,
        "gx.cap",
        SettingValue::Unsigned(6),
    ) {
        assert!(tried.is_ok(), "admitted in main: {tried:?}");
    }
    let (replies, _, _) = run(
        &mut registry,
        vec![set("gx.cap", SettingValue::Unsigned(6))],
        0,
    );
    assert!(
        matches!(&replies[..], [t3dd_settings::ReplyOutcome::Written(Ok(_))]),
        "the write is admitted as its dry run: {replies:?}"
    );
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
    assert_eq!(
        value(&registry, "dx.x"),
        SettingValue::Unsigned(u64::from(DxSettings::X_DEFAULT))
    );
    assert_eq!(
        value(&registry, "dx.base"),
        SettingValue::Unsigned(twice(DxSettings::X_DEFAULT))
    );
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
    // count lies under that top, and both stay, though the base of the structure before (the
    // default count) lies over it; the same count without the top is refused (point 40 (a)).
    let mut registry = freeze(with(&[("dx", DxSettings::DECL)]));
    let mut held = t3dd_settings::SourceSnapshot::default();
    let mut swap = |registry: &mut SettingsRegistry, lines: &[(&str, SettingValue)]| {
        let parsed = file(
            registry.decl_index(),
            FileLayer::Project,
            "settings/project.toml",
            lines,
        );
        crate::swap_refused(&swap_held(registry, &mut held, parsed))
    };
    let (small, low_top) = (1, 3);
    assert!(twice(small) < low_top && twice(DxSettings::X_DEFAULT) >= low_top);
    assert_eq!(
        swap(
            &mut registry,
            &[
                ("dx.x", SettingValue::Unsigned(u64::from(small))),
                ("dx.top", SettingValue::Unsigned(low_top)),
            ]
        ),
        []
    );
    assert_eq!(
        value(&registry, "dx.base"),
        SettingValue::Unsigned(twice(small))
    );
    assert_eq!(
        swap(&mut registry, &[("dx.x", SettingValue::Unsigned(6))]),
        [(
            String::from("settings/project.toml"),
            codes::INVALID_COMBINATION,
            1,
            1
        )]
    );
    assert_eq!(
        value(&registry, "dx.base"),
        SettingValue::Unsigned(twice(DxSettings::X_DEFAULT))
    );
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
    assert_eq!(
        value(&registry, "rx.high"),
        SettingValue::Unsigned(u64::from(RxSettings::HIGH_DEFAULT))
    );
}

#[test]
fn a_write_right_with_a_waiting_value_is_not_refused() {
    // The low bound of 8 runs; a low bound of 2 waits for its reload. A high bound of 5 is
    // right on the structure the write resolves (2 under 5), though not against the value that
    // runs (8): the write is judged on the resolved structure alone, and passes
    // (`docs/design/reglages.md`, amendment 19, point 55 (a)).
    let mut registry = freeze(with(&[("rx", RxSettings::DECL)]));
    let reload = || {
        t3dd_settings::SettingsEntry::Reloaded(t3dd_settings::Reloaded {
            target: t3dd_settings::ReloadTarget::Module,
            module: Some(ModuleName("rx")),
            track: None,
        })
    };
    let (replies, _, _) = run(
        &mut registry,
        vec![
            set("rx.high", SettingValue::Unsigned(10)),
            set("rx.low", SettingValue::Unsigned(8)),
            reload(),
        ],
        0,
    );
    assert!(
        matches!(
            &replies[..],
            [
                t3dd_settings::ReplyOutcome::Written(Ok(_)),
                t3dd_settings::ReplyOutcome::Written(Ok(_)),
                t3dd_settings::ReplyOutcome::Reloaded { applied: 1 },
            ]
        ),
        "{replies:?}"
    );
    let low = key(&registry, "rx.low");
    assert_eq!(
        registry.running(low, t3dd_settings::Address::Common),
        Some(&SettingValue::Unsigned(8))
    );
    let (replies, _, _) = run(
        &mut registry,
        vec![set("rx.low", SettingValue::Unsigned(2))],
        0,
    );
    let [t3dd_settings::ReplyOutcome::Written(Ok(written))] = &replies[..] else {
        panic!("the low bound is written: {replies:?}");
    };
    assert!(written.pending.is_some(), "{written:?}");
    // Its dry run answers as the write, outside the task and inside a pass (point 56 (a)).
    for tried in crate::dry_runs(
        &mut registry,
        t3dd_settings::Source::Session,
        "rx.high",
        SettingValue::Unsigned(5),
    ) {
        let Ok(outcome) = tried else {
            panic!("the dry run admits it: {tried:?}");
        };
        assert_eq!(outcome.status, t3dd_settings::WriteStatus::Done);
        assert_eq!(outcome.value, SettingValue::Unsigned(5));
    }
    let (replies, version, _) = run(
        &mut registry,
        vec![set("rx.high", SettingValue::Unsigned(5))],
        0,
    );
    let [t3dd_settings::ReplyOutcome::Written(Ok(written))] = &replies[..] else {
        panic!("a write right on the resolved structure is admitted: {replies:?}");
    };
    assert_eq!(written.status, t3dd_settings::WriteStatus::Done);
    assert!(written.refused.is_empty(), "{written:?}");
    assert!(version.is_some());
    assert_eq!(value(&registry, "rx.high"), SettingValue::Unsigned(5));
    assert_eq!(value(&registry, "rx.low"), SettingValue::Unsigned(2));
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
    capped_with(&[])
}

/// The same, with the sets `more` declared too.
fn capped_with(more: &[(&'static str, &'static SettingSetDecl)]) -> SettingsRegistry {
    let mut sets = vec![("pace", PaceSettings::DECL)];
    sets.extend_from_slice(more);
    let mut registry = freeze(with(&sets));
    registry.track_born(TrackId::from_raw(0), Some(name_key("main")), None);
    run(
        &mut registry,
        vec![set("pace.cap@main", SettingValue::Unsigned(SESSION_CAP))],
        0,
    );
    registry
}

/// The pace imposed over the cap of the session.
const OVER_THE_CAP: u64 = 7;

/// The cap the session of `main` gives.
const SESSION_CAP: u64 = 6;

/// A pace under that cap.
const UNDER_THE_CAP: u64 = 3;

/// Imposes a pace of `rate` on `main`, to apply at the next drain.
fn impose_rate(registry: &mut SettingsRegistry, rate: u64) {
    impose_on_main(registry, &[("pace.rate", rate)]);
}

/// Imposes a pace over the cap of the session on `main`.
fn impose_over_the_cap(registry: &mut SettingsRegistry) {
    impose_rate(registry, OVER_THE_CAP);
}

/// The pace and the cap of the world `main`, read back.
fn pace_of_main(registry: &SettingsRegistry) -> (Option<u64>, Option<u64>) {
    two_of_main(registry, "pace.rate", "pace.cap")
}

/// The settings `first` and `second` of the world `main`, read back.
fn two_of_main(
    registry: &SettingsRegistry,
    first: &str,
    second: &str,
) -> (Option<u64>, Option<u64>) {
    let read = |name: &str| in_world(registry, name, "main").as_unsigned();
    (read(first), read(second))
}

/// The refusal of the pace imposed over the cap, with nothing imposed before: it leaves.
fn imposition_refused() -> String {
    imposition_left("pace.settings", &[left_alone("pace.rate", OVER_THE_CAP)])
}

/// The refusal of the values imposed in `main` that break the check of `set` and leave, each
/// said as `left` says it.
fn imposition_left(set: &str, left: &[String]) -> String {
    format!(
        "{set}: its check refuses the values imposed by its authority in the world main: the low \
         bound must stay under the high bound; they leave: {}",
        left.join("; ")
    )
}

/// What is said of `value` imposed on `setting` that leaves, with nothing imposed before.
fn left_alone(setting: &str, value: u64) -> String {
    format!("{setting} = {value}, none imposed before")
}

/// What is said of `value` imposed on `setting` that leaves for `before`, imposed before.
fn left_for(setting: &str, value: u64, before: u64) -> String {
    format!("{setting} = {value}, back to {before} imposed before")
}

/// What is said of `setting`, which the new imposition released, when `before` comes back.
fn released_for(setting: &str, before: u64) -> String {
    format!("{setting} released, back to {before} imposed before")
}

#[test]
fn a_value_imposed_a_line_mends_is_kept_and_the_line_leaves() {
    // The project caps the pace over the value imposed: the cap of the session leaves, the cap
    // of the project holds the pace, and the values read back pass the check (point 50 (c)).
    let mut registry = capped();
    let project_cap = OVER_THE_CAP + 1;
    let project = file(
        registry.decl_index(),
        FileLayer::Project,
        "settings/project.toml",
        &[("pace.cap", SettingValue::Unsigned(project_cap))],
    );
    let (replies, _, _) = run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::SwapSource(prepared(project))],
        0,
    );
    assert_eq!(crate::swap_refused(&replies), []);
    impose_over_the_cap(&mut registry);
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert_eq!(
        noted_refusals(&out),
        [
            "pace.cap: the low bound must stay under the high bound; in cause: pace.rate imposed \
             by its authority"
        ]
    );
    let (rate, cap) = pace_of_main(&registry);
    assert_eq!((rate, cap), (Some(OVER_THE_CAP), Some(project_cap)));
    assert!(under(rate, cap, &[]).is_ok());
}

#[test]
fn a_value_imposed_nothing_mends_leaves_itself() {
    // The pace imposed breaks the cap of the session, and the default cap breaks it too: no
    // line mends it, so the imposition leaves (point 50 (a)): the pace of the world comes back
    // to its default, the cap of the session stays, and the refusal is a note of the series,
    // never later, never by a world born after.
    let mut registry = capped();
    impose_over_the_cap(&mut registry);
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert_eq!(noted_refusals(&out), [imposition_refused()]);
    let (rate, cap) = pace_of_main(&registry);
    assert_eq!(
        (rate, cap),
        (
            Some(u64::from(PaceSettings::RATE_DEFAULT)),
            Some(SESSION_CAP)
        )
    );
    assert!(under(rate, cap, &[]).is_ok());
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert!(noted_refusals(&out).is_empty(), "{:?}", out.notes);
    let copies = registry.track_born(TrackId::from_raw(2), Some(name_key("later")), None);
    assert!(copies.refused().is_empty(), "{:?}", copies.refused());
    // A pace under the cap holds; one over it leaves, and the former one comes back.
    impose_rate(&mut registry, UNDER_THE_CAP);
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert!(noted_refusals(&out).is_empty(), "{:?}", out.notes);
    assert_eq!(
        pace_of_main(&registry),
        (Some(UNDER_THE_CAP), Some(SESSION_CAP))
    );
    impose_over_the_cap(&mut registry);
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert_eq!(noted_refusals(&out), [pace_back_to_under()]);
    assert_eq!(
        pace_of_main(&registry),
        (Some(UNDER_THE_CAP), Some(SESSION_CAP))
    );
}

/// The refusal of the pace imposed over the cap, the pace under it imposed before.
fn pace_back_to_under() -> String {
    imposition_left(
        "pace.settings",
        &[left_for("pace.rate", OVER_THE_CAP, UNDER_THE_CAP)],
    )
}

#[test]
fn a_birth_keeps_the_values_imposed_on_another_world() {
    // A pace imposed on `main` waits for the next pass; a world born before it, whose scene a
    // check refuses, judges its birth and leaves that work in place (point 51 (b)): `main`
    // gets its pace, and its change is said.
    let mut registry = capped();
    impose_rate(&mut registry, UNDER_THE_CAP);
    let born = TrackId::from_raw(2);
    let scene = file(
        registry.decl_index(),
        FileLayer::Scene(born),
        "scenes/later.toml",
        &[("pace.rate", SettingValue::Unsigned(OVER_THE_CAP))],
    );
    let copies = registry.track_born(born, Some(name_key("later")), Some(*prepared(scene)));
    assert_eq!(
        refusals(copies.refused()),
        [(
            String::from("scenes/later.toml"),
            codes::INVALID_COMBINATION,
            1,
            1
        )]
    );
    let (_, version, out) = run(&mut registry, vec![], 0);
    assert_eq!(
        pace_of_main(&registry),
        (Some(UNDER_THE_CAP), Some(SESSION_CAP))
    );
    assert!(version.is_some(), "the pace imposed goes out");
    let rate = key(&registry, "pace.rate");
    assert!(
        out.events.iter().any(|event| event.key == rate
            && event.target == Some(t3dd_settings::PublishTarget::Track(TrackId::from_raw(0)))),
        "{:?}",
        out.events
    );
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
    assert_eq!(noted_refusals(&out).len(), 1, "{:?}", out.notes);
    registry.close_pass(&mut out);
    assert_eq!(noted_refusals(&out).len(), 1, "{:?}", out.notes);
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
    assert_eq!(
        refusals(&report.file_errors),
        [(
            String::from("settings/project.toml"),
            codes::INVALID_COMBINATION,
            2,
            1
        )]
    );
    assert_eq!(value(&registry, "sx.a"), SettingValue::Unsigned(3));
    assert_eq!(
        value(&registry, "sx.b"),
        SettingValue::Unsigned(u64::from(SxSettings::B_DEFAULT))
    );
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

// ----- a derived default named, the file of a line, a birth aimed at -------------------------

/// A base its rule takes from `ex.x`: twice it.
fn twice_ex(view: &FactView<'_>) -> SettingValue {
    twice_setting(view, "ex.x")
}

/// A count, a base derived from it, and a top; the check names the base alone.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ex.settings", version = 1, default)]
#[settings(domain = "ex", group = none, check = ex_valid)]
pub struct ExSettings {
    /// The count written.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub x: u32,
    /// Twice the count.
    #[reflect(range(0..=128), unit = "none")]
    #[setting(default = derived(twice_ex, reads = ["ex.x"]), origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub base: u32,
    /// The top.
    #[reflect(range(0..=128), unit = "none")]
    #[setting(default = 10, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub top: u32,
}

/// The base under the top, naming the base alone: what its rule reads is in cause.
fn ex_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(ExSettings::BASE.field).as_unsigned(),
        set.read(ExSettings::TOP.field).as_unsigned(),
        &["ex.base"],
    )
}

#[test]
fn a_named_field_of_a_derived_default_names_what_its_rule_reads() {
    // The check names the base alone, which holds no line: the count its rule reads is in
    // cause, and the write of the count is refused, the count of before back (point 51 (a)).
    let mut registry = freeze(with(&[("ex", ExSettings::DECL)]));
    let count = 6;
    assert!(twice(count) >= u64::from(ExSettings::TOP_DEFAULT));
    let refused = match crate::write(
        &mut registry,
        "ex.x",
        SettingValue::Unsigned(u64::from(count)),
    ) {
        Err(t3dd_settings::Refusal::Judged { refused }) => refused,
        other => panic!("the write is refused: {other:?}"),
    };
    assert_eq!(
        refusals(&refused),
        [(String::new(), codes::INVALID_COMBINATION, 0, 0)]
    );
    assert_eq!(
        value(&registry, "ex.x"),
        SettingValue::Unsigned(u64::from(ExSettings::X_DEFAULT))
    );
    assert_eq!(
        value(&registry, "ex.base"),
        SettingValue::Unsigned(twice(ExSettings::X_DEFAULT))
    );
}

/// The memory under which the base of `fx` grows over its top.
const FX_MEMORY: u64 = 1 << 30;

/// A base its rule takes from the memory: under its top with plenty, over it with little, and
/// further over with less.
fn base_of_memory(view: &FactView<'_>) -> SettingValue {
    let bytes = view.unsigned("memory.allowed_bytes").unwrap_or_default();
    let top = u64::from(FxSettings::TOP_DEFAULT);
    SettingValue::Unsigned(if bytes >= FX_MEMORY {
        top - 1
    } else if bytes >= FX_MEMORY / 2 {
        top + 1
    } else {
        top + 2
    })
}

/// A base a fact gives, and a top; the check names the base alone.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "fx.settings", version = 1, default)]
#[settings(domain = "fx", group = none, check = fx_valid)]
pub struct FxSettings {
    /// A rule on the memory.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(base_of_memory, reads = ["memory.allowed_bytes"]),
              origin = "fact: memory.allowed_bytes", sources = "project, session",
              writer = player)]
    pub base: u32,
    /// The top.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 8, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub top: u32,
}

/// The base under the top, naming the base alone.
fn fx_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(FxSettings::BASE.field).as_unsigned(),
        set.read(FxSettings::TOP.field).as_unsigned(),
        &["fx.base"],
    )
}

#[test]
fn a_set_no_line_mends_is_a_note_of_its_series() {
    // The memory drops and the base its rule gives grows over the top: nothing leaves, and a
    // note of the series says it (point 51 (a)).
    let mut start = with(&[("fx", FxSettings::DECL)]);
    start.add_facts(memory_facts(FX_MEMORY * 2));
    let mut registry = freeze(start);
    let unmended = "fx.settings: its check refuses, and no line can leave: its defaults, or a \
                    fact its rules read, are in cause";
    let (_, _, out) = run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::Facts(memory_facts(
            FX_MEMORY / 2,
        ))],
        0,
    );
    assert_eq!(noted_refusals(&out), [unmended]);
    // Less memory still: the base moves and is judged again, still refused: said once while
    // the state lasts (point 53 (d)).
    let (_, _, out) = run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::Facts(memory_facts(
            FX_MEMORY / 4,
        ))],
        0,
    );
    assert_eq!(
        value(&registry, "fx.base"),
        SettingValue::Unsigned(u64::from(FxSettings::TOP_DEFAULT) + 2)
    );
    assert!(noted_refusals(&out).is_empty(), "{:?}", out.notes);
    // Plenty again: the set passes, and nothing is said; little again: a new refused state,
    // said again (point 54 (c)).
    run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::Facts(memory_facts(
            FX_MEMORY * 2,
        ))],
        0,
    );
    // More memory waits its delay before it gives means back.
    let Some(due) = registry.next_fact_due() else {
        panic!("more memory waits");
    };
    let (_, _, out) = run(&mut registry, vec![], due.0);
    assert!(noted_refusals(&out).is_empty(), "{:?}", out.notes);
    let read = |registry: &SettingsRegistry, name: &str| value(registry, name).as_unsigned();
    assert!(under(read(&registry, "fx.base"), read(&registry, "fx.top"), &[]).is_ok());
    let (_, _, out) = run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::Facts(memory_facts(
            FX_MEMORY / 2,
        ))],
        due.0,
    );
    assert_eq!(noted_refusals(&out), [unmended]);
}

/// A pair of the player and the session; the check names the low bound alone.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ux.settings", version = 1, default)]
#[settings(domain = "ux", group = none, check = ux_valid)]
pub struct UxSettings {
    /// The low bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player)]
    pub low: u32,
    /// The high bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 8, machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player)]
    pub high: u32,
}

/// The low bound under the high one, naming the low bound alone: it is the line that leaves.
fn ux_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(UxSettings::LOW.field).as_unsigned(),
        set.read(UxSettings::HIGH.field).as_unsigned(),
        &["ux.low"],
    )
}

/// A low bound that holds under the default high bound, and a high bound under it.
const UX_LOW: u64 = 5;
const UX_HIGH: u64 = 4;

#[test]
fn a_line_a_command_posed_names_no_file() {
    // The file of the player is read; then a command writes the low bound to the player. An
    // import after it poses a high bound under it: that line of the player leaves, and its
    // refusal names no file and no place (point 51 (d)).
    let mut registry = freeze(with(&[("ux", UxSettings::DECL)]));
    let player = file(
        registry.decl_index(),
        FileLayer::User,
        "player/settings.json",
        &[(
            "ux.high",
            SettingValue::Unsigned(u64::from(UxSettings::HIGH_DEFAULT)),
        )],
    );
    run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::SwapSource(prepared(player))],
        0,
    );
    let (replies, _, _) = run(
        &mut registry,
        vec![crate::write_in(
            t3dd_settings::Source::User,
            "ux.low",
            t3dd_settings::EntryValue::Value(SettingValue::Unsigned(UX_LOW)),
        )],
        0,
    );
    assert!(
        matches!(&replies[..], [t3dd_settings::ReplyOutcome::Written(Ok(_))]),
        "{replies:?}"
    );
    // A file imported into the session gives a high bound under the low one.
    let imported = file(
        registry.decl_index(),
        FileLayer::Session,
        "high.toml",
        &[("ux.high", SettingValue::Unsigned(UX_HIGH))],
    );
    let (replies, _, _) = run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::SwapSource(prepared(imported))],
        0,
    );
    assert_eq!(
        crate::swap_refused(&replies),
        [(String::new(), codes::INVALID_COMBINATION, 0, 0)]
    );
    assert_eq!(
        value(&registry, "ux.low"),
        SettingValue::Unsigned(u64::from(UxSettings::LOW_DEFAULT))
    );
}

#[test]
fn a_line_of_an_older_import_takes_no_other_file() {
    // `a.toml` poses the low bound in the session; `b.toml`, imported after, poses the high
    // bound under it. The line of `a.toml` leaves, and its refusal never names `b.toml`
    // (point 51 (d)).
    let mut registry = freeze(with(&[("ux", UxSettings::DECL)]));
    let import = |registry: &mut SettingsRegistry, path: &str, line: (&str, u64)| {
        let parsed = file(
            registry.decl_index(),
            FileLayer::Session,
            path,
            &[(line.0, SettingValue::Unsigned(line.1))],
        );
        let (replies, _, _) = run(
            registry,
            vec![t3dd_settings::SettingsEntry::SwapSource(prepared(parsed))],
            0,
        );
        crate::swap_refused(&replies)
    };
    assert_eq!(import(&mut registry, "a.toml", ("ux.low", UX_LOW)), []);
    let refused = import(&mut registry, "b.toml", ("ux.high", UX_HIGH));
    assert_eq!(refused, [(String::new(), codes::INVALID_COMBINATION, 0, 0)]);
    assert_eq!(value(&registry, "ux.high"), SettingValue::Unsigned(UX_HIGH));
}

#[test]
fn a_birth_without_a_scene_aimed_at_by_the_command_line_is_judged() {
    // The world `main` is born without a scene, but the command line aims a count at it whose
    // base breaks the top: the birth judges, and gives the refusal (point 50 (c)); the count
    // its base reads is the line that leaves (point 51 (a)).
    let mut start = with(&[("aw", AwSettings::DECL), ("bw", BwSettings::DECL)]);
    start.add_command_line(&[t3dd_settings::CommandLineSetting {
        target: Box::from("aw.x@main"),
        value: t3dd_settings::EntryValue::Value(SettingValue::Unsigned(AIMED_COUNT)),
        argument: 0,
    }]);
    let mut registry = freeze(start);
    let copies = registry.track_born(TrackId::from_raw(0), Some(name_key("main")), None);
    assert_eq!(
        refusals(copies.refused()),
        [(String::new(), codes::INVALID_COMBINATION, 0, 0)]
    );
    let read = |name: &str| in_world(&registry, name, "main").as_unsigned();
    assert_eq!(read("aw.x"), Some(u64::from(AwSettings::X_DEFAULT)));
    assert!(under(read("bw.base"), read("bw.top"), &[]).is_ok());
}

/// A count of `aw` whose base lies over the top of `bw`.
const AIMED_COUNT: u64 = 3;

// ----- where the imposition that breaks is sought, a set no line mends -----------------------

/// A stride per world its rule takes from the pace: twice it.
fn stride_of_pace(view: &FactView<'_>) -> SettingValue {
    twice_setting(view, "pace.rate")
}

/// A stride that follows the pace of another set, under a limit; the check names the stride.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gait.settings", version = 1, default)]
#[settings(domain = "gait", group = none, check = gait_valid)]
pub struct GaitSettings {
    /// Twice the pace.
    #[reflect(range(0..=128), unit = "none")]
    #[setting(default = derived(stride_of_pace, reads = ["pace.rate"]), scope = track,
              origin = "reasoning: a test", sources = "project, scene, session", writer = player)]
    pub stride: u32,
    /// The limit.
    #[reflect(range(0..=128), unit = "none")]
    #[setting(default = 5, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = player)]
    pub limit: u32,
}

/// The stride under the limit, naming the stride alone.
fn gait_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(GaitSettings::STRIDE.field).as_unsigned(),
        set.read(GaitSettings::LIMIT.field).as_unsigned(),
        &["gait.stride"],
    )
}

/// The stride and the limit of the world `main`.
fn gait_of_main(registry: &SettingsRegistry) -> (Option<u64>, Option<u64>) {
    two_of_main(registry, "gait.stride", "gait.limit")
}

#[test]
fn a_value_imposed_a_derived_default_reads_leaves() {
    // The pace imposed passes its own cap, but the stride its rule gives breaks the limit of
    // another set, whose check names the stride alone: the pace imposed is in cause, and
    // leaves (point 53 (a)).
    let mut registry = capped_with(&[("gait", GaitSettings::DECL)]);
    const { assert!(UNDER_THE_CAP < SESSION_CAP) };
    assert!(TWICE * UNDER_THE_CAP >= u64::from(GaitSettings::LIMIT_DEFAULT));
    impose_rate(&mut registry, UNDER_THE_CAP);
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert_eq!(
        noted_refusals(&out),
        [imposition_left(
            "gait.settings",
            &[left_alone("pace.rate", UNDER_THE_CAP)]
        )]
    );
    let (rate, cap) = pace_of_main(&registry);
    assert_eq!(rate, Some(u64::from(PaceSettings::RATE_DEFAULT)));
    let (stride, limit) = gait_of_main(&registry);
    assert!(under(rate, cap, &[]).is_ok() && under(stride, limit, &[]).is_ok());
}

/// A pace and a cap both imposed by the authority; the check names the cap alone.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "lean.settings", version = 1, default)]
#[settings(domain = "lean", group = none, check = lean_valid)]
pub struct LeanSettings {
    /// The pace.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = author, simulation)]
    pub rate: u32,
    /// The cap.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = author, simulation)]
    pub cap: u32,
}

/// The pace under the cap, naming the cap alone.
fn lean_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(LeanSettings::RATE.field).as_unsigned(),
        set.read(LeanSettings::CAP.field).as_unsigned(),
        &["lean.cap"],
    )
}

/// Imposes `values` on `main`, by name.
fn impose_on_main(registry: &mut SettingsRegistry, values: &[(&str, u64)]) {
    let mut imposed = t3dd_settings::ImposedValues::new(TrackId::from_raw(1));
    for (name, value) in values {
        imposed.push(key(registry, name), SettingValue::Unsigned(*value));
    }
    if let Err(error) = registry.impose(TrackId::from_raw(0), &imposed, t3dd_base::TickIndex(0)) {
        panic!("imposed: {error}");
    }
}

/// The pace and the cap of `lean` in the world `main`.
fn lean_of_main(registry: &SettingsRegistry) -> (Option<u64>, Option<u64>) {
    two_of_main(registry, "lean.rate", "lean.cap")
}

/// The refusal of the pace imposed on `lean`, over its cap, that leaves.
fn lean_refused() -> String {
    imposition_left("lean.settings", &[left_alone("lean.rate", OVER_THE_CAP)])
}

#[test]
fn a_value_imposed_on_a_field_the_refusal_does_not_name_leaves() {
    // The check names the cap alone, which holds its default; the pace imposed over it is not
    // named, and still leaves (point 53 (a)): the note says the imposition, not the defaults.
    let mut registry = capped_with(&[("lean", LeanSettings::DECL)]);
    impose_on_main(&mut registry, &[("lean.rate", OVER_THE_CAP)]);
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert_eq!(noted_refusals(&out), [lean_refused()]);
    let (rate, cap) = lean_of_main(&registry);
    assert_eq!(
        (rate, cap),
        (
            Some(u64::from(LeanSettings::RATE_DEFAULT)),
            Some(u64::from(LeanSettings::CAP_DEFAULT))
        )
    );
    assert!(under(rate, cap, &[]).is_ok());
}

#[test]
fn every_key_of_the_former_imposition_comes_back() {
    // The former imposition holds the pace and the cap; the new one, the pace alone, over the
    // default cap: it leaves, and both former keys come back (point 53 (b)).
    let mut registry = capped_with(&[("lean", LeanSettings::DECL)]);
    let former_cap = OVER_THE_CAP + 1;
    impose_on_main(
        &mut registry,
        &[("lean.rate", UNDER_THE_CAP), ("lean.cap", former_cap)],
    );
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert!(noted_refusals(&out).is_empty(), "{:?}", out.notes);
    impose_on_main(&mut registry, &[("lean.rate", OVER_THE_CAP)]);
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert_eq!(
        noted_refusals(&out),
        [imposition_left(
            "lean.settings",
            &[
                released_for("lean.cap", former_cap),
                left_for("lean.rate", OVER_THE_CAP, UNDER_THE_CAP)
            ]
        )]
    );
    let (rate, cap) = lean_of_main(&registry);
    assert_eq!((rate, cap), (Some(UNDER_THE_CAP), Some(former_cap)));
    assert!(under(rate, cap, &[]).is_ok());
}

#[test]
fn of_two_sets_imposed_together_only_the_one_that_breaks_leaves() {
    // One imposition gives a pace to each set: that of `pace` passes, that of `lean` breaks
    // its default cap; only the second leaves. Withdrawing every value imposed on the world
    // would bring the first pace back to its default.
    let mut registry = capped_with(&[("lean", LeanSettings::DECL)]);
    impose_on_main(
        &mut registry,
        &[("pace.rate", UNDER_THE_CAP), ("lean.rate", OVER_THE_CAP)],
    );
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert_eq!(noted_refusals(&out), [lean_refused()]);
    let (pace, pace_cap) = pace_of_main(&registry);
    assert_eq!((pace, pace_cap), (Some(UNDER_THE_CAP), Some(SESSION_CAP)));
    let (lean, lean_cap) = lean_of_main(&registry);
    assert_eq!(lean, Some(u64::from(LeanSettings::RATE_DEFAULT)));
    assert!(under(pace, pace_cap, &[]).is_ok() && under(lean, lean_cap, &[]).is_ok());
}

#[test]
fn two_impositions_before_the_pass_come_back_to_the_one_in_force() {
    // A pace in force, then two impositions before the next pass, the last over the cap: it
    // leaves, and the pace in force before the pass comes back, not the one imposed between.
    // Keeping the former value of the last imposition would bring back the one between.
    let mut registry = capped();
    impose_rate(&mut registry, UNDER_THE_CAP);
    run(&mut registry, vec![], 0);
    let between = UNDER_THE_CAP + 1;
    assert!(between < SESSION_CAP);
    impose_rate(&mut registry, between);
    impose_over_the_cap(&mut registry);
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert_eq!(noted_refusals(&out), [pace_back_to_under()]);
    let (rate, cap) = pace_of_main(&registry);
    assert_eq!((rate, cap), (Some(UNDER_THE_CAP), Some(SESSION_CAP)));
    assert!(under(rate, cap, &[]).is_ok());
}

/// A registry with `lean`, whose session poses a pace of `main` over the default cap: the
/// check names the cap alone, which holds its default, so no line mends it. The notes of that
/// write, what such a set says.
fn leaning() -> (SettingsRegistry, Vec<String>) {
    let mut registry = capped_with(&[("lean", LeanSettings::DECL)]);
    let (replies, _, out) = run(
        &mut registry,
        vec![set("lean.rate@main", SettingValue::Unsigned(OVER_THE_CAP))],
        0,
    );
    assert!(
        matches!(&replies[..], [t3dd_settings::ReplyOutcome::Written(Ok(_))]),
        "{replies:?}"
    );
    let noted = noted_refusals(&out).into_iter().map(String::from).collect();
    (registry, noted)
}

#[test]
fn a_world_that_leaves_its_authority_keeps_nothing_of_it() {
    // A pace in force is imposed; another one is imposed, and the world leaves its pair before
    // the next pass. The pace of the session comes back, over the default cap, and no line
    // mends `lean`: no value imposed before may come back to a world without an authority, and
    // the series says what a registry where nothing was imposed says, its state the same
    // (`docs/design/reglages.md`, amendment 19, point 55 (g)).
    let (mut registry, unmended) = leaning();
    assert_eq!(unmended.len(), 1, "{unmended:?}");
    impose_on_main(&mut registry, &[("lean.rate", UNDER_THE_CAP)]);
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert!(noted_refusals(&out).is_empty(), "{:?}", out.notes);
    assert_eq!(lean_of_main(&registry).0, Some(UNDER_THE_CAP));
    impose_on_main(&mut registry, &[("lean.rate", UNDER_THE_CAP + 1)]);
    registry.release_imposed(TrackId::from_raw(0));
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert_eq!(noted_refusals(&out), unmended);
    assert_eq!(lean_of_main(&registry).0, Some(OVER_THE_CAP));
    same_state(&registry, &leaning().0);
}

#[test]
fn a_birth_no_line_of_its_own_mends_says_so() {
    // The scene of a world poses a pace over the default cap; the check names the cap alone,
    // which no line of the world holds: nothing leaves, and the birth says it with its
    // refusals (point 53 (c)). The combination stays: a fault of the declaration of the check.
    let mut registry = capped_with(&[("lean", LeanSettings::DECL)]);
    let born = TrackId::from_raw(2);
    let scene = file(
        registry.decl_index(),
        FileLayer::Scene(born),
        "scenes/later.toml",
        &[("lean.rate", SettingValue::Unsigned(OVER_THE_CAP))],
    );
    let copies = registry.track_born(born, Some(name_key("later")), Some(*prepared(scene)));
    let said: Vec<&str> = copies
        .refused()
        .iter()
        .map(|(_, error)| &*error.message)
        .collect();
    assert_eq!(
        said,
        ["lean.settings: its check refuses in the world later, and no line of its own can leave"]
    );
    assert_eq!(
        refusals(copies.refused()),
        [(String::new(), codes::INVALID_COMBINATION, 0, 0)]
    );
    let read = |name: &str| in_world(&registry, name, "later").as_unsigned();
    assert!(under(read("lean.rate"), read("lean.cap"), &[]).is_err());
}

/// What the second set of the chain lowers its floor from.
const FLOOR_SPAN: u64 = 10;

/// A floor its rule takes from `tx.x`: lower as the count grows.
fn floor_of_x(view: &FactView<'_>) -> SettingValue {
    let x = view
        .setting("tx.x")
        .and_then(SettingValue::as_unsigned)
        .unwrap_or_default();
    SettingValue::Unsigned(FLOOR_SPAN.saturating_sub(x))
}

/// A count under a bound.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "tx.settings", version = 1, default)]
#[settings(domain = "tx", group = none, check = tx_valid)]
pub struct TxSettings {
    /// The count.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub x: u32,
    /// Its bound.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub y: u32,
}

/// The count under its bound.
fn tx_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(TxSettings::X.field).as_unsigned(),
        set.read(TxSettings::Y.field).as_unsigned(),
        &["tx.x", "tx.y"],
    )
}

/// A level under a floor its rule takes from `tx.x`; the check names the level alone, so no
/// line is in cause.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "vx.settings", version = 1, default)]
#[settings(domain = "vx", group = none, check = vx_valid)]
pub struct VxSettings {
    /// The level.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 5, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub level: u32,
    /// The floor.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(floor_of_x, reads = ["tx.x"]), origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub floor: u32,
}

/// The level under the floor, naming the level alone.
fn vx_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(VxSettings::LEVEL.field).as_unsigned(),
        set.read(VxSettings::FLOOR.field).as_unsigned(),
        &["vx.level"],
    )
}

#[test]
fn a_set_mended_later_in_the_series_is_not_said() {
    // A project poses a count that breaks its bound and lowers the floor of the second set
    // under its level. The second set, judged first, has no line in cause; then the count
    // leaves for the first set, the floor comes back, and the second set passes: no note says
    // it refused (point 53 (d)).
    let mut registry = freeze(with(&[("tx", TxSettings::DECL), ("vx", VxSettings::DECL)]));
    let count = 8;
    assert!(count >= u64::from(TxSettings::Y_DEFAULT));
    assert!(FLOOR_SPAN - count <= u64::from(VxSettings::LEVEL_DEFAULT));
    let project = file(
        registry.decl_index(),
        FileLayer::Project,
        "settings/project.toml",
        &[("tx.x", SettingValue::Unsigned(count))],
    );
    let (replies, _, out) = run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::SwapSource(prepared(project))],
        0,
    );
    assert_eq!(
        crate::swap_refused(&replies),
        [(
            String::from("settings/project.toml"),
            codes::INVALID_COMBINATION,
            1,
            1
        )]
    );
    assert!(noted_refusals(&out).is_empty(), "{:?}", out.notes);
    let read = |name: &str| value(&registry, name).as_unsigned();
    assert!(under(read("tx.x"), read("tx.y"), &[]).is_ok());
    assert!(under(read("vx.level"), read("vx.floor"), &[]).is_ok());
}

// ----- an imposition that leaves is as if it had not been posed in its series ---------------

/// The provenance of every setting of `registry`: its values, its lines with their source and
/// their place, and the values imposed in force, in every world.
fn state_of(registry: &SettingsRegistry) -> Vec<Option<t3dd_settings::Provenance>> {
    (0..)
        .take(registry.len())
        .map(|number| {
            registry.provenance(
                t3dd_settings::SettingKey(number),
                t3dd_settings::Address::Common,
            )
        })
        .collect()
}

/// The state of `after` is that of `fresh`, where only the impositions that stay were posed
/// (`docs/design/reglages.md`, amendment 19, point 54 (a)).
fn same_state(after: &SettingsRegistry, fresh: &SettingsRegistry) {
    assert_eq!(state_of(after), state_of(fresh));
}

/// The pace, the stride and the lean of `main`, with a project that caps the pace over the
/// value imposed and the session under it, and a cap of the session for `lean`.
fn capped_three() -> SettingsRegistry {
    capped_lines(&[("gait", GaitSettings::DECL), ("lean", LeanSettings::DECL)])
}

/// The same, with the sets `more` beside `pace`.
fn capped_lines(more: &[(&'static str, &'static SettingSetDecl)]) -> SettingsRegistry {
    let mut registry = capped_with(more);
    let project = file(
        registry.decl_index(),
        FileLayer::Project,
        "settings/project.toml",
        &[("pace.cap", SettingValue::Unsigned(OVER_THE_CAP + 1))],
    );
    let (replies, _, _) = run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::SwapSource(prepared(project))],
        0,
    );
    assert_eq!(crate::swap_refused(&replies), []);
    run(
        &mut registry,
        vec![set("lean.cap@main", SettingValue::Unsigned(SESSION_CAP))],
        0,
    );
    registry
}

#[test]
fn an_imposition_another_set_refuses_first_leaves_the_state_of_no_imposition() {
    // The pace imposed breaks the cap of the session and the stride it gives breaks `gait`.
    // `gait`, judged first, takes the pace imposed out before any line leaves for `pace`: the
    // state is that of no imposition (point 54 (a)). The test where a line leaves first and
    // comes back is `a_line_that_left_before_the_imposition_left_comes_back`.
    let mut registry = capped_three();
    impose_rate(&mut registry, OVER_THE_CAP);
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert_eq!(
        noted_refusals(&out),
        [imposition_left(
            "gait.settings",
            &[left_alone("pace.rate", OVER_THE_CAP)]
        )]
    );
    let (rate, cap) = pace_of_main(&registry);
    assert_eq!(
        (rate, cap),
        (
            Some(u64::from(PaceSettings::RATE_DEFAULT)),
            Some(SESSION_CAP)
        )
    );
    assert!(under(rate, cap, &[]).is_ok());
    let (stride, limit) = gait_of_main(&registry);
    assert!(under(stride, limit, &[]).is_ok());
    same_state(&registry, &capped_three());
}

#[test]
fn of_two_sets_imposed_together_the_lines_of_the_one_that_stays_leave_again() {
    // One imposition gives a pace to `pace` and one to `lean`, both over the caps of the
    // session: the line of `pace` leaves for its pace, which the cap of the project holds and
    // which stays; the line of `lean` leaves, its default cap still breaks it, and its pace
    // leaves. Every line comes back, and the pace that stays takes its line out again: the
    // state of a registry where only that pace is imposed (point 54 (a)).
    let lean_only = [("lean", LeanSettings::DECL)];
    let mut registry = capped_lines(&lean_only);
    impose_on_main(
        &mut registry,
        &[("pace.rate", OVER_THE_CAP), ("lean.rate", OVER_THE_CAP)],
    );
    let (_, _, out) = run(&mut registry, vec![], 0);
    let said = noted_refusals(&out);
    assert!(said.contains(&&*lean_refused()), "{said:?}");
    let (rate, cap) = pace_of_main(&registry);
    assert_eq!((rate, cap), (Some(OVER_THE_CAP), Some(OVER_THE_CAP + 1)));
    let (lean, lean_cap) = lean_of_main(&registry);
    assert!(under(rate, cap, &[]).is_ok() && under(lean, lean_cap, &[]).is_ok());
    let mut fresh = capped_lines(&lean_only);
    impose_on_main(&mut fresh, &[("pace.rate", OVER_THE_CAP)]);
    run(&mut fresh, vec![], 0);
    same_state(&registry, &fresh);
}

#[test]
fn the_values_imposed_that_leave_are_each_said() {
    // The pace and the cap of `lean` both imposed, the pace over the cap: both leave, each said
    // with its value (point 54 (b)), and the state is that of no imposition.
    let mut registry = capped_three();
    let low_cap = OVER_THE_CAP - 1;
    impose_on_main(
        &mut registry,
        &[("lean.rate", OVER_THE_CAP), ("lean.cap", low_cap)],
    );
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert_eq!(
        noted_refusals(&out),
        [imposition_left(
            "lean.settings",
            &[
                left_alone("lean.cap", low_cap),
                left_alone("lean.rate", OVER_THE_CAP)
            ]
        )]
    );
    let (rate, cap) = lean_of_main(&registry);
    assert!(under(rate, cap, &[]).is_ok());
    same_state(&registry, &capped_three());
}

#[test]
fn a_key_released_alone_comes_back_and_is_said() {
    // The cap of `lean` imposed over a pace of the project; a new imposition no longer holds
    // it, and the default cap breaks the pace: the cap imposed before comes back, said as
    // released (point 54 (b)), never as an empty list.
    let mut registry = capped_three();
    run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::Clear(
            t3dd_settings::ClearRequest {
                what: t3dd_settings::ClearWhat::One(t3dd_settings::SettingTarget::Name(Box::from(
                    "lean.cap@main",
                ))),
                source: t3dd_settings::Source::Session,
            },
        )],
        0,
    );
    let high_cap = OVER_THE_CAP + 2;
    impose_on_main(&mut registry, &[("lean.cap", high_cap)]);
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert!(noted_refusals(&out).is_empty(), "{:?}", out.notes);
    let project = file(
        registry.decl_index(),
        FileLayer::Project,
        "settings/project.toml",
        &[
            ("pace.cap", SettingValue::Unsigned(OVER_THE_CAP + 1)),
            ("lean.rate", SettingValue::Unsigned(SESSION_CAP)),
        ],
    );
    let (replies, _, _) = run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::SwapSource(prepared(project))],
        0,
    );
    assert_eq!(crate::swap_refused(&replies), []);
    impose_on_main(&mut registry, &[("pace.rate", UNDER_THE_CAP)]);
    let (_, _, out) = run(&mut registry, vec![], 0);
    let said = noted_refusals(&out);
    assert!(
        said.contains(&&*imposition_left(
            "lean.settings",
            &[released_for("lean.cap", high_cap)]
        )),
        "{said:?}"
    );
    let (rate, cap) = lean_of_main(&registry);
    assert_eq!((rate, cap), (Some(SESSION_CAP), Some(high_cap)));
    assert!(under(rate, cap, &[]).is_ok());
}

/// A reach per world its rule takes from the pace of `lean`: twice it.
fn reach_of_lean(view: &FactView<'_>) -> SettingValue {
    twice_setting(view, "lean.rate")
}

/// A reach that follows the pace of `lean`, under a limit the session lowers in `main`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "reach.settings", version = 1, default)]
#[settings(domain = "reach", group = none, check = reach_valid)]
pub struct ReachSettings {
    /// Twice the pace of `lean`.
    #[reflect(range(0..=128), unit = "none")]
    #[setting(default = derived(reach_of_lean, reads = ["lean.rate"]), scope = track,
              origin = "reasoning: a test", sources = "project, scene, session", writer = player)]
    pub span: u32,
    /// The limit.
    #[reflect(range(0..=128), unit = "none")]
    #[setting(default = 20, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = player)]
    pub limit: u32,
}

/// The reach under its limit.
fn reach_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(ReachSettings::SPAN.field).as_unsigned(),
        set.read(ReachSettings::LIMIT.field).as_unsigned(),
        &["reach.span", "reach.limit"],
    )
}

/// The limit of the reach the session gives `main`: under twice the pace imposed.
const SESSION_REACH: u64 = 10;

/// `lean` and the reach that follows it, the limit of the reach lowered by the session.
fn reaching() -> SettingsRegistry {
    let mut registry = capped_with(&[("lean", LeanSettings::DECL), ("reach", ReachSettings::DECL)]);
    run(
        &mut registry,
        vec![set(
            "reach.limit@main",
            SettingValue::Unsigned(SESSION_REACH),
        )],
        0,
    );
    registry
}

#[test]
fn a_line_that_left_before_the_imposition_left_comes_back() {
    // The pace imposed on `lean` makes the reach break the limit of the session: the reach,
    // judged first, takes that line out. Then `lean` refuses the pace over its default cap,
    // and the pace leaves: the line of the reach comes back with it, as if nothing had been
    // imposed, and the series says the imposition alone (point 54 (a)).
    let mut registry = reaching();
    const { assert!(TWICE * OVER_THE_CAP >= SESSION_REACH) };
    assert!(TWICE * OVER_THE_CAP < u64::from(ReachSettings::LIMIT_DEFAULT));
    impose_on_main(&mut registry, &[("lean.rate", OVER_THE_CAP)]);
    let (_, _, out) = run(&mut registry, vec![], 0);
    assert_eq!(noted_refusals(&out), [lean_refused()]);
    let (span, limit) = two_of_main(&registry, "reach.span", "reach.limit");
    assert_eq!(limit, Some(SESSION_REACH));
    assert!(under(span, limit, &[]).is_ok());
    let (rate, cap) = lean_of_main(&registry);
    assert!(under(rate, cap, &[]).is_ok());
    same_state(&registry, &reaching());
}

/// A chain of derived defaults under a check: `cx.half` reads `cx.top`, `cx.low` reads
/// `cx.half`, and `cx.low` stays under `cx.top`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "cx.settings", version = 1, default)]
#[settings(domain = "cx", group = none, check = cx_valid)]
pub struct CxSettings {
    /// What the chain starts from.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 20, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub top: u32,
    /// Half of `cx.top`.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(half_of_top, reads = ["cx.top"]), origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub half: u32,
    /// `cx.half` again: a rule that reads another rule.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(low_of_half, reads = ["cx.half"]), origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub low: u32,
}

/// The check of the chain: its end under its start.
fn cx_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(CxSettings::LOW.field).as_unsigned(),
        set.read(CxSettings::TOP.field).as_unsigned(),
        &["cx.low", "cx.top"],
    )
}

/// Half of `cx.top`.
fn half_of_top(view: &FactView<'_>) -> SettingValue {
    let top = view
        .setting("cx.top")
        .and_then(SettingValue::as_unsigned)
        .unwrap_or_default();
    SettingValue::Unsigned(top / 2)
}

/// `cx.half` again.
fn low_of_half(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(
        view.setting("cx.half")
            .and_then(SettingValue::as_unsigned)
            .unwrap_or_default(),
    )
}

/// A dry run of `cx.top` lowered recomputes the chain in the order of its dependencies:
/// `cx.half` on the value tried, then `cx.low` on `cx.half` recomputed, even posed `auto` by the
/// session (an `auto` at a position, resolved by its rule as the default is); the check sees 2
/// under 4 and admits it, outside the task and inside a pass, as the write itself
/// (`docs/design/reglages.md`, the amendment of the dry recomputation). Fault posed: a rule
/// that reads another rule given its running value → `cx.low` at 10, refused; or an `auto` of
/// the session not recomputed → the same.
#[test]
fn a_dry_run_recomputes_a_chain_of_derived_defaults() {
    let mut registry = freeze(with(&[("cx", CxSettings::DECL)]));
    let (replies, _, _) = run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::Write(
            t3dd_settings::WriteRequest {
                target: t3dd_settings::SettingTarget::Name(Box::from("cx.low")),
                value: t3dd_settings::EntryValue::Auto,
                source: t3dd_settings::Source::Session,
                dry_run: false,
            },
        )],
        0,
    );
    assert!(
        matches!(&replies[..], [t3dd_settings::ReplyOutcome::Written(Ok(_))]),
        "{replies:?}"
    );
    for tried in crate::dry_runs(
        &mut registry,
        t3dd_settings::Source::Session,
        "cx.top",
        SettingValue::Unsigned(4),
    ) {
        assert!(tried.is_ok(), "{tried:?}");
    }
    // Still refused where the chain breaks the check: at a top of 0, the chain is 0, not under it.
    for tried in crate::dry_runs(
        &mut registry,
        t3dd_settings::Source::Session,
        "cx.top",
        SettingValue::Unsigned(0),
    ) {
        let Err(t3dd_settings::Refusal::InvalidCombination { error }) = tried else {
            panic!("the chain at 0 is not under 0: {tried:?}");
        };
        assert!(error.settings.contains(&"cx.low"), "{error:?}");
    }
    // Written, the resolution gives what the dry run judged.
    let (replies, _, _) = run(
        &mut registry,
        vec![crate::set("cx.top", SettingValue::Unsigned(4))],
        0,
    );
    assert!(
        matches!(&replies[..], [t3dd_settings::ReplyOutcome::Written(Ok(_))]),
        "{replies:?}"
    );
    assert_eq!(value(&registry, "cx.low"), SettingValue::Unsigned(2));
}

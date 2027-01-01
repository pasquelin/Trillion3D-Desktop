//! The scopes of a value: per world, per output, per user profile; their addresses, their
//! birth, and the versions each one applies.

use t3dd_base::{HostProfile, TrackId};
use t3dd_settings::{
    Address, CommandLineSetting, EntryValue, FactSet, FactValue, FileLayer, PublishTarget, Refusal,
    ReplyOutcome, SettingKey, SettingValue, SettingsPublisher, SettingsRegistry, TrackName, codes,
};

use crate::sets::{ACCESS_SET, FRAME_SET, SHADOW_SET};
use crate::{builder, file, freeze, key, prepared, registry_with, run, set, value, write};
use t3dd_base::test_support::name_key;
use t3dd_settings::test_support::{registry_of_sets, user_profile};

/// A registry frozen with the outputs `main` and `wall` born, and the key of their rate.
fn two_outputs() -> (SettingsRegistry, SettingKey) {
    let mut registry = freeze(builder(HostProfile::Development));
    let rate = key(&registry, "frame.output.rate_hz");
    registry.output_born(name_key("main"));
    registry.output_born(name_key("wall"));
    (registry, rate)
}

/// The fact of the scale of the text of the platform falls to 1.0, read by a pass.
fn text_scale_falls(registry: &mut SettingsRegistry) {
    let facts = FactSet::new().with("platform.a11y.text_scale", FactValue::Float(1.0));
    run(
        registry,
        vec![t3dd_settings::SettingsEntry::Facts(facts)],
        0,
    );
}

#[test]
fn track_setting_differs_per_track() {
    let mut registry = freeze(builder(HostProfile::Development));
    let cascades = key(&registry, "shadow.cascades");
    let mut main = registry.track_born(TrackId::MAIN, Some(name_key("main")), None);
    let mut preview = registry.track_born(TrackId::from_raw(1), Some(name_key("preview")), None);
    let (_, version, _) = run(
        &mut registry,
        vec![
            set("shadow.cascades", SettingValue::Unsigned(2)),
            set("shadow.cascades@preview", SettingValue::Unsigned(6)),
        ],
        0,
    );
    let Some(mut version) = version else {
        panic!("a version");
    };
    let address = |name| Address::Track(TrackName::Named(name_key(name)));
    assert_eq!(
        registry.effective(cascades, address("main")),
        Some(&SettingValue::Unsigned(2))
    );
    assert_eq!(
        registry.effective(cascades, address("preview")),
        Some(&SettingValue::Unsigned(6))
    );
    assert_eq!(
        registry.effective(
            cascades,
            Address::Track(TrackName::Id(TrackId::from_raw(1)))
        ),
        Some(&SettingValue::Unsigned(6))
    );
    // Each world applies its own buffer, at its own step.
    for (target, copies, expected) in [
        (TrackId::MAIN, &mut main, 2_u8),
        (TrackId::from_raw(1), &mut preview, 6),
    ] {
        let Some(mut delta) = version.take_delta(PublishTarget::Track(target)) else {
            panic!("a buffer for {target}");
        };
        copies.apply_delta(&mut delta);
        let Some(copy) = copies.get(&SHADOW_SET) else {
            panic!("a copy of the shadows");
        };
        assert_eq!(
            copy.read(t3dd_settings::FieldIndex(1)),
            SettingValue::Unsigned(u64::from(expected))
        );
    }
    // The provenance gives one row per world, and the common one.
    let Some(provenance) = registry.provenance(cascades, Address::Common) else {
        panic!("a provenance");
    };
    assert_eq!(provenance.rows.len(), 3);
}

#[test]
fn track_addresses_refused_when_wrong() {
    let mut registry = freeze(builder(HostProfile::Development));
    registry.track_born(TrackId::MAIN, Some(name_key("main")), None);
    assert!(matches!(
        write(
            &mut registry,
            "shadow.softness@main",
            SettingValue::Float(0.25)
        ),
        Err(Refusal::NotPerTrack)
    ));
    assert!(matches!(
        write(
            &mut registry,
            "shadow.cascades@absent",
            SettingValue::Unsigned(2)
        ),
        Err(Refusal::UnknownTrack)
    ));
}

#[test]
fn global_setting_refused_from_scene() {
    let mut registry = freeze(builder(HostProfile::Development));
    let index = registry.decl_index().clone();
    let scene = file(
        &index,
        FileLayer::Scene(TrackId::MAIN),
        "scenes/main.scene",
        &[
            ("shadow.softness", SettingValue::Float(0.25)),
            ("shadow.cascades", SettingValue::Unsigned(3)),
        ],
    );
    registry.track_born(TrackId::MAIN, None, Some(*prepared(scene)));
    let cascades = key(&registry, "shadow.cascades");
    let world = Address::Track(TrackName::Id(TrackId::MAIN));
    assert_eq!(
        registry.effective(cascades, world),
        Some(&SettingValue::Unsigned(3))
    );
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.5)
    );
    // A scene table swapped in later reports the refused entry and applies the rest.
    let scene = file(
        &index,
        FileLayer::Scene(TrackId::MAIN),
        "scenes/main.scene",
        &[
            ("shadow.softness", SettingValue::Float(0.25)),
            ("shadow.cascades", SettingValue::Unsigned(5)),
        ],
    );
    let (replies, _, _) = run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::SwapSource(prepared(scene))],
        0,
    );
    let [ReplyOutcome::Swapped(swap)] = replies.as_slice() else {
        panic!("a swap: {replies:?}");
    };
    assert!(
        swap.errors
            .iter()
            .any(|error| error.code == codes::NOT_PER_TRACK)
    );
    assert_eq!(
        registry.effective(cascades, world),
        Some(&SettingValue::Unsigned(5))
    );
    // A setting per world whose sources leave the scene out is refused from it.
    let scene = file(
        &index,
        FileLayer::Scene(TrackId::MAIN),
        "scenes/main.scene",
        &[(
            "kit.steps",
            SettingValue::List(Box::new([SettingValue::Unsigned(3)])),
        )],
    );
    let (replies, _, _) = run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::SwapSource(prepared(scene))],
        0,
    );
    assert!(matches!(
        replies.as_slice(),
        [ReplyOutcome::Swapped(swap)]
            if swap.errors.iter().any(|error| error.code == codes::SOURCE_NOT_ALLOWED)
    ));
}

#[test]
fn command_line_entry_waits_for_its_track() {
    let mut second = builder(HostProfile::Development);
    second.add_command_line(&[CommandLineSetting {
        target: Box::from("shadow.cascades@preview"),
        value: EntryValue::Value(SettingValue::Unsigned(7)),
        argument: 1,
    }]);
    let mut registry = freeze(second);
    registry.track_born(TrackId::from_raw(3), Some(name_key("preview")), None);
    let cascades = key(&registry, "shadow.cascades");
    let world = Address::Track(TrackName::Id(TrackId::from_raw(3)));
    assert_eq!(
        registry.effective(cascades, world),
        Some(&SettingValue::Unsigned(7))
    );
    assert_eq!(
        registry.effective(cascades, Address::Common),
        Some(&SettingValue::Unsigned(4))
    );
}

#[test]
fn command_line_value_refused_fails_the_freeze() {
    let mut second = builder(HostProfile::Development);
    second.add_command_line(&[CommandLineSetting {
        target: Box::from("shadow.cascades"),
        value: EntryValue::Value(SettingValue::Unsigned(99)),
        argument: 2,
    }]);
    let Err(t3dd_settings::SettingsError::CommandLine {
        argument, refusal, ..
    }) = second.freeze()
    else {
        panic!("refused");
    };
    assert_eq!(argument, 2);
    assert!(matches!(*refusal, Refusal::OutOfRange { .. }));
}

#[test]
fn output_scope_resolves_per_output() {
    let (mut registry, rate) = two_outputs();
    let wall = Address::Output(name_key("wall"));
    let main = Address::Output(name_key("main"));
    assert!(
        write(
            &mut registry,
            "frame.output.rate_hz@output:wall",
            SettingValue::Unsigned(60)
        )
        .is_ok()
    );
    assert_eq!(
        registry.effective(rate, wall),
        Some(&SettingValue::Rate(t3dd_base::Rate::new_const(60, 1)))
    );
    assert_eq!(registry.effective(rate, main), Some(&SettingValue::Empty));
}

#[test]
fn output_born_gets_resolution() {
    let mut registry = freeze(builder(HostProfile::Development));
    assert!(
        write(
            &mut registry,
            "frame.output.rate_hz",
            SettingValue::Unsigned(120)
        )
        .is_ok()
    );
    let copies = registry.output_born(name_key("headset"));
    let Some(copy) = copies.get(&FRAME_SET) else {
        panic!("a copy of the frame");
    };
    assert_eq!(
        copy.read(t3dd_settings::FieldIndex(4)),
        SettingValue::Rate(t3dd_base::Rate::new_const(120, 1))
    );
}

#[test]
fn output_common_entry_applies_to_every_stage() {
    let (mut registry, rate) = two_outputs();
    assert!(
        write(
            &mut registry,
            "frame.output.rate_hz",
            SettingValue::Unsigned(90)
        )
        .is_ok()
    );
    let ninety = SettingValue::Rate(t3dd_base::Rate::new_const(90, 1));
    for stage in ["main", "wall"] {
        assert_eq!(
            registry.effective(rate, Address::Output(name_key(stage))),
            Some(&ninety)
        );
    }
    assert!(
        write(
            &mut registry,
            "frame.output.rate_hz@output:wall",
            SettingValue::Unsigned(60)
        )
        .is_ok()
    );
    assert_eq!(
        registry.effective(rate, Address::Output(name_key("main"))),
        Some(&ninety)
    );
    assert_eq!(
        registry.effective(rate, Address::Output(name_key("wall"))),
        Some(&SettingValue::Rate(t3dd_base::Rate::new_const(60, 1)))
    );
    let Some(provenance) = registry.provenance(rate, Address::Common) else {
        panic!("a provenance");
    };
    // The common row and one per live stage.
    assert_eq!(
        provenance
            .rows
            .iter()
            .filter(|row| row.target.is_some())
            .count(),
        2
    );
}

#[test]
fn unknown_output_address_refused() {
    let mut registry = freeze(builder(HostProfile::Development));
    registry.output_born(name_key("main"));
    assert!(matches!(
        write(
            &mut registry,
            "frame.output.rate_hz@output:absent",
            SettingValue::Unsigned(60)
        ),
        Err(Refusal::UnknownOutput)
    ));
    assert!(matches!(
        write(
            &mut registry,
            "shadow.softness@output:main",
            SettingValue::Float(0.25)
        ),
        Err(Refusal::NotPerOutput)
    ));
}

#[test]
fn user_scope_resolves_per_profile() {
    let mut registry = freeze(builder(HostProfile::Development));
    let scale = key(&registry, "ui_access.text_scale");
    registry.user_born(user_profile("p1"), None);
    registry.user_born(user_profile("p2"), None);
    assert!(
        write(
            &mut registry,
            "ui_access.text_scale",
            SettingValue::Float(1.25)
        )
        .is_ok()
    );
    assert!(
        write(
            &mut registry,
            "ui_access.text_scale@user:p2",
            SettingValue::Float(2.0)
        )
        .is_ok()
    );
    assert_eq!(
        registry.effective(scale, Address::User(user_profile("p1"))),
        Some(&SettingValue::Float(1.25))
    );
    assert_eq!(
        registry.effective(scale, Address::User(user_profile("p2"))),
        Some(&SettingValue::Float(2.0))
    );
    let Some(provenance) = registry.provenance(scale, Address::Common) else {
        panic!("a provenance");
    };
    assert_eq!(
        provenance
            .rows
            .iter()
            .filter(|row| row.target.is_some())
            .count(),
        2
    );
}

#[test]
fn user_profile_starts_from_platform_facts() {
    let mut registry = registry_with(
        FactSet::new()
            .with("platform.a11y.text_scale", FactValue::Float(1.5))
            .with("platform.a11y.high_contrast", FactValue::Bool(true)),
    );
    let scale = key(&registry, "ui_access.text_scale");
    let Ok((copies, written)) = registry.user_create(user_profile("player")) else {
        panic!("a new profile is created");
    };
    assert_eq!(written.len(), 2);
    assert!(written.contains(&(scale, SettingValue::Float(1.5))));
    let Some(copy) = copies.get(&ACCESS_SET) else {
        panic!("a copy of the accessibility");
    };
    assert_eq!(
        copy.read(t3dd_settings::FieldIndex(0)),
        SettingValue::Float(1.5)
    );
    // The fact changes later: the profile keeps its starting value.
    text_scale_falls(&mut registry);
    let person = Address::User(user_profile("player"));
    assert_eq!(
        registry.effective(scale, person),
        Some(&SettingValue::Float(1.5))
    );
    assert_eq!(
        registry
            .position(scale, person)
            .map(|position| position.source()),
        Some(t3dd_settings::Source::User)
    );
    // A profile made afterwards starts from the new fact.
    assert!(registry.user_create(user_profile("guest")).is_ok());
    assert_eq!(
        registry.effective(scale, Address::User(user_profile("guest"))),
        Some(&SettingValue::Float(1.0))
    );
}

#[test]
fn unknown_user_address_refused() {
    let mut registry = freeze(builder(HostProfile::Development));
    registry.user_born(user_profile("p1"), None);
    assert!(matches!(
        write(
            &mut registry,
            "ui_access.text_scale@user:absent",
            SettingValue::Float(2.0)
        ),
        Err(Refusal::UnknownUser)
    ));
    assert!(matches!(
        write(
            &mut registry,
            "shadow.softness@user:p1",
            SettingValue::Float(0.25)
        ),
        Err(Refusal::NotPerUser)
    ));
}

#[test]
fn removed_contexts_go() {
    let mut registry = freeze(builder(HostProfile::Development));
    registry.track_born(TrackId::MAIN, Some(name_key("main")), None);
    registry.track_born(TrackId::from_raw(1), Some(name_key("preview")), None);
    registry.track_removed(TrackId::MAIN);
    let cascades = key(&registry, "shadow.cascades");
    assert_eq!(
        registry.effective(cascades, Address::Track(TrackName::Id(TrackId::MAIN))),
        None
    );
    assert!(
        write(
            &mut registry,
            "shadow.cascades@preview",
            SettingValue::Unsigned(5)
        )
        .is_ok()
    );
    assert_eq!(
        registry.effective(
            cascades,
            Address::Track(TrackName::Id(TrackId::from_raw(1)))
        ),
        Some(&SettingValue::Unsigned(5))
    );
    registry.output_born(name_key("wall"));
    registry.output_removed(name_key("wall"));
    let rate = key(&registry, "frame.output.rate_hz");
    assert_eq!(
        registry.effective(rate, Address::Output(name_key("wall"))),
        None
    );
    assert!(matches!(
        write(
            &mut registry,
            "frame.output.rate_hz@output:wall",
            SettingValue::Unsigned(60)
        ),
        Err(Refusal::UnknownOutput)
    ));
    registry.user_born(user_profile("p1"), None);
    registry.user_removed(user_profile("p1"));
    assert!(matches!(
        write(
            &mut registry,
            "ui_access.text_scale@user:p1",
            SettingValue::Float(2.0)
        ),
        Err(Refusal::UnknownUser)
    ));
}

#[test]
fn a_user_profile_is_created_once() {
    let mut registry =
        registry_with(FactSet::new().with("platform.a11y.text_scale", FactValue::Float(1.5)));
    assert!(registry.user_create(user_profile("player")).is_ok());
    let scale = key(&registry, "ui_access.text_scale");
    let person = Address::User(user_profile("player"));
    let before = registry.effective(scale, person).cloned();
    // The fact changes, then the profile is created again: refused, its values kept.
    text_scale_falls(&mut registry);
    let Err(error) = registry.user_create(user_profile("player")) else {
        panic!("a live profile is not created again");
    };
    assert_eq!(error.code(), Some(codes::USER_PROFILE_EXISTS));
    assert_eq!(registry.effective(scale, person).cloned(), before);
    assert_eq!(before, Some(SettingValue::Float(1.5)));
}

#[test]
fn outputs_and_profiles_copy_only_their_sets() {
    let mut registry = freeze(builder(HostProfile::Development));
    let output = registry.output_born(name_key("wall"));
    assert!(output.get(&FRAME_SET).is_some());
    assert!(output.get(&SHADOW_SET).is_none());
    let person = registry.user_born(user_profile("p1"), None);
    assert!(person.get(&ACCESS_SET).is_some());
    assert!(person.get(&SHADOW_SET).is_none());
    let world = registry.track_born(TrackId::MAIN, None, None);
    assert!(world.get(&SHADOW_SET).is_some() && world.get(&ACCESS_SET).is_some());
}

#[test]
fn a_world_reads_the_new_common_value_of_its_set() {
    let mut registry = freeze(builder(HostProfile::Development));
    registry.track_born(TrackId::MAIN, None, None);
    assert!(write(&mut registry, "shadow.softness", SettingValue::Float(0.75)).is_ok());
    let Some(current) = registry.current(&SHADOW_SET, Some(TrackId::MAIN)) else {
        panic!("the shadows of the world");
    };
    assert_eq!(
        current.read(t3dd_settings::FieldIndex(2)),
        SettingValue::Float(0.75)
    );
}

#[test]
fn a_world_copy_is_never_read_stale_in_an_open_pass() {
    let mut registry = freeze(builder(HostProfile::Development));
    registry.track_born(TrackId::MAIN, None, None);
    let mut out = t3dd_settings::VersionOut::new();
    registry.open_pass(t3dd_base::Nanos(1), false, &mut out);
    let _ = registry.apply_entry(
        1,
        crate::set("shadow.softness", SettingValue::Float(0.75)),
        &mut out,
    );
    // The copy of the world has not taken the common value yet: not given.
    assert!(registry.current(&SHADOW_SET, Some(TrackId::MAIN)).is_none());
    let _ = registry.close_pass(&mut out);
    let Some(current) = registry.current(&SHADOW_SET, Some(TrackId::MAIN)) else {
        panic!("the shadows of the world");
    };
    assert_eq!(
        current.read(t3dd_settings::FieldIndex(2)),
        SettingValue::Float(0.75)
    );
}

#[test]
fn a_profile_file_poses_only_settings_per_user() {
    let mut registry = freeze(builder(HostProfile::Development));
    let index = registry.decl_index().clone();
    let person = user_profile("p1");
    let own = file(
        &index,
        FileLayer::UserProfile(person),
        "users/p1.toml",
        &[
            ("shadow.softness", SettingValue::Float(0.25)),
            ("ui_access.text_scale", SettingValue::Float(2.0)),
        ],
    );
    registry.user_born(person, None);
    let (replies, _, _) = run(
        &mut registry,
        vec![t3dd_settings::SettingsEntry::SwapSource(prepared(own))],
        0,
    );
    let [ReplyOutcome::Swapped(swap)] = replies.as_slice() else {
        panic!("a swap: {replies:?}");
    };
    assert_eq!(swap.errors.len(), 1);
    assert_eq!(swap.errors[0].code, codes::NOT_PER_USER);
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.5)
    );
    let scale = key(&registry, "ui_access.text_scale");
    assert_eq!(
        registry.effective(scale, Address::User(person)),
        Some(&SettingValue::Float(2.0))
    );
}

#[test]
fn command_line_setting_of_the_build_says_build_time() {
    // `--set setting.author_files=false`: refused as fixed by the build, before any source,
    // with the code that says to change the configuration of the build.
    let mut second = builder(HostProfile::Development);
    second.add_command_line(&[CommandLineSetting {
        target: Box::from(t3dd_settings::RegistrySettings::AUTHOR_FILES_NAME),
        value: EntryValue::Value(SettingValue::Bool(false)),
        argument: 1,
    }]);
    let Err(t3dd_settings::SettingsError::CommandLine { refusal, .. }) = second.freeze() else {
        panic!("refused");
    };
    assert!(matches!(*refusal, Refusal::BuildTime), "{refusal:?}");
    assert_eq!(refusal.code(), Some(t3dd_settings::codes::BUILD_TIME));
}

/// A value per world and a floor common to every world: a rule `outweighs` across two scopes.
#[derive(Clone, Debug, PartialEq, t3dd_settings::Settings, t3dd_reflect::Reflect)]
#[reflect(name = "spread.settings", version = 1, default)]
#[settings(domain = "spread", group = none, outweighs = spread_outweighs)]
pub struct SpreadSettings {
    /// A value per world.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = player)]
    pub wanted: u32,
    /// The least value, common to every world.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub least: u32,
}

/// `spread.least` acts in place of a `spread.wanted` under it.
fn spread_outweighs(
    set: &dyn t3dd_settings::SettingSetValue,
    field: t3dd_settings::FieldIndex,
) -> Option<t3dd_settings::FieldIndex> {
    let (wanted, least) = (SpreadSettings::WANTED.field, SpreadSettings::LEAST.field);
    let whole = |field| set.read(field).as_unsigned();
    (field == wanted && whole(wanted)? < whole(least)?).then_some(least)
}

/// A rule `outweighs` links settings of one scope only (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
/// `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`): a floor common to every world over a value per world is refused when the
/// set comes in, named by the setting outweighed. Fault seen failing: the set taken in.
#[test]
fn a_rule_of_outweighing_across_scopes_is_refused() {
    let refused = registry_of_sets(
        t3dd_base::HostKind::Game,
        &[("spread", SpreadSettings::DECL)],
        t3dd_settings::FactSet::new(),
        None,
    );
    assert_eq!(
        refused.err(),
        Some(t3dd_settings::SettingsError::OutweighsAcrossScopes(
            "spread.wanted"
        ))
    );
}

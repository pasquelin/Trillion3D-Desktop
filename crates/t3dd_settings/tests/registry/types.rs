//! The types of the second pass: the rational rate, the color space, the optional form, whose
//! empty value is a true value and never the absence of an entry.

use t3dd_base::test_support::TEST_TRACK;
use t3dd_base::{ColorSpace, HostProfile, Rate};
use t3dd_settings::test_support::PROJECT_FILE_PATH;
use t3dd_settings::{
    Address, ClearRequest, ClearWhat, FileLayer, Refusal, SettingTarget, SettingType, SettingValue,
    SettingsEntry, SettingsPublisher, Source, choice_value,
};

use crate::sets::{FRAME_SET, FrameSettings};
use crate::{builder, file, freeze, key, names, run, value, write};
use t3dd_settings::test_support::name_key;

#[test]
fn rate_setting_round_trips_exactly() {
    let mut registry = freeze(builder(HostProfile::Development));
    let film = Rate::new_const(24_000, 1_001);
    let track = TEST_TRACK;
    let mut copies = registry.track_born(track, None, None);
    assert!(
        write(
            &mut registry,
            "frame.output.rate_hz",
            SettingValue::Unsigned(120)
        )
        .is_ok()
    );
    // `120` is 120/1: the canonical form, never a float.
    assert_eq!(
        value(&registry, "frame.output.rate_hz"),
        SettingValue::Rate(Rate::new_const(120, 1))
    );
    assert!(matches!(
        write(
            &mut registry,
            "frame.output.rate_hz",
            SettingValue::Float(23.976)
        ),
        Err(Refusal::WrongType { .. })
    ));
    let (_, version, _) = run(
        &mut registry,
        vec![crate::set("frame.output.rate_hz", SettingValue::Rate(film))],
        0,
    );
    assert_eq!(
        value(&registry, "frame.output.rate_hz"),
        SettingValue::Rate(film)
    );
    // A world receives it exactly.
    let Some(mut version) = version else {
        panic!("a version");
    };
    let Some(mut delta) = version.take_delta(t3dd_settings::PublishTarget::Track(track)) else {
        panic!("a buffer for the world");
    };
    copies.apply_delta(&mut delta);
    let Some(copy) = copies.get(&FRAME_SET) else {
        panic!("a copy of the frame");
    };
    let Some(frame) = t3dd_reflect::value_as::<FrameSettings>(copy) else {
        panic!("the frame settings");
    };
    assert_eq!(frame.output_rate_hz, Some(film));
}

#[test]
fn color_space_setting_lists_its_values() {
    let mut registry = freeze(builder(HostProfile::Development));
    for (rank, space) in ColorSpace::KNOWN.iter().enumerate() {
        assert!(write(&mut registry, "frame.color_space", choice_value(rank)).is_ok());
        assert_eq!(value(&registry, "frame.color_space"), space.to_value());
    }
    assert!(matches!(
        write(
            &mut registry,
            "frame.color_space",
            choice_value(ColorSpace::KNOWN.len())
        ),
        Err(Refusal::NotInChoices)
    ));
    // A space a project names, a key kept in place.
    let studio_log = ColorSpace::Named(name_key("studio_log")).to_value();
    assert!(write(&mut registry, "frame.color_space", studio_log.clone()).is_ok());
    let Some(set) = registry.current(&FRAME_SET, None) else {
        panic!("the frame is present");
    };
    let read = set.read(t3dd_settings::FieldIndex(5));
    assert_eq!(read, studio_log);
    // Never a text: the text is made when a command reads it.
    assert!(matches!(
        write(
            &mut registry,
            "frame.color_space",
            SettingValue::Text("studio_log".into())
        ),
        Err(Refusal::WrongType { .. })
    ));
}

#[test]
fn optional_setting_round_trips_empty() {
    let mut registry = freeze(builder(HostProfile::Development));
    assert_eq!(
        value(&registry, "frame.output.rate_hz"),
        SettingValue::Empty
    );
    let film = SettingValue::Rate(Rate::new_const(24_000, 1_001));
    assert!(write(&mut registry, "frame.output.rate_hz", film.clone()).is_ok());
    assert_eq!(value(&registry, "frame.output.rate_hz"), film);
    assert!(write(&mut registry, "frame.output.rate_hz", SettingValue::Empty).is_ok());
    assert_eq!(
        value(&registry, "frame.output.rate_hz"),
        SettingValue::Empty
    );
    let mut field: Option<Rate> = Some(Rate::new_const(60, 1));
    assert!(field.assign(&SettingValue::Empty).is_ok());
    assert_eq!(field.to_value(), SettingValue::Empty);
    // The empty value is refused on a setting that is not optional.
    assert!(matches!(
        write(&mut registry, "shadow.cascades", SettingValue::Empty),
        Err(Refusal::WrongType { .. })
    ));
}

#[test]
fn optional_setting_empty_is_not_absent() {
    let probe = names();
    let project = file(
        &probe,
        FileLayer::Project,
        PROJECT_FILE_PATH,
        &[("frame.output.rate_hz", SettingValue::Unsigned(120))],
    );
    let mut second = builder(HostProfile::Development);
    second.add_source_file(project);
    let mut registry = freeze(second);
    let rate = key(&registry, "frame.output.rate_hz");
    let hundred_twenty = SettingValue::Rate(Rate::new_const(120, 1));
    assert_eq!(
        registry.effective(rate, Address::Common),
        Some(&hundred_twenty)
    );
    // The session poses the empty value: it beats the project.
    assert!(write(&mut registry, "frame.output.rate_hz", SettingValue::Empty).is_ok());
    assert_eq!(
        registry.effective(rate, Address::Common),
        Some(&SettingValue::Empty)
    );
    assert_eq!(
        registry
            .position(rate, Address::Common)
            .map(|position| position.source()),
        Some(Source::Session)
    );
    // Without an entry in the session, the project decides again.
    let clear = SettingsEntry::Clear(ClearRequest {
        what: ClearWhat::One(SettingTarget::Name(Box::from("frame.output.rate_hz"))),
        source: Source::Session,
    });
    run(&mut registry, vec![clear], 0);
    assert_eq!(
        registry.effective(rate, Address::Common),
        Some(&hundred_twenty)
    );
}

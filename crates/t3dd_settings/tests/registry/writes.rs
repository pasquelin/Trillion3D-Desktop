//! Writes: one function for every path, its refusals named, its answer read back
//! (`docs/design/reglages.md` §3.8).

use t3dd_base::{HostProfile, ModuleName};
use t3dd_reflect::{Admitted, NumericRange};
use t3dd_settings::{
    Address, EntryValue, Refusal, ReloadTarget, Reloaded, ReplyOutcome, SettingTarget,
    SettingValue, SettingsEntry, Source, WriteRequest, WriteStatus,
};

use crate::{builder, freeze, key, run, set, value, write};

fn user_write(name: &str, value: SettingValue) -> SettingsEntry {
    SettingsEntry::Write(WriteRequest {
        target: SettingTarget::Name(Box::from(name)),
        value: EntryValue::Value(value),
        source: Source::User,
        dry_run: false,
    })
}

#[test]
fn identical_write_notifies_nobody() {
    let mut registry = freeze(builder(HostProfile::Development));
    let (_, version, out) = run(
        &mut registry,
        vec![set("shadow.softness", SettingValue::Float(0.25))],
        0,
    );
    assert!(version.is_some());
    assert_eq!(out.events.len(), 1);
    let (replies, version, out) = run(
        &mut registry,
        vec![set("shadow.softness", SettingValue::Float(0.25))],
        0,
    );
    let [ReplyOutcome::Written(Ok(outcome))] = replies.as_slice() else {
        panic!("one write: {replies:?}");
    };
    assert_eq!(outcome.status, WriteStatus::Unchanged);
    assert!(version.is_none());
    assert!(out.events.is_empty());
    assert!(out.changed_sets.is_empty());
}

#[test]
fn masked_write_warns_and_names_source() {
    let mut registry = freeze(builder(HostProfile::Development));
    assert!(write(&mut registry, "shadow.softness", SettingValue::Float(0.75)).is_ok());
    let (replies, version, _) = run(
        &mut registry,
        vec![user_write("shadow.softness", SettingValue::Float(0.25))],
        0,
    );
    let [ReplyOutcome::Written(Ok(outcome))] = replies.as_slice() else {
        panic!("one write: {replies:?}");
    };
    assert_eq!(outcome.status, WriteStatus::Done);
    let Some((position, masking)) = &outcome.masked_by else {
        panic!("masked: {outcome:?}");
    };
    assert_eq!(
        (position.source(), masking),
        (Source::Session, &SettingValue::Float(0.75))
    );
    assert!(version.is_none());
}

#[test]
fn unconvertible_value_refused() {
    let mut registry = freeze(builder(HostProfile::Development));
    for (name, refused) in [
        ("shadow.cascades", SettingValue::Text("abc".into())),
        ("shadow.cascades", SettingValue::Float(2.7)),
        ("render.demo", SettingValue::Text("On".into())),
    ] {
        let outcome = write(&mut registry, name, refused.clone());
        assert!(
            matches!(outcome, Err(Refusal::WrongType { .. })),
            "{name} = {refused}: {outcome:?}"
        );
    }
    assert_eq!(
        value(&registry, "shadow.cascades"),
        SettingValue::Unsigned(4)
    );
}

#[test]
fn out_of_range_refused_with_range() {
    let mut registry = freeze(builder(HostProfile::Development));
    let outcome = write(&mut registry, "shadow.cascades", SettingValue::Unsigned(9));
    let Err(Refusal::OutOfRange {
        admitted: Admitted::Range(range),
    }) = outcome
    else {
        panic!("out of range: {outcome:?}");
    };
    assert_eq!(range, NumericRange::Unsigned { min: 1, max: 8 });
    // Past the width of the field, too.
    assert!(matches!(
        write(
            &mut registry,
            "shadow.cascades",
            SettingValue::Unsigned(300)
        ),
        Err(Refusal::OutOfRange { .. })
    ));
    assert!(matches!(
        write(
            &mut registry,
            "frame.log_label",
            SettingValue::Text("x".repeat(40).into())
        ),
        Err(Refusal::TextTooLong { max: 32 })
    ));
}

#[test]
fn invalid_combination_names_settings() {
    let mut registry = freeze(builder(HostProfile::Development));
    let outcome = write(
        &mut registry,
        "task.throttle.release_factor",
        SettingValue::Float(2.0),
    );
    let Err(Refusal::InvalidCombination { error }) = outcome else {
        panic!("refused: {outcome:?}");
    };
    assert!(error.settings.contains(&"task.throttle.slowdown_factor"));
    assert_eq!(
        value(&registry, "task.throttle.release_factor"),
        SettingValue::Float(1.1)
    );
    // Raising the other first makes the combination valid.
    assert!(
        write(
            &mut registry,
            "task.throttle.slowdown_factor",
            SettingValue::Float(4.0)
        )
        .is_ok()
    );
    assert!(
        write(
            &mut registry,
            "task.throttle.release_factor",
            SettingValue::Float(2.0)
        )
        .is_ok()
    );
}

#[test]
fn not_writable_by_player_in_shipped_game() {
    let mut registry = freeze(builder(HostProfile::ShippedGame));
    assert!(matches!(
        write(
            &mut registry,
            "task.service_workers",
            SettingValue::Unsigned(4)
        ),
        Err(Refusal::NotWritableByPlayer)
    ));
    assert!(write(&mut registry, "shadow.softness", SettingValue::Float(0.25)).is_ok());
    // Every setting stays readable.
    assert_eq!(
        value(&registry, "task.service_workers"),
        SettingValue::Unsigned(2)
    );
}

#[test]
fn unknown_name_gets_close_names() {
    let mut registry = freeze(builder(HostProfile::Development));
    let outcome = write(&mut registry, "shadow.cascdes", SettingValue::Unsigned(2));
    let Err(Refusal::Unknown { suggestions }) = outcome else {
        panic!("unknown: {outcome:?}");
    };
    let names: Vec<&str> = suggestions.iter().map(|key| registry.name(key)).collect();
    assert_eq!(names, ["shadow.cascades"]);
}

#[test]
fn source_not_allowed_and_build_time() {
    let mut registry = freeze(builder(HostProfile::Development));
    assert!(matches!(
        write(
            &mut registry,
            "setting.author_files",
            SettingValue::Bool(false)
        ),
        Err(Refusal::SourceNotAllowed { .. })
    ));
    let (replies, _, _) = run(
        &mut registry,
        vec![SettingsEntry::Write(WriteRequest {
            target: SettingTarget::Name(Box::from("frame.sim.rate_hz")),
            value: EntryValue::Value(SettingValue::Unsigned(60)),
            source: Source::User,
            dry_run: false,
        })],
        0,
    );
    assert!(matches!(
        &replies[..],
        [ReplyOutcome::Written(Err(Refusal::SourceNotAllowed { .. }))]
    ));
}

#[test]
fn pending_reload_visible_until_target_reloads() {
    let mut registry = freeze(builder(HostProfile::Development));
    let atlas = key(&registry, "shadow.atlas_size");
    let outcome = write(
        &mut registry,
        "shadow.atlas_size",
        SettingValue::Unsigned(4_096),
    );
    let Ok(outcome) = outcome else {
        panic!("written: {outcome:?}");
    };
    assert_eq!(outcome.pending, Some(ReloadTarget::Module));
    assert_eq!(outcome.running, Some(SettingValue::Unsigned(2_048)));
    assert_eq!(
        registry.running(atlas, Address::Common),
        Some(&SettingValue::Unsigned(2_048))
    );
    assert_eq!(
        registry.effective(atlas, Address::Common),
        Some(&SettingValue::Unsigned(4_096))
    );
    let reload = SettingsEntry::Reloaded(Reloaded {
        target: ReloadTarget::Module,
        module: Some(ModuleName("shadow")),
        track: None,
    });
    let (replies, version, _) = run(&mut registry, vec![reload], 0);
    assert!(matches!(
        &replies[..],
        [ReplyOutcome::Reloaded { applied: 1 }]
    ));
    assert!(version.is_some());
    assert_eq!(
        registry.running(atlas, Address::Common),
        Some(&SettingValue::Unsigned(4_096))
    );
}

#[test]
fn session_host_reload_warns_lost_at_close() {
    let mut registry = freeze(builder(HostProfile::Development));
    let outcome = write(
        &mut registry,
        "frame.log_label",
        SettingValue::Text("trace".into()),
    );
    let Ok(outcome) = outcome else {
        panic!("written: {outcome:?}");
    };
    assert!(outcome.lost_at_close);
    assert_eq!(outcome.pending, Some(ReloadTarget::Host));
}

#[test]
fn auto_value_returns_to_rule() {
    let mut registry = freeze(builder(HostProfile::Development));
    assert!(
        write(
            &mut registry,
            "shadow.atlas_size",
            SettingValue::Unsigned(1_024)
        )
        .is_ok()
    );
    let (replies, _, _) = run(
        &mut registry,
        vec![SettingsEntry::Write(WriteRequest {
            target: SettingTarget::Name(Box::from("shadow.atlas_size")),
            value: EntryValue::Auto,
            source: Source::Session,
            dry_run: false,
        })],
        0,
    );
    assert!(
        matches!(&replies[..], [ReplyOutcome::Written(Ok(_))]),
        "{replies:?}"
    );
    assert_eq!(
        value(&registry, "shadow.atlas_size"),
        SettingValue::Unsigned(2_048)
    );
    // `auto` on a setting without a rule is refused.
    let (replies, _, _) = run(
        &mut registry,
        vec![SettingsEntry::Write(WriteRequest {
            target: SettingTarget::Name(Box::from("shadow.softness")),
            value: EntryValue::Auto,
            source: Source::Session,
            dry_run: false,
        })],
        0,
    );
    assert!(matches!(
        &replies[..],
        [ReplyOutcome::Written(Err(Refusal::WrongType { .. }))]
    ));
}

#[test]
fn dry_run_poses_nothing() {
    let mut registry = freeze(builder(HostProfile::Development));
    let (replies, version, _) = run(
        &mut registry,
        vec![SettingsEntry::Write(WriteRequest {
            target: SettingTarget::Name(Box::from("shadow.softness")),
            value: EntryValue::Value(SettingValue::Float(0.25)),
            source: Source::Session,
            dry_run: true,
        })],
        0,
    );
    let [ReplyOutcome::Written(Ok(outcome))] = replies.as_slice() else {
        panic!("one write: {replies:?}");
    };
    assert_eq!(outcome.value, SettingValue::Float(0.25));
    assert!(version.is_none());
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.5)
    );
}

#[test]
fn module_off_says_so() {
    let mut registry = freeze(builder(HostProfile::Development));
    registry.set_module_on(ModuleName("shadow"), false);
    let outcome = write(&mut registry, "shadow.softness", SettingValue::Float(0.25));
    assert!(matches!(outcome, Ok(outcome) if outcome.module_off));
}

#[test]
fn registry_settings_apply_to_the_registry() {
    let mut registry = freeze(builder(HostProfile::Development));
    assert!(
        write(
            &mut registry,
            "setting.suggestions",
            SettingValue::Unsigned(0)
        )
        .is_ok()
    );
    let outcome = write(&mut registry, "shadow.cascdes", SettingValue::Unsigned(2));
    assert!(matches!(outcome, Err(Refusal::Unknown { suggestions }) if suggestions.is_empty()));
}

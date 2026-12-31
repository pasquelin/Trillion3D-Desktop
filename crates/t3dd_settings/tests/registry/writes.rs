//! Writes: one function for every path, its refusals named, its answer read back
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8).

use t3dd_base::{ColorSpace, HostProfile, ModuleName, TrackId};
use t3dd_reflect::{Admitted, NumericRange};
use t3dd_settings::{
    Address, CommandLineSetting, EntryValue, FieldBits, FieldIndex, FileEntry, FileLayer,
    ParsedSettingsFile, ProfileDef, PublishTarget, Refusal, ReloadTarget, Reloaded, ReplyOutcome,
    SettingTarget, SettingType, SettingValue, SettingsBatch, SettingsEntry, SettingsPublisher,
    SettingsRegistry, Source, SourceSnapshot, VersionOut, WriteRequest, WriteStatus, codes,
    prepare_source,
};

use crate::{builder, dry_runs, file, freeze, key, prepared, run, set, value, write, write_in};
use t3dd_base::test_support::{allocations_and_frees_of, name_key};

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
fn only_changed_fields_flagged() {
    // A world holds its copy of the shadow settings; one field written: its buffer marks that
    // field, and no other, when the world applies it.
    let mut registry = freeze(builder(HostProfile::Development));
    let track = TrackId::MAIN;
    let mut copies = registry.track_born(track, None, None);
    let shadow = &crate::sets::SHADOW_SET;
    let (_, version, _) = run(
        &mut registry,
        vec![set("shadow.softness", SettingValue::Float(0.25))],
        0,
    );
    let Some(mut delta) =
        version.and_then(|mut version| version.take_delta(PublishTarget::Track(track)))
    else {
        panic!("the world has a buffer");
    };
    copies.apply_delta(&mut delta);
    let Some(changed) = copies.changed(shadow) else {
        panic!("the world holds the set");
    };
    assert_eq!(changed.iter().collect::<Vec<_>>(), [FieldIndex(2)]);
    // Cleared at the next step: a write of the same value publishes nothing; a write of
    // another field marks that field alone, never the one marked before.
    copies.clear_changed();
    let (_, version, _) = run(
        &mut registry,
        vec![set("shadow.softness", SettingValue::Float(0.25))],
        0,
    );
    assert!(version.is_none());
    assert!(copies.changed(shadow).is_some_and(FieldBits::is_clear));
    let (_, version, _) = run(
        &mut registry,
        vec![set("shadow.cascades", SettingValue::Unsigned(6))],
        0,
    );
    let Some(mut delta) =
        version.and_then(|mut version| version.take_delta(PublishTarget::Track(track)))
    else {
        panic!("the world has a buffer");
    };
    copies.apply_delta(&mut delta);
    let Some((_, field)) = registry
        .decl_index()
        .location(key(&registry, "shadow.cascades"))
    else {
        panic!("shadow.cascades has its field");
    };
    let Some(changed) = copies.changed(shadow) else {
        panic!("the world holds the set");
    };
    assert_eq!(changed.iter().collect::<Vec<_>>(), [field]);
}

#[test]
fn every_buffer_applied_is_cleared_at_the_next_clear() {
    // Clears with no buffer between them, then a buffer after each: each buffer's mark is there
    // until the clear after it, and gone after it, however many clears found nothing to clear.
    let mut registry = freeze(builder(HostProfile::Development));
    let track = TrackId::MAIN;
    let mut copies = registry.track_born(track, None, None);
    let shadow = &crate::sets::SHADOW_SET;
    let marked = |copies: &t3dd_settings::PublishedCopies| {
        copies
            .changed(shadow)
            .map(|changed| changed.iter().collect::<Vec<_>>())
    };
    assert_eq!(marked(&copies), Some(Vec::new()));
    for (round, softness) in [0.25, 0.5, 0.75].into_iter().enumerate() {
        copies.clear_changed();
        copies.clear_changed();
        assert_eq!(marked(&copies), Some(Vec::new()), "round {round}");
        let (_, version, _) = run(
            &mut registry,
            vec![set("shadow.softness", SettingValue::Float(softness))],
            0,
        );
        let Some(mut delta) =
            version.and_then(|mut version| version.take_delta(PublishTarget::Track(track)))
        else {
            panic!("the world has a buffer, round {round}");
        };
        copies.apply_delta(&mut delta);
        assert_eq!(marked(&copies), Some(vec![FieldIndex(2)]), "round {round}");
        copies.clear_changed();
        assert_eq!(marked(&copies), Some(Vec::new()), "round {round}");
    }
}

#[test]
fn masked_write_warns_and_names_source() {
    let mut registry = freeze(builder(HostProfile::Development));
    assert!(write(&mut registry, "shadow.softness", SettingValue::Float(0.75)).is_ok());
    let (replies, version, _) = run(
        &mut registry,
        vec![write_in(
            Source::User,
            "shadow.softness",
            EntryValue::Value(SettingValue::Float(0.25)),
        )],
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
fn a_masked_write_into_a_checked_set_is_done_and_says_masked() {
    // The session holds a release factor of 1.2, under the slowdown factor of 1.25. The player
    // writes 2.0, which would break the pair if it were posed by force; the session masks it,
    // so it is not judged: posed in its source, done, masked (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8,
    // the line « masked »; `001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 40 (a) and
    // `001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md` point 55 (a)).
    let mut registry = freeze(builder(HostProfile::Development));
    assert!(
        write(
            &mut registry,
            "task.throttle.release_factor",
            SettingValue::Float(1.2)
        )
        .is_ok()
    );
    let (replies, version, out) = run(
        &mut registry,
        vec![write_in(
            Source::User,
            "task.throttle.release_factor",
            EntryValue::Value(SettingValue::Float(2.0)),
        )],
        0,
    );
    let [ReplyOutcome::Written(Ok(outcome))] = replies.as_slice() else {
        panic!("a masked write is done: {replies:?}");
    };
    assert_eq!(outcome.status, WriteStatus::Done);
    assert!(outcome.refused.is_empty(), "{outcome:?}");
    let Some((position, masking)) = &outcome.masked_by else {
        panic!("masked: {outcome:?}");
    };
    assert_eq!(
        (position.source(), masking),
        (Source::Session, &SettingValue::Float(1.2))
    );
    assert!(version.is_none());
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    assert_eq!(
        value(&registry, "task.throttle.release_factor"),
        SettingValue::Float(1.2)
    );
    // The value is in its source, masked: it takes effect once the session lets it go.
    let release = key(&registry, "task.throttle.release_factor");
    let provenance = registry.provenance(release, Address::Common);
    let held: Vec<_> = provenance
        .iter()
        .flat_map(|provenance| &provenance.rows)
        .flat_map(|row| &row.candidates)
        .filter(|candidate| candidate.position.source() == Source::User)
        .map(|candidate| (&candidate.value, candidate.masked))
        .collect();
    assert_eq!(held, [(&SettingValue::Float(2.0), true)]);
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
    // Judged after its series, on the resolved structure: the line written leaves, and the
    // write answers the refusal, `setting.invalid_combination`, which names the other setting
    // in cause (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 47 (b) and
    // `001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md` point 55 (a)).
    let mut registry = freeze(builder(HostProfile::Development));
    let (replies, version, _) = run(
        &mut registry,
        vec![set(
            "task.throttle.release_factor",
            SettingValue::Float(2.0),
        )],
        0,
    );
    let [ReplyOutcome::Written(Err(refusal @ Refusal::Judged { refused }))] = replies.as_slice()
    else {
        panic!("refused: {replies:?}");
    };
    assert_eq!(refusal.code(), Some(codes::INVALID_COMBINATION));
    let [(path, _, error)] = refused.as_slice() else {
        panic!("the line written, refused: {refused:?}");
    };
    assert!(path.is_empty(), "a line of no file: {path}");
    assert_eq!(error.code, codes::INVALID_COMBINATION);
    assert_eq!(
        error.key,
        Some(key(&registry, "task.throttle.release_factor"))
    );
    assert!(
        error.message.contains("task.throttle.slowdown_factor"),
        "{error:?}"
    );
    // The round trip of `194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 49
    // (a): the series marked the setting changed and back, so a version leaves, with the value as
    // it was.
    assert!(version.is_some());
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
    assert_closest_cascades(&mut registry, "shadow.cascdes");
}

/// A write of 2 to `name`, a name no setting has, is refused as unknown, with the one close
/// name `shadow.cascades`.
#[track_caller]
fn assert_closest_cascades(registry: &mut SettingsRegistry, name: &str) {
    let outcome = write(registry, name, SettingValue::Unsigned(2));
    let Err(Refusal::Unknown { suggestions }) = outcome else {
        panic!("unknown: {outcome:?}");
    };
    let names: Vec<&str> = suggestions.iter().map(|key| registry.name(key)).collect();
    assert_eq!(names, ["shadow.cascades"]);
}

#[test]
fn source_not_allowed_and_build_time() {
    let mut registry = freeze(builder(HostProfile::Development));
    // A setting fixed by the build is refused as such, before any source: the answer says to
    // change the configuration of the build.
    assert!(matches!(
        write(
            &mut registry,
            t3dd_settings::RegistrySettings::AUTHOR_FILES_NAME,
            SettingValue::Bool(false)
        ),
        Err(Refusal::BuildTime)
    ));
    let (replies, _, _) = run(
        &mut registry,
        vec![write_in(
            Source::User,
            "frame.sim.rate_hz",
            EntryValue::Value(SettingValue::Unsigned(60)),
        )],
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
        vec![write_in(
            Source::Session,
            "shadow.atlas_size",
            EntryValue::Auto,
        )],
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
        vec![write_in(
            Source::Session,
            "shadow.softness",
            EntryValue::Auto,
        )],
        0,
    );
    assert!(matches!(
        &replies[..],
        [ReplyOutcome::Written(Err(Refusal::WrongType { .. }))]
    ));
}

#[test]
fn a_dry_run_of_a_masked_write_answers_as_the_write() {
    // The dry run of the write of `a_masked_write_into_a_checked_set_is_done_and_says_masked`,
    // outside the task and inside a pass: done, masked by the session, never refused for a
    // combination the value does not make
    // (`001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    // point 56 (a)).
    let mut registry = freeze(builder(HostProfile::Development));
    assert!(
        write(
            &mut registry,
            "task.throttle.release_factor",
            SettingValue::Float(1.2)
        )
        .is_ok()
    );
    for tried in dry_runs(
        &mut registry,
        Source::User,
        "task.throttle.release_factor",
        SettingValue::Float(2.0),
    ) {
        let Ok(outcome) = tried else {
            panic!("a masked write is done: {tried:?}");
        };
        assert_eq!(outcome.status, WriteStatus::Done);
        assert!(outcome.dry_run);
        let Some((position, masking)) = &outcome.masked_by else {
            panic!("masked: {outcome:?}");
        };
        assert_eq!(
            (position.source(), masking),
            (Source::Session, &SettingValue::Float(1.2))
        );
    }
}

#[test]
fn a_dry_run_of_a_wrong_combination_is_refused() {
    // A release factor over the slowdown factor, in force once written: the dry run refuses it
    // by the check of its set, which names the field written, outside the task and inside a
    // pass, and poses nothing.
    let mut registry = freeze(builder(HostProfile::Development));
    for tried in dry_runs(
        &mut registry,
        Source::Session,
        "task.throttle.release_factor",
        SettingValue::Float(2.0),
    ) {
        let Err(Refusal::InvalidCombination { error }) = tried else {
            panic!("refused: {tried:?}");
        };
        assert!(error.settings.contains(&"task.throttle.release_factor"));
    }
    assert_eq!(
        value(&registry, "task.throttle.release_factor"),
        SettingValue::Float(1.1)
    );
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
            t3dd_settings::RegistrySettings::SUGGESTIONS_NAME,
            SettingValue::Unsigned(0)
        )
        .is_ok()
    );
    let outcome = write(&mut registry, "shadow.cascdes", SettingValue::Unsigned(2));
    assert!(matches!(outcome, Err(Refusal::Unknown { suggestions }) if suggestions.is_empty()));
}

#[test]
fn a_badly_written_address_gets_close_names() {
    let mut registry = freeze(builder(HostProfile::Development));
    assert_closest_cascades(&mut registry, "shadow.cascdes@not a world");
}

#[test]
fn a_refused_argument_says_its_code_and_close_names() {
    let mut second = builder(HostProfile::Development);
    second.add_command_line(&[CommandLineSetting {
        target: Box::from("shadow.cascdes"),
        value: EntryValue::Value(SettingValue::Unsigned(2)),
        argument: 3,
    }]);
    let Err(error) = second.freeze() else {
        panic!("an unknown name fails the start");
    };
    let said = error.to_string();
    assert!(said.contains("argument 3"), "{said}");
    assert!(said.contains("setting.unknown"), "{said}");
    assert!(said.contains("shadow.cascades"), "{said}");
}

#[test]
fn a_dry_run_takes_no_version() {
    let mut registry = freeze(builder(HostProfile::Development));
    let (_, first, _) = run(
        &mut registry,
        vec![set("shadow.softness", SettingValue::Float(0.25))],
        0,
    );
    let Some(first) = first.map(|version| version.number()) else {
        panic!("a version");
    };
    let dry = SettingsEntry::Write(WriteRequest {
        target: SettingTarget::Name(Box::from("shadow.softness")),
        value: EntryValue::Value(SettingValue::Float(0.75)),
        source: Source::Session,
        dry_run: true,
    });
    let (replies, version, _) = run(
        &mut registry,
        vec![dry, set("shadow.cascades", SettingValue::Unsigned(2))],
        0,
    );
    let Some(version) = version else {
        panic!("the write goes out");
    };
    assert_eq!(version.number(), first + 1);
    let [
        ReplyOutcome::Written(Ok(tried)),
        ReplyOutcome::Written(Ok(written)),
    ] = replies.as_slice()
    else {
        panic!("two writes: {replies:?}");
    };
    assert!(tried.dry_run && tried.version.is_none());
    assert_eq!(written.version, Some(first + 1));
}

#[test]
fn a_user_file_read_again_drops_what_was_not_saved() {
    let mut registry = freeze(builder(HostProfile::Development));
    let index = registry.decl_index().clone();
    // The file as it was read: it says nothing of the softness.
    let read = file(
        &index,
        FileLayer::User,
        "settings.json",
        &[("shadow.cascades", SettingValue::Unsigned(3))],
    );
    run(
        &mut registry,
        vec![SettingsEntry::SwapSource(prepared(read.clone()))],
        0,
    );
    // The player sets the softness, unsaved; the file is read again as it was.
    run(
        &mut registry,
        vec![write_in(
            Source::User,
            "shadow.softness",
            EntryValue::Value(SettingValue::Float(0.75)),
        )],
        0,
    );
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.75)
    );
    let held = prepare_source(&SourceSnapshot::default(), read.clone()).snapshot;
    let again = Box::new(prepare_source(&held, read));
    assert!(again.changed.is_empty());
    run(&mut registry, vec![SettingsEntry::SwapSource(again)], 0);
    assert_eq!(
        value(&registry, "shadow.softness"),
        SettingValue::Float(0.5)
    );
    assert_eq!(
        value(&registry, "shadow.cascades"),
        SettingValue::Unsigned(3)
    );
}

#[test]
fn former_values_leave_to_be_freed_off_the_frame() {
    let mut registry = freeze(builder(HostProfile::Development));
    let text = |text: &str| SettingValue::Text(text.into());
    let released = |out: &VersionOut, wanted: &SettingValue| {
        out.released_values
            .iter()
            .filter(|value| *value == wanted)
            .count()
    };
    // The label waits for the host to reload: its former value runs meanwhile.
    run(&mut registry, vec![set("frame.log_label", text("a"))], 0);
    // Written again: the former entry and the former effective value leave.
    let (_, _, out) = run(&mut registry, vec![set("frame.log_label", text("b"))], 0);
    assert!(released(&out, &text("a")) >= 2, "{:?}", out.released_values);
    // The host reloads: the value that ran meanwhile leaves.
    let reload = SettingsEntry::Reloaded(Reloaded {
        target: ReloadTarget::Host,
        module: None,
        track: None,
    });
    let (_, _, out) = run(&mut registry, vec![reload], 0);
    assert!(
        released(&out, &text("frame")) >= 1,
        "{:?}",
        out.released_values
    );
    // A clear: the entry removed leaves.
    let clear = SettingsEntry::Clear(t3dd_settings::ClearRequest {
        what: t3dd_settings::ClearWhat::One(SettingTarget::Name(Box::from("frame.log_label"))),
        source: Source::Session,
    });
    let (_, _, out) = run(&mut registry, vec![clear], 0);
    assert!(released(&out, &text("b")) >= 1, "{:?}", out.released_values);

    // In a steady state, a batch frees nothing in the settings task, on any path: writes of
    // texts and lists, an optional text that fills and empties, a color space a project
    // names, a write refused, a read of the provenance, a file of profiles that changes its
    // shape (compiled off the frame, by the compiler of the task that reads the files). The
    // answers, the entries replaced, the values published and the names read all go to
    // `released_*`, which the service batch empties off the frame.
    let tracks = [TrackId::MAIN, TrackId::from_raw(1)];
    for track in tracks {
        registry.track_born(track, None, None);
    }
    let mut batch = SettingsBatch::new();
    batch.subscribed = true;
    let mut out = VersionOut::new();
    let mut compiler = registry.profile_compiler();
    // The player's file holds the same title the session sets every other batch: the
    // position moves, the value stays.
    run(
        &mut registry,
        vec![write_in(
            Source::User,
            "kit.title",
            EntryValue::Value(text("same")),
        )],
        0,
    );
    let mut held = SourceSnapshot::default();
    let demo = key(&registry, "render.demo");
    let time_scale = key(&registry, "frame.time_scale");
    for step in 0..32_u64 {
        let parity = step % 2 == 0;
        // Off the frame: the file of profiles read, compared to what is held, its shape
        // compiled.
        let mut profiles = ParsedSettingsFile::new(crate::file_origin(
            FileLayer::ProjectProfiles,
            "settings/profiles/demo.toml",
        ));
        profiles.profiles = vec![ProfileDef {
            selector: demo,
            name: name_key("demo"),
            extends: None,
            after: Vec::new(),
            values: vec![FileEntry {
                key: time_scale,
                value: EntryValue::Value(SettingValue::Float(if parity { 0.5 } else { 0.75 })),
                at: crate::position(0),
            }],
            at: crate::position(0),
            inline: None,
        }];
        let mut swapped = prepare_source(&held, profiles);
        compiler.compile(&mut swapped, registry.registry_settings());
        assert!(swapped.shape.is_some(), "batch {step}: a shape compiled");
        held = swapped.snapshot.clone();
        batch.push(step, SettingsEntry::SwapSource(Box::new(swapped)));
        batch.push(
            step,
            set("kit.label", text(if parity { "left" } else { "right" })),
        );
        batch.push(
            step,
            set(
                "kit.steps",
                SettingValue::List(Box::new([
                    SettingValue::Unsigned(step % 8 + 1),
                    SettingValue::Unsigned(9),
                ])),
            ),
        );
        batch.push(
            step,
            set(
                "kit.note",
                if parity {
                    text("a note")
                } else {
                    SettingValue::Empty
                },
            ),
        );
        batch.push(
            step,
            set(
                "frame.color_space",
                ColorSpace::Named(name_key(if parity { "studio" } else { "stage" })).to_value(),
            ),
        );
        // Refused: past the length of the label.
        batch.push(step, set("kit.label", text(&"x".repeat(40))));
        batch.push(
            step,
            SettingsEntry::Read(t3dd_settings::ReadRequest {
                target: SettingTarget::Name(Box::from("kit.note")),
            }),
        );
        batch.push(
            step,
            if parity {
                set("kit.title", text("same"))
            } else {
                SettingsEntry::Clear(t3dd_settings::ClearRequest {
                    what: t3dd_settings::ClearWhat::One(SettingTarget::Name(Box::from(
                        "kit.title",
                    ))),
                    source: Source::Session,
                })
            },
        );
        let mut version = None;
        let (_, freed) = allocations_and_frees_of!(|| {
            version = registry.apply_batch(&mut batch, &mut out);
        });
        if step >= 4 {
            assert_eq!(freed, 0, "batch {step}: the settings task frees nothing");
        }
        let outcomes: Vec<bool> = out
            .replies
            .iter()
            .map(|reply| {
                matches!(
                    reply.outcome,
                    ReplyOutcome::Written(Ok(_))
                        | ReplyOutcome::Read(Ok(_))
                        | ReplyOutcome::Cleared(Ok(_))
                )
            })
            .collect();
        assert_eq!(
            outcomes,
            [false, true, true, true, true, false, true, true],
            "{:?}",
            out.replies
        );
        assert!(matches!(
            &out.replies[0].outcome,
            ReplyOutcome::Swapped(swap) if swap.errors.is_empty()
        ));
        let Some(version) = version else {
            panic!("batch {step}: a version");
        };
        batch.give_back_version(version);
        // Off the frame: what the task released is freed.
        out.free_released();
    }
    assert_eq!(value(&registry, "kit.label"), text("right"));
    assert_eq!(value(&registry, "kit.note"), SettingValue::Empty);
    assert_eq!(
        value(&registry, "frame.color_space"),
        ColorSpace::Named(name_key("stage")).to_value()
    );
    // The last shape swapped in is the one the registry resolves with.
    assert!(write(&mut registry, "render.demo", SettingValue::Bool(true)).is_ok());
    assert_eq!(
        value(&registry, "frame.time_scale"),
        SettingValue::Float(0.75)
    );
}

#[test]
fn a_well_named_setting_with_a_bad_address_names_the_address() {
    let mut registry = freeze(builder(HostProfile::Development));
    let outcome = write(
        &mut registry,
        "shadow.cascades@not a world",
        SettingValue::Unsigned(2),
    );
    assert!(
        matches!(outcome, Err(Refusal::AddressInvalid)),
        "{outcome:?}"
    );
    assert_eq!(
        Refusal::AddressInvalid.code(),
        Some(t3dd_settings::codes::ADDRESS_INVALID)
    );
}

/// A module the project could take, and does not.
static FOG: [t3dd_base::KnownModule; 1] = [t3dd_base::KnownModule {
    name: ModuleName("fog"),
    extra_domains: &[],
    hosts: t3dd_base::HostSet::NONE,
}];

#[test]
fn an_argument_of_an_absent_module_says_so() {
    let mut second = t3dd_settings::SettingsBuilder::new(
        &FOG,
        t3dd_base::HostKind::Game,
        HostProfile::Development,
    );
    second.add_command_line(&[CommandLineSetting {
        target: Box::from("fog.density"),
        value: EntryValue::Value(SettingValue::Float(0.5)),
        argument: 1,
    }]);
    let Err(error) = second.freeze() else {
        panic!("an argument of an absent module fails the start");
    };
    let said = error.to_string();
    assert!(said.contains("`fog`"), "{said}");
}

#[test]
fn a_bad_address_on_an_absent_module_says_the_module() {
    let second = t3dd_settings::SettingsBuilder::new(
        &FOG,
        t3dd_base::HostKind::Game,
        HostProfile::Development,
    );
    let mut registry = freeze(second);
    let outcome = write(&mut registry, "fog.density@Bad", SettingValue::Float(0.5));
    assert!(
        matches!(outcome, Err(Refusal::ModuleAbsent { module }) if module == ModuleName("fog")),
        "{outcome:?}"
    );
}

#[test]
fn a_batch_in_a_pass_open_already_takes_its_subscriber() {
    let mut registry = freeze(builder(HostProfile::Development));
    let mut out = VersionOut::new();
    // A pass opened entry by entry, without subscriber.
    registry.open_pass(t3dd_base::Nanos(1), false, &mut out);
    let mut batch = SettingsBatch::new();
    batch.now = t3dd_base::Nanos(5);
    batch.subscribed = true;
    batch.push(1, set("shadow.softness", SettingValue::Float(0.75)));
    let version = registry.apply_batch(&mut batch, &mut out);
    assert!(version.is_some());
    // The change is said to the subscriber of the batch.
    assert!(!out.events.is_empty(), "{:?}", out.events);
}

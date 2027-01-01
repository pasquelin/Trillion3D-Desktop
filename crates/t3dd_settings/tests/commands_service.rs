//! The pass of settings of a service batch and the state the batch lends: one version per pass, the
//! same as a batch, no allocation in a steady state; a world born in the pass takes only what
//! changes after it; a dry run says what the write would; the profiles of the player follow the
//! platform when asked; the service emits `setting.changed` and keeps the files of the player to
//! write.

use t3dd_base::test_support::{allocations_of, name_key};
use t3dd_base::{HostKind, HostProfile, ModuleName, NS_PER_MS, NameKey, Nanos, TrackId};
use t3dd_command::test_support::{HeldJobs, listen, test_registry};
use t3dd_command::{CallSource, CommandSet, EventPayload, Registry};
use t3dd_reflect::Reflect;
use t3dd_settings::PROJECT_FILE;
use t3dd_settings::SettingSetValue as _;
use t3dd_settings::commands::{
    EventTarget, PENDING_CHANGED, PendingChangedEvent, SETTING_CHANGED, SettingChangedEvent,
    SettingsService, TOPICS, WaitMoment, declare_sets, invocation_of, invocation_word,
};
use t3dd_settings::test_support::{
    freeze, project_path, put_text, session_write, setting_key, test_settings_service, user_profile,
};
use t3dd_settings::{
    Address, ClearRequest, ClearWhat, EntryValue, FactSet, FactValue, FactView, FieldBits,
    FieldIndex, PublishTarget, ReloadTarget, ReplyOutcome, SettingRef, SettingSetDecl,
    SettingTarget, SettingValue, Settings, SettingsBuilder, SettingsEntry, SettingsRegistry,
    SettingsVersion, Source, VersionOut, WriteRequest, WriteStatus,
};
use t3dd_settings::{
    FileLayer, FileOrigin, ParsedSettingsFile, SettingKey, SourceSnapshot, prepare_source,
};

/// The scale of the texts the platform asks for, 1 when it says nothing.
fn scale_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Float(view.float("platform.a11y.text_scale").unwrap_or(1.0))
}

/// The settings of the tests: global ones, one per world, one per user profile that follows
/// the platform.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "demo.settings", version = 1, default)]
#[settings(domain = "demo", group = none)]
pub struct DemoSettings {
    /// A count.
    #[reflect(range(0..=100), unit = "count(items)")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player,
              renamed_from = ["demo.amount"], fact_limit(max = "memory.allowed_bytes"))]
    pub count: u32,

    /// A ratio.
    #[reflect(range(0.0..=1.0), unit = "ratio")]
    #[setting(default = 0.5, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub ratio: f64,

    /// A step per world.
    #[reflect(range(1..=8), unit = "count(steps)")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = author)]
    pub steps: u8,

    /// The scale of the texts of a person.
    #[reflect(range(0.5..=4.0), unit = "ratio")]
    #[setting(default = derived(scale_rule, reads = ["platform.a11y.text_scale"]),
              origin = "fact: platform.a11y.text_scale", scope = user,
              sources = "project, platform, user, session", writer = player)]
    pub text_scale: f64,

    /// A speed per world that changes what the simulation computes.
    #[reflect(range(1..=10), unit = "count(steps)")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = author, simulation)]
    pub speed: u32,

    /// A title.
    #[reflect(length(1..=64))]
    #[setting(default = String::from("demo"), machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub title: String,

    /// A detail per world, read when its scene loads; the simulation reads it.
    #[reflect(range(1..=4), unit = "count(levels)")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = author,
              takes_effect = reload(scene, reason = "the scene is built with it"),
              simulation)]
    pub detail: u32,

    /// A subtitle.
    #[reflect(length(1..=64))]
    #[setting(default = String::from("sub"), machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub subtitle: String,

    /// An exposure per output stage.
    #[reflect(range(0.0..=4.0), unit = "ratio")]
    #[setting(default = 1.0, machine = none, origin = "reasoning: a test", scope = output,
              sources = "project, session", writer = author)]
    pub exposure: f64,
}

/// The settings of the files as `registry` runs them: the delay of the player's file, the
/// queue of the entries.
fn file_settings(registry: &SettingsRegistry) -> t3dd_settings::commands::FileSettings {
    let Some(set) = registry.current(t3dd_settings::commands::FileSettings::DECL, None) else {
        panic!("the settings of the files are declared");
    };
    match t3dd_reflect::value_as::<t3dd_settings::commands::FileSettings>(set) {
        Some(files) => files.clone(),
        None => panic!("the set is FileSettings"),
    }
}

/// `setting.user_save_delay_ms` of `registry`, in nanoseconds.
fn save_delay(registry: &SettingsRegistry) -> u64 {
    u64::from(file_settings(registry).user_save_delay_ms) * NS_PER_MS
}

/// The set of the tests.
fn demo() -> &'static SettingSetDecl {
    DemoSettings::DECL
}

/// The field `field` of the demo set.
fn demo_ref(field: u16) -> SettingRef {
    SettingRef {
        set: demo(),
        field: FieldIndex(field),
    }
}

/// A registry with the demo set, the settings of the files and of the user profiles.
fn registry(facts: FactSet) -> SettingsRegistry {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    if let Err(error) = declare_sets(&mut builder) {
        panic!("the sets of the files are taken: {error}");
    }
    if let Err(error) = builder.add_set(ModuleName("demo"), demo()) {
        panic!("the demo set is taken: {error}");
    }
    builder.add_facts(facts);
    freeze(builder)
}

/// A registry with the worlds `main` and 1 born.
fn two_track_registry() -> SettingsRegistry {
    two_track_registry_on(FactSet::new())
}

/// The same registry on a machine of `facts`.
fn two_track_registry_on(facts: FactSet) -> SettingsRegistry {
    let mut registry = registry(facts);
    registry.track_born(TrackId::MAIN, None, None);
    registry.track_born(TrackId::from_raw(1), None, None);
    registry
}

/// The version the pass open on `registry` closes into.
#[track_caller]
fn closed_version(registry: &mut SettingsRegistry, out: &mut VersionOut) -> SettingsVersion {
    let Some(version) = registry.close_pass(out) else {
        panic!("a version");
    };
    version
}

/// A write of `source` by name.
fn write_named(name: &str, value: SettingValue, source: Source) -> WriteRequest {
    t3dd_settings::test_support::named_request(source, name, EntryValue::Value(value))
}

/// What the buffer of `target` in `version` carries, applied to a default copy: its count of
/// fields, the copy; nothing when the version has no buffer for it.
fn applied(version: &mut SettingsVersion, target: PublishTarget) -> Option<(usize, DemoSettings)> {
    let mut delta = version.take_delta(target)?;
    let mut copy = DemoSettings::default();
    let mut changed = FieldBits::for_fields(9);
    for run in 0..delta.set_count() {
        assert!(delta.apply_set(run, &mut copy, &mut changed).is_ok());
    }
    Some((delta.len(), copy))
}

#[test]
fn one_pass_one_version() {
    let mut registry = registry(FactSet::new());
    registry.track_born(TrackId::MAIN, None, None);
    let mut out = VersionOut::new();
    registry.open_pass(Nanos(1), false, &mut out);
    let mut numbers = Vec::new();
    for value in [7_u64, 8, 9] {
        let ReplyOutcome::Written(Ok(written)) = registry.apply_entry(
            1,
            session_write(demo_ref(0), Address::Common, SettingValue::Unsigned(value)),
            &mut out,
        ) else {
            panic!("the write is done");
        };
        assert_eq!(written.status, WriteStatus::Done);
        assert_eq!(written.value, SettingValue::Unsigned(value));
        numbers.push(written.version);
    }
    let ReplyOutcome::Written(Ok(ratio)) = registry.apply_entry(
        2,
        session_write(demo_ref(1), Address::Common, SettingValue::Float(0.25)),
        &mut out,
    ) else {
        panic!("the write is done");
    };
    numbers.push(ratio.version);
    let mut version = closed_version(&mut registry, &mut out);
    // Every write of the pass announces the number of its one version.
    assert!(
        numbers
            .iter()
            .all(|number| *number == Some(version.number()))
    );
    let Some((len, copy)) = applied(&mut version, PublishTarget::Track(TrackId::MAIN)) else {
        panic!("the world has a buffer");
    };
    // Two fields changed, each once: the last value of the count.
    assert_eq!(len, 2);
    assert_eq!(copy.count, 9);
    assert_eq!(copy.ratio, 0.25);
    // A pass that changes nothing gives no version, and a closed pass none either.
    registry.open_pass(Nanos(2), false, &mut out);
    assert!(registry.close_pass(&mut out).is_none());
    assert!(registry.close_pass(&mut out).is_none());
}

#[test]
fn pass_equals_batch() {
    let entries = || {
        vec![
            session_write(demo_ref(0), Address::Common, SettingValue::Unsigned(11)),
            session_write(demo_ref(0), Address::Common, SettingValue::Unsigned(11)),
            session_write(demo_ref(1), Address::Common, SettingValue::Float(2.0)),
            session_write(
                demo_ref(2),
                Address::Track(t3dd_settings::TrackName::Id(TrackId::MAIN)),
                SettingValue::Unsigned(5),
            ),
            SettingsEntry::Clear(ClearRequest {
                what: ClearWhat::One(SettingTarget::Ref(demo_ref(1), Address::Common)),
                source: Source::Session,
            }),
            SettingsEntry::Facts(
                FactSet::new().with("platform.a11y.text_scale", FactValue::Float(2.0)),
            ),
        ]
    };
    let mut by_batch = registry(FactSet::new());
    let mut by_pass = registry(FactSet::new());
    by_batch.track_born(TrackId::MAIN, None, None);
    by_pass.track_born(TrackId::MAIN, None, None);
    let mut batch = t3dd_settings::SettingsBatch::new();
    batch.now = Nanos(3);
    for entry in entries() {
        batch.push(4, entry);
    }
    let mut batch_out = VersionOut::new();
    let from_batch = by_batch.apply_batch(&mut batch, &mut batch_out);
    let mut pass_out = VersionOut::new();
    by_pass.open_pass(Nanos(3), false, &mut pass_out);
    let replies: Vec<ReplyOutcome> = entries()
        .into_iter()
        .map(|entry| by_pass.apply_entry(4, entry, &mut pass_out))
        .collect();
    let from_pass = by_pass.close_pass(&mut pass_out);
    let batch_replies: Vec<ReplyOutcome> = batch_out
        .replies
        .iter()
        .map(|reply| reply.outcome.clone())
        .collect();
    assert_eq!(replies, batch_replies);
    // What a pass answers, written out: the first write done, the same value unchanged, a
    // ratio past its bounds refused, a step per world done, nothing to clear, a fact taken.
    let statuses: Vec<Option<WriteStatus>> = replies
        .iter()
        .map(|reply| match reply {
            ReplyOutcome::Written(Ok(written)) => Some(written.status),
            _ => None,
        })
        .collect();
    assert_eq!(
        statuses,
        [
            Some(WriteStatus::Done),
            Some(WriteStatus::Unchanged),
            None,
            Some(WriteStatus::Done),
            None,
            None
        ]
    );
    assert!(matches!(
        &replies[2],
        ReplyOutcome::Written(Err(t3dd_settings::Refusal::OutOfRange { .. }))
    ));
    assert!(matches!(
        &replies[4],
        ReplyOutcome::Cleared(Ok(cleared)) if cleared.removed == 0
    ));
    assert!(matches!(&replies[5], ReplyOutcome::Facts(facts) if facts.applied == 1));
    let (Some(mut from_batch), Some(mut from_pass)) = (from_batch, from_pass) else {
        panic!("both give a version");
    };
    assert_eq!(from_batch.number(), from_pass.number());
    assert_eq!(from_batch.deltas().len(), from_pass.deltas().len());
    let targets: Vec<PublishTarget> = from_batch
        .deltas()
        .iter()
        .map(|delta| delta.target())
        .collect();
    for target in targets {
        let by_pass = applied(&mut from_pass, target);
        assert_eq!(applied(&mut from_batch, target), by_pass);
        // The world takes the count, its step and the scale the fact gives, nothing else.
        let Some((len, copy)) = by_pass else {
            panic!("a buffer for {target:?}");
        };
        // The common value of a setting per profile goes to every world's copy too.
        assert_eq!(
            (len, copy.count, copy.steps, copy.text_scale),
            (3, 11, 5, 2.0)
        );
    }
    assert_eq!(batch_out.changed_sets, pass_out.changed_sets);
}

#[test]
fn pass_allocates_nothing_in_steady_state() {
    // The count is written under a limit of the device, which a fact gives.
    let registry = two_track_registry_on(t3dd_settings::test_support::memory_facts(90));
    let past = registry.try_write(&write_named(
        DemoSettings::COUNT_NAME,
        SettingValue::Unsigned(91),
        Source::Session,
    ));
    assert!(
        matches!(past, Err(t3dd_settings::Refusal::BeyondDeviceLimit { .. })),
        "{past:?}"
    );
    let commands = command_registry();
    let (_, mut sorter) = listen(
        &commands,
        &[SETTING_CHANGED.name],
        CallSource::interface(8).id(),
    )
    .unwrap_or_else(|error| panic!("setting.changed heard: {error}"));
    let mut service = test_settings_service(registry, 9);
    let mut entries: Vec<SettingsEntry> = Vec::new();
    let mut replies: Vec<ReplyOutcome> = Vec::with_capacity(4);
    let mut round = |service: &mut SettingsService,
                     value: u64,
                     entries: &mut Vec<SettingsEntry>| {
        entries.push(session_write(
            demo_ref(0),
            Address::Common,
            SettingValue::Unsigned(value),
        ));
        entries.push(session_write(
            demo_ref(1),
            Address::Common,
            SettingValue::Float(0.125),
        ));
        let mut version = None;
        let counted = allocations_of!(|| {
            service.begin_lot(Nanos(value), &commands);
            service.apply_waiting();
            for entry in entries.drain(..) {
                replies.push(service.apply(1, entry));
            }
            version = service.close_pass(&commands);
        });
        // Every write is done, every round gives a version.
        assert!(
            matches!(&replies[0], ReplyOutcome::Written(Ok(written)) if written.status == WriteStatus::Done),
            "{replies:?}"
        );
        assert!(version.is_some());
        replies.clear();
        commands.sort_events(&mut sorter);
        if let Some(mut version) = version {
            for raw in 0..2 {
                if let Some(delta) =
                    version.take_delta(PublishTarget::Track(TrackId::from_raw(raw)))
                {
                    service.give_back(delta);
                }
            }
            service.give_back_version(version);
        }
        service.free_released();
        counted
    };
    // The buffers, the lists and the outputs reach their size.
    for value in 1..=4 {
        round(&mut service, value, &mut entries);
    }
    let counted = round(&mut service, 5, &mut entries);
    assert_eq!(counted, 0, "a steady pass allocates");
}

#[test]
fn track_born_in_pass_gets_later_changes_only() {
    let mut registry = registry(FactSet::new());
    registry.track_born(TrackId::MAIN, None, None);
    let mut out = VersionOut::new();
    registry.open_pass(Nanos(1), false, &mut out);
    let _ = registry.apply_entry(
        1,
        session_write(demo_ref(0), Address::Common, SettingValue::Unsigned(30)),
        &mut out,
    );
    // Born in the pass: its copies hold the value of the moment.
    let copies = registry.track_born(TrackId::from_raw(1), None, None);
    let Some(copy) = copies.get(demo()) else {
        panic!("the world has the demo set");
    };
    assert_eq!(copy.read(FieldIndex(0)), SettingValue::Unsigned(30));
    let _ = registry.apply_entry(
        2,
        session_write(demo_ref(1), Address::Common, SettingValue::Float(0.75)),
        &mut out,
    );
    let _ = registry.apply_entry(
        3,
        session_write(demo_ref(0), Address::Common, SettingValue::Unsigned(31)),
        &mut out,
    );
    let mut version = closed_version(&mut registry, &mut out);
    // The world born before the pass takes every change; the one born in it only those
    // made after its birth: the ratio, and the count changed again.
    let Some((old_len, old)) = applied(&mut version, PublishTarget::Track(TrackId::MAIN)) else {
        panic!("the first world has a buffer");
    };
    assert_eq!(old_len, 2);
    assert_eq!((old.count, old.ratio), (31, 0.75));
    let Some((new_len, new)) = applied(&mut version, PublishTarget::Track(TrackId::from_raw(1)))
    else {
        panic!("the world born in the pass has a buffer");
    };
    assert_eq!(new_len, 2);
    assert_eq!((new.count, new.ratio), (31, 0.75));
    // A pass where only the new world's first value changed would carry nothing to it.
    registry.open_pass(Nanos(2), false, &mut out);
    let _ = registry.apply_entry(
        4,
        session_write(demo_ref(0), Address::Common, SettingValue::Unsigned(32)),
        &mut out,
    );
    registry.track_born(TrackId::from_raw(2), None, None);
    let version = closed_version(&mut registry, &mut out);
    assert!(
        version
            .deltas()
            .iter()
            .all(|delta| delta.target() != PublishTarget::Track(TrackId::from_raw(2)))
    );
}

#[test]
fn try_write_matches_write() {
    let mut registry = registry(FactSet::new());
    registry.track_born(TrackId::MAIN, None, None);
    let requests = [
        write_named("demo.count", SettingValue::Unsigned(12), Source::Session),
        write_named("demo.count", SettingValue::Unsigned(400), Source::Session),
        write_named("demo.count", SettingValue::Float(2.5), Source::Session),
        write_named("demo.count", SettingValue::Unsigned(4), Source::User),
        write_named("demo.ratio", SettingValue::Float(0.5), Source::Session),
        write_named("demo.ratio", SettingValue::Float(0.5), Source::User),
        write_named("demo.cuont", SettingValue::Unsigned(1), Source::Session),
        write_named(
            "demo.steps@absent",
            SettingValue::Unsigned(3),
            Source::Session,
        ),
        write_named("demo.steps", SettingValue::Unsigned(6), Source::Session),
        WriteRequest {
            value: EntryValue::Auto,
            ..write_named("demo.text_scale", SettingValue::Empty, Source::Session)
        },
        WriteRequest {
            value: EntryValue::Auto,
            ..write_named("demo.count", SettingValue::Empty, Source::Session)
        },
        // A setting that waits for the files to be read again: the dry run says it waits, and
        // what runs; then a second value that waits too, then the running one back.
        write_named(
            t3dd_settings::commands::FileSettings::FILE_MAX_DEPTH_NAME,
            SettingValue::Unsigned(64),
            Source::Session,
        ),
        write_named(
            t3dd_settings::commands::FileSettings::FILE_MAX_DEPTH_NAME,
            SettingValue::Unsigned(32),
            Source::Session,
        ),
        write_named(
            t3dd_settings::commands::FileSettings::FILE_MAX_DEPTH_NAME,
            SettingValue::Unsigned(128),
            Source::Session,
        ),
    ];
    let mut out = VersionOut::new();
    let mut waited = 0;
    for request in requests {
        // A session value above the user's masks what follows: the order of the requests
        // makes the masked case.
        let tried = registry.try_write(&request);
        let dry = registry.apply_entry(
            1,
            SettingsEntry::Write(WriteRequest {
                dry_run: true,
                ..request.clone()
            }),
            &mut out,
        );
        let written = registry.apply_entry(1, SettingsEntry::Write(request), &mut out);
        let ReplyOutcome::Written(dry) = dry else {
            panic!("a dry run is answered as a write");
        };
        let ReplyOutcome::Written(written) = written else {
            panic!("a write is answered as a write");
        };
        assert_eq!(
            tried, dry,
            "the dry run of the task says what try_write says"
        );
        if let Ok(written) = &written
            && written.pending.is_some()
        {
            waited += 1;
        }
        match (tried, written) {
            (Ok(tried), Ok(written)) => {
                assert!(tried.dry_run && tried.version.is_none());
                assert_eq!(tried.status, written.status);
                assert_eq!(tried.value, written.value);
                assert_eq!(tried.position, written.position);
                assert_eq!(tried.masked_by, written.masked_by);
                assert_eq!(tried.pending, written.pending);
                assert_eq!(tried.running, written.running);
                assert_eq!(tried.module_off, written.module_off);
                assert_eq!(tried.lost_at_close, written.lost_at_close);
                assert_eq!(tried.clamped, written.clamped);
            }
            (Err(tried), Err(written)) => assert_eq!(tried, written),
            (tried, written) => panic!("{tried:?} against {written:?}"),
        }
    }
    let _ = registry.close_pass(&mut out);
    assert_eq!(waited, 2, "two writes wait for the files to be read again");
    // A clear tried counts what the clear removes.
    let clear = ClearRequest {
        what: ClearWhat::Prefix(Box::from("demo.")),
        source: Source::Session,
    };
    let Ok(tried) = registry.try_clear(&clear) else {
        panic!("a clear of the session is admitted");
    };
    let ReplyOutcome::Cleared(Ok(cleared)) =
        registry.apply_entry(2, SettingsEntry::Clear(clear), &mut out)
    else {
        panic!("the clear is done");
    };
    assert_eq!(tried, cleared);
    assert!(cleared.removed > 0);
    let refused = ClearRequest {
        what: ClearWhat::All,
        source: Source::Project,
    };
    assert!(registry.try_clear(&refused).is_err());
    let _ = registry.close_pass(&mut out);
}

/// Applies `entry` alone in a pass: its answer, and the output of the pass.
fn alone(registry: &mut SettingsRegistry, entry: SettingsEntry) -> (ReplyOutcome, VersionOut) {
    let mut out = VersionOut::new();
    registry.open_pass(Nanos(1), true, &mut out);
    let reply = registry.apply_entry(0, entry, &mut out);
    let _ = registry.close_pass(&mut out);
    (reply, out)
}

/// A registry under a text scale of `scale` that follows the platform, turned on by `source`,
/// with the profile `player` made: the registry, the key of `demo.text_scale` and that profile.
fn following_text_scale(scale: f64, source: Source) -> (SettingsRegistry, SettingKey, Address) {
    let mut registry =
        registry(FactSet::new().with("platform.a11y.text_scale", FactValue::Float(scale)));
    let key = setting_key(registry.decl_index(), "demo.text_scale");
    follow(&mut registry, true, "", source);
    assert!(registry.user_create(user_profile("player")).is_ok());
    (registry, key, Address::User(user_profile("player")))
}

/// Sets `setting.user.follow_platform` in `source`, for every profile or at `address`.
fn follow(registry: &mut SettingsRegistry, on: bool, address: &str, source: Source) -> VersionOut {
    let name = format!("setting.user.follow_platform{address}");
    let (reply, out) = alone(
        registry,
        SettingsEntry::Write(write_named(&name, SettingValue::Bool(on), source)),
    );
    let ReplyOutcome::Written(written) = reply else {
        panic!("a write");
    };
    assert!(written.is_ok(), "{written:?}");
    out
}

/// The facts of a platform that asks for texts at `scale`.
fn platform(scale: f64) -> SettingsEntry {
    SettingsEntry::Facts(FactSet::new().with("platform.a11y.text_scale", FactValue::Float(scale)))
}

#[test]
fn user_profile_follows_platform_when_asked() {
    let mut registry =
        registry(FactSet::new().with("platform.a11y.text_scale", FactValue::Float(1.5)));
    let scale = setting_key(registry.decl_index(), "demo.text_scale");
    follow(&mut registry, true, "", Source::Session);
    let Ok((_, written)) = registry.user_create(user_profile("player")) else {
        panic!("the profile is created");
    };
    // Following the platform, the profile poses nothing.
    assert!(written.is_empty());
    let person = Address::User(user_profile("player"));
    assert_eq!(
        registry.effective(scale, person),
        Some(&SettingValue::Float(1.5))
    );
    alone(&mut registry, platform(2.0));
    assert_eq!(
        registry.effective(scale, person),
        Some(&SettingValue::Float(2.0))
    );
    // A profile made without following keeps its starting value.
    follow(&mut registry, false, "", Source::Session);
    let Ok((_, written)) = registry.user_create(user_profile("guest")) else {
        panic!("the profile is created");
    };
    assert_eq!(written, [(scale, SettingValue::Float(2.0))]);
    alone(&mut registry, platform(3.0));
    assert_eq!(
        registry.effective(scale, Address::User(user_profile("guest"))),
        Some(&SettingValue::Float(2.0))
    );
}

#[test]
fn follow_platform_off_poses_current_values() {
    let (mut registry, scale, person) = following_text_scale(1.25, Source::User);
    assert_eq!(
        registry.position(scale, person).map(|at| at.source()),
        Some(Source::Declared)
    );
    // Off for this profile, by the person: its value of the moment is posed in it, nothing
    // changes.
    let out = follow(&mut registry, false, "@user:player", Source::User);
    assert_eq!(
        registry.effective(scale, person),
        Some(&SettingValue::Float(1.25))
    );
    assert_eq!(
        registry.position(scale, person).map(|at| at.source()),
        Some(Source::User)
    );
    assert!(
        out.events.iter().all(|event| event.key != scale),
        "no setting.changed for a value that did not change: {:?}",
        out.events
    );
    // From now on the person's value stays.
    alone(&mut registry, platform(3.5));
    assert_eq!(
        registry.effective(scale, person),
        Some(&SettingValue::Float(1.25))
    );
    // Back to on: nothing is removed, the entries are the person's choices.
    follow(&mut registry, true, "@user:player", Source::User);
    alone(&mut registry, platform(2.5));
    assert_eq!(
        registry.effective(scale, person),
        Some(&SettingValue::Float(1.25))
    );
}

/// The set of the domain `setting` the tests register: its topics, no command yet.
static TOPIC_SET: CommandSet = CommandSet {
    module: None,
    commands: &[],
    topics: TOPICS,
};

/// A registry of commands with the topics of the domain.
fn command_registry() -> Registry {
    match test_registry(&[&TOPIC_SET], Vec::new()) {
        Ok(registry) => registry,
        Err(error) => panic!("the registry of commands of the topics: {error}"),
    }
}

#[test]
fn service_emits_changes_and_keeps_player_files_to_write() {
    let commands = command_registry();
    let Some(topic) = commands.topic(SETTING_CHANGED.name) else {
        panic!("setting.changed is registered");
    };
    let listener = CallSource::interface(3);
    if commands.subscribe(listener.id(), &[topic]).is_none() {
        panic!("a subscription");
    }
    let mut registry = registry(FactSet::new());
    let scale = setting_key(registry.decl_index(), "demo.text_scale");
    registry.user_born(user_profile("player"), None);
    let mut saves = saves_source();
    let mut service = test_settings_service(registry, SAVES);
    service.begin_lot(Nanos(1_000), &commands);
    let _ = service.apply(
        7,
        SettingsEntry::Write(write_named(
            "demo.text_scale@user:player",
            SettingValue::Float(2.0),
            Source::User,
        )),
    );
    let version = service.close_pass(&commands);
    assert!(version.is_some());
    let Some(mut sorter) = commands.event_sorter() else {
        panic!("the sorter of the events");
    };
    commands.sort_events(&mut sorter);
    let read = commands.read_events(&[topic], 0, 16);
    let events: Vec<SettingChangedEvent> = read
        .events
        .iter()
        .filter_map(|record| SettingChangedEvent::from_words(&record.payload))
        .collect();
    assert!(
        events.iter().any(|event| event.key == scale
            && event.source == Source::User
            && event.invocation == 7
            && event.target == Some(EventTarget::of(PublishTarget::User(user_profile("player"))))
            && event.new == Some(SettingValue::Float(2.0))),
        "{events:?}"
    );
    // The file of the profile is due after `setting.user_save_delay_ms`.
    let [save] = *service.user_saves() else {
        panic!("one file to write: {:?}", service.user_saves());
    };
    assert_eq!(save.profile, Some(user_profile("player")));
    assert_eq!(save.due, Nanos(1_000 + save_delay(service.registry())));
    assert_eq!(service.next_due(), Some(save.due));
    // No command `setting.user.save` in this registry: the call is refused and tried again
    // later.
    service.start_due_saves(&commands, &mut saves, save.due);
    let [again] = *service.user_saves() else {
        panic!("still one file to write");
    };
    assert!(!again.writing && again.due > save.due);
    // A write made from the values of the moment ends the wait.
    let generation = service.user_generation(Some(user_profile("player")));
    service.user_saved(Some(user_profile("player")), generation, true);
    assert!(service.user_saves().is_empty());
}

/// Who subscribes while a lot runs, then writes, hears of the write, applied in that lot: whether
/// the pass is open already or not, the topics listened to are read at the call, never only as the
/// lot began (request 307: a read of `event.read` that waited for its own write was answered at its
/// deadline, with nothing). Fault: the subscribers read by `begin_lot` alone.
#[test]
fn a_subscriber_come_during_the_lot_hears_the_call_made_after() {
    for open_before in [false, true] {
        let registry = registry(FactSet::new());
        let count = setting_key(registry.decl_index(), "demo.count");
        let mut service = test_settings_service(registry, SAVES);
        let commands = command_registry();
        let write = |value| {
            SettingsEntry::Write(write_named(
                "demo.count",
                SettingValue::Unsigned(value),
                Source::Session,
            ))
        };
        service.begin_lot(Nanos(1), &commands);
        if open_before {
            let _ = service.apply(0, write(21));
        }
        let (_, mut sorter) = listen(
            &commands,
            &[SETTING_CHANGED.name],
            CallSource::interface(3).id(),
        )
        .unwrap_or_else(|error| panic!("setting.changed heard: {error}"));
        let call = t3dd_command::InvocationId {
            source: t3dd_command::SourceId::live(3),
            seq: 1,
        };
        let _ = service.apply_call(call, &commands, write(22));
        assert!(service.close_pass(&commands).is_some());
        commands.sort_events(&mut sorter);
        let topic = commands
            .topic(SETTING_CHANGED.name)
            .unwrap_or_else(|| panic!("setting.changed is registered"));
        let told: Vec<_> = commands
            .read_events(&[topic], 0, 16)
            .events
            .iter()
            .filter_map(|record| SettingChangedEvent::from_words(&record.payload))
            .map(|event| (event.key, event.new))
            .collect();
        assert_eq!(
            told,
            [(count, Some(SettingValue::Unsigned(22)))],
            "the write of the subscriber, alone; the pass open before: {open_before}"
        );
    }
}

/// `error` says that `path` is not there: not found, with no place in a text it does not have
/// (red if it is refused as an invalid text, or its message says a line).
fn assert_no_such_file(
    error: &t3dd_settings::file::SettingsFileError,
    path: &t3dd_command::StoragePath,
) {
    assert_eq!(error.code(), t3dd_command::codes::NOT_FOUND, "{error}");
    assert_eq!(
        error.to_string(),
        format!("{}: no such file", path.to_text())
    );
}

#[test]
fn file_work_migrates_and_merges_on_the_storage() {
    use t3dd_settings::commands::{merge_files, migrate_file};
    use t3dd_settings::file::FileLimits;

    let registry = registry(FactSet::new());
    let storage = t3dd_command::MemoryStorage::new();
    let limits = FileLimits::default();
    // The file of the player, in every build: a former name renamed, an unknown one dropped
    // with its value.
    let player = project_path("settings/player.json");
    put_text(
        &storage,
        &player,
        "{\n  \"format\": \"t3dd.settings.v1\",\n  \"values\": {\n    \"demo.amount\": 3,\n    \"demo.gone\": 1\n  }\n}\n",
    );
    let mut calls = t3dd_command::StorageCalls::immediate(&storage);
    let migrated = match migrate_file(&mut calls, &player, registry.decl_index(), &limits) {
        Ok(migrated) => migrated,
        Err(error) => panic!("the file of the player migrates: {error}"),
    };
    assert!(
        migrated.text.contains("\"demo.count\": 3"),
        "{}",
        migrated.text
    );
    assert!(!migrated.text.contains("demo.gone"));
    assert_eq!(migrated.report.renamed.len(), 1);
    assert_eq!(&*migrated.report.dropped[0].name, "demo.gone");
    assert_eq!(&*migrated.report.dropped[0].value, "1");
    // A file that is not there, and a file of an unknown form, are refused.
    let absent = project_path("settings/absent.json");
    let Err(error) = migrate_file(&mut calls, &absent, registry.decl_index(), &limits) else {
        panic!("a file that is not there is migrated");
    };
    assert_no_such_file(&error, &absent);
    let other = project_path("settings/notes.txt");
    put_text(&storage, &other, "notes");
    let Err(error) = migrate_file(&mut calls, &other, registry.decl_index(), &limits) else {
        panic!("a file neither TOML nor JSON is refused");
    };
    assert_eq!(error.code(), t3dd_settings::codes::FILE_FORMAT_UNKNOWN);
    // Three versions of a file of the author: two disjoint changes merge without conflict; a
    // build without the files of the author refuses.
    let [base, ours, theirs] =
        ["base", "ours", "theirs"].map(|name| project_path(&format!("settings/{name}.toml")));
    let head = "format = \"t3dd.settings.v1\"\n\n[values]\n";
    put_text(
        &storage,
        &base,
        &format!("{head}\"demo.count\" = 4\n\"demo.ratio\" = 0.5\n"),
    );
    put_text(
        &storage,
        &ours,
        &format!("{head}\"demo.count\" = 6\n\"demo.ratio\" = 0.5\n"),
    );
    put_text(
        &storage,
        &theirs,
        &format!("{head}\"demo.count\" = 4\n\"demo.ratio\" = 0.75\n"),
    );
    let merged = merge_files(&mut calls, [&base, &ours, &theirs], &limits);
    #[cfg(feature = "author-files")]
    {
        let Ok(merged) = merged else {
            panic!("the three versions merge: {merged:?}");
        };
        assert!(merged.conflicts.is_empty());
        assert!(merged.text.contains("\"demo.count\" = 6"));
        assert!(merged.text.contains("\"demo.ratio\" = 0.75"));
        let toml = project_path("settings/old.toml");
        put_text(&storage, &toml, "[values]\n\"demo.amount\" = 2\n");
        let Ok(migrated) = migrate_file(&mut calls, &toml, registry.decl_index(), &limits) else {
            panic!("the file of the author migrates");
        };
        assert!(migrated.text.contains("format = \"t3dd.settings.v1\""));
        assert!(migrated.text.contains("\"demo.count\" = 2"));
    }
    #[cfg(feature = "author-files")]
    {
        let absent_base = project_path("settings/absent.toml");
        let Err(error) = merge_files(&mut calls, [&absent_base, &ours, &theirs], &limits) else {
            panic!("a merge from a file that is not there");
        };
        assert_no_such_file(&error, &absent_base);
    }
    #[cfg(not(feature = "author-files"))]
    {
        let Err(error) = merged else {
            panic!("a build without the files of the author merges none");
        };
        assert_eq!(error.code(), t3dd_settings::codes::AUTHOR_FILES_ABSENT);
    }
}

#[test]
fn service_writes_a_profile_the_registry_posed() {
    let commands = command_registry();
    let (registry, _, _) = following_text_scale(1.5, Source::User);
    let mut service = test_settings_service(registry, 5);
    service.begin_lot(Nanos(10), &commands);
    // The person turns the following off: the values of the moment are posed, the profile's
    // file is to be written.
    let _ = service.apply(
        1,
        SettingsEntry::Write(write_named(
            "setting.user.follow_platform@user:player",
            SettingValue::Bool(false),
            Source::User,
        )),
    );
    let _ = service.close_pass(&commands);
    assert!(
        service
            .user_saves()
            .iter()
            .any(|save| save.profile == Some(user_profile("player"))),
        "{:?}",
        service.user_saves()
    );
}

/// A service over a registry with two tracks, born named `a` and `b`, as `service_of` gives it,
/// with the key of `demo.detail`.
fn two_tracks_service() -> (SettingsService, Registry, CallSource, SettingKey) {
    let mut registry = registry(FactSet::new());
    registry.track_born(TrackId::from_raw(1), Some(name_key("a")), None);
    registry.track_born(TrackId::from_raw(2), Some(name_key("b")), None);
    let detail = setting_key(registry.decl_index(), "demo.detail");
    let (service, commands, source) = service_of(registry);
    (service, commands, source, detail)
}

/// A service over `registry`, with a registry of commands where every topic of the domain has
/// a subscriber, and the local source of its writes, made once and kept, whose identity the
/// service is given.
fn service_of(registry: SettingsRegistry) -> (SettingsService, Registry, CallSource) {
    let commands = command_registry();
    let listener = CallSource::interface(2);
    let topics: Vec<_> = TOPICS
        .iter()
        .filter_map(|topic| commands.topic(topic.name))
        .collect();
    if commands.subscribe(listener.id(), &topics).is_none() {
        panic!("a subscription");
    }
    (
        test_settings_service(registry, SAVES),
        commands,
        saves_source(),
    )
}

/// Fixed (test): the number of the local source of the saves of this file, apart from the
/// sources of its writes.
const SAVES: u32 = 6;

/// The local source the facade keeps for the writes of the player's files, lent to
/// `start_due_saves`: one per test, made once and kept, whose identity the service is given.
fn saves_source() -> CallSource {
    CallSource::interface(SAVES)
}

/// The words of the events of `topic` emitted since `after`, and the number to read after;
/// once per registry of commands.
fn events_of(commands: &Registry, topic: &str, after: u64) -> (Vec<EventPayload>, u64) {
    let Some(topic) = commands.topic(topic) else {
        panic!("{topic} is registered");
    };
    // The one sorter of the registry, taken here: each test reads its events once.
    let Some(mut sorter) = commands.event_sorter() else {
        panic!("the sorter of the events, taken once");
    };
    commands.sort_events(&mut sorter);
    let read = commands.read_events(&[topic], after, 64);
    (
        read.events.iter().map(|record| record.payload).collect(),
        read.last,
    )
}

/// The values the authority `authority` imposes on the speed.
fn imposed(
    registry: &SettingsRegistry,
    authority: TrackId,
    speed: u64,
) -> t3dd_settings::ImposedValues {
    let mut values = t3dd_settings::ImposedValues::new(authority);
    values.push(
        setting_key(registry.decl_index(), "demo.speed"),
        SettingValue::Unsigned(speed),
    );
    values
}

#[test]
fn imposed_values_reach_the_tracks_without_other_entry() {
    let registry = two_track_registry();
    let values = imposed(&registry, TrackId::from_raw(1), 7);
    let (mut service, commands, _saves) = service_of(registry);
    if let Err(error) =
        service
            .registry_mut()
            .impose(TrackId::MAIN, &values, t3dd_settings::TickIndex(40))
    {
        panic!("the values are imposed: {error}");
    }
    // The values wait: the service says it has work now.
    service.begin_lot(Nanos(5), &commands);
    assert!(service.next_due().is_some_and(|due| due <= Nanos(5)));
    service.apply_waiting();
    let Some(mut version) = service.close_pass(&commands) else {
        panic!("the imposed values go out without any other entry");
    };
    let Some(delta) = version.take_delta(PublishTarget::Track(TrackId::MAIN)) else {
        panic!("the world that does not decide has a buffer");
    };
    assert_eq!(delta.at(), Some(t3dd_settings::TickIndex(40)));
    assert_eq!(
        delta.value_of_key(demo(), FieldIndex(4), None),
        Some(&SettingValue::Unsigned(7))
    );
    assert!(service.next_due().is_none());
}

#[test]
fn imposed_values_keep_their_step_when_imposed_after_the_last_entry() {
    let registry = two_track_registry();
    let values = imposed(&registry, TrackId::from_raw(1), 9);
    let (mut service, commands, _saves) = service_of(registry);
    service.begin_lot(Nanos(5), &commands);
    let _ = service.apply(
        1,
        session_write(demo_ref(0), Address::Common, SettingValue::Unsigned(12)),
    );
    if let Err(error) =
        service
            .registry_mut()
            .impose(TrackId::MAIN, &values, t3dd_settings::TickIndex(77))
    {
        panic!("the values are imposed: {error}");
    }
    let Some(mut version) = service.close_pass(&commands) else {
        panic!("a version");
    };
    let Some(delta) = version.take_delta(PublishTarget::Track(TrackId::MAIN)) else {
        panic!("a buffer");
    };
    assert_eq!(delta.at(), Some(t3dd_settings::TickIndex(77)));
    assert_eq!(
        delta.value_of_key(demo(), FieldIndex(4), None),
        Some(&SettingValue::Unsigned(9))
    );
}

#[test]
fn track_removed_in_pass_keeps_births_right() {
    let mut registry = registry(FactSet::new());
    registry.track_born(TrackId::from_raw(1), Some(name_key("b")), None);
    let mut out = VersionOut::new();
    registry.open_pass(Nanos(1), false, &mut out);
    // A value aimed at B, then A is born, then a common change, then B goes.
    let _ = registry.apply_entry(
        1,
        SettingsEntry::Write(write_named(
            "demo.steps@b",
            SettingValue::Unsigned(6),
            Source::Session,
        )),
        &mut out,
    );
    registry.track_born(TrackId::from_raw(2), Some(name_key("a")), None);
    let _ = registry.apply_entry(
        2,
        session_write(demo_ref(0), Address::Common, SettingValue::Unsigned(50)),
        &mut out,
    );
    registry.track_removed(TrackId::from_raw(1));
    let mut version = closed_version(&mut registry, &mut out);
    let Some((len, copy)) = applied(&mut version, PublishTarget::Track(TrackId::from_raw(2)))
    else {
        panic!("the world born in the pass takes the change made after its birth");
    };
    assert_eq!((len, copy.count), (1, 50));
}

/// What a pass that writes the title `times` times, with `worlds` worlds, allocates.
fn title_writes(worlds: u16, times: usize) -> u64 {
    let mut registry = registry(FactSet::new());
    for raw in 0..worlds {
        registry.track_born(TrackId::from_raw(raw), None, None);
    }
    let mut out = VersionOut::new();
    let mut texts: Vec<SettingsEntry> = (0..times)
        .map(|at| {
            session_write(
                demo_ref(5),
                Address::Common,
                SettingValue::Text(Box::from(format!("title {at}").as_str())),
            )
        })
        .collect();
    // The outputs reach their size first.
    for warm in ["warm", "warmer"] {
        registry.open_pass(Nanos(1), false, &mut out);
        let _ = registry.apply_entry(
            0,
            session_write(
                demo_ref(5),
                Address::Common,
                SettingValue::Text(Box::from(warm)),
            ),
            &mut out,
        );
        let _ = registry.close_pass(&mut out);
        out.free_released();
    }
    let mut version = None;
    let counted = allocations_of!(|| {
        registry.open_pass(Nanos(2), false, &mut out);
        for entry in texts.drain(..) {
            let _ = registry.apply_entry(1, entry, &mut out);
        }
        version = registry.close_pass(&mut out);
    });
    assert!(version.is_some());
    counted
}

#[test]
fn text_written_again_costs_nothing_per_world() {
    // Each new write of a text costs the same with one world as with four: the copies of the
    // references are written once, at the end of the pass.
    let one = title_writes(1, 5) - title_writes(1, 1);
    let four = title_writes(4, 5) - title_writes(4, 1);
    assert_eq!(one, four, "one world: {one}, four worlds: {four}");
}

#[test]
fn session_follow_off_poses_nothing() {
    let (mut registry, scale, person) = following_text_scale(1.25, Source::Session);
    // A session value of `false` (a test, the CI) is no choice of the person: nothing posed.
    follow(&mut registry, false, "@user:player", Source::Session);
    assert_eq!(
        registry.position(scale, person).map(|at| at.source()),
        Some(Source::Declared)
    );
    alone(&mut registry, platform(2.0));
    assert_eq!(
        registry.effective(scale, person),
        Some(&SettingValue::Float(2.0))
    );
}

#[test]
fn follow_off_poses_only_what_followed() {
    let (mut registry, scale, person) = following_text_scale(1.25, Source::User);
    // A session value gives the scale for a while: it is not the person's.
    let (reply, _) = alone(
        &mut registry,
        SettingsEntry::Write(write_named(
            "demo.text_scale",
            SettingValue::Float(3.0),
            Source::Session,
        )),
    );
    assert!(matches!(reply, ReplyOutcome::Written(Ok(_))));
    follow(&mut registry, false, "@user:player", Source::User);
    // The session goes: the profile poses nothing for the scale, its default comes back.
    let (reply, _) = alone(
        &mut registry,
        SettingsEntry::Clear(ClearRequest {
            what: ClearWhat::One(SettingTarget::Name(Box::from("demo.text_scale"))),
            source: Source::Session,
        }),
    );
    assert!(matches!(reply, ReplyOutcome::Cleared(Ok(_))));
    assert_eq!(
        registry.effective(scale, person),
        Some(&SettingValue::Float(1.25))
    );
    assert_eq!(
        registry.position(scale, person).map(|at| at.source()),
        Some(Source::Declared)
    );
}

#[test]
fn user_write_of_the_default_is_saved() {
    let mut registry =
        registry(FactSet::new().with("platform.a11y.text_scale", FactValue::Float(1.5)));
    registry.user_born(user_profile("player"), None);
    let (mut service, commands, _saves) = service_of(registry);
    service.begin_lot(Nanos(3), &commands);
    // The person chooses exactly the value the platform gives: unchanged, but a choice.
    let reply = service.apply(
        1,
        SettingsEntry::Write(write_named(
            "demo.text_scale@user:player",
            SettingValue::Float(1.5),
            Source::User,
        )),
    );
    assert!(
        matches!(reply, ReplyOutcome::Written(Ok(ref written)) if written.status == WriteStatus::Unchanged),
        "{reply:?}"
    );
    let _ = service.close_pass(&commands);
    assert!(
        service
            .user_saves()
            .iter()
            .any(|save| save.profile == Some(user_profile("player")))
    );
}

#[test]
fn changed_sets_are_taken_once() {
    let mut registry = registry(FactSet::new());
    registry.track_born(TrackId::MAIN, None, None);
    let (mut service, commands, _saves) = service_of(registry);
    service.begin_lot(Nanos(1), &commands);
    let _ = service.apply(
        1,
        session_write(demo_ref(0), Address::Common, SettingValue::Unsigned(60)),
    );
    let _ = service.close_pass(&commands);
    assert_eq!(service.take_changed_sets().len(), 1);
    // A lot without any pass: nothing changed, nothing to take.
    service.begin_lot(Nanos(2), &commands);
    service.apply_waiting();
    let _ = service.close_pass(&commands);
    assert!(service.take_changed_sets().is_empty());
}

#[test]
fn pending_changed_once_and_at_the_end() {
    let (mut service, commands, _saves) = service_of(registry(FactSet::new()));
    let depth = setting_key(
        service.registry().decl_index(),
        t3dd_settings::commands::FileSettings::FILE_MAX_DEPTH_NAME,
    );
    let write_depth = |service: &mut SettingsService, depth: u64, now: u64| {
        service.begin_lot(Nanos(now), &commands);
        let _ = service.apply(
            1,
            SettingsEntry::Write(write_named(
                t3dd_settings::commands::FileSettings::FILE_MAX_DEPTH_NAME,
                SettingValue::Unsigned(depth),
                Source::Session,
            )),
        );
        let _ = service.close_pass(&commands);
    };
    write_depth(&mut service, 64, 1);
    write_depth(&mut service, 32, 2);
    write_depth(&mut service, 128, 3);
    let (events, _) = events_of(&commands, "setting.pending.changed", 0);
    // Once when the value begins to wait, once when the wait ends; nothing for the second
    // value that waits too.
    let states: Vec<(u64, u64)> = events.iter().map(|words| (words[0], words[1])).collect();
    assert_eq!(
        states,
        [(u64::from(depth.0), 0), (u64::from(depth.0), 1)],
        "{events:?}"
    );
}

#[test]
fn failed_save_waits_the_delay() {
    let mut registry = registry(FactSet::new());
    registry.user_born(user_profile("player"), None);
    let (mut service, commands, _saves) = service_of(registry);
    service.begin_lot(Nanos(0), &commands);
    service.mark_user_changed(Some(user_profile("player")));
    let generation = service.user_generation(Some(user_profile("player")));
    // The write fails at a later lot, past the first delay.
    let delay = save_delay(service.registry());
    let failed = delay + 100 * NS_PER_MS;
    service.begin_lot(Nanos(failed), &commands);
    service.user_saved(Some(user_profile("player")), generation, false);
    let [save] = *service.user_saves() else {
        panic!("still due");
    };
    // Tried again `setting.user_save_delay_ms` after the failure, never at once.
    assert!(!save.writing);
    assert_eq!(save.due, Nanos(failed + delay));
}

#[test]
fn removed_profile_is_not_saved() {
    let mut registry = registry(FactSet::new());
    registry.user_born(user_profile("player"), None);
    let (mut service, commands, mut saves) = service_of(registry);
    service.begin_lot(Nanos(0), &commands);
    service.mark_user_changed(Some(user_profile("player")));
    service.registry_mut().user_removed(user_profile("player"));
    service.start_due_saves(&commands, &mut saves, Nanos(u64::MAX));
    assert!(
        service.user_saves().is_empty(),
        "{:?}",
        service.user_saves()
    );
    assert!(service.next_due().is_none());
}

#[test]
fn skipped_number_is_never_given_twice() {
    let mut registry = registry(FactSet::new());
    let mut out = VersionOut::new();
    // A write that only waits for a reload: done, numbered, but the pass gives no version.
    registry.open_pass(Nanos(1), false, &mut out);
    let ReplyOutcome::Written(Ok(waits)) = registry.apply_entry(
        1,
        SettingsEntry::Write(write_named(
            t3dd_settings::commands::FileSettings::FILE_MAX_DEPTH_NAME,
            SettingValue::Unsigned(64),
            Source::Session,
        )),
        &mut out,
    ) else {
        panic!("the write is done");
    };
    assert!(registry.close_pass(&mut out).is_none());
    let Some(skipped) = waits.version else {
        panic!("the write announces the number of its pass");
    };
    // The next version takes the next number, never the skipped one.
    registry.open_pass(Nanos(2), false, &mut out);
    let _ = registry.apply_entry(
        2,
        session_write(demo_ref(0), Address::Common, SettingValue::Unsigned(9)),
        &mut out,
    );
    let version = closed_version(&mut registry, &mut out);
    assert_eq!(version.number(), skipped + 1);
}

#[test]
fn queue_capacity_bounds_the_waiting_entries() {
    let (mut service, _commands, _saves) = service_of(registry(FactSet::new()));
    let reloaded = || {
        SettingsEntry::Reloaded(t3dd_settings::Reloaded {
            target: t3dd_settings::ReloadTarget::Host,
            module: None,
            track: None,
        })
    };
    // `setting.queue_capacity` entries wait, not one more.
    let capacity = file_settings(service.registry()).queue_capacity;
    for at in 0..capacity {
        assert!(service.push(reloaded()).is_ok(), "entry {at}");
    }
    assert!(service.push(reloaded()).is_err());
}

#[test]
fn s1_applies_facts_and_answers() {
    let mut registry =
        registry(FactSet::new().with("platform.a11y.text_scale", FactValue::Float(1.0)));
    registry.user_born(user_profile("player"), None);
    let scale = setting_key(registry.decl_index(), "demo.text_scale");
    let (mut service, commands, _saves) = service_of(registry);
    let facts = FactSet::new().with("platform.a11y.text_scale", FactValue::Float(2.5));
    assert!(service.push(SettingsEntry::Facts(facts)).is_ok());
    service.begin_lot(Nanos(1), &commands);
    service.apply_waiting();
    assert!(matches!(
        service.replies(),
        [reply] if matches!(&reply.outcome, ReplyOutcome::Facts(facts) if facts.applied == 1)
    ));
    assert!(service.close_pass(&commands).is_some());
    assert_eq!(
        service
            .registry()
            .effective(scale, Address::User(user_profile("player"))),
        Some(&SettingValue::Float(2.5))
    );
    let (events, _) = events_of(&commands, "setting.fact.changed", 0);
    assert_eq!(events.len(), 1);
    assert_eq!((events[0][0], events[0][1]), (1, 0));
}

#[test]
fn a_fact_that_settles_is_due() {
    // A fact that gives means back waits `setting.fact_settle_ms` before it applies.
    let registry = registry(FactSet::new().with(
        t3dd_settings::fact_names::CPU_AVAILABLE_TOTAL,
        FactValue::Unsigned(4),
    ));
    let settle = u64::from(registry.registry_settings().fact_settle_ms) * NS_PER_MS;
    let (mut service, commands, _saves) = service_of(registry);
    let more = FactSet::new().with(
        t3dd_settings::fact_names::CPU_AVAILABLE_TOTAL,
        FactValue::Unsigned(8),
    );
    assert!(service.push(SettingsEntry::Facts(more)).is_ok());
    service.begin_lot(Nanos(1_000), &commands);
    service.apply_waiting();
    let _ = service.close_pass(&commands);
    assert_eq!(service.next_due(), Some(Nanos(1_000 + settle)));
}

#[test]
fn player_file_waits_its_delay_and_its_generation() {
    let mut registry = registry(FactSet::new());
    registry.user_born(user_profile("player"), None);
    let (mut service, commands, mut saves) = service_of(registry);
    let delay = save_delay(service.registry());
    service.begin_lot(Nanos(0), &commands);
    service.mark_user_changed(Some(user_profile("player")));
    // A change later starts the delay again.
    service.begin_lot(Nanos(100), &commands);
    service.mark_user_changed(Some(user_profile("player")));
    let [save] = *service.user_saves() else {
        panic!("one file");
    };
    assert_eq!(save.due, Nanos(100 + delay));
    let copied = service.user_generation(Some(user_profile("player")));
    // A write made from an older copy leaves the file due.
    service.mark_user_changed(Some(user_profile("player")));
    service.user_saved(Some(user_profile("player")), copied, true);
    assert_eq!(service.user_saves().len(), 1);
    // Without a command `setting.user.save` here, the call is refused and tried again later
    // (`one_write_per_profile_at_a_time` proves one write at a time).
    service.start_due_saves(&commands, &mut saves, Nanos(u64::MAX));
    let [save] = *service.user_saves() else {
        panic!("one file");
    };
    assert!(
        !save.writing,
        "the command is absent here: refused, tried again later"
    );
}

#[test]
fn file_topic_says_what_was_read() {
    let registry = registry(FactSet::new());
    let index = registry.decl_index().clone();
    let (mut service, commands, _saves) = service_of(registry);
    let content = t3dd_collections::ContentHash::of(b"project");
    let mut parsed = ParsedSettingsFile::new(FileOrigin {
        layer: FileLayer::Project,
        path: Box::from(PROJECT_FILE),
        content,
    });
    parsed.push_value(
        &index,
        "demo.count",
        EntryValue::Value(SettingValue::Unsigned(33)),
        t3dd_settings::FilePosition { line: 4, column: 1 },
    );
    let prepared = prepare_source(&SourceSnapshot::default(), parsed);
    service.begin_lot(Nanos(1), &commands);
    let _ = service.apply(3, SettingsEntry::SwapSource(Box::new(prepared)));
    let _ = service.close_pass(&commands);
    let (events, _) = events_of(&commands, "setting.file.changed", 0);
    let mut head = [0_u8; 8];
    head.copy_from_slice(&content.0[..8]);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0][1], u64::from_le_bytes(head));
    assert_eq!(events[0][2], 1);
}

#[test]
fn file_limits_follow_their_settings() {
    let mut registry = registry(FactSet::new());
    let mut out = VersionOut::new();
    registry.open_pass(Nanos(1), false, &mut out);
    for (name, value) in [
        (
            t3dd_settings::commands::FileSettings::FILE_MAX_DEPTH_NAME,
            40,
        ),
        (
            t3dd_settings::commands::FileSettings::FILE_MAX_BYTES_NAME,
            1 << 20,
        ),
    ] {
        let _ = registry.apply_entry(
            1,
            SettingsEntry::Write(write_named(
                name,
                SettingValue::Unsigned(value),
                Source::Session,
            )),
            &mut out,
        );
    }
    let _ = registry.close_pass(&mut out);
    // Read again with the files: the limits are those of the settings.
    let _ = registry.apply_batch(
        &mut {
            let mut batch = t3dd_settings::SettingsBatch::new();
            batch.push(
                0,
                SettingsEntry::Reloaded(t3dd_settings::Reloaded {
                    target: t3dd_settings::ReloadTarget::Resource("settings_files"),
                    module: None,
                    track: None,
                }),
            );
            batch
        },
        &mut out,
    );
    let Some(set) = registry.current(t3dd_settings::commands::FileSettings::DECL, None) else {
        panic!("the settings of the files are declared");
    };
    let Some(files) = t3dd_reflect::value_as::<t3dd_settings::commands::FileSettings>(set) else {
        panic!("the set is FileSettings");
    };
    let limits = files.file_limits();
    assert_eq!((limits.max_depth, limits.max_bytes), (40, 1 << 20));
}

/// The arguments of the write of a file of the player the tests declare.
#[t3dd_command::command_args]
#[reflect(name = "setting.user_save_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SaveArgs {
    /// The profile; empty for the user's file.
    #[reflect(length(0..=32))]
    pub profile: String,
}

/// A write of the file of the player that runs in the background, as the one of the domain
/// will: a call starts a job, its answer comes later.
#[t3dd_command::command_set]
mod saves {
    use t3dd_command::{CommandError, JobCtx, JobStep, NoResult};

    use super::SaveArgs;

    /// Write the file of the player or of one of its profiles.
    #[command(name = "setting.user.save", effect = observe, phase = background,
              priority = background, resumable = checkpoint, scope = global,
              example(args = "{}"))]
    fn save(
        _args: &SaveArgs,
        _result: &mut NoResult,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        Ok(JobStep::Done)
    }
}

#[test]
fn one_write_per_profile_at_a_time() {
    let commands = t3dd_command::test_support::test_registry(&[&saves::SET], Vec::new())
        .unwrap_or_else(|said| panic!("{said}"));
    // The jobs are held, never run: a write that has begun and not ended.
    if !commands.set_runner(Box::new(HeldJobs::default())) {
        panic!("the runner is installed");
    }
    let mut registry = registry(FactSet::new());
    registry.user_born(user_profile("player"), None);
    let mut saves = saves_source();
    let mut service = test_settings_service(registry, SAVES);
    service.begin_lot(Nanos(0), &commands);
    service.mark_user_changed(Some(user_profile("player")));
    let copied = service.user_generation(Some(user_profile("player")));
    service.start_due_saves(&commands, &mut saves, Nanos(u64::MAX));
    let [save] = *service.user_saves() else {
        panic!("one file");
    };
    assert!(save.writing, "the call started a write");
    // While it writes, the profile is not due again, and no second write starts.
    assert!(service.next_due().is_none());
    service.mark_user_changed(Some(user_profile("player")));
    service.start_due_saves(&commands, &mut saves, Nanos(u64::MAX));
    let [save] = *service.user_saves() else {
        panic!("one file");
    };
    assert!(save.writing);
    // The write made from the older values ends: the profile is due again, for the change.
    service.user_saved(Some(user_profile("player")), copied, true);
    let [save] = *service.user_saves() else {
        panic!("still due");
    };
    assert!(!save.writing);
    assert_eq!(service.next_due(), Some(save.due));
}

/// What a pass allocates that changes the title, then writes `writes` times the scale of a
/// profile, which reads its copy of the demo set: the same, whatever `writes`.
fn context_writes(writes: usize) -> u64 {
    counted_pass(|round| {
        let mut entries = vec![session_write(
            demo_ref(5),
            Address::Common,
            SettingValue::Text(format!("title {round}").into_boxed_str()),
        )];
        entries.extend((0..writes).map(|at| scale_write(round, at)));
        entries
    })
}

/// What the fourth of four passes allocates, in a registry with the profile `player`, the pass
/// of `round` applying the entries `entries_of` gives: the lists and the outputs reach their
/// size in the first three.
fn counted_pass(entries_of: impl Fn(usize) -> Vec<SettingsEntry>) -> u64 {
    let mut registry = registry(FactSet::new());
    registry.user_born(user_profile("player"), None);
    let mut out = VersionOut::new();
    let mut pass = |round: usize| {
        let mut entries = entries_of(round);
        let counted = allocations_of!(|| {
            registry.open_pass(Nanos(1), false, &mut out);
            for entry in entries.drain(..) {
                let _ = registry.apply_entry(1, entry, &mut out);
            }
            let _ = registry.close_pass(&mut out);
        });
        out.free_released();
        counted
    };
    for round in 0..3 {
        pass(round);
    }
    pass(3)
}

/// The session write of the scale of the profile `player`: 1 or 2 by the parity of
/// `round + at`, so that each pass changes it.
fn scale_write(round: usize, at: usize) -> SettingsEntry {
    session_write(
        demo_ref(3),
        Address::User(user_profile("player")),
        SettingValue::Float(if (round + at).is_multiple_of(2) {
            1.0
        } else {
            2.0
        }),
    )
}

#[test]
fn context_writes_after_a_common_change_cost_nothing_more() {
    // The copy of the profile catches up with the new title once, not at each write.
    let one = context_writes(1);
    let five = context_writes(5);
    assert_eq!(one, five, "one write: {one}, five writes: {five}");
}

/// The events of `setting.pending.changed` read back, from the first.
fn waits_of(commands: &Registry) -> Vec<PendingChangedEvent> {
    let (events, _) = events_of(commands, PENDING_CHANGED.name, 0);
    events
        .iter()
        .filter_map(|words| PendingChangedEvent::from_words(words))
        .collect()
}

#[test]
fn each_context_ends_its_own_wait() {
    let (mut service, commands, _saves, detail) = two_tracks_service();
    let write_detail = |service: &mut SettingsService, world: &str, value: u64, now: u64| {
        service.begin_lot(Nanos(now), &commands);
        let reply = service.apply(
            1,
            SettingsEntry::Write(write_named(
                &format!("demo.detail@{world}"),
                SettingValue::Unsigned(value),
                Source::Session,
            )),
        );
        assert!(matches!(reply, ReplyOutcome::Written(Ok(_))), "{reply:?}");
        let _ = service.close_pass(&commands);
    };
    // Both worlds wait for their scene; then a goes back to its running value, and b goes.
    write_detail(&mut service, "a", 3, 1);
    write_detail(&mut service, "b", 3, 2);
    write_detail(&mut service, "a", 1, 3);
    service.begin_lot(Nanos(4), &commands);
    service.registry_mut().track_removed(TrackId::from_raw(2));
    // A pass opens before the close: the end of the wait is not lost with it.
    let _ = service.apply(
        2,
        session_write(demo_ref(0), Address::Common, SettingValue::Unsigned(9)),
    );
    let _ = service.close_pass(&commands);
    let world = |raw| {
        Some(EventTarget::of(PublishTarget::Track(TrackId::from_raw(
            raw,
        ))))
    };
    let states: Vec<(SettingKey, bool, Option<EventTarget>)> = waits_of(&commands)
        .iter()
        .map(|event| (event.key, event.ended, event.target))
        .collect();
    assert_eq!(
        states,
        [
            (detail, false, world(1)),
            (detail, false, world(2)),
            (detail, true, world(1)),
            (detail, true, world(2)),
        ]
    );
}

#[test]
fn the_next_lot_releases_the_waits_a_lot_said() {
    let mut registry = registry(FactSet::new());
    registry.track_born(TrackId::from_raw(1), Some(name_key("a")), None);
    let (mut service, commands, _saves) = service_of(registry);
    service.begin_lot(Nanos(1), &commands);
    let reply = service.apply(
        1,
        SettingsEntry::Write(write_named(
            "demo.detail@a",
            SettingValue::Unsigned(3),
            Source::Session,
        )),
    );
    assert!(matches!(reply, ReplyOutcome::Written(Ok(_))), "{reply:?}");
    let _ = service.close_pass(&commands);
    assert_eq!(
        t3dd_settings::test_support::reload_waits(&service, ReloadTarget::Scene),
        [(TrackId::from_raw(1), Some(3))]
    );
    // The next lot opens: what the lot before said is released before any series, and a lot
    // without a write of it says nothing of it.
    service.begin_lot(Nanos(2), &commands);
    assert!(t3dd_settings::test_support::reload_waits(&service, ReloadTarget::Scene).is_empty());
    service.apply_waiting();
    let _ = service.close_pass(&commands);
    assert!(t3dd_settings::test_support::reload_waits(&service, ReloadTarget::Scene).is_empty());
}

#[test]
fn follow_off_poses_an_auto_of_the_project() {
    let (mut registry, scale, person) = following_text_scale(1.25, Source::User);
    // The project asks for the rule: the profile follows the platform through it.
    let index = registry.decl_index().clone();
    let mut parsed = ParsedSettingsFile::new(FileOrigin {
        layer: FileLayer::Project,
        path: Box::from(PROJECT_FILE),
        content: t3dd_collections::ContentHash::of(b"auto"),
    });
    parsed.push_value(
        &index,
        "demo.text_scale",
        EntryValue::Auto,
        t3dd_settings::FilePosition { line: 4, column: 1 },
    );
    let prepared = prepare_source(&SourceSnapshot::default(), parsed);
    let (reply, _) = alone(&mut registry, SettingsEntry::SwapSource(Box::new(prepared)));
    assert!(matches!(reply, ReplyOutcome::Swapped(_)), "{reply:?}");
    assert_eq!(
        registry.position(scale, person).map(|at| at.source()),
        Some(Source::Project)
    );
    // The person turns the following off: the value of the moment is theirs from now on.
    follow(&mut registry, false, "@user:player", Source::User);
    assert_eq!(
        registry.position(scale, person).map(|at| at.source()),
        Some(Source::User)
    );
    alone(&mut registry, platform(3.0));
    assert_eq!(
        registry.effective(scale, person),
        Some(&SettingValue::Float(1.25))
    );
}

#[test]
fn imposed_change_is_said_imposed() {
    let mut registry = two_track_registry();
    let speed = setting_key(registry.decl_index(), "demo.speed");
    let values = imposed(&registry, TrackId::from_raw(1), 7);
    let mut out = VersionOut::new();
    registry.open_pass(Nanos(1), true, &mut out);
    if let Err(error) = registry.impose(TrackId::MAIN, &values, t3dd_settings::TickIndex(5)) {
        panic!("the values are imposed: {error}");
    }
    // A write with nothing to do with the speed follows in the same pass.
    let _ = registry.apply_entry(
        9,
        session_write(demo_ref(0), Address::Common, SettingValue::Unsigned(12)),
        &mut out,
    );
    assert!(registry.close_pass(&mut out).is_some());
    let said: Vec<(t3dd_settings::Cause, u64)> = out
        .events
        .iter()
        .filter(|event| event.key == speed)
        .map(|event| (event.cause, event.invocation))
        .collect();
    assert_eq!(said, [(t3dd_settings::Cause::Imposed, 0)]);
}

#[test]
fn same_user_entry_is_not_saved_again() {
    let mut registry = registry(FactSet::new());
    registry.user_born(user_profile("player"), None);
    let (mut service, commands, _saves) = service_of(registry);
    let choose = |service: &mut SettingsService, now: u64| {
        service.begin_lot(Nanos(now), &commands);
        let reply = service.apply(
            1,
            SettingsEntry::Write(write_named(
                "demo.text_scale@user:player",
                SettingValue::Float(2.0),
                Source::User,
            )),
        );
        let _ = service.close_pass(&commands);
        match reply {
            ReplyOutcome::Written(Ok(written)) => written.status,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(choose(&mut service, 1), WriteStatus::Done);
    let generation = service.user_generation(Some(user_profile("player")));
    service.user_saved(Some(user_profile("player")), generation, true);
    // The same choice again: the profile holds this entry already, its file stays as it is.
    assert_eq!(choose(&mut service, 2), WriteStatus::Unchanged);
    assert!(
        service.user_saves().is_empty(),
        "{:?}",
        service.user_saves()
    );
}

/// What a pass allocates that writes the fields of `order`, in that order: a common text (the
/// title 5, the subtitle 7) or the scale of a profile (3); warmed first with the same order.
fn ordered_writes(order: &[u16]) -> u64 {
    counted_pass(|round| {
        order
            .iter()
            .enumerate()
            .map(|(at, field)| {
                if *field == 3 {
                    scale_write(round, at)
                } else {
                    session_write(
                        demo_ref(*field),
                        Address::Common,
                        SettingValue::Text(format!("text {round}").into_boxed_str()),
                    )
                }
            })
            .collect()
    })
}

#[test]
fn alternating_writes_catch_up_only_what_is_new() {
    // The title, the subtitle and the profile's scale, in two orders: when the writes in the
    // profile come between, the copy catches up only with what changed since.
    let between = ordered_writes(&[5, 3, 7, 3]);
    let after = ordered_writes(&[5, 7, 3, 3]);
    assert_eq!(between, after, "between: {between}, after: {after}");
}

#[test]
fn reload_end_names_its_world() {
    let (mut service, commands, _saves, detail) = two_tracks_service();
    service.begin_lot(Nanos(1), &commands);
    for world in ["a", "b"] {
        let _ = service.apply(
            1,
            SettingsEntry::Write(write_named(
                &format!("demo.detail@{world}"),
                SettingValue::Unsigned(3),
                Source::Session,
            )),
        );
    }
    let _ = service.close_pass(&commands);
    // The scene of world a reloads: its wait ends, and the end names it.
    let reloaded = SettingsEntry::Reloaded(t3dd_settings::Reloaded {
        target: t3dd_settings::ReloadTarget::Scene,
        module: None,
        track: Some(TrackId::from_raw(1)),
    });
    assert!(service.push(reloaded).is_ok());
    service.begin_lot(Nanos(2), &commands);
    service.apply_waiting();
    let _ = service.close_pass(&commands);
    let ends: Vec<(SettingKey, Option<EventTarget>, WaitMoment)> = waits_of(&commands)
        .iter()
        .filter(|event| event.ended)
        .map(|event| (event.key, event.target, event.moment))
        .collect();
    assert_eq!(
        ends,
        [(
            detail,
            Some(EventTarget::of(PublishTarget::Track(TrackId::from_raw(1)))),
            WaitMoment::Scene
        )]
    );
}

/// A common value of a setting per world waits in each world for the reload of that world: the
/// scene of world `a` loaded again leaves world `b` on the value it runs.
#[test]
fn a_common_value_waits_in_each_world_for_its_own_reload() {
    let (mut service, commands, _saves, detail) = two_tracks_service();
    let running = |service: &SettingsService, world: u16| {
        let registry = service.registry();
        let (set, field) = registry.decl_index().location(detail)?;
        registry
            .current(set, Some(TrackId::from_raw(world)))
            .map(|set| set.read(field))
    };
    let before = running(&service, 2);
    assert_ne!(before, Some(SettingValue::Unsigned(3)));
    service.begin_lot(Nanos(1), &commands);
    let _ = service.apply(
        1,
        SettingsEntry::Write(write_named(
            "demo.detail",
            SettingValue::Unsigned(3),
            Source::Session,
        )),
    );
    let _ = service.close_pass(&commands);
    assert_eq!(running(&service, 1), before);
    for (world, of_b) in [(1, before.clone()), (2, Some(SettingValue::Unsigned(3)))] {
        let reloaded = SettingsEntry::Reloaded(t3dd_settings::Reloaded {
            target: t3dd_settings::ReloadTarget::Scene,
            module: None,
            track: Some(TrackId::from_raw(world)),
        });
        assert!(service.push(reloaded).is_ok());
        service.begin_lot(Nanos(u64::from(world) + 1), &commands);
        service.apply_waiting();
        let _ = service.close_pass(&commands);
        assert_eq!(running(&service, 1), Some(SettingValue::Unsigned(3)));
        assert_eq!(running(&service, 2), of_b, "after the reload of {world}");
    }
}

#[test]
fn batch_without_service_keeps_no_wait() {
    let mut registry = registry(FactSet::new());
    registry.track_born(TrackId::from_raw(1), Some(name_key("a")), None);
    let (mut service, commands, _saves) = service_of(registry);
    // A batch applied straight on the registry, as a host without the service does: nobody
    // takes its waits, which go with it.
    let mut batch = t3dd_settings::SettingsBatch::new();
    batch.push(
        1,
        SettingsEntry::Write(write_named(
            "demo.detail@a",
            SettingValue::Unsigned(3),
            Source::Session,
        )),
    );
    let mut out = VersionOut::new();
    let _ = service.registry_mut().apply_batch(&mut batch, &mut out);
    service.begin_lot(Nanos(1), &commands);
    let _ = service.close_pass(&commands);
    assert!(waits_of(&commands).is_empty());
}

/// What a dry run of the scale of a profile allocates, after a pass that changed the title
/// (`title`) or not, the profile's copy caught up by a write.
fn tried_after(title: bool) -> u64 {
    let mut registry = registry(FactSet::new());
    registry.user_born(user_profile("player"), None);
    let mut out = VersionOut::new();
    registry.open_pass(Nanos(1), false, &mut out);
    if title {
        let _ = registry.apply_entry(
            1,
            session_write(
                demo_ref(5),
                Address::Common,
                SettingValue::Text(Box::from("new title")),
            ),
            &mut out,
        );
    }
    let _ = registry.apply_entry(
        2,
        session_write(
            demo_ref(3),
            Address::User(user_profile("player")),
            SettingValue::Float(2.0),
        ),
        &mut out,
    );
    let request = write_named(
        "demo.text_scale@user:player",
        SettingValue::Float(3.0),
        Source::Session,
    );
    let counted = allocations_of!(|| {
        let tried = registry.try_write(&request);
        assert!(tried.is_ok());
    });
    let _ = registry.close_pass(&mut out);
    counted
}

#[test]
fn dry_run_in_a_caught_up_context_catches_up_nothing() {
    assert_eq!(tried_after(true), tried_after(false));
}

/// The three contexts of one kind the removal tests use: how each is born, removed, written
/// and published to.
struct ThreeContexts {
    /// The field of the demo set of the scope of these contexts.
    field: u16,
    /// A value of that field, by a small number.
    value: fn(u64) -> SettingValue,
    born: fn(&mut SettingsRegistry, usize),
    removed: fn(&mut SettingsRegistry, usize),
    address: fn(usize) -> Address,
    target: fn(usize) -> PublishTarget,
}

/// A name of an output stage of the tests.
fn stage(at: usize) -> NameKey {
    name_key(["first", "second", "third", "fourth"][at])
}

/// The three worlds.
fn three_worlds() -> ThreeContexts {
    ThreeContexts {
        field: 2,
        value: SettingValue::Unsigned,
        born: |registry, at| {
            let raw = u16::try_from(at).unwrap_or_default();
            registry.track_born(TrackId::from_raw(raw), Some(stage(at)), None);
        },
        removed: |registry, at| {
            registry.track_removed(TrackId::from_raw(u16::try_from(at).unwrap_or_default()));
        },
        address: |at| {
            Address::Track(t3dd_settings::TrackName::Id(TrackId::from_raw(
                u16::try_from(at).unwrap_or_default(),
            )))
        },
        target: |at| PublishTarget::Track(TrackId::from_raw(u16::try_from(at).unwrap_or_default())),
    }
}

/// The three user profiles.
fn three_profiles() -> ThreeContexts {
    ThreeContexts {
        field: 3,
        value: |small| {
            SettingValue::Float(0.5 + 0.25 * f64::from(u32::try_from(small).unwrap_or_default()))
        },
        born: |registry, at| {
            registry.user_born(user_profile(stage(at).as_str()), None);
        },
        removed: |registry, at| registry.user_removed(user_profile(stage(at).as_str())),
        address: |at| Address::User(user_profile(stage(at).as_str())),
        target: |at| PublishTarget::User(user_profile(stage(at).as_str())),
    }
}

/// The three output stages.
fn three_outputs() -> ThreeContexts {
    ThreeContexts {
        field: 8,
        // Never the default of the exposure (1): each write changes the value.
        value: |small| {
            SettingValue::Float(0.125 + 0.25 * f64::from(u32::try_from(small).unwrap_or_default()))
        },
        born: |registry, at| {
            registry.output_born(stage(at));
        },
        removed: |registry, at| registry.output_removed(stage(at)),
        address: |at| Address::Output(stage(at)),
        target: |at| PublishTarget::Output(stage(at)),
    }
}

/// The value of the field `field` in the buffer of `target`, applied to a default copy.
fn field_in(
    version: &mut SettingsVersion,
    target: PublishTarget,
    field: u16,
) -> Option<SettingValue> {
    let (_, copy) = applied(version, target)?;
    Some(copy.read(FieldIndex(field)))
}

/// A context removed in a pass leaves the positions of the others right: the third context
/// takes its changes in this pass and the next, and a context born after loses nothing.
fn removal_keeps_every_change(kind: &ThreeContexts) {
    let mut registry = registry(FactSet::new());
    for at in 0..3 {
        (kind.born)(&mut registry, at);
    }
    let mut out = VersionOut::new();
    let write_at = |registry: &mut SettingsRegistry,
                    at: usize,
                    small: u64,
                    out: &mut VersionOut| {
        let reply = registry.apply_entry(
            1,
            session_write(
                demo_ref(kind.field),
                (kind.address)(at),
                (kind.value)(small),
            ),
            out,
        );
        // Done, never unchanged: a write that changes nothing lists nothing, and would
        // leave the scenario without a position to keep.
        assert!(
            matches!(&reply, ReplyOutcome::Written(Ok(written)) if written.status == WriteStatus::Done),
            "{reply:?}"
        );
    };
    registry.open_pass(Nanos(1), false, &mut out);
    write_at(&mut registry, 0, 3, &mut out);
    write_at(&mut registry, 1, 4, &mut out);
    (kind.removed)(&mut registry, 0);
    // The first context is gone: a write aimed at it finds nobody.
    let gone = registry.apply_entry(
        1,
        session_write(demo_ref(kind.field), (kind.address)(0), (kind.value)(1)),
        &mut out,
    );
    assert!(matches!(gone, ReplyOutcome::Written(Err(_))), "{gone:?}");
    write_at(&mut registry, 2, 5, &mut out);
    // A common change, a context born, the second written again: nothing is lost.
    let _ = registry.apply_entry(
        2,
        session_write(demo_ref(0), Address::Common, SettingValue::Unsigned(40)),
        &mut out,
    );
    (kind.born)(&mut registry, 3);
    write_at(&mut registry, 1, 6, &mut out);
    let mut version = closed_version(&mut registry, &mut out);
    assert_eq!(
        field_in(&mut version, (kind.target)(2), kind.field),
        Some((kind.value)(5))
    );
    let Some((_, second)) = applied(&mut version, (kind.target)(1)) else {
        panic!("the second context has a buffer");
    };
    assert_eq!(second.read(FieldIndex(kind.field)), (kind.value)(6));
    assert_eq!(
        second.count, 40,
        "the common change reaches the second context"
    );
    // The next pass: the third context still takes its changes.
    registry.open_pass(Nanos(2), false, &mut out);
    write_at(&mut registry, 2, 7, &mut out);
    let mut version = closed_version(&mut registry, &mut out);
    assert_eq!(
        field_in(&mut version, (kind.target)(2), kind.field),
        Some((kind.value)(7))
    );
}

#[test]
fn world_removed_in_pass_keeps_every_change() {
    removal_keeps_every_change(&three_worlds());
}

#[test]
fn profile_removed_in_pass_keeps_every_change() {
    removal_keeps_every_change(&three_profiles());
}

#[test]
fn output_removed_in_pass_keeps_every_change() {
    removal_keeps_every_change(&three_outputs());
}

#[test]
fn events_carry_the_call_that_caused_them() {
    let mut registry = registry(FactSet::new());
    registry.track_born(TrackId::MAIN, None, None);
    let (mut service, commands, _saves) = service_of(registry);
    service.begin_lot(Nanos(1), &commands);
    // The call of a source of the interface, as the facade passes it to the service.
    let call = t3dd_command::InvocationId {
        source: t3dd_command::SourceId::live(5),
        seq: 42,
    };
    let _ = service.apply(
        invocation_word(call),
        SettingsEntry::Write(write_named(
            "demo.detail@0",
            SettingValue::Unsigned(3),
            Source::Session,
        )),
    );
    // A change of an effective value: `setting.changed` names its call too.
    let _ = service.apply(
        invocation_word(call),
        session_write(demo_ref(0), Address::Common, SettingValue::Unsigned(21)),
    );
    let _ = service.close_pass(&commands);
    let (Some(pending), Some(changed)) = (
        commands.topic(PENDING_CHANGED.name),
        commands.topic(SETTING_CHANGED.name),
    ) else {
        panic!("the topics are registered");
    };
    let Some(mut sorter) = commands.event_sorter() else {
        panic!("the sorter of the events");
    };
    commands.sort_events(&mut sorter);
    let expected = (call.source.to_word(), call.seq);
    for topic in [pending, changed] {
        let read = commands.read_events(&[topic], 0, 16);
        let calls: Vec<(u64, u32)> = read.events.iter().map(|record| record.invocation).collect();
        assert!(
            !calls.is_empty() && calls.iter().all(|said| *said == expected),
            "{calls:?}"
        );
    }
}

#[test]
fn invocation_word_goes_and_comes_back() {
    use t3dd_command::{InvocationId, SourceId};

    let live = InvocationId {
        source: SourceId::live(5),
        seq: 42,
    };
    let system = InvocationId {
        source: SourceId::SYSTEM,
        seq: 3,
    };
    for call in [live, system, InvocationId::NONE] {
        assert_eq!(invocation_of(invocation_word(call)), call);
    }
    assert_eq!(invocation_word(InvocationId::NONE), 0);
    // A replayed call comes back as the live call it copies: its run is not carried.
    let replayed = InvocationId {
        source: SourceId::replay(2, SourceId::live(5)),
        seq: 7,
    };
    assert_eq!(
        invocation_of(invocation_word(replayed)),
        InvocationId {
            source: SourceId::live(5),
            seq: 7
        }
    );
}

#[test]
fn waiting_entries_are_due_now() {
    let (mut service, commands, _saves) = service_of(registry(FactSet::new()));
    service.begin_lot(Nanos(7), &commands);
    assert!(service.next_due().is_none());
    let reloaded = SettingsEntry::Reloaded(t3dd_settings::Reloaded {
        target: t3dd_settings::ReloadTarget::Host,
        module: None,
        track: None,
    });
    assert!(service.push(reloaded).is_ok());
    assert_eq!(service.next_due(), Some(Nanos(7)));
}

#[test]
fn each_wait_carries_its_own_call() {
    let mut registry = registry(FactSet::new());
    for (raw, name) in [(1, "a"), (2, "b"), (3, "c")] {
        registry.track_born(TrackId::from_raw(raw), Some(name_key(name)), None);
    }
    let detail = setting_key(registry.decl_index(), "demo.detail");
    let mut imposed_detail = t3dd_settings::ImposedValues::new(TrackId::from_raw(3));
    imposed_detail.push(detail, SettingValue::Unsigned(4));
    let (mut service, commands, _saves) = service_of(registry);
    let first = t3dd_command::InvocationId {
        source: t3dd_command::SourceId::live(5),
        seq: 1,
    };
    let second = t3dd_command::InvocationId {
        source: t3dd_command::SourceId::live(5),
        seq: 2,
    };
    let write_detail = |service: &mut SettingsService, world: &str, call| {
        let reply = service.apply(
            invocation_word(call),
            SettingsEntry::Write(write_named(
                &format!("demo.detail@{world}"),
                SettingValue::Unsigned(3),
                Source::Session,
            )),
        );
        assert!(matches!(reply, ReplyOutcome::Written(Ok(_))), "{reply:?}");
    };
    service.begin_lot(Nanos(1), &commands);
    write_detail(&mut service, "a", first);
    let _ = service.close_pass(&commands);
    // The next lot: world a goes, and world b takes a value its authority imposes, both off
    // any call; then a call writes world c.
    service.begin_lot(Nanos(2), &commands);
    service.registry_mut().track_removed(TrackId::from_raw(1));
    if let Err(error) = service.registry_mut().impose(
        TrackId::from_raw(2),
        &imposed_detail,
        t3dd_settings::TickIndex(9),
    ) {
        panic!("the value is imposed: {error}");
    }
    write_detail(&mut service, "c", second);
    let _ = service.close_pass(&commands);
    let Some(topic) = commands.topic(PENDING_CHANGED.name) else {
        panic!("setting.pending.changed is registered");
    };
    let Some(mut sorter) = commands.event_sorter() else {
        panic!("the sorter of the events");
    };
    commands.sort_events(&mut sorter);
    let read = commands.read_events(&[topic], 0, 16);
    let said: Vec<(Option<EventTarget>, bool, (u64, u32))> = read
        .events
        .iter()
        .filter_map(|record| {
            PendingChangedEvent::from_words(&record.payload)
                .map(|event| (event.target, event.ended, record.invocation))
        })
        .collect();
    let world = |raw| {
        Some(EventTarget::of(PublishTarget::Track(TrackId::from_raw(
            raw,
        ))))
    };
    let call = |id: t3dd_command::InvocationId| (id.source.to_word(), id.seq);
    let none = call(t3dd_command::InvocationId::NONE);
    assert_eq!(
        said,
        [
            (world(1), false, call(first)),
            (world(1), true, none),
            (world(2), false, none),
            (world(3), false, call(second)),
        ]
    );
}

#[test]
fn file_entry_of_the_build_says_build_time() {
    // An entry of a file that sets a setting fixed by the build reaches the registry (a file
    // prepared off the readers): it is refused as such, before any source.
    let mut registry = registry(FactSet::new());
    let index = registry.decl_index().clone();
    let mut parsed = ParsedSettingsFile::new(FileOrigin {
        layer: FileLayer::Project,
        path: Box::from(PROJECT_FILE),
        content: t3dd_collections::ContentHash::of(b"build"),
    });
    parsed.push_value(
        &index,
        t3dd_settings::RegistrySettings::AUTHOR_FILES_NAME,
        EntryValue::Value(SettingValue::Bool(false)),
        t3dd_settings::FilePosition { line: 5, column: 1 },
    );
    let prepared = prepare_source(&SourceSnapshot::default(), parsed);
    let (reply, _) = alone(&mut registry, SettingsEntry::SwapSource(Box::new(prepared)));
    let ReplyOutcome::Swapped(swapped) = reply else {
        panic!("{reply:?}");
    };
    let codes: Vec<(t3dd_base::ErrorCode, u32)> = swapped
        .errors
        .iter()
        .map(|error| (error.code, error.at.line))
        .collect();
    assert_eq!(codes, [(t3dd_settings::codes::BUILD_TIME, 5)]);
}

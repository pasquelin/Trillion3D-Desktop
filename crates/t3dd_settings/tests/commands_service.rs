//! The pass of settings of a service batch and the state the batch lends
//! (`docs/design/reglages.md`, amendment 16): one version per pass, the same as a batch, no
//! allocation in a steady state; a world born in the pass takes only what changes after it;
//! a dry run says what the write would; the profiles of the player follow the platform when
//! asked; the service emits `setting.changed` and keeps the files of the player to write.

use t3dd_base::{HostKind, HostProfile, ModuleName, NameKey, Nanos, SessionSeed, TrackId};
use t3dd_command::{
    CallSource, Capabilities, CommandSet, CommandSettingsValues, HostFacts, Registry,
    RegistryBuilder, ShippedOutput,
};
use t3dd_reflect::Reflect;
use t3dd_settings::commands::{
    SETTING_CHANGED, SettingChangedEvent, SettingsService, TOPICS, declare_sets,
};
use t3dd_settings::{
    Address, ClearRequest, ClearWhat, EntryValue, FactSet, FactValue, FactView, FieldBits,
    FieldIndex, PublishTarget, ReplyOutcome, SettingRef, SettingSetDecl, SettingTarget,
    SettingValue, Settings, SettingsBuilder, SettingsEntry, SettingsRegistry, SettingsVersion,
    Source, UserProfileId, VersionOut, WriteRequest, WriteStatus,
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
              sources = "project, user, session", writer = player)]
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
              sources = "platform, user, session", writer = player)]
    pub text_scale: f64,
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
    match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry freezes: {error}"),
    }
}

fn track(raw: u16) -> TrackId {
    TrackId::from_raw(raw)
}

fn profile(name: &str) -> UserProfileId {
    match NameKey::new(name) {
        Ok(key) => UserProfileId(key),
        Err(error) => panic!("{name} is a key: {error:?}"),
    }
}

/// A write of the session by constant.
fn write(reference: SettingRef, address: Address, value: SettingValue) -> SettingsEntry {
    SettingsEntry::Write(WriteRequest {
        target: SettingTarget::Ref(reference, address),
        value: EntryValue::Value(value),
        source: Source::Session,
        dry_run: false,
    })
}

/// A write of `source` by name.
fn write_named(name: &str, value: SettingValue, source: Source) -> WriteRequest {
    WriteRequest {
        target: SettingTarget::Name(Box::from(name)),
        value: EntryValue::Value(value),
        source,
        dry_run: false,
    }
}

/// The key of `name`.
fn key(registry: &SettingsRegistry, name: &str) -> t3dd_settings::SettingKey {
    match registry.decl_index().lookup(name) {
        t3dd_settings::Lookup::Found { key, .. } => key,
        other => panic!("{name}: {other:?}"),
    }
}

/// What the buffer of `target` in `version` carries, applied to a default copy: its count of
/// fields, the copy; nothing when the version has no buffer for it.
fn applied(version: &mut SettingsVersion, target: PublishTarget) -> Option<(usize, DemoSettings)> {
    let mut delta = version.take_delta(target)?;
    let mut copy = DemoSettings::default();
    let mut changed = FieldBits::for_fields(4);
    for run in 0..delta.set_count() {
        assert!(delta.apply_set(run, &mut copy, &mut changed).is_ok());
    }
    Some((delta.len(), copy))
}

#[test]
fn one_pass_one_version() {
    let mut registry = registry(FactSet::new());
    registry.track_born(track(0), None, None);
    let mut out = VersionOut::new();
    registry.open_pass(Nanos(1), false, &mut out);
    let mut numbers = Vec::new();
    for value in [7_u64, 8, 9] {
        let ReplyOutcome::Written(Ok(written)) = registry.apply_entry(
            1,
            write(demo_ref(0), Address::Common, SettingValue::Unsigned(value)),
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
        write(demo_ref(1), Address::Common, SettingValue::Float(0.25)),
        &mut out,
    ) else {
        panic!("the write is done");
    };
    numbers.push(ratio.version);
    let Some(mut version) = registry.close_pass(&mut out) else {
        panic!("the pass gives a version");
    };
    // Every write of the pass announces the number of its one version.
    assert!(
        numbers
            .iter()
            .all(|number| *number == Some(version.number()))
    );
    let Some((len, copy)) = applied(&mut version, PublishTarget::Track(track(0))) else {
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
            write(demo_ref(0), Address::Common, SettingValue::Unsigned(11)),
            write(demo_ref(0), Address::Common, SettingValue::Unsigned(11)),
            write(demo_ref(1), Address::Common, SettingValue::Float(2.0)),
            write(
                demo_ref(2),
                Address::Track(t3dd_settings::TrackName::Id(track(0))),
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
    by_batch.track_born(track(0), None, None);
    by_pass.track_born(track(0), None, None);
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
        assert_eq!(
            applied(&mut from_batch, target),
            applied(&mut from_pass, target)
        );
    }
    assert_eq!(batch_out.changed_sets, pass_out.changed_sets);
}

#[test]
fn pass_allocates_nothing_in_steady_state() {
    let mut registry = registry(FactSet::new());
    registry.track_born(track(0), None, None);
    registry.track_born(track(1), None, None);
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    let commands = command_registry(&settings);
    let compiler = registry.profile_compiler();
    let mut service = SettingsService::new(registry, compiler, CallSource::interface(9));
    let mut entries: Vec<SettingsEntry> = Vec::new();
    let round = |service: &mut SettingsService, value: u64, entries: &mut Vec<SettingsEntry>| {
        entries.push(write(
            demo_ref(0),
            Address::Common,
            SettingValue::Unsigned(value),
        ));
        entries.push(write(
            demo_ref(1),
            Address::Common,
            SettingValue::Float(0.125),
        ));
        let mut version = None;
        let counted = allocation_counter::measure(|| {
            service.begin_lot(Nanos(value), &commands);
            service.apply_waiting();
            for entry in entries.drain(..) {
                let _ = service.apply(1, entry);
            }
            version = service.close_pass(&commands);
        });
        if let Some(mut version) = version {
            for raw in 0..2 {
                if let Some(delta) = version.take_delta(PublishTarget::Track(track(raw))) {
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
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn track_born_in_pass_gets_later_changes_only() {
    let mut registry = registry(FactSet::new());
    registry.track_born(track(0), None, None);
    let mut out = VersionOut::new();
    registry.open_pass(Nanos(1), false, &mut out);
    let _ = registry.apply_entry(
        1,
        write(demo_ref(0), Address::Common, SettingValue::Unsigned(30)),
        &mut out,
    );
    // Born in the pass: its copies hold the value of the moment.
    let copies = registry.track_born(track(1), None, None);
    let Some(copy) = copies.get(demo()) else {
        panic!("the world has the demo set");
    };
    assert_eq!(copy.read(FieldIndex(0)), SettingValue::Unsigned(30));
    let _ = registry.apply_entry(
        2,
        write(demo_ref(1), Address::Common, SettingValue::Float(0.75)),
        &mut out,
    );
    let _ = registry.apply_entry(
        3,
        write(demo_ref(0), Address::Common, SettingValue::Unsigned(31)),
        &mut out,
    );
    let Some(mut version) = registry.close_pass(&mut out) else {
        panic!("a version");
    };
    // The world born before the pass takes every change; the one born in it only those
    // made after its birth: the ratio, and the count changed again.
    let Some((old_len, old)) = applied(&mut version, PublishTarget::Track(track(0))) else {
        panic!("the first world has a buffer");
    };
    assert!(old_len >= 2);
    assert_eq!((old.count, old.ratio), (31, 0.75));
    let Some((new_len, new)) = applied(&mut version, PublishTarget::Track(track(1))) else {
        panic!("the world born in the pass has a buffer");
    };
    assert_eq!(new_len, 2);
    assert_eq!((new.count, new.ratio), (31, 0.75));
    // A pass where only the new world's first value changed would carry nothing to it.
    registry.open_pass(Nanos(2), false, &mut out);
    let _ = registry.apply_entry(
        4,
        write(demo_ref(0), Address::Common, SettingValue::Unsigned(32)),
        &mut out,
    );
    registry.track_born(track(2), None, None);
    let Some(version) = registry.close_pass(&mut out) else {
        panic!("a version");
    };
    assert!(
        version
            .deltas()
            .iter()
            .all(|delta| delta.target() != PublishTarget::Track(track(2)))
    );
}

#[test]
fn try_write_matches_write() {
    let mut registry = registry(FactSet::new());
    registry.track_born(track(0), None, None);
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
    ];
    let mut out = VersionOut::new();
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
        match (tried, written) {
            (Ok(tried), Ok(written)) => {
                assert!(tried.dry_run && tried.version.is_none());
                assert_eq!(tried.status, written.status);
                assert_eq!(tried.value, written.value);
                assert_eq!(tried.position, written.position);
                assert_eq!(tried.masked_by, written.masked_by);
                assert_eq!(tried.pending, written.pending);
                assert_eq!(tried.clamped, written.clamped);
            }
            (Err(tried), Err(written)) => assert_eq!(tried, written),
            (tried, written) => panic!("{tried:?} against {written:?}"),
        }
    }
    let _ = registry.close_pass(&mut out);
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

/// Sets `setting.user.follow_platform` in the session, for every profile.
fn follow(registry: &mut SettingsRegistry, on: bool, address: &str) {
    let mut out = VersionOut::new();
    let name = format!("setting.user.follow_platform{address}");
    let ReplyOutcome::Written(written) = registry.apply_entry(
        0,
        SettingsEntry::Write(write_named(&name, SettingValue::Bool(on), Source::Session)),
        &mut out,
    ) else {
        panic!("a write");
    };
    assert!(written.is_ok(), "{written:?}");
    let _ = registry.close_pass(&mut out);
}

/// The facts of a platform that asks for texts at `scale`.
fn platform(scale: f64) -> SettingsEntry {
    SettingsEntry::Facts(FactSet::new().with("platform.a11y.text_scale", FactValue::Float(scale)))
}

/// Applies `entry` alone in a pass.
fn alone(registry: &mut SettingsRegistry, entry: SettingsEntry) -> VersionOut {
    let mut out = VersionOut::new();
    registry.open_pass(Nanos(1), true, &mut out);
    let _ = registry.apply_entry(0, entry, &mut out);
    let _ = registry.close_pass(&mut out);
    out
}

#[test]
fn user_profile_follows_platform_when_asked() {
    let mut registry =
        registry(FactSet::new().with("platform.a11y.text_scale", FactValue::Float(1.5)));
    let scale = key(&registry, "demo.text_scale");
    follow(&mut registry, true, "");
    let Ok((_, written)) = registry.user_create(profile("player")) else {
        panic!("the profile is created");
    };
    // Following the platform, the profile poses nothing.
    assert!(written.is_empty());
    let person = Address::User(profile("player"));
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
    follow(&mut registry, false, "");
    let Ok((_, written)) = registry.user_create(profile("guest")) else {
        panic!("the profile is created");
    };
    assert_eq!(written, [(scale, SettingValue::Float(2.0))]);
    alone(&mut registry, platform(3.0));
    assert_eq!(
        registry.effective(scale, Address::User(profile("guest"))),
        Some(&SettingValue::Float(2.0))
    );
}

#[test]
fn follow_platform_off_poses_current_values() {
    let mut registry =
        registry(FactSet::new().with("platform.a11y.text_scale", FactValue::Float(1.25)));
    let scale = key(&registry, "demo.text_scale");
    follow(&mut registry, true, "");
    assert!(registry.user_create(profile("player")).is_ok());
    let person = Address::User(profile("player"));
    assert_eq!(
        registry.position(scale, person).map(|at| at.source()),
        Some(Source::Declared)
    );
    // Off for this profile: its value of the moment is posed in it, nothing changes.
    let mut out = VersionOut::new();
    registry.open_pass(Nanos(1), true, &mut out);
    let _ = registry.apply_entry(
        0,
        SettingsEntry::Write(write_named(
            "setting.user.follow_platform@user:player",
            SettingValue::Bool(false),
            Source::Session,
        )),
        &mut out,
    );
    let _ = registry.close_pass(&mut out);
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
    follow(&mut registry, true, "@user:player");
    alone(&mut registry, platform(2.5));
    assert_eq!(
        registry.effective(scale, person),
        Some(&SettingValue::Float(1.25))
    );
}

/// The facts of the host of the tests.
fn host() -> HostFacts {
    HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0x5e),
        steps_per_second: 120,
        project_fingerprint: 0x5e7,
    }
}

/// The set of the domain `setting` the tests register: its topics, no command yet.
static TOPIC_SET: CommandSet = CommandSet {
    module: None,
    commands: &[],
    topics: TOPICS,
};

/// A registry of commands with the topics of the domain.
fn command_registry(settings: &CommandSettingsValues) -> Registry {
    let mut builder = RegistryBuilder::new(&[], settings, host());
    if let Err(error) = builder.add_set(&TOPIC_SET) {
        panic!("the topics of the domain are taken: {error}");
    }
    match builder.freeze() {
        Ok(registry) => registry,
        Err(error) => panic!("the registry of commands freezes: {error}"),
    }
}

#[test]
fn service_emits_changes_and_keeps_player_files_to_write() {
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    let commands = command_registry(&settings);
    let Some(topic) = commands.topic(SETTING_CHANGED.name) else {
        panic!("setting.changed is registered");
    };
    let listener = CallSource::interface(3);
    if commands.subscribe(listener.id(), &[topic]).is_none() {
        panic!("a subscription");
    }
    let mut registry = registry(FactSet::new());
    let scale = key(&registry, "demo.text_scale");
    registry.user_born(profile("player"), None);
    let compiler = registry.profile_compiler();
    let mut service = SettingsService::new(registry, compiler, CallSource::interface(4));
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
            && event.new == Some(SettingValue::Float(2.0))),
        "{events:?}"
    );
    // The file of the profile is due after `setting.user_save_delay_ms` (500 ms).
    let [save] = *service.user_saves() else {
        panic!("one file to write: {:?}", service.user_saves());
    };
    assert_eq!(save.profile, Some(profile("player")));
    assert_eq!(save.due, Nanos(1_000 + 500 * 1_000_000));
    assert_eq!(service.next_due(), Some(save.due));
    // No command `setting.user.save` in this registry: the call is refused and tried again
    // later.
    service.start_due_saves(&commands, save.due);
    let [again] = *service.user_saves() else {
        panic!("still one file to write");
    };
    assert!(!again.writing && again.due > save.due);
    // A write made from the values of the moment ends the wait.
    let generation = service.user_generation(Some(profile("player")));
    service.user_saved(Some(profile("player")), generation, true);
    assert!(service.user_saves().is_empty());
}

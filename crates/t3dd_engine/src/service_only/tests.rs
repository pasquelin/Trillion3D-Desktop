//! The loop of a host without a track, on a host of a test: what a refusal of the scheduler
//! keeps, and when a topology read again reaches it.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
use t3dd_base::{NanoDuration, Nanos, TickIndex, TrackId};
use t3dd_collections::ContentHash;
use t3dd_command::test_support::{
    Heard, envelope_json, interface_person, interface_person_numbered,
};
use t3dd_command::{
    CallRequest, CallSource, CallTicket, EVENT_PAYLOAD_WORDS, InvocationId, OutboundWaker,
    Registry, Status, TopicId,
};
use t3dd_settings::test_support::{common_value, file_origin, file_with_values};
use t3dd_settings::{
    EntryValue, FactSet, FactValue, FileLayer, FileOrigin, RegistrySettings, SettingValue,
    SettingsEntry, Source, SourceSnapshot, prepare_source,
};
use t3dd_tasks::ServiceClass;
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

use super::test_host::{TestHost, host, host_of, host_on_project};
use super::{ServiceOnlyLoop, StepWait};
use crate::boot::RunningHost;
use crate::boot::facts::topology_facts;
use crate::settings::task_sets;
use crate::tasks::upkeep::TopologyWait;

/// The level the tests give the machine: one of eight cores.
const ONE_LEVEL: &str = r#"--fact=cpu.levels=[{"name":"p","available":8,"max":8,"l1d_bytes":65536,"l2_bytes":4194304,"cores_per_l2":4}]"#;

/// The levels the tests give the machine: two of eight cores.
const TWO_LEVELS: &str = r#"--fact=cpu.levels=[{"name":"p","available":8,"max":8,"l1d_bytes":65536,"l2_bytes":4194304,"cores_per_l2":4},{"name":"e","available":8,"max":8,"l1d_bytes":65536,"l2_bytes":4194304,"cores_per_l2":4}]"#;

/// The system the tests give the machine where the class of service must follow its levels: under
/// Windows it is the same whatever the levels.
const LEVELS_GIVE_THE_CLASS: &str = "--fact=os=linux";

/// A machine read again of one level of eight cores.
const ONE_LEVEL_READ: [(&str, u16); 1] = [("p", 8)];
/// A machine read again of two levels of eight cores.
const TWO_LEVELS_READ: [(&str, u16); 2] = [("p", 8), ("e", 8)];

/// The frame workers the tests write, fewer than the rule gives on the machine of the tests.
const FRAME_WORKERS: u64 = 4;

/// The places of participant the tests write: the frame workers written and the service
/// workers of the rule on the machine of the tests, not those of a machine of many slower
/// cores.
const PARTICIPANTS: u64 = 12;

/// The service workers that fit with the frame workers written in the places of participant
/// written, fewer than the rule gives on the machine of the tests.
const SERVICE_WORKERS: u64 = 6;

/// The levels of a machine whose service workers, on its many slower cores, do not fit with
/// the frame workers written in the places of participant written: the scheduler
/// refuses a configuration on it.
const MANY_SLOW_CORES: [(&str, u16); 2] = [("p", 4), ("e", 32)];

/// A machine of the levels `levels` (a name, its cores), of the lines and pages of `like`.
fn machine_of(levels: &[(&str, u16)], like: &CpuTopology) -> CpuTopology {
    let description = TopologyDescription::of_levels(
        levels
            .iter()
            .map(|&(label, cores)| LevelDescription::cores(label, cores))
            .collect(),
        like.line_bytes(),
        like.page_bytes(),
    );
    CpuTopology::from_description(&description)
        .unwrap_or_else(|refused| panic!("the machine of the test: {refused}"))
}

/// Pushes the write of `name` at `value`, by the session, for the next pass.
fn write(host: &mut RunningHost, name: &str, value: EntryValue) {
    let pushed = host
        .settings_service()
        .push(t3dd_settings::test_support::named_write(
            Source::Session,
            name,
            value,
        ));
    assert!(pushed.is_ok(), "{name} is pushed");
}

/// Pushes the write of `name` at the whole number `value`.
fn write_whole(host: &mut RunningHost, name: &str, value: u64) {
    write(host, name, EntryValue::Value(SettingValue::Unsigned(value)));
}

/// The frame workers the scheduler runs.
fn frame_workers(host: &mut RunningHost) -> u64 {
    u64::from(host.service_loop().scheduler.worker_counts().frame)
}

/// A host whose scheduler took `FRAME_WORKERS` frame workers within `PARTICIPANTS` places.
fn host_with_written_workers() -> TestHost {
    let mut test = host(&[TWO_LEVELS]);
    let host = &mut test.host;
    write_whole(
        host,
        t3dd_tasks::TaskSettings::FRAME_WORKERS_NAME,
        FRAME_WORKERS,
    );
    write_whole(
        host,
        t3dd_tasks::TaskSettings::MAX_PARTICIPANTS_NAME,
        PARTICIPANTS,
    );
    host.service_loop().lot();
    assert_eq!(frame_workers(host), FRAME_WORKERS);
    test
}

/// A pass where the reading of the pressure is turned on and the scheduler refuses its
/// configuration: the values of the memory are in force all the same, and the reading of the
/// pressure is armed again.
#[test]
fn a_refusal_of_the_scheduler_keeps_the_reading_of_the_pressure() {
    let mut test = host_with_written_workers();
    let host = &mut test.host;
    assert_eq!(host.service_loop().next_pressure_reading(), None);
    // The scheduler is told of a machine of many slower cores: its service workers no longer
    // fit.
    let many = machine_of(&MANY_SLOW_CORES, &host.service_loop().upkeep.topology);
    host.service_loop().upkeep.topology = many;
    write_whole(
        host,
        t3dd_tasks::TaskSettings::FRAME_WORKERS_NAME,
        FRAME_WORKERS - 1,
    );
    write_whole(
        host,
        crate::settings::memory::MemoryPressureSettings::POLL_INTERVAL_MS_NAME,
        u64::from(t3dd_alloc::settings::DEFAULT_PRESSURE_POLL_INTERVAL_MS),
    );
    let report = host.service_loop().lot();
    assert!(report.changed);
    assert_eq!(frame_workers(host), FRAME_WORKERS, "the scheduler refused");
    assert!(host.service_loop().next_pressure_reading().is_some());
}

/// What the command `name`, without arguments, answers in its field of JSON pointer `field`.
fn shown(host: &RunningHost, name: &str, field: &str) -> serde_json::Value {
    let answer = t3dd_command::test_support::answer_json(
        host.commands(),
        &mut interface_person(),
        CallRequest::json(name, "{}"),
    )
    .unwrap_or_else(|| panic!("{name} answers at once"));
    assert_eq!(answer["status"], "done", "{answer}");
    let shown = answer["result"].pointer(field);
    shown
        .cloned()
        .unwrap_or_else(|| panic!("no {field}: {answer}"))
}

/// The file of the platform `test`.
const PLATFORM_FILE: &str = "settings/platforms/test.toml";

/// The files of a project that lists the platform `test`, whose own file gives nothing.
const PROJECT_OF_A_PLATFORM: [(&str, &str); 2] = [
    (
        t3dd_settings::PROJECT_FILE,
        "format = \"t3dd.settings.v1\"\n[platforms]\norder = [\"test\"]\n",
    ),
    (PLATFORM_FILE, "format = \"t3dd.settings.v1\"\n"),
];

/// Swaps in the file of the platform `test`, which the project lists, giving `values`, in place
/// of `held`: what the file holds now.
fn swap_platform_file(
    host: &mut RunningHost,
    held: &SourceSnapshot,
    values: &[(&str, SettingValue)],
) -> SourceSnapshot {
    let index = host.settings().decl_index();
    let platform = t3dd_base::test_support::name_key("test");
    let origin = FileOrigin {
        content: ContentHash::of(&values.len().to_le_bytes()),
        ..file_origin(FileLayer::Platform(platform), PLATFORM_FILE)
    };
    let prepared = prepare_source(held, file_with_values(index, origin, values));
    let now = prepared.snapshot.clone();
    let pushed = host
        .settings_service()
        .push(SettingsEntry::SwapSource(Box::new(prepared)));
    assert!(pushed.is_ok(), "the file is pushed");
    now
}

/// The value a setting runs at, written as it is in a file, then taken out of it: the value
/// never moves, and the command that shows where it comes from says each origin at once, whether
/// the default is fixed or given by a rule.
#[test]
fn a_value_written_at_its_default_shows_its_origin() {
    let mut test = host_on_project(
        &PROJECT_OF_A_PLATFORM,
        &[TWO_LEVELS, "--fact=cpu.level_ratio=2.0"],
    );
    let host = &mut test.host;
    let mut held = SourceSnapshot::default();
    for (name, (command, field), written) in [
        (
            t3dd_tasks::TaskPreparationSettings::IN_PLAY_MODE_NAME,
            ("task.preparation.status", "/in_play_mode_source"),
            "setting",
        ),
        (
            t3dd_tasks::TaskThrottleSettings::LEVEL_RATIO_NAME,
            ("task.topology.get", "/probe/level_ratio_source"),
            "project",
        ),
    ] {
        let by_default = shown(host, command, field);
        assert_ne!(by_default, written, "{name}");
        let runs =
            common_value(host.settings(), name).unwrap_or_else(|| panic!("{name} is declared"));
        held = swap_platform_file(host, &held, &[(name, runs.clone())]);
        host.service_loop().lot();
        assert_eq!(common_value(host.settings(), name), Some(runs), "{name}");
        assert_eq!(shown(host, command, field), written, "{name}, written");
        held = swap_platform_file(host, &held, &[]);
        host.service_loop().lot();
        assert_eq!(shown(host, command, field), by_default, "{name}, taken out");
    }
}

/// Marks the machine of `host` as read again with many slower cores, whose service workers do not
/// fit, to be given to the scheduler at the next pass that changes a set; returns that machine.
fn read_again_with_many_slow_cores(host: &mut RunningHost) -> CpuTopology {
    let many = machine_of(&MANY_SLOW_CORES, &host.service_loop().upkeep.topology);
    let service_loop = host.service_loop();
    service_loop.upkeep.topology_read = Some(many.clone());
    service_loop.upkeep.topology_waits = TopologyWait::Pass;
    many
}

/// A topology read again that the scheduler refuses is kept, and given again at the next pass
/// that changes a set.
#[test]
fn a_topology_read_again_survives_a_refusal_of_the_scheduler() {
    let mut test = host_with_written_workers();
    let host = &mut test.host;
    let many = read_again_with_many_slow_cores(host);
    let service_loop = host.service_loop();
    service_loop.lot();
    assert_eq!(service_loop.upkeep.topology_waits, TopologyWait::Refused);
    assert!(service_loop.upkeep.topology_read.is_some());
    // A lot where nothing changes leaves it waiting.
    service_loop.lot();
    assert_eq!(service_loop.upkeep.topology_waits, TopologyWait::Refused);
    // Service workers that fit: the next pass gives the topology.
    write_whole(
        host,
        t3dd_tasks::TaskSettings::SERVICE_WORKERS_NAME,
        SERVICE_WORKERS,
    );
    let service_loop = host.service_loop();
    service_loop.lot();
    assert_eq!(service_loop.upkeep.topology_waits, TopologyWait::None);
    assert!(service_loop.upkeep.topology_read.is_none());
    assert!(service_loop.upkeep.topology.same_machine(&many));
}

/// Drains the journal until no ring holds a record: a record written in the tick of a drain
/// waits for the next one.
fn drain_journal() {
    let drained = until_within(TEST_WAIT_LIMIT, std::time::Duration::ZERO, &mut || {
        !t3dd_journal::drain().busy && !t3dd_journal::any_ring_pending()
    });
    assert!(drained, "the journal does not drain");
}

/// The refusals of the scheduler the journal said after the number `after`, once drained.
fn refusals_said_after(after: u64) -> usize {
    drain_journal();
    t3dd_journal::test_support::messages_after(after, Some(crate::CHANNEL))
        .0
        .iter()
        .filter(|message| message.starts_with("the scheduler kept its"))
        .count()
}

/// The rereadings taken say a quota known no more once, with its cause, not at the next one that
/// does not know it either.
#[test]
fn a_rereading_says_the_quota_known_no_more_once() {
    const CAUSE: &str = "the test of the rereading proves no group";
    let mut test = host(&[TWO_LEVELS]);
    let upkeep = &mut test.host.service_loop().upkeep;
    let mut described = TopologyDescription::of_levels(
        vec![LevelDescription::cores("one", 4)],
        upkeep.topology.line_bytes(),
        upkeep.topology.page_bytes(),
    );
    described.absent.push(t3dd_topology::AbsentFact {
        fact: t3dd_topology::TopologyFact::Quota,
        reason: CAUSE,
    });
    let read = CpuTopology::from_description(&described)
        .unwrap_or_else(|refused| panic!("the machine of the test: {refused}"));
    let before = t3dd_journal::newest_sequence();
    for _ in 0..2 {
        let ended = Ok((read.clone(), t3dd_topology::read_energy_state()));
        upkeep.reread = Some(std::sync::Arc::new(std::sync::OnceLock::from(ended)));
        upkeep.take_reread(&mut None);
        drain_journal();
        let (said, _) =
            t3dd_journal::test_support::count_after(before, Some(crate::CHANNEL), CAUSE);
        assert_eq!(said, 1);
    }
}

/// A topology read again that a changed set of the scheduler gives, refused: the lot builds one
/// configuration, the scheduler refuses it once, the journal says it once; the topology waits
/// for the next pass.
#[test]
fn a_topology_read_again_refused_is_not_given_again_in_the_same_lot() {
    let mut test = host_with_written_workers();
    let host = &mut test.host;
    read_again_with_many_slow_cores(host);
    drain_journal();
    let before = t3dd_journal::newest_sequence();
    write_whole(
        host,
        t3dd_tasks::TaskSettings::FRAME_WORKERS_NAME,
        FRAME_WORKERS - 1,
    );
    let service_loop = host.service_loop();
    assert!(service_loop.lot().changed);
    assert_eq!(service_loop.upkeep.topology_waits, TopologyWait::Refused);
    assert!(service_loop.upkeep.topology_read.is_some());
    assert_eq!(refusals_said_after(before), 1, "one refusal, said once");
}

/// The due of a drain of the journal tried again, past: it ends the sleep of the loop, which
/// decides to sleep again, and it is no work of a lot, so that the loop runs none for it and
/// counts no sleep.
#[test]
fn the_retry_due_never_plays_a_lot() {
    let mut test = host(&[]);
    let service_loop = test.host.service_loop();
    // Served until no work waits: nothing is due, no wake waits.
    let served = until_within(TEST_WAIT_LIMIT, std::time::Duration::ZERO, &mut || {
        let works = service_loop.has_work();
        if works {
            service_loop.lot();
        }
        !works
    });
    assert!(served, "the loop comes to rest");
    assert_eq!(service_loop.next_due(), None, "nothing is due");
    // Past from here on: the clock of the loop never goes back.
    let due = service_loop.now();
    service_loop.drain_retry_due = Some(due);
    // The proof: the loop runs a lot only when `has_work` holds.
    assert!(
        !service_loop.has_work(),
        "the due of a drain tried again runs no lot"
    );
    assert_eq!(service_loop.next_due(), None, "it is no due of a lot");
    assert_eq!(service_loop.sleep_due(), Some(due), "it ends the sleep");
}

/// The topology the loop runs on read again as `read`: its facts pushed at the next lot, the
/// scheduler taking it once they are resolved.
fn read_again(service_loop: &mut ServiceOnlyLoop, read: CpuTopology) {
    let facts = service_loop.pending_facts.get_or_insert_with(FactSet::new);
    topology_facts(facts, &read);
    service_loop.upkeep.topology_read = Some(read);
    service_loop.upkeep.topology_waits = TopologyWait::Facts;
}

/// The class of the workers of service the registry resolved.
fn service_class(service_loop: &ServiceOnlyLoop) -> ServiceClass {
    task_sets(service_loop.lent.service.registry())
        .task
        .service_class
}

/// A topology read again whose facts give means back (one level, then two): while they settle,
/// it waits with them, without running the loop, and no configuration gives it to the scheduler
/// with the class of before.
#[test]
fn a_topology_read_again_waits_with_the_facts_that_settle() {
    // The facts that give means back wait as long as a setting lets them: no lot of the test
    // lasts it.
    let settle = format!(
        "--set=setting.fact_settle_ms={}",
        RegistrySettings::FACT_SETTLE_MS_RANGE.end()
    );
    let mut test = host(&[ONE_LEVEL, &settle]);
    let host = &mut test.host;
    let service_loop = host.service_loop();
    let one = service_loop.upkeep.topology.clone();
    let before = service_class(service_loop);
    read_again(service_loop, machine_of(&TWO_LEVELS_READ, &one));
    service_loop.lot();
    assert_eq!(service_loop.upkeep.topology_waits, TopologyWait::Pass);
    service_loop.lot();
    assert_eq!(service_loop.upkeep.topology_waits, TopologyWait::Settling);
    assert!(service_loop.upkeep.topology.same_machine(&one));
    assert_eq!(service_class(service_loop), before);
    assert!(
        !service_loop.has_work(),
        "the facts that settle do not run the loop"
    );
    // A set of the scheduler changed meanwhile: its configuration keeps the topology of before.
    write_whole(
        host,
        t3dd_tasks::TaskSettings::FRAME_WORKERS_NAME,
        FRAME_WORKERS,
    );
    let service_loop = host.service_loop();
    assert!(service_loop.lot().changed, "the write changes the set");
    assert_eq!(service_loop.upkeep.topology_waits, TopologyWait::Settling);
    assert!(service_loop.upkeep.topology.same_machine(&one));
    assert_eq!(
        frame_workers(host),
        FRAME_WORKERS,
        "the scheduler took the configuration"
    );
}

/// A topology read again whose facts take means away (two levels, then one): its facts apply
/// at once, and the scheduler takes it in the same pass, with the class they give.
#[test]
fn a_topology_read_again_that_takes_means_away_goes_with_its_facts() {
    let mut test = host(&[TWO_LEVELS, LEVELS_GIVE_THE_CLASS]);
    let host = &mut test.host;
    let service_loop = host.service_loop();
    let before = service_class(service_loop);
    let one = machine_of(&ONE_LEVEL_READ, &service_loop.upkeep.topology);
    read_again(service_loop, one.clone());
    service_loop.lot();
    service_loop.lot();
    assert_eq!(service_loop.upkeep.topology_waits, TopologyWait::None);
    assert!(service_loop.upkeep.topology.same_machine(&one));
    assert_ne!(service_class(service_loop), before);
    assert_eq!(service_class(service_loop), ServiceClass::Standard);
}

/// A read of the boundary a lot left at the end of its budget is played at the next lot, with no
/// read new to it (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`: a read put off never waits without end), and the
/// loop has work until then. The reads are those of the world of the track, played at node 2;
/// a dry run is no longer one of them, judged at node 1 under the budget of the boundary as a call.
#[test]
fn a_read_left_by_a_lot_is_played_at_the_next_without_a_new_read() {
    use std::sync::Arc;

    use t3dd_command::CallRequest;
    use t3dd_command::test_support::{KeptAnswers, interface_person};

    let mut test_host = host(&[]);
    let commands = Arc::clone(test_host.host.commands());
    let mut source = interface_person();
    // A read of the world of the track, played at node 2 after the writes of the boundary.
    let request = || CallRequest::json("play.player.list", "{}");
    // Two reads of the boundary: the first is begun whatever the budget, the second waits.
    let first = t3dd_command::test_support::queued(commands.call(&mut source, request()));
    let left = t3dd_command::test_support::queued(commands.call(&mut source, request()));
    let mut answers = KeptAnswers::default();
    let mut answered =
        |wanted: t3dd_command::InvocationId| answers.take_final(&commands, wanted).is_some();
    let service_loop = test_host.host.service_loop();
    let budget = service_loop.lot_budget;
    // A lot whose budget is spent at once: both reads are ranged, the first played whatever
    // the budget, the second left in the table.
    service_loop.lot_budget = NanoDuration(0);
    let _report = service_loop.lot();
    assert!(
        service_loop.reads_left,
        "both reads were played in a lot of no budget"
    );
    assert!(
        answered(first),
        "the first read starved in a lot of no budget"
    );
    assert!(
        !answered(left),
        "the read left was played in the lot of no budget"
    );
    assert!(service_loop.has_work(), "a read left lets the loop sleep");
    // The next lot, with no read new to it, plays it.
    service_loop.lot_budget = budget;
    let _report = service_loop.lot();
    assert!(answered(left), "the read left was never played");
    assert!(!service_loop.reads_left);
}

/// The lots the stop runs while the files of the player are written do not take a stop asked
/// meanwhile (a panic under `task.panic.on_system = stop`, a second `engine.stop`): they end on
/// their own conditions, the writes ended or the due of the stop past, and the request stays for
/// whoever reads it.
#[test]
fn the_lots_of_the_stop_leave_a_stop_asked() {
    use crate::stop::LotsAtTheStop as _;
    let mut test = host(&[]);
    let lots = test.host.service_loop();
    let commands = std::sync::Arc::clone(&lots.commands);
    let Some(ask) = t3dd_command::published::<crate::engine_commands::StopAsk>(&commands) else {
        panic!("the request of the stop is published");
    };
    let _first = ask.ask(crate::ExitCause::StoppedOnPanic);
    let deadline = lots.now();
    lots.write_saves(deadline);
    assert!(
        lots.stopped_by.is_none(),
        "the lots of the stop took the stop asked"
    );
    assert_eq!(
        ask.take(),
        Some(crate::ExitCause::StoppedOnPanic),
        "the stop asked is still there"
    );
}

/// How long the read of events of a test waits: far past the lot that numbers its event, so that
/// only a read never served waits it whole.
const EVENT_WAIT_MS: u32 = 10_000;

/// The endpoint of a test: it counts the wakes that come once a topic holds an event numbered
/// past `beyond`.
struct WokenOnceNumbered {
    commands: Weak<Registry>,
    topic: TopicId,
    beyond: Arc<AtomicU64>,
    woken: Arc<AtomicU32>,
}

impl OutboundWaker for WokenOnceNumbered {
    fn wake(&self) {
        let beyond = self.beyond.load(Ordering::SeqCst);
        if self
            .commands
            .upgrade()
            .is_some_and(|commands| commands.read_newest(&[self.topic], 1).last > beyond)
        {
            self.woken.fetch_add(1, Ordering::SeqCst);
        }
    }
}

/// What a test watches of a topic: its identity, the count of the wakes of the endpoint of the
/// test that come once the topic holds an event numbered past `beyond`, and that level.
struct Watch {
    topic: TopicId,
    woken: Arc<AtomicU32>,
    beyond: Arc<AtomicU64>,
}

impl Watch {
    /// From now on, only an event numbered past the newest of the topic counts a wake.
    fn count_past_now(&self, commands: &Registry) -> u64 {
        let level = commands.read_newest(&[self.topic], 1).last;
        self.beyond.store(level, Ordering::SeqCst);
        self.woken.store(0, Ordering::SeqCst);
        level
    }
}

/// The topic `topic` of the registry of `test`, read by a subscription so that its events are
/// kept, and the endpoint of the test set, which counts its wakes for `topic`.
fn watched(test: &TestHost, topic: &str) -> Watch {
    let commands = Arc::clone(test.host.commands());
    let Some(id) = commands.topic(topic) else {
        panic!("{topic} is declared");
    };
    if let Err(said) = Heard::sorted_by_the_host(&commands, &[topic]) {
        panic!("{said}");
    }
    let watch = Watch {
        topic: id,
        woken: Arc::new(AtomicU32::new(0)),
        beyond: Arc::new(AtomicU64::new(0)),
    };
    assert!(
        commands.set_waker(Box::new(WokenOnceNumbered {
            commands: Arc::downgrade(&commands),
            topic: id,
            beyond: Arc::clone(&watch.beyond),
            woken: Arc::clone(&watch.woken),
        })),
        "the endpoint of the test is the one woken"
    );
    watch
}

/// A read of `topic` that waits on the registry of `test`, for the events numbered after
/// `after`.
fn a_read_waits(test: &TestHost, topic: &str, after: u64) -> CallSource {
    let mut reader = interface_person();
    let read = format!(r#"{{"topics":["{topic}"],"after":{after},"wait_ms":{EVENT_WAIT_MS}}}"#);
    let waiting = test
        .host
        .commands()
        .call(
            &mut reader,
            CallRequest::json(t3dd_command::EVENT_READ, &read),
        )
        .ready();
    assert!(
        waiting.is_some_and(|envelope| envelope.status == Status::Pending),
        "the read waits"
    );
    reader
}

/// The read `reader` waits for, served once the endpoint was woken for its event (`woken`): one
/// answer, done, of one event.
fn served_at_its_wake(test: &TestHost, reader: &mut CallSource, woken: &AtomicU32) {
    assert!(
        woken.load(Ordering::SeqCst) > 0,
        "the endpoint was never woken for the event numbered"
    );
    let commands = test.host.commands();
    let answered = commands.service_waits(reader);
    assert_eq!(answered.len(), 1, "the read is served at its wake");
    let answer = envelope_json(commands, &answered[0]);
    assert_eq!(answer["status"], "done", "{answer}");
    assert_eq!(
        answer["result"]["events"].as_array().map(Vec::len),
        Some(1),
        "{answer}"
    );
}

/// A read of `setting.changed` that waits, then a `setting.set` made after it: the lot of the
/// write numbers its event and wakes the endpoint, which serves the read with that event, not at
/// its deadline (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). The endpoint counts only the wakes
/// that come once the event is numbered: the answer of the write wakes it earlier, at node S2,
/// before the event exists. Fault posed: the wake forgotten after the sorting → the endpoint is
/// never woken for the event, and the read would wait for its deadline.
#[test]
fn a_waiting_event_read_is_served_before_its_deadline() {
    let mut test = host(&[]);
    let watch = watched(&test, "setting.changed");
    let mut reader = a_read_waits(&test, "setting.changed", 0);
    let commands = Arc::clone(test.host.commands());
    let mut writer = interface_person_numbered(2);
    let written = commands.call(
        &mut writer,
        CallRequest::json(
            t3dd_settings::commands::commands::SetCommand::NAME,
            r#"{"name":"name.max_bytes","value":"200"}"#,
        ),
    );
    assert!(
        matches!(written, CallTicket::Queued(_)),
        "the write goes to a lot"
    );
    test.host.service_loop().lot();
    served_at_its_wake(&test, &mut reader, &watch.woken);
}

/// The events of the burst of a test, emitted one look apart: each emitted after the loop
/// sorted the one before, most of them.
const BURST: usize = 32;

/// Waits, `TEST_WAIT_LIMIT` at most, for the loop of `state` asleep.
fn once_asleep(state: &crate::host::HostState) {
    let _asleep = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
        state.asleep.load(Ordering::Acquire)
    });
}

/// Emits `count` events of `topic` on `commands` from a thread of its own, once the loop of
/// `state` is asleep, one `TEST_PAUSE` apart: an emitter out of any lot. Then it waits, `TEST_WAIT_LIMIT`
/// at most, for its `count` events numbered past `after`; past it, it wakes the loop by `waker`
/// with a mark, so that the test ends, and says the loop was never woken for them (`missed`).
fn emitted_while_asleep(
    commands: &Arc<Registry>,
    (topic, after, count): (TopicId, u64, usize),
    (state, waker): (&Arc<crate::host::HostState>, &Arc<super::LoopWaker>),
) -> (std::thread::JoinHandle<()>, Arc<AtomicBool>) {
    let missed = Arc::new(AtomicBool::new(false));
    let told = Arc::clone(&missed);
    let (commands, state, waker) = (Arc::clone(commands), Arc::clone(state), Arc::clone(waker));
    let emitter = std::thread::spawn(move || {
        once_asleep(&state);
        for _ in 0..count {
            let _emitted = commands.emit(
                topic,
                TrackId::MAIN,
                TickIndex(0),
                InvocationId::NONE,
                [1; EVENT_PAYLOAD_WORDS],
            );
            std::thread::sleep(TEST_PAUSE);
        }
        let came = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            numbered_past(&commands, topic, after) >= count
        });
        if !came {
            told.store(true, Ordering::SeqCst);
            waker.wake();
        }
    });
    (emitter, missed)
}

/// The events of `topic` numbered on `commands` past `after`, `BURST` at most.
fn numbered_past(commands: &Registry, topic: TopicId, after: u64) -> usize {
    commands
        .read_events(&[topic], after, BURST.saturating_add(1))
        .events
        .len()
}

/// Served until no work waits and nothing is due: the loop at rest, no lot to come of itself (a
/// due of the start, such as facts that settle, would run one).
fn at_rest(service_loop: &mut ServiceOnlyLoop) {
    service_loop.run_until(&|lots| lots.next_due().is_none());
    let served = until_within(TEST_WAIT_LIMIT, std::time::Duration::ZERO, &mut || {
        let works = service_loop.has_work() || service_loop.commands.events_pending();
        if works {
            service_loop.lot();
        }
        !works
    });
    assert!(served, "the loop comes to rest");
}

/// The progress of the jobs of `test` watched, its registry of commands, and its loop served to
/// rest.
fn progress_watched_at_rest(test: &mut TestHost) -> (Watch, Arc<Registry>, &mut ServiceOnlyLoop) {
    let watch = watched(test, "job.progress");
    let commands = Arc::clone(test.host.commands());
    let service_loop = test.host.service_loop();
    at_rest(service_loop);
    (watch, commands, service_loop)
}

/// An event emitted out of any lot, by another thread (a job that tells its progress, the gate
/// that asks a confirmation), wakes the loop asleep, which numbers it and wakes the endpoint: a
/// read that waits on its topic is served then, not at its deadline (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
/// The loop says its thread as it runs; the endpoint counts only the wakes for an
/// event past the level the read waits after. Fault posed: the service woken only while the
/// thread of the sorter is unknown → the loop sleeps on, and the read waits for its deadline.
#[test]
fn an_event_emitted_out_of_a_lot_wakes_the_loop_for_a_waiting_read() {
    let mut test = host(&[]);
    let watch = watched(&test, "job.progress");
    let commands = Arc::clone(test.host.commands());
    // One event emitted and sorted before: the read waits past it.
    let _first = commands.emit(
        watch.topic,
        TrackId::MAIN,
        TickIndex(0),
        InvocationId::NONE,
        [1; EVENT_PAYLOAD_WORDS],
    );
    test.host.service_loop().lot();
    let service_loop = test.host.service_loop();
    at_rest(service_loop);
    let level = watch.count_past_now(&commands);
    assert!(level > 0, "the first event is numbered");
    let mut reader = a_read_waits(&test, "job.progress", level);
    let service_loop = test.host.service_loop();
    let (emitter, missed) = emitted_while_asleep(
        &commands,
        (watch.topic, level, 1),
        (&service_loop.state, &service_loop.waker),
    );
    service_loop
        .run_until(&|_| watch.woken.load(Ordering::SeqCst) > 0 || missed.load(Ordering::SeqCst));
    assert!(emitter.join().is_ok(), "the emitter ends");
    assert!(
        !missed.load(Ordering::SeqCst),
        "the loop asleep was never woken for the event"
    );
    served_at_its_wake(&test, &mut reader, &watch.woken);
}

/// An emitter that emits in a burst from another thread, the loop asleep, makes the loop sort,
/// never run a lot: each wake is a pass of the sorter alone (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`),
/// so that a job that tells its progress without end keeps no core at work on lots; the wakes it
/// gave are counted, one at least, never more than the passes they asked. Fault posed: the wake
/// of an event raises the mark of the loop → a whole lot for each.
#[test]
fn a_burst_of_events_from_another_thread_runs_no_lot() {
    let mut test = host(&[]);
    let (watch, commands, service_loop) = progress_watched_at_rest(&mut test);
    let after = watch.count_past_now(&commands);
    let lots_before = service_loop.state.lots();
    let (wakes_before, sorts_before) = (
        service_loop.state.event_wakes(),
        service_loop.state.event_sorts(),
    );
    let (emitter, missed) = emitted_while_asleep(
        &commands,
        (watch.topic, after, BURST),
        (&service_loop.state, &service_loop.waker),
    );
    service_loop.run_until(&|lots| {
        numbered_past(&lots.commands, watch.topic, after) >= BURST || missed.load(Ordering::SeqCst)
    });
    assert!(emitter.join().is_ok(), "the emitter ends");
    assert!(
        !missed.load(Ordering::SeqCst),
        "the loop asleep was never woken for the burst"
    );
    // The one lot `run_until` opens with, and none for the events.
    assert_eq!(
        service_loop.state.lots() - lots_before,
        1,
        "the burst ran lots"
    );
    let wakes = service_loop.state.event_wakes() - wakes_before;
    let sorts = service_loop.state.event_sorts() - sorts_before;
    assert!(wakes >= 1, "no wake of an emitter was counted");
    assert!(
        wakes <= sorts,
        "{wakes} wakes for {sorts} passes: a wake asked no pass"
    );
}

/// The interval between two passes of the sorter at rest a test sets, in microseconds: long
/// beside a pass, so that an emitter that never sleeps would make many passes in one interval.
const SORT_INTERVAL_US: u64 = 10_000;

/// How long the emitter that never sleeps emits: a few tens of intervals.
const RELENTLESS: std::time::Duration = std::time::Duration::from_millis(300);

/// Emits events of `topic` on `commands` from a thread of its own, without ever sleeping, once
/// the loop of `state` is asleep, until `limit` has passed. Raises `ended` then, and emits one
/// event more, so that the loop, asleep or not, sorts once after the end.
fn emitted_without_rest(
    commands: &Arc<Registry>,
    topic: TopicId,
    state: &Arc<crate::host::HostState>,
    (ended, limit): (&Arc<AtomicBool>, std::time::Duration),
) -> std::thread::JoinHandle<()> {
    let (commands, state, ended) = (Arc::clone(commands), Arc::clone(state), Arc::clone(ended));
    std::thread::spawn(move || {
        let emit = || {
            commands.emit(
                topic,
                TrackId::MAIN,
                TickIndex(0),
                InvocationId::NONE,
                [1; EVENT_PAYLOAD_WORDS],
            )
        };
        once_asleep(&state);
        let start = std::time::Instant::now();
        while start.elapsed() < limit {
            let _emitted = emit();
        }
        ended.store(true, Ordering::SeqCst);
        let _last = emit();
    })
}

/// An emitter faster than a pass of the sorter — it emits without ever sleeping, as a job that
/// tells its progress at each turn of a loop — never keeps the loop at work: its passes at rest
/// are at least `event.sort_interval_us` apart, so that they stay within
/// the time it ran over that interval, plus the first and one for the end. Fault posed: no
/// interval → a pass as soon as the one before ends: 147 passes in 300 ms, seen.
#[test]
fn an_emitter_faster_than_a_pass_keeps_its_passes_an_interval_apart() {
    let interval = format!("--set=event.sort_interval_us={SORT_INTERVAL_US}");
    let mut test = host(&[&interval]);
    let (watch, commands, service_loop) = progress_watched_at_rest(&mut test);
    let sorts_before = service_loop.state.event_sorts();
    let ended = Arc::new(AtomicBool::new(false));
    let emitter = emitted_without_rest(
        &commands,
        watch.topic,
        &service_loop.state,
        (&ended, RELENTLESS),
    );
    let start = std::time::Instant::now();
    service_loop.run_until(&|_| ended.load(Ordering::SeqCst));
    let ran = start.elapsed();
    assert!(emitter.join().is_ok(), "the emitter ends");
    let sorts = service_loop.state.event_sorts() - sorts_before;
    let intervals = ran.as_micros() / u128::from(SORT_INTERVAL_US);
    assert!(sorts > 0, "the events were never sorted at rest");
    assert!(
        u128::from(sorts) <= intervals + 2,
        "{sorts} passes at rest in {ran:?}, more than one an interval"
    );
}

/// No record of the journal written yet by the endpoint of a test.
const NO_RECORD_YET: u64 = u64::MAX;

/// The passes a re-emitter of a test keeps the mark raised for, then stops.
const KEPT_RAISED: u32 = 64;

/// The endpoint of a test that plays an emitter faster than a pass, without a race: woken by a
/// pass, it emits an event of `topic` on the loop's own thread, so that the mark « something
/// waits » is raised again as soon as each pass lowered it, `left` passes long; from its second
/// wake on (a pass at rest, not the one of a lot), it writes a record of the journal too.
struct ReEmitter {
    commands: Weak<Registry>,
    topic: TopicId,
    left: Arc<AtomicU32>,
    /// The drains the loop had posted when the first record was written, `NO_RECORD_YET`
    /// before.
    first: Arc<AtomicU64>,
    state: Arc<crate::host::HostState>,
}

impl OutboundWaker for ReEmitter {
    fn wake(&self) {
        let left = self.left.load(Ordering::SeqCst);
        if left == 0 {
            return;
        }
        self.left.store(left - 1, Ordering::SeqCst);
        if left < KEPT_RAISED {
            let _kept = self.first.compare_exchange(
                NO_RECORD_YET,
                self.state.drains_posted(),
                Ordering::SeqCst,
                Ordering::SeqCst,
            );
            t3dd_journal::journal!(warn, crate::CHANNEL, "a record of a test, among events");
        }
        if let Some(commands) = self.commands.upgrade() {
            let _emitted = commands.emit(
                self.topic,
                TrackId::MAIN,
                TickIndex(0),
                InvocationId::NONE,
                [1; EVENT_PAYLOAD_WORDS],
            );
        }
    }
}

/// While events are emitted faster than a pass — the mark raised again as soon as each pass
/// lowers it —, the loop still decides to sleep as ever: it reads `done`, arms the wake of the
/// journal and posts its drain, so that the records the journal receives meanwhile are drained,
/// never lost to a full ring (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Fault posed: the loop
/// that goes back to sorting while events wait, before it decides to sleep → `done` never read,
/// no drain posted, until the emitter stops of itself.
#[test]
fn an_emitter_without_end_lets_the_loop_drain_the_journal() {
    let mut test = host(&[]);
    let commands = Arc::clone(test.host.commands());
    let Some(topic) = commands.topic("job.progress") else {
        panic!("job.progress is declared");
    };
    if let Err(said) = Heard::sorted_by_the_host(&commands, &["job.progress"]) {
        panic!("{said}");
    }
    let left = Arc::new(AtomicU32::new(KEPT_RAISED));
    let first = Arc::new(AtomicU64::new(NO_RECORD_YET));
    let service_loop = test.host.service_loop();
    assert!(
        commands.set_waker(Box::new(ReEmitter {
            commands: Arc::downgrade(&commands),
            topic,
            left: Arc::clone(&left),
            first: Arc::clone(&first),
            state: Arc::clone(&service_loop.state),
        })),
        "the endpoint of the test is the one woken"
    );
    at_rest(service_loop);
    // The first event: its pass, in the lot `run_until` opens with, starts the chain.
    let _first = commands.emit(
        topic,
        TrackId::MAIN,
        TickIndex(0),
        InvocationId::NONE,
        [1; EVENT_PAYLOAD_WORDS],
    );
    let read = AtomicU32::new(0);
    service_loop.run_until(&|lots| {
        let _read = read.fetch_add(1, Ordering::SeqCst);
        // A drain posted after the first record of the test: one it asked. Or the events
        // stopped: what the test then says fails, never hangs.
        let at_first = first.load(Ordering::SeqCst);
        (at_first != NO_RECORD_YET && lots.state.drains_posted() > at_first)
            || left.load(Ordering::SeqCst) == 0
    });
    assert!(read.load(Ordering::SeqCst) > 0, "done was never read");
    assert!(
        left.load(Ordering::SeqCst) > 0,
        "the loop read its end only once the events stopped"
    );
}

/// A drain that panics lowers its flag, so that the next record of the journal posts another: the
/// flag left raised would say for ever a drain on its way (fault planted: the flag lowered only
/// after a drain that returns).
#[test]
fn a_drain_that_panics_lowers_its_flag() {
    let (posted, at_work) = (AtomicBool::new(true), AtomicU32::new(0));
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        super::drain_while_pending(
            &posted,
            &at_work,
            &|| panic!("the observer of the test"),
            &|| false,
        );
    }));
    assert!(ended.is_err(), "the panic goes on to the worker");
    assert!(!posted.load(Ordering::SeqCst), "the flag is lowered");
    assert!(
        !super::drain_on_its_way(&posted, &at_work),
        "no drain is on its way"
    );
}

/// A drain is on its way until its last look at the rings is done: a thread that ends between the
/// flag lowered and that look has its ring taken by it, with no wake (request 374). Fault seen
/// failing: a drain on its way read from the flag alone.
#[test]
fn a_drain_is_on_its_way_until_its_last_look() {
    let (posted, at_work) = (AtomicBool::new(true), AtomicU32::new(0));
    let (drains, looks) = (AtomicU32::new(0), AtomicU32::new(0));
    super::drain_while_pending(
        &posted,
        &at_work,
        &|| {
            drains.fetch_add(1, Ordering::Relaxed);
        },
        &|| {
            assert!(!posted.load(Ordering::SeqCst), "the flag is lowered");
            assert!(
                super::drain_on_its_way(&posted, &at_work),
                "still on its way as it looks at the rings"
            );
            // The first look finds the ring of a thread that just ended.
            looks.fetch_add(1, Ordering::Relaxed) == 0
        },
    );
    assert_eq!(
        (
            drains.load(Ordering::Relaxed),
            looks.load(Ordering::Relaxed)
        ),
        (2, 2)
    );
    assert!(
        !super::drain_on_its_way(&posted, &at_work),
        "ended, it is on its way no more"
    );
}

/// The arguments of the game action of a test.
#[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "stepper.step_args", version = 1, default)]
pub(crate) struct StepArgs {
    /// How long the step is.
    length: u32,
}

/// A command of the program of a test: a game action.
#[t3dd_command::command_set(module = "stepper")]
mod stepper {
    use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};

    use super::StepArgs;

    /// Take a step.
    #[command(name = "stepper.step.run", play = input, rate = 30 per second, alloc_free,
              example(args = r#"{"length": 1}"#))]
    fn step(_args: StepArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }

    /// What `stepper.step.run` would change: nothing the test reads.
    #[plan]
    fn step_plan(_args: &StepArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

/// The commands the program of a test adds.
static STEPPER: &[&t3dd_command::CommandSet] = &[&stepper::SET];

/// A game action dated some steps ahead is played by a host at rest, of itself: while it waits, the
/// next step is a due of the loop, the length of a lot after the last; played, nothing is due any
/// more, and the loop rests.
#[test]
fn a_dated_action_is_played_by_a_host_at_rest() {
    /// Fixed (test): how far ahead the action is dated, in steps.
    const AHEAD: u64 = 3;
    let program = crate::boot::ProgramCommands {
        sets: STEPPER,
        ..crate::boot::ProgramCommands::NONE
    };
    let mut test = host_of(program, &[]);
    let commands = Arc::clone(test.host.commands());
    let mut source = interface_person();
    let service_loop = test.host.service_loop();
    service_loop.lot();
    let aimed = TickIndex(service_loop.tick + AHEAD);
    let called = t3dd_command::test_support::queued(
        commands.call(
            &mut source,
            CallRequest::json("stepper.step.run", r#"{"length":1}"#)
                .at(t3dd_command::DateTarget::Tick(aimed)),
        ),
    );
    let mut answers = t3dd_command::test_support::KeptAnswers::default();
    let mut answered = None;
    let budget = service_loop.lot_budget;
    let played = until_within(TEST_WAIT_LIMIT, std::time::Duration::ZERO, &mut || {
        if service_loop.has_work() {
            let began = service_loop.now();
            service_loop.lot();
            answered = answered
                .take()
                .or_else(|| answers.take_final(&commands, called));
            if answered.is_none() {
                assert!(
                    service_loop
                        .next_due()
                        .is_some_and(|due| due >= began.saturating_add(budget)),
                    "the next step is due, a lot after this one"
                );
            }
        }
        answered.is_some()
    });
    assert!(played, "the action dated was never played");
    assert!(service_loop.tick > aimed.0, "never before its step");
    assert_eq!(service_loop.next_step, None, "nothing is dated any more");
}

/// The steps before the one an action is dated for run no lot: the loop sleeps until that step, and
/// plays the action at it, never late (fault planted: a lot at each step).
#[test]
fn a_host_at_rest_sleeps_until_the_step_of_a_dated_action() {
    /// Fixed (test): how far ahead the action is dated, in steps: less than the lead allowed.
    const AHEAD: u64 = 20;
    let program = crate::boot::ProgramCommands {
        sets: STEPPER,
        ..crate::boot::ProgramCommands::NONE
    };
    let mut test = host_of(program, &[]);
    let commands = Arc::clone(test.host.commands());
    let mut source = interface_person();
    let service_loop = test.host.service_loop();
    service_loop.lot();
    let aimed = service_loop.tick + AHEAD;
    let called = t3dd_command::test_support::queued(
        commands.call(
            &mut source,
            CallRequest::json("stepper.step.run", r#"{"length":1}"#)
                .at(t3dd_command::DateTarget::Tick(TickIndex(aimed))),
        ),
    );
    let mut answers = t3dd_command::test_support::KeptAnswers::default();
    let began = service_loop.now();
    let tick = service_loop.tick;
    service_loop.lot();
    let wait = service_loop.next_step;
    assert_eq!(wait.map(|wait| wait.until), Some(aimed), "asleep until it");
    let steps = service_loop.lot_budget.0 * (aimed - tick);
    let due = began.saturating_add(NanoDuration(steps));
    assert!(wait.is_some_and(|wait| wait.due() >= due), "at its time");
    let mut lots = 0;
    let mut answered = None;
    let played = until_within(TEST_WAIT_LIMIT, std::time::Duration::ZERO, &mut || {
        if service_loop.has_work() {
            let dated = service_loop
                .next_step
                .is_some_and(|wait| wait.due() <= service_loop.now());
            lots += u32::from(dated);
            service_loop.lot();
            answered = answered
                .take()
                .or_else(|| answers.take_final(&commands, called));
        }
        answered.is_some()
    });
    assert!(played, "the action dated was never played");
    assert_eq!(service_loop.tick, aimed + 1, "played at its step");
    assert_eq!(lots, 1, "one lot for the date");
}

/// A lot run for other work while an action waits is the step its time gives, and puts the date
/// off by nothing; a lot late never goes past the step waited for.
#[test]
fn a_lot_before_the_date_counts_the_steps_gone_by() {
    let step = NanoDuration(10);
    let wait = StepWait::new(Nanos(100), 7, Some(TickIndex(12)), step);
    assert_eq!(wait.due(), Nanos(150));
    assert_eq!(
        wait.step_at(Nanos(101)),
        (Nanos(101), 8),
        "a step at the least"
    );
    // Lots that each come in the middle of a step never add the parts of steps gone by (fault
    // planted: each wait counted from the lot).
    let mut again = wait;
    for now in [Nanos(119), Nanos(138)] {
        let (began, tick) = again.step_at(now);
        again = StepWait::new(began, tick, Some(TickIndex(12)), step);
        assert_eq!(again.due(), wait.due(), "never put off");
    }
    assert_eq!(again.from, (Nanos(130), 10));
    assert_eq!(wait.step_at(Nanos(153)), (Nanos(150), 12), "at its step");
    assert_eq!(
        wait.step_at(Nanos(900)),
        (Nanos(900), 12),
        "never past it, the time lost never counted"
    );
    // Dated by an instant, or come already: the next step.
    for dated in [None, Some(TickIndex(5))] {
        let next = StepWait::new(Nanos(100), 7, dated, step);
        assert_eq!((next.due(), next.until), (Nanos(110), 8));
    }
}

/// A rereading of the machine whose levels were given does not say again the quota unknown for the
/// cause the start said: the topology given keeps that cause.
#[test]
fn a_rereading_past_levels_given_does_not_say_the_quota_again() {
    const CAUSE: &str = "the test of the levels given proves no group";
    let mut test = host(&[ONE_LEVEL]);
    let upkeep = &mut test.host.service_loop().upkeep;
    let mut described = TopologyDescription::of_levels(
        vec![LevelDescription::cores("one", 4)],
        upkeep.topology.line_bytes(),
        upkeep.topology.page_bytes(),
    );
    described.absent.push(t3dd_topology::AbsentFact {
        fact: t3dd_topology::TopologyFact::Quota,
        reason: CAUSE,
    });
    let read = CpuTopology::from_description(&described)
        .unwrap_or_else(|refused| panic!("the machine of the test: {refused}"));
    // The levels of the machine of the test given over the machine read, as the start does.
    let mut facts = FactSet::new();
    topology_facts(&mut facts, &upkeep.topology);
    let levels = facts.get(t3dd_settings::fact_names::CPU_LEVELS);
    let given = match crate::boot::facts::given_topology(levels, &read) {
        Ok(Some(given)) => given,
        refused => panic!("the levels given: {refused:?}"),
    };
    assert_eq!(
        given.levels(),
        upkeep.topology.levels(),
        "the levels are those given"
    );
    upkeep.topology = given;
    let before = t3dd_journal::newest_sequence();
    let ended = Ok((read, t3dd_topology::read_energy_state()));
    upkeep.reread = Some(Arc::new(std::sync::OnceLock::from(ended)));
    upkeep.take_reread(&mut None);
    drain_journal();
    let (said, _) = t3dd_journal::test_support::count_after(before, Some(crate::CHANNEL), CAUSE);
    assert_eq!(said, 0, "the start said it");
}

/// A rereading tells the quota of the process it read: the workers the rules derive from it follow
/// a container whose quota changed. A quota the person gives wins over it, known or not.
#[test]
fn a_rereading_tells_the_quota_and_never_over_the_one_given() {
    use t3dd_settings::fact_names::CPU_QUOTA;
    let mut test = host(&[ONE_LEVEL]);
    let upkeep = &mut test.host.service_loop().upkeep;
    let mut reread = |quota| {
        let mut described = TopologyDescription::of_levels(
            vec![LevelDescription::cores("one", 4)],
            upkeep.topology.line_bytes(),
            upkeep.topology.page_bytes(),
        );
        described.quota = quota;
        let read = CpuTopology::from_description(&described)
            .unwrap_or_else(|refused| panic!("the machine of the test: {refused}"));
        let ended = Ok((read, t3dd_topology::read_energy_state()));
        upkeep.reread = Some(Arc::new(std::sync::OnceLock::from(ended)));
        let mut facts = None;
        upkeep.take_reread(&mut facts);
        facts.unwrap_or_default()
    };
    let half = t3dd_topology::CpuQuota {
        runtime_us: 50_000,
        period_us: 100_000,
    };
    let known = reread(Some(half));
    // Half a processor on the four units of the machine, as the rules read the fact: a share of
    // them. Fault seen failing: the count of processors, read as half of the four.
    assert_eq!(*known.get(CPU_QUOTA), FactValue::Float(0.125));
    let unknown = reread(None);
    assert!(
        unknown
            .iter()
            .any(|told| told == (CPU_QUOTA, &FactValue::Absent)),
        "a quota known no more is told"
    );
    let given = FactSet::new().with(CPU_QUOTA, FactValue::Float(2.0));
    for read in [known, unknown] {
        let told = crate::boot::over_given(read, &given);
        assert_eq!(*told.get(CPU_QUOTA), FactValue::Float(2.0));
    }
}

/// The task of a test, played on the thread of a loop.
static PLAYED_BY_THE_LOOP: t3dd_tasks::TaskKind = t3dd_tasks::TaskKind {
    name: "engine_test.played_by_the_loop",
    run: |_, _| THE_LOOP_PLAYED.store(true, Ordering::SeqCst),
};

/// The task of the test ran.
static THE_LOOP_PLAYED: AtomicBool = AtomicBool::new(false);

/// The project of the tests where the loop alone may play a task of a frame: a worker of service,
/// which helps with the frame on a machine of one level, would play it first.
const SERVICE_KEEPS_TO_ITSELF: [(&str, &str); 1] = [(
    t3dd_settings::PROJECT_FILE,
    "format = \"t3dd.settings.v1\"\n[values]\n\"task.service_helps_frame\" = \"never\"\n",
)];

/// Runs the loop of a host without a worker of `family` to its rest, then `acted` from another
/// thread once it sleeps: whether the task of the test (`PLAYED_BY_THE_LOOP`) ran before the bound
/// of a test, past which the loop is woken by its mark so that the test ends.
fn played_while_asleep(
    family: t3dd_tasks::Family,
    acted: impl FnOnce(&t3dd_tasks::Scheduler) + Send,
) -> bool {
    let without = match family {
        t3dd_tasks::Family::Frame => "--set=task.frame_workers=0",
        t3dd_tasks::Family::Service => "--set=task.service_workers=0",
    };
    let mut test = host_on_project(&SERVICE_KEEPS_TO_ITSELF, &[without]);
    let service_loop = test.host.service_loop();
    at_rest(service_loop);
    THE_LOOP_PLAYED.store(false, Ordering::SeqCst);
    let (scheduler, state) = (
        Arc::clone(&service_loop.scheduler),
        Arc::clone(&service_loop.state),
    );
    let waker = Arc::clone(&service_loop.waker);
    let ended = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let driver = scope.spawn(|| {
            once_asleep(&state);
            acted(&scheduler);
            let came = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                THE_LOOP_PLAYED.load(Ordering::SeqCst)
            });
            ended.store(true, Ordering::SeqCst);
            waker.wake();
            came
        });
        service_loop.run_until(&|_| ended.load(Ordering::SeqCst));
        driver.join().unwrap_or(false)
    })
}

/// A task of a family without a worker posted by another thread while the loop sleeps wakes the
/// loop, which plays it (`task.frame_workers = 0`, `task.service_workers = 0`). Faults caught: the
/// loop asleep out of the sleepers of that family, which no post sees; the loop that plays the work
/// of the service alone.
#[test]
fn a_task_without_a_worker_posted_in_a_sleep_wakes_the_loop() {
    use t3dd_tasks::{Band, Family};
    for (family, band) in [
        (Family::Frame, Band::Frame),
        (Family::Service, Band::Service),
    ] {
        let played = played_while_asleep(family, |scheduler| {
            let payload = t3dd_tasks::TaskPayload::default();
            let posted = scheduler.spawn_fixed(&PLAYED_BY_THE_LOOP, payload, band);
            assert!(posted.is_ok(), "the task was refused");
        });
        assert!(
            played,
            "{band:?}: the task waited for the next wake of the loop"
        );
    }
}

/// Without a worker of service, nobody else keeps time: a timer armed by another thread while the
/// loop sleeps wakes it, and it sleeps until the due of the timer at most, which it then fires.
#[test]
fn a_timer_armed_in_a_sleep_is_fired_by_the_loop() {
    /// Due once the loop, woken by the arming, sleeps again.
    const DELAY: NanoDuration = NanoDuration::from_millis(50);
    let played = played_while_asleep(t3dd_tasks::Family::Service, |scheduler| {
        let armed = scheduler.arm_timer(t3dd_tasks::TimerSpec {
            name: "engine_test.timer",
            module: t3dd_base::ModuleName("engine_test"),
            kind: &PLAYED_BY_THE_LOOP,
            payload: t3dd_tasks::TaskPayload::default(),
            first_due: scheduler.clock().now().saturating_add(DELAY),
            period: None,
            tolerance_ns: Some(0),
        });
        assert!(armed.is_ok(), "the timer was refused");
    });
    assert!(played, "the timer waited for the next wake of the loop");
}

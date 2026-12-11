//! The loop of a host without a track, on a host of a test: what a refusal of the scheduler
//! keeps, and when a topology read again reaches it.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Weak};

use t3dd_base::TickIndex;
use t3dd_command::test_support::{
    Heard, envelope_json, interface_person, interface_person_numbered,
};
use t3dd_command::{
    CallRequest, CallSource, CallTicket, EVENT_PAYLOAD_WORDS, InvocationId, MAIN_TRACK,
    OutboundWaker, Registry, Status, TopicId,
};
use t3dd_settings::{EntryValue, FactSet, RegistrySettings, SettingValue, Source};
use t3dd_tasks::ServiceClass;
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

use super::ServiceOnlyLoop;
use super::test_host::{TestHost, host};
use crate::boot::RunningHost;
use crate::boot::facts::topology_facts;
use crate::settings::task_sets;
use crate::tasks::upkeep::TopologyWait;

/// The level the tests give the machine: one of eight cores.
const ONE_LEVEL: &str = r#"--fact=cpu.levels=[{"name":"p","available":8,"max":8,"l1d_bytes":65536,"l2_bytes":4194304,"cores_per_l2":4}]"#;

/// The levels the tests give the machine: two of eight cores.
const TWO_LEVELS: &str = r#"--fact=cpu.levels=[{"name":"p","available":8,"max":8,"l1d_bytes":65536,"l2_bytes":4194304,"cores_per_l2":4},{"name":"e","available":8,"max":8,"l1d_bytes":65536,"l2_bytes":4194304,"cores_per_l2":4}]"#;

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
    write_whole(host, "task.frame_workers", FRAME_WORKERS);
    write_whole(host, "task.max_participants", PARTICIPANTS);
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
    write_whole(host, "task.frame_workers", FRAME_WORKERS - 1);
    write_whole(
        host,
        "memory.pressure.poll_interval_ms",
        u64::from(t3dd_alloc::settings::DEFAULT_PRESSURE_POLL_INTERVAL_MS),
    );
    let report = host.service_loop().lot();
    assert!(report.changed);
    assert_eq!(frame_workers(host), FRAME_WORKERS, "the scheduler refused");
    assert!(host.service_loop().next_pressure_reading().is_some());
}

/// A topology read again that the scheduler refuses is kept, and given again at the next pass
/// that changes a set.
#[test]
fn a_topology_read_again_survives_a_refusal_of_the_scheduler() {
    let mut test = host_with_written_workers();
    let host = &mut test.host;
    // Read again, the machine has many slower cores: its service workers do not fit.
    let many = machine_of(&MANY_SLOW_CORES, &host.service_loop().upkeep.topology);
    let service_loop = host.service_loop();
    service_loop.upkeep.topology_read = Some(many.clone());
    service_loop.upkeep.topology_waits = TopologyWait::Pass;
    service_loop.lot();
    assert_eq!(service_loop.upkeep.topology_waits, TopologyWait::Refused);
    assert!(service_loop.upkeep.topology_read.is_some());
    // A lot where nothing changes leaves it waiting.
    service_loop.lot();
    assert_eq!(service_loop.upkeep.topology_waits, TopologyWait::Refused);
    // Service workers that fit: the next pass gives the topology.
    write_whole(host, "task.service_workers", SERVICE_WORKERS);
    let service_loop = host.service_loop();
    service_loop.lot();
    assert_eq!(service_loop.upkeep.topology_waits, TopologyWait::None);
    assert!(service_loop.upkeep.topology_read.is_none());
    assert!(service_loop.upkeep.topology.same_machine(&many));
}

/// The looks a test gives the journal to drain before it fails: past them, it never does.
const LOOKS: usize = 1 << 26;

/// Drains the journal until no ring holds a record: a record written in the tick of a drain
/// waits for the next one.
fn drain_journal() {
    for _ in 0..LOOKS {
        if !t3dd_journal::drain().busy && !t3dd_journal::any_ring_pending() {
            return;
        }
        std::thread::yield_now();
    }
    panic!("the journal does not drain");
}

/// The refusals of the scheduler the journal said after the number `after`, once drained.
fn refusals_said_after(after: u64) -> usize {
    drain_journal();
    t3dd_journal::test_support::messages_after(after, Some("engine"))
        .0
        .iter()
        .filter(|message| message.starts_with("the scheduler kept its"))
        .count()
}

/// A topology read again that a changed set of the scheduler gives, refused: the lot builds one
/// configuration, the scheduler refuses it once, the journal says it once; the topology waits
/// for the next pass.
#[test]
fn a_topology_read_again_refused_is_not_given_again_in_the_same_lot() {
    let mut test = host_with_written_workers();
    let host = &mut test.host;
    let many = machine_of(&MANY_SLOW_CORES, &host.service_loop().upkeep.topology);
    let service_loop = host.service_loop();
    service_loop.upkeep.topology_read = Some(many);
    service_loop.upkeep.topology_waits = TopologyWait::Pass;
    drain_journal();
    let before = t3dd_journal::newest_sequence();
    write_whole(host, "task.frame_workers", FRAME_WORKERS - 1);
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
    let served = (0..LOOKS).any(|_| {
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
    write_whole(host, "task.frame_workers", FRAME_WORKERS);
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
    let mut test = host(&[TWO_LEVELS]);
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
/// read new to it (`docs/design/commandes.md`: a read put off never waits without end), and the
/// loop has work until then.
#[test]
fn a_read_left_by_a_lot_is_played_at_the_next_without_a_new_read() {
    use std::sync::Arc;

    use t3dd_base::NanoDuration;
    use t3dd_command::test_support::interface_person;
    use t3dd_command::{CallRequest, Status};

    let mut test_host = host(&[]);
    let commands = Arc::clone(test_host.host.commands());
    let mut source = interface_person();
    // A dry run of a write of the boundary is played as a read of it, after its writes.
    let request = || CallRequest::json("history.clear", r#"{"document":"0v1"}"#).dry_run();
    // Two reads of the boundary: the first is begun whatever the budget, the second waits.
    let first = t3dd_command::test_support::queued(commands.call(&mut source, request()));
    let left = t3dd_command::test_support::queued(commands.call(&mut source, request()));
    let answered = |wanted: t3dd_command::InvocationId| {
        let mut found = false;
        while let Some(envelope) = commands.take_outbound() {
            found |= envelope.invocation == wanted && envelope.status != Status::Pending;
        }
        found
    };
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
    lots.flush_saves(deadline);
    lots.run_until_settled();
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

/// The endpoint of a test: it counts the wakes that come once a topic holds a numbered event.
struct WokenOnceNumbered {
    commands: Weak<Registry>,
    topic: TopicId,
    woken: Arc<AtomicU32>,
}

impl OutboundWaker for WokenOnceNumbered {
    fn wake(&self) {
        if self
            .commands
            .upgrade()
            .is_some_and(|commands| commands.read_newest(&[self.topic], 1).last > 0)
        {
            self.woken.fetch_add(1, Ordering::SeqCst);
        }
    }
}

/// A read of `topic` that waits on the registry of `test`, the topic read by a subscription so
/// that its events are kept; with the count of the wakes of the endpoint of the test that come
/// once an event of `topic` is numbered.
fn a_read_waits_on(test: &TestHost, topic: &str) -> (CallSource, Arc<AtomicU32>) {
    let commands = Arc::clone(test.host.commands());
    let Some(id) = commands.topic(topic) else {
        panic!("{topic} is declared");
    };
    if let Err(said) = Heard::sorted_by_the_host(&commands, &[topic]) {
        panic!("{said}");
    }
    let woken = Arc::new(AtomicU32::new(0));
    assert!(
        commands.set_waker(Box::new(WokenOnceNumbered {
            commands: Arc::downgrade(&commands),
            topic: id,
            woken: Arc::clone(&woken),
        })),
        "the endpoint of the test is the one woken"
    );
    let mut reader = interface_person();
    let read = format!(r#"{{"topics":["{topic}"],"after":0,"wait_ms":{EVENT_WAIT_MS}}}"#);
    let waiting = commands
        .call(&mut reader, CallRequest::json("event.read", &read))
        .ready();
    assert!(
        waiting.is_some_and(|envelope| envelope.status == Status::Pending),
        "the read waits"
    );
    (reader, woken)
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
/// its deadline (`docs/design/core.md` amendment 64 point 5). The endpoint counts only the wakes
/// that come once the event is numbered: the answer of the write wakes it earlier, at node S2,
/// before the event exists. Fault posed: the wake forgotten after the sorting → the endpoint is
/// never woken for the event, and the read would wait for its deadline.
#[test]
fn a_waiting_event_read_is_served_before_its_deadline() {
    let mut test = host(&[]);
    let (mut reader, woken) = a_read_waits_on(&test, "setting.changed");
    let commands = Arc::clone(test.host.commands());
    let mut writer = interface_person_numbered(2);
    let written = commands.call(
        &mut writer,
        CallRequest::json("setting.set", r#"{"name":"name.max_bytes","value":"200"}"#),
    );
    assert!(
        matches!(written, CallTicket::Queued(_)),
        "the write goes to a lot"
    );
    test.host.service_loop().lot();
    served_at_its_wake(&test, &mut reader, &woken);
}

/// An event emitted out of any lot, by another thread (a job that tells its progress, the gate
/// that asks a confirmation), wakes the loop at rest; its next lot numbers it and wakes the
/// endpoint: a read that waits on its topic is served then, not at its deadline
/// (`docs/design/core.md` amendment 65). Fault posed: no wake of the service when an emitter
/// raises the mark → the loop sleeps on, and the read waits for its deadline.
#[test]
fn an_event_emitted_out_of_a_lot_wakes_the_loop_for_a_waiting_read() {
    let mut test = host(&[]);
    let (mut reader, woken) = a_read_waits_on(&test, "job.progress");
    let commands = Arc::clone(test.host.commands());
    let Some(topic) = commands.topic("job.progress") else {
        panic!("job.progress is declared");
    };
    let service_loop = test.host.service_loop();
    // Served until no work waits: the loop at rest, the thread it sorts on known.
    let served = (0..LOOKS).any(|_| {
        let works = service_loop.has_work();
        if works {
            service_loop.lot();
        }
        !works
    });
    assert!(served, "the loop comes to rest");
    let emitter = Arc::clone(&commands);
    let emitted = std::thread::spawn(move || {
        emitter.emit(
            topic,
            MAIN_TRACK,
            TickIndex(0),
            InvocationId::NONE,
            [1; EVENT_PAYLOAD_WORDS],
        )
    })
    .join();
    assert!(matches!(emitted, Ok(true)), "the event is emitted");
    assert!(
        service_loop.waker.take(),
        "the loop at rest was never woken"
    );
    service_loop.lot();
    served_at_its_wake(&test, &mut reader, &woken);
}

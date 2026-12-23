//! A track with its own wake, and the stop of a host whose program holds the main track
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1): what touches the track wakes
//! its holder, never the service, and nothing on the holder's own thread; the stop passes a main
//! track closed for good.

use core::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use t3dd_base::test_support::Outcome;

use super::global_service::{queued, wakes_of};
use super::local_source::values_with;
use super::*;
use crate::boundary::{GlobalCommands, apply_global_writes};
use crate::codes;
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};

/// The value the stop of the tests sets on what the lot lends: it ran.
const HALTED: i64 = 4242;

/// A global command of test that stands for the stop of the host.
static GI_HALT: CommandDecl = CommandDecl::new(
    "gi.stop",
    "Stop the host of the tests.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Control(gi_set),
)
.examples(&[Example {
    args: "{\"value\":1}",
    result: None,
}])
.plan(gi_set_plan)
.global();

static WAKER_SET: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&GI_SET, &GI_HALT],
    topics: &[],
};

/// A registry of the foundation, the module `demo`, `gi.set` and the stop of the tests, of
/// `values`.
fn waker_registry(values: &CommandSettingsValues) -> Outcome<Registry> {
    Ok(registry_with(values, host(true), |builder| {
        builder.add_set(&WAKER_SET)?;
        builder.stop_command(&GI_HALT);
        Ok(())
    })?)
}

/// A count of wakes, and a waker that counts in it.
fn counted() -> (Arc<AtomicUsize>, Box<dyn crate::registry::ServiceWaker>) {
    let wakes = Arc::new(AtomicUsize::new(0));
    let waker = Box::new(CountingWaker(Arc::clone(&wakes)));
    (wakes, waker)
}

/// Sets the own wake of `track` from another thread, which becomes its holder: this thread is
/// not. Its count of wakes.
fn held_elsewhere(registry: &Registry, track: TrackId) -> Outcome<Arc<AtomicUsize>> {
    let (wakes, waker) = counted();
    let set = std::thread::scope(|scope| {
        scope
            .spawn(|| registry.set_track_waker(track, waker))
            .join()
    })
    .map_err(|_| "the holder panicked")?;
    assert!(set, "the own wake is set once");
    Ok(wakes)
}

/// A call of `name` to `value` by `source`, queued.
fn queue(registry: &Registry, source: &mut CallSource, name: &str, value: i64) -> Outcome {
    queued(registry.call(
        source,
        CallRequest::json(name, &format!("{{\"value\":{value}}}")),
    ))
    .map(|_| ())
}

/// Cuts the budget of the boundary of `track` to 1 per mille and sets the clock of the boundary
/// a whole step ahead (`Registry::boundary_clock_advance`), then queues three values: the
/// boundary leaves calls.
fn queued_over_budget(registry: &Registry, track: &mut Track) -> Outcome {
    track.budget.budget_permille = 1;
    registry
        .boundary_clock_advance
        .store(track.budget.step_ns, Ordering::Relaxed);
    for value in 0..3 {
        queue(registry, &mut interface(), "demo.set", value)?;
    }
    Ok(())
}

/// Queues `count` reads.
fn queue_reads(registry: &Registry, count: usize) -> Outcome {
    for _ in 0..count {
        let CallTicket::Queued(_) =
            registry.call(&mut interface(), CallRequest::json("demo.get", "{}"))
        else {
            return Err("a read is queued".into());
        };
    }
    Ok(())
}

/// A fresh registry, its main track open with its own wake held elsewhere, the wake of the
/// service counted: the counts of the own wake and of the service.
fn fresh() -> Outcome<(Registry, Track, Arc<AtomicUsize>, Arc<AtomicUsize>)> {
    let registry = waker_registry(&settings())?;
    let service = count_service_wakes(&registry);
    let track = Track::open(&registry, TrackId::MAIN)?;
    let own = held_elsewhere(&registry, TrackId::MAIN)?;
    Ok((registry, track, own, service))
}

#[test]
fn a_track_waker_wakes_the_holder_and_not_the_service() -> Outcome {
    // A deposit.
    let (registry, _track, own, service) = fresh()?;
    queue(&registry, &mut interface(), "demo.set", 1)?;
    assert_eq!((wakes_of(&own), wakes_of(&service)), (1, 0));
    assert!(registry.track_ready(TrackId::MAIN));

    // A boundary that leaves calls the budget cut.
    let (registry, mut track, own, service) = fresh()?;
    for value in 0..3 {
        queue(&registry, &mut interface(), "demo.set", value)?;
    }
    track.step(&registry);
    queued_over_budget(&registry, &mut track)?;
    let before = wakes_of(&own);
    let report = track.step_leaving_reads(&registry);
    assert!(report.deferred_by_budget > 0, "{report:?}");
    assert_eq!((wakes_of(&own), wakes_of(&service)), (before + 1, 0));

    // Node 2 that leaves reads.
    let (registry, mut track, own, service) = fresh()?;
    queue_reads(&registry, 2)?;
    track.step_leaving_reads(&registry);
    let before = wakes_of(&own);
    let reads = crate::boundary::boundary_read_count(&track.world);
    let report = crate::boundary::play_boundary_reads(&registry, &track.world, 1..reads, Nanos(0));
    assert!(report.left > 0, "{report:?}");
    assert_eq!((wakes_of(&own), wakes_of(&service)), (before + 1, 0));

    // Room made for the answers the boundary left waiting.
    let registry = waker_registry(&values_with(least_queues))?;
    let service = count_service_wakes(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let own = held_elsewhere(&registry, TrackId::MAIN)?;
    while registry.outbound.push(filler()).is_ok() {}
    queue(&registry, &mut interface(), "demo.set", 1)?;
    track.step(&registry);
    let before = wakes_of(&own);
    assert!(registry.take_outbound().is_some());
    assert_eq!((wakes_of(&own), wakes_of(&service)), (before + 1, 0));

    // A track without its own wake wakes the service, as before.
    let registry = waker_registry(&settings())?;
    let service = count_service_wakes(&registry);
    let _track = Track::open(&registry, TrackId::MAIN)?;
    queue(&registry, &mut interface(), "demo.set", 1)?;
    assert_eq!(wakes_of(&service), 1);
    assert!(!registry.track_ready(TrackId::MAIN));
    Ok(())
}

#[test]
fn a_boundary_with_its_own_waker_wakes_the_global_service() -> Outcome {
    let (registry, mut track, own, service) = fresh()?;
    queue(&registry, &mut interface(), "gi.set", 5)?;
    assert_eq!(wakes_of(&service), 0, "the deposit wakes the holder only");
    let report = track.step(&registry);
    assert_eq!(report.global, 1);
    assert_eq!(wakes_of(&service), 1, "node S2 is woken once");
    assert!(registry.global_wake_asked.load(Ordering::Acquire));
    assert!(registry.global_work());
    assert_eq!(wakes_of(&own), 1);
    Ok(())
}

#[test]
fn a_budget_cut_on_the_holder_thread_calls_no_waker() -> Outcome {
    let registry = waker_registry(&settings())?;
    let service = count_service_wakes(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    // This thread holds the track.
    let (own, waker) = counted();
    assert!(registry.set_track_waker(TrackId::MAIN, waker));
    queued_over_budget(&registry, &mut track)?;
    queue_reads(&registry, 2)?;
    let inbound = registry.track(TrackId::MAIN).ok_or("the main track")?;
    assert!(
        !inbound.wake_asked.load(Ordering::Acquire),
        "its deposits raise nothing"
    );
    let report = track.step_leaving_reads(&registry);
    let goes_on = report.deferred_by_budget > 0;
    assert!(goes_on, "{report:?}");
    let reads = crate::boundary::boundary_read_count(&track.world);
    crate::boundary::play_boundary_reads(&registry, &track.world, 1..reads.max(2), Nanos(0));
    assert_eq!((wakes_of(&own), wakes_of(&service)), (0, 0));
    assert!(
        !inbound.wake_asked.load(Ordering::Acquire),
        "the mark stays down"
    );
    Ok(())
}

#[test]
fn a_track_with_its_own_waker_opens_again_on_its_holder_only() -> Outcome {
    let (registry, _track, _own, _service) = fresh()?;
    let limits = PlayLimits::with_rules(STEPS_NONZERO);
    let refused = registry
        .open_track(TrackId::MAIN, &limits)
        .err()
        .ok_or("another thread is refused")?;
    assert_eq!(refused.code(), codes::INVALID_STATE);
    assert!(
        registry.track_ready(TrackId::MAIN),
        "the track stays as it was"
    );
    Ok(())
}

/// The sets of the program of the tests.
static PROGRAM_SETS: [&CommandSet; 1] = [&DEMO_SET_OF];

/// A host whose program holds a track beside the main one: a command of its sets plays there,
/// whether its call names no track, the main one, or comes in a batch; it wakes the holder and not
/// the service, and the boundary of the main track finds none of them. A global command still goes
/// to the main track. Fault posed: the main track taken for every call that names none → the
/// calls of the program read by the main boundary.
#[test]
fn the_commands_of_the_program_go_to_its_own_track() -> Outcome {
    let program = TrackId::from_raw(1);
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&WAKER_SET)?;
        builder.program_track(program, &PROGRAM_SETS);
        Ok(())
    })?;
    let service = count_service_wakes(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut beside = Track::open(&registry, program)?;
    let own = held_elsewhere(&registry, program)?;
    queue(&registry, &mut interface(), "demo.set", 1)?;
    queued(registry.call(
        &mut interface(),
        CallRequest::json("demo.set", r#"{"value":2}"#).on(TrackId::MAIN),
    ))?;
    queued(registry.call(
        &mut interface(),
        CallRequest::json(
            crate::RUN_BATCH,
            r#"{"steps":[{"name":"demo.set","args":{"value":3}}]}"#,
        ),
    ))?;
    assert_eq!((wakes_of(&own), wakes_of(&service)), (1, 0));
    assert_eq!(main.step(&registry).applied, 0);
    assert_eq!(beside.step(&registry).applied, 3);
    assert_eq!(beside.world.value, 3, "in the order of their calls");
    queue(&registry, &mut interface(), "gi.set", 5)?;
    assert_eq!(main.step(&registry).global, 1);
    Ok(())
}

/// A host that stops closes every track but the main one, whatever places before them were never
/// opened. Fault posed: the places counted instead of read by their number → a track past an
/// empty place left open, its calls without an answer.
#[test]
fn a_track_past_a_place_never_opened_is_closed_at_the_stop() -> Outcome {
    let registry = waker_registry(&settings())?;
    let _main = Track::open(&registry, TrackId::MAIN)?;
    let far = TrackId::from_raw(4);
    let _far = Track::open(&registry, far)?;
    registry.close_every_other_track();
    assert!(registry.track(far).is_none());
    assert!(registry.track(TrackId::MAIN).is_some());
    Ok(())
}

/// What the lot of the service lends and holds for node S2.
struct Service {
    global: GlobalCommands,
    lent: TestWorld,
    steps: HistoryStore,
}

impl Service {
    fn open(registry: &Registry) -> Outcome<Self> {
        let limits = PlayLimits::with_rules(STEPS_NONZERO);
        Ok(Self {
            global: registry.open_global().ok_or("a range of identities")?,
            lent: TestWorld::lent(&limits),
            steps: HistoryStore::new(HistoryBounds {
                max_steps: 1000,
                max_slices: crate::settings::defaults::HISTORY_MAX_SLICES,
                max_bytes: 1 << 20,
            }),
        })
    }

    /// A lot of the loop of the service of a host whose program holds the main track: node S2,
    /// which releases at its head a stop held when the main track is closed. Whether a stop held
    /// before it is held no more.
    fn lot(&mut self, registry: &Registry) -> bool {
        let held = registry.stop_state.load(Ordering::Acquire) == crate::registry::STOP_HELD;
        apply_global_writes(
            registry,
            self.global
                .input(&mut self.lent, &mut self.steps, TickIndex(0), None, None),
        );
        held && registry.stop_state.load(Ordering::Acquire) != crate::registry::STOP_HELD
    }
}

#[test]
fn a_stop_after_the_main_track_closed_passes() -> Outcome {
    // A stop asked once the main track closed for good.
    let (registry, track, _own, service) = fresh()?;
    let mut lot = Service::open(&registry)?;
    registry.close_track_for_good(track.commands, None);
    assert!(!registry.track_ready(TrackId::MAIN));
    // The lot the closing woke: nothing to release yet.
    assert!(!lot.lot(&registry));
    let woken = wakes_of(&service);
    queue(&registry, &mut interface(), "gi.stop", HALTED)?;
    assert_eq!(wakes_of(&service), woken + 1, "the gate wakes the service");
    assert!(lot.lot(&registry), "the next lot releases it");
    assert_eq!(lot.lent.value, HALTED, "node S2 ran it");

    // A stop held when the main track closes: released by the lot the closing wakes.
    let (registry, track, _own, service) = fresh()?;
    let mut lot = Service::open(&registry)?;
    queue(&registry, &mut interface(), "gi.stop", HALTED)?;
    assert!(!lot.lot(&registry), "held while the track is open");
    assert_ne!(lot.lent.value, HALTED);
    let woken = wakes_of(&service);
    registry.close_track_for_good(track.commands, None);
    assert_eq!(
        wakes_of(&service),
        woken + 1,
        "the closing wakes the service"
    );
    assert!(lot.lot(&registry));
    assert_eq!(lot.lent.value, HALTED);
    Ok(())
}

#[test]
fn a_stop_racing_the_closing_of_the_main_track_passes() -> Outcome {
    // The closing at each place of the gate: before its read of the track, between that read and
    // the exchange of the place of the stop, and after its deposit. A closing before the deposit
    // is followed by the lot its wake brings, which finds no stop: the stop must wake the
    // service again.
    for when in 0..3 {
        let (registry, track, _own, service) = fresh()?;
        let registry = Arc::new(registry);
        let lot = Rc::new(RefCell::new(Service::open(&registry)?));
        let commands = Rc::new(RefCell::new(Some(track.commands)));
        // The wakes of the service once the lot that follows the closing ran.
        let after_close = Rc::new(core::cell::Cell::new(0));
        let close = {
            let (registry, commands) = (Arc::clone(&registry), Rc::clone(&commands));
            let (lot, after_close, service) = (
                Rc::clone(&lot),
                Rc::clone(&after_close),
                Arc::clone(&service),
            );
            move || {
                if let Some(commands) = commands.borrow_mut().take() {
                    registry.close_track_for_good(commands, None);
                    assert!(!lot.borrow_mut().lot(&registry), "no stop to release yet");
                    after_close.set(wakes_of(&service));
                }
            }
        };
        match when {
            0 => close(),
            1 => crate::boundary::BEFORE_STOP_PLACE.with(|pause| {
                *pause.borrow_mut() = Some(Box::new(close.clone()));
            }),
            _ => {}
        }
        queue(&registry, &mut interface(), "gi.stop", HALTED)?;
        crate::boundary::BEFORE_STOP_PLACE.with(|pause| pause.borrow_mut().take());
        if when == 2 {
            // The closing after the deposit: its own wake is the one after the stop.
            if let Some(commands) = commands.borrow_mut().take() {
                after_close.set(wakes_of(&service));
                registry.close_track_for_good(commands, None);
            }
        }
        assert!(
            wakes_of(&service) > after_close.get(),
            "case {when}: the service is woken after the stop is in its place"
        );
        let mut lot = lot.borrow_mut();
        assert!(lot.lot(&registry), "case {when}: the lot releases the stop");
        assert_eq!(lot.lent.value, HALTED, "case {when}: node S2 ran it");
    }
    Ok(())
}

#[test]
fn a_stop_asked_as_the_pass_begins_is_released_by_it() -> Outcome {
    let (registry, track, _own, service) = fresh()?;
    let registry = Arc::new(registry);
    let mut lot = Service::open(&registry)?;
    // The closing wakes the service: its mark stays raised until the pass lowers it.
    registry.close_track_for_good(track.commands, None);
    assert_eq!(wakes_of(&service), 1);
    // The stop asked between the wake that brought the lot and the head of its pass: its own
    // wake finds the mark raised, and asks nothing more.
    let ask = {
        let registry = Arc::clone(&registry);
        move || {
            let _ = registry.call(
                &mut interface(),
                CallRequest::json("gi.stop", &format!("{{\"value\":{HALTED}}}")),
            );
        }
    };
    crate::boundary::BEFORE_GLOBAL_PASS.with(|pause| *pause.borrow_mut() = Some(Box::new(ask)));
    lot.lot(&registry);
    crate::boundary::BEFORE_GLOBAL_PASS.with(|pause| pause.borrow_mut().take());
    assert_eq!(
        lot.lent.value, HALTED,
        "the pass the lot runs releases it and runs it"
    );
    assert_eq!(
        registry.stop_state.load(Ordering::Acquire),
        crate::registry::STOP_NONE
    );
    Ok(())
}

#[test]
fn the_pass_that_releases_the_stop_wakes_nobody() -> Outcome {
    let (registry, track, _own, service) = fresh()?;
    let mut lot = Service::open(&registry)?;
    queue(&registry, &mut interface(), "gi.stop", HALTED)?;
    registry.close_track_for_good(track.commands, None);
    let woken = wakes_of(&service);
    assert!(lot.lot(&registry), "the pass releases it");
    assert_eq!(lot.lent.value, HALTED, "and runs it");
    assert_eq!(wakes_of(&service), woken, "no lot more asked");
    assert!(!registry.global_wake_asked.load(Ordering::Acquire));
    Ok(())
}

#[test]
fn the_head_of_a_pass_releases_no_stop_where_the_facade_holds_the_main_track() -> Outcome {
    // No own wake on the main track: the facade holds it, its boundary releases the stop.
    let registry = waker_registry(&settings())?;
    let track = Track::open(&registry, TrackId::MAIN)?;
    let mut lot = Service::open(&registry)?;
    queue(&registry, &mut interface(), "gi.stop", HALTED)?;
    registry.close_track_for_good(track.commands, None);
    assert!(
        !lot.lot(&registry),
        "only a host whose program holds the track releases it here"
    );
    assert_eq!(
        registry.stop_state.load(Ordering::Acquire),
        crate::registry::STOP_HELD
    );
    Ok(())
}

#[test]
fn global_calls_before_the_stop_keep_their_place_during_a_pass() -> Outcome {
    let (registry, track, _own, _service) = fresh()?;
    let registry = Arc::new(registry);
    let mut lot = Service::open(&registry)?;
    let track = Rc::new(RefCell::new(Some(track)));
    let mut first = interface();
    // Two global calls the pass begins with.
    queue(&registry, &mut first, "gi.set", 1)?;
    queue(&registry, &mut first, "gi.set", 2)?;
    if let Some(track) = track.borrow_mut().as_mut() {
        track.step(&registry);
    }
    // During the pass: two more global calls, handed on by the last boundary of the main track;
    // the track closed for good; then the stop.
    let during = {
        let (registry, track) = (Arc::clone(&registry), Rc::clone(&track));
        let mut source = interface();
        move || {
            let Some(mut held) = track.borrow_mut().take() else {
                return;
            };
            for value in [3, 4] {
                let _ = registry.call(
                    &mut source,
                    CallRequest::json("gi.set", &format!("{{\"value\":{value}}}")),
                );
            }
            held.step(&registry);
            registry.close_track_for_good(held.commands, None);
            let _ = registry.call(
                &mut source,
                CallRequest::json("gi.stop", &format!("{{\"value\":{HALTED}}}")),
            );
        }
    };
    crate::boundary::IN_GLOBAL_PASS.with(|pause| *pause.borrow_mut() = Some(Box::new(during)));
    assert!(!lot.lot(&registry), "no stop is held before the pass");
    crate::boundary::IN_GLOBAL_PASS.with(|pause| pause.borrow_mut().take());
    assert_eq!(
        registry.stop_state.load(Ordering::Acquire),
        crate::registry::STOP_HELD,
        "never released during the pass"
    );
    assert_eq!(
        registry.global_queue.len(),
        2,
        "the two calls before the stop wait"
    );
    // The next lot releases it after them, and node S2 plays them all before it.
    assert!(lot.lot(&registry));
    assert_eq!(lot.lent.value, HALTED, "the stop ran last");
    let order: Vec<i64> = drain(&registry)
        .iter()
        .filter(|envelope| envelope.status == Status::Done)
        .filter_map(|envelope| {
            envelope
                .result_as::<ValueResult>()
                .map(|result| result.value)
        })
        .collect();
    assert_eq!(order, [1, 2, 3, 4, HALTED]);
    Ok(())
}

// --- The model of the mark of a track with its own wake ---------------------------------------

impl crate::registry::Mark for loom::sync::atomic::AtomicBool {
    fn load(&self, order: Ordering) -> bool {
        loom::sync::atomic::AtomicBool::load(self, order)
    }

    fn swap(&self, value: bool, order: Ordering) -> bool {
        loom::sync::atomic::AtomicBool::swap(self, value, order)
    }

    fn store(&self, value: bool, order: Ordering) {
        loom::sync::atomic::AtomicBool::store(self, value, order);
    }

    fn fence(order: Ordering) {
        loom::sync::atomic::fence(order);
    }
}

#[test]
fn loom_track_waker_loses_no_wake() {
    loom::model(|| {
        use loom::sync::Arc as ModelArc;
        use loom::sync::atomic::{AtomicBool as ModelBool, AtomicUsize as ModelUsize};
        // Raised by a deposit before, which the boundary lowers now. The queue orders nothing
        // itself: the barriers of the protocol alone make one side see the other.
        let mark = ModelArc::new(ModelBool::new(true));
        let queue = ModelArc::new(ModelUsize::new(0));
        let wakes = ModelArc::new(ModelUsize::new(0));
        // A deposit of another thread: the call in the queue, then the mark, the own wake for
        // whoever raised it.
        let deposit = {
            let (mark, queue, wakes) = (
                ModelArc::clone(&mark),
                ModelArc::clone(&queue),
                ModelArc::clone(&wakes),
            );
            loom::thread::spawn(move || {
                queue.fetch_add(1, Ordering::Relaxed);
                if crate::registry::raise_mark(&*mark) {
                    wakes.fetch_add(1, Ordering::SeqCst);
                }
            })
        };
        // The boundary of the holder: the mark lowered, then the queue read.
        let read = queue_read(&mark, &queue);
        deposit.join().unwrap_or(());
        // A call the boundary did not see has woken the holder.
        if read == 0 {
            assert_eq!(
                wakes.load(Ordering::SeqCst),
                1,
                "a deposit left without a wake"
            );
        }
    });
}

/// The boundary of the model: lowers the mark, then reads what the queue holds.
fn queue_read(
    mark: &loom::sync::atomic::AtomicBool,
    queue: &loom::sync::atomic::AtomicUsize,
) -> usize {
    crate::registry::lower_mark(mark);
    queue.load(Ordering::Relaxed)
}

/// Node 2 of a track whose holder is this thread, its answers set aside for want of room, and the
/// room come before it asked for it (`want_room_for` lowers the bit itself): it says it goes on,
/// for the holder, whom nothing wakes, to play again; no wake is called. Fault posed: the room
/// come left out of what node 2 says → the answers set aside wait without end, the program asleep.
#[test]
fn a_node_2_whose_room_came_says_it_goes_on() -> Outcome {
    let registry = waker_registry(&settings())?;
    let service = count_service_wakes(&registry);
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let (own, waker) = counted();
    assert!(registry.set_track_waker(TrackId::MAIN, waker));
    // The outbound queue has room: the room came before node 2 asked for it.
    assert!(
        registry.reads_ended(TrackId::MAIN, false, true),
        "node 2 goes on"
    );
    assert_eq!((wakes_of(&own), wakes_of(&service)), (0, 0));
    assert!(
        !registry.reads_ended(TrackId::MAIN, false, false),
        "nothing left"
    );
    Ok(())
}

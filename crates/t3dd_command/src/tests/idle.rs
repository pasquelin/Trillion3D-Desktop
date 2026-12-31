//! A boundary with nothing to do does nothing for it: no pop of an empty queue, no read of the
//! clock, no walk of a table; and what comes is still taken at its step.

use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use t3dd_base::test_support::{Lift, Outcome, allocations_of};

use super::*;
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};
use crate::jobs::SleepPoint;
use crate::probe::{Probe, counted};

/// The steps a test runs with nothing to do.
const IDLE_STEPS: u64 = 16;

/// What `probe` counted on this thread while `run` ran.
fn counted_during(probe: Probe, run: impl FnOnce()) -> u64 {
    let before = counted(probe);
    run();
    counted(probe) - before
}

/// Queues `demo.set` to `value`; its invocation.
fn queue_set(
    registry: &Registry,
    source: &mut CallSource,
    value: i64,
) -> Outcome<crate::ids::InvocationId> {
    match registry.call(
        source,
        CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
    ) {
        CallTicket::Queued(invocation) => Ok(invocation),
        CallTicket::Ready(envelope) => Err(format!("{envelope:?}").into()),
    }
}

#[test]
fn an_idle_boundary_pops_no_queue() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let popped = counted_during(Probe::InboundPop, || {
        for _ in 0..IDLE_STEPS {
            track.step(&registry);
        }
    });
    assert_eq!(popped, 0, "pops of the inbound queue with nothing in it");
    // A call that comes is popped once, and applied at its step.
    let mut source = interface();
    let invocation = queue_set(&registry, &mut source, 7)?;
    let popped = counted_during(Probe::InboundPop, || {
        track.step(&registry);
    });
    assert_eq!(popped, 1);
    assert_eq!(track.world.value, 7);
    assert!(
        KeptAnswers::default()
            .take(&registry, invocation)
            .is_some_and(|envelope| envelope.status == Status::Done)
    );
    Ok(())
}

#[test]
fn a_boundary_looks_at_its_queue_once_a_round_not_once_a_call() -> Outcome {
    /// The calls queued before the boundary.
    const CALLS: usize = 8;
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let looked = counted_during(Probe::InboundLook, || {
        track.step(&registry);
    });
    assert_eq!(looked, 1, "looks at the inbound queue with nothing in it");
    let mut source = interface();
    for value in 1..=CALLS {
        queue_set(&registry, &mut source, i64::try_from(value)?)?;
    }
    // One look at the count, the calls popped, one look again: two looks, not one per call.
    let before = counted(Probe::InboundPop);
    let looked = counted_during(Probe::InboundLook, || {
        track.step(&registry);
    });
    assert_eq!(counted(Probe::InboundPop) - before, u64::try_from(CALLS)?);
    assert_eq!(looked, 2, "looks at the inbound queue for {CALLS} calls");
    assert_eq!(track.world.value, i64::try_from(CALLS)?);
    Ok(())
}

#[test]
fn a_boundary_out_of_room_looks_at_its_queue_no_more() -> Outcome {
    let mut values = settings();
    least_queues(&mut values);
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    // The places of the boundary: those of its inbound queue.
    let places = usize::try_from(values.inbound_capacity)?;
    let mut source = interface();
    for value in 1..=places {
        queue_set(&registry, &mut source, i64::try_from(value)?)?;
    }
    // Its room filled by the last pop of the first round: no look after it.
    let before = counted(Probe::InboundPop);
    let looked = counted_during(Probe::InboundLook, || {
        track.step(&registry);
    });
    assert_eq!(counted(Probe::InboundPop) - before, u64::try_from(places)?);
    assert_eq!(looked, 1, "looks at the inbound queue once out of room");
    Ok(())
}

#[test]
fn a_read_finished_for_want_of_room_goes_out_at_the_next_boundary() -> Outcome {
    let mut values = settings();
    least_queues(&mut values);
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let invocation = match registry.call(&mut source, CallRequest::json("demo.get", "{}")) {
        CallTicket::Queued(invocation) => invocation,
        CallTicket::Ready(envelope) => return Err(format!("{envelope:?}").into()),
    };
    // The outbound queue full: node 2 keeps the answer of the read with it.
    while registry.outbound.push(filler()).is_ok() {}
    track.step(&registry);
    let fillers = drain(&registry);
    assert!(
        fillers
            .iter()
            .all(|envelope| envelope.invocation != invocation),
        "the read found room"
    );
    // The next boundary puts it out, popped once, after one look at the count: nothing can
    // enter while it pops.
    let before = counted(Probe::FinishedLook);
    let finished = counted_during(Probe::FinishedPop, || {
        track.step(&registry);
    });
    assert_eq!(finished, 1);
    assert_eq!(
        counted(Probe::FinishedLook) - before,
        1,
        "looks at the reads finished"
    );
    assert!(
        KeptAnswers::default()
            .take(&registry, invocation)
            .is_some_and(|envelope| envelope.status == Status::Done)
    );
    Ok(())
}

/// The step of a boundary whose budget is never spent, whatever stops the thread: an hour.
const UNSPENT_STEP_NS: u64 = 3_600_000_000_000;

#[test]
fn an_idle_boundary_reads_the_clock_once_under_a_budget_and_never_without() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    // Without a limit, no deadline and no call to time: no clock.
    let read = counted_during(Probe::BoundaryClock, || {
        for _ in 0..IDLE_STEPS {
            track.step(&registry);
        }
    });
    assert_eq!(read, 0, "reads of the clock without a limit, nothing to do");
    // Under a budget, its beginning, for the deadline of the reads, once a boundary. A budget no
    // interruption of the thread spends: past it, the second call would wait for the next boundary.
    track.budget = crate::settings::BoundaryBudget::with_defaults(UNSPENT_STEP_NS);
    let read = counted_during(Probe::BoundaryClock, || {
        for _ in 0..IDLE_STEPS {
            track.step(&registry);
        }
    });
    assert_eq!(
        read, IDLE_STEPS,
        "reads of the clock under a budget, nothing to do"
    );
    // Two calls under a budget: the start, then the beginning and the end of each; the end
    // of the first is the instant the second is judged at.
    queue_set(&registry, &mut source, 1)?;
    queue_set(&registry, &mut source, 2)?;
    let read = counted_during(Probe::BoundaryClock, || {
        track.step(&registry);
    });
    assert_eq!(read, 5);
    assert_eq!(track.world.value, 2);
    // Without a limit, no call is timed.
    track.budget = crate::settings::BoundaryBudget {
        budget_permille: 0,
        ..track.budget
    };
    queue_set(&registry, &mut source, 3)?;
    queue_set(&registry, &mut source, 4)?;
    let read = counted_during(Probe::BoundaryClock, || {
        track.step(&registry);
    });
    assert_eq!(read, 0);
    assert_eq!(track.world.value, 4);
    assert_eq!(drain(&registry).len(), 4);
    Ok(())
}

#[test]
fn an_action_dated_ahead_is_not_walked_before_its_step() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut ui = interface();
    let aimed = TickIndex(track.tick + 5);
    let ticket = registry.call(
        &mut ui,
        CallRequest::json("demo.move", "{\"dx\":3}").at(crate::play::DateTarget::Tick(aimed)),
    );
    let CallTicket::Queued(invocation) = ticket else {
        return Err("queued for its step".into());
    };
    let visited = counted_during(Probe::DatedVisit, || {
        while track.tick < aimed.0 {
            track.step(&registry);
        }
    });
    assert_eq!(visited, 0, "the table walked before the step of its action");
    assert_eq!(track.world.value, 0);
    let visited = counted_during(Probe::DatedVisit, || {
        track.step(&registry);
    });
    assert_eq!(visited, 1);
    assert_eq!(track.world.value, 3);
    let applied = KeptAnswers::default()
        .take(&registry, invocation)
        .ok_or("its answer")?;
    assert_eq!(applied.applied_at_tick, Some(aimed));
    // Nothing left: the next steps walk nothing.
    let visited = counted_during(Probe::DatedVisit, || {
        for _ in 0..IDLE_STEPS {
            track.step(&registry);
        }
    });
    assert_eq!(visited, 0);
    Ok(())
}

#[test]
fn the_key_of_each_action_due_is_computed_once() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut ui = interface();
    let mut agent = linked_agent(1);
    let moves = [
        moved(&registry, &mut ui, 1)?,
        moved(&registry, &mut agent, 10)?,
        moved(&registry, &mut ui, 100)?,
    ];
    let computed = counted_during(Probe::OrderKey, || {
        track.step(&registry);
    });
    assert_eq!(computed, 3, "keys computed for three actions due");
    assert_eq!(track.world.value, 111);
    // Applied in the order of their stamps: the order of the record.
    let recorded: Vec<_> = registry
        .calls(TrackId::MAIN)
        .iter()
        .map(|call| call.invocation())
        .collect();
    let mut sorted = moves;
    sorted.sort_by_key(|invocation| (invocation.source, invocation.seq));
    assert_eq!(recorded, sorted);
    Ok(())
}

#[test]
fn an_idle_boundary_looks_up_no_reads_and_writes_no_revision() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    // The first boundary looks at the table of reads once, and publishes the players once.
    track.step(&registry);
    let idle = |track: &mut Track| {
        let looked = counted_during(Probe::ReadsLookup, || {
            let written = counted_during(Probe::RevisionWrite, || {
                for _ in 0..IDLE_STEPS {
                    track.step(&registry);
                }
            });
            assert_eq!(written, 0, "the revision of the players written unchanged");
        });
        assert_eq!(looked, 0, "the table of reads looked up with none ranged");
    };
    idle(&mut track);
    // A read ranged and left with node 2: the next boundary finds it there, the one after
    // finds the table empty, then no boundary looks.
    let mut source = interface();
    let _ = registry.call(&mut source, CallRequest::json("demo.get", "{}"));
    assert_eq!(track.step_leaving_reads(&registry).reads, 1);
    let looked = counted_during(Probe::ReadsLookup, || {
        track.step(&registry);
        track.step(&registry);
    });
    assert_eq!(looked, 2);
    assert_eq!(
        drain(&registry)
            .iter()
            .filter(|envelope| envelope.status == Status::Done)
            .count(),
        1,
        "the read left with node 2 played"
    );
    idle(&mut track);
    // A player added: one write, and the bindings know it at once.
    let _ = registry.call(
        &mut source,
        CallRequest::json("play.player.add", "{\"player\":0}"),
    );
    let written = counted_during(Probe::RevisionWrite, || {
        track.step(&registry);
    });
    assert_eq!(written, 1);
    let bound =
        super::called_at_once(&registry, &mut source, "play.binding.set", "{\"player\":1}")?;
    assert_eq!(bound.status, Status::Done, "{bound:?}");
    idle(&mut track);
    Ok(())
}

/// One pass of node S2 for `main`, on a world lent of its limits.
fn global_pass(registry: &Registry, main: &mut Track) -> BoundaryReport {
    let mut lent = TestWorld::lent(&main.limits);
    let mut waiting = VecDeque::new();
    crate::boundary::apply_global_writes(
        registry,
        crate::boundary::GlobalInput {
            lent: &mut lent,
            steps: &mut main.history,
            tick: TickIndex(main.tick),
            waiting: &mut waiting,
            ids: &mut main.commands.ids,
            record: None,
            budget: None,
        },
    )
}

#[test]
fn node_s2_looks_at_the_head_of_the_global_queue_once_a_pass() -> Outcome {
    let registry = registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    for _ in 0..3 {
        registry.global_queue.push(filler()).map_err(|_| "room")?;
    }
    let popped = counted_during(Probe::GlobalFrontPop, || {
        global_pass(&registry, &mut main);
    });
    assert_eq!(popped, 0, "pops of an empty head of the global queue");
    assert!(registry.global_queue.is_empty());
    // A head held: taken first, once, then the queue.
    registry
        .global_front
        .push(numbered(1, 1))
        .map_err(|_| "room")?;
    registry
        .global_queue
        .push(numbered(1, 2))
        .map_err(|_| "room")?;
    let popped = counted_during(Probe::GlobalFrontPop, || {
        global_pass(&registry, &mut main);
    });
    assert_eq!(popped, 1);
    assert!(registry.global_front.is_empty() && registry.global_queue.is_empty());
    let order: Vec<_> = drain(&registry)
        .iter()
        .filter(|envelope| envelope.invocation.source == crate::ids::SourceId::live(1))
        .map(|envelope| envelope.invocation.seq)
        .collect();
    assert_eq!(order, [1, 2], "the head first");
    Ok(())
}

/// A job started from `source`, run once, then paused: kept aside by the registry.
fn paused_job(
    registry: &Registry,
    runner: &HeldJobs,
    source: &mut CallSource,
) -> Outcome<crate::ids::JobId> {
    let job = super::called_at_once(registry, source, "demo.run", "{}")?
        .job
        .ok_or("a job")?;
    runner.run_once(registry);
    registry.pause_job(job)?;
    runner.run_once(registry);
    Ok(job)
}

/// What the probes of the sleepers counted on this thread while `run` ran: the arrivals taken
/// out of a queue, then the entries taken out of a heap.
fn sleepers_counted(run: impl FnOnce()) -> (u64, u64) {
    let arrivals = counted(Probe::SleeperArrival);
    let popped = counted_during(Probe::SleeperPop, run);
    (counted(Probe::SleeperArrival) - arrivals, popped)
}

/// A registry whose table of jobs has `places` places, all of them for jobs running
/// (`job.finished_kept` at 0), with a runner that keeps its jobs for the test.
fn registry_of_places(places: u32) -> Outcome<(Registry, std::sync::Arc<HeldJobs>)> {
    let mut values = settings();
    values.job_max_running = places;
    values.job_finished_kept = 0;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    assert_eq!(registry.jobs.places().get(), usize::try_from(places)?);
    let runner = held_jobs(&registry);
    Ok((registry, runner))
}

/// The number of the place of `job`.
fn place_of(job: crate::ids::JobId) -> u32 {
    job.raw().index()
}

#[test]
fn a_job_asleep_until_a_step_is_not_touched_before_it() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut other = Track::open(&registry, TrackId::from_raw(1))?;
    let mut source = interface();
    let job = paused_job(&registry, &runner, &mut source)?;
    assert_eq!(runner.held(), 0);
    let aimed = TickIndex(main.tick + 5);
    registry.sleep_until(job, TrackId::MAIN, aimed);
    // Before its step, no boundary touches it, of its track or of another.
    let touched = sleepers_counted(|| {
        while main.tick < aimed.0 {
            main.step(&registry);
            other.step(&registry);
        }
    });
    assert_eq!(
        touched,
        (0, 0),
        "arrivals and entries touched before the step of the one asleep"
    );
    assert_eq!(runner.held(), 0);
    // The boundary of its step takes its arrival and wakes it, once.
    let touched = sleepers_counted(|| {
        main.step(&registry);
    });
    assert_eq!((touched, runner.held()), ((1, 1), 1));
    let touched = sleepers_counted(|| {
        main.step(&registry);
        other.step(&registry);
    });
    assert_eq!(touched, (0, 0));
    Ok(())
}

#[test]
fn a_job_asleep_put_back_keeps_its_step() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut other = Track::open(&registry, TrackId::from_raw(1))?;
    let mut source = interface();
    let [now, later] = [
        paused_job(&registry, &runner, &mut source)?,
        paused_job(&registry, &runner, &mut source)?,
    ];
    assert_eq!(runner.held(), 0);
    // One due now, one a step later: the boundary of now takes both arrivals, wakes the
    // first and keeps the second in its heap.
    let first = main.tick;
    registry.sleep_until(now, TrackId::MAIN, TickIndex(first));
    registry.sleep_until(later, TrackId::MAIN, TickIndex(first + 1));
    main.step(&registry);
    assert_eq!(runner.held(), 1, "the first woken at its step");
    assert_eq!(main.commands.sleepers.len(), 1);
    // A second sleep, later: its key changes, and no boundary wakes it before.
    registry.sleep_until(later, TrackId::MAIN, TickIndex(first + 3));
    for _ in 0..2 {
        main.step(&registry);
        other.step(&registry);
        assert_eq!(runner.held(), 1, "the second woken before its new step");
    }
    main.step(&registry);
    assert_eq!(runner.held(), 2, "the second woken at its new step");
    Ok(())
}

#[test]
fn a_boundary_touches_only_its_sleepers_due() -> Outcome {
    /// The jobs asleep later on each track.
    const LATER: usize = 3;
    /// How many steps later they sleep.
    const AHEAD: u64 = 4;
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut other = Track::open(&registry, TrackId::from_raw(1))?;
    let mut source = interface();
    let now = paused_job(&registry, &runner, &mut source)?;
    registry.sleep_until(now, TrackId::MAIN, TickIndex(main.tick));
    for (on, tick) in [
        (TrackId::MAIN, main.tick),
        (TrackId::from_raw(1), other.tick),
    ] {
        for _ in 0..LATER {
            let job = paused_job(&registry, &runner, &mut source)?;
            registry.sleep_until(job, on, TickIndex(tick + AHEAD));
        }
    }
    // One due: the arrivals of the main track taken once, one entry out of its heap; those of
    // the other track not touched.
    let touched = sleepers_counted(|| {
        main.step(&registry);
    });
    assert_eq!(runner.held(), 1);
    assert_eq!(touched, (u64::try_from(1 + LATER)?, 1));
    // None due until their step: nothing touched.
    for _ in 1..AHEAD {
        let touched = sleepers_counted(|| {
            main.step(&registry);
            other.step(&registry);
        });
        assert_eq!(touched, (0, 0), "sleepers touched before their step");
    }
    other.step(&registry);
    assert_eq!(runner.held(), 1, "woken before their step");
    main.step(&registry);
    assert_eq!(
        runner.held(),
        1 + LATER,
        "those of the main track at their step"
    );
    other.step(&registry);
    assert_eq!(
        runner.held(),
        1 + 2 * LATER,
        "those of the other track at their step"
    );
    Ok(())
}

#[test]
fn a_track_takes_its_sleepers_at_its_opening() -> Outcome {
    /// The jobs asleep on the track not born.
    const LATER: u64 = 3;
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut source = interface();
    let late = TrackId::from_raw(3);
    // Asleep until the steps 1, 2 and 3 of a track not born.
    for step in 1..=LATER {
        let job = paused_job(&registry, &runner, &mut source)?;
        registry.sleep_until(job, late, TickIndex(step));
    }
    let mut track = Track::open(&registry, late)?;
    assert_eq!(
        u64::try_from(track.commands.sleepers.len())?,
        LATER,
        "in its heap"
    );
    track.step(&registry);
    assert_eq!(runner.held(), 0, "woken before their step");
    for step in 1..=LATER {
        track.step(&registry);
        assert_eq!(u64::try_from(runner.held())?, step, "woken at its step");
    }
    Ok(())
}

#[test]
fn a_track_opened_again_keeps_its_sleepers() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let now = paused_job(&registry, &runner, &mut source)?;
    registry.sleep_until(now, TrackId::MAIN, TickIndex(main.tick));
    let later = [3, 4];
    for step in later {
        let job = paused_job(&registry, &runner, &mut source)?;
        registry.sleep_until(job, TrackId::MAIN, TickIndex(step));
    }
    // The boundary of now takes every arrival into its heap; the one woken plays a step and
    // is kept aside again, paused.
    main.step(&registry);
    assert_eq!(runner.run_once(&registry), 1);
    assert_eq!(main.commands.sleepers.len(), later.len());
    // Closed, then opened again from its step 0: its heap made again.
    registry.close_track(TrackId::MAIN);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    assert_eq!(main.commands.sleepers.len(), later.len());
    for (woken, step) in [(0, 0), (0, 1), (0, 2), (1, 3), (2, 4)] {
        assert_eq!(main.tick, step);
        main.step(&registry);
        assert_eq!(runner.held(), woken, "after the step {step}");
    }
    Ok(())
}

#[test]
fn a_job_asleep_until_a_step_of_a_track_not_yet_born_wakes_at_it() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut source = interface();
    let job = paused_job(&registry, &runner, &mut source)?;
    assert_eq!(runner.held(), 0);
    let late = TrackId::from_raw(2);
    registry.sleep_until(job, late, TickIndex(1));
    let mut track = Track::open(&registry, late)?;
    track.step(&registry);
    assert_eq!(runner.held(), 0, "woken before its step");
    track.step(&registry);
    assert_eq!(
        runner.held(),
        1,
        "asleep before its track was born, never woken"
    );
    Ok(())
}

#[test]
fn a_cancelled_sleeper_never_refuses_a_sleep() -> Outcome {
    /// The places of the table of jobs.
    const PLACES: u32 = 4;
    /// How far the cancelled sleep until.
    const FAR: u64 = 1000;
    let (registry, runner) = registry_of_places(PLACES)?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    // Every place asleep until a far step, then cancelled and ended: their arrivals stay
    // in the queue of the track until that step.
    let mut cancelled = Vec::new();
    for _ in 0..PLACES {
        let job = paused_job(&registry, &runner, &mut source)?;
        registry.sleep_until(job, TrackId::MAIN, TickIndex(main.tick + FAR));
        cancelled.push(job);
    }
    for &job in &cancelled {
        assert!(registry.cancel_job(job)?);
    }
    assert_eq!(runner.run_once(&registry), cancelled.len());
    assert_eq!(runner.held(), 0);
    // New jobs in the same places, each asleep until a near step: none taken again for
    // nothing, each woken at its step.
    let first = main.tick + 1;
    let mut asleep = Vec::new();
    for _ in 0..PLACES {
        let job = paused_job(&registry, &runner, &mut source)?;
        assert!(cancelled.iter().any(|&old| place_of(old) == place_of(job)));
        let aimed = first + u64::try_from(asleep.len())?;
        registry.sleep_until(job, TrackId::MAIN, TickIndex(aimed));
        asleep.push(job);
        assert_eq!(runner.run_once(&registry), 0, "a turn for nothing");
    }
    main.step(&registry);
    assert_eq!(runner.held(), 0, "woken before its step");
    for woken in 1..=asleep.len() {
        main.step(&registry);
        assert_eq!(runner.held(), woken, "woken at its step");
    }
    Ok(())
}

#[test]
fn a_job_taking_the_place_of_a_sleeper_being_woken_is_woken() -> Outcome {
    let (registry, runner) = registry_of_places(1)?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let source = std::sync::Mutex::new(interface());
    let first = {
        let mut source = source.lock().map_err(|_| "the source")?;
        paused_job(&registry, &runner, &mut source)?
    };
    let aimed = TickIndex(main.tick + 1);
    registry.sleep_until(first, TrackId::MAIN, aimed);
    // Between the read of the state of the place and the read of its generation, the sleeper
    // is cancelled and ends, and a new job takes its place and sleeps on the same track until
    // the same step, none of its steps played.
    let taken = std::sync::Arc::new(std::sync::Mutex::new(None));
    let hook_taken = std::sync::Arc::clone(&taken);
    let hook_runner = std::sync::Arc::clone(&runner);
    let fired = AtomicBool::new(false);
    let hook: crate::jobs::PlaceHook = Box::new(move |registry, place| {
        if fired.swap(true, Ordering::AcqRel) {
            return;
        }
        assert_eq!(registry.cancel_job(first).ok(), Some(true));
        assert_eq!(hook_runner.run_once(registry), 1);
        let Ok(mut source) = source.lock() else {
            return;
        };
        let job = called_at_once(registry, &mut source, "demo.run", "{}")
            .ok()
            .and_then(|envelope| envelope.job);
        if let Some(job) = job {
            assert_eq!(place_of(job), place, "the same place");
            registry.sleep_until(job, TrackId::MAIN, aimed);
        }
        if let Ok(mut taken) = hook_taken.lock() {
            *taken = job;
        }
    });
    registry
        .jobs
        .between_sleep_and_generation
        .set(hook)
        .map_err(|_| "one hook")?;
    while main.tick <= aimed.0 {
        main.step(&registry);
    }
    let new = taken
        .lock()
        .map_err(|_| "the job taken")?
        .ok_or("the hook ran and a job took the place")?;
    // Woken by this boundary or the next, never later.
    main.step(&registry);
    assert!(registry.jobs.take_wake(new), "the new job never woken");
    Ok(())
}

#[test]
fn a_job_moving_between_tracks_lists_once_per_track() -> Outcome {
    /// The places of the table of jobs.
    const PLACES: u32 = 4;
    let (registry, runner) = registry_of_places(PLACES)?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let other_id = TrackId::from_raw(1);
    let mut other = Track::open(&registry, other_id)?;
    let mut source = interface();
    let job = paused_job(&registry, &runner, &mut source)?;
    let aimed = TickIndex(main.tick + 2);
    // Asleep on one track then the other, more times than there are places, no boundary
    // between: never woken at once.
    for _ in 0..=PLACES {
        for on in [TrackId::MAIN, other_id] {
            registry.sleep_until(job, on, aimed);
            assert!(!registry.jobs.take_wake(job), "a sleep woken at once");
        }
    }
    for on in [TrackId::MAIN, other_id] {
        let inbound = registry.track(on).ok_or("open")?;
        assert_eq!(inbound.sleepers_arrived.len(), 1, "arrivals of the place");
    }
    // Asleep on the other track at last: the main track does not wake it, the other does at
    // its step.
    while main.tick <= aimed.0 {
        main.step(&registry);
    }
    assert!(!registry.jobs.take_wake(job), "woken by a track it left");
    while other.tick < aimed.0 {
        other.step(&registry);
        assert!(!registry.jobs.take_wake(job), "woken before its step");
    }
    other.step(&registry);
    assert_eq!(runner.held(), 1, "woken at the step of its last sleep");
    Ok(())
}

#[test]
fn a_job_woken_otherwise_is_not_woken_again_at_its_old_step() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let now = paused_job(&registry, &runner, &mut source)?;
    let job = paused_job(&registry, &runner, &mut source)?;
    let aimed = TickIndex(main.tick + 3);
    registry.sleep_until(now, TrackId::MAIN, TickIndex(main.tick));
    registry.sleep_until(job, TrackId::MAIN, aimed);
    // The boundary of now takes both arrivals: the job waits in the heap at its step.
    main.step(&registry);
    assert_eq!(main.commands.sleepers.len(), 1);
    // Woken otherwise, it plays a step and does not sleep again.
    assert!(registry.wake_job(job));
    assert!(registry.jobs.take_wake(job));
    assert_eq!(runner.run_once(&registry), 2);
    while main.tick < aimed.0 {
        main.step(&registry);
    }
    let popped = counted_during(Probe::SleeperPop, || {
        main.step(&registry);
    });
    assert_eq!(popped, 1);
    assert!(!registry.jobs.take_wake(job), "woken again at its old step");
    Ok(())
}

#[test]
fn waking_sleepers_allocates_nothing() -> Outcome {
    /// The places of the table of jobs, each a sleeper.
    const PLACES: u32 = 8;
    /// The steps the test runs, past the last sleeper.
    const STEPS: u64 = 10;
    let (registry, runner) = registry_of_places(PLACES)?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    // Warm: the first boundary.
    main.step(&registry);
    let mut asleep = Vec::new();
    for _ in 0..PLACES {
        asleep.push(paused_job(&registry, &runner, &mut source)?);
    }
    // The runner keeps what the boundaries wake without growing.
    runner.reserve(asleep.len());
    // Mixed steps, the first due now; some sleep again once in the heap, later or sooner.
    let first = main.tick;
    for (rank, &job) in asleep.iter().enumerate() {
        let rank = u64::try_from(rank)?;
        registry.sleep_until(job, TrackId::MAIN, TickIndex(first + (rank * 3) % 5));
    }
    let measured = |main: &mut Track| {
        allocations_of!(|| {
            main.step(&registry);
        })
    };
    assert_eq!(measured(&mut main), 0, "the step {first}");
    for (rank, &job) in asleep.iter().enumerate().skip(1).step_by(2) {
        let rank = u64::try_from(rank)?;
        registry.sleep_until(job, TrackId::MAIN, TickIndex(first + 1 + (rank * 7) % 6));
    }
    for _ in 1..STEPS {
        let step = main.tick;
        assert_eq!(measured(&mut main), 0, "the step {step}");
    }
    assert_eq!(runner.held(), asleep.len(), "every sleeper woken");
    Ok(())
}

/// The points of a sleep where the boundary of its track may run whole, in their order.
const POINTS_OF_A_SLEEP: [SleepPoint; 3] = [
    SleepPoint::StateWritten,
    SleepPoint::BitRaised,
    SleepPoint::Deposited,
];

/// The points of a boundary where a sleep on its track may run whole, in their order.
const POINTS_OF_A_BOUNDARY: [SleepPoint; 6] = [
    SleepPoint::StepRead,
    SleepPoint::StepRaised,
    SleepPoint::ArrivalTaken,
    SleepPoint::BitLowered,
    SleepPoint::StateRead,
    SleepPoint::EntrySet,
];

/// Two tracks stepping at once, their boundaries and the sleeps on them interleaved by the
/// test: at each point where one gives way to the other (`SleepPoint`), the sleeper new to its
/// track or listed there already, the sleep is woken by the boundary of its step or by the next,
/// never later, a sleeper of the other track by its own.
#[test]
fn sleepers_of_two_tracks_stepping_at_once_all_wake() -> Outcome {
    for listed in [false, true] {
        for point in POINTS_OF_A_BOUNDARY {
            sleep_met_at(point, Within::Boundary, listed)?;
        }
        for point in POINTS_OF_A_SLEEP {
            sleep_met_at(point, Within::Sleep, listed)?;
        }
    }
    Ok(())
}

/// What the other runs whole within, in a round of `sleep_met_at`.
#[derive(Clone, Copy, Debug)]
enum Within {
    /// The sleep, within the boundary of its step.
    Boundary,
    /// The boundary of its step, within the sleep.
    Sleep,
}

/// One sleep and the boundary of its step met at `point`, one run whole `within` the other,
/// with a round of the other track at the same point. The sleeper is `listed` already in the
/// arrivals of its track, by a sleep until a later step, or new to it.
fn sleep_met_at(point: SleepPoint, within: Within, listed: bool) -> Outcome {
    /// How many steps later the sleeper listed already slept before.
    const LATER: u64 = 100;
    let round = format!("{point:?} of the {within:?}, listed already: {listed}");
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut source = interface();
    let [job, due, beside] = [
        paused_job(&registry, &runner, &mut source)?,
        paused_job(&registry, &runner, &mut source)?,
        paused_job(&registry, &runner, &mut source)?,
    ];
    let other_id = TrackId::from_raw(1);
    let main = Track::open(&registry, TrackId::MAIN)?;
    let other = Track::open(&registry, other_id)?;
    let step = TickIndex(main.tick);
    if listed {
        registry.sleep_until(job, TrackId::MAIN, TickIndex(step.0 + LATER));
    }
    // A sleeper due, so that the boundary of the step takes the arrivals.
    registry.sleep_until(due, TrackId::MAIN, step);
    let main = std::sync::Arc::new(std::sync::Mutex::new(main));
    let other = std::sync::Mutex::new(other);
    let hook_main = std::sync::Arc::clone(&main);
    let met = std::sync::Arc::new(AtomicBool::new(false));
    let hook_met = std::sync::Arc::clone(&met);
    let hook: crate::jobs::SleepPointHook = Box::new(move |registry, reached| {
        if reached != point || hook_met.swap(true, Ordering::AcqRel) {
            return;
        }
        // The other track plays its round here, its sleeper woken at its own step.
        if let Ok(mut other) = other.lock() {
            registry.sleep_until(beside, other_id, TickIndex(other.tick));
            other.step(registry);
        }
        match within {
            Within::Boundary => registry.sleep_until(job, TrackId::MAIN, step),
            Within::Sleep => {
                if let Ok(mut main) = hook_main.lock() {
                    main.step(registry);
                }
            }
        }
    });
    registry
        .jobs
        .at_sleep_point
        .set(hook)
        .map_err(|_| "one hook")?;
    let step_main = || -> Outcome {
        main.lock().map_err(|_| "the track")?.step(&registry);
        Ok(())
    };
    match within {
        Within::Boundary => step_main()?,
        Within::Sleep => registry.sleep_until(job, TrackId::MAIN, step),
    }
    assert!(met.load(Ordering::Acquire), "never met: {round}");
    assert!(
        registry.jobs.take_wake(beside),
        "the sleeper of the other track not woken at its step: {round}"
    );
    assert!(
        registry.jobs.take_wake(due),
        "the sleeper due not woken at its step: {round}"
    );
    // Woken by the boundary it met, or by the next.
    if !registry.jobs.take_wake(job) {
        step_main()?;
        assert!(registry.jobs.take_wake(job), "woken late: {round}");
    }
    // Nothing of the meeting stays: it sleeps again, and is woken at its step alone.
    let again = main.lock().map_err(|_| "the track")?.tick + 1;
    registry.sleep_until(job, TrackId::MAIN, TickIndex(again));
    step_main()?;
    assert!(
        !registry.jobs.take_wake(job),
        "woken before its step: {round}"
    );
    step_main()?;
    assert!(
        registry.jobs.take_wake(job),
        "not woken the next time: {round}"
    );
    Ok(())
}

/// The rounds of the sleeps and boundaries left to threads of their own.
const THREAD_ROUNDS: usize = 25;

/// The sleepers of each track in those rounds.
const THREAD_SLEEPERS: usize = 8;

/// The steps of its track that begin, at least, while the sleepers of a round fall asleep.
const THREAD_STEPS: u64 = 4;

/// The sleeps of two tracks on threads of their own while both tracks step: once they are made, a
/// single boundary more has woken every sleeper. What no meeting placed by a test shows: the orders
/// of memory between real threads. Neither thread of a track waits idle for the other: the one
/// makes sleeps until the other began enough steps (`THREAD_STEPS`), the other steps until the
/// sleeps are made.
#[test]
fn sleeps_on_threads_beside_two_tracks_stepping_all_wake() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut source = interface();
    let mut sides = Vec::new();
    for id in [TrackId::MAIN, TrackId::from_raw(1)] {
        let mut jobs = Vec::new();
        for _ in 0..THREAD_SLEEPERS {
            jobs.push(paused_job(&registry, &runner, &mut source)?);
        }
        sides.push((id, Track::open(&registry, id)?, jobs));
    }
    for round in 0..THREAD_ROUNDS {
        // Per track: the steps begun, counted without an order that would hide a missing one, and
        // whether its thread steps, lowered as that thread ends, by a panic too.
        let stepping = [0, 1].map(|_| (AtomicU64::new(0), AtomicBool::new(true)));
        std::thread::scope(|scope| {
            for ((id, track, jobs), (begun, up)) in sides.iter_mut().zip(&stepping) {
                let (registry, id, jobs) = (&registry, *id, &*jobs);
                let due = TickIndex(track.tick);
                let sleeps = scope.spawn(move || {
                    let first = begun.load(Ordering::Relaxed);
                    loop {
                        for &job in jobs {
                            let _woken_before = registry.jobs.take_wake(job);
                            // Until a step never reached first: a boundary that kept it would
                            // lose the sleep that follows.
                            registry.sleep_until(job, id, TickIndex(u64::MAX - 1));
                            registry.sleep_until(job, id, due);
                        }
                        if begun.load(Ordering::Relaxed) >= first + THREAD_STEPS
                            || !up.load(Ordering::Relaxed)
                        {
                            break;
                        }
                    }
                });
                scope.spawn(move || {
                    let _up = Lift::holding(up);
                    while !sleeps.is_finished() {
                        begun.fetch_add(1, Ordering::Relaxed);
                        track.step(registry);
                    }
                });
            }
        });
        for (id, track, jobs) in &mut sides {
            track.step(&registry);
            for (rank, &job) in jobs.iter().enumerate() {
                assert!(
                    registry.jobs.take_wake(job),
                    "the sleeper {rank} of {id:?} not woken, round {round}"
                );
            }
        }
    }
    Ok(())
}

/// The rounds each sleeper sleeps in the load test.
const LOAD_ROUNDS: usize = 2000;

/// The time past which the load test stops waiting for its sleepers and its rounds: a thread of
/// a track stopped without a panic must not keep it running. It bounds those waits only, not a
/// thread of a track blocked inside `step`, which the end of the test still joins.
const LOAD_TIME_LIMIT: core::time::Duration = core::time::Duration::from_secs(120);

/// What the thread of a track publishes of its steps: the step whose boundary begins, written
/// sequentially consistent just before it is called, and how many steps ended.
struct Steps {
    begins: AtomicU64,
    ended: AtomicU64,
}

/// One round of a sleeper of the load test: `job` asleep until the step its
/// track (`steps`) is at, then waited for while the track steps; woken by the boundary of
/// that step, or of the next one when that boundary may have begun before the sleep, or else
/// why it stopped waiting.
fn sleep_once(
    registry: &Registry,
    job: crate::ids::JobId,
    track: TrackId,
    steps: &Steps,
    load: &Load,
) -> Result<(), LoadEnd> {
    let due = steps.ended.load(Ordering::Acquire);
    registry.sleep_until(job, track, TickIndex(due));
    // A boundary of its step not begun yet reads the lowering of the sleep: it owes the wake;
    // otherwise, the boundary of the step after the one begun does.
    let begun = steps.begins.load(Ordering::SeqCst);
    let owed = if begun < due { due } else { begun + 1 };
    loop {
        // The steps read before the wake: a step ended has woken what it owed.
        let ended = steps.ended.load(Ordering::Acquire);
        if registry.jobs.take_wake(job) {
            return Ok(());
        }
        if ended > owed {
            return Err(LoadEnd::WokenLate);
        }
        load.goes_on()?;
        std::thread::yield_now();
    }
}

/// Why the load test stopped before all its rounds: the first reason raised wins, so that a
/// time out on a loaded machine is never taken for a sleeper woken late.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoadEnd {
    /// A sleeper not woken by the boundary that owed it the wake.
    WokenLate,
    /// The time limit of the test (`LOAD_TIME_LIMIT`), past.
    TimeOut,
    /// A thread of a sleeper or of a track panicked.
    Panic,
    /// A thread of a track stopped stepping.
    TrackStopped,
}

impl core::fmt::Display for LoadEnd {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::WokenLate => write!(f, "a sleeper not woken by the boundary of its step"),
            Self::TimeOut => write!(f, "the time out, {LOAD_TIME_LIMIT:?}"),
            Self::Panic => write!(f, "a thread panicked"),
            Self::TrackStopped => write!(f, "a track stopped stepping"),
        }
    }
}

/// What the threads of the load test share to know whether it goes on.
struct Load {
    /// Why it stopped, the first reason raised.
    end: std::sync::OnceLock<LoadEnd>,
    /// Lowered by a thread of a track that stops, or panics.
    up: [AtomicBool; 2],
    /// The rounds the sleepers met, counted: one per sleeper and round.
    arrived: AtomicUsize,
    /// When the time limit is past.
    deadline: std::time::Instant,
}

impl Load {
    fn new() -> Self {
        Self {
            end: std::sync::OnceLock::new(),
            up: [AtomicBool::new(true), AtomicBool::new(true)],
            arrived: AtomicUsize::new(0),
            deadline: std::time::Instant::now() + LOAD_TIME_LIMIT,
        }
    }

    /// Raises `end`, unless a reason was raised before.
    fn raise(&self, end: LoadEnd) {
        // A reason already raised stays: the first wins.
        let _first = self.end.set(end);
    }

    /// Whether no reason was raised, both tracks step, and the time is not out; else the
    /// reason, raised.
    fn goes_on(&self) -> Result<(), LoadEnd> {
        if let Some(&end) = self.end.get() {
            return Err(end);
        }
        let end = if !self.up.iter().all(|up| up.load(Ordering::Acquire)) {
            LoadEnd::TrackStopped
        } else if std::time::Instant::now() >= self.deadline {
            LoadEnd::TimeOut
        } else {
            return Ok(());
        };
        self.raise(end);
        Err(end)
    }

    /// One of `sleepers` meets the others at `round`: all came while the test goes on, or
    /// else why it stopped. Never waits for one gone: a sleeper that stops raises its reason
    /// first.
    fn meet(&self, round: usize, sleepers: usize) -> Result<(), LoadEnd> {
        self.arrived.fetch_add(1, Ordering::AcqRel);
        let all = sleepers * (round + 1);
        while self.arrived.load(Ordering::Acquire) < all {
            self.goes_on()?;
            std::thread::yield_now();
        }
        Ok(())
    }
}

/// Raises `LoadEnd::Panic` when dropped during a panic: a thread of a sleeper or of a track
/// that panics ends the rounds, and says so.
struct EndOnPanic<'a>(&'a Load);

impl Drop for EndOnPanic<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.raise(LoadEnd::Panic);
        }
    }
}

/// Sleepers of two tracks, one per thread of the machine but those of the tracks, each sleep once
/// a round while both tracks step at once: every one is woken by the boundary of its step, every
/// round. The long run of `sleeps_on_threads_beside_two_tracks_stepping_all_wake`, every thread of
/// the machine taken.
#[test]
#[ignore = "under load, run at rest by name: cargo test -p t3dd_command -- --ignored \
            sleepers_of_two_tracks_stepping_at_once_all_wake_under_load"]
fn sleepers_of_two_tracks_stepping_at_once_all_wake_under_load() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let tracks = [TrackId::MAIN, TrackId::from_raw(1)];
    let mut stepping = [
        Track::open(&registry, tracks[0])?,
        Track::open(&registry, tracks[1])?,
    ];
    let steps = [0, 1].map(|_| Steps {
        begins: AtomicU64::new(0),
        ended: AtomicU64::new(0),
    });
    // The threads of the machine but those of the tracks; at least one per track, as many as the
    // jobs have places for.
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let per_track = (threads.saturating_sub(tracks.len()) / tracks.len())
        .min(registry.jobs.places().get() / tracks.len())
        .max(1);
    let mut source = interface();
    let mut jobs = Vec::new();
    for _ in 0..per_track * tracks.len() {
        jobs.push(paused_job(&registry, &runner, &mut source)?);
    }
    // Every sleeper sleeps once a round, all at once, while both tracks step; the first
    // reason to stop (`LoadEnd`) ends the rounds of all.
    let stop = AtomicBool::new(false);
    let load = Load::new();
    let sleepers = jobs.len();
    std::thread::scope(|scope| {
        // Raised as the scope's body ends, the test failed or not: the tracks stop before the
        // scope waits for them.
        let _stop = Lift::releasing(&stop);
        for ((track, steps), up) in stepping.iter_mut().zip(&steps).zip(&load.up) {
            let (registry, stop, load) = (&registry, &stop, &load);
            scope.spawn(move || {
                // Lowered as the thread of the track ends, by its stop or its panic.
                let _up = Lift::holding(up);
                // Dropped first: a panic is raised before the track is seen stopped.
                let _panic = EndOnPanic(load);
                while !stop.load(Ordering::Acquire) {
                    steps.begins.store(track.tick, Ordering::SeqCst);
                    track.step(registry);
                    steps.ended.store(track.tick, Ordering::Release);
                }
            });
        }
        let threads: Vec<_> = jobs
            .iter()
            .enumerate()
            .map(|(rank, &job)| {
                let on = rank % tracks.len();
                let (registry, steps, load) = (&registry, &steps[on], &load);
                scope.spawn(move || {
                    let _panic = EndOnPanic(load);
                    for round in 0..LOAD_ROUNDS {
                        let met = load.meet(round, sleepers);
                        if let Err(end) =
                            met.and_then(|()| sleep_once(registry, job, tracks[on], steps, load))
                        {
                            load.raise(end);
                            break;
                        }
                    }
                })
            })
            .collect();
        for sleeper in threads {
            if sleeper.join().is_err() {
                load.raise(LoadEnd::Panic);
            }
        }
    });
    let end = load.end.get();
    assert!(
        end.is_none(),
        "the load test stopped before its last round: {}",
        end.map_or_else(String::new, ToString::to_string)
    );
    Ok(())
}

#[test]
fn the_commands_a_system_sends_of_one_kind_in_a_row_look_up_their_command_once() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let tick = TickIndex(track.tick);
    let mut sink =
        track
            .commands
            .sent_calls(&registry, tick, TrackId::MAIN, &mut track.history, None);
    let mut set = ValueResult::default();
    let mut send_set = |sink: &mut crate::boundary::SentCalls<'_>, world: &mut TestWorld| {
        crate::boundary::run_sent_erased(&DEMO_SET, &ValueArgs { value: 3 }, &mut set, world, sink);
    };
    let looked = counted_during(Probe::DeclLookup, || {
        for _ in 0..4 {
            send_set(&mut sink, &mut track.world);
        }
    });
    assert_eq!(looked, 1, "lookups of one kind sent four times in a row");
    // Another kind looks up its own, and the first again after it.
    let looked = counted_during(Probe::DeclLookup, || {
        let mut moved = crate::commands::NoResult::default();
        crate::boundary::run_sent_erased(
            &DEMO_MOVE,
            &MoveArgs { dx: 1 },
            &mut moved,
            &mut track.world,
            &mut sink,
        );
        send_set(&mut sink, &mut track.world);
    });
    assert_eq!(looked, 2);
    assert_eq!(track.world.value, 3);
    // Each recorded with its own command.
    let set = registry.find("demo.set").ok_or("demo.set")?.0;
    let moved = registry.find("demo.move").ok_or("demo.move")?.0;
    let recorded: Vec<u32> = registry
        .calls(TrackId::MAIN)
        .iter()
        .filter(|call| call.tick == tick.0)
        .map(|call| call.command)
        .collect();
    assert_eq!(recorded, [set, set, set, set, moved, set]);
    Ok(())
}

#[test]
fn reads_left_with_node_2_take_the_deadline_of_a_boundary_with_nothing_else() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    track.budget = crate::settings::BoundaryBudget::with_defaults(STEP_NS);
    let budget_ns = track.budget.budget_ns().ok_or("a budget with a limit")?;
    let mut source = interface();
    let _ = registry.call(&mut source, CallRequest::json("demo.get", "{}"));
    // Node 2 plays nothing: the read stays in the table.
    assert_eq!(track.step_leaving_reads(&registry).reads, 1);
    // The next boundary has nothing else to do; the read still waits, under its deadline.
    let before = registry.clock.now().0;
    let report = track.step_leaving_reads(&registry);
    let after = registry.clock.now().0;
    assert_eq!(report.reads, 0);
    let deadline = report.reads_deadline.0;
    assert!(
        (before + budget_ns..=after + budget_ns).contains(&deadline),
        "{before} + {budget_ns} <= {deadline} <= {after} + {budget_ns}"
    );
    Ok(())
}

#[test]
fn the_record_and_the_answer_of_a_call_count_in_the_budget() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    // Each read of the clock by the boundary a step later: its start, the beginning of the
    // first call, its end, then the instant the second is judged at, after the record and
    // the answer of the first. A budget of two steps and a half: the end of the application
    // of the first is under it, the read after its record and its answer past it.
    let step = crate::boundary::BOUNDARY_CLOCK_TEST_STEP_NS;
    track.budget = crate::settings::BoundaryBudget {
        budget_permille: 1000,
        step_ns: step * 5 / 2,
        ..track.budget
    };
    let mut source = interface();
    queue_set(&registry, &mut source, 1)?;
    queue_set(&registry, &mut source, 2)?;
    registry
        .boundary_clock_advance
        .store(step, Ordering::Relaxed);
    let report = track.step(&registry);
    assert_eq!(report.applied, 1);
    assert_eq!(report.deferred_by_budget, 1, "the second waits");
    assert_eq!(track.world.value, 1);
    assert_eq!(registry.counters.slow_commands.load(Ordering::Relaxed), 0);
    // Its read goes to the end of the queue, the second held before it: no look more at its end.
    let looked = counted_during(Probe::LeftLook, || {
        track.step(&registry);
    });
    assert_eq!(looked, 0, "the queue was read to its end");
    assert_eq!(track.world.value, 2);
    Ok(())
}

/// A hook that applies each change of players here, the clock of the boundary pushed by
/// `advance_ns` while it is asked: a hook whose time is long.
struct SlowChangeHook<'a> {
    registry: &'a Registry,
    advance_ns: u64,
    asked: u32,
}

impl crate::play::BoundaryHook for SlowChangeHook<'_> {
    fn before_input(
        &mut self,
        _stamp: &crate::play::PlayStamp,
        _command: crate::decl::CommandId,
    ) -> Result<(), CommandError> {
        Ok(())
    }

    fn after_input(
        &mut self,
        _stamp: &crate::play::PlayStamp,
        _command: crate::decl::CommandId,
        _args: &dyn crate::decl::PlayArgs,
    ) {
    }

    fn player_change(
        &mut self,
        _call: crate::ids::InvocationId,
        _change: &crate::play::PlayerChange,
    ) -> Result<crate::play::ChangeRoute, CommandError> {
        self.asked += 1;
        self.registry
            .boundary_clock_advance
            .fetch_add(self.advance_ns, Ordering::Relaxed);
        Ok(crate::play::ChangeRoute::Here)
    }
}

/// Queues `play.player.add`: its invocation.
fn queue_add_player(
    registry: &Registry,
    source: &mut CallSource,
) -> Outcome<crate::ids::InvocationId> {
    match registry.call(source, CallRequest::json("play.player.add", "{}")) {
        CallTicket::Queued(invocation) => Ok(invocation),
        CallTicket::Ready(_) => Err("a change of players waits for a boundary".into()),
    }
}

/// Runs one boundary of `track` with `hook`, which applies `calls` calls: the reads of the clock.
fn clock_reads_of(
    registry: &Registry,
    track: &mut Track,
    calls: u32,
    hook: Option<&mut dyn crate::play::BoundaryHook>,
) -> Outcome<u64> {
    let mut report = None;
    let read = counted_during(Probe::BoundaryClock, || {
        report = Some(track.step_with(registry, hook));
    });
    assert_eq!(report.ok_or("a boundary ran")?.applied, calls);
    Ok(read)
}

/// The answer of `invocation`, the one taken out now.
fn answered_to(
    registry: &Registry,
    invocation: crate::ids::InvocationId,
) -> Outcome<Box<Envelope>> {
    KeptAnswers::default()
        .take(registry, invocation)
        .ok_or_else(|| "the change of players is answered".into())
}

/// The budget spent by the hook of a change of players after a slice of a long undo leaves the
/// change first at the next boundary, the undo behind it. Fault posed: the turn given only when
/// the budget is found spent before the hook → the undo first at each boundary, and the change
/// waits for its end.
#[test]
fn a_change_of_players_a_long_hook_leaves_goes_before_the_next_slice() -> Outcome {
    let registry = registry()?;
    let mut source = interface();
    let (mut track, _undo, [held, _]) = super::lot::long_undo_begun(&registry, &mut source)?;
    let step = crate::boundary::BOUNDARY_CLOCK_TEST_STEP_NS;
    track.budget = crate::settings::BoundaryBudget {
        budget_permille: 1000,
        step_ns: step * 5,
        ..track.budget
    };
    let mut hook = SlowChangeHook {
        registry: &registry,
        advance_ns: step * 10,
        asked: 0,
    };
    let change = queue_add_player(&registry, &mut source)?;
    let report = track.step_with(&registry, Some(&mut hook));
    assert_eq!((report.applied, report.deferred_by_budget), (1, 1));
    track.step_with(&registry, Some(&mut hook));
    assert_eq!(hook.asked, 2);
    let added = answered_to(&registry, change)?;
    assert_eq!(added.status, Status::Done, "{added:?}");
    assert!(track.history.is_sliced(held), "the undo goes on");
    Ok(())
}

#[test]
fn the_time_of_the_hook_of_a_change_of_players_is_not_the_call_s() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    // A budget of three steps of the test clock: a call timed from after the hook takes one
    // step; timed from before it, the advance the hook gives too.
    let step = crate::boundary::BOUNDARY_CLOCK_TEST_STEP_NS;
    track.budget = crate::settings::BoundaryBudget {
        budget_permille: 1000,
        step_ns: step * 3,
        ..track.budget
    };
    let mut source = interface();
    // Without a hook, the change of players is judged at the end of the call before it.
    queue_set(&registry, &mut source, 1)?;
    let second = queue_add_player(&registry, &mut source)?;
    clock_reads_of(&registry, &mut track, 2, None)?;
    let added = answered_to(&registry, second)?;
    assert_eq!(added.status, Status::Done, "{added:?}");
    // Alone, without a hook: the reads of a boundary of one call.
    let alone = queue_add_player(&registry, &mut source)?;
    let unhooked = clock_reads_of(&registry, &mut track, 1, None)?;
    let added = answered_to(&registry, alone)?;
    assert_eq!(added.status, Status::Done, "{added:?}");
    // A hook that takes ten steps: the call is timed from after it.
    let mut hook = SlowChangeHook {
        registry: &registry,
        advance_ns: step * 10,
        asked: 0,
    };
    queue_set(&registry, &mut source, 2)?;
    let invocation = queue_add_player(&registry, &mut source)?;
    // After another call, the budget the hook spent leaves the change to the next boundary,
    // counted, its call nowhere applied.
    let report = track.step_with(&registry, Some(&mut hook));
    assert_eq!((report.applied, report.deferred_by_budget), (1, 1));
    assert_eq!(
        registry.counters.deferred_by_budget.load(Ordering::Relaxed),
        1
    );
    // The first of the next boundary, it applies whatever the time of the hook, asked again.
    let hooked = clock_reads_of(&registry, &mut track, 1, Some(&mut hook))?;
    let added = answered_to(&registry, invocation)?;
    assert_eq!(hook.asked, 2);
    assert_eq!(added.status, Status::Done, "{added:?}");
    assert!(
        !added
            .warnings
            .codes()
            .contains(&crate::codes::SLOW_AT_BOUNDARY),
        "the time of the hook counted for the call: {added:?}"
    );
    assert_eq!(registry.counters.slow_commands.load(Ordering::Relaxed), 0);
    assert_eq!(hooked, unhooked, "one read at its start, after the hook");
    Ok(())
}

#[test]
fn a_lot_without_a_step_never_wakes_a_job_asleep_until_the_step_to_open() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let job = paused_job(&registry, &runner, &mut source)?;
    // Before the first step too.
    registry.sleep_until(job, TrackId::MAIN, TickIndex(main.tick));
    main.lot_without_step(&registry);
    assert_eq!(
        runner.held(),
        0,
        "woken by a lot without a step before the first"
    );
    main.step(&registry);
    assert_eq!(runner.held(), 1, "woken at the opening of the first step");
    let job = paused_job(&registry, &runner, &mut source)?;
    let held = runner.held();
    registry.sleep_until(job, TrackId::MAIN, TickIndex(main.tick));
    // A lot without a step reaches only the step before: nothing due, no turn for nothing.
    main.lot_without_step(&registry);
    main.lot_without_step(&registry);
    assert_eq!(runner.held(), held, "woken by a lot without a step");
    // The lot that opens the step wakes it, once.
    main.step(&registry);
    assert_eq!(runner.held(), held + 1, "woken at the opening of its step");
    Ok(())
}

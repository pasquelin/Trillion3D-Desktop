//! A boundary with nothing to do does nothing for it: no pop of an empty queue, no read of the
//! clock, no walk of a table; and what comes is still taken at its step.

use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use super::*;
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};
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
) -> Result<crate::ids::InvocationId, Box<dyn std::error::Error>> {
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
    let mut track = Track::open(&registry, MAIN)?;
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
        drain(&registry)
            .iter()
            .any(|envelope| envelope.invocation == invocation && envelope.status == Status::Done)
    );
    Ok(())
}

#[test]
fn a_boundary_looks_at_its_queue_once_a_round_not_once_a_call() -> Outcome {
    /// The calls queued before the boundary.
    const CALLS: usize = 8;
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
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
    let mut track = Track::open(&registry, MAIN)?;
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
    let mut track = Track::open(&registry, MAIN)?;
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
        drain(&registry)
            .iter()
            .any(|envelope| envelope.invocation == invocation && envelope.status == Status::Done)
    );
    Ok(())
}

#[test]
fn an_idle_boundary_reads_the_clock_once_under_a_budget_and_never_without() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    let mut source = interface();
    // Without a limit, no deadline and no call to time: no clock.
    let read = counted_during(Probe::BoundaryClock, || {
        for _ in 0..IDLE_STEPS {
            track.step(&registry);
        }
    });
    assert_eq!(read, 0, "reads of the clock without a limit, nothing to do");
    // Under a budget, its beginning, for the deadline of the reads, once a boundary.
    track.budget = crate::settings::BoundaryBudget::with_defaults(STEP_NS);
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
    let mut track = Track::open(&registry, MAIN)?;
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
    let applied = drain(&registry);
    let applied = applied
        .iter()
        .find(|envelope| envelope.invocation == invocation)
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
    let mut track = Track::open(&registry, MAIN)?;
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
        .calls(MAIN)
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
    let mut track = Track::open(&registry, MAIN)?;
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
    let bound = registry
        .call(
            &mut source,
            CallRequest::json("play.binding.set", "{\"player\":1}"),
        )
        .ready()
        .ok_or("now")?;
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
    let mut main = Track::open(&registry, MAIN)?;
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

/// A runner that keeps the jobs of `registry` for the test to run.
fn recording_runner(registry: &Registry) -> std::sync::Arc<RecordingRunner> {
    let runner = std::sync::Arc::new(RecordingRunner::default());
    registry.set_runner(Box::new(SharedRunner(std::sync::Arc::clone(&runner))));
    runner
}

/// The jobs `runner` holds.
fn held(runner: &RecordingRunner) -> usize {
    runner.jobs.lock().map_or(0, |jobs| jobs.len())
}

/// A job started from `source`, run once, then paused: kept aside by the registry.
fn paused_job(
    registry: &Registry,
    runner: &RecordingRunner,
    source: &mut CallSource,
) -> Result<crate::ids::JobId, Box<dyn std::error::Error>> {
    let job = registry
        .call(source, CallRequest::json("demo.run", "{}"))
        .ready()
        .and_then(|envelope| envelope.job)
        .ok_or("a job")?;
    runner.run_once(registry);
    registry.pause_job(job)?;
    runner.run_once(registry);
    Ok(job)
}

#[test]
fn a_job_asleep_until_a_step_is_not_touched_before_it() -> Outcome {
    let registry = registry()?;
    let runner = recording_runner(&registry);
    let mut main = Track::open(&registry, MAIN)?;
    let mut other = Track::open(&registry, TrackId::from_raw(1))?;
    let mut source = interface();
    let job = paused_job(&registry, &runner, &mut source)?;
    assert_eq!(held(&runner), 0);
    // The first boundary of a track walks once, for those asleep before it was born.
    main.step(&registry);
    other.step(&registry);
    let aimed = TickIndex(main.tick + 5);
    assert!(registry.sleep_until(job, MAIN, aimed));
    // Before its step, no boundary touches it, of its track or of another.
    let popped = counted_during(Probe::SleeperPop, || {
        while main.tick < aimed.0 {
            main.step(&registry);
            other.step(&registry);
        }
    });
    assert_eq!(
        popped, 0,
        "sleepers walked before the step of the one asleep"
    );
    assert_eq!(held(&runner), 0);
    // The boundary of its step wakes it, once.
    let popped = counted_during(Probe::SleeperPop, || {
        main.step(&registry);
    });
    assert_eq!((popped, held(&runner)), (1, 1));
    let popped = counted_during(Probe::SleeperPop, || {
        main.step(&registry);
        other.step(&registry);
    });
    assert_eq!(popped, 0);
    Ok(())
}

#[test]
fn a_job_asleep_put_back_keeps_its_step() -> Outcome {
    let registry = registry()?;
    let runner = recording_runner(&registry);
    let mut main = Track::open(&registry, MAIN)?;
    let mut other = Track::open(&registry, TrackId::from_raw(1))?;
    let mut source = interface();
    let asleep = [
        paused_job(&registry, &runner, &mut source)?,
        paused_job(&registry, &runner, &mut source)?,
    ];
    assert_eq!(held(&runner), 0);
    // Two asleep on the main track, one due now, one two steps later: the walk that wakes
    // the first puts the second back, whose step must hold; a walk of another track too.
    assert!(registry.sleep_until(asleep[0], MAIN, TickIndex(main.tick)));
    assert!(registry.sleep_until(asleep[1], MAIN, TickIndex(main.tick + 2)));
    main.step(&registry);
    assert_eq!(held(&runner), 1, "the first woken at its step");
    other.step(&registry);
    main.step(&registry);
    assert_eq!(held(&runner), 1, "the second woken before its step");
    main.step(&registry);
    assert_eq!(held(&runner), 2, "the second woken at its step");
    Ok(())
}

#[test]
fn a_walk_lowers_the_step_of_each_track_once_whatever_it_puts_back() -> Outcome {
    /// The jobs asleep later on each track.
    const LATER: usize = 3;
    /// How many steps later they sleep.
    const AHEAD: u64 = 4;
    let registry = registry()?;
    let runner = recording_runner(&registry);
    let mut main = Track::open(&registry, MAIN)?;
    let mut other = Track::open(&registry, TrackId::from_raw(1))?;
    // Their first boundaries, which walk once.
    main.step(&registry);
    other.step(&registry);
    let mut source = interface();
    let now = paused_job(&registry, &runner, &mut source)?;
    assert!(registry.sleep_until(now, MAIN, TickIndex(main.tick)));
    for (on, tick) in [(MAIN, main.tick), (TrackId::from_raw(1), other.tick)] {
        for _ in 0..LATER {
            let job = paused_job(&registry, &runner, &mut source)?;
            assert!(registry.sleep_until(job, on, TickIndex(tick + AHEAD)));
        }
    }
    // The walk wakes one and puts back the others: one lowering for those of the main track,
    // one for the row of the other track, not one per entry.
    let lowered = counted_during(Probe::SleepersLower, || {
        main.step(&registry);
    });
    assert_eq!(held(&runner), 1);
    assert_eq!(
        lowered, 2,
        "lowerings of the steps of the sleepers put back"
    );
    // The steps lowered hold: each woken at its step, none before (the other track has not
    // stepped yet since they slept).
    for _ in 1..AHEAD {
        main.step(&registry);
        other.step(&registry);
    }
    other.step(&registry);
    assert_eq!(held(&runner), 1, "woken before their step");
    main.step(&registry);
    assert_eq!(
        held(&runner),
        1 + LATER,
        "those of the main track at their step"
    );
    other.step(&registry);
    assert_eq!(
        held(&runner),
        1 + 2 * LATER,
        "those of the other track at their step"
    );
    Ok(())
}

#[test]
fn a_walk_looks_up_a_track_not_born_once_a_run() -> Outcome {
    /// The jobs asleep on the track not born.
    const LATER: usize = 3;
    let registry = registry()?;
    let runner = recording_runner(&registry);
    let mut main = Track::open(&registry, MAIN)?;
    main.step(&registry);
    let mut source = interface();
    let now = paused_job(&registry, &runner, &mut source)?;
    assert!(registry.sleep_until(now, MAIN, TickIndex(main.tick)));
    let late = TrackId::from_raw(3);
    for _ in 0..LATER {
        let job = paused_job(&registry, &runner, &mut source)?;
        assert!(registry.sleep_until(job, late, TickIndex(1)));
    }
    // The walk of the main track wakes its own and puts back the run of the track not born:
    // one lookup for the run, not one per entry.
    let looked = counted_during(Probe::SleepersTrackLookup, || {
        main.step(&registry);
    });
    assert_eq!(held(&runner), 1);
    assert_eq!(looked, 1, "lookups of the track not born");
    // Born, it wakes them at their step, none before.
    let mut track = Track::open(&registry, late)?;
    track.step(&registry);
    assert_eq!(held(&runner), 1, "woken before their step");
    track.step(&registry);
    assert_eq!(held(&runner), 1 + LATER);
    Ok(())
}

#[test]
fn a_job_asleep_until_a_step_of_a_track_not_yet_born_wakes_at_it() -> Outcome {
    let registry = registry()?;
    let runner = recording_runner(&registry);
    let mut source = interface();
    let job = paused_job(&registry, &runner, &mut source)?;
    assert_eq!(held(&runner), 0);
    let late = TrackId::from_raw(2);
    assert!(registry.sleep_until(job, late, TickIndex(1)));
    let mut track = Track::open(&registry, late)?;
    track.step(&registry);
    assert_eq!(held(&runner), 0, "woken before its step");
    track.step(&registry);
    assert_eq!(
        held(&runner),
        1,
        "asleep before its track was born, never woken"
    );
    Ok(())
}

/// How hard a load test of sleepers of two tracks (`sleepers_of_two_tracks_wake`) pushes.
#[derive(Clone, Copy)]
struct LoadPlan {
    /// The rounds each sleeper sleeps.
    rounds: usize,
    /// The sleepers of each track; `None`: the threads of the machine but those of the tracks.
    per_track: Option<usize>,
    /// The time past which the test stops waiting for its sleepers and its rounds: a thread of
    /// a track stopped without a panic must not keep it running. It bounds those waits only,
    /// not a thread of a track blocked inside `step`, which the end of the test still joins.
    time_limit: core::time::Duration,
}

/// The load test of the ordinary suite: a guard against a sleeper lost, the same on every
/// machine, a tenth of a second at rest, a second or two on a loaded machine. Its time limit
/// stops a blocked run only, far past that.
const SHORT_LOAD: LoadPlan = LoadPlan {
    rounds: 1500,
    per_track: Some(2),
    time_limit: core::time::Duration::from_secs(60),
};

/// The load test run at rest by its name: every thread of the machine a sleeper, many rounds.
const LONG_LOAD: LoadPlan = LoadPlan {
    rounds: 2000,
    per_track: None,
    time_limit: core::time::Duration::from_secs(120),
};

/// The steps each track takes, while the step of the sleepers of its track stays past its
/// own, before a sleeper of that test calls itself lost. Waiting is not losing: two tracks
/// whose walks each hold an entry of the other across its walk, then lower its step again,
/// can pass each other for many steps before one finds its own (the proof of
/// `Registry::wake_sleepers`); each time, the step comes back to the sleeper's. Lost is the
/// step past its own for good. Both tracks count: a thread of the other track held aside
/// while it holds the entry lets this one step alone.
const WAKE_WITHIN_STEPS: u64 = 4096;

/// One round of a sleeper of `sleepers_of_two_tracks_wake`: `job` asleep until the step its
/// track (`own`, the steps it ended) is at, then waited for while the tracks step (`other`,
/// the steps the other ended); whether it was woken before both took `WAKE_WITHIN_STEPS` with
/// the step of its track past its own all along, or else why it stopped waiting.
fn sleep_once(
    registry: &Registry,
    job: crate::ids::JobId,
    track: TrackId,
    [own, other]: [&AtomicU64; 2],
    load: &Load,
) -> Result<(), LoadEnd> {
    let due = own.load(Ordering::Acquire);
    let Some(inbound) = registry.track(track) else {
        return Err(LoadEnd::TrackNotFound);
    };
    if !registry.sleep_until(job, track, TickIndex(due)) {
        return Err(LoadEnd::SleepersFull);
    }
    // Since when the step of its track was last seen past its own, on each track.
    let (mut own_from, mut other_from) = (due, other.load(Ordering::Acquire));
    loop {
        // The steps read before the wake: a step ended has woken what it owed.
        let (own_now, other_now) = (own.load(Ordering::Acquire), other.load(Ordering::Acquire));
        if registry.jobs.take_wake(job) {
            return Ok(());
        }
        if inbound.sleepers_due.load(Ordering::SeqCst) <= due {
            // A walk owes it: the waiting starts again.
            (own_from, other_from) = (own_now, other_now);
        } else if own_now >= own_from + WAKE_WITHIN_STEPS
            && other_now >= other_from + WAKE_WITHIN_STEPS
        {
            return Err(LoadEnd::NotWoken);
        }
        load.goes_on()?;
        std::thread::yield_now();
    }
}

/// Why the load test stopped before all its rounds: the first reason raised wins, so that a
/// time out on a loaded machine is never taken for a sleeper lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoadEnd {
    /// A sleeper not woken while both tracks took `WAKE_WITHIN_STEPS` steps.
    NotWoken,
    /// The time limit of the plan (`LoadPlan::time_limit`), past.
    TimeOut(core::time::Duration),
    /// A thread of a sleeper or of a track panicked.
    Panic,
    /// A thread of a track stopped stepping.
    TrackStopped,
    /// The track of a sleeper not found.
    TrackNotFound,
    /// The table of sleepers full: a sleeper refused.
    SleepersFull,
}

impl core::fmt::Display for LoadEnd {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotWoken => write!(
                f,
                "a sleeper not woken while both tracks took {WAKE_WITHIN_STEPS} steps"
            ),
            Self::TimeOut(limit) => write!(f, "the time out, {limit:?}"),
            Self::Panic => write!(f, "a thread panicked"),
            Self::TrackStopped => write!(f, "a track stopped stepping"),
            Self::TrackNotFound => write!(f, "the track of a sleeper not found"),
            Self::SleepersFull => write!(f, "a sleeper refused: the table of sleepers full"),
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
    /// The time limit of the plan, and when it is past.
    time_limit: core::time::Duration,
    deadline: std::time::Instant,
}

impl Load {
    fn new(time_limit: core::time::Duration) -> Self {
        Self {
            end: std::sync::OnceLock::new(),
            up: [AtomicBool::new(true), AtomicBool::new(true)],
            arrived: AtomicUsize::new(0),
            time_limit,
            deadline: std::time::Instant::now() + time_limit,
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
            LoadEnd::TimeOut(self.time_limit)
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

/// Lowers a flag of a track when dropped: its thread stops, or panics.
struct Stepping<'a>(&'a AtomicBool);

impl Drop for Stepping<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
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

#[test]
fn sleepers_of_two_tracks_stepping_at_once_all_wake() -> Outcome {
    sleepers_of_two_tracks_wake(SHORT_LOAD)
}

#[test]
#[ignore = "under load, run at rest by name: cargo test -p t3dd_command -- --ignored \
            sleepers_of_two_tracks_stepping_at_once_all_wake_under_load"]
fn sleepers_of_two_tracks_stepping_at_once_all_wake_under_load() -> Outcome {
    sleepers_of_two_tracks_wake(LONG_LOAD)
}

/// Sleepers of two tracks, as many as `plan` says, each sleep once a round while both tracks
/// step at once: every one is woken, every round.
fn sleepers_of_two_tracks_wake(plan: LoadPlan) -> Outcome {
    let registry = registry()?;
    let runner = recording_runner(&registry);
    let tracks = [MAIN, TrackId::from_raw(1)];
    let mut stepping = [
        Track::open(&registry, tracks[0])?,
        Track::open(&registry, tracks[1])?,
    ];
    // Their first boundaries, which walk once.
    for track in &mut stepping {
        track.step(&registry);
    }
    let steps = [
        AtomicU64::new(stepping[0].tick),
        AtomicU64::new(stepping[1].tick),
    ];
    // The sleepers the plan asks for, or the threads of the machine but those of the tracks;
    // at least one per track, as many as the jobs have places for.
    let per_track = plan
        .per_track
        .unwrap_or_else(|| {
            let threads = std::thread::available_parallelism().map_or(1, usize::from);
            threads.saturating_sub(tracks.len()) / tracks.len()
        })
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
    let load = Load::new(plan.time_limit);
    let sleepers = jobs.len();
    std::thread::scope(|scope| {
        for ((track, done), up) in stepping.iter_mut().zip(&steps).zip(&load.up) {
            let (registry, stop, load) = (&registry, &stop, &load);
            scope.spawn(move || {
                let _up = Stepping(up);
                // Dropped first: a panic is raised before the track is seen stopped.
                let _panic = EndOnPanic(load);
                while !stop.load(Ordering::Acquire) {
                    track.step(registry);
                    done.store(track.tick, Ordering::Release);
                }
            });
        }
        let threads: Vec<_> = jobs
            .iter()
            .enumerate()
            .map(|(rank, &job)| {
                let on = rank % tracks.len();
                let (registry, steps, load) = (&registry, &steps, &load);
                scope.spawn(move || {
                    let _panic = EndOnPanic(load);
                    for round in 0..plan.rounds {
                        let done = [&steps[on], &steps[1 - on]];
                        let met = load.meet(round, sleepers);
                        if let Err(end) =
                            met.and_then(|()| sleep_once(registry, job, tracks[on], done, load))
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
        stop.store(true, Ordering::Release);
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
    let mut track = Track::open(&registry, MAIN)?;
    let tick = TickIndex(track.tick);
    let mut sink = track
        .commands
        .sent_calls(&registry, tick, MAIN, &mut track.history);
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
        .calls(MAIN)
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
    let mut track = Track::open(&registry, MAIN)?;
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

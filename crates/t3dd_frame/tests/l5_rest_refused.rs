//! A drain at rest whose next drain the queue refuses wakes the loop (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
//! §3.10): the loop goes through its arming again and
//! drains at its next cycle, so that no record stays unwritten for want of a wake. One program
//! of its own, and one test: the waker of the log, the observer of its records and the reserve
//! of tasks filled here are the process's.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler and the conductor"
)]
mod l2_common;
#[expect(
    dead_code,
    reason = "the helpers of the programs of the rest, shared whole: this program does not count the wakes"
)]
mod l5_common;

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;
use t3dd_base::test_support::{Lift, TEST_RUN_LIMIT, TEST_WAIT_LIMIT, until_within};

use t3dd_frame::conductor::{ConductorDrive, FrameSettings};
use t3dd_frame::idle::drains_refused;
use t3dd_journal::{JournalEntry, JournalGap, RecordObserver, any_ring_pending, journal};
use t3dd_tasks::{Band, Choice, Count, TaskContext, TaskKind, TaskPayload};

use l2_common::{Rig, config, wait_for, within};
use l5_common::{CountedWakes, drain_everything, give_waker};

/// The reserve of tasks of fixed payload of the scheduler of the test: the fewest it takes,
/// filled by the test.
const FIXED_SLOTS: u32 = 64;

/// The places of each global queue: more than the reserve, so that the reserve is full first.
const QUEUE_SLOTS: u32 = 4 * FIXED_SLOTS;

/// The text of the record whose drain writes another one, after its cut.
const TRIGGER: &str = "the record the drain answers";

/// The tasks that hold a place of the reserve may end, one each.
static TOKENS: AtomicU32 = AtomicU32::new(0);
/// Every task that holds a place ends.
static ALL_RELEASED: AtomicBool = AtomicBool::new(false);
/// The tasks that held a place and ended.
static ENDED: AtomicU32 = AtomicU32::new(0);
/// The drain answered the trigger.
static ANSWERED: AtomicBool = AtomicBool::new(false);
/// No ring held a record any more once a drain was refused.
static DRAINED: AtomicBool = AtomicBool::new(false);
/// The count of refused drains the last thread that wakes the loop was made for.
static HELPED_AT: AtomicU64 = AtomicU64::new(0);

/// Holds its place in the reserve of tasks until a token or the release of all lets it end: the
/// release of all is raised by the guard of the test (`Lift`) as it falls, whatever way the test
/// ends. A place is held across several waits of the test in a row (a place let go, the rings
/// drained, the loop run until the refusal): at most the bound of a whole test, as a last resort,
/// never by itself before the test saw what it must.
fn hold(_: &TaskContext<'_>, _: TaskPayload) {
    let released = until_within(TEST_RUN_LIMIT, core::time::Duration::ZERO, &mut || {
        ALL_RELEASED.load(Ordering::Acquire)
            || TOKENS
                .try_update(Ordering::AcqRel, Ordering::Acquire, |left| {
                    left.checked_sub(1)
                })
                .is_ok()
    });
    assert!(released, "never released");
    ENDED.fetch_add(1, Ordering::AcqRel);
}

/// The task that holds a place.
static HOLD: TaskKind = TaskKind {
    name: "l5.hold",
    run: hold,
};

/// The observer of the records, called by the drain: at the trigger, it writes a record from
/// the drain's own thread, after the cut of that drain, which stays pending once it ends.
struct AfterTheCut;

impl RecordObserver for AfterTheCut {
    fn record(&self, entry: &JournalEntry<'_>) {
        let mut message = String::new();
        if entry.write_message(&mut message).is_ok()
            && message.contains(TRIGGER)
            && !ANSWERED.swap(true, Ordering::AcqRel)
        {
            journal!(info, "test.rest", "written by the drain, after its cut");
        }
    }

    fn gap(&self, _: &JournalGap) {}
}

/// The test wrote the trigger.
const TRIGGERED: u8 = 1;
/// A drain was refused since: every place of the reserve is let go.
const RELEASED: u8 = 2;

#[test]
fn a_refused_rest_drain_wakes_the_loop() {
    within(|| {
        let mut scheduler = config(2, None);
        scheduler.fixed_task_slots = Count::Set(FIXED_SLOTS);
        scheduler.global_queue_slots = Count::Set(QUEUE_SLOTS);
        // The places are held in the bands of a frame, by its workers: the worker of service
        // stays free for the drains.
        scheduler.service_helps_frame = Choice::Off;
        let mut rig = Rig::with(&scheduler, &FrameSettings::default(), ConductorDrive::Owned);
        let _released = Lift::releasing(&ALL_RELEASED);
        let wakes = CountedWakes::new(Some(rig.conductor.wake_handle().to_waker()));
        let _waker = give_waker(&wakes);
        assert!(t3dd_journal::set_record_observer(Box::new(AfterTheCut)).is_ok());
        t3dd_journal::set_record_subscribers(1);
        // No track: the loop rests, sleeps without a deadline, and a drain of its own that the
        // queue refuses waits for the next wake.
        // Every place of the reserve held, then one let go: the next drain posted takes it,
        // and the drain it posts in turn is refused.
        let mut held = 0_u32;
        while rig
            .scheduler
            .spawn_fixed(&HOLD, TaskPayload::default(), Band::Frame)
            .is_ok()
        {
            held += 1;
            assert!(held <= FIXED_SLOTS, "the reserve never filled");
        }
        TOKENS.store(1, Ordering::Release);
        wait_for("a place let go", || ENDED.load(Ordering::Acquire) == 1);
        drain_everything(Instant::now(), TEST_WAIT_LIMIT);
        let refused_before = drains_refused();
        let deadlines_before = rig.conductor.status().tally.wakes_at_deadline;
        let phase = Arc::new(AtomicU8::new(0));
        let seen = Arc::clone(&phase);
        rig.run_until(TEST_WAIT_LIMIT, move || {
            match seen.load(Ordering::Acquire) {
                0 => {
                    journal!(info, "test.rest", "{}", TRIGGER);
                    seen.store(TRIGGERED, Ordering::Release);
                    false
                }
                TRIGGERED => {
                    if drains_refused() > refused_before {
                        ALL_RELEASED.store(true, Ordering::Release);
                        seen.store(RELEASED, Ordering::Release);
                    }
                    false
                }
                // The record the refused drain left is drained by the loop, which it woke. Woken
                // while the reserve was still full, the loop's own drain was refused too, and the
                // loop waits for a wake, the wake of the log armed before that refusal was counted:
                // a thread made for each refusal counted since the last one writes into its new
                // ring and wakes it; a look after a drain sees the rings drained, and makes none.
                _ => {
                    let refused = drains_refused();
                    if refused > refused_before + 1
                        && HELPED_AT.fetch_max(refused, Ordering::AcqRel) < refused
                    {
                        let _ = std::thread::spawn(|| {
                            journal!(info, "test.rest", "a record of a thread of its own");
                        })
                        .join();
                    }
                    let drained = !any_ring_pending();
                    DRAINED.fetch_or(drained, Ordering::AcqRel);
                    drained
                }
            }
        });
        assert!(ANSWERED.load(Ordering::Acquire), "the drain never answered");
        assert_eq!(
            phase.load(Ordering::Acquire),
            RELEASED,
            "no drain was refused"
        );
        assert!(
            DRAINED.load(Ordering::Acquire),
            "a record stayed unwritten: the refused drain did not wake the loop"
        );
        // Out of its rest by the refusal, never by a deadline: it had none.
        assert_eq!(
            rig.conductor.status().tally.wakes_at_deadline,
            deadlines_before,
            "the loop woke at a deadline"
        );
    });
}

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
use t3dd_journal::{JournalEntry, JournalGap, RecordObserver, journal};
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

/// The text of the record the drain answers with: written after its cut, it waits for the next
/// drain.
const ANSWER: &str = "written by the drain, after its cut";

/// The tasks that hold a place of the reserve may end, one each.
static TOKENS: AtomicU32 = AtomicU32::new(0);
/// Every task that holds a place ends.
static ALL_RELEASED: AtomicBool = AtomicBool::new(false);
/// The tasks that held a place and ended.
static ENDED: AtomicU32 = AtomicU32::new(0);
/// The drain answered the trigger.
static ANSWERED: AtomicBool = AtomicBool::new(false);
/// A drain took the answer. Said by the observer of the records, never read off the marks of the
/// rings (`any_ring_pending`): the end of a thread marks its ring too, and wakes nobody, so that a
/// thread the test made to wake the loop, ending after the last drain, leaves its empty ring
/// marked for ever.
static ANSWER_DRAINED: AtomicBool = AtomicBool::new(false);
/// The refused drains the test already acted on.
static REFUSED_SEEN: AtomicU64 = AtomicU64::new(0);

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
/// the drain's own thread, after the cut of that drain, which stays pending once it ends; at
/// that record, it says that a drain took it.
struct AfterTheCut;

impl RecordObserver for AfterTheCut {
    fn record(&self, entry: &JournalEntry<'_>) {
        let mut message = String::new();
        if entry.write_message(&mut message).is_err() {
            return;
        }
        if message.contains(TRIGGER) && !ANSWERED.swap(true, Ordering::AcqRel) {
            journal!(info, "test.rest", "{}", ANSWER);
        } else if message.contains(ANSWER) {
            ANSWER_DRAINED.store(true, Ordering::Release);
        }
    }

    fn gap(&self, _: &JournalGap) {}
}

/// Wakes the loop as the log does, by the first record of a new ring: that of a thread of its
/// own.
fn wake_by_a_record() {
    let _ = std::thread::spawn(|| {
        journal!(info, "test.rest", "a record of a thread of its own");
    })
    .join();
}

/// The test wrote the trigger.
const TRIGGERED: u8 = 1;
/// A drain answered and a refusal was counted, its next one's unless the loop's own came first:
/// every place of the reserve is let go.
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
        REFUSED_SEEN.store(drains_refused(), Ordering::Release);
        let deadlines_before = rig.conductor.status().tally.wakes_at_deadline;
        let phase = Arc::new(AtomicU8::new(0));
        let seen = Arc::clone(&phase);
        rig.run_until(TEST_WAIT_LIMIT, move || {
            let refused = drains_refused();
            let refused_seen = REFUSED_SEEN.load(Ordering::Acquire);
            match seen.load(Ordering::Acquire) {
                0 => {
                    journal!(info, "test.rest", "{}", TRIGGER);
                    seen.store(TRIGGERED, Ordering::Release);
                    false
                }
                TRIGGERED => {
                    if refused > refused_seen {
                        // One refusal at a look: one of the loop counted since, behind the
                        // drain's, is answered at the next.
                        REFUSED_SEEN.store(refused_seen + 1, Ordering::Release);
                        if ANSWERED.load(Ordering::Acquire) {
                            ALL_RELEASED.store(true, Ordering::Release);
                            seen.store(RELEASED, Ordering::Release);
                        } else {
                            // Refused to the loop, before any drain: the task that ended had not
                            // given its place back yet. The loop waits for a wake.
                            wake_by_a_record();
                        }
                    }
                    false
                }
                // The record the refused drain left is drained by the loop, which it woke. Woken
                // while the reserve was still full, the loop's own drain was refused too, and the
                // loop waits for a wake, the wake of the log armed before that refusal was counted:
                // one record for each refusal counted since wakes it.
                _ => {
                    if refused > refused_seen {
                        REFUSED_SEEN.store(refused, Ordering::Release);
                        wake_by_a_record();
                    }
                    ANSWER_DRAINED.load(Ordering::Acquire)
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
            ANSWER_DRAINED.load(Ordering::Acquire),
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

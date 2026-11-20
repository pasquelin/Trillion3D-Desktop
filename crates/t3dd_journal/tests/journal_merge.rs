//! The order of the journal across threads: in each of 8 pairs of threads, the first writes
//! a record then raises a flag, the second waits for the flag then writes its own. The second
//! instant is never lower than the first, and the history never puts the second first unless
//! both instants are equal.
//!
//! One test in its own process: it sets the observer of the records.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use t3dd_base::{ArgValue, HostProfile};
use t3dd_journal::{
    JournalEntry, JournalGap, JournalSettingsValues, RecordObserver, apply_journal_settings, drain,
    journal, register_current_thread, set_record_observer, set_record_subscribers,
};

/// The longest any wait of this test lasts: past it the test fails instead of hanging.
const DEADLINE: Duration = Duration::from_secs(120);

/// The budget of the rings, fixed for this test: every ring whole on any machine.
const RINGS_BUDGET_BYTES: u64 = 256 << 20;

/// Fixes the budget of the rings before any ring exists.
fn fix_the_budget() {
    let values = JournalSettingsValues {
        rings_max_bytes: RINGS_BUDGET_BYTES,
        ..JournalSettingsValues::with_rules(0, HostProfile::Development)
    };
    assert_eq!(
        apply_journal_settings(&values).rings_max_bytes,
        RINGS_BUDGET_BYTES
    );
}

/// The pairs of threads, and the rounds of each.
const PAIRS: usize = 8;
const ROUNDS: u64 = 100_000;

/// How far ahead of what the service delivered a pair may run: well within its rings.
const AHEAD: u64 = 256;

/// No instant read yet.
const UNSEEN: u64 = u64::MAX;

/// What the history showed of one pair, in its order.
struct PairSeen {
    /// The instant of the first record of each round, once seen.
    first: Vec<u64>,
    /// The instant of a second record seen before its first, by round.
    second_early: Vec<u64>,
}

/// What the observer found.
struct Seen {
    pairs: Vec<PairSeen>,
    /// A second record stored before its first, at a different instant.
    out_of_order: u64,
    /// A second record whose instant is lower than its first's.
    instant_back: u64,
    /// Seconds checked against their first.
    checked: u64,
}

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

/// The rounds of each pair whose second record the service delivered.
static DELIVERED: [AtomicU64; PAIRS] = [const { AtomicU64::new(0) }; PAIRS];
static GAPS: AtomicU64 = AtomicU64::new(0);

/// Checks the order of each pair, record by record, as the history stores them.
struct OrderCheck;

impl RecordObserver for OrderCheck {
    fn record(&self, entry: &JournalEntry<'_>) {
        if entry.channel() != Some("test.merge") {
            return;
        }
        let args = entry.message_args();
        let mut values = args.view().values().filter_map(|value| match value {
            ArgValue::Unsigned(value) => Some(value),
            _ => None,
        });
        let (Some(pair), Some(round), Some(second)) = (values.next(), values.next(), values.next())
        else {
            return;
        };
        let (Ok(pair), Ok(round)) = (usize::try_from(pair), usize::try_from(round)) else {
            return;
        };
        let instant = entry.instant().0;
        let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(seen) = seen.as_mut() else {
            return;
        };
        let state = &mut seen.pairs[pair];
        if second == 0 {
            state.first[round] = instant;
            let early = state.second_early[round];
            if early != UNSEEN {
                // The second came first: only an equal instant allows it.
                if early != instant {
                    seen.out_of_order += 1;
                }
                if early < instant {
                    seen.instant_back += 1;
                }
                seen.checked += 1;
            }
        } else {
            let first = state.first[round];
            if first == UNSEEN {
                state.second_early[round] = instant;
            } else {
                if instant < first {
                    seen.instant_back += 1;
                }
                seen.checked += 1;
            }
            DELIVERED[pair].fetch_max(round as u64 + 1, Ordering::Relaxed);
        }
    }

    fn gap(&self, _gap: &JournalGap) {
        GAPS.fetch_add(1, Ordering::Relaxed);
    }
}

/// Waits until `flag` reads `value`; fails past the deadline.
fn wait_for(flag: &AtomicU64, value: u64) {
    let started = Instant::now();
    let mut spins = 0_u32;
    while flag.load(Ordering::Acquire) != value {
        assert!(started.elapsed() < DEADLINE, "the flag never read {value}");
        spins += 1;
        if spins.is_multiple_of(64) {
            std::thread::yield_now();
        } else {
            core::hint::spin_loop();
        }
    }
}

#[test]
fn journal_merge_keeps_cross_thread_order() {
    let rounds = usize::try_from(ROUNDS).unwrap_or(usize::MAX);
    *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(Seen {
        pairs: (0..PAIRS)
            .map(|_| PairSeen {
                first: vec![UNSEEN; rounds],
                second_early: vec![UNSEEN; rounds],
            })
            .collect(),
        out_of_order: 0,
        instant_back: 0,
        checked: 0,
    });
    fix_the_budget();
    assert!(set_record_observer(Box::new(OrderCheck)).is_ok());
    set_record_subscribers(1);
    let flags: [AtomicU64; PAIRS] = [const { AtomicU64::new(0) }; PAIRS];
    let draining = AtomicBool::new(true);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while draining.load(Ordering::Acquire) {
                drain();
            }
        });
        let mut pairs = Vec::new();
        for pair in 0..PAIRS {
            let flag = &flags[pair];
            let pair_number = pair as u64;
            pairs.push(scope.spawn(move || {
                assert!(register_current_thread().is_ok());
                for round in 0..ROUNDS {
                    // The first of the pair never runs far ahead of the service.
                    let started = Instant::now();
                    while DELIVERED[pair].load(Ordering::Relaxed) + AHEAD < round {
                        assert!(started.elapsed() < DEADLINE, "the service stopped");
                        std::thread::yield_now();
                    }
                    journal!(info, "test.merge", "{} {} {}", pair_number, round, 0_u64);
                    flag.store(2 * round + 1, Ordering::Release);
                    wait_for(flag, 2 * round + 2);
                }
            }));
            pairs.push(scope.spawn(move || {
                assert!(register_current_thread().is_ok());
                for round in 0..ROUNDS {
                    wait_for(flag, 2 * round + 1);
                    journal!(info, "test.merge", "{} {} {}", pair_number, round, 1_u64);
                    flag.store(2 * round + 2, Ordering::Release);
                }
            }));
        }
        // Every writer is joined and the drain stopped before any check: a failed writer
        // fails the test, never hangs it.
        let joined = pairs.into_iter().all(|writer| writer.join().is_ok());
        let started = Instant::now();
        while joined
            && started.elapsed() < DEADLINE
            && (0..PAIRS).any(|pair| DELIVERED[pair].load(Ordering::Relaxed) < ROUNDS)
        {
            std::thread::yield_now();
        }
        draining.store(false, Ordering::Release);
        assert!(joined, "a writer failed");
    });
    let seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(seen) = seen.as_ref() else {
        panic!("the observer kept nothing");
    };
    assert_eq!(GAPS.load(Ordering::Relaxed), 0, "records were lost");
    assert_eq!(
        seen.instant_back, 0,
        "a second instant lower than its first"
    );
    assert_eq!(
        seen.out_of_order, 0,
        "a second record stored before its first"
    );
    assert_eq!(seen.checked, PAIRS as u64 * ROUNDS);
}

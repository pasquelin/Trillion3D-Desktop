//! The models of the protocol of the priming tasks (§3.11), explored by the model checker
//! (`loom`) as the protocols of rest and of the timers are. Each calls the code the engine runs
//! — the operations of the word of a departure, the birth of a participant, the announce of an
//! enlistment, the word of a case — over the model checker's atomics; the content of a case is
//! a word of the model, written only while the protocol says no reader takes it.

use loom::sync::Arc;
use loom::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use loom::thread;

use crate::atomics::{Explored, checker, phase_of};
use crate::participant::{
    ASKED_TO_LEAVE, DEPARTURE_BITS, LEAVING, PRIMING_ASKED, STAYING, ask_priming_in,
    ask_to_leave_in, decide_to_leave_in, departure_of, keep_in, take_priming_request_in,
};
use crate::priming::{CaseWords, FAILED, Look, announce, take_place};

/// The word of the departure of one worker, and what its look did.
struct Departure {
    word: AtomicU32,
    /// The worker took a request of priming off: it plays.
    taken: AtomicBool,
}

/// A request of priming and the departures of a worker — asked to leave, kept by a growth, its
/// decision at its look, its request taken off as it plays — in every order: no request is lost
/// (taken off by the worker, or still posed), and the departure is the one its own operations
/// give, never changed by the request nor by its taking off.
#[test]
fn a_priming_request_survives_a_departure() {
    checker().check(|| {
        let departure = Arc::new(Departure {
            word: AtomicU32::new(STAYING),
            taken: AtomicBool::new(false),
        });
        let growth = {
            let departure = Arc::clone(&departure);
            thread::spawn(move || {
                let asked = ask_to_leave_in::<Explored>(&departure.word);
                (asked, keep_in::<Explored>(&departure.word))
            })
        };
        let enlister = {
            let departure = Arc::clone(&departure);
            thread::spawn(move || ask_priming_in::<Explored>(&departure.word))
        };
        // The worker's look: the word read once, whole, then decided on.
        let seen = departure.word.load(Ordering::Acquire);
        let decided =
            departure_of(seen) != STAYING && decide_to_leave_in::<Explored>(&departure.word);
        if seen & PRIMING_ASKED != 0 && take_priming_request_in::<Explored>(&departure.word) {
            departure.taken.store(true, Ordering::Relaxed);
        }
        let (asked, kept) = growth.join().unwrap_or((false, false));
        assert!(enlister.join().is_ok());
        let last = departure.word.load(Ordering::Acquire);
        assert!(
            last & PRIMING_ASKED != 0 || departure.taken.load(Ordering::Relaxed),
            "a request of priming was lost"
        );
        assert!(asked, "a worker that stays is always asked");
        assert!(!(decided && kept), "a worker both kept and gone");
        let expected = if decided {
            LEAVING
        } else if kept {
            STAYING
        } else {
            ASKED_TO_LEAVE
        };
        assert_eq!(
            last & DEPARTURE_BITS,
            expected,
            "the departure was changed by the request"
        );
    });
}

/// What the place of one worker and the table share in the model of a birth.
struct Birth {
    /// The number published.
    published: AtomicU64,
    /// The word of the departure of the place.
    departure: AtomicU32,
    /// The number played kept by the place: a worker gone left the enlistment 1 played.
    played: AtomicU64,
    /// Whether a worker occupies the place.
    occupied: AtomicBool,
    /// The enlister posed the request on the place.
    asked: AtomicBool,
    /// How far the new worker played.
    played_through: AtomicU64,
}

/// The enlistment of the model.
const ENLISTED: u64 = 2;

/// A worker born on a free place — its last occupant left the enlistment 1 played — while the
/// enlistment 2 is published: the birth takes its place (number played to zero, occupant, a
/// barrier, the number published read), the enlister publishes, poses a barrier, reads the
/// occupant and asks it. The worker plays the enlistment before its first task, or the enlister
/// asked it; and a reading of the state (occupant, then number played) never counts the new
/// worker with the number its place kept from the one gone.
#[test]
fn a_worker_born_during_an_enlistment_plays_first_or_is_counted_pending() {
    checker().check(|| {
        let birth = Arc::new(Birth {
            published: AtomicU64::new(ENLISTED - 1),
            departure: AtomicU32::new(STAYING),
            played: AtomicU64::new(ENLISTED - 1),
            occupied: AtomicBool::new(false),
            asked: AtomicBool::new(false),
            played_through: AtomicU64::new(0),
        });
        let enlister = {
            let birth = Arc::clone(&birth);
            thread::spawn(move || {
                birth.published.store(ENLISTED, Ordering::Release);
                announce::<Explored>(
                    [&birth.departure]
                        .into_iter()
                        .filter(|_| birth.occupied.load(Ordering::Acquire)),
                );
                birth.asked.store(
                    birth.departure.load(Ordering::Acquire) & PRIMING_ASKED != 0,
                    Ordering::Relaxed,
                );
            })
        };
        let worker = {
            let birth = Arc::clone(&birth);
            thread::spawn(move || {
                let born = take_place::<Explored>(
                    &birth.played,
                    || {
                        birth.departure.store(STAYING, Ordering::Release);
                        birth.occupied.store(true, Ordering::Release);
                    },
                    &birth.published,
                );
                if born > 0 {
                    birth.played_through.store(born, Ordering::Relaxed);
                    birth.played.store(born, Ordering::Release);
                }
                born
            })
        };
        // A reading of the state of the enlistment 1, that the worker gone played: the
        // occupant, then its number played.
        if birth.occupied.load(Ordering::Acquire) {
            let counted_played = birth.played.load(Ordering::Acquire) >= 1;
            assert!(
                !counted_played || birth.played_through.load(Ordering::Relaxed) >= 1,
                "a worker counted as having played what it did not"
            );
        }
        let born = worker.join().unwrap_or(0);
        assert!(enlister.join().is_ok());
        assert!(
            born >= ENLISTED || birth.asked.load(Ordering::Relaxed),
            "a worker born during the enlistment neither played it first nor was asked"
        );
    });
}

/// A worker already there takes its request off, then reads the number published, while an
/// enlister publishes the enlistment 2, poses a barrier and asks it — its bit still posed from
/// the enlistment 1: the worker reads the enlistment 2, or its request stays posed for its next
/// look. The enlister writes the bit even when it is posed, so that the taking off that reads
/// that write reads the number published before it.
#[test]
fn a_request_posed_while_one_is_taken_off_is_never_lost() {
    checker().check(|| {
        let birth = Arc::new(Birth {
            published: AtomicU64::new(ENLISTED - 1),
            departure: AtomicU32::new(STAYING | PRIMING_ASKED),
            played: AtomicU64::new(ENLISTED - 2),
            occupied: AtomicBool::new(true),
            asked: AtomicBool::new(false),
            played_through: AtomicU64::new(0),
        });
        let enlister = {
            let birth = Arc::clone(&birth);
            thread::spawn(move || {
                birth.published.store(ENLISTED, Ordering::Release);
                announce::<Explored>([&birth.departure].into_iter());
            })
        };
        if take_priming_request_in::<Explored>(&birth.departure) {
            birth
                .played_through
                .store(birth.published.load(Ordering::Acquire), Ordering::Relaxed);
        }
        assert!(enlister.join().is_ok());
        assert!(
            birth.played_through.load(Ordering::Relaxed) >= ENLISTED
                || birth.departure.load(Ordering::Acquire) & PRIMING_ASKED != 0,
            "a request posed while one was taken off was lost"
        );
    });
}

/// One case and its content, in the models of the word of a case. The content is read with
/// `Acquire` and written with `Release`, as the cell of the engine is borrowed and given back.
struct Case {
    words: CaseWords<Explored>,
    /// The number of the enlistment whose content the case holds, plus `FAULTED` once its fault
    /// is written in it.
    content: AtomicU64,
    /// The borrows of the content, as the cell of the engine counts them: the read borrows, and
    /// `WRITER` while it is written for a new enlistment.
    borrows: AtomicU64,
}

/// The mark of a writer in the borrows of the content.
const WRITER: u64 = 1 << 63;

/// The mark of a fault written in the content of a case.
const FAULTED: u64 = 1 << 32;

impl Case {
    /// A case holding the live enlistment 1.
    fn live() -> Arc<Self> {
        let case = Self {
            words: CaseWords::new(),
            content: AtomicU64::new(0),
            borrows: AtomicU64::new(0),
        };
        assert!(case.words.claim(1));
        case.content.store(1, Ordering::Release);
        case.words.publish(1);
        Arc::new(case)
    }

    /// A reader's look at the enlistment 1: the content it copied when live.
    fn look(&self) -> Look<u64> {
        self.words
            .look(1, || Some(self.content.load(Ordering::Acquire)))
    }

    /// Notes a play of the enlistment 1 under a read borrow of the content, a writer waited
    /// out, as `note_under_borrow` does.
    fn note_play(&self) {
        loop {
            if self.borrows.fetch_add(1, Ordering::Acquire) & WRITER == 0 {
                let _first_over = self.words.note_play(1, 1, 0, true);
                self.borrows.fetch_sub(1, Ordering::Release);
                return;
            }
            self.borrows.fetch_sub(1, Ordering::Release);
            thread::yield_now();
        }
    }

    /// Takes the case again for the enlistment `number`: its content written once the read
    /// borrows are given back, then published.
    fn take_again(&self, number: u64) {
        assert!(self.words.claim(number));
        while self
            .borrows
            .compare_exchange(0, WRITER, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            thread::yield_now();
        }
        self.content.store(number, Ordering::Release);
        self.borrows.fetch_sub(WRITER, Ordering::Release);
        self.words.publish(number);
    }

    /// The task of the enlistment 1 failed: its fault written in its content, during `failing`.
    fn fail(&self) -> bool {
        self.fail_and(|| {})
    }

    /// The same, `also` run after the fault written, still during `failing`.
    fn fail_and(&self, also: impl FnOnce()) -> bool {
        self.words.fail(1, || {
            let held = self.content.load(Ordering::Acquire);
            self.content.store(held | FAULTED, Ordering::Release);
            also();
        })
    }
}

/// The pump tells a live case played everywhere while its task fails on a late thread: the
/// fault is still to tell after both — reopened by the pump or by the failer, once — and the
/// count of the ends untold holds it, one; a pump that sees the case failed sees it counted, or
/// told. With a withdrawal racing them too (a module turned off, or the stop): the count comes
/// back to zero, the case is free, and nothing is left to tell.
#[test]
fn a_fault_after_played_is_told_too() {
    checker().check(|| fault_after_played(false));
    checker().check(|| fault_after_played(true));
}

/// The model of `a_fault_after_played_is_told_too`, its enlistment `withdrawn` meanwhile or not.
fn fault_after_played(withdrawn: bool) {
    let case = Case::live();
    let untold = Arc::new(AtomicU32::new(1));
    let pump = {
        let (case, untold) = (Arc::clone(&case), Arc::clone(&untold));
        thread::spawn(move || {
            if case.words.tell_played(1) {
                untold.fetch_sub(1, Ordering::AcqRel);
                case.words.reopen_if_failed(1, &untold);
            }
            if phase_of(case.words.seen()) == FAILED {
                assert!(
                    untold.load(Ordering::Acquire) >= 1 || case.words.is_told(1, FAILED),
                    "a fault seen failed before it was counted"
                );
            }
        })
    };
    let withdrawal = withdrawn.then(|| {
        let (case, untold) = (Arc::clone(&case), Arc::clone(&untold));
        thread::spawn(move || {
            if case.words.retire(1) {
                untold.fetch_sub(1, Ordering::AcqRel);
            }
        })
    });
    let _kept = case.fail_and(|| case.words.reopen_while_failing(1, &untold));
    assert!(pump.join().is_ok());
    if let Some(withdrawal) = withdrawal {
        assert!(withdrawal.join().is_ok());
        assert_eq!(
            untold.load(Ordering::Acquire),
            0,
            "a count left after the withdrawal"
        );
        assert_eq!(
            case.words.tell_last(1),
            None,
            "an end left to tell after the withdrawal"
        );
        assert!(
            case.words.claim(2),
            "the case left taken after the withdrawal"
        );
        return;
    }
    assert!(
        !case.words.is_told(1, phase_of(case.words.seen())),
        "a fault after played left untold"
    );
    assert_eq!(
        untold.load(Ordering::Acquire),
        1,
        "the fault not counted once"
    );
    assert_eq!(
        case.words.tell_last(1),
        Some(true),
        "the fault told without its count"
    );
}

/// The word of a case moves by number and phase: (a) a reader that copied the enlistment 1
/// fails it while the enlistment is withdrawn and its case taken again by the enlistment 2 —
/// the fault never lands on the enlistment 2, nor the duration of its play, and a reader never
/// plays the content of another enlistment as its own; (b) two readers play a live case while
/// a third fails it — nothing writes the content while it is live, so each reader that saw it
/// live played it, once, and the fault is written once, for the enlistment 1.
#[test]
fn the_case_word_never_fails_another_enlistment() {
    checker().check(|| {
        let case = Case::live();
        let reader = {
            let case = Arc::clone(&case);
            thread::spawn(move || {
                let look = case.look();
                if let Look::Live(content) = look {
                    assert_eq!(content, 1, "a reader played a content not its enlistment's");
                    case.note_play();
                    let _kept = case.fail();
                }
            })
        };
        let _untold = case.words.retire(1);
        case.take_again(2);
        assert!(reader.join().is_ok());
        assert_eq!(
            case.words
                .look(2, || Some(case.content.load(Ordering::Acquire))),
            Look::Live(2),
            "the enlistment 2 was failed, or lost its content"
        );
        assert_eq!(
            case.words.longest(),
            None,
            "a play of the enlistment 1 kept for the enlistment 2"
        );
    });
    checker().check(|| {
        let case = Case::live();
        let players: Vec<_> = (0..2)
            .map(|place| {
                let case = Arc::clone(&case);
                thread::spawn(move || match case.look() {
                    Look::Live(content) => {
                        case.words.note_play(1, 1, place, false);
                        content
                    }
                    Look::Gone | Look::Unreadable => 0,
                })
            })
            .collect();
        let kept = case.fail();
        assert!(kept, "the one fault of a live case is kept");
        let mut any_played = false;
        for player in players {
            let content = player.join().unwrap_or(u64::MAX);
            assert!(
                content <= 1,
                "a reader played a content written while the case was live"
            );
            any_played |= content == 1;
        }
        assert_eq!(
            case.words.longest().is_some(),
            any_played,
            "a play noted that was not made, or one made and not noted"
        );
        assert_eq!(case.content.load(Ordering::Acquire), 1 | FAULTED);
        assert!(!case.fail(), "a second fault was kept");
    });
}

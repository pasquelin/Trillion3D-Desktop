//! A model of the retirement of the bodies replaced (§3.7), explored by the model checker
//! (`loom`), as the end of a node is in `model`. It runs the engine's own moves, over the
//! checker's atomics (`crate::atomics`): the announcement of a rest (`announce`), its look at
//! the list after a strong fence (`rest_posts`), the flag raised by an installation
//! (`raise_posted`) and lowered by an exchange once per task, at its start (`lower_posted`),
//! the second look of the task once its bodies are put back (`round_again`), and whether a rest kept
//! a body from the task (`held_back`). The list is a word of
//! the model: a bit per installation whose body is listed; the task looks at its count first,
//! as the engine reads the length of the list, then takes every body out and puts back those
//! a participant still holds. Every post counts a token waiting, and a task takes one: two
//! never wait at once, which the list of resumes that keeps a token refused relies on. What
//! the protocol did before — no second look, no fences, the flag lowered by a plain write or at
//! every turn — is a reconstruction, written here and named so, kept to show the checker finds
//! each fault.
//!
//! The play: the body of installation 1 is listed and its task posted; two participants
//! behind it rest, one installation lists the body of installation 2, and the task runs, all
//! at once; the thread of the second rest then tries once to take a token waiting and plays
//! its task, so that two tasks may run at once, the second during a turn that comes again of
//! the first. Then, as the engine does, each participant still behind rests (woken by the task,
//! or at its next work), and every task posted runs. Every participant is then clean of every
//! installation: no body may be left in the list, and no two tokens ever wait at once. What
//! the play takes as given, and does not check: every participant behind rests again (the
//! wakes of the task are not played), every post is taken, and the tasks posted during the
//! play but the one taken run after it, one at a time. A second play takes a place again: a
//! newcomer announces the last installation (`announce_taken`) before it borrows a cell, and
//! the task never frees the graph it read there.
//!
//! What it proves, and what it does not. The checker joins to each `SeqCst` fence the whole
//! causality of the fences before it: stronger than the rule of the language. A play that
//! passes thus proves, alone, nothing that rests on the fences of the protocol — the rest that
//! announces against the task that puts a body back: for that, the proof written by hand with
//! the rules of the language alone, above the protocol in `table`, is what holds. It proves what
//! does not rest on that strength: the exchanges of the flag, the count of the tokens and
//! their bound, the turn that comes again, the place taken, which needs no fence. And every
//! interleaving it plays is one the language allows: a fault it finds is real, and each rule
//! taken out is found at fault.

use loom::sync::Arc;
use loom::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use loom::thread;

use super::table::{
    HOLDS_NONE, announce, announce_taken, held_back, lower_posted, raise_posted, rest_posts,
    round_again,
};
use crate::atomics::{Explored, checker};

/// The participants of the play.
const PARTICIPANTS: usize = 2;

/// Which moves of the protocol the play keeps: all of them in the engine.
#[derive(Clone, Copy)]
struct Rules {
    /// The task looks at the announcements again once its bodies are put back.
    second_look: bool,
    /// The rest and the task put a strong fence between their write and their read.
    fences: bool,
    /// The task lowers its flag by an exchange.
    exchange: bool,
    /// The task lowers its flag at every turn, not once at its start.
    lower_each_turn: bool,
    /// The first participant, up to date, empties its cache at its rest: it announces that it holds
    /// no graph.
    empties: bool,
    /// The rest reads the last installation again after its fence (`held_back`).
    epoch_read_again: bool,
}

/// The rules of the engine.
const ENGINE: Rules = Rules {
    second_look: true,
    fences: true,
    exchange: true,
    lower_each_turn: false,
    empties: false,
    epoch_read_again: true,
};

/// What the participants, the installation and the task share.
struct Retirement {
    /// The last installation.
    epoch: AtomicU64,
    /// The list of the bodies retired: bit `e` for the body of installation `e`.
    listed: AtomicU64,
    /// A task of retirement is posted and has not lowered its flag yet.
    posted: AtomicBool,
    /// Per participant: the installation its cache is clean of, at its last rest.
    announced: [AtomicU64; PARTICIPANTS],
    /// The tokens of retirement posted and not taken yet: their tasks run once the play is
    /// over.
    posts: AtomicU32,
    rules: Rules,
}

impl Retirement {
    /// The oldest installation every participant is clean of.
    fn clean(&self) -> u64 {
        self.announced
            .iter()
            .map(|announced| announced.load(Ordering::Acquire))
            .min()
            .unwrap_or(u64::MAX)
    }

    /// The bodies of `bits` a participant still holds: those of an installation past `clean`.
    fn held(bits: u64, clean: u64) -> u64 {
        (0..u64::BITS)
            .filter(|&epoch| bits & (1 << epoch) != 0 && u64::from(epoch) > clean)
            .fold(0, |held, epoch| held | (1 << epoch))
    }

    /// Participant `place` rests: it announces the last installation, or, the first under
    /// `empties`, that it holds no graph, and, when it moved, posts the task if it must.
    fn rest(&self, place: usize) {
        let epoch = self.epoch.load(Ordering::Acquire);
        let now = if self.rules.empties && place == 0 {
            HOLDS_NONE
        } else {
            epoch
        };
        let Some(before) = announce::<Explored>(&self.announced[place], now) else {
            return;
        };
        let held = || {
            if self.rules.epoch_read_again {
                held_back::<Explored>(before, &self.epoch)
            } else {
                // A reconstruction: the installation read before the announcement.
                before < epoch
            }
        };
        let listed = || held() && self.listed.load(Ordering::Acquire) != 0;
        let posts = if self.rules.fences {
            rest_posts::<Explored>(&self.posted, listed)
        } else {
            // A reconstruction: no fence between the announcement and the look.
            raise_posted::<Explored>(&self.posted, listed)
        };
        if posts {
            self.post();
        }
    }

    /// A token of retirement posted: no other may wait.
    fn post(&self) {
        assert_eq!(
            self.posts.fetch_add(1, Ordering::AcqRel),
            0,
            "two tasks of retirement wait at once"
        );
    }

    /// The task lowers its flag.
    fn lower(&self) {
        if self.rules.exchange {
            lower_posted::<Explored>(&self.posted);
        } else {
            // A reconstruction: the flag lowered by a plain write.
            self.posted.store(false, Ordering::Release);
        }
    }

    /// An installation: the body replaced listed, then the task posted if it must.
    fn install(&self) {
        let epoch = self.epoch.fetch_add(1, Ordering::AcqRel) + 1;
        self.listed.fetch_or(1 << epoch, Ordering::AcqRel);
        if raise_posted::<Explored>(&self.posted, || true) {
            self.post();
        }
    }

    /// The task of retirement: the turns of `retire_now`.
    fn task(&self) {
        if !self.rules.lower_each_turn {
            self.lower();
        }
        loop {
            if self.rules.lower_each_turn {
                // A reconstruction: the flag lowered at every turn.
                self.lower();
            }
            let clean = self.clean();
            // The length read first: a list that looks empty is not taken.
            let out = if self.listed.load(Ordering::Acquire) == 0 {
                0
            } else {
                self.listed.swap(0, Ordering::AcqRel)
            };
            let kept = Self::held(out, clean);
            if kept != 0 {
                self.listed.fetch_or(kept, Ordering::AcqRel);
            }
            if self.listed.load(Ordering::Acquire) == 0 {
                return;
            }
            // The wakes of the participants behind are the rests the play gives them at its
            // end.
            let behind = |newest| {
                self.announced
                    .iter()
                    .any(|announced| announced.load(Ordering::Acquire) < newest)
            };
            let again = if self.rules.fences {
                round_again::<Explored>(&self.epoch, behind)
            } else {
                // A reconstruction: no fence between the bodies put back and the second look.
                !behind(self.epoch.load(Ordering::Acquire))
            };
            if !(self.rules.second_look && again) {
                return;
            }
        }
    }
}

/// Plays the retirement under `rules`: the task, two rests and an installation at once, then
/// the rests of the participants still behind and the tasks posted, until nothing moves.
fn play(rules: Rules) {
    let retirement = Arc::new(Retirement {
        epoch: AtomicU64::new(1),
        listed: AtomicU64::new(1 << 1),
        posted: AtomicBool::new(true),
        // Under `empties`, the first is up to date: only the installation to come finds it behind.
        announced: core::array::from_fn(|place| {
            AtomicU64::new(u64::from(rules.empties && place == 0))
        }),
        posts: AtomicU32::new(0),
        rules,
    });
    let spawn = |run: fn(&Retirement)| {
        let retirement = Arc::clone(&retirement);
        thread::spawn(move || run(&retirement))
    };
    let threads = [
        spawn(Retirement::task),
        spawn(|retirement| retirement.rest(0)),
        // After its rest, it tries once to take a token waiting and plays its task: a second
        // task runs during a turn that comes again of the first, the flag still raised.
        spawn(|retirement| {
            retirement.rest(1);
            if retirement
                .posts
                .compare_exchange(1, 0, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                retirement.task();
            }
        }),
    ];
    retirement.install();
    for thread in threads {
        assert!(thread.join().is_ok());
    }
    loop {
        for place in 0..PARTICIPANTS {
            retirement.rest(place);
        }
        if retirement.posts.load(Ordering::Acquire) == 0 {
            break;
        }
        while retirement.posts.load(Ordering::Acquire) > 0 {
            retirement.posts.fetch_sub(1, Ordering::AcqRel);
            retirement.task();
        }
    }
    assert_eq!(
        retirement.listed.load(Ordering::Acquire),
        0,
        "every participant is clean and a retired graph is never freed"
    );
}

/// Whatever rest or installation falls during the task, every body retired is freed once
/// every participant is clean of it.
#[test]
fn retire_after_rest_frees_the_graph() {
    checker().check(|| play(ENGINE));
}

/// So it is when a participant up to date empties its cache at its rest, as the main thread does.
#[test]
fn retire_after_a_rest_that_empties_frees_the_graph() {
    checker().check(|| {
        play(Rules {
            empties: true,
            ..ENGINE
        });
    });
}

/// Judged on the installation read before its announcement, a rest that empties its cache posts
/// nothing for the body an installation retired meanwhile, that the task left to it.
#[test]
#[should_panic(expected = "every participant is clean and a retired graph is never freed")]
fn retire_with_an_installation_read_too_soon_is_found() {
    checker().check(|| {
        play(Rules {
            empties: true,
            epoch_read_again: false,
            ..ENGINE
        });
    });
}

/// The fault of before: without its second look, the task puts back a body while the last
/// participant behind announces and finds the list empty, and ends.
#[test]
#[should_panic(expected = "every participant is clean and a retired graph is never freed")]
fn retire_without_a_second_look_is_found() {
    checker().check(|| {
        play(Rules {
            second_look: false,
            ..ENGINE
        });
    });
}

/// Without the fences, the rest may read the list from before the body was put back while
/// the task reads its announcement from before it was written.
#[test]
#[should_panic(expected = "every participant is clean and a retired graph is never freed")]
fn retire_without_fences_is_found() {
    checker().check(|| {
        play(Rules {
            fences: false,
            ..ENGINE
        });
    });
}

/// Lowered by a plain write, the flag found raised by an installation does not bring the
/// body it listed to the task, which may find the list empty and end.
#[test]
#[should_panic(expected = "every participant is clean and a retired graph is never freed")]
fn retire_with_a_plain_write_of_the_flag_is_found() {
    checker().check(|| {
        play(Rules {
            exchange: false,
            ..ENGINE
        });
    });
}

/// Lowered at every turn, the flag raised for a token that waits is lowered by a turn that
/// comes again, and the next installation posts a second token while the first still waits.
#[test]
#[should_panic(expected = "two tasks of retirement wait at once")]
fn retire_lowered_at_every_turn_is_found() {
    checker().check(|| {
        play(Rules {
            lower_each_turn: true,
            ..ENGINE
        });
    });
}

/// The bit of the word of borrows of a cell held by an installation, as `atomic_refcell` keeps
/// it: the shared borrows count below it.
const CELL_HELD: u64 = 1 << 63;

/// A place taken, its cell borrowed, then a graph replaced and its task: what the newcomer W
/// and the installation share.
struct PlaceTaken {
    /// The last installation.
    epoch: AtomicU64,
    /// The announcement of the place: `u64::MAX`, said by the participant that left it.
    announced: AtomicU64,
    /// The place is occupied.
    occupied: AtomicBool,
    /// The borrows of the cell of the slot.
    borrows: AtomicU64,
    /// The number of the graph installed in the slot.
    installed: AtomicU64,
    /// Whether W announces the last installation when it takes the place.
    announces: bool,
}

impl PlaceTaken {
    /// W takes the place, borrows the cell and keeps the graph it reads there, if any.
    fn newcomer(&self) -> Option<u64> {
        if self.announces {
            announce_taken::<Explored>(&self.announced, &self.epoch);
        }
        self.occupied.store(true, Ordering::Release);
        // Refused, the count stays raised, as `atomic_refcell` leaves it: the release of the
        // installation writes the word whole.
        if self.borrows.fetch_add(1, Ordering::Acquire) & CELL_HELD != 0 {
            return None;
        }
        let graph = self.installed.load(Ordering::Relaxed);
        self.borrows.fetch_sub(1, Ordering::Release);
        Some(graph)
    }

    /// The installation, tried once, replaces graph 1, which takes the next number; then the
    /// first turn of the task of retirement. Whether graph 1 was freed.
    fn replace_and_retire(&self) -> bool {
        if self
            .borrows
            .compare_exchange(0, CELL_HELD, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return false;
        }
        self.installed.store(2, Ordering::Relaxed);
        self.borrows.store(0, Ordering::Release);
        let retired = self.epoch.fetch_add(1, Ordering::AcqRel) + 1;
        let clean = if self.occupied.load(Ordering::Acquire) {
            self.announced.load(Ordering::Acquire)
        } else {
            u64::MAX
        };
        retired <= clean
    }
}

/// Plays a place taken again while a graph it may read is replaced: W on a thread of its own,
/// the installation and the task on the main thread, so that the task needs no place of its
/// own. No body W keeps may be freed.
fn play_place_taken(announces: bool) {
    let shared = Arc::new(PlaceTaken {
        epoch: AtomicU64::new(0),
        announced: AtomicU64::new(u64::MAX),
        occupied: AtomicBool::new(false),
        borrows: AtomicU64::new(0),
        installed: AtomicU64::new(1),
        announces,
    });
    let newcomer = {
        let shared = Arc::clone(&shared);
        thread::spawn(move || shared.newcomer())
    };
    let freed = shared.replace_and_retire();
    let Ok(kept) = newcomer.join() else {
        panic!("the newcomer failed");
    };
    assert!(
        !(freed && kept == Some(1)),
        "a participant holds the last reference of a body freed"
    );
}

/// A participant that takes a place announces the last installation before it reads a graph:
/// the task never frees a graph it may hold.
#[test]
fn retire_never_frees_what_a_place_taken_holds() {
    checker().check(|| play_place_taken(true));
}

/// The fault of before: the place keeps the announcement of the participant that left it, and
/// the task frees the graph the newcomer read.
#[test]
#[should_panic(expected = "a participant holds the last reference of a body freed")]
fn retire_with_a_place_taken_without_its_announcement_is_found() {
    checker().check(|| play_place_taken(false));
}

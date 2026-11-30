//! A model of the retirement of the bodies replaced (§3.7), explored by the model checker
//! (`loom`), as the end of a node is in `model`. It runs the engine's own moves, over the
//! checker's atomics (`crate::atomics`): the announcement of a rest (`announce`), its look at
//! the list after a strong fence (`rest_posts`), the flag raised by an installation
//! (`raise_posted`) and lowered by an exchange once per task, at its start (`lower_posted`),
//! the second look of the task once its bodies are put back (`round_again`). The list is a word of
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
//! at once. Then, as the engine does, each participant still behind rests (woken by the task,
//! or at its next work), and every task posted runs. Every participant is then clean of every
//! installation: no body may be left in the list. What the play takes as given, and does not
//! check: every participant behind rests again (the wakes of the task are not played), the
//! participants keep their places, every post is taken, and the tasks posted during the play
//! run after it, one at a time.

use loom::sync::Arc;
use loom::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use loom::thread;

use super::table::{announce, lower_posted, raise_posted, rest_posts, round_again};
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
}

/// The rules of the engine.
const ENGINE: Rules = Rules {
    second_look: true,
    fences: true,
    exchange: true,
    lower_each_turn: false,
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

    /// Participant `place` rests: it announces the last installation and, when it moved,
    /// posts the task if it must.
    fn rest(&self, place: usize) {
        let now = self.epoch.load(Ordering::Acquire);
        if !announce::<Explored>(&self.announced[place], now) {
            return;
        }
        let listed = || self.listed.load(Ordering::Acquire) != 0;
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
        announced: core::array::from_fn(|_| AtomicU64::new(0)),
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
        spawn(|retirement| retirement.rest(1)),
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

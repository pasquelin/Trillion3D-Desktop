//! The threads of the modules stopped that still run (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md` §3.7): after a
//! stop and the close of its life, a watch of each thread still alive, asked to stop by its
//! module or by the close, waits in a list of the host, room reserved for every dedicated
//! thread the scheduler may hold. At each lot of the main track where the list is not empty,
//! each watch is read — atomic loads, no lock —: a thread ended leaves without a word; one
//! still alive past the time its module gives its threads to end (`stop_wait`) plus the margin
//! `module.thread_stop_grace_ms` is counted once, said with its name and how long it ran on,
//! and leaves. The host never joins a thread and never waits at node S3.

use t3dd_base::{ModuleName, NanoDuration, Nanos};
use t3dd_tasks::ThreadWatch;

/// A thread of a module stopped that still runs.
#[derive(Debug)]
pub(crate) struct Waiting {
    /// The place of its module, its name, and the watch of the thread.
    pub(crate) place: usize,
    pub(crate) module: ModuleName,
    pub(crate) watch: ThreadWatch,
    /// When its stop was asked, and past when it is counted.
    pub(crate) asked_at: Nanos,
    pub(crate) deadline: Nanos,
}

impl Waiting {
    /// Whether it still runs past its time, at `now`.
    pub(crate) fn outlived(&self, now: Nanos) -> bool {
        now > self.deadline
    }

    /// The first instant it runs past its time: what a switch-on that waits for it is looked at
    /// again by, at the latest.
    pub(crate) fn outlived_from(&self) -> Nanos {
        self.deadline.saturating_add(NanoDuration(1))
    }
}

/// Reads every watch of `list` at `now`: the threads ended leave; those past their time are
/// said, leave, and are given to `outlived` one by one. Nothing allocated.
pub(crate) fn sweep(list: &mut Vec<Waiting>, now: Nanos, outlived: &mut dyn FnMut(&Waiting)) {
    list.retain(|waiting| {
        if waiting.watch.is_finished() {
            return false;
        }
        if waiting.outlived(now) {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                t3dd_base::joined_text!(
                    crate::commands::STOP_LEFT_OVER_TOPIC,
                    ": the thread {} of the module {} still runs {} ns after its stop was asked"
                ),
                waiting.watch.name(),
                waiting.module.0,
                now.saturating_since(waiting.asked_at).0
            );
            outlived(waiting);
            return false;
        }
        true
    });
}

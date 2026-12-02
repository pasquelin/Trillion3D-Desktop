//! A hook of panics set by the application without chaining the one before it stops the count
//! of the panics: the frontier of a worker sees it and takes up no panic
//! (docs/design/ordonnanceur.md §3.24 « 1 bis »). A program of its own: the hook belongs to the
//! whole process.

mod l2_common;
mod poll;

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use l2_common::{one_level, quiet_config, until, within};
use t3dd_tasks::{Band, Count, Scheduler, TaskError, TaskTraits};

/// The lines of the journal that hold `text`, once the records written so far are drained into
/// its history.
fn journal_lines(text: &str) -> usize {
    struct Counting<'a> {
        text: &'a str,
        count: usize,
    }

    impl t3dd_journal::JournalSink for Counting<'_> {
        fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
            let mut message = String::new();
            if entry.write_message(&mut message).is_ok() && message.contains(self.text) {
                self.count += 1;
            }
        }

        fn gap(&mut self, _: &t3dd_journal::JournalGap) {}
    }

    let _ = t3dd_journal::drain();
    let mut counting = Counting { text, count: 0 };
    let _ = t3dd_journal::read_after(0, &t3dd_journal::JournalFilter::ALL, &mut counting);
    counting.count
}

/// A hook set without chaining the one before: a panic of the application on a worker is not
/// taken up — the worker gives its place back and leaves — and the journal says it once, with
/// the remedy.
#[test]
fn a_replaced_panic_hook_takes_up_no_panic() {
    within(|| {
        let mut config = quiet_config();
        config.frame_workers = Count::Set(2);
        config.service_workers = Count::Set(0);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        // It writes each panic itself, chaining nothing: an assertion of this test that fails
        // under it still says why — the hook cannot be put back while that panic unwinds.
        std::panic::set_hook(Box::new(|info| eprintln!("{info}")));
        for _ in 0..2 {
            let ran = Arc::new(AtomicBool::new(false));
            let noted = Arc::clone(&ran);
            scheduler.spawn_boxed(
                Band::Frame,
                TaskTraits::default(),
                Box::new(move |_| {
                    noted.store(true, Ordering::Release);
                    panic!("a task of the test panics under a hook that does not chain");
                }),
            )?;
            assert!(until(|| ran.load(Ordering::Acquire)));
        }
        assert!(
            until(|| scheduler.status().live_workers == 0),
            "a panic was taken up"
        );
        assert_eq!(scheduler.status().worker_panics_engine, 2);
        assert_eq!(journal_lines("did not count"), 1);
        drop(std::panic::take_hook());
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

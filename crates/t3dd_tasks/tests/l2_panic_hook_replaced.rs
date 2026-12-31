//! A hook of panics set by the application without chaining the one before it stops the count
//! of the panics: the frontier of a worker sees it and takes up no panic
//! (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/007-ordonnanceur-seconde-passe-domaines-curs-inega.md §3.24 « 1 bis »). A program of its own: the hook belongs to the
//! whole process.

mod journal_lines;
mod l2_common;
mod poll;

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use journal_lines::journal_lines;
use l2_common::{one_level, quiet_config, until, within};
use t3dd_tasks::{Band, Count, Scheduler, TaskError, TaskTraits};

/// A hook set without chaining the one before: a panic of the application on a worker is not
/// taken up — the worker gives its place back and leaves, the last of its family replaced — and the
/// journal says it once, with the remedy.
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
        // Each worker gave its place back; a new one took that of the last to leave. A panic taken
        // up would leave a worker more.
        assert!(
            until(|| {
                let status = scheduler.status();
                (status.worker_panics_engine, status.live_workers) == (2, 1)
            }),
            "a panic was taken up"
        );
        assert_eq!(journal_lines(None, "did not count"), 1);
        drop(std::panic::take_hook());
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

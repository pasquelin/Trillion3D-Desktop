//! The journal of a host without a track (docs/design/core.md amendment 25 point 16 (b)): its
//! drain is a task of the service, posted by a lot, and the loop asleep is woken by the first
//! record written. One host in this process: the journal takes the waker of the first host
//! of a process.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use t3dd_base::{HostKind, HostProfile};
use t3dd_engine::{HostLaunch, start};

/// The looks a test gives a fact before it fails: past them, the fact never comes.
const LOOKS: u64 = 1 << 26;

/// Waits for `fact`, the thread yielding between two looks; fails past a bound of looks.
fn wait_for(what: &str, fact: impl Fn() -> bool) {
    for _ in 0..LOOKS {
        if fact() {
            return;
        }
        std::thread::yield_now();
    }
    panic!("{what} does not come");
}

/// The folder of the test, removed at its end, failed or not.
struct Folder(std::path::PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _removed = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_record_wakes_the_loop_asleep_and_is_drained_off_its_lots() {
    let folder =
        Folder(std::env::temp_dir().join(format!("t3dd-l7a-journal-{}", std::process::id())));
    let root = &folder.0;
    if let Err(error) = std::fs::create_dir_all(root.join("project/settings")) {
        panic!("the folder of the test is made: {error}");
    }
    let file = root.join("journal.log");
    let launch = HostLaunch {
        kind: HostKind::Tool,
        profile: HostProfile::Headless,
        arguments: vec![
            String::from("--project"),
            root.join("project").display().to_string(),
            format!(
                "--fact=os.user_config_dir={:?}",
                root.join("user").display().to_string()
            ),
            String::from("--set"),
            format!("journal.file={:?}", file.display().to_string()),
            String::from("--set"),
            String::from("memory.pressure.poll_interval_ms=0"),
        ],
        sets: &[],
    };
    let host = match start(launch) {
        Ok(host) => host,
        Err(error) => panic!("the host starts: {}", t3dd_engine::error_text(&error)),
    };
    let state = Arc::clone(host.state());
    let waker = Arc::clone(host.service_loop_waker());
    let done = Arc::new(AtomicBool::new(false));
    let stop = Arc::clone(&done);
    let serving = std::thread::spawn(move || {
        let mut host = host;
        host.service_loop()
            .run_until(&|_| stop.load(Ordering::Acquire));
    });
    // Asleep, the records of its start drained: nothing is due, no wake waits.
    wait_for("the sleep of the loop", || {
        state.sleeps() >= 1 && !t3dd_journal::any_ring_pending()
    });
    let lots = state.lots();
    let text = "a record written while the loop sleeps";
    t3dd_journal::journal!(warn, "engine", "a record written while the loop sleeps");
    wait_for("the lot the record woke", || state.lots() > lots);
    wait_for("the record in the file of the journal", || {
        std::fs::read_to_string(&file).is_ok_and(|written| written.contains(text))
    });
    done.store(true, Ordering::Release);
    waker.wake();
    if serving.join().is_err() {
        panic!("the loop ends");
    }
}

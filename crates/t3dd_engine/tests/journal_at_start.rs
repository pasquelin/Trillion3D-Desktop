//! The journal of a host is ready once its start returns: the start drains it once, on its own
//! thread, so that the history, the rings and the sites met so far are made there and not at the
//! first drain of a worker of service, which on a machine whose low classes wait for a core comes
//! inside the steady state (`docs/design/core.md` amendment 35 point 9). A program of its own:
//! the history is made once per process.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the facade, shared whole: this program uses the project only"
)]
mod common;

use self::common::Project;

/// The text of the record the test writes before the start.
const BEFORE_THE_START: &str = "a record written before the start";

/// Counts the records of a read of the history that say `BEFORE_THE_START`.
struct Found(usize);

impl t3dd_journal::JournalSink for Found {
    fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
        let mut line = String::new();
        let _written = entry.write_line(&mut line);
        if line.contains(BEFORE_THE_START) {
            self.0 += 1;
        }
    }

    fn gap(&mut self, _gap: &t3dd_journal::JournalGap) {}
}

/// Started without a worker of service, which would drain the journal at its own turn, a host
/// returns from its start with the record written before it already in the history.
#[test]
fn the_start_makes_the_history_of_the_journal() {
    t3dd_journal::journal!(info, "engine", "{}", BEFORE_THE_START);
    assert_eq!(
        t3dd_journal::newest_sequence(),
        0,
        "no history before the start"
    );
    let project = Project::named("journal-at-start", None);
    let host = project.launch(&["--set=task.service_workers=0"], &[]);
    let mut found = Found(0);
    t3dd_journal::read_after(0, &t3dd_journal::JournalFilter::ALL, &mut found);
    drop(host);
    assert_eq!(
        found.0, 1,
        "the history holds the record written before the start once it returns"
    );
}

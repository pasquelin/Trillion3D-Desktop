//! A seeded table made before the first start of a process takes a seed of its own: the host
//! whose start put the seed of the tables says it once in the journal, `engine.hash_seed_late`
//! with the count; a second host of the process, which finds the seed put, says nothing
//! (`docs/design/core.md` amendment 36 point 1 (d)). A program of its own: the seed is put
//! once per process.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the facade, shared whole: this program uses the project only"
)]
mod common;

use self::common::Project;
use t3dd_collections::SeededMap;

/// The code the warning is said under.
const HASH_SEED_LATE: &str = "engine.hash_seed_late";

/// Counts the records of a read of the history that say `HASH_SEED_LATE`.
struct Found(usize);

impl t3dd_journal::JournalSink for Found {
    fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
        let mut line = String::new();
        let _written = entry.write_line(&mut line);
        if line.contains(HASH_SEED_LATE) {
            self.0 += 1;
        }
    }

    fn gap(&mut self, _gap: &t3dd_journal::JournalGap) {}
}

/// A seeded table made before the start, then two hosts started one after the other: the
/// journal holds one line `engine.hash_seed_late`, said by the first.
#[test]
fn a_seeded_table_made_before_the_start_is_said_once() {
    let early: SeededMap<u32, u32> = SeededMap::default();
    let project = Project::named("hash-seed-late", None);
    for _ in 0..2 {
        drop(project.launch(&["--set=task.service_workers=0"], &[]));
    }
    drop(early);
    let mut found = Found(0);
    t3dd_journal::read_after(0, &t3dd_journal::JournalFilter::ALL, &mut found);
    assert_eq!(
        found.0, 1,
        "the late tables are said once, by the host that put the seed"
    );
}

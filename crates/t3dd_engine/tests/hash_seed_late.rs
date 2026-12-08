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
use t3dd_journal::test_support::Messages;

/// The code the warning is said under.
const HASH_SEED_LATE: &str = "engine.hash_seed_late";

/// The count a message of the warning says, right after its code and its colon.
fn count_said(message: &str) -> Option<u64> {
    let (_, after) = message.split_once(HASH_SEED_LATE)?;
    let after = after.strip_prefix(": ")?;
    let digits = after.split(|c: char| !c.is_ascii_digit()).next()?;
    digits.parse().ok()
}

/// A seeded table made before the start, then two hosts started one after the other: the
/// journal holds one line `engine.hash_seed_late`, said by the first, with the count of the
/// tables made before the seed: at least the one of the test.
#[test]
fn a_seeded_table_made_before_the_start_is_said_once() {
    let early: SeededMap<u32, u32> = SeededMap::default();
    let project = Project::named("hash-seed-late", None);
    for _ in 0..2 {
        drop(project.launch(&["--set=task.service_workers=0"], &[]));
    }
    drop(early);
    let mut read = Messages::default();
    t3dd_journal::read_after(0, &t3dd_journal::JournalFilter::ALL, &mut read);
    let lines: Vec<String> = read
        .0
        .into_iter()
        .filter(|message| message.contains(HASH_SEED_LATE))
        .collect();
    assert_eq!(
        lines.len(),
        1,
        "the late tables are said once, by the host that put the seed: {lines:?}"
    );
    let counted = lines.first().and_then(|line| count_said(line));
    assert!(
        counted.is_some_and(|count| count >= 1),
        "the line says the count of the late tables: {lines:?}"
    );
}

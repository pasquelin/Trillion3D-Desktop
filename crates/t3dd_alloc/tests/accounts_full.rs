//! The table of memory tags, filled: a process of its own, since the table is the process's.

use std::time::{Duration, Instant};

use t3dd_alloc::{AccountsFull, declare_account};
use t3dd_base::HasErrorCode;

/// Every tag a 16-bit number names.
const TAGS: usize = 1 << 16;

/// The most the filling of the table may take: a name found in one lookup fills it in a few
/// hundredths of a second, a name found by walking the tags takes seconds (65536² comparisons).
const FILLING_AT_MOST: Duration = Duration::from_secs(1);

#[test]
fn the_table_takes_every_tag_then_refuses_with_its_code() {
    let start = Instant::now();
    let first = declare_account("test.full.0");
    assert!(first.is_ok(), "{first:?}");
    let mut declared = 1;
    let refused = loop {
        // The table keeps every name it is given for the life of the process: so does this
        // one, made at run time, whose leak is its true lifetime.
        let name: &'static str = Box::leak(format!("test.full.{declared}").into_boxed_str());
        match declare_account(name) {
            Ok(_) => declared += 1,
            Err(full) => break full,
        }
        assert!(declared <= TAGS, "more tags than 16 bits name");
    };
    let filling = start.elapsed();
    assert_eq!(declared, TAGS);
    assert!(
        filling < FILLING_AT_MOST,
        "the table took {filling:?} to fill: a name is looked up by walking the tags"
    );
    assert_eq!(refused, AccountsFull);
    assert_eq!(refused.code(), t3dd_alloc::codes::ACCOUNTS_FULL);
    // A name declared already is still found in a full table.
    assert_eq!(declare_account("test.full.0").ok(), first.ok());
}

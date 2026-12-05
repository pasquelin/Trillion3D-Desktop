//! The module `controls` taken and unused costs nothing (docs/design/editeur.md §3.14, §12,
//! DEC-101): what a host does when it takes it — inscribe its sets, make the look from their
//! values — allocates nothing, and nothing in the crate starts a thread. Only a control made, or a
//! text made, takes memory.

use std::path::Path;

use crate::public_surface_tests::sources;
use crate::settings::{LookValues, SETTING_SETS};
use crate::widgets::Look;

/// What starts a thread, in the code.
const THREAD_STARTS: &[&str] = &["thread::spawn", "thread::Builder", "thread::scope"];

#[test]
fn controls_taken_and_unused_cost_nothing() {
    // Taken: its sets read, the look made from the defaults at two densities; nothing allocated.
    let counted = allocation_counter::measure(|| {
        let sets = SETTING_SETS.len();
        let values = LookValues::default();
        let look = Look::chart(&values, &crate::widgets::SystemLook::default(), 1.0);
        let dense = Look::chart(&values, &crate::widgets::SystemLook::default(), 2.0);
        assert!(sets > 0 && dense.control > look.control);
    });
    assert_eq!(counted.count_total, 0, "{counted:?}");
    // No thread: nothing in the crate starts one.
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    assert!(files.len() > 1, "the sources are read");
    for file in files {
        let Ok(code) = std::fs::read_to_string(&file) else {
            panic!("{} reads", file.display());
        };
        for start in THREAD_STARTS {
            assert!(
                !code.contains(start),
                "{} starts a thread ({start})",
                file.display()
            );
        }
    }
}

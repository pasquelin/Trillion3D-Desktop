//! What a query declares it borrows, read once for the tests that check it.

use t3dd_ecs::ComponentKey;
use t3dd_ecs::query::{AccessMode, QueryState, RowAccess, RowFilter};

/// The accesses `state` declares, in order.
pub fn accesses_of<D: RowAccess, F: RowFilter>(
    state: &QueryState<D, F>,
) -> Vec<(ComponentKey, AccessMode)> {
    let mut seen = Vec::new();
    state.accesses(&mut |key, mode| seen.push((key, mode)));
    seen
}

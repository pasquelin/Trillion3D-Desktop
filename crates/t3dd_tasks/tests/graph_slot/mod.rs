//! The one slot of graph reserved by the test programs of the crate that install graphs: the
//! shared modules `l3_common`, `l4_runs` and `l5_graphs`, `tests/l2_task_ends.rs` and
//! `tests/l3_graph.rs`.

use t3dd_tasks::{GraphSlot, Scheduler};

/// A slot of graph of `scheduler`; a failure of the test, said, when none is left.
pub fn reserved_slot(scheduler: &Scheduler) -> GraphSlot {
    scheduler
        .reserve_graph_slot()
        .unwrap_or_else(|error| panic!("a slot of graph is reserved: {error}"))
}

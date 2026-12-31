//! The machine the tests of the lots L3, L4 and L5 run their worlds on, written once.

use t3dd_ecs::EcsRules;

/// The default rules on a machine of a cache of 128 KiB: those of the machine of the tests, under
/// the name the programs of tests read.
pub use t3dd_ecs::test_support::test_rules as rules;

/// Rules whose chunks aim at `target_bytes`, a page at least, and hold from `min_rows`: a
/// target of 1 KiB makes the chunks of a page of the machine, 4 KiB (a world refuses a target
/// under the least of its setting, it never raises it).
pub fn rules_with_chunk(target_bytes: u32, min_rows: u32) -> EcsRules {
    let mut rules = rules();
    rules.chunk_target_bytes = Some(target_bytes.max(rules.facts.page_bytes));
    rules.chunk_min_rows = min_rows;
    rules
}

//! The machine the tests of the lots L3, L4 and L5 run their worlds on, written once.

use t3dd_ecs::{EcsFacts, EcsRules};

/// The facts of a machine: a first-level cache of `l1d_bytes`, pages of 4 KiB, 16 GiB
/// allowed (pages of 4 KiB), memory that returns to the system, a budget of 8 GiB, a step of
/// 120 per second.
pub fn facts(l1d_bytes: Option<u32>) -> EcsFacts {
    EcsFacts {
        l1d_bytes,
        page_bytes: 4 * 1024,
        allowed_bytes: 16 << 30,
        returns_to_system: true,
        memory_budget_bytes: 8 << 30,
        max_backlog_ticks: 16,
        step_nanos: 8_333_333,
    }
}

/// The default rules on a machine of a cache of 128 KiB.
pub fn rules() -> EcsRules {
    EcsRules::with_rules(facts(Some(128 * 1024)))
}

/// Rules whose chunks aim at `target_bytes`, a page at least, and hold from `min_rows`: a
/// target of 1 KiB makes the chunks of a page of the machine, 4 KiB (a world refuses a target
/// under the least of its setting, it never raises it).
pub fn rules_with_chunk(target_bytes: u32, min_rows: u32) -> EcsRules {
    let mut rules = rules();
    rules.chunk_target_bytes = Some(target_bytes.max(rules.facts.page_bytes));
    rules.chunk_min_rows = min_rows;
    rules
}

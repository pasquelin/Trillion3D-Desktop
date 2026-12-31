//! The rules of the worlds of chunks of a page, written once, on the machine of the tests
//! (`machine.rs`, which every includer of this file declares beside it).

use t3dd_ecs::EcsRules;

/// The default rules, their chunks of a page of the machine, the least a world takes, from one
/// row: so that a few entities fill several chunks.
pub fn page_rules() -> EcsRules {
    super::machine::rules_with_chunk(0, 1)
}

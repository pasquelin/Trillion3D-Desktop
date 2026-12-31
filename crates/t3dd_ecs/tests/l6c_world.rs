//! The types of a world given new keys: a reload of the code of the game whose types keep
//! their shapes. The world keeps every entity and every value at the new keys, its structure
//! log and its observers follow, and what was built for the old keys is refused; a refusal
//! leaves the world as it was.

#[path = "common/machine.rs"]
mod machine;
#[path = "common/page_rules.rs"]
mod page_rules;
#[path = "common/rows_of.rs"]
mod rows_of;

#[path = "common/track.rs"]
#[expect(
    dead_code,
    reason = "the track of the tests is shared by every program of tests; these open steps at its next one and play none by hand"
)]
mod track;

#[path = "l6c_world/support.rs"]
mod support;

#[path = "l6c_world/reload.rs"]
mod reload;

#[path = "l6c_world/refusals.rs"]
mod refusals;

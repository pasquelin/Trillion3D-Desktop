//! The types of a world given new keys (docs/design/ecs.md amendment 24 point 5, amendment 30
//! point 1): a reload of the code of the game whose types keep their shapes. The world keeps
//! every entity and every value at the new keys, its structure log and its observers follow,
//! and what was built for the old keys is refused; a refusal leaves the world as it was.

#[path = "common/machine.rs"]
mod machine;

#[path = "l6c_world/support.rs"]
mod support;

#[path = "l6c_world/reload.rs"]
mod reload;

#[path = "l6c_world/refusals.rs"]
mod refusals;

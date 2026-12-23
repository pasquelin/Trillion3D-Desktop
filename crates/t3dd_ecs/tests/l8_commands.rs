//! The tests of the lot L8 of `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md` (§9, §3.16, amendment 26 point 1, amendment
//! 27 point 19, amendment 28 point (d), amendment 32): the commands of the world through the
//! gate of a registry, their writes at node 1 of the boundary on the world, their reads at
//! node 2 on the world and on a share of its storage, the same answers; what each write
//! replaced, so that calling it again puts the world back; the world a game action writes,
//! which refuses in `remote` the value of an entity of another machine.

#[path = "l8_commands/components.rs"]
mod components;
#[path = "l8_commands/entities.rs"]
mod entities;
#[path = "l8_commands/play.rs"]
mod play;
#[path = "l8_commands/relation.rs"]
mod relation;
#[path = "l8_commands/structure.rs"]
mod structure;
#[path = "l8_commands/support.rs"]
mod support;
#[path = "common/track.rs"]
mod track;
#[path = "l8_commands/world.rs"]
mod world;

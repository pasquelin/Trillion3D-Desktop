//! The tests of the lot L3 of `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/015-plan-de-tests-et-de-mesures.md` (§12): the entities and their handles, the
//! storage in chunks and its gate, the keyed stores, the switches, the groups, the links, the
//! shares of the storage, the identities, the keys of cells and the fingerprints.

#[path = "common/machine.rs"]
mod machine;

#[path = "l3_world/support.rs"]
mod support;

#[path = "l3_world/entities.rs"]
mod entities;

#[path = "l3_world/storage.rs"]
mod storage;

#[path = "l3_world/shares.rs"]
mod shares;

#[path = "l3_world/identity.rs"]
mod identity;

#[path = "l3_world/fingerprints.rs"]
mod fingerprints;

#[path = "l3_world/gate.rs"]
mod gate;

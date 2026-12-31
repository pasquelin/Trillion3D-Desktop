//! The world seen by the commands (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md §3.16): `World` implements the two
//! traits of `t3dd_command`, `WorldRead` (`with_resource`, `as_any`) and `WorldAccess`
//! (`with_resource_mut`, `as_any_mut`). A resource is reached through a closure, never a
//! reference returned: it lives in a cell borrowed without waiting, which the nodes hold too.
//! What a command sent by a system runs on (`World::drain_sent_commands`).
//!
//! The share of the storage implements `WorldRead` too (`011-api-publique.md` precision 26 point 1): the reads of
//! the boundary run in the tasks of a node that holds a share, several at once. Each access
//! borrows the cell of the resource in shared mode, without waiting, and gives it back at the
//! end of the closure. The boundary reads run while nothing writes; a read that meets a write
//! answers `false`, never waits.

use core::any::{Any, TypeId};

use t3dd_command::{WorldAccess, WorldRead};

use crate::entity::world::{StorageShare, World};

impl WorldRead for World {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        self.cells.with_resource_any(id, f)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldRead for StorageShare {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        self.cells.with_resource_any(id, f)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for World {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        self.cells.with_resource_any_mut(id, self.version, f)
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

//! The world seen by the commands (docs/design/ecs.md §3.16): `World` implements the two
//! traits of `t3dd_command`, `WorldRead` (`with_resource`, `as_any`) and `WorldAccess`
//! (`with_resource_mut`, `as_any_mut`). A resource is reached through a closure, never a
//! reference returned: it lives in a cell borrowed without waiting, which the nodes hold too.
//! What a command sent by a system runs on (`World::drain_sent_commands`).

use core::any::{Any, TypeId};

use t3dd_command::{WorldAccess, WorldRead};

use crate::entity::world::World;

impl WorldRead for World {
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

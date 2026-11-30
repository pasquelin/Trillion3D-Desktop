//! The state of commands of the main track of a host without a track: what its boundary reads
//! (the table of the reads of node 2, the table of the players), and no entity.

use core::any::{Any, TypeId};

use t3dd_command::{BoundaryReads, PlayerTable, WorldAccess, WorldRead};

/// The main track of a host without a simulation: its boundary's tables, without a world of
/// the ECS.
pub struct ServiceOnlyWorld {
    /// The reads of node 2.
    pub reads: BoundaryReads,
    /// The players of the track.
    pub players: PlayerTable,
}

impl WorldRead for ServiceOnlyWorld {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        if id == TypeId::of::<BoundaryReads>() {
            f(&self.reads);
            true
        } else if id == TypeId::of::<PlayerTable>() {
            f(&self.players);
            true
        } else {
            false
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for ServiceOnlyWorld {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        if id == TypeId::of::<BoundaryReads>() {
            f(&mut self.reads);
            true
        } else if id == TypeId::of::<PlayerTable>() {
            f(&mut self.players);
            true
        } else {
            false
        }
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

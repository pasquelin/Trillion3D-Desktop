//! The reservation of the handles of a projection, in slices, by the scene node of a track
//! (docs/design/scene.md §3.11, step 2): the only place the loading holds the world. Each
//! passage at the node reserves slices of `scene.load.reserve_chunk` entities while its budget
//! lasts — twelve bytes written per entity, the clock read between two slices — and leaves the
//! rest to the next passage. The handles are real, known in advance, in an order that depends
//! only on the plan. A projection cancelled gives back what it reserved.

use t3dd_base::{NanoDuration, ThreadStopwatch};
use t3dd_ecs::{EcsError, EntityHandle, World};

/// Handles being reserved for a projection: the buffer is the projection's, its room kept from
/// one projection to the next.
#[derive(Default)]
pub struct HandleReservation {
    handles: Vec<EntityHandle>,
    reserved: usize,
}

/// What one passage reserved.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ReservedSlices {
    /// The entities reserved by this passage.
    pub entities: u32,
    /// The slices reserved by this passage.
    pub slices: u32,
    /// Whether every handle is reserved.
    pub done: bool,
}

impl HandleReservation {
    /// No handle.
    pub fn new() -> Self {
        Self::default()
    }

    /// Begins the reservation of `count` handles, forgetting the last one (whose handles must
    /// have been used or given back).
    pub fn begin(&mut self, count: usize) {
        self.handles.clear();
        self.handles.resize(count, EntityHandle::DANGLING);
        self.reserved = 0;
    }

    /// Whether every handle is reserved.
    pub fn is_done(&self) -> bool {
        self.reserved == self.handles.len()
    }

    /// The handles reserved so far, in the order of the plan.
    pub fn handles(&self) -> &[EntityHandle] {
        self.handles.get(..self.reserved).unwrap_or_default()
    }

    /// Reserves slices of `chunk` handles in `world` until every handle is reserved or the
    /// budget is spent: the clock is read after each slice, and at least one slice is reserved
    /// per passage, so that a reservation always moves on.
    ///
    /// # Errors
    ///
    /// The world refused (its table of entities full): what was reserved stays reserved.
    pub fn reserve(
        &mut self,
        world: &mut World,
        chunk: u32,
        budget: NanoDuration,
    ) -> Result<ReservedSlices, EcsError> {
        let stopwatch = ThreadStopwatch::start();
        let chunk = (chunk as usize).max(1);
        let mut done = ReservedSlices::default();
        while self.reserved < self.handles.len() {
            let end = (self.reserved + chunk).min(self.handles.len());
            let slice = self
                .handles
                .get_mut(self.reserved..end)
                .unwrap_or_default();
            world.reserve_entities(slice)?;
            done.entities = done
                .entities
                .saturating_add(t3dd_base::noise::saturated_u32(end - self.reserved));
            done.slices = done.slices.saturating_add(1);
            self.reserved = end;
            if stopwatch.elapsed() >= budget {
                break;
            }
        }
        done.done = self.is_done();
        Ok(done)
    }

    /// Gives back to `world` the handles reserved and never applied (a projection cancelled):
    /// their generation moves on. How many were given back.
    ///
    /// # Errors
    ///
    /// The world refused.
    pub fn cancel(&mut self, world: &mut World) -> Result<u32, EcsError> {
        let given = world.cancel_reserved(self.handles())?;
        self.handles.clear();
        self.reserved = 0;
        Ok(given)
    }

    /// The handles, taken out with the room of the buffer, once every one is reserved: what
    /// the filling of the batch receives. The reservation is empty after.
    pub fn take(&mut self) -> Vec<EntityHandle> {
        self.reserved = 0;
        core::mem::take(&mut self.handles)
    }

    /// Puts back the buffer of a filling done, for its room.
    pub fn give_back(&mut self, mut handles: Vec<EntityHandle>) {
        handles.clear();
        if handles.capacity() > self.handles.capacity() {
            self.handles = handles;
        }
    }
}

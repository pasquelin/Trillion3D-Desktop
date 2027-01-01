//! The reservation of the handles of a projection, in slices, by the scene node of a track
//! (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.11, step 2): the only place the loading holds the world. Each
//! passage at the node reserves slices of `scene.load.reserve_chunk` entities while its budget
//! lasts — twelve bytes written per entity, the clock read between two slices — and leaves the
//! rest to the next passage. The buffer is only made room for at the start, never filled
//! ahead: each slice writes its own handles. The handles are real, known in advance, in an
//! order that depends only on the plan.

use t3dd_base::{NanoDuration, ThreadStopwatch};
use t3dd_ecs::{EcsError, EntityHandle, World};

/// Handles being reserved for a projection.
pub(crate) struct HandleReservation {
    handles: Vec<EntityHandle>,
    /// The handles wanted.
    wanted: usize,
}

/// What one passage reserved.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ReservedSlices {
    /// The entities reserved by this passage.
    pub(crate) entities: u32,
    /// The slices reserved by this passage.
    pub(crate) slices: u32,
    /// Whether every handle is reserved.
    pub(crate) done: bool,
}

impl HandleReservation {
    /// The reservation of `count` handles, its room made now and nothing written.
    pub(crate) fn new(count: usize) -> Self {
        let mut handles = Vec::new();
        handles.reserve_exact(count);
        Self {
            handles,
            wanted: count,
        }
    }

    /// Whether every handle is reserved.
    pub(crate) fn is_done(&self) -> bool {
        self.handles.len() == self.wanted
    }

    /// Reserves slices of `chunk` handles in `world` until every handle is reserved or the
    /// budget is spent: the clock is read after each slice, and at least one slice is reserved
    /// per passage, so that a reservation always moves on.
    ///
    /// # Errors
    ///
    /// The world refused (its table of entities full): what was reserved stays reserved, to
    /// give back (`take`).
    pub(crate) fn reserve(
        &mut self,
        world: &mut World,
        chunk: u32,
        budget: NanoDuration,
    ) -> Result<ReservedSlices, EcsError> {
        let stopwatch = ThreadStopwatch::start();
        let chunk = (chunk as usize).max(1);
        let mut done = ReservedSlices::default();
        while self.handles.len() < self.wanted {
            let start = self.handles.len();
            let end = (start + chunk).min(self.wanted);
            self.handles.resize(end, EntityHandle::DANGLING);
            let reserved =
                world.reserve_entities(self.handles.get_mut(start..end).unwrap_or_default());
            if let Err(error) = reserved {
                self.handles.truncate(start);
                return Err(error);
            }
            done.entities = done
                .entities
                .saturating_add(t3dd_base::saturated_u32(end - start));
            done.slices = done.slices.saturating_add(1);
            if stopwatch.elapsed() >= budget {
                break;
            }
        }
        done.done = self.is_done();
        Ok(done)
    }

    /// The handles reserved so far, in the order of the plan.
    pub(crate) fn reserved(&self) -> &[EntityHandle] {
        &self.handles
    }

    /// The handles reserved, taken out: those of a reservation done, for the filling of the
    /// batch; or those of a reservation stopped, to give back to the world.
    pub(crate) fn take(&mut self) -> Vec<EntityHandle> {
        self.wanted = 0;
        core::mem::take(&mut self.handles)
    }
}

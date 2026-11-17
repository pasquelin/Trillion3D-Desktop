//! Witness T1-B: the storage of T1 with its stores behind cells checked at run time, taken
//! shared by each task, and each chunk behind its own cell, taken exclusive (written) or shared
//! (read), never waiting: a borrow in conflict is an error returned, not a wait. The world is
//! shared by one `Arc` with persistent workers ([`crate::pool`]). The form B of the design
//! (§3.9), with `atomic_refcell` 0.1.14; safe Rust.
//!
//! Only what the loads of B read is converted: the stores of `Position`, `Velocity` and
//! `Health`, the entity table and the shift of each column. Structural changes are not
//! measured on this form: they take a store exclusive, then reach its chunks by `get_mut`,
//! without an atomic operation.

use crate::components::{Health, Position, Velocity};
use crate::t1::{self, Chunk, Handle, Slot, Store, World};
use atomic_refcell::{AtomicRef, AtomicRefCell};
use std::any::Any;
use std::hint::black_box;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

/// A column whose chunks are each behind a cell.
pub struct CellColumn<T> {
    pub chunks: Vec<AtomicRefCell<Chunk<T>>>,
    pub version: AtomicU64,
    pub shift: u32,
}

impl<T> CellColumn<T> {
    /// The chunk and the row in it of row `row` of the column.
    #[inline(always)]
    pub fn locate(&self, row: usize) -> (usize, usize) {
        (row >> self.shift, row & ((1usize << self.shift) - 1))
    }
}

pub struct CellStore<T> {
    column_of: Vec<u32>,
    pub columns: Vec<CellColumn<T>>,
    pub version: AtomicU64,
}

impl<T> CellStore<T> {
    pub fn from_store(store: Store<T>) -> CellStore<T> {
        let (column_of, columns, version) = store.into_parts();
        CellStore {
            column_of,
            columns: columns
                .into_iter()
                .map(|c| {
                    let (chunks, version, shift) = c.into_parts();
                    CellColumn {
                        chunks: chunks.into_iter().map(AtomicRefCell::new).collect(),
                        version: AtomicU64::new(version),
                        shift,
                    }
                })
                .collect(),
            version: AtomicU64::new(version),
        }
    }

    #[inline(always)]
    pub fn column(&self, archetype: usize) -> Option<&CellColumn<T>> {
        match self.column_of.get(archetype) {
            Some(&c) if c != t1::NO_COLUMN => self.columns.get(c as usize),
            _ => None,
        }
    }
}

/// Why a task could not take what it needed: a borrow in conflict (which only a wrong
/// declaration could cause) or a missing part.
#[derive(Debug, PartialEq)]
pub enum Refused {
    Conflict,
    Missing,
}

/// The world of the witness, shared.
pub struct CellWorld {
    stores: Vec<Option<AtomicRefCell<Box<dyn Any + Send + Sync>>>>,
    pub entities: Vec<Slot>,
}

impl CellWorld {
    /// The world of T1, its stores and chunks put behind cells.
    pub fn from_world(world: World) -> CellWorld {
        let World {
            entities, stores, ..
        } = world;
        CellWorld {
            stores: stores
                .into_iter()
                .map(|s| s.map(|s| AtomicRefCell::new(s.into_cells())))
                .collect(),
            entities,
        }
    }

    /// The store of `T`, taken shared, converted to its concrete type.
    pub fn store<T: t1::Stored>(&self) -> Result<AtomicRef<'_, CellStore<T>>, Refused> {
        let cell = self
            .stores
            .get(T::KEY)
            .and_then(Option::as_ref)
            .ok_or(Refused::Missing)?;
        let taken = cell.try_borrow().map_err(|_| Refused::Conflict)?;
        AtomicRef::filter_map(taken, |b| b.downcast_ref::<CellStore<T>>()).ok_or(Refused::Missing)
    }

    /// The archetype and row of a live entity.
    #[inline(always)]
    pub fn locate(&self, h: Handle) -> Option<(usize, usize)> {
        let slot = self.entities.get(h.index as usize)?;
        (slot.generation == h.generation && slot.archetype != t1::DEAD)
            .then_some((slot.archetype as usize, slot.row as usize))
    }
}

/// `p += v * dt` over chunks `range` of the column of `archetype`: the two stores taken shared,
/// each chunk of positions exclusive and each chunk of velocities shared, marked at once. With
/// `borrows_only`, the borrows alone, the loop left out (what the borrows cost).
pub fn integrate_range(
    world: &CellWorld,
    archetype: usize,
    range: Range<usize>,
    dt: f32,
    version: u64,
    borrows_only: bool,
) -> Result<(), Refused> {
    let ps = world.store::<Position>()?;
    let vs = world.store::<Velocity>()?;
    let (colp, colv) = (
        ps.column(archetype).ok_or(Refused::Missing)?,
        vs.column(archetype).ok_or(Refused::Missing)?,
    );
    for i in range {
        let (cp, cv) = (
            colp.chunks.get(i).ok_or(Refused::Missing)?,
            colv.chunks.get(i).ok_or(Refused::Missing)?,
        );
        let mut p = cp.try_borrow_mut().map_err(|_| Refused::Conflict)?;
        let v = cv.try_borrow().map_err(|_| Refused::Conflict)?;
        if borrows_only {
            black_box((&mut *p, &*v));
        } else {
            t1::integrate_chunk(&mut p.rows, &v.rows, dt);
            p.bulk_changed = version;
            p.changed = version;
        }
    }
    if !borrows_only {
        colp.version.fetch_max(version, Ordering::Relaxed);
        ps.version.fetch_max(version, Ordering::Relaxed);
    }
    Ok(())
}

/// The number of chunks of the column of `archetype` in the store of `Position`.
pub fn chunk_count(world: &CellWorld, archetype: usize) -> Result<usize, Refused> {
    let ps = world.store::<Position>()?;
    Ok(ps.column(archetype).ok_or(Refused::Missing)?.chunks.len())
}

/// The sum of `Health` read through `handles`, in their order; each read takes its chunk
/// shared.
pub fn read_health(world: &CellWorld, handles: &[Handle]) -> Result<f32, Refused> {
    let hs = world.store::<Health>()?;
    let mut sum = 0.0f32;
    for &h in handles {
        let (a, row) = world.locate(h).ok_or(Refused::Missing)?;
        let column = hs.column(a).ok_or(Refused::Missing)?;
        let (c, r) = column.locate(row);
        let chunk = column
            .chunks
            .get(c)
            .ok_or(Refused::Missing)?
            .try_borrow()
            .map_err(|_| Refused::Conflict)?;
        sum += chunk.rows.get(r).ok_or(Refused::Missing)?.0;
    }
    Ok(sum)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::t1::{ChunkRule, bit};

    #[test]
    fn a_chunk_taken_exclusive_refuses_a_second_taker_without_waiting() {
        let mut w = World::new(ChunkRule {
            target_bytes: Some(64),
            min_rows: 4,
            max_rows: 64,
            spare_per_column: 1,
        });
        w.register::<Position>(true);
        w.register::<Velocity>(false);
        for _ in 0..10 {
            let _ = w.spawn(
                (
                    Position::default(),
                    Velocity {
                        x: 1.0,
                        y: 0.0,
                        z: 0.0,
                    },
                ),
                0,
            );
        }
        let a = w.matching(bit(t1::POSITION))[0];
        let cells = CellWorld::from_world(w);
        assert_eq!(chunk_count(&cells, a), Ok(3));
        assert_eq!(integrate_range(&cells, a, 0..3, 1.0, 2, false), Ok(()));
        let ps = cells.store::<Position>();
        assert!(ps.is_ok());
        let Ok(ps) = ps else { return };
        let held = ps.columns[0].chunks[1].borrow_mut();
        assert_eq!(
            integrate_range(&cells, a, 0..3, 1.0, 3, false),
            Err(Refused::Conflict)
        );
        drop(held);
        // The chunk before the conflict was written by the second task: the error stops the
        // task where it is, it does not undo.
        assert_eq!(ps.columns[0].chunks[0].borrow().rows[0].x, 2.0);
    }
}

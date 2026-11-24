//! Witness T1-B: the storage of T1 with its stores behind cells checked at run time, taken
//! shared by each task, and each chunk behind its own cell, taken exclusive (written) or shared
//! (read), never waiting: a borrow in conflict is an error returned, not a wait. The world is
//! shared by one `Arc` with persistent workers ([`crate::pool`]). The form B of the design
//! (§3.9), with `atomic_refcell` 0.1.14; safe Rust.
//!
//! Every store of the world is converted (in the loads: `Position`, `Velocity`, `Health` and
//! `Mass`), with the entity table and the shift of each column. Structural changes are not
//! measured on this form: they take a store exclusive, then reach its chunks by `get_mut`,
//! without an atomic operation.

use crate::components::{Health, Position, Velocity};
use crate::pool::{CacheLine, Pool, Task};
use crate::t1::{self, Chunk, Handle, Slot, Store, World};
use atomic_refcell::{AtomicRef, AtomicRefCell};
use std::any::Any;
use std::hint::black_box;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

/// A column whose chunks are each behind a cell, each cell on its own line of cache: two
/// workers that take two neighbouring chunks never write the same line.
pub struct CellColumn<T> {
    pub chunks: Vec<CacheLine<AtomicRefCell<Chunk<T>>>>,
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
                        chunks: chunks
                            .into_iter()
                            .map(|c| CacheLine(AtomicRefCell::new(c)))
                            .collect(),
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

    /// The prepared query of this type, once per pass: for each archetype the store knows, the
    /// cells of the chunks of its column and their shift, or nothing, written into `table`
    /// (emptied first).
    pub fn prepare<'a>(&'a self, table: &mut Vec<Option<CellPrepared<'a, T>>>) {
        table.clear();
        table.extend((0..self.column_of.len()).map(|a| {
            let column = self.column(a)?;
            Some(CellPrepared {
                chunks: &column.chunks,
                shift: column.shift,
            })
        }));
    }
}

/// What a prepared query keeps of one archetype: the cells of the chunks of its column and
/// their shift.
pub struct CellPrepared<'a, T> {
    chunks: &'a [CacheLine<AtomicRefCell<Chunk<T>>>],
    shift: u32,
}

/// A prepared table kept from one pass to the next, empty between them.
pub type CellTable<T> = Vec<Option<CellPrepared<'static, T>>>;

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

/// The two stores of an integration, taken shared once by a task, before its chunks.
pub struct IntegrationStores<'w> {
    positions: AtomicRef<'w, CellStore<Position>>,
    velocities: AtomicRef<'w, CellStore<Velocity>>,
}

impl CellWorld {
    /// The stores of `Position` and `Velocity`, taken shared: once per task.
    pub fn integration_stores(&self) -> Result<IntegrationStores<'_>, Refused> {
        Ok(IntegrationStores {
            positions: self.store::<Position>()?,
            velocities: self.store::<Velocity>()?,
        })
    }
}

impl IntegrationStores<'_> {
    /// `p += v * dt` over chunks `range` of the column of `archetype`: each chunk of positions
    /// taken exclusive and each chunk of velocities shared, marked at once. With
    /// `borrows_only`, the borrows alone, the loop left out (what the borrows cost). The
    /// versions of the column and the store are left to [`IntegrationStores::mark_written`],
    /// once per pass.
    pub fn integrate_range(
        &self,
        archetype: usize,
        range: Range<usize>,
        dt: f32,
        version: u64,
        borrows_only: bool,
    ) -> Result<(), Refused> {
        let (colp, colv) = (
            self.positions.column(archetype).ok_or(Refused::Missing)?,
            self.velocities.column(archetype).ok_or(Refused::Missing)?,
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
        Ok(())
    }

    /// After a pass: the column of each archetype of `archetypes` and the store of positions
    /// carry `version`, set once by the one who dispatched the pass.
    pub fn mark_written(&self, archetypes: &[usize], version: u64) -> Result<(), Refused> {
        for &a in archetypes {
            self.positions
                .column(a)
                .ok_or(Refused::Missing)?
                .version
                .fetch_max(version, Ordering::Relaxed);
        }
        self.positions.version.fetch_max(version, Ordering::Relaxed);
        Ok(())
    }
}

/// One pass of a task of T1-B on the workers (A7 and E): the step and the next version given
/// to the task through its `step` and `version`, the task run by every worker; the pass's
/// version when every worker answered and none counted a refused borrow in `refused`.
#[inline]
pub fn dispatch_pass<T: Task + 'static>(
    pool: &Pool,
    task: &Arc<T>,
    step: &AtomicU32,
    version: &AtomicU64,
    refused: &AtomicUsize,
    dt: f32,
) -> Option<u64> {
    step.store(dt.to_bits(), Ordering::Relaxed);
    let version = version.fetch_add(1, Ordering::Relaxed) + 1;
    let dispatched: Arc<dyn Task> = task.clone();
    (pool.run(&dispatched) && refused.load(Ordering::Relaxed) == 0).then_some(version)
}

/// After a pass of the positions of `archetype` (`version`: its version, `None` when it
/// failed): the versions of the column and the store set once, by the one who dispatched it;
/// whether the pass did its work.
#[inline]
pub fn mark_pass_written(world: &CellWorld, archetype: usize, version: Option<u64>) -> bool {
    version.is_some_and(|version| {
        world
            .integration_stores()
            .and_then(|stores| stores.mark_written(&[archetype], version))
            .is_ok()
    })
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

/// The same sum by the prepared query (made once per pass, `kept` holding its room between
/// passes): entity table, prepared table, chunk taken shared, row.
pub fn read_health_prepared(
    world: &CellWorld,
    handles: &[Handle],
    kept: &mut CellTable<Health>,
) -> Result<f32, Refused> {
    let hs = world.store::<Health>()?;
    let mut table: Vec<Option<CellPrepared<'_, Health>>> = std::mem::take(kept);
    hs.prepare(&mut table);
    let sum = sum_prepared(world, handles, &table);
    *kept = t1::recycled(table);
    sum
}

fn sum_prepared(
    world: &CellWorld,
    handles: &[Handle],
    table: &[Option<CellPrepared<'_, Health>>],
) -> Result<f32, Refused> {
    let mut sum = 0.0f32;
    for &h in handles {
        let (a, row) = world.locate(h).ok_or(Refused::Missing)?;
        let column = table
            .get(a)
            .and_then(Option::as_ref)
            .ok_or(Refused::Missing)?;
        let chunk = column
            .chunks
            .get(row >> column.shift)
            .ok_or(Refused::Missing)?
            .try_borrow()
            .map_err(|_| Refused::Conflict)?;
        let r = row & ((1usize << column.shift) - 1);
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
            segment_blocks: 4,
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
        let stores = cells.integration_stores();
        assert!(stores.is_ok());
        let Ok(stores) = stores else { return };
        assert_eq!(stores.integrate_range(a, 0..3, 1.0, 2, false), Ok(()));
        assert_eq!(stores.mark_written(&[a], 2), Ok(()));
        let ps = cells.store::<Position>();
        assert!(ps.is_ok());
        let Ok(ps) = ps else { return };
        assert_eq!(ps.columns[0].version.load(Ordering::Relaxed), 2);
        let held = ps.columns[0].chunks[1].borrow_mut();
        assert_eq!(
            stores.integrate_range(a, 0..3, 1.0, 3, false),
            Err(Refused::Conflict)
        );
        drop(held);
        // The chunk before the conflict was written by the second task: the error stops the
        // task where it is, it does not undo.
        assert_eq!(ps.columns[0].chunks[0].borrow().rows[0].x, 2.0);
    }
}

//! The handles that stand for an entity not made yet (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md §3.8): the pending
//! entities of a lane and the local references of a creation batch, two families that never
//! meet; and the size of a deferred record.

use core::num::NonZeroU32;

use t3dd_base::RawHandle;

use crate::deferred::lanes::{
    MOST_SECTIONS, Op, Record, local_handle, local_place, pending_handle, pending_handle_of,
    pending_rank,
};
use crate::entity::EntityHandle;
use crate::registry::error::EcsError;

/// A handle of the index `index` and the generation `generation`.
fn handle(index: u32, generation: u32) -> Result<EntityHandle, EcsError> {
    let generation = NonZeroU32::new(generation).ok_or(EcsError::Full)?;
    Ok(EntityHandle::from_raw(RawHandle::new(index, generation)))
}

/// A pending entity goes and comes back by its handle, up to the last rank a handle holds;
/// the rank past it has no handle, and stands as the dangling reference, which stands for no
/// pending entity.
#[test]
fn a_pending_handle_comes_back_to_its_rank() -> Result<(), EcsError> {
    for rank in [0, 1, 7, 65_536, u32::MAX - 2] {
        assert_eq!(pending_rank(pending_handle(rank)?), Some(rank), "{rank}");
        assert_eq!(pending_handle_of(rank), pending_handle(rank)?);
    }
    assert_eq!(pending_handle(u32::MAX - 1), Err(EcsError::Full));
    assert_eq!(pending_handle(u32::MAX), Err(EcsError::Full));
    assert_eq!(pending_handle_of(u32::MAX - 1), EntityHandle::DANGLING);
    assert_eq!(pending_rank(EntityHandle::DANGLING), None);
    Ok(())
}

/// A local reference of a creation batch goes and comes back by its handle, to the last
/// section and the last row; a section past the last, or a row past what a generation holds,
/// has none. The dangling reference is no local reference.
#[test]
fn a_local_handle_comes_back_to_its_place() -> Result<(), EcsError> {
    let last = MOST_SECTIONS - 1;
    for (section, row) in [(0, 0), (0, 1), (5, 7), (last, 0), (last, u32::MAX - 1)] {
        let local = local_handle(section, row)?;
        assert_eq!(local_place(local), Some((section, row)), "{section} {row}");
    }
    assert_eq!(local_handle(MOST_SECTIONS, 0), Err(EcsError::Full));
    assert_eq!(local_handle(0, u32::MAX), Err(EcsError::Full));
    assert_eq!(local_place(EntityHandle::DANGLING), None);
    Ok(())
}

/// The two families never meet: a pending entity is never read as a local reference, a local
/// reference never as a pending entity, and a handle under the band of the local references
/// (the highest index the table may hand out) as neither.
#[test]
fn pending_and_local_handles_never_mix() -> Result<(), EcsError> {
    let last = MOST_SECTIONS - 1;
    for rank in [0, 1, 65_535, u32::MAX - 2] {
        assert_eq!(local_place(pending_handle(rank)?), None, "{rank}");
    }
    for (section, row) in [(0, 0), (1, 2), (last, 0), (last, u32::MAX - 1)] {
        assert_eq!(
            pending_rank(local_handle(section, row)?),
            None,
            "{section} {row}"
        );
    }
    // The index just under that of the last section.
    let lowest = local_handle(last, 0)?.raw().index();
    let below = handle(lowest - 1, 3)?;
    assert_eq!(local_place(below), None);
    assert_eq!(pending_rank(below), None);
    Ok(())
}

/// What a deferred record weighs, its action and its key of order (row, rank): the cost of
/// a lane per record, which the memory of the design counts.
#[test]
fn a_record_keeps_its_size() {
    assert_eq!(size_of::<Op>(), 24);
    assert_eq!(size_of::<Record>(), 32);
}

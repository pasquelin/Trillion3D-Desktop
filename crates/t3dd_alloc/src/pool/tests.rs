use t3dd_base::{GIB, KIB};

use super::*;
use crate::account::declare_account;
use crate::arena::tests::Dropped;

use t3dd_base::test_support::Outcome;

fn limits(
    layout: PoolLayout,
    slots: u32,
    initial: u32,
    max: u32,
    overflow: PoolOverflow,
) -> PoolLimits {
    PoolLimits {
        layout,
        slots_per_block: slots,
        initial_blocks: initial,
        max_blocks: max,
        overflow,
    }
}

/// A pool of 64 KiB blocks under a 96 GiB ceiling, with room for 10 000 to start.
fn blocks_sizing() -> PoolSizing {
    PoolSizing {
        layout: PoolLayout::Blocks,
        overflow: PoolOverflow::GrowAndReport,
        block_bytes: 64 * KIB,
        min_slots_per_block: 16,
        max_bytes: 96 * GIB,
        initial_slots: 10_000,
    }
}

/// Inserts each of `values`, in order; returns their handles.
fn fill(pool: &mut Pool<u32>, values: core::ops::Range<u32>) -> Result<Vec<RawHandle>, String> {
    values
        .map(|value| pool.insert(value).map_err(|full| full.to_string()))
        .collect()
}

#[test]
fn objects_never_move_when_the_pool_grows() -> Outcome {
    let account = declare_account("test.pool.no_move")?;
    let mut pool = Pool::new(
        account,
        limits(PoolLayout::Blocks, 16, 1, 1024, PoolOverflow::GrowAndReport),
    )?;
    let first = pool.insert([7_u64; 4]).map_err(|full| full.to_string())?;
    let address = pool
        .get(first)
        .map(|value| core::ptr::from_ref(value).addr());
    for at in 0..10_000_u64 {
        pool.insert([at; 4]).map_err(|full| full.to_string())?;
    }
    assert_eq!(
        pool.get(first)
            .map(|value| core::ptr::from_ref(value).addr()),
        address
    );
    assert_eq!(pool.get(first), Some(&[7; 4]));
    assert_eq!(pool.len(), 10_001);
    assert!(pool.stats().growths >= 600);
    Ok(())
}

#[test]
fn a_stale_handle_never_reads_again() -> Outcome {
    for layout in [PoolLayout::Blocks, PoolLayout::Flat] {
        let account = declare_account("test.pool.stale")?;
        let mut pool = Pool::new(account, limits(layout, 16, 2, 2, PoolOverflow::Refuse))?;
        let handle = pool.insert(1_u32).map_err(|full| full.to_string())?;
        assert_eq!(pool.remove(handle), Some(1));
        assert_eq!(pool.get(handle), None);
        assert_eq!(pool.remove(handle), None);
        let again = pool.insert(2).map_err(|full| full.to_string())?;
        assert_eq!(
            again.index(),
            handle.index(),
            "{layout:?}: the slot serves again"
        );
        assert_ne!(again.generation(), handle.generation());
        assert_eq!(pool.get(handle), None);
        assert_eq!(pool.get_mut(handle), None, "{layout:?}");
        assert_eq!(pool.get(again), Some(&2));
        if let Some(value) = pool.get_mut(again) {
            *value = 3;
        }
        assert_eq!(pool.get(again), Some(&3));
    }
    Ok(())
}

#[test]
fn the_flat_layout_refuses_every_growth() -> Outcome {
    let account = declare_account("test.pool.flat")?;
    let refused = Pool::<u8>::new(
        account,
        limits(PoolLayout::Flat, 16, 1, 4, PoolOverflow::GrowAndReport),
    );
    assert_eq!(refused.err(), Some(PoolLimitsError::LayoutNeedsRefuse));
    assert_eq!(
        PoolLimitsError::LayoutNeedsRefuse.code(),
        codes::POOL_LAYOUT_NEEDS_REFUSE
    );
    assert!(
        PoolLimitsError::LayoutNeedsRefuse
            .to_string()
            .contains("refuse")
    );

    let mut pool = Pool::new(
        account,
        limits(PoolLayout::Flat, 16, 2, 2, PoolOverflow::Refuse),
    )?;
    for value in 0..32_u8 {
        pool.insert(value).map_err(|full| full.to_string())?;
    }
    let full = pool
        .insert(99)
        .err()
        .map(|full| (full.value, full.capacity_slots, full.code()));
    assert_eq!(full, Some((99, 32, codes::POOL_FULL)));
    // Asked to grow by its owner, it refuses the limits and stays as it was: a flat pool
    // never grows.
    let before = pool.limits;
    assert_eq!(
        pool.set_limits(1000, PoolOverflow::GrowAndReport),
        Err(PoolLimitsError::LayoutNeedsRefuse)
    );
    assert_eq!(pool.limits, before);
    assert!(pool.insert(100).is_err());
    assert_eq!(pool.stats().growths, 0);
    assert_eq!(pool.release_free_blocks(), 0);
    Ok(())
}

#[test]
fn refuse_never_grows_and_the_ceiling_holds() -> Outcome {
    let account = declare_account("test.pool.refuse")?;
    let mut refuse = Pool::new(
        account,
        limits(PoolLayout::Blocks, 16, 1, 8, PoolOverflow::Refuse),
    )?;
    for value in 0..16_u32 {
        refuse.insert(value).map_err(|full| full.to_string())?;
    }
    assert!(refuse.insert(16).is_err());
    assert_eq!(refuse.capacity_slots(), 16);

    let mut capped = Pool::new(
        account,
        limits(PoolLayout::Blocks, 16, 1, 2, PoolOverflow::GrowAndReport),
    )?;
    for value in 0..32_u32 {
        capped.insert(value).map_err(|full| full.to_string())?;
    }
    let full = capped.insert(32).err();
    assert_eq!(full.as_ref().map(|full| full.max_blocks), Some(2));
    assert!(full.is_some_and(|full| full.to_string().contains("memory.pool.max_bytes")));
    assert_eq!(capped.stats().growths, 1);
    Ok(())
}

#[test]
fn a_given_back_block_keeps_its_generations() -> Outcome {
    let account = declare_account("test.pool.given_back")?;
    let mut pool = Pool::new(
        account,
        limits(PoolLayout::Blocks, 16, 1, 16, PoolOverflow::GrowAndReport),
    )?;
    let mut handles = Vec::new();
    for value in 0..48_u32 {
        handles.push(pool.insert(value).map_err(|full| full.to_string())?);
    }
    let reserved = account.stats().reserved_bytes;
    // Empty the second block entirely.
    for handle in &handles[16..32] {
        assert!(pool.remove(*handle).is_some());
    }
    let given = pool.release_free_blocks();
    assert_eq!(given, 16 * (Pool::<u32>::slot_bytes() - 4));
    assert_eq!(account.stats().reserved_bytes, reserved - given as u64);
    let stats = pool.stats();
    assert_eq!(
        (stats.blocks_held, stats.blocks_given_back, stats.live),
        (2, 1, 32)
    );
    // The stale handles of the given-back block stay stale, even once it is taken again.
    for handle in &handles[16..32] {
        assert_eq!(pool.get(*handle), None);
    }
    let mut again = Vec::new();
    for value in 100..116_u32 {
        again.push(pool.insert(value).map_err(|full| full.to_string())?);
    }
    assert_eq!(pool.stats().blocks_given_back, 0);
    for handle in &handles[16..32] {
        assert_eq!(pool.get(*handle), None);
        assert_eq!(pool.remove(*handle), None);
    }
    for (handle, value) in again.iter().zip(100..) {
        assert_eq!(pool.get(*handle), Some(&value));
    }
    // The other values never moved.
    for (handle, value) in handles[..16]
        .iter()
        .chain(&handles[32..])
        .zip((0..16).chain(32..48))
    {
        assert_eq!(pool.get(*handle), Some(&value));
    }
    assert_eq!(pool.iter().count(), 48);
    Ok(())
}

#[test]
fn iteration_gives_every_value_with_its_handle() -> Outcome {
    for layout in [PoolLayout::Blocks, PoolLayout::Flat] {
        let account = declare_account("test.pool.iter")?;
        let mut pool = Pool::new(account, limits(layout, 16, 4, 4, PoolOverflow::Refuse))?;
        let handles = fill(&mut pool, 0..40)?;
        for handle in handles.iter().step_by(3) {
            pool.remove(*handle);
        }
        let mut seen: Vec<_> = pool
            .iter()
            .map(|(handle, value)| (handle, *value))
            .collect();
        seen.sort_by_key(|(_, value)| *value);
        let expected: Vec<_> = handles
            .iter()
            .zip(0..)
            .filter(|(_, value)| value % 3 != 0)
            .map(|(handle, value)| (*handle, value))
            .collect();
        assert_eq!(seen, expected, "{layout:?}");
    }
    Ok(())
}

#[test]
fn iteration_passes_over_empty_blocks_and_keeps_a_lone_value() -> Outcome {
    let account = declare_account("test.pool.iter_empty")?;
    let mut pool = Pool::new(
        account,
        limits(PoolLayout::Blocks, 16, 3, 3, PoolOverflow::Refuse),
    )?;
    let handles = fill(&mut pool, 0..48)?;
    // The first block keeps one value, the second none, the third one value with a
    // retired slot beside it.
    let keep = [handles[5], handles[40]];
    let retiring = spend(&mut pool, handles[41])?;
    assert_eq!(pool.remove(retiring), Some(41));
    for handle in handles
        .iter()
        .filter(|handle| !keep.contains(handle) && handle.index() != retiring.index())
    {
        assert!(pool.remove(*handle).is_some());
    }
    assert_eq!(pool.stats().retired_slots, 1);
    let seen: Vec<_> = pool
        .iter()
        .map(|(handle, value)| (handle, *value))
        .collect();
    assert_eq!(seen, [(keep[0], 5), (keep[1], 40)]);
    Ok(())
}

#[test]
fn the_capacity_follows_the_blocks_held() -> Outcome {
    let account = declare_account("test.pool.capacity")?;
    let mut pool = Pool::new(
        account,
        limits(PoolLayout::Blocks, 16, 2, 3, PoolOverflow::GrowAndReport),
    )?;
    let held_slots = |pool: &Pool<u32>| u64::from(pool.stats().blocks_held) * 16;
    assert_eq!(pool.capacity_slots(), 32);
    // A new block.
    let handles = fill(&mut pool, 0..48)?;
    assert_eq!(pool.capacity_slots(), 48);
    // Two blocks given back.
    for handle in handles[..16].iter().chain(&handles[32..]) {
        assert!(pool.remove(*handle).is_some());
    }
    assert!(pool.release_free_blocks() > 0);
    assert_eq!(pool.capacity_slots(), 16);
    assert_eq!(pool.capacity_slots(), held_slots(&pool));
    // Both taken back, then the ceiling: the refusal names the capacity held.
    for value in 0..32_u32 {
        pool.insert(value).map_err(|full| full.to_string())?;
        assert_eq!(pool.capacity_slots(), held_slots(&pool));
    }
    assert_eq!(pool.capacity_slots(), 48);
    let full = pool.insert(99).err().map(|full| full.capacity_slots);
    assert_eq!(full, Some(48));
    Ok(())
}

#[test]
fn limits_from_sizing() -> Outcome {
    let sizing = blocks_sizing();
    let limits = PoolLimits::for_type::<[u64; 8]>(&sizing)?;
    let slot = Pool::<[u64; 8]>::slot_bytes() as u64;
    assert!(limits.slots_per_block.is_power_of_two());
    // The slots that fill 64 KiB, to the next power of two.
    let block = u64::from(limits.slots_per_block) * slot;
    assert!((64 * KIB..128 * KIB).contains(&block), "{block}");
    assert!(u64::from(limits.initial_blocks) * u64::from(limits.slots_per_block) >= 10_000);
    assert!(u64::from(limits.max_blocks) * u64::from(limits.slots_per_block) <= 1 << 32);
    assert!(limits.max_blocks >= limits.initial_blocks);
    let pool = Pool::<[u64; 8]>::new(declare_account("test.pool.sizing")?, limits)?;
    assert!(pool.capacity_slots() >= 10_000);
    Ok(())
}

#[test]
fn new_limits_are_refused_only_for_a_flat_pool_asked_to_grow() -> Outcome {
    let account = declare_account("test.pool.set_limits")?;
    let mut flat = Pool::<u32>::new(
        account,
        limits(PoolLayout::Flat, 16, 2, 2, PoolOverflow::Refuse),
    )?;
    let before = flat.limits;
    // `grow_and_report` on a flat pool: refused, with its code, nothing written.
    let refused = flat.set_limits(8, PoolOverflow::GrowAndReport);
    assert_eq!(refused, Err(PoolLimitsError::LayoutNeedsRefuse));
    assert_eq!(
        refused.err().map(|refused| refused.code()),
        Some(codes::POOL_LAYOUT_NEEDS_REFUSE)
    );
    assert_eq!(flat.limits, before);
    // `refuse` on a flat pool: taken.
    flat.set_limits(8, PoolOverflow::Refuse)?;
    assert_eq!(flat.limits.overflow, PoolOverflow::Refuse);
    assert_eq!(flat.limits.max_blocks, 8);
    // A pool of blocks takes both.
    let mut blocks = Pool::<u32>::new(
        account,
        limits(PoolLayout::Blocks, 16, 2, 2, PoolOverflow::Refuse),
    )?;
    blocks.set_limits(8, PoolOverflow::GrowAndReport)?;
    assert_eq!(blocks.limits.overflow, PoolOverflow::GrowAndReport);
    assert_eq!(blocks.limits.max_blocks, 8);
    blocks.set_limits(4, PoolOverflow::Refuse)?;
    assert_eq!(blocks.limits.overflow, PoolOverflow::Refuse);
    assert_eq!(blocks.limits.max_blocks, 4);
    Ok(())
}

#[test]
fn a_ceiling_under_the_initial_blocks_is_refused_not_raised() -> Outcome {
    let sizing = blocks_sizing();
    let fits = PoolLimits::for_type::<[u64; 8]>(&sizing)?;
    let slot = Pool::<[u64; 8]>::slot_bytes() as u64;
    let start_bytes = u64::from(fits.initial_blocks) * u64::from(fits.slots_per_block) * slot;
    // Exactly the initial blocks: taken, and the ceiling is the start.
    let exact = PoolLimits::for_type::<[u64; 8]>(&PoolSizing {
        max_bytes: start_bytes,
        ..sizing
    })?;
    assert_eq!(exact.max_blocks, exact.initial_blocks);
    // A byte less: refused with the bytes it takes, never raised to them.
    let refused = PoolLimits::for_type::<[u64; 8]>(&PoolSizing {
        max_bytes: start_bytes - 1,
        ..sizing
    });
    let expected = PoolLimitsError::MaxBytesUnderStart {
        max_bytes: start_bytes - 1,
        start_bytes,
    };
    assert_eq!(refused, Err(expected));
    assert_eq!(expected.code(), codes::POOL_LIMITS_INVALID);
    assert!(
        expected
            .to_string()
            .contains(&format!("{start_bytes} bytes or more"))
    );
    Ok(())
}

#[test]
fn invalid_limits_are_refused() -> Outcome {
    let account = declare_account("test.pool.invalid")?;
    let cases = [
        (
            limits(PoolLayout::Blocks, 12, 1, 1, PoolOverflow::Refuse),
            PoolLimitsError::SlotsNotPowerOfTwo,
        ),
        (
            limits(PoolLayout::Blocks, 16, 0, 1, PoolOverflow::Refuse),
            PoolLimitsError::NoBlock,
        ),
        (
            limits(PoolLayout::Blocks, 16, 2, 1, PoolOverflow::Refuse),
            PoolLimitsError::CeilingUnderStart,
        ),
        (
            limits(
                PoolLayout::Blocks,
                1 << 31,
                1,
                3,
                PoolOverflow::GrowAndReport,
            ),
            PoolLimitsError::PastHandleSpace,
        ),
    ];
    for (limits, error) in cases {
        assert_eq!(Pool::<u8>::new(account, limits).err(), Some(error));
        assert_eq!(error.code(), codes::POOL_LIMITS_INVALID);
    }
    Ok(())
}

#[test]
fn a_dropped_pool_gives_its_tag_back() -> Outcome {
    let account = declare_account("test.pool.drop")?;
    let pool = Pool::<u64>::new(
        account,
        limits(PoolLayout::Blocks, 16, 3, 3, PoolOverflow::Refuse),
    )?;
    assert_eq!(account.stats().blocks, 3);
    drop(pool);
    assert_eq!(account.stats().reserved_bytes, 0);
    assert_eq!(account.stats().blocks, 0);
    Ok(())
}

#[test]
fn a_refuse_pool_gives_nothing_back_at_a_trim() -> Outcome {
    let account = declare_account("test.pool.refuse_trim")?;
    let mut pool = Pool::<u32>::new(
        account,
        limits(PoolLayout::Blocks, 16, 4, 4, PoolOverflow::Refuse),
    )?;
    assert_eq!(pool.release_free_blocks(), 0);
    let stats = pool.stats();
    assert_eq!((stats.blocks_held, stats.blocks_given_back), (4, 0));
    assert_eq!(pool.capacity_slots(), 64);
    // Its whole capacity stays usable, with no growth.
    for value in 0..64 {
        pool.insert(value).map_err(|full| full.to_string())?;
    }
    assert_eq!(pool.stats().growths, 0);
    Ok(())
}

#[test]
fn a_pool_that_turns_to_refuse_takes_its_blocks_back() -> Outcome {
    let account = declare_account("test.pool.turns_refuse")?;
    let mut pool = Pool::<u32>::new(
        account,
        limits(PoolLayout::Blocks, 16, 4, 4, PoolOverflow::GrowAndReport),
    )?;
    assert_eq!(
        pool.release_free_blocks(),
        4 * 16 * (Pool::<u32>::slot_bytes() - 4)
    );
    assert_eq!(pool.capacity_slots(), 0);
    pool.set_limits(4, PoolOverflow::Refuse)?;
    assert_eq!(pool.capacity_slots(), 64);
    assert_eq!(pool.stats().blocks_given_back, 0);
    for value in 0..64 {
        pool.insert(value).map_err(|full| full.to_string())?;
    }
    assert!(pool.insert(64).is_err());
    Ok(())
}

#[test]
fn a_flat_pool_is_one_block() -> Outcome {
    let account = declare_account("test.pool.flat_one_block")?;
    let pool = Pool::<u64>::new(
        account,
        limits(PoolLayout::Flat, 16, 4, 4, PoolOverflow::Refuse),
    )?;
    assert_eq!((pool.stats().blocks_held, pool.stats().max_blocks), (1, 1));
    assert_eq!(account.stats().blocks, 1);
    assert_eq!(
        account.stats().reserved_bytes,
        u64::try_from(64 * Pool::<u64>::slot_bytes())?
    );
    assert_eq!(pool.capacity_slots(), 64);
    drop(pool);
    assert_eq!(
        (account.stats().reserved_bytes, account.stats().blocks),
        (0, 0)
    );
    Ok(())
}

#[test]
fn a_block_taken_back_keeps_its_retired_slots_out() -> Outcome {
    let account = declare_account("test.pool.retired_back")?;
    let mut pool = Pool::<u32>::new(
        account,
        limits(PoolLayout::Blocks, 16, 1, 1, PoolOverflow::GrowAndReport),
    )?;
    // Bring one occupant to the last generation, then remove it: its slot retires.
    let (first, _) = retire_one(&mut pool)?;
    assert!(pool.release_free_blocks() > 0);
    assert_eq!(pool.stats().retired_slots, 1);
    // Taken back: 15 slots serve, the retired one never.
    let mut handles = Vec::new();
    for value in 0..15 {
        handles.push(pool.insert(value).map_err(|full| full.to_string())?);
    }
    assert!(pool.insert(15).is_err());
    assert!(handles.iter().all(|handle| handle.index() != first.index()));
    assert_eq!(pool.stats().retired_slots, 1);
    Ok(())
}

#[test]
fn a_block_of_retired_slots_only_is_never_taken_back() -> Outcome {
    let account = declare_account("test.pool.spent_block")?;
    let mut pool = Pool::<u32>::new(
        account,
        limits(PoolLayout::Blocks, 2, 1, 2, PoolOverflow::GrowAndReport),
    )?;
    // Both slots of the first block retire, then the block is given back.
    retire_one(&mut pool)?;
    let second = pool.insert(1).map_err(|full| full.to_string())?;
    let second = spend(&mut pool, second)?;
    assert_eq!(pool.remove(second), Some(1));
    assert_eq!(pool.stats().retired_slots, 2);
    assert!(pool.release_free_blocks() > 0);
    // A growth appends a new block: the spent one is not made again.
    pool.insert(2).map_err(|full| full.to_string())?;
    let stats = pool.stats();
    assert_eq!((stats.blocks_held, stats.blocks_given_back), (1, 1));
    assert_eq!(stats.retired_slots, 2);
    // A pool that may no longer grow takes back its blocks given back: not the spent one,
    // whose bytes would serve nothing.
    let before = account.stats().reserved_bytes;
    pool.set_limits(2, PoolOverflow::Refuse)
        .map_err(|refused| refused.to_string())?;
    assert_eq!(pool.stats().blocks_held, 1);
    assert_eq!(account.stats().reserved_bytes, before);
    Ok(())
}

/// Brings the occupant of `handle` to the last generation, in either layout.
fn spend<T>(pool: &mut Pool<T>, handle: RawHandle) -> Outcome<RawHandle> {
    let spent = match &mut pool.storage {
        Storage::Blocks(store) => store.spend_generation_for_test(handle),
        Storage::Flat(store) => store.spend_generation_for_test(handle),
    };
    Ok(spent.ok_or("the occupant is found")?)
}

/// Inserts one occupant, brings it to the last generation and removes it, so its slot
/// retires; returns its first and last handles.
fn retire_one(pool: &mut Pool<u32>) -> Outcome<(RawHandle, RawHandle)> {
    let first = pool.insert(0).map_err(|full| full.to_string())?;
    let last = spend(pool, first)?;
    assert_eq!(pool.remove(last), Some(0));
    assert_eq!(pool.stats().retired_slots, 1);
    Ok((first, last))
}

/// `handle` with another generation.
fn with_generation(handle: RawHandle, generation: u32) -> Outcome<RawHandle> {
    let generation = core::num::NonZeroU32::new(generation).ok_or("a generation is not zero")?;
    Ok(RawHandle::new(handle.index(), generation))
}

#[test]
fn a_retired_slot_of_a_flat_pool_never_serves_again() -> Outcome {
    let account = declare_account("test.pool.flat_retired")?;
    let mut pool = Pool::new(
        account,
        limits(PoolLayout::Flat, 16, 1, 1, PoolOverflow::Refuse),
    )?;
    let (first, last) = retire_one(&mut pool)?;
    assert_eq!(pool.get(last), None);
    // 15 slots serve, the retired one never.
    for value in 1..16 {
        let handle = pool.insert(value).map_err(|full| full.to_string())?;
        assert_ne!(handle.index(), first.index());
    }
    assert!(pool.insert(16).is_err());
    assert_eq!(pool.stats().retired_slots, 1);
    Ok(())
}

#[test]
fn a_full_block_finds_room_after_a_removal_without_growing() -> Outcome {
    let account = declare_account("test.pool.full_block_room")?;
    let mut pool = Pool::new(
        account,
        limits(PoolLayout::Blocks, 16, 2, 8, PoolOverflow::GrowAndReport),
    )?;
    let handles = fill(&mut pool, 0..32)?;
    // Both blocks full; a slot of the first one is freed, then taken again, twice: the
    // second time from a slot that has already served again.
    let freed = handles[3];
    for cycle in 0..2_u32 {
        let handle = if cycle == 0 {
            freed
        } else {
            with_generation(freed, 2 * cycle + 1)?
        };
        assert!(pool.remove(handle).is_some(), "{cycle}");
        let again = pool.insert(cycle).map_err(|full| full.to_string())?;
        assert_eq!(again.index(), freed.index(), "{cycle}");
    }
    assert_eq!((pool.stats().growths, pool.capacity_slots()), (0, 32));
    Ok(())
}

#[test]
fn forged_handles_find_nothing() -> Outcome {
    for layout in [PoolLayout::Blocks, PoolLayout::Flat] {
        let account = declare_account("test.pool.forged")?;
        let mut pool = Pool::new(account, limits(layout, 16, 1, 2, PoolOverflow::Refuse))?;
        let held = pool.insert(7_u32).map_err(|full| full.to_string())?;
        let past_the_table = RawHandle::new(1 << 20, held.generation());
        let last_generation = with_generation(held, u32::MAX)?;
        let next_generation = with_generation(held, held.generation().get() + 2)?;
        for forged in [past_the_table, last_generation, next_generation] {
            assert_eq!(pool.get(forged), None, "{layout:?} {forged:?}");
            assert_eq!(pool.get_mut(forged), None, "{layout:?} {forged:?}");
            assert_eq!(pool.remove(forged), None, "{layout:?} {forged:?}");
        }
        assert_eq!(pool.get(held), Some(&7));
        assert_eq!(pool.len(), 1);
    }
    // A handle into a block given back.
    let account = declare_account("test.pool.forged_given_back")?;
    let mut pool = Pool::new(
        account,
        limits(PoolLayout::Blocks, 16, 2, 2, PoolOverflow::GrowAndReport),
    )?;
    let in_second = fill(&mut pool, 0..32)?;
    for handle in &in_second[16..] {
        pool.remove(*handle);
    }
    assert!(pool.release_free_blocks() > 0);
    let into_given_back = with_generation(in_second[20], 1)?;
    assert_eq!(pool.get(into_given_back), None);
    assert_eq!(pool.get_mut(into_given_back), None);
    assert_eq!(pool.remove(into_given_back), None);
    assert_eq!(pool.len(), 16);
    Ok(())
}

#[test]
fn a_block_taken_back_gives_each_slot_its_own_generation() -> Outcome {
    let account = declare_account("test.pool.generations_back")?;
    let mut pool = Pool::new(
        account,
        limits(PoolLayout::Blocks, 16, 1, 1, PoolOverflow::GrowAndReport),
    )?;
    // Slot `at` is used `at + 1` times: each ends at its own free generation, 2 × (at + 1).
    let mut last_handles = Vec::new();
    for at in 0..16_u32 {
        let mut handle = pool.insert(at).map_err(|full| full.to_string())?;
        for _ in 0..at {
            pool.remove(handle);
            handle = pool.insert(at).map_err(|full| full.to_string())?;
        }
        last_handles.push(handle);
    }
    for handle in &last_handles {
        pool.remove(*handle);
    }
    assert!(pool.release_free_blocks() > 0);
    // Taken back by insertions: each slot's next occupant is one generation past its own.
    let mut seen: Vec<(u32, u32)> = (0..16_u32)
        .map(|value| {
            pool.insert(value)
                .map(|handle| (handle.index(), handle.generation().get()))
                .map_err(|full| full.to_string())
        })
        .collect::<Result<_, _>>()?;
    seen.sort_unstable();
    let expected: Vec<(u32, u32)> = last_handles
        .iter()
        .map(|handle| (handle.index(), handle.generation().get() + 2))
        .collect();
    assert_eq!(seen, expected);
    for handle in &last_handles {
        assert_eq!(pool.get(*handle), None);
    }
    Ok(())
}

#[test]
fn the_tag_follows_a_block_taken_back_and_a_pool_dropped_with_blocks_given_back() -> Outcome {
    let account = declare_account("test.pool.tag_back")?;
    let slot = Pool::<u32>::slot_bytes();
    let mut pool = Pool::new(
        account,
        limits(PoolLayout::Blocks, 16, 3, 3, PoolOverflow::GrowAndReport),
    )?;
    let block_bytes = u64::try_from(16 * slot)?;
    let full_bytes = 3 * block_bytes;
    assert_eq!(account.stats().reserved_bytes, full_bytes);
    let handles = fill(&mut pool, 0..48)?;
    for handle in &handles[..32] {
        pool.remove(*handle);
    }
    // Two blocks given back: each keeps a generation a slot.
    pool.release_free_blocks();
    let generations_bytes = u64::try_from(16 * size_of::<u32>())?;
    let two_back = full_bytes - 2 * block_bytes + 2 * generations_bytes;
    assert_eq!(account.stats().reserved_bytes, two_back);
    // One taken back: its slots again.
    pool.insert(99).map_err(|full| full.to_string())?;
    let one_back = full_bytes - block_bytes + generations_bytes;
    assert_eq!(account.stats().reserved_bytes, one_back);
    assert_eq!(account.stats().blocks, 3);
    // Dropped with a block given back: the tag is flat again.
    drop(pool);
    assert_eq!(
        (account.stats().reserved_bytes, account.stats().blocks),
        (0, 0)
    );
    Ok(())
}

#[test]
fn each_value_is_dropped_once() -> Outcome {
    for layout in [PoolLayout::Blocks, PoolLayout::Flat] {
        let account = declare_account("test.pool.drops")?;
        let drops = core::cell::Cell::new(0);
        let mut pool = Pool::new(account, limits(layout, 16, 1, 1, PoolOverflow::Refuse))?;
        let handles: Vec<_> = (0..10)
            .map(|_| {
                pool.insert(Dropped(&drops))
                    .map_err(|full| full.to_string())
            })
            .collect::<Result<_, _>>()?;
        // A removal hands the value out: dropped there, once.
        let removed = pool.remove(handles[0]);
        assert_eq!(drops.get(), 0, "{layout:?}");
        drop(removed);
        assert_eq!(drops.get(), 1, "{layout:?}");
        // The pool drops the values it holds, each once.
        drop(pool);
        assert_eq!(drops.get(), 10, "{layout:?}");
    }
    Ok(())
}

/// The cards of the pools under `account`: the directory is the one of the process, shared by
/// the tests that run together.
fn cards_of(account: MemoryAccount) -> Vec<PoolStats> {
    pools().filter(|card| card.account == account).collect()
}

#[test]
fn the_directory_shows_each_living_pool_under_its_tag() -> Outcome {
    let account = declare_account("test.pool.directory")?;
    let grows = limits(PoolLayout::Blocks, 16, 1, 1024, PoolOverflow::GrowAndReport);
    let mut first = Pool::<u32>::new(account, grows)?;
    let second = Pool::<u32>::new(
        account,
        limits(PoolLayout::Flat, 16, 2, 2, PoolOverflow::Refuse),
    )?;
    let cards = cards_of(account);
    assert_eq!(cards.len(), 2);
    assert!(cards.contains(&first.stats()) && cards.contains(&second.stats()));

    // A growth, blocks given back and new limits are shown at once.
    let handles = fill(&mut first, 0..33)?;
    assert_eq!(first.stats().growths, 2);
    assert!(cards_of(account).contains(&first.stats()));
    for handle in &handles {
        first.remove(*handle);
    }
    assert!(first.release_free_blocks() > 0);
    assert!(cards_of(account).contains(&first.stats()));
    first.set_limits(512, PoolOverflow::GrowAndReport)?;
    assert!(cards_of(account).contains(&first.stats()));

    drop(first);
    assert_eq!(cards_of(account), [second.stats()]);
    drop(second);
    assert_eq!(cards_of(account), []);
    Ok(())
}

#[test]
fn the_directory_holds_more_pools_than_a_page() -> Outcome {
    let account = declare_account("test.pool.many")?;
    let one = limits(PoolLayout::Flat, 1, 1, 1, PoolOverflow::Refuse);
    let many = (0..200)
        .map(|_| Pool::<u8>::new(account, one))
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(cards_of(account).len(), many.len());
    Ok(())
}

#[test]
fn publishing_pool_counts_costs_nothing_per_insert() -> Outcome {
    let account = declare_account("test.pool.publish_cost")?;
    let mut pool = Pool::<u32>::new(
        account,
        limits(PoolLayout::Blocks, 1024, 1, 4, PoolOverflow::GrowAndReport),
    )?;
    let written = || directory::PUBLISHED.with(core::cell::Cell::get);
    let before = written();
    let handles = fill(&mut pool, 0..1024)?;
    for handle in handles.iter().skip(24) {
        pool.remove(*handle);
    }
    assert_eq!(
        written(),
        before,
        "an insertion or a removal wrote the card"
    );
    assert_eq!(cards_of(account)[0].live, 0, "not published yet");
    pool.publish_counts();
    assert_eq!(written(), before + 1);
    assert_eq!(cards_of(account), [pool.stats()]);
    assert_eq!(cards_of(account)[0].live, 24);
    Ok(())
}

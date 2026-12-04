use std::error::Error;

use t3dd_base::{GIB, KIB};

use super::*;
use crate::account::declare_account;

type Outcome = Result<(), Box<dyn Error>>;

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
        let handles: Vec<_> = (0..40_u32)
            .map(|value| pool.insert(value).map_err(|full| full.to_string()))
            .collect::<Result<_, _>>()?;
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
    let handles: Vec<_> = (0..48_u32)
        .map(|value| pool.insert(value).map_err(|full| full.to_string()))
        .collect::<Result<_, _>>()?;
    // The first block keeps one value, the second none, the third one value with a
    // retired slot beside it.
    let keep = [handles[5], handles[40]];
    let retiring = match &mut pool.storage {
        Storage::Blocks(store) => store.spend_generation_for_test(handles[41]),
        Storage::Flat(_) => None,
    }
    .ok_or("the occupant is found")?;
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
    let handles: Vec<_> = (0..48_u32)
        .map(|value| pool.insert(value).map_err(|full| full.to_string()))
        .collect::<Result<_, _>>()?;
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
    let sizing = PoolSizing {
        layout: PoolLayout::Blocks,
        overflow: PoolOverflow::GrowAndReport,
        block_bytes: 64 * KIB,
        min_slots_per_block: 16,
        max_bytes: 96 * GIB,
        initial_slots: 10_000,
    };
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
    let sizing = PoolSizing {
        layout: PoolLayout::Blocks,
        overflow: PoolOverflow::GrowAndReport,
        block_bytes: 64 * KIB,
        min_slots_per_block: 16,
        max_bytes: 96 * GIB,
        initial_slots: 10_000,
    };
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
    assert_eq!(pool.capacity_slots(), 64);
    drop(pool);
    assert_eq!(account.stats().blocks, 0);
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
    let first = pool.insert(0).map_err(|full| full.to_string())?;
    let last = match &mut pool.storage {
        Storage::Blocks(store) => store.spend_generation_for_test(first),
        Storage::Flat(_) => None,
    }
    .ok_or("the occupant is found")?;
    assert_eq!(pool.remove(last), Some(0));
    assert_eq!(pool.stats().retired_slots, 1);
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

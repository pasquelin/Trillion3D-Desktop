use std::error::Error;

use super::*;
use crate::account::declare_account;
use crate::settings::DirectMinBytes;

type Outcome = Result<(), Box<dyn Error>>;

/// The page of this machine, read as the engine reads it.
fn page() -> u32 {
    crate::machine::read_machine_memory_facts().page_bytes
}

fn policy(min_bytes: DirectMinBytes, huge_pages: HugePages, prefault: bool) -> DirectBufferPolicy {
    DirectBufferPolicy {
        min_bytes,
        huge_pages,
        prefault,
        page_bytes: page(),
        allocator: crate::allocator::AllocatorChoice::Auto.resolve_for_this_target(),
    }
}

#[test]
fn a_large_buffer_comes_from_the_system_and_goes_back() -> Outcome {
    let account = declare_account("test.direct.large")?;
    let mut buffer = DirectBuffer::<u32>::with_policy(
        account,
        1 << 20,
        &policy(DirectMinBytes::Bytes(1 << 20), HugePages::Off, true),
    )?;
    assert!(buffer.is_direct());
    assert_eq!(buffer.len(), 1 << 20);
    assert!(buffer.as_slice().iter().all(|value| *value == 0));
    for (at, value) in buffer.as_mut_slice().iter_mut().enumerate() {
        *value = u32::try_from(at)?;
    }
    assert_eq!(buffer.as_slice().get(12_345), Some(&12_345));
    assert!(account.stats().reserved_bytes >= 4 << 20);
    let given = buffer.release();
    assert!(given >= 4 << 20);
    assert!(buffer.is_empty() && buffer.as_slice().is_empty());
    assert_eq!(account.stats().reserved_bytes, 0);
    assert_eq!(buffer.release(), 0);
    Ok(())
}

#[test]
fn never_puts_the_buffer_on_the_heap() -> Outcome {
    let account = declare_account("test.direct.never")?;
    let mut buffer = DirectBuffer::<f32>::with_policy(
        account,
        1 << 20,
        &policy(DirectMinBytes::Never, HugePages::On, false),
    )?;
    assert!(!buffer.is_direct());
    assert_eq!(buffer.huge_page_advice(), HugePageAdvice::NotDirect);
    if let Some(value) = buffer.as_mut_slice().last_mut() {
        *value = 1.5;
    }
    assert_eq!(buffer.as_slice().last(), Some(&1.5));
    let small = DirectBuffer::<u8>::with_policy(
        account,
        16,
        &policy(DirectMinBytes::Bytes(1 << 20), HugePages::Off, true),
    )?;
    assert!(!small.is_direct());
    drop((buffer, small));
    assert_eq!(account.stats().reserved_bytes, 0);
    Ok(())
}

#[test]
fn huge_page_advice_reported() -> Outcome {
    let account = declare_account("test.direct.huge")?;
    let mut buffer = DirectBuffer::<u64>::with_policy(
        account,
        1 << 20,
        &policy(DirectMinBytes::Bytes(0), HugePages::On, true),
    )?;
    let advice = buffer.huge_page_advice();
    if cfg!(target_os = "linux") {
        // Accepted, or refused with what the kernel answered (a kernel without transparent
        // huge pages): said either way, never silent.
        assert!(
            matches!(
                advice,
                HugePageAdvice::Accepted | HugePageAdvice::Refused { .. }
            ),
            "{advice:?}"
        );
        assert_eq!(advice.code(), None);
    } else if cfg!(target_os = "windows") {
        // mimalloc's large pages serve when they are asked before launch; else refused.
        match advice {
            HugePageAdvice::ServedByAllocator => assert_eq!(advice.code(), None),
            HugePageAdvice::Unavailable { reason } => {
                assert!(!reason.is_empty());
                assert_eq!(advice.code(), Some(codes::HUGE_PAGES_UNAVAILABLE));
            }
            other => panic!("{other:?}"),
        }
    } else {
        assert!(
            matches!(advice, HugePageAdvice::Unavailable { reason } if !reason.is_empty()),
            "{advice:?}"
        );
        assert_eq!(advice.code(), Some(codes::HUGE_PAGES_UNAVAILABLE));
    }
    // The buffer works the same with or without the advice.
    if let Some(value) = buffer.as_mut_slice().first_mut() {
        *value = u64::MAX;
    }
    assert_eq!(buffer.as_slice().first(), Some(&u64::MAX));
    let off = DirectBuffer::<u64>::with_policy(
        account,
        1 << 20,
        &policy(DirectMinBytes::Bytes(0), HugePages::Off, false),
    )?;
    assert_eq!(off.huge_page_advice(), HugePageAdvice::NotAsked);
    Ok(())
}

#[test]
fn values_without_bytes_are_refused() -> Outcome {
    let account = declare_account("test.direct.zero_sized")?;
    let refused = DirectBuffer::<()>::with_policy(
        account,
        4,
        &policy(DirectMinBytes::Bytes(0), HugePages::Off, false),
    );
    assert_eq!(
        refused.err().map(|error| error.kind()),
        Some(io::ErrorKind::InvalidInput)
    );
    let empty = DirectBuffer::<u8>::with_policy(
        account,
        0,
        &policy(DirectMinBytes::Bytes(0), HugePages::Off, false),
    )?;
    assert!(empty.is_empty() && !empty.is_direct());
    Ok(())
}

#[test]
fn a_buffer_counts_one_block_from_birth_to_drop() -> Outcome {
    let account = declare_account("test.direct.one_block")?;
    // Empty, through `new`, with the policy in force.
    let empty = DirectBuffer::<u32>::new(account, 0)?;
    assert_eq!(
        (account.stats().reserved_bytes, account.stats().blocks),
        (0, 1)
    );
    drop(empty);
    assert_eq!(
        (account.stats().reserved_bytes, account.stats().blocks),
        (0, 0)
    );
    // Released, then dropped: still one block until the drop, never below zero.
    let mut released = DirectBuffer::<u32>::with_policy(
        account,
        1 << 20,
        &policy(DirectMinBytes::Bytes(0), HugePages::Off, false),
    )?;
    assert!(released.release() > 0);
    assert_eq!(
        (account.stats().reserved_bytes, account.stats().blocks),
        (0, 1)
    );
    drop(released);
    assert_eq!(
        (account.stats().reserved_bytes, account.stats().blocks),
        (0, 0)
    );
    Ok(())
}

#[test]
fn a_mapped_buffer_counts_its_pages_without_the_alignment_margin() -> Outcome {
    let account = declare_account("test.direct.held_pages")?;
    let page = page();
    let bytes = 4 * u64::from(page) + 1;
    let buffer = DirectBuffer::<u8>::with_policy(
        account,
        usize::try_from(bytes)?,
        &policy(DirectMinBytes::Bytes(0), HugePages::On, false),
    )?;
    assert!(buffer.is_direct());
    assert_eq!(account.stats().reserved_bytes, 5 * u64::from(page));
    Ok(())
}

#[test]
fn a_policy_page_larger_than_the_system_s_still_maps() -> Outcome {
    let account = declare_account("test.direct.large_policy_page")?;
    let large_page = DirectBufferPolicy {
        page_bytes: 1 << 20,
        ..policy(DirectMinBytes::Bytes(0), HugePages::Off, true)
    };
    let mut buffer = DirectBuffer::<u64>::with_policy(account, 3 << 17, &large_page)?;
    assert!(buffer.is_direct());
    if let Some(value) = buffer.as_mut_slice().last_mut() {
        *value = 7;
    }
    assert_eq!(buffer.as_slice().last(), Some(&7));
    // With huge pages asked, under Linux the alignment margin does not rest on that page:
    // the values still start on a huge page, inside the mapping.
    let huge_and_large_page = DirectBufferPolicy {
        page_bytes: 8 << 20,
        ..policy(DirectMinBytes::Bytes(0), HugePages::On, true)
    };
    let mut huge = DirectBuffer::<u64>::with_policy(account, 3 << 17, &huge_and_large_page)?;
    assert!(huge.is_direct());
    if let Some(value) = huge.as_mut_slice().first_mut() {
        *value = 9;
    }
    assert_eq!(huge.as_slice().first(), Some(&9));
    Ok(())
}

#[test]
fn a_heap_buffer_is_written_at_creation_with_prefault() -> Outcome {
    let account = declare_account("test.direct.heap_prefault")?;
    let buffer = DirectBuffer::<u16>::with_policy(
        account,
        1 << 16,
        &policy(DirectMinBytes::Never, HugePages::Off, true),
    )?;
    assert!(!buffer.is_direct());
    assert!(buffer.as_slice().iter().all(|value| *value == 0));
    Ok(())
}

#[test]
fn every_page_of_a_view_is_written_wherever_it_starts() {
    let page = 4096_usize;
    let mut buffer = vec![1_u8; 8 * page];
    for start in [0, 1, 100, page - 1, page, page + 7] {
        for len in [1, page - 1, page, page + 1, 3 * page + 10] {
            let Some(view) = buffer.get_mut(start..start + len) else {
                continue;
            };
            view.fill(1);
            touch_every_page(view, page);
            // Every page the view covers, by address, holds a written byte.
            let first = view.as_ptr().addr();
            let pages_written: std::collections::BTreeSet<usize> = view
                .iter()
                .enumerate()
                .filter(|(_, byte)| **byte == 0)
                .map(|(at, _)| (first + at) / page)
                .collect();
            let pages_covered: std::collections::BTreeSet<usize> =
                (first / page..=(first + len - 1) / page).collect();
            assert_eq!(pages_written, pages_covered, "start {start}, len {len}");
        }
    }
}

#[test]
fn huge_pages_are_the_allocator_s_only_when_mimalloc_runs_and_they_are_asked() {
    use crate::allocator::InstalledAllocator;
    for mimalloc in [InstalledAllocator::Mimalloc3, InstalledAllocator::Mimalloc2] {
        assert_eq!(
            huge_pages_of_the_allocator(mimalloc, Some(1)),
            HugePageAdvice::ServedByAllocator
        );
        for not_asked in [None, Some(0)] {
            let advice = huge_pages_of_the_allocator(mimalloc, not_asked);
            assert!(
                matches!(advice, HugePageAdvice::Unavailable { reason } if reason.contains("MIMALLOC_ALLOW_LARGE_OS_PAGES")),
                "{advice:?}"
            );
            assert_eq!(advice.code(), Some(codes::HUGE_PAGES_UNAVAILABLE));
        }
    }
    let system = huge_pages_of_the_allocator(InstalledAllocator::System, Some(1));
    assert!(
        matches!(system, HugePageAdvice::Unavailable { .. }),
        "{system:?}"
    );
}

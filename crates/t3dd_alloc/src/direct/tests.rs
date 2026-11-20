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

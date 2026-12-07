//! The entropy of the system: one source, two kinds of draw.
//!
//! The seeds (of the seeded tables, of a session, of a process), which are not secrets kept
//! for long, are drawn by `drawn_bits`: from the keys the standard library draws once per
//! thread, without ever waiting or failing. Those keys come from the system's entropy where
//! the standard library has a source of the system (Linux, Android, Windows, Apple's
//! systems). Where it has none, the web (`wasm32-unknown-unknown`) among them, they come from
//! the addresses of the program's memory, the same from one run of a build to the next
//! (measured: two runs of one module of the web give the same draws): there a seed is known
//! in advance for a given build, until the host of the web export gives the engine the
//! entropy of the browser (work package P8b), before any seed is drawn. The secrets (the token of a session of the link) are filled
//! by `fill_system_bytes`, from the system's own source, on the targets listed below only;
//! elsewhere they are refused (`NoEntropy`), never made up.

use core::hash::{BuildHasher, Hasher};
use std::hash::RandomState;
use std::sync::atomic::{AtomicU64, Ordering};

/// The draws made by `drawn_bits` in this process: each hashes its own number, so that two
/// draws never take the same state.
static DRAWS: AtomicU64 = AtomicU64::new(0);

/// The system gave no random bytes: this target has no source the engine reads, or the
/// source failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoEntropy;

impl core::fmt::Display for NoEntropy {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("the system gave no random bytes")
    }
}

impl std::error::Error for NoEntropy {}

/// 64 bits for a seed, which is not a secret kept for long: a fresh state of the keys the
/// standard library draws once per thread, hashing the number of this draw in the process,
/// so that two calls give two different words. Never waits, never fails. From the system's
/// entropy where the standard library has a source of it; from addresses of the program, the
/// same from run to run of a build, where it has none, until the host of the web export gives
/// the entropy of the browser (the web: see the module).
pub fn drawn_bits() -> u64 {
    // Relaxed: only the uniqueness of the number counts, not an order with other memory.
    let draw = DRAWS.fetch_add(1, Ordering::Relaxed);
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(draw);
    hasher.finish()
}

/// Fills `out` with random bytes of the system, for a secret: `getrandom` on Linux, Android,
/// Windows and the systems of Apple; `NoEntropy` on any other target, or when the source
/// fails. Under Linux, at the very start of a boot of the machine, the call may wait for the
/// kernel to gather its entropy.
pub fn fill_system_bytes(out: &mut [u8]) -> Result<(), NoEntropy> {
    system::fill(out)
}

/// 64 random bits of the system, for a secret: eight bytes of `fill_system_bytes`.
pub fn draw_system_bits() -> Result<u64, NoEntropy> {
    let mut bytes = [0_u8; size_of::<u64>()];
    fill_system_bytes(&mut bytes)?;
    Ok(u64::from_le_bytes(bytes))
}

/// The targets where `getrandom` is taken (the condition of the manifest, word for word).
#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "windows",
    target_vendor = "apple"
))]
mod system {
    use super::NoEntropy;

    /// The bytes of the system's source.
    pub(super) fn fill(out: &mut [u8]) -> Result<(), NoEntropy> {
        getrandom::fill(out).map_err(|_| NoEntropy)
    }
}

/// Every other target: no source the engine reads yet; a secret is refused.
#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_os = "windows",
    target_vendor = "apple"
)))]
mod system {
    use super::NoEntropy;

    /// No source: refused.
    pub(super) fn fill(_out: &mut [u8]) -> Result<(), NoEntropy> {
        Err(NoEntropy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (test): the draws compared.
    const DRAWS_COMPARED: usize = 100;

    #[test]
    fn drawn_bits_differ_from_call_to_call() {
        let mut draws: Vec<u64> = (0..DRAWS_COMPARED).map(|_| drawn_bits()).collect();
        draws.sort_unstable();
        draws.dedup();
        assert_eq!(draws.len(), DRAWS_COMPARED);
    }

    /// Fixed (test): the bytes of the buffer filled.
    const BUFFER_BYTES: usize = 32;

    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "windows",
        target_vendor = "apple"
    ))]
    #[test]
    fn system_bytes_fill_the_whole_buffer() -> Result<(), NoEntropy> {
        // The last eight bytes of a buffer, all zero after 100 fills, would say they are
        // never written: one chance in 2^6400 otherwise.
        let mut tail_written = false;
        for _ in 0..DRAWS_COMPARED {
            let mut buffer = [0_u8; BUFFER_BYTES];
            fill_system_bytes(&mut buffer)?;
            tail_written |= buffer[BUFFER_BYTES - size_of::<u64>()..]
                .iter()
                .any(|byte| *byte != 0);
        }
        assert!(tail_written);
        assert_ne!(draw_system_bits()?, draw_system_bits()?);
        Ok(())
    }

    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "windows",
        target_vendor = "apple"
    )))]
    #[test]
    fn system_bytes_say_no_entropy_off_the_listed_targets() {
        let mut buffer = [0_u8; BUFFER_BYTES];
        assert_eq!(fill_system_bytes(&mut buffer), Err(NoEntropy));
        assert_eq!(draw_system_bits(), Err(NoEntropy));
    }
}

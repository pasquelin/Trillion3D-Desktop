//! The allocator that counts every allocation of the process, for the blocking test of
//! criterion C-2: no allocation of the global heap in a frame in steady state. Tests only,
//! behind the option `counting`; it wraps mimalloc, so the counted program runs on the
//! allocator it ships with (in WebAssembly, the target's own allocator, mimalloc having
//! no build there).
//!
//! The library (`cap`) writes the `unsafe` of the allocator trait; our code writes only the
//! declaration, in the test program:
//!
//! ```
//! t3dd_alloc::install_counting_allocator!();
//! # fn main() {
//! let window = t3dd_alloc::counting::AllocationWindow::open(&COUNTING_ALLOCATOR);
//! let kept = vec![0_u8; 64];
//! assert!(window.allocated_bytes() >= 64);
//! # drop(kept);
//! # }
//! ```

/// The allocator the counting one wraps: mimalloc, or the target's own in WebAssembly.
#[cfg(not(target_family = "wasm"))]
type CountedAllocator = mimalloc::MiMalloc;
#[cfg(not(target_family = "wasm"))]
const COUNTED_ALLOCATOR: CountedAllocator = mimalloc::MiMalloc;
/// The allocator the counting one wraps: mimalloc, or the target's own in WebAssembly.
#[cfg(target_family = "wasm")]
type CountedAllocator = std::alloc::System;
#[cfg(target_family = "wasm")]
const COUNTED_ALLOCATOR: CountedAllocator = std::alloc::System;

/// The counting allocator: the engine's allocator wrapped by `cap`, with no limit.
pub type CountingAllocator = cap::Cap<CountedAllocator>;

/// A counting allocator, for `install_counting_allocator!`.
pub const fn counting_allocator() -> CountingAllocator {
    // `cap` takes a limit; this one counts and refuses nothing.
    cap::Cap::new(COUNTED_ALLOCATOR, usize::MAX)
}

/// Installs the counting allocator as the global allocator of the test program, under the
/// name `COUNTING_ALLOCATOR`, which `AllocationWindow::open` takes.
#[macro_export]
macro_rules! install_counting_allocator {
    () => {
        #[global_allocator]
        static COUNTING_ALLOCATOR: $crate::counting::CountingAllocator =
            $crate::counting::counting_allocator();
    };
}

/// A window of the process's allocations: opened after warm-up at the start of a frame,
/// read at its end. It counts the bytes asked of the global heap by every thread of the
/// process; any allocation of a non-empty block moves it.
pub struct AllocationWindow {
    allocator: &'static CountingAllocator,
    opened_at: usize,
}

impl AllocationWindow {
    /// Opens a window on the installed counting allocator.
    pub fn open(allocator: &'static CountingAllocator) -> Self {
        Self {
            allocator,
            opened_at: allocator.total_allocated(),
        }
    }

    /// The bytes allocated by the process since the window opened; zero means no
    /// allocation.
    pub fn allocated_bytes(&self) -> usize {
        self.allocator
            .total_allocated()
            .saturating_sub(self.opened_at)
    }
}

//! Large buffers of plain values taken straight from the system and given back to it at
//! once, without relying on the inner working of the global allocator.
//!
//! A `DirectBuffer<T>` holds `T: bytemuck::Pod` values (bytes, numbers, plain records): its
//! memory is an anonymous mapping (`memmap2::MmapMut::map_anon`, safe), its typed view a
//! cast that `Pod` makes safe. Under `memory.block.direct_min_bytes`, or when that setting
//! is `never`, the same buffer lives in a `Vec` of the global allocator: its users never
//! see the difference. A pool of any type cannot live in such a block without `unsafe`;
//! pools stay on the global allocator.

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod advice;

#[cfg(not(target_os = "linux"))]
#[path = "elsewhere.rs"]
mod advice;

use core::fmt;
use std::io;

use bytemuck::Pod;
use memmap2::MmapMut;
use t3dd_base::{ErrorCode, HasErrorCode};

use crate::account::MemoryAccount;
use crate::codes;
use crate::settings::{DirectBufferPolicy, HugePages, direct_buffer_policy_in_force};

/// What became of the huge page advice on a buffer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HugePageAdvice {
    /// `memory.huge_pages` is off.
    NotAsked,
    /// The buffer lives in the global allocator: there is no mapping to advise.
    NotDirect,
    /// The system took the advice.
    Accepted,
    /// The system refused it.
    Refused {
        /// What the system answered.
        kind: io::ErrorKind,
    },
    /// Huge pages come from the global allocator here (Windows: the large pages of
    /// mimalloc, asked by what launches the process); a direct buffer asks none. Not an
    /// error.
    ServedByAllocator,
    /// The system has no huge pages a program can ask this way
    /// (`memory.huge_pages_unavailable`).
    Unavailable {
        /// Why.
        reason: &'static str,
    },
}

impl HugePageAdvice {
    /// The stable code of an advice that could not be given.
    pub fn code(self) -> Option<ErrorCode> {
        match self {
            Self::Unavailable { .. } => Some(codes::HUGE_PAGES_UNAVAILABLE),
            Self::NotAsked
            | Self::NotDirect
            | Self::Accepted
            | Self::Refused { .. }
            | Self::ServedByAllocator => None,
        }
    }
}

/// Where the values live.
enum Backing<T> {
    /// An anonymous mapping; the values start at `offset`.
    Mapped { map: MmapMut, offset: usize },
    /// The global allocator; empty once given back.
    Heap(Vec<T>),
}

/// A buffer of `len` plain values, taken straight from the system from the size set by
/// `memory.block.direct_min_bytes`, and given back to it when dropped or released.
pub struct DirectBuffer<T: Pod> {
    backing: Backing<T>,
    len: usize,
    account: MemoryAccount,
    held_bytes: usize,
    huge_page_advice: HugePageAdvice,
}

impl<T: Pod> DirectBuffer<T> {
    /// A buffer of `len` zeroed values under `account`, with the policy in force. Made by
    /// its owner, which writes its pages at once when the policy says so.
    pub fn new(account: MemoryAccount, len: usize) -> io::Result<Self> {
        Self::with_policy(account, len, &direct_buffer_policy_in_force())
    }

    /// A buffer with a policy of its own.
    pub fn with_policy(
        account: MemoryAccount,
        len: usize,
        policy: &DirectBufferPolicy,
    ) -> io::Result<Self> {
        let value_bytes = size_of::<T>();
        if value_bytes == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                DirectBufferError::ZeroSized,
            ));
        }
        let bytes = len.checked_mul(value_bytes).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, DirectBufferError::TooLarge)
        })?;
        let page = usize::try_from(policy.page_bytes)
            .unwrap_or(usize::MAX)
            .max(1);
        let direct = bytes > 0
            && align_of::<T>() <= page
            && policy
                .min_bytes
                .takes_from_system(u64::try_from(bytes).unwrap_or(u64::MAX));
        let mut buffer = if direct {
            Self::mapped(account, len, bytes, policy, page)?
        } else {
            Self::on_heap(account, len)
        };
        if policy.prefault {
            buffer.prefault(page);
        }
        Ok(buffer)
    }

    /// The buffer in the global allocator.
    fn on_heap(account: MemoryAccount, len: usize) -> Self {
        let values = vec![T::zeroed(); len];
        let held_bytes = values.capacity().saturating_mul(size_of::<T>());
        // The buffer counts as one block under its tag, from now to its drop, even empty.
        account.block_taken(held_bytes);
        Self {
            backing: Backing::Heap(values),
            len,
            account,
            held_bytes,
            huge_page_advice: HugePageAdvice::NotDirect,
        }
    }

    /// The buffer in an anonymous mapping, aligned for huge pages when they are asked.
    fn mapped(
        account: MemoryAccount,
        len: usize,
        bytes: usize,
        policy: &DirectBufferPolicy,
        page: usize,
    ) -> io::Result<Self> {
        let huge = matches!(policy.huge_pages, HugePages::On);
        // A mapping starts on a page of the system, aligned enough for any `Pod` value no
        // larger than a page; only huge pages ask more.
        let alignment = if huge {
            advice::huge_page_bytes().max(1)
        } else {
            1
        };
        // To start on a huge page, the mapping takes one huge page more of addresses, never
        // of resident memory: the unused head and tail are never touched.
        let extra = if alignment > page { alignment } else { 0 };
        let mut map = MmapMut::map_anon(bytes.saturating_add(extra))?;
        let mut offset = offset_to(&map, alignment);
        if offset.saturating_add(bytes) > map.len() {
            // The system's page is smaller than the one assumed: map again, with a whole
            // alignment of margin.
            drop(map);
            map = MmapMut::map_anon(bytes.saturating_add(alignment))?;
            offset = offset_to(&map, alignment);
        }
        let huge_page_advice = if huge {
            advice::advise_huge_pages(&map, offset, bytes)
        } else {
            HugePageAdvice::NotAsked
        };
        let view = map.get(offset..offset + bytes).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, DirectBufferError::NoTypedView)
        })?;
        if bytemuck::try_cast_slice::<u8, T>(view).is_err() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                DirectBufferError::NoTypedView,
            ));
        }
        // What the buffer holds: its pages, without the margin of addresses the alignment
        // takes, which is never touched.
        let held_bytes = usize::try_from(crate::rules::round_to_pages(
            u64::try_from(bytes).unwrap_or(u64::MAX),
            u32::try_from(page).unwrap_or(u32::MAX),
        ))
        .unwrap_or(usize::MAX);
        // The buffer counts as one block under its tag, from now to its drop.
        account.block_taken(held_bytes);
        Ok(Self {
            backing: Backing::Mapped { map, offset },
            len,
            account,
            held_bytes,
            huge_page_advice,
        })
    }

    /// Writes every page once, from the owner's thread: no page fault comes later in a
    /// frame. A mapping is also advised, on Linux, to be populated for writing; a buffer in
    /// the global allocator is written the same way.
    fn prefault(&mut self, page: usize) {
        let view: &mut [u8] = match &mut self.backing {
            Backing::Mapped { map, offset } => {
                let bytes = self.len.saturating_mul(size_of::<T>());
                advice::advise_populate_write(map, *offset, bytes);
                map.get_mut(*offset..*offset + bytes).unwrap_or_default()
            }
            Backing::Heap(values) => bytemuck::cast_slice_mut::<T, u8>(values),
        };
        for first_byte in view.iter_mut().step_by(page) {
            *first_byte = 0;
        }
        std::hint::black_box(view);
    }

    /// The values.
    #[inline]
    pub fn as_slice(&self) -> &[T] {
        match &self.backing {
            Backing::Mapped { map, offset } => map
                .get(*offset..*offset + self.len * size_of::<T>())
                .and_then(|view| bytemuck::try_cast_slice(view).ok())
                .unwrap_or_default(),
            Backing::Heap(values) => values,
        }
    }

    /// The values, to write.
    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        let len = self.len;
        match &mut self.backing {
            // Checked at creation: the view is in the mapping and aligned for `T`, so the
            // cast never fails; the empty slice only stands in for an impossible case.
            Backing::Mapped { map, offset } => map
                .get_mut(*offset..*offset + len * size_of::<T>())
                .and_then(|view| bytemuck::try_cast_slice_mut(view).ok())
                .unwrap_or_default(),
            Backing::Heap(values) => values,
        }
    }

    /// The number of values.
    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the buffer holds no value.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Whether the buffer was taken straight from the system.
    pub fn is_direct(&self) -> bool {
        matches!(self.backing, Backing::Mapped { .. })
    }

    /// What became of the huge page advice.
    pub fn huge_page_advice(&self) -> HugePageAdvice {
        self.huge_page_advice
    }

    /// Gives the memory back now (to the system for a direct buffer), at the owner's
    /// `trim` step; the buffer is then empty, and still counts as a block of zero bytes
    /// until its drop. Returns the bytes given back.
    pub fn release(&mut self) -> usize {
        // An empty `Vec` holds nothing: dropping the old backing gives its memory back.
        self.backing = Backing::Heap(Vec::new());
        let given = core::mem::take(&mut self.held_bytes);
        self.account.block_resized(given, 0);
        self.len = 0;
        given
    }
}

/// The bytes from the start of `map` to its first address aligned on `alignment`.
fn offset_to(map: &MmapMut, alignment: usize) -> usize {
    let start = map.as_ptr().addr();
    (alignment - start % alignment) % alignment
}

impl<T: Pod> Drop for DirectBuffer<T> {
    fn drop(&mut self) {
        let _given = self.release();
        self.account.block_given_back(0);
    }
}

/// Why a direct buffer could not be made; carried inside the `io::Error`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DirectBufferError {
    /// A value of zero bytes.
    ZeroSized,
    /// More bytes than the address space holds.
    TooLarge,
    /// The mapping gave no aligned view of the values.
    NoTypedView,
}

impl HasErrorCode for DirectBufferError {
    fn code(&self) -> ErrorCode {
        codes::DIRECT_BUFFER_FAILED
    }
}

impl fmt::Display for DirectBufferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ZeroSized => "a direct buffer holds values of at least one byte",
            Self::TooLarge => "a direct buffer of this many values is past the address space",
            Self::NoTypedView => "the mapping gives no aligned view of the values",
        })
    }
}

impl std::error::Error for DirectBufferError {}

#[cfg(test)]
mod tests;

//! The errors of the planning of a kernel, each with its code of the domain `gpu_kernels`.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};

use crate::codes;

/// Why a kernel was not planned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KernelError {
    /// A capacity of zero items.
    Empty,
    /// The capacity asks more tiles, or a larger table, than the words and the grid hold.
    TooLarge {
        /// The capacity asked, in items.
        capacity: u32,
    },
    /// The bits of the keys of a sort outside 1 to 32.
    KeyBitsOutOfRange {
        /// The bits asked.
        key_bits: u32,
    },
    /// The device runs fewer threads in a group than the kernels need.
    GroupTooSmall {
        /// The threads of a group the kernels need.
        needed: u32,
        /// The most the device runs.
        most: u32,
    },
}

impl HasErrorCode for KernelError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Empty => codes::EMPTY,
            Self::TooLarge { .. } => codes::TOO_LARGE,
            Self::KeyBitsOutOfRange { .. } => codes::KEY_BITS_OUT_OF_RANGE,
            Self::GroupTooSmall { .. } => codes::GROUP_TOO_SMALL,
        }
    }
}

impl fmt::Display for KernelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        t3dd_base::write_code_head(f, self.code())?;
        match self {
            Self::Empty => f.write_str("a capacity of zero items: give at least one item"),
            Self::TooLarge { capacity } => write!(
                f,
                "a capacity of {capacity} items asks more tiles than a dispatch takes: \
                 split the items into several calls"
            ),
            Self::KeyBitsOutOfRange { key_bits } => write!(
                f,
                "{key_bits} bits of keys: a sort reads 1 to {} bits",
                crate::format::KEY_BITS
            ),
            Self::GroupTooSmall { needed, most } => write!(
                f,
                "the kernels run {needed} threads in a group and this device at most {most}"
            ),
        }
    }
}

impl std::error::Error for KernelError {}

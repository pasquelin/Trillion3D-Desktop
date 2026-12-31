//! Why the render refuses what another module or a command asks of it.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};

use crate::codes;

/// A refusal of the render.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum RenderError {
    /// `render.unknown_view`.
    UnknownView,
    /// `render.unknown_hook`.
    UnknownHook,
    /// `render.views_full`, with the most views there may be.
    ViewsFull {
        /// `render.views.max_per_image`, or what its rule gives.
        most: u32,
    },
    /// `render.helpers_full`, with the room there is.
    HelpersFull {
        /// `render.helpers.capacity`.
        most: u32,
    },
    /// `render.unknown_helpers`.
    UnknownHelpers,
    /// `render.view_over_capacity`.
    ViewOverCapacity,
    /// `render.view_invalid`.
    ViewInvalid,
    /// `render.capability_missing`, with what is missing.
    CapabilityMissing {
        /// What this build of the render does not do yet.
        what: &'static str,
    },
    /// The graph refused the passes of a section, by this code.
    PassesRefused {
        /// The code of the graph.
        cause: ErrorCode,
    },
}

impl HasErrorCode for RenderError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::UnknownView => codes::UNKNOWN_VIEW,
            Self::UnknownHook => codes::UNKNOWN_HOOK,
            Self::ViewsFull { .. } => codes::VIEWS_FULL,
            Self::HelpersFull { .. } => codes::HELPERS_FULL,
            Self::UnknownHelpers => codes::UNKNOWN_HELPERS,
            Self::ViewOverCapacity => codes::VIEW_OVER_CAPACITY,
            Self::ViewInvalid => codes::VIEW_INVALID,
            Self::CapabilityMissing { .. } => codes::CAPABILITY_MISSING,
            Self::PassesRefused { .. } => codes::VIEW_SECTION_FAILED,
        }
    }
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownView => f.write_str("no view has this identifier, or it is closed"),
            Self::UnknownHook => f.write_str("no hook has this identifier, or it left"),
            Self::ViewsFull { most } => write!(f, "{most} views are open, the most there may be"),
            Self::HelpersFull { most } => write!(
                f,
                "the aids of the view take more than {most} records, the room of render.helpers.capacity"
            ),
            Self::UnknownHelpers => {
                f.write_str("no command showed a batch of this number in the view, or it left")
            }
            Self::ViewOverCapacity => f.write_str("the view is larger than its output"),
            Self::ViewInvalid => f.write_str(
                "no image can be made with this projection, this extent or this visible capacity",
            ),
            Self::CapabilityMissing { what } => {
                write!(f, "this build of the render has no {what} yet")
            }
            Self::PassesRefused { cause } => {
                write!(f, "the graph refused the passes: {}", cause.as_str())
            }
        }
    }
}

impl std::error::Error for RenderError {}

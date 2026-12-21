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
    /// `render.unknown_output`.
    UnknownOutput,
    /// `render.unknown_entity`.
    UnknownEntity,
    /// `render.unknown_hook`.
    UnknownHook,
    /// `render.views_full`, with the most views there may be.
    ViewsFull {
        /// `render.views.max_per_image`, or what its rule gives.
        most: u32,
    },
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
            Self::UnknownOutput => codes::UNKNOWN_OUTPUT,
            Self::UnknownEntity => codes::UNKNOWN_ENTITY,
            Self::UnknownHook => codes::UNKNOWN_HOOK,
            Self::ViewsFull { .. } => codes::VIEWS_FULL,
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
            Self::UnknownOutput => f.write_str("no output of a window has this identifier"),
            Self::UnknownEntity => {
                f.write_str("the world the view shows has no such entity with a placement")
            }
            Self::UnknownHook => f.write_str("no hook has this identifier, or it left"),
            Self::ViewsFull { most } => write!(f, "{most} views are open, the most there may be"),
            Self::ViewOverCapacity => f.write_str("the view is larger than its output"),
            Self::ViewInvalid => {
                f.write_str("no image can be made with this projection or this extent")
            }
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

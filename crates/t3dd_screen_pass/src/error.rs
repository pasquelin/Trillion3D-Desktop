//! Why the final pass of an output cannot be planned or declared.

use core::fmt;

use t3dd_base::{ColorSpace, ErrorCode, HasErrorCode};
use t3dd_gpu::TextureFormat;

use crate::codes;

/// Why the final pass gives no plan, or declares nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum ScreenPassError {
    /// `screen_pass.shader_absent`.
    ShaderAbsent,
    /// `screen_pass.pipeline_refused`, with the code of what refused it.
    PipelineRefused {
        /// The code of the module `shader` or of the layer of the card.
        cause: ErrorCode,
    },
    /// `screen_pass.profile_blocked`.
    ProfileBlocked,
    /// `screen_pass.not_ready`.
    NotReady,
    /// `screen_pass.format_unserved`, with the format.
    FormatUnserved {
        /// The format of the output.
        format: TextureFormat,
    },
    /// `screen_pass.color_space_unserved`, with the space.
    ColorSpaceUnserved {
        /// The space of the source.
        color_space: ColorSpace,
    },
}

impl HasErrorCode for ScreenPassError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::ShaderAbsent => codes::SHADER_ABSENT,
            Self::PipelineRefused { .. } => codes::PIPELINE_REFUSED,
            Self::ProfileBlocked => codes::PROFILE_BLOCKED,
            Self::NotReady => codes::NOT_READY,
            Self::FormatUnserved { .. } => codes::FORMAT_UNSERVED,
            Self::ColorSpaceUnserved { .. } => codes::COLOR_SPACE_UNSERVED,
        }
    }
}

impl fmt::Display for ScreenPassError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ShaderAbsent => {
                f.write_str("no loaded package holds the shaders of the final pass")
            }
            Self::PipelineRefused { cause } => write!(
                f,
                "the pipeline of the final pass could not be made: {}",
                cause.as_str()
            ),
            Self::ProfileBlocked => f.write_str("no output takes that profile yet"),
            Self::NotReady => {
                f.write_str("the output has no surface yet, or its pipeline is not made yet")
            }
            Self::FormatUnserved { format } => write!(
                f,
                "the final pass writes no output in {}",
                format.as_str()
            ),
            Self::ColorSpaceUnserved { color_space } => write!(
                f,
                "the final pass reads no source in {color_space}: a known linear space is needed"
            ),
        }
    }
}

impl std::error::Error for ScreenPassError {}

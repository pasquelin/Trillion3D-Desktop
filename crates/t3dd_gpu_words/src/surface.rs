//! The words of a surface: the colour space of its images, the metadata of a high dynamic
//! range, what a time of presentation is, and what a display link is made with. The layer and
//! its boundaries say them alike; a boundary turns each into its native values where it calls its
//! API.

use std::thread::Thread;

/// The colour space of the images of a surface.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum SurfaceColorSpace {
    /// sRGB, standard range.
    Srgb,
    /// Display P3.
    DisplayP3,
    /// sRGB, extended range.
    ExtendedSrgb,
    /// Linear sRGB, extended range (scRGB).
    ExtendedLinearSrgb,
    /// Perceptual quantizer of BT.2100 (HDR10).
    Pq,
    /// Hybrid log-gamma of BT.2100.
    Hlg,
}

t3dd_base::define_choice_table!(SurfaceColorSpace {
    Srgb,
    DisplayP3,
    ExtendedSrgb,
    ExtendedLinearSrgb,
    Pq,
    Hlg
} read byte);

impl SurfaceColorSpace {
    /// Its name, as `gpu.surface.list` writes it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Srgb => "srgb",
            Self::DisplayP3 => "display_p3",
            Self::ExtendedSrgb => "extended_srgb",
            Self::ExtendedLinearSrgb => "extended_linear_srgb",
            Self::Pq => "pq",
            Self::Hlg => "hlg",
        }
    }
}

/// The metadata of a high dynamic range.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HdrMetadata {
    /// HDR10, from the luminances of the display the content was made on, in nits, and the
    /// scale of the optical output (the nits of the value 1.0): what Metal takes, and the
    /// luminances of the content Vulkan and DXGI take more (ignored under Metal).
    Hdr10 {
        /// The least luminance of the display, in nits.
        min_nits: f32,
        /// The most luminance of the display, in nits.
        max_nits: f32,
        /// The scale of the optical output: the nits of the value 1.0.
        optical_output_scale: f32,
        /// The most luminance of the content, in nits.
        max_content_nits: Option<f32>,
        /// The most luminance of an image on average, in nits.
        max_frame_average_nits: Option<f32>,
    },
    /// Hybrid log-gamma, with the environment of viewing of the system.
    Hlg,
}

/// The kind of a time of presentation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PresentedKind {
    /// The API says the image was displayed then.
    Displayed,
    /// The image was never displayed: a later image was displayed first. The time is the one of
    /// that later image.
    Replaced,
    /// The API gives no time: an estimate (the time aimed at, or the link's, or, when none was,
    /// the time of the reading or of the presentation).
    Estimated,
}

/// A range of rates of a display link, in images per second: finite, positive, minimum ≤
/// preferred ≤ maximum.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FrameRateRange {
    /// The least rate, in hertz.
    pub minimum_hz: f32,
    /// The most rate, in hertz.
    pub maximum_hz: f32,
    /// The rate preferred inside the range, in hertz, if any.
    pub preferred_hz: Option<f32>,
}

impl FrameRateRange {
    /// The rate `rate_hz` alone, preferred: a link that follows every update of a display of
    /// that rate.
    pub const fn exactly(rate_hz: f32) -> Self {
        Self {
            minimum_hz: rate_hz,
            maximum_hz: rate_hz,
            preferred_hz: Some(rate_hz),
        }
    }
}

/// What a display link is made with.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DisplayLinkDesc {
    /// Its latency, in images in flight.
    pub latency_frames: u8,
    /// Its rates.
    pub rate: FrameRateRange,
}

/// Where a display link says each update: the thread the delegate wakes after each update,
/// which replaces the one not taken; no code of the caller runs on the main thread.
#[derive(Clone, Debug)]
pub struct DisplayLinkSink {
    /// The thread woken (`unpark`) after each update: the thread of presentation.
    pub wake: Thread,
}

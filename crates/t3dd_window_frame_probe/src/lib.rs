//! Boundary crate to the frame of a window of Windows, for the bench of its caption buttons
//! (`bench/prep-boutons-windows`).
//!
//! It opens one real window, presents images into it with Direct3D 12 and a flip swap chain, and
//! reads when the system says each was shown. The caption buttons are those of the system, seen
//! through the image, or drawn in the image, or absent. It holds the calls and no rule: the bench
//! chooses what to compare and what the numbers say.
//!
//! No engine crate depends on it: it answers one question before the part of Windows of the header
//! is written (spec 403), then goes away. It stays as long as the measure on a real machine is due.
//! On any other system, [`run`] answers that the system is not Windows.

#[cfg(windows)]
mod device;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod window;

use std::fmt;

/// How the image reaches the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    /// A swap chain of the window itself, opaque.
    Window,
    /// A swap chain of a visual of DirectComposition, its alpha ignored.
    OpaqueVisual,
    /// A swap chain of a visual of DirectComposition, its alpha premultiplied: what lies under the
    /// image shows where the alpha is zero.
    TransparentVisual,
}

/// Who draws the caption buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Buttons {
    /// No one: the frame is not extended.
    Absent,
    /// The system: its frame is extended under the header, and the image is transparent there.
    System,
    /// The image: three rectangles, the frame not extended.
    Drawn,
}

/// One window to open, and the images to present into it.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// How the image reaches the window.
    pub surface: Surface,
    /// Who draws the caption buttons.
    pub buttons: Buttons,
    /// The width and the height of the window, in pixels; none covers the main screen.
    pub size: Option<(u32, u32)>,
    /// The place of the top left corner of a window that has a size, in pixels.
    pub place: (i32, i32),
    /// The images of the swap chain.
    pub buffers: u32,
    /// The images the system may hold before the wait of the swap chain opens.
    pub frame_latency: u32,
    /// Whether an image is presented without waiting for the refresh of the screen.
    pub tearing: bool,
    /// Whether the system may throw away the image it showed (`FLIP_DISCARD`), or keeps it.
    pub discard: bool,
    /// The images presented first and left out.
    pub warmup: u32,
    /// The images presented and kept.
    pub images: u32,
    /// The images presented after those, one at a time, each looked for on the screen itself.
    pub looked_for: u32,
    /// The height of the header, in pixels.
    pub header_height: u32,
    /// The width of one drawn button, in pixels.
    pub button_width: u32,
    /// The longest wait for the swap chain or for the graphics card, in milliseconds.
    pub wait_limit_ms: u32,
    /// Whether the pixels of the screen under the window are read at the end.
    pub picture: bool,
}

/// How the system says it showed an image (`DXGI_FRAME_PRESENTATION_MODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Assembled by the compositor with the rest of the desktop.
    Composed,
    /// Shown by a plane of the screen of its own.
    Overlay,
    /// The system names no mode.
    Unnamed,
    /// The system says the composition failed.
    Failed,
}

/// One image presented.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Image {
    /// The clock just before the present, in ticks.
    pub presented: i64,
    /// The clock at the refresh that first showed it, in ticks, when the system said it.
    pub shown: Option<i64>,
    /// The images presented and not yet said shown, just after this present, when the system
    /// said it.
    pub waiting: Option<u32>,
    /// How it was shown, when the system said it.
    pub mode: Option<Mode>,
}

/// The pixels of the screen under the window, three bytes each (red, green, blue), from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// The width, in pixels.
    pub width: u32,
    /// The height, in pixels.
    pub height: u32,
    /// The bytes of the pixels.
    pub rgb: Vec<u8>,
}

/// A rectangle of the window, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    /// The left edge.
    pub left: i32,
    /// The top edge.
    pub top: i32,
    /// The right edge, left out.
    pub right: i32,
    /// The bottom edge, left out.
    pub bottom: i32,
}

/// What the machine is and offers, read during the run.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    /// The name of the graphics card.
    pub adapter: String,
    /// Whether that card is a program of the system.
    pub adapter_is_software: bool,
    /// Whether the card drives a screen.
    pub has_output: bool,
    /// The flags of `CheckHardwareCompositionSupport`, when the screen answers.
    pub hardware_composition: Option<u32>,
    /// The flags of `CheckOverlaySupport` for the format presented, when the screen answers.
    pub overlay: Option<u32>,
    /// Whether the system offers presents without waiting for the refresh.
    pub tearing_offered: bool,
    /// The width and the height of the window, in pixels.
    pub window: (u32, u32),
    /// Where the system says its caption buttons are, in the window.
    pub caption_buttons: Option<Area>,
}

/// What one run gave.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    /// The machine.
    pub facts: Facts,
    /// The images kept, in the order presented.
    pub images: Vec<Image>,
    /// The ticks from the present of an image looked for to its first pixel read on the screen.
    pub seen: Vec<i64>,
    /// Why the look at the screen or its picture stopped, when it did; the images stay.
    pub cut_short: Option<ProbeError>,
    /// What the system answers when it says of no image that it was shown.
    pub unread: Option<String>,
    /// The ticks of the clock in one second.
    pub ticks_per_second: i64,
    /// The ticks between two refreshes the compositor says.
    pub refresh_ticks: u64,
    /// The pixels of the screen, when asked.
    pub picture: Option<Picture>,
}

/// Why a run stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeError {
    /// The call or the step that failed.
    pub step: &'static str,
    /// What the system said.
    pub message: String,
}

impl fmt::Display for ProbeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.step, self.message)
    }
}

impl std::error::Error for ProbeError {}

/// Opens the window of `request`, presents its images, closes the window.
#[cfg(windows)]
pub fn run(request: &Request) -> Result<Run, ProbeError> {
    native::run(request)
}

/// Answers that this system is not Windows.
#[cfg(not(windows))]
pub fn run(_request: &Request) -> Result<Run, ProbeError> {
    Err(ProbeError {
        step: "run",
        message: "this system is not Windows".to_owned(),
    })
}

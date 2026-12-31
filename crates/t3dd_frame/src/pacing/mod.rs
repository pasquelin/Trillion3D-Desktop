//! The pace of the images: the presentation clock a platform fills (display cadence, next
//! target, end of the last image on the graphics card) and the pacing markers of each
//! image.
//!
//! Written by the lot frame-L2 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.9, §3.16 point 6).
//!
//! Two hooks, without code of a platform here, so that the work package of presentation
//! fills them without changing the loop: the presentation clock, which P2 fills per platform
//! and the test stage of P1 simulates, and the pacing markers, set at the start and the end
//! of the simulation, of the preparation of an image and at its presentation. Both are
//! absent by default; an absent hook costs one test of an empty `Option`.

use t3dd_base::{FrameIndex, Nanos};

/// The cadence of a display: its nominal period, and the range of a variable cadence.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DisplayCadence {
    /// The nominal period of an image, in nanoseconds.
    pub nominal_ns: u64,
    /// The shortest and longest period of a display of variable cadence, in nanoseconds.
    pub variable_range: Option<(u64, u64)>,
}

/// What a platform says of its presentation: the contract common to every platform (Metal's
/// display link, the waitable swap chain of DXGI, the present timing of Vulkan, the
/// choreographer of Android). Filled by P2; the test stage of P1 gives a simulated one.
pub trait PresentationClock: Send {
    /// The cadence of the display the window is on.
    fn cadence(&self) -> DisplayCadence;
    /// The instant the next image is aimed to be shown at, when the platform says it.
    fn next_target(&self) -> Option<Nanos>;
    /// The instant the graphics card ended the last image, when known.
    fn last_gpu_end(&self) -> Option<Nanos>;
    /// The last image shown, and the instant it was.
    fn last_presented(&self) -> Option<(FrameIndex, Nanos)>;
    /// Whether the platform generates images between the engine's.
    fn frame_generation(&self) -> bool;
    /// Whether an image ready may leave at once, within the range of the display: the case
    /// `follow_sim` of the interpolation.
    fn may_follow_sim(&self) -> bool;
}

/// A point of the life of an image that the pacing markers carry.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PacingMarker {
    /// A lot of steps whose boundaries sample the inputs leaves for the workers: its first node
    /// samples them. Set after `SimStart`; never set while no sampler is placed.
    InputSample,
    /// A lot of steps leaves for the workers.
    SimStart,
    /// A lot of steps came back.
    SimEnd,
    /// A lot of an image leaves for the workers.
    RenderPrepStart,
    /// A lot of an image came back.
    RenderPrepEnd,
    /// The image is presented (P2).
    Present,
}

/// Where the pacing markers go: the low-latency tools of the makers of graphics cards, and
/// the engine's own pacing, plug in here (P2). Always called when present, never on the
/// path of a worker: the conductor marks.
pub trait PacingMarkers: Send {
    /// Marks `marker` for the image `image`: the image the phase master is about to show.
    fn mark(&self, marker: PacingMarker, image: FrameIndex);
}

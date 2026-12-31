//! The times of a surface: the ticket of a present, at the number of the image of the engine;
//! the times of presentation the realization brings to the monotonic clock of the engine; its
//! counts; and the display link, whose updates start a turn and whose control is set from the
//! main thread.

use t3dd_base::FrameIndex;

use crate::backend::surface::{
    DisplayLinkBackend, DisplayLinkDesc, DisplayLinkSink, FrameRateRange, LinkUpdate,
    PresentedTime, SurfaceCounters, TargetTime,
};
use crate::model::error::GpuError;
use crate::queue::timeline::TimelinePoint;
use crate::surface::{GpuSurface, MainThreadToken};

/// What a present gives: the number of the image of the engine, the value of the main queue its
/// submission signals, and what became of the time aimed at. Each time of presentation of the
/// image carries the same number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PresentTicket {
    /// The number of the image of the engine.
    pub frame: FrameIndex,
    /// The value of the main queue the submission of the present signals.
    pub point: TimelinePoint,
    /// What became of the time aimed at.
    pub target: TargetTime,
}

/// The control of a display link, set from the main thread: the realization's, boxed; under
/// Metal, the rank and the generation of its entry in the table of the main thread of the
/// bridge. `Send + Sync` by the bound of its trait.
pub struct DisplayLinkControl {
    link: Box<dyn DisplayLinkBackend>,
}

impl core::fmt::Debug for DisplayLinkControl {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DisplayLinkControl").finish_non_exhaustive()
    }
}

impl DisplayLinkControl {
    /// Pauses the link, or starts it again: on the main thread, which the realization checks
    /// again.
    ///
    /// # Errors
    ///
    /// `gpu.not_main_thread`; `gpu.surface.link_ended`.
    pub fn set_paused(&self, paused: bool, _main: MainThreadToken) -> Result<(), GpuError> {
        self.link.set_paused(paused)
    }

    /// Sets its latency, in images.
    ///
    /// # Errors
    ///
    /// `gpu.not_main_thread`; `gpu.surface.link_ended`; `gpu.surface.link_out_of_bounds`.
    pub fn set_latency(&self, frames: u8, _main: MainThreadToken) -> Result<(), GpuError> {
        self.link.set_latency(frames)
    }

    /// Sets its rates.
    ///
    /// # Errors
    ///
    /// `gpu.not_main_thread`; `gpu.surface.link_ended`; `gpu.surface.link_out_of_bounds`.
    pub fn set_rate_range(
        &self,
        range: FrameRateRange,
        _main: MainThreadToken,
    ) -> Result<(), GpuError> {
        self.link.set_rate_range(range)
    }

    /// Makes the link anew on the display its window is on now, set as the one before, whose
    /// updates no longer come: a display that slept or was plugged again may leave a link on what
    /// it was. The control stays the link's.
    ///
    /// # Errors
    ///
    /// `gpu.not_main_thread`; `gpu.surface.link_ended`.
    pub fn renew(&self, _main: MainThreadToken) -> Result<(), GpuError> {
        self.link.renew()
    }
}

impl GpuSurface {
    /// The times of presentation, oldest first, on the monotonic clock of the engine.
    pub fn presented_times(&self) -> &[PresentedTime] {
        self.backend.presented_times()
    }

    /// Its counts.
    pub fn counters(&self) -> SurfaceCounters {
        self.backend.counters()
    }

    /// Makes a display link that wakes `sink` after each update, from the main thread; a second
    /// one ends the first.
    ///
    /// # Errors
    ///
    /// `gpu.path_blocked { capability: "display_link" }` off Metal;
    /// `gpu.surface.target_time_with_link` while a present at a time waits.
    pub fn display_link(
        &mut self,
        desc: &DisplayLinkDesc,
        sink: DisplayLinkSink,
        _main: MainThreadToken,
    ) -> Result<DisplayLinkControl, GpuError> {
        let link = self.backend.display_link(&self.target, desc, sink)?;
        Ok(DisplayLinkControl { link })
    }

    /// The newest update of its display link, if one came; `None` without a link. Starts a
    /// turn: the images let go are given back first. Never waits.
    pub fn link_update(&mut self) -> Option<LinkUpdate> {
        self.take_marks();
        self.backend.link_update()
    }
}

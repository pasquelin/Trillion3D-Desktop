//! The bound of the images in flight (`docs/design/presentation.md` §3.12, « La borne des images
//! en vol »): an image does not start while `k` images are in flight. An image is in flight from
//! its notice « image submitted » until the card reached the value its presentation signals; the
//! notices not handled yet count too. Read by the stage on the thread of the conductor, written by
//! the notice node and the thread of presentation: atomic words, never a wait.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use t3dd_gpu::{GpuDevice, QueueRole, TimelinePoint};

use crate::settings::MOST_IN_FLIGHT;

/// Fixed (structure): the values of presentation kept, one per image that may be in flight.
const KEPT: usize = MOST_IN_FLIGHT as usize;

/// The images in flight of one output.
#[derive(Debug, Default)]
pub struct InFlight {
    /// The notices pushed and not handled by the thread of presentation.
    notices: AtomicU32,
    /// The values of the main queue the last presentations signal, 0 for none, by turns.
    presented: [AtomicU64; KEPT],
    /// The place of the next value.
    next: AtomicU32,
}

impl InFlight {
    /// A notice was pushed.
    pub fn notice_pushed(&self) {
        self.notices.fetch_add(1, Ordering::AcqRel);
    }

    /// A notice was handled: presented, at `presented`, or lost.
    pub fn notice_handled(&self, presented: Option<u64>) {
        if let Some(value) = presented {
            let at = usize::try_from(self.next.fetch_add(1, Ordering::Relaxed)).unwrap_or(0) % KEPT;
            if let Some(place) = self.presented.get(at) {
                place.store(value, Ordering::Release);
            }
        }
        self.notices.fetch_sub(1, Ordering::AcqRel);
    }

    /// The images in flight on `device`: the notices waiting, and the presentations the card has
    /// not reached. A few loads.
    pub fn count(&self, device: Option<&GpuDevice>) -> u32 {
        let waiting = self.notices.load(Ordering::Acquire);
        let unreached = self
            .presented
            .iter()
            .map(|place| place.load(Ordering::Acquire))
            .filter(|&value| {
                value != 0
                    && device.is_some_and(|device| {
                        !device.reached(TimelinePoint {
                            role: QueueRole::Main,
                            value,
                        })
                    })
            })
            .count();
        waiting.saturating_add(u32::try_from(unreached).unwrap_or(u32::MAX))
    }

    /// The notices waiting.
    pub fn waiting(&self) -> u32 {
        self.notices.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The notices not handled count in the images in flight: a thread of presentation that lags
    /// stops new images instead of filling its ring. Fault seen failing: `count` without the
    /// notices waiting.
    #[test]
    fn the_notices_waiting_count_in_flight() {
        let in_flight = InFlight::default();
        assert_eq!(in_flight.count(None), 0);
        in_flight.notice_pushed();
        in_flight.notice_pushed();
        assert_eq!(in_flight.count(None), 2);
        in_flight.notice_handled(None);
        assert_eq!(in_flight.count(None), 1);
    }
}

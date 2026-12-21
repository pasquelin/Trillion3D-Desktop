//! The bound of the images in flight (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/022-presentation-le-rythme-des-images.md` §3.12, « La borne des images
//! en vol »): an image does not start while `k` images are in flight. An image is in flight from
//! its notice « image submitted » until the card reached the value its presentation signals; the
//! notices not handled yet count too. Read by the stage on the thread of the conductor, written by
//! the notice node and the thread of presentation: atomic words, never a wait.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use t3dd_gpu::{ImageAccess, QueueRole};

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
    /// The value of the main queue the card had reached when the stage last read it, for
    /// `present.status`.
    last_completed: AtomicU64,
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

    /// The images in flight, the main queue of the device having reached `completed` (`None`: no
    /// device, its presentations not counted): the notices waiting, and the presentations not
    /// reached. A few loads.
    pub fn count(&self, completed: Option<u64>) -> u32 {
        let waiting = self.notices.load(Ordering::Acquire);
        let unreached = self
            .presented
            .iter()
            .map(|place| place.load(Ordering::Acquire))
            .filter(|&value| value != 0 && completed.is_some_and(|completed| value > completed))
            .count();
        waiting.saturating_add(t3dd_base::saturated_u32(unreached))
    }

    /// Whether `limit` images or more are in flight on the device of `access`: the notices
    /// waiting first; the gate entered, and the main queue read once, only when a presentation
    /// may not be reached yet.
    pub fn at_least(&self, limit: u32, access: &ImageAccess) -> bool {
        if self.waiting() >= limit {
            return true;
        }
        if self
            .presented
            .iter()
            .all(|place| place.load(Ordering::Acquire) == 0)
        {
            return false;
        }
        let completed = access
            .enter()
            .map(|device| device.completed(QueueRole::Main));
        if let Some(completed) = completed {
            self.last_completed.store(completed, Ordering::Relaxed);
        }
        self.count(completed) >= limit
    }

    /// The images in flight as the stage last read the card: the notices waiting, and the
    /// presentations past the value the card had reached then. A few loads, no device.
    pub fn last_count(&self) -> u32 {
        self.count(Some(self.last_completed.load(Ordering::Relaxed)))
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

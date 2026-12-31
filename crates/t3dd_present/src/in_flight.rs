//! The bound of the images in flight (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/022-presentation-le-rythme-des-images.md` §3.12, « La borne des images
//! en vol »): an image does not start while `k` images are in flight. An image is in flight from
//! its notice « image submitted » until the card reached the value its presentation signals; the
//! notices not handled yet count too. Read by the stage on the thread of the conductor, written by
//! the notice node and the thread of presentation: atomic words, never a wait.
//!
//! The outputs of one device share the regions of its rings: each image counts in its output and in
//! its device (`InFlight::of_device`), so that the windows together never take a region the card
//! still reads, however many they are (request 195).

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use t3dd_frame::conductor::WakeHandle;
use t3dd_gpu::{ImageAccess, QueueRole, TimelinePoint};

use crate::settings::MOST_IN_FLIGHT;

/// Fixed (structure): the values of presentation kept, one per image that may be in flight.
const KEPT: usize = MOST_IN_FLIGHT as usize;

/// The images in flight of one output, or of all those of a device.
#[derive(Debug)]
pub struct InFlight {
    /// The notices pushed and not handled by the thread of presentation.
    notices: AtomicU32,
    /// The values of the main queue the last presentations signal, 0 for none, by turns.
    presented: Box<[AtomicU64]>,
    /// The place of the next value.
    next: AtomicU32,
    /// The value of the main queue the card had reached when the stage last read it, for
    /// `present.status`.
    last_completed: AtomicU64,
    /// Whether the stage waits for the next notice handled.
    held: AtomicBool,
    /// The value the watcher of the device was last armed at; 0 before one.
    armed: AtomicU64,
    /// Those of its device, which its images count in too, once a device is known.
    device: OnceLock<Arc<InFlight>>,
}

impl Default for InFlight {
    fn default() -> Self {
        Self::keeping(KEPT)
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        // Notices nobody will handle: the other outputs of the device never wait for them.
        if let Some(device) = self.device.get() {
            for _ in 0..self.waiting() {
                device.notice_handled(None);
            }
        }
    }
}

impl InFlight {
    /// Those of an output or a device whose last `kept` presentations are followed.
    fn keeping(kept: usize) -> Self {
        Self {
            notices: AtomicU32::new(0),
            presented: core::iter::repeat_with(AtomicU64::default)
                .take(kept)
                .collect(),
            next: AtomicU32::new(0),
            last_completed: AtomicU64::new(0),
            held: AtomicBool::new(false),
            armed: AtomicU64::new(0),
            device: OnceLock::new(),
        }
    }

    /// Those of all the outputs of a device whose rings hold `capacity` images
    /// (`gpu.images_in_flight_capacity`).
    pub(crate) fn of_device(capacity: u32) -> Self {
        Self::keeping(usize::try_from(capacity.max(1)).unwrap_or(KEPT))
    }

    /// The images of this output count in `device` from now on. Once: an output is made anew on
    /// another device.
    pub(crate) fn follow_device(&self, device: &Arc<Self>) {
        self.device.get_or_init(|| Arc::clone(device));
    }

    /// Those of the device whose rings this output finds full, `images` images of all its outputs in
    /// flight on it already: the image to come would find no region the card is done with. `None`
    /// while there is room. The outputs of a device draw one at a time (`PresentStage::image_group`):
    /// none is being recorded as this is read.
    pub(crate) fn full_device(&self, access: &ImageAccess, images: NonZeroU32) -> Option<&Self> {
        let device = self.device.get()?;
        (device.count_now(access) >= images.get()).then_some(&**device)
    }

    /// A notice was pushed.
    pub fn notice_pushed(&self) {
        self.notices.fetch_add(1, Ordering::AcqRel);
        if let Some(device) = self.device.get() {
            device.notice_pushed();
        }
    }

    /// A notice was handled: presented, at `presented`, or lost.
    pub fn notice_handled(&self, presented: Option<u64>) {
        if let Some(value) = presented {
            let kept = self.presented.len().max(1);
            let at = usize::try_from(self.next.fetch_add(1, Ordering::Relaxed)).unwrap_or(0) % kept;
            if let Some(place) = self.presented.get(at) {
                place.store(value, Ordering::Release);
            }
        }
        // Sequentially consistent with the hold of the stage (`wake_when_over`).
        self.notices.fetch_sub(1, Ordering::SeqCst);
        if let Some(device) = self.device.get() {
            device.notice_handled(presented);
        }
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

    /// The images in flight on the device of `access`: the gate entered, and the main queue read
    /// once, only when a presentation may not be reached yet.
    pub fn count_now(&self, access: &ImageAccess) -> u32 {
        // Before the presentations: a notice handled in between leaves its value there after.
        let waiting = self.waiting();
        if self
            .presented
            .iter()
            .all(|place| place.load(Ordering::Acquire) == 0)
        {
            return waiting;
        }
        let completed = access
            .enter()
            .map(|device| device.completed(QueueRole::Main));
        if let Some(completed) = completed {
            self.last_completed.store(completed, Ordering::Relaxed);
        }
        self.count(completed)
    }

    /// Waits for an image in flight to be over: the thread of presentation wakes `conductor` once
    /// it handled its next notice, and the watcher of the device of `access` once the card reached
    /// the presentation it ends first. Nothing in flight any more, the wake comes at once. No wait,
    /// no lock, no allocation: a few loads and one arming.
    pub(crate) fn wake_when_over(&self, access: &ImageAccess, conductor: &WakeHandle) {
        // Sequentially consistent with the notice handled then the hold read by the thread of
        // presentation: either it sees the hold, or the count below sees its notice handled.
        self.held.store(true, Ordering::SeqCst);
        let waiting = self.notices.load(Ordering::SeqCst);
        let Some(device) = access.enter() else {
            return;
        };
        let completed = device.completed(QueueRole::Main);
        let first = self
            .presented
            .iter()
            .map(|place| place.load(Ordering::Acquire))
            .filter(|&value| value > completed)
            .min();
        match first {
            Some(value) if self.arms(value) => device.arm_wake(
                TimelinePoint {
                    role: QueueRole::Main,
                    value,
                },
                conductor,
            ),
            None if waiting == 0 => conductor.wake(),
            // The watcher armed already, or the notice waiting that wakes at its end.
            Some(_) | None => {}
        }
    }

    /// Whether the watcher is to be armed at `value`: once per value. The conductor looks again at
    /// each of its wakes; armed at each look, the box of the watcher would fill while the card is
    /// slow, and a full box wakes at once: the conductor would turn until the end of the image.
    fn arms(&self, value: u64) -> bool {
        // Relaxed: read and written by the thread of the conductor alone.
        self.armed.swap(value, Ordering::Relaxed) != value
    }

    /// Whether the stage, or one of another output of its device, waits for a notice to be handled,
    /// taken: read by the thread of presentation once it handled one.
    pub(crate) fn take_hold(&self) -> bool {
        // Read first: no write of the word at each image.
        let own = self.held.load(Ordering::SeqCst) && self.held.swap(false, Ordering::SeqCst);
        own | self.device.get().is_some_and(|device| device.take_hold())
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

    /// Three outputs of a device count in it together, the hold of one is taken by the thread of
    /// another, and one that goes with a notice never handled leaves nothing behind. Fault to see
    /// failing: the notices of an output gone kept, the others held for ever.
    #[test]
    fn the_outputs_of_a_device_count_together() {
        let device = Arc::new(InFlight::of_device(3));
        let outputs = [(); 3].map(|()| {
            let output = InFlight::default();
            output.follow_device(&device);
            output
        });
        for output in &outputs {
            output.notice_pushed();
        }
        assert_eq!(device.count(None), 3);
        device.held.store(true, Ordering::SeqCst);
        outputs[0].notice_handled(Some(7));
        assert!(outputs[0].take_hold(), "another output waits");
        assert!(!outputs[0].take_hold(), "once");
        assert_eq!(device.count(Some(6)), 3, "the card has not reached it");
        assert_eq!(device.count(Some(7)), 2);
        drop(outputs);
        assert_eq!(device.count(Some(7)), 0);
    }

    /// A stage held that is looked at again and again arms the watcher once per image awaited,
    /// never once per look. Fault not posed yet: an arming at each look.
    #[test]
    fn the_watcher_is_armed_once_per_image_awaited() {
        let in_flight = InFlight::default();
        assert!(in_flight.arms(1));
        assert!(!in_flight.arms(1), "looked at again");
        assert!(in_flight.arms(2), "the next image");
    }
}

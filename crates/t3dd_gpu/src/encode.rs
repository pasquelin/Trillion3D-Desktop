//! The work of an image on a device (§3.10, §3.11): the tapes of the image lent by whoever
//! builds the graph of the image, before the encoding, and given back after the submission.
//!
//! **Where it lives.** The nodes of an image receive only `&self`; what they change lives in
//! the device (`ImageWork`), made at its opening and dropped before the realization. Each part
//! is a cell borrowed without waiting (`AtomicRefCell::try_borrow_mut`, one compare-exchange):
//! a borrow refused is a fault of construction, two images of one device at once or a caller
//! that keeps a borrow, never a wait and never a panic.
//!
//! **The tapes of an image** (`ImageTapes`) are made off the image with their places reserved,
//! `gpu.tape.tapes_per_image` × `gpu.tape.max_growth_factor`, the bound up to which the
//! reservoir of chunks grows; they are filled in the order of submission, with the waits of
//! each queue on the others, lent to the device, then taken back and drained by their owner,
//! who pushes its kept tapes again at the next image: nothing is allocated per image.

use atomic_refcell::AtomicRefCell;

use crate::device::GpuDevice;
use crate::model::error::GpuError;
use crate::queue::QueueRole;
use crate::queue::timeline::TimelinePoint;
use crate::settings::memory::within;
use crate::settings::tape::{GpuTapeSettings, TapeOptions};
use crate::tape::kept::KeptTape;
use crate::tape::recorder::CommandTape;

/// A tape of an image, owned: recorded for this image, or kept from one image to the next. A
/// kept tape counts for no word and enters no block; its native form is submitted again.
#[derive(Debug)]
pub enum ImageTape {
    /// A tape recorded for this image.
    Recorded(CommandTape),
    /// A tape kept from one image to the next.
    Kept(KeptTape),
}

/// The tapes of an image in their order of submission, and the wait of each logical queue on
/// the others: its places reserved off the image, never grown.
#[derive(Debug)]
pub struct ImageTapes {
    tapes: Vec<ImageTape>,
    /// Per pair of two logical queues, the value the second must reach before the submission
    /// of the first in this image (`wait_place`): the highest kept, 0 for none.
    waits: [u64; WAIT_PAIRS],
}

/// Fixed (structure): the pairs of two different logical queues; a queue never waits for
/// itself, the order of its submissions holds it.
const WAIT_PAIRS: usize = QueueRole::COUNT * (QueueRole::COUNT - 1);

/// The place of the wait of `on` on `of` among the pairs, `None` when they are one queue.
const fn wait_place(on: QueueRole, of: QueueRole) -> Option<usize> {
    let (on, of) = (on.rank(), of.rank());
    if on == of {
        return None;
    }
    // The queues other than `on`, in their order, `of` among them.
    Some(on * (QueueRole::COUNT - 1) + of - (of > on) as usize)
}

impl ImageTapes {
    /// Adds `tape` at the end, in the order of submission, without allocation.
    ///
    /// # Errors
    ///
    /// The tape itself when the list is full: whoever pushes it skips its pass and says it, as
    /// a tape refused (`gpu.tape_full`; the setting to raise is `gpu.tape.tapes_per_image`).
    pub fn push(&mut self, tape: ImageTape) -> Result<(), ImageTape> {
        if self.tapes.len() >= self.tapes.capacity() {
            return Err(tape);
        }
        self.tapes.push(tape);
        Ok(())
    }

    /// The submission of `on` in this image waits for `point`: the highest value is kept. A
    /// point of `on` itself is left out: the order of its submissions holds it.
    pub fn wait(&mut self, on: QueueRole, point: TimelinePoint) {
        if let Some(wait) = wait_place(on, point.role).and_then(|place| self.waits.get_mut(place)) {
            *wait = (*wait).max(point.value);
        }
    }

    /// Its tapes.
    pub fn len(&self) -> usize {
        self.tapes.len()
    }

    /// Whether it holds no tape.
    pub fn is_empty(&self) -> bool {
        self.tapes.is_empty()
    }

    /// Gives its tapes back to their owner, in their order, and sets its waits back to none.
    pub fn drain(&mut self) -> std::vec::Drain<'_, ImageTape> {
        self.waits = [0; WAIT_PAIRS];
        self.tapes.drain(..)
    }
}

/// What the nodes of an image change on a device: made at its opening, dropped before the
/// realization.
#[derive(Debug)]
pub(crate) struct ImageWork {
    /// The tapes lent for the image in progress.
    tapes: AtomicRefCell<Option<ImageTapes>>,
    /// The places of a list of the tapes of an image.
    tape_places: usize,
}

impl ImageWork {
    /// The work of a device opened with `options`.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value of `options` outside its range.
    pub(crate) fn new(options: &TapeOptions) -> Result<Self, GpuError> {
        let per_image = within(
            GpuTapeSettings::TAPES_PER_IMAGE,
            GpuTapeSettings::TAPES_PER_IMAGE_RANGE,
            options.tape.tapes_per_image,
        )?;
        let growth = options.sizes()?.growth_factor;
        Ok(Self {
            tapes: AtomicRefCell::new(None),
            tape_places: usize::try_from(per_image.saturating_mul(growth)).unwrap_or(usize::MAX),
        })
    }
}

impl GpuDevice {
    /// A list of the tapes of an image, its places reserved now: off the image, one
    /// allocation.
    pub fn new_image_tapes(&self) -> ImageTapes {
        ImageTapes {
            tapes: Vec::with_capacity(self.image.tape_places),
            waits: [0; WAIT_PAIRS],
        }
    }

    /// Lends `tapes` for the image about to be encoded, before its encoding node. Never waits,
    /// never allocates.
    ///
    /// # Errors
    ///
    /// The list itself when one is lent already or the cell is borrowed: a fault of
    /// construction the caller says; the image then has nothing to encode nor to submit.
    pub fn lend_image_tapes(&self, tapes: ImageTapes) -> Result<(), ImageTapes> {
        let Ok(mut lent) = self.image.tapes.try_borrow_mut() else {
            return Err(tapes);
        };
        if lent.is_some() {
            return Err(tapes);
        }
        *lent = Some(tapes);
        Ok(())
    }

    /// Takes back the tapes lent, after the submission of the image; `None` when nothing is
    /// lent or the cell is borrowed. Never waits, never allocates.
    pub fn take_back_image_tapes(&self) -> Option<ImageTapes> {
        self.image.tapes.try_borrow_mut().ok()?.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DeviceOptions;
    use crate::retire::tests::device;
    use crate::tape::recorder::{PassHeader, PassRegion};

    /// A tape of an empty pass of copies on `role`.
    fn empty_tape(device: &GpuDevice, role: QueueRole) -> CommandTape {
        let header = PassHeader {
            pass: 1,
            queue: role,
            region: PassRegion::without(),
        };
        device
            .begin_copy(&header)
            .and_then(crate::tape::recorder::PassRecorder::finish)
            .unwrap_or_else(|error| panic!("a tape: {error}"))
    }

    #[test]
    fn image_tapes_are_lent_and_given_back() {
        let device = device(&DeviceOptions::default());
        let mut tapes = device.new_image_tapes();
        let capacity = tapes.tapes.capacity();
        for role in [QueueRole::Main, QueueRole::Copy, QueueRole::Main] {
            assert!(
                tapes
                    .push(ImageTape::Recorded(empty_tape(&device, role)))
                    .is_ok()
            );
        }
        // A value the copy queue submitted already.
        let copied = TimelinePoint {
            role: QueueRole::Copy,
            value: device.completed(QueueRole::Copy),
        };
        tapes.wait(QueueRole::Main, copied);
        assert!(device.lend_image_tapes(tapes).is_ok());
        let second = device.new_image_tapes();
        assert!(
            device.lend_image_tapes(second).is_err(),
            "a second loan while one is lent gives its list back"
        );
        let mut back = device
            .take_back_image_tapes()
            .unwrap_or_else(|| panic!("the tapes come back"));
        let waited = |tapes: &ImageTapes| {
            wait_place(QueueRole::Main, QueueRole::Copy)
                .and_then(|place| tapes.waits.get(place).copied())
        };
        assert_eq!(back.len(), 3);
        assert_eq!(
            back.tapes.capacity(),
            capacity,
            "the capacity has not changed"
        );
        assert_eq!(waited(&back), Some(copied.value));
        assert_eq!(back.drain().count(), 3);
        assert_eq!(waited(&back), Some(0));
        // The next image lends again.
        assert!(device.lend_image_tapes(back).is_ok());
        assert!(device.take_back_image_tapes().is_some());
        assert!(device.take_back_image_tapes().is_none());
        // A cell borrowed refuses the loan at once, never a wait nor a panic.
        let held = device.image.tapes.try_borrow();
        assert!(held.is_ok());
        assert!(device.lend_image_tapes(device.new_image_tapes()).is_err());
        assert!(device.take_back_image_tapes().is_none());
        drop(held);
    }

    #[test]
    fn every_pair_of_queues_has_its_own_wait() {
        let mut seen = [false; WAIT_PAIRS];
        for on in QueueRole::ALL {
            for of in QueueRole::ALL {
                match wait_place(on, of) {
                    None => assert_eq!(on, of),
                    Some(place) => {
                        assert!(!seen[place], "{on:?} on {of:?} shares a place");
                        seen[place] = true;
                    }
                }
            }
        }
        assert!(seen.iter().all(|seen| *seen));
    }

    #[test]
    fn a_full_list_of_tapes_gives_the_tape_back() {
        let mut options = DeviceOptions::default();
        options.tapes.tape.max_growth_factor = 1;
        let device = device(&options);
        let mut tapes = device.new_image_tapes();
        let capacity = tapes.tapes.capacity();
        let counted = allocation_counter::measure(|| {
            for _ in 0..capacity {
                let tape = ImageTape::Recorded(empty_tape(&device, QueueRole::Main));
                assert!(tapes.push(tape).is_ok());
            }
        });
        assert_eq!(counted.count_total, 0, "no allocation");
        let over = ImageTape::Recorded(empty_tape(&device, QueueRole::Main));
        assert!(tapes.push(over).is_err());
        assert_eq!(tapes.tapes.capacity(), capacity);
    }
}

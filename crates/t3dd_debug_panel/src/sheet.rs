//! The buffer of the card that holds the picture of a panel, and the picture its thread hands to the
//! images: a word swapped, never a lock, never a submission of the thread. An image sends the picture
//! itself, through its own region of the upload ring: a submission of the thread on the main queue,
//! interrupted by the system half way, would hold back every image behind it.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use arc_swap::ArcSwapOption;
use t3dd_gpu::{
    BufferDesc, BufferId, BufferUsage, DeviceObject, EXTENT_AXES, GpuDevice, GpuError,
    GpuFlightSettings, MemoryKind, TextureFormat,
};
use t3dd_present::{OutputCounters, OutputShared};
use t3dd_render_graph::VersionCell;

use crate::CHANNEL;

/// Fixed (format): the account of the memory of the pictures.
pub(crate) const ACCOUNT: &str = "debug_panel.pictures";
/// Fixed (format): the name of their buffers.
const SHEET_NAME: &str = "debug_panel.picture";

/// Fixed (structure): the most images in flight at once, the highest
/// `gpu.images_in_flight_capacity`: past as many images out since a picture came, one of them at
/// least sent it.
const IN_FLIGHT_MOST: u64 = *GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_RANGE.end() as u64;

/// Fixed (structure): the fewest rows whose bytes hold the step from a row to the next.
const STEP_ROWS: u32 = 2;

/// How the texels of a panel lie, in the memory of the thread and in the buffer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Layout {
    pub(crate) extent: [u32; EXTENT_AXES],
    pub(crate) format: TextureFormat,
    /// The bytes from a row to the next, on the step of the rows of a copy of the card.
    pub(crate) row_bytes: u32,
}

impl Layout {
    /// The layout of a panel of `extent` in `format` on `device`; `None` past what a copy counts.
    pub(crate) fn on(
        device: &GpuDevice,
        extent: [u32; EXTENT_AXES],
        format: TextureFormat,
    ) -> Option<Self> {
        // The step of a row is what one row more takes.
        let of = |rows| device.texels_upload_bytes([extent[0], rows], format);
        let row_bytes = u32::try_from(of(STEP_ROWS)?.checked_sub(of(1)?)?).ok()?;
        Some(Self {
            extent,
            format,
            row_bytes,
        })
    }

    /// The bytes of the whole panel.
    pub(crate) fn bytes(&self) -> u64 {
        u64::from(self.row_bytes) * u64::from(self.extent[1])
    }
}

/// The number of the image `image` plus one: 0 stays for none.
const fn after(image: u64) -> u64 {
    image.saturating_add(1)
}

/// A picture of the panel.
#[derive(Debug)]
struct Picture {
    texels: Vec<u8>,
    /// The images out of its window as it came.
    since: u64,
}

/// The picture of a panel, from its thread to the images.
#[derive(Debug)]
pub(crate) struct Slot {
    now: ArcSwapOption<Picture>,
    /// Says to the graph that the content of the buffer changes.
    pub(crate) version: VersionCell,
    /// The number of the last image that has to write the buffer, plus one; 0 before the first.
    written_by: AtomicU64,
    /// The number of the last image whose pass sent a picture, plus one; 0 before the first.
    sent_by: AtomicU64,
    /// Which images sent a picture, one bit each: the lowest is that of `sent_by`, each next one the
    /// image before.
    senders: AtomicU64,
    /// Whether an image that sent a picture is known to have left: no image records a blank from then
    /// on. One recorded before may still blank the buffer; its refusal makes the thread put another
    /// picture.
    settled: AtomicBool,
    /// Whether the upload ring had no room for a picture since the thread last looked.
    refused: AtomicBool,
}

impl Slot {
    pub(crate) fn new() -> Self {
        Self {
            now: ArcSwapOption::empty(),
            version: VersionCell::new(),
            written_by: AtomicU64::new(0),
            sent_by: AtomicU64::new(0),
            senders: AtomicU64::new(0),
            settled: AtomicBool::new(false),
            refused: AtomicBool::new(false),
        }
    }

    /// Whether the copy of the image `image` finds the buffer written: by an image that left, or by
    /// `image` itself, before its copy. Else it holds anything.
    pub(crate) fn written_for(&self, image: u64) -> bool {
        self.settled() || self.written_by.load(Ordering::Relaxed) == after(image)
    }

    /// Notes that the image `image` has to write the buffer, with a picture or blank.
    pub(crate) fn note_written(&self, image: u64) {
        self.written_by.store(after(image), Ordering::Relaxed);
    }

    /// Whether an image that sent a picture left, as last read.
    pub(crate) fn settled(&self) -> bool {
        self.settled.load(Ordering::Relaxed)
    }

    /// Notes that the pass of the image `image` sent the picture: it may still be lost.
    pub(crate) fn note_sent(&self, image: u64) {
        let steps = after(image).saturating_sub(self.sent_by.load(Ordering::Relaxed));
        let before = u32::try_from(steps)
            .ok()
            .and_then(|steps| self.senders.load(Ordering::Relaxed).checked_shl(steps))
            .unwrap_or(0);
        self.senders.store(before | 1, Ordering::Relaxed);
        self.sent_by.store(after(image), Ordering::Relaxed);
    }

    /// Looks for an image that sent a picture among those that left, as `left` says of a number. An
    /// image lost never left; one whose pass was switched off or refused sent nothing. One look per
    /// sending not known to have left, none once one is.
    pub(crate) fn settle(&self, left: impl Fn(u64) -> bool) {
        if self.settled() {
            return;
        }
        let Some(newest) = self.sent_by.load(Ordering::Relaxed).checked_sub(1) else {
            return;
        };
        let mut senders = self.senders.load(Ordering::Relaxed);
        while senders != 0 {
            let back = u64::from(senders.trailing_zeros());
            if newest.checked_sub(back).is_some_and(&left) {
                self.settled.store(true, Ordering::Relaxed);
                return;
            }
            // The lowest bit let go.
            senders &= senders - 1;
        }
    }

    /// Notes that the upload ring had no room for the picture.
    pub(crate) fn note_refused(&self) {
        self.refused.store(true, Ordering::Relaxed);
    }

    /// Whether the ring had no room for a picture since the last look.
    pub(crate) fn take_refused(&self) -> bool {
        self.refused.swap(false, Ordering::Relaxed)
    }

    /// Whether the buffer may not hold the picture yet, `presented` images out of the window: an
    /// image lost sent nothing, so that the picture leaves again until one that sent it is out.
    pub(crate) fn unsent(&self, presented: u64) -> bool {
        self.now.load().as_ref().is_some_and(|picture| {
            !self.settled() || presented.saturating_sub(picture.since) <= IN_FLIGHT_MOST
        })
    }

    /// Lends the texels of the picture to `read`.
    pub(crate) fn with_texels<R>(&self, read: impl FnOnce(&[u8]) -> R) -> Option<R> {
        self.now
            .load()
            .as_ref()
            .map(|picture| read(&picture.texels))
    }
}

/// The pictures replaced, held by the thread until no image reads them: the memory of a picture is
/// never given back on an image.
#[derive(Debug, Default)]
pub(crate) struct Replaced {
    pictures: Vec<Arc<Picture>>,
    /// The pictures put so far: the version of the content of the buffer.
    put: u64,
}

impl Replaced {
    /// Puts `texels` in `slot`, for the window `shared`.
    pub(crate) fn put(&mut self, slot: &Slot, shared: &OutputShared, texels: Vec<u8>) {
        let since = OutputCounters::read(&shared.counters.presented);
        self.put += 1;
        let before = slot.now.swap(Some(Arc::new(Picture { texels, since })));
        slot.version.publish(self.put);
        self.pictures.extend(before);
        self.pictures
            .retain(|picture| Arc::strong_count(picture) > 1);
    }
}

/// The buffer of a panel, given back with the last form of the graph that names it.
#[derive(Debug)]
pub(crate) struct Sheet {
    device: Weak<GpuDevice>,
    pub(crate) buffer: BufferId,
}

impl Sheet {
    /// A buffer for a panel of `layout`.
    ///
    /// # Errors
    ///
    /// What the card refused.
    pub(crate) fn new(device: &Arc<GpuDevice>, layout: &Layout) -> Result<Self, GpuError> {
        let refused = |reason| GpuError::InvalidDescription { reason };
        let account = t3dd_alloc::declare_account(ACCOUNT)
            .map_err(|_| refused("the account of the panel of measures"))?;
        let name = t3dd_collections::intern(SHEET_NAME)
            .map_err(|_| refused("the name of the panel of measures"))?;
        let buffer = device.create_buffer(
            &BufferDesc {
                bytes: layout.bytes(),
                kind: MemoryKind::Device,
                usage: BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION),
                account,
                name,
            },
            None,
        )?;
        Ok(Self {
            device: Arc::downgrade(device),
            buffer,
        })
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        if let Some(device) = self.device.upgrade()
            && let Err(error) = device.destroy(DeviceObject::Buffer(self.buffer))
        {
            t3dd_journal::journal!(
                warn,
                CHANNEL,
                "the buffer of the panel of measures stays on the card: {}",
                error.to_string()
            );
        }
    }
}

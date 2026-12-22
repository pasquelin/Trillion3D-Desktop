//! A device served by hand, outside any image: what a test or a bench needs to give words to a
//! computation, run it and read its words back. Written once for the crates whose shaders run on
//! the card (the kernels, the build of the shaders, its bench); a refusal is told as text.

use core::time::Duration;
use std::time::Instant;

use t3dd_alloc::{MemoryAccount, declare_account};
use t3dd_collections::{NameId, intern};

use super::{open_auto_device, service_point};
use crate::*;

/// Fixed (structure): the cases of the ring of reading back: one reading at a time, waited for.
const READ_SLOTS: u32 = 1;

/// The copies of the processor's data made visible to a computation.
pub const COPY_TO_COMPUTE: SyncCut = SyncCut::Stages {
    before: StageMask::COPY,
    after: StageMask::COMPUTE,
    before_access: AccessMask::COPY_WRITE,
    after_access: AccessMask::SHADER_READ.with(AccessMask::SHADER_WRITE),
};

/// The writes of a computation made visible to the reading back.
const COMPUTE_TO_COPY: SyncCut = SyncCut::Stages {
    before: StageMask::COMPUTE,
    after: StageMask::COPY,
    before_access: AccessMask::SHADER_WRITE,
    after_access: AccessMask::COPY_READ,
};

/// The text of a refusal.
fn said(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}

/// A device, its rings made, whose every wait is served and bounded: the buffers made go with it.
pub struct ServedCard {
    device: GpuDevice,
    ring: ReadbackRing,
    account: MemoryAccount,
    name: NameId,
    chunk: usize,
    limit: Duration,
}

impl ServedCard {
    /// The device `realization` chooses; `None` without an adapter at the floor. `label` names its
    /// account and its objects; `chunk` is the most bytes one submission writes or reads, under a
    /// region of the upload ring (`gpu.upload.bytes_per_image`) when it writes; `limit`, the
    /// longest wait.
    ///
    /// # Errors
    ///
    /// The text of what the layer refuses, or of a wait past `limit`.
    pub fn open(
        realization: &Realization,
        label: &'static str,
        chunk: u32,
        limit: Duration,
    ) -> Result<Option<Self>, String> {
        let options = DeviceOptions::default();
        open_auto_device(realization, &options)
            .map_err(said)?
            .map(|device| Self::of(device, label, chunk, limit))
            .transpose()
    }

    /// The device `device`, just opened: one the choice of [`ServedCard::open`] passes over, as that
    /// of the reference, on the processor.
    ///
    /// # Errors
    ///
    /// As [`ServedCard::open`].
    pub fn of(
        device: GpuDevice,
        label: &'static str,
        chunk: u32,
        limit: Duration,
    ) -> Result<Self, String> {
        let ring = device
            .create_readback_ring(READ_SLOTS, u64::from(chunk))
            .map_err(said)?;
        let card = Self {
            device,
            ring,
            account: declare_account(label).map_err(said)?,
            name: intern(label).map_err(said)?,
            chunk: usize::try_from(chunk).map_err(said)?,
            limit,
        };
        card.wait("the rings are made", &mut || {
            card.device.upload_ring().background_regions() > 0 && card.ring.is_ready(&card.device)
        })?;
        Ok(card)
    }

    /// Its device.
    pub fn device(&self) -> &GpuDevice {
        &self.device
    }

    /// The account of its objects.
    pub fn account(&self) -> MemoryAccount {
        self.account
    }

    /// Waits until `done`, a service point of the device before each look.
    fn wait(&self, what: &str, done: &mut dyn FnMut() -> bool) -> Result<(), String> {
        let start = Instant::now();
        loop {
            service_point(&self.device).map_err(said)?;
            if done() {
                return Ok(());
            }
            if start.elapsed() > self.limit {
                return Err(format!("{what}: not within {:?}", self.limit));
            }
            std::thread::yield_now();
        }
    }

    /// A buffer of `bytes` bytes a computation reads and writes, resident, and its rank in the
    /// table of the resources.
    ///
    /// # Errors
    ///
    /// As [`ServedCard::open`].
    pub fn buffer(&self, bytes: u64) -> Result<(BufferId, BindIndex), String> {
        let desc = BufferDesc {
            bytes,
            kind: MemoryKind::Device,
            usage: BufferUsage::SHADER_READ
                .with(BufferUsage::SHADER_WRITE)
                .with(BufferUsage::COPY_SOURCE)
                .with(BufferUsage::COPY_DESTINATION),
            account: self.account,
            name: self.name,
        };
        let buffer = self.device.create_buffer(&desc, None).map_err(said)?;
        self.wait("the buffer is resident", &mut || {
            self.device.buffer_state(buffer) == ResourceState::Ready
        })?;
        let view = ViewDesc {
            resource: ViewResource::Buffer(buffer),
            writable: true,
        };
        let mut rank = None;
        self.wait("the view of the buffer is made", &mut || {
            rank = self.device.create_view(&view).ok().map(|view| view.index());
            rank.is_some()
        })?;
        Ok((buffer, rank.ok_or("a view without a rank")?))
    }

    /// Submits the pass of computation `record` fills, in the background on the main queue, and
    /// waits for its end: the time from its deposit to its end seen.
    ///
    /// # Errors
    ///
    /// As [`ServedCard::open`], or what `record` refuses.
    pub fn compute(
        &self,
        record: &mut dyn FnMut(&mut PassRecorder<'_>) -> Result<(), GpuError>,
    ) -> Result<Duration, String> {
        self.submit(false, record)
    }

    fn submit(
        &self,
        copies: bool,
        record: &mut dyn FnMut(&mut PassRecorder<'_>) -> Result<(), GpuError>,
    ) -> Result<Duration, String> {
        let device = &self.device;
        let mut lease = None;
        self.wait("a background region is free", &mut || {
            lease = device.begin_background_region().ok();
            lease.is_some()
        })?;
        let mut lease = lease.ok_or("no background region")?;
        let header = PassHeader::main(1, lease.pass_region());
        let mut pass = if copies {
            device.begin_copy(&header)
        } else {
            device.begin_compute(&header)
        }
        .map_err(said)?;
        record(&mut pass).map_err(said)?;
        let tape = pass.finish().map_err(said)?;
        let start = Instant::now();
        let submitted = device
            .submit_background(QueueRole::Main, &[&tape], &[], Some(&mut lease))
            .map_err(said)?;
        let BackgroundSubmit::Submitted(point) = submitted else {
            return Err(format!("the tape is not submitted: {submitted:?}"));
        };
        drop(lease);
        self.wait("the card reaches the submission", &mut || {
            device.completed(QueueRole::Main) >= point.value
        })?;
        Ok(start.elapsed())
    }

    /// Writes `bytes` at the start of `buffer`, a chunk per submission.
    ///
    /// # Errors
    ///
    /// As [`ServedCard::open`].
    pub fn write(&self, buffer: BufferId, bytes: &[u8]) -> Result<(), String> {
        let mut to_offset = 0;
        for chunk in bytes.chunks(self.chunk.max(1)) {
            self.submit(true, &mut |pass| {
                let from = pass.upload(chunk.len(), &mut |slice| {
                    // The slice holds exactly the bytes asked: the write is never refused.
                    let _written = slice.write(0, chunk);
                })?;
                pass.copy_buffer(&BufferCopy {
                    from,
                    to: buffer,
                    to_offset,
                });
                Ok(())
            })?;
            to_offset += u64::try_from(chunk.len()).map_err(said)?;
        }
        Ok(())
    }

    /// The first `bytes` bytes of `buffer`, which computations wrote, a chunk per reading back.
    ///
    /// # Errors
    ///
    /// As [`ServedCard::open`], or a reading back that is lost.
    pub fn read(&self, buffer: BufferId, bytes: u64) -> Result<Vec<u8>, String> {
        let chunk = u64::try_from(self.chunk.max(1)).map_err(said)?;
        let mut read = Vec::new();
        let mut offset = 0;
        while offset < bytes {
            let range = BufferRange {
                buffer: BufferRef::Buffer(buffer),
                offset,
                bytes: chunk.min(bytes - offset),
            };
            let mut ticket = None;
            self.submit(true, &mut |pass| {
                pass.cuts(&[COMPUTE_TO_COPY]);
                ticket = Some(pass.read_back(&self.ring, ReadSource::Buffer(range))?);
                Ok(())
            })?;
            let mut failure = None;
            self.wait("the reading back is taken", &mut || {
                let Some(waiting) = ticket.take() else {
                    return true;
                };
                let taken = self.ring.try_take(&self.device, waiting, &mut |bytes| {
                    read.extend_from_slice(bytes);
                });
                match taken {
                    Ok(ReadOutcome::NotYet(again)) => {
                        ticket = Some(again);
                        return false;
                    }
                    Ok(ReadOutcome::Ready) => {}
                    Ok(other) => failure = Some(said(other)),
                    Err(refused) => failure = Some(said(refused.error)),
                }
                true
            })?;
            if let Some(failure) = failure {
                return Err(failure);
            }
            offset += range.bytes;
        }
        Ok(read)
    }
}

//! A device served by hand, outside any image: what a test or a bench needs to give words to a
//! computation or texels to a pass, run it and read back what it wrote. Written once for the crates
//! whose shaders run on the card (the kernels, the final pass, the build of the shaders, its
//! bench); a refusal is told as text.

use core::time::Duration;
use std::sync::Arc;
use std::time::Instant;

use t3dd_alloc::{MemoryAccount, declare_account};
use t3dd_collections::{NameId, intern};

use super::{NO_ADAPTER_AT_THE_FLOOR, open_auto_device, service_point, tight_rows};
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

/// The range of the upload ring `bytes` lie in, written by the pass `pass`.
pub(super) fn uploaded(pass: &mut PassRecorder<'_>, bytes: &[u8]) -> Result<BufferRange, GpuError> {
    pass.upload(bytes.len(), &mut |slice| {
        // The slice holds exactly the bytes asked: the write is never refused.
        let _written = slice.write(0, bytes);
    })
}

/// A device, its rings made, whose every wait is served and bounded: the buffers made go with it.
pub struct ServedCard {
    device: Arc<GpuDevice>,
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
            .map(|device| Self::of(Arc::new(device), label, chunk, limit))
            .transpose()
    }

    /// The device `device`, which its caller may keep using: that of another test aid, or one the
    /// choice of [`ServedCard::open`] passes over, as that of the reference, on the processor.
    ///
    /// # Errors
    ///
    /// As [`ServedCard::open`].
    pub fn of(
        device: Arc<GpuDevice>,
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

    /// [`ServedCard::open`] for a sealed test: `None`, said "skipped", without an adapter at the
    /// floor.
    ///
    /// # Panics
    ///
    /// On what [`ServedCard::open`] refuses: the test fails.
    pub fn for_a_test(
        realization: &Realization,
        label: &'static str,
        chunk: u32,
        limit: Duration,
    ) -> Option<Self> {
        let card = Self::open(realization, label, chunk, limit)
            .unwrap_or_else(|error| panic!("a device opens: {error}"));
        if card.is_none() {
            eprintln!("skipped: {NO_ADAPTER_AT_THE_FLOOR}");
        }
        card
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
        let rank = self.view(&ViewDesc {
            resource: ViewResource::Buffer(buffer),
            writable: true,
        })?;
        Ok((buffer, rank))
    }

    /// The rank of the view `desc` in the table of the resources.
    ///
    /// # Errors
    ///
    /// As [`ServedCard::open`].
    pub fn view(&self, desc: &ViewDesc) -> Result<BindIndex, String> {
        let mut rank = None;
        self.wait("the view is made", &mut || {
            rank = self.device.create_view(desc).ok().map(|view| view.index());
            rank.is_some()
        })?;
        Ok(rank.ok_or("a view without a rank")?)
    }

    /// A texture of `size` and `format`, of one level, resident.
    ///
    /// # Errors
    ///
    /// As [`ServedCard::open`].
    pub fn texture(
        &self,
        size: [u32; EXTENT_AXES],
        format: TextureFormat,
        usage: TextureUsage,
    ) -> Result<TextureId, String> {
        let desc = TextureDesc::one_level(size, format, usage, self.account, self.name);
        let texture = self.device.create_texture(&desc, None).map_err(said)?;
        self.wait("the texture is resident", &mut || {
            self.device.texture_state(texture) == ResourceState::Ready
        })?;
        Ok(texture)
    }

    /// The pipeline of `desc`, made now.
    ///
    /// # Errors
    ///
    /// The state of a pipeline that is not ready.
    pub fn pipeline(&self, desc: &PipelineDesc<'_>) -> Result<PipelineId, String> {
        let id = self.device.create_pipeline_now(desc);
        match self.device.pipeline_state(id) {
            PipelineState::Ready => Ok(id),
            other => Err(format!("the pipeline is not made: {other:?}")),
        }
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
        self.submit(&mut |region| {
            let mut pass = self.device.begin_compute(&PassHeader::main(1, region))?;
            record(&mut pass)?;
            pass.finish()
        })
    }

    /// Submits the pass of copies `record` fills, as [`ServedCard::compute`] does.
    fn copy(
        &self,
        record: &mut dyn FnMut(&mut PassRecorder<'_>) -> Result<(), GpuError>,
    ) -> Result<Duration, String> {
        self.submit(&mut |region| {
            let mut pass = self.device.begin_copy(&PassHeader::main(1, region))?;
            record(&mut pass)?;
            pass.finish()
        })
    }

    /// Submits the tape `record` gives with a region of the upload ring, in the background on the
    /// main queue, and waits for its end, so that the next submission needs no cut after it: the
    /// time from its deposit to its end seen.
    ///
    /// # Errors
    ///
    /// As [`ServedCard::open`], or what `record` refuses.
    pub fn submit(
        &self,
        record: &mut dyn FnMut(PassRegion) -> Result<CommandTape, GpuError>,
    ) -> Result<Duration, String> {
        let device = &self.device;
        let mut lease = None;
        self.wait("a background region is free", &mut || {
            lease = device.begin_background_region().ok();
            lease.is_some()
        })?;
        let mut lease = lease.ok_or("no background region")?;
        let tape = record(lease.pass_region()).map_err(said)?;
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
            self.copy(&mut |pass| {
                let from = uploaded(pass, chunk)?;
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
            self.copy(&mut |pass| {
                pass.cuts(&[COMPUTE_TO_COPY]);
                ticket = Some(pass.read_back(&self.ring, ReadSource::Buffer(range))?);
                Ok(())
            })?;
            self.take(ticket.ok_or("no reading back")?, &mut |bytes| {
                read.extend_from_slice(bytes);
            })?;
            offset += range.bytes;
        }
        Ok(read)
    }

    /// Writes `texels`, whole rows packed, over `texture`, of `size`, in one submission.
    ///
    /// # Errors
    ///
    /// As [`ServedCard::open`].
    pub fn write_texture(
        &self,
        texture: TextureId,
        size: [u32; EXTENT_AXES],
        texels: &[u8],
    ) -> Result<(), String> {
        let row_bytes = t3dd_base::saturated_u32(texels.len()) / size[1].max(1);
        self.copy(&mut |pass| {
            let range = uploaded(pass, texels)?;
            pass.copy_texture(&TextureCopy::BufferToTexture {
                from: BufferTexels { range, row_bytes },
                to: TextureRegion::corner(texture),
                extent: size,
            });
            Ok(())
        })?;
        Ok(())
    }

    /// The texels of `texture`, of `size` and `format`, by rows, packed.
    ///
    /// # Errors
    ///
    /// As [`ServedCard::open`], or a reading back that is lost.
    pub fn read_texture(
        &self,
        texture: TextureId,
        size: [u32; EXTENT_AXES],
        format: TextureFormat,
    ) -> Result<Vec<u8>, String> {
        let mut ticket = None;
        self.copy(&mut |pass| {
            let source = ReadSource::Texture {
                from: TextureRegion::corner(texture),
                extent: size,
                format,
            };
            ticket = Some(pass.read_back(&self.ring, source)?);
            Ok(())
        })?;
        let ticket = ticket.ok_or("no reading back")?;
        let row_bytes = ticket.row_bytes();
        let row = u64::from(size[0]) * format.texel_bytes();
        let mut packed = Vec::new();
        self.take(ticket, &mut |bytes| {
            packed = tight_rows(bytes, row_bytes, row)
        })?;
        Ok(packed)
    }

    /// Gives `read` the bytes of `ticket`, once they are there.
    fn take(&self, ticket: ReadTicket, read: &mut dyn FnMut(&[u8])) -> Result<(), String> {
        let mut waiting = Some(ticket);
        let mut failure = None;
        self.wait("the reading back is taken", &mut || {
            let Some(ticket) = waiting.take() else {
                return true;
            };
            match self.ring.try_take(&self.device, ticket, read) {
                Ok(ReadOutcome::NotYet(again)) => {
                    waiting = Some(again);
                    return false;
                }
                Ok(ReadOutcome::Ready) => {}
                Ok(other) => failure = Some(said(other)),
                Err(refused) => failure = Some(said(refused.error)),
            }
            true
        })?;
        failure.map_or(Ok(()), Err)
    }
}

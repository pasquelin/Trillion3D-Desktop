//! The device of a shape: one of Metal, on the adapter the layer chooses (`auto`), as the engine's
//! own tests of the realization open it; the machine read on it (DEC-148); the service point the
//! program plays between two images or two turns, outside every time read; the objects of the
//! shapes and their preparation.

use std::sync::Arc;

use t3dd_alloc::declare_account;
use t3dd_base::NanoDuration;
use t3dd_collections::intern;
use t3dd_gpu::{
    AdapterChoice, BackendOptions, BackgroundSubmit, BufferDesc, BufferId, BufferUsage,
    CommandTape, DeviceOptions, EXTENT_AXES, GpuDevice, GpuError, GpuSystem, MemoryKind,
    PassHeader, PassRecorder, PassRegion, QueueRole, ReadOutcome, ReadSource, ReadbackRing,
    TextureDesc, TextureFormat, TextureId, TextureUsage, TimelinePoint,
};
use t3dd_tasks::SchedulerConfig;
use t3dd_topology::CpuTopology;

/// The account of the objects the shapes make.
const ACCOUNT: &str = "bench.gpu_copies";
/// Fixed (math): the nanoseconds of a millisecond.
pub const NS_PER_MS: u64 = 1_000_000;
/// Fixed (structure): the number of the pass of a preparation or a reading, outside an image.
const OUTSIDE_PASS: u32 = 0;

/// A duration of `ms` milliseconds.
pub fn millis(ms: u64) -> NanoDuration {
    NanoDuration(ms.saturating_mul(NS_PER_MS))
}

/// A device of Metal on the adapter `auto` chooses, opened with `options`; refused, with the
/// reason, on a machine without an adapter at the floor: nothing is measured there.
pub fn open(options: &DeviceOptions) -> Result<Arc<GpuDevice>, String> {
    let mut system = (t3dd_gpu_metal::REALIZATION.make)(&BackendOptions::default())
        .and_then(|backend| GpuSystem::new(backend, None))
        .map_err(|e| format!("the adapters of Metal: {e}"))?;
    let adapter = match system.choose(AdapterChoice::Auto, false, None) {
        Ok(adapter) => adapter,
        Err(e @ GpuError::NoUsableAdapter { .. }) => {
            return Err(format!(
                "no adapter of this machine meets the floor of the layer ({e}): nothing is \
                 measured on this machine"
            ));
        }
        Err(e) => return Err(format!("an adapter of Metal: {e}")),
    };
    system
        .open(adapter, options)
        .map(Arc::new)
        .map_err(|e| format!("a device of Metal: {e}"))
}

/// The topology of the machine, read on it (DEC-148), with the line and the page the memory of
/// the engine reads: the line read, else the alignment the engine is compiled with.
pub fn machine() -> Result<CpuTopology, String> {
    let memory =
        t3dd_alloc::read_machine_memory_facts(t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES);
    let line = memory
        .cache_line_bytes
        .unwrap_or(t3dd_alloc::CACHE_ALIGNMENT_BYTES);
    t3dd_topology::read_topology(
        line,
        memory.page_bytes,
        SchedulerConfig::default().same_level_ratio,
    )
    .map_err(|e| format!("the topology of the machine: {e}"))
}

/// Plays one service point of `device` outside a module, as a game's module plays one between two
/// images: the deposits drained, the objects served (made resident, released), the reserves of
/// the presents reached given back. Never inside a time read.
pub fn serve(device: &GpuDevice) -> Result<(), String> {
    t3dd_gpu::conformance::service_point(device)
        .map(drop)
        .map_err(|e| format!("a service point: {e}"))
}

/// What a shape makes on its device, named and counted under the bench's account.
pub struct Maker<'d> {
    device: &'d GpuDevice,
    account: t3dd_alloc::MemoryAccount,
    name: t3dd_collections::NameId,
}

impl<'d> Maker<'d> {
    /// The maker of `device`.
    pub fn new(device: &'d GpuDevice) -> Result<Self, String> {
        Ok(Maker {
            device,
            account: declare_account(ACCOUNT).map_err(|_| "an account".to_owned())?,
            name: intern(ACCOUNT).map_err(|e| format!("a name: {e:?}"))?,
        })
    }

    /// A buffer of `bytes` in the memory of the card, for copies both ways.
    pub fn buffer(&self, bytes: u64) -> Result<BufferId, String> {
        self.device
            .create_buffer(
                &BufferDesc {
                    bytes,
                    kind: MemoryKind::Device,
                    usage: BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION),
                    account: self.account,
                    name: self.name,
                },
                None,
            )
            .map_err(|e| format!("a buffer of {bytes} bytes: {e}"))
    }

    /// A texture of `width` × `height` texels of `format` in the memory of the card, for copies
    /// both ways.
    pub fn texture(
        &self,
        [width, height]: [u32; EXTENT_AXES],
        format: TextureFormat,
    ) -> Result<TextureId, String> {
        self.device
            .create_texture(
                &TextureDesc {
                    width,
                    height,
                    mips: 1,
                    layers: 1,
                    samples: 1,
                    format,
                    usage: TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION),
                    kind: MemoryKind::Device,
                    account: self.account,
                    name: self.name,
                },
                None,
            )
            .map_err(|e| format!("a texture of {width} × {height}: {e}"))
    }
}

/// Records a pass of copies outside an image with `record`, submits it on the main queue, waits
/// for its value, at most `limit`, then plays a service point, which gives its background reserve
/// back for the next submission outside an image.
pub fn run_outside(
    device: &GpuDevice,
    limit: NanoDuration,
    record: impl FnOnce(&mut PassRecorder<'_>) -> Result<(), String>,
) -> Result<(), String> {
    let mut pass = device
        .begin_copy(&PassHeader::main(OUTSIDE_PASS, PassRegion::without()))
        .map_err(|e| format!("a pass outside an image: {e}"))?;
    record(&mut pass)?;
    let tape: CommandTape = pass
        .finish()
        .map_err(|e| format!("a tape outside an image: {e}"))?;
    let point = match device.submit_background(QueueRole::Main, &[&tape], &[], None) {
        Ok(BackgroundSubmit::Submitted(point)) => point,
        Ok(BackgroundSubmit::Queued(_)) => {
            // Nothing holds the main queue outside an image: its value is the last submitted.
            last_submitted(device)
        }
        Err(e) => return Err(format!("a submission outside an image: {e}")),
    };
    device
        .wait_until(point, limit)
        .map_err(|e| format!("the value {} outside an image: {e}", point.value))?;
    serve(device)
}

/// The point of the last value submitted on the main queue.
pub fn last_submitted(device: &GpuDevice) -> TimelinePoint {
    let value = device
        .queue_report()
        .iter()
        .find(|entry| entry.role == QueueRole::Main)
        .map_or(0, |entry| entry.submitted);
    TimelinePoint {
        role: QueueRole::Main,
        value,
    }
}

/// Plays service points until `ring` may be named by a tape, at most `limit`: a realization makes
/// a ring resident at the service point after its creation.
pub fn ready(device: &GpuDevice, ring: &ReadbackRing, limit: NanoDuration) -> Result<(), String> {
    let until = std::time::Instant::now() + core::time::Duration::from_nanos(limit.0);
    loop {
        serve(device)?;
        if ring.is_ready(device) {
            return Ok(());
        }
        if std::time::Instant::now() >= until {
            return Err("the ring of the check was never ready".to_owned());
        }
        std::thread::yield_now();
    }
}

/// Reads `from` back through `ring` once the card is done, at most `limit`: the bytes, copied out
/// of the ring, and the step of their rows. Outside every time read.
pub fn read_back(
    device: &GpuDevice,
    ring: &ReadbackRing,
    from: ReadSource,
    limit: NanoDuration,
) -> Result<(Vec<u8>, u64), String> {
    let mut asked = None;
    run_outside(device, limit, |pass| {
        asked = Some(
            pass.read_back(ring, from)
                .map_err(|e| format!("a read back: {e}"))?,
        );
        Ok(())
    })?;
    let mut ticket = asked.ok_or("no read back asked")?;
    let until = std::time::Instant::now() + core::time::Duration::from_nanos(limit.0);
    loop {
        let row_bytes = ticket.row_bytes();
        let mut seen = Vec::new();
        let outcome = ring
            .try_take(device, ticket, &mut |bytes| seen = bytes.to_vec())
            .map_err(|refused| format!("a read back taken: {}", refused.error))?;
        match outcome {
            ReadOutcome::Ready => return Ok((seen, row_bytes)),
            ReadOutcome::NotYet(again) => ticket = again,
            ReadOutcome::Unwritten => return Err("the read back was skipped".to_owned()),
            ReadOutcome::Lost => return Err("the device was lost".to_owned()),
        }
        if std::time::Instant::now() >= until {
            return Err("the read back never came".to_owned());
        }
        std::thread::yield_now();
    }
}

/// The options of a device of `parts` parts: the declared defaults of the crate built, but the
/// cases of image made at its opening, one per part at least (`gpu.pools.image_cases`), and the
/// reserves a queue holds raised, when the default is under it, to the floor those cases ask by
/// the crate's own check (`DeviceOptions::image_case_bound`, `gpu.pools.max_per_queue`).
pub fn options_for(parts: u32) -> Result<DeviceOptions, String> {
    let mut options = DeviceOptions::default();
    options.tapes.pools.image_cases = options.tapes.pools.image_cases.max(parts);
    match options.image_case_bound() {
        Ok(_) => {}
        Err(GpuError::SettingOutOfRange { key, lowest, .. })
            if key == t3dd_gpu::GpuPoolSettings::MAX_PER_QUEUE.name() =>
        {
            options.tapes.pools.max_per_queue = u32::try_from(lowest)
                .map_err(|_| format!("{key}: its floor {lowest} is past 32 bits"))?;
        }
        Err(e) => return Err(format!("the options of the device: {e}")),
    }
    options
        .image_case_bound()
        .map_err(|e| format!("the options of the device: {e}"))?;
    Ok(options)
}

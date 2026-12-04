//! The first set of commands of Metal played on the card of the machine (`docs/design/gpu.md`
//! §3.23, lot `metal-L1`), through the layer: a buffer copied into another, a texture cleared by a
//! pass, each read back; the values of a queue, the wait of the watcher, its cut and its wake.
//!
//! The objects are made, then a service point makes them resident before the first batch names
//! them: an allocation of its own under Metal is nameable from the service point after its
//! creation (§3.8). The uploads ask the service point of the upload ring, which the layer runs
//! inside its module only: they are played by the conformance suite.
#![cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]

use core::time::Duration;
use std::time::Instant;

use t3dd_alloc::declare_account;
use t3dd_base::NanoDuration;
use t3dd_collections::intern;
use t3dd_gpu::{
    AccessMask, AdapterChoice, BackendOptions, BackgroundSubmit, BufferCopy, BufferDesc, BufferId,
    BufferRange, BufferRef, BufferUsage, ColorAttachment, CommandTape, DeviceObject, DeviceOptions,
    GpuDevice, GpuError, GpuSystem, LoadAction, MemoryKind, NativeWait, PassHeader, PassRegion,
    QueueRole, ReadOutcome, ReadSource, ReadTicket, ReadbackRing, RenderPassDesc, ResourceState,
    StageMask, StoreAction, SubmitBackend, SyncCut, TextureDesc, TextureFormat, TextureId,
    TextureRegion, TextureUsage, WaitOutcome,
};
use t3dd_gpu_metal::MetalDevice;

/// How long a step waits for the card.
const PATIENCE: Duration = Duration::from_secs(5);
/// The bytes of the buffers.
const BUFFER_BYTES: u64 = 256;
/// The texels of the textures: a row of 16 bytes, the step of a row read back.
const EXTENT: [u32; 2] = [4, 4];
/// The colour of the clear, each channel 0 or 1, which `rgba8_unorm` writes exactly.
const CLEAR_COLOUR: [f32; 4] = [1.0, 0.0, 1.0, 1.0];
/// That colour as texels of `rgba8_unorm`.
const CLEARED_TEXEL: [u8; 4] = [255, 0, 255, 255];
/// The allocations the submission of the boundary makes each time (`t3dd_metal_bridge`,
/// `BridgeDevice::submit`, measured here): none in this crate, none in the layer; reported by the
/// author of `metal-L1` to be removed at the boundary. Compared for equality, so that the day it
/// goes this test says so and the count comes to zero.
const BOUNDARY_SUBMIT_ALLOCATIONS: u64 = 1;
/// The rounds that warm the pools before the round counted.
const WARM_ROUNDS: usize = 8;
/// How long service points give the pool of a round back.
const SETTLE: Duration = Duration::from_millis(20);
/// The cases of the ring of reading back.
const READ_SLOTS: u32 = 4;
/// The bytes of a case of the ring of reading back.
const READ_SLOT_BYTES: u64 = 4096;

/// The copies written made visible to the copies that follow.
const AFTER_COPY: SyncCut = SyncCut::Stages {
    before: StageMask::COPY,
    after: StageMask::COPY,
    before_access: AccessMask::COPY_WRITE,
    after_access: AccessMask(AccessMask::COPY_READ.0 | AccessMask::COPY_WRITE.0),
};
/// The writes of colour made visible to the copies that follow.
const AFTER_COLOUR: SyncCut = SyncCut::Stages {
    before: StageMask::COLOR_OUTPUT,
    after: StageMask::COPY,
    before_access: AccessMask::COLOR_WRITE,
    after_access: AccessMask::COPY_READ,
};

/// A failure of a step, said by its name.
type Outcome<T = ()> = Result<T, String>;

/// `what` failed with `error`.
fn failed(what: &'static str) -> impl FnOnce(GpuError) -> String {
    move |error| format!("{what}: {error:?}")
}

/// A device of Metal on the adapter `auto` chooses.
fn metal_device() -> Outcome<GpuDevice> {
    let backend = (t3dd_gpu_metal::REALIZATION.make)(&BackendOptions::default())
        .map_err(failed("the realization is made"))?;
    let mut system = GpuSystem::new(backend, None).map_err(failed("the system lists"))?;
    let adapter = system
        .choose(AdapterChoice::Auto, false, None)
        .map_err(failed("an adapter is chosen"))?;
    system
        .open(adapter, &DeviceOptions::default())
        .map_err(failed("the device opens"))
}

/// The whole of `buffer`.
const fn whole(buffer: BufferId) -> BufferRange {
    BufferRange {
        buffer: BufferRef::Buffer(buffer),
        offset: 0,
        bytes: BUFFER_BYTES,
    }
}

/// The first texel of `texture`.
const fn corner(texture: TextureId) -> TextureRegion {
    TextureRegion {
        texture,
        mip: 0,
        layer: 0,
        x: 0,
        y: 0,
    }
}

/// What the cases share: the device, its ring of reading back, the objects to destroy.
struct Bench {
    device: GpuDevice,
    ring: ReadbackRing,
    made: Vec<DeviceObject>,
}

impl Bench {
    fn open() -> Outcome<Self> {
        let device = metal_device()?;
        let ring = device
            .create_readback_ring(READ_SLOTS, READ_SLOT_BYTES)
            .map_err(failed("a ring of reading back is made"))?;
        Ok(Self {
            device,
            ring,
            made: Vec::new(),
        })
    }

    fn buffer(&mut self) -> Outcome<BufferId> {
        let desc = BufferDesc {
            bytes: BUFFER_BYTES,
            kind: MemoryKind::Device,
            usage: BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION),
            account: declare_account("test.metal_first_set").map_err(|e| format!("{e:?}"))?,
            name: intern("metal_first_set").map_err(|e| format!("{e:?}"))?,
        };
        let buffer = self
            .device
            .create_buffer(&desc, None)
            .map_err(failed("a buffer is made"))?;
        self.made.push(DeviceObject::Buffer(buffer));
        Ok(buffer)
    }

    fn texture(&mut self, usage: TextureUsage) -> Outcome<TextureId> {
        let desc = TextureDesc {
            width: EXTENT[0],
            height: EXTENT[1],
            mips: 1,
            layers: 1,
            samples: 1,
            format: TextureFormat::Rgba8Unorm,
            usage,
            kind: MemoryKind::Device,
            account: declare_account("test.metal_first_set").map_err(|e| format!("{e:?}"))?,
            name: intern("metal_first_set").map_err(|e| format!("{e:?}"))?,
        };
        let texture = self
            .device
            .create_texture(&desc, None)
            .map_err(failed("a texture is made"))?;
        self.made.push(DeviceObject::Texture(texture));
        Ok(texture)
    }

    /// Service points until every object made is resident.
    fn settle(&self) -> Outcome {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let _ = self.device.serve_objects();
            let ready = self.made.iter().all(|made| match *made {
                DeviceObject::Buffer(buffer) => {
                    self.device.buffer_state(buffer) == ResourceState::Ready
                }
                DeviceObject::Texture(texture) => {
                    self.device.texture_state(texture) == ResourceState::Ready
                }
                _ => true,
            });
            if ready {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("the objects become resident".into());
            }
            std::thread::yield_now();
        }
    }

    /// Submits `tapes` in the background on the main queue: its value, reached, then a service
    /// point, which gives the pools of the batch back to their reservoir.
    fn run(&self, tapes: &[&CommandTape]) -> Outcome<u64> {
        let deadline = Instant::now() + PATIENCE;
        let submitted = loop {
            match self
                .device
                .submit_background(QueueRole::Main, tapes, &[], None)
            {
                // The pool of the batch before comes back once the card let it go: a service
                // point later, as in the loop of the images.
                Err(GpuError::PoolExhausted { .. }) if Instant::now() < deadline => {
                    let _ = self.device.serve_objects();
                    std::thread::yield_now();
                }
                submitted => break submitted.map_err(failed("the tapes are submitted"))?,
            }
        };
        let BackgroundSubmit::Submitted(point) = submitted else {
            return Err("the submission left at once".into());
        };
        while self.device.completed(QueueRole::Main) < point.value {
            if Instant::now() >= deadline {
                return Err("the card reaches the value submitted".into());
            }
            std::thread::yield_now();
        }
        let _ = self.device.serve_objects();
        Ok(point.value)
    }

    /// The bytes `ticket` reads, once written.
    fn read(&self, mut ticket: ReadTicket) -> Outcome<Vec<u8>> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let mut read = Vec::new();
            let outcome = self
                .ring
                .try_take(&self.device, ticket, &mut |bytes| read = bytes.to_vec())
                .map_err(|refused| format!("a reading is taken: {:?}", refused.error))?;
            match outcome {
                ReadOutcome::Ready => return Ok(read),
                ReadOutcome::NotYet(again) => ticket = again,
                other => return Err(format!("a reading is written: {other:?}")),
            }
            if Instant::now() >= deadline {
                return Err("a reading is written before the deadline".into());
            }
            std::thread::yield_now();
        }
    }

    fn close(self) -> Outcome {
        for made in self.made {
            self.device
                .destroy(made)
                .map_err(failed("an object is destroyed"))?;
        }
        Ok(())
    }
}

/// A buffer copied into another, both read back after the copy: the same bytes.
fn buffers_round_trip(bench: &mut Bench) -> Outcome {
    let (first, second) = (bench.buffer()?, bench.buffer()?);
    bench.settle()?;
    let mut pass = bench
        .device
        .begin_copy(&PassHeader {
            pass: 1,
            queue: QueueRole::Main,
            region: PassRegion::without(),
            accesses: &[],
        })
        .map_err(failed("a pass of copies begins"))?;
    pass.copy_buffer(&BufferCopy {
        from: whole(first),
        to: second,
        to_offset: 0,
    });
    pass.cuts(&[AFTER_COPY]);
    let first_ticket = pass
        .read_back(&bench.ring, ReadSource::Buffer(whole(first)))
        .map_err(failed("a reading is recorded"))?;
    let second_ticket = pass
        .read_back(&bench.ring, ReadSource::Buffer(whole(second)))
        .map_err(failed("a reading is recorded"))?;
    let tape = pass.finish().map_err(failed("the pass ends"))?;
    bench.run(&[&tape])?;
    let (from, to) = (bench.read(first_ticket)?, bench.read(second_ticket)?);
    if from != to || to.len() != usize::try_from(BUFFER_BYTES).unwrap_or(0) {
        return Err(format!("the copy arrives whole: {from:?} into {to:?}"));
    }
    Ok(())
}

/// A texture cleared by a pass, then read back.
fn texture_cleared(bench: &mut Bench) -> Outcome {
    let cleared = bench.texture(TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE))?;
    bench.settle()?;
    let colors = [ColorAttachment {
        target: corner(cleared),
        load: LoadAction::Clear(CLEAR_COLOUR),
        store: StoreAction::Store,
    }];
    let clear = bench
        .device
        .begin_render(
            &RenderPassDesc {
                colors: &colors,
                depth: None,
                resumes: false,
                suspends: false,
            },
            &PassHeader {
                pass: 1,
                queue: QueueRole::Main,
                region: PassRegion::without(),
                accesses: &[],
            },
        )
        .map_err(failed("a pass of render begins"))?
        .finish()
        .map_err(failed("the pass ends"))?;
    let mut reads = bench
        .device
        .begin_copy(&PassHeader {
            pass: 2,
            queue: QueueRole::Main,
            region: PassRegion::without(),
            accesses: &[],
        })
        .map_err(failed("a pass of copies begins"))?;
    reads.cuts(&[AFTER_COLOUR]);
    let ticket = reads
        .read_back(
            &bench.ring,
            ReadSource::Texture {
                from: corner(cleared),
                extent: EXTENT,
                format: TextureFormat::Rgba8Unorm,
            },
        )
        .map_err(failed("a reading is recorded"))?;
    let reads = reads.finish().map_err(failed("the pass ends"))?;
    bench.run(&[&clear, &reads])?;
    let read = bench.read(ticket)?;
    let texels = usize::try_from(EXTENT[0] * EXTENT[1]).unwrap_or(0);
    if read.len() != texels * CLEARED_TEXEL.len()
        || read
            .chunks(CLEARED_TEXEL.len())
            .any(|texel| texel != CLEARED_TEXEL)
    {
        return Err(format!("the clear writes its colour: {read:?}"));
    }
    Ok(())
}

#[test]
fn a_copy_and_a_clear_arrive_whole() {
    let played = Bench::open().and_then(|mut bench| {
        buffers_round_trip(&mut bench)?;
        texture_cleared(&mut bench)?;
        bench.close()
    });
    assert_eq!(played, Ok(()));
}

#[test]
fn queue_values_follow_their_submissions() {
    let played = Bench::open().and_then(|bench| {
        let before = bench.device.completed(QueueRole::Main);
        let first = bench.run(&[])?;
        let second = bench.run(&[])?;
        if !(before < first && first < second) {
            return Err(format!("values {before} {first} {second}"));
        }
        if bench.device.completed(QueueRole::Main) < second {
            return Err("the value reached is read".into());
        }
        bench.close()
    });
    assert_eq!(played, Ok(()));
}

/// The realization under `device`.
fn metal(device: &GpuDevice) -> Outcome<&MetalDevice> {
    device
        .realization()
        .downcast_ref()
        .ok_or_else(|| "the realization is Metal".into())
}

#[test]
fn metal_watch_wakes_on_first_queue() {
    let played = Bench::open().and_then(|bench| {
        let metal = metal(&bench.device)?;
        let native = bench.device.queues().native(QueueRole::Main);
        let value = bench.run(&[])?;
        // Reached already: at once.
        let reached = metal.wait_any(
            &[NativeWait {
                queue: native,
                value,
            }],
            NanoDuration(0),
        );
        if reached != WaitOutcome::Reached {
            return Err(format!("a value reached is said at once: {reached:?}"));
        }
        // A value never submitted: the deadline, never before it; a wake the submission posed
        // ends a wait first, as the loop of the watcher takes it.
        let timeout = Duration::from_millis(20);
        let start = Instant::now();
        let late = loop {
            let outcome = metal.wait_any(
                &[NativeWait {
                    queue: native,
                    value: value + 1_000,
                }],
                NanoDuration(u64::try_from(timeout.as_nanos()).unwrap_or(u64::MAX)),
            );
            if outcome != WaitOutcome::Woken || start.elapsed() >= PATIENCE {
                break outcome;
            }
        };
        if late != WaitOutcome::TimedOut || start.elapsed() < timeout {
            return Err(format!(
                "the deadline passes: {late:?} after {:?}",
                start.elapsed()
            ));
        }
        bench.close()
    });
    assert_eq!(played, Ok(()));
}

#[test]
fn a_cut_wait_returns_within_a_slice() {
    let played = Bench::open().and_then(|bench| {
        let metal = metal(&bench.device)?;
        let native = bench.device.queues().native(QueueRole::Main);
        let armed = [NativeWait {
            queue: native,
            value: u64::MAX,
        }];
        let long = NanoDuration(u64::try_from(PATIENCE.as_nanos()).unwrap_or(u64::MAX));
        let woken = std::thread::scope(|scope| {
            let waiter = scope.spawn(|| {
                let start = Instant::now();
                (metal.wait_any(&armed, long), start.elapsed())
            });
            std::thread::sleep(Duration::from_millis(10));
            metal.wake_wait();
            waiter.join()
        });
        let Ok((outcome, took)) = woken else {
            return Err("the waiter ends".into());
        };
        if outcome != WaitOutcome::Woken || took >= PATIENCE {
            return Err(format!("a wake ends the wait: {outcome:?} after {took:?}"));
        }
        metal.cut_wait();
        let cut = metal.wait_any(&armed, long);
        if cut != WaitOutcome::Cut {
            return Err(format!("a cut stays: {cut:?}"));
        }
        bench.close()
    });
    assert_eq!(played, Ok(()));
}

#[test]
fn a_background_round_allocates_nothing() {
    let played = Bench::open().and_then(|mut bench| {
        let (first, second) = (bench.buffer()?, bench.buffer()?);
        bench.settle()?;
        let record = |bench: &Bench| -> Outcome<CommandTape> {
            let mut pass = bench
                .device
                .begin_copy(&PassHeader {
                    pass: 1,
                    queue: QueueRole::Main,
                    region: PassRegion::without(),
                    accesses: &[],
                })
                .map_err(failed("a pass of copies begins"))?;
            pass.copy_buffer(&BufferCopy {
                from: whole(first),
                to: second,
                to_offset: 0,
            });
            pass.cuts(&[AFTER_COPY]);
            pass.finish().map_err(failed("the pass ends"))
        };
        // Warmed: the parts of the batches of a pool are made at its first opening, and the
        // reservoir grows at the service point after a refusal; each pool, taken in turn, comes
        // back to it after its round.
        for _ in 0..WARM_ROUNDS {
            let tape = record(&bench)?;
            bench.run(&[&tape])?;
            let settled = Instant::now();
            while settled.elapsed() < SETTLE {
                let _ = bench.device.serve_objects();
                std::thread::yield_now();
            }
        }
        let tape = record(&bench)?;
        let metal = metal(&bench.device)?;
        let native = bench.device.queues().native(QueueRole::Main);
        // The path of a submission alone: an encoding, a submission, the value read, a wait
        // already reached; the service point is off the image.
        // The first wait binds the watch thread, once.
        let _ = metal.wait_any(
            &[NativeWait {
                queue: native,
                value: 0,
            }],
            NanoDuration(0),
        );
        let mut submitted = None;
        let counted = allocation_counter::measure(|| {
            submitted = Some(
                bench
                    .device
                    .submit_background(QueueRole::Main, &[&tape], &[], None),
            );
            let _ = bench.device.completed(QueueRole::Main);
            let _ = metal.wait_any(
                &[NativeWait {
                    queue: native,
                    value: 0,
                }],
                NanoDuration(0),
            );
        });
        if !matches!(submitted, Some(Ok(BackgroundSubmit::Submitted(_)))) {
            return Err(format!("the round is submitted: {submitted:?}"));
        }
        if counted.count_total != BOUNDARY_SUBMIT_ALLOCATIONS {
            return Err(format!("a round allocated {} times", counted.count_total));
        }
        bench.close()
    });
    assert_eq!(played, Ok(()));
}

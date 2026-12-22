//! The final pass on the card, each image compared with the calculation of the processor
//! (`reference`): the package of the sealed test shaders the tooling makes
//! (`dev.test_shaders.generate`), which compiles the four programs from `tests/shaders/`, verified for
//! real under the key of the build. Each test is ignored by default and run by the step `sealed-draw`
//! of `tools/check.sh`; without the package or without an adapter at the floor it says it is skipped,
//! never fails; a package asked for whose files cannot be read fails it.
//!
//! No test reads the clock: a wait is bounded by `TEST_WAIT_LIMIT`, which only a hang reaches.

mod final_pass;

use core::time::Duration;
use std::path::PathBuf;

use t3dd_base::ColorSpace;
use t3dd_base::test_support::{TEST_WAIT_LIMIT, until_within};
use t3dd_collections::{ContentHash, NameId, intern};
use t3dd_gpu::conformance::{
    NO_ADAPTER_AT_THE_FLOOR, NO_TEST_SHADERS, TEST_SHADERS_VARIABLE, open_auto_device,
    service_point,
};
use t3dd_gpu::{
    BackgroundSubmit, BufferTexels, ColorAttachment, CommandTape, DeviceOptions, EXTENT_AXES,
    GpuDevice, GpuError, LoadAction, PassHeader, PassRegion, PieceUse, PipelineDesc,
    PipelineFallbacks, PipelineId, PipelineKind, PipelineReads, PipelineState, QueueRole,
    ReadOutcome, ReadSource, ReadbackRing, RenderPassDesc, ResourceState, SIGNATURE_BYTES,
    SealedArtifact, StageEntry, StoreAction, TARGET_SHAPE_COLORS, TargetShape, TextureCopy,
    TextureDesc, TextureFormat, TextureId, TextureRegion, TextureUsage, ViewDesc, ViewResource,
};
use t3dd_gpu_words::SealTable;
use t3dd_math::half::{from_half, to_half};
use t3dd_math::{AXES, VEC4_AXES};
use t3dd_present::FinalProfile;

use crate::pass::{SourceSpace, TRIANGLE, push_of};
use crate::shaders::FLAG_EXACT_READ;
use crate::shaders::generated::{FinalPassPush, SCREEN_PASS_FINAL_BGRA8};
use crate::state::stretched_sampler;

/// Fixed (format): the file of the signed table of the package.
const TABLE_FILE: &str = "table";
/// Fixed (format): the file of the signature of the table.
const SIGNATURE_FILE: &str = "signature";
/// Fixed (test): the bytes of a case of the ring of reading back: the largest image of the tests.
const READ_BYTES: u64 = 1 << 18;
/// Fixed (test): the cases of the ring of reading back.
const READ_SLOTS: u32 = 2;
/// Fixed (test): no pause between two looks of a wait: the thread yields.
const NO_PAUSE: Duration = Duration::ZERO;

/// An image of the tests: its colours by rows, and its size.
#[derive(Clone, Debug)]
struct Picture {
    size: [u32; EXTENT_AXES],
    colors: Vec<[f32; AXES]>,
}

impl Picture {
    /// The image of `size` whose pixel at each place is `color` of that place.
    fn of(size: [u32; EXTENT_AXES], color: impl Fn([u32; 2]) -> [f32; AXES]) -> Self {
        let [width, height] = size;
        let colors = (0..height)
            .flat_map(|y| (0..width).map(move |x| [x, y]))
            .map(color)
            .collect();
        Self { size, colors }
    }

    /// Its pixels, each with its place.
    fn pixels(&self) -> impl Iterator<Item = ([u32; 2], [f32; AXES])> + '_ {
        let [width, height] = self.size;
        (0..height)
            .flat_map(move |y| (0..width).map(move |x| [x, y]))
            .zip(self.colors.iter().copied())
    }
}

/// The name of the artifact of `profile`: that of its source in `tests/shaders/`.
fn artifact_file(profile: FinalProfile) -> String {
    format!("final_{}.metallib", profile.name())
}

/// The package of the sealed test shaders. `None`, said "skipped", without the variable.
struct Package {
    folder: PathBuf,
    table: Vec<u8>,
    signature: [u8; SIGNATURE_BYTES],
}

impl Package {
    fn read() -> Option<Self> {
        let Some(folder) = std::env::var_os(TEST_SHADERS_VARIABLE) else {
            eprintln!("skipped: {NO_TEST_SHADERS}");
            return None;
        };
        let folder = PathBuf::from(folder);
        let signature = <[u8; SIGNATURE_BYTES]>::try_from(Self::file(&folder, SIGNATURE_FILE))
            .unwrap_or_else(|_| panic!("a signature of {SIGNATURE_BYTES} bytes"));
        Some(Self {
            table: Self::file(&folder, TABLE_FILE),
            signature,
            folder,
        })
    }

    /// The bytes of the file `name` of `folder`.
    fn file(folder: &std::path::Path, name: &str) -> Vec<u8> {
        std::fs::read(folder.join(name)).unwrap_or_else(|error| {
            panic!("{TEST_SHADERS_VARIABLE} names {folder:?}, whose {name} is unreadable: {error}")
        })
    }

    /// The artifact of `profile` and its rank in the signed table.
    fn artifact(&self, profile: FinalProfile) -> (Vec<u8>, u32) {
        let name = artifact_file(profile);
        let bytes = Self::file(&self.folder, &name);
        let hash = ContentHash::of(&bytes);
        let mut hashes = Vec::new();
        let read = SealTable::open(&self.table)
            .and_then(|table| table.read(&mut |entry| hashes.push(entry.hash)));
        assert!(read.is_some(), "the signed table reads");
        let rank = hashes
            .iter()
            .position(|listed| *listed == hash)
            .unwrap_or_else(|| panic!("{name} is in the signed table"));
        (bytes, t3dd_base::saturated_u32(rank))
    }
}

fn account() -> t3dd_alloc::MemoryAccount {
    t3dd_alloc::declare_account("test.screen_pass.sealed")
        .unwrap_or_else(|error| panic!("an account: {error:?}"))
}

fn named(text: &str) -> NameId {
    intern(text).unwrap_or_else(|error| panic!("the name {text}: {error:?}"))
}

/// Waits until `done`, a service point of `device` before each look.
fn served(device: &GpuDevice, what: &str, done: &mut dyn FnMut() -> bool) {
    let came = until_within(TEST_WAIT_LIMIT, NO_PAUSE, &mut || {
        let _ = service_point(device);
        done()
    });
    assert!(came, "{what}");
}

/// The block pushed for a source of the size of the output, in `space`, with `flags`.
fn pushed(space: ColorSpace, flags: u32, size: [u32; EXTENT_AXES]) -> FinalPassPush {
    let space = SourceSpace::of(space).unwrap_or_else(|error| panic!("a linear space: {error}"));
    push_of(&space, flags, size, size)
}

/// A device of Metal, the package of the four programs and a ring of reading back.
struct Card {
    package: Package,
    ring: ReadbackRing,
    device: GpuDevice,
}

impl Card {
    /// `None`, said "skipped", without an adapter at the floor or without the package.
    fn open() -> Option<Self> {
        let opened = open_auto_device(&t3dd_gpu_metal::REALIZATION, &DeviceOptions::default());
        let Some(device) = opened.unwrap_or_else(|error| panic!("a device opens: {error:?}"))
        else {
            eprintln!("skipped: {NO_ADAPTER_AT_THE_FLOOR}");
            return None;
        };
        let package = Package::read()?;
        let ring = device
            .create_readback_ring(READ_SLOTS, READ_BYTES)
            .unwrap_or_else(|error| panic!("a ring of reading back: {error:?}"));
        served(&device, "the upload ring is made", &mut || {
            device.upload_ring().background_regions() > 0 && ring.is_ready(&device)
        });
        Some(Self {
            package,
            ring,
            device,
        })
    }

    /// The pipeline of `profile` into `format`, with the state of the recipes of the pass.
    fn pipeline(&self, profile: FinalProfile, format: TextureFormat) -> PipelineId {
        let (bytes, index) = self.package.artifact(profile);
        let package = self
            .device
            .verify_package(&self.package.table, &self.package.signature)
            .unwrap_or_else(|error| panic!("the package verifies: {error:?}"));
        let artifact = SealedArtifact {
            bytes: &bytes,
            package: &package,
            index,
        };
        let mut colors = [None; TARGET_SHAPE_COLORS];
        colors[0] = Some(format);
        let entry = |name| StageEntry {
            artifact,
            entry: named(name),
        };
        let id = self.device.create_pipeline_now(&PipelineDesc {
            name: named("test.screen_pass.sealed"),
            kind: PipelineKind::Render {
                vertex: entry("final_vertex"),
                fragment: Some(entry("final_fragment")),
            },
            constants: &[],
            fixed: SCREEN_PASS_FINAL_BGRA8.fixed,
            targets: TargetShape::Fixed {
                colors,
                depth: None,
            },
            push_bytes: t3dd_base::saturated_u32(size_of::<FinalPassPush>()),
            reads: PipelineReads::default(),
            pieces: PieceUse::Whole,
            fallbacks: PipelineFallbacks::default(),
            account: account(),
        });
        assert_eq!(
            self.device.pipeline_state(id),
            PipelineState::Ready,
            "the pipeline of {profile:?} is made"
        );
        id
    }

    /// A texture of `size` and `format`, resident.
    fn texture(
        &self,
        size: [u32; EXTENT_AXES],
        format: TextureFormat,
        usage: TextureUsage,
    ) -> TextureId {
        let desc =
            TextureDesc::one_level(size, format, usage, account(), named("test.screen_pass"));
        let texture = self
            .device
            .create_texture(&desc, None)
            .unwrap_or_else(|error| panic!("a texture: {error:?}"));
        served(&self.device, "the texture becomes resident", &mut || {
            self.device.texture_state(texture) == ResourceState::Ready
        });
        texture
    }

    /// Submits in the background, on the main queue, the tape `record` gives with a region of the
    /// upload ring, and waits for the card: the next submission needs no cut after it.
    fn submit(&self, record: &mut dyn FnMut(PassRegion) -> Result<CommandTape, GpuError>) {
        let device = &self.device;
        let mut lease = None;
        served(device, "a background region", &mut || {
            lease = device.begin_background_region().ok();
            lease.is_some()
        });
        let mut lease = lease.unwrap_or_else(|| panic!("a region"));
        let tape = record(lease.pass_region()).unwrap_or_else(|error| panic!("a tape: {error:?}"));
        let submitted = device.submit_background(QueueRole::Main, &[&tape], &[], Some(&mut lease));
        let Ok(BackgroundSubmit::Submitted(point)) = submitted else {
            panic!("the tape is submitted: {submitted:?}");
        };
        drop(lease);
        served(device, "the card reaches the submission", &mut || {
            device.completed(QueueRole::Main) >= point.value
        });
    }

    /// A texture that holds `picture`: in whole floats for an `exact` read, so that the card reads the
    /// very numbers the processor does; else in half floats, which every card filters.
    fn source(&self, picture: &Picture, exact: bool) -> TextureId {
        let usage = TextureUsage::SHADER_READ.with(TextureUsage::COPY_DESTINATION);
        let texels = picture
            .colors
            .iter()
            .map(|[red, green, blue]| [*red, *green, *blue, 1.0]);
        let (format, bytes): (_, Vec<u8>) = if exact {
            let whole = texels.flat_map(|texel: [f32; VEC4_AXES]| texel.map(f32::to_le_bytes));
            (TextureFormat::Rgba32Float, whole.flatten().collect())
        } else {
            let halves = texels.flat_map(|texel| texel.map(|part| to_half(part).to_le_bytes()));
            (TextureFormat::Rgba16Float, halves.flatten().collect())
        };
        let texture = self.texture(picture.size, format, usage);
        let row_bytes = t3dd_base::saturated_u32(bytes.len()) / picture.size[1];
        self.submit(&mut |region| {
            let mut pass = self.device.begin_copy(&PassHeader::main(1, region))?;
            let range = pass.upload(bytes.len(), &mut |slice| {
                // The slice holds exactly the bytes asked: the write is never refused.
                let _ = slice.write(0, &bytes);
            })?;
            pass.copy_texture(&TextureCopy::BufferToTexture {
                from: BufferTexels { range, row_bytes },
                to: TextureRegion::corner(texture),
                extent: picture.size,
            });
            pass.finish()
        });
        texture
    }

    /// The bytes the program `profile` writes into an output of `size` and `format`, of the source
    /// `picture`, `push` completed by the index of the source and, for a stretched read, by that of
    /// the sampler the module makes; by rows, packed.
    fn drawn(
        &self,
        (profile, format): (FinalProfile, TextureFormat),
        mut push: FinalPassPush,
        picture: &Picture,
        size: [u32; EXTENT_AXES],
    ) -> Vec<u8> {
        let pipeline = self.pipeline(profile, format);
        let exact = push.flags & FLAG_EXACT_READ != 0;
        let view = ViewDesc {
            resource: ViewResource::Texture(self.source(picture, exact)),
            writable: false,
        };
        let mut source = None;
        served(&self.device, "the view of the source is made", &mut || {
            source = self.device.create_view(&view).ok().map(|view| view.index());
            source.is_some()
        });
        push.set_source(source.unwrap_or_else(|| panic!("the index of the source")));
        if !exact {
            let sampler = stretched_sampler(&self.device)
                .unwrap_or_else(|code| panic!("the sampler of a stretched read: {code:?}"));
            push.set_sampler(sampler.index());
        }
        let usage = TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE);
        let output = self.texture(size, format, usage);
        self.submit(&mut |region| {
            let mut pass = self.device.begin_render(
                &RenderPassDesc {
                    colors: &[ColorAttachment {
                        target: TextureRegion::corner(output),
                        load: LoadAction::DontCare,
                        store: StoreAction::Store,
                    }],
                    depth: None,
                    resumes: false,
                    suspends: false,
                },
                &PassHeader::main(1, region),
            )?;
            pass.set_pipeline(pipeline)?;
            pass.push_data(bytemuck::bytes_of(&push))?;
            pass.draw(&TRIANGLE);
            pass.finish()
        });
        self.texels(output, size, format)
    }

    /// The bytes of `texture`, by rows, packed.
    fn texels(
        &self,
        texture: TextureId,
        size: [u32; EXTENT_AXES],
        format: TextureFormat,
    ) -> Vec<u8> {
        let mut ticket = None;
        self.submit(&mut |region| {
            let mut pass = self.device.begin_copy(&PassHeader::main(1, region))?;
            ticket = Some(pass.read_back(
                &self.ring,
                ReadSource::Texture {
                    from: TextureRegion::corner(texture),
                    extent: size,
                    format,
                },
            )?);
            pass.finish()
        });
        let ticket = ticket.unwrap_or_else(|| panic!("a ticket"));
        let whole = |bytes: u64| usize::try_from(bytes).unwrap_or(usize::MAX);
        let step = whole(ticket.row_bytes());
        let row = whole(u64::from(size[0]) * format.texel_bytes());
        let mut packed = Vec::new();
        let mut waiting = Some(ticket);
        served(&self.device, "the reading back is taken", &mut || {
            let Some(ticket) = waiting.take() else {
                return true;
            };
            let outcome = self.ring.try_take(&self.device, ticket, &mut |bytes| {
                for line in bytes.chunks(step) {
                    packed.extend_from_slice(line.get(..row).unwrap_or(line));
                }
            });
            match outcome {
                Ok(ReadOutcome::NotYet(again)) => {
                    waiting = Some(again);
                    false
                }
                Ok(ReadOutcome::Ready) => true,
                Ok(other) => panic!("a reading back is ready: {other:?}"),
                Err(refused) => panic!("a reading back is taken: {:?}", refused.error),
            }
        });
        packed
    }
}

/// The colours of `bytes`, texels of `Bgra8Unorm`.
fn colors_of_bgra8(bytes: &[u8]) -> Vec<[f32; AXES]> {
    let part = |byte: u8| f32::from(byte) / f32::from(u8::MAX);
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|[blue, green, red, _]| [part(*red), part(*green), part(*blue)])
        .collect()
}

/// The colours of `bytes`, texels of `Rgba16Float`.
fn colors_of_half(bytes: &[u8]) -> Vec<[f32; AXES]> {
    let halves: Vec<f32> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|half| from_half(u16::from_le_bytes(*half)))
        .collect();
    halves
        .as_chunks::<VEC4_AXES>()
        .0
        .iter()
        .map(|[red, green, blue, _]| [*red, *green, *blue])
        .collect()
}

//! The tests of the drawing of the boundary that read the package of test shaders the tooling seals
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
//! §14, lot `metal-pont-dessin`;
//! `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`
//! and 50):
//! `crates/t3dd_metal_bridge/tests/shaders/{triangle,depth_pair,write_args,sample_case}.slang`,
//! compiled by `slangc` into `metallib`, their table signed by the key of development of the
//! machine, and verified here for real, under the key of the build. Each is ignored by default and
//! run by the step `sealed-draw` of `tools/check.sh`, which exports the folder of the package
//! (`T3DD_TEST_SHADERS`) and the key of the build (`T3DD_GPU_SHADER_TRUST_KEY`); without the
//! folder, or under a key of the build that is not the package's, each says it is skipped, never
//! fails; a folder named whose files cannot be read fails it, so that no test of the package passes
//! without having run (the test of allocation, which no step of guard counts, included). Each runs
//! on every path of the machine, Metal 4 and Metal 3, on the card.
//!
//! The helpers of the module ([`DrawStage`], [`Shaders`]) serve the test of allocation of the
//! drawing too, which lives outside it (`crate::draw`), run by the step `bridge-alloc`.

use std::path::PathBuf;

use crate::BridgeError;
use crate::access::{
    AccessCheck, AccessEntry, AccessMask, CutEntry, LastAccess, QueueRole, StageMask,
    flat::{Flat, Nested},
};
use crate::common::{options, paths};
use crate::compute::DISPATCH_ARGUMENTS_BYTES;
use crate::cut::{Cut, PassKinds};
use crate::depth_stencil::{CompareOp, DepthStencilDesc};
use crate::device::tests::{send, wait_done};
use crate::device::{BridgeDevice, OpenOptions, open};
use crate::draw::{
    BindAddresses, ColorAttachmentDesc, DRAW_ARGUMENTS_BYTES, DepthAttachmentDesc, DrawCall,
    LoadOp, PushData, RenderTargets, StoreOp,
};
use crate::encode::tests::{RING_BYTES, Stage};
use crate::encode::{BufferFill, NativeBatch};
use crate::memory::{
    BufferDesc, BufferUsage, MemoryKind, TextureDesc, TextureFormat, TextureUsage, ViewDesc,
};
use crate::pipeline::{ColorTargetState, ComputePipelineDesc, RenderPipelineDesc, ShaderEntry};
use crate::queue::ApiPath;
use crate::seal::{SIGNATURE_BYTES, SealedArtifact, VerifiedPackage};
use crate::table::{NativeSlot, NotYet, ReleaseRefusal};
use crate::test_support::Must;
use objc2_metal::MTLSharedEvent;
use t3dd_gpu_words::{PrimitiveKind, SamplerDesc, SamplerFilter, WRITE_ALL, WRITE_RED};

/// Fixed (format): the variable that names the folder of the package
/// (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md`
/// point 5).
const PACKAGE_VARIABLE: &str = "T3DD_TEST_SHADERS";

/// Fixed (format): what a sealed test says without the package
/// (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68.md`
/// point 1).
pub(crate) const NO_PACKAGE: &str = "skipped: no sealed test shaders (run cargo xtask call \
                                     dev.test_shaders.generate and export what it says)";

/// The pipelines and states a device of these tests may hold.
const PIPELINES: usize = 16;

/// The side of the targets of these tests, in texels.
pub(crate) const SIDE: u32 = 4;

/// The format of the targets of color.
const COLOR: TextureFormat = TextureFormat::Rgba8Unorm;

/// The bytes of the block of push data of the triangle: one color of four floats.
pub(crate) const TRIANGLE_PUSH: u32 = 16;

/// The bytes of the block of push data of the kernels: four words and a case, padded as a block
/// of constants is.
pub(crate) const KERNEL_PUSH: u32 = 32;

/// The color the triangle is drawn in, and the texel it gives in [`COLOR`], within one step of
/// rounding.
const TRIANGLE_COLOR: [f32; 4] = [0.25, 0.5, 0.75, 1.0];
const TRIANGLE_TEXEL: [u8; 4] = [64, 128, 191, 255];

/// The texels of the near and the far triangles of the pair, red and green.
const NEAR_TEXEL: [u8; 4] = [255, 0, 0, 255];
const FAR_TEXEL: [u8; 4] = [0, 255, 0, 255];

/// The stages and the accesses the declared accesses of these tests name, the words of the layer
/// (the boundary compares them only).
const STAGE_COMPUTE: StageMask = StageMask::COMPUTE;
const STAGE_INDIRECT: StageMask = StageMask::INDIRECT;
const ACCESS_WRITE: AccessMask = AccessMask::SHADER_WRITE;
const ACCESS_INDIRECT: AccessMask = AccessMask::INDIRECT_READ;

/// The one logical queue of these tests.
const MAIN: QueueRole = QueueRole::Main;

/// The thousandths of the budget the check of these tests reserves.
const PERMILLE: u16 = 10;

/// The package of test shaders, verified, and the bytes of its artifacts. Read here, not by
/// `t3dd_gpu::conformance::SealedPackage`: the boundary lies under the layer and does not see it,
/// and the ranks come from its own [`VerifiedPackage`].
pub(crate) struct Shaders {
    pub(crate) table: Vec<u8>,
    pub(crate) signature: [u8; SIGNATURE_BYTES],
    pub(crate) package: VerifiedPackage,
    pub(crate) triangle: Vec<u8>,
    pub(crate) depth_pair: Vec<u8>,
    pub(crate) write_args: Vec<u8>,
    /// The texture stretched through a sampler.
    sample_case: Vec<u8>,
}

impl Shaders {
    /// The package the tooling sealed in the folder [`PACKAGE_VARIABLE`] names, verified by
    /// `device` under the key of the build: none, said, without the variable, or under another key.
    pub(crate) fn read(device: &BridgeDevice) -> Option<Self> {
        let found = std::env::var_os(PACKAGE_VARIABLE)
            .and_then(|folder| Self::read_in(device, &PathBuf::from(folder)));
        if found.is_none() {
            eprintln!("{NO_PACKAGE}");
        }
        found
    }

    /// The package of `folder`, verified by `device`; none under another key. A folder named
    /// whose files cannot be read, or whose signature has not its length, fails the test: the
    /// package was asked for and is not there.
    fn read_in(device: &BridgeDevice, folder: &std::path::Path) -> Option<Self> {
        let read = |name: &str| {
            std::fs::read(folder.join(name)).unwrap_or_else(|error| {
                panic!("{PACKAGE_VARIABLE} names {folder:?}, whose {name} is unreadable: {error}")
            })
        };
        let table = read("table");
        let signature: [u8; SIGNATURE_BYTES] = read("signature")
            .try_into()
            .unwrap_or_else(|_| panic!("the signature of {folder:?} has not its length"));
        let package = device.verify_package(&table, &signature).ok()?;
        Some(Self {
            triangle: read("triangle.metallib"),
            depth_pair: read("depth_pair.metallib"),
            write_args: read("write_args.metallib"),
            sample_case: read("sample_case.metallib"),
            table,
            signature,
            package,
        })
    }

    /// The function `function` of the artifact of `bytes`, sealed by its package.
    pub(crate) fn entry<'a>(&'a self, bytes: &'a [u8], function: &'a str) -> ShaderEntry<'a> {
        ShaderEntry {
            artifact: SealedArtifact {
                bytes,
                package: &self.package,
                index: self.package.index_of(bytes).must(),
            },
            function,
        }
    }
}

/// A device of one path, with what a draw needs: the check of the declared accesses reserved, a
/// pool on its first queue, an upload ring whose buffer a shader reads, and the package.
pub(crate) struct DrawStage {
    /// The bench of the copies, which the drawing builds on: its device, its pool, its ring.
    pub(crate) stage: Stage,
    pub(crate) shaders: Shaders,
    pub(crate) api: ApiPath,
    pub(crate) adapter: u64,
}

impl core::ops::Deref for DrawStage {
    type Target = Stage;

    fn deref(&self) -> &Stage {
        &self.stage
    }
}

impl core::ops::DerefMut for DrawStage {
    fn deref_mut(&mut self) -> &mut Stage {
        &mut self.stage
    }
}

/// The bytes of the neutral buffer of these tests: fewer than the most bytes of a block of push
/// data, so that no block of push data rides on it.
const NEUTRAL_BYTES: u64 = 64;

/// What a device of these tests reserves, on the path `api`: that of the other tests of the crate,
/// with room for pipelines and a neutral buffer smaller than a block of push data may be.
pub(crate) fn drawing_options(api: ApiPath) -> OpenOptions {
    OpenOptions {
        max_pipelines: PIPELINES,
        neutral_buffer_bytes: NEUTRAL_BYTES,
        ..options(api)
    }
}

impl DrawStage {
    /// The stage of `adapter` on `api`; none, said, without the package.
    pub(crate) fn new(adapter: u64, api: ApiPath) -> Option<Self> {
        let opened = open(adapter, &drawing_options(api)).must();
        let device = &opened.device;
        device
            .reserve_access_check(AccessCheck::On {
                memory_permille: PERMILLE,
                queues: [device.queue(0).must(); QueueRole::COUNT],
            })
            .must();
        let shaders = Shaders::read(device)?;
        Some(Self {
            stage: Stage::over(
                opened,
                BufferUsage::COPY_SOURCE.with(BufferUsage::SHADER_READ),
            ),
            shaders,
            api,
            adapter,
        })
    }

    /// A target of color of [`SIDE`] × [`SIDE`], read back by a copy.
    pub(crate) fn target(&self) -> NativeSlot {
        self.texture(COLOR, TextureUsage::COPY_SOURCE)
    }

    /// A target of depth of [`SIDE`] × [`SIDE`].
    pub(crate) fn depth_target(&self) -> NativeSlot {
        self.texture(TextureFormat::Depth32Float, TextureUsage::default())
    }

    fn texture(&self, format: TextureFormat, usage: TextureUsage) -> NativeSlot {
        self.device()
            .create_texture(&TextureDesc {
                width: SIDE,
                height: SIDE,
                format,
                usage: TextureUsage::RENDER_TARGET.with(usage),
                kind: MemoryKind::Device,
            })
            .must()
    }

    /// A buffer of `bytes` bytes of memory of the GPU, with `usage`.
    pub(crate) fn buffer(&self, bytes: u64, usage: BufferUsage) -> NativeSlot {
        self.device()
            .create_buffer(&BufferDesc {
                bytes,
                kind: MemoryKind::Device,
                usage,
                upload_ring: false,
            })
            .must()
    }

    /// A view a shader writes through, of `buffer`, in the case `case`: once `buffer` is ready.
    pub(crate) fn view(&self, buffer: NativeSlot, case: u32) -> NativeSlot {
        self.device()
            .create_view(&ViewDesc {
                resource: buffer,
                case,
                writable: true,
            })
            .must()
    }

    /// `bytes` written in a slice of the ring, as a block of push data of `block` bytes.
    pub(crate) fn push(&self, bytes: &[u8], block: u32) -> PushData {
        let mut slice = self.ring.upload_slice(0, block as usize).must();
        for (to, from) in slice
            .bytes()
            .iter_mut()
            .zip(bytes.iter().copied().chain(core::iter::repeat(0)))
        {
            to.write(from);
        }
        PushData {
            ring: self.ring.slot(),
            offset: slice.offset(),
            bytes: block,
        }
    }

    /// The block of push data of the triangle: its color.
    pub(crate) fn color(&self, color: [f32; 4]) -> PushData {
        let bytes: Vec<u8> = color
            .iter()
            .flat_map(|channel| channel.to_le_bytes())
            .collect();
        self.push(&bytes, TRIANGLE_PUSH)
    }

    /// The block of push data of a kernel: four words, and the case of the buffer it writes.
    pub(crate) fn words(&self, words: [u32; 4], case: u32) -> PushData {
        let bytes: Vec<u8> = words
            .iter()
            .chain(core::iter::once(&case))
            .flat_map(|word| word.to_le_bytes())
            .collect();
        self.push(&bytes, KERNEL_PUSH)
    }

    /// The pipeline of the triangle, for a target of [`COLOR`] and the depth `depth`, its block of
    /// push data of `push_bytes`.
    pub(crate) fn triangle(&self, depth: Option<TextureFormat>, push_bytes: u32) -> NativeSlot {
        self.render_pipeline(&self.shaders.triangle, "triangle", depth, push_bytes)
    }

    /// The pipeline of the pair of triangles, for a target of [`COLOR`] and of depth.
    pub(crate) fn depth_pair(&self) -> NativeSlot {
        self.render_pipeline(
            &self.shaders.depth_pair,
            "depth_pair",
            Some(TextureFormat::Depth32Float),
            0,
        )
    }

    fn render_pipeline(
        &self,
        bytes: &[u8],
        name: &str,
        depth: Option<TextureFormat>,
        push_bytes: u32,
    ) -> NativeSlot {
        self.try_render_pipeline(bytes, name, depth, push_bytes)
            .must()
    }

    /// The render pipeline of the functions `<name>_vertex` and `<name>_fragment` of `bytes`, or
    /// its refusal.
    fn try_render_pipeline(
        &self,
        bytes: &[u8],
        name: &str,
        depth: Option<TextureFormat>,
        push_bytes: u32,
    ) -> Result<NativeSlot, BridgeError> {
        let (vertex, fragment) = (format!("{name}_vertex"), format!("{name}_fragment"));
        let colors = [ColorTargetState {
            format: COLOR,
            blend: None,
            write_mask: WRITE_ALL,
        }];
        self.device().create_render_pipeline(&RenderPipelineDesc {
            vertex: self.shaders.entry(bytes, &vertex),
            fragment: Some(self.shaders.entry(bytes, &fragment)),
            colors: &colors,
            depth,
            stencil: None,
            samples: 1,
            primitive: PrimitiveKind::Triangles,
            push_bytes,
            label: name,
        })
    }

    /// A render pipeline of the function of vertices `entry` alone, writing red to a target of
    /// [`COLOR`]: what the refusals of the seal are tried on.
    fn vertex_only(&self, entry: ShaderEntry<'_>, label: &str) -> Result<NativeSlot, BridgeError> {
        let colors = [ColorTargetState {
            format: COLOR,
            blend: None,
            write_mask: WRITE_RED,
        }];
        self.device().create_render_pipeline(&RenderPipelineDesc {
            vertex: entry,
            fragment: None,
            colors: &colors,
            depth: None,
            stencil: None,
            samples: 1,
            primitive: PrimitiveKind::Triangles,
            push_bytes: TRIANGLE_PUSH,
            label,
        })
    }

    /// The compute pipeline of the kernel `function` of `write_args.slang`, one thread a group.
    pub(crate) fn kernel(&self, function: &str) -> NativeSlot {
        self.device()
            .create_compute_pipeline(&ComputePipelineDesc {
                kernel: self.shaders.entry(&self.shaders.write_args, function),
                group_size: [1, 1, 1],
                push_bytes: KERNEL_PUSH,
                label: function,
            })
            .must()
    }

    /// The state of depth "nearer passes, and is written".
    pub(crate) fn nearer(&self) -> NativeSlot {
        self.device()
            .create_depth_stencil(&DepthStencilDesc {
                compare: CompareOp::Less,
                write: true,
                stencil: None,
            })
            .must()
    }

    /// Opens a pass of drawing on `target`, cleared to black, and `depth`, cleared to the farthest.
    pub(crate) fn begin(
        &self,
        batch: &mut NativeBatch,
        target: NativeSlot,
        depth: Option<NativeSlot>,
    ) {
        let colors = [ColorAttachmentDesc {
            texture: target,
            load: LoadOp::Clear,
            store: StoreOp::Store,
            clear: [0.0, 0.0, 0.0, 1.0],
        }];
        let depth = depth.map(|texture| DepthAttachmentDesc {
            texture,
            load: LoadOp::Clear,
            store: StoreOp::DontCare,
            clear_depth: 1.0,
            clear_stencil: 0,
        });
        batch
            .begin_render(
                self.device(),
                &RenderTargets {
                    colors: &colors,
                    depth,
                    resumes: false,
                    suspends: false,
                },
            )
            .must();
    }

    /// The texels of `target`, rows packed.
    pub(crate) fn texels(&mut self, target: NativeSlot) -> Vec<[u8; 4]> {
        let slot = self.device().readback_slot(0).must();
        let bytes = self.stage.read_texture(target, [SIDE, SIDE], slot);
        bytes.as_chunks::<4>().0.to_vec()
    }

    /// The first `words` words of `buffer`.
    pub(crate) fn buffer_words(&mut self, buffer: NativeSlot, words: u64) -> Vec<u32> {
        let slot = self.device().readback_slot(0).must();
        let bytes = self.stage.read_buffer(buffer, words * 4, slot);
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|word| u32::from_le_bytes(*word))
            .collect()
    }
}

/// The stages of every path of the machine; none, said, without the package.
fn stages() -> Vec<DrawStage> {
    paths()
        .into_iter()
        .filter_map(|(adapter, api)| DrawStage::new(adapter, api))
        .collect()
}

/// `unreadable_package_fails_its_test` (M6 of the conformity): a folder of the package named but
/// unreadable fails the test that reads it, never skips it, so that the test of allocation of the
/// drawing, which no step of guard counts, cannot pass without running. Fault seen failing: the
/// files read as absent, the test said skipped and passed. On the first path.
#[test]
#[should_panic(expected = "is unreadable")]
fn unreadable_package_fails_its_test() {
    let Some((adapter, api)) = paths().into_iter().next() else {
        panic!("no adapter: the package is unreadable all the same");
    };
    let opened = open(adapter, &drawing_options(api)).must();
    let nowhere = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("no-sealed-package-here");
    let _ = Shaders::read_in(&opened.device, &nowhere);
}

/// Whether every texel is `expected`, within one step of rounding.
fn all_texels(texels: &[[u8; 4]], expected: [u8; 4]) -> bool {
    texels.len() == (SIDE * SIDE) as usize
        && texels.iter().all(|texel| {
            texel
                .iter()
                .zip(expected)
                .all(|(got, want)| got.abs_diff(want) <= 1)
        })
}

/// Draws the triangle of `color` in a new target, with the pipeline `pipeline`, and gives the
/// texels.
fn draw_triangle(stage: &mut DrawStage, pipeline: NativeSlot, color: [f32; 4]) -> Vec<[u8; 4]> {
    let target = stage.target();
    stage.ready();
    let mut batch = stage.batch();
    stage.begin(&mut batch, target, None);
    batch
        .set_render_pipeline(stage.device(), pipeline, None)
        .must();
    let push = stage.color(color);
    bind_push(&mut batch, stage.device(), push).must();
    batch.draw(&ONE_TRIANGLE).must();
    batch.end_render();
    stage.run(batch);
    stage.texels(target)
}

/// Binds `push` as the block of push data of the open pass of `batch`.
fn bind_push(
    batch: &mut NativeBatch,
    device: &BridgeDevice,
    push: PushData,
) -> Result<(), BridgeError> {
    batch.bind(device, &BindAddresses { push: Some(push) })
}

/// Writes in `batch` the cut that orders the passes of `before` before those of `after`.
fn cut_between(
    batch: &mut NativeBatch,
    device: &BridgeDevice,
    before: PassKinds,
    after: PassKinds,
) -> Result<(), BridgeError> {
    batch.cut(device, &Cut { before, after })
}

/// One triangle, one instance.
pub(crate) const ONE_TRIANGLE: DrawCall = DrawCall {
    vertex_count: 3,
    instance_count: 1,
    first_vertex: 0,
    first_instance: 0,
};

/// The two triangles of the pair, one instance.
const TWO_TRIANGLES: DrawCall = DrawCall {
    vertex_count: 6,
    ..ONE_TRIANGLE
};

/// `sealed_metallib_draws_the_triangle_it_describes`
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
/// §14, lot `metal-pont-dessin`; F8, F16a to F16d): a pipeline made from the sealed
/// `triangle.metallib`, verified for real, draws its triangle in the color its push data gives,
/// over the whole target, read back by a copy into a readback slot. On each path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn sealed_metallib_draws_the_triangle_it_describes() {
    for mut stage in stages() {
        let pipeline = stage.triangle(None, TRIANGLE_PUSH);
        let texels = draw_triangle(&mut stage, pipeline, TRIANGLE_COLOR);
        assert!(
            all_texels(&texels, TRIANGLE_TEXEL),
            "{:?}: {texels:?}",
            stage.api
        );
    }
}

/// `bytes_outside_their_seal_are_refused` (P18): the bytes of the triangle with one byte changed
/// are refused by `gpu.artifact_unsealed`, before Metal makes a library of them; an index past the
/// package too. On each path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn bytes_outside_their_seal_are_refused() {
    for stage in stages() {
        let shaders = &stage.shaders;
        let mut changed = shaders.triangle.clone();
        let middle = changed.len() / 2;
        changed[middle] ^= 1;
        let index = shaders.package.index_of(&shaders.triangle).must();
        let with = |bytes: &[u8], index: u32| {
            let entry = ShaderEntry {
                artifact: SealedArtifact {
                    bytes,
                    package: &shaders.package,
                    index,
                },
                function: "triangle_vertex",
            };
            stage.vertex_only(entry, "changed")
        };
        assert_eq!(
            with(&changed, index).err(),
            Some(BridgeError::ArtifactUnsealed),
            "{:?}: a byte changed",
            stage.api
        );
        let past = u32::try_from(shaders.package.artifacts()).must();
        assert_eq!(
            with(&shaders.triangle, past).err(),
            Some(BridgeError::ArtifactUnsealed),
            "{:?}: an index past the package",
            stage.api
        );
        assert!(with(&shaders.triangle, index).is_ok(), "{:?}", stage.api);
    }
}

/// `forged_table_is_refused` (P18, P94): the table of the package signed by another key, then the
/// table changed under its own signature, are both refused by `gpu.artifact_unsealed`; the real one
/// passes. On each path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn forged_table_is_refused() {
    /// The seed of a key that is not the key of the build.
    const OTHER_SEED: [u8; 32] = [7; 32];
    for stage in stages() {
        let shaders = &stage.shaders;
        let device = stage.device();
        let other = ed25519_compact::KeyPair::from_seed(ed25519_compact::Seed::new(OTHER_SEED));
        let forged: [u8; SIGNATURE_BYTES] = *other.sk.sign(&shaders.table, None);
        assert_eq!(
            device.verify_package(&shaders.table, &forged).err(),
            Some(BridgeError::ArtifactUnsealed),
            "{:?}: another key",
            stage.api
        );
        let mut changed = shaders.table.clone();
        let last = changed.len() - 1;
        changed[last] ^= 1;
        assert_eq!(
            device.verify_package(&changed, &shaders.signature).err(),
            Some(BridgeError::ArtifactUnsealed),
            "{:?}: a table changed",
            stage.api
        );
        let verified = device
            .verify_package(&shaders.table, &shaders.signature)
            .must();
        assert_eq!(verified, shaders.package, "{:?}", stage.api);
    }
}

/// `artifact_needing_what_the_device_lacks_is_refused` (P119): the bytes of the triangle, in a
/// package that says they need a path no device of Metal carries (`dxr`), are refused by
/// `gpu.artifact_needs_unsupported`, which names it, before their hash is even compared. The
/// package is made by the test: a table signed by the tooling cannot name such a need without
/// breaking the other artifacts of the one package of the tests; what is tested is the comparison
/// that follows the verification. On each path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn artifact_needing_what_the_device_lacks_is_refused() {
    for stage in stages() {
        let bytes = &stage.shaders.triangle;
        let needs = t3dd_gpu_words::PathSet::EMPTY.with(t3dd_gpu_words::PathId::DXR);
        let hash = *blake3::hash(bytes).as_bytes();
        let package = VerifiedPackage::for_tests(&[(hash, needs)]);
        let entry = ShaderEntry {
            artifact: SealedArtifact {
                bytes,
                package: &package,
                index: 0,
            },
            function: "triangle_vertex",
        };
        let made = stage.vertex_only(entry, "needs");
        let Err(BridgeError::ArtifactNeedsUnsupported { artifact, missing }) = made else {
            panic!("{:?}: {made:?}", stage.api);
        };
        assert_eq!(artifact, 0);
        assert_eq!(
            missing.paths().collect::<Vec<_>>(),
            [t3dd_gpu_words::PathId::DXR],
            "{:?}",
            stage.api
        );
        assert_eq!(
            BridgeError::ArtifactNeedsUnsupported { artifact, missing }.code(),
            t3dd_gpu_words::codes::ARTIFACT_NEEDS_UNSUPPORTED.as_str()
        );
    }
}

/// `depth_test_keeps_the_nearest_surface`
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
/// §14, lot `metal-pont-dessin`; F16b, P44): the pair of triangles, the near red one drawn first,
/// the far green one after: with the state "nearer passes" every texel is red; without a state,
/// green. On each path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn depth_test_keeps_the_nearest_surface() {
    for mut stage in stages() {
        let pipeline = stage.depth_pair();
        let nearer = stage.nearer();
        for (state, expected) in [(Some(nearer), NEAR_TEXEL), (None, FAR_TEXEL)] {
            let (target, depth) = (stage.target(), stage.depth_target());
            stage.ready();
            let mut batch = stage.batch();
            stage.begin(&mut batch, target, Some(depth));
            batch
                .set_render_pipeline(stage.device(), pipeline, state)
                .must();
            batch.draw(&TWO_TRIANGLES).must();
            batch.end_render();
            stage.run(batch);
            let texels = stage.texels(target);
            assert!(
                all_texels(&texels, expected),
                "{:?}, state {}: {texels:?}",
                stage.api,
                state.is_some()
            );
        }
    }
}

/// `a_draw_without_a_state_of_depth_follows_one_that_had_one` (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 5; F16b, P44): in one pass, the near red
/// triangle drawn with the state "nearer passes", then the far green one without a state: every
/// texel is green, the state before gone. Run too under the validation of Metal
/// (`MTL_DEBUG_LAYER=1`, posed by the command), which stops the process at an empty state under
/// Metal 3. Faults seen failing: an empty state posed; none posed, the state before kept. On each
/// path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_draw_without_a_state_of_depth_follows_one_that_had_one() {
    for mut stage in stages() {
        let (pipeline, nearer) = (stage.depth_pair(), stage.nearer());
        let (target, depth) = (stage.target(), stage.depth_target());
        stage.ready();
        let mut batch = stage.batch();
        stage.begin(&mut batch, target, Some(depth));
        for (state, first_vertex) in [(Some(nearer), 0), (None, ONE_TRIANGLE.vertex_count)] {
            batch
                .set_render_pipeline(stage.device(), pipeline, state)
                .must();
            batch
                .draw(&DrawCall {
                    first_vertex,
                    ..ONE_TRIANGLE
                })
                .must();
        }
        batch.end_render();
        stage.run(batch);
        let texels = stage.texels(target);
        assert!(
            all_texels(&texels, FAR_TEXEL),
            "{:?}: {texels:?}",
            stage.api
        );
    }
}

/// The two passes of a batch where a kernel writes the arguments a draw reads: the write in the
/// pass of compute, the read in the pass of drawing, with or without the cut between them.
fn write_then_read<'a>(args: &'a [AccessEntry; 2], cuts: &'a [CutEntry]) -> [Nested<'a>; 2] {
    [
        Nested {
            queue: MAIN,
            accesses: &args[..1],
            cuts: &[],
        },
        Nested {
            queue: MAIN,
            accesses: &args[1..],
            cuts,
        },
    ]
}

/// The cut from what a kernel writes to what a draw reads indirectly.
const WRITE_TO_INDIRECT: CutEntry = CutEntry {
    before: STAGE_COMPUTE,
    after: STAGE_INDIRECT,
    before_access: ACCESS_WRITE,
    after_access: ACCESS_INDIRECT,
};

/// `indirect_draw_reads_what_the_gpu_wrote`
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
/// §14, lot `metal-pont-dessin`; F16v, P214, P215): a kernel of `write_args.slang` writes the four
/// words of one draw of the triangle (three vertices, one instance) into a buffer it names by its
/// case; a cut from the dispatches to the render passes; then `draw_indirect_one` reads them: every
/// texel takes the color of the triangle. Declared without the cut at the border of the pass of
/// drawing, the submission is refused by the check (`gpu.cut_missing`, the pass and the buffer),
/// nothing submitted; declared with it, it passes. With the check turned off and the cut left out,
/// the image is right or wrong by the race, which the test does not read. On each path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn indirect_draw_reads_what_the_gpu_wrote() {
    for mut stage in stages() {
        let usage = BufferUsage::INDIRECT
            .with(BufferUsage::SHADER_WRITE)
            .with(BufferUsage::SHADER_READ);
        let args = stage.buffer(DRAW_ARGUMENTS_BYTES, usage);
        let target = stage.target();
        let (kernel, triangle) = (
            stage.kernel("write_args"),
            stage.triangle(None, TRIANGLE_PUSH),
        );
        stage.ready();
        stage.view(args, 0);
        let device = stage.opened.device.id();
        let mut batch = stage.batch();
        assert_eq!(batch.device(), device);
        batch.begin_compute(stage.device()).must();
        batch.set_compute_pipeline(stage.device(), kernel).must();
        let words = stage.words([3, 1, 0, 0], 0);
        bind_push(&mut batch, stage.device(), words).must();
        batch.dispatch([1, 1, 1]).must();
        cut_between(
            &mut batch,
            stage.device(),
            PassKinds::COMPUTE,
            PassKinds::RENDER,
        )
        .must();
        stage.begin(&mut batch, target, None);
        batch
            .set_render_pipeline(stage.device(), triangle, None)
            .must();
        let color = stage.color(TRIANGLE_COLOR);
        bind_push(&mut batch, stage.device(), color).must();
        batch.draw_indirect_one(stage.device(), args, 0).must();
        batch.end_render();
        let accesses = [
            AccessEntry {
                resource: args,
                stages: STAGE_COMPUTE,
                access: ACCESS_WRITE,
                write: true,
            },
            AccessEntry {
                resource: args,
                stages: STAGE_INDIRECT,
                access: ACCESS_INDIRECT,
                write: false,
            },
        ];
        let without = write_then_read(&accesses, &[]);
        let mut batches = vec![batch];
        let mut spent = Vec::with_capacity(1);
        let refused = stage.device().submit_declared(
            &mut batches,
            &[],
            &Flat::of(&without, &[]).entry(),
            &mut spent,
        );
        assert_eq!(
            refused,
            Err(BridgeError::CutMissing {
                pass: 1,
                access: 0,
                last: LastAccess {
                    queue: MAIN,
                    value: crate::access::PENDING,
                    stages: STAGE_COMPUTE,
                    access: ACCESS_WRITE,
                    write: true,
                },
            }),
            "{:?}",
            stage.api
        );
        assert_eq!(batches.len(), 1, "{:?}: nothing submitted", stage.api);
        let with = write_then_read(&accesses, &[WRITE_TO_INDIRECT]);
        stage.run_declared(batches.pop().must(), &Flat::of(&with, &[]).entry());
        let texels = stage.texels(target);
        assert!(
            all_texels(&texels, TRIANGLE_TEXEL),
            "{:?}: {texels:?}",
            stage.api
        );
    }
}

/// `indirect_arguments_outside_their_buffer_are_refused` (P214): an offset not a multiple of four,
/// sixteen bytes past the end of the buffer, and a buffer without the use `INDIRECT`, are refused
/// by their names before any native call, for a draw and for a dispatch. On each path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn indirect_arguments_outside_their_buffer_are_refused() {
    for mut stage in stages() {
        let bytes = DRAW_ARGUMENTS_BYTES * 2;
        let args = stage.buffer(bytes, BufferUsage::INDIRECT);
        let plain = stage.buffer(bytes, BufferUsage::SHADER_READ);
        let target = stage.target();
        let (kernel, triangle) = (
            stage.kernel("write_args"),
            stage.triangle(None, TRIANGLE_PUSH),
        );
        stage.ready();
        let mut batch = stage.batch();
        stage.begin(&mut batch, target, None);
        batch
            .set_render_pipeline(stage.device(), triangle, None)
            .must();
        let device = stage.device();
        for (buffer, offset, refusal) in [
            (args, 2, BridgeError::OutOfBounds),
            (
                args,
                bytes - DRAW_ARGUMENTS_BYTES + 4,
                BridgeError::OutOfBounds,
            ),
            (args, bytes, BridgeError::OutOfBounds),
            (plain, 0, BridgeError::UsageMismatch),
        ] {
            assert_eq!(
                batch.draw_indirect_one(device, buffer, offset),
                Err(refusal),
                "{:?}: a draw at {offset}",
                stage.api
            );
        }
        batch
            .draw_indirect_one(device, args, bytes - DRAW_ARGUMENTS_BYTES)
            .must();
        batch.end_render();
        batch.begin_compute(device).must();
        batch.set_compute_pipeline(device, kernel).must();
        for (buffer, offset, refusal) in [
            (args, 6, BridgeError::OutOfBounds),
            (
                args,
                bytes - DISPATCH_ARGUMENTS_BYTES + 4,
                BridgeError::OutOfBounds,
            ),
            (plain, 0, BridgeError::UsageMismatch),
        ] {
            assert_eq!(
                batch.dispatch_indirect(device, buffer, offset),
                Err(refusal),
                "{:?}: a dispatch at {offset}",
                stage.api
            );
        }
        batch.end_compute();
        // Nothing of the arguments was written: the batch is thrown away, never submitted.
        stage.pool.discard(batch).must();
    }
}

/// `indirect_dispatch_runs_the_groups_it_reads` (F16g, P52, P214): a kernel writes three counts of
/// groups (3, 2, 1) into a buffer; after a cut inside the pass of compute, `dispatch_indirect` runs
/// `mark_groups` over them: each of the six groups writes its word, and the words past them are
/// left as they were. On each path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn indirect_dispatch_runs_the_groups_it_reads() {
    /// The words of the buffer the groups mark: six marked, two left.
    const MARKS: u64 = 8;
    for mut stage in stages() {
        let usage = BufferUsage::INDIRECT
            .with(BufferUsage::SHADER_WRITE)
            .with(BufferUsage::SHADER_READ);
        let args = stage.buffer(DRAW_ARGUMENTS_BYTES, usage);
        let marks = stage.buffer(
            MARKS * 4,
            BufferUsage::SHADER_WRITE
                .with(BufferUsage::SHADER_READ)
                .with(BufferUsage::COPY_SOURCE)
                .with(BufferUsage::COPY_DESTINATION),
        );
        let (writer, marker) = (stage.kernel("write_args"), stage.kernel("mark_groups"));
        stage.ready();
        stage.view(args, 0);
        stage.view(marks, 1);
        let mut batch = stage.batch();
        let device = stage.device();
        batch
            .fill_buffer(
                device,
                &BufferFill {
                    buffer: marks,
                    offset: 0,
                    bytes: MARKS * 4,
                    byte: 0,
                },
            )
            .must();
        cut_between(&mut batch, device, PassKinds::COPY, PassKinds::COMPUTE).must();
        batch.begin_compute(device).must();
        batch.set_compute_pipeline(device, writer).must();
        let counts = stage.words([3, 2, 1, 0], 0);
        bind_push(&mut batch, device, counts).must();
        batch.dispatch([1, 1, 1]).must();
        cut_between(&mut batch, device, PassKinds::COMPUTE, PassKinds::COMPUTE).must();
        batch.set_compute_pipeline(device, marker).must();
        let rows = stage.words([3, 0, 0, 0], 1);
        bind_push(&mut batch, device, rows).must();
        batch.dispatch_indirect(device, args, 0).must();
        batch.end_compute();
        stage.run(batch);
        let words = stage.buffer_words(marks, MARKS);
        assert_eq!(words, [1, 1, 1, 1, 1, 1, 0, 0], "{:?}", stage.api);
    }
}

/// `compute_cut_orders_every_pass_before_it`
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`
/// §3.9; F16g, F16j, P139): a buffer filled by a pass of copy, then, after a cut, written by a
/// first dispatch, then, after a cut given inside the open pass of compute, by a second: the
/// second's words stay, the bytes past them keep the fill. The cut inside the pass is written in
/// it, the pass kept open: two messages (Metal 4: the barrier of the queue then that of the
/// encoder; Metal 3: the wait for the fence of the queue then a barrier of memory). On each path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn compute_cut_orders_every_pass_before_it() {
    /// The words of the buffer: four written, four filled.
    const WORDS: u64 = 8;
    for mut stage in stages() {
        let buffer = stage.buffer(
            WORDS * 4,
            BufferUsage::SHADER_WRITE
                .with(BufferUsage::SHADER_READ)
                .with(BufferUsage::COPY_SOURCE)
                .with(BufferUsage::COPY_DESTINATION),
        );
        let writer = stage.kernel("write_args");
        stage.ready();
        stage.view(buffer, 0);
        let mut batch = stage.batch();
        let device = stage.device();
        batch
            .fill_buffer(
                device,
                &BufferFill {
                    buffer,
                    offset: 0,
                    bytes: WORDS * 4,
                    byte: 0xFF,
                },
            )
            .must();
        cut_between(&mut batch, device, PassKinds::COPY, PassKinds::COMPUTE).must();
        batch.begin_compute(device).must();
        batch.set_compute_pipeline(device, writer).must();
        let first = stage.words([1, 2, 3, 4], 0);
        bind_push(&mut batch, device, first).must();
        batch.dispatch([1, 1, 1]).must();
        cut_between(&mut batch, device, PassKinds::COMPUTE, PassKinds::COMPUTE).must();
        let second = stage.words([5, 6, 7, 8], 0);
        bind_push(&mut batch, device, second).must();
        let before = batch.cut_messages();
        batch.dispatch([1, 1, 1]).must();
        assert_eq!(
            batch.cut_messages() - before,
            2,
            "{:?}: the cut is written inside the pass",
            stage.api
        );
        batch.end_compute();
        // Metal 4: the barrier of the pass towards the passes after it; Metal 3: the update of the
        // fence.
        assert_eq!(
            batch.cut_messages() - before,
            3,
            "{:?}: the pass ended holds back the passes after it",
            stage.api
        );
        stage.run(batch);
        let words = stage.buffer_words(buffer, WORDS);
        let filled = u32::MAX;
        assert_eq!(
            words,
            [5, 6, 7, 8, filled, filled, filled, filled],
            "{:?}",
            stage.api
        );
    }
}

/// `push_data_past_its_block_is_refused` (P19, P45; A1 and B2 of the review, 4 and 17 of the second
/// round): a pipeline whose block of push data passes `PUSH_DATA_HIGHEST` is refused at its
/// making (`gpu.invalid_description`); one whose block passes the neutral buffer of the device, of
/// 64 bytes here, is made, and drawn without a block bound, the pass binding its own block of zeros
/// (fault seen failing: the neutral buffer bound in its place, the pipeline refused); a block bound
/// shorter than the
/// block of the pipeline is refused at the draw (`gpu.out_of_bounds`), the shader reading its whole
/// block from the binding; a longer one is drawn with. A block past the end of its buffer, at an
/// offset not aligned, of no byte, or in a buffer no shader reads, is refused at its binding.
/// Fault seen failing: the comparison of the draw turned the other way (the block bound at most
/// the pipeline's), the short block is drawn with and the long one refused. On each path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn push_data_past_its_block_is_refused() {
    for mut stage in stages() {
        let past = t3dd_gpu_words::PUSH_DATA_HIGHEST_U32 + 4;
        let made = stage.try_render_pipeline(&stage.shaders.triangle, "triangle", None, past);
        assert_eq!(
            made.err(),
            Some(BridgeError::InvalidDescription),
            "{:?}: a block of {past} bytes",
            stage.api
        );
        // A block longer than the neutral buffer of the device (`NEUTRAL_BYTES`) is made: the pass
        // binds its own block of zeros until a block is bound, never the neutral buffer.
        let long_block = u32::try_from(NEUTRAL_BYTES * 2).must();
        let long_pipeline = stage
            .try_render_pipeline(&stage.shaders.triangle, "triangle", None, long_block)
            .must();
        let target = stage.target();
        let pipeline = stage.triangle(None, TRIANGLE_PUSH);
        let plain = stage.buffer(RING_BYTES, BufferUsage::COPY_SOURCE);
        stage.ready();
        let mut batch = stage.batch();
        stage.begin(&mut batch, target, None);
        let device = stage.device();
        batch.set_render_pipeline(device, pipeline, None).must();
        let short = stage.push(&[0; 8], TRIANGLE_PUSH / 2);
        bind_push(&mut batch, device, short).must();
        assert_eq!(
            batch.draw(&ONE_TRIANGLE),
            Err(BridgeError::OutOfBounds),
            "{:?}: a block shorter than the pipeline's",
            stage.api
        );
        let long = stage.push(&[0; 32], 2 * TRIANGLE_PUSH);
        bind_push(&mut batch, device, long).must();
        batch.draw(&ONE_TRIANGLE).must();
        // No block bound in a new pass: the block of zeros holds the long block.
        batch.end_render();
        stage.begin(&mut batch, target, None);
        batch
            .set_render_pipeline(device, long_pipeline, None)
            .must();
        batch.draw(&ONE_TRIANGLE).must();
        batch.set_render_pipeline(device, pipeline, None).must();
        let fits = stage.color(TRIANGLE_COLOR);
        for (push, refusal) in [
            (
                PushData {
                    offset: RING_BYTES - 8,
                    ..fits
                },
                BridgeError::OutOfBounds,
            ),
            (
                PushData {
                    offset: fits.offset + 4,
                    ..fits
                },
                BridgeError::OutOfBounds,
            ),
            (PushData { bytes: 0, ..fits }, BridgeError::OutOfBounds),
            (
                PushData {
                    ring: plain,
                    ..fits
                },
                BridgeError::UsageMismatch,
            ),
        ] {
            assert_eq!(
                bind_push(&mut batch, device, push),
                Err(refusal),
                "{:?}: {push:?}",
                stage.api
            );
        }
        bind_push(&mut batch, device, fits).must();
        batch.draw(&ONE_TRIANGLE).must();
        batch.end_render();
        stage.run(batch);
    }
}

/// `undeclared_target_or_arguments_are_refused` (§3.9, "Ce que l'encodage vérifie en plus"; B7 of
/// the review): once a pass is declared, a target its declaration does not hold written, and a
/// buffer of indirect arguments it does not hold read, are refused by `gpu.access_undeclared`
/// before any native call; held, they pass; a pass opened without a declaration is not tested.
/// Fault seen failing: the test of the bits removed, the undeclared target opens its pass. On each
/// path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn undeclared_target_or_arguments_are_refused() {
    for mut stage in stages() {
        let target = stage.target();
        let args = stage.buffer(DRAW_ARGUMENTS_BYTES, BufferUsage::INDIRECT);
        let triangle = stage.triangle(None, TRIANGLE_PUSH);
        stage.ready();
        let mut batch = stage.batch();
        let device = stage.device();
        let undeclared = Err(BridgeError::AccessUndeclared { resource: target });
        for declared in [&[][..], &[declared(target, false)]] {
            batch.declare_pass(device, declared).must();
            assert_eq!(
                batch.begin_render(
                    device,
                    &RenderTargets {
                        colors: &[ColorAttachmentDesc {
                            texture: target,
                            load: LoadOp::Clear,
                            store: StoreOp::Store,
                            clear: [0.0; 4],
                        }],
                        depth: None,
                        resumes: false,
                        suspends: false,
                    },
                ),
                undeclared,
                "{:?}: {declared:?}",
                stage.api
            );
        }
        batch.declare_pass(device, &[declared(target, true)]).must();
        stage.begin(&mut batch, target, None);
        batch.set_render_pipeline(device, triangle, None).must();
        assert_eq!(
            batch.draw_indirect_one(device, args, 0),
            Err(BridgeError::AccessUndeclared { resource: args }),
            "{:?}: the arguments",
            stage.api
        );
        batch.end_render();
        batch
            .declare_pass(device, &[declared(target, true), declared(args, false)])
            .must();
        stage.begin(&mut batch, target, None);
        batch.set_render_pipeline(device, triangle, None).must();
        batch.draw_indirect_one(device, args, 0).must();
        batch.end_render();
        // A declaration replaces the one before it, whatever their sizes: the arguments are no
        // longer held read.
        let many = [declared(target, true); 40];
        for before in [&[declared(target, true), declared(args, false)][..], &many] {
            batch.declare_pass(device, before).must();
            batch.declare_pass(device, &many).must();
            batch.declare_pass(device, &[declared(target, true)]).must();
            stage.begin(&mut batch, target, None);
            batch.set_render_pipeline(device, triangle, None).must();
            assert_eq!(
                batch.draw_indirect_one(device, args, 0),
                Err(BridgeError::AccessUndeclared { resource: args }),
                "{:?}: cleared",
                stage.api
            );
            batch.end_render();
        }
        // Without a declaration, nothing is tested.
        stage.begin(&mut batch, target, None);
        batch.set_render_pipeline(device, triangle, None).must();
        batch.draw_indirect_one(device, args, 0).must();
        batch.end_render();
        stage.pool.discard(batch).must();
    }
}

/// `a_pass_goes_on_under_the_next_declaration` (request 106): a pass of drawing goes on in the open
/// one under the declaration armed: a target it does not hold written is refused and the pass stays
/// open under its own; held, no pipeline is posed any more, and the arguments of the declaration
/// before are no longer read. Without an open pass, or behind a cut that holds back the drawing,
/// refused. On each path. Fault seen failing: the targets not tested again, the pass goes on.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_pass_goes_on_under_the_next_declaration() {
    for mut stage in stages() {
        let target = stage.target();
        let args = stage.buffer(DRAW_ARGUMENTS_BYTES, BufferUsage::INDIRECT);
        let triangle = stage.triangle(None, TRIANGLE_PUSH);
        stage.ready();
        let mut batch = stage.batch();
        let device = stage.device();
        let api = stage.api;
        let refused = Err(BridgeError::InvalidDescription);
        assert_eq!(batch.continue_render(device), refused, "{api:?}: no pass");
        batch
            .declare_pass(device, &[declared(target, true), declared(args, false)])
            .must();
        stage.begin(&mut batch, target, None);
        batch.set_render_pipeline(device, triangle, None).must();
        batch
            .declare_pass(device, &[declared(target, false)])
            .must();
        assert_eq!(
            batch.continue_render(device),
            Err(BridgeError::AccessUndeclared { resource: target }),
            "{api:?}: a target read alone"
        );
        batch.draw_indirect_one(device, args, 0).must();
        batch.declare_pass(device, &[declared(target, true)]).must();
        batch.continue_render(device).must();
        assert_eq!(batch.draw(&ONE_TRIANGLE), refused, "{api:?}: no pipeline");
        batch.set_render_pipeline(device, triangle, None).must();
        batch.draw(&ONE_TRIANGLE).must();
        assert_eq!(
            batch.draw_indirect_one(device, args, 0),
            Err(BridgeError::AccessUndeclared { resource: args }),
            "{api:?}: the arguments of the declaration before"
        );
        batch.end_render();
        stage.pool.discard(batch).must();
    }
}

/// The declaration of the tests of the declared resources: `resource`, written or read.
fn declared(resource: NativeSlot, write: bool) -> AccessEntry {
    AccessEntry {
        resource,
        stages: STAGE_INDIRECT,
        access: ACCESS_INDIRECT,
        write,
    }
}

/// `declaration_is_armed_for_the_next_pass_alone` (§3.9; 2 and 3 of the second round): a
/// declaration made during a pass arms the next one and leaves the open pass to its own; a pass of
/// compute that goes on as a new one takes the declaration armed for it, and without one is not
/// tested (4 of the third round); a pass of drawing refused for its declaration leaves nothing
/// armed. Only the targets and the buffers of indirect arguments are kept of a declaration (8 of
/// the second round), as two bits of their ranks, in two sets made with the parts of the batch at
/// the size of the table, never grown, each cleared by the words it set (M7 of the conformity).
/// Faults seen failing: the pass of compute that goes on keeping the declaration before it; the
/// declaration left armed after a refused pass; the pass that goes on without a declaration held to
/// the one before it; the sets without their words until a declaration; a declaration not cleared,
/// its bits added to the next.
/// The first round's one set of bits for the armed and the open pass cleared the open pass's
/// arguments at the declaration made during it, which the first step reads. On each path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn declaration_is_armed_for_the_next_pass_alone() {
    for mut stage in stages() {
        let target = stage.target();
        let args = stage.buffer(DRAW_ARGUMENTS_BYTES, BufferUsage::INDIRECT);
        let plain = stage.buffer(DRAW_ARGUMENTS_BYTES, BufferUsage::SHADER_READ);
        let (triangle, kernel) = (
            stage.triangle(None, TRIANGLE_PUSH),
            stage.kernel("write_args"),
        );
        stage.ready();
        let mut batch = stage.batch();
        let device = stage.device();
        // Both sets of bits have their words from the making of the parts, two bits per rank of
        // the table: no declaration grows them.
        let words = device
            .table()
            .capacity()
            .div_ceil(crate::draw::RANKS_PER_WORD);
        let room = [words; 2];
        assert_eq!(batch.declared_kept(), (0, room), "{:?}", stage.api);
        // The open pass keeps its own declaration while the next one is armed.
        batch
            .declare_pass(device, &[declared(target, true), declared(args, false)])
            .must();
        stage.begin(&mut batch, target, None);
        batch.set_render_pipeline(device, triangle, None).must();
        batch.declare_pass(device, &[declared(target, true)]).must();
        batch.draw_indirect_one(device, args, 0).must();
        batch.end_render();
        // Only what is tested is kept: a buffer no indirect command reads is left out.
        let many = [declared(plain, false); 40];
        batch.declare_pass(device, &many).must();
        assert_eq!(batch.declared_kept(), (0, room), "{:?}", stage.api);
        // A declaration is cleared by the bits it set: two kept, then the next one alone.
        batch
            .declare_pass(device, &[declared(target, true), declared(args, false)])
            .must();
        assert_eq!(batch.declared_kept(), (2, room), "{:?}", stage.api);
        // A pass of compute that goes on takes the declaration armed for it.
        batch.declare_pass(device, &[declared(args, false)]).must();
        batch.begin_compute(device).must();
        batch.set_compute_pipeline(device, kernel).must();
        batch.dispatch_indirect(device, args, 0).must();
        batch.declare_pass(device, &[]).must();
        batch.begin_compute(device).must();
        assert_eq!(
            batch.dispatch_indirect(device, args, 0),
            Err(BridgeError::AccessUndeclared { resource: args }),
            "{:?}: the pass that goes on",
            stage.api
        );
        // A pass of compute that goes on without a declaration armed is not tested.
        batch.begin_compute(device).must();
        batch.dispatch_indirect(device, args, 0).must();
        batch.end_compute();
        // A pass refused for its declaration leaves nothing armed: the next one is not tested.
        batch.declare_pass(device, &[]).must();
        let colors = [ColorAttachmentDesc {
            texture: target,
            load: LoadOp::Clear,
            store: StoreOp::Store,
            clear: [0.0; 4],
        }];
        let targets = RenderTargets {
            colors: &colors,
            depth: None,
            resumes: false,
            suspends: false,
        };
        assert_eq!(
            batch.begin_render(device, &targets),
            Err(BridgeError::AccessUndeclared { resource: target }),
            "{:?}",
            stage.api
        );
        batch.begin_render(device, &targets).must();
        batch.end_render();
        stage.pool.discard(batch).must();
    }
}

/// `refused_declarations_and_passes_leave_nothing_armed` (§3.9; 5, 6, 8 and 9 of the third round):
/// a declaration refused (a resource not resident yet, read in the guard of the batch, after a
/// target it set already), a pass of drawing refused for the use of a target, a pass of compute
/// whose encoder is refused, each leaves nothing armed, so that the next pass is not tested; the use of
/// what a command names is checked before its declaration, a target without the use of a render
/// target and arguments without the use `INDIRECT` refused by `gpu.usage_mismatch` though
/// undeclared. Faults seen failing: each refusal keeping the declaration armed, the next pass
/// refused by `gpu.access_undeclared`; the declaration tested first, `gpu.access_undeclared`
/// returned for a resource of the wrong use. On each path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn refused_declarations_and_passes_leave_nothing_armed() {
    for mut stage in stages() {
        let target = stage.target();
        let args = stage.buffer(DRAW_ARGUMENTS_BYTES, BufferUsage::INDIRECT);
        let plain = stage.buffer(DRAW_ARGUMENTS_BYTES, BufferUsage::SHADER_READ);
        let kernel = stage.kernel("write_args");
        stage.ready();
        // Made after the service point: not resident yet.
        let late = stage.buffer(DRAW_ARGUMENTS_BYTES, BufferUsage::INDIRECT);
        let mut batch = stage.batch();
        let device = stage.device();
        let api = stage.api;
        // What the next pass of compute does once a refusal let go of a declaration of the target
        // alone: the arguments read, untested.
        let untested = |batch: &mut NativeBatch, what: &str| {
            batch.begin_compute(device).must();
            batch.set_compute_pipeline(device, kernel).must();
            assert_eq!(
                batch.dispatch_indirect(device, args, 0),
                Ok(()),
                "{api:?}: after {what}"
            );
            batch.end_compute();
        };
        let target_alone = [declared(target, true)];
        // A declaration refused for what it reads in the guard of the batch, as every command does:
        // a resource not resident yet, after a target it set already.
        batch.declare_pass(device, &target_alone).must();
        assert_eq!(
            batch.declare_pass(device, &[declared(target, true), declared(late, false)]),
            Err(BridgeError::NotResidentYet),
            "{api:?}"
        );
        untested(&mut batch, "a declaration of what is not resident");
        // A pass of drawing refused for the use of its target, checked before its declaration.
        batch.declare_pass(device, &target_alone).must();
        let colors = [ColorAttachmentDesc {
            texture: plain,
            load: LoadOp::Clear,
            store: StoreOp::Store,
            clear: [0.0; 4],
        }];
        let targets = RenderTargets {
            colors: &colors,
            depth: None,
            resumes: false,
            suspends: false,
        };
        assert_eq!(
            batch.begin_render(device, &targets),
            Err(BridgeError::UsageMismatch),
            "{api:?}: a buffer as a target"
        );
        untested(&mut batch, "a pass of drawing refused");
        // A pass of compute whose encoder is refused.
        batch.declare_pass(device, &target_alone).must();
        batch.refuse_next_encoder();
        assert!(batch.begin_compute(device).is_err(), "{api:?}");
        untested(&mut batch, "a pass of compute refused");
        // Arguments of the wrong use, undeclared: their use is named.
        batch.declare_pass(device, &target_alone).must();
        batch.begin_compute(device).must();
        batch.set_compute_pipeline(device, kernel).must();
        assert_eq!(
            batch.dispatch_indirect(device, plain, 0),
            Err(BridgeError::UsageMismatch),
            "{api:?}: arguments without the use"
        );
        batch.end_compute();
        stage.pool.discard(batch).must();
    }
}

/// `depth_declared_read_is_never_written` (§3.9, "accès compatible"; 7 of the second round, 3 of
/// the third): a target of depth loaded, stored and declared read alone opens its pass, and a
/// state of depth that only tests is posed; a state that writes the depth is refused by
/// `gpu.access_undeclared`; a target of depth cleared, left undefined or not stored, so written,
/// and declared read alone, is refused at the opening. Faults seen failing: the target of depth
/// always asked written, the pass refused; the store not looked at, the depth loaded and not
/// stored accepted read alone. On each path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn depth_declared_read_is_never_written() {
    for mut stage in stages() {
        let (target, depth) = (stage.target(), stage.depth_target());
        let pipeline = stage.depth_pair();
        let (writes, tests) = (
            stage.nearer(),
            stage
                .device()
                .create_depth_stencil(&DepthStencilDesc {
                    compare: CompareOp::Less,
                    write: false,
                    stencil: None,
                })
                .must(),
        );
        stage.ready();
        let mut batch = stage.batch();
        let device = stage.device();
        let colors = [ColorAttachmentDesc {
            texture: target,
            load: LoadOp::Clear,
            store: StoreOp::Store,
            clear: [0.0; 4],
        }];
        let with_depth = |load, store| RenderTargets {
            colors: &colors,
            depth: Some(DepthAttachmentDesc {
                texture: depth,
                load,
                store,
                clear_depth: 1.0,
                clear_stencil: 0,
            }),
            resumes: false,
            suspends: false,
        };
        let read_only = [declared(target, true), declared(depth, false)];
        for (load, store, what) in [
            (LoadOp::Clear, StoreOp::Store, "a depth cleared is written"),
            (
                LoadOp::DontCare,
                StoreOp::Store,
                "a depth left undefined is written",
            ),
            (
                LoadOp::Load,
                StoreOp::DontCare,
                "a depth not stored is written",
            ),
        ] {
            batch.declare_pass(device, &read_only).must();
            assert_eq!(
                batch.begin_render(device, &with_depth(load, store)),
                Err(BridgeError::AccessUndeclared { resource: depth }),
                "{:?}: {what}",
                stage.api
            );
        }
        // A value of clearing of the stencil, while no format of the boundary has stencil.
        let mut stencil_cleared = with_depth(LoadOp::Load, StoreOp::Store);
        if let Some(depth) = stencil_cleared.depth.as_mut() {
            depth.clear_stencil = 1;
        }
        batch.declare_pass(device, &read_only).must();
        assert_eq!(
            batch.begin_render(device, &stencil_cleared),
            Err(BridgeError::StencilOrSamplesUnsupported),
            "{:?}: a stencil cleared",
            stage.api
        );
        batch.declare_pass(device, &read_only).must();
        batch
            .begin_render(device, &with_depth(LoadOp::Load, StoreOp::Store))
            .must();
        batch
            .set_render_pipeline(device, pipeline, Some(tests))
            .must();
        assert_eq!(
            batch.set_render_pipeline(device, pipeline, Some(writes)),
            Err(BridgeError::AccessUndeclared { resource: depth }),
            "{:?}: a state that writes the depth",
            stage.api
        );
        batch.end_render();
        stage.pool.discard(batch).must();
    }
}

/// `stale_or_foreign_pipeline_is_refused` (P44, P68): a pipeline retired and given back is refused
/// by its stale slot; a pipeline of another device, by `gpu.wrong_device`; a pipeline whose formats
/// are not those of the pass, and a compute pipeline in a pass of drawing, by
/// `gpu.usage_mismatch`. On each path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn stale_or_foreign_pipeline_is_refused() {
    for mut stage in stages() {
        let target = stage.target();
        let retired = stage.triangle(None, TRIANGLE_PUSH);
        let with_depth = stage.triangle(Some(TextureFormat::Depth32Float), TRIANGLE_PUSH);
        let kernel = stage.kernel("write_args");
        stage.device().retire(retired).must();
        // The service points after which no batch can name it, then its release, in one step.
        let opened = &mut stage.stage.opened;
        for _ in 0..SETTLING_SERVICE_POINTS {
            opened.service.service(&opened.device).must();
        }
        opened.service.release(&opened.device, retired).must();
        stage.ready();
        let other = DrawStage::new(stage.adapter, stage.api).must();
        let foreign = other.triangle(None, TRIANGLE_PUSH);
        let mut batch = stage.batch();
        stage.begin(&mut batch, target, None);
        let device = stage.device();
        // Given back, its rank's generation moved: a stale slot, never an object of its rank now.
        assert_eq!(
            batch.set_render_pipeline(device, retired, None),
            Err(BridgeError::StaleHandle),
            "{:?}",
            stage.api
        );
        for (pipeline, refusal) in [
            (foreign, BridgeError::WrongDevice),
            (with_depth, BridgeError::UsageMismatch),
            (kernel, BridgeError::UsageMismatch),
        ] {
            assert_eq!(
                batch.set_render_pipeline(device, pipeline, None),
                Err(refusal),
                "{:?}",
                stage.api
            );
        }
        batch.end_render();
        stage.pool.discard(batch).must();
    }
}

/// The service points after which an object retired outside any batch can be given back: its
/// epoch closed, then reached.
const SETTLING_SERVICE_POINTS: usize = 4;

/// `draw_outside_a_render_pass_is_refused` (P42): a pose, a binding or a draw without a pass of
/// drawing, a draw after its end, a dispatch in a pass of drawing, a draw in a pass of compute and
/// a cut inside a pass of drawing are refused by `gpu.invalid_description`, before any native
/// call. On each path.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn draw_outside_a_render_pass_is_refused() {
    for mut stage in stages() {
        let target = stage.target();
        let triangle = stage.triangle(None, TRIANGLE_PUSH);
        let kernel = stage.kernel("write_args");
        stage.ready();
        let color = stage.color(TRIANGLE_COLOR);
        let mut batch = stage.batch();
        let device = stage.device();
        let refused = Err(BridgeError::InvalidDescription);
        assert_eq!(batch.draw(&ONE_TRIANGLE), refused, "{:?}", stage.api);
        assert_eq!(batch.set_render_pipeline(device, triangle, None), refused);
        assert_eq!(bind_push(&mut batch, device, color), refused);
        stage.begin(&mut batch, target, None);
        batch.set_render_pipeline(device, triangle, None).must();
        assert_eq!(batch.dispatch([1, 1, 1]), refused, "{:?}", stage.api);
        assert_eq!(
            cut_between(&mut batch, device, PassKinds::RENDER, PassKinds::RENDER),
            refused,
            "{:?}",
            stage.api
        );
        batch.end_render();
        assert_eq!(batch.draw(&ONE_TRIANGLE), refused, "{:?}", stage.api);
        batch.begin_compute(device).must();
        batch.set_compute_pipeline(device, kernel).must();
        assert_eq!(batch.draw(&ONE_TRIANGLE), refused, "{:?}", stage.api);
        batch.end_compute();
        stage.pool.discard(batch).must();
    }
}

/// `a_sampler_retired_serves_the_batch_that_reads_it`
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` §3.7):
/// a texture of two texels stretched over four through a linear sampler, by a batch held on the GPU
/// before it reads anything; the sampler is retired meanwhile, and service points pass: its release
/// is refused by its epoch, its case keeps its identifier and stays taken. The batch let go, the
/// image is the one of the linear sampler, never of the neutral one, which is nearest; then the case
/// is emptied, the sampler given back, and the case free. On each path. Fault seen failing: the
/// epoch of the retirement not compared, the release accepted under the batch.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_sampler_retired_serves_the_batch_that_reads_it() {
    /// The texture, one row of two texels: black, then red.
    const SOURCE: [u32; 2] = [2, 1];
    const TEXELS: [u8; 8] = [0, 0, 0, 255, 255, 0, 0, 255];
    /// A row of the target: the linear mix at a quarter, then three, of the way.
    const ROW: [u8; SIDE as usize] = [0, 64, 191, 255];
    /// The case of the view, and that of the sampler.
    const VIEW: u32 = 0;
    const SAMPLER: u32 = 3;
    for mut stage in stages() {
        let api = stage.api;
        let linear = SamplerDesc {
            magnify: SamplerFilter::Linear,
            ..SamplerDesc::default()
        };
        let source = stage
            .device()
            .create_texture(&TextureDesc {
                width: SOURCE[0],
                height: SOURCE[1],
                format: COLOR,
                usage: TextureUsage::SHADER_READ.with(TextureUsage::COPY_DESTINATION),
                kind: MemoryKind::Device,
            })
            .must();
        let target = stage.target();
        let pipeline =
            stage.render_pipeline(&stage.shaders.sample_case, "stretch", None, KERNEL_PUSH);
        stage.ready();
        stage
            .device()
            .create_view(&ViewDesc {
                resource: source,
                case: VIEW,
                writable: false,
            })
            .must();
        let sampler = stage.device().create_sampler(&linear, SAMPLER).must();
        let mut batch = stage.batch();
        stage.write_texture(&mut batch, source, SOURCE, &TEXELS);
        stage.run(batch);

        let mut batch = stage.batch();
        let hold = batch.hold_on_gpu(stage.device());
        stage.begin(&mut batch, target, None);
        batch
            .set_render_pipeline(stage.device(), pipeline, None)
            .must();
        let push = stage.words([VIEW, SAMPLER, SIDE, SIDE], 0);
        bind_push(&mut batch, stage.device(), push).must();
        batch.draw(&ONE_TRIANGLE).must();
        batch.end_render();
        let queue = batch.queue();
        let sent = send(stage.device(), batch, &[]);

        let held = |stage: &DrawStage| stage.device().bind_table().samplers.read(SAMPLER as usize);
        let identifier = held(&stage);
        stage.device().retire(sampler).must();
        for _ in 0..SETTLING_SERVICE_POINTS {
            let opened = &mut stage.stage.opened;
            opened.service.service(&opened.device).must();
            assert_eq!(
                opened.service.release(&opened.device, sampler),
                Err(ReleaseRefusal::NotYet(NotYet::Epoch)),
                "{api:?}: the batch may still read it"
            );
        }
        assert_eq!(held(&stage), identifier, "{api:?}");
        assert_eq!(
            stage.device().create_sampler(&linear, SAMPLER).err(),
            Some(BridgeError::CaseTaken),
            "{api:?}"
        );
        hold.setSignaledValue(1);
        wait_done(&stage.opened, queue, sent.value);
        stage.pool.recycle(sent.spent).must();
        let texels = stage.texels(target);
        for (index, texel) in texels.iter().enumerate() {
            let want = [ROW[index % ROW.len()], 0, 0, u8::MAX];
            assert_eq!(*texel, want, "{api:?}: {index}");
        }

        let opened = &mut stage.stage.opened;
        let mut steps = Vec::new();
        for _ in 0..SETTLING_SERVICE_POINTS {
            opened.service.service(&opened.device).must();
            steps.push(opened.service.release(&opened.device, sampler));
            if steps.last() == Some(&Ok(())) {
                break;
            }
        }
        assert_eq!(steps.last(), Some(&Ok(())), "{api:?}: {steps:?}");
        let neutral = opened.device.bind_table().neutral_sampler();
        assert_eq!(held(&stage), Some(neutral), "{api:?}: emptied");
        stage.device().create_sampler(&linear, SAMPLER).must();
    }
}

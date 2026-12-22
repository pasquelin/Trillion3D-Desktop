//! The sealed test shaders, read through the layer for the cases that draw and for the tests of a
//! realization (spec `331-carte-graphique-metal-dessin-et-calcul` points 2 and 16;
//! `057-workspace-decision-049-validation.md` points 5 and 6): the package the tooling seals from
//! the sources of the boundary of Metal, its table verified for real by the device, under the
//! key of the build. Written once here: the suite and the tests of each realization describe their
//! pipelines through it, never by a copy of their own.
//!
//! Off the frame: reading the package reads files and allocates.

use t3dd_alloc::MemoryAccount;
use t3dd_collections::{ContentHash, NameId, intern};
use t3dd_gpu_words::{PrimitiveKind, SealTable, WRITE_ALL};

use crate::device::GpuDevice;
use crate::memory::kinds::TextureFormat;
use crate::pipeline::desc::{
    DepthState, FixedState, PieceUse, PipelineDesc, PipelineFallbacks, PipelineKind, PipelineReads,
    RasterState, SIGNATURE_BYTES, SealedArtifact, StageEntry, TARGET_SHAPE_COLORS, TargetBlend,
    TargetShape, VerifiedPackage,
};

/// Fixed (format): the variable that names the folder of the sealed test shaders
/// (`057-workspace-decision-049-validation.md` point 5).
pub const TEST_SHADERS_VARIABLE: &str = "T3DD_TEST_SHADERS";
/// Fixed (format): what a case or a test that draws says without them.
pub const NO_TEST_SHADERS: &str = "no sealed test shaders under the key of this build (run cargo xtask call \
     dev.test_shaders.generate and export what it says)";

/// Fixed (format): the file of the signed table of the package.
const TABLE_FILE: &str = "table";
/// Fixed (format): the file of the signature of the table.
const SIGNATURE_FILE: &str = "signature";
/// Fixed (format): the file of the artifact of the triangle.
const TRIANGLE_FILE: &str = "triangle.metallib";
/// Fixed (format): the file of the artifact of the pair of triangles.
const DEPTH_PAIR_FILE: &str = "depth_pair.metallib";
/// Fixed (format): the file of the artifact of the kernels.
const KERNELS_FILE: &str = "write_args.metallib";
/// Fixed (format): the file of the artifact of the kernel that reads a texture.
const READ_TEXELS_FILE: &str = "read_texels.metallib";
/// Fixed (format): the file of the artifact of the kernel that reads the upload ring.
const READ_SPAN_FILE: &str = "read_span.metallib";
/// Fixed (format): the file of the artifact that reads through a sampler.
const SAMPLE_CASE_FILE: &str = "sample_case.metallib";
/// Fixed (format): the file of the artifact of the triangle that writes an integer.
const WRITE_ID_FILE: &str = "write_id.metallib";
/// Fixed (format): the functions of the triangle, of vertices and of fragments.
const TRIANGLE_ENTRIES: [&str; 2] = ["triangle_vertex", "triangle_fragment"];
/// Fixed (format): the functions of the pair of triangles.
const DEPTH_PAIR_ENTRIES: [&str; 2] = ["depth_pair_vertex", "depth_pair_fragment"];
/// Fixed (format): the functions of the triangle that writes an integer.
const WRITE_ID_ENTRIES: [&str; 2] = ["write_id_vertex", "write_id_fragment"];
/// Fixed (format): the functions of the texture stretched over a target.
const STRETCH_ENTRIES: [&str; 2] = ["stretch_vertex", "stretch_fragment"];
/// Fixed (format): the bytes of the block of pushed data the triangle reads, one colour of four
/// floats.
pub const TRIANGLE_PUSH_BYTES: u32 = 16;
/// Fixed (format): the bytes of the block of pushed data of the triangle that writes an integer: the
/// integer, padded as a block of constants is.
pub const WRITE_ID_PUSH_BYTES: u32 = 16;
/// Fixed (format): the bytes of the block of pushed data of the kernels: four words and the case
/// of the buffer they write, padded as a block of constants is.
pub const KERNEL_PUSH_BYTES: u32 = 32;
/// Fixed (format): the threads of a group of the kernels, one along each axis.
const KERNEL_GROUP: [u32; 3] = [1, 1, 1];

/// A kernel of the sealed test shaders.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SealedKernel {
    /// Writes the four words of its pushed data at the start of the buffer its case names: the
    /// arguments of one indirect draw, or, the first three, those of an indirect dispatch.
    WriteArgs,
    /// Writes the word 1 at the index of each group it runs, rows as wide as its first pushed
    /// word.
    MarkGroups,
    /// Reads, for each group it runs, the texel at the place of the group in the texture whose
    /// case its second pushed word names, and writes its first channel, scaled to 0..255, at the
    /// index of the group, rows as wide as its first pushed word.
    ReadTexels,
    /// Copies a word for each group it runs: read at its first pushed word, in bytes, and the index
    /// of the group, in the region of the upload ring whose case its second pushed word names;
    /// written at its third pushed word, in words, and that index.
    ReadSpan,
    /// Reads, for each group it runs, the texture whose case its second pushed word names through
    /// the sampler whose case its third names, at a start and a step along each axis pushed after
    /// the case it writes; writes the first channel, scaled to 0..255, and the second above it, at
    /// its fourth pushed word and the index of the group, rows as wide as its first.
    SampleCase,
}

impl SealedKernel {
    /// Fixed (format): the name of its function in the artifact.
    const fn function(self) -> &'static str {
        match self {
            Self::WriteArgs => "write_args",
            Self::MarkGroups => "mark_groups",
            Self::ReadTexels => "read_texels",
            Self::ReadSpan => "read_span",
            Self::SampleCase => "sample_case",
        }
    }
}

/// What reading the sealed test shaders found.
pub enum SealedRead {
    /// The variable is not set: nothing was asked.
    Absent,
    /// The folder the variable names, or a file of it, cannot be read: the package was asked for
    /// and is not there.
    Unreadable {
        /// The file, or what else failed.
        what: &'static str,
    },
    /// The package is signed by another key than the key of this build, or an artifact is not
    /// in its table.
    OtherKey,
    /// The package, verified by the device.
    Read(Box<SealedShaders>),
}

/// The package of the sealed test shaders, verified by a device, and its artifacts.
pub struct SealedShaders {
    package: VerifiedPackage,
    triangle: (Vec<u8>, u32),
    depth_pair: (Vec<u8>, u32),
    kernels: (Vec<u8>, u32),
    read_texels: (Vec<u8>, u32),
    read_span: (Vec<u8>, u32),
    sample_case: (Vec<u8>, u32),
    write_id: (Vec<u8>, u32),
    names: Names,
}

/// The functions of the package, interned once.
struct Names {
    /// Of vertices, then of fragments.
    triangle: (NameId, NameId),
    /// Of vertices, then of fragments.
    depth_pair: (NameId, NameId),
    write_args: NameId,
    mark_groups: NameId,
    read_texels: NameId,
    read_span: NameId,
    sample_case: NameId,
    /// Of vertices, then of fragments.
    stretch: (NameId, NameId),
    /// Of vertices, then of fragments.
    write_id: (NameId, NameId),
}

impl SealedShaders {
    /// The package in the folder [`TEST_SHADERS_VARIABLE`] names, verified by `device`. Off the
    /// frame.
    pub fn read(device: &GpuDevice) -> SealedRead {
        let Some(folder) = std::env::var_os(TEST_SHADERS_VARIABLE) else {
            return SealedRead::Absent;
        };
        let folder = std::path::PathBuf::from(folder);
        let read = |name: &'static str| std::fs::read(folder.join(name)).map_err(|_| name);
        let files = (|| {
            Ok::<_, &'static str>((
                [read(TABLE_FILE)?, read(SIGNATURE_FILE)?],
                [
                    read(TRIANGLE_FILE)?,
                    read(DEPTH_PAIR_FILE)?,
                    read(KERNELS_FILE)?,
                    read(READ_TEXELS_FILE)?,
                    read(READ_SPAN_FILE)?,
                    read(SAMPLE_CASE_FILE)?,
                    read(WRITE_ID_FILE)?,
                ],
            ))
        })();
        let ([table, signature], artifacts) = match files {
            Ok(files) => files,
            Err(what) => return SealedRead::Unreadable { what },
        };
        let Ok(signature) = <[u8; SIGNATURE_BYTES]>::try_from(signature) else {
            return SealedRead::Unreadable {
                what: SIGNATURE_FILE,
            };
        };
        let Some(names) = Names::interned() else {
            return SealedRead::Unreadable {
                what: "the name of a function",
            };
        };
        let Ok(package) = device.verify_package(&table, &signature) else {
            return SealedRead::OtherKey;
        };
        let Some(ranks) = ranks_of(&table, artifacts.each_ref().map(Vec::as_slice)) else {
            return SealedRead::OtherKey;
        };
        let mut ranks = ranks.into_iter();
        let [
            triangle,
            depth_pair,
            kernels,
            read_texels,
            read_span,
            sample_case,
            write_id,
        ] = artifacts.map(|bytes| (bytes, ranks.next().unwrap_or_default()));
        SealedRead::Read(Box::new(Self {
            package,
            triangle,
            depth_pair,
            kernels,
            read_texels,
            read_span,
            sample_case,
            write_id,
            names,
        }))
    }

    /// The render pipeline of the triangle, which covers its whole target of `color` in the colour
    /// its pushed data gives ([`TRIANGLE_PUSH_BYTES`]); named `name`, counted in `account`.
    pub fn triangle(
        &self,
        color: TextureFormat,
        name: NameId,
        account: MemoryAccount,
    ) -> PipelineDesc<'_> {
        let (vertex, fragment) = self.names.triangle;
        self.render(
            (&self.triangle, vertex, fragment),
            (color, None),
            None,
            (TRIANGLE_PUSH_BYTES, name, account),
        )
    }

    /// The render pipeline of the pair of triangles, which cover their whole target of `color`:
    /// red at a depth of 0.25 drawn first, then green at 0.75; tested by `depth`, none for a
    /// pipeline that tests no depth, against a target of depth of `depth_format`.
    pub fn depth_pair(
        &self,
        (color, depth_format): (TextureFormat, TextureFormat),
        depth: Option<DepthState>,
        name: NameId,
        account: MemoryAccount,
    ) -> PipelineDesc<'_> {
        let (vertex, fragment) = self.names.depth_pair;
        self.render(
            (&self.depth_pair, vertex, fragment),
            (color, Some(depth_format)),
            depth,
            (0, name, account),
        )
    }

    /// The render pipeline of the triangle that writes the integer its pushed data gives
    /// ([`WRITE_ID_PUSH_BYTES`]) over its whole target, of `r32_uint`; named `name`, counted in
    /// `account`.
    pub fn write_id(&self, name: NameId, account: MemoryAccount) -> PipelineDesc<'_> {
        let (vertex, fragment) = self.names.write_id;
        self.render(
            (&self.write_id, vertex, fragment),
            (TextureFormat::R32Uint, None),
            None,
            (WRITE_ID_PUSH_BYTES, name, account),
        )
    }

    /// The render pipeline of the texture stretched over its whole target of `color`: its first two
    /// pushed words the cases of the texture and of the sampler, the next two the texels of the
    /// target ([`KERNEL_PUSH_BYTES`]); named `name`, counted in `account`.
    pub fn stretch(
        &self,
        color: TextureFormat,
        name: NameId,
        account: MemoryAccount,
    ) -> PipelineDesc<'_> {
        let (vertex, fragment) = self.names.stretch;
        self.render(
            (&self.sample_case, vertex, fragment),
            (color, None),
            None,
            (KERNEL_PUSH_BYTES, name, account),
        )
    }

    /// The compute pipeline of `kernel`, one thread a group, its block of pushed data of
    /// [`KERNEL_PUSH_BYTES`].
    pub fn kernel(
        &self,
        kernel: SealedKernel,
        name: NameId,
        account: MemoryAccount,
    ) -> PipelineDesc<'_> {
        let (artifact, entry) = match kernel {
            SealedKernel::WriteArgs => (&self.kernels, self.names.write_args),
            SealedKernel::MarkGroups => (&self.kernels, self.names.mark_groups),
            SealedKernel::ReadTexels => (&self.read_texels, self.names.read_texels),
            SealedKernel::ReadSpan => (&self.read_span, self.names.read_span),
            SealedKernel::SampleCase => (&self.sample_case, self.names.sample_case),
        };
        desc(
            PipelineKind::Compute {
                kernel: StageEntry {
                    artifact: self.artifact(artifact),
                    entry,
                },
                group: KERNEL_GROUP,
            },
            (TargetShape::Flexible, None),
            (KERNEL_PUSH_BYTES, name, account),
        )
    }

    /// A render pipeline of the functions `vertex` and `fragment` of `artifact`, for a target of
    /// colour and one of depth, tested by `depth`.
    fn render<'a>(
        &'a self,
        (artifact, vertex, fragment): (&'a (Vec<u8>, u32), NameId, NameId),
        (color, depth_format): (TextureFormat, Option<TextureFormat>),
        depth: Option<DepthState>,
        (push_bytes, name, account): (u32, NameId, MemoryAccount),
    ) -> PipelineDesc<'a> {
        render_desc(
            (self.artifact(artifact), vertex, fragment),
            (color, depth_format),
            depth,
            (push_bytes, name, account),
        )
    }

    /// `artifact`, sealed by the package.
    fn artifact<'a>(&'a self, (bytes, index): &'a (Vec<u8>, u32)) -> SealedArtifact<'a> {
        SealedArtifact {
            bytes,
            package: &self.package,
            index: *index,
        }
    }
}

/// A render pipeline of the functions `vertex` and `fragment` of `artifact`, for a target of colour
/// and one of depth, tested by `depth`.
pub(super) fn render_desc<'a>(
    (artifact, vertex, fragment): (SealedArtifact<'a>, NameId, NameId),
    (color, depth_format): (TextureFormat, Option<TextureFormat>),
    depth: Option<DepthState>,
    (push_bytes, name, account): (u32, NameId, MemoryAccount),
) -> PipelineDesc<'a> {
    let mut colors = [None; TARGET_SHAPE_COLORS];
    colors[0] = Some(color);
    desc(
        PipelineKind::Render {
            vertex: StageEntry {
                artifact,
                entry: vertex,
            },
            fragment: Some(StageEntry {
                artifact,
                entry: fragment,
            }),
        },
        (
            TargetShape::Fixed {
                colors,
                depth: depth_format,
            },
            depth,
        ),
        (push_bytes, name, account),
    )
}

/// The pipeline of `kind`, for `targets`: no constant, every channel written, no fallback.
pub(super) fn desc<'a>(
    kind: PipelineKind<'a>,
    (targets, depth): (TargetShape, Option<DepthState>),
    (push_bytes, name, account): (u32, NameId, MemoryAccount),
) -> PipelineDesc<'a> {
    PipelineDesc {
        name,
        kind,
        constants: &[],
        fixed: FixedState {
            raster: RasterState::default(),
            depth,
            stencil: None,
            blend: [TargetBlend {
                blend: None,
                write_mask: WRITE_ALL,
            }; TARGET_SHAPE_COLORS],
            topology: PrimitiveKind::Triangles,
            samples: 1,
            alpha_to_coverage: false,
        },
        targets,
        push_bytes,
        reads: PipelineReads::default(),
        pieces: PieceUse::Whole,
        fallbacks: PipelineFallbacks::default(),
        account,
    }
}

impl Names {
    /// Every function of the package, interned; `None` when the table of names refuses one.
    fn interned() -> Option<Self> {
        let name = |text| intern(text).ok();
        let [triangle_vertex, triangle_fragment] = TRIANGLE_ENTRIES;
        let [pair_vertex, pair_fragment] = DEPTH_PAIR_ENTRIES;
        let [id_vertex, id_fragment] = WRITE_ID_ENTRIES;
        let [stretch_vertex, stretch_fragment] = STRETCH_ENTRIES;
        Some(Self {
            triangle: (name(triangle_vertex)?, name(triangle_fragment)?),
            depth_pair: (name(pair_vertex)?, name(pair_fragment)?),
            write_args: name(SealedKernel::WriteArgs.function())?,
            mark_groups: name(SealedKernel::MarkGroups.function())?,
            read_texels: name(SealedKernel::ReadTexels.function())?,
            read_span: name(SealedKernel::ReadSpan.function())?,
            sample_case: name(SealedKernel::SampleCase.function())?,
            stretch: (name(stretch_vertex)?, name(stretch_fragment)?),
            write_id: (name(id_vertex)?, name(id_fragment)?),
        })
    }
}

/// The rank of each of `artifacts` in the signed `table`, by its hash; `None` when the table is
/// unreadable or does not hold one of them.
fn ranks_of<const N: usize>(table: &[u8], artifacts: [&[u8]; N]) -> Option<[u32; N]> {
    let hashes = artifacts.map(ContentHash::of);
    let mut ranks = [None; N];
    let mut at = 0_u32;
    SealTable::open(table)?.read(&mut |entry| {
        for (rank, hash) in ranks.iter_mut().zip(&hashes) {
            if entry.hash == *hash {
                rank.get_or_insert(at);
            }
        }
        at = at.saturating_add(1);
    })?;
    let mut found = [0; N];
    for (into, rank) in found.iter_mut().zip(ranks) {
        *into = rank?;
    }
    Some(found)
}

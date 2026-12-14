//! The pipelines of render and of compute, made from sealed bytes of `metallib`
//! (`docs/design/gpu.md` §3.14; F8 "render and compute", P18, P20, P21, P94, P119 of the audit;
//! amendment 62 line 3 (a)).
//!
//! A pipeline is made off the image, on a worker of service, never on a worker of an image: the
//! library of each artifact by [`crate::BridgeDevice::sealed_library`] (the seal checked before
//! any native call), then the pipeline, under Metal 4 by the compiler of the device
//! (`MTL4Compiler`, made at the first pipeline and kept with the device: Apple declares it
//! `Sendable`), a function of a library named by a descriptor of function; under Metal 3 by the
//! device. The permission of the indirect command buffers is always asked (P21). A pipeline is an
//! object of the table, counted against `gpu.objects.max_pipelines`, given back in one step once
//! retired; it keeps what its pose is compared with (P20, P44): the formats of its attachments,
//! the kind of its primitives, the bytes of its block of push data.
//!
//! The descriptor of a render pipeline of Metal 4 carries no format of depth: it is read from the
//! pass (Metal by Example, *Getting Started with Metal 4*; forum of Apple, "No depth attachment in
//! the new MTL4RenderPipelineDescriptor?"); the boundary keeps the one the description gives and
//! compares it with the pass at the pose (P44).

use std::sync::OnceLock;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSString;
use objc2_metal::{
    MTL4BlendState, MTL4Compiler, MTL4CompilerDescriptor, MTL4ComputePipelineDescriptor,
    MTL4IndirectCommandBufferSupportState, MTL4LibraryFunctionDescriptor,
    MTL4RenderPipelineDescriptor, MTLBlendFactor, MTLBlendOperation, MTLColorWriteMask,
    MTLComputePipelineDescriptor, MTLComputePipelineState, MTLDevice, MTLFunction, MTLLibrary,
    MTLPipelineOption, MTLPixelFormat, MTLPrimitiveType, MTLRenderPipelineDescriptor,
    MTLRenderPipelineState,
};

use crate::BridgeError;
use crate::device::BridgeDevice;
use crate::encode::APPLE_COLOR_TARGETS_PER_PASS;
use crate::memory::{NativeObject, TextureFormat, pixel_format};
use crate::queue::ApiPath;
use crate::seal::{NeedSet, SealedArtifact};
use crate::table::NativeSlot;

/// A function of a sealed library: the artifact and the name of its entry.
#[derive(Debug, Clone, Copy)]
pub struct ShaderEntry<'a> {
    /// The sealed artifact.
    pub artifact: SealedArtifact<'a>,
    /// The name of the function in its library.
    pub function: &'a str,
}

/// How the vertices of a draw are put together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimitiveKind {
    /// Each vertex a point.
    Points,
    /// Each two vertices a line.
    Lines,
    /// Each vertex after the first ends a line.
    LineStrip,
    /// Each three vertices a triangle.
    Triangles,
    /// Each vertex after the second ends a triangle.
    TriangleStrip,
}

impl PrimitiveKind {
    pub(crate) fn native(self) -> MTLPrimitiveType {
        match self {
            Self::Points => MTLPrimitiveType::Point,
            Self::Lines => MTLPrimitiveType::Line,
            Self::LineStrip => MTLPrimitiveType::LineStrip,
            Self::Triangles => MTLPrimitiveType::Triangle,
            Self::TriangleStrip => MTLPrimitiveType::TriangleStrip,
        }
    }
}

/// What a term of a blending is multiplied by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendFactor {
    /// Zero.
    Zero,
    /// One.
    One,
    /// The color the shader gives.
    SourceColor,
    /// One less the color the shader gives.
    OneMinusSourceColor,
    /// The alpha the shader gives.
    SourceAlpha,
    /// One less the alpha the shader gives.
    OneMinusSourceAlpha,
    /// The color held by the target.
    DestinationColor,
    /// One less the color held.
    OneMinusDestinationColor,
    /// The alpha held by the target.
    DestinationAlpha,
    /// One less the alpha held.
    OneMinusDestinationAlpha,
}

impl BlendFactor {
    fn native(self) -> MTLBlendFactor {
        match self {
            Self::Zero => MTLBlendFactor::Zero,
            Self::One => MTLBlendFactor::One,
            Self::SourceColor => MTLBlendFactor::SourceColor,
            Self::OneMinusSourceColor => MTLBlendFactor::OneMinusSourceColor,
            Self::SourceAlpha => MTLBlendFactor::SourceAlpha,
            Self::OneMinusSourceAlpha => MTLBlendFactor::OneMinusSourceAlpha,
            Self::DestinationColor => MTLBlendFactor::DestinationColor,
            Self::OneMinusDestinationColor => MTLBlendFactor::OneMinusDestinationColor,
            Self::DestinationAlpha => MTLBlendFactor::DestinationAlpha,
            Self::OneMinusDestinationAlpha => MTLBlendFactor::OneMinusDestinationAlpha,
        }
    }
}

/// How the two terms of a blending are put together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendOp {
    /// Their sum.
    Add,
    /// The source less the destination.
    Subtract,
    /// The destination less the source.
    ReverseSubtract,
    /// The lower.
    Min,
    /// The higher.
    Max,
}

impl BlendOp {
    fn native(self) -> MTLBlendOperation {
        match self {
            Self::Add => MTLBlendOperation::Add,
            Self::Subtract => MTLBlendOperation::Subtract,
            Self::ReverseSubtract => MTLBlendOperation::ReverseSubtract,
            Self::Min => MTLBlendOperation::Min,
            Self::Max => MTLBlendOperation::Max,
        }
    }
}

/// One blending: the factors of the source and of the destination, and how they are put together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlendTerm {
    /// The factor of the color the shader gives.
    pub source: BlendFactor,
    /// The factor of the color held.
    pub destination: BlendFactor,
    /// How the two are put together.
    pub op: BlendOp,
}

/// The blending of a target: of its color, and of its alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlendState {
    /// Of the color.
    pub color: BlendTerm,
    /// Of the alpha.
    pub alpha: BlendTerm,
}

/// Fixed (format): the bits of `ColorTargetState::write_mask`: red, green, blue, alpha.
pub const WRITE_RED: u8 = 1;
/// See [`WRITE_RED`].
pub const WRITE_GREEN: u8 = 1 << 1;
/// See [`WRITE_RED`].
pub const WRITE_BLUE: u8 = 1 << 2;
/// See [`WRITE_RED`].
pub const WRITE_ALPHA: u8 = 1 << 3;

/// A target of color of a render pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorTargetState {
    /// Its format: that of the texture of the pass.
    pub format: TextureFormat,
    /// Its blending, if any.
    pub blend: Option<BlendState>,
    /// The channels written ([`WRITE_RED`] and the others).
    pub write_mask: u8,
}

/// The description of a render pipeline.
#[derive(Debug, Clone, Copy)]
pub struct RenderPipelineDesc<'a> {
    /// Its function of vertices.
    pub vertex: ShaderEntry<'a>,
    /// Its function of fragments, if any.
    pub fragment: Option<ShaderEntry<'a>>,
    /// Its targets of color, at most [`APPLE_COLOR_TARGETS_PER_PASS`].
    pub colors: &'a [ColorTargetState],
    /// The format of its target of depth, if any.
    pub depth: Option<TextureFormat>,
    /// The format of its target of stencil, if any: refused while no format the boundary takes
    /// has stencil (`gpu.stencil_or_samples_unsupported`).
    pub stencil: Option<TextureFormat>,
    /// Its samples per pixel, at least one: more refused while the boundary makes no texture of
    /// several samples (`gpu.stencil_or_samples_unsupported`).
    pub samples: u8,
    /// How its vertices are put together.
    pub primitive: PrimitiveKind,
    /// The bytes of the block of push data its shaders read (`gpu.push_data_bytes`): a draw with a
    /// longer block is refused (P45; amendment 65 line 4).
    pub push_bytes: u32,
    /// Its name, for the tools of the system.
    pub label: &'a str,
}

/// The description of a compute pipeline.
#[derive(Debug, Clone, Copy)]
pub struct ComputePipelineDesc<'a> {
    /// Its kernel.
    pub kernel: ShaderEntry<'a>,
    /// The threads of one group of its dispatches, each side at least one, their product within
    /// what the device and the pipeline take.
    pub group_size: [u32; crate::compute::GROUP_AXES],
    /// The bytes of the block of push data its kernel reads (`gpu.push_data_bytes`).
    pub push_bytes: u32,
    /// Its name, for the tools of the system.
    pub label: &'a str,
}

/// A render pipeline made, with what its pose is compared with (P20, P44).
#[derive(Debug)]
pub(crate) struct RenderPipelineObject {
    pub(crate) native: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    /// The formats of its targets of color, in order; `None` past them.
    pub(crate) colors: [Option<TextureFormat>; APPLE_COLOR_TARGETS_PER_PASS],
    pub(crate) depth: Option<TextureFormat>,
    pub(crate) primitive: PrimitiveKind,
    pub(crate) push_bytes: u32,
}

/// A compute pipeline made, with what its dispatch is compared with.
#[derive(Debug)]
pub(crate) struct ComputePipelineObject {
    pub(crate) native: Retained<ProtocolObject<dyn MTLComputePipelineState>>,
    pub(crate) group_size: [u32; crate::compute::GROUP_AXES],
    pub(crate) push_bytes: u32,
}

/// What a device keeps for the making of pipelines.
#[derive(Debug)]
pub(crate) struct PipelineHome {
    /// The capabilities the device carries, read at its opening (P119).
    carried: NeedSet,
    /// The compiler of Metal 4, made at the first pipeline of a device of Metal 4.
    compiler: OnceLock<Retained<ProtocolObject<dyn MTL4Compiler>>>,
}

impl PipelineHome {
    /// Reads what the device carries: a few messages, at the opening.
    pub(crate) fn new(device: &ProtocolObject<dyn MTLDevice>) -> Self {
        Self {
            carried: crate::seal::carried_needs(device),
            compiler: OnceLock::new(),
        }
    }

    /// The capabilities the device carries.
    pub(crate) fn carried(&self) -> NeedSet {
        self.carried
    }
}

/// The channels of `mask` as Metal names them.
fn write_mask(mask: u8) -> MTLColorWriteMask {
    [
        (WRITE_RED, MTLColorWriteMask::Red),
        (WRITE_GREEN, MTLColorWriteMask::Green),
        (WRITE_BLUE, MTLColorWriteMask::Blue),
        (WRITE_ALPHA, MTLColorWriteMask::Alpha),
    ]
    .into_iter()
    .filter(|(bit, _)| mask & bit != 0)
    .fold(MTLColorWriteMask::None, |native, (_, channel)| {
        native | channel
    })
}

/// The most bytes a block of push data may have: the upper bound of `gpu.push_data_bytes` itself
/// (`t3dd_gpu_words`, amendment 68), as a count of 32 bits, which it fits. The realization
/// compares a pipeline with the setting itself; the boundary bounds what any shader may read past
/// its binding (P19).
pub(crate) const PUSH_DATA_MOST_BYTES: u32 = t3dd_gpu_words::PUSH_DATA_HIGHEST as u32;

const _: () = assert!(PUSH_DATA_MOST_BYTES as u64 == t3dd_gpu_words::PUSH_DATA_HIGHEST);

/// Fixed (format): the bits of `ColorTargetState::write_mask` that name a channel.
const WRITE_ALL: u8 = WRITE_RED | WRITE_GREEN | WRITE_BLUE | WRITE_ALPHA;

/// Checks the block of push data of a pipeline before any native call (P19, P45): at most
/// [`PUSH_DATA_MOST_BYTES`], the bytes of the block of zeros a pass binds in its place until a
/// block is bound, so that a shader never reads past the buffer bound.
/// `gpu.invalid_description` otherwise.
fn check_push(push_bytes: u32) -> Result<(), BridgeError> {
    if push_bytes > PUSH_DATA_MOST_BYTES {
        return Err(BridgeError::InvalidDescription);
    }
    Ok(())
}

/// Checks a description of a render pipeline before any native call: its targets of color within
/// a pass, none a format of depth, their masks naming channels alone; its depth a format of depth;
/// at least one sample; its block of push data ([`check_push`]): `gpu.invalid_description`
/// otherwise. A target of stencil, or more than one sample, is refused by its own code
/// (`gpu.stencil_or_samples_unsupported`) while no format of depth and stencil and no texture of
/// several samples exists.
fn check_render(desc: &RenderPipelineDesc<'_>) -> Result<(), BridgeError> {
    let colors_fit = desc.colors.len() <= APPLE_COLOR_TARGETS_PER_PASS
        && desc
            .colors
            .iter()
            .all(|color| !color.format.is_depth() && color.write_mask & !WRITE_ALL == 0);
    let depth_fits = desc.depth.is_none_or(TextureFormat::is_depth);
    if !colors_fit || !depth_fits || desc.samples == 0 {
        return Err(BridgeError::InvalidDescription);
    }
    if desc.stencil.is_some() || desc.samples > 1 {
        return Err(BridgeError::StencilOrSamplesUnsupported);
    }
    check_push(desc.push_bytes)
}

/// A sealed library of Metal.
type Library = Retained<ProtocolObject<dyn MTLLibrary>>;

/// The libraries of a render pipeline: of its vertices, and of its fragments if any.
type RenderLibraries = (Library, Option<Library>);

/// Whether `a` and `b` are the same artifact: the same bytes, of the same package, at the same
/// index.
fn same_artifact(a: &SealedArtifact<'_>, b: &SealedArtifact<'_>) -> bool {
    core::ptr::eq(a.package, b.package) && a.index == b.index && core::ptr::eq(a.bytes, b.bytes)
}

/// The function `name` of `library`, under Metal 3.
fn metal3_function(
    library: &ProtocolObject<dyn MTLLibrary>,
    name: &str,
) -> Result<Retained<ProtocolObject<dyn MTLFunction>>, BridgeError> {
    library
        .newFunctionWithName(&NSString::from_str(name))
        .ok_or(BridgeError::NativeRefused)
}

/// The descriptor of the function `name` of `library`, under Metal 4.
fn metal4_function(
    library: &ProtocolObject<dyn MTLLibrary>,
    name: &str,
) -> Retained<MTL4LibraryFunctionDescriptor> {
    let function = MTL4LibraryFunctionDescriptor::new();
    function.setName(Some(&NSString::from_str(name)));
    function.setLibrary(Some(library));
    function
}

impl BridgeDevice {
    /// The compiler of Metal 4 of this device, made at the first call (`gpu.native_refused` when
    /// Metal makes none). Two calls at once may each make one: the first kept wins.
    fn compiler(&self) -> Result<&ProtocolObject<dyn MTL4Compiler>, BridgeError> {
        let home = self.pipeline_home();
        if let Some(compiler) = home.compiler.get() {
            return Ok(compiler);
        }
        let made = self
            .native()
            .newCompilerWithDescriptor_error(&MTL4CompilerDescriptor::new())
            .map_err(|_| BridgeError::NativeRefused)?;
        Ok(home.compiler.get_or_init(|| made))
    }

    /// The sealed libraries of the functions of `desc`: that of its vertices, and that of its
    /// fragments, made once when both name the same artifact (the same bytes of the same package
    /// at the same index), the usual case: one copy, one hash, one library.
    fn render_libraries(
        &self,
        desc: &RenderPipelineDesc<'_>,
    ) -> Result<RenderLibraries, BridgeError> {
        let vertex = self.sealed_library(&desc.vertex.artifact)?;
        let fragment = match &desc.fragment {
            Some(entry) if same_artifact(&entry.artifact, &desc.vertex.artifact) => {
                Some(Retained::clone(&vertex))
            }
            Some(entry) => Some(self.sealed_library(&entry.artifact)?),
            None => None,
        };
        Ok((vertex, fragment))
    }

    /// Makes a render pipeline (F8, its part "render"; §3.14; P18, P20, P21, P119): its
    /// description checked, each artifact checked against its seal and against what the device
    /// carries before any native call (`gpu.artifact_unsealed`, `gpu.artifact_needs_unsupported`),
    /// then made by the compiler of Metal 4 or by the device under Metal 3, the permission of the
    /// indirect command buffers asked (P21). A function absent of its library, or a pipeline Metal
    /// refuses, gives `gpu.native_refused`. An object of the table, counted against
    /// `gpu.objects.max_pipelines`. Off the image, on a worker of service: it allocates (the copy
    /// of the bytes of each artifact, the descriptors).
    pub fn create_render_pipeline(
        &self,
        desc: &RenderPipelineDesc<'_>,
    ) -> Result<NativeSlot, BridgeError> {
        check_render(desc)?;
        self.publish_pipeline(|| {
            let native = match self.api() {
                ApiPath::Metal4 => self.metal4_render(desc)?,
                ApiPath::Metal3 => self.metal3_render(desc)?,
            };
            let mut colors = [None; APPLE_COLOR_TARGETS_PER_PASS];
            for (held, color) in colors.iter_mut().zip(desc.colors) {
                *held = Some(color.format);
            }
            Ok(NativeObject::RenderPipeline(RenderPipelineObject {
                native,
                colors,
                depth: desc.depth,
                primitive: desc.primitive,
                push_bytes: desc.push_bytes,
            }))
        })
    }

    fn metal4_render(
        &self,
        desc: &RenderPipelineDesc<'_>,
    ) -> Result<Retained<ProtocolObject<dyn MTLRenderPipelineState>>, BridgeError> {
        let (vertex, fragment) = self.render_libraries(desc)?;
        let pipeline = MTL4RenderPipelineDescriptor::new();
        pipeline.setLabel(Some(&NSString::from_str(desc.label)));
        let vertex = metal4_function(&vertex, desc.vertex.function);
        pipeline.setVertexFunctionDescriptor(Some(&**vertex));
        if let (Some(library), Some(entry)) = (&fragment, &desc.fragment) {
            let fragment = metal4_function(library, entry.function);
            pipeline.setFragmentFunctionDescriptor(Some(&**fragment));
        }
        let attachments = pipeline.colorAttachments();
        for (index, color) in desc.colors.iter().enumerate() {
            // SAFETY: P40 — `index` is below the targets of the description, at most
            // `APPLE_COLOR_TARGETS_PER_PASS` (checked by `check_render`), the color targets every
            // descriptor of the floor has: inside the array.
            let attachment = unsafe { attachments.objectAtIndexedSubscript(index) };
            attachment.setPixelFormat(pixel_format(color.format));
            attachment.setWriteMask(write_mask(color.write_mask));
            match &color.blend {
                Some(blend) => {
                    attachment.setBlendingState(MTL4BlendState::Enabled);
                    attachment.setSourceRGBBlendFactor(blend.color.source.native());
                    attachment.setDestinationRGBBlendFactor(blend.color.destination.native());
                    attachment.setRgbBlendOperation(blend.color.op.native());
                    attachment.setSourceAlphaBlendFactor(blend.alpha.source.native());
                    attachment.setDestinationAlphaBlendFactor(blend.alpha.destination.native());
                    attachment.setAlphaBlendOperation(blend.alpha.op.native());
                }
                None => attachment.setBlendingState(MTL4BlendState::Disabled),
            }
        }
        // P21: the permission of the indirect command buffers, always.
        pipeline.setSupportIndirectCommandBuffers(MTL4IndirectCommandBufferSupportState::Enabled);
        self.compiler()?
            .newRenderPipelineStateWithDescriptor_compilerTaskOptions_error(&pipeline, None)
            .map_err(|_| BridgeError::NativeRefused)
    }

    fn metal3_render(
        &self,
        desc: &RenderPipelineDesc<'_>,
    ) -> Result<Retained<ProtocolObject<dyn MTLRenderPipelineState>>, BridgeError> {
        let (vertex, fragment) = self.render_libraries(desc)?;
        let pipeline = MTLRenderPipelineDescriptor::new();
        pipeline.setLabel(Some(&NSString::from_str(desc.label)));
        let vertex = metal3_function(&vertex, desc.vertex.function)?;
        pipeline.setVertexFunction(Some(&*vertex));
        if let (Some(library), Some(entry)) = (&fragment, &desc.fragment) {
            let fragment = metal3_function(library, entry.function)?;
            pipeline.setFragmentFunction(Some(&*fragment));
        }
        let attachments = pipeline.colorAttachments();
        for (index, color) in desc.colors.iter().enumerate() {
            // SAFETY: P40 — as under Metal 4 just above: `index` below the targets of the
            // description, at most `APPLE_COLOR_TARGETS_PER_PASS` (checked by `check_render`).
            let attachment = unsafe { attachments.objectAtIndexedSubscript(index) };
            attachment.setPixelFormat(pixel_format(color.format));
            attachment.setWriteMask(write_mask(color.write_mask));
            attachment.setBlendingEnabled(color.blend.is_some());
            if let Some(blend) = &color.blend {
                attachment.setSourceRGBBlendFactor(blend.color.source.native());
                attachment.setDestinationRGBBlendFactor(blend.color.destination.native());
                attachment.setRgbBlendOperation(blend.color.op.native());
                attachment.setSourceAlphaBlendFactor(blend.alpha.source.native());
                attachment.setDestinationAlphaBlendFactor(blend.alpha.destination.native());
                attachment.setAlphaBlendOperation(blend.alpha.op.native());
            }
        }
        pipeline.setDepthAttachmentPixelFormat(
            desc.depth.map_or(MTLPixelFormat::Invalid, pixel_format),
        );
        // P21: the permission of the indirect command buffers, always.
        pipeline.setSupportIndirectCommandBuffers(true);
        self.native()
            .newRenderPipelineStateWithDescriptor_error(&pipeline)
            .map_err(|_| BridgeError::NativeRefused)
    }

    /// Makes a compute pipeline (F8, its part "compute"; §3.14; P18, P21, P119), as
    /// [`Self::create_render_pipeline`] does: a group of threads with a side of zero, or more
    /// threads than the device takes per side or than the pipeline takes in all, refused
    /// (`gpu.invalid_description`), the first before any native call. Off the image.
    pub fn create_compute_pipeline(
        &self,
        desc: &ComputePipelineDesc<'_>,
    ) -> Result<NativeSlot, BridgeError> {
        check_push(desc.push_bytes)?;
        let widest = self.native().maxThreadsPerThreadgroup();
        let mut threads = 1u64;
        for (side, most) in desc
            .group_size
            .iter()
            .zip([widest.width, widest.height, widest.depth])
        {
            if *side == 0 || *side as usize > most {
                return Err(BridgeError::InvalidDescription);
            }
            threads = threads.saturating_mul(u64::from(*side));
        }
        self.publish_pipeline(|| {
            let native = match self.api() {
                ApiPath::Metal4 => self.metal4_compute(desc)?,
                ApiPath::Metal3 => self.metal3_compute(desc)?,
            };
            if threads > native.maxTotalThreadsPerThreadgroup() as u64 {
                return Err(BridgeError::InvalidDescription);
            }
            Ok(NativeObject::ComputePipeline(ComputePipelineObject {
                native,
                group_size: desc.group_size,
                push_bytes: desc.push_bytes,
            }))
        })
    }

    fn metal4_compute(
        &self,
        desc: &ComputePipelineDesc<'_>,
    ) -> Result<Retained<ProtocolObject<dyn MTLComputePipelineState>>, BridgeError> {
        let library = self.sealed_library(&desc.kernel.artifact)?;
        let pipeline = MTL4ComputePipelineDescriptor::new();
        pipeline.setLabel(Some(&NSString::from_str(desc.label)));
        let kernel = metal4_function(&library, desc.kernel.function);
        pipeline.setComputeFunctionDescriptor(Some(&**kernel));
        // P21: the permission of the indirect command buffers, always.
        pipeline.setSupportIndirectCommandBuffers(MTL4IndirectCommandBufferSupportState::Enabled);
        self.compiler()?
            .newComputePipelineStateWithDescriptor_compilerTaskOptions_error(&pipeline, None)
            .map_err(|_| BridgeError::NativeRefused)
    }

    fn metal3_compute(
        &self,
        desc: &ComputePipelineDesc<'_>,
    ) -> Result<Retained<ProtocolObject<dyn MTLComputePipelineState>>, BridgeError> {
        let library = self.sealed_library(&desc.kernel.artifact)?;
        let pipeline = MTLComputePipelineDescriptor::new();
        pipeline.setLabel(Some(&NSString::from_str(desc.label)));
        let kernel = metal3_function(&library, desc.kernel.function)?;
        pipeline.setComputeFunction(Some(&*kernel));
        // P21: the permission of the indirect command buffers, always.
        pipeline.setSupportIndirectCommandBuffers(true);
        self.native()
            .newComputePipelineStateWithDescriptor_options_reflection_error(
                &pipeline,
                MTLPipelineOption::None,
                None,
            )
            .map_err(|_| BridgeError::NativeRefused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::paths;
    use crate::depth_stencil::{CompareOp, DepthStencilDesc, FACES, StencilFace, StencilOp};
    use crate::device::open;
    use crate::seal::VerifiedPackage;
    use crate::sealed_tests::drawing_options;
    use crate::test_support::Must;

    /// Bytes no seal holds: a description refused before the seal is compared never reaches them.
    const UNSEALED: [u8; 4] = [0; 4];

    /// `descriptions_out_of_bounds_are_refused_before_compiling` (A1, A3, A4, A6 of the review; G1
    /// of the conformity): a block of push data past `PUSH_DATA_MOST_BYTES`, a mask of writing with
    /// a bit past the four channels, no sample, and a group of threads with a side past what the
    /// device reads for that side (the total of a pipeline is compared once it is made), are
    /// refused by `gpu.invalid_description`; a target of stencil, several samples, and a state of
    /// depth with a test of stencil, by `gpu.stencil_or_samples_unsupported`; all before the seal
    /// is even compared (bytes no seal holds would give `gpu.artifact_unsealed`). Fault seen
    /// failing: the stencil and the samples refused by `gpu.invalid_description`. On each path.
    #[test]
    fn descriptions_out_of_bounds_are_refused_before_compiling() {
        for (adapter, api) in paths() {
            let opened = open(adapter, &drawing_options(api)).must();
            let device = &opened.device;
            let package = VerifiedPackage::for_tests(&[([0; 32], NeedSet::default())]);
            let entry = ShaderEntry {
                artifact: SealedArtifact {
                    bytes: &UNSEALED,
                    package: &package,
                    index: 0,
                },
                function: "none",
            };
            let color = ColorTargetState {
                format: TextureFormat::Rgba8Unorm,
                blend: None,
                write_mask: WRITE_RED,
            };
            let colors = [color];
            let described = |push_bytes| RenderPipelineDesc {
                vertex: entry,
                fragment: None,
                colors: &colors,
                depth: None,
                stencil: None,
                samples: 1,
                primitive: PrimitiveKind::Triangles,
                push_bytes,
                label: "refused",
            };
            let wide = [ColorTargetState {
                write_mask: WRITE_RED | (WRITE_ALPHA << 1),
                ..color
            }];
            /// Samples per pixel the boundary does not make yet.
            const SEVERAL_SAMPLES: u8 = 4;
            for made in [
                described(PUSH_DATA_MOST_BYTES + 4),
                RenderPipelineDesc {
                    colors: &wide,
                    ..described(0)
                },
                RenderPipelineDesc {
                    samples: 0,
                    ..described(0)
                },
            ] {
                assert_eq!(
                    device.create_render_pipeline(&made).err(),
                    Some(BridgeError::InvalidDescription),
                    "{api:?}: {made:?}"
                );
            }
            for unmade in [
                RenderPipelineDesc {
                    stencil: Some(TextureFormat::Depth32Float),
                    ..described(0)
                },
                RenderPipelineDesc {
                    samples: SEVERAL_SAMPLES,
                    ..described(0)
                },
            ] {
                assert_eq!(
                    device.create_render_pipeline(&unmade).err(),
                    Some(BridgeError::StencilOrSamplesUnsupported),
                    "{api:?}: {unmade:?}"
                );
            }
            assert_eq!(
                device.create_render_pipeline(&described(0)).err(),
                Some(BridgeError::ArtifactUnsealed),
                "{api:?}: a description in bounds reaches the seal"
            );
            let side = u32::try_from(device.native().maxThreadsPerThreadgroup().width).must();
            let made = device.create_compute_pipeline(&ComputePipelineDesc {
                kernel: entry,
                group_size: [side + 1, 1, 1],
                push_bytes: 0,
                label: "refused",
            });
            assert_eq!(
                made.err(),
                Some(BridgeError::InvalidDescription),
                "{api:?}: a side past the widest side the device reads"
            );
            let face = StencilFace {
                compare: CompareOp::Always,
                fail: StencilOp::Keep,
                depth_fail: StencilOp::Keep,
                pass: StencilOp::Keep,
                read_mask: u32::MAX,
                write_mask: u32::MAX,
            };
            let state = device.create_depth_stencil(&DepthStencilDesc {
                compare: CompareOp::Less,
                write: true,
                stencil: Some([face; FACES]),
            });
            assert_eq!(
                state.err(),
                Some(BridgeError::StencilOrSamplesUnsupported),
                "{api:?}: a test of stencil"
            );
        }
    }
}

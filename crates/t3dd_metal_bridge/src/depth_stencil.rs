//! The states of depth and stencil (`docs/design/gpu.md` amendment 62 line 3 (b); F16b, P44 of the
//! audit): objects of the table, made off the image, counted with the pipelines
//! (`gpu.objects.max_pipelines`), posed with a pipeline at the start of a draw
//! ([`crate::NativeBatch::set_render_pipeline`]).

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{MTLCompareFunction, MTLDepthStencilDescriptor, MTLDepthStencilState, MTLDevice};

use crate::BridgeError;
use crate::device::BridgeDevice;
use crate::memory::NativeObject;
use crate::table::NativeSlot;

/// How a value is compared with the one held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareOp {
    /// Never passes.
    Never,
    /// Passes when lower.
    Less,
    /// Passes when equal.
    Equal,
    /// Passes when lower or equal.
    LessEqual,
    /// Passes when greater.
    Greater,
    /// Passes when different.
    NotEqual,
    /// Passes when greater or equal.
    GreaterEqual,
    /// Always passes.
    Always,
}

impl CompareOp {
    fn native(self) -> MTLCompareFunction {
        match self {
            Self::Never => MTLCompareFunction::Never,
            Self::Less => MTLCompareFunction::Less,
            Self::Equal => MTLCompareFunction::Equal,
            Self::LessEqual => MTLCompareFunction::LessEqual,
            Self::Greater => MTLCompareFunction::Greater,
            Self::NotEqual => MTLCompareFunction::NotEqual,
            Self::GreaterEqual => MTLCompareFunction::GreaterEqual,
            Self::Always => MTLCompareFunction::Always,
        }
    }
}

/// What a test of stencil does to the value held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StencilOp {
    /// Keeps it.
    Keep,
    /// Writes zero.
    Zero,
    /// Writes the reference.
    Replace,
    /// Adds one, up to the largest value.
    IncrementClamp,
    /// Takes one, down to zero.
    DecrementClamp,
    /// Inverts its bits.
    Invert,
    /// Adds one, wrapping.
    IncrementWrap,
    /// Takes one, wrapping.
    DecrementWrap,
}

/// The test of stencil of one face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StencilFace {
    /// The comparison with the reference.
    pub compare: CompareOp,
    /// What a failed test of stencil does.
    pub fail: StencilOp,
    /// What a passed test of stencil and a failed test of depth do.
    pub depth_fail: StencilOp,
    /// What two passed tests do.
    pub pass: StencilOp,
    /// The bits read.
    pub read_mask: u32,
    /// The bits written.
    pub write_mask: u32,
}

/// Fixed (structure): the faces a test of stencil is given for: the front, then the back.
pub const FACES: usize = 2;

/// A state of depth and stencil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DepthStencilDesc {
    /// The test of depth; `Always` without writing turns it off.
    pub compare: CompareOp,
    /// Whether the depth that passes is written.
    pub write: bool,
    /// The tests of stencil of the front and back faces, if any: refused at the making
    /// (`gpu.stencil_or_samples_unsupported`) while no format the boundary takes has stencil.
    pub stencil: Option<[StencilFace; FACES]>,
}

impl DepthStencilDesc {
    /// Whether the state reads or writes a target of depth: a pass without one refuses it.
    pub(crate) fn uses_depth(&self) -> bool {
        self.write || self.compare != CompareOp::Always
    }
}

/// A state made, with what its pose is compared with.
#[derive(Debug)]
pub(crate) struct DepthStencilObject {
    pub(crate) native: Retained<ProtocolObject<dyn MTLDepthStencilState>>,
    /// Its description.
    pub(crate) desc: DepthStencilDesc,
}

/// Makes the native state of `desc`. Off the image.
fn new_state(
    device: &ProtocolObject<dyn MTLDevice>,
    desc: &DepthStencilDesc,
) -> Result<Retained<ProtocolObject<dyn MTLDepthStencilState>>, BridgeError> {
    let native = MTLDepthStencilDescriptor::new();
    native.setDepthCompareFunction(desc.compare.native());
    native.setDepthWriteEnabled(desc.write);
    device
        .newDepthStencilStateWithDescriptor(&native)
        .ok_or(BridgeError::NativeRefused)
}

impl BridgeDevice {
    /// Makes a state of depth and stencil (amendment 62 line 3 (b)): an object of the table,
    /// counted with the pipelines (`gpu.table_full` past `gpu.objects.max_pipelines`), given back
    /// in one step once retired. Off the image, on a worker of service; what Metal gives to be
    /// released later goes in the pool of the call (P181). A test of stencil is refused
    /// (`gpu.stencil_or_samples_unsupported`) while no format the boundary takes has stencil: it
    /// could never be posed.
    pub fn create_depth_stencil(&self, desc: &DepthStencilDesc) -> Result<NativeSlot, BridgeError> {
        if desc.stencil.is_some() {
            return Err(BridgeError::StencilOrSamplesUnsupported);
        }
        self.publish_pipeline(|| {
            Ok(NativeObject::DepthStencil(DepthStencilObject {
                native: new_state(self.native(), desc)?,
                desc: *desc,
            }))
        })
    }
}

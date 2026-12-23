//! The states of depth and stencil (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3 (b); F16b, P44 of the
//! audit): objects of the table, made off the image, counted with the pipelines
//! (`gpu.objects.max_pipelines`), posed with a pipeline at the start of a draw
//! ([`crate::NativeBatch::set_render_pipeline`]).

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{MTLCompareFunction, MTLDepthStencilDescriptor, MTLDepthStencilState, MTLDevice};

// The comparisons and the actions of a stencil are the words of the layer (`t3dd_gpu_words`,
// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4), turned into their native value at the making.
pub use t3dd_gpu_words::{CompareOp, StencilOp};

use crate::BridgeError;
use crate::device::BridgeDevice;
use crate::memory::NativeObject;
use crate::table::NativeSlot;

/// The native comparison of `op`.
fn native_compare(op: CompareOp) -> MTLCompareFunction {
    match op {
        CompareOp::Never => MTLCompareFunction::Never,
        CompareOp::Less => MTLCompareFunction::Less,
        CompareOp::Equal => MTLCompareFunction::Equal,
        CompareOp::LessEqual => MTLCompareFunction::LessEqual,
        CompareOp::Greater => MTLCompareFunction::Greater,
        CompareOp::NotEqual => MTLCompareFunction::NotEqual,
        CompareOp::GreaterEqual => MTLCompareFunction::GreaterEqual,
        CompareOp::Always => MTLCompareFunction::Always,
    }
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
    /// Fixed (format): the state an encoder of Metal has before any is posed, that of the defaults
    /// of `MTLDepthStencilDescriptor`: every fragment passes, nothing is written.
    pub(crate) const NO_DEPTH: Self = Self {
        compare: CompareOp::Always,
        write: false,
        stencil: None,
    };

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
pub(crate) fn new_state(
    device: &ProtocolObject<dyn MTLDevice>,
    desc: &DepthStencilDesc,
) -> Result<Retained<ProtocolObject<dyn MTLDepthStencilState>>, BridgeError> {
    let native = MTLDepthStencilDescriptor::new();
    native.setDepthCompareFunction(native_compare(desc.compare));
    native.setDepthWriteEnabled(desc.write);
    device
        .newDepthStencilStateWithDescriptor(&native)
        .ok_or(BridgeError::NativeRefused)
}

impl BridgeDevice {
    /// Makes a state of depth and stencil (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3 (b)): an object of the table,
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

//! The compilation of the contributions of an output into a form (§3.7, §3.8): a pure function of
//! what it receives, off the image, which allocates freely. Each step lives in its own module and
//! is tried alone.
//!
//! 1. gather the contributions, by rank then by declaration (`graph`);
//! 2. the edges of data, by intervals of levels and layers (`graph`);
//! 3. the culling of what reaches no root, said (`graph`);
//! 4. the groups of skip of the optional passes (`graph`);
//! 5. the queues: every pass on the main queue until the measured policy says otherwise;
//! 6. the order, by memory or as declared, with the anchors (`order`);
//! 8. the lives of the transients, and 9. their placement in the arena (`memory`);
//! 10. the cuts at each boundary, for the API of the device (`cuts`), right whichever passes an
//!     image leaves out (`skips`);
//! 11. the plan of recording (`form`).
//!
//! Step 7, the fused chains, belongs to the lot `graphe-tuiles`: without it no chain is formed,
//! a correct form.

pub(crate) mod cuts;
pub(crate) mod form;
pub(crate) mod graph;
pub(crate) mod memory;
pub(crate) mod order;
pub(crate) mod replay;
pub(crate) mod skips;

#[cfg(test)]
mod tests;

/// Fixed (structure): the two bounds of an interval, its first and the one past its last; the two
/// sides of a cut, before and after.
pub(crate) const BOUNDS: usize = 2;

/// The rank `value` as an index of a table: every table of the compilation is bounded by
/// `render_graph.limits.*`, far under `usize::MAX`, the index past every table.
pub(crate) fn to_index(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// The index `value` as a rank: every table of the compilation is bounded by
/// `render_graph.limits.*`, far under `u32::MAX`.
pub(crate) fn rank(value: usize) -> u32 {
    t3dd_base::saturated_u32(value)
}

use t3dd_gpu::{ApiFamily, TextureFormat, TextureUsage};

pub use form::{CompiledRenderGraph, PassSummary};
pub use t3dd_gpu::Footprint;

use crate::declare::PassSet;
use crate::error::RenderGraphError;
use crate::policy::ArenaScope;

/// The order the compilation gives the passes (`render_graph.order`, §3.8).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OrderMode {
    /// The pass that lowers the live memory most first, then the fewest cuts, then the order of
    /// declaration.
    Memory,
    /// The order of declaration, the anchors kept: the order of reference of the tests.
    Declared,
}

/// The cuts at the boundaries of passes (`render_graph.cuts.mode` once resolved by the measured
/// policy, §3.11).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CutsMode {
    /// The stages and accesses each boundary needs, the stage that reads said by the use.
    Precise,
    /// One cut « everything before everything » at every boundary.
    Coarse,
}

/// How the transients of a device are grouped in heaps: the classes its API asks (§3.10).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HeapClasses {
    /// One class: every resource in one heap.
    One,
    /// Three classes: buffers, targets, other textures (Direct3D 12 at tier 1).
    ByKind,
}

impl HeapClasses {
    /// The classes the API of `api` asks: by kind under Direct3D 12, whose first tier asks them
    /// and is always right on the second; one elsewhere.
    pub(crate) const fn of(api: ApiFamily) -> Self {
        match api {
            ApiFamily::D3d12 => Self::ByKind,
            ApiFamily::Metal | ApiFamily::Vulkan | ApiFamily::Console | ApiFamily::WebGpu => {
                Self::One
            }
        }
    }
}

/// A resource of the graph as the device sizes it: what a footprint is asked for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ResourceShape {
    /// A texture.
    Texture {
        /// Width and height, at the capacity of the form.
        extent: [u32; t3dd_gpu::EXTENT_AXES],
        /// Levels of detail.
        mips: u32,
        /// Layers.
        layers: u32,
        /// Samples per texel.
        samples: u32,
        /// Format.
        format: TextureFormat,
        /// Uses, from the uses its passes declare.
        usage: TextureUsage,
    },
    /// A buffer of that many bytes.
    Buffer {
        /// Its bytes.
        bytes: u64,
    },
}

/// What gives the footprint of a resource on the device of an output: the device itself, asked by
/// the compilation off the image, a table in the tests.
pub trait FootprintSource {
    /// The footprint of `shape`.
    ///
    /// # Errors
    ///
    /// `render_graph.device_ended` once the gate of the device is closed;
    /// `render_graph.footprint_refused`, or the code of the card alone, which the compilation gives
    /// the name of the resource, for a description the card refuses.
    fn footprint(&self, shape: &ResourceShape) -> Result<Footprint, RenderGraphError>;
}

/// What the compilation of a form reads besides the contributions.
#[derive(Clone, Copy, Debug)]
pub struct CompileInput {
    /// The API of the device.
    pub api: ApiFamily,
    /// The order of the passes.
    pub order: OrderMode,
    /// The cuts.
    pub cuts: CutsMode,
    /// Whether the transients share memory (`render_graph.alias.mode`, resolved).
    pub alias: bool,
    /// The scope of the arena of the transients (`render_graph.arena.scope`, resolved): the
    /// arena of the device, shared by every output and every image in flight, or one arena per
    /// region of the upload ring for the output, whose transients no other image touches.
    pub arena: ArenaScope,
    /// The capacity of extent of the output: the largest extent the form accepts.
    pub capacity: [u32; t3dd_gpu::EXTENT_AXES],
    /// The images in flight: the cases of a varying import.
    pub images_in_flight: u32,
    /// The regions of the upload ring of the device: the cases of an arena per image in flight.
    /// An image takes the case of the region the device gave it (`claim_image_cases`), which it
    /// gives only once the image before on it ended, every output of the device together: no
    /// image waits at its entry for another, however many outputs share the device.
    pub regions: u32,
    /// The budget of memory of the device, in bytes.
    pub budget_bytes: u64,
    /// `render_graph.memory.warn_permille`.
    pub warn_permille: u32,
    /// `render_graph.limits.passes`.
    pub limit_passes: u32,
    /// `render_graph.limits.resources`.
    pub limit_resources: u32,
    /// The most units a pass of items is cut into: the participants of the machine, read.
    pub max_units: u32,
    /// The alignment of an image block in the slice of the image: the step the card reads a
    /// block of constants at.
    pub block_align: u64,
}

/// Steps 1 to 4: the graph of `sets` under `limits`, of passes then of resources, and the groups of
/// skip of its optional passes.
fn linked(
    sets: &[&PassSet],
    limits: (u32, u32),
) -> Result<(graph::Graph, Vec<Vec<u32>>), RenderGraphError> {
    let mut graph = graph::Graph::gather(sets, limits)?;
    graph.find_edges()?;
    graph.cull();
    let groups = graph.skip_groups()?;
    Ok((graph, groups))
}

/// Whether the passes of `set` hold together without any other contribution: the steps 1 to 4 and 6 of
/// the compilation, what no size and no device changes. Its order by memory refuses what this one
/// refuses: only a cycle does.
pub(crate) fn check_alone(set: &PassSet) -> Result<(), RenderGraphError> {
    let (graph, _) = linked(&[set], (u32::MAX, u32::MAX))?;
    order::order(&graph, &memory::Sizes::default(), OrderMode::Declared).map(drop)
}

/// Compiles the contributions `sets` of an output into a form, sizing its resources by
/// `footprints`.
///
/// # Errors
///
/// The first refusal of a step: a cycle, a read before a write, an import that contradicts its
/// first pass, an export never written, an optional pass without a fallback, a first use of a
/// shared resource that reads it, a resource whose footprint is refused, a device that ended, a
/// memory past the budget, a graph past the limits.
pub fn compile(
    sets: &[PassSet],
    input: &CompileInput,
    footprints: &dyn FootprintSource,
) -> Result<CompiledRenderGraph, RenderGraphError> {
    let declared: Vec<&PassSet> = sets.iter().collect();
    let limits = (input.limit_passes, input.limit_resources);
    let (mut graph, groups) = linked(&declared, limits)?;
    let sizes = memory::footprints(&graph, input, footprints)?;
    let order = order::order(&graph, &sizes, input.order)?;
    graph.settle_kept(&order);
    let lives = memory::lives(&graph, &order);
    let placement = memory::place(&graph, &lives, &sizes, input)?;
    let cuts = cuts::cuts(
        &graph,
        &order,
        &skips::Skips::of(&graph, &groups, &order),
        &placement,
        input,
    )?;
    let mut form = form::CompiledRenderGraph::assemble(
        form::Steps {
            graph,
            order,
            groups,
            lives,
            sizes,
            placement,
            cuts,
        },
        input,
    );
    form.ends = form::ends_of(sets);
    Ok(form)
}

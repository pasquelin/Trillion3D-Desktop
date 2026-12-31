//! Steps 8 and 9 of the compilation (§3.8, §3.10): the lives of the transients in the order
//! found, and their placement in the arena of the device.
//!
//! The placement takes the transients from the largest to the smallest; each takes, among the
//! aligned holes the transients already placed whose lives meet its own leave, the smallest hole
//! that holds it, else the place above the highest (« greedy by size », Pisarchyk and Lee,
//! *Efficient Memory Management for Deep Neural Net Inference*, arXiv 2001.03288, 2020: up to 11 %
//! less memory than the state of the art they compared). An exact placement (MiniMalloc, Google,
//! ASPLOS 2023) is a tool of the bench only, which measures the gap to it. The lower bound, the
//! sum of the sizes live at the worst pass of the order found, is published beside the arena: the
//! floor of a placement of that order, never the optimum over every order.

use t3dd_base::{NameKey, PERMILLE};
use t3dd_gpu::TextureUsage;

use crate::compile::graph::{Graph, GraphResource, ResourceRole};
use crate::compile::order::Order;
use crate::compile::{
    BOUNDS, CompileInput, Footprint, FootprintSource, HeapClasses, ResourceShape, rank, to_index,
};
use crate::declare::{DeclaredTextureDesc, Extent, ResourceOrigin};
use crate::error::RenderGraphError;

/// Fixed (structure): the classes of heaps an API may ask, Direct3D 12 at tier 1 asking three
/// (buffers, targets, other textures).
pub(crate) const CLASSES: usize = 3;

/// Fixed (structure): the class of the buffers, the one class of an API that asks one.
const CLASS_BUFFERS: u8 = 0;
/// Fixed (structure): the class of the targets, under three classes.
const CLASS_TARGETS: u8 = 1;
/// Fixed (structure): the class of the other textures, under three classes.
const CLASS_TEXTURES: u8 = 2;

/// The shape and the footprint of each resource of the graph sized here (graph textures and
/// buffers, histories); `None` for an import, and no footprint for a transient the form does not
/// make. The uses of the card of every resource, imports included.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sizes {
    pub(crate) usages: Vec<TextureUsage>,
    pub(crate) shapes: Vec<Option<ResourceShape>>,
    pub(crate) footprints: Vec<Option<Footprint>>,
}

impl Sizes {
    /// The bytes of `resource`, 0 when it is not sized here.
    pub(crate) fn bytes(&self, resource: u32) -> u64 {
        self.footprint(resource)
            .map_or(0, |footprint| footprint.bytes)
    }

    /// The footprint of `resource`.
    pub(crate) fn footprint(&self, resource: u32) -> Option<Footprint> {
        self.footprints
            .get(usize::try_from(resource).ok()?)
            .copied()
            .flatten()
    }
}

/// The extent of `desc` at the capacity `capacity`: a fraction of it rounded up, at least one
/// texel a side.
pub(crate) fn extent_at(
    desc: &DeclaredTextureDesc,
    capacity: [u32; t3dd_gpu::EXTENT_AXES],
) -> [u32; t3dd_gpu::EXTENT_AXES] {
    match desc.extent {
        Extent::Explicit(extent) => extent,
        Extent::OutputScaled { permille } => capacity.map(|side| {
            let scaled = (u64::from(side) * u64::from(permille)).div_ceil(PERMILLE);
            t3dd_base::saturated_u32_of(scaled).max(1)
        }),
    }
}

/// The uses of the card each resource needs, from the uses its passes declare, the use it
/// leaves with, the copies made of it outside, and for a history the uses of both of its layers, which are the same objects
/// turned from one image to the next: one pass over the uses. An import, made by others for what
/// is done to it, takes the uses of the passes alive only.
fn card_usages(graph: &Graph) -> Vec<TextureUsage> {
    let mut usages: Vec<TextureUsage> = graph
        .resources
        .iter()
        .map(|resource| {
            let leaves = resource
                .leave
                .map_or(TextureUsage::NONE, crate::declare::Use::card_usage);
            if resource.copied {
                leaves.with(crate::declare::Use::CopySource.card_usage())
            } else {
                leaves
            }
        })
        .collect();
    for pass in &graph.passes {
        for used in graph.uses.get(pass.uses.clone()).unwrap_or_default() {
            let imported = graph.resource(used.resource).is_some_and(|resource| {
                matches!(
                    resource.origin,
                    ResourceOrigin::ImportedTexture(_) | ResourceOrigin::ImportedBuffer(_)
                )
            });
            if (pass.alive || !imported)
                && let Some(usage) = usages.get_mut(to_index(used.resource))
            {
                *usage = usage.with(used.kind.card_usage());
            }
        }
    }
    for resource in 0..graph.resources.len() {
        let resource = rank(resource);
        if let Some(twin) = graph.twin_of(resource) {
            let both = [resource, twin]
                .iter()
                .filter_map(|&one| usages.get(to_index(one)).copied())
                .fold(TextureUsage::NONE, TextureUsage::with);
            for one in [resource, twin] {
                if let Some(usage) = usages.get_mut(to_index(one)) {
                    *usage = both;
                }
            }
        }
    }
    usages
}

/// Whether each resource is touched by a pass alive: a transient none touches is never made.
fn touched_alive(graph: &Graph) -> Vec<bool> {
    let mut touched = vec![false; graph.resources.len()];
    let alive = graph.passes.iter().filter(|pass| pass.alive);
    for used in alive.flat_map(|pass| graph.uses.get(pass.uses.clone()).unwrap_or_default()) {
        if let Some(touched) = touched.get_mut(to_index(used.resource)) {
            *touched = true;
        }
    }
    touched
}

/// The footprint of `shape`, the shape of the resource `resource`, asked of `source`: a refusal of
/// the card names the resource.
fn asked(
    source: &dyn FootprintSource,
    shape: &ResourceShape,
    resource: NameKey,
) -> Result<Footprint, RenderGraphError> {
    source.footprint(shape).map_err(|error| match error {
        RenderGraphError::Refused { code } => RenderGraphError::FootprintRefused { resource, code },
        other => other,
    })
}

/// The shapes and the footprints of the resources of `graph`, sized at the capacity of `input`
/// by `source`, asked once per resource the form makes: a transient no pass alive touches is
/// not made, and weighs nothing.
///
/// # Errors
///
/// The refusal of `source`: `render_graph.device_ended`, or `render_graph.footprint_refused`,
/// which names the resource.
pub(crate) fn footprints(
    graph: &Graph,
    input: &CompileInput,
    source: &dyn FootprintSource,
) -> Result<Sizes, RenderGraphError> {
    let mut sizes = Sizes::default();
    let usages = card_usages(graph);
    let touched = touched_alive(graph);
    for ((resource, &usage), touched) in graph.resources.iter().zip(&usages).zip(touched) {
        let texture = |desc: &DeclaredTextureDesc| ResourceShape::Texture {
            extent: extent_at(desc, input.capacity),
            mips: desc.mips.max(1),
            layers: desc.layers.max(1),
            samples: desc.samples.max(1),
            format: desc.format,
            usage,
        };
        let shape = match &resource.origin {
            ResourceOrigin::Texture(desc) | ResourceOrigin::HistoryCurrent(desc, _) => {
                Some(texture(desc))
            }
            ResourceOrigin::Buffer(desc) => Some(ResourceShape::Buffer { bytes: desc.bytes }),
            ResourceOrigin::HistoryPrevious(..)
            | ResourceOrigin::ImportedTexture(_)
            | ResourceOrigin::ImportedBuffer(_) => None,
        };
        let made = touched || resource.role != ResourceRole::Transient;
        let footprint = shape
            .filter(|_| made)
            .map(|shape| asked(source, &shape, resource.name))
            .transpose()?;
        sizes.footprints.push(footprint);
        sizes.shapes.push(shape);
    }
    sizes.usages = usages;
    Ok(sizes)
}

/// The first and the last position in the order of each transient its passes alive touch.
pub(crate) type Lives = Vec<Option<[u32; BOUNDS]>>;

/// The first and the last position in `order` of each resource `kept` keeps, in one pass over
/// the uses; `None` for the others and for those no pass of the order touches.
pub(crate) fn spans(graph: &Graph, order: &Order, kept: impl Fn(&GraphResource) -> bool) -> Lives {
    let mut spans: Lives = vec![None; graph.resources.len()];
    for (position, &pass) in order.iter().enumerate() {
        let position = rank(position);
        for used in graph.uses_of(pass) {
            if !graph.resource(used.resource).is_some_and(&kept) {
                continue;
            }
            if let Some(span) = spans.get_mut(to_index(used.resource)) {
                // The order is walked forward: the first position is the one met first.
                span.get_or_insert([position, position])[1] = position;
            }
        }
    }
    spans
}

/// Step 8: the life of each transient, first and last position in `order`.
pub(crate) fn lives(graph: &Graph, order: &Order) -> Lives {
    spans(graph, order, |resource| {
        resource.role == ResourceRole::Transient
    })
}

/// Where a transient lives in the arena.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Placed {
    /// Its class of heap.
    pub(crate) class: u8,
    /// Its offset in the heap of its class.
    pub(crate) offset: u64,
    /// Its bytes.
    pub(crate) bytes: u64,
}

impl Placed {
    /// The byte past its last.
    pub(crate) const fn end(self) -> u64 {
        self.offset.saturating_add(self.bytes)
    }

    /// Whether it holds every byte of `other`, in the same heap.
    pub(crate) const fn covers(self, other: Self) -> bool {
        self.class == other.class && self.offset <= other.offset && other.end() <= self.end()
    }

    /// Whether the two share a byte of a heap.
    pub(crate) const fn overlaps(self, other: Self) -> bool {
        self.class == other.class && self.offset < other.end() && other.offset < self.end()
    }
}

/// The placement of the transients of a form, and what the memory of the form weighs.
#[derive(Clone, Debug, Default)]
pub(crate) struct Placement {
    /// Where each transient lives, by resource; `None` for every other resource.
    pub(crate) slots: Vec<Option<Placed>>,
    /// The bytes of the heap of each class.
    pub(crate) arena: [u64; CLASSES],
    /// The sum of the sizes live at the worst pass of the order: no placement of that order goes
    /// under it; another order may.
    pub(crate) lower_bound: u64,
    /// The sum of the sizes of the transients, as if none shared.
    pub(crate) sum: u64,
    /// The bytes of the kept resources of the output (exports, outputs kept, layers of the
    /// histories), each at its own place.
    pub(crate) kept: u64,
    /// Whether the memory passes `render_graph.memory.warn_permille` of the budget.
    pub(crate) warns: bool,
}

/// The class of heap of the resource `resource` under `classes`.
fn class_of(classes: HeapClasses, shape: Option<&ResourceShape>) -> u8 {
    match (classes, shape) {
        (HeapClasses::One, _)
        | (HeapClasses::ByKind, None | Some(ResourceShape::Buffer { .. })) => CLASS_BUFFERS,
        (HeapClasses::ByKind, Some(ResourceShape::Texture { usage, .. })) => {
            if usage.contains(TextureUsage::RENDER_TARGET) {
                CLASS_TARGETS
            } else {
                CLASS_TEXTURES
            }
        }
    }
}

/// `value` rounded up to a multiple of `align`, a power of two; `value` for an alignment of 0.
pub(crate) const fn align_up(value: u64, align: u64) -> u64 {
    if align <= 1 {
        value
    } else {
        value.div_ceil(align).saturating_mul(align)
    }
}

/// Whether the two lives share a position.
pub(crate) const fn meet(one: [u32; BOUNDS], other: [u32; BOUNDS]) -> bool {
    one[0] <= other[1] && other[0] <= one[1]
}

/// Step 9: places the transients of `graph`, of lives `lives` and sizes `sizes`, under `input`.
///
/// # Errors
///
/// `render_graph.memory_over_budget` when the arenas, one per region of the upload ring for an
/// arena per image in flight, and the kept resources pass the budget of the device.
pub(crate) fn place(
    graph: &Graph,
    lives: &Lives,
    sizes: &Sizes,
    input: &CompileInput,
) -> Result<Placement, RenderGraphError> {
    let classes = HeapClasses::of(input.api);
    let mut placement = Placement {
        slots: vec![None; graph.resources.len()],
        ..Placement::default()
    };
    let mut items: Vec<(u32, [u32; BOUNDS], Footprint, u8)> = Vec::new();
    for (index, resource) in graph.resources.iter().enumerate() {
        let rank = rank(index);
        let Some(footprint) = sizes.footprint(rank) else {
            continue;
        };
        match resource.role {
            ResourceRole::Transient => {
                if let Some(life) = lives.get(index).copied().flatten() {
                    let shape = sizes.shapes.get(index).and_then(Option::as_ref);
                    items.push((rank, life, footprint, class_of(classes, shape)));
                }
            }
            ResourceRole::Kept => {
                placement.kept = placement.kept.saturating_add(footprint.bytes);
            }
            ResourceRole::HistoryCurrent => {
                let layers = match resource.origin {
                    ResourceOrigin::HistoryCurrent(_, layers) => u64::from(layers),
                    _ => 1,
                };
                placement.kept = placement
                    .kept
                    .saturating_add(footprint.bytes.saturating_mul(layers));
            }
            ResourceRole::Imported | ResourceRole::HistoryPrevious => {}
        }
    }
    // The largest first; equal sizes by their first position, then their rank: deterministic.
    items.sort_by_key(|&(rank, life, footprint, _)| {
        (core::cmp::Reverse(footprint.bytes), life[0], rank)
    });
    let mut placed: Vec<([u32; BOUNDS], Placed)> = Vec::with_capacity(items.len());
    let mut busy: Vec<Placed> = Vec::with_capacity(items.len());
    for &(rank, life, footprint, class) in &items {
        placement.sum = placement.sum.saturating_add(footprint.bytes);
        let offset = if input.alias {
            smallest_hole(&placed, life, footprint, class, &mut busy)
        } else {
            // Without aliasing, above the top of its class so far: the arena of the class.
            align_up(
                placement
                    .arena
                    .get(usize::from(class))
                    .copied()
                    .unwrap_or(0),
                footprint.align,
            )
        };
        let at = Placed {
            class,
            offset,
            bytes: footprint.bytes,
        };
        placed.push((life, at));
        if let Some(slot) = placement.slots.get_mut(to_index(rank)) {
            *slot = Some(at);
        }
        if let Some(arena) = placement.arena.get_mut(usize::from(class)) {
            *arena = (*arena).max(at.end());
        }
    }
    // The worst pass by one sweep over the positions: each life adds its bytes at its first
    // position and takes them back past its last (a difference array, O(T + P) rather than a sum
    // per position; the sweep of « Restaurant Customers », usaco.guide/solutions/cses-1619).
    let positions = lives
        .iter()
        .flatten()
        .map(|life| life[1])
        .max()
        .map_or(0, |last| to_index(last).saturating_add(1));
    let mut deltas = vec![0i128; positions.saturating_add(1)];
    for (life, at) in &placed {
        let bytes = i128::from(at.bytes);
        if let Some(delta) = deltas.get_mut(to_index(life[0])) {
            *delta += bytes;
        }
        if let Some(delta) = deltas.get_mut(to_index(life[1]).saturating_add(1)) {
            *delta -= bytes;
        }
    }
    let mut live = 0i128;
    let mut worst = 0i128;
    for delta in deltas.iter().take(positions) {
        live += delta;
        worst = worst.max(live);
    }
    placement.lower_bound = u64::try_from(worst).unwrap_or(u64::MAX);
    // One arena per region of the upload ring for an arena per image in flight: each counts.
    let cases = u64::from(crate::compile::form::arena_cases(input));
    let total = placement
        .arena
        .iter()
        .fold(placement.kept, |total, &bytes| {
            total.saturating_add(bytes.saturating_mul(cases))
        });
    if total > input.budget_bytes {
        return Err(RenderGraphError::MemoryOverBudget { bytes: total });
    }
    placement.warns = u128::from(total) * u128::from(PERMILLE)
        > u128::from(input.budget_bytes) * u128::from(input.warn_permille);
    Ok(placement)
}

/// The offset of a transient of `life` and `footprint` in the class `class`, among `placed`: the
/// smallest aligned hole that holds it between the transients whose lives meet its own, else the
/// place above the highest of them. `busy` is a scratch list, reused from one transient to the
/// next.
fn smallest_hole(
    placed: &[([u32; BOUNDS], Placed)],
    life: [u32; BOUNDS],
    footprint: Footprint,
    class: u8,
    busy: &mut Vec<Placed>,
) -> u64 {
    busy.clear();
    busy.extend(
        placed
            .iter()
            .filter(|(other, at)| at.class == class && meet(*other, life))
            .map(|(_, at)| *at),
    );
    busy.sort_unstable_by_key(|at| at.offset);
    let mut cursor = 0u64;
    let mut best: Option<(u64, u64)> = None;
    for at in busy.iter() {
        let start = align_up(cursor, footprint.align);
        if start.saturating_add(footprint.bytes) <= at.offset {
            let hole = at.offset - cursor;
            if best.is_none_or(|(size, _)| hole < size) {
                best = Some((hole, start));
            }
        }
        cursor = cursor.max(at.end());
    }
    best.map_or_else(|| align_up(cursor, footprint.align), |(_, start)| start)
}

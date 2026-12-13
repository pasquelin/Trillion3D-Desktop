//! Step 10 of the compilation (§3.11): the cuts at each boundary of pass, on the side of the pass
//! that waits, computed once for the API of the device. At the image, the recorder poses the list
//! of its boundary: no state is tracked per resource on the path of an image (T-GPU-9).
//!
//! - one `Stages` cut per boundary, the union of the stages and accesses the pass waits for, the
//!   stage that reads said by its use (`precise`), or one cut « everything before everything »
//!   at every boundary (`coarse`): which one wins is the measured policy of the card (*Blade*,
//!   arXiv 2607.26506, 2026: a third of the time of the card won on two discrete cards, 42 % lost
//!   on an integrated one);
//! - `Layout` for each range of a texture whose layout changes, under Direct3D 12, Vulkan and a
//!   console only: under Metal and WebGPU none is made (EX-12);
//! - `Alias` at the first pass of each transient, naming the occupant of its range before it, or
//!   none (« everything before »): the arena is shared by every image of the device (§3.10);
//! - `Discard` at the entry of a transient whose first pass writes it in part and reads nothing
//!   of it, and at the exit of its last pass where the API draws something from it.
//!
//! The leave of an import, an export or a history: its last pass closes with the cuts towards
//! the use it leaves with.

use t3dd_gpu::{AccessMask, ApiFamily, Layout, StageMask, SubresourceRange};

use crate::compile::graph::{Graph, Interval, ResourceRole};
use crate::compile::memory::Placement;
use crate::compile::order::Order;
use crate::compile::{BOUNDS, CompileInput, CutsMode};
use crate::declare::{ResourceOrigin, UseAccess};
use crate::error::RenderGraphError;

/// A cut of a compiled form, its resources by their rank in the form: resolved to the handles of
/// the card at the point of service.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum FormCut {
    /// The writes of `before` visible to `after`.
    Stages {
        before: StageMask,
        after: StageMask,
        before_access: AccessMask,
        after_access: AccessMask,
    },
    /// A change of the layout of a range of a texture.
    Layout {
        resource: u32,
        range: SubresourceRange,
        from: Layout,
        to: Layout,
    },
    /// A range of the arena goes from `before` (none: everything before) to `after`.
    Alias { before: Option<u32>, after: u32 },
    /// The content of a texture no longer matters.
    Discard { resource: u32 },
}

/// The cuts of a form by position: those at the entry of each pass, those at its exit.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cuts {
    pub(crate) entry: Vec<Vec<FormCut>>,
    pub(crate) exit: Vec<Vec<FormCut>>,
}

/// Whether the API keeps layouts of images: Direct3D 12, Vulkan and the consoles do; Metal and
/// WebGPU do not, and no cut of layout is made for them (EX-12, RDG-F14).
pub(crate) const fn has_layouts(api: ApiFamily) -> bool {
    match api {
        ApiFamily::D3d12 | ApiFamily::Vulkan | ApiFamily::Console => true,
        ApiFamily::Metal | ApiFamily::WebGpu => false,
    }
}

/// Whether the API draws something from a discard at the end of a transient: a content dropped
/// under Direct3D 12, an undefined layout under Vulkan, a console alike.
const fn discards_at_exit(api: ApiFamily) -> bool {
    has_layouts(api)
}

/// The layouts of the ranges of one texture: disjoint parts, each with its layout.
#[derive(Clone, Debug)]
pub(crate) struct LayoutMap {
    parts: Vec<(Interval, Layout)>,
}

impl LayoutMap {
    /// The whole texture in `layout`.
    pub(crate) fn new(layout: Layout) -> Self {
        Self {
            parts: vec![(Interval::WHOLE, layout)],
        }
    }

    /// Sets `interval` to `layout`: the parts it took, with their layout before.
    pub(crate) fn set(&mut self, interval: Interval, layout: Layout) -> Vec<(Interval, Layout)> {
        let mut taken = Vec::new();
        let mut kept = Vec::with_capacity(self.parts.len() + 1);
        for (part, before) in self.parts.drain(..) {
            let Some(shared) = part.intersection(interval) else {
                kept.push((part, before));
                continue;
            };
            taken.push((shared, before));
            // What is left of the part around the interval: below and above its levels, then
            // before and after its layers within its levels.
            let pieces = [
                Interval {
                    mips: [part.mips[0], shared.mips[0]],
                    layers: part.layers,
                },
                Interval {
                    mips: [shared.mips[1], part.mips[1]],
                    layers: part.layers,
                },
                Interval {
                    mips: shared.mips,
                    layers: [part.layers[0], shared.layers[0]],
                },
                Interval {
                    mips: shared.mips,
                    layers: [shared.layers[1], part.layers[1]],
                },
            ];
            kept.extend(
                pieces
                    .into_iter()
                    .filter(|piece| {
                        piece.mips[0] < piece.mips[1] && piece.layers[0] < piece.layers[1]
                    })
                    .map(|piece| (piece, before)),
            );
        }
        kept.push((interval, layout));
        self.parts = kept;
        taken
    }

    /// The parts that meet `interval`, with their layout.
    pub(crate) fn within(
        &self,
        interval: Interval,
    ) -> impl Iterator<Item = (Interval, Layout)> + '_ {
        self.parts.iter().filter_map(move |(part, layout)| {
            part.intersection(interval).map(|shared| (shared, *layout))
        })
    }
}

/// A past access to a resource, as the cuts read it.
#[derive(Clone, Copy, Debug)]
struct Past {
    position: u32,
    interval: Interval,
    access: UseAccess,
}

/// The levels and layers of a resource of `graph`, for the ranges of its cuts: those of its
/// description; one each for an import, whose description the graph does not hold.
pub(crate) fn levels_of(graph: &Graph, resource: u32) -> (u32, u32) {
    match graph.resource(resource).map(|resource| &resource.origin) {
        Some(
            ResourceOrigin::Texture(desc)
            | ResourceOrigin::HistoryCurrent(desc, _)
            | ResourceOrigin::HistoryPrevious(desc, _),
        ) => (desc.mips.max(1), desc.layers.max(1)),
        _ => (1, 1),
    }
}

/// How a resource enters each image: what touched it last, before the image.
pub(crate) fn entering(graph: &Graph, resource: u32) -> UseAccess {
    let Some(entry) = graph.resource(resource) else {
        return crate::declare::Use::Undefined.access();
    };
    match entry.role {
        // Made outside, by the use it enters with.
        ResourceRole::Imported => UseAccess {
            writes: true,
            ..entry.enter.access()
        },
        // Written at the image before, then read by its leave.
        ResourceRole::HistoryPrevious => UseAccess {
            writes: true,
            ..entry.leave.unwrap_or(entry.enter).access()
        },
        // Read outside by its leave since the image before.
        ResourceRole::Kept | ResourceRole::HistoryCurrent => entry
            .leave
            .unwrap_or(crate::declare::Use::Undefined)
            .access(),
        ResourceRole::Transient => crate::declare::Use::Undefined.access(),
    }
}

/// Step 10: the cuts of `graph` in `order`, its transients placed by `placement`, under `input`.
///
/// # Errors
///
/// `render_graph.alias_without_cut` should a first occupant be left without its cut of alias: a
/// fault of the compilation itself, refused rather than run.
pub(crate) fn cuts(
    graph: &Graph,
    order: &Order,
    placement: &Placement,
    input: &CompileInput,
) -> Result<Cuts, RenderGraphError> {
    let layouts = has_layouts(input.api);
    let mut cuts = Cuts {
        entry: vec![Vec::new(); order.len()],
        exit: vec![Vec::new(); order.len()],
    };
    let resources = graph.resources.len();
    let mut pasts: Vec<Vec<Past>> = vec![Vec::new(); resources];
    let mut maps: Vec<Option<LayoutMap>> = (0..resources)
        .map(|resource| {
            let resource = t3dd_base::noise::saturated_u32(resource);
            let texture = graph
                .resource(resource)
                .is_some_and(|entry| entry.origin.is_texture());
            (layouts && texture).then(|| LayoutMap::new(entering(graph, resource).layout))
        })
        .collect();
    for (resource, list) in pasts.iter_mut().enumerate() {
        let resource = t3dd_base::noise::saturated_u32(resource);
        let access = entering(graph, resource);
        if access.writes || access.reads {
            list.push(Past {
                position: u32::MAX,
                interval: Interval::WHOLE,
                access,
            });
        }
    }
    let first_of = |resource: u32| -> Option<u32> {
        placement
            .slots
            .get(usize::try_from(resource).ok()?)
            .copied()
            .flatten()?;
        order
            .iter()
            .position(|&pass| {
                graph
                    .uses_of(pass)
                    .iter()
                    .any(|used| used.resource == resource)
            })
            .map(t3dd_base::noise::saturated_u32)
    };
    let last_of = |resource: u32| -> Option<u32> {
        order
            .iter()
            .rposition(|&pass| {
                graph
                    .uses_of(pass)
                    .iter()
                    .any(|used| used.resource == resource)
            })
            .map(t3dd_base::noise::saturated_u32)
    };
    for (position, &pass) in order.iter().enumerate() {
        let here = t3dd_base::noise::saturated_u32(position);
        let mut stages = [StageMask::NONE; BOUNDS];
        let mut accesses = [AccessMask::NONE; BOUNDS];
        let mut entry: Vec<FormCut> = Vec::new();
        let uses = graph.uses_of(pass);
        for used in uses {
            let index = usize::try_from(used.resource).unwrap_or(usize::MAX);
            // The first pass of a transient: its range of the arena changes of occupant.
            if first_of(used.resource) == Some(here)
                && !entry.iter().any(
                    |cut| matches!(cut, FormCut::Alias { after, .. } if *after == used.resource),
                )
            {
                entry.push(FormCut::Alias {
                    before: occupant_before(graph, order, placement, used.resource, here),
                    after: used.resource,
                });
                let first_uses = uses.iter().filter(|other| other.resource == used.resource);
                let whole = first_uses.clone().any(|other| other.access.whole);
                let reads = first_uses.clone().any(|other| other.access.reads);
                if !whole && !reads {
                    entry.push(FormCut::Discard {
                        resource: used.resource,
                    });
                }
            }
            if let Some(list) = pasts.get(index) {
                for past in list.iter().rev() {
                    if past.position == here || !past.interval.overlaps(used.interval) {
                        continue;
                    }
                    if past.access.writes {
                        stages[0] = stages[0].with(past.access.stages);
                        accesses[0] = accesses[0].with(past.access.accesses);
                        stages[1] = stages[1].with(used.access.stages);
                        accesses[1] = accesses[1].with(used.access.accesses);
                    } else if used.access.writes {
                        stages[0] = stages[0].with(past.access.stages);
                        stages[1] = stages[1].with(used.access.stages);
                    }
                    if past.access.writes && past.interval.covers(used.interval) {
                        break;
                    }
                }
            }
            if let Some(Some(map)) = maps.get_mut(index) {
                let (mips, layers) = levels_of(graph, used.resource);
                for (part, from) in map.set(used.interval, used.access.layout) {
                    if from != used.access.layout {
                        entry.push(FormCut::Layout {
                            resource: used.resource,
                            range: part.range(mips, layers),
                            from,
                            to: used.access.layout,
                        });
                    }
                }
            }
        }
        for used in uses {
            if let Some(list) = pasts.get_mut(usize::try_from(used.resource).unwrap_or(usize::MAX))
            {
                list.push(Past {
                    position: here,
                    interval: used.interval,
                    access: used.access,
                });
            }
        }
        let stage_cut = match input.cuts {
            CutsMode::Precise => {
                (!stages[0].is_empty() && !stages[1].is_empty()).then_some(FormCut::Stages {
                    before: stages[0],
                    after: stages[1],
                    before_access: accesses[0],
                    after_access: accesses[1],
                })
            }
            CutsMode::Coarse => (position > 0).then_some(FormCut::Stages {
                before: StageMask::ALL,
                after: StageMask::ALL,
                before_access: AccessMask::ALL,
                after_access: AccessMask::ALL,
            }),
        };
        // The cut of stages first, then the layouts and the aliases: one write of the group.
        let list = cuts.entry.get_mut(position);
        if let Some(list) = list {
            list.extend(stage_cut);
            list.extend(entry);
        }
        // The exit of the resources whose last pass this is.
        let mut exit: Vec<FormCut> = Vec::new();
        let mut leave = [StageMask::NONE, StageMask::NONE];
        let mut leave_access = [AccessMask::NONE, AccessMask::NONE];
        let mut seen: Vec<u32> = Vec::new();
        for used in uses {
            if seen.contains(&used.resource) || last_of(used.resource) != Some(here) {
                continue;
            }
            seen.push(used.resource);
            let Some(resource) = graph.resource(used.resource) else {
                continue;
            };
            match (resource.role, resource.leave) {
                (ResourceRole::Transient, _) => {
                    let texture = resource.origin.is_texture();
                    if discards_at_exit(input.api) && texture {
                        exit.push(FormCut::Discard {
                            resource: used.resource,
                        });
                    }
                }
                (_, Some(leaves)) => {
                    let to = leaves.access();
                    let mine = uses.iter().filter(|other| other.resource == used.resource);
                    let wrote = mine.clone().any(|other| other.access.writes);
                    leave[0] = leave[0].with(
                        mine.clone()
                            .fold(StageMask::NONE, |all, other| all.with(other.access.stages)),
                    );
                    leave[1] = leave[1].with(to.stages);
                    if wrote {
                        leave_access[0] =
                            leave_access[0].with(mine.fold(AccessMask::NONE, |all, other| {
                                all.with(other.access.accesses)
                            }));
                        leave_access[1] = leave_access[1].with(to.accesses);
                    }
                    let index = usize::try_from(used.resource).unwrap_or(usize::MAX);
                    if let Some(Some(map)) = maps.get_mut(index) {
                        let (mips, layers) = levels_of(graph, used.resource);
                        for (part, from) in map.set(Interval::WHOLE, to.layout) {
                            if from != to.layout {
                                exit.push(FormCut::Layout {
                                    resource: used.resource,
                                    range: part.range(mips, layers),
                                    from,
                                    to: to.layout,
                                });
                            }
                        }
                    }
                }
                (_, None) => {}
            }
        }
        if let Some(list) = cuts.exit.get_mut(position) {
            if !leave[0].is_empty() && !leave[1].is_empty() {
                list.push(FormCut::Stages {
                    before: leave[0],
                    after: leave[1],
                    before_access: leave_access[0],
                    after_access: leave_access[1],
                });
            }
            list.extend(exit);
        }
    }
    // Every first occupant carries its cut of alias, by construction: checked, never assumed.
    for (resource, slot) in placement.slots.iter().enumerate() {
        let resource = t3dd_base::noise::saturated_u32(resource);
        if slot.is_none() {
            continue;
        }
        let carried = first_of(resource)
            .and_then(|position| cuts.entry.get(usize::try_from(position).ok()?))
            .is_some_and(|list| {
                list.iter()
                    .any(|cut| matches!(cut, FormCut::Alias { after, .. } if *after == resource))
            });
        if !carried {
            return Err(RenderGraphError::AliasWithoutCut {
                resource: graph.resource_name(resource),
            });
        }
    }
    Ok(cuts)
}

/// The transient that held the range of `resource` last before the position `first`: the one
/// whose bytes meet its own and whose life ended last before it; none, the range comes from an
/// image before.
fn occupant_before(
    graph: &Graph,
    order: &Order,
    placement: &Placement,
    resource: u32,
    first: u32,
) -> Option<u32> {
    let mine = placement
        .slots
        .get(usize::try_from(resource).ok()?)
        .copied()
        .flatten()?;
    let mut best: Option<(u32, u32)> = None;
    for (other, slot) in placement.slots.iter().enumerate() {
        let other = t3dd_base::noise::saturated_u32(other);
        let Some(at) = slot else {
            continue;
        };
        if other == resource || !at.overlaps(mine) {
            continue;
        }
        let last = order
            .iter()
            .rposition(|&pass| {
                graph
                    .uses_of(pass)
                    .iter()
                    .any(|used| used.resource == other)
            })
            .map(t3dd_base::noise::saturated_u32);
        if let Some(last) = last
            && last < first
            && best.is_none_or(|(_, before)| last > before)
        {
            best = Some((other, last));
        }
    }
    best.map(|(other, _)| other)
}

//! Steps 1 to 4 of the compilation (§3.8): gather the contributions, find the edges of data by
//! intervals of levels and layers, cull what reaches no root and say it, find the groups of skip.

use std::sync::Arc;

use t3dd_base::NameKey;
use t3dd_gpu::{PassKind, PipelineId, SubresourceRange};

use crate::compile::{BOUNDS, rank, to_index};
use crate::declare::{
    ContributionId, PassFlags, PassSet, ResourceOrigin, Use, UseAccess, UseKind, pass_kind,
};
use crate::error::RenderGraphError;
use crate::record::PassRecord;

/// Levels and layers a use touches, as one interval of each: a use of one level of a texture of
/// twelve costs one interval, never a table of the size of the texture (§3.8, step 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Interval {
    /// The first level and the level past the last.
    pub(crate) mips: [u32; BOUNDS],
    /// The first layer and the layer past the last.
    pub(crate) layers: [u32; BOUNDS],
}

impl Interval {
    /// Every level and every layer.
    pub(crate) const WHOLE: Self = Self {
        mips: [0, u32::MAX],
        layers: [0, u32::MAX],
    };

    /// The levels and layers a texture of `mips` levels and `layers` layers has.
    pub(crate) const fn real(mips: u32, layers: u32) -> Self {
        Self {
            mips: [0, mips],
            layers: [0, layers],
        }
    }

    /// The interval of `range`; the whole resource for `None`.
    pub(crate) fn of(range: Option<SubresourceRange>) -> Self {
        range.map_or(Self::WHOLE, |range| Self {
            mips: [range.first_mip, range.first_mip.saturating_add(range.mips)],
            layers: [
                range.first_layer,
                range.first_layer.saturating_add(range.layers),
            ],
        })
    }

    /// Whether the two intervals share a level of a layer.
    pub(crate) const fn overlaps(self, other: Self) -> bool {
        self.mips[0] < other.mips[1]
            && other.mips[0] < self.mips[1]
            && self.layers[0] < other.layers[1]
            && other.layers[0] < self.layers[1]
    }

    /// Whether `self` holds all of `other`.
    pub(crate) const fn covers(self, other: Self) -> bool {
        self.mips[0] <= other.mips[0]
            && other.mips[1] <= self.mips[1]
            && self.layers[0] <= other.layers[0]
            && other.layers[1] <= self.layers[1]
    }

    /// The levels and layers both hold, `None` when they share none.
    pub(crate) fn intersection(self, other: Self) -> Option<Self> {
        self.overlaps(other).then(|| Self {
            mips: [
                self.mips[0].max(other.mips[0]),
                self.mips[1].min(other.mips[1]),
            ],
            layers: [
                self.layers[0].max(other.layers[0]),
                self.layers[1].min(other.layers[1]),
            ],
        })
    }

    /// The interval as a range of a texture of `mips` levels and `layers` layers.
    pub(crate) fn range(self, mips: u32, layers: u32) -> SubresourceRange {
        let first_mip = self.mips[0].min(mips);
        let first_layer = self.layers[0].min(layers);
        SubresourceRange {
            first_mip,
            mips: self.mips[1].min(mips).saturating_sub(first_mip),
            first_layer,
            layers: self.layers[1].min(layers).saturating_sub(first_layer),
        }
    }
}

/// What a resource is to the graph.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum ResourceRole {
    /// Lives within the image: placed in the arena of the device, its memory shared.
    Transient,
    /// Survives the image, owned by the graph: an export, or what a pass keeping its output
    /// writes; placed apart, never shared.
    Kept,
    /// Enters from outside the graph.
    Imported,
    /// The layer of the image before of a history.
    HistoryPrevious,
    /// The layer of this image of a history: kept, and a root.
    HistoryCurrent,
}

impl ResourceRole {
    /// Whether a pass that writes it is a root: what it writes leaves the graph.
    pub(crate) const fn is_root(self) -> bool {
        matches!(self, Self::Kept | Self::Imported | Self::HistoryCurrent)
    }
}

/// A resource of the output.
#[derive(Clone, Debug)]
pub(crate) struct GraphResource {
    pub(crate) name: NameKey,
    pub(crate) origin: ResourceOrigin,
    pub(crate) enter: Use,
    pub(crate) leave: Option<Use>,
    /// Whether it may be copied from outside the graph too.
    pub(crate) copied: bool,
    pub(crate) role: ResourceRole,
    /// Whether it leaves the graph for a use outside it: an import, an export, a history. What a
    /// pass keeping its output writes without an export stays in the graph from one image to the
    /// next: its leave is its last use (`settle_kept`).
    pub(crate) exits: bool,
}

/// A use of a pass.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GraphUse {
    pub(crate) pass: u32,
    pub(crate) resource: u32,
    pub(crate) kind: UseKind,
    pub(crate) access: UseAccess,
    pub(crate) interval: Interval,
    /// Kept even when the reflection proves it unused (`keep_declared`).
    pub(crate) keep_declared: bool,
}

/// A pass of the output.
#[derive(Clone)]
pub(crate) struct GraphPass {
    pub(crate) name: NameKey,
    /// Its contribution: what its tokens and its image blocks carry.
    pub(crate) contribution: ContributionId,
    /// The rank of the pass in its contribution: the high half of its tokens.
    pub(crate) local: u16,
    pub(crate) kind: PassKind,
    pub(crate) flags: PassFlags,
    pub(crate) items: u32,
    /// Its uses, a range of `Graph::uses`.
    pub(crate) uses: core::ops::Range<usize>,
    pub(crate) pipelines: Vec<PipelineId>,
    /// The passes it stays after without an edge of data.
    pub(crate) anchors: Vec<u32>,
    /// The passes whose writes it may meet without an edge.
    pub(crate) concurrent: Vec<u32>,
    pub(crate) record: Arc<dyn PassRecord>,
    /// The image blocks of its contribution, a range of `Graph::blocks`.
    pub(crate) blocks: core::ops::Range<usize>,
    /// The resources of its contribution, a range of `Graph::resources`.
    pub(crate) resources: core::ops::Range<usize>,
    /// Whether it reaches a root: a pass that does not is culled.
    pub(crate) alive: bool,
}

impl core::fmt::Debug for GraphPass {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("GraphPass")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("alive", &self.alive)
            .finish_non_exhaustive()
    }
}

/// The graph of an output, as the steps of the compilation read and refine it.
#[derive(Debug, Default)]
pub(crate) struct Graph {
    pub(crate) resources: Vec<GraphResource>,
    pub(crate) passes: Vec<GraphPass>,
    pub(crate) uses: Vec<GraphUse>,
    /// For each pass, the passes it waits for: edges of data and anchors.
    pub(crate) before: Vec<Vec<u32>>,
    /// For each pass, the passes that read what it writes.
    pub(crate) readers: Vec<Vec<u32>>,
    /// For each pass, the passes that read a transient it writes: the closure of a group of skip.
    pub(crate) transient_readers: Vec<Vec<u32>>,
    /// The passes culled, with the first resource they write that nothing reads.
    pub(crate) culled: Vec<(NameKey, Option<NameKey>)>,
    /// The image blocks of every contribution, by contribution, each its name and its bytes.
    pub(crate) blocks: Vec<(NameKey, u32)>,
}

/// Adds `value` to `list` when it is not there yet.
fn push_once(list: &mut Vec<u32>, value: u32) {
    if !list.contains(&value) {
        list.push(value);
    }
}

impl Graph {
    /// Step 1: the contributions in the order of their rank, then of their identifier, then the
    /// order of declaration in each. The names are unique in the output.
    pub(crate) fn gather(
        sets: &[&PassSet],
        (limit_passes, limit_resources): (u32, u32),
    ) -> Result<Self, RenderGraphError> {
        let mut order: Vec<&PassSet> = sets.to_vec();
        order.sort_by_key(|set| (set.rank, set.contribution));
        let mut graph = Self::default();
        let mut anchors: Vec<(u32, NameKey)> = Vec::new();
        let mut concurrent: Vec<(u32, NameKey)> = Vec::new();
        for set in order {
            let base = rank(graph.resources.len());
            let first_block = graph.blocks.len();
            for block in &set.blocks {
                if graph.blocks.iter().any(|(name, _)| *name == block.name) {
                    return Err(RenderGraphError::NameTaken { name: block.name });
                }
                graph.blocks.push((block.name, block.bytes));
            }
            let blocks = first_block..graph.blocks.len();
            for resource in &set.resources {
                let duplicate = graph.resources.iter().any(|other| {
                    other.name == resource.name
                        && !matches!(
                            (&other.origin, &resource.origin),
                            (
                                ResourceOrigin::HistoryPrevious(..),
                                ResourceOrigin::HistoryCurrent(..)
                            )
                        )
                });
                if duplicate {
                    return Err(RenderGraphError::NameTaken {
                        name: resource.name,
                    });
                }
                let role = match resource.origin {
                    ResourceOrigin::Texture(_) | ResourceOrigin::Buffer(_) => {
                        if resource.leave.is_some() {
                            ResourceRole::Kept
                        } else {
                            ResourceRole::Transient
                        }
                    }
                    ResourceOrigin::ImportedTexture(_) | ResourceOrigin::ImportedBuffer(_) => {
                        ResourceRole::Imported
                    }
                    ResourceOrigin::HistoryPrevious(..) => ResourceRole::HistoryPrevious,
                    ResourceOrigin::HistoryCurrent(..) => ResourceRole::HistoryCurrent,
                };
                graph.resources.push(GraphResource {
                    name: resource.name,
                    origin: resource.origin.clone(),
                    enter: resource.enter,
                    leave: resource.leave,
                    copied: resource.copied,
                    role,
                    exits: resource.leave.is_some(),
                });
            }
            let resources = to_index(base)..graph.resources.len();
            let laid_over = graph.laid_over(set, to_index(base));
            for (local, pass) in set.passes.iter().enumerate() {
                if graph.passes.iter().any(|other| other.name == pass.name) {
                    return Err(RenderGraphError::NameTaken { name: pass.name });
                }
                let Some(record) = pass.record.clone() else {
                    return Err(RenderGraphError::PassWithoutRecord { pass: pass.name });
                };
                let index = rank(graph.passes.len());
                let first = graph.uses.len();
                let mut flags = pass.flags;
                for used in &pass.uses {
                    let over = laid_over.iter().find(|(own, _)| *own == used.resource);
                    let access = used.kind.access(used.full_write);
                    flags.laid_over |= over.is_some() && access.writes;
                    let resource =
                        over.map_or(base.saturating_add(used.resource), |(_, under)| *under);
                    // A current import has no view: a shader never reads nor writes it.
                    if let Some(entry) = graph.resource(resource)
                        && entry.origin.current().is_some()
                        && !used.kind.takes_current()
                    {
                        return Err(RenderGraphError::CurrentImportUse {
                            pass: pass.name,
                            resource: entry.name,
                        });
                    }
                    graph.uses.push(GraphUse {
                        pass: index,
                        resource,
                        kind: used.kind,
                        access,
                        interval: Interval::of(used.range),
                        keep_declared: used.keep_declared,
                    });
                }
                anchors.extend(pass.anchors.iter().map(|anchor| (index, *anchor)));
                concurrent.extend(pass.concurrent_with.iter().map(|with| (index, *with)));
                graph.passes.push(GraphPass {
                    name: pass.name,
                    contribution: set.contribution,
                    local: u16::try_from(local)
                        .map_err(|_| RenderGraphError::TooMany { name: pass.name })?,
                    kind: pass_kind(pass.uses.iter()),
                    flags,
                    items: pass.items,
                    uses: first..graph.uses.len(),
                    pipelines: pass.pipelines.clone(),
                    anchors: Vec::new(),
                    concurrent: Vec::new(),
                    record,
                    alive: true,
                    blocks: blocks.clone(),
                    resources: resources.clone(),
                });
            }
        }
        if graph.passes.len() > to_index(limit_passes)
            || graph.resources.len() > to_index(limit_resources)
        {
            return Err(RenderGraphError::OverLimits);
        }
        for (pass, anchor) in anchors {
            let found = graph
                .pass_named(anchor)
                .ok_or(RenderGraphError::UnknownAnchor {
                    pass: graph.name_of(pass),
                    anchor,
                })?;
            if let Some(entry) = graph.pass_mut(pass) {
                push_once(&mut entry.anchors, found);
            }
        }
        for (pass, with) in concurrent {
            let found = graph
                .pass_named(with)
                .ok_or(RenderGraphError::UnknownAnchor {
                    pass: graph.name_of(pass),
                    anchor: with,
                })?;
            for (one, other) in [(pass, found), (found, pass)] {
                if let Some(entry) = graph.pass_mut(one) {
                    push_once(&mut entry.concurrent, other);
                }
            }
        }
        // A resource a pass keeping its output writes survives the image.
        for used in &graph.uses {
            let keeps = graph
                .passes
                .get(to_index(used.pass))
                .is_some_and(|pass| pass.flags.keeps_output);
            if keeps
                && used.access.writes
                && let Some(resource) = graph.resources.get_mut(to_index(used.resource))
                && resource.role == ResourceRole::Transient
            {
                resource.role = ResourceRole::Kept;
            }
        }
        Ok(graph)
    }

    /// The resources of `set` laid over an import of the contributions before it, those before the
    /// rank `base`: each its rank in `set`, and the last of those imports of the same cell. One
    /// import for both, the graph orders their passes and lays the texture out from one to the next.
    fn laid_over(&self, set: &PassSet, base: usize) -> Vec<(u32, u32)> {
        let before = self.resources.get(..base).unwrap_or(&[]);
        set.resources
            .iter()
            .enumerate()
            .filter(|(_, resource)| resource.over)
            .filter_map(|(own, resource)| {
                let cell = resource.origin.current()?.identity();
                let under = before.iter().rposition(|other| {
                    other
                        .origin
                        .current()
                        .is_some_and(|other| other.identity() == cell)
                })?;
                Some((rank(own), rank(under)))
            })
            .collect()
    }

    /// Gives each resource kept by a pass that keeps its output, and exported by none, the use
    /// it leaves each image with: its last use in `order`. It enters the next image as that use
    /// left it, never as a content undefined that a change of layout would throw away.
    pub(crate) fn settle_kept(&mut self, order: &[u32]) {
        for (index, resource) in self.resources.iter_mut().enumerate() {
            if resource.role != ResourceRole::Kept || resource.leave.is_some() {
                continue;
            }
            let rank = rank(index);
            let last = order.iter().rev().find_map(|&pass| {
                let entry = self.passes.get(to_index(pass))?;
                self.uses
                    .get(entry.uses.clone())?
                    .iter()
                    .rev()
                    .find(|used| used.resource == rank)
            });
            resource.leave = last.map(|used| used.kind.as_use());
        }
    }

    /// The twin of the resource `resource`: the layer of this image of a history whose layer of
    /// the image before it is, declared right after it.
    pub(crate) fn twin_of(&self, resource: u32) -> Option<u32> {
        match self.resource(resource)?.origin {
            ResourceOrigin::HistoryPrevious(..) => Some(resource.saturating_add(1)),
            _ => None,
        }
    }

    /// The pass named `name`.
    pub(crate) fn pass_named(&self, name: NameKey) -> Option<u32> {
        self.passes
            .iter()
            .position(|pass| pass.name == name)
            .map(rank)
    }

    /// The pass `pass`.
    pub(crate) fn pass(&self, pass: u32) -> Option<&GraphPass> {
        self.passes.get(usize::try_from(pass).ok()?)
    }

    /// The pass `pass`, to change.
    fn pass_mut(&mut self, pass: u32) -> Option<&mut GraphPass> {
        self.passes.get_mut(usize::try_from(pass).ok()?)
    }

    /// The resource `resource`.
    pub(crate) fn resource(&self, resource: u32) -> Option<&GraphResource> {
        self.resources.get(usize::try_from(resource).ok()?)
    }

    /// The name of the pass `pass`.
    pub(crate) fn name_of(&self, pass: u32) -> NameKey {
        self.pass(pass)
            .map_or(crate::UNKNOWN_NAME, |pass| pass.name)
    }

    /// The name of the resource `resource`.
    pub(crate) fn resource_name(&self, resource: u32) -> NameKey {
        self.resource(resource)
            .map_or(crate::UNKNOWN_NAME, |resource| resource.name)
    }

    /// The uses of the pass `pass`.
    pub(crate) fn uses_of(&self, pass: u32) -> &[GraphUse] {
        self.pass(pass)
            .and_then(|pass| self.uses.get(pass.uses.clone()))
            .unwrap_or(&[])
    }

    /// Whether the passes `one` and `other` declared their writes concurrent.
    fn concurrent(&self, one: u32, other: u32) -> bool {
        self.pass(one)
            .is_some_and(|pass| pass.concurrent.contains(&other))
    }

    /// Step 2: the edges of data. For each resource, the suite of its uses in the order of
    /// declaration gives the edges: read after write, write after read, write after write, on
    /// overlapping intervals; two writes declared concurrent have none. A resource read before
    /// any write refuses the compilation, as an import entering without content and read first.
    /// Every export is written.
    pub(crate) fn find_edges(&mut self) -> Result<(), RenderGraphError> {
        let passes = self.passes.len();
        self.before = vec![Vec::new(); passes];
        self.readers = vec![Vec::new(); passes];
        self.transient_readers = vec![Vec::new(); passes];
        // One range of a texture in two layouts in one pass cannot be laid out for both.
        for pass in &self.passes {
            let uses = self.uses.get(pass.uses.clone()).unwrap_or(&[]);
            for (at, used) in uses.iter().enumerate() {
                let texture = self
                    .resource(used.resource)
                    .is_some_and(|resource| resource.origin.is_texture());
                let conflict = uses.iter().skip(at + 1).any(|other| {
                    other.resource == used.resource
                        && other.interval.overlaps(used.interval)
                        && other.access.layout != used.access.layout
                });
                if texture && conflict {
                    return Err(RenderGraphError::ConflictingUses {
                        pass: pass.name,
                        resource: self.resource_name(used.resource),
                    });
                }
            }
        }
        let mut by_resource: Vec<Vec<usize>> = vec![Vec::new(); self.resources.len()];
        for (index, used) in self.uses.iter().enumerate() {
            if let Some(list) = by_resource.get_mut(to_index(used.resource)) {
                list.push(index);
            }
        }
        for (resource, list) in by_resource.iter().enumerate() {
            let Some(entry) = self.resources.get(resource) else {
                continue;
            };
            let made = entry.origin.enters_made();
            let empty_import =
                matches!(entry.role, ResourceRole::Imported) && entry.enter == Use::Undefined;
            let transient = entry.role == ResourceRole::Transient;
            let mut written = false;
            for (at, &later) in list.iter().enumerate() {
                let Some(used) = self.uses.get(later).copied() else {
                    continue;
                };
                // The uses before it on the same levels and layers, by another pass: walked in
                // place, never gathered in a list per use.
                let uses = &self.uses;
                let earlier = || {
                    list.iter()
                        .take(at)
                        .filter_map(|&index| uses.get(index).copied())
                        .filter(|other| {
                            other.pass != used.pass && other.interval.overlaps(used.interval)
                        })
                };
                let produced = made && !empty_import || earlier().any(|other| other.access.writes);
                if used.access.reads && !produced {
                    let pass = self.name_of(used.pass);
                    let resource = entry.name;
                    return Err(if empty_import {
                        RenderGraphError::ImportMismatch { pass, resource }
                    } else if used.access.writes {
                        RenderGraphError::AliasedReadUninitialized { pass, resource }
                    } else {
                        RenderGraphError::ReadBeforeWrite { pass, resource }
                    });
                }
                for other in earlier() {
                    let hazard = other.access.writes || used.access.writes;
                    let both_write = other.access.writes && used.access.writes;
                    if !hazard || (both_write && self.concurrent(other.pass, used.pass)) {
                        continue;
                    }
                    let (from, to) = (other.pass, used.pass);
                    if let Some(list) = self.before.get_mut(to_index(to)) {
                        push_once(list, from);
                    }
                    if other.access.writes && used.access.reads {
                        if let Some(list) = self.readers.get_mut(to_index(from)) {
                            push_once(list, to);
                        }
                        if transient
                            && let Some(list) = self.transient_readers.get_mut(to_index(from))
                        {
                            push_once(list, to);
                        }
                    }
                }
                written |= used.access.writes;
            }
            // A kept resource comes only from a texture or a buffer of the graph, the layer of
            // this image only from a history: the role says it all.
            if !written
                && matches!(
                    entry.role,
                    ResourceRole::Kept | ResourceRole::HistoryCurrent
                )
                && entry.leave.is_some()
            {
                return Err(RenderGraphError::ExportNeverWritten {
                    resource: entry.name,
                });
            }
        }
        // The anchors, after the edges of data: an anchor is an edge without data.
        for (pass, entry) in self.passes.iter().enumerate() {
            if let Some(list) = self.before.get_mut(pass) {
                for &anchor in &entry.anchors {
                    push_once(list, anchor);
                }
            }
        }
        Ok(())
    }

    /// Whether the pass `pass` writes a resource that leaves the graph: a root.
    pub(crate) fn writes_root(&self, pass: u32) -> bool {
        self.uses_of(pass).iter().any(|used| {
            used.access.writes
                && self
                    .resource(used.resource)
                    .is_some_and(|resource| resource.role.is_root())
        })
    }

    /// Step 3: the passes whose results reach no root are culled, and said with the first
    /// resource they write: never in silence (§3.8, step 3).
    pub(crate) fn cull(&mut self) {
        let passes = self.passes.len();
        // The writers each pass reads from: the edges `readers` turned around once, rather than
        // every list searched for each pass reached.
        let mut writers: Vec<Vec<u32>> = vec![Vec::new(); passes];
        for (writer, readers) in self.readers.iter().enumerate() {
            for &reader in readers {
                if let Some(list) = writers.get_mut(to_index(reader)) {
                    list.push(rank(writer));
                }
            }
        }
        let mut alive = vec![false; passes];
        let mut stack: Vec<u32> = (0..passes)
            .map(rank)
            .filter(|&pass| self.writes_root(pass))
            .collect();
        while let Some(pass) = stack.pop() {
            let Some(slot) = alive.get_mut(to_index(pass)) else {
                continue;
            };
            if *slot {
                continue;
            }
            *slot = true;
            // Only what a live pass reads keeps its writer alive: never an anchor, never an
            // order between two writes.
            stack.extend(writers.get(to_index(pass)).into_iter().flatten().copied());
        }
        for (index, keep) in alive.iter().enumerate() {
            if *keep {
                continue;
            }
            let pass = rank(index);
            let unread = self
                .uses_of(pass)
                .iter()
                .find(|used| used.access.writes)
                .map(|used| self.resource_name(used.resource));
            let name = self.name_of(pass);
            self.culled.push((name, unread));
            if let Some(entry) = self.pass_mut(pass) {
                entry.alive = false;
            }
        }
        // A culled pass is no longer waited for, nor read by a live one.
        for list in self
            .before
            .iter_mut()
            .chain(self.readers.iter_mut())
            .chain(self.transient_readers.iter_mut())
        {
            list.retain(|&pass| alive.get(to_index(pass)).copied().unwrap_or(false));
        }
    }

    /// Step 4: for each optional pass, the closure of the passes that read its transients, from
    /// one to the next: skipping the pass skips its group. A group that reaches a root is refused
    /// unless the root is written outside the group too (a pass that clears it) or by a pass of
    /// the group that keeps its output.
    pub(crate) fn skip_groups(&self) -> Result<Vec<Vec<u32>>, RenderGraphError> {
        let mut groups = vec![Vec::new(); self.passes.len()];
        for (index, pass) in self.passes.iter().enumerate() {
            if !pass.alive || !pass.flags.optional {
                continue;
            }
            let start = rank(index);
            let mut group = vec![start];
            let mut at = 0;
            while let Some(&member) = group.get(at) {
                at += 1;
                for &reader in self
                    .transient_readers
                    .get(to_index(member))
                    .map_or(&[][..], Vec::as_slice)
                {
                    push_once(&mut group, reader);
                }
            }
            for &member in &group {
                let keeps = self
                    .pass(member)
                    .is_some_and(|entry| entry.flags.keeps_output);
                for used in self.uses_of(member) {
                    let root = self
                        .resource(used.resource)
                        .is_some_and(|resource| resource.role.is_root());
                    if !used.access.writes || !root || keeps {
                        continue;
                    }
                    let fallback = self.uses.iter().any(|other| {
                        other.resource == used.resource
                            && other.access.writes
                            && !group.contains(&other.pass)
                            && self.pass(other.pass).is_some_and(|entry| entry.alive)
                    });
                    if !fallback {
                        return Err(RenderGraphError::OptionalReachesOutput {
                            pass: pass.name,
                            resource: self.resource_name(used.resource),
                        });
                    }
                }
            }
            if let Some(slot) = groups.get_mut(index) {
                *slot = group;
            }
        }
        Ok(groups)
    }
}

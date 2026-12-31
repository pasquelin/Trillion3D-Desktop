//! The compiled form of an output (§3.7, §6, step 11 of §3.8): flat tables ranged by the order
//! of submission, made at the compilation and never grown at the image. What an image reads, it
//! reads here: the passes, their uses, their cuts, their consumers, their groups of skip, the
//! places of their kept tapes.

use std::sync::Arc;

use t3dd_base::NameKey;
use t3dd_gpu::{ApiFamily, PassKind, PipelineId, TextureUsage};

use crate::compile::cuts::{Cuts, FormCut};
use crate::compile::graph::{Graph, Interval, ResourceRole};
use crate::compile::memory::{CLASSES, Lives, Placed, Placement, Sizes, align_up};
use crate::compile::order::Order;
use crate::compile::{BOUNDS, CompileInput, ResourceShape, rank, to_index};
use crate::declare::{
    ContributionId, EndRequest, ImportedBuffer, ImportedTexture, PassFlags, ResourceOrigin, Use,
    UseAccess, UseKind,
};
use crate::error::RenderGraphError;
use crate::policy::ArenaScope;
use crate::record::PassRecord;
use crate::version::VersionCell;

/// The least common multiple of `one` and `other`, both at least one: saturated, never past
/// `u32::MAX`.
fn least_common_multiple(one: u32, other: u32) -> u32 {
    let (mut a, mut b) = (one.max(1), other.max(1));
    while b != 0 {
        (a, b) = (b, a % b);
    }
    (one.max(1) / a).saturating_mul(other.max(1))
}

/// The arenas of the transients of a form compiled under `input`: one per region of the upload
/// ring for an arena per image in flight, the one an image takes being its region; else one.
pub(crate) fn arena_cases(input: &CompileInput) -> u32 {
    match input.arena {
        ArenaScope::Image => input.regions.max(1),
        ArenaScope::Device => 1,
    }
}

/// A pass of a form, at its position in the order of submission.
#[derive(Clone)]
pub(crate) struct FormPass {
    pub(crate) name: NameKey,
    /// Its contribution: a token or an image block of another does not resolve in it.
    pub(crate) contribution: ContributionId,
    /// The rank of the pass in its contribution: the high half of its tokens.
    pub(crate) local: u16,
    pub(crate) kind: PassKind,
    pub(crate) flags: PassFlags,
    pub(crate) items: u32,
    pub(crate) uses: core::ops::Range<usize>,
    pub(crate) entry: core::ops::Range<usize>,
    pub(crate) exit: core::ops::Range<usize>,
    /// The positions of the passes that read what it writes.
    pub(crate) consumers: core::ops::Range<usize>,
    /// The positions of its group of skip: itself and what reads its transients, from one to
    /// the next; empty for a pass that is not optional.
    pub(crate) group: core::ops::Range<usize>,
    /// Whether it writes what leaves the graph.
    pub(crate) writes_root: bool,
    /// Its first place in the table of kept tapes.
    pub(crate) kept_place: u32,
    /// Its places there: its cycle, times the regions of the upload ring when it touches a
    /// transient of an arena per image in flight.
    pub(crate) kept_places: u32,
    /// Its cycle of images: one per case of image in flight when it touches a varying import,
    /// one per layer when it touches a history, else one; the least common multiple of both.
    pub(crate) cycle: u32,
    /// The most units the pass is cut into: one, or for a pass of items, at most as many as
    /// its items and the participants of the machine; its places of kept tapes are this many per
    /// case.
    pub(crate) max_units: u32,
    pub(crate) pipelines: Vec<PipelineId>,
    pub(crate) record: Arc<dyn PassRecord>,
    /// The image blocks of its contribution, a range of `CompiledRenderGraph::blocks`.
    pub(crate) blocks: core::ops::Range<usize>,
    /// The resources of its contribution, a range of `CompiledRenderGraph::resources`: what a
    /// declaration of the contribution names by its rank.
    pub(crate) resources: core::ops::Range<usize>,
}

impl FormPass {
    /// Its turns of region: the regions of the upload ring when it touches a transient of an
    /// arena per image in flight, whose object is the one of the region of the image; else one.
    pub(crate) fn turns(&self) -> u32 {
        (self.kept_places / self.cycle.max(1)).max(1)
    }
}

impl core::fmt::Debug for FormPass {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("FormPass")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

/// What the commands say of a pass of a form (`render_graph.pass.list`, `render_graph.graph.get`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PassSummary {
    /// Its name.
    pub name: NameKey,
    /// Its rank in its contribution.
    pub rank_in_contribution: u16,
    /// Its kind, from its uses.
    pub kind: PassKind,
    /// Whether it may be switched off.
    pub optional: bool,
    /// Whether its output is kept.
    pub keeps_output: bool,
    /// The items of a pass cut into units; 0, one unit.
    pub items: u32,
    /// Its places of kept tapes.
    pub kept_places: u32,
}

/// A use of a pass of a form.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FormUse {
    pub(crate) resource: u32,
    pub(crate) kind: UseKind,
    pub(crate) access: UseAccess,
    pub(crate) interval: Interval,
    /// Kept even when the reflection proves it unused (`keep_declared`): read once the
    /// reflection of the pipelines is given (§3.6).
    pub(crate) keep_declared: bool,
}

/// A resource of a form.
#[derive(Clone, Debug)]
pub(crate) struct FormResource {
    pub(crate) name: NameKey,
    pub(crate) role: ResourceRole,
    pub(crate) origin: ResourceOrigin,
    pub(crate) enter: Use,
    pub(crate) leave: Option<Use>,
    /// Whether it leaves the graph for a use outside it.
    pub(crate) exits: bool,
    pub(crate) placed: Option<Placed>,
    /// Its shape on the card, for a resource the graph makes.
    pub(crate) shape: Option<ResourceShape>,
    /// What its passes, and its use as it leaves, ask of it on the card, imported or not
    /// (`Use::card_usage`).
    pub(crate) usage: TextureUsage,
    /// Its first and last position, for a transient touched.
    pub(crate) life: Option<[u32; BOUNDS]>,
}

impl FormResource {
    /// The cell of the version its owner publishes, for an import of one object; none for a
    /// current import, whose version is its count of publications, read with its texture.
    pub(crate) fn version(&self) -> Option<&VersionCell> {
        match &self.origin {
            ResourceOrigin::ImportedTexture(ImportedTexture::Fixed { version, .. })
            | ResourceOrigin::ImportedBuffer(ImportedBuffer::Fixed { version, .. }) => {
                Some(version)
            }
            _ => None,
        }
    }
}

/// The compiled form of an output: what every image of it reads, made once.
#[derive(Clone)]
pub struct CompiledRenderGraph {
    pub(crate) api: ApiFamily,
    /// The scope of the arena its transients are placed in.
    pub(crate) scope: ArenaScope,
    pub(crate) passes: Vec<FormPass>,
    pub(crate) uses: Vec<FormUse>,
    pub(crate) resources: Vec<FormResource>,
    pub(crate) cuts: Vec<FormCut>,
    pub(crate) consumers: Vec<u32>,
    pub(crate) groups: Vec<u32>,
    pub(crate) arena: [u64; CLASSES],
    /// The arenas of its transients: one per region of the upload ring for an arena per image in
    /// flight, else one.
    pub(crate) arena_cases: u32,
    pub(crate) lower_bound: u64,
    pub(crate) sum: u64,
    pub(crate) kept_bytes: u64,
    pub(crate) warns: bool,
    pub(crate) kept_places: u32,
    pub(crate) culled: Vec<(NameKey, Option<NameKey>)>,
    pub(crate) capacity: [u32; t3dd_gpu::EXTENT_AXES],
    /// The image blocks: each its name, its offset in the slice of the image, its bytes.
    pub(crate) blocks: Vec<(NameKey, u64, u32)>,
    /// The total of the slice of the image blocks.
    pub(crate) block_bytes: u64,
    /// What the contributions of its passes ask at their end; the last field, let go after the passes.
    pub(crate) ends: Box<[Arc<EndRequest>]>,
}

impl core::fmt::Debug for CompiledRenderGraph {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CompiledRenderGraph")
            .field("api", &self.api)
            .field("passes", &self.passes)
            .field("arena", &self.arena)
            .finish_non_exhaustive()
    }
}

/// What the steps of a compilation found, assembled into a form.
pub(crate) struct Steps {
    pub(crate) graph: Graph,
    pub(crate) order: Order,
    pub(crate) groups: Vec<Vec<u32>>,
    pub(crate) lives: Lives,
    pub(crate) sizes: Sizes,
    pub(crate) placement: Placement,
    pub(crate) cuts: Cuts,
}

impl CompiledRenderGraph {
    /// The position of the optional pass `name`: what a switch of a pass checks, in its plan as
    /// in its action.
    ///
    /// # Errors
    ///
    /// `render_graph.unknown_resource` for a pass the form does not hold;
    /// `render_graph.not_optional` for a pass that is not optional.
    pub(crate) fn optional_pass(&self, name: NameKey) -> Result<usize, RenderGraphError> {
        let (position, pass) = self
            .passes
            .iter()
            .enumerate()
            .find(|(_, pass)| pass.name == name)
            .ok_or(RenderGraphError::UnknownResource)?;
        if pass.flags.optional {
            Ok(position)
        } else {
            Err(RenderGraphError::NotOptional { pass: name })
        }
    }

    /// The form, the code of each of its passes taken from the contributions `sets`, whose
    /// declarations are its own (`take_records`): `None` when every pass already holds the code
    /// it would take — nothing copied. Off the image, at the point of service; nothing compiled.
    pub(crate) fn with_records(&self, sets: &[crate::declare::PassSet]) -> Option<Self> {
        let first = self
            .passes
            .iter()
            .position(|pass| record_from(sets, pass).is_some())?;
        let mut form = self.clone();
        form.take_records_from(sets, first);
        Some(form)
    }

    /// Takes into the form itself the code of each of its passes from the contributions `sets`,
    /// whose declarations are its own: each pass finds its code by its contribution, its rank in
    /// it and its name. Whether a pass took a code; nothing copied but the references taken.
    pub(crate) fn take_records(&mut self, sets: &[crate::declare::PassSet]) -> bool {
        self.take_records_from(sets, 0)
    }

    /// `take_records` from the pass at `first` on: those before it take nothing.
    fn take_records_from(&mut self, sets: &[crate::declare::PassSet], first: usize) -> bool {
        let mut taken = false;
        for pass in self.passes.iter_mut().skip(first) {
            if let Some(record) = record_from(sets, pass).map(Arc::clone) {
                pass.record = record;
                taken = true;
            }
        }
        if taken {
            self.ends = ends_of(sets);
        }
        taken
    }

    /// Assembles the form from the results of the steps.
    pub(crate) fn assemble(steps: Steps, input: &CompileInput) -> Self {
        let Steps {
            mut graph,
            order,
            groups,
            lives,
            sizes,
            placement,
            cuts,
        } = steps;
        // The position of each pass in the order, once: `None` for a pass culled.
        let mut positions: Vec<Option<u32>> = vec![None; graph.passes.len()];
        for (position, &pass) in order.iter().enumerate() {
            if let Some(slot) = positions.get_mut(to_index(pass)) {
                *slot = Some(rank(position));
            }
        }
        let position_of = |pass: u32| positions.get(to_index(pass)).copied().flatten();
        let mut form = Self {
            api: input.api,
            scope: input.arena,
            passes: Vec::with_capacity(order.len()),
            uses: Vec::new(),
            resources: Vec::with_capacity(graph.resources.len()),
            cuts: Vec::new(),
            consumers: Vec::new(),
            groups: Vec::new(),
            arena: placement.arena,
            arena_cases: arena_cases(input),
            lower_bound: placement.lower_bound,
            sum: placement.sum,
            kept_bytes: placement.kept,
            warns: placement.warns,
            kept_places: 0,
            culled: core::mem::take(&mut graph.culled),
            capacity: input.capacity,
            blocks: Vec::with_capacity(graph.blocks.len()),
            block_bytes: 0,
            ends: Box::default(),
        };
        // The blocks one after the other in one slice, each at an offset aligned for a read by
        // a shader.
        for &(name, bytes) in &graph.blocks {
            let offset = align_up(form.block_bytes, input.block_align);
            form.blocks.push((name, offset, bytes));
            form.block_bytes = offset.saturating_add(u64::from(bytes));
        }
        for (position, &pass) in order.iter().enumerate() {
            // Its pipelines move to the form: the graph is spent once assembled.
            let pipelines = graph
                .passes
                .get_mut(to_index(pass))
                .map(|entry| core::mem::take(&mut entry.pipelines))
                .unwrap_or_default();
            let Some(entry) = graph.pass(pass) else {
                continue;
            };
            let uses_start = form.uses.len();
            form.uses
                .extend(graph.uses_of(pass).iter().map(|used| FormUse {
                    resource: used.resource,
                    kind: used.kind,
                    access: used.access,
                    interval: used.interval,
                    keep_declared: used.keep_declared,
                }));
            let uses = uses_start..form.uses.len();
            let entry_start = form.cuts.len();
            form.cuts
                .extend(cuts.entry.get(position).into_iter().flatten().copied());
            let exit_start = form.cuts.len();
            form.cuts
                .extend(cuts.exit.get(position).into_iter().flatten().copied());
            let consumers_start = form.consumers.len();
            let readers = graph
                .readers
                .get(to_index(pass))
                .map_or(&[][..], Vec::as_slice);
            form.consumers
                .extend(readers.iter().filter_map(|&reader| position_of(reader)));
            let groups_start = form.groups.len();
            let group = groups.get(to_index(pass)).map_or(&[][..], Vec::as_slice);
            form.groups
                .extend(group.iter().filter_map(|&member| position_of(member)));
            let (cycle, turns) = Self::places_of(&graph, pass, input);
            let kept_places = cycle.saturating_mul(turns);
            // At most what the word of a unit of the plan holds (16 bits each for the unit and the
            // count): a unit is always under its count, and both fit it.
            let max_units = entry
                .items
                .clamp(1, input.max_units.max(1))
                .min(u32::from(u16::MAX));
            form.passes.push(FormPass {
                name: entry.name,
                contribution: entry.contribution,
                local: entry.local,
                kind: entry.kind,
                flags: entry.flags,
                items: entry.items,
                uses,
                entry: entry_start..exit_start,
                exit: exit_start..form.cuts.len(),
                consumers: consumers_start..form.consumers.len(),
                group: groups_start..form.groups.len(),
                writes_root: graph.writes_root(pass),
                kept_place: form.kept_places,
                kept_places,
                cycle,
                max_units,
                pipelines,
                record: Arc::clone(&entry.record),
                blocks: entry.blocks.clone(),
                resources: entry.resources.clone(),
            });
            form.kept_places = form
                .kept_places
                .saturating_add(kept_places.saturating_mul(max_units));
        }
        // The resources last: the passes above read them in the graph, which then gives them up.
        for (index, resource) in core::mem::take(&mut graph.resources)
            .into_iter()
            .enumerate()
        {
            form.resources.push(FormResource {
                name: resource.name,
                role: resource.role,
                origin: resource.origin,
                enter: resource.enter,
                leave: resource.leave,
                exits: resource.exits,
                placed: placement.slots.get(index).copied().flatten(),
                shape: sizes.shapes.get(index).copied().flatten(),
                usage: sizes
                    .usages
                    .get(index)
                    .copied()
                    .unwrap_or(TextureUsage::NONE),
                life: lives.get(index).copied().flatten(),
            });
        }
        form
    }

    /// The places of kept tapes the pass `pass` needs (§6), as its cycle and its turns: the
    /// image `n` on the region `r` takes the place `n mod cycle + cycle × (r mod turns)`. The cycle
    /// is one per case of image in flight when it touches a varying import, one per layer when it
    /// touches a history, else one; the least common multiple of both when it touches both, each
    /// object taking its own turn `n mod count` within it. The turns are the regions of the upload
    /// ring when it touches a transient of an arena per image in flight, whose object is the one
    /// of the region of the image, else one.
    fn places_of(graph: &Graph, pass: u32, input: &CompileInput) -> (u32, u32) {
        let images_in_flight = input.images_in_flight;
        let per_image = input.arena == ArenaScope::Image;
        let mut turns = 1;
        let cycle = graph
            .uses_of(pass)
            .iter()
            .filter_map(|used| graph.resource(used.resource))
            .map(|resource| match &resource.origin {
                ResourceOrigin::ImportedTexture(crate::declare::ImportedTexture::Varying(_))
                | ResourceOrigin::ImportedBuffer(crate::declare::ImportedBuffer::Varying(_)) => {
                    images_in_flight.max(1)
                }
                ResourceOrigin::HistoryPrevious(_, layers)
                | ResourceOrigin::HistoryCurrent(_, layers) => u32::from(*layers).max(1),
                ResourceOrigin::Texture(_) | ResourceOrigin::Buffer(_)
                    if per_image && resource.role == ResourceRole::Transient =>
                {
                    turns = input.regions.max(1);
                    1
                }
                _ => 1,
            })
            .fold(1, least_common_multiple);
        (cycle, turns)
    }

    /// Every pipeline its passes declare: what the pipelines prepare at the loading (§3.6, D6).
    pub fn pipelines(&self) -> impl Iterator<Item = PipelineId> + '_ {
        self.passes
            .iter()
            .flat_map(|pass| pass.pipelines.iter().copied())
    }

    /// Its passes, in the order of submission.
    pub fn pass_names(&self) -> impl Iterator<Item = NameKey> + '_ {
        self.passes.iter().map(|pass| pass.name)
    }

    /// What the commands say of its passes, in the order of submission.
    pub fn pass_summaries(&self) -> impl Iterator<Item = PassSummary> + '_ {
        self.passes.iter().map(|pass| PassSummary {
            name: pass.name,
            rank_in_contribution: pass.local,
            kind: pass.kind,
            optional: pass.flags.optional,
            keeps_output: pass.flags.keeps_output,
            items: pass.items,
            kept_places: pass.kept_places,
        })
    }

    /// The passes culled, with the first resource they write that nothing reads.
    pub fn culled(&self) -> &[(NameKey, Option<NameKey>)] {
        &self.culled
    }

    /// The bytes of the arenas of its transients, every class of heap and every case of an
    /// arena per image in flight together.
    pub fn arena_bytes(&self) -> u64 {
        self.region_arena_bytes()
            .saturating_mul(u64::from(self.arena_cases))
    }

    /// The bytes of the arena of its transients for one region, every class of heap together:
    /// the whole arena when it is the device's.
    pub fn region_arena_bytes(&self) -> u64 {
        self.arena.iter().sum()
    }

    /// The sum of the sizes live at its worst pass: no placement of its order goes under it;
    /// another order may (the bench compares).
    pub fn lower_bound(&self) -> u64 {
        self.lower_bound
    }

    /// The sum of the sizes of its transients, as if none shared.
    pub fn transient_sum(&self) -> u64 {
        self.sum
    }

    /// The bytes of its kept resources.
    pub fn kept_bytes(&self) -> u64 {
        self.kept_bytes
    }

    /// Whether its memory passes `render_graph.memory.warn_permille` of the budget.
    pub fn warns(&self) -> bool {
        self.warns
    }

    /// The places of the table of kept tapes it needs (`ImageTapesSlot::new`).
    pub fn kept_places(&self) -> u32 {
        self.kept_places
    }

    /// The capacity of extent it was compiled for.
    pub fn capacity(&self) -> [u32; t3dd_gpu::EXTENT_AXES] {
        self.capacity
    }

    /// The pass at `position`.
    pub(crate) fn pass_at(&self, position: usize) -> Option<&FormPass> {
        self.passes.get(position)
    }

    /// The uses of the pass at `position`.
    pub(crate) fn uses_at(&self, position: usize) -> &[FormUse] {
        self.pass_at(position)
            .and_then(|pass| self.uses.get(pass.uses.clone()))
            .unwrap_or(&[])
    }

    /// The cuts at the entry of the pass at `position`.
    pub(crate) fn entry_at(&self, position: usize) -> &[FormCut] {
        self.pass_at(position)
            .and_then(|pass| self.cuts.get(pass.entry.clone()))
            .unwrap_or(&[])
    }

    /// The cuts at the exit of the pass at `position`.
    pub(crate) fn exit_at(&self, position: usize) -> &[FormCut] {
        self.pass_at(position)
            .and_then(|pass| self.cuts.get(pass.exit.clone()))
            .unwrap_or(&[])
    }

    /// The consumers of the pass at `position`.
    pub(crate) fn consumers_at(&self, position: usize) -> &[u32] {
        self.pass_at(position)
            .and_then(|pass| self.consumers.get(pass.consumers.clone()))
            .unwrap_or(&[])
    }

    /// The group of skip of the pass at `position`.
    pub(crate) fn group_at(&self, position: usize) -> &[u32] {
        self.pass_at(position)
            .and_then(|pass| self.groups.get(pass.group.clone()))
            .unwrap_or(&[])
    }

    /// Whether the pass at `position` touches a current import: its lists name the texture of
    /// each image.
    pub(crate) fn touches_current(&self, position: usize) -> bool {
        self.uses_at(position).iter().any(|used| {
            self.resource(used.resource)
                .is_some_and(|resource| resource.origin.current().is_some())
        })
    }

    /// The shape of the resource of rank `rank` on the card.
    pub(crate) fn shape(&self, rank: usize) -> Option<ResourceShape> {
        self.resources.get(rank).and_then(|resource| resource.shape)
    }

    /// The image blocks of the contribution of the pass at `position`, by their rank in it:
    /// their names, their offsets in the slice of the image, their bytes.
    pub(crate) fn blocks_at(&self, position: usize) -> &[(NameKey, u64, u32)] {
        self.pass_at(position)
            .and_then(|pass| self.blocks.get(pass.blocks.clone()))
            .unwrap_or(&[])
    }

    /// The offset of the image block `name` in the slice of the image.
    pub(crate) fn block_offset(&self, name: NameKey) -> Option<u64> {
        self.blocks
            .iter()
            .find(|(block, _, _)| *block == name)
            .map(|&(_, offset, _)| offset)
    }

    /// The bytes of the slice of the image blocks.
    pub fn block_bytes(&self) -> u64 {
        self.block_bytes
    }

    /// The resource `resource`.
    pub(crate) fn resource(&self, resource: u32) -> Option<&FormResource> {
        self.resources.get(usize::try_from(resource).ok()?)
    }
}

/// What the contributions `sets` ask at their end.
pub(crate) fn ends_of(sets: &[crate::declare::PassSet]) -> Box<[Arc<EndRequest>]> {
    sets.iter().filter_map(|set| set.end.clone()).collect()
}

/// The code the contributions `sets` hold for `pass`, found by its contribution, its rank in it
/// and its name; `None` when it holds that code already, or when no contribution declares it.
fn record_from<'a>(
    sets: &'a [crate::declare::PassSet],
    pass: &FormPass,
) -> Option<&'a Arc<dyn PassRecord>> {
    sets.iter()
        .find(|set| set.contribution == pass.contribution)
        .and_then(|set| set.passes.get(usize::from(pass.local)))
        .filter(|declared| declared.name == pass.name)
        .and_then(|declared| declared.record.as_ref())
        .filter(|record| !Arc::ptr_eq(record, &pass.record))
}

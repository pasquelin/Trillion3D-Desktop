//! The form bound to the objects of the card (§3.7 point 1, §3.11, §6): once the point of service
//! made the objects a form asks (its transients placed in the arena, its kept resources, the
//! views of each), each pass gets, per case of image in flight, per layer of history and per
//! region of the upload ring for a transient of an arena per image in flight, what an
//! image only reads: the index of each use, the cuts of its boundary as the card names them, and
//! the header of its tape (its resources and their accesses). Off the image; the image poses
//! these lists, one write each.
//!
//! A current import (R5.1) has no object here: its owner changes its texture at any image. Its
//! places in the lists hold a blank object and are noted (`CurrentPlace`); a unit that touches it
//! copies its lists into a room of its own (`CasePatch`), reserved now, and writes the texture of
//! the image there.

use core::ops::Range;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_gpu::{
    AccessMask, BindIndex, BufferId, BufferRange, BufferRef, ColorAttachment, DeclaredAccess,
    DepthAttachment, DeviceObject, Layout, StageMask, SubresourceRange, SyncCut, TextureId,
    TextureRegion,
};

use crate::compile::CompiledRenderGraph;
use crate::compile::cuts::{FormCut, aliased, entering_access, has_layouts, origin_levels};
use crate::compile::graph::ResourceRole;
use crate::current::CurrentSlots;
use crate::declare::{ResourceOrigin, UseKind};
use crate::error::RenderGraphError;
use crate::output::ImageEnd;
use crate::record::Bound;

/// One object of the card for a resource of a form, and the index a shader reads it by.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CardObject {
    /// A texture.
    Texture {
        /// The texture.
        texture: TextureId,
        /// The index of its view; that of the neutral texture when no shader reads or writes it.
        index: BindIndex,
    },
    /// A buffer.
    Buffer {
        /// The buffer.
        buffer: BufferId,
        /// The index of its view; that of the neutral buffer when no shader reads or writes it.
        index: BindIndex,
        /// Its bytes.
        bytes: u64,
    },
    /// The place of a current import, whose texture each image reads in its cell.
    Current {
        /// What holds its place until an image writes its texture there: the neutral texture.
        blank: TextureId,
        /// The index of the view of `blank`.
        index: BindIndex,
    },
}

impl CardObject {
    /// The object as the cuts name it.
    const fn device(self) -> DeviceObject {
        match self {
            Self::Texture { texture, .. } | Self::Current { blank: texture, .. } => {
                DeviceObject::Texture(texture)
            }
            Self::Buffer { buffer, .. } => DeviceObject::Buffer(buffer),
        }
    }

    /// What a use of it resolves to.
    const fn bound(self) -> Bound {
        match self {
            Self::Texture { texture, index }
            | Self::Current {
                blank: texture,
                index,
            } => Bound::Texture { texture, index },
            Self::Buffer {
                buffer,
                index,
                bytes,
            } => Bound::Buffer {
                index,
                range: BufferRange {
                    buffer: BufferRef::Buffer(buffer),
                    offset: 0,
                    bytes,
                },
            },
        }
    }
}

/// The list of a case a place lies in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PlaceIn {
    /// What each use resolves to; the layout the use needs.
    Bound(Layout),
    /// The cuts at the entry.
    Entry,
    /// The cuts at the entry on heaps a form before used, when they are a list of their own.
    TakingOver,
    /// The cuts at the exit.
    Exit,
    /// The header.
    Access,
    /// The colour targets.
    Color,
}

/// One place of a case that names a current import: each image writes its texture there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct CurrentPlace {
    list: PlaceIn,
    /// Its rank in that list.
    at: usize,
    /// The import, by its rank in the form.
    resource: u32,
}

/// What one pass reads at one case: the index of each use, at the rank of the use; the cuts at
/// its entry and at its exit; the header of its tape. A view into the flat tables of its
/// `BoundForm`: what a pass reads at an image lies in a few contiguous lists, never one list per
/// case.
#[derive(Clone, Copy, Debug)]
pub struct BoundCase<'a> {
    /// Its rank among the cases of every pass of its form.
    pub(crate) rank: usize,
    pub(crate) bound: &'a [Bound],
    entry: &'a [SyncCut],
    /// The cuts at its entry the first time it runs on heaps a form before used: those of
    /// `entry`, a cut of alias added for each transient it touches first that has none.
    pub(crate) taking_over: &'a [SyncCut],
    exit: &'a [SyncCut],
    accesses: &'a [DeclaredAccess],
    /// The colour targets of a render pass, in the order of their declaration.
    pub(crate) colors: &'a [ColorAttachment],
    /// The depth target of a render pass.
    pub(crate) depth: Option<DepthAttachment>,
    /// The places of its lists that name a current import.
    current: &'a [CurrentPlace],
}

impl<'a> BoundCase<'a> {
    /// The cuts at the entry of the pass.
    pub fn entry(&self) -> &'a [SyncCut] {
        self.entry
    }

    /// The cuts at the exit of the pass.
    pub fn exit(&self) -> &'a [SyncCut] {
        self.exit
    }

    /// Whether its cuts on heaps a form before used are a list of their own.
    fn has_own_taking_over(&self) -> bool {
        self.current
            .iter()
            .any(|place| place.list == PlaceIn::TakingOver)
    }

    /// The resources the pass declares in the header of its tape, and their accesses.
    pub fn accesses(&self) -> &'a [DeclaredAccess] {
        self.accesses
    }
}

/// One case of one pass in the flat tables of a `BoundForm`: a range of each table.
#[derive(Clone, Debug)]
struct CaseRanges {
    bound: Range<usize>,
    entry: Range<usize>,
    /// The cuts at its entry on heaps a form before used; `entry` when it touches first no
    /// transient without a cut of alias.
    taking_over: Range<usize>,
    exit: Range<usize>,
    accesses: Range<usize>,
    colors: Range<usize>,
    depth: Option<DepthAttachment>,
    current: Range<usize>,
}

/// A form bound to the objects of the card: per pass, one case per place of its kept tapes, every
/// case of every pass in the same flat tables.
#[derive(Clone, Debug, Default)]
pub struct BoundForm {
    /// For each pass, its first case in `cases` and its count of cases, at least one.
    passes: Vec<(usize, u32)>,
    cases: Vec<CaseRanges>,
    bound: Vec<Bound>,
    cuts: Vec<SyncCut>,
    accesses: Vec<DeclaredAccess>,
    colors: Vec<ColorAttachment>,
    current: Vec<CurrentPlace>,
    first: FirstLayouts,
}

impl BoundForm {
    /// What lays its textures just made out, at the head of its first image.
    pub(crate) fn first_layouts(&self) -> &FirstLayouts {
        &self.first
    }

    /// What the pass at `position` reads at the case `case` (modulo its cases).
    pub fn case(&self, position: usize, case: u32) -> Option<BoundCase<'_>> {
        let &(first, count) = self.passes.get(position)?;
        let rank = first.checked_add(usize::try_from(case % count).ok()?)?;
        let ranges = self.cases.get(rank)?;
        Some(BoundCase {
            rank,
            bound: self.bound.get(ranges.bound.clone())?,
            entry: self.cuts.get(ranges.entry.clone())?,
            taking_over: self.cuts.get(ranges.taking_over.clone())?,
            exit: self.cuts.get(ranges.exit.clone())?,
            accesses: self.accesses.get(ranges.accesses.clone())?,
            colors: self.colors.get(ranges.colors.clone())?,
            depth: ranges.depth,
            current: self.current.get(ranges.current.clone())?,
        })
    }

    /// Checks that each pass of `form` declares at most `place` buffers and textures, the whole
    /// place of a list of the device: past it, the card would skip the pass at every image.
    ///
    /// # Errors
    ///
    /// `render_graph.pass_over_declared`, naming the first such pass.
    pub(crate) fn check_declared(
        &self,
        form: &CompiledRenderGraph,
        place: u32,
    ) -> Result<(), RenderGraphError> {
        for (pass, &(first, count)) in form.passes.iter().zip(&self.passes) {
            let cases = self.cases.iter().skip(first);
            for case in cases.take(usize::try_from(count).unwrap_or(usize::MAX)) {
                let accesses = t3dd_base::saturated_u32(case.accesses.len());
                if accesses > place {
                    return Err(RenderGraphError::PassOverDeclared {
                        pass: pass.name,
                        accesses,
                        place,
                    });
                }
            }
        }
        Ok(())
    }

    /// Whether the case of rank `rank` has cuts of its own on heaps a form before used.
    pub(crate) fn takes_over(&self, rank: usize) -> bool {
        self.cases
            .get(rank)
            .is_some_and(|ranges| ranges.taking_over != ranges.entry)
    }
}

/// Fixed (structure): the lists of a case a unit may write: its uses, its cuts at the entry, on
/// heaps a form before used and at the exit, its header, its colour targets.
const CASE_LISTS: usize = 6;

/// The lists of one unit that touches a current import: those of its case copied, the texture of
/// the image written in its places. Its room is reserved with the form: an image allocates
/// nothing.
#[derive(Debug, Default)]
pub(crate) struct CasePatch {
    bound: Vec<Bound>,
    entry: Vec<SyncCut>,
    taking_over: Vec<SyncCut>,
    exit: Vec<SyncCut>,
    accesses: Vec<DeclaredAccess>,
    colors: Vec<ColorAttachment>,
}

impl CasePatch {
    /// The room of a unit of the pass at `position` of `form`, any of its cases.
    pub(crate) fn of(form: &BoundForm, position: usize) -> Self {
        let mut room = [0usize; CASE_LISTS];
        let cases = form.passes.get(position).map_or(0, |&(_, count)| count);
        for case in (0..cases).filter_map(|case| form.case(position, case)) {
            // A first entry may add a change of layout per place of a use.
            let entries = case
                .current
                .iter()
                .filter(|place| matches!(place.list, PlaceIn::Bound(_)))
                .count();
            let sizes = [
                case.bound.len(),
                case.entry.len() + entries,
                case.taking_over.len() + entries,
                case.exit.len(),
                case.accesses.len(),
                case.colors.len(),
            ];
            for (most, size) in room.iter_mut().zip(sizes) {
                *most = size.max(*most);
            }
        }
        let [bound, entry, taking_over, exit, accesses, colors] = room;
        Self {
            bound: Vec::with_capacity(bound),
            entry: Vec::with_capacity(entry),
            taking_over: Vec::with_capacity(taking_over),
            exit: Vec::with_capacity(exit),
            accesses: Vec::with_capacity(accesses),
            colors: Vec::with_capacity(colors),
        }
    }

    /// The case `case` of the pass at `position` with the textures `current` of this image in
    /// its places; the first entry of a texture without content leaves from an undefined layout.
    pub(crate) fn fill<'p>(
        &'p mut self,
        case: &BoundCase<'_>,
        current: &CurrentSlots,
        position: usize,
    ) -> BoundCase<'p> {
        copy_into(&mut self.bound, case.bound);
        copy_into(&mut self.entry, case.entry);
        copy_into(&mut self.taking_over, case.taking_over);
        copy_into(&mut self.exit, case.exit);
        copy_into(&mut self.accesses, case.accesses);
        copy_into(&mut self.colors, case.colors);
        let own = case.has_own_taking_over();
        for place in case.current {
            let Some(texture) = current.texture(place.resource).map(|read| read.texture) else {
                continue;
            };
            match place.list {
                PlaceIn::Bound(_) => {
                    if let Some(Bound::Texture { texture: slot, .. }) = self.bound.get_mut(place.at)
                    {
                        *slot = texture;
                    }
                }
                PlaceIn::Entry => {
                    name_texture(self.entry.get_mut(place.at), texture);
                    if !own {
                        name_texture(self.taking_over.get_mut(place.at), texture);
                    }
                }
                PlaceIn::TakingOver => name_texture(self.taking_over.get_mut(place.at), texture),
                PlaceIn::Exit => name_texture(self.exit.get_mut(place.at), texture),
                PlaceIn::Access => {
                    if let Some(access) = self.accesses.get_mut(place.at) {
                        access.resource = DeviceObject::Texture(texture);
                    }
                }
                PlaceIn::Color => {
                    if let Some(color) = self.colors.get_mut(place.at) {
                        color.target = TextureRegion::corner(texture);
                    }
                }
            }
        }
        for place in case.current {
            if let PlaceIn::Bound(layout) = place.list
                && current.enters_first_at(place.resource, position)
                && let Some(read) = current.texture(place.resource)
            {
                enter_without_content(&mut self.entry, read.texture, layout);
                enter_without_content(&mut self.taking_over, read.texture, layout);
            }
        }
        BoundCase {
            rank: case.rank,
            bound: &self.bound,
            entry: &self.entry,
            taking_over: &self.taking_over,
            exit: &self.exit,
            accesses: &self.accesses,
            colors: &self.colors,
            depth: case.depth,
            current: &[],
        }
    }
}

/// `from` copied into `list`, emptied first: within its room, nothing allocated.
fn copy_into<T: Copy>(list: &mut Vec<T>, from: &[T]) {
    list.clear();
    list.extend_from_slice(from);
}

/// Writes `texture` as the texture the cut `cut` names.
fn name_texture(cut: Option<&mut SyncCut>, texture: TextureId) {
    if let Some(SyncCut::Layout { texture: slot, .. } | SyncCut::Discard { texture: slot }) = cut {
        *slot = texture;
    }
}

/// Makes the first change of layout of `texture` in `cuts` leave from an undefined layout, or
/// adds one to `layout`, the layout its use needs, when the import enters in it already.
fn enter_without_content(cuts: &mut Vec<SyncCut>, texture: TextureId, layout: Layout) {
    let first = cuts.iter_mut().find_map(|cut| match cut {
        SyncCut::Layout {
            texture: named,
            from,
            ..
        } if *named == texture => Some(from),
        _ => None,
    });
    match first {
        Some(from) => *from = Layout::Undefined,
        None => cuts.push(SyncCut::Layout {
            texture,
            range: SubresourceRange::FIRST_LEVEL,
            from: Layout::Undefined,
            to: layout,
        }),
    }
}

/// The object of `resource` of `form` at the case `case` of a pass of cycle `cycle`: within the
/// cycle, the one of the case of image in flight for a varying import, the layer of this image or
/// of the one before for a history; past the cycle, the object of the region of the image for a
/// transient of an arena per image in flight; the one object otherwise.
fn object_at(
    form: &CompiledRenderGraph,
    objects: &[Vec<CardObject>],
    resource: u32,
    case: u32,
    cycle: u32,
) -> Result<CardObject, RenderGraphError> {
    let list = objects
        .get(usize::try_from(resource).unwrap_or(usize::MAX))
        .filter(|list| !list.is_empty())
        .ok_or(RenderGraphError::UnknownResource)?;
    // Never empty, by the filter above.
    let count = t3dd_base::saturated_u32(list.len());
    let cycle = cycle.max(1);
    let (within, turn) = (case % cycle, case / cycle);
    let pick = match form
        .resource(resource)
        .map(|entry| (&entry.origin, entry.role))
    {
        // The layer of the image before: one behind the layer of this image.
        Some((ResourceOrigin::HistoryPrevious(..), _)) => (within % count + count - 1) % count,
        // One object per region of the upload ring: the one of the region of the image.
        Some((_, ResourceRole::Transient)) => turn % count,
        _ => within % count,
    };
    list.get(usize::try_from(pick).unwrap_or(usize::MAX))
        .copied()
        .ok_or(RenderGraphError::UnknownResource)
}

/// The cut `cut` of `form` as the card names it, at the case `case`; `None` for a discard of a
/// buffer, which no API reads.
fn card_cut(
    form: &CompiledRenderGraph,
    objects: &[Vec<CardObject>],
    cut: FormCut,
    (case, cycle): (u32, u32),
) -> Result<Option<SyncCut>, RenderGraphError> {
    Ok(match cut {
        FormCut::Stages {
            before,
            after,
            before_access,
            after_access,
        } => Some(SyncCut::Stages {
            before,
            after,
            before_access,
            after_access,
        }),
        FormCut::Layout {
            resource,
            range,
            from,
            to,
        } => match object_at(form, objects, resource, case, cycle)? {
            CardObject::Texture { texture, .. } | CardObject::Current { blank: texture, .. } => {
                Some(SyncCut::Layout {
                    texture,
                    range,
                    from,
                    to,
                })
            }
            CardObject::Buffer { .. } => None,
        },
        FormCut::Alias { before, after } => Some(SyncCut::Alias {
            before: before
                .map(|before| object_at(form, objects, before, case, cycle).map(CardObject::device))
                .transpose()?,
            after: object_at(form, objects, after, case, cycle)?.device(),
        }),
        FormCut::Discard { resource } => match object_at(form, objects, resource, case, cycle)? {
            CardObject::Texture { texture, .. } | CardObject::Current { blank: texture, .. } => {
                Some(SyncCut::Discard { texture })
            }
            CardObject::Buffer { .. } => None,
        },
    })
}

/// The current import whose texture the cut `cut` of `form` names; `None` for any other cut.
fn current_named(form: &CompiledRenderGraph, cut: FormCut) -> Option<u32> {
    let (FormCut::Layout { resource, .. } | FormCut::Discard { resource }) = cut else {
        return None;
    };
    form.resource(resource)?.origin.current().map(|_| resource)
}

/// The cuts of a form being bound, each with the current import it names.
#[derive(Default)]
struct BoundCuts {
    cuts: Vec<SyncCut>,
    /// By the rank of the cut: the current import it names.
    named: Vec<Option<u32>>,
}

impl BoundCuts {
    /// The cuts so far.
    fn len(&self) -> usize {
        self.cuts.len()
    }

    /// Adds `cut`, which names the current import `named`.
    fn push(&mut self, cut: SyncCut, named: Option<u32>) {
        self.cuts.push(cut);
        self.named.push(named);
    }

    /// Adds the cuts `cuts` of `form` as the card names them, at the case and the cycle `turn`.
    fn extend(
        &mut self,
        form: &CompiledRenderGraph,
        objects: &[Vec<CardObject>],
        cuts: &[FormCut],
        turn: (u32, u32),
    ) -> Result<(), RenderGraphError> {
        for &cut in cuts {
            if let Some(card) = card_cut(form, objects, cut, turn)? {
                self.push(card, current_named(form, cut));
            }
        }
        Ok(())
    }

    /// Adds again each cut of the range `range` that `keep` keeps.
    fn repeat(&mut self, range: Range<usize>, keep: impl Fn(&SyncCut) -> bool) {
        for at in range {
            if let (Some(&cut), Some(&named)) = (self.cuts.get(at), self.named.get(at))
                && keep(&cut)
            {
                self.push(cut, named);
            }
        }
    }

    /// The places of the range `range` that name a current import, in the list `list`.
    fn places(
        &self,
        range: Range<usize>,
        list: PlaceIn,
    ) -> impl Iterator<Item = CurrentPlace> + '_ {
        self.named
            .get(range)
            .unwrap_or(&[])
            .iter()
            .enumerate()
            .filter_map(move |(at, named)| {
                named.map(|resource| CurrentPlace { list, at, resource })
            })
    }
}

/// Fixed (structure): the word of textures no image laid out: no form has the number zero.
const NOT_LAID_OUT: u64 = 0;
/// Fixed (structure): the word of textures an image that ran laid out: no form has this number.
const LAID_OUT: u64 = u64::MAX;

/// What lays the textures of a form just made out, once: the cuts, and the accesses their tape
/// declares. A clone is of the same textures: it knows what the others laid out.
#[derive(Clone, Debug, Default)]
pub(crate) struct FirstLayouts {
    pub(crate) cuts: Vec<SyncCut>,
    pub(crate) accesses: Vec<DeclaredAccess>,
    /// `NOT_LAID_OUT`, `LAID_OUT`, or the number of the form whose last image poses the cuts, how it
    /// ended not read yet. Written by the plans of the images of one output, one at a time.
    laid_by: Arc<AtomicU64>,
}

impl FirstLayouts {
    /// Reads how the image that posed the cuts ended: `before`, the last of the output, which `ran`
    /// or not. By every plan, first: one atomic load once the textures are laid out, or without any.
    pub(crate) fn settle(&self, before: &ImageEnd, ran: bool) {
        let form = self.laid_by.load(Ordering::Relaxed);
        if form == NOT_LAID_OUT || form == LAID_OUT {
            return;
        }
        // The image of another form came between: how that one ended is lost, and it says nothing.
        let laid = ran && before.form == form;
        self.laid_by.store(
            if laid { LAID_OUT } else { NOT_LAID_OUT },
            Ordering::Relaxed,
        );
    }

    /// What the head of an image of the form `form` poses; `None` once an image that ran did.
    pub(crate) fn due(&self, form: u64) -> Option<&Self> {
        if self.cuts.is_empty() || self.laid_by.load(Ordering::Relaxed) == LAID_OUT {
            return None;
        }
        self.laid_by.store(form, Ordering::Relaxed);
        Some(self)
    }
}

/// The changes of layout that put the layers of every history of `form` and every texture it
/// keeps or exports, just made by the card, in the layout their first image assumes they left
/// the image before with: from a content undefined, once, at the head of that image (R1.55). Each is
/// declared written by the stages of the use it enters with: the first pass that touches it waits
/// for them, as at every image. Nothing under an API without layouts.
pub(crate) fn first_layouts(
    form: &CompiledRenderGraph,
    objects: &[Vec<CardObject>],
) -> FirstLayouts {
    let mut first = FirstLayouts::default();
    if !has_layouts(form.api) {
        return first;
    }
    let mut waiting = (StageMask::NONE, AccessMask::NONE);
    // The layers of a history, a texture kept or exported: made with each form, they enter
    // its first image as the image before would have left them.
    for (resource, list) in form.resources.iter().zip(objects) {
        let kept_texture = resource.role == ResourceRole::Kept && resource.origin.is_texture();
        if resource.role != ResourceRole::HistoryCurrent && !kept_texture {
            continue;
        }
        let Some(entering) = entering_access(resource.role, resource.enter, resource.leave) else {
            continue;
        };
        let (mips, layers) = origin_levels(&resource.origin);
        for object in list {
            let CardObject::Texture { texture, .. } = *object else {
                continue;
            };
            first.cuts.push(SyncCut::Layout {
                texture,
                range: SubresourceRange {
                    first_mip: 0,
                    mips,
                    first_layer: 0,
                    layers,
                },
                from: Layout::Undefined,
                to: entering.layout,
            });
            first.accesses.push(DeclaredAccess {
                resource: DeviceObject::Texture(texture),
                stages: entering.stages,
                accesses: entering.accesses,
                writes: true,
            });
            waiting = (
                waiting.0.with(entering.stages),
                waiting.1.with(entering.accesses),
            );
        }
    }
    if !waiting.0.is_empty() {
        // The changes run before the stages the first passes wait for.
        first.cuts.insert(
            0,
            SyncCut::Stages {
                before: StageMask::ALL,
                after: waiting.0,
                before_access: AccessMask::NONE,
                after_access: waiting.1,
            },
        );
    }
    first
}

/// The cuts at the entry of the pass at `position`, at `case` of its cycle `cycle`, the first time
/// it runs on heaps a form before used: the cuts of stages of its entry `entry` (a range of
/// `cuts`), a cut of alias from « everything before » for each transient it touches first that
/// has none (its bytes held, at the image before, by an object of the form before), then the rest
/// of its entry, pushed on `cuts`: their range. `entry` itself when there is no such transient.
fn taking_over(
    form: &CompiledRenderGraph,
    objects: &[Vec<CardObject>],
    needs_alias: &[bool],
    (position, case, cycle): (usize, u32, u32),
    entry: Range<usize>,
    cuts: &mut BoundCuts,
) -> Result<Range<usize>, RenderGraphError> {
    let here = t3dd_base::saturated_u32(position);
    let first_here = |resource: u32| {
        let index = usize::try_from(resource).unwrap_or(usize::MAX);
        !needs_alias.get(index).copied().unwrap_or(true)
            && form.resource(resource).is_some_and(|entry| {
                entry.placed.is_some() && entry.life.map(|life| life[0]) == Some(here)
            })
    };
    let uses = form.uses_at(position);
    if !uses.iter().any(|used| first_here(used.resource)) {
        return Ok(entry);
    }
    let start = cuts.len();
    let is_stages = |cut: &SyncCut| matches!(cut, SyncCut::Stages { .. });
    cuts.repeat(entry.clone(), is_stages);
    for used in uses.iter().filter(|used| first_here(used.resource)) {
        let after = object_at(form, objects, used.resource, case, cycle)?.device();
        let posed = cuts.cuts.get(start..).is_some_and(|mine| {
            mine.iter()
                .any(|cut| matches!(cut, SyncCut::Alias { after: other, .. } if *other == after))
        });
        if !posed {
            let alias = SyncCut::Alias {
                before: None,
                after,
            };
            cuts.push(alias, None);
        }
    }
    cuts.repeat(entry, |cut| !is_stages(cut));
    Ok(start..cuts.len())
}

/// Binds `form` to `objects`, the objects of the card of each of its resources by rank: one for
/// a resource of one object, one per case of image in flight for a varying import, one per layer
/// for the two resources of a history (the same list for both), one per region of the upload
/// ring for a transient of an arena per image in flight.
///
/// # Errors
///
/// `render_graph.unknown_resource` when a resource a pass uses has no object.
pub fn bind(
    form: &CompiledRenderGraph,
    objects: &[Vec<CardObject>],
) -> Result<BoundForm, RenderGraphError> {
    let mut bound = BoundForm {
        passes: Vec::with_capacity(form.passes.len()),
        ..BoundForm::default()
    };
    let needs_alias = aliased(
        form.resources.iter().map(|resource| resource.placed),
        form.scope,
    );
    let mut cuts = BoundCuts::default();
    // The current import each line of the header of a case names, by its rank.
    let mut declared: Vec<Option<u32>> = Vec::new();
    for (position, pass) in form.passes.iter().enumerate() {
        let places = pass.kept_places.max(1);
        bound.passes.push((bound.cases.len(), places));
        let uses = form.uses_at(position);
        for case in 0..places {
            let bound_start = bound.bound.len();
            let accesses_start = bound.accesses.len();
            let colors_start = bound.colors.len();
            let current_start = bound.current.len();
            let mut depth = None;
            declared.clear();
            for used in uses {
                let object = object_at(form, objects, used.resource, case, pass.cycle)?;
                let current = matches!(object, CardObject::Current { .. }).then_some(used.resource);
                let mut note = |list: PlaceIn, at: usize| {
                    bound.current.extend(current.map(|resource| CurrentPlace {
                        list,
                        at,
                        resource,
                    }));
                };
                note(
                    PlaceIn::Bound(used.access.layout),
                    bound.bound.len() - bound_start,
                );
                if matches!(used.kind, UseKind::Color { .. }) {
                    note(PlaceIn::Color, bound.colors.len() - colors_start);
                }
                bound.bound.push(object.bound());
                if let CardObject::Texture { texture, .. }
                | CardObject::Current { blank: texture, .. } = object
                {
                    let target = TextureRegion::corner(texture);
                    match used.kind {
                        UseKind::Color { load, store } => bound.colors.push(ColorAttachment {
                            target,
                            load,
                            store,
                        }),
                        UseKind::Depth { load, store, .. } => {
                            depth = Some(DepthAttachment {
                                target,
                                load,
                                store,
                            });
                        }
                        _ => {}
                    }
                }
                let device = object.device();
                // Two current imports hold the same blank object: told apart by their rank.
                let same = bound
                    .accesses
                    .get_mut(accesses_start..)
                    .into_iter()
                    .flatten()
                    .zip(&declared)
                    .find(|(access, named)| access.resource == device && **named == current)
                    .map(|(access, _)| access);
                match same {
                    Some(access) => {
                        access.stages = access.stages.with(used.access.stages);
                        access.accesses = access.accesses.with(used.access.accesses);
                        access.writes |= used.access.writes;
                    }
                    None => {
                        bound.accesses.push(DeclaredAccess {
                            resource: device,
                            stages: used.access.stages,
                            accesses: used.access.accesses,
                            writes: used.access.writes,
                        });
                        declared.push(current);
                    }
                }
            }
            let turn = (case, pass.cycle);
            let entry_start = cuts.len();
            cuts.extend(form, objects, form.entry_at(position), turn)?;
            let exit_start = cuts.len();
            cuts.extend(form, objects, form.exit_at(position), turn)?;
            let exit_end = cuts.len();
            let taking_over = taking_over(
                form,
                objects,
                &needs_alias,
                (position, case, pass.cycle),
                entry_start..exit_start,
                &mut cuts,
            )?;
            let entry = entry_start..exit_start;
            let own = (taking_over != entry).then(|| taking_over.clone());
            let named = cuts
                .places(entry, PlaceIn::Entry)
                .chain(cuts.places(own.unwrap_or(0..0), PlaceIn::TakingOver))
                .chain(cuts.places(exit_start..exit_end, PlaceIn::Exit));
            bound.current.extend(named);
            let lines = declared.iter().enumerate().filter_map(|(at, named)| {
                named.map(|resource| CurrentPlace {
                    list: PlaceIn::Access,
                    at,
                    resource,
                })
            });
            bound.current.extend(lines);
            bound.cases.push(CaseRanges {
                bound: bound_start..bound.bound.len(),
                entry: entry_start..exit_start,
                taking_over,
                exit: exit_start..exit_end,
                accesses: accesses_start..bound.accesses.len(),
                colors: colors_start..bound.colors.len(),
                depth,
                current: current_start..bound.current.len(),
            });
        }
    }
    bound.cuts = cuts.cuts;
    bound.first = first_layouts(form, objects);
    Ok(bound)
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::name_key;
    use t3dd_gpu::{ApiFamily, LoadAction, StoreAction, TextureFormat};

    use super::*;
    use crate::compile::{CompileInput, compile};
    use crate::declare::{
        ContributionId, DeclaredHistory, ImportedTexture, PassSetBuilder, ReadStage, Use,
    };
    use crate::image_tests::small_input;
    use crate::test_kit::{Flat, Nothing, clear_pass, whole};

    /// The texture of rank `rank`.
    fn handle(rank: u32) -> TextureId {
        TextureId::from_raw(t3dd_base::test_support::handle_at(rank))
    }

    /// A contribution and its history `taa` of two layers, of the output's extent.
    fn taa_history() -> (PassSetBuilder, DeclaredHistory) {
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let history = builder.history(name_key("taa"), &whole(TextureFormat::Rgba16Float), 2);
        (builder, history)
    }

    /// The texture of rank `rank`, its view at the same index.
    fn texture(rank: u32) -> CardObject {
        CardObject::Texture {
            texture: handle(rank),
            index: BindIndex(rank),
        }
    }

    /// A history read at its layer before and written at its layer now, into a varying output:
    /// each case of a pass names the objects of its case. Fault seen failing: the layer before
    /// taken as the layer now, the history read where it is written.
    #[test]
    fn each_case_names_the_objects_of_its_case() -> Result<(), RenderGraphError> {
        let (mut builder, history) = taa_history();
        let out = builder.import_texture(
            name_key("window"),
            ImportedTexture::Varying(vec![handle(10), handle(11)]),
            Use::Present,
            Use::Present,
        );
        let mut pass = builder.pass(name_key("resolve"));
        let before = pass.previous(history, ReadStage::Compute);
        pass.current(history);
        pass.record(Box::new(Nothing));
        clear_pass(&mut builder, "show", out, Box::new(Nothing));
        let form = compile(&[builder.finish()?], &small_input(ApiFamily::Vulkan), &Flat)?;
        let layers = vec![texture(1), texture(2)];
        let objects = vec![layers.clone(), layers, vec![texture(10), texture(11)]];
        let bound = bind(&form, &objects)?;
        for layer in 0..2u32 {
            let case = bound
                .case(0, layer)
                .ok_or(RenderGraphError::UnknownResource)?;
            let read = usize::from(before.token().rank());
            let expected = BindIndex(1 + (layer + 1) % 2);
            assert_eq!(
                case.bound.get(read),
                Some(&Bound::Texture {
                    texture: handle(expected.0),
                    index: expected
                }),
                "layer {layer}"
            );
            assert_eq!(case.accesses().len(), 2, "one line of header per object");
        }
        let shown = bound.case(1, 1).ok_or(RenderGraphError::UnknownResource)?;
        assert!(
            shown
                .accesses()
                .iter()
                .any(|access| access.resource == DeviceObject::Texture(handle(11))),
            "the second case names the second output"
        );
        Ok(())
    }

    /// A pass that reads a varying import of three cases and a history of two layers takes, at
    /// each image, the import of its case and the layers of its turn: its places are the least
    /// common multiple of both. Fault seen failing: the layer taken at the case of the import,
    /// the history read at the layer it writes one image in three.
    #[test]
    fn a_pass_of_an_import_and_a_history_takes_each_at_its_turn() -> Result<(), RenderGraphError> {
        let (mut builder, history) = taa_history();
        let out = builder.import_texture(
            name_key("window"),
            ImportedTexture::Varying(vec![handle(10), handle(11), handle(12)]),
            Use::Undefined,
            Use::Present,
        );
        let mut pass = builder.pass(name_key("resolve"));
        let before = pass.previous(history, ReadStage::Fragment);
        pass.current(history);
        let shown = pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        pass.record(Box::new(Nothing));
        let form = compile(
            &[builder.finish()?],
            &CompileInput {
                images_in_flight: 3,
                ..small_input(ApiFamily::Vulkan)
            },
            &Flat,
        )?;
        let layers = vec![texture(1), texture(2)];
        let objects = vec![
            layers.clone(),
            layers,
            vec![texture(10), texture(11), texture(12)],
        ];
        let bound = bind(&form, &objects)?;
        let pass = form
            .passes
            .first()
            .ok_or(RenderGraphError::UnknownResource)?;
        assert_eq!(pass.kept_places, 6);
        for image in 0..12u64 {
            let facts = crate::record::ImageFacts {
                image,
                ..crate::record::ImageFacts::default()
            };
            let case = crate::image::ImagePlan::case_of(pass, &facts);
            let case = bound
                .case(0, case)
                .ok_or(RenderGraphError::UnknownResource)?;
            let index_of =
                |token: crate::declare::UseToken| match case.bound.get(usize::from(token.rank())) {
                    Some(Bound::Texture { index, .. }) => index.0,
                    _ => u32::MAX,
                };
            let turn = u32::try_from(image % 2).unwrap_or(0);
            assert_eq!(
                index_of(shown.token()),
                10 + u32::try_from(image % 3).unwrap_or(0),
                "image {image}"
            );
            assert_eq!(
                index_of(before.token()),
                1 + (turn + 1) % 2,
                "image {image}"
            );
        }
        Ok(())
    }

    /// The layers of a history and a texture exported, just made, enter their first image from a
    /// content undefined, in the layout the form assumes, before the stages its passes wait for: what
    /// the form bound to them holds. Fault seen failing: the first image of a form changing the
    /// layout of a texture from the layout of a read it never had.
    #[test]
    fn the_layers_of_a_new_history_are_laid_out_once() -> Result<(), RenderGraphError> {
        let (mut builder, history) = taa_history();
        let mut pass = builder.pass(name_key("resolve"));
        pass.previous(history, ReadStage::Compute);
        pass.current(history);
        pass.record(Box::new(Nothing));
        let set = builder.finish()?;
        let layers = vec![texture(1), texture(2)];
        let objects = vec![layers.clone(), layers];
        let form = compile(
            core::slice::from_ref(&set),
            &small_input(ApiFamily::Vulkan),
            &Flat,
        )?;
        let waited = |after| SyncCut::Stages {
            before: StageMask::ALL,
            after,
            before_access: AccessMask::NONE,
            after_access: AccessMask::SHADER_READ,
        };
        let bound = bind(&form, &objects)?;
        let FirstLayouts { cuts, accesses, .. } = bound.first_layouts();
        let Some((stages, layers)) = cuts.split_first() else {
            panic!("the layers laid out");
        };
        let shaders = StageMask::VERTEX
            .with(StageMask::FRAGMENT)
            .with(StageMask::COMPUTE);
        assert_eq!(*stages, waited(shaders), "every reader of a history");
        assert_eq!(layers.len(), 2, "each layer once: {cuts:?}");
        assert_eq!(accesses.len(), 2);
        assert!(layers.iter().all(|cut| matches!(
            cut,
            SyncCut::Layout {
                from: Layout::Undefined,
                to: Layout::ShaderRead,
                ..
            }
        )));
        let mut builder = PassSetBuilder::new(ContributionId(2), 0);
        let view = builder.texture(name_key("view"), &whole(TextureFormat::Rgba16Float));
        builder.export_texture(view, Use::Sampled(ReadStage::Fragment))?;
        clear_pass(&mut builder, "draw", view, Box::new(Nothing));
        let kept = compile(&[builder.finish()?], &small_input(ApiFamily::Vulkan), &Flat)?;
        assert_eq!(
            first_layouts(&kept, &[vec![texture(3)]]).cuts,
            [
                waited(StageMask::FRAGMENT),
                SyncCut::Layout {
                    texture: handle(3),
                    range: SubresourceRange::FIRST_LEVEL,
                    from: Layout::Undefined,
                    to: Layout::ShaderRead,
                }
            ],
            "an export, made with its form, laid out once"
        );
        let metal = compile(&[set], &small_input(ApiFamily::Metal), &Flat)?;
        assert!(first_layouts(&metal, &objects).cuts.is_empty());
        Ok(())
    }
}

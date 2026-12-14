//! The form bound to the objects of the card (§3.7 point 1, §3.11, §6): once the point of service
//! made the objects a form asks (its transients placed in the arena, its kept resources, the
//! views of each), each pass gets, per case of image in flight, per layer of history and per
//! region of the upload ring for a transient of an arena per image in flight, what an
//! image only reads: the index of each use, the cuts of its boundary as the card names them, and
//! the header of its tape (its resources and their accesses). Off the image; the image poses
//! these lists, one write each.

use core::ops::Range;

use t3dd_gpu::{
    AccessMask, BindIndex, BufferId, BufferRange, BufferRef, ColorAttachment, DeclaredAccess,
    DepthAttachment, DeviceObject, Layout, StageMask, SubresourceRange, SyncCut, TextureId,
    TextureRegion,
};

use crate::compile::CompiledRenderGraph;
use crate::compile::cuts::{FormCut, aliased, entering_access, has_layouts, origin_levels};
use crate::compile::graph::ResourceRole;
use crate::declare::{ResourceOrigin, UseKind};
use crate::error::RenderGraphError;
use crate::record::Bound;

/// One object of the card for a resource of a form, and the index a shader reads it by.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CardObject {
    /// A texture.
    Texture {
        /// The texture.
        texture: TextureId,
        /// The index of its view.
        index: BindIndex,
    },
    /// A buffer.
    Buffer {
        /// The buffer.
        buffer: BufferId,
        /// The index of its view.
        index: BindIndex,
        /// Its bytes.
        bytes: u64,
    },
}

impl CardObject {
    /// The object as the cuts name it.
    const fn device(self) -> DeviceObject {
        match self {
            Self::Texture { texture, .. } => DeviceObject::Texture(texture),
            Self::Buffer { buffer, .. } => DeviceObject::Buffer(buffer),
        }
    }

    /// What a use of it resolves to.
    const fn bound(self) -> Bound {
        match self {
            Self::Texture { texture, index } => Bound::Texture { texture, index },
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
}

impl BoundForm {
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
        })
    }

    /// Whether the case of rank `rank` has cuts of its own on heaps a form before used.
    pub(crate) fn takes_over(&self, rank: usize) -> bool {
        self.cases
            .get(rank)
            .is_some_and(|ranges| ranges.taking_over != ranges.entry)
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
    let count = u32::try_from(list.len()).unwrap_or(u32::MAX);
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
            CardObject::Texture { texture, .. } => Some(SyncCut::Layout {
                texture,
                range,
                from,
                to,
            }),
            CardObject::Buffer { .. } => None,
        },
        FormCut::Alias { before, after } => Some(SyncCut::Alias {
            before: before
                .map(|before| object_at(form, objects, before, case, cycle).map(CardObject::device))
                .transpose()?,
            after: object_at(form, objects, after, case, cycle)?.device(),
        }),
        FormCut::Discard { resource } => match object_at(form, objects, resource, case, cycle)? {
            CardObject::Texture { texture, .. } => Some(SyncCut::Discard { texture }),
            CardObject::Buffer { .. } => None,
        },
    })
}

/// The changes of layout that put the layers of every history of `form` and every texture it
/// keeps or exports, just made by the card, in the layout their first image assumes they left
/// the image before with: from a content undefined, once, off the image; and the accesses their
/// tape declares. Nothing under an API without layouts.
pub(crate) fn first_layouts(
    form: &CompiledRenderGraph,
    objects: &[Vec<CardObject>],
) -> (Vec<SyncCut>, Vec<DeclaredAccess>) {
    let mut cuts = Vec::new();
    let mut accesses = Vec::new();
    if !has_layouts(form.api) {
        return (cuts, accesses);
    }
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
            cuts.push(SyncCut::Layout {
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
            accesses.push(DeclaredAccess {
                resource: DeviceObject::Texture(texture),
                stages: StageMask::COPY,
                accesses: AccessMask::COPY_WRITE,
                writes: true,
            });
        }
    }
    (cuts, accesses)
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
    cuts: &mut Vec<SyncCut>,
) -> Result<Range<usize>, RenderGraphError> {
    let here = u32::try_from(position).unwrap_or(u32::MAX);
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
    for at in entry.clone() {
        if let Some(&cut) = cuts.get(at).filter(|cut| is_stages(cut)) {
            cuts.push(cut);
        }
    }
    for used in uses.iter().filter(|used| first_here(used.resource)) {
        let after = object_at(form, objects, used.resource, case, cycle)?.device();
        let posed = cuts.get(start..).is_some_and(|mine| {
            mine.iter()
                .any(|cut| matches!(cut, SyncCut::Alias { after: other, .. } if *other == after))
        });
        if !posed {
            cuts.push(SyncCut::Alias {
                before: None,
                after,
            });
        }
    }
    for at in entry {
        if let Some(&cut) = cuts.get(at).filter(|cut| !is_stages(cut)) {
            cuts.push(cut);
        }
    }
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
    for (position, pass) in form.passes.iter().enumerate() {
        let places = pass.kept_places.max(1);
        bound.passes.push((bound.cases.len(), places));
        let uses = form.uses_at(position);
        for case in 0..places {
            let bound_start = bound.bound.len();
            let accesses_start = bound.accesses.len();
            let colors_start = bound.colors.len();
            let mut depth = None;
            for used in uses {
                let object = object_at(form, objects, used.resource, case, pass.cycle)?;
                bound.bound.push(object.bound());
                if let CardObject::Texture { texture, .. } = object {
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
                match bound
                    .accesses
                    .get_mut(accesses_start..)
                    .and_then(|mine| mine.iter_mut().find(|access| access.resource == device))
                {
                    Some(access) => {
                        access.stages = access.stages.with(used.access.stages);
                        access.accesses = access.accesses.with(used.access.accesses);
                        access.writes |= used.access.writes;
                    }
                    None => bound.accesses.push(DeclaredAccess {
                        resource: device,
                        stages: used.access.stages,
                        accesses: used.access.accesses,
                        writes: used.access.writes,
                    }),
                }
            }
            let entry_start = bound.cuts.len();
            for &cut in form.entry_at(position) {
                bound
                    .cuts
                    .extend(card_cut(form, objects, cut, (case, pass.cycle))?);
            }
            let exit_start = bound.cuts.len();
            for &cut in form.exit_at(position) {
                bound
                    .cuts
                    .extend(card_cut(form, objects, cut, (case, pass.cycle))?);
            }
            let exit_end = bound.cuts.len();
            let taking_over = taking_over(
                form,
                objects,
                &needs_alias,
                (position, case, pass.cycle),
                entry_start..exit_start,
                &mut bound.cuts,
            )?;
            bound.cases.push(CaseRanges {
                bound: bound_start..bound.bound.len(),
                entry: entry_start..exit_start,
                taking_over,
                exit: exit_start..exit_end,
                accesses: accesses_start..bound.accesses.len(),
                colors: colors_start..bound.colors.len(),
                depth,
            });
        }
    }
    Ok(bound)
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::name_key;
    use t3dd_gpu::{ApiFamily, LoadAction, StoreAction, TextureFormat};

    use super::*;
    use crate::compile::{
        CompileInput, CutsMode, Footprint, FootprintSource, OrderMode, ResourceShape, compile,
    };
    use crate::declare::{
        ContributionId, DeclaredTextureDesc, Extent, ImportedTexture, PassSetBuilder, ReadStage,
        Use,
    };
    use crate::record::{PassContext, PassRecord, RecordFault};

    /// A pass that records nothing.
    struct Nothing;

    impl PassRecord for Nothing {
        fn record(
            &self,
            _ctx: &mut PassContext<'_>,
            _items: core::ops::Range<u32>,
        ) -> Result<(), RecordFault> {
            Ok(())
        }
    }

    /// Every resource a kibibyte.
    struct Flat;

    impl FootprintSource for Flat {
        fn footprint(&self, _shape: &ResourceShape) -> Footprint {
            Footprint {
                bytes: 1_024,
                align: 256,
            }
        }
    }

    /// The texture of rank `rank`.
    fn handle(rank: u32) -> TextureId {
        TextureId::from_raw(t3dd_base::RawHandle::new(rank, core::num::NonZeroU32::MIN))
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
        let desc = DeclaredTextureDesc {
            extent: Extent::OutputScaled { permille: 1_000 },
            format: TextureFormat::Rgba16Float,
            mips: 1,
            layers: 1,
            samples: 1,
        };
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let history = builder.history(name_key("taa"), &desc, 2);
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
        let mut pass = builder.pass(name_key("show"));
        pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        pass.record(Box::new(Nothing));
        let form = compile(
            &[builder.finish()?],
            &CompileInput {
                api: ApiFamily::Vulkan,
                order: OrderMode::Declared,
                cuts: CutsMode::Precise,
                alias: true,
                arena: crate::policy::ArenaScope::Device,
                capacity: [8, 8],
                images_in_flight: 2,
                regions: 2,
                budget_bytes: u64::MAX,
                warn_permille: 250,
                limit_passes: 64,
                limit_resources: 64,
                max_units: 4,
                block_align: 256,
            },
            &Flat,
        )?;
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
        let desc = DeclaredTextureDesc {
            extent: Extent::OutputScaled { permille: 1_000 },
            format: TextureFormat::Rgba16Float,
            mips: 1,
            layers: 1,
            samples: 1,
        };
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let history = builder.history(name_key("taa"), &desc, 2);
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
                api: ApiFamily::Vulkan,
                order: OrderMode::Declared,
                cuts: CutsMode::Precise,
                alias: true,
                arena: crate::policy::ArenaScope::Device,
                capacity: [8, 8],
                images_in_flight: 3,
                regions: 2,
                budget_bytes: u64::MAX,
                warn_permille: 250,
                limit_passes: 64,
                limit_resources: 64,
                max_units: 4,
                block_align: 256,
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
    /// content undefined, in the layout the form assumes: once, off the image. Fault seen failing:
    /// the first image of a form changing the layout of a texture from the layout of a read it
    /// never had.
    #[test]
    fn the_layers_of_a_new_history_are_laid_out_once() -> Result<(), RenderGraphError> {
        let desc = DeclaredTextureDesc {
            extent: Extent::OutputScaled { permille: 1_000 },
            format: TextureFormat::Rgba16Float,
            mips: 1,
            layers: 1,
            samples: 1,
        };
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let history = builder.history(name_key("taa"), &desc, 2);
        let mut pass = builder.pass(name_key("resolve"));
        pass.previous(history, ReadStage::Compute);
        pass.current(history);
        pass.record(Box::new(Nothing));
        let set = builder.finish()?;
        let input = |api| CompileInput {
            api,
            order: OrderMode::Declared,
            cuts: CutsMode::Precise,
            alias: true,
            arena: crate::policy::ArenaScope::Device,
            capacity: [8, 8],
            images_in_flight: 2,
            regions: 2,
            budget_bytes: u64::MAX,
            warn_permille: 250,
            limit_passes: 64,
            limit_resources: 64,
            max_units: 4,
            block_align: 256,
        };
        let layers = vec![texture(1), texture(2)];
        let objects = vec![layers.clone(), layers];
        let form = compile(
            core::slice::from_ref(&set),
            &input(ApiFamily::Vulkan),
            &Flat,
        )?;
        let (cuts, accesses) = first_layouts(&form, &objects);
        assert_eq!(cuts.len(), 2, "each layer once: {cuts:?}");
        assert_eq!(accesses.len(), 2);
        assert!(cuts.iter().all(|cut| matches!(
            cut,
            SyncCut::Layout {
                from: Layout::Undefined,
                to: Layout::ShaderRead,
                ..
            }
        )));
        let mut builder = PassSetBuilder::new(ContributionId(2), 0);
        let view = builder.texture(name_key("view"), &desc);
        builder.export_texture(view, Use::Sampled(ReadStage::Fragment))?;
        let mut pass = builder.pass(name_key("draw"));
        pass.color(view, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        pass.record(Box::new(Nothing));
        let kept = compile(&[builder.finish()?], &input(ApiFamily::Vulkan), &Flat)?;
        let (cuts, _) = first_layouts(&kept, &[vec![texture(3)]]);
        assert_eq!(
            cuts,
            [SyncCut::Layout {
                texture: handle(3),
                range: SubresourceRange::FIRST_LEVEL,
                from: Layout::Undefined,
                to: Layout::ShaderRead,
            }],
            "an export, made with its form, laid out once"
        );
        let metal = compile(&[set], &input(ApiFamily::Metal), &Flat)?;
        assert!(first_layouts(&metal, &objects).0.is_empty());
        Ok(())
    }
}

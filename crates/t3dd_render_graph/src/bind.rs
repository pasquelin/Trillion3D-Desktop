//! The form bound to the objects of the card (§3.7 point 1, §3.11, §6): once the point of service
//! made the objects a form asks (its transients placed in the arena, its kept resources, the
//! views of each), each pass gets, per case of image in flight or per layer of history, what an
//! image only reads: the index of each use, the cuts of its boundary as the card names them, and
//! the header of its tape (its resources and their accesses). Off the image; the image poses
//! these lists, one write each.

use t3dd_gpu::{
    BindIndex, BufferId, BufferRange, BufferRef, ColorAttachment, DeclaredAccess, DepthAttachment,
    DeviceObject, SyncCut, TextureId, TextureRegion,
};

use crate::compile::CompiledRenderGraph;
use crate::compile::cuts::FormCut;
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
            Self::Texture { index, .. } => Bound::Index(index),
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
/// its entry and at its exit; the header of its tape.
#[derive(Clone, Debug, Default)]
pub struct BoundCase {
    pub(crate) bound: Vec<Bound>,
    pub(crate) entry: Vec<SyncCut>,
    pub(crate) exit: Vec<SyncCut>,
    pub(crate) accesses: Vec<DeclaredAccess>,
    /// The colour targets of a render pass, in the order of their declaration.
    pub(crate) colors: Vec<ColorAttachment>,
    /// The depth target of a render pass.
    pub(crate) depth: Option<DepthAttachment>,
}

impl BoundCase {
    /// The cuts at the entry of the pass.
    pub fn entry(&self) -> &[SyncCut] {
        &self.entry
    }

    /// The cuts at the exit of the pass.
    pub fn exit(&self) -> &[SyncCut] {
        &self.exit
    }

    /// The resources the pass declares in the header of its tape, and their accesses.
    pub fn accesses(&self) -> &[DeclaredAccess] {
        &self.accesses
    }
}

/// A form bound to the objects of the card: per pass, one case per place of its kept tapes.
#[derive(Clone, Debug, Default)]
pub struct BoundForm {
    passes: Vec<Vec<BoundCase>>,
}

impl BoundForm {
    /// What the pass at `position` reads at the case `case` (modulo its cases).
    pub fn case(&self, position: usize, case: u32) -> Option<&BoundCase> {
        let cases = self.passes.get(position)?;
        let count = u32::try_from(cases.len()).ok()?.max(1);
        cases.get(usize::try_from(case % count).ok()?)
    }
}

/// The object of `resource` of `form` at the case `case` of a pass of `cases` cases: the one of
/// the case of image in flight for a varying import, the layer of this image or of the one before
/// for a history, the one object otherwise.
fn object_at(
    form: &CompiledRenderGraph,
    objects: &[Vec<CardObject>],
    resource: u32,
    case: u32,
) -> Result<CardObject, RenderGraphError> {
    let list = objects
        .get(usize::try_from(resource).unwrap_or(usize::MAX))
        .filter(|list| !list.is_empty())
        .ok_or(RenderGraphError::UnknownResource)?;
    let count = u32::try_from(list.len()).unwrap_or(1).max(1);
    let pick = match form.resource(resource).map(|entry| &entry.origin) {
        // The layer of the image before: one behind the layer of this image.
        Some(ResourceOrigin::HistoryPrevious(..)) => (case % count + count - 1) % count,
        _ => case % count,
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
    case: u32,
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
        } => match object_at(form, objects, resource, case)? {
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
                .map(|before| object_at(form, objects, before, case).map(CardObject::device))
                .transpose()?,
            after: object_at(form, objects, after, case)?.device(),
        }),
        FormCut::Discard { resource } => match object_at(form, objects, resource, case)? {
            CardObject::Texture { texture, .. } => Some(SyncCut::Discard { texture }),
            CardObject::Buffer { .. } => None,
        },
    })
}

/// Binds `form` to `objects`, the objects of the card of each of its resources by rank: one for
/// a resource of one object, one per case of image in flight for a varying import, one per layer
/// for the two resources of a history (the same list for both).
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
    };
    for (position, pass) in form.passes.iter().enumerate() {
        let mut cases = Vec::with_capacity(usize::try_from(pass.kept_places).unwrap_or(1));
        for case in 0..pass.kept_places.max(1) {
            let uses = form.uses_at(position);
            let mut one = BoundCase {
                bound: Vec::with_capacity(uses.len()),
                ..BoundCase::default()
            };
            for used in uses {
                let object = object_at(form, objects, used.resource, case)?;
                one.bound.push(object.bound());
                if let CardObject::Texture { texture, .. } = object {
                    let target = TextureRegion::corner(texture);
                    match used.kind {
                        UseKind::Color { load, store } => one.colors.push(ColorAttachment {
                            target,
                            load,
                            store,
                        }),
                        UseKind::Depth { load, store, .. } => {
                            one.depth = Some(DepthAttachment {
                                target,
                                load,
                                store,
                            });
                        }
                        _ => {}
                    }
                }
                let device = object.device();
                match one
                    .accesses
                    .iter_mut()
                    .find(|access| access.resource == device)
                {
                    Some(access) => {
                        access.stages = access.stages.with(used.access.stages);
                        access.accesses = access.accesses.with(used.access.accesses);
                        access.writes |= used.access.writes;
                    }
                    None => one.accesses.push(DeclaredAccess {
                        resource: device,
                        stages: used.access.stages,
                        accesses: used.access.accesses,
                        writes: used.access.writes,
                    }),
                }
            }
            for &cut in form.entry_at(position) {
                one.entry.extend(card_cut(form, objects, cut, case)?);
            }
            for &cut in form.exit_at(position) {
                one.exit.extend(card_cut(form, objects, cut, case)?);
            }
            cases.push(one);
        }
        bound.passes.push(cases);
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
                capacity: [8, 8],
                images_in_flight: 2,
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
                Some(&Bound::Index(expected)),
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
}

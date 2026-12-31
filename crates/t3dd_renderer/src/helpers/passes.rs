//! The passes of the section `Helpers` of a view: the copy of the records that changed, then one
//! draw per batch over the colour of the view. The order of the batches is that of who gave them:
//! one pass draws them all, whatever their kinds, so that a handle given after the grid lies on it.

use std::sync::Arc;

use t3dd_base::ErrorCode;
use t3dd_gpu::{DrawArgs, LoadAction, PipelineId, StoreAction};
use t3dd_render_graph::{
    BufferRead, CurrentTextures, DeclaredResource, ImageFacts, ImportedBuffer, OutputExtent,
    PassContext, PassRecord, PassSetBuilder, ReadStage, RecordFault, Stamp, TextureRead, Use,
};

use super::batch::{HelperDraw, HelperKind};
use super::card::HelperCard;
use crate::codes::HELPERS_NOT_ARRIVED;
use crate::scene::array::Allowance;
use crate::shaders::generated::HelperPush;
use crate::view::passes::{begin, fault, names, of_rank, stamp_of};
use crate::view::resources::ViewResources;
use crate::view::sections::ViewShape;

/// Fixed (format): the bits of a side in the stamp of the draws: a side has at most 2^16 pixels.
const SIDE_BITS: u32 = 17;
/// Fixed (format): the bits of the two sides there.
const EXTENT_BITS: u32 = 2 * SIDE_BITS;

/// The pipelines of the aids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HelperPipelines {
    /// `helper_vertex` and `helper_fragment`.
    pub items: PipelineId,
    /// `grid_vertex` and `grid_fragment`.
    pub grid: PipelineId,
}

/// The records that changed, copied.
struct SendPass {
    card: Arc<HelperCard>,
}

impl PassRecord for SendPass {
    fn blames(&self, code: ErrorCode) -> bool {
        // Not records the ring had no room for: the next image carries them.
        code != HELPERS_NOT_ARRIVED
    }

    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        stamp_of(self.card.array().waits())
    }

    fn due(&self, _image: &ImageFacts, _current: &CurrentTextures<'_>) -> bool {
        self.card.array().waits()
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let array = self.card.array();
        array
            .send(ctx.recorder(), &Allowance::whole())
            .map_err(fault)?;
        if array.waits() {
            // Drawn so, a batch would read records that are not its own: the image before stays.
            return Err(RecordFault {
                code: HELPERS_NOT_ARRIVED,
            });
        }
        Ok(())
    }
}

/// The batches, each by one draw.
struct DrawPass {
    card: Arc<HelperCard>,
    pipelines: HelperPipelines,
    extent: OutputExtent,
    view: ViewResources,
    items: BufferRead,
    views: BufferRead,
    depth: TextureRead,
}

impl DrawPass {
    fn draw(
        &self,
        ctx: &mut PassContext<'_>,
        draw: &HelperDraw,
        shared: &HelperPush,
    ) -> Result<(), RecordFault> {
        let pipeline = if draw.kind == HelperKind::Grid {
            self.pipelines.grid
        } else {
            self.pipelines.items
        };
        let push = HelperPush {
            first: draw.first,
            kind: draw.kind.word(),
            on_top: draw.on_top.into(),
            ..*shared
        };
        begin(ctx, pipeline, &push)?;
        ctx.recorder().draw(&DrawArgs {
            vertex_count: draw.vertices,
            instance_count: draw.instances,
            first_vertex: 0,
            first_instance: 0,
        });
        Ok(())
    }
}

impl PassRecord for DrawPass {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        let [width, height] = self.extent.read().map(u64::from);
        // The highest bits of the version leave: two images that follow one another never have
        // versions that far apart. Never the stamp that always records: a side is under 2^17 - 1.
        Stamp((self.card.version() << EXTENT_BITS) | (height << SIDE_BITS) | width)
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let _zone = t3dd_profiling::cpu_zone!("render.helpers.draw");
        let place = HelperPush {
            items: ctx.bind(self.items.token()).0,
            views: ctx.bind(self.views.token()).0,
            depth: ctx.bind(self.depth.token()).0,
            view: self.view.part,
            extent: self.extent.read(),
            capacity: ctx.facts().capacity(),
            ..HelperPush::default()
        };
        let drawn = self.card.draws(|draws, style| {
            let shared = HelperPush {
                circle_segments: style.circle_segments,
                arrow_shaft: style.arrow_shaft,
                arrow_head: style.arrow_head,
                softness: style.softness_px,
                depth_slack: style.depth_slack,
                ..place
            };
            draws
                .iter()
                .try_for_each(|draw| self.draw(ctx, draw, &shared))
        });
        // The head that writes the draws comes before every pass: nobody holds them.
        drawn.unwrap_or(Ok(()))
    }
}

/// Declares the aids of a view, over its colour. Off the image.
pub(crate) fn declare_helpers(
    set: &mut PassSetBuilder,
    shape: &ViewShape,
    view: &ViewResources,
    pipelines: &HelperPipelines,
    card: &Arc<HelperCard>,
) {
    // Read by the draw of the image before, left the same way.
    let read = Use::StorageRead(ReadStage::Any);
    let from = ImportedBuffer::Fixed {
        buffer: card.array().buffer(),
        version: card.array().version(),
    };
    let items = set.import_buffer(of_rank(names::HELPER_ITEMS, shape.rank), from, read, read);

    let mut pass = set.pass(of_rank(names::HELPERS_SEND_PASS, shape.rank));
    pass.optional().keeps_output();
    pass.copy_to(DeclaredResource::Buffer(items));
    pass.record(Box::new(SendPass {
        card: Arc::clone(card),
    }));

    let mut pass = set.pass(of_rank(names::HELPERS_PASS, shape.rank));
    pass.pipeline(pipelines.items)
        .pipeline(pipelines.grid)
        .keeps_output();
    pass.color(view.color, LoadAction::Load, StoreAction::Store);
    let record = DrawPass {
        card: Arc::clone(card),
        pipelines: *pipelines,
        extent: shape.extent.clone(),
        view: *view,
        items: pass.storage_read_buffer(items, ReadStage::Any),
        views: pass.storage_read_buffer(view.views, ReadStage::Any),
        depth: pass.storage_read(view.depth, ReadStage::Fragment, None),
    };
    pass.record(Box::new(record));
}

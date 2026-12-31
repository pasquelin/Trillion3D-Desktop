//! What the elimination counted, read some images later and never waited for: a copy per image to a
//! ring the processor reads. The same reading says the card is done with the image, so that what it
//! read may be given to another. The last pass of the views of a world, it says too that the switch of
//! each may rest, and which texture the image of a view another module draws is in.

use core::num::NonZeroUsize;
use std::sync::Arc;

use t3dd_base::{ErrorCode, NameKey, saturated_u64};
use t3dd_collections::BoundedQueue;
use t3dd_gpu::{
    BufferCopy, BufferRange, BufferRef, GpuDevice, GpuError, ReadOutcome, ReadSource, ReadTicket,
    ReadbackRing,
};
use t3dd_render_graph::{
    DeclaredBuffer, DeclaredBufferDesc, DeclaredResource, DeclaredTexture, PassContext, PassRecord,
    PassSetBuilder, RecordFault, RenderGraphError, Use, UseToken,
};

use crate::codes::SCENE_NOT_THERE;
use crate::scene::at;
use crate::scene::card::bytes_of;
use crate::scene::lot::SceneLink;
use crate::shaders::generated::CullCounts;
use crate::view::desc::ViewOutputId;
use crate::view::passes::{fault, names, of_rank};
use crate::view::sections::{ShownNote, ViewShape};

/// Fixed (structure): the cases of a ring for each image in flight: one for the image, one for what
/// waits for the point of service.
const CASES_PER_IMAGE: u32 = 2;

/// A reading asked by an image.
#[derive(Debug)]
struct Asked {
    image: u64,
    ticket: ReadTicket,
}

/// The readings of the elimination of the views of one world on one output.
#[derive(Debug)]
pub(crate) struct CountsReader {
    ring: ReadbackRing,
    /// As many places as the ring has cases.
    asked: BoundedQueue<Asked>,
    /// The views, in the order of their parts.
    views: Box<[ViewOutputId]>,
}

/// The counts of the views at an image, or the end of an image whose counts were never written.
pub(crate) struct CountsRead<'r> {
    pub(crate) image: u64,
    pub(crate) counts: &'r [CullCounts],
    pub(crate) views: &'r [ViewOutputId],
}

impl CountsReader {
    /// The reader of `views` on `device`. Off the image.
    ///
    /// # Errors
    ///
    /// What the card refuses of a ring.
    pub(crate) fn new(device: &GpuDevice, views: Box<[ViewOutputId]>) -> Result<Self, GpuError> {
        let cases = device
            .images_in_flight_capacity()
            .max(1)
            .saturating_mul(CASES_PER_IMAGE);
        Ok(Self {
            ring: device.create_readback_ring(cases, counts_bytes(views.len()))?,
            asked: BoundedQueue::new(NonZeroUsize::new(at(cases)).unwrap_or(NonZeroUsize::MIN)),
            views,
        })
    }

    /// Gives `read` the readings that are done, in the order of the images. Off the image. Whether
    /// one is still on its way.
    pub(crate) fn serve(&self, device: &GpuDevice, read: &mut dyn FnMut(&CountsRead<'_>)) -> bool {
        // Those asked now: one put back is not met twice.
        for _ in 0..self.asked.len() {
            let Some(Asked { image, ticket }) = self.asked.pop() else {
                break;
            };
            let mut done = |counts: &[CullCounts]| {
                read(&CountsRead {
                    image,
                    counts,
                    views: &self.views,
                });
            };
            let taken = self.ring.try_take(device, ticket, &mut |bytes| {
                done(&bytemuck::pod_collect_to_vec(bytes))
            });
            match taken {
                Ok(ReadOutcome::Ready) => {}
                // Its image never reached the card, or the device ended.
                Ok(ReadOutcome::Unwritten | ReadOutcome::Lost) => done(&[]),
                Ok(ReadOutcome::NotYet(ticket)) => {
                    // The place it left: an image adds one at most meanwhile, and the ring has a
                    // case less than the queue then. Those after it are put back too: the queue
                    // keeps the order of the images.
                    let _ = self.asked.push(Asked { image, ticket });
                }
                Err(refused) => {
                    let _ = self.ring.abandon(device, refused.ticket);
                }
            }
        }
        !self.asked.is_empty()
    }

    /// Gives its ring back, no pass holding it any more. Off the image.
    pub(crate) fn give_back(&self, device: &GpuDevice) {
        while let Some(asked) = self.asked.pop() {
            let _ = self.ring.abandon(device, asked.ticket);
        }
        // Refused for a device that ends: its ring ends with it.
        let _ = device.release_readback_ring(&self.ring);
    }
}

impl<'r> CountsRead<'r> {
    /// The counts of each view drawn at the image: one at rest keeps those of its last image.
    pub(crate) fn drawn(&self) -> impl Iterator<Item = (ViewOutputId, &'r CullCounts)> + use<'r> {
        self.views
            .iter()
            .copied()
            .zip(self.counts)
            .filter(|(_, counts)| counts.rests == 0)
    }
}

/// The bytes of the counts of `views` views.
fn counts_bytes(views: usize) -> u64 {
    saturated_u64(views.max(1)) * bytes_of::<CullCounts>()
}

/// A view read after its last section, `C` how its colour is named.
pub(crate) struct ReadView<C> {
    pub(crate) color: C,
    pub(crate) shape: ViewShape,
}

/// The colour of a view, `C` naming it in the graph, and the place that says which image shows it.
pub(crate) struct ViewColor<C> {
    pub(crate) color: C,
    pub(crate) note: ShownNote,
}

/// How a view is followed.
pub(crate) enum Followed {
    /// Its colour, that the passes of another module may write: read after them all.
    Color(ViewColor<DeclaredTexture>),
    /// The last pass of the render that writes its colour, and says so itself. A view that rests
    /// leaves that pass out, and this one, which runs for the others, names nothing of it.
    Pass(NameKey),
}

/// The counts of the views copied for the processor, their images named.
struct ReadPass {
    link: Arc<SceneLink>,
    reader: Arc<CountsReader>,
    counts: UseToken,
    kept: UseToken,
    views: Box<[ReadView<Option<ViewColor<UseToken>>>]>,
}

impl ReadPass {
    /// Names the image `image` of each view drawn; `over` when the views may rest after it.
    fn note(&self, ctx: &PassContext<'_>, image: u64, over: bool) {
        let facts = ctx.facts();
        for view in self.views.iter().filter(|view| view.shape.is_drawn(facts)) {
            if let Some(ViewColor { color, note }) = &view.color
                && let Some(texture) = ctx.texture(*color)
            {
                note.say(facts, texture, image);
            }
            if over {
                view.shape.values.switch.note_drawn(facts.form());
            }
        }
    }
}

impl PassRecord for ReadPass {
    /// Not a lot the point of service settles at this instant: the next image finds it.
    fn blames(&self, code: ErrorCode) -> bool {
        code != SCENE_NOT_THERE
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let gone = RecordFault {
            code: SCENE_NOT_THERE,
        };
        let image = self.link.lots.read(|lot| lot.serial).ok_or(gone)?;
        let (Some(counts), Some(kept)) = (ctx.buffer(self.counts), ctx.buffer(self.kept)) else {
            return Err(RecordFault {
                code: t3dd_gpu::codes::STALE_HANDLE,
            });
        };
        let from = BufferRange {
            buffer: BufferRef::Buffer(counts),
            offset: 0,
            bytes: counts_bytes(self.reader.views.len()),
        };
        ctx.recorder().copy_buffer(&BufferCopy {
            from,
            to: kept,
            to_offset: 0,
        });
        let read = ctx
            .recorder()
            .read_back(&self.reader.ring, ReadSource::Buffer(from));
        match read {
            Ok(ticket) => {
                // Never refused: a case of the ring was free, and the queue has as many places.
                let _ = self.reader.asked.push(Asked { image, ticket });
                self.note(ctx, image, true);
                Ok(())
            }
            // The point of service is late: nothing would say the card is done with this image. Its
            // views are drawn once more, and a later one says it.
            Err(GpuError::ReadbackFull { .. }) => {
                self.note(ctx, image, false);
                Ok(())
            }
            Err(error) => Err(fault(error)),
        }
    }
}

/// Declares the reading of the views of the world of rank `world`, after their last section: what
/// their elimination counted, and the colour of each. Off the image.
///
/// # Errors
///
/// What the graph refuses of the export.
pub(crate) fn declare_reading(
    set: &mut PassSetBuilder,
    world: u32,
    (counts, views): (DeclaredBuffer, Vec<ReadView<Followed>>),
    link: &Arc<SceneLink>,
    reader: &Arc<CountsReader>,
) -> Result<(), RenderGraphError> {
    // The counts stay on the card too, for its tools; and a pass that leaves nothing is taken out.
    let kept = set.buffer(
        of_rank(names::COUNTS_KEPT, world),
        &DeclaredBufferDesc {
            bytes: counts_bytes(reader.views.len()),
        },
    );
    set.export_buffer(kept, Use::CopySource)?;
    let mut pass = set.pass(of_rank(names::READ_PASS, world));
    pass.keeps_output();
    let counts = pass.copy_from(DeclaredResource::Buffer(counts)).token();
    let kept = pass.copy_to(DeclaredResource::Buffer(kept)).token();
    pass.full_write(kept);
    let views = views
        .into_iter()
        .map(|view| {
            let color = match view.color {
                // Named as the source of a copy, which this pass does not make: it follows every
                // pass that writes the image, whichever module wrote it.
                Followed::Color(ViewColor { color, note }) => {
                    let color = pass.copy_from(DeclaredResource::Texture(color)).token();
                    Some(ViewColor { color, note })
                }
                Followed::Pass(last) => {
                    pass.anchor_after(last);
                    None
                }
            };
            ReadView {
                color,
                shape: view.shape,
            }
        })
        .collect();
    pass.record(Box::new(ReadPass {
        link: Arc::clone(link),
        reader: Arc::clone(reader),
        counts,
        kept,
        views,
    }));
    Ok(())
}

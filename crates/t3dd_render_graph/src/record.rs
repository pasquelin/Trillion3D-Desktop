//! The code of a pass and what it is given at each unit it records (§3.6, §3.13, §3.16): the
//! recorder of the card, whose cuts and header are already set; the indices of its uses for this
//! image; the addresses of the image blocks; the real extent; the facts of the image.

use core::cell::Cell;

use t3dd_base::{ErrorCode, NameKey};
use t3dd_gpu::{BindIndex, BufferRange, PassRecorder, PipelineId};

use crate::declare::{BufferRead, ImageBlockId, UseToken};
use crate::error::RenderGraphError;

/// The stamp of what a recording depends on besides the graph: equal stamps, same commands
/// (§3.13).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Stamp(pub u64);

impl Stamp {
    /// Fixed (format): the stamp of a pass that records at each image, the safe default: never
    /// equal to the stamp before.
    pub const ALWAYS: Self = Self(u64::MAX);
}

/// What an image is, read by the stamps and the recordings: read only.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ImageFacts {
    pub(crate) image: u64,
    pub(crate) extent: [u32; t3dd_gpu::EXTENT_AXES],
    pub(crate) region: u32,
    pub(crate) case: u32,
    pub(crate) layer: u32,
}

impl ImageFacts {
    /// The number of the image.
    pub const fn image(&self) -> u64 {
        self.image
    }

    /// The real extent of the output for this image, under the capacity of the form.
    pub const fn extent(&self) -> [u32; t3dd_gpu::EXTENT_AXES] {
        self.extent
    }

    /// The region of the upload ring the image writes.
    pub const fn region(&self) -> u32 {
        self.region
    }

    /// The case of the image among the images in flight: the one a varying import is read at.
    pub const fn case(&self) -> u32 {
        self.case
    }

    /// The rank of the layer of this image in the histories.
    pub const fn history_layer(&self) -> u32 {
        self.layer
    }
}

/// A recording that failed: the pass is skipped with its group, counted, and recorded again at
/// the next image (§3.5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RecordFault {
    /// Why.
    pub code: ErrorCode,
}

/// The code of a pass: an object made off the image with its declaration, owned by the compiled
/// form, `'static`: it captures nothing borrowed, and reaches what it reads at an image through
/// handles it holds (Q-12).
pub trait PassRecord: Send + Sync + 'static {
    /// The stamp of what the recording depends on besides the graph. Not written by its author:
    /// `Stamp::ALWAYS`, the pass records at every image (the safe default, counted).
    fn stamp(&self, image: &ImageFacts) -> Stamp {
        let _ = image;
        Stamp::ALWAYS
    }

    /// Records the commands of one unit: `items`, a range of the items of a pass cut into units,
    /// or the whole pass.
    ///
    /// # Errors
    ///
    /// A fault: the pass is skipped with its group.
    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault>;
}

/// What a use of a pass resolves to at one image.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Bound {
    /// The index a shader reads a texture or a buffer by.
    Index(BindIndex),
    /// A buffer and its range, with the index a shader reads it by.
    Buffer {
        index: BindIndex,
        range: BufferRange,
    },
}

/// The address of an image block at one image: its region of the upload ring and its offset.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ImageBlockAddress {
    /// The region of the upload ring.
    pub region: u32,
    /// The offset in the ring.
    pub offset: u64,
}

/// What a pass is given at each unit it records.
pub struct PassContext<'r> {
    pub(crate) recorder: PassRecorder<'r>,
    /// The rank of the pass in its contribution: a token of another pass does not resolve.
    pub(crate) pass: u16,
    pub(crate) name: NameKey,
    /// What each use of the pass resolves to, at the rank of the use.
    pub(crate) bound: &'r [Bound],
    /// The neutral index of the layer, given for a token that does not resolve.
    pub(crate) neutral: BindIndex,
    /// The image blocks of the contribution of the pass: name, offset in the slice, bytes.
    pub(crate) blocks: &'r [(NameKey, u64, u32)],
    /// The offset of the slice of the image blocks in the upload ring, at this image.
    pub(crate) block_base: u64,
    pub(crate) pipelines: &'r [PipelineId],
    pub(crate) facts: ImageFacts,
    /// Whether the pass read the address of an image block: its tape names the slice of this
    /// image and is not kept (§3.16, until the root of the image, `gpu.md` demand G1).
    pub(crate) read_block: Cell<bool>,
    /// The tokens that did not resolve, counted.
    pub(crate) refused: Cell<u32>,
}

impl core::fmt::Debug for PassContext<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PassContext")
            .field("pass", &self.name)
            .field("facts", &self.facts)
            .finish_non_exhaustive()
    }
}

impl<'r> PassContext<'r> {
    /// The recorder of the card: its cuts and its header are already set.
    pub fn recorder(&mut self) -> &mut PassRecorder<'r> {
        &mut self.recorder
    }

    /// What `token` resolves to in this pass, `None` for a token of another pass.
    fn resolve(&self, token: UseToken) -> Option<Bound> {
        if token.pass() != self.pass {
            return None;
        }
        self.bound.get(usize::from(token.rank())).copied()
    }

    /// The index a shader reads the resource of `token` by, for this pass and this image: the
    /// one way to an index of a resource of the graph. A token of another pass gives the neutral
    /// index of the layer, counted.
    pub fn bind(&self, token: UseToken) -> BindIndex {
        match self.resolve(token) {
            Some(Bound::Index(index) | Bound::Buffer { index, .. }) => index,
            None => {
                self.refuse();
                self.neutral
            }
        }
    }

    /// Counts a token that did not resolve.
    fn refuse(&self) {
        self.refused.set(self.refused.get().saturating_add(1));
    }

    /// The buffer and the range of a read of a buffer; `None` for a token of another pass,
    /// counted.
    pub fn range(&self, token: BufferRead) -> Option<BufferRange> {
        match self.resolve(token.token()) {
            Some(Bound::Buffer { range, .. }) => Some(range),
            _ => {
                self.refuse();
                None
            }
        }
    }

    /// Sets `pipeline`, which the pass must have declared.
    ///
    /// # Errors
    ///
    /// `render_graph.undeclared_pipeline` when it did not; what the recorder refused, as the
    /// same code.
    pub fn set_pipeline(&mut self, pipeline: PipelineId) -> Result<(), RenderGraphError> {
        if !self.pipelines.contains(&pipeline) {
            return Err(RenderGraphError::UndeclaredPipeline { pass: self.name });
        }
        self.recorder
            .set_pipeline(pipeline)
            .map_err(|_| RenderGraphError::UndeclaredPipeline { pass: self.name })
    }

    /// The address of the image block `id` at this image; `None` when the output has no such
    /// block.
    pub fn image_block(&self, id: ImageBlockId) -> Option<ImageBlockAddress> {
        let &(_, offset, _) = self.blocks.get(usize::from(id.0))?;
        self.read_block.set(true);
        Some(ImageBlockAddress {
            region: self.facts.region,
            offset: self.block_base.saturating_add(offset),
        })
    }

    /// The real extent of this image, under the capacity of the form.
    pub fn extent(&self) -> [u32; t3dd_gpu::EXTENT_AXES] {
        self.facts.extent
    }

    /// The facts of the image.
    pub fn facts(&self) -> &ImageFacts {
        &self.facts
    }
}

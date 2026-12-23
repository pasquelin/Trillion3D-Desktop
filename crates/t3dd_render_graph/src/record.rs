//! The code of a pass and what it is given at each unit it records (§3.6, §3.13, §3.16): the
//! recorder of the card, whose cuts and header are already set; the indices of its uses for this
//! image; the addresses of the image blocks; the real extent; the facts of the image.

use core::cell::Cell;

use t3dd_base::{ErrorCode, HasErrorCode, NameKey};
use t3dd_gpu::{
    BindIndex, BufferId, BufferRange, BufferRef, PassRecorder, PipelineId, TextureId, UploadSpan,
};
use t3dd_module::ServiceRequester;

use crate::compile::form::FormUse;
use crate::current::{CurrentSlots, CurrentTexture, CurrentTextures};
use crate::declare::{BufferRead, ContributionId, ImageBlockId, UseToken};
use crate::error::{RenderGraphError, refused};

/// The stamp of what a recording depends on besides the graph: equal stamps, same commands
/// (§3.13). What the code of the pass reads outside the graph is in it; the content of the resources
/// the pass reads is not, the graph follows it, nor is the size of the image. A code that names the
/// number of the image, its case or its region gives `ALWAYS`.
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
    pub(crate) form: u64,
    pub(crate) extent: [u32; t3dd_gpu::EXTENT_AXES],
    pub(crate) capacity: [u32; t3dd_gpu::EXTENT_AXES],
    pub(crate) region: u32,
    pub(crate) case: u32,
    pub(crate) layer: u32,
}

impl ImageFacts {
    /// The number of the image.
    pub const fn image(&self) -> u64 {
        self.image
    }

    /// The number of the form of the graph, never 0 and never used again: a texture the graph keeps
    /// is made with it, and holds nothing yet under a number not seen before.
    pub const fn form(&self) -> u64 {
        self.form
    }

    /// The real extent of the output for this image, under the capacity of the form.
    pub const fn extent(&self) -> [u32; t3dd_gpu::EXTENT_AXES] {
        self.extent
    }

    /// The extent the form was compiled for: that of the textures that follow the whole output, which
    /// a draw covers, at least [`Self::extent`].
    pub const fn capacity(&self) -> [u32; t3dd_gpu::EXTENT_AXES] {
        self.capacity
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

    /// Whether an optional pass has something to do at this image: not due, it is skipped with
    /// its group. Asked by the plan of each image, of an optional pass only: a few words read,
    /// never a wait. Not written by its author: always due.
    fn due(&self, image: &ImageFacts, current: &CurrentTextures<'_>) -> bool {
        let _ = (image, current);
        true
    }

    /// Whether a fault `code` of its recording counts against the form. Not for what an image finds
    /// not there yet and a later one finds, nor for what is newer than the form while the passes that
    /// follow, deposited, are on their way: it loses its image alone. Asked of a fault only. Not
    /// written by its author: every fault counts.
    fn blames(&self, code: ErrorCode) -> bool {
        let _ = code;
        true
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

/// What a use of a pass resolves to at one image: its object of the card, which a copy names,
/// and the index a shader reads it by.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Bound {
    /// A texture.
    Texture {
        texture: TextureId,
        index: BindIndex,
    },
    /// A buffer and its range, the buffer named by the range.
    Buffer {
        index: BindIndex,
        range: BufferRange,
    },
}

impl Bound {
    /// The index a shader reads it by.
    const fn index(self) -> BindIndex {
        match self {
            Self::Texture { index, .. } | Self::Buffer { index, .. } => index,
        }
    }
}

/// The address of an image block at one image: its region of the upload ring and its offset, by
/// which the lock of its owner rewrites it; and where a shader reads it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ImageBlockAddress {
    /// The region of the upload ring.
    pub region: u32,
    /// The offset in the ring.
    pub offset: u64,
    /// Where a shader reads it: the index of the view of the region and the offset in the region,
    /// to push with the other data of the pass.
    pub shader: UploadSpan,
}

/// The neutral objects of a device, made once by the module, never objects of a form: a texture
/// and a buffer, their values zero, and the indices of their views. A token that does not resolve
/// reads the texture; an import whose producer is gone reads the one of its kind, so that no
/// image is lost for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NeutralObjects {
    /// The neutral texture.
    pub texture: TextureId,
    /// The index of its view.
    pub texture_index: BindIndex,
    /// The neutral buffer.
    pub buffer: BufferId,
    /// The index of its view.
    pub buffer_index: BindIndex,
    /// Its bytes.
    pub buffer_bytes: u64,
}

impl NeutralObjects {
    /// What an import of the kind of `bound`, whose producer is gone, reads instead: the neutral
    /// object of its kind.
    const fn instead_of(&self, bound: Bound) -> Bound {
        match bound {
            Bound::Texture { .. } => Bound::Texture {
                texture: self.texture,
                index: self.texture_index,
            },
            Bound::Buffer { .. } => Bound::Buffer {
                index: self.buffer_index,
                range: BufferRange {
                    buffer: BufferRef::Buffer(self.buffer),
                    offset: 0,
                    bytes: self.buffer_bytes,
                },
            },
        }
    }
}

/// What a pass is given at each unit it records.
pub struct PassContext<'r> {
    pub(crate) recorder: PassRecorder<'r>,
    /// The contribution of the pass: a token or an image block of another does not resolve.
    pub(crate) contribution: ContributionId,
    /// The rank of the pass in its contribution: a token of another pass does not resolve.
    pub(crate) pass: u16,
    pub(crate) name: NameKey,
    /// What each use of the pass resolves to, at the rank of the use.
    pub(crate) bound: &'r [Bound],
    /// The neutral objects of the device: the texture a token that does not resolve gives; the
    /// texture or the buffer an import whose producer is gone gives, of its own kind.
    pub(crate) neutral: NeutralObjects,
    /// The image blocks of the contribution of the pass: name, offset in the slice, bytes.
    pub(crate) blocks: &'r [(NameKey, u64, u32)],
    /// The offset of the slice of the image blocks in the upload ring, at this image.
    pub(crate) block_base: u64,
    pub(crate) pipelines: &'r [PipelineId],
    pub(crate) facts: ImageFacts,
    /// Whether the pass read the address of an image block: its tape names the slice of this
    /// image and is not kept (§3.16, until the root of the image, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` demand G1).
    pub(crate) read_block: Cell<bool>,
    /// Why the card refused the first image block a shader could not read: the pass is at fault,
    /// whatever its code gives back.
    pub(crate) block_fault: Option<ErrorCode>,
    /// The tokens refused, counted: not resolved, or without what was asked of them.
    pub(crate) refused: Cell<u32>,
    /// Whether each use of the pass, at its rank, was bound: what says a use never bound.
    pub(crate) bound_uses: &'r [core::sync::atomic::AtomicBool],
    /// Whether each use of the pass, at its rank, names an import whose producer is gone at this
    /// image: read through the neutral object of its kind (§3.6).
    pub(crate) lost_uses: &'r [core::sync::atomic::AtomicBool],
    /// The uses of the pass, by their rank: the import each names.
    pub(crate) uses: &'r [FormUse],
    /// The current textures of the form, as the plan of this image read them.
    pub(crate) current: &'r CurrentSlots,
    /// What asks the point of service.
    pub(crate) service: Option<&'r ServiceRequester>,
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

    /// Asks a point of service after this image. A pass whose bytes the upload ring had no room for
    /// (`PassRecorder::upload`, `gpu.upload_full`) asks it: the ring grows there. One atomic word when
    /// one is asked already; never a wait.
    pub fn ask_service(&self) {
        if let Some(service) = self.service {
            service.request();
        }
    }

    /// What `token` resolves to in this pass, `None` for a token of another pass or of another
    /// contribution, counted.
    fn resolve(&self, token: UseToken) -> Option<Bound> {
        let rank = usize::from(token.rank());
        let found = (token.contribution() == self.contribution && token.pass() == self.pass)
            .then(|| self.bound.get(rank).copied())
            .flatten();
        match found {
            Some(_) => {
                // Read first: once bound, the flag is never written again, and the line it shares
                // with the flags of other units stays clean.
                if let Some(flag) = self.bound_uses.get(rank)
                    && !flag.load(core::sync::atomic::Ordering::Relaxed)
                {
                    flag.store(true, core::sync::atomic::Ordering::Relaxed);
                }
            }
            None => self.refuse(),
        }
        found
    }

    /// The index a shader reads the resource of `token` by, for this pass and this image: the
    /// one way to an index of a resource of the graph. A token of another pass gives the index
    /// of the neutral texture, counted; an import whose producer is gone, the index of the
    /// neutral object of its kind. A resource no pass of the form reads or writes in a shader (a
    /// target only drawn into, an imported buffer only copied or read as indirect arguments) gives
    /// the index of the neutral object of its kind too, counted: to read it in a shader, declare
    /// that use.
    ///
    /// Nothing else gives an index: a resource named without the token of a use of the pass does
    /// not compile (`undeclared_resource_cannot_be_bound`).
    ///
    /// ```compile_fail,E0308
    /// fn bind_undeclared(
    ///     ctx: &t3dd_render_graph::PassContext<'_>,
    ///     texture: t3dd_render_graph::DeclaredTexture,
    /// ) {
    ///     let _ = ctx.bind(texture);
    /// }
    /// ```
    pub fn bind(&self, token: UseToken) -> BindIndex {
        let Some(bound) = self.resolve(token) else {
            return self.neutral.texture_index;
        };
        let neutral = self.neutral.instead_of(bound).index();
        if self.lost(token) {
            return neutral;
        }
        let index = bound.index();
        if index == neutral {
            self.refuse();
        }
        index
    }

    /// Whether the use of `token` names an import whose producer is gone at this image.
    fn lost(&self, token: UseToken) -> bool {
        self.lost_uses
            .get(usize::from(token.rank()))
            .is_some_and(|flag| flag.load(core::sync::atomic::Ordering::Relaxed))
    }

    /// What `token` resolves to: the neutral object of its kind for an import whose producer is
    /// gone; `None` for a token of another pass or of another contribution, counted.
    fn object(&self, token: UseToken) -> Option<Bound> {
        self.resolve(token).map(|bound| {
            if self.lost(token) {
                self.neutral.instead_of(bound)
            } else {
                bound
            }
        })
    }

    /// What `token` names for a copy: `None`, counted, for an import whose producer is gone: a
    /// copy is never given the neutral object, whose extent is not the import's (the plan skips
    /// a pass that copies from a lost import, and one that writes it).
    fn copied(&self, token: UseToken) -> Option<Bound> {
        let bound = self.resolve(token)?;
        if self.lost(token) {
            self.refuse();
            return None;
        }
        Some(bound)
    }

    /// The texture of the card `token` names in this pass, for a copy; `None` for a token of
    /// another pass, of a buffer or of an import whose producer is gone, counted.
    pub fn texture(&self, token: UseToken) -> Option<TextureId> {
        match self.copied(token)? {
            Bound::Texture { texture, .. } => Some(texture),
            Bound::Buffer { .. } => {
                self.refuse();
                None
            }
        }
    }

    /// The current texture `token` names in this pass, its size and its format: the one reading
    /// of its cell for this image, whatever its owner published since. `None` for a token of
    /// another pass, counted, and for a use of a resource that is no current import.
    pub fn current(&self, token: UseToken) -> Option<CurrentTexture> {
        self.resolve(token)?;
        let used = self.uses.get(usize::from(token.rank()))?;
        self.current.texture(used.resource)
    }

    /// The buffer of the card `token` names in this pass, for a copy; `None` for a token of
    /// another pass, of a texture, of a range of the upload ring or of an import whose producer
    /// is gone, counted.
    pub fn buffer(&self, token: UseToken) -> Option<BufferId> {
        match self.copied(token)? {
            Bound::Buffer {
                range:
                    BufferRange {
                        buffer: BufferRef::Buffer(buffer),
                        ..
                    },
                ..
            } => Some(buffer),
            // A range of the upload ring: no buffer of the card to name.
            Bound::Buffer { .. } | Bound::Texture { .. } => {
                self.refuse();
                None
            }
        }
    }

    /// Counts a token refused.
    fn refuse(&self) {
        self.refused.set(self.refused.get().saturating_add(1));
    }

    /// The buffer and the range of a read of a buffer: the whole neutral buffer for an import
    /// whose producer is gone, its bytes those of the neutral buffer, as is the view `bind`
    /// gives for it: a shader that reads by this range never reads past them; `None` for a token
    /// of another pass, counted.
    pub fn range(&self, token: BufferRead) -> Option<BufferRange> {
        match self.object(token.token())? {
            Bound::Buffer { range, .. } => Some(range),
            Bound::Texture { .. } => {
                self.refuse();
                None
            }
        }
    }

    /// Sets `pipeline`, which the pass must have declared.
    ///
    /// # Errors
    ///
    /// `render_graph.undeclared_pipeline` when it did not; what the recorder refused, by its
    /// own code.
    pub fn set_pipeline(&mut self, pipeline: PipelineId) -> Result<(), RenderGraphError> {
        if !self.pipelines.contains(&pipeline) {
            return Err(RenderGraphError::UndeclaredPipeline { pass: self.name });
        }
        self.recorder.set_pipeline(pipeline).map_err(refused)
    }

    /// The address of the image block `id` at this image, a shader's included: the tape then names
    /// the upload ring and is not kept. `None` for a block of another contribution, counted; and
    /// for a block the card does not let a shader read yet (`gpu.not_resident_yet`): the pass is
    /// then at fault with that code, skipped with its group and counted, whatever its code gives
    /// back.
    pub fn image_block(&mut self, id: ImageBlockId) -> Option<ImageBlockAddress> {
        let found = (id.contribution == self.contribution)
            .then(|| self.blocks.get(usize::from(id.rank)).copied())
            .flatten();
        let Some((_, offset, bytes)) = found else {
            self.refuse();
            return None;
        };
        self.read_block.set(true);
        let offset = self.block_base.saturating_add(offset);
        let block = BufferRange {
            buffer: BufferRef::Upload,
            offset,
            bytes: u64::from(bytes),
        };
        match self.recorder.upload_span(&block) {
            Ok(shader) => Some(ImageBlockAddress {
                region: self.facts.region,
                offset,
                shader,
            }),
            Err(error) => {
                self.block_fault.get_or_insert(error.code());
                None
            }
        }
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

#[cfg(test)]
mod tests {
    use super::ImageFacts;

    /// The facts of an image give what the plan wrote: the layer of the histories, the case,
    /// the region, the extent. Fault seen failing: the layer read from the case of the image.
    #[test]
    fn the_facts_give_what_the_plan_wrote() {
        let facts = ImageFacts {
            image: 9,
            form: 7,
            extent: [4, 2],
            capacity: [5, 3],
            region: 1,
            case: 0,
            layer: 3,
        };
        assert_eq!(facts.history_layer(), 3);
        assert_eq!(facts.form(), 7);
        assert_eq!(facts.case(), 0);
        assert_eq!(facts.region(), 1);
        assert_eq!(facts.extent(), [4, 2]);
        assert_eq!(facts.capacity(), [5, 3]);
        assert_eq!(facts.image(), 9);
    }
}

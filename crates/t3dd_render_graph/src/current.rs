//! The textures an owner changes whenever it wants (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/005-api-publique.md`
//! R5.1): the image of a window made again as its size changes, the image given to be shown. The
//! owner publishes into a cell; the plan of each image reads the cell once, and the whole image
//! works on that one reading. The form holds the cell, never the texture: a texture changed
//! compiles nothing and replaces no graph.
//!
//! **The cell** is read without a lock: its words are written between two numbers of a count of
//! publications, odd while they are written, even once they are whole; a reading is kept only
//! when the same even number is read before and after it. (`SequencedRing` of `t3dd_collections`
//! keeps the same promise for a ring, but is written through `&mut`: a cell is published from any
//! thread through a clone.)
//!
//! **The first image of a texture** made without content leaves from an undefined layout. The
//! cell remembers it, so that it holds from one form to the next: the gathering notes the texture
//! with the number of its image, and the plan that follows confirms it if that image left.

use core::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering, fence};
use std::sync::Arc;

use t3dd_base::{pair_of_word, word_of_pair};
use t3dd_gpu::{EXTENT_AXES, GpuDevice, ResourceState, TextureFormat, TextureId};

use crate::compile::CompiledRenderGraph;
use crate::declare::DeclaredTexture;
use crate::version::VersionCell;

/// Fixed (structure): the readings of a cell that may find it rewritten between their words
/// before one is taken whole; past them the cell is read as empty for this image. An owner
/// publishes once per texture made or given, far rarer than the readings.
const CONSISTENT_READS: u32 = 4;

/// Fixed (format): the word of no texture.
const NO_TEXTURE: u64 = 0;

/// Fixed (format): the position of no pass.
const NO_PASS: u32 = u32::MAX;

/// Fixed (format): the publications a count adds, odd while the words are written, even after.
const STEPS: u64 = 2;

/// A texture as its owner published it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CurrentTexture {
    /// The texture.
    pub texture: TextureId,
    /// Its size, width and height.
    pub extent: [u32; EXTENT_AXES],
    /// Its format.
    pub format: TextureFormat,
}

/// What the first image that touches a published texture finds in it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FirstEntry {
    /// The layout and the content its import declares: its owner laid it out.
    AsDeclared,
    /// Nothing: its owner just made it. Its first image leaves from an undefined layout.
    WithoutContent,
}

/// The words of a cell, shared by its clones.
#[derive(Debug)]
struct CellWords {
    /// The publications, two steps each: odd while the words below are written.
    count: AtomicU64,
    /// The texture, by its word; `NO_TEXTURE` for none.
    texture: AtomicU64,
    /// Its size, width high.
    extent: AtomicU64,
    /// Its format, by its byte.
    format: AtomicU8,
    /// The last texture whose first image left, by its word: laid out as its import declares.
    entered: AtomicU64,
    /// The texture whose first image was gathered and not confirmed yet; `NO_TEXTURE` for none.
    noted: AtomicU64,
    /// The number of that image among those of its output.
    noted_at: AtomicU64,
}

/// A texture its owner changes when it wants, read by the graph at each image. Its clones are one
/// cell: the owner keeps one and declares the other (`ImportedTexture::Current`). One cell belongs
/// to one output.
#[derive(Clone, Debug)]
pub struct TextureCell {
    words: Arc<CellWords>,
    first: FirstEntry,
    /// What tells it from every other cell (`VersionCell::identity`).
    identity: VersionCell,
}

impl TextureCell {
    /// A cell without a texture, each texture it receives entering its first image as `first`
    /// says.
    pub fn new(first: FirstEntry) -> Self {
        Self {
            words: Arc::new(CellWords {
                count: AtomicU64::new(0),
                texture: AtomicU64::new(NO_TEXTURE),
                extent: AtomicU64::new(0),
                format: AtomicU8::new(0),
                entered: AtomicU64::new(NO_TEXTURE),
                noted: AtomicU64::new(NO_TEXTURE),
                noted_at: AtomicU64::new(0),
            }),
            first,
            identity: VersionCell::new(),
        }
    }

    /// Publishes `texture`, or withdraws the one before with `None`: read at the next image. From
    /// any thread, one writer at a time. Publishing the same texture again says its content
    /// changed: the passes that touch it run again, with the commands they kept.
    pub fn publish(&self, texture: Option<CurrentTexture>) {
        let words = &*self.words;
        let begun = words.count.load(Ordering::Relaxed).wrapping_add(1);
        words.count.store(begun, Ordering::Relaxed);
        // No word below is seen before the odd number.
        fence(Ordering::Release);
        match texture {
            Some(current) => {
                words
                    .extent
                    .store(word_of_pair(current.extent), Ordering::Relaxed);
                words.format.store(current.format.byte(), Ordering::Relaxed);
                words
                    .texture
                    .store(current.texture.raw().to_word(), Ordering::Relaxed);
            }
            None => words.texture.store(NO_TEXTURE, Ordering::Relaxed),
        }
        words.count.store(begun.wrapping_add(1), Ordering::Release);
    }

    /// The texture published, its size and its format read as one; `None` when none is, or when
    /// it is rewritten at each reading.
    pub fn read(&self) -> Option<CurrentTexture> {
        self.read_once().texture
    }

    /// The texture and the number of its publication, read as one.
    pub(crate) fn read_once(&self) -> CurrentReading {
        let words = &*self.words;
        for _ in 0..CONSISTENT_READS {
            let count = words.count.load(Ordering::Acquire);
            if !count.is_multiple_of(STEPS) {
                continue;
            }
            let texture = words.texture.load(Ordering::Relaxed);
            let extent = words.extent.load(Ordering::Relaxed);
            let format = words.format.load(Ordering::Relaxed);
            // No word above is read after the number below.
            fence(Ordering::Acquire);
            if words.count.load(Ordering::Relaxed) == count {
                return CurrentReading {
                    texture: current_of(texture, extent, format),
                    publication: count,
                    first: false,
                };
            }
        }
        CurrentReading {
            publication: self.publication(),
            ..CurrentReading::EMPTY
        }
    }

    /// The number of the last publication, begun or whole.
    pub(crate) fn publication(&self) -> u64 {
        self.words.count.load(Ordering::Acquire)
    }

    /// Its identity, the same for its clones, another for another cell: what the content of a
    /// contribution says of the cell it declares.
    pub(crate) fn identity(&self) -> u64 {
        self.identity.identity()
    }

    /// What the first image of its textures finds in them.
    pub(crate) fn first(&self) -> FirstEntry {
        self.first
    }

    /// Whether `texture` still has to enter its first image: made without content, and no image
    /// that touched it left.
    fn enters_first(&self, texture: TextureId) -> bool {
        self.first == FirstEntry::WithoutContent
            && self.words.entered.load(Ordering::Relaxed) != texture.raw().to_word()
    }

    /// Notes that the image `image` of its output, gathered now, holds the first entry of
    /// `texture`: confirmed by the plan that follows, if the image left.
    fn note_entry(&self, texture: u64, image: u64) {
        self.words.noted_at.store(image, Ordering::Relaxed);
        self.words.noted.store(texture, Ordering::Relaxed);
    }

    /// Confirms the first entry noted, when it was the image `left` that held it, the last one of
    /// the output, and it left the graph; forgets it otherwise. At the start of the next plan.
    fn settle(&self, left: Option<u64>) {
        let noted = self.words.noted.load(Ordering::Relaxed);
        if noted == NO_TEXTURE {
            return;
        }
        if left == Some(self.words.noted_at.load(Ordering::Relaxed)) {
            self.words.entered.store(noted, Ordering::Relaxed);
        }
        self.words.noted.store(NO_TEXTURE, Ordering::Relaxed);
    }
}

/// The texture of the three words of a cell; `None` without one.
fn current_of(texture: u64, extent: u64, format: u8) -> Option<CurrentTexture> {
    Some(CurrentTexture {
        texture: t3dd_base::RawHandle::from_word(texture).map(TextureId::from_raw)?,
        extent: pair_of_word(extent),
        format: TextureFormat::from_byte(format)?,
    })
}

/// What the plan of an image read of one cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct CurrentReading {
    /// The texture; `None` for an empty cell.
    pub(crate) texture: Option<CurrentTexture>,
    /// The number of its publication: what tells one content from the next.
    pub(crate) publication: u64,
    /// Whether this image is the first of a texture without content, under an API that keeps
    /// layouts.
    pub(crate) first: bool,
}

impl CurrentReading {
    /// Nothing read.
    pub(crate) const EMPTY: Self = Self {
        texture: None,
        publication: 0,
        first: false,
    };

    /// The reading of `cell` for an image under an API that keeps layouts when `layouts`.
    pub(crate) fn of(cell: &TextureCell, layouts: bool) -> Self {
        let read = cell.read_once();
        Self {
            first: layouts
                && read
                    .texture
                    .is_some_and(|current| cell.enters_first(current.texture)),
            ..read
        }
    }
}

/// What the plan read of the current textures of one contribution for this image: what a pass
/// reads to say whether it is due (`PassRecord::due`).
#[derive(Clone, Copy, Debug)]
pub struct CurrentTextures<'i> {
    /// The readings of the image, by the rank of the resource in the form.
    readings: &'i [CurrentReading],
}

impl<'i> CurrentTextures<'i> {
    /// The readings `readings` of the resources of one contribution, by their rank in it.
    pub(crate) fn of(readings: &'i [CurrentReading]) -> Self {
        Self { readings }
    }
}

impl CurrentTextures<'_> {
    /// The texture read for the import `texture` of the contribution of the pass; `None` for an
    /// empty cell, and for a texture that is no current import.
    pub fn get(&self, texture: DeclaredTexture) -> Option<CurrentTexture> {
        self.readings.get(usize::try_from(texture.0).ok()?)?.texture
    }
}

/// The current texture of one import at the image being made: written by the plan, read by the
/// recording, by the gathering.
#[derive(Debug)]
struct CurrentSlot {
    /// The rank of the import in the form.
    resource: u32,
    cell: TextureCell,
    texture: AtomicU64,
    extent: AtomicU64,
    format: AtomicU8,
    publication: AtomicU64,
    /// The position of the pass that takes the first entry of the texture at this image;
    /// `NO_PASS` without one.
    first_at: AtomicU32,
}

/// The current textures of a form at the image being made, made with it off the image; empty for
/// a form without a current import, which then pays nothing.
#[derive(Debug)]
pub(crate) struct CurrentSlots {
    slots: Box<[CurrentSlot]>,
}

impl CurrentSlots {
    /// The slots of the current imports of `form`, in the order of its resources.
    pub(crate) fn new(form: &CompiledRenderGraph) -> Self {
        let slots = form
            .resources
            .iter()
            .enumerate()
            .filter_map(|(rank, resource)| {
                Some(CurrentSlot {
                    resource: t3dd_base::saturated_u32(rank),
                    cell: resource.origin.current()?.clone(),
                    texture: AtomicU64::new(NO_TEXTURE),
                    extent: AtomicU64::new(0),
                    format: AtomicU8::new(0),
                    publication: AtomicU64::new(0),
                    first_at: AtomicU32::new(NO_PASS),
                })
            })
            .collect();
        Self { slots }
    }

    /// Confirms or forgets the first entries noted by the image before, `left` when it left the
    /// graph.
    pub(crate) fn settle(&self, left: Option<u64>) {
        for slot in &self.slots {
            slot.cell.settle(left);
        }
    }

    /// Writes what the plan read, `reading` by resource, and the pass that takes the first entry
    /// of each texture that has one, `first_at` by resource.
    pub(crate) fn write(
        &self,
        reading: impl Fn(u32) -> CurrentReading,
        first_at: impl Fn(u32) -> Option<u32>,
    ) {
        for slot in &self.slots {
            let read = reading(slot.resource);
            let first = read.first.then(|| first_at(slot.resource)).flatten();
            slot.first_at
                .store(first.unwrap_or(NO_PASS), Ordering::Relaxed);
            slot.publication.store(read.publication, Ordering::Relaxed);
            let (texture, extent, format) = read.texture.map_or((NO_TEXTURE, 0, 0), |current| {
                (
                    current.texture.raw().to_word(),
                    word_of_pair(current.extent),
                    current.format.byte(),
                )
            });
            slot.extent.store(extent, Ordering::Relaxed);
            slot.format.store(format, Ordering::Relaxed);
            slot.texture.store(texture, Ordering::Release);
        }
    }

    /// The slot of the import `resource`.
    fn slot(&self, resource: u32) -> Option<&CurrentSlot> {
        let at = self
            .slots
            .binary_search_by_key(&resource, |slot| slot.resource)
            .ok()?;
        self.slots.get(at)
    }

    /// The texture of the import `resource` at this image; `None` for an empty cell, and for a
    /// resource that is no current import.
    pub(crate) fn texture(&self, resource: u32) -> Option<CurrentTexture> {
        let slot = self.slot(resource)?;
        current_of(
            slot.texture.load(Ordering::Acquire),
            slot.extent.load(Ordering::Relaxed),
            slot.format.load(Ordering::Relaxed),
        )
    }

    /// Whether the pass at `position` takes, at this image, the first entry of the texture of
    /// `resource`.
    pub(crate) fn enters_first_at(&self, resource: u32, position: usize) -> bool {
        self.slot(resource).is_some_and(|slot| {
            slot.first_at.load(Ordering::Relaxed) == t3dd_base::saturated_u32(position)
        })
    }

    /// Whether the pass at `position` takes the first entry of a texture at this image: its tape
    /// carries cuts its next images need not.
    pub(crate) fn takes_a_first_entry(&self, position: usize) -> bool {
        let position = t3dd_base::saturated_u32(position);
        self.slots
            .iter()
            .any(|slot| slot.first_at.load(Ordering::Relaxed) == position)
    }

    /// Whether the cell of the import `resource` has a newer publication than the one the plan
    /// read: its texture was replaced during the image. Never for another resource.
    pub(crate) fn retaken(&self, resource: u32) -> bool {
        self.slot(resource)
            .is_some_and(|slot| slot.cell.publication() != slot.publication.load(Ordering::Relaxed))
    }

    /// Whether a texture the plan read was replaced since and `device` names it no more: what its
    /// commands named is gone for its owner made another, never for good. A texture replaced by its
    /// owner and still there explains nothing (a producer that shows another at each image).
    pub(crate) fn any_replaced(&self, device: &GpuDevice) -> bool {
        self.slots.iter().any(|slot| {
            slot.cell.publication() != slot.publication.load(Ordering::Relaxed)
                && self
                    .texture(slot.resource)
                    .is_some_and(|read| device.texture_state(read.texture) != ResourceState::Ready)
        })
    }

    /// Notes in its cell each first entry whose pass is in the image `image` gathered now:
    /// `submitted` says it of a position.
    pub(crate) fn note_entries(&self, image: u64, submitted: impl Fn(usize) -> bool) {
        for slot in &self.slots {
            let first_at = slot.first_at.load(Ordering::Relaxed);
            if first_at != NO_PASS && usize::try_from(first_at).is_ok_and(&submitted) {
                slot.cell
                    .note_entry(slot.texture.load(Ordering::Relaxed), image);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::handle_at;

    use super::*;

    /// The texture of rank `rank`, its size `side` by one.
    fn texture(rank: u32, side: u32) -> CurrentTexture {
        CurrentTexture {
            texture: TextureId::from_raw(handle_at(rank)),
            extent: [side, 1],
            format: TextureFormat::Rgba8Unorm,
        }
    }

    /// What is published is read whole, by a clone too; a withdrawal reads as nothing; the same
    /// texture published again is another publication. Fault seen failing: the count left as it
    /// was by a publication of the same texture, its new content never recorded.
    #[test]
    fn a_publication_is_read_whole_and_counted() {
        let cell = TextureCell::new(FirstEntry::AsDeclared);
        assert_eq!(cell.read(), None);
        let owner = cell.clone();
        owner.publish(Some(texture(1, 4)));
        let first = cell.read_once();
        assert_eq!(first.texture, Some(texture(1, 4)));
        owner.publish(Some(texture(1, 4)));
        assert_ne!(cell.read_once().publication, first.publication);
        owner.publish(None);
        assert_eq!(cell.read(), None);
    }

    /// A reader on another thread never sees the size of one texture with another. Fault seen
    /// failing: the number read once only, before the words.
    #[test]
    fn a_texture_is_never_read_with_the_size_of_another() {
        const PUBLICATIONS: u32 = 200_000;
        let cell = TextureCell::new(FirstEntry::AsDeclared);
        cell.publish(Some(texture(1, 1)));
        let writer = cell.clone();
        let begun = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            let writing = scope.spawn(|| {
                begun.wait();
                for rank in 1..PUBLICATIONS {
                    writer.publish(Some(texture(rank, rank)));
                }
            });
            begun.wait();
            // Read for as long as the writer publishes.
            while !writing.is_finished() {
                if let Some(read) = cell.read() {
                    assert_eq!(read, texture(read.extent[0], read.extent[0]));
                }
            }
        });
    }

    /// A first entry is confirmed by the image that held it alone, once it left; lost, or
    /// followed by an image of a form without the cell, it is entered again without content. Fault
    /// seen failing: the entry confirmed by the end of another image.
    #[test]
    fn a_first_entry_is_confirmed_by_its_own_image() {
        let cell = TextureCell::new(FirstEntry::WithoutContent);
        cell.publish(Some(texture(1, 4)));
        let word = texture(1, 4).texture.raw().to_word();
        assert!(CurrentReading::of(&cell, true).first);
        assert!(!CurrentReading::of(&cell, false).first, "no layouts");
        for left in [None, Some(8)] {
            cell.note_entry(word, 7);
            cell.settle(left);
            assert!(CurrentReading::of(&cell, true).first, "left: {left:?}");
        }
        cell.note_entry(word, 7);
        cell.settle(Some(7));
        assert!(!CurrentReading::of(&cell, true).first);
        cell.publish(Some(texture(2, 4)));
        assert!(CurrentReading::of(&cell, true).first, "another texture");
    }
}

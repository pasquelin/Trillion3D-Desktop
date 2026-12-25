//! The content of the contributions of an output, the first word of its shape key (§3.7): the
//! content hash of their declarations — resources, imports and the numbers of the cells of their
//! versions, passes, uses, flags, pipelines, anchors, image blocks — never the number of a
//! deposit. A contribution deposited again with the same declarations gives the same word: its
//! output is not compiled again, its form, objects and placement kept (D16); a variant is found
//! again by its key. The code of a pass is not content: a deposit of the same declarations gives
//! its new code to the form in place, compiled from that same content, in a new image of it whose
//! passes record once (`RenderGraphs::take_code`).

use core::hash::{Hash, Hasher};

use t3dd_collections::ContentHasher;
use t3dd_gpu::LoadAction;

use crate::current::FirstEntry;
use crate::declare::{
    DeclaredPass, DeclaredResourceEntry, DeclaredUse, Extent, ImportedBuffer, ImportedTexture,
    PassSet, ResourceOrigin, UseKind,
};
use crate::version::VersionCell;

/// The content hasher seen as a hasher of the standard library, for the declarations that
/// derive `Hash`: each value written into it as its bytes. Its `finish` is never read: the hash
/// is the content hash `ContentHasher::finish` gives.
struct Feed(ContentHasher);

impl Hasher for Feed {
    fn write(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    fn finish(&self) -> u64 {
        0
    }
}

impl Feed {
    /// Writes the name of an alternative, its length first: what tells one from another.
    fn tag(&mut self, name: &str) {
        self.write_usize(name.len());
        self.write(name.as_bytes());
    }

    /// Writes a load action: its colour by the bits of each channel.
    fn load(&mut self, load: LoadAction) {
        match load {
            LoadAction::Load => self.tag("load"),
            LoadAction::Clear(colour) => {
                self.tag("clear");
                for channel in colour {
                    self.write_u32(channel.to_bits());
                }
            }
            LoadAction::DontCare => self.tag("dont_care"),
        }
    }

    /// Writes the cell of the version of an import by its number: the cell its owner publishes
    /// to is part of what is declared.
    fn cell(&mut self, cell: &VersionCell) {
        self.write_u64(cell.identity());
    }

    /// Writes a resource.
    fn resource(&mut self, entry: &DeclaredResourceEntry) {
        entry.name.hash(self);
        match &entry.origin {
            ResourceOrigin::Texture(desc) => {
                self.tag("texture");
                desc.hash(self);
            }
            ResourceOrigin::Buffer(desc) => {
                self.tag("buffer");
                desc.bytes.hash(self);
            }
            ResourceOrigin::ImportedTexture(ImportedTexture::Fixed { texture, version }) => {
                self.tag("imported_texture");
                texture.hash(self);
                self.cell(version);
            }
            ResourceOrigin::ImportedTexture(ImportedTexture::Varying(textures)) => {
                self.tag("imported_textures");
                textures.hash(self);
            }
            // The cell alone, never the texture it holds: a texture changed is no other content.
            ResourceOrigin::ImportedTexture(ImportedTexture::Current(cell)) => {
                self.tag("imported_current");
                self.write_u64(cell.identity());
                self.tag(match cell.first() {
                    FirstEntry::AsDeclared => "as_declared",
                    FirstEntry::WithoutContent => "without_content",
                });
            }
            ResourceOrigin::ImportedBuffer(ImportedBuffer::Fixed { buffer, version }) => {
                self.tag("imported_buffer");
                buffer.hash(self);
                self.cell(version);
            }
            ResourceOrigin::ImportedBuffer(ImportedBuffer::Varying(buffers)) => {
                self.tag("imported_buffers");
                buffers.hash(self);
            }
            ResourceOrigin::HistoryPrevious(desc, layers) => {
                self.tag("history_previous");
                desc.hash(self);
                layers.hash(self);
            }
            ResourceOrigin::HistoryCurrent(desc, layers) => {
                self.tag("history_current");
                desc.hash(self);
                layers.hash(self);
            }
        }
        entry.enter.hash(self);
        entry.leave.hash(self);
        entry.over.hash(self);
        entry.copied.hash(self);
    }

    /// Writes a use.
    fn used(&mut self, used: &DeclaredUse) {
        used.resource.hash(self);
        match used.kind {
            UseKind::Sample(stage) => {
                self.tag("sample");
                stage.hash(self);
            }
            UseKind::StorageRead(stage) => {
                self.tag("storage_read");
                stage.hash(self);
            }
            UseKind::StorageWrite(stage) => {
                self.tag("storage_write");
                stage.hash(self);
            }
            UseKind::StorageReadWrite(stage) => {
                self.tag("storage_read_write");
                stage.hash(self);
            }
            UseKind::Color { load, store } => {
                self.tag("color");
                self.load(load);
                store.hash(self);
            }
            UseKind::Depth {
                load,
                store,
                writes,
            } => {
                self.tag("depth");
                self.load(load);
                store.hash(self);
                writes.hash(self);
            }
            UseKind::LocalRead => self.tag("local_read"),
            UseKind::IndirectArgs => self.tag("indirect_args"),
            UseKind::VertexIndex => self.tag("vertex_index"),
            UseKind::CopyFrom => self.tag("copy_from"),
            UseKind::CopyTo => self.tag("copy_to"),
        }
        used.range.hash(self);
        used.full_write.hash(self);
        used.keep_declared.hash(self);
    }

    /// Writes a pass, its code left out.
    fn pass(&mut self, pass: &DeclaredPass) {
        pass.name.hash(self);
        self.write_usize(pass.uses.len());
        for used in &pass.uses {
            self.used(used);
        }
        pass.flags.optional.hash(self);
        pass.flags.async_candidate.hash(self);
        pass.flags.keeps_output.hash(self);
        pass.items.hash(self);
        pass.pipelines.hash(self);
        pass.anchors.hash(self);
        pass.concurrent_with.hash(self);
    }

    /// Writes a contribution.
    fn set(&mut self, set: &PassSet) {
        set.contribution.hash(self);
        set.rank.hash(self);
        self.write_usize(set.resources.len());
        for entry in &set.resources {
            self.resource(entry);
        }
        self.write_usize(set.passes.len());
        for pass in &set.passes {
            self.pass(pass);
        }
        self.write_usize(set.blocks.len());
        for block in &set.blocks {
            block.name.hash(self);
            block.bytes.hash(self);
        }
    }
}

/// Whether a resource of the contributions `sets` follows the extent of the output: without one,
/// the extent shapes nothing, and a form is never compiled again for a size (R5.7).
pub(crate) fn follows_extent(sets: &[PassSet]) -> bool {
    sets.iter()
        .flat_map(|set| &set.resources)
        .any(|entry| match &entry.origin {
            ResourceOrigin::Texture(desc)
            | ResourceOrigin::HistoryPrevious(desc, _)
            | ResourceOrigin::HistoryCurrent(desc, _) => {
                matches!(desc.extent, Extent::OutputScaled { .. })
            }
            ResourceOrigin::Buffer(_)
            | ResourceOrigin::ImportedTexture(_)
            | ResourceOrigin::ImportedBuffer(_) => false,
        })
}

/// The content word of the contributions `sets`, in their order: the first word of the content
/// hash of their declarations. Off the image, at a deposit.
pub(crate) fn content_word(sets: &[PassSet]) -> u64 {
    let mut feed = Feed(ContentHasher::new());
    feed.write_usize(sets.len());
    for set in sets {
        feed.set(set);
    }
    feed.0.finish().head_word()
}

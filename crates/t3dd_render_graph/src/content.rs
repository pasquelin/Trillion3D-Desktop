//! The content of the contributions of an output, the first word of its shape key (§3.7): the
//! content hash of their declarations — resources, imports and the cells of their versions,
//! passes, uses, flags, pipelines, anchors, image blocks — never the number of a deposit. A
//! contribution deposited again with the same declarations gives the same word: its output is
//! not compiled again and keeps its kept tapes (D16); a variant is found again by its key. The
//! code of a pass is not content: the one of the form in place stays.

use core::hash::{Hash, Hasher};

use t3dd_collections::ContentHasher;
use t3dd_gpu::LoadAction;

use crate::declare::{
    DeclaredPass, DeclaredResourceEntry, DeclaredUse, ImportedBuffer, ImportedTexture, PassSet,
    ResourceOrigin, UseKind,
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
    /// Writes a tag that tells one alternative from another.
    fn tag(&mut self, tag: u8) {
        self.write_u8(tag);
    }

    /// Writes a load action: its colour by the bits of each channel.
    fn load(&mut self, load: LoadAction) {
        match load {
            LoadAction::Load => self.tag(0),
            LoadAction::Clear(colour) => {
                self.tag(1);
                for channel in colour {
                    self.write_u32(channel.to_bits());
                }
            }
            LoadAction::DontCare => self.tag(2),
        }
    }

    /// Writes the cell of the version of an import by its identity: the cell its owner publishes
    /// to is part of what is declared.
    fn cell(&mut self, cell: &VersionCell) {
        self.write_usize(cell.identity());
    }

    /// Writes a resource.
    fn resource(&mut self, entry: &DeclaredResourceEntry) {
        entry.name.hash(self);
        match &entry.origin {
            ResourceOrigin::Texture(desc) => {
                self.tag(0);
                desc.hash(self);
            }
            ResourceOrigin::Buffer(desc) => {
                self.tag(1);
                desc.bytes.hash(self);
            }
            ResourceOrigin::ImportedTexture(ImportedTexture::Fixed { texture, version }) => {
                self.tag(2);
                texture.hash(self);
                self.cell(version);
            }
            ResourceOrigin::ImportedTexture(ImportedTexture::Varying(textures)) => {
                self.tag(3);
                textures.hash(self);
            }
            ResourceOrigin::ImportedBuffer(ImportedBuffer::Fixed { buffer, version }) => {
                self.tag(4);
                buffer.hash(self);
                self.cell(version);
            }
            ResourceOrigin::ImportedBuffer(ImportedBuffer::Varying(buffers)) => {
                self.tag(5);
                buffers.hash(self);
            }
            ResourceOrigin::HistoryPrevious(desc, layers) => {
                self.tag(6);
                desc.hash(self);
                layers.hash(self);
            }
            ResourceOrigin::HistoryCurrent(desc, layers) => {
                self.tag(7);
                desc.hash(self);
                layers.hash(self);
            }
        }
        entry.enter.hash(self);
        entry.leave.hash(self);
    }

    /// Writes a use.
    fn used(&mut self, used: &DeclaredUse) {
        used.resource.hash(self);
        match used.kind {
            UseKind::Sample(stage) => {
                self.tag(0);
                stage.hash(self);
            }
            UseKind::StorageRead(stage) => {
                self.tag(1);
                stage.hash(self);
            }
            UseKind::StorageWrite(stage) => {
                self.tag(2);
                stage.hash(self);
            }
            UseKind::StorageReadWrite(stage) => {
                self.tag(3);
                stage.hash(self);
            }
            UseKind::Color { load, store } => {
                self.tag(4);
                self.load(load);
                store.hash(self);
            }
            UseKind::Depth {
                load,
                store,
                writes,
            } => {
                self.tag(5);
                self.load(load);
                store.hash(self);
                writes.hash(self);
            }
            UseKind::LocalRead => self.tag(6),
            UseKind::IndirectArgs => self.tag(7),
            UseKind::VertexIndex => self.tag(8),
            UseKind::CopyFrom => self.tag(9),
            UseKind::CopyTo => self.tag(10),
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

//! The passes of the panel: a picture just drawn sent into its buffer, then the buffer copied over the
//! image of the window, after everything the other modules draw there (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/005-api-publique.md`,
//! the import laid over). No shader, no blend: a copy of small opaque texels.
//!
//! The passes are deposited while the panel is shown and withdrawn when it is hidden: hidden, the graph
//! of the window has nothing of it.

use std::sync::Arc;

use t3dd_base::{HasErrorCode, NameKey};
use t3dd_gpu::{
    BufferCopy, BufferRange, BufferRef, BufferTexels, EXTENT_AXES, GpuError, TextureCopy,
    TextureRegion,
};
use t3dd_present::{OutputCounters, OutputShared};
use t3dd_render_graph::{
    ContributionId, CurrentTexture, CurrentTextures, DeclaredResource, DeclaredTexture, ImageFacts,
    ImportedBuffer, PassContext, PassRecord, PassSet, PassSetBuilder, RecordFault,
    RenderGraphError, Stamp, Use, UseToken,
};

use crate::sheet::{Layout, Sheet, Slot};

/// Fixed (structure): the contribution of the panel in an output, the first four letters of its
/// name: no other module takes the same number.
pub(crate) const CONTRIBUTION: ContributionId = ContributionId(u32::from_be_bytes(*b"debu"));
/// Fixed (structure): its rank, the last: over everything the other modules draw.
const CONTRIBUTION_RANK: u16 = u16::MAX;

/// A name of the graph.
const fn key(name: &str) -> NameKey {
    match NameKey::new(name) {
        Ok(key) => key,
        Err(_) => panic!("a name key"),
    }
}

/// Fixed (format): the names of the two passes, of the import of the picture and of that of the
/// window.
const SEND_PASS: NameKey = key("debug_panel_send");
const PASS: NameKey = key("debug_panel");
const PICTURE_IMPORT: NameKey = key("debug_panel_picture");
const WINDOW_IMPORT: NameKey = key("debug_panel_window");

/// Fixed (format): the stamp of the copy: it depends on the texture of the window alone, which
/// the graph follows.
const COPY_STAMP: Stamp = Stamp(0);

/// The pass that sends a picture just drawn into its buffer.
struct PanelSend {
    slot: Arc<Slot>,
    shared: Arc<OutputShared>,
    sheet: Arc<Sheet>,
    /// The bytes of its buffer.
    bytes: u64,
}

impl PassRecord for PanelSend {
    fn due(&self, _image: &ImageFacts, _current: &CurrentTextures<'_>) -> bool {
        let due = self
            .slot
            .unsent(OutputCounters::read(&self.shared.counters.presented));
        if due {
            self.slot.note_written();
        }
        due
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let recorder = ctx.recorder();
        let buffer = self.sheet.buffer;
        let send = |texels: &[u8]| -> Result<(), GpuError> {
            let mut written = Ok(());
            let from = match recorder.upload(texels.len(), &mut |bytes| {
                written = bytes.write(0, texels);
            }) {
                Ok(from) => from,
                // The scene fills the ring first: the panel waits, its image is never lost for it.
                // The thread puts another picture once this image is out, and asks its image.
                Err(GpuError::UploadFull { .. }) => {
                    self.slot.note_refused();
                    if !self.slot.sent() {
                        // A buffer never written holds anything: it is copied blank.
                        let whole = BufferRange {
                            buffer: BufferRef::Buffer(buffer),
                            offset: 0,
                            bytes: self.bytes,
                        };
                        recorder.fill_buffer(whole, 0);
                    }
                    return Ok(());
                }
                Err(error) => return Err(error),
            };
            written?;
            recorder.copy_buffer(&BufferCopy {
                from,
                to: buffer,
                to_offset: 0,
            });
            self.slot.note_sent();
            Ok(())
        };
        self.slot
            .with_texels(send)
            .unwrap_or(Ok(()))
            .map_err(|error| RecordFault { code: error.code() })
    }
}

/// The pass that copies the buffer over the window.
struct PanelCopy {
    slot: Arc<Slot>,
    /// Held as long as a form of the graph names its buffer.
    sheet: Arc<Sheet>,
    layout: Layout,
    window: (DeclaredTexture, UseToken),
    /// The pixels between the panel and the two sides of the window, from the top left corner.
    margin: u32,
}

/// The part of the panel `panel` the window `window` has room for, `margin` pixels from its corner;
/// `None` without room, or when the two are not of one format, the rule of a copy.
fn shared_part(panel: &Layout, window: CurrentTexture, margin: u32) -> Option<[u32; EXTENT_AXES]> {
    let part = [0, 1]
        .map(|axis: usize| panel.extent[axis].min(window.extent[axis].saturating_sub(margin)));
    (panel.format == window.format && part.iter().all(|side| *side > 0)).then_some(part)
}

impl PassRecord for PanelCopy {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        COPY_STAMP
    }

    fn due(&self, _image: &ImageFacts, current: &CurrentTextures<'_>) -> bool {
        // Not on a picture that came: the pass that sends may be switched off, or judged before it.
        self.slot.written()
            && current
                .get(self.window.0)
                .is_some_and(|window| shared_part(&self.layout, window, self.margin).is_some())
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        // Never recorded without its window: not due then. A window made smaller since the look of
        // `due` may leave no room: nothing is copied.
        if let Some(window) = ctx.current(self.window.1)
            && let Some(extent) = shared_part(&self.layout, window, self.margin)
        {
            ctx.recorder().copy_texture(&TextureCopy::BufferToTexture {
                from: BufferTexels {
                    range: BufferRange {
                        buffer: BufferRef::Buffer(self.sheet.buffer),
                        offset: 0,
                        bytes: self.layout.bytes(),
                    },
                    row_bytes: self.layout.row_bytes,
                },
                to: TextureRegion {
                    x: self.margin,
                    y: self.margin,
                    ..TextureRegion::corner(window.texture)
                },
                extent,
            });
        }
        Ok(())
    }
}

/// The contribution of the panel to the window `shared`: the pictures of `slot`, laid as `layout`,
/// sent into `sheet` and copied `margin` pixels from the corner.
///
/// # Errors
///
/// What the graph of rendering refuses of a declaration.
pub(crate) fn contribution(
    slot: &Arc<Slot>,
    sheet: &Arc<Sheet>,
    layout: Layout,
    shared: &Arc<OutputShared>,
    margin: u32,
) -> Result<PassSet, RenderGraphError> {
    let mut builder = PassSetBuilder::new(CONTRIBUTION, CONTRIBUTION_RANK);
    let picture = builder.import_buffer(
        PICTURE_IMPORT,
        ImportedBuffer::Fixed {
            buffer: sheet.buffer,
            version: slot.version.clone(),
        },
        Use::CopySource,
        Use::CopySource,
    );
    let window = builder.overlay_texture(WINDOW_IMPORT, shared.output_cell(), Use::CopySource);
    let mut send = builder.pass(SEND_PASS);
    send.copy_to(DeclaredResource::Buffer(picture));
    // Skipped, its buffer holds what an image before sent.
    send.optional().keeps_output();
    send.record(Box::new(PanelSend {
        slot: Arc::clone(slot),
        shared: Arc::clone(shared),
        sheet: Arc::clone(sheet),
        bytes: layout.bytes(),
    }));
    let mut pass = builder.pass(PASS);
    pass.copy_from(DeclaredResource::Buffer(picture));
    let written = pass.copy_to(DeclaredResource::Texture(window)).token();
    pass.optional();
    pass.record(Box::new(PanelCopy {
        slot: Arc::clone(slot),
        sheet: Arc::clone(sheet),
        layout,
        window: (window, written),
        margin,
    }));
    builder.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::Replaced;
    use t3dd_base::test_support::{allocations_of, handle_at};
    use t3dd_gpu::conformance::open_reference;
    use t3dd_gpu::test_support::watched_device;
    use t3dd_gpu::{
        BindIndex, BufferId, GpuDevice, ResourceState, TextureDesc, TextureFormat, TextureId,
        TextureUsage,
    };
    use t3dd_platform::WindowId;
    use t3dd_render_graph::test_support::{CURRENT, image_of_sets_by_hand, play_by_hand};
    use t3dd_render_graph::{
        CardObject, ImportedTexture, OutputImage, PassDecision, SkipReason, TextureCell,
    };
    use t3dd_tasks::{Scheduler, SchedulerConfig};
    use t3dd_topology::test_support::{TEST_CORES, one_level_machine};

    const FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;
    const WINDOW: [u32; EXTENT_AXES] = [64, 64];
    const PANEL: [u32; EXTENT_AXES] = [16, 8];

    /// The panel is cut by a small window, never written past it, and never copied into another
    /// format.
    #[test]
    fn the_panel_stays_in_its_window() {
        let panel = Layout {
            extent: [100, 50],
            format: FORMAT,
            row_bytes: 400,
        };
        let part = |extent, format| {
            let window = CurrentTexture {
                texture: TextureId::from_raw(handle_at(1)),
                extent,
                format,
            };
            shared_part(&panel, window, 10)
        };
        assert_eq!(part([500, 500], FORMAT), Some([100, 50]));
        assert_eq!(part([80, 500], FORMAT), Some([70, 50]));
        assert_eq!(part([10, 500], FORMAT), None, "no room");
        assert_eq!(part([500, 500], TextureFormat::Rgba8Unorm), None);
    }

    /// What draws the window under the panel: a pass that writes it whole, its commands of no matter
    /// here.
    struct Scene;

    impl PassRecord for Scene {
        fn record(
            &self,
            _ctx: &mut PassContext<'_>,
            _items: core::ops::Range<u32>,
        ) -> Result<(), RecordFault> {
            Ok(())
        }
    }

    fn scene(window: &TextureCell) -> PassSet {
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let window = builder.import_texture(
            key("scene_window"),
            ImportedTexture::Current(window.clone()),
            Use::CopySource,
            Use::CopySource,
        );
        let mut pass = builder.pass(key("scene"));
        let written = pass.copy_to(DeclaredResource::Texture(window)).token();
        pass.full_write(written);
        pass.record(Box::new(Scene));
        builder
            .finish()
            .unwrap_or_else(|error| panic!("the scene: {error}"))
    }

    /// A panel on a window of the reference device, its images played by hand.
    struct Rig {
        device: Arc<GpuDevice>,
        shared: Arc<OutputShared>,
        slot: Arc<Slot>,
        layout: Layout,
        image: Arc<OutputImage>,
        buffer: BufferId,
        replaced: Replaced,
        /// Goes after the device, whose watcher runs on it.
        _scheduler: Scheduler,
    }

    impl Rig {
        fn new() -> Self {
            Self::with(|_| PANEL)
        }

        /// A rig whose panel has the size `panel` gives on its device.
        fn with(panel: impl Fn(&GpuDevice) -> [u32; EXTENT_AXES]) -> Self {
            let Ok(Some((scheduler, device))) = watched_device(
                &SchedulerConfig::for_tests(1, 1),
                &one_level_machine(TEST_CORES),
                &|| open_reference().map(Some),
            ) else {
                panic!("the device of the reference");
            };
            let account = t3dd_alloc::declare_account("debug_panel.tests")
                .unwrap_or_else(|error| panic!("an account: {error:?}"));
            let name = t3dd_collections::intern("debug_panel.tests")
                .unwrap_or_else(|error| panic!("a name: {error:?}"));
            let usage = TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION);
            let texture = device
                .create_texture(
                    &TextureDesc::one_level(WINDOW, FORMAT, usage, account, name),
                    None,
                )
                .unwrap_or_else(|error| panic!("a texture: {error}"));
            let shared = Arc::new(OutputShared::new(WindowId::from_raw(handle_at(0))));
            shared.output_cell().publish(Some(CurrentTexture {
                texture,
                extent: WINDOW,
                format: FORMAT,
            }));
            let layout =
                Layout::on(&device, panel(&device), FORMAT).unwrap_or_else(|| panic!("a layout"));
            let sheet =
                Arc::new(Sheet::new(&device, &layout).unwrap_or_else(|error| panic!("{error}")));
            let slot = Arc::new(Slot::new());
            let set = contribution(&slot, &sheet, layout, &shared, 2)
                .unwrap_or_else(|error| panic!("the contribution: {error}"));
            let buffer = CardObject::Buffer {
                buffer: sheet.buffer,
                index: BindIndex(0),
                bytes: layout.bytes(),
            };
            let (image, _) = image_of_sets_by_hand(
                &device,
                &[scene(shared.output_cell()), set],
                &[CURRENT, buffer, CURRENT],
                WINDOW,
            );
            Self {
                device,
                shared,
                slot,
                layout,
                image,
                buffer: sheet.buffer,
                replaced: Replaced::default(),
                _scheduler: scheduler,
            }
        }

        fn put(&mut self) {
            let bytes = usize::try_from(self.layout.bytes()).unwrap_or(0);
            self.replaced
                .put(&self.slot, &self.shared, vec![u8::MAX; bytes]);
        }

        /// One image; `out` when it leaves its window, lost otherwise. What the two passes did.
        fn play(&self, out: bool) -> [Option<PassDecision>; 2] {
            assert!(play_by_hand(&self.image, &self.device), "the image left");
            if out {
                OutputCounters::count(&self.shared.counters.presented);
            }
            // The pass of the scene comes first.
            [self.image.decision(1), self.image.decision(2)]
        }
    }

    const NOT_DUE: Option<PassDecision> = Some(PassDecision::Skip(SkipReason::NotDue));
    const SENT: Option<PassDecision> = Some(PassDecision::Record);

    /// A picture is sent by the images themselves, and again until one that sent it is out: the
    /// images lost do not count. Then the buffer is copied alone.
    #[test]
    fn a_picture_is_sent_until_an_image_that_sent_it_is_out() {
        const LOST: usize = 6;
        const MOST: usize = 16;
        let mut rig = Rig::new();
        assert_eq!(rig.play(true), [NOT_DUE; 2], "no picture yet");
        rig.put();
        for _ in 0..LOST {
            assert_eq!(rig.play(false)[0], SENT, "lost: sent again");
        }
        let sent = (0..MOST).take_while(|_| rig.play(true)[0] == SENT).count();
        assert!((2..MOST).contains(&sent), "{sent} sends");
        let [send, copy] = rig.play(true);
        assert_eq!(send, NOT_DUE);
        assert_ne!(copy, NOT_DUE, "the panel stays");
    }

    /// A picture the upload ring has no room for loses no image of the window, and the thread
    /// learns it.
    #[test]
    fn a_picture_the_ring_refuses_loses_no_image() {
        const WIDE: u32 = 1_024;
        const TEXEL: u32 = 4;
        // A row more than a whole region holds.
        let mut rig = Rig::with(|device| {
            let rows = device.upload_ring().region_bytes() / u64::from(WIDE * TEXEL) + 1;
            [WIDE, u32::try_from(rows).unwrap_or(u32::MAX)]
        });
        rig.put();
        // `play` sees the image leave.
        assert_eq!(rig.play(true), [SENT; 2]);
        assert!(rig.slot.take_refused() && !rig.slot.sent());
    }

    /// The images of the panel allocate nothing, for a new picture either: the memory of the one it
    /// replaces is given back by the thread.
    #[test]
    fn the_passes_allocate_nothing() {
        const WARM: usize = 4;
        const IMAGES: usize = 16;
        let mut rig = Rig::new();
        for _ in 0..WARM {
            rig.put();
            rig.play(true);
        }
        let mut total = 0;
        for _ in 0..IMAGES {
            rig.put();
            total += allocations_of!(|| {
                assert_eq!(rig.play(true)[0], SENT);
            });
        }
        assert_eq!(total, 0);
    }

    /// The buffer goes back to the card with the last form that names it.
    #[test]
    fn the_buffer_leaves_with_its_passes() {
        let rig = Rig::new();
        assert_eq!(rig.device.buffer_state(rig.buffer), ResourceState::Ready);
        drop(rig.image);
        assert_ne!(rig.device.buffer_state(rig.buffer), ResourceState::Ready);
    }
}

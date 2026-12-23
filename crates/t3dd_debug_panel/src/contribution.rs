//! The passes of the panel: a picture just drawn sent into its buffer, then the buffer copied over the
//! image of the window, after everything the other modules draw there (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/005-api-publique.md`,
//! the import laid over). No shader, no blend: a copy of small opaque texels.
//!
//! It lies in the top left corner of the window. In a window whose interface the processor paints, it
//! lies in the view under that interface, at its top right, below what the interface shows there: never
//! on the interface around the view. The place it leaves is drawn again by what fills the window: the
//! copy of the view runs again once the view or what lies over it moved, and in a graph made again.
//!
//! The passes are deposited while the panel is shown and withdrawn when it is hidden: hidden, the graph
//! of the window has nothing of it.

use std::sync::Arc;

use t3dd_base::{HasErrorCode, NameKey};
use t3dd_gpu::{
    BufferCopy, BufferId, BufferRange, BufferRef, BufferTexels, EXTENT_AXES, GpuError,
    PassRecorder, TextureCopy, TextureRegion,
};
use t3dd_present::{Area, OutputCounters, OutputShared, ViewPlace};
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

/// Looks whether an image of the window `shared` that sent a picture of `slot` left. A slot is of one
/// graph, thus of one stage: the numbers of its images never start again.
fn settle(slot: &Slot, shared: &OutputShared) {
    slot.settle(|image| shared.was_presented(image));
}

/// The pass that sends a picture just drawn into its buffer.
struct PanelSend {
    slot: Arc<Slot>,
    shared: Arc<OutputShared>,
    sheet: Arc<Sheet>,
    /// The bytes of its buffer.
    bytes: u64,
}

impl PassRecord for PanelSend {
    fn due(&self, image: &ImageFacts, _current: &CurrentTextures<'_>) -> bool {
        settle(&self.slot, &self.shared);
        let presented = OutputCounters::read(&self.shared.counters.presented);
        let due = self.slot.unsent(presented);
        if due {
            self.slot.note_written(image.image());
        }
        due
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let image = ctx.facts().image();
        let whole = BufferRange {
            buffer: BufferRef::Buffer(self.sheet.buffer),
            offset: 0,
            bytes: self.bytes,
        };
        send(
            ctx.recorder(),
            &self.slot,
            (self.sheet.buffer, whole),
            image,
        )
        .map_err(|error| RecordFault { code: error.code() })
    }
}

/// Records, for the image `image`, the sending of the picture of `slot` into `buffer`, `whole` its
/// range. No allocation, a refusal of the upload ring included.
fn send(
    recorder: &mut PassRecorder<'_>,
    slot: &Slot,
    (buffer, whole): (BufferId, BufferRange),
    image: u64,
) -> Result<(), GpuError> {
    let sent = slot.with_texels(|texels| {
        let mut written = Ok(());
        let from = recorder.upload(texels.len(), &mut |bytes| {
            written = bytes.write(0, texels);
        })?;
        written.map(|()| from)
    });
    match sent {
        None => Ok(()),
        Some(Ok(from)) => {
            recorder.copy_buffer(&BufferCopy {
                from,
                to: buffer,
                to_offset: 0,
            });
            slot.note_sent(image);
            Ok(())
        }
        // The scene fills the ring first: the panel waits, its image is never lost for it. The
        // thread puts another picture once this image is out, and asks its image.
        Some(Err(GpuError::UploadFull { .. })) => {
            slot.note_refused();
            if !slot.settled() {
                // No image that sent a picture left: the buffer may hold anything. It is copied blank.
                recorder.fill_buffer(whole, 0);
            }
            Ok(())
        }
        Some(Err(error)) => Err(error),
    }
}

/// The pass that copies the buffer over the window.
struct PanelCopy {
    slot: Arc<Slot>,
    shared: Arc<OutputShared>,
    /// Held as long as a form of the graph names its buffer.
    sheet: Arc<Sheet>,
    layout: Layout,
    window: (DeclaredTexture, UseToken),
    /// The pixels between the panel and the sides of what it lies in.
    margin: u32,
}

/// The part of a panel of `size` a room of `room` has place for, `margin` pixels from its corner;
/// `None` without place.
fn part_in(
    size: [u32; EXTENT_AXES],
    room: [u32; EXTENT_AXES],
    margin: u32,
) -> Option<[u32; EXTENT_AXES]> {
    let part = [0, 1].map(|axis: usize| size[axis].min(room[axis].saturating_sub(margin)));
    part.iter().all(|side| *side > 0).then_some(part)
}

/// Where a panel of `size` lies in the view of `place`: at its top right, `margin` pixels from its
/// sides, below what the interface shows there; over it in a view with no room below. `None` when the
/// view has no room.
fn place_in_view(size: [u32; EXTENT_AXES], place: &ViewPlace, margin: u32) -> Option<Area> {
    let view = place.area();
    let [w, h] = part_in(size, [view.w, view.h], margin)?;
    let x = view.right() - w - margin;
    let top = view.y + margin;
    let mut panel = Area::new(x, top, w, h);
    // Each turn goes below one cover at least, never met again: as many turns as covers.
    while let Some(cover) = place
        .covers()
        .iter()
        .find(|cover| cover.cut_to(panel).is_some())
    {
        panel.y = cover.bottom().saturating_add(margin);
        if panel.bottom() > view.bottom() {
            panel.y = top;
            break;
        }
    }
    Some(panel)
}

/// Where the panel `panel` lies in the texture `window` of the window `shared`; `None` without room,
/// without a view under a painted interface, or when the two are not of one format, the rule of a copy.
fn place_on(
    panel: &Layout,
    (shared, window): (&OutputShared, CurrentTexture),
    margin: u32,
) -> Option<Area> {
    if panel.format != window.format {
        return None;
    }
    if let Some(view) = shared.view_place() {
        let whole = Area::of(window.extent);
        return place_in_view(panel.extent, &view, margin).filter(|place| place.within(&whole));
    }
    if shared.is_painted() {
        return None;
    }
    let [w, h] = part_in(panel.extent, window.extent, margin)?;
    Some(Area::new(margin, margin, w, h))
}

impl PanelCopy {
    /// Where the panel lies in `window` ([`place_on`]).
    fn place(&self, window: CurrentTexture) -> Option<Area> {
        place_on(&self.layout, (&self.shared, window), self.margin)
    }
}

impl PassRecord for PanelCopy {
    /// Its place: the graph follows the texture of the window and the picture.
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        Stamp(self.shared.view_placed())
    }

    fn due(&self, image: &ImageFacts, current: &CurrentTextures<'_>) -> bool {
        // Read here too: the pass that sends may be switched off.
        settle(&self.slot, &self.shared);
        self.slot.written_for(image.image())
            && current
                .get(self.window.0)
                .is_some_and(|window| self.place(window).is_some())
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        // Never recorded without its window: not due then. A window made smaller since the look of
        // `due` may leave no room: nothing is copied.
        if let Some(window) = ctx.current(self.window.1)
            && let Some(place) = self.place(window)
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
                    x: place.x,
                    y: place.y,
                    ..TextureRegion::corner(window.texture)
                },
                extent: [place.w, place.h],
            });
        }
        Ok(())
    }
}

/// The contribution of the panel to the window `shared`: the pictures of `slot`, laid as `layout`,
/// sent into `sheet` and copied `margin` pixels from the corner of the window or of its view.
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
        shared: Arc::clone(shared),
        sheet: Arc::clone(sheet),
        layout,
        window: (window, written),
        margin,
    }));
    builder.finish()
}

#[cfg(test)]
pub(crate) mod tests {
    use core::cell::Cell;

    use super::*;
    use crate::drawer::{Place, Target};
    use crate::sheet::Replaced;
    use t3dd_base::test_support::{allocations_of, handle_at};
    use t3dd_gpu::conformance::{ServedCard, open_reference};
    use t3dd_gpu::test_support::{TEST_DEVICE_WAIT_LIMIT, watched_device};
    use t3dd_gpu::{
        BindIndex, GpuDevice, ResourceState, TextureDesc, TextureFormat, TextureId, TextureUsage,
    };
    use t3dd_platform::WindowId;
    use t3dd_render_graph::test_support::{CURRENT, image_of_sets_by_hand, play_by_hand};
    use t3dd_render_graph::{
        CardObject, ImportedTexture, OutputImage, PassDecision, SkipReason, TextureCell,
        open_upload_regions,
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
        let shared = Arc::new(OutputShared::new(WindowId::from_raw(handle_at(0))));
        let place = |extent, format| {
            let window = CurrentTexture {
                texture: TextureId::from_raw(handle_at(1)),
                extent,
                format,
            };
            place_on(&panel, (&shared, window), 10)
        };
        assert_eq!(place([500, 500], FORMAT), Some(Area::new(10, 10, 100, 50)));
        assert_eq!(place([80, 500], FORMAT), Some(Area::new(10, 10, 70, 50)));
        assert_eq!(place([10, 500], FORMAT), None, "no room");
        assert_eq!(place([500, 500], TextureFormat::Rgba8Unorm), None);
        // An interface painted there, without a view: never on it.
        let painter = t3dd_present::PaintedLayer::open(&shared, Box::new(|| {}));
        assert!(painter.is_some());
        assert_eq!(place([500, 500], FORMAT), None, "on the interface");
        // The view of an editor, under its interface.
        t3dd_present::test_support::place_view(&shared, Area::new(200, 100, 250, 300));
        assert_eq!(
            place([500, 500], FORMAT),
            Some(Area::new(340, 110, 100, 50))
        );
        assert_eq!(place([300, 500], FORMAT), None, "a window made smaller");
    }

    /// In a view the panel lies at the top right, inside, below what the interface shows there; over
    /// it when nothing is left below; and nowhere in a view without room. Faults to be seen: placed
    /// from the corner of the window; laid over a bar with room below; written past the view.
    #[test]
    fn the_panel_lies_in_the_view_below_what_covers_it() {
        const SIZE: [u32; EXTENT_AXES] = [100, 50];
        const MARGIN: u32 = 10;
        let view = Area::new(200, 100, 600, 400);
        let placed = |view: Area, covers: &[Area]| {
            let mut place = ViewPlace::new(view);
            for cover in covers {
                assert!(place.cover(*cover), "{cover:?}");
            }
            place_in_view(SIZE, &place, MARGIN)
        };
        let corner = Area::new(690, 110, 100, 50);
        assert_eq!(placed(view, &[]), Some(corner));
        let left = Area::new(210, 110, 60, 380);
        assert_eq!(placed(view, &[left]), Some(corner), "a bar elsewhere");
        let bar = Area::new(280, 110, 500, 40);
        assert_eq!(
            placed(view, &[left, bar]),
            Some(Area::new(690, 160, 100, 50)),
            "below the bar"
        );
        let full = Area::new(280, 110, 500, 370);
        assert_eq!(placed(view, &[left, full]), Some(corner), "no room below");
        let small = Area::new(200, 100, 60, 30);
        assert_eq!(placed(small, &[]), Some(Area::new(200, 110, 50, 20)));
        assert_eq!(placed(Area::new(200, 100, 10, 400), &[]), None);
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
    pub(crate) struct Rig {
        pub(crate) device: Arc<GpuDevice>,
        pub(crate) shared: Arc<OutputShared>,
        pub(crate) slot: Arc<Slot>,
        layout: Layout,
        image: Arc<OutputImage>,
        buffer: BufferId,
        replaced: Replaced,
        /// The images played.
        played: Cell<u64>,
        /// Goes after the device, whose watcher runs on it.
        _scheduler: Scheduler,
    }

    /// Fixed (structure): the ranks of the two passes, after that of the scene.
    const SEND: usize = 1;
    const COPY: usize = 2;

    /// Takes by `take`, which says whether it took the bytes asked, all there is under `most` bytes.
    fn take_all(most: u64, take: &mut dyn FnMut(u64) -> bool) {
        let mut bytes = most;
        while bytes > 0 {
            if !take(bytes) {
                bytes /= 2;
            }
        }
    }

    impl Rig {
        fn new() -> Self {
            Self::with(|_| PANEL)
        }

        /// A rig whose panel has the size `panel` gives on its device.
        pub(crate) fn with(panel: impl Fn(&GpuDevice) -> [u32; EXTENT_AXES]) -> Self {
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
                played: Cell::new(0),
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
            // The graph numbers from 1 the images played by hand.
            let image = self.played.get() + 1;
            self.played.set(image);
            if out {
                self.leave(image);
            }
            // The pass of the scene comes first.
            [self.image.decision(SEND), self.image.decision(COPY)]
        }

        /// The image `image` leaves its window.
        fn leave(&self, image: u64) {
            // Played by hand, an image is of no stage.
            self.shared.counters.note_presented(0, image);
        }

        /// The panel as its thread draws it.
        pub(crate) fn target(&self) -> Arc<Target> {
            Arc::new(Target {
                shared: Arc::clone(&self.shared),
                canvas: Some(crate::drawer::PanelCanvas {
                    slot: Arc::clone(&self.slot),
                    buffer: self.buffer,
                    layout: self.layout,
                    place: Place { dot: 1, margin: 2 },
                }),
                turn: self.shared.events.next_turn(),
            })
        }

        /// Takes all the regions of the images hold: the ring refuses the next picture.
        fn fill_ring(&self) {
            open_upload_regions(&self.device);
            for region in 0..self.device.upload_ring().regions() {
                let most = self.device.upload_ring().region_bytes();
                take_all(most, &mut |bytes| {
                    self.device
                        .take_upload_chunk(region, bytes, &mut |_| ())
                        .is_ok()
                });
            }
        }

        /// Gives back all the regions hold.
        fn empty_ring(&self) {
            for region in 0..self.device.upload_ring().regions() {
                self.device.abandon_upload_region(region);
            }
        }

        /// Switches the pass that sends off, or on again.
        fn switch_send(&self, off: bool) {
            if let Err(error) = self.image.switch_pass(SEND_PASS, off) {
                panic!("the pass that sends: {error}");
            }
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

    /// Whether the pass that copies ran, its tape recorded or kept.
    fn copied(copy: Option<PassDecision>) -> bool {
        copy.is_some_and(|copy| !matches!(copy, PassDecision::Skip(_)))
    }

    /// Whether the buffer was written, then copied.
    fn shown([send, copy]: [Option<PassDecision>; 2]) -> bool {
        send == SENT && copied(copy)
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
        assert!(shown(rig.play(true)));
        assert!(rig.slot.take_refused());
        assert!(shown(rig.play(true)), "blank again: nothing sent left");
        assert!(!rig.slot.settled());
    }

    /// An image that recorded a sending and was lost wrote nothing: the ring full at the next one, the
    /// buffer is made blank, never copied as it is. Once an image that sent the picture left, a refusal
    /// writes nothing: the picture before stays.
    #[test]
    fn a_picture_lost_then_refused_is_copied_blank() {
        let mut rig = Rig::new();
        rig.put();
        assert!(shown(rig.play(false)), "sent, then lost");
        rig.fill_ring();
        assert!(shown(rig.play(true)));
        assert!(rig.slot.take_refused());
        let blank = rig.image.tape_words(SEND);
        rig.empty_ring();
        rig.play(true);
        rig.put();
        rig.fill_ring();
        assert_eq!(rig.play(true)[0], SENT);
        assert!(rig.slot.take_refused());
        let nothing = rig.image.tape_words(SEND);
        assert!(
            blank > nothing,
            "{blank} words to blank, {nothing} for nothing"
        );
    }

    /// The pass that sends switched off, nothing is copied from a buffer no image wrote; the picture
    /// an image sent before stays.
    #[test]
    fn a_sending_switched_off_never_shows_a_buffer_not_written() {
        const OFF: Option<PassDecision> = Some(PassDecision::Skip(SkipReason::Optional));
        let mut rig = Rig::new();
        rig.switch_send(true);
        rig.put();
        assert_eq!(rig.play(true), [OFF, NOT_DUE]);
        rig.switch_send(false);
        assert!(shown(rig.play(false)), "sent, then lost");
        rig.switch_send(true);
        assert_eq!(
            rig.play(true),
            [OFF, NOT_DUE],
            "the image lost wrote nothing"
        );
        rig.switch_send(false);
        assert!(shown(rig.play(true)));
        rig.switch_send(true);
        let [send, copy] = rig.play(true);
        assert_eq!(send, OFF);
        assert!(copied(copy), "the picture sent stays");
    }

    /// What the card served by hand gives.
    fn served<T>(result: Result<T, String>) -> T {
        result.unwrap_or_else(|error| panic!("the card served by hand: {error}"))
    }

    /// Two images that left between two looks: the one that sent the picture is known to have left,
    /// though the last one sent nothing. Fault seen failing: the last image that left known alone.
    #[test]
    fn a_sending_that_left_before_an_image_without_one_is_known() {
        let mut rig = Rig::new();
        rig.put();
        assert!(shown(rig.play(false)), "sent, still out");
        rig.switch_send(true);
        assert_eq!(rig.play(false)[1], NOT_DUE, "sent nothing, still out");
        for image in 1..=rig.played.get() {
            rig.leave(image);
        }
        assert!(copied(rig.play(true)[1]), "the picture sent stays");
    }

    /// A refusal writes zeros over all the buffer held, run on the device of the reference.
    #[test]
    fn a_refused_picture_writes_zeros() {
        const BYTES: u64 = 4_096;
        const CHUNK: u32 = 4_096;
        let device = open_reference().unwrap_or_else(|error| panic!("a device: {error}"));
        let card = served(ServedCard::of(
            device,
            "debug_panel.tests",
            CHUNK,
            TEST_DEVICE_WAIT_LIMIT,
        ));
        let (buffer, _) = served(card.buffer(BYTES));
        let texels = vec![u8::MAX; usize::try_from(BYTES).unwrap_or(0)];
        served(card.write(buffer, &texels));
        assert_eq!(served(card.read(buffer, BYTES)), texels);
        let slot = Slot::new();
        let shared = OutputShared::new(WindowId::from_raw(handle_at(0)));
        Replaced::default().put(&slot, &shared, texels);
        let whole = BufferRange {
            buffer: BufferRef::Buffer(buffer),
            offset: 0,
            bytes: BYTES,
        };
        let most = card.device().upload_ring().region_bytes();
        served(card.compute(&mut |pass| {
            take_all(most, &mut |bytes| {
                usize::try_from(bytes).is_ok_and(|bytes| pass.upload(bytes, &mut |_| ()).is_ok())
            });
            send(pass, &slot, (buffer, whole), 0)
        }));
        assert!(slot.take_refused());
        let held = served(card.read(buffer, BYTES));
        assert!(held.iter().all(|byte| *byte == 0));
    }

    /// The images whose picture the ring refuses allocate nothing.
    #[test]
    fn a_refusal_allocates_nothing() {
        const WARM: usize = 4;
        const IMAGES: usize = 16;
        let mut rig = Rig::new();
        rig.put();
        // Each image gives its region back: the ring is filled again before the next.
        for _ in 0..WARM {
            rig.fill_ring();
            rig.play(true);
        }
        let mut total = 0;
        for _ in 0..IMAGES {
            rig.fill_ring();
            total += allocations_of!(|| {
                assert!(shown(rig.play(true)));
            });
            assert!(rig.slot.take_refused());
        }
        assert_eq!(total, 0);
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

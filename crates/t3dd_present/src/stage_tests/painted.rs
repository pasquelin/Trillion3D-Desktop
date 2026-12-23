//! The tests of a window painted by the processor, a view of the graph under it
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/359-editeur-affichage/001-editeur-affichage.md`),
//! on the reference device: what the output holds, byte for byte.

use t3dd_gpu::TextureId;

use super::*;
use crate::{Area, ChangedAreas, Handed, ImageEvent, PaintedLayer, ViewPlace, declare_painted};

/// Fixed (format): the bytes of a texel of the outputs of the tests.
const TEXEL_BYTES: usize = 4;
/// Fixed (test): the texture of the view.
const VIEW: &str = "test_view";
/// Fixed (test): the byte of every channel of the texture of the view.
const VIEW_BYTE: u8 = 200;
/// Fixed (test): the smallest region `gpu.upload.bytes_per_image` takes.
const SMALL_REGION: u64 = 1 << 20;
/// Fixed (test): a window whose image passes that region: 1.2 MiB.
const LARGE: [u32; crate::PAIR] = [640, 480];

/// The image a painter keeps, packed.
struct Canvas {
    size: [u32; crate::PAIR],
    texels: Vec<u8>,
}

impl Canvas {
    /// An image of `size`, every byte `byte`.
    fn filled(size: [u32; crate::PAIR], byte: u8) -> Self {
        Self {
            size,
            texels: vec![byte; at(size[0]) * at(size[1]) * TEXEL_BYTES],
        }
    }

    /// The bytes of the row `y` of `area`.
    fn row(&self, area: Area, y: u32) -> core::ops::Range<usize> {
        let first = (at(area.y + y) * at(self.size[0]) + at(area.x)) * TEXEL_BYTES;
        first..first + at(area.w) * TEXEL_BYTES
    }

    /// Writes `byte` in every byte of `area`.
    fn fill(&mut self, area: Area, byte: u8) {
        for y in 0..area.h {
            let row = self.row(area, y);
            self.texels[row].fill(byte);
        }
    }

    /// Hands it to `layer`, `changed` since the last time, over `view`: what became of it, and the
    /// pixels painted.
    fn hand(
        &self,
        layer: &mut PaintedLayer,
        changed: &ChangedAreas,
        view: Option<&ViewPlace>,
    ) -> (Handed, u32) {
        let mut pixels = 0;
        let handed = layer.hand(self.size, changed, view, &mut |area, row_bytes, rows| {
            pixels += area.w * area.h;
            for y in 0..area.h {
                let texels = &self.texels[self.row(area, y)];
                let start = at(y) * row_bytes;
                rows[start..start + texels.len()].copy_from_slice(texels);
            }
        });
        (handed, pixels)
    }
}

/// A count of pixels as a place.
fn at(count: u32) -> usize {
    usize::try_from(count).unwrap_or(usize::MAX)
}

/// The changes of `areas`.
fn changes(areas: &[Area]) -> ChangedAreas {
    let mut changed = ChangedAreas::none();
    for area in areas {
        changed.add(*area);
    }
    changed
}

impl Bench {
    /// Deposits the passes of a painted window on the output of `window`, `view` under them when
    /// given: a texture its owner keeps.
    fn deposit_painted(&mut self, window: WindowId, view: Option<&TextureCell>) {
        let shared = self.shared_of(window);
        let mut set = PassSetBuilder::new(OTHER_CONTRIBUTION, 1);
        let view = view.map(|cell| {
            set.import_texture(
                name_key(VIEW),
                ImportedTexture::Current(cell.clone()),
                Use::CopySource,
                Use::CopySource,
            )
        });
        declare_painted(&mut set, &shared, view);
        let set = set
            .finish()
            .unwrap_or_else(|error| panic!("the contribution: {error}"));
        let id = self
            .graph_of(window)
            .unwrap_or_else(|| panic!("an output of the graph"));
        let taken = self.with_graphs(|graphs| graphs.sink().deposit(id, set).is_ok());
        assert!(taken, "the contribution deposited");
    }

    /// A window of `size` painted, its output shared, its painter.
    fn painted_window(
        &mut self,
        size: [u32; crate::PAIR],
        view: Option<&TextureCell>,
    ) -> (WindowId, Arc<OutputShared>, PaintedLayer) {
        let window = self.window();
        assert!(self.presented(window, 1), "an image presented");
        let shared = self.shared_of(window);
        if size != SIZE {
            self.resize(window, size);
            assert!(self.until(|_| shared.output().is_some_and(|(_, made)| made == size)));
        }
        let layer = PaintedLayer::open(&shared, Box::new(|| {}))
            .unwrap_or_else(|| panic!("the painter of the output"));
        self.deposit_painted(window, view);
        (window, shared, layer)
    }

    /// Waits until the output of `shared` holds what its painter handed last.
    #[track_caller]
    fn settles(&mut self, shared: &OutputShared) {
        assert!(
            self.until(|_| !shared.painted.awaits()),
            "the painted image in the output: {}",
            self.status()
        );
    }

    /// Fails unless the output of `shared` holds `texels`.
    #[track_caller]
    fn assert_painted(&self, shared: &OutputShared, texels: &[u8]) {
        let (output, _) = shared
            .output()
            .unwrap_or_else(|| panic!("the output of the window"));
        assert!(self.texels_of(output) == texels, "what the output holds");
    }

    /// A texture of the size of the windows of the tests, every byte `byte`, and the cell its owner
    /// keeps.
    fn view_texture(&mut self, byte: u8) -> (TextureId, TextureCell) {
        let format = crate::test_support::SDR_FORMAT;
        let texture = self
            .strong_device()
            .create_texture(&test_texture_desc_in(SIZE, format), None)
            .unwrap_or_else(|error| panic!("the view: {error}"));
        self.send_texels(texture, format, &Canvas::filled(SIZE, byte).texels);
        let cell = TextureCell::new(FirstEntry::AsDeclared);
        cell.publish(Some(CurrentTexture {
            texture,
            extent: SIZE,
            format,
        }));
        (texture, cell)
    }
}

/// `only_the_rectangles_changed_reach_the_output`: the first image fills the output; then the whole
/// canvas changes and one rectangle alone is said changed: the output takes that rectangle, and
/// keeps the rest from the image before. Faults: the whole image sent at each image; the output
/// cleared by its pass.
#[test]
fn only_the_rectangles_changed_reach_the_output() {
    let mut bench = Bench::new(true);
    let (window, shared, mut layer) = bench.painted_window(SIZE, None);
    let mut canvas = Canvas::filled(SIZE, 10);
    let whole = SIZE[0] * SIZE[1];
    assert_eq!(
        canvas.hand(&mut layer, &ChangedAreas::none(), None),
        (Handed::Taken, whole)
    );
    bench.settles(&shared);
    bench.assert_painted(&shared, &canvas.texels);
    bench.holds(window, "drawn");

    let area = Area::new(7, 5, 20, 9);
    let mut expected = Canvas::filled(SIZE, 10);
    expected.fill(area, 90);
    canvas.fill(Area::of(SIZE), 90);
    let sent = OutputCounters::read(&shared.counters.painted_bytes);
    assert_eq!(
        canvas.hand(&mut layer, &changes(&[area]), None),
        (Handed::Taken, area.w * area.h)
    );
    bench.settles(&shared);
    bench.assert_painted(&shared, &expected.texels);
    let sent = OutputCounters::read(&shared.counters.painted_bytes) - sent;
    assert!(sent < u64::from(whole), "{sent} bytes sent");
    bench.assert_presents_without_loss(window, &shared);
}

/// `the_view_shows_under_the_interface`: the texture of the view fills its place but its cover; the
/// interface, all of it said changed, writes no pixel of the view. A new content of the view shows
/// without anything handed, and without a byte sent. Faults: the two passes in the other order over
/// the same pixels; the pass of the view not run again for a new content.
#[test]
fn the_view_shows_under_the_interface() {
    let mut bench = Bench::new(true);
    // The device first: a window presents.
    let first = bench.window();
    assert!(bench.presented(first, 1), "an image presented");
    let (texture, cell) = bench.view_texture(VIEW_BYTE);
    let (window, shared, mut layer) = bench.painted_window(SIZE, Some(&cell));
    let place = Area::new(8, 8, 32, 24);
    let cover = Area::new(12, 10, 6, 5);
    let mut view = ViewPlace::new(place);
    assert!(view.cover(cover));
    let canvas = Canvas::filled(SIZE, 10);
    let (handed, _) = canvas.hand(&mut layer, &ChangedAreas::whole(), Some(&view));
    assert_eq!(handed, Handed::Taken);
    bench.settles(&shared);
    let expected = |byte| {
        let mut expected = Canvas::filled(SIZE, 10);
        expected.fill(place, byte);
        expected.fill(cover, 10);
        expected.texels
    };
    bench.assert_painted(&shared, &expected(VIEW_BYTE));
    assert_eq!(shared.view_area(), Some(place), "said to who draws it");

    let sent = OutputCounters::read(&shared.counters.painted_bytes);
    let format = crate::test_support::SDR_FORMAT;
    bench.send_texels(texture, format, &Canvas::filled(SIZE, VIEW_BYTE + 1).texels);
    cell.publish(Some(CurrentTexture {
        texture,
        extent: SIZE,
        format,
    }));
    bench.assert_presents_without_loss(window, &shared);
    let (output, _) = shared.output().unwrap_or_else(|| panic!("an output"));
    let shown = expected(VIEW_BYTE + 1);
    assert!(
        bench.until(|bench| bench.texels_of(output) == shown),
        "the new content of the view"
    );
    assert_eq!(
        OutputCounters::read(&shared.counters.painted_bytes),
        sent,
        "no byte of the interface sent for it"
    );
}

/// `a_resized_window_is_painted_whole`: the painter learns the new size, an image of the old one is
/// refused, the next one is sent whole and shown. Fault: an image painted for the output before
/// copied into the new one.
#[test]
fn a_resized_window_is_painted_whole() {
    let mut bench = Bench::new(true);
    let (window, shared, mut layer) = bench.painted_window(SIZE, None);
    let nothing = ChangedAreas::none();
    let canvas = Canvas::filled(SIZE, 10);
    assert_eq!(canvas.hand(&mut layer, &nothing, None).0, Handed::Taken);
    bench.settles(&shared);
    bench.resize(window, RESIZED);
    assert!(bench.until(|_| {
        layer
            .target()
            .is_some_and(|target| target.extent == RESIZED)
    }));
    assert!(layer.target().is_some_and(|target| target.fresh));
    assert_eq!(
        canvas.hand(&mut layer, &nothing, None).0,
        Handed::OtherSize(RESIZED)
    );
    let canvas = Canvas::filled(RESIZED, 60);
    assert_eq!(
        canvas.hand(&mut layer, &nothing, None),
        (Handed::Taken, RESIZED[0] * RESIZED[1])
    );
    bench.settles(&shared);
    bench.assert_painted(&shared, &canvas.texels);
    assert!(
        bench.until(|_| layer.shown()),
        "on the screen, said to the painter"
    );
}

/// `a_ring_too_small_shows_the_image_once_grown`: a painted image larger than the region of the
/// upload ring is refused, no image lost and its form kept, until the ring grew: then it shows.
/// Faults: the refusal a fault of the pass, whose form is given up; the image not asked again.
#[test]
fn a_ring_too_small_shows_the_image_once_grown() {
    let mut bench = Bench::of(&Setup {
        upload_bytes: Some(SMALL_REGION),
        ..Setup::new(true)
    });
    let (window, shared, mut layer) = bench.painted_window(LARGE, None);
    let mut canvas = Canvas::filled(LARGE, 10);
    canvas.fill(Area::new(100, 100, 50, 50), 77);
    let (handed, _) = canvas.hand(&mut layer, &ChangedAreas::none(), None);
    assert_eq!(handed, Handed::Taken);
    bench.settles(&shared);
    assert!(OutputCounters::read(&shared.counters.painted_refused) > 0);
    bench.assert_painted(&shared, &canvas.texels);
    assert_eq!(shared.counters.lost(LostReason::ImageAborted), 0);
    assert_eq!(bench.graph_facts(window).forms_rejected, 0);
}

/// `a_painted_window_at_rest_asks_no_image`: its image in the output, nothing is asked by the
/// painter, by the stage nor by the passes; the next image painted ends the rest and fills the notes of the
/// images. Fault: an image asked while the packet stays the one of the image.
#[test]
fn a_painted_window_at_rest_asks_no_image() {
    let mut bench = Bench::new(true);
    bench.producing = false;
    let window = bench.window();
    assert!(bench.until(|bench| bench.has_stage(window)));
    let shared = bench.shared_of(window);
    let mut layer = PaintedLayer::open(&shared, Box::new(|| {}))
        .unwrap_or_else(|| panic!("the painter of the output"));
    bench.deposit_painted(window, None);
    assert!(bench.until(|_| layer.target().is_some()));
    let canvas = Canvas::filled(SIZE, 10);
    let nothing = ChangedAreas::none();
    assert_eq!(canvas.hand(&mut layer, &nothing, None).0, Handed::Taken);
    bench.settles(&shared);
    bench.holds(window, "drawn");
    // The second image, asked once per output to know the first on the screen, is behind.
    assert!(bench.until(|_| layer.shown()), "{}", bench.status());
    // The images the bench asked end; from here, nobody asks one but the output itself.
    for _ in 0..STILL_CYCLES {
        bench.serve();
        bench.cycle();
        thread::sleep(HELD_STEP_GAP);
    }
    let rendered = OutputCounters::read(&shared.counters.rendered);
    assert_eq!(canvas.hand(&mut layer, &nothing, None).0, Handed::Nothing);
    for _ in 0..HELD_CYCLES {
        bench.serve();
        bench.cycle();
        thread::sleep(HELD_STEP_GAP);
    }
    assert_eq!(OutputCounters::read(&shared.counters.rendered), rendered);
    // An image painted then ends the rest, and says so to who measures.
    shared.events.follow();
    let area = Area::new(0, 0, 1, 1);
    assert_eq!(
        canvas.hand(&mut layer, &changes(&[area]), None).0,
        Handed::Taken
    );
    let (mut rested, mut presented) = (None, None);
    let told = bench.until(|_| {
        while let Some(event) = shared.events.next() {
            match event {
                ImageEvent::AfterRest { image } => rested = rested.or(Some(image)),
                ImageEvent::Presented { image, .. } => presented = presented.or(Some(image)),
                ImageEvent::Shown { .. } | ImageEvent::Worked { .. } => {}
            }
        }
        presented.is_some()
    });
    assert!(told, "{}", bench.status());
    assert_eq!(rested, presented, "the painted image ends the rest");
}

/// An image painted for a window out of sight waits for its return: nothing is drawn meanwhile, the
/// painter is told not to paint another, and its window in sight shows it. Fault to see failing: the
/// image painted asked whatever the window (an interface nobody sees draws at each change).
#[test]
fn an_image_painted_out_of_sight_waits_for_the_return() {
    let mut bench = Bench::new(true);
    let (window, shared, mut layer) = bench.painted_window(SIZE, None);
    let canvas = Canvas::filled(SIZE, 10);
    let nothing = ChangedAreas::none();
    assert_eq!(canvas.hand(&mut layer, &nothing, None).0, Handed::Taken);
    bench.settles(&shared);
    bench.holds(window, "drawn");
    let entry = bench.entry_of(window);
    entry.hide_for_tests(true);
    // The image under way as the window was hidden ends.
    for _ in 0..HELD_CYCLES {
        bench.cycle();
        thread::sleep(HELD_STEP_GAP);
    }
    let rendered = OutputCounters::read(&shared.counters.rendered);
    let mut changed = Canvas::filled(SIZE, 10);
    let area = Area::new(2, 3, 4, 5);
    changed.fill(area, 90);
    let handed = changed.hand(&mut layer, &changes(&[area]), None).0;
    assert_eq!(handed, Handed::Taken);
    for _ in 0..HELD_CYCLES {
        bench.serve();
        bench.cycle();
        thread::sleep(HELD_STEP_GAP);
    }
    assert_eq!(OutputCounters::read(&shared.counters.rendered), rendered);
    assert!(!layer.ready(), "another would be painted for nothing");
    entry.hide_for_tests(false);
    bench.settles(&shared);
    bench.assert_painted(&shared, &changed.texels);
}

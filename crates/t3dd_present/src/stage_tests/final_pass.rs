//! The tests of a window whose output a pass of another module draws
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md`
//! PF.6): one writer per image, said by the form itself.

use t3dd_gpu::{
    AccessMask, DeviceObject, Layout, LoadAction, OutputLastWrite, StageMask, StoreAction,
};
use t3dd_render_graph::{DeclaredTextureDesc, Extent, PassDecision, ReadStage, SkipReason};

use super::*;
use crate::DRAWN_OUTPUT;
use crate::graph::COPY_PASS;

/// Fixed (test): the stamp of the pass, which draws one colour for good.
const DRAWER_STAMP: Stamp = Stamp(1);

/// A pass that fills the output by its clear, as a final pass fills it by its triangle.
struct Fills(Stamp);

impl PassRecord for Fills {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        self.0
    }

    fn record(
        &self,
        _ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        Ok(())
    }
}

/// What the drawer of a window reads.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reads {
    Nothing,
    /// A texture of the graph another pass of it fills, which its pass reads last.
    Transient,
    /// The same, exported: kept from one image to the next, as the view of a scene is.
    Exported,
}

/// The contribution of a module that draws the output `shared` of a window from what it `reads`.
fn drawer(shared: &OutputShared, reads: Reads) -> PassSet {
    let mut set = PassSetBuilder::new(OTHER_CONTRIBUTION, 1);
    let source = (reads != Reads::Nothing).then(|| {
        let source = set.texture(
            name_key("test_source"),
            &DeclaredTextureDesc {
                extent: Extent::Explicit(SIZE),
                format: crate::test_support::SDR_FORMAT,
                mips: 1,
                layers: 1,
                samples: 1,
            },
        );
        let mut fill = set.pass(name_key("test_fill"));
        fill.color(source, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        fill.record(Box::new(Fills(DRAWER_STAMP)));
        if reads == Reads::Exported {
            set.export_texture(source, Use::Sampled(ReadStage::Fragment))
                .unwrap_or_else(|error| panic!("the export: {error}"));
        }
        source
    });
    let output = set.import_texture(
        DRAWN_OUTPUT,
        ImportedTexture::Current(shared.output_cell().clone()),
        Use::CopySource,
        Use::CopySource,
    );
    let mut pass = set.pass(name_key(OTHER_PASS));
    if let Some(source) = source {
        pass.sample(source, ReadStage::Fragment, None);
    }
    pass.color(output, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.optional().keeps_output();
    // Run at each image for a texture kept: skipped, it would leave that texture where its writer
    // put it, not in the layout of its use outside (issue 153).
    pass.record(Box::new(Fills(if reads == Reads::Exported {
        Stamp::ALWAYS
    } else {
        DRAWER_STAMP
    })));
    set.finish()
        .unwrap_or_else(|error| panic!("the contribution: {error}"))
}

impl Bench {
    /// Deposits a drawer on the output of `window`, open.
    fn deposit_drawer(&mut self, window: WindowId, reads: Reads) {
        let set = drawer(&self.shared_of(window), reads);
        let id = self
            .graph_of(window)
            .unwrap_or_else(|| panic!("an output of the graph"));
        let taken = self.with_graphs(|graphs| graphs.sink().deposit(id, set).is_ok());
        assert!(taken, "the contribution deposited");
    }

    /// What the last image of the form of `window` decided for the copy of the image shown.
    fn copy_decided(&mut self, window: WindowId) -> Option<PassDecision> {
        let image = self.form_of(window);
        let position = image
            .form()
            .pass_names()
            .position(|name| name == COPY_PASS)?;
        image.decision(position)
    }

    /// Waits until `present.output.list` says `content` of `window`.
    #[track_caller]
    pub(super) fn holds(&mut self, window: WindowId, content: &str) {
        assert!(
            self.until(|bench| bench.listed(window).content == content),
            "{content}: {}",
            self.status()
        );
    }
}

/// `a_present_starts_from_what_the_graph_leaves` (P1.23): on the reference of an API that keeps
/// layouts of images, the copy of each presentation takes the output from the layout the lists of
/// the image left it in, and gives it back there: a window that copies the image shown, then one
/// another module draws. The pass of that module records no command and is the last to read a
/// texture of the graph: no fault of the strict verifier is said. Faults: the presentation that
/// supposes its output left as the destination of a copy; the stages of the pass that wrote the
/// output left out of what the copy waits for (nothing orders them on Metal 4); the exit of a pass
/// without a command taken for its entry (`gpu.read_before_written`).
#[test]
fn a_present_starts_from_what_the_graph_leaves() {
    let mut bench = Bench::of(&Setup {
        gpu: &PRESENT_GPU_WITH_LAYOUTS,
        ..Setup::new(true)
    });
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    for drawn in [false, true] {
        if drawn {
            bench.deposit_drawer(window, Reads::Transient);
        }
        bench.holds(window, if drawn { "drawn" } else { "copied" });
        for _ in 0..IMAGES {
            bench.assert_presents_without_loss(window, &shared);
        }
        let device = bench.strong_device();
        let (output, _) = shared.output().unwrap_or_else(|| panic!("an output"));
        let left = device.layout_left_for_tests(output);
        assert_eq!(left, Some(Layout::CopySource), "as its contribution says");
        // The copy waits for the pass that wrote the output, not for its exit alone.
        let writes = if drawn {
            OutputLastWrite::COLOR_WRITE
        } else {
            OutputLastWrite::COPY_WRITE
        };
        let (taken, given_back) = Bench::reference(&device)
            .last_present_state()
            .unwrap_or_else(|| panic!("a present"));
        assert_eq!(
            (Some(taken.layout), Some(given_back)),
            (left, left),
            "drawn by another module: {drawn}"
        );
        assert_eq!(
            (taken.stages, taken.accesses),
            (
                StageMask::COPY.with(writes.stages),
                AccessMask::COPY_READ.with(writes.accesses)
            ),
            "drawn by another module: {drawn}"
        );
        // The image shown of the bench is made without content, and its copy says so rightly.
        let empty = |resource| {
            let shown = |(_, texture): &(_, _)| resource == Some(DeviceObject::Texture(*texture));
            bench.shown.iter().any(shown)
        };
        let mut faults = device.verify_faults_for_tests();
        faults.retain(|(_, resource)| !empty(*resource));
        assert_eq!(faults, Vec::new(), "drawn by another module: {drawn}");
    }
}

/// `a_texture_exported_is_laid_out_by_the_first_image` (R1.55): on the reference of an API that keeps
/// layouts of images, a window drawn from a texture the graph keeps, its modules served on a thread of
/// the image as the engine serves them: the form is taken, its images leave without a loss, and no
/// fault of the strict verifier is said of that texture. Fault seen failing: the texture laid out at
/// the point of service, by a submission outside the images: the form refused by
/// `gpu.background_in_frame`, the window left on its former image.
#[test]
fn a_texture_exported_is_laid_out_by_the_first_image() {
    let mut bench = Bench::of(&Setup {
        gpu: &PRESENT_GPU_WITH_LAYOUTS,
        ..Setup::new(true)
    });
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    bench.deposit_drawer(window, Reads::Exported);
    let id = bench
        .graph_of(window)
        .unwrap_or_else(|| panic!("an output of the graph"));
    let drawn = bench.until(|bench| bench.listed(window).content == "drawn");
    let failure = bench.with_graphs(|graphs| graphs.failure(id));
    assert!(drawn, "{failure:?}: {}", bench.status());
    for _ in 0..IMAGES {
        bench.assert_presents_without_loss(window, &shared);
    }
    let shown: Vec<_> = bench.shown.iter().map(|(_, texture)| *texture).collect();
    let mut faults = bench.strong_device().verify_faults_for_tests();
    // The image shown of the bench is made without content, and its copy says so rightly.
    faults.retain(|(_, resource)| {
        !matches!(resource, Some(DeviceObject::Texture(texture)) if shown.contains(texture))
    });
    assert_eq!(faults, Vec::new());
}

/// `a_drawn_window_copies_nothing` (PF.6): the form of the window carries a pass that draws its output:
/// the image given to `show` at every turn is not copied, the window says `drawn`, and it presents on
/// without an image lost. Fault to be seen: the word the head writes not read by the copy, which
/// overwrites the output at each image.
#[test]
fn a_drawn_window_copies_nothing() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    bench.holds(window, "copied");
    let shared = bench.shared_of(window);
    bench.deposit_drawer(window, Reads::Nothing);
    bench.holds(window, "drawn");
    for _ in 0..IMAGES {
        bench.assert_presents_without_loss(window, &shared);
        assert_eq!(
            bench.copy_decided(window),
            Some(PassDecision::Skip(SkipReason::NotDue)),
            "one writer per image"
        );
    }
    let listed = bench.listed(window);
    assert_eq!(listed.profile.as_deref(), Some("sdr"));
    assert_eq!(listed.tone_curve.as_deref(), Some("neutral"));
}

/// `the_copy_comes_back_when_the_drawer_leaves` (PF.6): the contribution withdrawn, the image given to
/// `show` is copied again, with nothing asked of `present`. Fault to be seen: the word kept from one
/// form to the next, the window left on its last drawn image.
#[test]
fn the_copy_comes_back_when_the_drawer_leaves() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    bench.deposit_drawer(window, Reads::Nothing);
    bench.holds(window, "drawn");
    let id = bench
        .graph_of(window)
        .unwrap_or_else(|| panic!("an output of the graph"));
    let withdrawn = bench.with_graphs(|graphs| graphs.sink().withdraw(id, OTHER_CONTRIBUTION));
    assert_eq!(withdrawn, Ok(()));
    bench.holds(window, "copied");
    assert!(
        bench.until(|bench| bench.copy_decided(window) == Some(PassDecision::Record)),
        "the image shown is copied: {}",
        bench.status()
    );
    bench.assert_presents_without_loss(window, &shared);
    let listed = bench.listed(window);
    assert_eq!((listed.profile, listed.tone_curve), (None, None));
}

/// A window hidden, its output drawn by a pass: no image of it is made, whatever its producer draws;
/// shown again, it is drawn on, without an image lost. Fault to be seen: an image asked for a hidden
/// window.
#[test]
fn a_hidden_drawn_window_makes_no_image() {
    let mut bench = Bench::new(true);
    let window = bench.window();
    assert!(bench.presented(window, 1), "an image presented");
    let shared = bench.shared_of(window);
    bench.deposit_drawer(window, Reads::Nothing);
    bench.holds(window, "drawn");
    let entry = bench
        .present_shared()
        .outputs()
        .iter()
        .find(|record| record.window == window)
        .map(|record| Arc::clone(&record.entry))
        .unwrap_or_else(|| panic!("the entry of the window"));
    entry.hide_for_tests(true);
    // The image under way as the window was hidden ends.
    bench.cycle();
    let rendered = OutputCounters::read(&shared.counters.rendered);
    for _ in 0..HELD_CYCLES {
        bench.serve();
        shared.ask_image();
        bench.ask_images();
        bench.cycle();
        // The turn an image needs to end, were one asked: cycles run at once would count none.
        thread::sleep(HELD_STEP_GAP);
    }
    assert_eq!(
        OutputCounters::read(&shared.counters.rendered),
        rendered,
        "no image while hidden"
    );
    entry.hide_for_tests(false);
    bench.assert_presents_without_loss(window, &shared);
    bench.holds(window, "drawn");
}

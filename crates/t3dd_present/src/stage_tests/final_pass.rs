//! The tests of a window whose output a pass of another module draws
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md`
//! PF.6): one writer per image, said by the form itself.

use t3dd_gpu::{LoadAction, StoreAction};
use t3dd_render_graph::{PassDecision, SkipReason};

use super::*;
use crate::DRAWN_OUTPUT;
use crate::graph::COPY_PASS;

/// Fixed (test): the stamp of the pass, which draws one colour for good.
const DRAWER_STAMP: Stamp = Stamp(1);

/// A pass that fills the output by its clear, as a final pass fills it by its triangle.
struct Fills;

impl PassRecord for Fills {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        DRAWER_STAMP
    }

    fn record(
        &self,
        _ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        Ok(())
    }
}

/// The contribution of a module that draws the output `shared` of a window.
fn drawer(shared: &OutputShared) -> PassSet {
    let mut set = PassSetBuilder::new(OTHER_CONTRIBUTION, 1);
    let output = set.import_texture(
        DRAWN_OUTPUT,
        ImportedTexture::Current(shared.output_cell().clone()),
        Use::CopySource,
        Use::CopySource,
    );
    let mut pass = set.pass(name_key(OTHER_PASS));
    pass.color(output, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.optional().keeps_output();
    pass.record(Box::new(Fills));
    set.finish()
        .unwrap_or_else(|error| panic!("the contribution: {error}"))
}

impl Bench {
    /// Deposits a drawer on the output of `window`, open.
    fn deposit_drawer(&mut self, window: WindowId) {
        let set = drawer(&self.shared_of(window));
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
    fn holds(&mut self, window: WindowId, content: &str) {
        assert!(
            self.until(|bench| bench.listed(window).content == content),
            "{content}: {}",
            self.status()
        );
    }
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
    bench.deposit_drawer(window);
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
    bench.deposit_drawer(window);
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
    bench.deposit_drawer(window);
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

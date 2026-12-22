//! The tests of the part of the module in the window of loading (render graph R2; spec 334), on
//! the reference backend, the window and the depot played by the test.
//!
//! - render graph R2: `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/011-retenue-de-chargement-et-depot-des-formes.md`
//! - spec 334: `docs/specs/P3-rendu-3d-editeur-et-personnages/334-modules-porte-de-chargement/001-modules-porte-de-chargement.md`

use core::any::Any;
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{handle_at, name_key};
use t3dd_gpu::{
    DeviceId, LoadAction, OwnerHead, OwnerKey, PipelineId, ShapePipelines, ShapeReleased,
    StoreAction, TextureFormat,
};
use t3dd_module::{DepotFull, LoadingPhase};

use super::{GraphLoading, LoadingSide};
use crate::compile_work::CompileEnd;
use crate::compile_work::fake::{FakePoster, serve_through};
use crate::declare::{PassSet, ReadStage};
use crate::graphs::RenderOutputId;
use crate::graphs_tests::{Opened, fixed_window, settings};
use crate::nodes_tests::target;
use crate::test_kit::{Nothing, declared, whole};
use crate::version::VersionCell;

/// Fixed (test): the places of the queue of the contributions of the tests.
const PLACES: usize = 4;
/// Fixed (test): no room counted: the depot takes everything.
const ROOMY: usize = usize::MAX;

/// The window and the depot as the test plays them: shared with the module's side.
struct Played {
    /// The window open (its number), or 0 for closed.
    open: AtomicU64,
    /// The life of the taker, 0 without one.
    taker: AtomicU64,
    /// The values the depot still takes before it is full.
    room: AtomicUsize,
    /// The values posted, in their order.
    posted: Mutex<Vec<Box<dyn Any + Send>>>,
    /// The last window said done, 0 for none, and how many times one was said.
    done: AtomicU64,
    dones: AtomicU32,
    /// The count last said pending.
    pending: AtomicU32,
    /// The device of the outputs of the test, which every shape names.
    device: DeviceId,
}

impl Played {
    fn new(taker: u64, device: DeviceId) -> Arc<Self> {
        Arc::new(Self {
            open: AtomicU64::new(0),
            taker: AtomicU64::new(taker),
            room: AtomicUsize::new(ROOMY),
            posted: Mutex::new(Vec::new()),
            done: AtomicU64::new(0),
            dones: AtomicU32::new(0),
            pending: AtomicU32::new(0),
            device,
        })
    }

    /// What was posted, taken: each a shape in place (its owner and pipelines) or a shape let go
    /// (its owner).
    fn take(&self) -> Vec<Seen> {
        self.posted
            .locked()
            .drain(..)
            .map(|value| match value.downcast::<ShapePipelines>() {
                Ok(placed) => {
                    assert_eq!(placed.device, self.device, "the device of the output");
                    Seen::Placed(placed.owner, placed.pipelines.to_vec())
                }
                Err(value) => match value.downcast::<ShapeReleased>() {
                    Ok(released) => {
                        assert_eq!(released.device, self.device, "the device of the output");
                        Seen::Released(released.owner)
                    }
                    Err(_) => panic!("only shapes are posted"),
                },
            })
            .collect()
    }
}

/// A value posted, as the test reads it.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Seen {
    Placed(OwnerKey, Vec<PipelineId>),
    Released(OwnerKey),
}

impl Seen {
    fn owner(&self) -> OwnerKey {
        match self {
            Self::Placed(owner, _) | Self::Released(owner) => *owner,
        }
    }
}

/// The module's side over what the test plays.
struct Side(Arc<Played>);

impl LoadingSide for Side {
    fn phase(&self) -> LoadingPhase {
        match self.0.open.load(Ordering::Acquire) {
            0 => LoadingPhase::Closed { epoch: 0 },
            epoch => LoadingPhase::Open { epoch },
        }
    }

    fn done(&self, epoch: u64) {
        self.0.done.store(epoch, Ordering::Release);
        self.0.dones.fetch_add(1, Ordering::AcqRel);
    }

    fn set_pending(&self, pending: u32) {
        self.0.pending.store(pending, Ordering::Release);
    }

    fn taker_life(&self) -> u64 {
        self.0.taker.load(Ordering::Acquire)
    }

    fn post(&self, value: Box<dyn Any + Send>) -> Result<(), DepotFull> {
        let taken = self
            .0
            .room
            .try_update(Ordering::AcqRel, Ordering::Acquire, |room| {
                room.checked_sub(1)
            })
            .is_ok();
        if !taken {
            return Err(DepotFull(value));
        }
        self.0.posted.locked().push(value);
        Ok(())
    }
}

/// An output of the reference and the part of the module in the window, over what the test plays.
struct Bench {
    opened: Opened,
    loading: GraphLoading,
    played: Arc<Played>,
}

impl Bench {
    /// The bench, the taker at the life `taker` (0: none).
    fn new(taker: u64) -> Self {
        let opened = Opened::new(PLACES);
        let played = Played::new(taker, opened.device.id());
        Self {
            opened,
            loading: GraphLoading::new(Box::new(Side(Arc::clone(&played)))),
            played,
        }
    }

    /// A point of service of the module, every work posted played to its end.
    fn serve(&mut self) {
        self.loading.before(&mut self.opened.graphs);
        let _ = serve_through(&mut self.opened.graphs, &self.opened.compiler, 0);
        self.loading.after(&mut self.opened.graphs);
    }

    /// A point of service of the module whose works stay posted to `poster`, unplayed.
    fn post(&mut self, poster: &mut FakePoster) {
        self.loading.before(&mut self.opened.graphs);
        let _ = self.opened.graphs.serve(&self.opened.compiler, 0, poster);
        self.loading.after(&mut self.opened.graphs);
    }

    /// The window `epoch` opened.
    fn open(&self, epoch: u64) {
        self.played.open.store(epoch, Ordering::Release);
    }

    /// A clear of a window of its own declaring `pipelines`, deposited on `id`.
    fn deposit(&self, id: RenderOutputId, pipelines: &[PipelineId]) {
        self.opened.deposit_set(id, self.clear(pipelines));
    }

    /// A clear of a window of its own, its pass declaring `pipelines`.
    fn clear(&self, pipelines: &[PipelineId]) -> PassSet {
        let (mut builder, out) = fixed_window(target(&self.opened.device).0, VersionCell::new());
        let mut pass = builder.pass(name_key("clear"));
        pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        for &pipeline in pipelines {
            pass.pipeline(pipeline);
        }
        pass.record(Box::new(Nothing));
        declared(builder)
    }

    /// A clear that samples a texture nothing writes: refused at its compilation.
    fn refused(&self) -> PassSet {
        let (mut builder, out) = fixed_window(target(&self.opened.device).0, VersionCell::new());
        let ghost = builder.texture(name_key("ghost"), &whole(TextureFormat::Rgba8Unorm));
        let mut pass = builder.pass(name_key("clear"));
        pass.sample(ghost, ReadStage::Fragment, None);
        pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        pass.record(Box::new(Nothing));
        declared(builder)
    }

    fn done(&self) -> u64 {
        self.played.done.load(Ordering::Acquire)
    }
}

/// The pipeline of the tests numbered `index`.
fn pipeline(index: u32) -> PipelineId {
    PipelineId::from_raw(handle_at(index))
}

/// `compiled_shape_is_posted_with_its_pipelines` (R2.3 (a)): a form that comes
/// into place is posted with the list of the pipelines its passes declare, on its device, under an
/// owner whose eight bits of head are the head of the module. Fault seen failing: nothing posted
/// at the end of the compilation.
#[test]
fn compiled_shape_is_posted_with_its_pipelines() {
    let mut bench = Bench::new(1);
    bench.deposit(bench.opened.id, &[pipeline(3), pipeline(5)]);
    bench.serve();
    let posted = bench.played.take();
    let [Seen::Placed(owner, pipelines)] = posted.as_slice() else {
        panic!("one shape posted: {posted:?}");
    };
    assert_eq!(pipelines, &[pipeline(3), pipeline(5)]);
    // The head written again over the number leaves the owner as it is: it was already there.
    assert_eq!(*owner, OwnerKey::new(OwnerHead::RenderGraph, owner.word()));
}

/// `dropped_variant_is_posted_released` (R2.3 (b); spec 334, point 5): a form replaced — no variant is
/// kept yet (`graphe-variantes`), so the form before is dropped — is posted let go after the new
/// one, under the owner it was posted with; an output closed, and the module stopped, post the
/// form they let go. Owners are never used again. Fault seen failing: the form replaced never let
/// go, its pipelines asked for ever.
#[test]
fn dropped_variant_is_posted_released() {
    let mut bench = Bench::new(1);
    let id = bench.opened.id;
    bench.deposit(id, &[pipeline(3)]);
    bench.serve();
    bench.deposit(id, &[pipeline(4)]);
    bench.serve();
    let posted = bench.played.take();
    let [
        first,
        Seen::Placed(second, listed),
        Seen::Released(released),
    ] = posted.as_slice()
    else {
        panic!("placed, placed again, then let go: {posted:?}");
    };
    assert_eq!(listed, &[pipeline(4)]);
    assert_eq!(*released, first.owner());
    assert_ne!(*second, first.owner(), "an owner is never used again");
    let other = bench.opened.open("other");
    bench.deposit(other, &[pipeline(6)]);
    bench.serve();
    let Ok(()) = bench.opened.graphs.close_output(other) else {
        panic!("closed");
    };
    bench.serve();
    let posted = bench.played.take();
    let [Seen::Placed(closed, _), Seen::Released(let_go)] = posted.as_slice() else {
        panic!("the closed output's shape let go: {posted:?}");
    };
    assert_eq!(closed, let_go);
    bench.loading.stop(&mut bench.opened.graphs.shapes);
    assert_eq!(bench.played.take(), vec![Seen::Released(*second)]);
}

/// `full_depot_reposts_in_order` (R2.3 (d)): a value the depot gives back, full,
/// is kept and posted first at the next point of service, the order kept; the window is not said
/// done while a value waits. Fault seen failing: the value given back lost.
#[test]
fn full_depot_reposts_in_order() {
    let mut bench = Bench::new(1);
    bench.open(1);
    let other = bench.opened.open("other");
    bench.played.room.store(1, Ordering::Release);
    bench.deposit(bench.opened.id, &[pipeline(1)]);
    bench.deposit(other, &[pipeline(2)]);
    bench.serve();
    let first = bench.played.take();
    assert_eq!(first.len(), 1, "the depot took one: {first:?}");
    assert_eq!(bench.done(), 0, "a value waits: the window is held");
    // The taker made room, and asked the service of the module.
    bench.played.room.store(ROOMY, Ordering::Release);
    bench.serve();
    let second = bench.played.take();
    let ([Seen::Placed(_, one)], [Seen::Placed(_, two)]) = (first.as_slice(), second.as_slice())
    else {
        panic!("both shapes, one at a time: {second:?}");
    };
    assert_eq!(
        (one.as_slice(), two.as_slice()),
        (&[pipeline(1)][..], &[pipeline(2)][..])
    );
    assert_eq!(bench.done(), 1);
}

/// `hold_done_once_every_output_has_its_shape` (R2.4; spec 334, point 3): during a window, the module
/// says how many outputs still compile, and says the window done once each has its form in place
/// and posted, once. Fault seen failing: the window said done with a compilation in flight.
#[test]
fn hold_done_once_every_output_has_its_shape() {
    let mut bench = Bench::new(1);
    bench.open(1);
    bench.deposit(bench.opened.id, &[pipeline(1)]);
    let mut poster = FakePoster::default();
    bench.post(&mut poster);
    assert_eq!(bench.done(), 0, "a compilation in flight holds the window");
    assert_eq!(bench.played.pending.load(Ordering::Acquire), 1);
    let Some((ticket, end)) = poster.play_first() else {
        panic!("a work posted");
    };
    let _ = bench
        .opened
        .graphs
        .compile_ended(ticket, end, &bench.opened.compiler, 0);
    bench.post(&mut poster);
    assert_eq!(bench.done(), 1);
    assert_eq!(bench.played.pending.load(Ordering::Acquire), 0);
    assert_eq!(bench.played.take().len(), 1, "its shape posted before");
    bench.serve();
    assert_eq!(bench.played.dones.load(Ordering::Acquire), 1, "said once");
}

/// `refused_compilation_does_not_hold_the_window` (R2.4): a compilation refused
/// counts as ended; the form before stays, the window is said done. Fault seen failing: a refused
/// output tried again for ever, the window held.
#[test]
fn refused_compilation_does_not_hold_the_window() {
    let mut bench = Bench::new(1);
    bench.open(1);
    bench.opened.deposit_set(bench.opened.id, bench.refused());
    bench.serve();
    assert!(bench.opened.graphs.failure(bench.opened.id).is_some());
    assert_eq!(bench.done(), 1);
    assert!(bench.played.take().is_empty(), "nothing in place");
}

/// `interrupted_compilation_is_restarted_during_a_window` (R2.4; spec 334, point 4): a compilation cut
/// during a window, no contribution more, is started again of itself, and the window said done
/// once its form is in place; cut a second time in the same window, it is not started again — a
/// compilation that panics never runs without end — and the window is said done. Fault seen
/// failing: the start again removed, the window said done without the form.
#[test]
fn interrupted_compilation_is_restarted_during_a_window() {
    let mut bench = Bench::new(1);
    bench.open(1);
    bench.deposit(bench.opened.id, &[pipeline(1)]);
    let mut poster = FakePoster::default();
    bench.post(&mut poster);
    let Some(cut) = poster.posted.pop() else {
        panic!("a work posted");
    };
    let _ = bench.opened.graphs.compile_ended(
        cut.ticket,
        CompileEnd::Interrupted,
        &bench.opened.compiler,
        0,
    );
    let failure = |bench: &Bench| bench.opened.graphs.failure(bench.opened.id);
    assert_eq!(failure(&bench), None, "it starts again: nothing to say");
    bench.post(&mut poster);
    assert_eq!(
        poster.posted.len(),
        1,
        "started again, without a contribution"
    );
    assert_eq!(bench.done(), 0);
    let Some((ticket, end)) = poster.play_first() else {
        panic!("the work started again");
    };
    let _ = bench
        .opened
        .graphs
        .compile_ended(ticket, end, &bench.opened.compiler, 0);
    bench.post(&mut poster);
    assert!(bench.opened.graphs.image(bench.opened.id).is_some());
    assert_eq!(bench.done(), 1);
    // A second window: a cut once more starts again once, then holds nothing.
    bench.open(2);
    bench.deposit(bench.opened.id, &[pipeline(2)]);
    for _ in 0..2 {
        bench.post(&mut poster);
        let Some(cut) = poster.posted.pop() else {
            panic!("a work posted");
        };
        let _ = bench.opened.graphs.compile_ended(
            cut.ticket,
            CompileEnd::Interrupted,
            &bench.opened.compiler,
            0,
        );
    }
    bench.post(&mut poster);
    assert!(poster.posted.is_empty(), "started again once per window");
    let interrupted = crate::RenderGraphError::Refused {
        code: crate::codes::COMPILE_INTERRUPTED,
    };
    assert_eq!(failure(&bench), Some(interrupted), "said: nothing more");
    assert_eq!(bench.done(), 2);
}

/// A compilation cut during a window, its start again refused for want of a place: the demand waits
/// for one, and nothing is said. Fault that turns it red: the demand let go at the next point of
/// service, the start again of its window spent (its output fails while a place was coming).
#[test]
fn a_start_again_without_a_place_waits_for_one() {
    let mut bench = Bench::new(1);
    bench.open(1);
    bench.deposit(bench.opened.id, &[pipeline(1)]);
    let mut poster = FakePoster::default();
    bench.post(&mut poster);
    let Some(cut) = poster.posted.pop() else {
        panic!("a work posted");
    };
    let end = CompileEnd::Interrupted;
    let _ = bench
        .opened
        .graphs
        .compile_ended(cut.ticket, end, &bench.opened.compiler, 0);
    poster.refuse = Some(t3dd_module::codes::BACKGROUND_BUSY);
    for _ in 0..2 {
        bench.post(&mut poster);
        assert!(poster.posted.is_empty(), "no place");
        assert!(bench.opened.graphs.compiles(bench.opened.id));
        assert_eq!(bench.opened.graphs.failure(bench.opened.id), None);
    }
}

/// A compilation cut during a window that ends before it starts again is said at the point of
/// service that sees the window ended. Fault that turns it red: nothing said (the output without a
/// form compiles for ever in the eyes of its owner, its window empty).
#[test]
fn a_compilation_cut_as_its_window_ends_is_said() {
    let mut bench = Bench::new(1);
    bench.open(1);
    bench.deposit(bench.opened.id, &[pipeline(1)]);
    let mut poster = FakePoster::default();
    bench.post(&mut poster);
    let Some(cut) = poster.posted.pop() else {
        panic!("a work posted");
    };
    let _ = bench.opened.graphs.compile_ended(
        cut.ticket,
        CompileEnd::Interrupted,
        &bench.opened.compiler,
        0,
    );
    assert_eq!(bench.opened.graphs.failure(bench.opened.id), None);
    // Another shape asked meanwhile finds no place, then goes back: the cut is not forgotten.
    let mut other = settings();
    other.limit_passes += 1;
    bench.opened.graphs.apply_settings(other);
    poster.refuse = Some(t3dd_module::codes::BACKGROUND_BUSY);
    bench.post(&mut poster);
    assert!(bench.opened.graphs.compiles(bench.opened.id));
    bench.opened.graphs.apply_settings(settings());
    poster.refuse = None;
    bench.open(0);
    bench.post(&mut poster);
    assert!(poster.posted.is_empty(), "not started again");
    let interrupted = crate::RenderGraphError::Refused {
        code: crate::codes::COMPILE_INTERRUPTED,
    };
    assert_eq!(
        bench.opened.graphs.failure(bench.opened.id),
        Some(interrupted)
    );
}

/// `late_taker_receives_every_live_shape` (R2.3 (e)): forms in place before any
/// taker are posted, all of them, in the order of their outputs, once a taker starts. Fault seen
/// failing: a taker that starts after the forms receives none.
#[test]
fn late_taker_receives_every_live_shape() {
    let mut bench = Bench::new(0);
    let other = bench.opened.open("other");
    bench.deposit(bench.opened.id, &[pipeline(1)]);
    bench.deposit(other, &[pipeline(2)]);
    bench.serve();
    assert!(bench.played.take().is_empty());
    bench.played.taker.store(1, Ordering::Release);
    bench.serve();
    let posted = bench.played.take();
    let [Seen::Placed(_, one), Seen::Placed(_, two)] = posted.as_slice() else {
        panic!("every form in place: {posted:?}");
    };
    assert_eq!(
        (one.as_slice(), two.as_slice()),
        (&[pipeline(1)][..], &[pipeline(2)][..])
    );
}

/// `restarted_taker_receives_them_again` (R2.3 (e)): a taker started again (its
/// life changed) receives every form in place again, under the same owners. Fault seen failing: a
/// taker started again holds none of the forms.
#[test]
fn restarted_taker_receives_them_again() {
    let mut bench = Bench::new(1);
    bench.deposit(bench.opened.id, &[pipeline(1)]);
    bench.serve();
    let first = bench.played.take();
    bench.played.taker.store(2, Ordering::Release);
    bench.serve();
    assert_eq!(bench.played.take(), first);
}

/// `no_taker_posts_nothing` (R2.2): without a taker, nothing is made nor posted,
/// whatever comes into place or is let go; the window is held as with one. Fault seen failing: the
/// values made and kept without a taker.
#[test]
fn no_taker_posts_nothing() {
    let mut bench = Bench::new(0);
    bench.open(1);
    bench.deposit(bench.opened.id, &[pipeline(1)]);
    bench.serve();
    bench.deposit(bench.opened.id, &[pipeline(2)]);
    bench.serve();
    assert!(bench.played.take().is_empty());
    assert!(bench.opened.graphs.shapes.owed.is_empty());
    assert_eq!(bench.done(), 1);
}

//! The tests of the gate of the image (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): the device of the
//! module never ends on a worker of the image, whatever its end; the four nodes of the card, in
//! their order, without allocation once warm; the case of the tapes of an output and its
//! recoveries after a fault of a node; what `gpu.status` says of the gate.
//!
//! The images run on a scheduler of their own (`Images`), apart from the scheduler of the host
//! of the module, as the conductor runs them apart from the service.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread::ThreadId;
use std::time::Instant;

use t3dd_base::ModuleName;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{Outcome, TEST_PAUSE, TEST_WAIT_LIMIT, allocations_of};
use t3dd_ecs::World;
use t3dd_module::{ChangeCause, ModuleHost, PresentModule, ServeReport, ServiceContext};
use t3dd_settings::SettingSetValue;
use t3dd_tasks::test_support::{exclusive_node, installed};
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, Choice, CoreOccupancy, ExclusiveOutcome, GraphSlot,
    GraphSpec, NativeThreads, NodeKind, NodeSpec, RunOutcome, RunTicket, RunWait, Scheduler,
    SchedulerConfig, TaskFault, VersionBase,
};
use t3dd_topology::test_support::one_level_machine;

use super::tests::{
    Start, commands, host_of, new_world, present, realization, scheduler, serve_point,
};
use super::*;
use crate::backend::GpuBackend;
use crate::commands::status::{GpuState, module_device};
use crate::encode::tests::{blocks_of, buffer, fill_word, kept_copy_word, words};
use crate::encode::{ImageTape, NativeEncodeTask};
use crate::image_gate::{
    CardStep, DeviceId, ImageAccess, ImageShortfall, ImageTapesOutcome, ImageTapesReport,
    ImageTapesSlot, LendTapesTask, TakeBackTapesTask,
};
use crate::queue::QueueRole;
use crate::retire::tests::{DEVICE_ENDED, EndLog, SYSTEM_ENDED, device, ends_noted_in};
use crate::settings::watch::IMAGE_EXIT_WARN_MS_HIGHEST;
use crate::submit::SubmitTask;
use crate::tape::kept::KeptTape;
use crate::{BufferId, DeviceObject, RegionOutcome, SkipReason};

/// Fixed (structure): the name of the module of the nodes of the images: the module `gpu`.
const MODULE: ModuleName = MODULE_NAME;

/// Waits until `done` holds, at most `TEST_WAIT_LIMIT`: whether it came.
fn until(mut done: impl FnMut() -> bool) -> bool {
    t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut done)
}

// ---------------------------------------------------------------------------------------------
// The graph of an image, on a scheduler of its own.

/// A node of the tests named `name`, its body `body`.
fn step(
    name: &'static str,
    body: impl Fn() -> Result<ExclusiveOutcome, TaskFault> + Send + Sync + 'static,
) -> NodeSpec {
    exclusive_node(name, MODULE, move |_, _| body())
}

/// A node of the tests that fails its run.
fn fault(name: &'static str) -> NodeSpec {
    step(name, || {
        Err(TaskFault {
            code: codes::USAGE_MISMATCH,
        })
    })
}

/// The node of the card that encodes the list lent to the device of `access`.
fn encode_node(access: &ImageAccess) -> NodeSpec {
    NodeSpec::new(
        "encode",
        MODULE,
        NodeKind::Parallel(Box::new(NativeEncodeTask::new(access))),
    )
}

/// The node of the card that submits what was encoded on the device of `access`.
fn submit_node(access: &ImageAccess) -> NodeSpec {
    NodeSpec::new(
        "submit",
        MODULE,
        NodeKind::Exclusive(Box::new(SubmitTask::new(access))),
    )
}

/// The four nodes of the card for the output of `slot`, in their order.
fn card_nodes(access: &ImageAccess, slot: &ImageTapesSlot) -> [NodeSpec; 4] {
    [
        NodeSpec::new(
            "lend",
            MODULE,
            NodeKind::Exclusive(Box::new(LendTapesTask::new(access, slot))),
        ),
        encode_node(access),
        submit_node(access),
        NodeSpec::new(
            "take_back",
            MODULE,
            NodeKind::Exclusive(Box::new(TakeBackTapesTask::new(access, slot))),
        ),
    ]
}

/// A whole image of the output of `slot`: `first`, the node that records, then the four nodes of
/// the card.
fn image_nodes(first: NodeSpec, access: &ImageAccess, slot: &ImageTapesSlot) -> Vec<NodeSpec> {
    let mut nodes = vec![first];
    nodes.extend(card_nodes(access, slot));
    nodes
}

/// A scheduler of `frame` workers of frame and one of service, which never helps the frame, the
/// thread of the test attached to it: it runs the graphs of the images of a test.
struct Images {
    me: AttachedThread,
    scheduler: Scheduler,
}

impl Images {
    /// The scheduler of the images of a test.
    fn new(frame: u32) -> Outcome<Self> {
        let config = SchedulerConfig {
            service_helps_frame: Choice::Off,
            ..SchedulerConfig::for_tests(frame, 1)
        };
        let scheduler = Scheduler::start_with(
            &config,
            &one_level_machine(t3dd_topology::test_support::TEST_CORES),
            Box::new(NativeThreads),
        )?;
        let me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        Ok(Self { me, scheduler })
    }

    /// The graph of `nodes`, in their order, installed: a slot refused comes back as `Err`, a
    /// graph refused makes the test fail (it panics).
    fn graph(&self, nodes: Vec<NodeSpec>) -> Outcome<GraphSlot> {
        let slot = self.scheduler.reserve_graph_slot()?;
        installed(&self.scheduler, slot, GraphSpec::new("image", nodes));
        Ok(slot)
    }

    /// Starts one image of `graph`.
    fn start(&mut self, graph: GraphSlot) -> Outcome<RunTicket> {
        Ok(self.me.run_graph(graph, Band::Frame, VersionBase(0))?)
    }

    /// Waits for the end of the image of `ticket`, the thread of the test running work of it.
    fn finish(&mut self, ticket: RunTicket) -> Outcome<RunOutcome> {
        match self.me.wait(ticket)? {
            RunWait::Finished(outcome) => Ok(outcome),
            RunWait::NotYet => Err("a participant is told its run is not done".into()),
        }
    }

    /// Runs one image of `graph` to its end.
    fn run(&mut self, graph: GraphSlot) -> Outcome<RunOutcome> {
        let ticket = self.start(graph)?;
        self.finish(ticket)
    }
}

/// A task of an image that holds the device in its gate on a worker of frame until the test lets
/// it go, and notes its thread.
#[derive(Default)]
struct Holder {
    inside: AtomicBool,
    release: AtomicBool,
    thread: Mutex<Option<ThreadId>>,
}

impl Holder {
    /// The node that holds, on the device of `access`.
    fn node(self: &Arc<Self>, access: &ImageAccess) -> NodeSpec {
        let (me, access) = (Arc::clone(self), access.clone());
        step("hold", move || {
            if let Some(device) = access.enter() {
                *me.thread.locked() = Some(std::thread::current().id());
                me.inside.store(true, Ordering::SeqCst);
                // Let go by the guard of the test (`Holder::releasing`), whatever way it ends;
                // at most the bound of a whole test, as a last resort.
                t3dd_base::test_support::held_until(&me.release);
                drop(device);
            }
            Ok(ExclusiveOutcome::Continue)
        })
    }

    /// Waits until the node is inside the gate.
    fn wait_inside(&self) -> bool {
        until(|| self.inside.load(Ordering::SeqCst))
    }

    /// The guard that lets the node go as it falls.
    fn releasing(&self) -> t3dd_base::test_support::Lift<'_> {
        t3dd_base::test_support::Lift::releasing(&self.release)
    }

    /// The thread the node held the device on.
    fn thread(&self) -> Option<ThreadId> {
        *self.thread.locked()
    }
}

/// A device of the reference of the default options, its watcher started on `images`.
fn watched_device(images: &Images) -> Outcome<(Arc<GpuDevice>, ImageAccess)> {
    let device = Arc::new(device(&DeviceOptions::default()));
    device.start_watch_on(&images.scheduler)?;
    let access = device.image_access()?;
    Ok((device, access))
}

/// The value submitted last on the main queue of `device`.
fn main_submitted(device: &GpuDevice) -> u64 {
    device.last_submitted(device.queues().native(QueueRole::Main))
}

/// The tape a test gives `first_recorder`: the word `value` filled in `x`.
fn given_fill(device: &GpuDevice, x: BufferId, value: u32) -> Arc<Mutex<Vec<ImageTape>>> {
    Arc::new(Mutex::new(vec![ImageTape::Recorded(fill_word(
        device, x, value,
    ))]))
}

/// A node that records first in the image: it takes the list for a new image, adds the tape the
/// test gave it (`given`), when one is given, and puts the list back.
fn first_recorder(slot: &ImageTapesSlot, given: &Arc<Mutex<Vec<ImageTape>>>) -> NodeSpec {
    let (slot, given) = (slot.clone(), Arc::clone(given));
    step("record", move || {
        let Some(mut tapes) = slot.take_for_new_image() else {
            return Ok(ExclusiveOutcome::Continue);
        };
        if let Some(tape) = given.locked().pop() {
            assert!(tapes.push(tape).is_ok(), "a place for the tape");
        }
        slot.put(tapes);
        Ok(ExclusiveOutcome::Continue)
    })
}

/// What a node that keeps its tape saw: the tape given once by the test, taken from its source
/// the first time, then from its rank at every image after.
struct KeptRecorder {
    slot: ImageTapesSlot,
    rank: u32,
    source: Mutex<Option<KeptTape>>,
    /// The images where its kept tape came from its source, not from its rank.
    from_source: AtomicU32,
    /// The images where it found no list, or no kept tape at all: lost.
    lost: AtomicU32,
}

impl KeptRecorder {
    /// The node of rank `rank` of the output of `slot`, its kept tape `kept`.
    fn new(slot: &ImageTapesSlot, rank: u32, kept: KeptTape) -> Arc<Self> {
        Arc::new(Self {
            slot: slot.clone(),
            rank,
            source: Mutex::new(Some(kept)),
            from_source: AtomicU32::new(0),
            lost: AtomicU32::new(0),
        })
    }

    /// The node, first of its image: the list taken for a new image, its kept tape added.
    fn node(self: &Arc<Self>) -> NodeSpec {
        let me = Arc::clone(self);
        step("record_kept", move || {
            let Some(mut tapes) = me.slot.take_for_new_image() else {
                me.lost.fetch_add(1, Ordering::SeqCst);
                return Ok(ExclusiveOutcome::Continue);
            };
            let kept = me.slot.take_kept(me.rank).or_else(|| {
                let source = me.source.locked().take();
                if source.is_some() {
                    me.from_source.fetch_add(1, Ordering::SeqCst);
                }
                source
            });
            match kept {
                Some(kept) => {
                    assert!(me.slot.push_kept(&mut tapes, me.rank, kept).is_ok());
                }
                None => {
                    me.lost.fetch_add(1, Ordering::SeqCst);
                }
            }
            me.slot.put(tapes);
            Ok(ExclusiveOutcome::Continue)
        })
    }

    /// Asserts that its kept tape came from its source once, and that it was never lost
    /// (`never_lost` says why).
    fn assert_kept_once(&self, never_lost: &str) {
        assert_eq!(self.from_source.load(Ordering::SeqCst), 1, "kept once");
        assert_eq!(self.lost.load(Ordering::SeqCst), 0, "{never_lost}");
    }
}

/// A device watched on `images`, its gate, an output of one rank, and the node that records at
/// rank 0 of that output a kept copy of the word of a buffer of the device into another.
fn kept_recorder_rig(
    images: &Images,
) -> Outcome<(
    Arc<GpuDevice>,
    ImageAccess,
    ImageTapesSlot,
    Arc<KeptRecorder>,
)> {
    let (device, access) = watched_device(images)?;
    let (from, to) = (buffer(&device, 1), buffer(&device, 1));
    let slot = ImageTapesSlot::new(&access, 1)?;
    let recorder = KeptRecorder::new(&slot, 0, kept_copy_word(&device, from, to));
    Ok((device, access, slot, recorder))
}

/// Runs an image of the output of `slot` whose node of the encoding is at fault after the lend,
/// `first` recording before it: the image fails, its list left lent.
fn fails_after_lend(
    images: &mut Images,
    first: NodeSpec,
    access: &ImageAccess,
    slot: &ImageTapesSlot,
) -> Outcome {
    let [lend, encode, submit, take_back] = card_nodes(access, slot);
    let failing = images.graph(vec![
        first,
        lend,
        fault("encode_at_fault"),
        encode,
        submit,
        take_back,
    ])?;
    let outcome = images.run(failing)?;
    assert!(matches!(outcome, RunOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(slot.last_outcome(), ImageTapesOutcome::Lent);
    Ok(())
}

/// Runs `image` twice after a fault left the list of the output of `slot` behind: each image goes
/// to its end and takes its list back, the list recovered once, by the first.
fn assert_recovered_once(
    images: &mut Images,
    image: GraphSlot,
    access: &ImageAccess,
    slot: &ImageTapesSlot,
) -> Outcome {
    for _ in 0..2 {
        assert_eq!(images.run(image)?, RunOutcome::Done);
        assert_eq!(slot.last_outcome(), ImageTapesOutcome::TakenBack);
    }
    assert_eq!(access.gate().reading().image_tapes_recovered, 1);
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// The module, hosted.

/// What the ends of the devices of `ends_noted` and of their systems say.
static ENDS: EndLog = EndLog::new();

/// A card whose device and system note their ends, and their threads, in `ENDS`.
fn ends_noted(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    Ok(Box::new(ends_noted_in(&ENDS)))
}

static ENDING: GpuModule = GpuModule::new(&[realization(ends_noted)], None);
static P_ENDING: PresentModule = present(&ENDING);

/// The module `gpu` of the card of `ENDS`, hosted, prepared and installed.
struct Hosted {
    host: ModuleHost,
    world: World,
    scheduler: Scheduler,
}

impl Hosted {
    /// The module hosted, with these settings, prepared on a scheduler of its own, installed
    /// by a first service point.
    fn start(settings: Vec<Box<dyn SettingSetValue>>) -> Outcome<Self> {
        let scheduler = scheduler()?;
        let host = host_of(&P_ENDING, &Start::on(settings), &scheduler, &commands()?)?;
        let world = new_world(&host)?;
        let mut hosted = Self {
            host,
            world,
            scheduler,
        };
        if hosted.serve().failed > 0 {
            return Err("the installation of the module failed".into());
        }
        Ok(hosted)
    }

    /// One service point.
    fn serve(&mut self) -> ServeReport {
        let mut ctx = ServiceContext::main(&mut self.world);
        serve_point(&mut self.host, &mut ctx)
    }

    /// The device of the module, weakly, as a tool reaches it.
    fn device(&self) -> Outcome<Weak<GpuDevice>> {
        Ok(module_device(&self.world).ok_or("the device of the module")?)
    }

    /// The gate of the image of the device of the module.
    fn access(&self) -> Outcome<ImageAccess> {
        let device = self.device()?.upgrade().ok_or("the device is open")?;
        Ok(device.image_access()?)
    }

    /// The stop of the module by the host.
    fn stop(&mut self) {
        let Self { host, world, .. } = self;
        let mut ctx = ServiceContext::main(world);
        host.stop_all(&mut ctx, ChangeCause::HostStop);
    }

    /// A panic at the next service point of the device, which the host tears the module down
    /// for.
    fn panic_at_service(&mut self) -> Outcome {
        ENDS.panic_at_next_service();
        self.world
            .resource::<GpuState>()?
            .asked
            .requester
            .clone()
            .ok_or("what asks the service")?
            .request();
        self.serve();
        Ok(())
    }
}

/// The three ends of the module: its stop, a panic at its service point, the host dropped
/// without a stop.
#[derive(Clone, Copy, Debug)]
enum End {
    Stop,
    Panic,
    HostDropped,
}

impl End {
    /// Ends the module of `hosted` so; what remains of the host after.
    fn apply(self, mut hosted: Hosted) -> Outcome<Option<Hosted>> {
        match self {
            Self::Stop => hosted.stop(),
            Self::Panic => hosted.panic_at_service()?,
            Self::HostDropped => {
                let Hosted {
                    host,
                    world,
                    scheduler,
                } = hosted;
                drop(host);
                drop(world);
                scheduler.stop();
                return Ok(None);
            }
        }
        Ok(Some(hosted))
    }
}

/// The ends `ENDS` notes, `count` of them, read until `TEST_WAIT_LIMIT`.
fn ends_noted_now(count: usize) -> Vec<(&'static str, ThreadId)> {
    let mut ends = Vec::new();
    until(|| {
        ends.extend(ENDS.taken_with_threads());
        ends.len() >= count
    });
    ends
}

/// The settings `gpu.device.*` of a test that holds a task in the gate: the wait of the closing
/// past the bound of the test, so that a loaded machine never makes the watcher abandon.
fn held_closing() -> GpuDeviceSettings {
    GpuDeviceSettings {
        close_wait_ms: t3dd_base::saturated_u32_of_u128(TEST_WAIT_LIMIT.as_millis()),
        ..GpuDeviceSettings::default()
    }
}

/// The tests that read `ENDS` run one at a time.
static ENDS_ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The turn of a test that reads `ENDS`, held until its end.
fn ends_alone() -> MutexGuard<'static, ()> {
    ENDS_ONE_AT_A_TIME.locked()
}

/// The device of the module, a task of an image holding it in its gate on a worker of frame,
/// ended by `end`: the watcher closes the gate and waits for the task; a gate taken during the end
/// lets no task in, and the nodes of the card do nothing through it; the task let go, the device
/// ends on the watcher's thread, its system after it, never on the worker.
fn ends_off_the_image_worker(end: End) -> Outcome {
    let hosted = Hosted::start(vec![Box::new(held_closing())])?;
    let mut images = Images::new(1)?;
    let access = hosted.access()?;
    let weak = hosted.device()?;
    let x = {
        let device = weak.upgrade().ok_or("the device is open")?;
        buffer(&device, 1)
    };
    let holder = Arc::new(Holder::default());
    let released = holder.releasing();
    let hold = images.graph(vec![holder.node(&access)])?;
    let held = images.start(hold)?;
    assert!(
        holder.wait_inside(),
        "the task is inside the gate ({end:?})"
    );
    let rest = end.apply(hosted)?;
    // The watcher closes the gate, then waits for the task inside.
    assert!(
        until(|| access.gate().reading().closed),
        "the gate closes ({end:?})"
    );
    // A gate taken during the end: given, as the watcher has not written its end, but closed;
    // the nodes of the card made through it do nothing, a list lent.
    let device = weak.upgrade().ok_or("the device waits for its task")?;
    let late = device.image_access()?;
    assert!(
        late.enter().is_none(),
        "a closed gate lets no task in ({end:?})"
    );
    assert!(
        ImageTapesSlot::new(&late, 0).is_err(),
        "no case on a closing device"
    );
    let before = main_submitted(&device);
    let mut tapes = device.new_image_tapes();
    assert!(
        tapes
            .push(ImageTape::Recorded(fill_word(&device, x, 7)))
            .is_ok()
    );
    assert!(device.lend_image_tapes(tapes).is_ok());
    drop(device);
    let card = images.graph(vec![encode_node(&late), submit_node(&late)])?;
    images.run(card)?;
    let device = weak.upgrade().ok_or("the device waits for its task")?;
    assert_eq!(
        main_submitted(&device),
        before,
        "the nodes of the card do nothing through a closed gate ({end:?})"
    );
    drop(device.take_back_image_tapes());
    drop(device);
    drop(released);
    images.finish(held)?;
    let ends = ends_noted_now(2);
    let worker = holder.thread().ok_or("the task noted its thread")?;
    let (_, on) = *ends.first().ok_or("the device ended")?;
    assert_ne!(
        on, worker,
        "the device never ends on a worker of the image ({end:?})"
    );
    assert_eq!(
        ends,
        [(DEVICE_ENDED, on), (SYSTEM_ENDED, on)],
        "the device, then its system, on one thread ({end:?})"
    );
    assert!(weak.upgrade().is_none());
    if let Some(mut rest) = rest {
        rest.stop();
        rest.scheduler.stop();
    }
    images.scheduler.stop();
    Ok(())
}

/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3 and line 14: through each of the three ends of the
/// module, a task held in the gate on a worker of frame never makes the device end there; a gate
/// taken during the end lets no task in. Faults seen failing: (1) the watcher that lets the
/// device go before the gate is empty; (2) the end (`done`) written, and the device given back,
/// before the gate closes; (3) the node of the submission raising a weak reference without the
/// gate (it submits through the closed gate); (4) the drop of the state of running that lets the
/// device go in place.
#[test]
fn the_device_never_ends_on_an_image_worker() -> Outcome {
    let _one = ends_alone();
    for end in [End::Stop, End::Panic, End::HostDropped] {
        ends_off_the_image_worker(end)?;
    }
    Ok(())
}

/// A closed gate lets no image in: the gate of the device of the module closed by its stop, a
/// task still inside, a whole image of the four nodes ends at its lend, the case saying
/// `DeviceEnded`, nothing submitted, nothing counted as a fault. Fault seen failing: the entry
/// that does not read the bit of the closing.
#[test]
fn a_closed_gate_lets_no_image_in() -> Outcome {
    let _one = ends_alone();
    let mut hosted = Hosted::start(vec![Box::new(held_closing())])?;
    let mut images = Images::new(1)?;
    let access = hosted.access()?;
    let weak = hosted.device()?;
    let slot = ImageTapesSlot::new(&access, 0)?;
    let image = images.graph(card_nodes(&access, &slot).into())?;
    let holder = Arc::new(Holder::default());
    let released = holder.releasing();
    let held = images.start(images.graph(vec![holder.node(&access)])?)?;
    assert!(holder.wait_inside());
    hosted.stop();
    assert!(until(|| access.gate().reading().closed));
    let before = main_submitted(&*weak.upgrade().ok_or("the device waits")?);
    let outcome = images.run(image)?;
    assert!(
        matches!(outcome, RunOutcome::Ended { node: "lend", .. }),
        "{outcome:?}"
    );
    assert_eq!(slot.last_outcome(), ImageTapesOutcome::DeviceEnded);
    let device = weak.upgrade().ok_or("the device waits")?;
    assert_eq!(main_submitted(&device), before);
    assert_eq!(access.gate().reading().lends_refused, 0);
    drop(device);
    drop(released);
    images.finish(held)?;
    assert_eq!(ends_noted_now(2).len(), 2);
    hosted.scheduler.stop();
    images.scheduler.stop();
    Ok(())
}

/// A device whose watcher was never started gives no gate: `gpu.device_unwatched`, nothing
/// given. Fault seen failing: `image_access` that does not read whether the watcher runs.
#[test]
fn an_unwatched_device_gives_no_image_access() {
    let device = Arc::new(device(&DeviceOptions::default()));
    let refused = device.image_access().map(drop);
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(codes::DEVICE_UNWATCHED)
    );
}

/// A device opened outside the module (a bench, a tool, the aid of the tests) gets its gate once
/// its watcher started on its scheduler (`start_watch_on`), runs its images through it, and its
/// owner, once its last image returned, lets the device go with nobody inside the gate: it ends
/// on the owner's thread. Fault seen failing: `start_watch_on` that does not start the watcher
/// (the gate stays refused).
#[test]
fn a_device_opened_outside_the_module_gets_its_gate_by_its_scheduler() -> Outcome {
    let mut images = Images::new(1)?;
    let device = Arc::new(device(&DeviceOptions::default()));
    assert!(device.image_access().is_err());
    device.start_watch_on(&images.scheduler)?;
    // A second start does nothing.
    device.start_watch_on(&images.scheduler)?;
    let access = device.image_access()?;
    let slot = ImageTapesSlot::new(&access, 0)?;
    let x = buffer(&device, 1);
    let given = given_fill(&device, x, 5);
    let image = images.graph(image_nodes(first_recorder(&slot, &given), &access, &slot))?;
    assert_eq!(images.run(image)?, RunOutcome::Done);
    assert_eq!(slot.last_outcome(), ImageTapesOutcome::TakenBack);
    assert_eq!(words(&device, x), [5]);
    assert_eq!(access.gate().reading().inside, 0, "nobody inside the gate");
    let weak = Arc::downgrade(&device);
    drop(device);
    assert!(
        weak.upgrade().is_none(),
        "the device ends on its owner's thread"
    );
    images.scheduler.stop();
    Ok(())
}

/// Two lends without a group of images: the list of one output lent, the image of another finds
/// it, ends at its lend (`EndRun`), the refusal counted under `gpu.usage_mismatch`; the tapes of
/// the first, intact, are submitted by the rest of its image. Fault seen failing: the lend that
/// goes on after its refusal (the image encodes the list of the other, and its taking back finds
/// none of its own).
#[test]
fn a_refused_lend_ends_the_image_and_counts_it() -> Outcome {
    let mut images = Images::new(1)?;
    let (device, access) = watched_device(&images)?;
    let (x, y) = (buffer(&device, 1), buffer(&device, 1));
    let (first, second) = (
        ImageTapesSlot::new(&access, 0)?,
        ImageTapesSlot::new(&access, 0)?,
    );
    let given_first = given_fill(&device, x, 1);
    let given_second = given_fill(&device, y, 2);
    let [lend, encode, submit, take_back] = card_nodes(&access, &first);
    // The image of the first output stops after its lend, the rest run apart.
    let first_lent = images.graph(vec![first_recorder(&first, &given_first), lend])?;
    let first_rest = images.graph(vec![encode, submit, take_back])?;
    let second_image = images.graph(image_nodes(
        first_recorder(&second, &given_second),
        &access,
        &second,
    ))?;
    assert_eq!(images.run(first_lent)?, RunOutcome::Done);
    let before = main_submitted(&device);
    let outcome = images.run(second_image)?;
    assert!(
        matches!(outcome, RunOutcome::Ended { node: "lend", .. }),
        "{outcome:?}"
    );
    assert_eq!(second.last_outcome(), ImageTapesOutcome::LendRefused);
    assert_eq!(access.gate().reading().lends_refused, 1);
    assert_eq!(main_submitted(&device), before, "nothing submitted");
    assert_eq!(images.run(first_rest)?, RunOutcome::Done);
    assert_eq!(first.last_outcome(), ImageTapesOutcome::TakenBack);
    assert_eq!(words(&device, x), [1], "the tapes of the first, submitted");
    assert_eq!(
        words(&device, y),
        [0],
        "the refused image submitted nothing"
    );
    images.scheduler.stop();
    Ok(())
}

/// A kept tape comes back to the rank of the node that added it once its list is emptied, after
/// a submission and after a refused lend, and is taken again there at the next image, never
/// recorded again. Fault seen failing: the list emptied without giving the kept tapes back to
/// their ranks (the node finds none at the next image).
#[test]
fn kept_tapes_come_back_to_their_recorder() -> Outcome {
    let mut images = Images::new(1)?;
    let (device, access, slot, recorder) = kept_recorder_rig(&images)?;
    let image = images.graph(image_nodes(recorder.node(), &access, &slot))?;
    for _ in 0..3 {
        assert_eq!(images.run(image)?, RunOutcome::Done);
        assert_eq!(slot.last_outcome(), ImageTapesOutcome::TakenBack);
    }
    // The lend refused: a list of another output lent.
    let other = ImageTapesSlot::new(&access, 0)?;
    let lent = other.take().ok_or("the list of the other output")?;
    assert!(device.lend_image_tapes(lent).is_ok());
    let outcome = images.run(image)?;
    assert!(matches!(outcome, RunOutcome::Ended { node: "lend", .. }));
    assert_eq!(slot.last_outcome(), ImageTapesOutcome::LendRefused);
    other.put(device.take_back_image_tapes().ok_or("the other list")?);
    assert_eq!(images.run(image)?, RunOutcome::Done);
    assert_eq!(slot.last_outcome(), ImageTapesOutcome::TakenBack);
    recorder.assert_kept_once("never lost");
    images.scheduler.stop();
    Ok(())
}

/// The four nodes of the card in their order: the lend gives the list to the device (its case
/// empty), the encoding plans blocks, the submission submits a value, the taking back puts the
/// list, emptied, back in its case. Fault seen failing: the lend that goes on without lending
/// (the case still holds the list after it, and nothing is encoded).
#[test]
fn image_nodes_lend_encode_submit_take_back_in_order() -> Outcome {
    let mut images = Images::new(1)?;
    let (device, access) = watched_device(&images)?;
    let x = buffer(&device, 1);
    let slot = ImageTapesSlot::new(&access, 0)?;
    let given = given_fill(&device, x, 9);
    let seen = Arc::new(Mutex::new(Vec::<&'static str>::new()));
    let probe =
        |name: &'static str, check: fn(&GpuDevice, &ImageTapesSlot, u64) -> bool| -> NodeSpec {
            let (slot, seen, access) = (slot.clone(), Arc::clone(&seen), access.clone());
            let before = main_submitted(&device);
            step(name, move || {
                // A task of the image: the device through the gate alone.
                if let Some(device) = access.enter()
                    && check(&device, &slot, before)
                {
                    seen.locked().push(name);
                }
                Ok(ExclusiveOutcome::Continue)
            })
        };
    let [lend, encode, submit, take_back] = card_nodes(&access, &slot);
    let nodes = vec![
        first_recorder(&slot, &given),
        lend,
        probe("lent", |_, slot, _| {
            slot.last_outcome() == ImageTapesOutcome::Lent && slot.take().is_none()
        }),
        encode,
        probe("encoded", |device, _, before| {
            main_submitted(device) == before && !blocks_of(device).is_empty()
        }),
        submit,
        probe("submitted", |device, _, before| {
            main_submitted(device) > before
        }),
        take_back,
        probe("taken_back", |_, slot, _| {
            let Some(tapes) = slot.take() else {
                return false;
            };
            let empty = tapes.is_empty();
            slot.put(tapes);
            empty && slot.last_outcome() == ImageTapesOutcome::TakenBack
        }),
    ];
    let image = images.graph(nodes)?;
    assert_eq!(images.run(image)?, RunOutcome::Done);
    assert_eq!(
        *seen.locked(),
        ["lent", "encoded", "submitted", "taken_back"]
    );
    assert_eq!(words(&device, x), [9]);
    images.scheduler.stop();
    Ok(())
}

/// Fixed (test): the images run before the count, so that what is made once is made.
const WARM_IMAGES: u32 = 8;
/// The report of an output says whether its image was given whole to the card: not when a command
/// names a buffer destroyed after its recording, though the image goes to its end; again once an
/// image names live objects alone. Fault seen failing: the image with a command skipped said
/// whole; the word kept from one image to the next.
#[test]
fn an_image_with_a_command_on_an_object_gone_is_not_whole() -> Outcome {
    let mut images = Images::new(1)?;
    let device = Arc::new(device(&DeviceOptions::default()));
    device.start_watch_on(&images.scheduler)?;
    let access = device.image_access()?;
    let report = ImageTapesReport::default();
    let slot = ImageTapesSlot::reporting(&access, 0, &report)?;
    let (gone, kept) = (buffer(&device, 1), buffer(&device, 1));
    let given = given_fill(&device, gone, 5);
    device.destroy(DeviceObject::Buffer(gone))?;
    let image = images.graph(image_nodes(first_recorder(&slot, &given), &access, &slot))?;
    assert_eq!(images.run(image)?, RunOutcome::Done);
    assert_eq!(
        (report.last(), report.shortfall()),
        (
            ImageTapesOutcome::TakenBack,
            Some(ImageShortfall::ObjectGone)
        )
    );
    given
        .locked()
        .push(ImageTape::Recorded(fill_word(&device, kept, 7)));
    assert_eq!(images.run(image)?, RunOutcome::Done);
    assert_eq!(
        (report.last(), report.shortfall()),
        (ImageTapesOutcome::TakenBack, None)
    );
    assert_eq!(words(&device, kept), [7]);
    images.scheduler.stop();
    Ok(())
}

/// What an image fell short by, with the code that says it: an object gone or a resource not
/// resident yet before a command at fault, which may be at fault by it. Fault that turns it red: the
/// command at fault said first (a form that is right blamed for a texture its owner replaced).
#[test]
fn an_image_falls_short_by_the_cause_of_its_skips() {
    let short = |skips: &[crate::SkippedCommand]| {
        let mut report = crate::EncodeReport::default();
        for skip in skips {
            report.count_skip(*skip);
        }
        ImageShortfall::of(&report)
    };
    let gone = (
        SkipReason::StaleHandle,
        GpuError::StaleHandle { object: "buffer" },
    );
    let waits = (SkipReason::NotResidentYet, GpuError::NotResidentYet);
    let faulty = crate::faulty_command(crate::ARGUMENTS_OFF_THEIR_WORD);
    assert_eq!(short(&[]), None);
    assert_eq!(
        short(&[waits]),
        Some((
            ImageShortfall::NotResidentYet,
            Some(codes::NOT_RESIDENT_YET)
        ))
    );
    assert_eq!(
        short(&[waits, gone]),
        Some((ImageShortfall::ObjectGone, Some(codes::STALE_HANDLE)))
    );
    for skips in [[faulty, gone], [gone, faulty]] {
        assert_eq!(
            short(&skips),
            Some((ImageShortfall::ObjectGone, Some(codes::STALE_HANDLE)))
        );
    }
    assert_eq!(
        short(&[faulty]),
        Some((ImageShortfall::Faulty, Some(faulty.1.code())))
    );
    let blocked = (
        SkipReason::PathBlocked,
        GpuError::PathBlocked {
            capability: "test",
            reason: "test",
        },
    );
    assert_eq!(
        short(&[blocked, faulty]),
        Some((ImageShortfall::Faulty, None)),
        "its code is not known"
    );
}

/// Fixed (test): the images counted.
const COUNTED_IMAGES: u32 = 16;

/// Once warm, an image of the four nodes of the card and of a node that moves a kept tape
/// allocates nothing, the thread of the test running every node (no worker of frame): the gate
/// entered and left, the list lent, encoded, submitted, taken back, its kept tape back at its
/// rank. The gate holds no lock: only atomic operations. Fault seen failing: a node that boxes
/// its list as it lends it.
#[test]
fn image_nodes_allocate_nothing_once_warm() -> Outcome {
    let mut images = Images::new(0)?;
    let (_device, access, slot, recorder) = kept_recorder_rig(&images)?;
    let image = images.graph(image_nodes(recorder.node(), &access, &slot))?;
    for _ in 0..WARM_IMAGES {
        assert_eq!(images.run(image)?, RunOutcome::Done);
    }
    let mut ran = Ok(RunOutcome::Done);
    let counted = allocations_of!(|| {
        for _ in 0..COUNTED_IMAGES {
            ran = images.run(image).map_err(|error| error.to_string());
        }
    });
    assert_eq!(ran?, RunOutcome::Done);
    assert_eq!(counted, 0, "allocations once warm");
    assert_eq!(slot.last_outcome(), ImageTapesOutcome::TakenBack);
    assert_eq!(recorder.lost.load(Ordering::SeqCst), 0);
    images.scheduler.stop();
    Ok(())
}

/// Fixed (test): the delay past which a task late to leave the gate is said, the lowest.
const WARN_MS: u32 = 1;
/// Fixed (test): how long the task stays in the gate after the closing, far past `WARN_MS`.
const LATE_HOLD: Duration = Duration::from_millis(30);

/// A task late to leave the gate of a closing device is said once in the journal and counted
/// once, however long it stays, and the watcher goes on waiting for it (the device ends after
/// it, on the watcher). Fault seen failing: the warning said at each sleep of the watcher.
#[test]
fn a_late_image_exit_is_said_once() -> Outcome {
    let _one = ends_alone();
    let closing = GpuDeviceSettings {
        image_exit_warn_ms: WARN_MS,
        ..held_closing()
    };
    let mut hosted = Hosted::start(vec![Box::new(closing)])?;
    let mut images = Images::new(1)?;
    let access = hosted.access()?;
    let holder = Arc::new(Holder::default());
    let released = holder.releasing();
    let held = images.start(images.graph(vec![holder.node(&access)])?)?;
    assert!(holder.wait_inside());
    // Every record written before is in the history: the count starts after them.
    assert!(t3dd_journal::test_support::settle_within(TEST_WAIT_LIMIT));
    let after = t3dd_journal::newest_sequence();
    hosted.stop();
    // Said once the warning passed, then held longer still: never said again.
    assert!(until(|| access.gate().reading().late_image_exits >= 1));
    std::thread::sleep(LATE_HOLD);
    drop(released);
    images.finish(held)?;
    let ends = ends_noted_now(2);
    assert_eq!(ends.len(), 2, "the device ends once the task left");
    let gate = access.gate().reading();
    assert_eq!((gate.late_image_exits, gate.image_exits_abandoned), (1, 0));
    assert_eq!(
        super::tests::journal_lines_after(after, GPU_CHANNEL, "is still in the gate")?,
        1
    );
    hosted.scheduler.stop();
    images.scheduler.stop();
    Ok(())
}

/// Fixed (test): the wait of the closing of the device, short: the watcher abandons past it.
const SHORT_CLOSE_WAIT_MS: u32 = 20;
/// Fixed (test): the bound of the abandon, past `SHORT_CLOSE_WAIT_MS` by far and under the
/// default wait of a closing (`gpu.watch.hang_ms`, 2 000 ms), so that only a watcher that waits
/// past its own closing fails it.
const ABANDON_BOUND: Duration = Duration::from_millis(900);

/// A task frozen in the gate past `gpu.device.close_wait_ms`: the watcher stops waiting within
/// that delay and ends, the device kept until the end of the process and counted; then the task
/// comes back and leaves: the device does not end, on any thread, before the end of the test.
/// Fault seen failing: the watcher that lets the device go at the abandon instead of keeping it
/// (its end comes on the worker of the task).
#[test]
fn a_frozen_image_task_never_holds_the_host_stop() -> Outcome {
    let _one = ends_alone();
    let closing = GpuDeviceSettings {
        close_wait_ms: SHORT_CLOSE_WAIT_MS,
        ..GpuDeviceSettings::default()
    };
    let hosted = Hosted::start(vec![Box::new(closing)])?;
    let mut images = Images::new(1)?;
    let access = hosted.access()?;
    let weak = hosted.device()?;
    let kept_before = crate::image_gate::devices_kept();
    let holder = Arc::new(Holder::default());
    let released = holder.releasing();
    let held = images.start(images.graph(vec![holder.node(&access)])?)?;
    assert!(holder.wait_inside());
    // The host dropped without a stop: the state of the module stays in the world.
    let Hosted {
        host,
        world,
        scheduler,
    } = hosted;
    // The drop of the host never waits for the task: it gives the device to its watcher.
    let dropping = Instant::now();
    drop(host);
    let dropped = dropping.elapsed();
    assert!(
        dropped < ABANDON_BOUND,
        "the drop of the host waits ({dropped:?})"
    );
    // The watcher ends within the wait of the closing, the task still inside: counted from the
    // end of the drop, never the teardown of the host.
    let abandoning = Instant::now();
    let ended = t3dd_base::test_support::until_within(ABANDON_BOUND, TEST_PAUSE, &mut || {
        weak.upgrade().is_some_and(|device| !device.watch.running())
    });
    assert!(
        ended,
        "the watcher stops waiting within its closing ({:?})",
        abandoning.elapsed()
    );
    assert_eq!(access.gate().reading().image_exits_abandoned, 1);
    let kept = world.resource::<GpuState>()?.status_now().devices_kept;
    assert_eq!(kept, crate::image_gate::devices_kept());
    assert!(kept > kept_before, "the device kept, counted");
    drop(released);
    images.finish(held)?;
    std::thread::sleep(LATE_HOLD);
    assert!(weak.upgrade().is_some(), "the device is kept");
    assert!(
        ENDS.taken_with_threads().is_empty(),
        "the device ends on no thread"
    );
    scheduler.stop();
    images.scheduler.stop();
    Ok(())
}

/// A node of the encoding at fault after the lend ends the image with the list still lent: the
/// lend of the next image of the output, when no node records before it, takes it back first,
/// empties it back to its case, counted, then lends it, and the image goes to its end. Fault seen failing: the lend without
/// that taking back (the list stays lent, every image after ends `NoList`).
#[test]
fn a_list_left_lent_by_a_fault_is_taken_back() -> Outcome {
    let mut images = Images::new(1)?;
    let (device, access) = watched_device(&images)?;
    let x = buffer(&device, 1);
    let slot = ImageTapesSlot::new(&access, 0)?;
    let given = given_fill(&device, x, 3);
    fails_after_lend(&mut images, first_recorder(&slot, &given), &access, &slot)?;
    // No node that records: the lend is the first to look for the list.
    let image = images.graph(card_nodes(&access, &slot).into())?;
    assert_recovered_once(&mut images, image, &access, &slot)?;
    images.scheduler.stop();
    Ok(())
}

/// A node that records at fault after it added a kept tape, before the lend: its guard put the
/// list back full. The first node of the next image takes it for a new image, empties it, the
/// kept tape back at its rank, counted, and adds it again from there, never recorded again.
/// Fault seen failing: `take_for_new_image` that does not empty a full list (the kept tape stays
/// in the list of the aborted image, the node finds none at its rank).
#[test]
fn a_full_list_left_by_a_fault_is_emptied_first() -> Outcome {
    let mut images = Images::new(1)?;
    let (_device, access, slot, recorder) = kept_recorder_rig(&images)?;
    let failing = images.graph(vec![recorder.node(), fault("record_at_fault")])?;
    let outcome = images.run(failing)?;
    assert!(matches!(outcome, RunOutcome::Failed { .. }), "{outcome:?}");
    let image = images.graph(image_nodes(recorder.node(), &access, &slot))?;
    assert_recovered_once(&mut images, image, &access, &slot)?;
    recorder.assert_kept_once("never lost");
    images.scheduler.stop();
    Ok(())
}

/// `gpu.status` says the gate of the device: open and empty at rest; a task inside; closed with
/// the task inside once the host dropped the module; and the devices kept of the process, read
/// with or without a device. Fault seen failing: `image_gate` not read from the device (always
/// its default).
#[test]
fn gpu_status_says_the_image_gate() -> Outcome {
    let _one = ends_alone();
    // No late exit said while the status is read: the warning at its highest bound.
    let closing = GpuDeviceSettings {
        image_exit_warn_ms: IMAGE_EXIT_WARN_MS_HIGHEST,
        ..held_closing()
    };
    let hosted = Hosted::start(vec![Box::new(closing)])?;
    let mut images = Images::new(1)?;
    let access = hosted.access()?;
    let said = |world: &World| -> Outcome<_> {
        let status = world.resource::<GpuState>()?.status_now();
        Ok((status.image_gate, status.devices_kept))
    };
    let (gate, kept) = said(&hosted.world)?;
    assert!(!gate.closed);
    assert_eq!(gate.inside, 0);
    assert_eq!(kept, crate::image_gate::devices_kept());
    let holder = Arc::new(Holder::default());
    let released = holder.releasing();
    let held = images.start(images.graph(vec![holder.node(&access)])?)?;
    assert!(holder.wait_inside());
    let (gate, _) = said(&hosted.world)?;
    assert_eq!((gate.closed, gate.inside), (false, 1));
    // The host dropped without a stop: the state stays in the world, the device closing.
    let Hosted {
        host,
        world,
        scheduler,
    } = hosted;
    drop(host);
    assert!(until(|| access.gate().reading().closed));
    let (gate, _) = said(&world)?;
    assert_eq!((gate.closed, gate.inside), (true, 1));
    assert_eq!(
        (
            gate.late_image_exits,
            gate.image_exits_abandoned,
            gate.lends_refused
        ),
        (0, 0, 0)
    );
    drop(released);
    images.finish(held)?;
    assert_eq!(ends_noted_now(2).len(), 2);
    let (_, kept) = said(&world)?;
    assert_eq!(kept, crate::image_gate::devices_kept());
    scheduler.stop();
    images.scheduler.stop();
    Ok(())
}

/// A list lent whose case is gone (the graph of its output dropped after an image ended by a
/// fault) never blocks the card: the lend of another output lets it go, then lends its own.
/// Fault seen failing: the lend that refuses at once (every image after ends `LendRefused`).
#[test]
fn a_list_lent_by_a_case_gone_never_blocks_the_card() -> Outcome {
    let mut images = Images::new(1)?;
    let (device, access) = watched_device(&images)?;
    let x = buffer(&device, 1);
    let gone = ImageTapesSlot::new(&access, 0)?;
    let lent = gone.take().ok_or("the list of the case")?;
    assert!(device.lend_image_tapes(lent).is_ok());
    drop(gone);
    let slot = ImageTapesSlot::new(&access, 0)?;
    let given = given_fill(&device, x, 6);
    let image = images.graph(image_nodes(first_recorder(&slot, &given), &access, &slot))?;
    assert_eq!(images.run(image)?, RunOutcome::Done);
    assert_eq!(slot.last_outcome(), ImageTapesOutcome::TakenBack);
    assert_eq!(words(&device, x), [6]);
    assert_eq!(access.gate().reading().lends_refused, 0);
    images.scheduler.stop();
    Ok(())
}

/// A node of the encoding at fault after the lend leaves the list lent with a kept tape in it:
/// the first node of the next image takes it back through the gate (`take_for_new_image`),
/// empties it, its kept tape back at its rank, counted, and records with it, never again from
/// its source. Fault seen failing: `take_for_new_image` that looks in the case alone (the node
/// records without its list, its kept tape lost for that image).
#[test]
fn a_list_left_lent_is_taken_back_by_the_first_recorder() -> Outcome {
    let mut images = Images::new(1)?;
    let (_device, access, slot, recorder) = kept_recorder_rig(&images)?;
    fails_after_lend(&mut images, recorder.node(), &access, &slot)?;
    let image = images.graph(image_nodes(recorder.node(), &access, &slot))?;
    assert_recovered_once(&mut images, image, &access, &slot)?;
    recorder.assert_kept_once("never without its list");
    images.scheduler.stop();
    Ok(())
}

/// A case takes back its own list only: a list of another case put into it goes back to its own
/// case, so that the other output keeps it. Faults seen failing: `put` without the check (the case
/// then holds the list of the other); the list of the other let go (its case stays empty).
#[test]
fn a_case_takes_back_its_own_list_only() -> Outcome {
    let images = Images::new(1)?;
    let (_device, access) = watched_device(&images)?;
    let (mine, other) = (
        ImageTapesSlot::new(&access, 0)?,
        ImageTapesSlot::new(&access, 0)?,
    );
    let own = mine.take().ok_or("its own list")?;
    mine.put(other.take().ok_or("the list of the other")?);
    assert!(mine.take().is_none(), "the list of the other is not taken");
    assert!(
        other.take().is_some(),
        "the list of the other is back in its case"
    );
    mine.put(own);
    assert!(mine.take().is_some(), "its own list is");
    images.scheduler.stop();
    Ok(())
}

/// Past the places of the box of the devices kept, every device kept stays held until the end of
/// the process, none dropped and nothing leaked: the device kept last holds the oldest of the box
/// and takes its place. Fault seen failing: the oldest dropped when the box is full (its weak
/// reference no longer rises).
#[test]
fn devices_kept_past_the_box_are_all_held() {
    let kept_before = crate::image_gate::devices_kept();
    let first = Arc::new(device(&DeviceOptions::default()));
    let mut held = vec![Arc::downgrade(&first)];
    crate::image_gate::keep_device(first, 1);
    // The box made by this test or by another before: past its places, whatever they are.
    let places = crate::image_gate::kept_places();
    for _ in 0..places + 2 {
        let device = Arc::new(device(&DeviceOptions::default()));
        held.push(Arc::downgrade(&device));
        crate::image_gate::keep_device(device, 1);
    }
    assert!(
        held.iter().all(|weak| weak.upgrade().is_some()),
        "every device kept is held"
    );
    let counted = u64::try_from(held.len()).unwrap_or(u64::MAX);
    assert!(crate::image_gate::devices_kept() >= kept_before.saturating_add(counted));
}

/// The gate of the device of the module gives the number of its watcher in the module, and
/// knows its device: `same_device` holds for `module_device`, never for another device. Fault
/// seen failing: `same_device` always true.
#[test]
fn the_gate_of_the_module_says_its_group_and_its_device() -> Outcome {
    let _one = ends_alone();
    let mut hosted = Hosted::start(vec![Box::new(held_closing())])?;
    let images = Images::new(1)?;
    let access = hosted.access()?;
    // The module opens one device, the watcher of index 0.
    assert_eq!(access.group(), 0);
    assert!(access.same_device(&hosted.device()?));
    let (other, _) = watched_device(&images)?;
    assert!(!access.same_device(&Arc::downgrade(&other)));
    drop(other);
    hosted.stop();
    assert_eq!(ends_noted_now(2).len(), 2);
    hosted.scheduler.stop();
    images.scheduler.stop();
    Ok(())
}

/// A device opened outside a module takes a group of images of its own: two such devices never
/// share one, nor with a device of a module, numbered from 0. Fault seen failing: the group 0 for
/// every device started on a scheduler.
#[test]
fn a_device_opened_outside_the_module_takes_a_group_of_its_own() -> Outcome {
    let images = Images::new(1)?;
    let (_first, first) = watched_device(&images)?;
    let (_second, second) = watched_device(&images)?;
    assert_ne!(first.group(), second.group());
    // The first device of a module is the group 0.
    assert!(first.group() != 0 && second.group() != 0);
    images.scheduler.stop();
    Ok(())
}

/// `device_id_names_the_group_of_its_images` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4): the number of a device is the
/// group of its images, and `module_devices` gives the device of the module under it, the same
/// device `module_device` gives first. Fault seen failing: the number of the device read before
/// its watcher started (always 0), or `module_devices` empty.
#[test]
fn device_id_names_the_group_of_its_images() -> Outcome {
    let _one = ends_alone();
    let mut hosted = Hosted::start(vec![Box::new(held_closing())])?;
    let images = Images::new(1)?;
    let access = hosted.access()?;
    let device = hosted.device()?;
    let open = device.upgrade().ok_or("the device is open")?;
    assert_eq!(open.id(), DeviceId(access.group()));
    drop(open);
    let mut devices = crate::module_devices(&hosted.world);
    let (id, first) = devices.next().ok_or("the module has a device")?;
    assert_eq!(id, DeviceId(access.group()));
    assert!(Weak::ptr_eq(&first, &device));
    assert!(devices.next().is_none(), "one device per module today");
    drop(devices);
    // A device opened outside a module has its own number, the group of its own images.
    let (other, other_access) = watched_device(&images)?;
    assert_eq!(other.id(), DeviceId(other_access.group()));
    assert_ne!(other.id(), id);
    // From its opening, before any watcher: its own number, never a number of a module, never
    // another's (fault seen failing: every device opened outside a module read 0 until watched).
    let unwatched = crate::retire::tests::device(&DeviceOptions::default());
    let again = crate::retire::tests::device(&DeviceOptions::default());
    assert_ne!(unwatched.id(), DeviceId(0));
    assert_ne!(unwatched.id(), again.id());
    assert_ne!(unwatched.id(), other.id());
    drop((unwatched, again));
    drop((other, other_access));
    drop((first, device));
    hosted.stop();
    assert_eq!(ends_noted_now(2).len(), 2);
    hosted.scheduler.stop();
    images.scheduler.stop();
    Ok(())
}

/// A panic of a node of the card, in the plan of the encoding, in an encoding, in a submission, in the
/// taking back, fails its image alone, each time, its list given back: the outcome of the image before
/// is never said for it, and an image of another output runs whole just after. The next image runs whole, on the same nodes, its kept tape found again;
/// the tapes of an image lost are never submitted by another. Fault seen failing: the panic let out
/// of the node (issue 111), suspended for good: the images after end `Done` and `TakenBack`, nothing
/// encoded or nothing submitted; the list left lent: the other output refused (`LendRefused`).
#[test]
fn a_panic_of_a_node_of_the_card_fails_its_image_alone() -> Outcome {
    for step in [
        CardStep::EncodePlan,
        CardStep::Encode,
        CardStep::Submit,
        CardStep::Submitted,
        CardStep::TakeBack,
    ] {
        let mut images = Images::new(2)?;
        let (device, access, slot, recorder) = kept_recorder_rig(&images)?;
        let x = buffer(&device, 1);
        let given = given_fill(&device, x, 1);
        let give = |value| {
            let tape = ImageTape::Recorded(fill_word(&device, x, value));
            given.locked().push(tape);
        };
        let mut nodes = vec![recorder.node(), added_after(&slot, &given)];
        nodes.extend(card_nodes(&access, &slot));
        let image = images.graph(nodes)?;
        let other_slot = ImageTapesSlot::new(&access, 0)?;
        let other = images.graph(card_nodes(&access, &other_slot).into())?;
        assert_eq!(images.run(image)?, RunOutcome::Done);
        assert_eq!(words(&device, x), [1]);
        for round in 0..2_u32 {
            // More in a row than the cases of a round hold.
            for lost in 0..3_u32 {
                // Claimed as the plan of an image does, its region open.
                assert!(until(
                    || device.begin_upload_region(0) == Ok(RegionOutcome::Opened)
                ));
                device.claim_image_cases(0)?;
                assert!(device.upload_ring().held_by_an_image(), "{step:?}");
                device.panic_for_tests(step, 1);
                give(100 + round * 10 + lost);
                let recovered = access.gate().reading().image_tapes_recovered;
                let outcome = images.run(image)?;
                assert!(
                    matches!(outcome, RunOutcome::Failed { .. }),
                    "{step:?}: {outcome:?}"
                );
                assert_eq!(device.panics_left_for_tests(step), 0, "{step:?}");
                assert_eq!(slot.last_outcome(), ImageTapesOutcome::Lent, "{step:?}");
                assert_eq!(
                    access.gate().reading().image_tapes_recovered,
                    recovered + 1,
                    "{step:?}: the list given back is counted"
                );
                assert!(
                    !device.upload_ring().held_by_an_image(),
                    "{step:?}: its region"
                );
                assert_eq!(images.run(other)?, RunOutcome::Done, "{step:?}");
                assert_eq!(other_slot.last_outcome(), ImageTapesOutcome::TakenBack);
            }
            let before = words(&device, x);
            for value in [2 + round, 20 + round] {
                let submitted = main_submitted(&device);
                assert_eq!(images.run(image)?, RunOutcome::Done, "{step:?}");
                assert_eq!(slot.last_outcome(), ImageTapesOutcome::TakenBack);
                assert!(main_submitted(&device) > submitted, "{step:?}: submitted");
                assert_eq!(
                    words(&device, x),
                    before,
                    "{step:?}: no tape of a lost image"
                );
                give(value);
                assert_eq!(images.run(image)?, RunOutcome::Done, "{step:?}");
                assert_eq!(
                    words(&device, x),
                    [value],
                    "{step:?}: encoded and submitted"
                );
                give(before.first().copied().unwrap_or(0));
                assert_eq!(images.run(image)?, RunOutcome::Done, "{step:?}");
            }
        }
        recorder.assert_kept_once("found again after each panic");
        images.scheduler.stop();
    }
    Ok(())
}

/// A node that records after the first one: it adds to the list of `slot` the tape the test gave it
/// (`given`), when one is given.
fn added_after(slot: &ImageTapesSlot, given: &Arc<Mutex<Vec<ImageTape>>>) -> NodeSpec {
    let (slot, given) = (slot.clone(), Arc::clone(given));
    step("record_more", move || {
        if let Some(mut tapes) = slot.take() {
            if let Some(tape) = given.locked().pop() {
                assert!(tapes.push(tape).is_ok(), "a place for the tape");
            }
            slot.put(tapes);
        }
        Ok(ExclusiveOutcome::Continue)
    })
}

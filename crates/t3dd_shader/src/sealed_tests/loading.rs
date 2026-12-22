//! The tests of the module in the window of loading of the host (core decision 090, row 5 (b);
//! spec 334, lot `porte-chargement-modules`): the modules `gpu` and `shader` hosted as a game hosts
//! them, the first window armed as the facade arms it; the packages read by the module from its
//! folder, its gate filled and emptied by the creations of the layer; the shapes of the render
//! graph played by a module of the tests that posts in the same depot.
//!
//! - core decision 090: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
//! - spec 334: `docs/specs/P3-rendu-3d-editeur-et-personnages/334-modules-porte-de-chargement/001-modules-porte-de-chargement.md`

use core::any::Any;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use core::time::Duration;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, TestFolder, handle_at, until_within};
use t3dd_base::{EngineError, HostKind, HostSet, ModuleName};
use t3dd_command::JobPriority;
use t3dd_command::JobStep;
use t3dd_gpu::{GpuDevice, OwnerKey, SHAPE_PIPELINES_DEPOT, ShapePipelines, ShapeReleased};
use t3dd_module::test_support::SilentLoadingRelay;
use t3dd_module::{
    LoadingDepot, LoadingHold, LoadingPhase, ModuleDeclarations, ModuleDefinition, ModuleHost,
    PrepareContext, PreparedModule, PresentModule, RunningModule, ServiceContext, ServiceRequester,
    StartOutput, StopContext,
};
use t3dd_settings::SettingSetValue;
use t3dd_shader_package::PACKAGE_EXTENSION;
use t3dd_tasks::{JobTraits, Scheduler, SteppedJob, TaskContext};

use super::TestShaders;
use super::load::{GPU, host_of_modules, package_of, serve};
use super::system::{failing_none_shipped, triangle_of};
use crate::module::ShaderState;
use crate::module::tests::{PackageFollower, SHADER, follower_module};
use crate::recipe::{AxisValues, Need, owner_key};
use crate::settings::ShaderPackageSettings;

/// What a test of the window holds: its scheduler, its host, its world.
pub(crate) struct Loading {
    pub(crate) scheduler: Scheduler,
    pub(crate) host: ModuleHost,
    /// The commands and the events of its modules.
    pub(crate) commands: Arc<t3dd_command::Registry>,
    pub(crate) world: t3dd_ecs::World,
}

impl Loading {
    /// The modules `modules` (`gpu` and `shader` among them) hosted on a scheduler of their own,
    /// reading `extra`, their first window of loading armed: nothing served yet.
    pub(crate) fn hosted(
        modules: &[&'static PresentModule],
        extra: Vec<Box<dyn SettingSetValue>>,
    ) -> Self {
        let Ok(topology) =
            t3dd_topology::CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)
        else {
            panic!("the machine of the test");
        };
        let Ok(scheduler) = t3dd_tasks::test_support::test_scheduler(&topology) else {
            panic!("the scheduler of the test");
        };
        let (mut host, commands) = host_of_modules(&scheduler, modules, extra);
        host.open_first_loading(Box::new(SilentLoadingRelay));
        let Ok(world) =
            t3dd_ecs::test_support::test_world(t3dd_module::test_support::types_of(&host))
        else {
            panic!("the world of the test");
        };
        Self {
            scheduler,
            host,
            commands,
            world,
        }
    }

    /// One point of service of the host.
    pub(crate) fn serve(&mut self) {
        let mut ctx = ServiceContext::main(&mut self.world);
        serve(&mut self.host, &mut ctx);
    }

    /// Where the window of loading is.
    pub(crate) fn phase(&self) -> LoadingPhase {
        self.host.board().loading_phase()
    }

    /// Serves the host until `done`, at most the wait of a test: whether it came.
    pub(crate) fn serve_until(&mut self, mut done: impl FnMut(&mut Self) -> bool) -> bool {
        until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            if done(self) {
                return true;
            }
            self.serve();
            false
        })
    }

    /// Serves the host until its first window of loading closed: whether it closed.
    pub(crate) fn serve_until_first_closed(&mut self) -> bool {
        self.serve_until(|loading| matches!(loading.phase(), LoadingPhase::Closed { epoch: 1 }))
    }

    /// The device of the module `gpu`.
    pub(crate) fn device(&self) -> Arc<GpuDevice> {
        let Some(device) = t3dd_gpu::module_device(&self.world).and_then(|weak| weak.upgrade())
        else {
            panic!("the module gpu opened its device");
        };
        device
    }

    /// Serves the host until the module `gpu` opened its device: the device.
    fn device_after_first_service(&mut self) -> Arc<GpuDevice> {
        let opened = self.serve_until(|loading| t3dd_gpu::module_device(&loading.world).is_some());
        assert!(opened, "the module gpu opens its device");
        self.device()
    }

    /// What `read` reads of the state of the module `shader`.
    pub(crate) fn state<R>(&self, read: impl FnOnce(&ShaderState) -> R) -> R {
        let Ok(state) = self.world.resource::<ShaderState>() else {
            panic!("the module shader is installed");
        };
        read(&state)
    }

    /// Ends the test: every module stopped, the host dropped, the scheduler stopped.
    pub(crate) fn end(mut self) {
        let mut ctx = ServiceContext::main(&mut self.world);
        self.host
            .stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
        drop(self.host);
        self.scheduler.stop();
    }
}

/// A folder of the test that holds the package of the test shaders, and the settings that name it
/// as the folder of the packages of the module.
fn package_folder(shaders: &TestShaders, name: &str) -> (TestFolder, Box<dyn SettingSetValue>) {
    folder_of(&package_of(shaders), name)
}

/// A folder of the test that holds `package`, and the settings that name it as the folder of the
/// packages of the module.
pub(crate) fn folder_of(
    package: &t3dd_shader_package::PackageBytes,
    name: &str,
) -> (TestFolder, Box<dyn SettingSetValue>) {
    let folder = TestFolder::new(name);
    let path: PathBuf = folder.path().join(format!("test.{PACKAGE_EXTENSION}"));
    let Ok(()) = std::fs::write(&path, package.as_slice()) else {
        panic!("the package of the test is written");
    };
    let settings = ShaderPackageSettings {
        dir: Some(folder.path().to_string_lossy().into_owned()),
        ..ShaderPackageSettings::default()
    };
    (folder, Box::new(settings))
}

/// What a test plays as the render graph: the values to post in the depot of the shapes, and the
/// service of the module of the tests, asked once they are pushed.
struct Shapes {
    to_post: Mutex<Vec<Box<dyn Any + Send>>>,
    service: OnceLock<ServiceRequester>,
}

impl Shapes {
    const fn new() -> Self {
        Self {
            to_post: Mutex::new(Vec::new()),
            service: OnceLock::new(),
        }
    }

    /// Posts `value` at the next service of the module of the tests.
    fn post(&self, value: Box<dyn Any + Send>) {
        self.to_post.locked().push(value);
        if let Some(service) = self.service.get() {
            service.request();
        }
    }
}

/// A module of the tests that posts in the depot of the shapes, as the render graph does; under
/// `holds`, it takes a hold of the window and never says it done, so that the window stays open.
struct ShapePoster {
    shapes: &'static Shapes,
    holds: bool,
}

impl ModuleDefinition for ShapePoster {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.loading_depot_posts(SHAPE_PIPELINES_DEPOT);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let opener = context.opener();
        let _ = self.shapes.service.set(opener.service_requester());
        let hold = if self.holds {
            Some(opener.loading_hold()?)
        } else {
            None
        };
        Ok(Box::new(PosterRunning {
            depot: opener.loading_depot(SHAPE_PIPELINES_DEPOT)?,
            shapes: self.shapes,
            _hold: hold,
        }))
    }
}

/// The poster of the tests, running.
struct PosterRunning {
    depot: LoadingDepot,
    shapes: &'static Shapes,
    /// Its hold of the window, never said done: kept for the life of the module.
    _hold: Option<LoadingHold>,
}

impl PreparedModule for PosterRunning {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for PosterRunning {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        for value in self.shapes.to_post.locked().drain(..) {
            assert!(self.depot.post(value).is_ok(), "the depot takes the shape");
        }
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static SHAPES: Shapes = Shapes::new();
static POSTER: ShapePoster = ShapePoster {
    shapes: &SHAPES,
    holds: false,
};
static P_POSTER: PresentModule = PresentModule::new(
    ModuleName("test_shapes"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &POSTER,
);

/// The owners of the pipelines of `loading`'s module `shader`, by pipeline.
fn owners(loading: &Loading) -> Vec<(t3dd_gpu::PipelineId, u32)> {
    loading.state(|state| {
        state
            .system
            .pipelines()
            .map(|line| (line.pipeline, line.owners))
            .collect()
    })
}

/// `shape_lists_reach_admit_shape` and `released_shape_reaches_release` (core decision 090,
/// row 6 (b)): the list of the pipelines of a shape, posted in the depot, makes the shape an
/// owner of each in the module `shader`; the shape let go, its pipelines lose that owner. Fault
/// seen failing: the depot never taken, the shape never an owner.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn shape_lists_reach_admit_shape() {
    let Some(shaders) = TestShaders::read() else {
        return;
    };
    let (_folder, package) = package_folder(&shaders, "shader_shape_lists");
    let mut loading = Loading::hosted(&[&GPU, &SHADER, &P_POSTER], vec![package]);
    let device = loading.device_after_first_service();
    let closed = loading.serve_until_first_closed();
    assert!(closed, "the first window closes");
    let made = owners(&loading);
    assert!(!made.is_empty(), "the inventory is made");
    let listed: Box<[t3dd_gpu::PipelineId]> = made.iter().map(|(pipeline, _)| *pipeline).collect();
    SHAPES.post(Box::new(ShapePipelines {
        device: device.id(),
        owner: SHAPE_OWNER,
        pipelines: listed,
    }));
    let admitted = loading.serve_until(|loading| {
        owners(loading)
            .iter()
            .zip(&made)
            .all(|((_, now), (_, before))| *now == before + 1)
    });
    assert!(admitted, "each pipeline of the shape gains its owner");
    SHAPES.post(Box::new(ShapeReleased {
        device: device.id(),
        owner: SHAPE_OWNER,
    }));
    let released = loading.serve_until(|loading| owners(loading) == made);
    assert!(released, "the shape let go, its pipelines lose its owner");
    drop(device);
    loading.end();
}

/// Fixed (test): the owner of the shape of the test, numbered as no other of the tests.
const SHAPE_OWNER: OwnerKey = owner_key(0xff);

static REFUSED: Shapes = Shapes::new();
static REFUSED_POSTER: ShapePoster = ShapePoster {
    shapes: &REFUSED,
    holds: false,
};
static P_REFUSED_POSTER: PresentModule = PresentModule::new(
    ModuleName("test_refused_shapes"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &REFUSED_POSTER,
);

/// The count of the shapes refused and the code of the last refusal, as `shader.status` says them.
fn refusals(loading: &Loading) -> (u64, Option<&'static str>) {
    loading.state(|state| {
        let counts = state.system.counts();
        (
            counts.shapes_refused,
            counts.last_shape_refusal.map(t3dd_base::ErrorCode::as_str),
        )
    })
}

/// `refused_shape_is_counted` (spec 334, point 6): a shape posted in the depot that names a
/// pipeline the module did not make, then one on a device the module does not serve, are each
/// refused and counted with the code of the last refusal. No package: the test
/// needs no sealed shader. Fault seen failing: the refusal not counted, the count
/// never moved.
#[test]
fn refused_shape_is_counted() {
    let mut loading = Loading::hosted(&[&GPU, &SHADER, &P_REFUSED_POSTER], Vec::new());
    let device = loading.device_after_first_service();
    let closed = loading.serve_until_first_closed();
    assert!(closed, "the first window closes");
    assert_eq!(refusals(&loading), (0, None), "nothing refused yet");
    REFUSED.post(Box::new(ShapePipelines {
        device: device.id(),
        owner: SHAPE_OWNER,
        pipelines: Box::new([t3dd_gpu::PipelineId::from_raw(handle_at(FOREIGN_PIPELINE))]),
    }));
    let unknown = loading.serve_until(|loading| refusals(loading).0 == 1);
    assert!(unknown, "the shape of a pipeline not made is counted");
    assert_eq!(
        refusals(&loading).1,
        Some(crate::error::codes::UNKNOWN_PIPELINE.as_str())
    );
    REFUSED.post(Box::new(ShapePipelines {
        device: t3dd_gpu::DeviceId(device.id().0.wrapping_add(1)),
        owner: SHAPE_OWNER,
        pipelines: Box::new([]),
    }));
    let no_device = loading.serve_until(|loading| refusals(loading).0 == 2);
    assert!(no_device, "the shape of a device not served is counted");
    assert_eq!(
        refusals(&loading).1,
        Some(crate::error::codes::NO_DEVICE.as_str())
    );
    drop(device);
    loading.end();
}

/// Fixed (test): the place of a pipeline no module made.
const FOREIGN_PIPELINE: u32 = 7;

static AFTER: Shapes = Shapes::new();
static AFTER_POSTER: ShapePoster = ShapePoster {
    shapes: &AFTER,
    holds: true,
};
static P_AFTER_POSTER: PresentModule = PresentModule::new(
    ModuleName("test_shapes_after"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &AFTER_POSTER,
);

/// Fixed (test): the owner of the request of the test, numbered as no other of the tests.
const REQUEST_OWNER: OwnerKey = owner_key(0xfe);

/// `shape_taken_after_the_loading_stays_out_of_the_gate` (spec 334, point 1; shaders and
/// pipelines §3.8): a shape taken at the point of service where the module first reads the end of
/// the loading of its device never enters the gate, even when its pipeline failed outside it. The
/// window is held open by the poster of the test, the end of the loading said to the device by
/// the test, so that the module follows it only at that point of service. Fault seen failing: the
/// shapes taken before the end of the loading was followed, the failure counted in the gate, which
/// closed again after the loading.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn shape_taken_after_the_loading_stays_out_of_the_gate() {
    let Some(shaders) = TestShaders::read() else {
        return;
    };
    let (_folder, package) = folder_of(&failing_none_shipped(&shaders), "shader_shape_after");
    let mut loading = Loading::hosted(&[&GPU, &SHADER, &P_AFTER_POSTER], vec![package]);
    let device = loading.device_after_first_service();
    let read =
        loading.serve_until(|loading| loading.state(|state| state.system.package_count()) > 0);
    assert!(read, "the package is read");
    let pipeline = {
        let Ok(mut state) = loading.world.resource_mut::<ShaderState>() else {
            panic!("the module shader is installed");
        };
        let recipe = triangle_of(&state.system);
        let asked = state.system.request(
            &device,
            recipe,
            AxisValues(0),
            Need::OnDemand,
            REQUEST_OWNER,
        );
        let Ok(asked) = asked else {
            panic!("the recipe is asked");
        };
        asked.pipeline
    };
    let failed =
        loading.serve_until(|loading| loading.state(|state| state.system.counts().failed) == 1);
    assert!(failed, "the creation fails outside the gate");
    assert!(
        matches!(loading.phase(), LoadingPhase::Open { epoch: 1 }),
        "the poster of the test holds the window"
    );
    let gate = loading.state(|state| state.system.gate());
    let before = (gate.progress(), gate.failed(), gate.closings());
    let owners_of = |loading: &Loading| {
        owners(loading)
            .into_iter()
            .find_map(|(made, owners)| (made == pipeline).then_some(owners))
    };
    let Some(owned_before) = owners_of(&loading) else {
        panic!("the pipeline asked is made");
    };
    device.mark_loading_done();
    AFTER.post(Box::new(ShapePipelines {
        device: device.id(),
        owner: SHAPE_OWNER,
        pipelines: Box::new([pipeline]),
    }));
    let mut followed_first = false;
    let admitted = loading.serve_until(|loading| {
        let owned = owners_of(loading) == Some(owned_before + 1);
        let done = loading.state(|state| state.system.loading_done());
        followed_first |= done && !owned;
        owned
    });
    assert!(admitted, "the shape is admitted");
    assert!(
        !followed_first,
        "the end of the loading followed before the shape was taken: the test proves nothing"
    );
    assert!(loading.state(|state| state.system.loading_done()));
    assert_eq!(
        (gate.progress(), gate.failed(), gate.closings()),
        before,
        "a shape taken after the loading entered the gate"
    );
    drop(device);
    loading.end();
}

/// `shader_holds_until_the_gate_is_empty` (core decision 090, row 5 (b) (iii)): while a
/// creation of the gate has not ended, the window stays open; it closes once the gate is empty,
/// every creation asked made before the end of the loading, and none counted after it (C-3).
/// Fault seen failing: the module saying the window done whatever its gate, the window closed
/// with creations pending.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn shader_holds_until_the_gate_is_empty() {
    let Some(shaders) = TestShaders::read() else {
        return;
    };
    let (_folder, package) = package_folder(&shaders, "shader_holds_gate");
    let mut loading = Loading::hosted(&[&GPU, &SHADER], vec![package]);
    let installed = loading.serve_until(|loading| loading.world.resource::<ShaderState>().is_ok());
    assert!(installed, "the module shader is installed");
    let mut seen_pending = false;
    let closed = loading.serve_until(|loading| {
        let pending = loading.state(|state| state.system.gate().pending());
        seen_pending |= pending > 0;
        match loading.phase() {
            LoadingPhase::Closed { epoch: 1 } => {
                assert_eq!(pending, 0, "the window closed with creations pending");
                true
            }
            _ => false,
        }
    });
    assert!(closed, "the first window closes");
    assert!(
        seen_pending,
        "the gate held creations while the window was open"
    );
    let device = loading.device();
    let marked = loading.serve_until(|_| device.loading_done());
    assert!(marked, "the end of the loading said to the device");
    let reading = device.pipeline_counts();
    assert!(reading.asked > 0);
    assert_eq!(reading.ready, reading.asked);
    assert_eq!(
        reading.after_load, 0,
        "no pipeline created after the loading"
    );
    drop(device);
    loading.end();
}

/// `shader_wakes_on_the_last_creation_end` (core decision 090, row 5 (b)): the last
/// creation that ends asks the service of the module, which says the window done: nothing else
/// asks it. Fault seen failing: without the wake of the ends of the creations, the module never
/// served again, the window open until the wait of the test ran out.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn shader_wakes_on_the_last_creation_end() {
    let Some(shaders) = TestShaders::read() else {
        return;
    };
    let (_folder, package) = package_folder(&shaders, "shader_wakes_end");
    let mut loading = Loading::hosted(&[&GPU, &SHADER], vec![package]);
    // Served only as the host serves: each module only when its service is asked.
    let closed = loading.serve_until_first_closed();
    assert!(
        closed,
        "the ends of the creations wake the module, which ends the window"
    );
    loading.end();
}

/// A blocking job of the tests that holds the one worker of service until the test lets it go.
struct Holds {
    started: Arc<AtomicBool>,
    release: Receiver<()>,
}

impl SteppedJob for Holds {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        self.started.store(true, Ordering::Release);
        // Blocks until the test lets it go, or drops its sender.
        let _ = self.release.recv();
        JobStep::Done
    }
}

/// Holds every worker of service of `scheduler` that a blocking work may take, by a job of the
/// test, until the sender given back is used or dropped.
fn hold_the_service(scheduler: &Scheduler) -> Sender<()> {
    let (release, released) = channel();
    let started = Arc::new(AtomicBool::new(false));
    let job = Holds {
        started: Arc::clone(&started),
        release: released,
    };
    let traits = JobTraits {
        priority: JobPriority::Background,
        blocking: true,
        indivisible: false,
        preparation: false,
    };
    let Ok(_job) = scheduler.job_spawner().spawn_job(Box::new(job), traits) else {
        panic!("the job of the test is posted");
    };
    let taken = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
        started.load(Ordering::Acquire)
    });
    assert!(taken, "the job of the test holds the worker of service");
    release
}

/// `shader_holds_while_a_package_is_read_slowly` (core decision 090, row 5 (b) (i)): a
/// package whose reading is held by the test — the one worker of service that may read taken by a
/// blocking job of the test — keeps the window open, whatever the gate, which is empty; let go,
/// the package is read, its inventory made, and the window closes. Fault seen failing: the point
/// (i) removed, the window closed before the package was read.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn shader_holds_while_a_package_is_read_slowly() {
    let Some(shaders) = TestShaders::read() else {
        return;
    };
    let (_folder, package) = package_folder(&shaders, "shader_holds_reading");
    let mut loading = Loading::hosted(&[&GPU, &SHADER], vec![package]);
    let release = hold_the_service(&loading.scheduler);
    let opened =
        loading.serve_until(|loading| matches!(loading.phase(), LoadingPhase::Open { epoch: 1 }));
    assert!(opened, "the first window opens once every module runs");
    for _ in 0..HELD_POINTS {
        loading.serve();
        assert_eq!(
            loading.phase(),
            LoadingPhase::Open { epoch: 1 },
            "a package still read holds the window"
        );
    }
    assert_eq!(loading.state(|state| state.system.gate().pending()), 0);
    let Ok(()) = release.send(()) else {
        panic!("the job of the test lets the worker go");
    };
    let closed = loading.serve_until_first_closed();
    assert!(closed, "the package read, the window closes");
    assert!(loading.state(|state| state.system.package_count()) > 0);
    loading.end();
}

/// Fixed (test): the service points a test plays while a reading is held.
const HELD_POINTS: usize = 32;

static WOKEN: AtomicU32 = AtomicU32::new(0);
static P_WOKEN: PresentModule = follower_module(&PackageFollower { served: &WOKEN });
/// Fixed (test): the points of service after which every service asked before is given.
const SETTLED_SERVICES: u32 = 8;

/// A package loaded once the loading ended serves the modules that follow the packages, which have
/// nothing else to wake them. Fault to be seen: the followers not asked as a package is loaded.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_package_loaded_later_wakes_its_followers() {
    let Some(shaders) = TestShaders::read() else {
        return;
    };
    let (folder, _) = package_folder(&shaders, "shader_followers");
    let mut loading = Loading::hosted(&[&GPU, &SHADER, &P_WOKEN], Vec::new());
    assert!(loading.serve_until_first_closed(), "the window closes");
    for _ in 0..SETTLED_SERVICES {
        loading.serve();
    }
    let before = WOKEN.load(Ordering::Relaxed);
    {
        let Ok(mut state) = loading.world.resource_mut::<ShaderState>() else {
            panic!("the module shader is installed");
        };
        state.ask_load(folder.path().join(format!("test.{PACKAGE_EXTENSION}")));
    }
    assert!(
        loading.serve_until(|_| WOKEN.load(Ordering::Relaxed) > before),
        "the follower is served"
    );
    loading.end();
}

/// The folder of a package loaded, read again: its reading refused as before and counted, the
/// package kept among no refusal, since nothing is to mend. Fault seen failing: a package that
/// draws listed as refused.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_loaded_package_read_again_is_not_kept_refused() {
    let Some(shaders) = TestShaders::read() else {
        return;
    };
    let (folder, package) = package_folder(&shaders, "shader_read_again");
    let mut loading = Loading::hosted(&[&GPU, &SHADER], vec![package]);
    assert!(loading.serve_until_first_closed(), "the window closes");
    assert_eq!(loading.state(|state| state.system.package_count()), 1);
    {
        let Ok(mut state) = loading.world.resource_mut::<ShaderState>() else {
            panic!("the module shader is installed");
        };
        state.ask_load(folder.path().to_path_buf());
    }
    assert!(
        loading.serve_until(|loading| {
            loading.state(|state| state.system.counts().packages_refused) == 1
        }),
        "read again, and refused as loaded already"
    );
    assert!(loading.state(|state| state.refusals.last().is_none()));
    loading.end();
}

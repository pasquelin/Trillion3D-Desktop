//! Node S4 laid by the facade (docs/specs/P1-coeur-du-moteur/116-scenes-projection-incrementale/001-scenes-projection-incrementale.md):
//! a program gives the node of the scene to its engine (`EngineBuilder::service_node`), a module
//! deposits the projection of a document in the main world, and the document is projected by the
//! lots of service the conductor launches, no test ever calling the node.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the facade, shared whole: this program starts one host"
)]
mod common;
#[path = "../../t3dd_scene/tests/common/prepared.rs"]
mod prepared;

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};

use t3dd_base::NO_MODULES;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EngineError, HasErrorCode, HostKind, HostSet, TrackId};
use t3dd_command::test_support::interface_person;
use t3dd_command::{CallRequest, Registry};
use t3dd_engine::EngineStopCommand;
use t3dd_module::{
    BuildMark, ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule, PresentModule,
    RunningModule, ServiceContext, ServiceRequester, StartOutput,
};
use t3dd_scene::document::DocumentKey;
use t3dd_scene::load::{LoadReport, LoadRequest};
use t3dd_scene::project::{
    FillOrder, PendingFlags, ProjectionError, ProjectionFinished, ProjectionMode,
    ProjectionOptions, SCENE_OWNER, SCENE_RESOURCES, SceneNode, SceneService, TrackWork, deposit,
    install,
};
use t3dd_scene::settings::SceneLoadSettingSets;

use self::common::{Project, alone, look_for};
use self::prepared::{filled, prepared};

/// A box and its lid.
const BOX: &str = r#"format = "t3dd.scene.v1"
id = "dddd000000000000-0000000000000001"

[[object]]
id = "dddd000000000000-0000000000000010"
name = "Box"
order = "a0"

[[object]]
id = "dddd000000000000-0000000000000011"
name = "Lid"
parent = "dddd000000000000-0000000000000010"
order = "a0"
"#;

/// What the node and the module of the test share: the flags of the tracks, the fillings that
/// wait for the service of the module, what asks that service, and the end of the projection.
struct Shared {
    flags: Arc<PendingFlags>,
    back: Mutex<Vec<TrackWork>>,
    requester: OnceLock<ServiceRequester>,
    ended: Mutex<Option<Result<ProjectionFinished, String>>>,
    commands: OnceLock<Arc<Registry>>,
}

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

/// What the node and the module of the test share, made once.
fn shared() -> &'static Arc<Shared> {
    SHARED.get_or_init(|| {
        Arc::new(Shared {
            flags: Arc::new(PendingFlags::new()),
            back: Mutex::new(Vec::new()),
            requester: OnceLock::new(),
            ended: Mutex::new(None),
            commands: OnceLock::new(),
        })
    })
}

/// The host of the scene: a filling goes back to the world by the service of the module.
struct Host;

impl SceneService for Host {
    fn fill(&self, _: TrackId, order: FillOrder) {
        shared().back.locked().extend(filled(order));
        if let Some(requester) = shared().requester.get() {
            requester.request();
        }
    }

    fn prepare(&self, _: TrackId, _: LoadRequest) {}

    fn finished(&self, _: TrackId, finished: &ProjectionFinished, _: &LoadReport) {
        *shared().ended.locked() = Some(Ok(*finished));
    }

    fn cancelled(&self, _: TrackId, _: &ProjectionFinished) {}

    fn failed(&self, _: TrackId, _: DocumentKey, error: ProjectionError) {
        *shared().ended.locked() = Some(Err(error.code().to_string()));
    }

    fn removed(&self, _: TrackId, _: DocumentKey, _: u32) {}
}

/// The module `scene` of the test: it declares the state of the scene, places it in the main
/// world with the projection of a document to do, and deposits the fillings.
struct Depositor;

impl ModuleDefinition for Depositor {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.resources(&SCENE_RESOURCES);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let _first = shared().requester.set(context.opener().service_requester());
        let _first = shared().commands.set(context.shared_commands());
        Ok(Box::new(Depositor))
    }
}

/// Deposits `work` in the world of `ctx` and raises the flag of its track, as the boundary does.
fn give(ctx: &mut ServiceContext<'_>, work: TrackWork) {
    deposit(ctx.world, work).unwrap_or_else(|error| panic!("the work is taken: {error:?}"));
    shared().flags.raise(ctx.track);
}

impl PreparedModule for Depositor {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        install(ctx.world).unwrap_or_else(|error| panic!("the state is placed: {error:?}"));
        let options = ProjectionOptions::from_settings(
            &SceneLoadSettingSets::default(),
            ProjectionMode::Edit,
            (false, false),
        );
        let work = prepared(BOX, ctx.world, options)
            .unwrap_or_else(|error| panic!("the document is planned: {error}"));
        give(ctx, TrackWork::Prepared(work));
        Ok(self)
    }
}

impl RunningModule for Depositor {
    t3dd_module::trims_nothing!();

    t3dd_module::stops_nothing!();

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        let back: Vec<TrackWork> = shared().back.locked().drain(..).collect();
        for work in back {
            give(ctx, work);
        }
    }
}

/// The module of the test, written by hand.
static DEPOSITOR: PresentModule =
    PresentModule::new(SCENE_OWNER, &[], HostSet::of(&[HostKind::Game]), &Depositor);

#[test]
fn an_addition_is_projected_by_the_node_the_facade_lays() {
    static PRESENT: [&PresentModule; 1] = [&DEPOSITOR];
    let _alone = alone();
    let project = Project::new(None);
    let node = SceneNode::new(
        Arc::new(Host),
        Arc::clone(&shared().flags),
        Arc::new(AtomicBool::new(true)),
    );
    let mut engine =
        t3dd_engine::EngineBuilder::new(HostKind::Game, t3dd_base::HostProfile::Headless)
            .arguments(project.arguments(&[]))
            .modules(&PRESENT, NO_MODULES, BuildMark(""))
            .service_node(Arc::new(node))
            .start()
            .unwrap_or_else(|error| {
                panic!("the engine starts: {}", t3dd_engine::error_text(&error))
            });
    let watch = std::thread::spawn(|| {
        let ended = look_for(|| shared().ended.locked().take());
        // Whatever came, the run is stopped: a node never laid ends the test, in fault.
        if let Some(commands) = shared().commands.get() {
            let _stop = commands.call(
                &mut interface_person(),
                CallRequest::json(EngineStopCommand::NAME, "{}"),
            );
        }
        ended
    });
    let run = engine
        .run()
        .unwrap_or_else(|error| panic!("the run ends: {}", t3dd_engine::error_text(&error)));
    assert_eq!(run.cause, t3dd_engine::ExitCause::Asked);
    let ended = watch
        .join()
        .unwrap_or_else(|_| panic!("the thread that watches ends"));
    let _report = engine.stop();
    match ended {
        Some(Ok(finished)) => assert_eq!((finished.entities, finished.refused), (2, 0)),
        other => panic!("the document is not projected: {other:?}"),
    }
}

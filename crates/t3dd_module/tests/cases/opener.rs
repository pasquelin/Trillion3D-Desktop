//! What a module opens through the handle its preparation gave it (docs/design/core.md §3.7,
//! §4): kept in its prepared value, then in its running state, it opens at node S3 as on the
//! module's own threads.

use std::sync::{Mutex, PoisonError};

use super::common::{Outcome, TRACK, commands, prepared_host, present, scheduler, world};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::EngineError;
use t3dd_module::{
    ChangeCause, ModuleDeclarations, ModuleDefinition, ModuleOpener, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput, StopContext,
};
use t3dd_tasks::{CoreOccupancy, DedicatedRole, DedicatedSpec, DedicatedThread, TaskError};

/// The name of the thread the keeper opens at its installation.
const AT_INSTALL: &str = "test-keeper-install";

/// What the openings of the keeper at its installation answered.
static OPENED: Mutex<Vec<Result<(), TaskError>>> = Mutex::new(Vec::new());

/// The spec of a thread of the keeper named `name`.
fn spec(name: &'static str) -> DedicatedSpec {
    DedicatedSpec {
        name,
        role: DedicatedRole::Service,
        class: None,
        stack_bytes: None,
        occupancy: CoreOccupancy::Sleeping,
    }
}

/// A module that keeps the handle of its preparation and opens a thread at its installation.
struct Keeper;

/// The keeper prepared: the handle it keeps.
struct KeptHandle {
    opener: ModuleOpener,
}

/// The keeper running: the thread it opened at its installation.
struct Running {
    thread: Option<DedicatedThread>,
}

impl ModuleDefinition for Keeper {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(KeptHandle {
            opener: context.opener().clone(),
        }))
    }
}

impl PreparedModule for KeptHandle {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        let opened = self.opener.spawn_dedicated(
            spec(AT_INSTALL),
            Box::new(|context| {
                while !context.should_stop() {
                    std::thread::yield_now();
                }
            }),
        );
        let (answer, thread) = match opened {
            Ok(thread) => (Ok(()), Some(thread)),
            Err(error) => (Err(error), None),
        };
        OPENED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(answer);
        Ok(Box::new(Running { thread }))
    }
}

impl RunningModule for Running {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {
        if let Some(thread) = &self.thread {
            thread.request_stop();
        }
    }
}

static KEEPER: Keeper = Keeper;
static P_KEEPER: PresentModule = present("keeper", &[], &KEEPER);

/// The handle kept from the preparation opens a thread at the installation, at node S3: the
/// scheduler lists it; asked to stop by the module's stop, it ends.
#[test]
fn opening_at_the_service_node_is_allowed() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_KEEPER], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    host.install_all(&mut ctx)?;
    let opened = core::mem::take(&mut *OPENED.lock().unwrap_or_else(PoisonError::into_inner));
    assert_eq!(opened, [Ok(())]);
    assert!(
        scheduler
            .thread_list()
            .iter()
            .any(|record| record.name == AT_INSTALL)
    );
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    while scheduler
        .thread_list()
        .iter()
        .any(|record| record.name == AT_INSTALL)
    {
        std::thread::yield_now();
    }
    scheduler.stop();
    Ok(())
}

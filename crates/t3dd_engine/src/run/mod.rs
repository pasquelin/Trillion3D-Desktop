//! The run of a host that runs a conductor (`docs/design/core.md` §4, amendment 28 points 3 and
//! 4): a game, an editor, `p1-simulation`. [`EngineBuilder`] fills the launch and starts the
//! host — the start common to every host, then the conductor, its attachment, its service hooks,
//! the modules and the first image —; [`Engine::run`] runs the conductor on the calling thread
//! until a stop is asked; [`Engine::stop`] stops the host in order, and an [`Engine`] dropped
//! without it does the same.

mod modules;
mod sink;
mod source;
mod start;
mod world;

use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use t3dd_base::{EngineError, HostKind, HostProfile, KnownModule, SessionSeed, TrackId};
use t3dd_command::Registry;
use t3dd_frame::conductor::{ConductorStatus, FrameConductor};
use t3dd_journal::IdleWakerHold;
use t3dd_module::{BuildMark, ChangeCause, PresentModule, ServiceContext};
use t3dd_tasks::Scheduler;

pub(crate) use modules::{DeclaredModules, born_before_freeze, born_on_resolved, inscribe_modules};
pub(crate) use world::{main_rate, step_period};

use self::source::FacadeServices;
use crate::boot::files::host_storage;
use crate::boot::{ConductorLaunch, HostLaunch, start_parts};
use crate::stop::{StopReport, finish};

/// Fixed (format): the build mark of a program that names no module.
const NO_MARK: BuildMark = BuildMark("");

/// What a program gives the facade to start a host that runs a conductor.
pub struct EngineBuilder {
    launch: HostLaunch,
    conductor: ConductorLaunch,
}

impl EngineBuilder {
    /// A host of kind `host` launched with the profile `profile`, its arguments those of the
    /// process, the name of the program left out; no module.
    pub fn new(host: HostKind, profile: HostProfile) -> Self {
        Self {
            launch: HostLaunch {
                kind: host,
                profile,
                arguments: std::env::args().skip(1).collect(),
                sets: &[],
            },
            conductor: ConductorLaunch {
                present: &[],
                directory: &[],
                mark: NO_MARK,
                seed: None,
            },
        }
    }

    /// Replaces the arguments of the process by `arguments` (a test, an editor that opens a
    /// project it chose: `--project <folder>`).
    #[must_use]
    pub fn arguments(mut self, arguments: Vec<String>) -> Self {
        self.launch.arguments = arguments;
        self
    }

    /// The modules present, in the order of the start, every module of the engine, and the build
    /// mark of the program.
    #[must_use]
    pub fn modules(
        mut self,
        present: &'static [&'static PresentModule],
        directory: &'static [KnownModule],
        mark: BuildMark,
    ) -> Self {
        self.conductor.present = present;
        self.conductor.directory = directory;
        self.conductor.mark = mark;
        self
    }

    /// The seed of the session: it wins over `id.session_seed` and the entropy (a test, a
    /// replay).
    #[must_use]
    pub fn session_seed(mut self, seed: SessionSeed) -> Self {
        self.conductor.seed = Some(seed);
        self
    }

    /// Starts the host: the steps 1 to 8 of the start (§3.7).
    ///
    /// # Errors
    ///
    /// A refusal of the common start (its code, its message and its hint), a module whose
    /// declaration or preparation failed, the conductor or its main track refused.
    pub fn start(self) -> Result<Engine, EngineError> {
        let parts = start_parts(&self.launch, Some(&self.conductor), host_storage)?;
        start::with_conductor(parts)
    }
}

/// Why a run of the conductor ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitCause {
    /// A stop was asked: `engine.stop`, or the program.
    Asked,
    /// A panic stopped the engine in order (`engine.stopped_on_panic`).
    StoppedOnPanic,
}

/// What a run or the stop of an engine says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitReport {
    /// Why the run ended.
    pub cause: ExitCause,
    /// What the stop did: given by [`Engine::stop`] only.
    pub stop: Option<StopReport>,
    /// The last counts of the conductor: given by [`Engine::stop`] only.
    pub conductor: Option<ConductorStatus>,
}

impl ExitReport {
    /// The code the process ends with: success for a stop asked, failure for a stop on a panic.
    pub fn exit_code(&self) -> ExitCode {
        match self.cause {
            ExitCause::Asked => ExitCode::SUCCESS,
            ExitCause::StoppedOnPanic => ExitCode::FAILURE,
        }
    }
}

/// What runs while the engine is not stopped.
struct Running {
    conductor: FrameConductor,
    services: FacadeServices,
    scheduler: Arc<Scheduler>,
    commands: Arc<Registry>,
}

/// A host that runs a conductor, started.
pub struct Engine {
    running: Option<Running>,
    main: TrackId,
    /// Whether the journal writes a file the stop closes.
    journal_file: Arc<AtomicBool>,
    /// The cause of the last run.
    cause: ExitCause,
    /// The hold of the waker of the journal, taken at the first step of the start; the last
    /// field, let go once the stop is done.
    _journal_wake: IdleWakerHold,
}

impl Engine {
    /// The registry of commands, as a host without a track gives it: what a test or an agent
    /// calls the host through. `None` once stopped.
    pub fn commands(&self) -> Option<&Arc<Registry>> {
        self.running.as_ref().map(|running| &running.commands)
    }

    /// Runs the conductor on the calling thread until a stop is asked; gives the cause.
    ///
    /// # Errors
    ///
    /// A cycle of the conductor failed (`frame.lockstep_needs_output`).
    pub fn run(&mut self) -> Result<ExitReport, EngineError> {
        if let Some(running) = self.running.as_mut() {
            running
                .conductor
                .run(&running.scheduler, &mut running.services)?;
        }
        Ok(ExitReport {
            cause: self.cause,
            stop: None,
            conductor: None,
        })
    }

    /// Stops the host in order; gives the cause of the last run, or `Asked` without a run, the
    /// report of the stop and the last counts of the conductor.
    pub fn stop(mut self) -> ExitReport {
        let (stop, conductor) = self.stop_in_order();
        ExitReport {
            cause: self.cause,
            stop: Some(stop),
            conductor,
        }
    }

    /// The stop, once: no application of `task.*` is posted any more and the one in flight is
    /// awaited; the modules stopped, in the reverse order of the sort, in the main world at
    /// home; the conductor closed, every lot taken back; the host of the modules let go; then
    /// the end common to every host.
    fn stop_in_order(&mut self) -> (StopReport, Option<ConductorStatus>) {
        let mut report = StopReport::default();
        let Some(Running {
            mut conductor,
            mut services,
            scheduler,
            commands,
        }) = self.running.take()
        else {
            return (report, None);
        };
        services.stop_applying();
        if let (Some(host), Some(lot)) = (services.host_mut(), conductor.track_lot(self.main)) {
            let mut ctx = ServiceContext {
                track: self.main,
                world: &mut lot.world,
            };
            let _left = host.stop_all(&mut ctx, ChangeCause::HostStop);
        }
        let status = match conductor.close(&scheduler, &mut services) {
            Ok(closed) => Some(closed),
            Err(refused) => {
                t3dd_journal::journal!(
                    warn,
                    "engine",
                    "the conductor did not give back all it held at its close: {}",
                    refused.to_string()
                );
                None
            }
        };
        drop(services);
        finish(
            (),
            scheduler,
            commands,
            self.journal_file.load(Ordering::Relaxed),
            &mut report,
        );
        (report, status)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.stop_in_order();
    }
}

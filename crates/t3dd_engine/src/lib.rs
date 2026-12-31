//! Engine facade assembling the runtime crates.
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md` (§3.7, §9, §14).
//!
//! The facade starts a host: it reads the machine once, builds the registry of settings with
//! every set, reads the files of the project, of the player and of the session, then the
//! command line, freezes the registry, starts the scheduler, builds the registry of commands
//! and puts the values of the foundation in force ([`start`]). A host without a track then
//! serves its commands from a loop that sleeps when nothing comes
//! ([`RunningHost::serve_without_track`]), and gives its server what it serves with
//! ([`ServedBy`]): the facade links no server of MCP, which never enters a game.
//! [`start_declaring`] starts the same host given the modules its program links — an editor that
//! shows their settings —: their sets, their keys and the channels of their journal inscribed,
//! the modules never prepared nor served, their commands not inscribed.
//!
//! A host that runs a conductor — a game, an editor, `p1-simulation` — is started by
//! [`EngineBuilder`]: the same start, its modules declared before the freeze, then the conductor
//! attached, the modules prepared and the main track added with the graphs of generation 1;
//! [`Engine::run`] runs the conductor on the calling thread until a stop is asked
//! (`engine.stop`), and [`Engine::stop`] stops the host in order. When the module `window` is
//! present and on, the conductor runs on a thread of its own and [`Engine::run`] gives the
//! calling thread to the loop of the system's events the module gives it. Every host serves the commands
//! of the foundation (`journal.*`, `memory.*`, `error.list`, `name.*`, `engine.info`,
//! `engine.stop`, `profiling.status`).
//!
//! - [`settings`]: the two sets the facade declares, `EngineCoreSettings` (the crates of layer
//!   0 and the engine) and `CommandCoreSettings` (`t3dd_command`), the sets it inscribes as
//!   their crates declare them, the values it puts in force, and the reader of the boundary.
//! - The standard output belongs to the server of the host: nothing of the facade writes
//!   there (`clippy::print_stdout` refused); what the start says goes to the standard error.

#![deny(clippy::print_stdout)]
// A line for the person goes by `t3dd_base::say!` and `say_error!`, which no closed stream stops.
#![cfg_attr(not(test), deny(clippy::print_stderr))]

mod boot;
mod engine_commands;
mod events;
mod host;
mod run;
mod service_only;
pub mod settings;
mod signals;
mod stop;
mod tasks;
// The aids the tests share.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;
mod working;

pub use boot::error::{
    ARGUMENT_INVALID, COLUMN_DETAIL, EngineError, FACT_INVALID, FAULT_DETAIL, FILE_DETAIL,
    FILE_REFUSED, LINE_DETAIL, NEWER_DETAIL, project as project_unreadable, said as error_text,
};
pub use boot::{
    BootStep, HostLaunch, MachineReads, MainTrackHolder, ProgramCommands, RunningHost, start,
    start_declaring,
};
/// The marker of each command of the foundation: its name (`NAME`) and its reference (`REF`);
/// a tool calls `engine.stop` on a host it launched by `EngineStopCommand`.
pub use engine_commands::markers::*;
pub use host::{
    FileRefused, HostState, HostStatus, LaunchGrants, ProgramBoundaryReport, ProgramStep,
    ProgramTrack, ProgramTrackOpener, ProgramTrackRefused, Serve, ServedBy, ServerCounters,
    SetFollower,
};
pub use run::{Engine, EngineBuilder, ExitCause, ExitReport, MainThreadEngine, TurnsWake};
pub use service_only::{LoopWaker, LotReport, ServiceOnlyLoop, journal_drain_on_its_way};
pub use signals::ProgramStopWatch;
#[cfg(unix)]
pub use signals::stop_signals_listened;
pub use stop::StopReport;

/// Fixed (format): the channel of the journal of the facade, which it writes and lists with its
/// owner: another name than `settings::FACADE_MODULE`, a channel of the journal, that happens to
/// be the same word; one may change without the other.
pub const CHANNEL: &str = "engine";

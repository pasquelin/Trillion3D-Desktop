//! Engine facade assembling the runtime crates.
//!
//! Work package P1. Design: `docs/design/core.md` (§3.7, §9, §14).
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
    ARGUMENT_INVALID, EngineError, FACT_INVALID, FILE_REFUSED, said as error_text,
};
pub use boot::{
    BootStep, HostLaunch, MachineReads, MainTrackHolder, ProgramCommands, RunningHost, start,
    start_declaring,
};
/// The marker of each command of the foundation whose name is cited outside it (`engine.stop`,
/// which a tool calls on a host it launched, and those its tests call): its name (`NAME`) and
/// its reference (`REF`).
pub use engine_commands::{
    EngineInfoCommand, EngineLoadingOpenCommand, EngineLoadingStatusCommand, EngineStopCommand,
    ErrorListCommand, JournalChannelListCommand, JournalClearCommand, JournalReadCommand,
    MemoryInfoCommand, MemoryPressureGetCommand, MemoryStatusCommand, MemoryTagListCommand,
    NameGetCommand, NameStatusCommand, ProfilingStatusCommand,
};
pub use host::{
    HostState, HostStatus, LaunchGrants, ProgramBoundaryReport, ProgramStep, ProgramTrack,
    ProgramTrackOpener, ProgramTrackRefused, Serve, ServedBy, ServerCounters, SetFollower,
};
pub use run::{Engine, EngineBuilder, ExitCause, ExitReport};
pub use service_only::{LoopWaker, LotReport, ServiceOnlyLoop, journal_drain_on_its_way};
#[cfg(unix)]
pub use signals::stop_signals_listened;
pub use stop::StopReport;

/// Fixed (format): the channel of the journal of the facade, which it writes and lists with its
/// owner: another name than `settings::FACADE_MODULE`, a channel of the journal, that happens to
/// be the same word; one may change without the other.
pub const CHANNEL: &str = "engine";

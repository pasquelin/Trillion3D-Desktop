//! Engine facade assembling the runtime crates.
//!
//! Work package P1. Design: `docs/design/core.md` (§3.7, §9, §14; amendments 24 and 25, lot
//! `core-L7a`).
//!
//! The facade starts a host: it reads the machine once, builds the registry of settings with
//! every set, reads the files of the project, of the player and of the session, then the
//! command line, freezes the registry, starts the scheduler, builds the registry of commands
//! and puts the values of the foundation in force ([`start`]). A host without a track then
//! serves its commands from a loop that sleeps when nothing comes
//! ([`RunningHost::serve_without_track`]), and gives its server what it serves with
//! ([`ServedBy`]): the facade links no server of MCP, which never enters a game.
//!
//! - [`settings`]: the two sets the facade declares, `EngineCoreSettings` (the crates of layer
//!   0 and the engine) and `CommandCoreSettings` (`t3dd_command`), the sets it inscribes as
//!   their crates declare them, the values it puts in force, and the reader of the boundary.
//! - The standard output belongs to the server of the host: nothing of the facade writes
//!   there (`clippy::print_stdout` refused); what the start says goes to the standard error.

#![deny(clippy::print_stdout)]

mod boot;
mod host;
pub mod run;
mod service_only;
pub mod settings;
mod stop;
mod tasks;

pub use boot::error::{EngineError, START_CODES, said as error_text};
pub use boot::facts::{clock_resolution, device_class};
pub use boot::folders::{UserFolders, read_user_folders};
pub use boot::{BootStep, HostLaunch, RunningHost, start};
pub use host::{
    HOST_SET, HostState, HostStatus, LaunchGrants, Serve, ServedBy, ServerCounters, SetFollower,
};
pub use service_only::{LoopWaker, LotReport, ServiceOnlyLoop, ServiceOnlyWorld};
pub use stop::StopReport;
pub use tasks::{FIRST_SAME_LEVEL_RATIO, SchedulerFacts};

//! The contract of the engine's modules and the host that runs them.
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/005-core-t3dd-journal-le-journal-du-moteu.md` (§3.6, §3.7, §4).
//!
//! Every feature of the engine is a module a project chooses: a module not chosen is not in
//! the game; a module chosen and switched off costs nothing to an image. A module declares by
//! data what it brings, prepares in the background what is long, is installed at a service
//! point of the frame, and stops in the reverse order of its start.
//!
//! - [`contract`]: what a module implements, and the entry of the generated list that names
//!   it ([`PresentModule`]).
//! - [`declarations`]: what its step `declare` gives back.
//! - [`prepare`]: what its step `prepare` reads.
//! - [`opener`]: what it opens of the scheduler, out of a step, under its own name.
//! - [`background`]: a work of the background it posts in a box, and takes back at its service
//!   point.
//! - [`loading`]: the window of loading, which a module holds until its work is done, and
//!   [`depot`]: the depots through which a module hands values to another during it.
//! - [`facts`]: the facts it gives, published through its outbox.
//! - [`TopicEmitter`]: what emits its own topics, for one life of it.
//! - [`main_thread`]: the door through which a module gives the main thread its loop.
//! - [`offer`]: a value passed from a module required to the module that requires it.
//! - [`settings`]: the settings of the host of the modules.
//! - [`output`]: what its installation registers, and what its stop gives back.
//! - [`skeleton`]: the steps a module with nothing to do there writes, each written once.
//! - [`fingerprint`]: its load fingerprint, checked before a module is loaded in another's
//!   place.
//! - [`state`]: its state in a host.
//! - [`host`]: the host of the modules of a program: their order, their declarations, their
//!   steps, their states and history.
//! - [`commands`]: the commands `module.*`, which read the board of the host and ask its
//!   switches.
//! - The nodes of the modules in the service lot of the main track, which only a recipe of
//!   graphs places ([`GraphRecipe::compile`]).

pub mod background;
pub mod codes;
pub mod commands;
pub mod contract;
pub mod declarations;
pub mod depot;
mod emitter;
pub mod facts;
pub mod fingerprint;
pub mod host;
mod kit;
pub mod loading;
pub mod main_thread;
pub mod offer;
pub mod opener;
mod order;
pub mod output;
pub mod prepare;
mod service;
pub mod settings;
pub mod skeleton;
pub mod state;
// The aids the tests of other crates share, behind two barriers: the option `test-support`,
// which only a `[dev-dependencies]` asks, and the debug assertions, which no shipped build has.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;

pub use background::{
    BackgroundContext, BackgroundDone, BackgroundEnd, BackgroundStep, BackgroundTicket,
    BackgroundWork,
};
pub use contract::{
    BuildMark, ModuleDefinition, PreparedModule, PresentModule, RunningModule, ServiceContext,
};
pub use declarations::{
    ChannelLevel, DeclaredAccount, DeclaredChannel, DeclaredKeys, ModuleDeclarations,
};
pub use depot::{DepotFull, LoadingDepot, LoadingDepotIntake};
pub use emitter::TopicEmitter;
pub use facts::FactOutbox;
pub use fingerprint::check_load_fingerprint;
pub use host::{
    ChangeCause, CoreSettingsSink, GraphRecipe, HostDeclarations, ModuleBoard, ModuleChange,
    ModuleDemand, ModuleHost, ModuleHostValues, OutcomeRecord, RecipeId, RecordedState, ServeLent,
    ServeReport, Switch, SwitchDeposit, SwitchOutcome, SwitchSense,
};
pub use loading::{
    LoadingDepotRow, LoadingHeld, LoadingHold, LoadingHoldRow, LoadingPhase, LoadingRelay,
    LoadingReport, LoadingWatch,
};
pub use main_thread::{
    EngineEnd, LeaveAsker, LoopLeave, MAIN_THREAD_MODULE, MainThreadDoor, MainThreadLoop,
    MainThreadPost,
};
pub use offer::OfferLease;
pub use opener::{ModuleOpener, ServiceRequester};
pub use output::{HeldResource, LeftKinds, LeftOver, StartOutput, StopContext};
pub use prepare::{PrepareContext, PrepareInputs};
pub use settings::{INITIAL_STATE_ORIGIN, InitialChoice, ModuleStateSettings};
pub use state::ModuleState;
// What a work of the background declares of itself (`ModuleOpener::spawn_background`), as the
// scheduler reads it.
pub use t3dd_command::JobPriority;
pub use t3dd_tasks::JobTraits;

// The shapes of the foundation the generated list of a game names through this crate.
pub use t3dd_base::{FINGERPRINT_PART_BYTES, InitialState, LoadFingerprint};

/// Fixed (format): the channel of the journal of the host of the modules, which its crate writes
/// and the facade lists with its owner: a channel of the journal, another name than the owner of
/// the nodes of the modules, that happens to be the same word; one may change without the other.
pub const CHANNEL: &str = "module";

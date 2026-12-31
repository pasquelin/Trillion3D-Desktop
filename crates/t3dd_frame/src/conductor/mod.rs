//! The conductor: its cycle, its waiters and their precision, the handle that wakes it,
//! the completion port and its end-of-run hooks, the lots it launches and their
//! back-pressure, the track hook, the lockstep cycle, the output stages and their load, the
//! images the system asks for, and the mode driven by a host, which never waits.
//!
//! `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.5, §3.6, §3.8, §3.15, §3.16, §3.17.
//!
//! The conductor only decides. At each wake it reads the clock once, takes back the lots
//! that came back (by a queue without lock), launches for each track at home its lot of
//! service if one waits, or at most one lot of steps if steps are due, launches an image for
//! each output stage due with something new to show, and sleeps until its next deadline. It adds
//! and removes the stages the modules ask through the board of the outputs, between two cycles. It
//! touches a world, a slot or a graph only to move it; it allocates nothing in a steady
//! state; its work is a few comparisons and moves per track and per stage. Everything else
//! runs in a lot, on the workers.

mod activity;
mod config;
mod consumers;
mod cycle;
#[cfg(any(target_os = "linux", target_os = "android"))]
mod futex;
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
mod helper;
mod hook;
mod lot;
mod mail;
mod output;
mod peak;
mod port;
mod request;
mod service;
#[cfg(target_vendor = "apple")]
mod strict_timer;
mod waiter;
mod waiter_choice;

/// What the head node of an image says of the instant it shows (`ImageInput::note_shown`).
pub use crate::history::ImageShown;
pub(crate) use activity::CaseView;
pub(crate) use activity::StageActivityView;
pub use activity::{
    ActivityHold, ActivityKey, ActivityReleaser, GraphState, OutputActivity, OutputBoard,
    OutputBoardDoor, StageLease, StageRequest, StageState,
};
pub use config::{ConductorDrive, FrameSettings, MAIN_OUTPUT, TrackClockSettings};
pub(crate) use config::{count_out_of_range, room_within_limit, wide};
pub(crate) use consumers::ConsumerListed;
pub use consumers::{ConsumerLease, ConsumerState, LateFiller};
pub(crate) use cycle::PublishRequest;
pub use cycle::{
    ConductorStatus, ConductorStop, CycleReport, FrameConductor, ImageOutcome, LockstepPhase,
    OutputDrawing, TrackGraphs, TrackSlots, ViewRunState,
};
#[cfg(any(target_os = "linux", target_os = "android"))]
pub use futex::FutexDeadlineWaiter;
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
pub use helper::{HelperSleep, HelperSleepWaiter};
pub use hook::{LotChoice, TrackHook};
pub use lot::{
    ClockReload, ImageInput, LotBudget, MainServiceLoad, ServiceLoad, SleepRequest, TrackLot,
};
pub use mail::{RouteEntry, ServiceDue, SettingsMailbox, SettingsReturns, SettingsRoute};
pub use output::{
    FrameLoad, ImageGroup, ImageReason, ImageReport, ImageRequest, LoadLimit, OutputId,
    OutputRedraw, OutputStage,
};
pub(crate) use port::COMPLETION_PORT;
pub use port::{FrameCompletionPort, LotKind, LotKinds, RunEndHook};
pub use request::ImageRequestHandle;
pub use service::{
    LotTrim, NoServices, RunOwner, ServiceBundle, ServiceDemand, ServiceSource, TrackRemoval,
};
#[cfg(target_vendor = "apple")]
pub use strict_timer::StrictTimerWaiter;
pub use waiter::{
    ConductorWaiter, LatenessReader, LatenessWindow, ParkWaiter, WaitMethod, WaitPrecision,
    WakeCause, WakeHandle,
};
pub use waiter_choice::WaitChange;

/// The codes of the domain `frame` that the conductor gives.
pub mod codes {
    t3dd_base::error_codes! {
        /// The lockstep mode needs an output stage: its images pace its steps.
        pub LOCKSTEP_NEEDS_OUTPUT = "frame.lockstep_needs_output";
        /// `run_one_image` called on a conductor that owns its loop, or `run` on one a host
        /// drives.
        pub WRONG_DRIVE = "frame.wrong_drive";
        /// No output stage has this identifier.
        pub UNKNOWN_OUTPUT = "frame.unknown_output";
        /// Every place of activity of an output stage is taken
        /// (`frame.output.activity_holders_max`): the module draws by its requests.
        pub ACTIVITY_HOLDERS_FULL = "frame.activity_holders_full";
        /// The board of the outputs counts no more module: the activity of a module it never
        /// saw is refused.
        pub ACTIVITY_MODULES_FULL = "frame.activity_modules_full";
        /// The module already holds a place of activity of the output stage under this holder.
        pub ACTIVITY_HOLDER_TAKEN = "frame.activity_holder_taken";
        /// No taken place of activity of the output stage has this holder of this module.
        pub UNKNOWN_ACTIVITY_HOLDER = "frame.unknown_activity_holder";
        /// The board of the outputs given to a conductor wakes another thread than its wait: it is
        /// made with the wake of the wait of that conductor (`ConductorWaiter::wake_handle`).
        pub BOARD_OF_ANOTHER_WAIT = "frame.board_of_another_wait";
        /// The scheduler refused what the conductor asked at its start or when a track or a
        /// stage was added: a slot of graph, an installation, the port, a thread.
        pub SCHEDULER_REFUSED = "frame.scheduler_refused";
        /// `frame.wait.method` names a wait the system of this build does not carry
        /// (`futex_deadline` outside Linux and Android, `strict_timer` outside the systems of
        /// Apple), or the system refused what that wait sleeps on: the start fails, never another
        /// wait taken in its place.
        pub WAIT_METHOD_UNAVAILABLE = "frame.wait_method_unavailable";
        /// Every one of the 65 536 places of an output stage is held: the stage a module asked is
        /// refused, nothing of it kept.
        pub OUTPUT_PLACES_FULL = "frame.output_places_full";
        /// The conductor closed: the stage a module asked is refused, and every stage it held
        /// left.
        pub CONDUCTOR_CLOSED = "frame.conductor_closed";
        /// The graph a module deposited for its stage gave way, before its exchange, to one
        /// deposited after it: the last one draws.
        pub OUTPUT_GRAPH_SUPERSEDED = "frame.output_graph_superseded";
        /// The board of the outputs given to a conductor was served by another one already: a
        /// board is made for one conductor, its desk closed with it.
        pub BOARD_SERVED = "frame.board_served";
        /// The main track is never removed: it carries the service of the settings and the
        /// global commands.
        pub MAIN_TRACK_REMOVED = "frame.main_track_removed";
        /// `frame.sim.step_mode = variable` is refused in `lockstep`, which runs at a fixed
        /// step: the track plays fixed steps there, and its variable step comes back out of it.
        pub VARIABLE_STEP_IN_LOCKSTEP = "frame.variable_step_in_lockstep";
    }
}

/// The errors of the conductor, built off the frame.
pub(crate) mod errors {
    use t3dd_base::{EngineError, HasErrorCode, message};
    use t3dd_tasks::{GraphError, TaskError};

    use super::codes;
    use crate::commands::FrameStatusCommand;
    use crate::track::FrameError;

    /// The scheduler refused a thread.
    pub(crate) fn scheduler(error: &TaskError) -> FrameError {
        EngineError::new(
            codes::SCHEDULER_REFUSED,
            message!("the scheduler refused a thread of the frame loop: {code}", code = error.code();
                     hint = "read the threads of the scheduler"; hint_command = t3dd_tasks::TaskThreadListCommand::NAME),
        )
    }

    /// The scheduler refused a graph or the port.
    pub(crate) fn graph(error: &GraphError) -> FrameError {
        EngineError::new(
            codes::SCHEDULER_REFUSED,
            message!("the scheduler refused a graph or the port of the frame loop: {code}", code = error.code();
                     hint = "read the graphs of the scheduler"; hint_command = t3dd_tasks::GraphListCommand::NAME),
        )
    }

    /// Lockstep without an output stage.
    pub(crate) fn lockstep_needs_output() -> FrameError {
        EngineError::new(
            codes::LOCKSTEP_NEEDS_OUTPUT,
            message!("the lockstep mode needs an output stage: its images pace its steps";
                     hint = "add an output stage, or choose another clock mode"; hint_command = t3dd_settings::commands::commands::SetCommand::NAME),
        )
    }

    /// The wrong way of driving the conductor.
    pub(crate) fn wrong_drive() -> FrameError {
        EngineError::new(
            codes::WRONG_DRIVE,
            message!(
                "this conductor is not driven this way: a host calls run_one_image, an owner calls run"
            ),
        )
    }

    /// A board of the outputs made with another wake than the conductor's wait.
    pub(crate) fn board_of_another_wait() -> FrameError {
        EngineError::new(
            codes::BOARD_OF_ANOTHER_WAIT,
            message!("the board of the outputs wakes another wait than the conductor's: a request would never wake it";
                     hint = "make the board with the wake of the wait the conductor is made with"),
        )
    }

    /// Every place of a stage held.
    pub(crate) fn output_places_full() -> FrameError {
        EngineError::new(
            codes::OUTPUT_PLACES_FULL,
            message!("every one of the 65 536 places of an output stage is held: the stage is refused";
                     hint = "read the stages, and remove those no longer shown"; hint_command = FrameStatusCommand::NAME),
        )
    }

    /// A board another conductor served.
    pub(crate) fn board_served() -> FrameError {
        EngineError::new(
            codes::BOARD_SERVED,
            message!("the board of the outputs was served by another conductor already: its requests are closed for good";
                     hint = "make a board for each conductor, before it, on the thread that leads it"),
        )
    }

    /// A removal of the main track.
    pub(crate) fn main_track_removed(track: t3dd_base::TrackId) -> FrameError {
        EngineError::new(
            codes::MAIN_TRACK_REMOVED,
            message!("the track {track} is the main track: it is never removed", track = track;
                     hint = "remove a track born after it"; hint_command = FrameStatusCommand::NAME),
        )
    }

    /// A removal of a track the table does not hold.
    pub(crate) fn removed_track_unknown(track: t3dd_base::TrackId) -> FrameError {
        EngineError::new(
            crate::track::codes::UNKNOWN_TRACK,
            message!("no track {track} to remove", track = track;
                     hint = "read the tracks"; hint_command = FrameStatusCommand::NAME),
        )
    }

    /// No stage `output`.
    pub(crate) fn unknown_output(output: u16) -> FrameError {
        EngineError::new(
            codes::UNKNOWN_OUTPUT,
            message!("no output stage {output}", output = output;
                     hint = "read the stages"; hint_command = FrameStatusCommand::NAME),
        )
    }
}

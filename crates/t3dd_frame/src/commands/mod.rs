//! The commands of the frame loop and its readable state
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` and
//! `009-surface-de-commande.md` §5, §9).
//!
//! The conductor writes its state at the end of each cycle on a board (`StatusBoard`), one ring
//! per track, per output stage and for itself, read without a lock; the host publishes the
//! reading end (`StatusReader`) with the registry of the commands, and the commands
//! `frame.status`, `frame.track.list` and `frame.track.describe` read it on the caller's
//! thread, never in a frame. The commands `system.*` read and switch the systems of a track
//! (`StepSystems`). The set `FRAME_SET` holds them; the host gives it to the registry.

#[cfg(test)]
mod answers_tests;
mod board;
mod consumers;
mod control;
mod declared;
mod systems;

pub(crate) use board::words::{Words, WordsIn, WordsOut, in_words};
pub use board::{
    ConductorCycle, ConductorEvents, ConductorHolds, ConductorRecord, ConductorTallies, CycleTally,
    HoldWord, MainServiceCounts, OutputImages, OutputPlace, PairPrint, PairPrints, PairRecord,
    SourceStanding, SourceTally, StatusBoard, StatusReader, TrackAsked, TrackCounts, TrackHold,
    TrackProgress,
};
pub(crate) use board::{OnceTable, TouchedMarks, count_of};
pub use consumers::{
    ChannelList, ChannelListEntry, ConsumerChannelEntry, ConsumerList, ConsumerListEntry,
    ConsumerStageEntry, WaitingLeaseEntry,
};

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub use control::ControlReads;
#[cfg(any(test, feature = "rollback"))]
pub(crate) use control::ControlState;
/// What the tests of a lot write in the cell of control, as the conductor writes it.
#[cfg(test)]
pub(crate) use control::ControlView;
#[cfg(feature = "rollback")]
pub(crate) use control::alone;
pub(crate) use control::{
    ControlAsk, ControlEnd, ControlFailure, ControlFinish, ControlOrder, Fault, MemberSteps,
    StepHold, apply_order, errors as control_errors, stepped, view_of,
};
pub(crate) use control::{IdleRecord, IdleWriter, MemberFact, MemberFacts, Waited};
pub use control::{LOOP_HELD_PLACES, TrackControl, codes as control_codes};
/// The sets of commands of the frame loop a host inscribes, the one list a facade reads: the set
/// of every build (`FRAME_SET`), then, with the option `rollback`, the set of the going back.
pub fn inscribed_sets() -> impl Iterator<Item = &'static t3dd_command::CommandSet> {
    let sets = [&FRAME_SET].into_iter();
    #[cfg(feature = "rollback")]
    let sets = sets.chain([&crate::resim::commands::SET]);
    sets
}

#[cfg(feature = "rollback")]
pub(crate) use control::{ORDER_AT_BOUNDARY, cell_in};
/// The marker of each command `frame.*`: its name (`NAME`) and its reference (`REF`).
pub use declared::markers::*;
pub use declared::{
    ActivityClearArgs, ActivityClearResult, ActivityHolderEntry, ActivityListArgs,
    ActivityPlaceEntry, ActivityStageEntry, CADENCE_CHANGED, CLOCK_SOURCE_LOST,
    CLOCK_SOURCE_RESTORED, CONSUMER_ADDED, CONSUMER_REMOVED, CONSUMER_RESERVE_SHORT,
    ConductorEntry, ConsumerListArgs, FrameStatus, HistoryFingerprintEntry, HistoryImageEntry,
    HistoryPage, HistoryQuotaEntry, HistoryReadArgs, HistoryRecordEntry, IdleCheckArgs,
    IdleCheckResult, IdleWriterEntry, LATE_OVERFLOW, MemberStep, OUTPUT_ACTIVITY_RELEASED,
    OUTPUT_ADDED, OUTPUT_GRAPH_REPLACED, OUTPUT_REMOVED, OutputActivityList, OutputEntry,
    PHASE_MASTER_FALLBACK, PauseResult, RELOAD_OVERRAN, RequestImageArgs, RequestImageResult,
    ResumeResult, SET as FRAME_SET, STAGE_FAILED, STATE_PUBLISHED, SYSTEM_DISABLED, SYSTEM_ENABLED,
    SourceEntry, StatusArgs, StepArgs, StepResult, TRACK_PAUSED, TRACK_RATE_CHANGED, TRACK_RESUMED,
    TRACK_ROLE_CHANGED, TRACK_SLEPT, TRACK_STEPPED, TRACK_TICKED, TRACK_TIME_DROPPED, TRACK_WOKE,
    TrackArgs, TrackEntry, TrackList, TrackListEntry, ViewRunEntry, WaitArgs, WaitResult,
};
pub use systems::{
    StepSystems, SwitchRefused, SystemArgs, SystemDescription, SystemList, SystemListArgs,
    SystemRow, SystemSwitched,
};
